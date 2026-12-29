use super::*;

const WINDOW: i64 = 30 * 60_000;

fn unavailable() -> anyhow::Error {
    fail(503, "IDENTITY_OFFLINE", "实名认证暂未开放")
}

pub fn enabled() -> bool { credential().is_ok() }

fn credential() -> Result<(reqwest::Url, String)> {
    let raw = secret("identity.json").ok_or_else(unavailable)?;
    let v: V = serde_json::from_str(&raw).map_err(|_| unavailable())?;
    let key = st(&v, "apikey").trim();
    if v["enabled"] != true || key.is_empty() || key.len() > 512
        || key.chars().any(char::is_control)
    {
        return Err(unavailable());
    }
    Ok((endpoints::endpoint(st(&v,"baseUrl")).map_err(|_| unavailable())?,key.into()))
}

fn details(v: &V) -> Result<(&str, String)> {
    if v["consent"] != true {
        return Err(bad("请确认使用本人资料并同意实名认证"));
    }
    let name = field(v, "realName", 64)?;
    if !name.chars().any(char::is_alphabetic)
        || !name.chars().all(|c| c.is_alphabetic() || " ·•-'".contains(c))
    {
        return Err(bad("请填写证件上的姓名"));
    }
    let card = field(v, "idCard", 18)?.to_ascii_uppercase();
    let weights = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    let bytes = card.as_bytes();
    if bytes.len() != 18 || !bytes[..17].iter().all(u8::is_ascii_digit)
        || chrono::NaiveDate::parse_from_str(&card[6..14], "%Y%m%d")
            .map_or(true, |birth| birth > chrono::Utc::now().date_naive())
        || bytes[17] != b"10X98765432"[bytes.iter().zip(weights)
            .map(|(d, w)| (d - b'0') as usize * w).sum::<usize>() % 11]
    {
        return Err(bad("请核对18位居民身份证号码"));
    }
    Ok((name, card))
}

fn code(v: &V, number: i64) -> bool {
    v.as_i64() == Some(number) || v.as_str().is_some_and(|s| s == number.to_string())
}

// This provider requires GET. Never log the URL, raw error, response or submitted fields.
async fn request(endpoint:reqwest::Url, params: &[(&str, &str)]) -> Result<V> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .build().map_err(|_| upstream())?;
    let mut res = client.get(endpoint).query(params)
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

fn limited() -> anyhow::Error {
    fail(429, "IDENTITY_LIMIT", "每分钟可发起一次，24小时最多5次，请稍后再试")
}

pub async fn status(s: &App, uid: &str) -> Result<V> {
    let row = q("SELECT id,state,consent_at,verified_at FROM identity_attempts WHERE uid=? ORDER BY consent_at DESC LIMIT 1")
        .bind(uid).fetch_optional(&s.db).await?;
    let enabled = credential().is_ok();
    let Some(row) = row else {
        return Ok(json!({"enabled":enabled,"status":"none"}));
    };
    let created: i64 = row.get("consent_at");
    let state: String = row.get("state");
    let state = match state.as_str() {
        "starting" if now() >= created + 45_000 => "failed",
        "pending" if now() >= created + WINDOW => "expired",
        other => other,
    };
    Ok(json!({"enabled":enabled,"status":state,"id":row.get::<String,_>("id"),
        "verifiedAt":row.get::<Option<i64>,_>("verified_at"),"expiresAt":created + WINDOW}))
}

