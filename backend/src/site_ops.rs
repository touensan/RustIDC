use super::*;

const SITE: &str = "site.settings";

fn defaults() -> V {
    json!({"siteName":branding::current().name,"subtitle":"企业级云基础设施管理平台","logoUrl":"","faviconUrl":"",
        "seoTitle":branding::current().name,"seoDescription":"","icpNumber":"","supportContact":"",
        "requireEmailVerifyOnRegister":true,"emailCodeLoginEnabled":true,
        "registrationOpen":true,"maintenanceMode":false,"maintenanceMessage":"系统例行维护中，请稍后再试",
        "requireIdentityBeforeOrder":false,"upstreamBalanceAlertFen":10000})
}

fn merge(mut site: V, patch: &V) -> Result<V> {
    // Whitelist persisted fields. In particular, never persist the password or MFA code.
    for (key, value) in site.as_object_mut().unwrap() {
        let Some(input) = patch.get(key.as_str()) else { continue };
        if value.is_boolean() {
            *value = json!(input.as_bool().ok_or_else(|| bad("站点开关格式错误"))?);
        } else if key == "upstreamBalanceAlertFen" {
            *value = json!(input.as_i64().filter(|n| *n >= 0).ok_or_else(|| bad("余额预警金额无效"))?);
        } else {
            let text = input.as_str().ok_or_else(|| bad("站点字段格式错误"))?.trim();
            let max = match key.as_str() {
                "logoUrl" | "faviconUrl" => 2048,
                "seoDescription" | "maintenanceMessage" => 500,
                _ => 160,
            };
            if text.chars().count() > max || text.chars().any(char::is_control)
                || (matches!(key.as_str(), "siteName" | "maintenanceMessage") && text.is_empty())
            {
                return Err(bad("站点字段为空或超出限制"));
            }
            if matches!(key.as_str(), "logoUrl" | "faviconUrl") && !text.is_empty()
                && !(text.starts_with('/') && !text.starts_with("//") && !text.contains('\\'))
                && !reqwest::Url::parse(text).is_ok_and(|url| url.scheme()=="https" && url.has_host()
                    && url.username().is_empty() && url.password().is_none())
            {
                return Err(bad("图标地址须为站内路径或 HTTPS 地址"));
            }
            *value = json!(text);
        }
    }
    Ok(site)
}

pub async fn admin_get_site(db: &Pool) -> Result<V> {
    merge(defaults(), &setting(db, SITE).await?)
}

pub async fn public_site(db: &Pool) -> Result<V> {
    let mut site = admin_get_site(db).await?;
    site.as_object_mut().unwrap().remove("upstreamBalanceAlertFen");
    if rain::after::only(){
        let rules=setting(db,rain::after::TIERS).await?;
        site["identityNote"]=json!(rules["identityNote"].as_str().unwrap_or("本站未强制实名认证"));
    }
    site["agreements"] = agreements(db, false, true).await?;
    Ok(site)
}

pub async fn admin_save_site(s: &App, uid: &str, v: &V) -> Result<V> {
    if !v.is_object() { return Err(bad("站点配置无效")); }
    let before = admin_get_site(&s.db).await?;
    let requested = merge(before.clone(), v)?;
    let confirmed = requested["maintenanceMode"] != before["maintenanceMode"];
    if confirmed { auth::confirm_sensitive(s, uid, v).await?; }
    let _guard = branding::WRITE.lock().await;
    let mut t = s.db.begin().await?;
    let current = merge(defaults(), &desk::locked(&mut t, SITE).await?)?;
    let site = merge(current.clone(), v)?;
    if !confirmed && site["maintenanceMode"] != current["maintenanceMode"] {
        return Err(conflict());
    }
    let brand = if site["siteName"] != current["siteName"] {
        Some(branding::stage(&mut t, &json!({"name":site["siteName"],"revision":branding::info()["revision"]})).await?)
    } else { None };
    let mut saved = site.clone();
    saved.as_object_mut().unwrap().remove("siteName");
    save(&mut t, SITE, &saved).await?;
    let changed: Vec<_> = site.as_object().unwrap().keys()
        .filter(|k| current[k.as_str()] != site[k.as_str()]).cloned().collect();
    audit(&mut t, uid, "保存站点配置", SITE, &changed.join(",")).await?;
    t.commit().await?;
    if let Some(b) = brand { branding::set(b); }
    Ok(site)
}

