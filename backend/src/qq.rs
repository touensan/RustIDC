use super::*;
use axum::{extract::Path, response::Redirect};
use serde::Deserialize;

const COOKIE: &str = "__Host-rustidc_qq";
const TTL: i64 = 300_000;

#[derive(Deserialize)]
struct Config {
    enabled: bool,
    gateway: String,
    appid: String,
    appkey: String,
}
fn config() -> Option<Config> {
    let c: Config = serde_json::from_str(&secret("qq.json")?).ok()?;
    (c.enabled
        && endpoints::endpoint(&c.gateway).is_ok()
        && !cfg!(feature = "lab")
        && !c.appid.is_empty()
        && c.appid.bytes().all(|n| n.is_ascii_digit())
        && c.appkey.len() >= 16)
        .then_some(c)
}
pub(super) fn expired() -> anyhow::Error {
    fail(409, "QQ_EXPIRED", "QQ 授权已失效，请重新授权")
}
fn unavailable() -> anyhow::Error {
    fail(
        503,
        "QQ_UNAVAILABLE",
        "QQ 登录暂时不可用，请稍后重试或使用邮箱登录",
    )
}
fn proof(h: &HeaderMap, nonce: &str, app: &str) -> String {
    let raw = header_value(h, "cookie")
        .split(';')
        .filter_map(|s| s.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v)
        .unwrap_or("");
    hash(format!("qq:{app}:{nonce}:{}:{raw}", auth::token(h)))
}
fn set_cookie(r: &mut Response, raw: &str) {
    let age = if raw.is_empty() { 0 } else { TTL / 1000 };
    r.headers_mut().append(
        header::SET_COOKIE,
        format!("{COOKIE}={raw}; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age={age}")
            .parse()
            .unwrap(),
    );
}
pub(super) fn clear(r: &mut Response) {
    set_cookie(r, "");
}

async fn remember(
    db: &Pool,
    h: &HeaderMap,
    app: &str,
    nonce: &str,
    owner: &str,
    subject: &str,
    r: &mut Response,
) -> Result<()> {
    let raw = id("") + &id("");
    let digest = hash(format!("qq:{app}:{nonce}:{}:{raw}", auth::token(h)));
    q("INSERT INTO qq_flows(proof,owner_id,subject_hash,expires) VALUES(?,?,?,?)")
        .bind(digest)
        .bind(owner)
        .bind(subject)
        .bind(now() + TTL)
        .execute(db)
        .await?;
    set_cookie(r, &raw);
    Ok(())
}
pub(super) async fn pending(s: &App, h: &HeaderMap) -> Result<bool> {
    let Some(c) = config() else { return Ok(false) };
    if !header_value(h, "cookie").contains(COOKIE) {
        return Ok(false);
    }
    let count: i64 =
        scalar("SELECT COUNT(*) FROM qq_flows WHERE proof=? AND expires>? AND subject_hash<>''")
            .bind(proof(h, "pending", &c.appid))
            .bind(now())
            .fetch_one(&s.db)
            .await?;
    Ok(count == 1)
}
pub(super) async fn status(s: &App, h: &HeaderMap, user: &V) -> Result<V> {
    let linked = if !user.is_null() {
        scalar::<_, i64>("SELECT COUNT(*) FROM qq_accounts WHERE uid=?")
            .bind(st(user, "id"))
            .fetch_one(&s.db)
            .await?
            == 1
    } else {
        false
    };
    Ok(
        json!({"enabled":config().is_some(),"linked":linked,"pending":user.is_null() && pending(s,h).await?}),
    )
}

