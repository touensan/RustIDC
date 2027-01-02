use super::*;
use rand::Rng;
use argon2::{
    password_hash::{rand_core::OsRng, SaltString},
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
};
fn unauth() -> anyhow::Error {
    fail(401, "UNAUTHORIZED", "请先登录或重新登录")
}
pub(super) fn throttle(tag: String, max: u16) -> Result<()> {
    let key = hash(tag);
    transient::edit::<(i64,u16),_>("limits", &key, |map| {
        let time = now() / 60000;
        map.retain(|_, r| r.0 == time);
        let slot = map.entry(key.clone()).or_insert((time, 0));
        if slot.1 >= max {
            return Err(fail(429, "RATE", "操作频繁，请稍后再试"));
        }
        slot.1 += 1;
        Ok(())
    })?
}
pub fn limit(uid: &str) -> Result<()> {
    throttle(format!("api:{uid}"), 150)
}
pub(super) fn email(v: &V) -> Result<String> {
    let e = field(v, "email", 190)?.to_ascii_lowercase();
    let (a, b) = e.split_once('@').ok_or_else(|| bad("请输入有效邮箱"))?;
    if a.is_empty()
        || b.contains('@')
        || !b.contains('.')
        || b.starts_with('.')
        || b.ends_with('.')
        || !e
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"@._+-".contains(&c))
    {
        return Err(bad("请输入有效邮箱"));
    }
    Ok(e)
}
pub(super) fn username(value:&str)->Result<String> {
    let name=value.trim().to_ascii_lowercase();
    if !(3..=32).contains(&name.len()) || !name.as_bytes()[0].is_ascii_alphanumeric() ||
       !name.bytes().all(|c|c.is_ascii_alphanumeric()||b"._-".contains(&c)) {
        return Err(bad("用户名需为 3 至 32 位字母、数字、点、横线或下划线，以字母或数字开头"));
    }
    Ok(name)
}
fn validate_password(p: &str) -> Result<()> {
    if p.len() > 128 || p.chars().count() < 8 || p.trim().is_empty() {
        return Err(bad("密码至少 8 个字符，最多 128 字节，不能全为空格"));
    }
    Ok(())
}
pub(super) fn pass(p: &str) -> Result<String> {
    validate_password(p)?;
    Argon2::default()
        .hash_password(p.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|d| d.to_string())
        .map_err(|_| bad("无法设置密码"))
}
fn password_matches(digest: &str, password: &str) -> bool {
    PasswordHash::new(digest).is_ok_and(|hash| {
        Argon2::default().verify_password(password.as_bytes(), &hash).is_ok()
    })
}
async fn verify(s: &App, d: String, p: String) -> Result<()> {
    let _permit = s.hash_slots.acquire().await?;
    let valid = tokio::task::spawn_blocking(move || password_matches(&d, &p)).await?;
    if valid {
        Ok(())
    } else {
        Err(fail(403, "LOGIN_INVALID", "账号或密码有误"))
    }
}
pub async fn confirm(s: &App, uid: &str, v: &V) -> Result<()> {
    throttle(
        format!("confirm:{uid}"),
        if cfg!(feature = "lab") { 100 } else { 20 },
    )?;
    let digest = scalar("SELECT digest FROM users WHERE id=? AND role_code='admin'")
        .bind(uid)
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(unauth)?;
    verify(s, digest, st(v, "password").into()).await
}
pub async fn confirm_sensitive(s: &App, uid: &str, v: &V) -> Result<()> {
    confirm(s, uid, v).await?;
    crate::mfa::verify_if_enabled(&s.db, uid, st(v, "totpCode")).await
}

pub async fn confirm_owner(s: &App, uid: &str, v: &V) -> Result<()> {
    throttle(format!("access:{uid}"), if cfg!(test) { 60 } else { 5 })?;
    let digest = scalar("SELECT digest FROM users WHERE id=?")
        .bind(uid)
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(unauth)?;
    verify(s, digest, st(v, "password").into()).await
}
pub(super) async fn create(t: &mut Tx<'_>, e: &str, name: &str, d: &str, role: &str) -> Result<String> {
    let uid = id("U");
    q("INSERT INTO users VALUES (?,?,?,?,?,?)")
        .bind(&uid)
        .bind(e)
        .bind(name)
        .bind(d)
        .bind(role)
        .bind(now())
        .execute(&mut **t)
        .await?;
    avatars::assign_in_tx(t, &uid, e).await?;
    q("INSERT INTO account_numbers(uid) VALUES (?)").bind(&uid).execute(&mut **t).await?;
    q("INSERT INTO wallets(uid) VALUES (?)")
        .bind(&uid)
        .execute(&mut **t)
        .await?;
    audit(t, &uid, "创建账户", &uid, role).await?;
    Ok(uid)
}
pub async fn init(db: &Pool) -> Result<()> {
    let mut t = db.begin().await?;
    q("SELECT version_no FROM schema_log WHERE version_no=1 FOR UPDATE")
        .fetch_one(&mut *t)
        .await?;
    let has: i64 = scalar("SELECT COUNT(*) FROM users WHERE role_code='admin'")
        .fetch_one(&mut *t)
        .await?;
    anyhow::ensure!(has == 0, "administrator exists");
    let e = email(&json!({"email":secret("admin.email").context("missing admin identity")?}))?;
    let d = pass(&secret("admin.password").context("missing password")?)?;
    create(&mut t, &e, "系统管理员", &d, "admin").await?;
    t.commit().await?;
    Ok(())
}