pub async fn is_maintenance(db: &Pool) -> Result<Option<String>> {
    let site = admin_get_site(db).await?;
    Ok((site["maintenanceMode"] == true).then(|| st(&site, "maintenanceMessage").to_owned()))
}

// Paths are relative to /api/v1, as in main::dispatch.
pub async fn check_maintenance_in_tx(t: &mut Tx<'_>) -> Result<()> {
    let raw = scalar::<_,String>("SELECT body FROM config_store WHERE item=? LOCK IN SHARE MODE")
        .bind(SITE).fetch_optional(&mut **t).await?;
    if let Some(raw) = raw {
        let site = merge(defaults(), &parse(raw)?)?;
        if site["maintenanceMode"] == true {
            return Err(fail_detail(503,"MAINTENANCE",st(&site,"maintenanceMessage").to_owned(),V::Null));
        }
    }
    Ok(())
}

pub fn maintenance_blocks(method: &str, path: &str) -> bool {
    if method != "POST" { return false; }
    if let Some(route) = path.strip_prefix("supply/") {
        return downstream::canonical_route(route)=="orders";
    }
    matches!(path.split('/').collect::<Vec<_>>().as_slice(),
        ["auth", "register"] | ["auth", "register", "email-code"] | ["auth", "qq", "register"] | ["orders"] | ["open","orders"]
        | ["instances", _, "upgrade" | "renew" | "stock-renew" | "traffic"]
        | ["open","instances", _, "renew" | "stock-renew"]
        | ["exchange", _, "buy" | "accept"] | ["exchange", _, "push","accept"]
        | ["open","exchange", _, "buy"])
}

