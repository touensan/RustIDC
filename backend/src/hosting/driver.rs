use super::*;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::sync::{LazyLock, Mutex};

pub(super) trait Cdn {
    async fn create(&self, s: &Site) -> Result<String>;
    async fn read(&self, s: &Site) -> Result<Remote>;
    async fn update(&self, s: &Site, enable: bool, domains: bool) -> Result<()>;
    async fn delete(&self, s: &Site) -> Result<()>;
    async fn reconcile(&self, s: &Site) -> Result<()>;
}
pub(super) trait Dns {
    async fn routed(&self, s: &Site) -> bool;
    async fn edges(&self, s: &Site) -> Coverage;
    async fn verify(&self, name: &str, txt: &str, alias: &str) -> Result<()>;
    fn manual(&self) -> bool;
    fn shared(&self) -> bool;
    async fn lookup(&self, s: &Site) -> Result<Option<String>>;
    async fn add(&self, s: &Site) -> Result<()>;
    async fn remove(&self, s: &Site) -> Result<()>;
}
pub(super) fn verify_status(data: &V) -> &'static str {
    match data["proxy_ssl_verify"].as_i64() {
        Some(1) => "enabled",
        Some(0) => "disabled",
        _ => "unknown",
    }
}
#[derive(Clone)]
pub(super) struct Remote {
    pub verify_status: &'static str,
    pub domains: String,
    pub enabled: bool,
    pub target: String,
    pub synced: bool,
    pub failed: bool,
}
#[derive(Default)]
pub(super) struct Mock {
    pub sites: BTreeMap<String, Remote>,
    pub records: BTreeMap<String, (String, String)>,
    pub answers: BTreeMap<String, (String, String)>,
    pub unreachable: bool,
    pub majority: bool,
    pub lose: bool,
    pub creates: usize,
    pub reconciles: usize,
}
pub(super) static MOCK: LazyLock<Mutex<Mock>> = LazyLock::new(Default::default);
fn restricted(file: &str) -> Result<V> {
    let path = config_root().join(file);
    let meta = std::fs::symlink_metadata(&path)?;
    anyhow::ensure!(
        meta.is_file() && meta.permissions().mode() & 0o077 == 0 && meta.len() < 1024 * 1024
    );
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}
pub(super) struct Adapter {
    live: bool,
    cfg: V,
    http: reqwest::Client,
}
fn rid(v: &V) -> Result<String> {
    let x = v
        .as_u64()
        .unwrap_or_else(|| v.as_str().unwrap_or("").parse().unwrap_or(0));
    anyhow::ensure!(x > 0);
    Ok(x.to_string())
}
fn object(v: &V) -> Result<V> {
    if v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) {
        return Ok(json!({}));
    }
    if let Some(s) = v.as_str() {
        Ok(serde_json::from_str(s)?)
    } else {
        Ok(v.clone())
    }
}
#[path = "certificate.rs"]
mod certificate;
#[derive(Debug)]
struct Denied(String);
impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "上游明确拒绝 {}", self.0)
    }
}
impl std::error::Error for Denied {}
fn safe_code(v: &V) -> String {
    if let Some(n) = v.as_i64() {
        return n.to_string();
    }
    if let Some(s) = v.as_str() {
        let digits = s.rsplit('-').next().unwrap_or("");
        if !digits.is_empty()
            && digits.len() <= 6
            && digits.bytes().all(|b| b.is_ascii_digit())
            && (digits == s
                || ["cert", "site", "dns", "user", "package", "domain"]
                    .contains(&s.split('-').next().unwrap_or(""))
                    && s.matches('-').count() == 1)
        {
            return s.into();
        }
    }
    "业务拒绝".to_owned()
}
async fn decoded(r: reqwest::RequestBuilder) -> Result<V> {
    let response = r.send().await?;
    if response.status().is_client_error() {
        return Err(Denied(format!("HTTP {}", response.status().as_u16())).into());
    }
    anyhow::ensure!(response.status().is_success());
    let j: V = response.json().await?;
    if let Some(code) = j.get("code") {
        if code.is_i64() || code.as_str().is_some_and(|x| !x.is_empty()) {
            if code != 0 && code != "0" {
                return Err(Denied(safe_code(code)).into());
            }
        } else {
            return Err(conflict());
        }
    }
    Ok(j)
}
impl Adapter {
    pub(super) async fn network(cfg: V) -> Result<Self> {
        let live = cfg["provider"] == "cdnfly";
        let mut builder = reqwest::Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(8));
        if live {
            if cfg!(any(test, feature = "lab")) {
                return Err(bad("隔离环境禁止访问上游"));
            }
            for k in ["cdn_url", "dns_url"] {
                if k == "dns_url" && cfg["dns"] != "rainbow" {
                    continue;
                }
                let u = reqwest::Url::parse(st(&cfg, k))?;
                let name = u.domain().ok_or_else(conflict)?;
                let addrs = tokio::time::timeout(
                    Duration::from_secs(5),
                    tokio::net::lookup_host((name, 443)),
                )
                .await??
                .collect();
                builder = builder.resolve(name, connections::pin(addrs)?);
            }
        }
        Ok(Self {
            live,
            cfg,
            http: builder.build()?,
        })
    }
    fn relative(&self, entry: &str) -> Result<String> {
        let zone = st(&self.cfg, "zone_name");
        Ok(network::alias(&self.cfg, entry)
            .strip_suffix(&format!(".{zone}"))
            .ok_or_else(conflict)?
            .to_owned())
    }
    pub(super) async fn test_connection(&self) -> Result<()> {
        let c = &self.cfg;
        let reply = self
            .send(
                self.http
                    .get(format!(
                        "{}/v1/user-packages?id={}&page=1&limit=100",
                        st(c, "cdn_url"),
                        rid(&c["package"])?
                    ))
                    .header("api-key", st(c, "api_key"))
                    .header("api-secret", st(c, "api_secret")),
            )
            .await?;
        anyhow::ensure!(reply["data"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|r| r["id"] == c["package"]
                && r["uid"] == c["account"]
                && r["enable"] == 1
                && (self.shared() || r["cname_mode"] == "site"))));
        if self.shared() {
            self.shared_alias(&id("")[..12]).await?;
        }
        if c["dns"] == "rainbow" {
            self.dns("check", &[]).await?;
        }
        Ok(())
    }
    async fn send(&self, r: reqwest::RequestBuilder) -> Result<V> {
        let j = decoded(r).await?;
        anyhow::ensure!(j["code"] == 0 || j["code"] == "0");
        Ok(j)
    }
    async fn cdn(&self, method: Method, path: &str, data: Option<V>) -> Result<V> {
        let mut r = self
            .http
            .request(
                method,
                format!(
                    "{}/v1/sites{}",
                    st(&self.cfg, "cdn_url").trim_end_matches('/'),
                    path
                ),
            )
            .header("api-key", st(&self.cfg, "api_key"))
            .header("api-secret", st(&self.cfg, "api_secret"));
        if let Some(v) = data {
            r = r.json(&v)
        }
        Ok(self.send(r).await?["data"].take())
    }
    async fn dns(&self, op: &str, fields: &[(&str, &str)]) -> Result<V> {
        let zone = rid(&self.cfg["zone"])?.parse()?;
        self.record(zone, op, fields).await
    }
    async fn record(&self, zone: u64, op: &str, fields: &[(&str, &str)]) -> Result<V> {
        let uid = st(&self.cfg, "dns_uid");
        let ts = (now() / 1000).to_string();
        let sign = format!(
            "{:x}",
            md5::Md5::digest(format!("{}{}{}", uid, ts, st(&self.cfg, "dns_secret")))
        );
        let mut form = vec![("uid", uid), ("timestamp", &ts), ("sign", &sign)];
        form.extend_from_slice(fields);
        let expected = st(&self.cfg, "zone_name");
        let zone = zone.to_string();
        let base = st(&self.cfg, "dns_url").trim_end_matches('/');
        let req = self
            .http
            .post(format!("{base}/api/record/{op}/{zone}"))
            .form(&form);
        if op == "data" {
            let result = decoded(req).await?;
            checked_rows(&result)?;
            return Ok(result);
        }
        // Confirm exact zone ownership before mutations.
        let zone_info = self
            .send(
                self.http
                    .post(format!("{base}/api/domain/{zone}"))
                    .form(&form[..3]),
            )
            .await?;
        anyhow::ensure!(
            zone_info["data"]["name"] == expected && rid(&zone_info["data"]["id"])? == zone
        );
        if op == "check" {
            anyhow::ensure!(zone_info["data"]["recordLine"]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|r| r["id"] == self.cfg["line"])));
            return Ok(V::Null);
        }
        self.send(req).await
    }
    // A trusted operator supplies the current SAN certificate reference for the exact sorted set.
    pub(super) async fn confirmed(&self, s: &Site) -> Result<bool> {
        if !self.live {
            return Ok(true);
        }
        let cert = &self.cfg["certificates"][&s.entry];
        let id = rid(&cert["id"])?;
        anyhow::ensure!(st(cert, "domains") == s.wanted);
        certificate::checked_cert(self, &id, st(cert, "name"), &s.wanted).await
    }
    fn tls(&self, s: &Site) -> Result<V> {
        let cert = &self.cfg["certificates"][&s.entry];
        anyhow::ensure!(st(cert, "domains") == s.wanted);
        Ok(json!({"port":"443","cert":rid(&cert["id"])?.parse::<u64>()?}))
    }
    pub fn prepare(&self, s: &Site) -> Result<V> {
        if !self.live {
            return Ok(V::Null);
        }
        let mut data = self.base_site(s)?;
        data["https_listen"] = self.tls(s)?;
        Ok(data)
    }
    fn base_site(&self, s: &Site) -> Result<V> {
        let key = st(&self.cfg["origins"], &s.entry);
        anyhow::ensure!(
            key.len() == 64
                && key
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        Ok(
            json!({"domain":s.wanted,"enable":0,"user_package":rid(&self.cfg["package"])?.parse::<u64>()?,
 "backend":[{"addr":s.ip,"weight":1,"state":"up"}],"backend_host":"$host","backend_protocol":"https","backend_https_port":s.port,
 "http_listen":{"port":"80"},"proxy_cache":[],"proxy_ssl_verify":if self.cfg["verify_tls"]==true{1}else{0},
 "req_header":[{"name":"X-RustIDC-Origin","action":"add","allow_repeat":false,"value":key}]}),
        )
    }
}
impl Cdn for Adapter {
    async fn create(&self, s: &Site) -> Result<String> {
        if self.live {
            return rid(&self.cdn(Method::POST, "", Some(self.prepare(s)?)).await?);
        }
        let mut m = MOCK.lock().unwrap();
        m.creates += 1;
        let k = m.creates.to_string();
        m.sites.insert(
            k.clone(),
            Remote {
                verify_status: verify_status(&json!({})),
                domains: s.wanted.clone(),
                enabled: false,
                target: format!("{}.cdn.test", s.entry),
                synced: true,
                failed: false,
            },
        );
        anyhow::ensure!(!m.lose);
        Ok(k)
    }
    async fn reconcile(&self, s: &Site) -> Result<()> {
        if self.live {
            let _ = self
                .cdn(
                    Method::GET,
                    &format!(
                        "?limit=10&domain={}",
                        s.wanted.split_whitespace().next().ok_or_else(conflict)?
                    ),
                    None,
                )
                .await?;
        } else {
            MOCK.lock().unwrap().reconciles += 1
        }
        Ok(())
    }
    async fn read(&self, s: &Site) -> Result<Remote> {
        if !self.live {
            return MOCK
                .lock()
                .unwrap()
                .sites
                .get(&s.site)
                .cloned()
                .ok_or_else(conflict);
        }
        let data = self.cdn(Method::GET, &s.path()?, None).await?;
        anyhow::ensure!(
            rid(&data["id"])? == s.site
                && rid(&data["uid"])? == rid(&self.cfg["account"])?
                && rid(&data["user_package"])? == rid(&self.cfg["package"])?
        );
        let backend = object(&data["backend"])?;
        anyhow::ensure!(
            backend.as_array().is_some_and(|x| x.len() == 1)
                && backend[0]["addr"] == s.ip
                && rid(&data["backend_https_port"])? == s.port.to_string()
                && data["backend_host"] == "$host"
                && data["backend_protocol"] == "https"
        );
        let mut names = st(&data, "domain").split_whitespace().collect::<Vec<_>>();
        names.sort_unstable();
        let target = format!(
            "{}.{}",
            st(&data, "cname_hostname"),
            st(&data, "cname_domain").trim_end_matches('.')
        )
        .to_ascii_lowercase();
        anyhow::ensure!(
            target.ends_with(&format!(".{}", st(&self.cfg, "cname_suffix")))
                && valid(&target).is_ok()
        );
        let enabled = match data["enable"].as_i64() {
            Some(1) => true,
            Some(0) => false,
            _ => return Err(conflict()),
        };
        let domains = names.join(" ");
        if enabled && domains == s.wanted && !s.paused {
            let cert = object(&data["https_listen"])?;
            let bound = rid(&cert["cert"])?;
            anyhow::ensure!(
                bound == rid(&self.tls(s)?["cert"])? || self.cfg["previous_cert"] == bound
            );
        }
        Ok(Remote {
            verify_status: verify_status(&data),
            domains,
            enabled,
            target,
            synced: data["sync_state"] == "done",
            failed: data["sync_state"] == "failed",
        })
    }
    async fn update(&self, s: &Site, enable: bool, domains: bool) -> Result<()> {
        if self.live {
            if enable || domains {
                anyhow::ensure!(self.confirmed(s).await?);
            }
            let mut data = json!({"enable":enable as u8});
            if domains {
                data["domain"] = json!(s.wanted);
                data["https_listen"] = self.tls(s)?
            }
            self.cdn(Method::PUT, &s.path()?, Some(data)).await?;
        } else {
            let mut m = MOCK.lock().unwrap();
            let x = m.sites.get_mut(&s.site).ok_or_else(conflict)?;
            x.enabled = enable;
            if domains {
                x.domains = s.wanted.clone()
            }
        }
        Ok(())
    }
    async fn delete(&self, s: &Site) -> Result<()> {
        if self.live {
            self.cdn(Method::DELETE, &s.path()?, None).await?;
        } else {
            MOCK.lock()
                .unwrap()
                .sites
                .remove(&s.site)
                .ok_or_else(conflict)?;
        }
        Ok(())
    }
}
async fn dig(name: &str, kind: &str) -> Result<String> {
    let output = tokio::process::Command::new("/usr/bin/dig")
        .args(["+time=2", "+tries=1", "+short", name, kind])
        .kill_on_drop(true)
        .output()
        .await?;
    anyhow::ensure!(output.status.success());
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
pub(super) fn public_answer(answer: &str) -> bool {
    let addresses = answer
        .lines()
        .filter_map(|s| s.parse::<std::net::IpAddr>().ok())
        .map(|ip| std::net::SocketAddr::new(ip, 443))
        .collect();
    crate::connections::pin(addresses).is_ok()
}
#[derive(PartialEq, Eq, Debug)]
pub(super) enum Coverage {
    Full,
    Partial,
    Missing,
}
pub(super) fn coverage(ok: usize, total: usize) -> Coverage {
    if ok > 0 && ok == total {
        Coverage::Full
    } else if ok < total && ok > total / 2 {
        Coverage::Partial
    } else {
        Coverage::Missing
    }
}
pub(super) fn routed_response(status: u16, body: &[u8]) -> bool {
    let text = String::from_utf8_lossy(body).to_ascii_lowercase();
    (200..500).contains(&status)
        && status != 421
        && status != 429
        && ![
            "/_guard/",
            "slider_html",
            "domain not configured",
            "unknown host",
            "cdnfly default",
        ]
        .iter()
        .any(|needle| text.contains(needle))
}
async fn edge_ok(addr: std::net::SocketAddr, name: String, fingerprint: Vec<u8>) -> Result<()> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .tls_info(true)
        .redirect(reqwest::redirect::Policy::none())
        .resolve(&name, addr)
        .timeout(Duration::from_secs(5))
        .build()?;
    let mut res = client
        .get(format!("https://{name}/.well-known/rustidc-probe"))
        .send()
        .await?;
    let tls = res
        .extensions()
        .get::<reqwest::tls::TlsInfo>()
        .ok_or_else(conflict)?;
    anyhow::ensure!(tls.peer_certificate() == Some(fingerprint.as_slice()));
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await? {
        bytes.extend_from_slice(&chunk[..chunk.len().min(65536 - bytes.len())]);
        if bytes.len() == 65536 {
            break;
        }
    }
    anyhow::ensure!(routed_response(res.status().as_u16(), &bytes));
    Ok(())
}
impl Adapter {
    async fn edge_coverage(&self, s: &Site) -> Result<Coverage> {
        use std::{
            collections::BTreeSet,
            net::{IpAddr, SocketAddr},
        };
        use tokio_rustls::rustls::pki_types::{pem::PemObject, CertificateDer};
        let mut endpoints = BTreeSet::new();
        for line in dig(&format!("{}.", self.entry_target(s)), "A")
            .await?
            .lines()
        {
            if let Ok(ip) = line.parse::<IpAddr>() {
                endpoints.insert(connections::pin(vec![SocketAddr::new(ip, 443)])?);
            }
        }
        let total = endpoints.len();
        anyhow::ensure!((1..=32).contains(&total));
        let names = s
            .wanted
            .split_whitespace()
            .map(valid)
            .collect::<Result<Vec<_>>>()?;
        anyhow::ensure!(!names.is_empty());
        let cert = &self.cfg["certificates"][&s.entry];
        let id = rid(&cert["id"])?;
        let detail = certificate::cert(self, Method::GET, &format!("/{id}"), None).await?;
        certificate::matching(
            &detail,
            &id,
            &rid(&self.cfg["account"])?,
            st(cert, "name"),
            &s.wanted,
        )?;
        let leaf = CertificateDer::from_pem_slice(st(&detail, "cert").as_bytes())?;
        let mut probes = tokio::task::JoinSet::new();
        let mut ok = 0;
        for endpoint in endpoints {
            if probes.len() >= 4 && matches!(probes.join_next().await, Some(Ok(true))) {
                ok += 1;
            }
            let domains = names.clone();
            let fingerprint = leaf.as_ref().to_vec();
            probes.spawn(async move {
                for name in domains {
                    if edge_ok(endpoint, name, fingerprint.clone()).await.is_err() {
                        return false;
                    }
                }
                true
            });
        }
        while let Some(outcome) = probes.join_next().await {
            if matches!(outcome, Ok(true)) {
                ok += 1;
            }
        }
        Ok(coverage(ok, total))
    }
}
impl Dns for Adapter {
    fn shared(&self) -> bool {
        self.cfg["dns"] == "shared"
    }
    fn manual(&self) -> bool {
        self.cfg["dns"] == "manual"
    }
    async fn edges(&self, s: &Site) -> Coverage {
        if !self.live {
            return if MOCK.lock().unwrap().majority {
                Coverage::Partial
            } else {
                Coverage::Full
            };
        }
        tokio::time::timeout(Duration::from_secs(24), self.edge_coverage(s))
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or(Coverage::Missing)
    }
    async fn routed(&self, s: &Site) -> bool {
        if !self.live {
            return !MOCK.lock().unwrap().unreachable;
        }
        let name = format!("{}.", network::alias(&self.cfg, &s.entry));
        let target = format!("{}.", self.entry_target(s));
        let Ok((cname, addresses)) = tokio::try_join!(dig(&name, "CNAME"), dig(&target, "A"))
        else {
            return false;
        };
        cname.eq_ignore_ascii_case(&target) && public_answer(&addresses)
    }

