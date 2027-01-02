use super::*;
use base64::Engine;
use std::path::Path;

pub const KEY: &str = "native.node.source";
const MISSING: &str = "本站缺少节点安装包，请安装正式签名包或在高级设置中指定发布源";
const INVALID: &str = "节点安装包校验失败，请重新安装完整的正式签名包";
fn endpoint(raw: &str) -> Result<&str> {
    let v = raw.trim_end_matches('/');
    if v.len() > 1024
        || !regex::Regex::new(r"^https://[a-zA-Z0-9.:-]+/[a-zA-Z0-9_./-]+$")
            .unwrap()
            .is_match(v)
        || v.split('/').any(|p| matches!(p, "." | ".."))
        || endpoints::endpoint(v).is_err()
    {
        return Err(bad(
            "请输入带路径的 HTTPS 地址，不可包含凭据、参数或特殊字符",
        ));
    }
    Ok(v)
}
fn digest(v: &str) -> Result<&str> {
    if v.len() != 64
        || !v
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
    {
        return Err(bad("请填写 64 位小写 SHA256 摘要"));
    }
    Ok(v)
}
pub fn source(v: &V) -> Result<V> {
    if v["custom"] != true {
        return Ok(json!({"custom":false}));
    }
    Ok(
        json!({"custom":true,"repo":endpoint(st(v,"repo"))?,"install":digest(st(v,"install"))?,"pin":digest(st(v,"pin"))?}),
    )
}
fn local(root: &Path, site: &str) -> Result<V> {
    let read = |path: PathBuf, limit: u64| -> Result<Vec<u8>> {
        let meta = path.symlink_metadata().map_err(|_| bad(MISSING))?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > limit {
            return Err(bad(INVALID));
        }
        std::fs::read(path).map_err(|_| bad(MISSING))
    };
    let release: V = serde_json::from_slice(&read(root.join("release.json"), 8192)?)
        .map_err(|_| bad(INVALID))?;
    let version = release["version"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or_else(|| bad(INVALID))?;
    let dir = root.join(version.to_string());
    let file = |name: &str| read(dir.join(name), 8192);
    let manifest = file("manifest")?;
    let blob = read(dir.join("node.tar.gz"), 64 << 20)?;
    if std::str::from_utf8(&manifest)
        .map_err(|_| bad(INVALID))?
        .trim()
        != format!("{} {version}", hash(&blob))
    {
        return Err(bad(INVALID));
    }
    let key = file("release.pub")?;
    let pin = hash(&key);
    let install = hash(read(dir.join("install"), 1 << 20)?);
    if release["install"] != install || release["pin"] != pin {
        return Err(bad(INVALID));
    }
    // The installer pins an RSA SubjectPublicKeyInfo. ring verifies the inner PKCS#1 key.
    let pem = std::str::from_utf8(&key).map_err(|_| bad(INVALID))?;
    let der = base64::engine::general_purpose::STANDARD
        .decode(
            pem.lines()
                .filter(|l| !l.starts_with("-----"))
                .collect::<String>(),
        )
        .map_err(|_| bad(INVALID))?;
    let rsa = der.get(24..).ok_or_else(|| bad(INVALID))?;
    if der[..2] != [0x30, 0x82]
        || der[4..21]
            != [
                0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05,
                0x00, 0x03, 0x82,
            ]
        || der[23] != 0
        || u16::from_be_bytes([der[2], der[3]]) as usize + 4 != der.len()
        || u16::from_be_bytes([der[21], der[22]]) as usize + 23 != der.len()
    {
        return Err(bad(INVALID));
    }
    ring::signature::UnparsedPublicKey::new(&ring::signature::RSA_PKCS1_2048_8192_SHA256, rsa)
        .verify(&manifest, &file("manifest.sig")?)
        .map_err(|_| bad(INVALID))?;
    Ok(json!({"repo":format!("{site}/node/{version}"),"install":install,"pin":pin}))
}
pub fn command(site: &str, root: &Path, source: &V, node: &V, v: &V) -> Result<String> {
    let panel = endpoints::origin(site).map_err(|_| bad("请先设置本站 HTTPS 地址 site.origin"))?;
    let kit = if source["custom"] == true {
        self::source(source)?
    } else {
        local(root, &panel)?
    };
    let repo = endpoint(st(&kit, "repo"))?;
    let install = digest(st(&kit, "install"))?;
    let pin = digest(st(&kit, "pin"))?;
    let ca = match st(v, "ca") {
        "" | "production" => "https://acme-v02.api.letsencrypt.org/directory",
        "staging" => "https://acme-staging-v02.api.letsencrypt.org/directory",
        "custom" => endpoint(st(v, "directory"))?,
        _ => return Err(bad("请选择证书机构")),
    };
    let http = node["httpPort"].as_i64().unwrap_or(80);
    let https = int(node, "port", 1, 65535)?;
    if !node::valid_port(https, true)
        || http == https
        || !(http == 80 || (http != 443 && node::valid_port(http, false)))
    {
        return Err(bad("请核对节点 HTTP 和 HTTPS 端口"));
    }
    Ok(format!(
        r#"sudo sh -ec 'd=$(mktemp -d); trap "rm -rf -- $d" EXIT; cd "$d"; python3 -I -c "import urllib.request; urllib.request.urlretrieve(\"{repo}/install\",\"install\")"; echo "{install}  install" | sha256sum -c -; python3 -I install install --repo {repo} --pin {pin} --panel {panel} --ca {ca} --http {http} --https {https}'"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_parameters_and_permissions() -> Result<()> {
        let custom = json!({"custom":true,"repo":"https://repo.example/v1","install":"1".repeat(64),"pin":"2".repeat(64)});
        let node = json!({"port":18443,"httpPort":18080});
        let make = |src: &V, v: &V| {
            command(
                "https://panel.example:8443",
                Path::new("/nonexistent"),
                src,
                &node,
                v,
            )
        };
        let cmd = make(
            &custom,
            &json!({"ca":"custom","directory":"https://ca.example/directory"}),
        )?;
        assert!(cmd.contains("--panel https://panel.example:8443 --ca https://ca.example/directory --http 18080 --https 18443"));
        assert!(cmd.contains("--repo https://repo.example/v1 --pin "));
        assert!(!cmd.contains("ticket"));
        assert!(make(&V::Null, &V::Null).is_err());
        for url in [
            "http://a.example/x",
            "https://a.example/x'",
            "https://a.example/x?y",
            "https://a.example/x;",
            "https://a.example/$x",
            "https://a.example/../x",
        ] {
            assert!(endpoint(url).is_err())
        }
        assert!(digest(&"A".repeat(64)).is_err());
        assert!(!rbac::allows_route(
            &["suppliers.read".to_owned()],
            "POST",
            &["admin", "native", "rotate"]
        ));
        assert!(!rbac::allows_route(&[], "GET", &["admin", "native"]));
        Ok(())
    }
}