async fn agreements(db: &Pool, admin: bool, summary: bool) -> Result<V> {
    let body = if summary { "" } else { ",body" };
    let filter = if admin { "" } else { "WHERE active=1" };
    let sql = format!("SELECT id,kind,version_tag,title,active,published_by,created{body}
        FROM agreement_versions {filter} ORDER BY created DESC,id");
    let mut items = Vec::new();
    for r in q(&sql).fetch_all(db).await? {
        let mut item = json!({"id":r.get::<String,_>(0),"kind":r.get::<String,_>(1),
            "versionTag":r.get::<String,_>(2),"title":r.get::<String,_>(3),
            "active":r.get::<i8,_>(4)!=0,"created":r.get::<i64,_>(6)});
        if admin { item["publishedBy"] = json!(r.get::<String,_>(5)); }
        if !summary { item["body"] = json!(r.get::<String,_>(7)); }
        items.push(item);
    }
    Ok(V::Array(items))
}

pub async fn public_agreements(db: &Pool) -> Result<V> {
    agreements(db, false, false).await
}

pub async fn admin_agreements(db: &Pool) -> Result<V> {
    agreements(db, true, false).await
}

pub async fn record_registration_agreements_in_tx(t: &mut Tx<'_>, uid: &str, ip: &str, v: &V) -> Result<()> {
    check_maintenance_in_tx(t).await?;
    let required = || fail(400,"AGREEMENT_REQUIRED","请阅读并接受当前生效的服务协议和隐私政策");
    let mut ids = std::collections::HashSet::new();
    if let Some(raw) = v.get("acceptedAgreementIds") {
        for value in raw.as_array().ok_or_else(required)? {
            ids.insert(value.as_str().ok_or_else(required)?);
        }
    }
    let rows = q("SELECT id,kind,version_tag FROM agreement_versions
        WHERE active=1 AND kind IN ('tos','privacy','refund') LOCK IN SHARE MODE")
        .fetch_all(&mut **t).await?;
    if !["tos","privacy"].iter().all(|kind| rows.iter().any(|r| r.get::<&str,_>(1)==*kind)) {
        return Err(fail(503,"AGREEMENT_CONFIG_MISSING","服务协议或隐私政策尚未配置"));
    }
    for row in rows {
        let aid: String = row.try_get(0)?;
        let kind: String = row.try_get(1)?;
        if !ids.remove(aid.as_str()) {
            if kind == "refund" { continue; }
            return Err(required());
        }
        q("INSERT INTO agreement_acceptances(id,uid,agreement_id,kind,version_tag,ip,accepted_at) VALUES(?,?,?,?,?,?,?)")
            .bind(id("A")).bind(uid).bind(aid).bind(kind).bind(row.try_get::<String,_>(2)?)
            .bind(ip).bind(now()).execute(&mut **t).await?;
    }
    if !ids.is_empty() { return Err(required()); }
    Ok(())
}

pub async fn customer_group(db: &Pool, uid: &str) -> Result<(String,String,i64)> {
    let row = q("SELECT id,name,CAST(discount_bps AS SIGNED) FROM customer_groups
        WHERE id=COALESCE((SELECT group_id FROM customer_restrictions WHERE uid=?),'grp_default')")
        .bind(uid).fetch_optional(db).await?;
    let Some(r) = row else { return Ok(("grp_default".into(),"默认客户组".into(),10000)); };
    let rate = r.try_get::<i64,_>(2)?;
    if !(7500..=10000).contains(&rate) { return Err(conflict()); }
    Ok((r.try_get(0)?,r.try_get(1)?,rate))
}

pub async fn customer_accept_agreement(s: &App, uid: &str, h: &HeaderMap, v: &V) -> Result<V> {
    let aid = field(v, "agreementId", 40)?;
    let mut t = s.db.begin().await?;
    let r = q("SELECT id,kind,version_tag FROM agreement_versions WHERE id=? AND active=1 LOCK IN SHARE MODE")
        .bind(aid).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    let aid: String = r.get(0);
    q("INSERT INTO agreement_acceptances(id,uid,agreement_id,kind,version_tag,ip,accepted_at)
       VALUES(?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE id=id")
        .bind(id("A")).bind(uid).bind(&aid).bind(r.get::<String,_>(1)).bind(r.get::<String,_>(2))
        .bind(auth::client_ip(h)).bind(now()).execute(&mut *t).await?;
    t.commit().await?;
    Ok(json!({"agreementId":aid,"accepted":true}))
}

pub async fn admin_publish_agreement(s: &App, uid: &str, v: &V) -> Result<V> {
    let kind = field(v, "kind", 24)?;
    if !matches!(kind, "tos" | "privacy" | "refund") { return Err(bad("协议类型无效")); }
    let version = field(v, "versionTag", 32)?;
    let title = field(v, "title", 120)?;
    let body = field(v, "body", 100_000)?;
    let aid = id("A");
    let mut t = s.db.begin().await?;
    // The seeded immutable v1.0 row serializes all publishers of this kind.
    q("SELECT id FROM agreement_versions WHERE kind=? AND version_tag='v1.0' FOR UPDATE")
        .bind(kind).fetch_one(&mut *t).await?;
    q("UPDATE agreement_versions SET active=0 WHERE kind=? AND active=1")
        .bind(kind).execute(&mut *t).await?;
    q("INSERT INTO agreement_versions(id,kind,version_tag,title,body,published_by,created) VALUES(?,?,?,?,?,?,?)")
        .bind(&aid).bind(kind).bind(version).bind(title).bind(body).bind(uid).bind(now()).execute(&mut *t).await?;
    audit(&mut t, uid, "发布协议", &aid, &format!("{kind} {version}")).await?;
    t.commit().await?;
    Ok(json!({"id":aid,"kind":kind,"versionTag":version,"active":true}))
}

async fn customer(t: &mut Tx<'_>, target_uid: &str) -> Result<MySqlRow> {
    let r = q("SELECT id,name,email,role_code FROM users WHERE id=? FOR UPDATE")
        .bind(target_uid).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    if r.get::<String,_>("role_code") != "user" {
        return Err(fail(403, "ADMIN_PROTECTED", "仅支持普通客户账户"));
    }
    Ok(r)
}

pub async fn admin_start_impersonation(s: &App, h: &HeaderMap, admin_uid: &str, target_uid: &str, v: &V) -> Result<V> {
    let reason = field(v, "reason", 240)?;
    if reason.chars().count() < 4 || reason.chars().any(char::is_control) {
        return Err(bad("请填写 4 到 240 字的代登录原因"));
    }
    auth::confirm_sensitive(s, admin_uid, v).await?;
    let mut t = s.db.begin().await?;
    let r = customer(&mut t, target_uid).await?;
    let target: String = r.get("id");
    check_login_in_tx(&mut t, &target).await?;
    if q("SELECT uid FROM customer_profiles WHERE uid=? AND disabled=1 LOCK IN SHARE MODE")
        .bind(&target).fetch_optional(&mut *t).await?.is_some() {
        return Err(fail(403,"DISABLED","账户已停用"));
    }
    let at = now();
    let expires = at + 15 * 60_000;
    let token = format!("{}{}", id(""), id(""));
    q("INSERT INTO impersonation_sessions(token_hash,admin_uid,target_uid,reason,expires_at,created)
       VALUES(?,?,?,?,?,?)").bind(impersonation_digest(h, &token)).bind(admin_uid).bind(&target).bind(reason)
        .bind(expires).bind(at).execute(&mut *t).await?;
    audit(&mut t, admin_uid, "开始只读代登录", &target, reason).await?;
    t.commit().await?;
    Ok(json!({"token":token,"expiresAt":expires,"adminUid":admin_uid,"readOnly":true,
        "targetUser":{"id":target,"name":r.get::<String,_>("name"),"email":r.get::<String,_>("email"),"admin":false}}))
}

pub fn impersonation_token(h: &HeaderMap) -> Option<&str> {
    h.get("x-impersonation-token").map(|v| v.to_str().unwrap_or(""))
        .or_else(|| auth::cookie(h, "impersonating"))
}

fn impersonation_digest(h: &HeaderMap, token: &str) -> String {
    hash(format!("{}:{token}", auth::token(h)))
}

pub async fn check_login_in_tx(t: &mut Tx<'_>, uid: &str) -> Result<()> {
    if q("SELECT uid FROM customer_restrictions WHERE uid=? AND block_login=1 LOCK IN SHARE MODE")
        .bind(uid).fetch_optional(&mut **t).await?.is_some() {
        return Err(fail(403,"CUSTOMER_RESTRICTED","当前账户已限制登录"));
    }
    Ok(())
}

// Require the caller's authenticated administrator ID to match the first tuple element.
pub async fn resolve_impersonation(db: &Pool, h: &HeaderMap, token: &str) -> Result<Option<(String, String, i64)>> {
    if token.len()!=64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) { return Ok(None); }
    let r = q("SELECT i.admin_uid,i.target_uid,i.expires_at FROM impersonation_sessions i
        JOIN users a ON a.id=i.admin_uid AND a.role_code='admin'
        JOIN users u ON u.id=i.target_uid AND u.role_code='user'
        LEFT JOIN customer_profiles p ON p.uid=a.id
        LEFT JOIN customer_profiles target ON target.uid=u.id
        LEFT JOIN customer_restrictions c ON c.uid=u.id
        WHERE COALESCE(c.block_login,0)=0 AND COALESCE(target.disabled,0)=0
        AND i.token_hash=? AND i.ended_at IS NULL AND i.expires_at>? AND COALESCE(p.disabled,0)=0")
        .bind(impersonation_digest(h, token)).bind(now()).fetch_optional(db).await?;
    Ok(r.map(|r| (r.get(0), r.get(1), r.get(2))))
}

pub async fn end_impersonation(s: &App, h: &HeaderMap) -> Result<V> {
    let token = impersonation_token(h).ok_or_else(missing)?;
    let mut t = s.db.begin().await?;
    let digest = impersonation_digest(h, token);
    let r = q("SELECT i.admin_uid,i.target_uid FROM impersonation_sessions i
        JOIN sessions a ON a.uid=i.admin_uid AND a.token=? AND a.expires>?
        WHERE i.token_hash=? AND i.ended_at IS NULL FOR UPDATE")
        .bind(auth::token(h)).bind(now()).bind(&digest).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    q("UPDATE impersonation_sessions SET ended_at=? WHERE token_hash=?")
        .bind(now()).bind(digest).execute(&mut *t).await?;
    audit(&mut t, &r.get::<String,_>(0), "结束只读代登录", &r.get::<String,_>(1), "").await?;
    t.commit().await?;
    Ok(json!({"ended":true}))
}

pub fn impersonation_blocks(method: &str, path: &str) -> bool {
    !matches!(method, "GET" | "HEAD" | "OPTIONS")
        && !(method == "POST" && path == "auth/impersonation/end")
}

pub async fn admin_groups(db: &Pool) -> Result<V> {
    Ok(V::Array(views::many(q("SELECT id,code,name,discount_bps discountBps,note,created,updated
        FROM customer_groups ORDER BY created,id").fetch_all(db).await?,
        "id code name note", "discountBps created updated")?))
}

fn note(v: &V, max: usize) -> Result<&str> {
    let n = st(v, "note").trim();
    if v.get("note").is_some_and(|x| !x.is_string()) || n.chars().count()>max || n.contains('\0') {
        return Err(bad("备注格式无效或过长"));
    }
    Ok(n)
}

pub async fn admin_save_group(s: &App, uid: &str, v: &V) -> Result<V> {
    let code = field(v, "code", 32)?;
    if !code.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c,b'_'|b'-')) {
        return Err(bad("客户组编码无效"));
    }
    let name = field(v, "name", 64)?;
    let bps = num(v, "discountBps");
    if !(7500..=10000).contains(&bps) { return Err(bad("客户组折扣须在 7500 至 10000 基点之间")); }
    let note = note(v, 200)?;
    let mut t = s.db.begin().await?;
    let at = now();
    let gid = if st(v, "id").is_empty() {
        let gid = id("G");
        q("INSERT INTO customer_groups(id,code,name,discount_bps,note,created,updated) VALUES(?,?,?,?,?,?,?)")
            .bind(&gid).bind(code).bind(name).bind(bps).bind(note).bind(at).bind(at).execute(&mut *t).await?;
        gid
    } else {
        let gid: String = scalar("SELECT id FROM customer_groups WHERE id=? FOR UPDATE")
            .bind(field(v,"id",40)?).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
        if (gid=="grp_default" && code!="default") || (gid=="grp_vip" && code!="vip") {
            return Err(bad("内置客户组编码不可修改"));
        }
        q("UPDATE customer_groups SET code=?,name=?,discount_bps=?,note=?,updated=? WHERE id=?")
            .bind(code).bind(name).bind(bps).bind(note).bind(at).bind(&gid).execute(&mut *t).await?;
        gid
    };
    audit(&mut t, uid, "保存客户组", &gid, &format!("{code} {bps} bps")).await?;
    t.commit().await?;
    Ok(json!({"id":gid,"code":code,"name":name,"discountBps":bps,"note":note}))
}

const FLAGS: [&str; 5] = ["blockLogin","blockOrder","blockWithdraw","blockExchange","blockApi"];

async fn restriction(t: &mut Tx<'_>, uid: &str) -> Result<V> {
    let r = q("SELECT block_login,block_order,block_withdraw,block_exchange,block_api,group_id,note,updated_by,updated
        FROM customer_restrictions WHERE uid=?").bind(uid).fetch_optional(&mut **t).await?;
    let mut out = json!({"uid":uid,"groupId":"grp_default","note":"","updatedBy":"","updated":0});
    for (i,key) in FLAGS.iter().enumerate() {
        out[*key] = json!(r.as_ref().is_some_and(|row| row.get::<i8,_>(i)!=0));
    }
    if let Some(row) = r {
        out["groupId"] = json!(row.get::<String,_>(5));
        out["note"] = json!(row.get::<String,_>(6));
        out["updatedBy"] = json!(row.get::<String,_>(7));
        out["updated"] = json!(row.get::<i64,_>(8));
    }
    Ok(out)
}

pub async fn admin_get_restriction(db: &Pool, target_uid: &str) -> Result<V> {
    let mut t = db.begin().await?;
    let r = customer(&mut t, target_uid).await?;
    let out = restriction(&mut t, &r.get::<String,_>(0)).await?;
    t.commit().await?;
    Ok(out)
}

pub async fn admin_save_restriction(s: &App, admin_uid: &str, target_uid: &str, v: &V) -> Result<V> {
    if !v.is_object() { return Err(bad("限制设置无效")); }
    let mut t = s.db.begin().await?;
    let uid: String = customer(&mut t, target_uid).await?.get(0);
    let mut out = restriction(&mut t, &uid).await?;
    if v.get("groupId").is_some() {
        let gid: String = scalar("SELECT id FROM customer_groups WHERE id=? LOCK IN SHARE MODE")
            .bind(field(v,"groupId",40)?).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
        out["groupId"] = json!(gid);
    }
    if v.get("note").is_some() { out["note"] = json!(note(v,300)?); }
    for key in FLAGS {
        if let Some(value) = v.get(key) {
            out[key] = json!(value.as_bool().ok_or_else(|| bad("限制开关格式无效"))?);
        }
    }
    let at = now();
    out["updatedBy"] = json!(admin_uid);
    out["updated"] = json!(at);
    let mut insert = q("INSERT INTO customer_restrictions(uid,group_id,block_login,block_order,block_withdraw,
        block_exchange,block_api,note,updated_by,updated) VALUES(?,?,?,?,?,?,?,?,?,?)
        ON DUPLICATE KEY UPDATE group_id=VALUES(group_id),block_login=VALUES(block_login),block_order=VALUES(block_order),
        block_withdraw=VALUES(block_withdraw),block_exchange=VALUES(block_exchange),block_api=VALUES(block_api),
        note=VALUES(note),updated_by=VALUES(updated_by),updated=VALUES(updated)")
        .bind(&uid).bind(st(&out,"groupId"));
    for key in FLAGS { insert = insert.bind(out[key]==true); }
    insert.bind(st(&out,"note")).bind(admin_uid).bind(at).execute(&mut *t).await?;
    if out["blockLogin"]==true {
        auth::delete_sessions(&mut t, &uid, None, None).await?;
        q("UPDATE impersonation_sessions SET ended_at=? WHERE target_uid=? AND ended_at IS NULL")
            .bind(at).bind(&uid).execute(&mut *t).await?;
    }
    let blocked: Vec<_> = FLAGS.into_iter().filter(|k| out[*k]==true).collect();
    audit(&mut t, admin_uid, "设置客户限制", &uid, &format!("{} {:?}", st(&out,"groupId"),blocked)).await?;
    t.commit().await?;
    Ok(out)
}

fn enforce(flags: [bool;5], action: &str) -> Result<()> {
    let (index, msg) = match action {
        "login" => (0,"当前账户已限制登录"),
        "order" => (1,"当前账户已限制下单"),
        "withdraw" => (2,"当前账户已限制提现"),
        "exchange" => (3,"当前账户已限制交易"),
        "api" | "open-api" => (4,"当前账户已限制 API 访问"),
        _ => return Err(bad("未知限制操作")),
    };
    if flags[index] { return Err(fail(403, "CUSTOMER_RESTRICTED", msg)); }
    Ok(())
}

pub async fn restriction_in_tx(t: &mut Tx<'_>, uid: &str, action: &str) -> Result<()> {
    let r = q("SELECT block_login,block_order,block_withdraw,block_exchange,block_api
        FROM customer_restrictions WHERE uid=? LOCK IN SHARE MODE")
        .bind(uid).fetch_optional(&mut **t).await?;
    enforce(std::array::from_fn(|i| r.as_ref().is_some_and(|row| row.get::<i8,_>(i)!=0)), action)
}

pub async fn check_restriction(db: &Pool, uid: &str, action: &str) -> Result<()> {
    let r = q("SELECT block_login,block_order,block_withdraw,block_exchange,block_api
        FROM customer_restrictions WHERE uid=?").bind(uid).fetch_optional(db).await?;
    enforce(std::array::from_fn(|i| r.as_ref().is_some_and(|row| row.get::<i8,_>(i)!=0)), action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maintenance_routes() {
        for path in ["admin/site","health/live","health/ready","epay/notify","auth/login","orders/B/pay","orders/B/refund-request","instances/I/cancel","exchange/E/withdraw","exchange/E/push/decline"] {
            assert!(!maintenance_blocks("POST",path));
            assert!(!maintenance_blocks("GET",path));
        }
        for path in ["supply/orders","supply/api/v1/supply/orders/","orders","auth/register","auth/register/email-code","auth/qq/register","open/orders",
            "instances/I/upgrade","instances/I/renew","instances/I/traffic","open/instances/I/renew",
            "instances/I/stock-renew","open/instances/I/stock-renew","exchange/E/buy","exchange/E/accept",
            "exchange/E/push/accept","open/exchange/E/buy"] {
            assert!(maintenance_blocks("POST",path));
            assert!(!maintenance_blocks("GET",path));
        }
    }

    #[test]
    fn read_only_impersonation() {
        for path in ["orders/B/pay","epay/orders","me/password","admin/mfa/setup","wallet",
            "promotion/withdraw","exchange/E/buy","developer/keys","future/mutation"] {
            for method in ["POST","PUT","PATCH","DELETE"] {
                assert!(impersonation_blocks(method,path));
            }
        }
        assert!(!impersonation_blocks("GET","orders"));
        assert!(!impersonation_blocks("POST","auth/impersonation/end"));
    }

    #[test]
    fn independent_restrictions() {
        for (i,action) in ["login","order","withdraw","exchange","api"].iter().enumerate() {
            for j in 0..5 {
                let mut flags = [false;5];
                flags[j] = true;
                assert_eq!(enforce(flags,action).is_err(),i==j);
            }
        }
        assert!(enforce([false;5],"unknown").is_err());
    }

    #[test]
    fn auth_settings_are_strict_booleans() {
        for key in ["requireEmailVerifyOnRegister", "emailCodeLoginEnabled"] {
            assert_eq!(merge(defaults(), &json!({})).unwrap()[key], true);
            assert_eq!(merge(defaults(), &json!({(key):false})).unwrap()[key], false);
            for invalid in [json!("false"), json!(1), V::Null] {
                assert!(merge(defaults(), &json!({(key):invalid})).is_err());
            }
        }
    }

    #[test]
    fn settings_exclude_confirmation_fields() {
        let site = merge(defaults(), &json!({"password":"secret","totpCode":"code","registrationOpen":false})).unwrap();
        assert!(site.get("password").is_none() && site.get("totpCode").is_none());
        assert_eq!(site["registrationOpen"],false);
        assert!(merge(defaults(), &json!({"logoUrl":"javascript:alert(1)"})).is_err());
    }
}