async fn link(t: &mut Tx<'_>, uid: &str, subject: &str) -> Result<()> {
    let result = q("INSERT INTO qq_accounts(uid,subject_hash,linked) VALUES(?,?,?)")
        .bind(uid)
        .bind(subject)
        .bind(now())
        .execute(&mut **t)
        .await;
    if matches!(&result,Err(sqlx::Error::Database(e)) if e.is_unique_violation()) {
        return Err(fail(
            409,
            "QQ_LINKED",
            "QQ 或本站账户已有绑定，请先在原账户解除绑定",
        ));
    }
    result?;
    audit(t, uid, "绑定 QQ", uid, "快捷登录").await
}
async fn take(t: &mut Tx<'_>, key: String) -> Result<(String, String)> {
    let row =
        q("SELECT owner_id,subject_hash FROM qq_flows WHERE proof=? AND expires>? FOR UPDATE")
            .bind(&key)
            .bind(now())
            .fetch_optional(&mut **t)
            .await?
            .ok_or_else(expired)?;
    q("DELETE FROM qq_flows WHERE proof=?")
        .bind(key)
        .execute(&mut **t)
        .await?;
    Ok((row.get(0), row.get(1)))
}
pub(super) async fn attach(t: &mut Tx<'_>, h: &HeaderMap, uid: &str) -> Result<()> {
    let c = config().ok_or_else(unavailable)?;
    let (owner, subject) = take(t, proof(h, "pending", &c.appid)).await?;
    if !owner.is_empty() || subject.is_empty() {
        return Err(expired());
    }
    link(t, uid, &subject).await
}

fn valid_response(v: &V) -> bool {
    v["code"].as_i64() == Some(0) && st(v, "type") == "qq"
}
fn authorize_url(v: &V) -> Result<String> {
    let url = reqwest::Url::parse(st(v, "url")).map_err(|_| unavailable())?;
    if !valid_response(v)
        || url.origin().ascii_serialization() != "https://graph.qq.com"
        || url.path() != "/oauth2.0/authorize"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !url
            .query_pairs()
            .any(|(k, v)| k == "state" && !v.is_empty())
    {
        return Err(unavailable());
    }
    Ok(url.into())
}
fn subject(v: &V, app: &str) -> Result<String> {
    let raw = st(v, "social_uid");
    if !valid_response(v)
        || !(8..=128).contains(&raw.len())
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err(expired());
    }
    Ok(hash(format!("oauth/qq/{app}/{raw}")))
}
async fn request(c: &Config, action: &str, params: &[(&str, &str)]) -> Result<V> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| unavailable())?;
    let mut res = client
        .get(&c.gateway)
        .query(&[
            ("act", action),
            ("type", "qq"),
            ("appid", &c.appid),
            ("appkey", &c.appkey),
        ])
        .query(params)
        .send()
        .await
        .map_err(|_| unavailable())?;
    if !res.status().is_success() {
        return Err(unavailable());
    }
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| unavailable())? {
        if body.len() + chunk.len() > 32768 {
            return Err(unavailable());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| unavailable())
}
pub(super) async fn manage(s: &App, path: &str, v: &V, h: &HeaderMap) -> Result<Response> {
    auth::throttle(format!("qq:{}", header_value(h, "x-real-ip")), 20)?;
    let mut owner = String::new();
    if path != "auth/qq/start" {
        let user = auth::current(s, h).await?;
        owner = st(&user, "id").to_owned();
        if path == "auth/qq/unbind" {
            auth::confirm_owner(s, &owner, v).await?;
            let mut t = s.db.begin().await?;
            let n = q("DELETE FROM qq_accounts WHERE uid=?")
                .bind(&owner)
                .execute(&mut *t)
                .await?;
            if n.rows_affected() != 1 {
                return Err(conflict());
            }
            auth::delete_sessions(&mut t, &owner, None, Some(&auth::token(h))).await?;
            q("DELETE FROM qq_flows WHERE owner_id=?")
                .bind(&owner)
                .execute(&mut *t)
                .await?;
            audit(&mut t, &owner, "解绑 QQ", &owner, "其他会话已注销").await?;
            t.commit().await?;
            let mut r = Json(json!({"ok":true})).into_response();
            clear(&mut r);
            return Ok(r);
        }
    } else if scalar::<_, i64>("SELECT COUNT(*) FROM sessions WHERE token=? AND expires>?")
        .bind(auth::token(h))
        .bind(now())
        .fetch_one(&s.db)
        .await?
        > 0
    {
        return Err(fail(409, "SIGNED_IN", "当前已登录，请前往账户设置绑定 QQ"));
    }
    let c = config().ok_or_else(unavailable)?;
    let nonce = id("");
    // This gateway does not guarantee state echo. The return URL also carries
    // the challenge, which is useless without the browser-only secret.
    let callback = format!("{}/api/v1/auth/qq/callback/{nonce}", s.origin);
    let response = request(
        &c,
        "login",
        &[("redirect_uri", &callback), ("state", &nonce)],
    )
    .await?;
    let url = authorize_url(&response)?;
    if url.contains(&c.appkey) {
        return Err(unavailable());
    }
    q("DELETE FROM qq_flows WHERE expires<=? LIMIT 100")
        .bind(now())
        .execute(&s.db)
        .await?;
    let mut r = Json(json!({"url":url})).into_response();
    remember(&s.db, h, &c.appid, &nonce, &owner, "", &mut r).await?;
    Ok(r)
}

