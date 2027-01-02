use super::*;

// Keep the two identity domains separate, even when email addresses coincide.
// Only current accounts have wallets and a role.
const CURRENT: &str = r#"
 SELECT 'current' AS origin, COALESCE(p.legacy_source,'') AS source, u.id, u.name, u.email,
        u.role_code AS role, '' AS status, u.created, w.balance, w.frozen,
        COALESCE(i.n,0) AS instances, COALESCE(o.n,0) AS orders,
        CAST(COALESCE(o.spent,0) AS SIGNED) AS spent, COALESCE(p.phone,'') phone,COALESCE(p.disabled,0) disabled,COALESCE(p.points,0) points,COALESCE(p.revision,0) revision,
        n.account_no AS accountNo, p.legacy_id AS legacyId, (SELECT a.state FROM identity_attempts a WHERE a.uid=u.id ORDER BY consent_at DESC LIMIT 1) AS identityState
 FROM users u LEFT JOIN account_numbers n ON n.uid=u.id JOIN wallets w ON w.uid=u.id LEFT JOIN customer_profiles p ON p.uid=u.id
 LEFT JOIN (SELECT uid, COUNT(*) n FROM instances GROUP BY uid) i ON i.uid=u.id
 LEFT JOIN (SELECT uid, COUNT(*) n, SUM(captured) spent FROM orders GROUP BY uid) o ON o.uid=u.id"#;

const LEGACY: &str = r#"
 SELECT 'legacy' AS origin, c.source, CAST(c.client_id AS CHAR) AS id,
        COALESCE(p.display_name,c.display_name) AS name, COALESCE(p.contact_email,c.email) AS email, NULL AS role, c.status,
        CAST(UNIX_TIMESTAMP(c.created_at)*1000 AS SIGNED) AS created,
        NULL AS balance, NULL AS frozen, NULL AS instances, COALESCE(o.n,0) AS orders,
        NULL AS spent,COALESCE(p.phone,'') phone,COALESCE(p.disabled,0) disabled,COALESCE(p.points,0) points,COALESCE(p.revision,0) revision,
        NULL AS accountNo,c.client_id AS legacyId, NULL AS identityState
 FROM legacy_customers c LEFT JOIN customer_profiles p ON p.legacy_source=c.source AND p.legacy_id=c.client_id
 LEFT JOIN (SELECT source, client_id, COUNT(*) n FROM legacy_orders GROUP BY source, client_id) o
 ON o.source=c.source AND o.client_id=c.client_id WHERE p.uid IS NULL"#;

fn paging(v: &V) -> (i64, i64) {
    let size = v["size"].as_i64().unwrap_or(20).clamp(1, 100);
    let page = num(v, "page").clamp(1, 1_000_000);
    (size, (page - 1) * size)
}

