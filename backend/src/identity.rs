use super::*;

mod alipay;

type Task<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = Result<T>> + Send + 'a>>;

type Credential = (reqwest::Url, String);

struct Plugin {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    consent: &'static str,
    credential: fn() -> Result<Credential>,
    begin: for<'a> fn(&'a Credential, &'a str, &'a str) -> Task<'a, (String, Option<String>)>,
    poll: for<'a> fn(&'a Credential, &'a str) -> Task<'a, &'static str>,
}

const PLUGINS: &[Plugin] = &[alipay::PLUGIN];
// Attempts created before migration 019 all used Alipay.
const LEGACY: &str = "alipay";

fn select<'a>(plugins: &'a [Plugin], v: &V) -> Result<&'a Plugin> {
    let requested = match v.get("method").or_else(||v.get("provider")) {
        None => LEGACY,
        Some(V::String(id)) => id.as_str(),
        _ => return Err(bad("请选择实名认证方式")),
    };
    plugins.iter().find(|p| p.id == requested).ok_or_else(|| bad("不支持此实名认证方式"))
}

fn available(plugins: &[Plugin]) -> Vec<V> {
    plugins.iter().filter(|p| (p.credential)().is_ok()).map(|p| {
        json!({"id":p.id,"name":p.name,"description":p.description,"consent":p.consent})
    }).collect()
}

fn preview(name: &str, card: &str) -> (String, String) {
    // Inputs already passed details(), including the 18-byte ASCII card check.
    let count = name.chars().count();
    let masked = if count < 2 { "*".to_owned() } else {
        format!("{}{}", name.chars().next().unwrap(), "*".repeat(count-1))
    };
    (masked, format!("{}***********{}", &card[..3], &card[14..]))
}

const WINDOW: i64 = 30 * 60_000;

fn unavailable() -> anyhow::Error {
    fail(503, "IDENTITY_OFFLINE", "实名认证暂未开放")
}

pub fn enabled() -> bool { PLUGINS.iter().any(|p| (p.credential)().is_ok()) }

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

fn limited() -> anyhow::Error {
    fail(429, "IDENTITY_LIMIT", "每分钟可发起一次，24小时最多5次，请稍后再试")
}

pub async fn status(s: &App, uid: &str) -> Result<V> {
    status_with(s, uid, PLUGINS).await
}