#[derive(Deserialize)]
struct Return {
    code: String,
    #[serde(rename = "type")]
    kind: String,
    state: Option<String>,
}
fn parse_return(nonce: &str, query: &str) -> Result<String> {
    let data: Return = serde_urlencoded::from_str(query).map_err(|_| expired())?;
    if nonce.len() != 32
        || !nonce.bytes().all(|b| b.is_ascii_hexdigit())
        || data.kind != "qq"
        || data.state.as_ref().is_some_and(|s| s != nonce)
        || !(8..=512).contains(&data.code.len())
        || !data
            .code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err(expired());
    }
    Ok(data.code)
}
async fn finish(s: &App, h: &HeaderMap, nonce: &str, query: &str) -> Result<Response> {
    let code = parse_return(nonce, query)?;
    let c = config().ok_or_else(unavailable)?;
    let mut t = s.db.begin().await?;
    let (owner, _) = take(&mut t, proof(h, nonce, &c.appid)).await?;
    t.commit().await?;
    let v = request(&c, "callback", &[("code", &code)]).await?;
    let subject = subject(&v, &format!("{}/{}", c.gateway, c.appid))?;
    finish_verified(s,h,&c.appid,&code,owner,subject).await
}

pub(super) async fn finish_verified(s:&App,h:&HeaderMap,appid:&str,code:&str,owner:String,subject:String)->Result<Response> {
    let mut t = s.db.begin().await?;
    // A code must not succeed twice, even if the gateway returns it for another flow.
    q("INSERT INTO qq_flows(proof,owner_id,subject_hash,expires) VALUES(?,'','',?)")
        .bind(hash(format!("redeemed:{appid}:{code}")))
        .bind(now() + 86400000)
        .execute(&mut *t)
        .await?;
    let mut r=if !owner.is_empty(){
        let okay=scalar::<_,String>("SELECT uid FROM sessions WHERE token=? AND expires>? FOR UPDATE")
            .bind(auth::token(h)).bind(now()).fetch_optional(&mut *t).await?;
        if okay.as_ref()!=Some(&owner){return Err(expired())}
        link(&mut t,&owner,&subject).await?;
        Redirect::to("/#/account/settings/linked").into_response()
    }else if let Some(row)=q("SELECT u.id,u.role_code FROM qq_accounts a JOIN users u ON a.uid=u.id WHERE a.subject_hash=? FOR UPDATE")
        .bind(&subject).fetch_optional(&mut *t).await? {
        let uid:String=row.get(0);
        if row.get::<String,_>(1) == "admin" {
            audit(&mut t, &uid, "拒绝 QQ 登录", &uid, "管理员禁止快捷登录").await?;
            t.commit().await?;
            return Err(fail(403, "ADMIN_QQ_DISABLED", "管理员账号不支持 QQ 快捷登录，请使用后台账号密码登录"));
        }
        let mut r=Redirect::to("/#/home").into_response();
        // issue checks block_login under the same user lock as session revocation.
        let raw=auth::issue(&mut t,h,&uid).await?;
        audit(&mut t,&uid,"QQ 登录",&uid,"快捷登录").await?;
        auth::set_session(&mut r,&raw)?;
        r
    }else{
        t.commit().await?;
        let mut r=Redirect::to("/#/login/qq").into_response();
        remember(&s.db,h,appid,"pending","",&subject,&mut r).await?;
        return Ok(r)
    };
    t.commit().await?;
    clear(&mut r);
    Ok(r)
}