pub async fn list(db: &Pool, v: &V) -> Result<V> {
    let (size, offset) = paging(v);
    let query = st(v, "query").trim();
    if query.chars().count() > 254 {
        return Err(bad("搜索内容过长"));
    }
    let base = match st(v, "origin") {
        "current" => CURRENT.to_owned(),
        "legacy" => LEGACY.to_owned(),
        "" => format!("{CURRENT} UNION ALL {LEGACY}"),
        _ => return Err(bad("用户来源无效")),
    };
    let filter = match st(v, "filter") {
        "" => "1=1",
        "admin" => "role='admin'",
        "user" => "role<>'admin'",
        "frozen" => "frozen>0",
        "instances" => "instances>0",
        "empty" => "orders=0",
        "disabled" => "disabled=1",
        "enabled" => "disabled=0 AND origin='current'",
        "passed" => "identityState='passed'",
        "points" => "points>0",
        _ => return Err(bad("用户筛选无效")),
    };
    let sort = match st(v, "sort") {
        "" => "origin",
        "name" => "name",
        "email" => "email",
        "created" => "created",
        "orders" => "orders",
        "instances" => "instances",
        "balance" => "balance",
        "points" => "points",
        "disabled" => "disabled",
        "frozen" => "frozen",
        _ => return Err(bad("用户排序无效")),
    };
    let dir = if v["desc"] == true { "DESC" } else { "ASC" };
    // LOCATE treats %, _ and backslashes as literal search characters.
    let from = format!(
        "FROM ({base}) c WHERE {filter} AND
        (?='' OR LOCATE(LOWER(?),LOWER(CONCAT_WS(' ',id,name,email,phone,legacyId,accountNo)))>0)"
    );
    let mut tx = db.begin().await?;
    let total: i64 = scalar(&format!("SELECT COUNT(*) {from}"))
        .bind(query)
        .bind(query)
        .fetch_one(&mut *tx)
        .await?;
    let sql = format!(
        "SELECT * {from} ORDER BY {sort} {dir},created DESC,origin,source,id LIMIT ? OFFSET ?"
    );
    let mut rows = views::many(
        q(&sql)
            .bind(query)
            .bind(query)
            .bind(size)
            .bind(offset)
            .fetch_all(&mut *tx)
            .await?,
        "origin source id name email role status phone identityState",
        "created balance frozen instances orders spent disabled points revision legacyId accountNo",
    )?;
    let users = rows.iter().map(|r| {
        let uid = if r["origin"] == "legacy" {
            format!("legacy:{}:{}", st(r,"source"), st(r,"id"))
        } else { st(r,"id").to_owned() };
        (uid, st(r,"email").to_owned())
    }).collect::<Vec<_>>();
    for (row, avatar) in rows.iter_mut().zip(avatars::for_users(&mut tx, &users).await?) {
        row["avatar"] = avatar;
    }
    let stats = if v["stats"] == false {
        V::Null
    } else {
        let r = q("SELECT COUNT(*) AS activeCount,
            (SELECT COUNT(*) FROM legacy_customers l LEFT JOIN customer_profiles p ON p.legacy_source=l.source AND p.legacy_id=l.client_id WHERE p.uid IS NULL) AS legacyCount,
            (SELECT COUNT(DISTINCT uid) FROM instances) AS holders,
            CAST(COALESCE(SUM(balance),0) AS SIGNED) AS balance,
            CAST(COALESCE(SUM(frozen),0) AS SIGNED) AS frozen FROM wallets")
            .fetch_one(&mut *tx).await?;
        json!({"current":r.try_get::<i64,_>(0)?, "legacy":r.try_get::<i64,_>(1)?,
            "holders":r.try_get::<i64,_>(2)?, "balance":r.try_get::<i64,_>(3)?,
            "frozen":r.try_get::<i64,_>(4)?})
    };
    tx.commit().await?;
    Ok(json!({"rows":rows,"total":total,"stats":stats}))
}

pub async fn history(db: &Pool, v: &V) -> Result<V> {
    let source = field(v, "source", 48)?;
    let client = field(v, "clientId", 20)?
        .parse::<i64>()
        .map_err(|_| bad("原站用户编号无效"))?;
    let (size, offset) = paging(v);
    let mut tx = db.begin().await?;
    let total: i64 = scalar(
        "SELECT (SELECT COUNT(*) FROM legacy_orders o
        WHERE o.source=c.source AND o.client_id=c.client_id)
        FROM legacy_customers c WHERE c.source=? AND c.client_id=?",
    )
    .bind(source)
    .bind(client)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(missing)?;
    let rows = views::many(
        q("SELECT CAST(order_id AS CHAR) AS id, order_no AS orderNo, status, amount_fen AS amount,
            CAST(UNIX_TIMESTAMP(created_at)*1000 AS SIGNED) AS created
            FROM legacy_orders WHERE source=? AND client_id=?
            ORDER BY created_at DESC,order_id DESC LIMIT ? OFFSET ?")
            .bind(source).bind(client).bind(size).bind(offset).fetch_all(&mut *tx).await?,
        "id orderNo status", "amount created",
    )?;
    tx.commit().await?;
    Ok(json!({"rows":rows,"total":total}))
}

pub async fn archived_orders(db: &Pool, v: &V) -> Result<V> {
    let (size, offset) = paging(v);
    let query = st(v, "query").trim();
    if query.chars().count() > 254 {
        return Err(bad("搜索内容过长"));
    }
    let from = "FROM legacy_orders o LEFT JOIN legacy_customers c
        ON o.source=c.source AND o.client_id=c.client_id
        WHERE ?='' OR LOCATE(LOWER(?),LOWER(CONCAT_WS(' ',o.order_id,o.order_no,o.client_id,c.display_name,c.email,o.status)))>0";
    let mut tx = db.begin().await?;
    let total: i64 = scalar(&format!("SELECT COUNT(*) {from}"))
        .bind(query)
        .bind(query)
        .fetch_one(&mut *tx)
        .await?;
    let rows = views::many(q(&format!("SELECT o.source,CAST(o.order_id AS CHAR) AS id,o.order_no AS orderNo,
        CAST(o.client_id AS CHAR) AS clientId,c.display_name AS name, o.amount_fen AS amount,o.status,
        CAST(UNIX_TIMESTAMP(o.created_at)*1000 AS SIGNED) AS created {from}
        ORDER BY o.created_at DESC,o.source,o.order_id DESC LIMIT ? OFFSET ?"))
        .bind(query).bind(query).bind(size).bind(offset).fetch_all(&mut *tx).await?,
        "source id orderNo clientId name status", "amount created")?;
    tx.commit().await?;
    Ok(json!({"rows":rows,"total":total}))
}

// Historical imports stay immutable. Contact corrections, points and the optional
// new login share one durable profile even after activation.
async fn target(t: &mut Tx<'_>, v: &V, write: bool) -> Result<(String, Option<String>)> {
    let who = field(v, "id", 40)?;
    let lock = if write { " FOR UPDATE" } else { "" };
    match st(v, "origin") {
        "current" => {
            let r = q(&format!("SELECT id,role_code FROM users WHERE id=?{lock}"))
                .bind(who)
                .fetch_optional(&mut **t)
                .await?
                .ok_or_else(missing)?;
            if write && r.get::<String, _>(1) == "admin" {
                return Err(bad("请通过管理员安全设置维护管理账户"));
            }
            let uid = r.get::<String, _>(0);
            let k = scalar::<_, String>(&format!(
                "SELECT customer_key FROM customer_profiles WHERE uid=?{lock}"
            ))
            .bind(&uid)
            .fetch_optional(&mut **t)
            .await?
            .unwrap_or_else(|| uid.clone());
            if write {
                q("INSERT INTO customer_profiles(customer_key,uid) VALUES(?,?) ON DUPLICATE KEY UPDATE revision=revision").bind(&k).bind(&uid).execute(&mut **t).await?;
            }
            Ok((k, Some(uid)))
        }
        "legacy" => {
            let n = who.parse::<i64>().map_err(|_| missing())?;
            let src = scalar::<_, String>(
                "SELECT source FROM legacy_customers WHERE source=? AND client_id=?",
            )
            .bind(field(v, "source", 48)?)
            .bind(n)
            .fetch_optional(&mut **t)
            .await?
            .ok_or_else(missing)?;
            let k = format!("legacy:{src}:{n}");
            if write {
                q("INSERT INTO customer_profiles(customer_key,legacy_source,legacy_id) VALUES(?,?,?) ON DUPLICATE KEY UPDATE revision=revision")
                .bind(&k).bind(&src).bind(n).execute(&mut **t).await?;
            }
            if scalar::<_, Option<String>>(&format!(
                "SELECT uid FROM customer_profiles WHERE customer_key=?{lock}"
            ))
            .bind(&k)
            .fetch_optional(&mut **t)
            .await?
            .flatten()
            .is_some()
            {
                return Err(conflict());
            }
            Ok((k, None))
        }
        _ => Err(missing()),
    }
}
pub async fn detail(s: &App, v: &V) -> Result<V> {
    let mut t = s.db.begin().await?;
    let (k, uid) = target(&mut t, v, false).await?;
    let memo = scalar::<_, String>("SELECT memo FROM customer_profiles WHERE customer_key=?")
        .bind(&k)
        .fetch_optional(&mut *t)
        .await?
        .unwrap_or_default();
    let points=views::many(q("SELECT actor,delta,remaining,reason,created FROM point_entries WHERE customer_key=? ORDER BY created DESC LIMIT 50")
        .bind(&k).fetch_all(&mut *t).await?,"actor reason","delta remaining created")?;
    let events=views::many(q("SELECT actor,action_name AS action,detail,created FROM audit_events WHERE target=? OR target=? ORDER BY created DESC LIMIT 30")
        .bind(&k).bind(&uid).fetch_all(&mut *t).await?,"actor action detail","created")?;
    t.commit().await?;
    let mut out = json!({"memo":memo,"entries":points,"events":events});
    if let Some(u) = uid {
        let email: String = scalar("SELECT email FROM users WHERE id=?").bind(&u).fetch_one(&s.db).await?;
        out["avatar"] = avatars::for_user(&s.db, &u, &email, true).await?;
        out["identity"] = identity::status(s, &u).await?;
        out["orders"] = json!(views::order_rows(&s.db, Some(&u), None, false).await?);
        out["instances"] = json!(views::instance_rows(&s.db, Some(&u), false).await?);
        out["bills"] = json!(views::invoices(&s.db, &u).await?);
        out["ledger"] = json!(views::ledger(&s.db, &u).await?);
        out["qq"] = json!(
            scalar::<_, i64>("SELECT COUNT(*) FROM qq_accounts WHERE uid=?")
                .bind(&u)
                .fetch_one(&s.db)
                .await?
                > 0
        );
    } else {
        let email: String = scalar("SELECT COALESCE(p.contact_email,c.email,'') FROM legacy_customers c
            LEFT JOIN customer_profiles p ON p.legacy_source=c.source AND p.legacy_id=c.client_id
            WHERE c.source=? AND c.client_id=?")
            .bind(st(v,"source")).bind(st(v,"id")).fetch_one(&s.db).await?;
        out["avatar"] = avatars::fallback(&k, &email);
    }
    Ok(out)
}

pub async fn change(s: &App, t: &mut Tx<'_>, actor: &str, v: &V) -> Result<V> {
    let action = st(v, "action");
    let reason = field(v, "reason", 160)?;
    let (k, account) = target(t, v, true).await?;
    let uid = account.as_deref();
    let r = q(
        "SELECT revision,points,disabled FROM customer_profiles WHERE customer_key=? FOR UPDATE",
    )
    .bind(&k)
    .fetch_one(&mut **t)
    .await?;
    let rev = r.get::<i64, _>(0);
    if v["revision"].as_i64() != Some(rev) {
        return Err(fail(409, "STALE", "资料已更新，请刷新列表后重新查看"));
    }
    let mut changed = String::new();
    let label = match action {
        "profile" => {
            let name = field(v, "name", if uid.is_some() { 32 } else { 128 })?;
            let email = if uid.is_none() && st(v, "email").trim().is_empty() {
                String::new()
            } else {
                auth::email(v)?
            };
            let (phone, memo) = contact(v)?;
            if let Some(u) = uid {
                let old = scalar::<_, String>("SELECT email FROM users WHERE id=?")
                    .bind(u)
                    .fetch_one(&mut **t)
                    .await?;
                if old != email {
                    unique_email(t, &email).await?;
                    avatars::sync_email_in_tx(t, u, &email).await?;
                    auth::delete_sessions(t, u, None, None).await?;
                    auth::invalidate_codes(t, u).await?;
                    q("UPDATE user_security SET email_verified_at=NULL,updated=? WHERE uid=?")
                        .bind(now()).bind(u).execute(&mut **t).await?;
                    changed = " · 登录邮箱已更换，会话已撤销".into();
                }
                q("UPDATE users SET name=?,email=? WHERE id=?")
                    .bind(name)
                    .bind(&email)
                    .bind(u)
                    .execute(&mut **t)
                    .await?;
            }
            q("UPDATE customer_profiles SET display_name=?,contact_email=?,phone=?,memo=? WHERE customer_key=?")
                .bind(name).bind(email).bind(phone).bind(memo).bind(&k).execute(&mut **t).await?;
            "编辑客户资料"
        }
        "disable" | "enable" => {
            let off = action == "disable";
            if !off && uid.is_none() {
                return Err(bad("原站客户请先开通本地账户"));
            }
            if (r.get::<i64, _>(2) == 1) == off {
                return Err(conflict());
            }
            q("UPDATE customer_profiles SET disabled=? WHERE customer_key=?")
                .bind(off)
                .bind(&k)
                .execute(&mut **t)
                .await?;
            if let Some(u) = uid {
                auth::delete_sessions(t, u, None, None).await?;
                auth::invalidate_codes(t, u).await?;
                q("DELETE FROM qq_flows WHERE owner_id=?")
                    .bind(u)
                    .execute(&mut **t)
                    .await?;
            }
            if off {
                "停用客户"
            } else {
                "启用客户"
            }
        }
        "activate" if uid.is_none() => {
            let new = create_account(s, t, v).await?;
            q("UPDATE customer_profiles SET uid=?,disabled=0 WHERE customer_key=?")
                .bind(&new)
                .bind(&k)
                .execute(&mut **t)
                .await?;
            changed = format!(" · 新账号 {new}");
            "开通原站客户"
        }
        "points" => {
            let delta = num(v, "delta");
            let total = r.get::<i64, _>(1) + delta.clamp(-1000001, 1000001);
            if delta == 0
                || !(-1000000..=1000000).contains(&delta)
                || !(0..=1000000000).contains(&total)
            {
                return Err(bad("积分不足或调整量超限"));
            }
            q("UPDATE customer_profiles SET points=? WHERE customer_key=?")
                .bind(total)
                .bind(&k)
                .execute(&mut **t)
                .await?;
            q("INSERT INTO point_entries VALUES(?,?,?,?,?,?,?)")
                .bind(id("G"))
                .bind(&k)
                .bind(actor)
                .bind(delta)
                .bind(total)
                .bind(reason)
                .bind(now())
                .execute(&mut **t)
                .await?;
            changed = format!(" · {delta:+}，结余 {total}");
            "调整积分"
        }
        "reverify" => {
            let u = uid.ok_or_else(missing)?;
            let latest=scalar::<_,String>("SELECT id FROM identity_attempts WHERE uid=? ORDER BY consent_at DESC LIMIT 1 FOR UPDATE")
                  .bind(u).fetch_optional(&mut **t).await?;
            if latest.as_deref() != Some(field(v, "attempt", 33)?) {
                return Err(conflict());
            }
            let n=q("UPDATE identity_attempts SET state='revoked',verify_id=NULL WHERE uid=? AND id=? AND state IN ('passed','pending','starting')")
                 .bind(u).bind(field(v,"attempt",33)?).execute(&mut **t).await?.rows_affected();
            if n != 1 {
                return Err(conflict());
            }
            "要求重新实名认证"
        }
        _ => return Err(bad("不支持此客户操作")),
    };
    q("UPDATE customer_profiles SET revision=revision+1 WHERE customer_key=?")
        .bind(&k)
        .execute(&mut **t)
        .await?;
    audit(t, actor, label, &k, &format!("{reason}{changed}")).await?;
    Ok(json!({"message":format!("{label}成功"),"revision":rev+1}))
}
async fn unique_email(t: &mut Tx<'_>, email: &str) -> Result<()> {
    if scalar::<_, String>("SELECT id FROM users WHERE email=? FOR UPDATE")
        .bind(email)
        .fetch_optional(&mut **t)
        .await?
        .is_some()
    {
        return Err(bad("邮箱已有账户，不能合并或覆盖"));
    }
    Ok(())
}

fn contact(v: &V) -> Result<(&str, &str)> {
    let phone = st(v, "phone").trim();
    let memo = st(v, "memo").trim();
    if !phone.is_empty()
        && (!(6..=20).contains(&phone.trim_start_matches('+').len())
            || !phone
                .strip_prefix('+')
                .unwrap_or(phone)
                .bytes()
                .all(|c| c.is_ascii_digit()))
    {
        return Err(bad("请填写有效手机号"));
    }
    if memo.chars().count() > 400 {
        return Err(bad("备注不能超过 400 个字"));
    }
    Ok((phone, memo))
}

async fn create_account(s: &App, t: &mut Tx<'_>, v: &V) -> Result<String> {
    let name = field(v, "name", 32)?;
    let email = auth::email(v)?;
    unique_email(t, &email).await?;
    let initial = st(v, "initialPassword").to_owned();
    if initial == st(v, "password") {
        return Err(bad("请使用独立的客户密码"));
    }
    let _slot = s.hash_slots.acquire().await?;
    let digest = tokio::task::spawn_blocking(move || auth::pass(&initial)).await??;
    let new = auth::create(t, &email, name, &digest, "user").await?;
    Ok(new)
}

pub async fn create(s: &App, t: &mut Tx<'_>, actor: &str, v: &V) -> Result<V> {
    if v.as_object().is_none_or(|fields| fields.keys().any(|k| {
        !matches!(k.as_str(), "email" | "name" | "phone" | "memo" | "password" | "initialPassword" | "totpCode")
    })) {
        return Err(bad("新增用户仅支持普通客户资料"));
    }
    let (phone, memo) = contact(v)?;
    let uid = create_account(s, t, v).await?;
    q("INSERT INTO customer_profiles(customer_key,uid,phone,memo) VALUES(?,?,?,?)")
        .bind(&uid)
        .bind(&uid)
        .bind(phone)
        .bind(memo)
        .execute(&mut **t)
        .await?;
    audit(t, actor, "新增用户", &uid, "普通用户").await?;
    Ok(json!({"id":uid}))
}

async fn lock_customer(t: &mut Tx<'_>, target_uid: &str) -> Result<String> {
    let row = q("SELECT id,role_code FROM users WHERE id=? FOR UPDATE")
        .bind(target_uid).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    if row.get::<String,_>(1) == "admin" {
        return Err(fail(403, "ADMIN_PROTECTED", "请通过管理员安全设置维护管理账户"));
    }
    Ok(row.get(0))
}

pub async fn admin_reset_password(
    s: &App, admin_uid: &str, target_uid: &str, v: &V,
) -> Result<V> {
    use rand::{distributions::Alphanumeric, rngs::OsRng, Rng};
    auth::confirm_sensitive(s, admin_uid, v).await?;
    let mut t = s.db.begin().await?;
    let uid = lock_customer(&mut t, target_uid).await?;
    let password = match v.get("newPassword") {
        None | Some(V::Null) => String::new(),
        Some(V::String(value)) => value.clone(),
        _ => return Err(bad("请输入有效密码")),
    };
    let password = if password.is_empty() {
        OsRng.sample_iter(Alphanumeric).take(14).map(char::from).collect::<String>()
    } else {
        password
    };
    let digest = auth::new_digest(s, &password).await?;
    auth::replace_password(&mut t, &uid, &digest, None, false).await?;
    crate::messages::push_system_in_tx(&mut t, &uid, "security", "登录密码已重置",
        "管理员已重置您的登录密码，所有登录会话已注销。请尽快修改密码，如有疑问请联系客服。", &uid).await?;
    audit(&mut t, admin_uid, "重置客户密码", &uid, "已注销全部会话").await?;
    t.commit().await?;
    Ok(json!({"ok":true,"temporaryPassword":password}))
}

pub async fn admin_sessions(db: &Pool, target_uid: &str) -> Result<V> {
    let role: String = scalar("SELECT role_code FROM users WHERE id=?")
        .bind(target_uid).fetch_optional(db).await?.ok_or_else(missing)?;
    if role == "admin" {
        return Err(fail(403, "ADMIN_PROTECTED", "请通过管理员安全设置维护管理账户"));
    }
    auth::list_sessions(db, target_uid, &HeaderMap::new()).await
}

pub async fn admin_revoke_sessions(
    s: &App, admin_uid: &str, target_uid: &str, v: &V,
) -> Result<V> {
    let only = match v.get("sessionId") {
        Some(_) => Some(auth::session_id(v)?),
        None if v["all"] == true => None,
        None => return Err(bad("请指定会话或确认撤销全部会话")),
    };
    let mut t = s.db.begin().await?;
    let uid = lock_customer(&mut t, target_uid).await?;
    let n = auth::delete_sessions(&mut t, &uid, only, None).await?;
    audit(&mut t, admin_uid, "撤销客户会话", &uid, &format!("已撤销 {n} 个会话")).await?;
    t.commit().await?;
    Ok(json!({"ok":true,"revoked":n}))
}

fn balance_file()->Result<Option<V>>{
    use std::os::unix::fs::PermissionsExt;
    let path=config_root().join("legacy-balances.json");
    if !path.try_exists()?{return Ok(None)}
    let m=path.symlink_metadata()?;
    if !m.is_file()||m.permissions().mode()&0o777!=0o600||m.len()>4*1024*1024{return Err(bad("请检查旧余额清单权限"))}
    let cfg=parse(std::fs::read_to_string(path)?)?;
    field(&cfg,"source",48)?;
    if !field(&cfg,"batch",40)?.bytes().all(|n|n.is_ascii_alphanumeric()||n==b'_')||!cfg["balances"].is_object(){return Err(bad("旧余额清单格式有误"))}
    Ok(Some(cfg))
}
pub async fn legacy_balance(s:&App,actor:&str,v:&V)->Result<V>{
    let commit=v["claim"]==true;
    if commit{auth::confirm_sensitive(s,actor,v).await?}
    let Some(cfg)=balance_file()? else{return Ok(V::Null)};
    let mut t=s.db.begin().await?;
    let result=legacy_apply(&mut t,actor,field(v,"uid",40)?,&cfg,commit).await?;
    t.commit().await?;Ok(result)
}
async fn legacy_apply(t:&mut Tx<'_>,actor:&str,uid:&str,cfg:&V,commit:bool)->Result<V>{
    let Some(row)=q("SELECT p.legacy_id FROM customer_profiles p JOIN users u ON p.uid=u.id JOIN wallets w ON w.uid=u.id WHERE p.uid=? AND p.legacy_source=? AND p.legacy_id>0 AND p.disabled=0 AND u.role_code<>'admin' FOR UPDATE")
        .bind(uid).bind(st(cfg,"source")).fetch_optional(&mut **t).await? else{return Ok(V::Null)};
    let n=row.get::<i64,_>(0).to_string();
    let Some(amount)=cfg["balances"][&n].as_i64().filter(|x|(1..=100000000).contains(x))else{return Ok(V::Null)};
    let reference=format!("legacy-{}-{n}",st(cfg,"batch"));
    if q("SELECT id FROM credits WHERE ref_no=? FOR UPDATE").bind(&reference).fetch_optional(&mut **t).await?.is_some(){return Ok(V::Null)}
    if commit{
        sales::credit(t,actor,&json!({"userId":uid,"reference":reference,"amount":amount,"kind":"赠送","reason":"旧站余额承接"}),None).await?;
    }
    Ok(json!({"amountFen":amount,"claimed":commit}))
}
#[tokio::test]
#[ignore="fresh, fixture-only database"]
async fn legacy_balance_mysql()->Result<()>{
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_"));
    migrate(&db).await?;
    let mut t=db.begin().await?;
    let uid=auth::create(&mut t,"old@example.test","buyer","fixture","user").await?;
    q("INSERT INTO customer_profiles(customer_key,uid,legacy_source,legacy_id) VALUES('u',?,'example',7) ON DUPLICATE KEY UPDATE legacy_source='example',legacy_id=7").bind(&uid).execute(&mut *t).await?;
    let cfg=json!({"source":"example","batch":"demo","balances":{"7":803}});
    assert!(legacy_apply(&mut t,"admin",&uid,&json!({"source":"other"}),false).await?.is_null());
    t.commit().await?;
    let attempt=||async{
        let mut t=db.begin().await?;
        let done=legacy_apply(&mut t,"admin",&uid,&cfg,true).await?;
        t.commit().await?;Ok::<_,anyhow::Error>(done["claimed"]==true)
    };
    let (a,b)=tokio::join!(attempt(),attempt());
    assert_ne!(a?,b?);
    assert_eq!(scalar::<_,i64>("SELECT balance FROM wallets WHERE uid=?").bind(&uid).fetch_one(&db).await?,803);
    assert_eq!(scalar::<_,String>("SELECT kind FROM credits WHERE ref_no='legacy-demo-7'").fetch_one(&db).await?,"赠送");
    Ok(())
}
