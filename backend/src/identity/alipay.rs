use super::*;


pub(super) const PLUGIN: Plugin = Plugin {
    id: "alipay",
    name: "支付宝认证",
    description: "使用支付宝扫码完成人脸核验",
    consent: "我确认使用本人资料，同意将姓名和身份证号提交给本站配置的实名认证服务及支付宝，仅用于本次核验。本站只保存脱敏预览，不保存姓名和身份证号原文。",
    credential,
    begin: |api, name, card| Box::pin(async move {
        let data = request(api,&[("action","getAuthUrl"),("apikey",&api.1),("user_name",name),("cert_no",card)]).await?;
        let reference = evidence(&data)?;
        let url = auth_url(&data)?;
        // Never persist an upstream identifier that echoes submitted fields.
        if [reference.as_str(), url].iter().any(|value| value.contains(card) || value.contains(name)) {
            return Err(upstream());
        }
        Ok((reference, Some(url.to_owned())))
    }),
    poll: |api, reference| Box::pin(async move {
        let data = request(api,&[("action","query"),("apikey",&api.1),("verify_id",reference)]).await?;
        verdict(&data, reference)
    }),
};

fn credential() -> Result<Credential> {
    let raw = secret("identity.json").ok_or_else(unavailable)?;
    let v: V = serde_json::from_str(&raw).map_err(|_| unavailable())?;
    let key = st(&v, "apikey").trim();
    if v["enabled"] != true || key.is_empty() || key.len() > 512
        || key.chars().any(char::is_control)
    {
        return Err(unavailable());
    }
    Ok((endpoints::endpoint(st(&v,"baseUrl")).map_err(|_|unavailable())?,key.into()))
}

fn code(v: &V, number: i64) -> bool {
    v.as_i64() == Some(number) || v.as_str().is_some_and(|s| s == number.to_string())
}

// This provider requires GET. Never log the URL, raw error, response or submitted fields.
async fn request(api: &Credential, params: &[(&str, &str)]) -> Result<V> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .build().map_err(|_| upstream())?;
    let mut res = client.get(api.0.clone()).query(params)
        .header(header::CACHE_CONTROL, "no-store")
        .send().await.map_err(|_| upstream())?;
    if res.status() != StatusCode::OK {
        return Err(upstream());
    }
    let mut buf = Vec::new();
    while let Some(bytes) = res.chunk().await.map_err(|_| upstream())? {
        if buf.len() + bytes.len() > 65536 {
            return Err(upstream());
        }
        buf.extend_from_slice(&bytes);
    }
    let mut body: V = serde_json::from_slice(&buf).map_err(|_| upstream())?;
    if !code(&body["code"], 200) || !body["data"].is_object() {
        return Err(upstream());
    }
    Ok(body["data"].take())
}

fn evidence(data: &V) -> Result<String> {
    let value = match &data["verify_id"] {
        V::String(s) => s.clone(),
        V::Number(n) if n.is_u64() => n.to_string(),
        _ => return Err(upstream()),
    };
    if value.is_empty() || value.len() > 256 || !value.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(upstream());
    }
    Ok(value)
}

fn auth_url(data: &V) -> Result<&str> {
    let raw = [st(data, "auth_url"), st(data, "authurl")]
        .into_iter().find(|s| !s.is_empty()).ok_or_else(upstream)?;
    let url = reqwest::Url::parse(raw).map_err(|_| upstream())?;
    if raw.len() > 4096 || raw.chars().any(char::is_control)
        || url.scheme() != "https" || url.port().is_some()
        || !url.username().is_empty() || url.password().is_some()
        || !url.host_str().is_some_and(|h| h == "alipay.com" || h.ends_with(".alipay.com"))
    {
        return Err(upstream());
    }
    Ok(raw)
}

fn verdict(data: &V, expected: &str) -> Result<&'static str> {
    if data.get("verify_id").is_some() && evidence(data)? != expected {
        return Err(upstream());
    }
    let c = &data["code"];
    if code(c, 0) {
        Ok("passed")
    } else if code(c, 1) {
        Ok("rejected")
    } else if c.is_i64() || c.as_str().is_some_and(|s| !s.is_empty()) {
        Ok("pending")
    } else {
        Err(upstream())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fail_closed() {
        for value in [V::Null,json!(false),json!("00"),json!(0.0),json!({"code":0})] {
            assert_ne!(verdict(&json!({"code":value}),"A").ok(),Some("passed"));
        }
        assert!(verdict(&json!({"code":0,"verify_id":"B"}),"A").is_err());
        assert_eq!(verdict(&json!({"code":"0","verify_id":"A"}),"A").unwrap(),"passed");
        assert_eq!(verdict(&json!({"code":1}),"A").unwrap(),"rejected");
        assert_eq!(verdict(&json!({"code":2}),"A").unwrap(),"pending");
    }

    #[test]
    fn trusted_destination_only() {
        for url in ["https://alipay.com.evil.example","http://m.alipay.com",
            "https://alipay.com@evil.example","javascript:alert(1)","https://evilalipay.com"] {
            assert!(auth_url(&json!({"auth_url":url})).is_err());
        }
        assert!(auth_url(&json!({"authurl":"https://m.alipay.com/a"})).is_ok());
    }

}
