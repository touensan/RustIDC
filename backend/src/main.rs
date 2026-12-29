#![forbid(unsafe_code)]
use anyhow::{Context, Result};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde_json::{json, Value as V};
use sha2::{Digest, Sha256};
use sqlx::{
    mysql::{MySqlPoolOptions, MySqlRow},
    query as q, query_scalar as scalar, MySqlPool as Pool, Row,
};
use std::{env, path::PathBuf, sync::Arc, time::Duration};
use tower_http::services::ServeDir;
mod auth;
mod branding;
mod developer;
mod exchange;
mod challenge;
mod qq;
mod customers;
mod traffic;
mod endpoints;
mod epay;
mod recharge;
mod checkout;
mod identity;
mod languages;
mod mailer;
mod desk;
mod market;
mod manage;
mod plugins;
use plugins::{mofang::{provider, remote}, rainyun as rain};
mod sales;
mod views;
mod worker;
type Tx<'a> = sqlx::Transaction<'a, sqlx::MySql>;
type App = Arc<Server>;
struct Server {
    mofang: bool,
    catalog_key: &'static str,
    provider_name: &'static str,
    guest_slots: tokio::sync::Semaphore,
    db: Pool,
    up: Option<provider::Provider>,
    origin: String,
    procurement: Procurement,
    limit: i64,
    merchant: String,
    hash_slots: tokio::sync::Semaphore,
    remote_slots: tokio::sync::Semaphore,
}
// A trial grant binds one immutable local order, including its type, items and price.
// The same account cannot reuse the grant for another purchase or renewal.
#[derive(Debug, PartialEq, Eq)]
enum Procurement {
    Closed,
    Trial { user: String, order: String },
    Public,
}
impl Procurement {
    fn new(enabled: bool, limit: i64, user: &str, order: &str) -> Self {
        fn valid(s: &str, prefix: char) -> bool {
            s.strip_prefix(prefix)
                .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        }
        if !enabled || limit <= 0 {
            return Self::Closed;
        }
        if user == "public" && order.is_empty() {
            return Self::Public;
        }
        if valid(user, 'U') && valid(order, 'B') {
            return Self::Trial {
                user: user.into(),
                order: order.into(),
            };
        }
        Self::Closed
    }
    fn allows(&self, uid: &str, oid: &str) -> bool {
        match self {
            Self::Public => true,
            Self::Trial { user, order } => user == uid && order == oid,
            Self::Closed => false,
        }
    }
}
#[test]
fn grants_are_per_order_and_default_closed() {
    let uid = id("U");
    let oid = id("B");
    let grant = Procurement::new(true, 990, &uid, &oid);
    assert!(grant.allows(&uid, &oid));
    assert!(!grant.allows(&id("U"), &oid));
    assert!(!grant.allows(&uid, &id("B")));
    assert_eq!(
        Procurement::new(false, 990, &uid, &oid),
        Procurement::Closed
    );
    assert_eq!(Procurement::new(true, 990, &uid, ""), Procurement::Closed);
    assert_eq!(Procurement::new(true, 0, &uid, &oid), Procurement::Closed);
    assert_eq!(
        Procurement::new(true, 990, "public", &oid),
        Procurement::Closed
    );
    assert_eq!(
        Procurement::new(true, 990, "public", ""),
        Procurement::Public
    );
}
#[derive(Debug)]
struct Fault(u16, &'static str, &'static str);
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.1)
    }
}
impl std::error::Error for Fault {}
fn fail(status: u16, code: &'static str, msg: &'static str) -> anyhow::Error {
    Fault(status, code, msg).into()
}
fn bad(msg: &'static str) -> anyhow::Error {
    fail(422, "INVALID", msg)
}
fn missing() -> anyhow::Error {
    fail(404, "NOT_FOUND", "未找到该记录")
}
fn conflict() -> anyhow::Error {
    fail(409, "CONFLICT", "数据已发生变化，请刷新后重试")
}
fn upstream() -> anyhow::Error {
    fail(503, "UPSTREAM", "服务暂不可用，请稍后再试")
}
fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
fn id(p: &str) -> String {
    format!("{p}{:032x}", rand::random::<u128>())
}
fn hash(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data.as_ref()))
}
fn st<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn num(v: &V, k: &str) -> i64 {
    v[k].as_i64().unwrap_or_default()
}
fn field<'a>(v: &'a V, k: &str, max: usize) -> Result<&'a str> {
    st(v, k).trim().into_checked(max)
}
trait Checked<'a> {
    fn into_checked(self, max: usize) -> Result<&'a str>;
}
impl<'a> Checked<'a> for &'a str {
    fn into_checked(self, max: usize) -> Result<Self> {
        if self.is_empty() || self.chars().count() > max || self.contains('\0') {
            Err(bad("必填内容为空或长度超出限制"))
        } else {
            Ok(self)
        }
    }
}
fn parse(raw: String) -> Result<V> {
    Ok(serde_json::from_str(&raw)?)
}
fn vals(v: &V) -> Result<&Vec<V>> {
    v.as_array().ok_or_else(|| bad("数据格式无效"))
}
async fn audit(
    t: &mut Tx<'_>,
    actor: &str,
    action: &str,
    target: &str,
    detail: &str,
) -> Result<()> {
    q("INSERT INTO audit_events VALUES(?,?,?,?,?,?)")
        .bind(id("L"))
        .bind(actor)
        .bind(action)
        .bind(target)
        .bind(detail)
        .bind(now())
        .execute(&mut **t)
        .await?;
    Ok(())
}
async fn setting(db: &Pool, key: &str) -> Result<V> {
    let raw: Option<String> = scalar("SELECT body FROM config_store WHERE item=?")
        .bind(key)
        .fetch_optional(db)
        .await?;
    raw.map(parse).transpose().map(|x| x.unwrap_or(V::Null))
}
async fn save(t: &mut Tx<'_>, key: &str, v: &V) -> Result<()> {
    q("INSERT INTO config_store VALUES (?,?,?) ON DUPLICATE KEY UPDATE body=VALUES(body),updated=VALUES(updated)").bind(key).bind(v.to_string()).bind(now()).execute(&mut **t).await?;
    Ok(())
}
const SCHEMA: &str = include_str!("../migrations/001.sql");
const MIGRATIONS: [&str; 10] = [
    SCHEMA, include_str!("../migrations/002.sql"),
    include_str!("../migrations/003_epay.sql"),
    include_str!("../migrations/004_identity.sql"),
    include_str!("../migrations/005_legacy.sql"),
    include_str!("../migrations/006_qq.sql"),
    include_str!("../migrations/007_customers.sql"),
    include_str!("../migrations/008_accounts.sql"),
    include_str!("../migrations/009_recharges.sql"),
    include_str!("../migrations/010_exchange.sql"),
];
async fn migrate(db: &Pool) -> Result<()> {
    let mut c = db.acquire().await?;
    let got: i64 = scalar("SELECT CAST(GET_LOCK(CONCAT('rustidc-',DATABASE()),5) AS SIGNED)")
        .fetch_one(&mut *c)
        .await?;
    anyhow::ensure!(got == 1, "migration busy");
    q("CREATE TABLE IF NOT EXISTS schema_log(version_no INT PRIMARY KEY,digest CHAR(64),created BIGINT) ENGINE=InnoDB").execute(&mut *c).await?;
    let coll: String = scalar("SELECT CAST(@@collation_database AS CHAR)")
        .fetch_one(&mut *c)
        .await?;
    anyhow::ensure!(
        coll.starts_with("utf8mb4_") && !coll.ends_with("_bin"),
        "use utf8mb4_unicode_ci for this application database"
    );
    for (i, schema) in MIGRATIONS.iter().enumerate() {
        let version = (i + 1) as i32;
        let old: Option<String> = scalar("SELECT digest FROM schema_log WHERE version_no=?")
            .bind(version)
            .fetch_optional(&mut *c)
            .await?;
        if let Some(d) = old {
            anyhow::ensure!(d == hash(schema), "schema checksum changed")
        } else {
            for stmt in schema.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                q(stmt).execute(&mut *c).await?;
            }
            q("INSERT INTO schema_log VALUES(?,?,?)")
                .bind(version)
                .bind(hash(schema))
                .bind(now())
                .execute(&mut *c)
                .await?;
        }
    }
    #[cfg(feature="lab")] q("CREATE TABLE IF NOT EXISTS lab_calls(seq BIGINT AUTO_INCREMENT PRIMARY KEY, ref_id VARCHAR(40),op VARCHAR(20)) ENGINE=InnoDB").execute(&mut *c).await?;
    q("SELECT RELEASE_LOCK(CONCAT('rustidc-',DATABASE()))")
        .execute(&mut *c)
        .await?;
    println!("schema {} ready", MIGRATIONS.len());
    Ok(())
}
async fn ready(State(s): State<App>) -> Response {
    let ok = scalar::<_, String>(
        "SELECT digest FROM schema_log ORDER BY version_no",
    )
    .fetch_all(&s.db)
    .await
    .ok()
        == Some(MIGRATIONS.iter().map(hash).collect());
    (
        if ok {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        },
        Json(json!({"ok":ok,"lab":cfg!(feature="lab"),"version":env!("CARGO_PKG_VERSION")})),
    )
        .into_response()
}
fn header_value<'a>(h: &'a HeaderMap, name: &str) -> &'a str {
    h.get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}
