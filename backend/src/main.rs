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
mod transient;
mod branding;
mod workspace;
mod customer_view;
mod endpoints;
mod avatars;
#[cfg(test)]
mod sprint4_checks;
mod site_ops;
mod enterprise_kyc;
mod commerce_ops;
mod ticket_pro;
mod downstream;
mod mfa;
mod rbac;
mod records;
mod pricing;
mod promotion;
mod coupons;
mod messages;
mod developer;
mod exchange;
mod challenge;
mod qq;
mod customers;
mod traffic;
mod epay;
mod refunds;
mod lifecycle;
mod notify;
mod finance_ops;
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
mod gate;
mod connections;
mod hosting;
mod native;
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
struct DetailFault(u16, &'static str, String, V);
impl std::fmt::Display for DetailFault {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.1)
    }
}
impl std::error::Error for DetailFault {}
fn fail_detail(status: u16, code: &'static str, msg: impl Into<String>, details: V) -> anyhow::Error {
    DetailFault(status, code, msg.into(), details).into()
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
#[cfg_attr(test, track_caller)]
fn bad(msg: &'static str) -> anyhow::Error {
    #[cfg(test)]
    eprintln!("rejected at {}: {msg}", std::panic::Location::caller());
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
const MIGRATIONS: [&str; 24] = [
    SCHEMA, include_str!("../migrations/002.sql"),
    include_str!("../migrations/003_epay.sql"),
    include_str!("../migrations/004_identity.sql"),
    include_str!("../migrations/005_legacy.sql"),
    include_str!("../migrations/006_qq.sql"),
    include_str!("../migrations/007_customers.sql"),
    include_str!("../migrations/008_accounts.sql"),
    include_str!("../migrations/009_recharges.sql"),
    include_str!("../migrations/010_exchange.sql"),
    include_str!("../migrations/011_promotion.sql"),
    include_str!("../migrations/012_exchange_v2.sql"),
    include_str!("../migrations/013_sprint1_auth_rbac.sql"),
    include_str!("../migrations/014_sprint2_finance_recovery.sql"),
    include_str!("../migrations/015_sprint3_lifecycle_notify.sql"),
    include_str!("../migrations/016_sprint4_ops_commerce.sql"),
    include_str!("../migrations/017_user_avatars.sql"),
    include_str!("../migrations/018_developer_reveal.sql"),
    include_str!("../migrations/019_identity_preview.sql"),
    include_str!("../migrations/020_procurement_safety.sql"),
    include_str!("../migrations/021_supplier_connections.sql"),
    include_str!("../migrations/022_hosting.sql"),
    include_str!("../migrations/023_native.sql"),
    include_str!("../migrations/024_rain_trial.sql"),
];
async fn migrate(db: &Pool) -> Result<()> {
    migrate_schemas(db, &MIGRATIONS).await
}
async fn migrate_schemas(db: &Pool, schemas: &[&str]) -> Result<()> {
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
    for (i, schema) in schemas.iter().enumerate() {
        let version = (i + 1) as i32;
        let old: Option<String> = scalar("SELECT digest FROM schema_log WHERE version_no=?")
            .bind(version)
            .fetch_optional(&mut *c)
            .await?;
        if let Some(d) = old {
            anyhow::ensure!(d == hash(schema), "schema checksum changed")
        } else {
            if version==21 {
                // Older databases already enforce global uniqueness. Check before
                // creating the connection-scoped mapping, including drifted schemas.
                for (table,column) in [("offers","pid"),("jobs","remote_invoice"),("instances","external_id")]{
                    let sql=format!("SELECT 1 FROM {table} WHERE {column} IS NOT NULL GROUP BY {column} HAVING COUNT(*)>1 LIMIT 1");
                    anyhow::ensure!(q(&sql).fetch_optional(&mut *c).await?.is_none(),"021 duplicate supplier reference");
                }
            }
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
    println!("schema {} ready", schemas.len());
    Ok(())
}
async fn schema_ready(db: &Pool) -> bool {
    scalar::<_, String>(
        "SELECT digest FROM schema_log WHERE version_no BETWEEN 1 AND ? ORDER BY version_no",
    )
    .bind(MIGRATIONS.len() as i32)
    .fetch_all(db)
    .await
    .ok()
        == Some(MIGRATIONS.iter().map(hash).collect())
}
async fn ready(State(s): State<App>) -> Response {
    let ok = schema_ready(&s.db).await;
    (
        if ok {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        },
        Json(json!({"ok":ok,"migrations":MIGRATIONS.len(),"lab":cfg!(feature="lab"),"version":env!("CARGO_PKG_VERSION")})),
    )
        .into_response()
}
fn header_value<'a>(h: &'a HeaderMap, name: &str) -> &'a str {
    h.get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}
fn avatar_routes() -> axum::routing::MethodRouter<App> {
    axum::routing::post(api).layer(DefaultBodyLimit::max(1024 * 1024))
        .merge(axum::routing::delete(api).layer(DefaultBodyLimit::max(64 * 1024)))
}

fn attachment_routes() -> axum::routing::MethodRouter<App> {
    axum::routing::post(api).layer(DefaultBodyLimit::max(3 * 1024 * 1024))
        .merge(get(api).layer(DefaultBodyLimit::max(64 * 1024)))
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
        uri.query().unwrap_or_default(),
        &method,
        &h,
        body,
    )
    .await;
    let public=!uri.path().starts_with("/api/v1/admin/")&&rain::after::only();
    let mut resp = match res {
        Ok(v) => v,
        Err(e) if e.is::<DetailFault>() => {
            let DetailFault(status, code, msg, details) = e.downcast::<DetailFault>().unwrap();
            let (code,msg,details)=if public&&customer_view::fault(code,&msg){("UNAVAILABLE","操作暂不可用，请稍后重试".into(),V::Null)}else{(code,msg,details)};
            (
                StatusCode::from_u16(status).unwrap(),
                Json(json!({"code":code,"message":msg,"details":details,"requestId":trace})),
            ).into_response()
        }
        Err(e) => {
            let (status, code, msg) = if let Some(f) = e.downcast_ref::<Fault>() {
                if public&&customer_view::fault(f.1,f.2){(f.0,"UNAVAILABLE","操作暂不可用，请稍后重试")}else{(f.0,f.1,f.2)}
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
        .entry(header::CACHE_CONTROL).or_insert("private, no-store".parse().unwrap());
    resp.headers_mut()
        .insert("x-request-id", trace.parse().unwrap());
    resp
}
async fn dispatch(s: &App, path: &str, query: &str, m: &Method, h: &HeaderMap, body: Bytes) -> Result<Response> {
    let write = m != Method::GET;
    let method = m.as_str();
    if site_ops::impersonation_token(h).is_some() && (site_ops::impersonation_blocks(method,path)
        || path.starts_with("admin/") || path.starts_with("open/") || path.starts_with("supply/")) {
        return Err(fail(403,"IMPERSONATION_READ_ONLY","代登录仅限只读客户视图"));
    }
    let key = header_value(h, "idempotency-key");
    let v: V = if write {
        if header_value(h, "x-rustidc") != "1"
            || !header_value(h, "content-type").starts_with("application/json")
            || !endpoints::same_site(h, &s.origin)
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
    let seg: Vec<_> = path.split('/').collect();
    let p = seg.as_slice();
    if let ("GET", ["avatars", uid]) = (method, p) {
        return avatars::image(&s.db, uid, query).await;
    }
    if let ("GET", ["public", "certificates", cert_no]) = (method, p) {
        return Ok(Json(promotion::verify_certificate(&s.db, cert_no).await?).into_response());
    }
    match (method, path) {
        ("GET", "public/site") => return Ok(Json(site_ops::public_site(&s.db).await?).into_response()),
        ("GET", "public/agreements") => return Ok(Json(site_ops::public_agreements(&s.db).await?).into_response()),
        ("POST", "auth/impersonation/end") => return Ok(Json(site_ops::end_impersonation(s, h).await?).into_response()),
        _ => {}
    }
    if site_ops::maintenance_blocks(method, path) {
        if let Some(msg) = site_ops::is_maintenance(&s.db).await? {
            return Err(fail_detail(503, "MAINTENANCE", msg, V::Null));
        }
    }
    if let Some(route) = path.strip_prefix("supply/") {
        return downstream::supply_dispatch(s, h, method, route, key, &v).await;
    }
    if let Some(route)=path.strip_prefix("open/"){return developer::open(s,h,method,route,key,&v).await;}
    if method == "POST" && matches!(path, "auth/qq/start" | "auth/qq/bind" | "auth/qq/unbind") {
        return qq::manage(s, path, &v, h).await;
    }
    if method == "POST" && path.starts_with("auth/") {
        return auth::session(s, path, &v, h).await;
    }
    if !write && path == "auth/state" {
        let current = match auth::effective_user(s, h, method, path).await {
            Ok(mut u) => {
                u["avatar"] = avatars::for_user(&s.db, st(&u,"id"), st(&u,"email"), u["impersonating"] == true).await?;
                u
            }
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
    if method == "POST" && path == "public/terms" {
        auth::limit("public-terms")?;
        return Ok(Json(rain::terms(s, &v).await?).into_response());
    }
    if method == "POST" && path == "public/quote" && s.mofang {
        auth::limit("public-quote")?;
        let _slot = s
            .guest_slots
            .try_acquire()
            .map_err(|_| fail(429, "RATE", "系统繁忙，请稍后重试"))?;
        return Ok(Json(market::preview_quote(s, &v).await?).into_response());
    }
    let u = auth::effective_user(s, h, method, path).await?;
    if p == ["developer"] && u["impersonating"] == true {
        return Err(fail(403, "IMPERSONATION_READ_ONLY", "代登录不能访问 API 密钥"));
    }
    let uid = st(&u, "id");
    let admin = u["admin"] == true;
    let perms = if admin && matches!(p, ["tickets", _, "attachments", _] | ["tickets", _, "attachments"] | ["ticket-attachments", _]) {
        mfa::check_admin_ip(&s.db, h).await?;
        mfa::enforce_admin_mfa_policy(&s.db, uid, p).await?;
        let (_, _, perms) = rbac::user_permissions(&s.db, uid, true).await?;
        if !rbac::allows(&perms, if write { "tickets.manage" } else { "tickets.read" }) {
            return Err(fail(403, "FORBIDDEN", "当前角色无此操作权限"));
        }
        perms
    } else if seg.first() == Some(&"admin") {
        if !admin {
            return Err(fail(403, "FORBIDDEN", "需要管理员权限"));
        }
        mfa::check_admin_ip(&s.db, h).await?;
        mfa::enforce_admin_mfa_policy(&s.db, uid, p).await?;
        let (_, _, perms) = rbac::user_permissions(&s.db, uid, true).await?;
        if !rbac::allows_route(&perms, method, p) {
            return Err(fail(403, "FORBIDDEN", "当前角色无此操作权限"));
        }
        perms
    } else { Vec::new() };
    if !write {
        let out = match p {
            ["native"] if u["impersonating"] != true => native::list(&s.db,Some(uid)).await?,
            ["admin","native"] => native::list(&s.db,None).await?,
            ["hosting"] if u["impersonating"] != true => hosting::list(&s.db,Some(uid)).await?,
            ["admin","hosting"] => hosting::list(&s.db,None).await?,
            ["identity", "enterprise"] => enterprise_kyc::customer_status(&s.db, uid).await?,
            ["tickets", tid, "attachments"] => ticket_pro::list_attachments(&s.db, uid, admin, tid).await?,
            ["admin","upgrades"] => {
                let args: std::collections::HashMap<String,String> = serde_urlencoded::from_str(query).map_err(|_|bad("查询参数无效"))?;
                commerce_ops::admin_upgrades(&s.db,args.get("status").map(String::as_str).unwrap_or("pending")).await?
            }
            ["admin","tickets","assignees"] => ticket_pro::admin_assignees(&s.db).await?,
            ["tickets",tid,"attachments",aid] => {
                let item = ticket_pro::download_attachment(&s.db,uid,admin,aid).await?;
                if item["ticketId"] != *tid { return Err(missing()); }
                if !query.split('&').any(|p|p=="format=json") { return ticket_pro::binary_attachment(&item); }
                item
            }
            ["ticket-attachments", aid] => ticket_pro::download_attachment(&s.db, uid, admin, aid).await?,
            ["admin", "site"] => site_ops::admin_get_site(&s.db).await?,
            ["admin", "agreements"] => site_ops::admin_agreements(&s.db).await?,
            ["admin", "customer-groups"] => site_ops::admin_groups(&s.db).await?,
            ["admin", "customers", tuid, "restrictions"] => site_ops::admin_get_restriction(&s.db, tuid).await?,
            ["admin", "suppliers", "alerts"] => commerce_ops::admin_supplier_alerts(&s.db).await?,
            ["admin", "tickets", "sla"] => ticket_pro::admin_sla_overview(&s.db).await?,
            ["admin", "downstream", "merchants"] => downstream::admin_list_merchants(&s.db).await?,
            ["tickets", tid] => desk::thread(&s.db, Some(uid), tid).await?,
            ["admin", "tickets", tid] => desk::thread(&s.db, None, tid).await?,
            ["admin","challenge"] => challenge::policy(&s.db).await?,
            ["admin","recharges"] => recharge::pending(&s.db).await?,
            ["admin","recharges",oid] => recharge::proof(&s.db,oid).await?,
            ["admin","branding"] => branding::info(),
            ["admin","transfer-plugin"] => plugins::transfer::read(&s.db,None).await?,
            ["epay","orders",oid,"transfer"] => plugins::transfer::read(&s.db,Some((uid,oid))).await?,
            ["admin","recharge-channels"] => recharge::channels(&s.db).await?,
            ["admin","epay-fees"] => epay::fees(&s.db).await?,
            ["admin", "mail"] => mailer::summary(s).await?,
            ["admin","ownedMofang"] => plugins::mofang::owned::snapshot(s).await?,
            ["admin","ownedMofang","catalog"] => plugins::mofang::owned::catalog(s).await?,
            ["admin", "rain"] => rain::summary(s).await?,
            ["admin","rain","trial"] => gate::trial_policy(s,uid,None).await?,
            ["me"] => u.clone(),
            ["console"] => views::console(s, &u, u["impersonating"] == true).await?,
            ["metrics"] => views::runtime_metrics(s, uid, admin).await?,
            ["me", "sessions"] => auth::list_sessions(&s.db, uid, h).await?,
            ["admin", "customers", tuid, "sessions"] => customers::admin_sessions(&s.db, tuid).await?,
            ["admin", "mfa"] => mfa::status(&s.db, uid).await?,
            ["admin", "security"] => mfa::get_security_policy(&s.db, h).await?,
            ["admin", "staff"] => rbac::list_staff(&s.db).await?,
            ["admin", "roles"] => rbac::list_roles(&s.db).await?,
            ["admin", "orders", oid, "trace"] => records::order_trace(s, oid, &perms).await?,
            ["offers"] => json!(market::offers(s, false).await?),
            ["offers", oid] => market::offer_rows(s, false, Some(oid))
                .await?
                .into_iter()
                .find(|x| x["id"] == *oid)
                .ok_or_else(missing)?,
            ["orders", oid] => views::orders(&s.db, Some(uid), Some(oid))
                .await?
                .into_iter()
                .next()
                .ok_or_else(missing)?,
            ["cancellations"] => lifecycle::customer_cancellations(&s.db, uid).await?,
            ["admin", "automation", "tasks"] => lifecycle::admin_tasks(&s.db).await?,
            ["admin", "instances", rid, "lifecycle"] => lifecycle::admin_instance_events(&s.db, rid).await?,
            ["admin", "notify", "templates"] => notify::admin_templates(&s.db).await?,
            ["refunds"] => refunds::customer_list(&s.db, uid).await?,
            ["orders"] => json!(views::orders(&s.db, Some(uid), None).await?),
            ["instances"] => json!(views::instances(&s.db, Some(uid)).await?),
            ["instances", rid] => {
                let i=views::instance(&s.db,uid,rid).await?;
                if rain::after::is(&i){
                    let _=tokio::time::timeout(std::time::Duration::from_secs(4),rain::after::receipt::refresh(s,rid,Some(uid))).await;
                    views::public_instance(views::instance(&s.db,uid,rid).await?)
                }else{views::public_instance(i)}
            },
            ["operations", rid] => views::ops(&s.db, uid)
                .await?
                .into_iter()
                .find(|x| x["id"] == *rid)
                .ok_or_else(missing)?,
            ["identity"] => customer_view::identity(identity::status(s, uid).await?),
            ["epay", "orders", oid] => epay::status(&s.db, uid, oid).await?,
            ["instances",rid,"images"]=>rain::after::maintenance::images(s,uid,rid).await?,
            ["instances",rid,"traffic"]=>traffic::options(s,uid,rid).await?,
            ["wallet"] => views::wallet(&s.db, uid).await?,
            ["ledger"] => json!(views::ledger(&s.db, uid).await?),
            ["invoices"] => json!(views::invoices(&s.db, uid).await?),
            ["funding-instructions"] => json!({"funding":setting(&s.db,"funding").await?}),
            ["cart", "lines"] => json!(views::cart(&s.db, uid).await?),
            ["developer"]=>developer::info(&s.db,uid).await?,
            ["pricing", "me"] => pricing::me(s, uid).await?,
            ["messages"] => messages::inbox(&s.db, uid).await?,
            ["promotion", "messages"] => messages::agent_sent(&s.db, uid).await?,
            ["promotion"] => promotion::overview(s, uid, st(&u,"email"), u["impersonating"] == true).await?,
            ["promotion", "leaderboard"] => promotion::leaderboard(&s.db).await?,
            ["promotion", "coupons"] => coupons::list_for_agent(&s.db, uid).await?,
            ["coupons"] => coupons::customer_available(&s.db, uid).await?,
            ["exchange", "eligible"] => exchange::eligible(&s.db, uid).await?,
            ["exchange", lid] => exchange::detail(&s.db, uid, admin, lid).await?,
            ["admin", "promotion"] => promotion::admin_overview(s).await?,
            ["admin", "promotion", "coupons"] => coupons::admin_list(&s.db).await?,
            ["admin", "exchange", "settings"] => exchange::get_settings(&s.db).await?,
            ["exchange"]=>exchange::list(&s.db,uid,false).await?,
            ["admin","exchange"]=>exchange::list(&s.db,uid,true).await?,
            ["admin", "overview"] => views::overview(s, &perms).await?,
            ["admin","providers","connections"] => connections::list(s).await?,
            ["admin", "catalog"] => setting(&s.db, s.catalog_key).await?,
            _ => return Err(missing()),
        };
        return Ok(Json(out).into_response());
    }
    if let ("POST", ["admin", "i18n", locale]) = (method, p) {
        return languages::dictionary(s, locale, &v, true).await;
    }
    let result = match (method, p) {
        ("POST",["admin","native","rotate"]) => native::rotate(s,uid,&v).await?,
        ("POST", ["hosting","report"]) if u["impersonating"] != true => hosting::write(&s.db,uid,"","report",&v,key,false).await?,
        ("POST", ["hosting",host,action]) if u["impersonating"] != true => hosting::write(&s.db,uid,host,action,&v,key,false).await?,
        ("POST", ["admin","hosting",host,action]) => hosting::write(&s.db,uid,host,action,&v,key,true).await?,
        ("POST", ["me", "avatar"]) => avatars::change(&s.db, uid, Some(&v)).await?,
        ("DELETE", ["me", "avatar"]) => avatars::change(&s.db, uid, None).await?,
        ("POST", ["me", "agreements", "accept"]) => site_ops::customer_accept_agreement(s, uid, h, &v).await?,
        ("POST", ["identity", "enterprise"]) => enterprise_kyc::customer_submit(s, uid, &v).await?,
        ("POST", ["admin","upgrades",oid,"resolve"]) => commerce_ops::resolve_upgrade(s,uid,oid,&v).await?,
        ("POST", ["instances", rid, "upgrade-quote"]) => commerce_ops::customer_upgrade_quote(s, uid, rid, &v).await?,
        ("POST", ["instances", rid, "upgrade"]) => commerce_ops::customer_upgrade_submit(s, uid, rid, &v, key).await?,
        ("POST", ["tickets", tid, "attachments"]) => ticket_pro::upload_attachment(s, uid, admin, tid, &v).await?,
        ("POST" | "PUT", ["admin", "site"]) => site_ops::admin_save_site(s, uid, &v).await?,
        ("POST", ["admin", "agreements"]) => site_ops::admin_publish_agreement(s, uid, &v).await?,
        ("POST", ["admin", "customer-groups"]) => site_ops::admin_save_group(s, uid, &v).await?,
        ("POST", ["admin", "customers", tuid, "restrictions"]) => site_ops::admin_save_restriction(s, uid, tuid, &v).await?,
        ("POST", ["admin", "customers", tuid, "impersonate"]) => site_ops::admin_start_impersonation(s, h, uid, tuid, &v).await?,
        ("POST", ["admin", "kyc", "query"]) => enterprise_kyc::admin_query(&s.db, &v).await?,
        ("POST", ["admin", "kyc", kid, "review"]) => enterprise_kyc::admin_review(s, uid, kid, &v).await?,
        ("POST", ["admin", "offers", "batch-price"]) => commerce_ops::admin_batch_price(s, uid, &v).await?,
        ("POST", ["admin", "suppliers", "alerts", aid, "resolve"]) => commerce_ops::admin_resolve_alert(s, uid, aid).await?,
        ("POST", ["admin", "tickets", tid, "assign"]) => ticket_pro::admin_assign_ticket(s, uid, tid, &v).await?,
        ("POST", ["admin", "downstream", "merchants"]) => downstream::admin_save_merchant(s, uid, &v).await?,
        ("POST", ["admin", "downstream", "orders"]) => downstream::admin_orders(&s.db, &v).await?,
        ("POST", ["instances", rid, "cancel-request"]) => lifecycle::customer_cancel_request(s, uid, rid, &v).await?,
        ("POST", ["instances", rid, "cancel-withdraw"]) => lifecycle::customer_cancel_withdraw(s, uid, rid).await?,
        ("POST", ["admin", "automation", "tasks", code, "toggle"]) => lifecycle::admin_toggle_task(s, uid, code, &v).await?,
        ("POST", ["admin", "automation", "tasks", code, "run"]) => lifecycle::admin_run_task(s, uid, code).await?,
        ("POST", ["admin", "automation", "policy"]) => lifecycle::admin_save_policy(s, uid, &v).await?,
        ("POST", ["admin", "cancellations", "query"]) => lifecycle::admin_cancellations(&s.db, &v).await?,
        ("POST", ["admin", "cancellations", cid, "review"]) => lifecycle::admin_review_cancellation(s, uid, cid, &v).await?,
        ("POST", ["admin", "instances", rid, "lifecycle"]) => lifecycle::admin_instance_lifecycle(s, uid, rid, &v).await?,
        ("POST", ["admin", "notify", "templates", code]) => notify::admin_save_template(s, uid, code, &v).await?,
        ("POST", ["admin", "notify", "preview"]) => notify::admin_preview(&s.db, &v).await?,
        ("POST", ["admin", "notify", "test"]) => notify::admin_test_send(s, uid, &v).await?,
        ("POST", ["admin", "notify", "deliveries"]) => notify::admin_deliveries(&s.db, &v).await?,
        ("POST", ["admin", "notify", "deliveries", did, "retry"]) => notify::admin_retry_delivery(s, uid, did).await?,
        ("POST", ["orders", oid, "confirm-receipt"]) if v["confirm"]==true => rain::after::receipt::confirm(s,Some(uid),oid).await?,
        ("POST", ["orders", oid, "refund-request"]) => refunds::customer_request(s, uid, oid, &v).await?,
        ("POST", ["admin", "refunds", "query"]) => refunds::admin_query(&s.db, &v).await?,
        ("POST", ["admin","refunds","rain"]) => refunds::rain_return(s,uid,&v).await?,
        ("POST", ["admin","refunds","trial-cost"]) => refunds::trial_costs(s,uid,&v).await?,
        ("POST", ["admin", "refunds"]) => refunds::admin_create(s, uid, &v, key).await?,
        ("POST", ["admin", "refunds", rid, "review"]) => refunds::admin_review(s, uid, rid, &v).await?,
        ("POST", ["admin", "orders", "manual-create"]) => finance_ops::manual_create_order(s, uid, &v, key).await?,
        ("POST", ["admin", "orders", oid, "adjust-price"]) => finance_ops::adjust_order_price(s, uid, oid, &v).await?,
        ("POST", ["admin", "orders", oid, "void"]) => finance_ops::void_order(s, uid, oid, &v).await?,
        ("POST", ["admin", "wallets", "debit"]) => finance_ops::wallet_debit(s, uid, &v, key).await?,
        ("POST", ["admin", "reports", "finance"]) => finance_ops::report(s, &v).await?,
        ("POST", ["admin", "reports", "finance", "export"]) => finance_ops::export_report(s, &v).await?,
        ("POST", ["admin", "jobs", jid, "bind-upstream"]) => worker::admin_bind_upstream(s, uid, jid, &v).await?,
        ("POST", ["admin", "jobs", jid, "resolve-release"]) => worker::admin_resolve_release(s, uid, jid, &v).await?,
        ("POST", ["admin", "payments", "query", out_no]) => epay::admin_query_order(s, uid, out_no).await?,
        ("POST", ["admin", "payments", "exceptions"]) => epay::admin_exceptions(&s.db, &v).await?,
        ("POST", ["admin", "payments", "exceptions", eid, "resolve"]) => epay::admin_resolve_exception(s, uid, eid, &v).await?,
        ("POST", ["me", "sessions", "revoke"]) => auth::revoke_sessions(s, uid, h, &v).await?,
        ("POST", ["me", "password"]) => auth::change_password(s, uid, h, &v).await?,
        ("POST", ["me", "email-verify", "send"]) => auth::send_email_verify(s, uid, h, &v).await?,
        ("POST", ["me", "email-verify", "confirm"]) => auth::confirm_email_verify(s, uid, &v).await?,
        ("POST", ["admin", "customers", tuid, "sessions", "revoke"]) => customers::admin_revoke_sessions(s, uid, tuid, &v).await?,
        ("POST", ["admin", "customers", tuid, "reset-password"]) => customers::admin_reset_password(s, uid, tuid, &v).await?,
        ("POST", ["admin", "mfa", "setup"]) => mfa::setup(s, uid).await?,
        ("POST", ["admin", "mfa", "enable"]) => mfa::enable(s, uid, &v).await?,
        ("POST", ["admin", "mfa", "disable"]) => mfa::disable(s, uid, &v).await?,
        ("POST", ["admin", "security"]) => mfa::save_security_policy(s, uid, h, &v).await?,
        ("POST", ["admin", "staff"]) => rbac::create_staff(s, uid, &v).await?,
        ("POST", ["admin", "staff", tuid]) => rbac::update_staff(s, uid, tuid, &v).await?,
        ("POST", ["admin", "roles"]) => rbac::save_role(s, uid, &v).await?,
        ("POST", ["admin", "roles", rid, "delete"]) => rbac::delete_role(s, uid, rid, &v).await?,
        ("POST", ["admin", "records", kind]) => records::query(s, kind, &v).await?,
        ("POST", ["admin", "records", kind, "export"]) => records::export_csv(s, kind, &v).await?,
        ("POST", ["messages", "read"]) => messages::mark_read(&s.db, uid, &v).await?,
        ("POST", ["promotion", "messages"]) => messages::agent_send(s, uid, &v).await?,
        ("POST", ["promotion", "code"]) => promotion::update_code(s, uid, &v).await?,
        ("POST", ["promotion", "apply"]) => promotion::apply_tier(s, uid, &v).await?,
        ("POST", ["promotion", "earnings"]) => promotion::earnings(&s.db, uid, &v).await?,
        ("POST", ["promotion", "client-orders"]) => promotion::client_orders(&s.db, uid, &v).await?,
        ("POST", ["promotion", "clients"]) => promotion::clients(&s.db, uid, &v).await?,
        ("POST", ["promotion", "coupons"]) => coupons::create_by_agent(s, uid, &v).await?,
        ("POST", ["promotion", "coupons", cid, "toggle"]) => coupons::toggle_by_agent(s, uid, cid, &v).await?,
        ("POST", ["coupons", "preview"]) => coupons::customer_preview(&s.db, uid, &v).await?,
        ("POST", ["exchange", "market"]) => exchange::market(&s.db, uid, &v).await?,
        ("POST", ["exchange", lid, "reprice"]) => exchange::reprice(s, uid, lid, &v).await?,
        ("POST", ["exchange", lid, "push", "accept"]) => exchange::accept_push(s, uid, lid, &v, key).await?,
        ("POST", ["exchange", lid, "push", "decline"]) => exchange::decline_push(s, uid, lid, &v).await?,
        ("POST", ["admin", "pricing", "check"]) => pricing::admin_check(s, &v).await?,
        ("POST", ["admin", "promotion", "template"]) => promotion::admin_save_template(s, uid, &v).await?,
        ("POST", ["admin", "promotion", "applications", aid]) => promotion::admin_review_app(s, uid, aid, &v).await?,
        ("POST", ["admin", "promotion", "agents", tuid]) => promotion::admin_set_agent(s, uid, tuid, &v).await?,
        ("POST", ["admin", "promotion", "payouts", pid]) => promotion::admin_review_payout(s, uid, pid, &v).await?,
        ("POST", ["admin", "promotion", "coupons"]) => coupons::admin_create(s, uid, &v).await?,
        ("POST", ["admin", "promotion", "coupons", cid, "toggle"]) => coupons::admin_toggle(s, uid, cid, &v).await?,
        ("POST", ["admin", "exchange", "query"]) => exchange::admin_query(&s.db, &v).await?,
        ("POST", ["admin", "exchange", "settings"]) => exchange::save_settings(s, uid, &v).await?,
        ("POST", ["promotion", "payout"]) => {
            let mut payload = v.clone();
            let fields = payload.as_object_mut().ok_or_else(|| bad("JSON 格式无效"))?;
            fields.insert("requestKey".into(), json!(key));
            promotion::request_payout(s, uid, &payload).await?
        }
        ("POST",["developer"])=>{
            match st(&v,"action") {
                "sendCode" => auth::throttle(format!("developer-send-ip:{}",auth::client_ip(h)),8)?,
                "reveal" => auth::throttle(format!("developer-check-ip:{}",auth::client_ip(h)),30)?,
                _ => {}
            }
            developer::change(s,uid,&v).await?
        },
        ("POST", ["orders", oid, "alipay"]) if v == json!({}) => epay::purchase(s,uid,oid).await?,
        ("POST", ["epay","orders",oid,"resume"]) => epay::resume(&s.db,uid,oid).await?,
        ("POST", ["me","challenge"]) => challenge::issue(&s.db,uid,h,&v,admin).await?,
        ("POST", ["me","challenge","verify"]) => challenge::verify(h,&v)?,
        ("PATCH", ["admin","challenge"]) => challenge::configure(&s.db,uid,&v).await?,
        ("PATCH", ["admin","branding"]) => branding::update(&s.db,uid,&v).await?,
        ("PATCH", ["admin","transfer-plugin"]) => plugins::transfer::configure(s,uid,&v).await?,
        ("PATCH", ["admin","recharge-channels"]) => recharge::configure(&s.db,uid,&v).await?,
        ("POST", ["admin","recharges",oid]) => recharge::review(s,uid,oid,&v).await?,
        ("POST", ["epay","orders",oid,"proof"]) => recharge::submit(&s.db,uid,oid,&v).await?,
        ("PATCH", ["admin","epay-fees"]) => epay::configure_fees(&s.db,uid,&v).await?,
        ("POST", ["me","email-code"]) => challenge::send_code(s,uid,h,&v).await?,
        ("PATCH", ["me","email"]) => challenge::change_email(s,uid,h,&v).await?,
        ("POST", ["epay", "orders"]) => epay::create(&s.db, uid, key, &v).await?,
        ("POST", ["identity", "start"]) => customer_view::identity(identity::start(s, uid, &v, key).await?),
        ("POST", ["identity", "query"]) => customer_view::identity(identity::query(s, uid, &v).await?),
        ("POST", ["admin","ownedMofang","power"]) => plugins::mofang::owned::control(s,uid,key,&v).await?,
        ("POST", ["admin", "mail", "test"]) => {
            challenge::check(&s.db,h,&v,"test").await?;
            let mut fields=v.clone();
            fields.as_object_mut().unwrap().remove("challenge");
            mailer::test(s,uid,&fields,key).await?
        },
        ("POST", ["admin","credits","legacy"])=> customers::legacy_balance(s,uid,&v).await?,
        ("POST", ["admin","customers","detail"])=> customers::detail(s,&v).await?,
        ("POST", ["instances",rid,"traffic"])=> traffic::charge(s,uid,rid,key,&v).await?,
        ("POST", ["admin", "customers"]) => customers::list(&s.db, &v).await?,
        ("POST", ["admin", "customers", "history"]) => customers::history(&s.db, &v).await?,
        ("POST", ["admin", "legacy", "orders"]) => customers::archived_orders(&s.db, &v).await?,
        ("POST", ["quotes"]) => market::quote(s, uid, &v, None).await?,
        ("POST", ["instances", rid, "renewal-quotes"]) => {
            market::quote(s, uid, &v, Some(rid)).await?
        }
        ("POST", ["admin","providers","connections",action]) => connections::manage(s,uid,action,&v).await?,
        ("POST", ["admin","providers","stop"]) => gate::stop(s,uid,&v).await?,
        ("POST", ["admin", "providers", "profile"]) => rain::update(s, uid, &v).await?,
        ("POST", ["admin", "rain", "test"]) => rain::test().await?,
        ("POST",["admin","rain","trial"]) => gate::trial_policy(s,uid,Some(&v)).await?,
        ("POST", ["admin", "rain", "discover"]) => rain::discover::run(s, uid).await?,
        ("POST", ["admin", "rain", "import"]) => rain::discover::import(s, uid, &v).await?,
        ("POST", ["admin", "rain", "key"]) => rain::discover::key(s, uid, &v).await?,
        ("POST", ["admin", "rain", "sync"]) => rain::sync(s, uid, false).await?,
        ("POST", ["admin", "offers", "assign"]) => rain::assign(s, uid, &v).await?,
        ("POST", ["admin", "providers", "test"]) => {
            market::catalog(s).await?;
            let mut message = "已连接上游".to_owned();
            if let Some(p) = &s.up {
                let at=now();
                let result=remote::preflight(p,0).await;
                gate::record(s,at,result.as_ref().ok().and_then(|v|v["balance"].as_i64())).await?;
                let info=result.map_err(|_|upstream())?;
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
        ("POST", ["admin", "offers", "import"]) if connections::dynamic(st(&v,"connection")) => connections::import(s,uid,&v).await?,
        ("POST", ["admin", "offers", "import"]) => {
            rain::allow(s, "primary").await?;
            market::import(s, uid, field(&v, "pid", 25)?).await?
        }
        ("POST", ["admin","instances",rid,"manage"]) => manage::change(s,uid,rid,&v,key).await?,
        ("POST", ["instances",rid,"maintenance"])=>rain::after::maintenance::request(s,uid,rid,&v,key).await?,
        ("POST", ["instances",rid,"maintenance-result"])=>rain::after::maintenance::result(s,uid,rid,&v).await?,
        ("POST", ["instances", rid, "actions"]) => worker::action(s, uid, rid, &v, key).await?,
        ("POST", ["instances", rid, "access"]) => worker::access(s, uid, rid, &v).await?,
        ("POST", ["admin", "jobs", jid, "review"]) => {
            auth::confirm_sensitive(s, uid, &v).await?;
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
    if site_ops::impersonation_token(request.headers()).is_some() {
        let path = request.uri().path().strip_prefix("/api/v1/").unwrap_or("");
        if site_ops::impersonation_blocks(request.method().as_str(),path) || path.starts_with("auth/qq/callback/") || path=="epay/notify" {
            return (StatusCode::FORBIDDEN,[(header::CACHE_CONTROL,"private, no-store")],Json(json!({"code":"IMPERSONATION_READ_ONLY","message":"代登录仅限只读客户视图"}))).into_response();
        }
    }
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
 ("content-security-policy","default-src 'self'; base-uri 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https://q1.qlogo.cn; font-src 'self' data:; object-src 'none'; frame-ancestors 'none'; form-action 'self'")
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
        "admin.password"=>"RUSTIDC_ADMIN_PASSWORD","rainyun.key"=>"RUSTIDC_RAINYUN_KEY","rainyun.key.type"=>"RUSTIDC_RAINYUN_KEY_TYPE",
        "catalog.mode"=>"RUSTIDC_CATALOG_MODE",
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
static DRAINING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn draining() -> bool { DRAINING.load(std::sync::atomic::Ordering::Acquire) }

// Keep asynchronous account mail independent of HTTP response timing, but
// join all outstanding sends after the last handler has returned.
static MAIL: std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>> = std::sync::Mutex::new(Vec::new());
fn spawn_mail<F: std::future::Future + Send + 'static>(send: F) {
    let mut tasks = MAIL.lock().unwrap();
    tasks.retain(|task| !task.is_finished());
    tasks.push(tokio::spawn(async move { let _ = send.await; }));
}

#[tokio::main(worker_threads = 3)]
async fn main() -> Result<()> {
    let cmd = env::args().nth(1).unwrap_or("serve".into());
    #[cfg(feature="rain-rehearsal")]
    anyhow::ensure!(cmd=="rain-rehearse"&&secret("rainyun.key").as_deref()==Some("fixture")&&rain::after::only()&&!config_root().join("rain.purchase").exists(),"仅允许隔离演练配置");
    if cmd == "check-origin" {
        endpoints::init(0)?;
        println!("site.origin OK");
        return Ok(());
    }
    let panel=env::var("RUSTIDC_DB_NAME").ok();
    let options=if let Some(database)=panel.as_deref(){
        anyhow::ensure!(!database.is_empty() && database.bytes().all(|c|c.is_ascii_alphanumeric() || c==b'_'),"invalid database name");
        sqlx::mysql::MySqlConnectOptions::new().host("127.0.0.1").database(database)
            .username(&env::var("RUSTIDC_DB_USER")?).password(&env::var("RUSTIDC_DB_PASSWORD")?)
    }else{
        secret(if cmd=="migrate" {"migrate.url"}else{"db.url"}).context("database config missing")?.parse()?
    };
    let db=MySqlPoolOptions::new().max_connections(24).min_connections(2).idle_timeout(Duration::from_secs(300)).acquire_timeout(Duration::from_secs(8))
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
    if cmd == "mail-test" { endpoints::init(0)?; return mailer::cli(&db).await; }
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
            && (cfg!(feature = "lab") || (secret("procurement").as_deref() == Some("authorized") && gate::configured(&merchant))),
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
    rain::wire::init(&s.db);
    #[cfg(feature="rain-rehearsal")]
    if cmd=="rain-rehearse"{
        use std::io::Read;
        eprintln!("隔离演练，仅查询目录与报价");
        let mut data=Vec::new();
        std::io::stdin().take(2_000_001).read_to_end(&mut data)?;
        anyhow::ensure!(data.len()<=2_000_000,"目录过大");
        let v:V=serde_json::from_slice(&data)?;
        anyhow::ensure!(matches!(st(&v,"action"),"import"|"stock"|"full"),"无效演练");
        println!("{}",rain::catalog::sync(&s,&v,"system").await?);
        return Ok(());
    }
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
    anyhow::ensure!(schema_ready(&s.db).await, "database migrations missing or changed");
    transient::lock("startup")?;
    developer::initialize(&s.db, std::path::Path::new(&web)).await?;
    workspace::validate(&web)?;
    let app = Router::new()
        .route("/site-logo",get(branding::logo))
        .route("/workspace/",get(workspace::handle))
        .route("/workspace/{*file}",get(workspace::handle))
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
        .route("/node/v1",axum::routing::post(native::poll).layer(DefaultBodyLimit::max(16*1024*1024)))
        .route("/node/v1/enroll",axum::routing::post(native::enroll).layer(DefaultBodyLimit::max(4096)))
        .route("/api/v1/native/files",axum::routing::post(api).layer(DefaultBodyLimit::max(16*1024*1024)))
        .route("/api/v1/me/avatar", avatar_routes())
        .route("/api/v1/tickets/{tid}/attachments", attachment_routes())
        .route("/api/v1/admin/branding",axum::routing::any(api).layer(DefaultBodyLimit::max(500_000)))
        .route("/api/v1/admin/rain/trial",axum::routing::any(api).layer(DefaultBodyLimit::max(2_000_000)))
        .route("/api/v1/admin/transfer-plugin",axum::routing::any(api).layer(DefaultBodyLimit::max(810_000)))
        .route("/api/v1/epay/orders/{id}/proof",axum::routing::post(api).layer(DefaultBodyLimit::max(810_000)))
        .layer(axum::middleware::from_fn(branding::render))
        .layer(axum::middleware::from_fn(headers))
        .with_state(s.clone());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let mut deadline = stop_rx.clone();
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let worker = tokio::spawn(worker::run(s.clone(), stop_rx));
    println!("rustidc listening on loopback {port}");
    let finish = async move {
        let http = axum::serve(listener, app).with_graceful_shutdown(async move {
            tokio::select! {_=term.recv()=>(),_=tokio::signal::ctrl_c()=>()}
            DRAINING.store(true, std::sync::atomic::Ordering::Release);
            let _ = stop_tx.send(true);
        }).await;
        let mail = std::mem::take(&mut *MAIL.lock().unwrap());
        for task in mail { let _ = task.await; }
        if worker.await.is_err() { eprintln!("warning: worker stopped unexpectedly"); }
        s.db.close().await;
        http
    };
    let http = tokio::select! {
        result = finish => result,
        _ = async {
            let _ = deadline.changed().await;
            tokio::time::sleep(Duration::from_secs(28)).await;
        } => anyhow::bail!("shutdown deadline exceeded, verify pending jobs: {}",worker::in_flight_jobs()),
    };
    http?;
    Ok(())
}
