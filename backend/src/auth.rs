use super::*;
use argon2::{
    password_hash::{rand_core::OsRng, SaltString},
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

fn unauth() -> anyhow::Error {
    fail(401, "UNAUTHORIZED", "请先登录或重新登录")
}
pub(super) fn throttle(tag: String, max: u16) -> Result<()> {
    static LIMIT: OnceLock<Mutex<HashMap<String, (i64, u16)>>> = OnceLock::new();
    let mut map = LIMIT.get_or_init(Default::default).lock().unwrap();
    let time = now() / 60000;
    if map.len() > 3000 {
        map.retain(|_, r| r.0 == time)
    }
    let slot = map.entry(tag).or_default();
    if slot.0 != time {
        *slot = (time, 0)
    }
    if slot.1 >= max {
        return Err(fail(429, "RATE", "操作频繁，请稍后再试"));
    }
    slot.1 += 1;
    Ok(())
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
pub(super) fn pass(p: &str) -> Result<String> {
    if p.len() > 128 || p.chars().count() < 8 || p.trim().is_empty() {
        return Err(bad("密码至少 8 个字符，最多 128 字节，不能全为空格"));
    }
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
pub async fn confirm_owner(s: &App, uid: &str, v: &V) -> Result<()> {
    throttle(format!("access:{uid}"), 5)?;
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
    q("UPDATE customer_profiles SET contact_email=?,revision=revision+1 WHERE uid=?")
        .bind(mail).bind(&uid).execute(&mut *tx).await?;
    q("DELETE FROM sessions WHERE uid=?").bind(&uid).execute(&mut *tx).await?;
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
pub async fn current(s: &App, h: &HeaderMap) -> Result<V> {
    let r=q("SELECT u.id,u.email,u.name,u.role_code FROM sessions s JOIN users u ON s.uid=u.id LEFT JOIN customer_profiles p ON p.uid=u.id WHERE s.token=? AND s.expires>? AND COALESCE(p.disabled,0)=0").bind(token(h)).bind(now()).fetch_optional(&s.db).await?.ok_or_else(unauth)?;
    let uid = r.get::<String, _>(0);
    limit(&uid)?;
    Ok(
        json!({"id":uid,"email":r.get::<String,_>(1),"name":r.get::<String,_>(2),"admin":r.get::<String,_>(3)=="admin"}),
    )
}
pub(super) async fn issue(t: &mut Tx<'_>, h: &HeaderMap, uid: &str) -> Result<String> {
    // Serialize all session issuers (including QQ) against an administrator disabling the account.
    q("SELECT id FROM users WHERE id=? FOR UPDATE").bind(uid).fetch_one(&mut **t).await?;
    if scalar::<_,i64>("SELECT disabled FROM customer_profiles WHERE uid=? FOR UPDATE")
        .bind(uid).fetch_optional(&mut **t).await? == Some(1) {
        return Err(fail(403,"DISABLED","账户已停用，请联系管理员"));
    }
    let raw = id("") + &id("");
    q("DELETE FROM sessions WHERE token=?")
        .bind(token(h))
        .execute(&mut **t)
        .await?;
    q("INSERT INTO sessions VALUES (?,?,?)")
        .bind(hash(&raw))
        .bind(uid)
        .bind(now() + 86400000)
        .execute(&mut **t)
        .await?;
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
    let out = match path {
        "auth/challenge" => return challenge::issue_login(&s.db, h, v).await,
        "auth/challenge/verify" => return challenge::verify_login(h, v),
        "auth/logout" => {
            q("DELETE FROM sessions WHERE token=?")
                .bind(token(h))
                .execute(&s.db)
                .await?;
            json!({"ok":true})
        }
        "auth/login" | "auth/register" | "auth/qq/login" | "auth/qq/register" => {
            let ip = header_value(h, "x-real-ip");
            throttle(
                format!("addr:{ip}"),
                if cfg!(feature = "lab") { 500 } else { 50 },
            )?;
            // Spend the one-time proof before account lookup or password hashing.
            challenge::check_login(&s.db, h, v, path).await?;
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
                let _permit = s.hash_slots.acquire().await?;
                let d = tokio::task::spawn_blocking(move || pass(&p)).await??;
                drop(_permit);
                t = s.db.begin().await?;
                let uid = create(&mut t, &e, &name, &d, "user").await?;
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
                t = s.db.begin().await?;
                let locked=q(&format!("{lookup} FOR UPDATE")).bind(&e)
                    .fetch_optional(&mut *t).await?.ok_or_else(unauth)?;
                if locked.get::<String,_>(0)!=user.get::<String,_>(0) ||
                   locked.get::<String,_>(2)!=user.get::<String,_>(2) {return Err(unauth());}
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
            t.commit().await?;
            json!({"id":uid,"name":name,"email":e,"admin":admin})
        }
        _ => return Err(missing()),
    };
    let mut r = Json(out).into_response();
    set_session(&mut r, &raw)?;
    qq::clear(&mut r);
    Ok(r)
}