async fn api(
    State(s): State<App>,
    uri: Uri,
    method: Method,
    h: HeaderMap,
    body: Bytes,
) -> Response {
    let trace = id("R");
    let res = dispatch(
        &s,
        uri.path().trim_start_matches("/api/v1/"),
        &method,
        &h,
        body,
    )
    .await;
    let mut resp = match res {
        Ok(v) => v,
        Err(e) => {
            let (status, code, msg) = if let Some(f) = e.downcast_ref::<Fault>() {
                (f.0, f.1, f.2)
            } else if let Some(sqlx::Error::Database(d)) = e.downcast_ref::<sqlx::Error>() {
                let n = d.code().unwrap_or_default();
                eprintln!("database error {n} {trace}");
                if d.is_unique_violation() {
                    (409, "DUPLICATE_INTENT", "该记录已存在，请核对后重试")
                } else {
                    (500, "DB_ERROR", "数据库忙，请先核对状态")
                }
            } else {
                eprintln!(
                    "internal error {} {trace}",
                    uri.path().split('/').nth(3).unwrap_or("api")
                );
                (500, "INTERNAL", "操作暂不可用，请核对结果后再试")
            };
            (
                StatusCode::from_u16(status).unwrap(),
                Json(json!({"code":code,"message":msg,"requestId":trace})),
            )
                .into_response()
        }
    };
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, "private, no-store".parse().unwrap());
    resp.headers_mut()
        .insert("x-request-id", trace.parse().unwrap());
    resp
}
async fn dispatch(s: &App, path: &str, m: &Method, h: &HeaderMap, body: Bytes) -> Result<Response> {
    let write = m != Method::GET;
    let method = m.as_str();
    let key = header_value(h, "idempotency-key");
    let v: V = if write {
        if header_value(h, "x-rustidc") != "1"
            || !header_value(h, "content-type").starts_with("application/json")
            || h.contains_key("origin") && header_value(h, "origin") != s.origin
            || header_value(h, "sec-fetch-site") == "cross-site"
        {
            return Err(fail(403, "ORIGIN", "请求校验失败"));
        }
        if !(8..=96).contains(&key.len())
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err(bad("缺少有效请求编号"));
        }
        if body.is_empty() {
            json!({})
        } else {
            serde_json::from_slice(&body).map_err(|_| bad("JSON 格式无效"))?
        }
    } else {
        V::Null
    };
    if let Some(route)=path.strip_prefix("open/"){return developer::open(s,h,method,route,key,&v).await;}
    if method == "POST" && matches!(path, "auth/qq/start" | "auth/qq/bind" | "auth/qq/unbind") {
        return qq::manage(s, path, &v, h).await;
    }
    if method == "POST" && path.starts_with("auth/") {
        return auth::session(s, path, &v, h).await;
    }
    if !write && path == "auth/state" {
        let current = match auth::current(s, h).await {
            Ok(u) => u,
            Err(e) if e.downcast_ref::<Fault>().is_some_and(|x| x.0 == 401) => V::Null,
            Err(e) => return Err(e),
        };
        return Ok(Json(json!({"user":current, "qq":qq::status(s, h, &current).await?})).into_response());
    }
    if !write {
        if let Some(oid) = path.strip_prefix("public/selection/") {
            let options = plugins::selection(s, oid).await?;
            languages::remember_options(&options);
            return Ok(Json(options).into_response());
        }
    }
    if !write && path == "public/offers" {
        return Ok(
            Json(json!({"offers":market::offers(s,false).await?,"internal":s.mofang}))
                .into_response(),
        );
    }
    if method == "POST" {
        if let Some(locale) = path.strip_prefix("public/i18n/") {
            return languages::dictionary(s, locale, &v, false).await;
        }
    }
    if method == "POST" && path == "public/quote" && s.mofang {
        auth::limit("public-quote")?;
        let _slot = s
            .guest_slots
            .try_acquire()
            .map_err(|_| fail(429, "RATE", "系统繁忙，请稍后重试"))?;
        return Ok(Json(market::preview_quote(s, &v).await?).into_response());
    }
    let u = auth::current(s, h).await?;
    let uid = st(&u, "id");
    let admin = u["admin"] == true;
    let seg: Vec<_> = path.split('/').collect();
    let p = seg.as_slice();
    if seg.first() == Some(&"admin") && !admin {
        return Err(fail(403, "FORBIDDEN", "需要管理员权限"));
    }
    if !write {
        let out = match p {
            ["tickets", tid] => desk::thread(&s.db, Some(uid), tid).await?,
            ["admin", "tickets", tid] => desk::thread(&s.db, None, tid).await?,
            ["admin","branding"] => branding::info(),
            ["admin","challenge"] => challenge::policy(&s.db).await?,
            ["admin","recharges"] => recharge::pending(&s.db).await?,
            ["admin","recharges",oid] => recharge::proof(&s.db,oid).await?,
            ["admin","transfer-plugin"] => plugins::transfer::read(&s.db,None).await?,
            ["epay","orders",oid,"transfer"] => plugins::transfer::read(&s.db,Some((uid,oid))).await?,
            ["admin","recharge-channels"] => recharge::channels(&s.db).await?,
            ["admin","epay-fees"] => epay::fees(&s.db).await?,
            ["admin", "mail"] => mailer::summary(s).await?,
            ["admin","ownedMofang"] => plugins::mofang::owned::snapshot(s).await?,
            ["admin","ownedMofang","catalog"] => plugins::mofang::owned::catalog(s).await?,
            ["admin", "rain"] => rain::summary(s).await?,
            ["me"] => u.clone(),
            ["console"] => views::console(s, &u).await?,
            ["metrics"] => json!([]),
            ["offers"] => json!(market::offers(s, false).await?),
            ["offers", oid] => market::offers(s, false)
                .await?
                .into_iter()
                .find(|x| x["id"] == *oid)
                .ok_or_else(missing)?,
            ["orders", oid] => views::orders(&s.db, Some(uid), Some(oid))
                .await?
                .into_iter()
                .next()
                .ok_or_else(missing)?,
            ["orders"] => json!(views::orders(&s.db, Some(uid), None).await?),
            ["instances"] => json!(views::instances(&s.db, Some(uid)).await?),
            ["instances", rid] => views::public_instance(views::instance(&s.db, uid, rid).await?),
            ["operations", rid] => views::ops(&s.db, uid)
                .await?
                .into_iter()
                .find(|x| x["id"] == *rid)
                .ok_or_else(missing)?,
            ["identity"] => identity::status(s, uid).await?,
            ["epay", "orders", oid] => epay::status(&s.db, uid, oid).await?,
            ["instances",rid,"traffic"]=>traffic::options(s,uid,rid).await?,
            ["wallet"] => views::wallet(&s.db, uid).await?,
            ["ledger"] => json!(views::ledger(&s.db, uid).await?),
            ["invoices"] => json!(views::invoices(&s.db, uid).await?),
            ["funding-instructions"] => json!({"funding":setting(&s.db,"funding").await?}),
            ["cart", "lines"] => json!(views::cart(&s.db, uid).await?),
            ["developer"]=>developer::info(&s.db,uid).await?,
            ["exchange"]=>exchange::list(&s.db,uid,false).await?,
            ["admin","exchange"]=>exchange::list(&s.db,uid,true).await?,
            ["admin", "overview"] => views::overview(s).await?,
            ["admin", "catalog"] => setting(&s.db, s.catalog_key).await?,
            _ => return Err(missing()),
        };
        return Ok(Json(out).into_response());
    }
    if let ("POST", ["admin", "i18n", locale]) = (method, p) {
        return languages::dictionary(s, locale, &v, true).await;
    }
    let result = match (method, p) {
        ("POST",["developer"])=>developer::change(s,uid,&v).await?,
        ("POST", ["orders", oid, "alipay"]) if v == json!({}) => epay::purchase(s,uid,oid).await?,
        ("POST", ["epay","orders",oid,"resume"]) => epay::resume(&s.db,uid,oid).await?,
        ("POST", ["me","challenge"]) => challenge::issue(&s.db,uid,h,&v,admin).await?,
        ("POST", ["me","challenge","verify"]) => challenge::verify(h,&v)?,
        ("PATCH", ["admin","branding"]) => branding::update(&s.db,uid,&v).await?,
        ("PATCH", ["admin","challenge"]) => challenge::configure(&s.db,uid,&v).await?,
        ("PATCH", ["admin","transfer-plugin"]) => plugins::transfer::configure(&s.db,uid,&v).await?,
        ("PATCH", ["admin","recharge-channels"]) => recharge::configure(&s.db,uid,&v).await?,
        ("POST", ["admin","recharges",oid]) => recharge::review(&s.db,uid,oid,&v).await?,
        ("POST", ["epay","orders",oid,"proof"]) => recharge::submit(&s.db,uid,oid,&v).await?,
        ("PATCH", ["admin","epay-fees"]) => epay::configure_fees(&s.db,uid,&v).await?,
        ("POST", ["me","email-code"]) => challenge::send_code(s,uid,h,&v).await?,
        ("PATCH", ["me","email"]) => challenge::change_email(s,uid,h,&v).await?,
        ("POST", ["epay", "orders"]) => epay::create(&s.db, uid, key, &v).await?,
        ("POST", ["identity", "start"]) => identity::start(s, uid, &v, key).await?,
        ("POST", ["identity", "query"]) => identity::query(s, uid, &v).await?,
        ("POST", ["admin","ownedMofang","power"]) => plugins::mofang::owned::control(s,uid,key,&v).await?,
        ("POST", ["admin", "mail", "test"]) => {
            challenge::check(&s.db,h,&v,"test").await?;
            let mut fields=v.clone();
            fields.as_object_mut().unwrap().remove("challenge");
            mailer::test(s,uid,&fields,key).await?
        },
        ("POST", ["admin","customers","detail"])=> customers::detail(s,&v).await?,
        ("POST", ["instances",rid,"traffic"])=> traffic::charge(s,uid,rid,key,&v).await?,
        ("POST", ["admin", "customers"]) => customers::list(&s.db, &v).await?,
        ("POST", ["admin", "customers", "history"]) => customers::history(&s.db, &v).await?,
        ("POST", ["admin", "legacy", "orders"]) => customers::archived_orders(&s.db, &v).await?,
        ("POST", ["quotes"]) => market::quote(s, uid, &v, None).await?,
        ("POST", ["instances", rid, "renewal-quotes"]) => {
            market::quote(s, uid, &v, Some(rid)).await?
        }
        ("POST", ["admin", "providers", "profile"]) => rain::update(s, uid, &v).await?,
        ("POST", ["admin", "rain", "test"]) => rain::test().await?,
        ("POST", ["admin", "rain", "sync"]) => rain::sync(s, uid, false).await?,
        ("POST", ["admin", "offers", "assign"]) => rain::assign(s, uid, &v).await?,
        ("POST", ["admin", "providers", "test"]) => {
            market::catalog(s).await?;
            let mut message = "已连接上游".to_owned();
            if let Some(p) = &s.up {
                let info = remote::preflight(p, 0).await.map_err(|_| upstream())?;
                let available = num(&info, "balance");
                let min = market::offers(s, true)
                    .await?
                    .iter()
                    .filter(|o| o["active"] == true && o["supplier"] != rain::MERCHANT)
                    .map(|o| num(o, "cost"))
                    .min()
                    .unwrap_or(0);
                message = format!(
                    "商户余额 ¥{}.{:02}{}{}",
                    available / 100,
                    available % 100,
                    if available < min {
                        "，低于当前最低基础采购价"
                    } else {
                        ""
                    },
                    if info["empty"] != true {
                        "，上游购物车非空，采购将暂停"
                    } else {
                        ""
                    }
                );
            }
            json!({"message":message})
        }
        ("POST", ["admin", "providers", "sync"]) => {
            rain::allow(s, "primary").await?;
            market::sync(s, uid).await?
        }
        ("POST", ["admin", "offers", "import"]) => {
            rain::allow(s, "primary").await?;
            market::import(s, uid, field(&v, "pid", 25)?).await?
        }
        ("POST", ["admin","instances",rid,"manage"]) => manage::change(s,uid,rid,&v,key).await?,
        ("POST", ["instances", rid, "actions"]) => worker::action(s, uid, rid, &v, key).await?,
        ("POST", ["instances", rid, "access"]) => worker::access(s, uid, rid, &v).await?,
        ("POST", ["admin", "jobs", jid, "review"]) => {
            auth::confirm(s, uid, &v).await?;
            worker::review(s, uid, jid, &v).await?
        }
        _ => sales::write(s, uid, method, p, key, &v).await?,
    };
    let status = if matches!(p, ["orders", _, "pay"] | ["instances", _, "actions"]) {
        StatusCode::ACCEPTED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(result)).into_response())
}
async fn headers(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let asset = request.uri().path().starts_with("/assets/");
    let mut r = next.run(request).await;
    let immutable = asset && r.status().is_success();
    let h = r.headers_mut();
    h.entry(header::CACHE_CONTROL).or_insert(
        if immutable {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        }
        .parse()
        .unwrap(),
    );
    for (k,v) in [
 ("x-content-type-options","nosniff"),
 ("x-frame-options","DENY"),
 ("referrer-policy","same-origin"),
 ("content-security-policy","default-src 'self'; base-uri 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; object-src 'none'; frame-ancestors 'none'; form-action 'self'")
 ]{h.entry(k).or_insert(v.parse().unwrap());}
    r
}
fn config_root() -> PathBuf {
    PathBuf::from(
        env::var("RUSTIDC_CONFIG")
            .or_else(|_| env::var("DATA_DIR"))
            .unwrap_or("/etc/rustidc".into()),
    )
}
fn secret(name: &str) -> Option<String> {
    let var=match name{
        "site.origin"=>"RUSTIDC_ORIGIN","admin.email"=>"RUSTIDC_ADMIN_EMAIL",
        "admin.password"=>"RUSTIDC_ADMIN_PASSWORD","rainyun.key"=>"RUSTIDC_RAINYUN_KEY",
        "mofang.origin"=>"RUSTIDC_MOFANG_ORIGIN","mofang.user"=>"RUSTIDC_MOFANG_USER",
        "mofang.key"=>"RUSTIDC_MOFANG_KEY",_=>""
    };
    if !var.is_empty() {
        if let Ok(value)=env::var(var) { if !value.is_empty(){return Some(value);} }
    }
    std::fs::read_to_string(config_root().join(name))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}