    async fn verify(&self, name: &str, txt: &str, alias: &str) -> Result<()> {
        if self.live || network::direct(&self.cfg) {
            let challenge = format!("_rustidc.{name}.");
            let fqdn = format!("{name}.");
            let rr = if network::direct(&self.cfg) {
                if alias.contains(':') {
                    "AAAA"
                } else {
                    "A"
                }
            } else {
                "CNAME"
            };
            let (a, b) = tokio::try_join!(dig(&challenge, "TXT"), dig(&fqdn, rr))?;
            anyhow::ensure!(a == format!("\"{txt}\""));
            if rr == "CNAME" {
                anyhow::ensure!(b.eq_ignore_ascii_case(&format!("{alias}.")))
            } else {
                anyhow::ensure!(
                    b.parse::<std::net::IpAddr>()? == alias.parse::<std::net::IpAddr>()?
                )
            }
        } else {
            let pair = MOCK.lock().unwrap().answers.get(name).cloned();
            let pair = pair.or_else(|| {
                restricted("hosting-mock.json").ok().map(|j| {
                    (
                        st(&j[name], "txt").to_owned(),
                        st(&j[name], "alias").to_owned(),
                    )
                })
            });
            anyhow::ensure!(pair == Some((txt.into(), alias.into())))
        }
        Ok(())
    }
    async fn lookup(&self, s: &Site) -> Result<Option<String>> {
        if !self.live {
            let m = MOCK.lock().unwrap();
            return match m.records.get(&s.entry) {
                Some((id, target)) if target == &s.target => Ok(Some(id.clone())),
                None => Ok(None),
                _ => Err(conflict()),
            };
        }
        if self.shared() {
            self.shared_alias(&s.entry).await?;
            let site_name = format!("{}.", s.target);
            let fixed_name = format!("{}.", self.entry_target(s));
            let (site, fixed) = tokio::try_join!(dig(&site_name, "A"), dig(&fixed_name, "A"))?;
            if !same_destination(&s.target, &site, self.entry_target(s), &fixed)? {
                return Err(anyhow::anyhow!("alias_mismatch"));
            }
            return Ok(Some(format!("shared-{}", s.entry)));
        }
        if self.cfg["dns"] == "manual" {
            let got = dig(
                &format!("{}.", network::alias(&self.cfg, &s.entry)),
                "CNAME",
            )
            .await?;
            if got.is_empty() {
                return Ok(None);
            }
            anyhow::ensure!(got.trim_end_matches('.') == s.target);
            return Ok(Some(format!("manual-{}", s.entry)));
        }
        let name = self.relative(&s.entry)?;
        let data = self
            .dns("data", &[("subdomain", &name), ("limit", "100")])
            .await?;
        let rows = checked_rows(&data)?;
        if rows.is_empty() {
            return Ok(None);
        }
        let r = &rows[0];
        anyhow::ensure!(
            rows.len() == 1
                && r["Domain"] == self.cfg["zone_name"]
                && (r["Name"] == name || r["name"] == name)
                && (r["Type"] == "CNAME" || r["type"] == "CNAME")
                && [st(r, "Value"), st(r, "value")]
                    .iter()
                    .any(|v| v.trim_end_matches('.') == s.target)
        );
        let id = r
            .get("RecordId")
            .or_else(|| r.get("recordid"))
            .and_then(V::as_str)
            .ok_or_else(conflict)?;
        anyhow::ensure!(!id.is_empty() && id.len() <= 128);
        Ok(Some(id.into()))
    }
    async fn add(&self, s: &Site) -> Result<()> {
        anyhow::ensure!(!self.live || self.cfg["dns"] == "rainbow");
        if self.live {
            self.dns(
                "add",
                &[
                    ("name", &self.relative(&s.entry)?),
                    ("type", "CNAME"),
                    ("value", &s.target),
                    ("line", st(&self.cfg, "line")),
                    ("ttl", &self.cfg["ttl"].to_string()),
                ],
            )
            .await?;
        } else {
            MOCK.lock()
                .unwrap()
                .records
                .insert(s.entry.clone(), (id("D"), s.target.clone()));
        }
        Ok(())
    }
    async fn remove(&self, s: &Site) -> Result<()> {
        anyhow::ensure!(!self.live || self.cfg["dns"] == "rainbow");
        if self.live {
            self.dns("delete", &[("recordid", &s.dns)]).await?;
        } else {
            MOCK.lock().unwrap().records.remove(&s.entry);
        }
        Ok(())
    }
}