// Local maintenance only. Never accept passwords on the command line.
pub async fn reset_admin(db: &Pool) -> Result<()> {
    use std::io::{self, IsTerminal, Read};
    anyhow::ensure!(!io::stdin().is_terminal(), "pipe input from a protected source");
    let input: V = serde_json::from_reader(io::stdin().take(4096))
        .map_err(|_| bad("重置参数无效"))?;
    let account = num(&input, "accountNo");
    let login = username(st(&input, "username"))?;
    let mail = email(&input)?;
    let current = st(&input, "currentPassword");
    let next = st(&input, "newPassword");
    anyhow::ensure!(account > 0 && !current.is_empty() && current != next, "invalid reset request");
    let mut tx = db.begin().await?;
    let row = q("SELECT u.id,u.digest FROM users u JOIN account_numbers n ON u.id=n.uid
                 WHERE n.account_no=? AND u.role_code='admin' FOR UPDATE")
        .bind(account).fetch_optional(&mut *tx).await?.ok_or_else(unauth)?;
    let uid: String = row.get(0);
    anyhow::ensure!(password_matches(row.get(1), current), "administrator verification failed");
    let digest = pass(next)?;
    q("UPDATE account_numbers SET username=? WHERE uid=?")
        .bind(login).bind(&uid).execute(&mut *tx).await?;
    q("UPDATE users SET email=?,digest=? WHERE id=?")
        .bind(&mail).bind(digest).bind(&uid).execute(&mut *tx).await?;
    avatars::sync_email_in_tx(&mut tx, &uid, &mail).await?;
    q("UPDATE customer_profiles SET contact_email=?,revision=revision+1 WHERE uid=?")
        .bind(mail).bind(&uid).execute(&mut *tx).await?;
    delete_sessions(&mut tx, &uid, None, None).await?;
    invalidate_codes(&mut tx, &uid).await?;
    q("INSERT INTO user_security(uid,password_changed_at,updated) VALUES(?,?,?)
       ON DUPLICATE KEY UPDATE email_verified_at=NULL,password_changed_at=?,updated=?")
        .bind(&uid).bind(now()).bind(now()).bind(now()).bind(now()).execute(&mut *tx).await?;
    q("DELETE FROM qq_flows WHERE owner_id=?").bind(&uid).execute(&mut *tx).await?;
    audit(&mut tx, &uid, "重置管理员登录信息", &uid, "本机维护，已注销旧会话").await?;
    tx.commit().await?;
    Ok(())
}

#[test]
fn new_password_limits_and_verification() {
    for rejected in ["a".repeat(7), "云".repeat(7), " ".repeat(8), "a".repeat(129), "云".repeat(43)] {
        assert!(pass(&rejected).is_err());
    }
    for accepted in ["a".repeat(8), "云".repeat(8), "a".repeat(128)] {
        let hash = pass(&accepted).unwrap();
        assert!(password_matches(&hash, &accepted));
        assert!(!password_matches(&hash, "invalid"));
    }
}
pub(super) fn cookie<'a>(h: &'a HeaderMap, key: &str) -> Option<&'a str> {
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(name, value)| (name == key).then_some(value))
}
pub(super) fn token(h: &HeaderMap) -> String {
    hash(cookie(h, "rustidc_session").unwrap_or(""))
}
pub fn client_ip(h: &HeaderMap) -> String {
    // Nginx overwrites X-Real-IP and appends the peer to X-Forwarded-For.
    // Malformed or missing headers must never grant loopback allowlist access.
    let raw = if h.contains_key("x-real-ip") {
        header_value(h, "x-real-ip")
    } else {
        header_value(h, "x-forwarded-for").rsplit(',').next().unwrap_or("")
    };
    raw.trim().parse::<std::net::IpAddr>().map(|ip| ip.to_string()).unwrap_or_default()
}

