// Only operator-owned files define service addresses. A proxy Host header or a
// customer's order must never change where credentials or callbacks are sent.
use super::*;
use std::sync::OnceLock;
static SITE: OnceLock<String> = OnceLock::new();

pub fn endpoint(value: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(value).context("invalid HTTPS endpoint")?;
    anyhow::ensure!(
        url.scheme() == "https" && url.host_str().is_some() && url.username().is_empty()
            && url.password().is_none() && url.query().is_none() && url.fragment().is_none(),
        "expected HTTPS without credentials, query or fragment"
    );
    Ok(url)
}

pub fn origin(value: &str) -> Result<String> {
    let url = endpoint(value)?;
    let base = url.origin().ascii_serialization();
    anyhow::ensure!(value == base || value == format!("{base}/"), "expected a canonical HTTPS origin");
    Ok(base)
}

pub fn init(port: u16) -> Result<String> {
    let site = if cfg!(feature="lab") {
        format!("http://127.0.0.1:{port}")
    } else {
        origin(&secret("site.origin").context("missing site.origin")?).context("invalid site.origin")?
    };
    SITE.set(site.clone()).map_err(|_| anyhow::anyhow!("duplicate site origin"))?;
    Ok(site)
}

pub fn site() -> Result<&'static str> {
    if cfg!(test) { return Ok("https://idc.example.invalid"); }
    SITE.get().map(String::as_str).context("missing site origin")
}

pub fn same_site(h: &HeaderMap, site: &str) -> bool {
    (!h.contains_key("origin") || header_value(h, "origin") == site)
        && header_value(h, "sec-fetch-site") != "cross-site"
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_only_session_and_origin_check() {
        for site in ["https://first.example", "https://second.example:8443"] {
            let mut h = HeaderMap::new();
            h.insert("origin", site.parse().unwrap());
            assert!(same_site(&h,site));
            assert!(!same_site(&h,"https://other.example"));
            h.insert("sec-fetch-site","cross-site".parse().unwrap());
            assert!(!same_site(&h,site));
            let mut response = StatusCode::OK.into_response();
            auth::set_session(&mut response,"fixture").unwrap();
            let cookie=response.headers()[header::SET_COOKIE].to_str().unwrap();
            assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"));
            assert_eq!(cookie.contains("; Secure"),!cfg!(feature="lab"));
            assert!(!cookie.to_ascii_lowercase().contains("domain="));
        }
    }
    #[test]
    fn operator_origins() {
        assert_eq!(origin("https://shop.example:8443/").unwrap(),"https://shop.example:8443");
        assert!(endpoint("https://shop.example/api/").is_ok());
        for v in ["http://shop.example","https://guest@shop.example","https://shop.example/a",
                  "https://shop.example/?x","https://shop.example/#port","//shop.example"] {
            assert!(origin(v).is_err());
        }
    }
}