pub async fn start(s: &App, uid: &str, v: &V, key: &str) -> Result<V> {
    let (name, card) = details(v)?;
    let (endpoint,api) = credential()?;
    let rid = id("I");
    // Reserve under the account lock before external I/O, including failed attempts.
    let mut tx = s.db.begin().await?;
    q("SELECT id FROM users WHERE id=? FOR UPDATE").bind(uid).fetch_one(&mut *tx).await?;
    let at = now();
    let rows = q("SELECT state,consent_at FROM identity_attempts WHERE uid=? ORDER BY consent_at DESC LIMIT 5 FOR UPDATE")
        .bind(uid).fetch_all(&mut *tx).await?;
    if let Some(last) = rows.first() {
        if last.get::<String,_>("state") == "passed" {
            return Err(fail(409, "IDENTITY_DONE", "当前账号已通过实名认证"));
        }
        if last.get::<i64,_>("consent_at") > at - 60_000
            || rows.get(4).is_some_and(|r| r.get::<i64,_>("consent_at") > at - 86_400_000)
        {
            return Err(limited());
        }
    }
    q("UPDATE identity_attempts SET state='superseded',verify_id=NULL WHERE uid=? AND state IN ('starting','pending')")
        .bind(uid).execute(&mut *tx).await?;
    q("INSERT INTO identity_attempts(id,uid,request_hash,provider_hash,consent_at,state) VALUES(?,?,?,?,?,'starting')")
        .bind(&rid).bind(uid).bind(hash(key)).bind(hash(&api)).bind(at).execute(&mut *tx).await?;
    tx.commit().await?;

    let result = request(endpoint,&[("action","getAuthUrl"),("apikey",&api),("user_name",name),("cert_no",&card)])
        .await.and_then(|data| Ok((evidence(&data)?, auth_url(&data)?.to_owned())));
    let (reference, url) = match result {
        Ok(pair) => pair,
        Err(err) => {
            q("UPDATE identity_attempts SET state='failed' WHERE id=? AND state='starting'")
                .bind(&rid).execute(&s.db).await?;
            return Err(err);
        }
    };
    let saved = q("UPDATE identity_attempts SET state='pending',verify_id=?,verify_hash=? WHERE id=? AND uid=? AND state='starting' AND consent_at>?")
        .bind(reference.as_bytes()).bind(hash(&reference)).bind(&rid).bind(uid).bind(now()-45_000)
        .execute(&s.db).await?;
    if saved.rows_affected() != 1 {
        return Err(conflict());
    }
    Ok(json!({"enabled":true,"id":rid,"status":"pending","authUrl":url,"expiresAt":at+WINDOW}))
}

pub async fn query(s: &App, uid: &str, v: &V) -> Result<V> {
    let rid = field(v, "id", 33)?;
    let (endpoint,api) = credential()?;
    let at = now();
    // Only the owner can lease the current pending attempt. A lease also fences late responses.
    let lease = at + 25_000;
    let claimed = q("UPDATE identity_attempts SET next_query=? WHERE uid=? AND id=? AND state='pending' AND next_query<=? AND consent_at>? AND provider_hash=?")
        .bind(lease).bind(uid).bind(rid).bind(at).bind(at-WINDOW).bind(hash(&api))
        .execute(&s.db).await?;
    if claimed.rows_affected() == 0 {
        let current = status(s, uid).await?;
        if st(&current,"id") == rid && current["status"] == "pending" {
            return Err(fail(429,"IDENTITY_WAIT","请稍后再查询认证结果"));
        }
        return Ok(current);
    }
    let bytes: Option<Vec<u8>> = scalar("SELECT verify_id FROM identity_attempts WHERE id=? AND uid=? AND next_query=? AND state='pending'")
        .bind(rid).bind(uid).bind(lease).fetch_optional(&s.db).await?;
    let reference = String::from_utf8(bytes.ok_or_else(conflict)?).map_err(|_| upstream())?;
    let data = request(endpoint,&[("action","query"),("apikey",&api),("verify_id",&reference)]).await?;
    let state = verdict(&data, &reference)?;
    let done = now();
    q("UPDATE identity_attempts SET state=?,next_query=?,verified_at=?,verify_id=IF(?='pending',verify_id,NULL) WHERE uid=? AND id=? AND state='pending' AND next_query=? AND consent_at>?")
        .bind(state).bind(done+8_000).bind((state=="passed").then_some(done)).bind(state)
        .bind(uid).bind(rid).bind(lease).bind(done-WINDOW).execute(&s.db).await?;
    status(s, uid).await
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

    #[test]
    fn validate_before_request() {
        let mut v = json!({"realName":"测试","idCard":"000000200001010005"});
        assert!(details(&v).is_err());
        v["consent"] = json!(true);
        assert!(details(&v).is_ok());
        v["idCard"] = json!("000000200001010006");
        assert!(details(&v).is_err());
        v["idCard"] = json!("000000200013010000");
        assert!(details(&v).is_err());
        v["idCard"] = json!("00000020000101000中");
        assert!(details(&v).is_err());
    }
}
