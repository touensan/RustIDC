use crate::*;
use std::net::IpAddr;

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const POLICY: &str = "admin.security";

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in padded.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (word, bytes) in w.iter_mut().zip(block.chunks_exact(4)) {
            *word = u32::from_be_bytes(bytes.try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i-3] ^ w[i-8] ^ w[i-14] ^ w[i-16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, word) in w.into_iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let next = a.rotate_left(5).wrapping_add(f).wrapping_add(e)
                .wrapping_add(k).wrapping_add(word);
            (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
        }
        for (state, x) in h.iter_mut().zip([a, b, c, d, e]) {
            *state = state.wrapping_add(x);
        }
    }
    let mut out = [0; 20];
    for (bytes, word) in out.chunks_exact_mut(4).zip(h) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac(key: &[u8], message: &[u8]) -> [u8; 20] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..20].copy_from_slice(&sha1(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = block.map(|b| b ^ 0x36).to_vec();
    inner.extend_from_slice(message);
    let mut outer = block.map(|b| b ^ 0x5c).to_vec();
    outer.extend_from_slice(&sha1(&inner));
    sha1(&outer)
}

// Authenticator URIs use the unpadded RFC 4648 alphabet.
fn base32(data: &[u8]) -> String {
    let mut out = String::new();
    let (mut buf, mut bits) = (0u16, 0);
    for &byte in data {
        buf = (buf << 8) | u16::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((buf >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((buf << (5 - bits)) & 31) as usize] as char);
    }
    out
}

fn decode(input: &str) -> Option<Vec<u8>> {
    let raw = input.trim_end_matches('=');
    if raw.len() != input.len() && input.len() != raw.len().div_ceil(8) * 8 {
        return None;
    }
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u16, 0);
    for byte in raw.bytes() {
        let n = ALPHABET.iter().position(|&b| b == byte.to_ascii_uppercase())?;
        buf = (buf << 5) | n as u16;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    (bits < 5 && buf & ((1 << bits) - 1) == 0).then_some(out)
}

fn equal(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= std::hint::black_box(x ^ y);
    }
    diff == 0
}

fn totp(key: &[u8], seconds: u64) -> String {
    let digest = hmac(key, &(seconds / 30).to_be_bytes());
    let pos = (digest[19] & 15) as usize;
    let n = u32::from_be_bytes(digest[pos..pos+4].try_into().unwrap()) & 0x7fff_ffff;
    format!("{:06}", n % 1_000_000)
}

fn fresh_step(secret: &str, code: &str, ts: u64, last: Option<i64>) -> Option<i64> {
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let key = decode(secret).filter(|k| k.len() == 20)?;
    let mut matched = None;
    for time in [ts.saturating_sub(30), ts, ts + 30] {
        if equal(totp(&key, time).as_bytes(), code.as_bytes()) {
            matched = Some((time / 30) as i64);
        }
    }
    matched.filter(|step| *step > last.unwrap_or(-1))
}

fn recovery_codes() -> (Vec<String>, Vec<String>) {
    let mut codes = Vec::new();
    let mut hashes = Vec::new();
    while codes.len() < 8 {
        let mut code = base32(&rand::random::<[u8; 5]>());
        code.insert(4, '-');
        if !codes.contains(&code) {
            let salt = id("");
            hashes.push(format!("{salt}:{}", hash(format!("{salt}:{code}"))));
            codes.push(code);
        }
    }
    (codes, hashes)
}

fn consume(hashes: &mut Vec<String>, code: &str) -> bool {
    if code.len() != 9 { return false; }
    let before = hashes.len();
    let code = code.to_ascii_uppercase();
    hashes.retain(|entry| {
        let Some((salt, digest)) = entry.split_once(':') else { return true };
        !equal(hash(format!("{salt}:{code}")).as_bytes(), digest.as_bytes())
    });
    before != hashes.len()
}

