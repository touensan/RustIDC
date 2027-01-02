use super::*;
pub(super) async fn cert(a: &Adapter, method: Method, suffix: &str, body: Option<V>) -> Result<V> {
    let mut r = a
        .http
        .request(
            method,
            format!(
                "{}/v1/certs{}",
                st(&a.cfg, "cdn_url").trim_end_matches('/'),
                suffix
            ),
        )
        .header("api-key", st(&a.cfg, "api_key"))
        .header("api-secret", st(&a.cfg, "api_secret"));
    if let Some(data) = body {
        r = r.json(&data)
    }
    let mut response = a.send(r).await?;
    if response["data"].is_null() {
        return Ok(response["id"].take());
    }
    Ok(response["data"].take())
}
pub(super) fn matching(v: &V, id: &str, account: &str, name: &str, domains: &str) -> Result<()> {
    let mut names = st(v, "domain").split_whitespace().collect::<Vec<_>>();
    names.sort_unstable();
    anyhow::ensure!(
        rid(&v["id"])? == id
            && rid(&v["uid"])? == account
            && !name.is_empty()
            && v["name"] == name
            && matches!(st(v, "type"), "lets" | "custom")
            && names.join(" ") == domains
    );
    Ok(())
}
fn exact_san(output: &str, domains: &str) -> Result<()> {
    let mut names = output
        .lines()
        .skip(1)
        .flat_map(|l| l.split(','))
        .map(|part| part.trim().strip_prefix("DNS:").ok_or_else(conflict))
        .collect::<Result<Vec<_>>>()?;
    names.sort_unstable();
    anyhow::ensure!(!names.is_empty() && names.join(" ") == domains);
    Ok(())
}
async fn trusted_chain(pem: &str, domains: &str) -> Result<()> {
    use tokio::io::AsyncWriteExt;
    use tokio_rustls::rustls::{
        self,
        client::danger::ServerCertVerifier,
        pki_types::{pem::PemObject, CertificateDer, ServerName, UnixTime},
    };
    let chain = CertificateDer::pem_slice_iter(pem.as_bytes())
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let (leaf, rest) = chain.split_first().ok_or_else(conflict)?;
    let mut roots = rustls::RootCertStore::empty();
    let bundle = tokio::fs::read("/etc/ssl/certs/ca-certificates.crt").await?;
    roots.add_parsable_certificates(CertificateDer::pem_slice_iter(&bundle).flatten());
    let verifier = rustls::client::WebPkiServerVerifier::builder_with_provider(
        roots.into(),
        rustls::crypto::ring::default_provider().into(),
    )
    .build()?;
    for domain in domains.split_whitespace() {
        verifier.verify_server_cert(
            leaf,
            rest,
            &ServerName::try_from(domain)?,
            &[],
            UnixTime::now(),
        )?;
    }
    // Only the public leaf goes to the local SAN decoder. No files, shell or secrets.
    let mut child = tokio::process::Command::new("/usr/bin/openssl")
        .args(["x509", "-inform", "DER", "-noout", "-ext", "subjectAltName"])
        .env_clear()
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or_else(conflict)?
        .write_all(leaf.as_ref())
        .await?;
    let out =
        tokio::time::timeout(std::time::Duration::from_secs(5), child.wait_with_output()).await??;
    anyhow::ensure!(out.status.success());
    exact_san(std::str::from_utf8(&out.stdout)?, domains)
}
pub(super) async fn checked_cert(a: &Adapter, id: &str, name: &str, domains: &str) -> Result<bool> {
    let account = rid(&a.cfg["account"])?;
    let detail = cert(a, Method::GET, &format!("/{id}"), None).await?;
    matching(&detail, id, &account, name, domains)?;
    let list = cert(a, Method::GET, &format!("?id={id}&page=1&limit=100"), None).await?;
    let [row] = list.as_array().ok_or_else(conflict)?.as_slice() else {
        return Err(conflict());
    };
    matching(row, id, &account, name, domains)?;
    anyhow::ensure!(row["type"] == detail["type"]);
    if row["type"] == "custom" {
        let fp = fingerprint(st(&detail, "cert"))?;
        anyhow::ensure!(a.cfg["certificates"]
            .as_object()
            .is_some_and(|m| m.values().any(|c| c["name"] == name
                && rid(&c["id"]).ok().as_deref() == Some(id)
                && c["fingerprint"] == fp)));
    } else if row["issue_state"] != "done" {
        anyhow::ensure!(matches!(st(row, "issue_state"), "process" | "pending"));
        return Ok(false);
    }
    trusted_chain(st(&detail, "cert"), domains).await?;
    Ok(true)
}
#[cfg(test)]
#[test]
fn exact_certificate_names() {
    let san = "X509v3 Subject Alternative Name:\n DNS:a.example, DNS:b.example";
    assert!(exact_san(san, "a.example b.example").is_ok());
    assert!(exact_san(san, "a.example").is_err());
    assert!(exact_san(
        &format!("{san}, IP Address:127.0.0.1"),
        "a.example b.example"
    )
    .is_err());
    let row = json!({"uid":1,"id":2,"name":"abc","type":"lets","domain":"b.example a.example"});
    assert!(matching(&row, "2", "1", "abc", "a.example b.example").is_ok());
    assert!(matching(&row, "2", "9", "abc", "a.example b.example").is_err());
    assert!(matching(&row, "3", "1", "abc", "a.example b.example").is_err());
}

pub(super) fn fingerprint(pem: &str) -> Result<String> {
    use tokio_rustls::rustls::pki_types::{pem::PemObject, CertificateDer};
    Ok(hash(
        CertificateDer::from_pem_slice(pem.as_bytes())?.as_ref(),
    ))
}

pub(super) async fn validate_upload(pem: &str, key: &str, domains: &str) -> Result<String> {
    use tokio_rustls::rustls::{
        self,
        pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer},
    };
    anyhow::ensure!(
        !domains.is_empty()
            && pem.len() < 65536
            && key.len() < 16384
            && !pem.contains("PRIVATE KEY")
    );
    let chain = CertificateDer::pem_slice_iter(pem.as_bytes())
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let signer = rustls::crypto::ring::sign::any_supported_type(&PrivateKeyDer::from_pem_slice(
        key.as_bytes(),
    )?)?;
    rustls::sign::CertifiedKey::new(chain, signer).keys_match()?;
    trusted_chain(pem, domains).await?;
    fingerprint(pem)
}

pub(super) async fn expiry(pem: &str, days: i64) -> Result<bool> {
    use tokio::io::AsyncWriteExt;
    use tokio_rustls::rustls::pki_types::{pem::PemObject, CertificateDer};
    let leaf = CertificateDer::from_pem_slice(pem.as_bytes())?;
    let mut child = tokio::process::Command::new("/usr/bin/openssl")
        .args([
            "x509",
            "-noout",
            "-inform",
            "DER",
            "-checkend",
            &(days * 86400).to_string(),
        ])
        .env_clear()
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or_else(conflict)?
        .write_all(leaf.as_ref())
        .await?;
    match tokio::time::timeout(Duration::from_secs(3), child.wait())
        .await??
        .code()
    {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(conflict()),
    }
}