pub async fn callback(
    State(s): State<App>,
    Path(nonce): Path<String>,
    uri: Uri,
    h: HeaderMap,
    method: Method,
) -> Response {
    if method != Method::GET {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let mut r = match finish(&s, &h, &nonce, uri.query().unwrap_or_default()).await {
        Ok(r) => r,
        Err(e) => {
            let fault = e.downcast_ref::<Fault>();
            let reason = fault.map(|f| f.1);
            if let Some(Fault(_, "ADMIN_QQ_DISABLED", message)) = fault {
                let mut denied = (StatusCode::FORBIDDEN, Json(json!({
                    "code":"ADMIN_QQ_DISABLED","message":message
                }))).into_response();
                clear(&mut denied);
                denied
            } else {
                let path = if auth::current(&s, &h).await.is_ok() {
                    if reason == Some("QQ_LINKED") {
                        "/#/account/settings/conflict"
                    } else {
                        "/#/account/settings/failed"
                    }
                } else {
                    "/#/login/failed"
                };
                Redirect::to(path).into_response()
            }
        }
    };
    r.headers_mut()
        .insert(header::CACHE_CONTROL, "private, no-store".parse().unwrap());
    r.headers_mut()
        .insert("referrer-policy", "no-referrer".parse().unwrap());
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_qq() {
        assert!(authorize_url(
            &json!({"code":0,"type":"qq","url":"https://graph.qq.com/oauth2.0/authorize?state=123"})
        )
        .is_ok());
        for url in [
            "https://graph.qq.com.invalid/oauth2.0/authorize?state=x",
            "http://graph.qq.com/oauth2.0/authorize?state=x",
            "https://graph.qq.com/other",
        ] {
            assert!(authorize_url(&json!({"code":0,"type":"qq","url":url})).is_err())
        }
        let mut v = json!({"type":"qq","code":0,"social_uid":"ABCD1234567"});
        assert_ne!(subject(&v, "1").unwrap(), subject(&v, "2").unwrap());
        v["type"] = json!("alipay");
        assert!(subject(&v, "1").is_err());
        v["type"] = json!("qq");
        v["code"] = json!(2);
        assert!(subject(&v, "1").is_err());
        assert!(subject(&json!({"type":"qq","code":0,"nickname":"alice"}), "1").is_err());
    }
    #[test]
    fn callback_checks() {
        let n = id("");
        let valid = "type=qq&code=ABCDEFGH";
        assert!(parse_return(&n, valid).is_ok());
        for extra in ["&type=qq", "&code=11111111", "&state=wrong"] {
            assert!(parse_return(&n, &format!("{valid}{extra}")).is_err());
        }
        let h = HeaderMap::new();
        let mut other = h.clone();
        other.insert("cookie", "__Host-rustidc_qq=sample".parse().unwrap());
        assert_ne!(proof(&h, &n, "1"), proof(&other, &n, "1"));
        assert_ne!(proof(&other, &n, "1"), proof(&other, "pending", "1"));
    }
}