#[tokio::main(worker_threads = 3)]
async fn main() -> Result<()> {
    let cmd = env::args().nth(1).unwrap_or("serve".into());
    let panel=env::var("RUSTIDC_DB_NAME").ok();
    let options=if let Some(database)=panel.as_deref(){
        anyhow::ensure!(!database.is_empty() && database.bytes().all(|c|c.is_ascii_alphanumeric() || c==b'_'),"invalid database name");
        sqlx::mysql::MySqlConnectOptions::new().host("127.0.0.1").database(database)
            .username(&env::var("RUSTIDC_DB_USER")?).password(&env::var("RUSTIDC_DB_PASSWORD")?)
    }else{
        secret(if cmd=="migrate" {"migrate.url"}else{"db.url"}).context("database config missing")?.parse()?
    };
    let db=MySqlPoolOptions::new().max_connections(12).acquire_timeout(Duration::from_secs(8))
        .connect_with(options).await.context("db connection")?;
    if panel.is_some() && cmd=="serve" {
        endpoints::origin(&secret("site.origin").context("missing RUSTIDC_ORIGIN")?)?;
        migrate(&db).await?;
        if scalar::<_,i64>("SELECT COUNT(*) FROM users").fetch_one(&db).await?==0 {
            auth::init(&db).await?;
        }
    }
    if cmd == "migrate" {
        return migrate(&db).await;
    }
    branding::init(&db).await?;
    if cmd == "mail-test" { return mailer::cli(&db).await; }
    if cmd == "init-admin" {
        return auth::init(&db).await;
    }
    if cmd == "reset-admin" {
        return auth::reset_admin(&db).await;
    }
    // A socket-backed private catalog and an HTTPS reseller are separate modes.
    let mofang = match secret("supplier").as_deref() {
        None | Some("mofang") => false,
        Some("mofang-socket") if !cfg!(feature="lab") => true,
        _ => anyhow::bail!("invalid provider configuration"),
    };
    let (merchant, up) = match (secret("mofang.origin"), secret("mofang.user"), secret("mofang.key")) {
        (None, None, None) if !mofang => (String::new(), None),
        (Some(base), Some(user), Some(key)) => {
            let socket = mofang.then(|| config_root().join("mf.sock"));
            let provider = provider::Provider::new(user.clone(), key, &base, socket)?;
            let merchant = hash(format!("mf/{}/{user}",base.trim_end_matches('/')));
            (merchant, Some(provider))
        }
        _ => anyhow::bail!("incomplete provider configuration"),
    };
    let port: u16 = env::var("PORT")
        .or_else(|_| env::var("RUSTSITE_PORT"))
        .unwrap_or("38121".into())
        .parse()?;
    let origin = endpoints::init(port)?;
    let limit = secret("limit_fen")
        .and_then(|n| n.parse().ok())
        .unwrap_or(if cfg!(feature = "lab") { 1000000 } else { 0 });
    let scope = secret("purchase_uid").unwrap_or_else(|| {
        if cfg!(feature = "lab") {
            "public".into()
        } else {
            String::new()
        }
    });
    let procurement = Procurement::new(
        !mofang
            && (cfg!(feature = "lab") || secret("procurement").as_deref() == Some("authorized")),
        limit,
        &scope,
        &secret("purchase_order").unwrap_or_default(),
    );
    let s = Arc::new(Server {
        mofang,
        catalog_key: if mofang { "catalog.mf374" } else { "catalog" },
        provider_name: if mofang {
            "魔方财务 V3.7.4"
        } else if cfg!(feature = "lab") {
            "隔离供应方"
        } else {
            "魔方财务"
        },
        guest_slots: tokio::sync::Semaphore::new(2),
        db,
        up,
        origin,
        merchant,
        procurement,
        limit,
        hash_slots: tokio::sync::Semaphore::new(3),
        remote_slots: tokio::sync::Semaphore::new(5),
    });
    if cmd == "preflight" {
        let p = s.up.as_ref().context("missing supplier")?;
        let result = remote::preflight(p, 0).await?;
        println!("merchant confirmed, cart empty {}", result["empty"]);
        return Ok(());
    }
    if cmd=="rain-entry" { return rain::refresh_entries(&s).await; }
    if cmd=="rain-facts" {
        return rain::refresh_facts(&s).await;
    }
    if cmd == "rain-init" {
        anyhow::ensure!(s.procurement == Procurement::Closed, "rain import only while purchase is off");
        println!("{}", rain::sync(&s, "system", true).await?);
        return Ok(());
    }
    if cmd == "sync" {
        market::sync(&s, "system").await?;
        return Ok(());
    }
    if cmd == "preview" {
        anyhow::ensure!(
            s.procurement == Procurement::Closed,
            "preview only while payment is off"
        );
        let pid = env::args().nth(2).context("pid")?;
        let mut v = market::import(&s, "system", &pid).await?;
        let oid = st(&v, "id").to_owned();
        let o = market::fetch(&s, &oid).await?;
        let defaults = vals(&o["options"])?
            .iter()
            .map(|op| (st(op, "key").to_owned(), op["default"].clone()))
            .collect::<serde_json::Map<_, _>>();
        let line = json!({"name":"preview","offerId":oid,"quantity":1,"period":o["periods"][0]["code"],"options":defaults});
        let (cost, setup) = market::wholesale_preview(&s, &o, &line).await?;
        println!("reference {cost} + {setup} CNY fen");
        if v["active"] == false && v["version"] == 1 {
            v["active"] = json!(true);
            let mut t = s.db.begin().await?;
            market::edit(&mut t, &s.merchant, "system", &oid, &v).await?;
            t.commit().await?;
        }
        return Ok(());
    }
    if cmd == "import" {
        let v = market::import(&s, "system", &env::args().nth(2).context("pid")?).await?;
        println!("draft {}", st(&v, "id"));
        return Ok(());
    }
    anyhow::ensure!(cmd == "serve", "unknown command");
    let web = env::var("RUSTIDC_PUBLIC").unwrap_or("public".into());
    anyhow::ensure!(
        std::path::Path::new(&web).join("index.html").is_file(),
        "static entry missing"
    );
    let app = Router::new()
        .route("/site-logo",get(branding::logo))
        .route("/api/v1/admin/branding",axum::routing::any(api).layer(DefaultBodyLimit::max(500_000)))
        .route("/zh-tw/",get(||async{axum::response::Redirect::permanent("/hk/")}))
        .route("/zh-tw",get(||async{axum::response::Redirect::permanent("/hk/")}))
        .route("/api/v1/epay/pay/{token}", get(epay::pay))
        .route("/api/v1/epay/notify", get(epay::notify).post(epay::notify))
        .route("/api/v1/epay/return", get(epay::returned))
        .route("/api/v1/auth/qq/callback/{nonce}", get(qq::callback))
        .route("/health/live", get(|| async { "ok" }))
        .route("/health/ready", get(ready))
        .route("/api/v1/{*path}", axum::routing::any(api))
        .fallback_service(ServeDir::new(web))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .route("/api/v1/admin/transfer-plugin",axum::routing::any(api).layer(DefaultBodyLimit::max(810_000)))
        .route("/api/v1/epay/orders/{id}/proof",axum::routing::post(api).layer(DefaultBodyLimit::max(810_000)))
        .layer(axum::middleware::from_fn(branding::render))
        .layer(axum::middleware::from_fn(headers))
        .with_state(s.clone());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let worker = tokio::spawn(worker::background(s.clone()));
    println!("rustidc listening on loopback {port}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let mut term =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
            tokio::select! {_=term.recv()=>(),_=tokio::signal::ctrl_c()=>()}
        })
        .await?;
    worker.abort();
    s.db.close().await;
    Ok(())
}