// Rainbow record lists use total/rows, while mutation responses use code.
pub(super) fn checked_rows(data: &V) -> Result<&Vec<V>> {
    let rows = data["rows"].as_array().ok_or_else(conflict)?;
    anyhow::ensure!(
        data.get("code").is_none_or(|v| v == 0)
            && data["total"].as_u64() == Some(rows.len() as u64)
    );
    Ok(rows)
}

impl Adapter {
    // Only retire custom objects this installation created, never operator references.
    pub(super) async fn cleanup(&self, t: &mut Tx<'_>, s: &Site) -> Result<&'static str> {
        let Some(row)=q("SELECT * FROM hosting_uploads WHERE entry=? AND state NOT IN ('shared','deleted') LIMIT 1 FOR UPDATE").bind(&s.entry).fetch_optional(&mut **t).await? else{return Ok("done")};
        anyhow::ensure!(self.live && field(&row, "state") == "registered");
        let id = rid(&json!(field(&row, "cert_id")))?;
        let name = field(&row, "name");
        let domains = field(&row, "domains");
        let fp = field(&row, "fingerprint");
        let meta = certificate::cert(self, Method::GET, &format!("/{id}"), None).await?;
        certificate::matching(&meta, &id, &rid(&self.cfg["account"])?, name, domains)?;
        anyhow::ensure!(
            meta["type"] == "custom" && certificate::fingerprint(st(&meta, "cert"))? == fp
        );
        let mut shared = self.cfg["certificates"]
            .as_object()
            .ok_or_else(conflict)?
            .iter()
            .any(|(entry, c)| {
                entry != &s.entry && rid(&c["id"]).as_deref().ok() == Some(id.as_str())
            });
        let mut seen = std::collections::BTreeSet::new();
        let mut expected = None;
        for page in 1..=1000 {
            let j = self
                .send(
                    self.http
                        .get(format!(
                            "{}/v1/sites?page={page}&limit=100",
                            st(&self.cfg, "cdn_url")
                        ))
                        .header("api-key", st(&self.cfg, "api_key"))
                        .header("api-secret", st(&self.cfg, "api_secret")),
                )
                .await?;
            let count = j["count"].as_u64().ok_or_else(conflict)?;
            anyhow::ensure!(*expected.get_or_insert(count) == count);
            let sites = j["data"].as_array().ok_or_else(conflict)?;
            anyhow::ensure!(count == 0 || !sites.is_empty());
            for site in sites {
                anyhow::ensure!(seen.insert(rid(&site["id"])?));
                let listen = object(site.get("https_listen").ok_or_else(conflict)?)?;
                if rid(&listen["cert"]).ok().as_deref() == Some(id.as_str()) {
                    shared = true
                }
            }
            if seen.len() as u64 == count {
                break;
            }
        }
        anyhow::ensure!(expected == Some(seen.len() as u64));
        if !shared {
            certificate::cert(self, Method::DELETE, &format!("/{id}"), None).await?;
        }
        q("UPDATE hosting_uploads SET state=? WHERE entry=? AND fingerprint=?")
            .bind(if shared { "shared" } else { "deleted" })
            .bind(&s.entry)
            .bind(fp)
            .execute(&mut **t)
            .await?;
        Ok("cleanup")
    }
}

impl Adapter {
    fn entry_target<'a>(&'a self, s: &'a Site) -> &'a str {
        if self.shared() {
            st(&self.cfg, "shared_target")
        } else {
            &s.target
        }
    }
    async fn shared_alias(&self, entry: &str) -> Result<()> {
        let alias = format!("{}.", network::alias(&self.cfg, entry));
        let target = format!("{}.", st(&self.cfg, "shared_target"));
        let (record, answer) = tokio::try_join!(dig(&alias, "CNAME"), dig(&target, "A"))?;
        anyhow::ensure!(record.eq_ignore_ascii_case(&target) && public_answer(&answer));
        Ok(())
    }
}
fn same_destination(left: &str, a: &str, right: &str, b: &str) -> Result<bool> {
    fn parse(
        start: &str,
        answer: &str,
    ) -> Result<(String, std::collections::BTreeSet<std::net::Ipv4Addr>)> {
        let mut last = valid(start)?;
        let mut set = std::collections::BTreeSet::new();
        for l in answer.lines() {
            if let Ok(ip) = l.parse::<std::net::Ipv4Addr>() {
                connections::pin(vec![(ip, 443).into()])?;
                set.insert(ip);
            } else {
                anyhow::ensure!(set.is_empty());
                last = valid(l)?;
            }
        }
        anyhow::ensure!(!set.is_empty());
        Ok((last, set))
    }
    let x = parse(left, a)?;
    let y = parse(right, b)?;
    Ok(x.0 == y.0 || x.1 == y.1)
}
#[test]
fn shared_route_identity() {
    assert!(same_destination(
        "a.example.net",
        "pool.example.net.\n8.8.8.8",
        "pool.example.net",
        "1.1.1.1"
    )
    .unwrap());
    assert!(!same_destination("a.example.net", "8.8.8.8", "b.example.net", "1.1.1.1").unwrap());
    assert!(same_destination("a.example.net", "127.0.0.1", "b.example.net", "1.1.1.1").is_err());
}

pub(super) async fn validate_upload(pem: &str, key: &str, domains: &str) -> Result<String> {
    certificate::validate_upload(pem, key, domains).await
}
impl Adapter {
    pub(super) async fn upload(
        &self,
        name: &str,
        pem: &str,
        key: &str,
        domains: &str,
        fp: &str,
    ) -> Result<u64> {
        anyhow::ensure!(self.live && self.cfg["write_enabled"] == true);
        let result = certificate::cert(
            self,
            Method::POST,
            "",
            Some(json!({"type":"custom","name":name,"cert":pem,"key":key})),
        )
        .await?;
        let id = rid(&result)
            .or_else(|_| rid(&result["id"]))
            .or_else(|_| rid(&result["cert_id"]))?;
        let detail = certificate::cert(self, Method::GET, &format!("/{id}"), None).await?;
        certificate::matching(&detail, &id, &rid(&self.cfg["account"])?, name, domains)?;
        anyhow::ensure!(
            detail["type"] == "custom" && certificate::fingerprint(st(&detail, "cert"))? == fp
        );
        Ok(id.parse()?)
    }
}

impl Adapter {
    pub(super) async fn inspect(&self, s: &mut Site) -> Result<String> {
        let remote = self.read(s).await?;
        s.verify_status = Some(remote.verify_status);
        anyhow::ensure!(remote.domains == s.applied && remote.target == s.target && remote.enabled);
        let c = &self.cfg["certificates"][&s.entry];
        let cid = rid(&c["id"])?;
        let detail = certificate::cert(self, Method::GET, &format!("/{cid}"), None).await?;
        certificate::matching(
            &detail,
            &cid,
            &rid(&self.cfg["account"])?,
            st(c, "name"),
            &s.wanted,
        )?;
        let pem = st(&detail, "cert");
        let mut issues = Vec::new();
        if !remote.synced {
            issues.push("上游同步异常".to_string())
        }
        if !self.routed(s).await {
            issues.push("入口解析异常".into())
        }
        if self.shared() && self.lookup(s).await.is_err() {
            issues.push("共用入口与本站解析需核对".into())
        }
        if !self.confirmed(s).await.unwrap_or(false) {
            issues.push("证书归属、公信链或指纹异常".into())
        }
        for k in ["urgent_days", "warn_days"] {
            let days = num(&self.cfg, k);
            if certificate::expiry(pem, days).await? {
                issues.push(format!("证书将在 {days} 天内到期或已过期"));
                break;
            }
        }
        if self.edges(s).await != Coverage::Full {
            issues.push("节点证书或响应不一致".into())
        }
        Ok(if issues.is_empty() {
            "正常".into()
        } else {
            issues.join("，")
        })
    }
}