pub async fn status(db: &Pool, uid: &str) -> Result<V> {
    let row = q("SELECT enrolled_at,recovery_hashes FROM admin_mfa WHERE uid=? AND enabled=1")
        .bind(uid).fetch_optional(db).await?;
    let Some(r) = row else {
        return Ok(json!({"enabled":false,"enrolledAt":null,"recoveryRemaining":0}));
    };
    let hashes: Vec<String> = serde_json::from_str(&r.try_get::<String,_>(1)?)?;
    Ok(json!({"enabled":true,"enrolledAt":r.try_get::<Option<i64>,_>(0)?,"recoveryRemaining":hashes.len()}))
}

pub async fn setup(s: &App, uid: &str) -> Result<V> {
    if !active() { return Err(missing()); }
    let mut t = s.db.begin().await?;
    let account: String = scalar("SELECT email FROM users WHERE id=? AND role_code='admin' FOR UPDATE")
        .bind(uid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    if scalar::<_,i64>("SELECT CAST(enabled AS SIGNED) FROM admin_mfa WHERE uid=? FOR UPDATE")
        .bind(uid).fetch_optional(&mut *t).await? == Some(1) {
        return Err(bad("已启用二次验证，请先停用"));
    }
    let secret = base32(&rand::random::<[u8; 20]>());
    q("INSERT INTO admin_mfa(uid,secret_b32,enabled,recovery_hashes,updated) VALUES(?,?,0,'[]',?)
       ON DUPLICATE KEY UPDATE secret_b32=VALUES(secret_b32),updated=VALUES(updated)")
        .bind(uid).bind(&secret).bind(now()).execute(&mut *t).await?;
    t.commit().await?;
    let mut uri = reqwest::Url::parse("otpauth://totp/RustIDC:")?;
    uri.set_path(&format!("RustIDC:{account}"));
    uri.query_pairs_mut().append_pair("secret", &secret).append_pair("issuer", "RustIDC")
        .append_pair("digits", "6").append_pair("period", "30");
    Ok(json!({"secretBase32":secret,"otpauthUri":uri.as_str(),"issuer":"RustIDC","account":account}))
}

fn invalid(code: &str) -> anyhow::Error {
    if code.is_empty() {
        fail_detail(401, "MFA_REQUIRED", "请同时输入管理员二次验证码（TOTP）", json!({"mfaRequired":true}))
    } else {
        fail(401, "MFA_INVALID", "二次验证码无效")
    }
}

pub async fn enable(s: &App, uid: &str, v: &V) -> Result<V> {
    auth::confirm(s, uid, v).await?;
    let mut t = s.db.begin().await?;
    let secret: String = scalar("SELECT secret_b32 FROM admin_mfa WHERE uid=? AND enabled=0 FOR UPDATE")
        .bind(uid).fetch_optional(&mut *t).await?.ok_or_else(|| bad("请先设置二次验证"))?;
    let code = st(v, "totpCode").trim();
    let step = fresh_step(&secret, code, (now()/1000) as u64, None).ok_or_else(|| invalid(code))?;
    let (codes, hashes) = recovery_codes();
    let ts = now();
    q("UPDATE admin_mfa SET enabled=1,last_totp_step=?,recovery_hashes=?,enrolled_at=?,updated=? WHERE uid=?")
        .bind(step).bind(serde_json::to_string(&hashes)?).bind(ts).bind(ts).bind(uid).execute(&mut *t).await?;
    audit(&mut t, uid, "启用二次验证", uid, "").await?;
    t.commit().await?;
    Ok(json!({"enabled":true,"recoveryCodes":codes}))
}

// Second factors are opt-in per installation. Without the server file
// `mfa.enabled` containing 1, no sign-in or sensitive action asks for a code.
pub fn active() -> bool {
    cfg!(test) || secret("mfa.enabled").as_deref() == Some("1")
}

// None means no enabled factor. Keep the row locked through consumption or deletion.
async fn verify_locked(t: &mut Tx<'_>, uid: &str, code: &str) -> Result<Option<bool>> {
    let row = q("SELECT secret_b32,recovery_hashes,last_totp_step FROM admin_mfa WHERE uid=? AND enabled=1 FOR UPDATE")
        .bind(uid).fetch_optional(&mut **t).await?;
    let Some(r) = row else { return Ok(None) };
    if let Some(step) = fresh_step(&r.try_get::<String,_>(0)?, code, (now()/1000) as u64, r.try_get(2)?) {
        q("UPDATE admin_mfa SET last_totp_step=?,updated=? WHERE uid=?")
            .bind(step).bind(now()).bind(uid).execute(&mut **t).await?;
        return Ok(Some(true));
    }
    let mut hashes: Vec<String> = serde_json::from_str(&r.try_get::<String,_>(1)?)?;
    if !consume(&mut hashes, code) { return Ok(Some(false)); }
    q("UPDATE admin_mfa SET recovery_hashes=?,updated=? WHERE uid=?")
        .bind(serde_json::to_string(&hashes)?).bind(now()).bind(uid).execute(&mut **t).await?;
    Ok(Some(true))
}

// Serialize policy changes and unenrollment in the same lock order.
async fn locked_requirement(t: &mut Tx<'_>) -> Result<bool> {
    let raw: Option<String> = scalar("SELECT body FROM config_store WHERE item=? FOR UPDATE")
        .bind(POLICY).fetch_optional(&mut **t).await?;
    Ok(raw.map(parse).transpose()?.unwrap_or(V::Null)["requireMfaForAdmins"] == true)
}

pub async fn disable(s: &App, uid: &str, v: &V) -> Result<V> {
    auth::confirm(s, uid, v).await?;
    let mut t = s.db.begin().await?;
    if locked_requirement(&mut t).await? {
        return Err(fail(403, "MFA_REQUIRED", "系统安全策略已强制开启管理员 MFA，无法关闭"));
    }
    let code = st(v, "totpCode").trim();
    if verify_locked(&mut t, uid, code).await? != Some(true) { return Err(invalid(code)); }
    q("DELETE FROM admin_mfa WHERE uid=?").bind(uid).execute(&mut *t).await?;
    audit(&mut t, uid, "停用二次验证", uid, "").await?;
    t.commit().await?;
    Ok(json!({"enabled":false}))
}

pub async fn verify_for_login(db: &Pool, uid: &str, code: &str) -> Result<bool> {
    if !active() { return Ok(true); }
    let mut t = db.begin().await?;
    let valid = verify_locked(&mut t, uid, code.trim()).await?.unwrap_or(true);
    t.commit().await?;
    Ok(valid)
}

pub async fn verify_if_enabled(db: &Pool, uid: &str, code: &str) -> Result<()> {
    if !verify_for_login(db, uid, code).await? { return Err(invalid(code.trim())); }
    Ok(())
}

fn network(entry: &str) -> Option<(IpAddr, u8)> {
    let (host, prefix) = match entry.split_once('/') {
        Some((host, bits)) if bits.bytes().all(|b| b.is_ascii_digit()) => (host, Some(bits.parse::<u8>().ok()?)),
        Some(_) => return None,
        None => (entry, None),
    };
    let ip = host.parse::<IpAddr>().ok()?;
    let width = if ip.is_ipv4() { 32 } else { 128 };
    let bits = prefix.unwrap_or(width);
    (bits <= width).then_some((ip, bits))
}

fn matches_ip(ip: IpAddr, entry: &str) -> bool {
    match (ip, network(entry)) {
        (IpAddr::V4(a), Some((IpAddr::V4(b), n))) =>
            (u32::from(a) ^ u32::from(b)).leading_zeros() >= u32::from(n),
        (IpAddr::V6(a), Some((IpAddr::V6(b), n))) =>
            (u128::from(a) ^ u128::from(b)).leading_zeros() >= u32::from(n),
        _ => false,
    }
}

fn permitted(ip: &str, list: &[String]) -> bool {
    list.is_empty() || ip.parse().is_ok_and(|addr| list.iter().any(|entry| matches_ip(addr, entry)))
}

async fn policy(db: &Pool) -> Result<(Vec<String>, bool)> {
    let mut v = setting(db, POLICY).await?;
    let list = if v.get("ipAllowlist").is_some() {
        serde_json::from_value(v["ipAllowlist"].take())?
    } else { Vec::new() };
    Ok((list, active() && v["requireMfaForAdmins"] == true))
}

fn enrollment_route(p: &[&str]) -> bool {
    matches!(p, ["admin", "mfa"] | ["admin", "mfa", "setup" | "enable"])
}

pub async fn enforce_admin_mfa_policy(db: &Pool, uid: &str, p: &[&str]) -> Result<()> {
    if enrollment_route(p) || !policy(db).await?.1 {
        return Ok(());
    }
    if q("SELECT 1 FROM admin_mfa WHERE uid=? AND enabled=1")
        .bind(uid).fetch_optional(db).await?.is_none() {
        return Err(fail_detail(403, "MFA_ENROLLMENT_REQUIRED",
            "系统已强制要求管理员开启 MFA 二次认证，请先前往「安全与权限」完成绑定",
            json!({"mfaEnrollmentRequired":true})));
    }
    Ok(())
}

pub async fn check_admin_ip(db: &Pool, h: &HeaderMap) -> Result<()> {
    let (list, _) = policy(db).await?;
    if !permitted(&auth::client_ip(h), &list) {
        return Err(fail(403, "IP_DENIED", "当前 IP 不在管理员允许白名单内"));
    }
    Ok(())
}

pub async fn get_security_policy(db: &Pool, h: &HeaderMap) -> Result<V> {
    let (list, required) = policy(db).await?;
    Ok(json!({"ipAllowlist":list,"currentIp":auth::client_ip(h),"requireMfaForAdmins":required}))
}

pub async fn save_security_policy(s: &App, uid: &str, h: &HeaderMap, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, uid, v).await?;
    let mut list = Vec::new();
    for item in vals(&v["ipAllowlist"])? {
        let entry = item.as_str().unwrap_or_default().trim();
        if network(entry).is_none() { return Err(bad("请输入有效的 IP 地址或 CIDR 网段")); }
        list.push(entry.to_owned());
    }
    let ip = auth::client_ip(h);
    if !permitted(&ip, &list) {
        return Err(bad("新的 IP 白名单不包含您当前 IP，已拦截以防自锁"));
    }
    let mut t = s.db.begin().await?;
    let current = locked_requirement(&mut t).await?;
    let required = match v.get("requireMfaForAdmins") {
        Some(value) => value.as_bool().ok_or_else(|| bad("二次验证策略格式无效"))?,
        None => current,
    };
    let required = required && active();
    if required && q("SELECT 1 FROM admin_mfa WHERE uid=? AND enabled=1 FOR UPDATE")
        .bind(uid).fetch_optional(&mut *t).await?.is_none() {
        return Err(bad("开启强制管理员 MFA 前，请您本人先完成 MFA 绑定以防自锁"));
    }
    let mut data = json!({"ipAllowlist":list,"requireMfaForAdmins":required});
    save(&mut t, POLICY, &data).await?;
    audit(&mut t, uid, "更新管理员安全策略", POLICY, &data.to_string()).await?;
    t.commit().await?;
    data["currentIp"] = json!(ip);
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_self_enrollment_is_exempt() {
        for path in ["admin/mfa", "admin/mfa/setup", "admin/mfa/enable"] {
            assert!(enrollment_route(&path.split('/').collect::<Vec<_>>()));
        }
        for path in ["admin/mfa/disable", "admin/mfa/setup/other", "admin/overview", "admin/security"] {
            assert!(!enrollment_route(&path.split('/').collect::<Vec<_>>()));
        }
    }

    #[test]
    fn rfc6238_sha1() {
        let key = b"12345678901234567890";
        for (ts, expected) in [(59,"287082"), (1111111109,"081804"), (1234567890,"005924"),
                               (20000000000,"353130")] {
            assert_eq!(totp(key, ts), expected);
        }
    }

    #[test]
    fn replay_in_same_or_adjacent_window_is_rejected() {
        let key = b"12345678901234567890";
        let secret = base32(key);
        let code = totp(key, 60);
        let accepted = fresh_step(&secret, &code, 59, None);
        assert_eq!(accepted, Some(2));
        for ts in [59, 60, 89, 90] {
            assert_eq!(fresh_step(&secret, &code, ts, accepted), None);
        }
        assert_eq!(fresh_step(&secret, &totp(key, 90), 90, accepted), Some(3));
    }

    #[test]
    fn base32_roundtrip() {
        for data in [b"".as_slice(), b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar", &[255; 20]] {
            assert_eq!(decode(&base32(data)).unwrap(), data);
        }
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI");
        assert_eq!(decode("MY======").unwrap(), b"f");
        for bad in ["A", "A8", "MZ", "MY=", "=MY"] { assert!(decode(bad).is_none()); }
    }

    #[test]
    fn network_boundaries() {
        let v4 = "192.0.2.4".parse().unwrap();
        let v6 = "2001:db8::1".parse().unwrap();
        assert!(matches_ip(v4, "192.0.2.4"));
        assert!(matches_ip(v4, "192.0.2.0/24"));
        assert!(!matches_ip(v4, "192.0.2.0/30"));
        assert!(matches_ip(v4, "0.0.0.0/0"));
        assert!(matches_ip(v6, "2001:db8::/32"));
        assert!(matches_ip(v6, "2001:db8::1/128"));
        assert!(!matches_ip(v6, "2001:db9::/32"));
        assert!(!matches_ip(v6, "0.0.0.0/0"));
        for bad in ["::/129","1.2.3.4/33","::/","::/+1","localhost"] {
            assert!(network(bad).is_none());
        }
    }

    #[test]
    fn single_use_recovery() {
        let (codes, mut hashes) = recovery_codes();
        assert_eq!(codes.len(), 8);
        assert!(consume(&mut hashes, &codes[0]));
        assert!(!consume(&mut hashes, &codes[0]));
        assert_eq!(hashes.len(), 7);
    }
}

#[cfg(test)]
mod policy_integration {
    use super::*;

    async fn request(base: &str, session: &str, path: &str, body: V, status: u16) -> Result<V> {
        let client = reqwest::Client::builder().no_proxy().build()?;
        let url = format!("{base}/api/v1/admin/{path}");
        let req = if body.is_null() {
            client.get(url)
        } else {
            client.post(url).header("x-rustidc", "1").header("idempotency-key", id("K")).json(&body)
        };
        let res = req.header("cookie", format!("rustidc_session={session}")).send().await?;
        let actual = res.status().as_u16();
        let data: V = res.json().await?;
        assert_eq!(actual, status, "{path}: {}", data["code"]);
        Ok(data)
    }

    async fn enroll(base: &str, session: &str, password: &str) -> Result<(String, V)> {
        assert_eq!(request(base, session, "mfa", V::Null, 200).await?["enabled"], false);
        let setup = request(base, session, "mfa/setup", json!({}), 200).await?;
        let key = decode(st(&setup, "secretBase32")).context("setup secret")?;
        let code = totp(&key, (now()/1000) as u64);
        let enabled = request(base, session, "mfa/enable",
            json!({"password":password,"totpCode":code}), 200).await?;
        assert_eq!(enabled["enabled"], true);
        Ok((totp(&key, (now()/1000) as u64 + 30), enabled["recoveryCodes"][0].clone()))
    }

    #[tokio::test]
    #[ignore = "requires a fresh disposable rustidc_test_* MySQL database"]
    async fn admin_enrollment_and_response_permissions() -> Result<()> {
        let db = MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
        let name: String = scalar("SELECT DATABASE()").fetch_one(&db).await?;
        anyhow::ensure!(name.starts_with("rustidc_test_"));
        migrate(&db).await?;
        anyhow::ensure!(scalar::<_,i64>("SELECT COUNT(*) FROM users").fetch_one(&db).await? == 0);
        let password = id("Pass");
        let digest = auth::pass(&password)?;
        let root = id("session");
        let support = id("session");
        let mut t = db.begin().await?;
        for (role, session) in [("super_admin", &root), ("support", &support)] {
            let uid = auth::create(&mut t, &format!("{role}@example.test"), role, &digest, "admin").await?;
            q("INSERT INTO admin_role_members(uid,role_id,created,updated) VALUES(?,?,0,0)")
                .bind(&uid).bind(format!("role_{role}")).execute(&mut *t).await?;
            q("INSERT INTO sessions(token,uid,expires) VALUES(?,?,?)")
                .bind(hash(session)).bind(uid).bind(now()+600_000).execute(&mut *t).await?;
        }
        t.commit().await?;
        let s = Arc::new(Server {
            db: db.clone(), mofang:false, catalog_key:"catalog", provider_name:"fixture",
            up:None, origin:String::new(), procurement:Procurement::Closed, limit:0, merchant:"private".into(),
            guest_slots:tokio::sync::Semaphore::new(1), hash_slots:tokio::sync::Semaphore::new(1), remote_slots:tokio::sync::Semaphore::new(1),
        });
        let app = Router::new().route("/api/v1/{*path}", axum::routing::any(api)).with_state(s);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base = &format!("http://{}", listener.local_addr()?);
        let server = tokio::spawn(async move { axum::serve(listener, app).await });
        let mut policy = json!({"ipAllowlist":[],"requireMfaForAdmins":true,"password":password});
        let denied = request(base, &root, "security", policy.clone(), 422).await?;
        assert!(st(&denied, "message").contains("防自锁"));
        let (next_code, recovery) = enroll(base, &root, &password).await?;
        policy["totpCode"] = recovery;
        assert_eq!(request(base, &root, "security", policy, 200).await?["requireMfaForAdmins"], true);
        let blocked = request(base, &support, "overview", V::Null, 403).await?;
        assert_eq!(blocked["code"], "MFA_ENROLLMENT_REQUIRED");
        assert_eq!(blocked["details"]["mfaEnrollmentRequired"], true);
        let (_, recovery) = enroll(base, &support, &password).await?;
        request(base, &support, "mfa/disable", json!({"password":password,"totpCode":recovery}), 403).await?;
        let customer = request(base, &root, "customers/create", json!({
            "email":"fixture@example.test","name":"fixture","password":password,
            "initialPassword":id("Customer"),"totpCode":next_code
        }), 200).await?;
        let uid = customer["id"].as_str().context("customer id")?;
        q("INSERT INTO orders(id,uid,label,kind,state,total,captured,cost,items,created,expires)
           VALUES('O1',?,'test','test','done',700,700,400,'[]',?,0)")
            .bind(uid).bind(now()).execute(&db).await?;
        q("INSERT INTO invoices(order_id,total) VALUES('O1',700)").execute(&db).await?;
        q("INSERT INTO ledger(id,event_key,uid,order_id,kind,label,amount,delta_frozen,balance,frozen,created)
           VALUES('L1','test',?,'O1','test','test',-700,0,0,0,0)").bind(uid).execute(&db).await?;
        q("INSERT INTO audit_events(id,actor,action_name,target,detail,created)
           VALUES('A1','fixture','test','O1','private',0)").execute(&db).await?;
        let full = request(base, &root, "overview", V::Null, 200).await?;
        assert_eq!(full["stats"]["sales"], 700);
        assert_eq!(full["merchant"], "private");
        assert!(!vals(&full["recentAudits"])?.is_empty());
        let limited = request(base, &support, "overview", V::Null, 200).await?;
        assert_eq!(limited["recentOrders"][0]["id"], "O1");
        for key in ["audit","recentAudits","supplierProfiles","offers","discrepancies"] {
            assert_eq!(limited[key], json!([]));
        }
        for key in ["merchant","provider","procurement","reconcile"] { assert!(limited[key].is_null()); }
        for key in ["sales","cost","held","todaySales","monthSales","anomalyCount"] {
            assert_eq!(limited["stats"][key], 0);
        }
        let full = request(base, &root, "orders/O1/trace", V::Null, 200).await?;
        let limited = request(base, &support, "orders/O1/trace", V::Null, 200).await?;
        assert_eq!(limited["order"]["id"], "O1");
        for key in ["audits","ledger","invoices"] {
            assert!(!vals(&full[key])?.is_empty());
            assert_eq!(limited[key], json!([]));
        }
        server.abort();
        Ok(())
    }
}