pub async fn effective_user(s: &App, h: &HeaderMap, method: &str, path: &str) -> Result<V> {
    let user = current(s, h).await?;
    let Some(token) = site_ops::impersonation_token(h) else { return Ok(user) };
    let denied = || fail(403,"IMPERSONATION_INVALID","代登录无效或已过期");
    let (admin,target,expires) = site_ops::resolve_impersonation(&s.db,h,token).await?.ok_or_else(denied)?;
    if user["admin"] != true || admin != st(&user,"id") { return Err(denied()); }
    mfa::check_admin_ip(&s.db,h).await?;
    mfa::enforce_admin_mfa_policy(&s.db,&admin,&["admin","customers"]).await?;
    let (_,_,perms) = rbac::user_permissions(&s.db,&admin,true).await?;
    if !rbac::allows(&perms,"customers.security") { return Err(denied()); }
    if site_ops::impersonation_blocks(method, path) {
        return Err(fail(403, "IMPERSONATION_READ_ONLY", "代登录排查模式下禁止执行资金、密码或安全变更操作"));
    }
    let row = q("SELECT u.email,u.name,k.email_verified_at FROM users u LEFT JOIN user_security k ON k.uid=u.id
        WHERE u.id=? AND u.role_code='user'").bind(&target).fetch_optional(&s.db).await?.ok_or_else(missing)?;
    Ok(json!({"id":target,"email":row.get::<String,_>(0),"name":row.get::<String,_>(1),
        "admin":false,"emailVerified":row.get::<Option<i64>,_>(2).is_some(),"mfaEnabled":false,
        "impersonating":true,"impersonatingAdmin":admin,"impersonationExpires":expires}))
}
pub async fn current(s: &App, h: &HeaderMap) -> Result<V> {
    let sid = token(h);
    let r = q("SELECT u.id,u.email,u.name,u.role_code,k.email_verified_at,m.enabled
        FROM sessions s JOIN users u ON s.uid=u.id LEFT JOIN customer_profiles p ON p.uid=u.id
        LEFT JOIN user_security k ON k.uid=u.id LEFT JOIN admin_mfa m ON m.uid=u.id
        LEFT JOIN customer_restrictions c ON c.uid=u.id WHERE s.token=? AND s.expires>? AND COALESCE(p.disabled,0)=0 AND COALESCE(c.block_login,0)=0")
        .bind(&sid).bind(now()).fetch_optional(&s.db).await?.ok_or_else(unauth)?;
    let uid: String = r.get(0);
    limit(&uid)?;
    let admin = r.get::<String,_>(3) == "admin";
    let mut user = json!({"id":uid,"email":r.get::<String,_>(1),"name":r.get::<String,_>(2),
        "admin":admin,"emailVerified":r.get::<Option<i64>,_>(4).is_some(),
        "mfaEnabled":admin && crate::mfa::active() && r.get::<Option<i8>,_>(5)==Some(1)});
    if admin {
        let (code, name, permissions) = crate::rbac::user_permissions(&s.db, &uid, true).await?;
        user["workspace"]=json!(workspace::ENTRY);user["workspaceLabel"]=json!("运营后台");
        user["roleCode"] = json!(code);
        user["roleName"] = json!(name);
        user["permissions"] = json!(permissions);
    }
    if site_ops::impersonation_token(h).is_none() {
        let _ = q("UPDATE session_meta SET last_seen=? WHERE session_id=? AND uid=? AND last_seen<?")
            .bind(now()).bind(sid).bind(&uid).bind(now()-30_000).execute(&s.db).await;
    }
    Ok(user)
}
pub(super) async fn issue(t: &mut Tx<'_>, h: &HeaderMap, uid: &str) -> Result<String> {
    // Serialize all session issuers (including QQ) against an administrator disabling the account.
    q("SELECT id FROM users WHERE id=? FOR UPDATE").bind(uid).fetch_one(&mut **t).await?;
    if scalar::<_,i64>("SELECT disabled FROM customer_profiles WHERE uid=? FOR UPDATE")
        .bind(uid).fetch_optional(&mut **t).await? == Some(1) {
        return Err(fail(403,"DISABLED","账户已停用，请联系管理员"));
    }
    site_ops::check_login_in_tx(t,uid).await?;
    let raw = id("") + &id("");
    clear_cookie_session(t, h).await?;
    let sid = hash(&raw);
    let at = now();
    let agent: String = header_value(h, "user-agent").chars()
        .filter(|c| !c.is_control()).take(240).collect();
    q("INSERT INTO sessions VALUES (?,?,?)")
        .bind(&sid).bind(uid).bind(at + 86400000).execute(&mut **t).await?;
    q("INSERT INTO session_meta(session_id,uid,ip,user_agent,last_seen,created) VALUES(?,?,?,?,?,?)")
        .bind(&sid).bind(uid).bind(client_ip(h)).bind(agent).bind(at).bind(at)
        .execute(&mut **t).await?;
    Ok(raw)
}

pub(super) fn set_session(r: &mut Response, raw: &str) -> Result<()> {
    let age = if raw.is_empty() { 0 } else { 86400 };
    let secure = if cfg!(feature = "lab") {
        ""
    } else {
        "; Secure"
    };
    r.headers_mut().append(
        header::SET_COOKIE,
        format!("rustidc_session={raw}; HttpOnly; SameSite=Lax; Path=/; Max-Age={age}{secure}")
            .parse()?,
    );
    Ok(())
}

pub async fn session(s: &App, path: &str, v: &V, h: &HeaderMap) -> Result<Response> {
    let mut raw = String::new();
    let mut out = match path {
        "auth/challenge" => return challenge::issue_login(&s.db, h, v).await,
        "auth/challenge/verify" => return challenge::verify_login(h, v),
        "auth/password/reset-code" => return Ok(Json(request_password_reset(s,h,v).await?).into_response()),
        "auth/password/reset" => return Ok(Json(confirm_password_reset(s,h,v).await?).into_response()),
        "auth/register/email-code" | "auth/login/email-code" => {
            return Ok(Json(request_auth_code(s, h, v, path == "auth/register/email-code").await?).into_response());
        }
        "auth/login/email" => {
            require_email_login(&site_ops::admin_get_site(&s.db).await?)?;
            throttle(format!("login-code-check:{}", client_ip(h)), 20)?;
            let mail = email(v)?;
            throttle(format!("login-code-mail:{}", hash(&mail)), 10)?;
            let code = six_digits(v)?;
            let mut t = s.db.begin().await?;
            let (uid, name) = login_customer(&mut t, &mail).await?.ok_or_else(invalid_code)?;
            let mut t = consume_code(t, &uid, &mail, "login", code).await?;
            mark_verified(&mut t, &uid, false).await?;
            raw = issue(&mut t, h, &uid).await?;
            let avatar = avatars::for_user(&mut *t, &uid, &mail, false).await?;
            t.commit().await?;
            json!({"id":uid,"name":name,"email":mail,"admin":false,"avatar":avatar})
        }
        "auth/logout" => {
            let mut t = s.db.begin().await?;
            clear_cookie_session(&mut t, h).await?;
            t.commit().await?;
            json!({"ok":true})
        }
        "auth/login" | "auth/register" | "auth/qq/login" | "auth/qq/register" => {
            let ip = client_ip(h);
            throttle(
                format!("addr:{ip}"),
                if cfg!(feature = "lab") { 500 } else { 50 },
            )?;
            let registration_code = if path.ends_with("/register") {
                let site = site_ops::admin_get_site(&s.db).await?;
                require_registration(&site)?;
                if site["requireEmailVerifyOnRegister"] == true {
                    let code = st(v, "emailCode");
                    if !is_pin(code) {
                        return Err(fail(400, "EMAIL_CODE_REQUIRED", "请先获取并输入邮箱验证码"));
                    }
                    Some(code)
                } else { None }
            } else { None };
            if registration_code.is_none() || v.get("challenge").is_some() {
                challenge::check_login(&s.db, h, v, path).await?;
            }
            let attach = path.starts_with("auth/qq/");
            if attach && !qq::pending(s, h).await? {
                return Err(qq::expired());
            }
            let by_name=!path.ends_with("/register") && !st(v,"email").contains('@');
            let mut e = if by_name {username(st(v,"email"))?}else{email(v)?};
            throttle(
                format!("mail:{e}"),
                if cfg!(feature = "lab") { 200 } else { 12 },
            )?;
            let p = st(v, "password").to_owned();
            let mut t;
            let (uid, name, admin) = if path.ends_with("/register") {
                let name = if st(v, "name").trim().is_empty() {
                    e.split('@')
                        .next()
                        .unwrap()
                        .chars()
                        .take(32)
                        .collect::<String>()
                } else {
                    field(v, "name", 32)?.to_owned()
                };
                validate_password(&p)?;
                t = s.db.begin().await?;
                if let Some(code) = registration_code {
                    t = consume_code(t, "register", &e, "register", code).await?;
                }
                let _permit = s.hash_slots.acquire().await?;
                let d = tokio::task::spawn_blocking(move || pass(&p)).await??;
                drop(_permit);
                let uid = create(&mut t, &e, &name, &d, "user").await?;
                if registration_code.is_some() { mark_verified(&mut t, &uid, true).await?; }
                site_ops::record_registration_agreements_in_tx(&mut t,&uid,&ip,v).await?;
                promotion::bind_referral_in_tx(&mut t, &uid, v["refCode"].as_str(), v["source"].as_str()).await?;
                (uid, name, false)
            } else {
                let lookup=if by_name {
                    "SELECT u.id,u.name,u.digest,u.role_code,u.email FROM users u JOIN account_numbers n ON n.uid=u.id WHERE n.username=?"
                }else{"SELECT id,name,digest,role_code,email FROM users WHERE email=?"};
                let user = q(lookup)
                    .bind(&e)
                    .fetch_optional(&s.db)
                    .await?
                    .ok_or_else(|| fail(403, "LOGIN_INVALID", "账号或密码有误"))?;
                // The username and email share a limit even across different IPs.
                throttle(format!("login:{}",user.get::<String,_>(0)),if cfg!(feature="lab"){200}else{6})?;
                verify(s, user.get(2), p).await?;
                let uid: String = user.get(0);
                let admin = user.get::<String,_>(3) == "admin";
                if !admin { site_ops::check_restriction(&s.db, &uid, "login").await?; }
                let factor = admin && crate::mfa::active();
                let enabled = factor && scalar::<_,i8>("SELECT enabled FROM admin_mfa WHERE uid=?")
                    .bind(&uid).fetch_optional(&s.db).await? == Some(1);
                if enabled {
                    let code = st(v, "totpCode");
                    if code.trim().is_empty() {
                        return Err(fail_detail(401, "MFA_REQUIRED", "请输入管理员二次动态验证码或恢复码", json!({"mfaRequired":true})));
                    }
                    if !crate::mfa::verify_for_login(&s.db, &uid, code).await? {
                        return Err(fail(401, "MFA_INVALID", "二次验证码或恢复码无效"));
                    }
                }
                t = s.db.begin().await?;
                let locked=q(&format!("{lookup} FOR UPDATE")).bind(&e)
                    .fetch_optional(&mut *t).await?.ok_or_else(unauth)?;
                if locked.get::<String,_>(0)!=user.get::<String,_>(0) ||
                   locked.get::<String,_>(2)!=user.get::<String,_>(2) {return Err(unauth());}
                if locked.get::<String,_>(3) != user.get::<String,_>(3) { return Err(unauth()); }
                if factor && !enabled && scalar::<_,i8>("SELECT enabled FROM admin_mfa WHERE uid=? FOR UPDATE")
                    .bind(&uid).fetch_optional(&mut *t).await? == Some(1) {
                    return Err(unauth());
                }
                e=locked.get(4);
                (
                    user.get(0),
                    user.get(1),
                    user.get::<String, _>(3) == "admin",
                )
            };
            if attach {
                qq::attach(&mut t, h, &uid).await?;
            }
            raw = issue(&mut t, h, &uid).await?;
            let avatar = avatars::for_user(&mut *t, &uid, &e, false).await?;
            t.commit().await?;
            json!({"id":uid,"name":name,"email":e,"admin":admin,"avatar":avatar})
        }
        _ => return Err(missing()),
    };
    if out["admin"]==true{out["workspace"]=json!(workspace::ENTRY);out["workspaceLabel"]=json!("运营后台")}
    let mut r = Json(out).into_response();
    set_session(&mut r, &raw)?;
    qq::clear(&mut r);
    Ok(r)
}

async fn clear_cookie_session(t: &mut Tx<'_>, h: &HeaderMap) -> Result<()> {
    let sid = token(h);
    q("DELETE FROM sessions WHERE token=?").bind(&sid).execute(&mut **t).await?;
    q("DELETE FROM session_meta WHERE session_id=?").bind(&sid).execute(&mut **t).await?;
    Ok(())
}

pub(super) async fn delete_sessions(
    t: &mut Tx<'_>, uid: &str, only: Option<&str>, keep: Option<&str>,
) -> Result<u64> {
    let n = q("DELETE FROM sessions WHERE uid=? AND (? IS NULL OR token=?) AND token<>?")
        .bind(uid).bind(only).bind(only).bind(keep.unwrap_or("")).execute(&mut **t).await?;
    q("DELETE FROM session_meta WHERE uid=? AND (? IS NULL OR session_id=?) AND session_id<>?")
        .bind(uid).bind(only).bind(only).bind(keep.unwrap_or("")).execute(&mut **t).await?;
    Ok(n.rows_affected())
}

pub async fn list_sessions(db: &Pool, uid: &str, h: &HeaderMap) -> Result<V> {
    let current = token(h);
    let rows = q("SELECT s.token,s.expires,m.ip,m.user_agent,m.last_seen,m.created
        FROM sessions s LEFT JOIN session_meta m ON m.session_id=s.token AND m.uid=s.uid
        WHERE s.uid=? AND s.expires>? ORDER BY m.last_seen DESC,s.expires DESC")
        .bind(uid).bind(now()).fetch_all(db).await?;
    let sessions: Vec<V> = rows.iter().map(|r| {
        let sid: String = r.get(0);
        let expires: i64 = r.get(1);
        let created = r.get::<Option<i64>,_>(5).unwrap_or(expires - 86400000);
        json!({"sessionId":sid,"current":sid==current,"expires":expires,"created":created,
            "ip":r.get::<Option<String>,_>(2).unwrap_or_default(),
            "userAgent":r.get::<Option<String>,_>(3).unwrap_or_default(),
            "lastSeen":r.get::<Option<i64>,_>(4).unwrap_or(created)})
    }).collect();
    Ok(json!({"sessions":sessions}))
}

pub(super) fn session_id(v: &V) -> Result<&str> {
    let sid = st(v, "sessionId");
    if sid.len() != 64 || !sid.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(bad("会话编号无效"));
    }
    Ok(sid)
}

pub async fn revoke_sessions(s: &App, uid: &str, h: &HeaderMap, v: &V) -> Result<V> {
    let mut t = s.db.begin().await?;
    let n = if v["others"] == true {
        delete_sessions(&mut t, uid, None, Some(&token(h))).await?
    } else {
        delete_sessions(&mut t, uid, Some(session_id(v)?), None).await?
    };
    audit(&mut t, uid, "撤销登录会话", uid, &format!("已撤销 {n} 个会话")).await?;
    t.commit().await?;
    Ok(json!({"ok":true,"revoked":n}))
}

pub(super) async fn new_digest(s: &App, password: &str) -> Result<String> {
    validate_password(password)?;
    let password = password.to_owned();
    let _permit = s.hash_slots.acquire().await?;
    tokio::task::spawn_blocking(move || pass(&password)).await?
}

pub(super) async fn invalidate_codes(t: &mut Tx<'_>, uid: &str) -> Result<()> {
    q("UPDATE password_resets SET used_at=? WHERE uid=? AND used_at IS NULL")
        .bind(now()).bind(uid).execute(&mut **t).await?;
    Ok(())
}

// The caller holds the user's row lock. Every password change retires outstanding codes.
pub(super) async fn replace_password(
    t: &mut Tx<'_>, uid: &str, digest: &str, keep: Option<&str>, verified: bool,
) -> Result<()> {
    let at = now();
    q("UPDATE users SET digest=? WHERE id=?").bind(digest).bind(uid).execute(&mut **t).await?;
    invalidate_codes(t, uid).await?;
    q("INSERT INTO user_security(uid,email_verified_at,password_changed_at,updated) VALUES(?,?,?,?)
       ON DUPLICATE KEY UPDATE email_verified_at=COALESCE(email_verified_at,?),password_changed_at=?,updated=?")
        .bind(uid).bind(verified.then_some(at)).bind(at).bind(at)
        .bind(verified.then_some(at)).bind(at).bind(at).execute(&mut **t).await?;
    delete_sessions(t, uid, None, keep).await?;
    Ok(())
}

pub async fn change_password(s: &App, uid: &str, h: &HeaderMap, v: &V) -> Result<V> {
    throttle(format!("password:{uid}"), 5)?;
    let current = st(v, "currentPassword");
    let next = st(v, "newPassword");
    let old: String = scalar("SELECT digest FROM users WHERE id=?")
        .bind(uid).fetch_optional(&s.db).await?.ok_or_else(unauth)?;
    verify(s, old.clone(), current.into()).await?;
    if current == next { return Err(bad("新密码不能与当前密码相同")); }
    let digest = new_digest(s, next).await?;
    let mut t = s.db.begin().await?;
    let locked: String = scalar("SELECT digest FROM users WHERE id=? FOR UPDATE")
        .bind(uid).fetch_one(&mut *t).await?;
    let sid = token(h);
    if locked != old || q("SELECT token FROM sessions WHERE uid=? AND token=? AND expires>? FOR UPDATE")
        .bind(uid).bind(&sid).bind(now()).fetch_optional(&mut *t).await?.is_none() {
        return Err(unauth());
    }
    replace_password(&mut t, uid, &digest, Some(&sid), false).await?;
    audit(&mut t, uid, "修改登录密码", uid, "已注销其他会话").await?;
    t.commit().await?;
    Ok(json!({"ok":true}))
}

fn code_hash(purpose: &str, uid: &str, code: &str) -> String {
    hash(format!("{purpose}:{uid}:{code}"))
}

pub(super) fn code_matches(stored: &str, expected: &str) -> bool {
    if stored.len() != 64 || expected.len() != 64 { return false; }
    let mut diff = 0u8;
    for (a,b) in stored.bytes().zip(expected.bytes()) {
        diff |= std::hint::black_box(a ^ b);
    }
    diff == 0
}

pub(super) fn invalid_code() -> anyhow::Error {
    fail(400, "CODE_INVALID", "验证码错误或已失效，请重新获取")
}

fn is_pin(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn six_digits(v: &V) -> Result<&str> {
    let code = st(v, "code");
    if !is_pin(code) {
        return Err(bad("请输入 6 位数字验证码"));
    }
    Ok(code)
}

// Existing login emails can be 190 bytes. Keep the 120-byte index column lossless
// for normal addresses and use a disjoint lookup key for longer ones.
pub(super) fn code_email_key(mail: &str) -> String {
    if mail.len() <= 120 { mail.to_owned() } else { format!("sha256:{}", hash(mail)) }
}

async fn issue_code(t: &mut Tx<'_>, uid: &str, mail: &str, purpose: &str) -> Result<String> {
    let code = format!("{:06}", rand::rngs::OsRng.gen_range(0..1_000_000u32));
    let at = now();
    q("UPDATE password_resets SET used_at=? WHERE uid=? AND purpose=? AND used_at IS NULL")
        .bind(at).bind(uid).bind(purpose).execute(&mut **t).await?;
    q("INSERT INTO password_resets(id,uid,email,purpose,code_hash,expires_at,created) VALUES(?,?,?,?,?,?,?)")
        .bind(id("P")).bind(uid).bind(code_email_key(mail)).bind(purpose).bind(code_hash(purpose,uid,&code))
        .bind(at+600_000).bind(at).execute(&mut **t).await?;
    let action = if purpose == "reset" { "申请重置密码" } else { "申请验证邮箱" };
    audit(t, uid, action, uid, "验证码有效期 10 分钟").await?;
    Ok(code)
}

// Commit failed guesses independently. The caller commits consumption with the protected change.
async fn consume_code<'a>(
    mut t: Tx<'a>, uid: &str, mail: &str, purpose: &str, code: &str,
) -> Result<Tx<'a>> {
    let row = q("SELECT id,code_hash,attempts FROM password_resets
        WHERE uid=? AND email=? AND purpose=? AND used_at IS NULL AND expires_at>?
        ORDER BY created DESC LIMIT 1 FOR UPDATE")
        .bind(uid).bind(code_email_key(mail)).bind(purpose).bind(now()).fetch_optional(&mut *t).await?
        .ok_or_else(invalid_code)?;
    let key: String = row.get(0);
    if row.get::<i32,_>(2) >= 5 { return Err(invalid_code()); }
    let scope = if purpose == "register" { code_email_key(mail) } else { uid.to_owned() };
    if !code_matches(row.get(1), &code_hash(purpose, &scope, code)) {
        q("UPDATE password_resets SET used_at=IF(attempts>=4,?,NULL), attempts=attempts+1 WHERE id=?")
            .bind(now()).bind(key).execute(&mut *t).await?;
        t.commit().await?;
        return Err(invalid_code());
    }
    q("UPDATE password_resets SET used_at=? WHERE id=?")
        .bind(now()).bind(key).execute(&mut *t).await?;
    Ok(t)
}

async fn active_user(t: &mut Tx<'_>, mail: &str) -> Result<Option<String>> {
    Ok(scalar("SELECT u.id FROM users u LEFT JOIN customer_profiles p ON p.uid=u.id
        WHERE u.email=? AND COALESCE(p.disabled,0)=0 FOR UPDATE")
        .bind(mail).fetch_optional(&mut **t).await?)
}

pub async fn request_password_reset(s: &App, h: &HeaderMap, v: &V) -> Result<V> {
    let ip = client_ip(h);
    limit(&format!("reset:{ip}"))?;
    throttle(format!("reset-send:{ip}"), 8)?;
    challenge::check(&s.db, h, v, "reset").await?;
    let mail = email(v)?;
    throttle(format!("reset-email:{}", hash(&mail)), 1)?;
    let result = json!({"sent":true,"message":"若该邮箱已注册且状态正常，重置验证码已发送，请 10 分钟内查收"});
    let mut t = s.db.begin().await?;
    if let Some(uid) = active_user(&mut t, &mail).await? {
        let code = issue_code(&mut t, &uid, &mail, "reset").await?;
        t.commit().await?;
        // Do not expose recipient existence through SMTP failures or transport latency.
        let s = Arc::clone(s);
        spawn_mail(async move {
            let _ = mailer::send_notice_email(&s, &mail, "__SITE_NAME__ · 重置密码", "重置登录密码",
                &[format!("验证码：{code}"), "10 分钟内有效，请勿告诉他人。如非本人操作，请忽略此邮件。".into()]).await;
        });
    } else {
        t.commit().await?;
    }
    Ok(result)
}

pub async fn confirm_password_reset(s: &App, h: &HeaderMap, v: &V) -> Result<V> {
    throttle(format!("reset-confirm:{}",client_ip(h)), 20)?;
    let mail = email(v)?;
    throttle(format!("reset-check:{}",hash(&mail)), 10)?;
    let code = six_digits(v)?;
    let next = st(v, "newPassword");
    validate_password(next)?;
    let mut t = s.db.begin().await?;
    let uid = active_user(&mut t, &mail).await?.ok_or_else(invalid_code)?;
    let mut t = consume_code(t, &uid, &mail, "reset", code).await?;
    let digest = new_digest(s, next).await?;
    replace_password(&mut t, &uid, &digest, None, true).await?;
    audit(&mut t, &uid, "邮箱重置密码", &uid, "已注销全部会话").await?;
    t.commit().await?;
    let s = Arc::clone(s);
    spawn_mail(async move {
        let _ = mailer::send_notice_email(&s, &mail, "__SITE_NAME__ · 密码已重置", "登录密码已重置",
            &["所有会话已注销。如非本人操作，请立即联系在线客服。".into()]).await;
    });
    Ok(json!({"ok":true}))
}

pub async fn send_email_verify(s: &App, uid: &str, h: &HeaderMap, _v: &V) -> Result<V> {
    throttle(format!("verify-send:{uid}"), 1)?;
    throttle(format!("verify-ip:{}",client_ip(h)), 8)?;
    let mut t = s.db.begin().await?;
    let mail: String = scalar("SELECT email FROM users WHERE id=? FOR UPDATE")
        .bind(uid).fetch_one(&mut *t).await?;
    let code = issue_code(&mut t, uid, &mail, "verify_email").await?;
    t.commit().await?;
    let sent = mailer::send_notice_email(s, &mail, "__SITE_NAME__ · 验证邮箱", "验证登录邮箱",
        &[format!("验证码：{code}"), "10 分钟内有效，请勿告诉他人。".into()]).await?;
    Ok(json!({"ok":true,"sent":sent}))
}

pub async fn confirm_email_verify(s: &App, uid: &str, v: &V) -> Result<V> {
    throttle(format!("verify-confirm:{uid}"), 10)?;
    let code = six_digits(v)?;
    let mut t = s.db.begin().await?;
    let mail: String = scalar("SELECT email FROM users WHERE id=? FOR UPDATE")
        .bind(uid).fetch_one(&mut *t).await?;
    let mut t = consume_code(t, uid, &mail, "verify_email", code).await?;
    let at = now();
    q("INSERT INTO user_security(uid,email_verified_at,updated) VALUES(?,?,?)
       ON DUPLICATE KEY UPDATE email_verified_at=?,updated=?")
        .bind(uid).bind(at).bind(at).bind(at).bind(at).execute(&mut *t).await?;
    audit(&mut t, uid, "验证登录邮箱", uid, "邮箱验证成功").await?;
    t.commit().await?;
    Ok(json!({"ok":true,"emailVerified":true}))
}

#[test]
fn reset_code_hash_is_scoped_and_preserves_leading_zeroes() {
    let long = format!("{}@{}.example.org", "a".repeat(60), "b".repeat(60));
    assert!(code_email_key(&long).len() <= 120);
    assert_ne!(code_email_key(&long), code_email_key(&long.replace(".org", ".com")));
    assert_eq!(code_email_key("a@example.org"), "a@example.org");
    let digest = code_hash("reset", "U123", "001234");
    assert_eq!(digest, "ecfff0f82f068c8027219756358d98a6714e221f54630eed219c6bedfb799bac");
    assert!(code_matches(&digest, &digest));
    assert!(!code_matches(&digest, &code_hash("verify_email", "U123", "001234")));
    assert!(!code_matches(&digest, &code_hash("reset", "U456", "001234")));
    assert!(!code_matches(&digest, &code_hash("reset", "U123", "001235")));
    assert!(!code_matches("", ""));
    for value in [json!("1234"), json!("1234567"), json!("12 456"), json!(123456)] {
        assert!(six_digits(&json!({"code":value})).is_err());
    }
}

#[test]
fn sanitized_client_ip() {
    let mut h = HeaderMap::new();
    assert_eq!(client_ip(&h), "");
    h.insert("x-forwarded-for", " 2001:db8::1, 192.0.2.1".parse().unwrap());
    assert_eq!(client_ip(&h), "192.0.2.1");
    h.insert("x-real-ip", "192.0.2.2".parse().unwrap());
    assert_eq!(client_ip(&h), "192.0.2.2");
    h.insert("x-real-ip", "x".repeat(100).parse().unwrap());
    assert_eq!(client_ip(&h), "");
    h.remove("x-real-ip");
    h.insert("x-forwarded-for", "192.0.2.1, bad input".parse().unwrap());
    assert_eq!(client_ip(&h), "");
}

#[test]
fn password_validation_counts_unicode_and_utf8_separately() {
    assert!(validate_password("密码测试甲乙丙丁").is_ok());
    assert!(validate_password(&"🔑".repeat(32)).is_ok());
    assert!(validate_password(&"🔑".repeat(33)).is_err());
    assert!(validate_password(&"　".repeat(8)).is_err());
    assert!(validate_password("abcdefg").is_err());
}

fn require_registration(site: &V) -> Result<()> {
    if site["registrationOpen"] != true {
        return Err(fail(403, "REGISTRATION_CLOSED", "站点暂未开放注册"));
    }
    Ok(())
}

fn require_email_login(site: &V) -> Result<()> {
    if site["emailCodeLoginEnabled"] != true {
        return Err(fail(403, "EMAIL_LOGIN_DISABLED", "站点未开启邮箱验证码登录"));
    }
    Ok(())
}

async fn mark_verified(t: &mut Tx<'_>, uid: &str, registration: bool) -> Result<()> {
    let at = now();
    q("INSERT INTO user_security(uid,email_verified_at,password_changed_at,updated) VALUES(?,?,?,?)
        ON DUPLICATE KEY UPDATE email_verified_at=COALESCE(email_verified_at,VALUES(email_verified_at)),updated=VALUES(updated)")
        .bind(uid).bind(at).bind(registration.then_some(at)).bind(at).execute(&mut **t).await?;
    Ok(())
}

async fn login_customer(t: &mut Tx<'_>, mail: &str) -> Result<Option<(String, String)>> {
    let Some(row) = q("SELECT u.id,u.name,u.role_code,u.email FROM users u
        LEFT JOIN customer_profiles p ON p.uid=u.id
        WHERE u.email=? AND COALESCE(p.disabled,0)=0 FOR UPDATE")
        .bind(mail).fetch_optional(&mut **t).await? else { return Ok(None) };
    if row.get::<String,_>(2) != "user" || !row.get::<String,_>(3).eq_ignore_ascii_case(mail) {
        return Ok(None);
    }
    let uid: String = row.get(0);
    // Use the locking form of check_restriction so a concurrent block cannot race issuance.
    if let Err(err) = site_ops::restriction_in_tx(t, &uid, "login").await {
        if matches!(err.downcast_ref::<Fault>(), Some(Fault(403, "CUSTOMER_RESTRICTED", _))) {
            return Ok(None);
        }
        return Err(err);
    }
    Ok(Some((uid, row.get(1))))
}

async fn request_auth_code(s: &App, h: &HeaderMap, v: &V, register: bool) -> Result<V> {
    let site = site_ops::admin_get_site(&s.db).await?;
    let purpose = if register {
        require_registration(&site)?;
        "register"
    } else {
        require_email_login(&site)?;
        "login"
    };
    throttle(format!("{purpose}-send:{}", client_ip(h)), 8)?;
    let mail = email(v)?;
    if !mailer::address(&mail) { return Err(bad("请输入有效邮箱")); }
    let address_hash = hash(&mail);
    throttle(format!("{purpose}-send-mail:{address_hash}"), 4)?;
    challenge::check_login(&s.db, h, v, if register { "auth/register-code" } else { "auth/login-code" }).await?;
    let generic = json!({"ok":true,"cooldownSeconds":60,"message":"若该邮箱已注册且状态正常，登录验证码已发送，请在 10 分钟内查收。"});
    let key = code_email_key(&mail);
    // Serialize first sends too, when there is no previous row to lock.
    let shard = format!("send-{}", &address_hash[..2]);
    let guard = tokio::task::spawn_blocking(move || transient::lock(&shard)).await??;
    let mut t = s.db.begin().await?;
    let uid = if register {
        if q("SELECT id FROM users WHERE email=?").bind(&mail).fetch_optional(&mut *t).await?.is_some() {
            return Err(fail(409,"EMAIL_EXISTS","该邮箱已注册，请直接登录"));
        }
        "register".to_owned()
    } else {
        let Some((uid, _)) = login_customer(&mut t, &mail).await? else { return Ok(generic) };
        uid
    };
    let last = scalar::<_,i64>("SELECT created FROM password_resets WHERE email=? AND purpose=?
        ORDER BY created DESC LIMIT 1 FOR UPDATE")
        .bind(&key).bind(purpose).fetch_optional(&mut *t).await?;
    let at = now();
    if last.is_some_and(|created| created > at - 60_000) {
        if !register { return Ok(generic); }
        return Err(fail(429,"EMAIL_CODE_COOLDOWN","请稍后重发，验证码每 60 秒可发送一次"));
    }
    let code = format!("{:06}", rand::rngs::OsRng.gen_range(0..1_000_000u32));
    let rid = id("P");
    let scope = if register { &key } else { &uid };
    q("UPDATE password_resets SET used_at=? WHERE email=? AND purpose=? AND used_at IS NULL")
        .bind(at).bind(&key).bind(purpose).execute(&mut *t).await?;
    q("INSERT INTO password_resets(id,uid,email,purpose,code_hash,expires_at,created) VALUES(?,?,?,?,?,?,?)")
        .bind(&rid).bind(&uid).bind(&key).bind(purpose).bind(code_hash(purpose,scope,&code))
        .bind(at+600_000).bind(at).execute(&mut *t).await?;
    t.commit().await?;
    drop(guard);
    let s = Arc::clone(s);
    let send = async move {
        if mailer::auth_code(&s, &mail, &code, register).await.is_err() {
            q("DELETE FROM password_resets WHERE id=? AND used_at IS NULL")
                .bind(rid).execute(&s.db).await?;
            return Err(fail(503,"EMAIL_SEND_FAILED","验证码发送失败，请稍后重新获取"));
        }
        Ok(())
    };
    if register {
        send.await?;
        Ok(json!({"ok":true,"cooldownSeconds":60,"expiresSeconds":600,"message":"验证码已发送至您的邮箱，请在 10 分钟内查收。"}))
    } else {
        spawn_mail(send);
        Ok(generic)
    }
}

#[test]
fn email_pin_format_and_scope() {
    assert!(is_pin("000001"));
    for input in ["", "12345", "1234567", "１２３４５６", " 12345", "1234ab"] {
        assert!(!is_pin(input));
    }
    assert_ne!(code_hash("register","a@test.com","123456"), code_hash("register","b@test.com","123456"));
    assert_ne!(code_hash("login","U1","123456"), code_hash("reset","U1","123456"));
}