async fn status_with(s: &App, uid: &str, plugins: &[Plugin]) -> Result<V> {
    let row = q("SELECT a.id,a.state,a.consent_at,a.verified_at,p.provider,p.masked_name,p.masked_id_card
        FROM identity_attempts a LEFT JOIN identity_preview p ON p.attempt_id=a.id
        WHERE a.uid=? ORDER BY a.consent_at DESC LIMIT 1")
        .bind(uid).fetch_optional(&s.db).await?;
    let providers = available(plugins);
    let enabled = !providers.is_empty();
    let default_provider = providers.first().map(|p| st(p, "id"));
    let Some(row) = row else {
        return Ok(json!({"enabled":enabled,"status":"none","providers":providers,
            "provider":default_provider,"maskedName":null,"maskedIdCard":null}));
    };
    let created: i64 = row.get("consent_at");
    let state: String = row.get("state");
    let state = match state.as_str() {
        "starting" if now() >= created + 45_000 => "failed",
        "pending" if now() >= created + WINDOW => "expired",
        other => other,
    };
    let bound = row.get::<Option<String>,_>("provider");
    let provider = match state {
        "starting" | "pending" => Some(bound.as_deref().unwrap_or(LEGACY)),
        _ => default_provider,
    };
    let visible = |key: &str| if state == "passed" { row.get::<Option<String>,_>(key) } else { None };
    let reverify=if state=="passed"{let mut t=s.db.begin().await?;rain::trial::legacy(&mut t,uid).await.unwrap_or(false)}else{false};
    Ok(json!({"providers":providers,"provider":provider,
        "reverify":reverify,"maskedName":visible("masked_name"),"maskedIdCard":visible("masked_id_card"),
        "enabled":enabled,"status":state,"id":row.get::<String,_>("id"),
        "verifiedAt":row.get::<Option<i64>,_>("verified_at"),"expiresAt":created + WINDOW}))
}

pub async fn start(s: &App, uid: &str, v: &V, key: &str) -> Result<V> {
    start_with(s, uid, v, key, PLUGINS).await
}

async fn start_with(s: &App, uid: &str, v: &V, key: &str, plugins: &[Plugin]) -> Result<V> {
    // Reserve under the account lock before external I/O, including failed attempts.
    let mut tx = s.db.begin().await?;
    enterprise_kyc::lock_available(&mut tx, uid).await?;
    let plugin = select(plugins, v)?;
    let (name, card) = details(v)?;
    let (masked_name, masked_card) = preview(name, &card);
    let rid = id("I");
    let api = (plugin.credential)()?;
    let at = now();
    let rows = q("SELECT state,consent_at FROM identity_attempts WHERE uid=? ORDER BY consent_at DESC LIMIT 5 FOR UPDATE")
        .bind(uid).fetch_all(&mut *tx).await?;
    if let Some(last) = rows.first() {
        if last.get::<String,_>("state") == "passed" && !(v["reverify"]==true && rain::trial::legacy(&mut tx,uid).await?) {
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
        .bind(&rid).bind(uid).bind(hash(key)).bind(hash(&api.1)).bind(at).execute(&mut *tx).await?;
    rain::trial::personal(&mut tx,uid,&rid,&card).await?;
    q("INSERT INTO identity_preview(attempt_id,provider,masked_name,masked_id_card) VALUES(?,?,?,?)")
        .bind(&rid).bind(plugin.id).bind(masked_name).bind(masked_card).execute(&mut *tx).await?;
    tx.commit().await?;

    let result = (plugin.begin)(&api, name, &card).await;
    let (reference, url) = match result {
        Ok(pair) => pair,
        Err(err) => {
            q("UPDATE identity_attempts SET state='failed' WHERE id=? AND state='starting'")
                .bind(&rid).execute(&s.db).await?;
            return Err(err);
        }
    };
    let mut tx = s.db.begin().await?;
    enterprise_kyc::lock_available(&mut tx, uid).await?;
    // Retain the old uniqueness domain for Alipay. Other channels may issue identical IDs.
    let evidence_hash = if plugin.id == LEGACY { hash(&reference) }
        else { hash(format!("{}\0{}", plugin.id, reference)) };
    let saved = q("UPDATE identity_attempts SET state='pending',verify_id=?,verify_hash=? WHERE id=? AND uid=? AND state='starting' AND consent_at>?")
        .bind(reference.as_bytes()).bind(evidence_hash).bind(&rid).bind(uid).bind(now()-45_000)
        .execute(&mut *tx).await?;
    if saved.rows_affected() != 1 {
        return Err(conflict());
    }
    tx.commit().await?;
    Ok(json!({"enabled":true,"provider":plugin.id,"id":rid,"status":"pending","authUrl":url,"expiresAt":at+WINDOW}))
}

pub async fn query(s: &App, uid: &str, v: &V) -> Result<V> {
    query_with(s, uid, v, PLUGINS).await
}

async fn query_with(s: &App, uid: &str, v: &V, plugins: &[Plugin]) -> Result<V> {
    let rid = field(v, "id", 33)?;
    // Dispatch by the immutable reservation, never a caller-supplied channel.
    let mut tx = s.db.begin().await?;
    enterprise_kyc::lock_available(&mut tx, uid).await?;
    let provider: Option<String> = scalar("SELECT COALESCE(p.provider,?) FROM identity_attempts a
        LEFT JOIN identity_preview p ON p.attempt_id=a.id
        WHERE a.id=? AND a.uid=? AND a.state='pending' FOR UPDATE")
        .bind(LEGACY).bind(rid).bind(uid).fetch_optional(&mut *tx).await?;
    let Some(provider) = provider else {
        tx.commit().await?;
        return status_with(s, uid, plugins).await;
    };
    let plugin = plugins.iter().find(|p| p.id == provider).ok_or_else(unavailable)?;
    let api = (plugin.credential)()?;
    let at = now();
    // Only the owner can lease the current pending attempt. A lease also fences late responses.
    let lease = at + 25_000;
    let claimed = q("UPDATE identity_attempts SET next_query=? WHERE uid=? AND id=? AND state='pending' AND next_query<=? AND consent_at>? AND provider_hash=?")
        .bind(lease).bind(uid).bind(rid).bind(at).bind(at-WINDOW).bind(hash(&api.1))
        .execute(&mut *tx).await?;
    tx.commit().await?;
    if claimed.rows_affected() == 0 {
        let current = status_with(s, uid, plugins).await?;
        if st(&current,"id") == rid && current["status"] == "pending" {
            return Err(fail(429,"IDENTITY_WAIT","请稍后再查询认证结果"));
        }
        return Ok(current);
    }
    let bytes: Option<Vec<u8>> = scalar("SELECT verify_id FROM identity_attempts WHERE id=? AND uid=? AND next_query=? AND state='pending'")
        .bind(rid).bind(uid).bind(lease).fetch_optional(&s.db).await?;
    let reference = String::from_utf8(bytes.ok_or_else(conflict)?).map_err(|_| upstream())?;
    let state = (plugin.poll)(&api, &reference).await?;
    let mut tx = s.db.begin().await?;
    enterprise_kyc::lock_available(&mut tx, uid).await?;
    let done = now();
    q("UPDATE identity_attempts SET state=?,next_query=?,verified_at=?,verify_id=IF(?='pending',verify_id,NULL) WHERE uid=? AND id=? AND state='pending' AND next_query=? AND consent_at>?")
        .bind(state).bind(done+8_000).bind((state=="passed").then_some(done)).bind(state)
        .bind(uid).bind(rid).bind(lease).bind(done-WINDOW).execute(&mut *tx).await?;
    tx.commit().await?;
    status_with(s, uid, plugins).await
}

#[cfg(test)]
mod checks;

#[cfg(test)]
mod tests {
    use super::*;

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
