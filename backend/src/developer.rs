use crate::*;
use rand::{Rng, RngCore};
use ring::{aead, hmac};

fn unavailable() -> anyhow::Error {
    fail(503, "KEY_UNAVAILABLE", "密钥保护服务暂不可用，请联系管理员")
}

pub(crate) fn parse_key(raw: &str) -> Result<[u8; 32]> {
    if raw.len() != 64 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(unavailable());
    }
    let mut key = [0; 32];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&raw[i*2..i*2+2],16).map_err(|_|unavailable())?;
    }
    Ok(key)
}

static MASTER: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();

fn master() -> Result<[u8; 32]> {
    #[cfg(test)]
    if MASTER.get().is_none() {
        return parse_key(&secret("developer.key").ok_or_else(unavailable)?);
    }
    MASTER.get().copied().ok_or_else(unavailable)
}

const DEVELOPER: &str = "developer.key";
const CONNECTIONS: &str = "connections.key";

fn load_or_create(dir: &std::path::Path, public: &std::path::Path, name: &str, fresh: bool) -> Result<[u8; 32]> {
    use std::{fs, io::Write, os::unix::fs::{OpenOptionsExt, PermissionsExt}};
    let dir = dir.canonicalize()?;
    anyhow::ensure!(!dir.starts_with(public.canonicalize()?), "configuration directory inside public files");
    let path = dir.join(name);
    match path.symlink_metadata() {
        Ok(meta) => {
            anyhow::ensure!(meta.is_file() && meta.permissions().mode() & 0o077 == 0,
                "{name} must be a private regular file (0600)");
            parse_key(fs::read_to_string(path)?.trim()).with_context(||format!("invalid {name}"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && fresh => {
            // Publish only a fully synced key. A competing installer can never be overwritten.
            let tmp = dir.join(id(".key-"));
            let mut file = fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&tmp)?;
            let result = (|| -> Result<[u8; 32]> {
                let mut key = [0u8; 32];
                rand::rngs::OsRng.try_fill_bytes(&mut key).map_err(|_|unavailable())?;
                for byte in key { write!(file, "{byte:02x}")?; }
                file.sync_all()?;
                fs::hard_link(&tmp, &path)?;
                Ok(key)
            })();
            fs::remove_file(tmp)?;
            fs::File::open(&dir)?.sync_all()?;
            result
        }
        Err(e) => Err(e).with_context(||format!("restore the original {name} from backup")),
    }
}

pub async fn initialize(db: &Pool, public: &std::path::Path) -> Result<()> {
    let key = persistent_key(db, &config_root(), public).await?;
    connection_key(db, &config_root(), public).await?;
    MASTER.set(key).map_err(|_|unavailable())
}

// Supplier connections, hosting and machine credentials share this key. Create it
// once, then refuse to start with a different file than the one that sealed them.
async fn connection_key(db: &Pool, root: &std::path::Path, public: &std::path::Path) -> Result<()> {
    const MARKER: &str = "connections.master.v1";
    let mut tx = db.begin().await?;
    let marker = desk::locked(&mut tx, MARKER).await?;
    let fresh = marker.is_null() && scalar::<_, i64>("SELECT (SELECT COUNT(*) FROM supplier_connections)
        +(SELECT COUNT(*) FROM hosting_network WHERE sealed IS NOT NULL)
        +(SELECT COUNT(*) FROM hosting_sites WHERE origin_sealed IS NOT NULL)
        +(SELECT COUNT(*) FROM rain_after)").fetch_one(&mut *tx).await? == 0;
    let fingerprint = json!(hash(load_or_create(root, public, CONNECTIONS, fresh)?));
    if marker.is_null() {
        save(&mut tx, MARKER, &fingerprint).await?;
    } else {
        anyhow::ensure!(marker == fingerprint, "restore the original connections.key from backup");
    }
    tx.commit().await?;
    Ok(())
}

async fn persistent_key(db: &Pool, root: &std::path::Path, public: &std::path::Path) -> Result<[u8;32]> {
    const MARKER: &str = "developer.master.v1";
    let mut tx = db.begin().await?;
    let marker = desk::locked(&mut tx, MARKER).await?;
    let fresh = marker.is_null() && scalar::<_, i64>("SELECT COUNT(*) FROM developer_vault")
        .fetch_one(&mut *tx).await? == 0;
    let key = load_or_create(root, public, DEVELOPER, fresh)?;
    let fingerprint = json!(hash(key));
    if marker.is_null() {
        if !fresh {
            let row = q("SELECT uid,digest,sealed FROM developer_vault LIMIT 1").fetch_one(&mut *tx).await?;
            unseal(&key, row.get(0), row.get(1), row.get(2)).context("restore the original developer.key")?;
        }
        save(&mut tx, MARKER, &fingerprint).await?;
    } else {
        anyhow::ensure!(marker == fingerprint, "restore the original developer.key from backup");
    }
    tx.commit().await?;
    Ok(key)
}

#[test]
fn private_key_persistence_and_loss() -> Result<()> {
    use std::fs;
    let dir = env::temp_dir().join(id("rustidc-test-"));
    fs::create_dir(&dir)?;
    let public = dir.join("public");
    fs::create_dir(&public)?;
    let path = dir.join("developer.key");
    assert!(load_or_create(&public,&public,DEVELOPER,true).is_err());
    let first = load_or_create(&dir,&public,DEVELOPER,true)?;
    assert!(first == load_or_create(&dir,&public,DEVELOPER,false)?);
    assert!(first == load_or_create(&dir,&public,DEVELOPER,true)?);
    fs::write(&path,"bad")?;
    assert!(load_or_create(&dir,&public,DEVELOPER,true).is_err());
    fs::remove_file(path)?;
    assert!(load_or_create(&dir,&public,DEVELOPER,false).is_err());
    fs::remove_dir(public)?;
    fs::remove_dir(dir)?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires a fresh disposable rustidc_test_* MySQL database"]
async fn oss_upgrade_mysql() -> Result<()> {
    use std::fs;
    let db = MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    let name: String = scalar("SELECT DATABASE()").fetch_one(&db).await?;
    anyhow::ensure!(name.starts_with("rustidc_test_"));
    anyhow::ensure!(scalar::<_,i64>("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE()").fetch_one(&db).await? == 0);
    migrate_schemas(&db, &MIGRATIONS[..10]).await?;
    q("INSERT INTO users VALUES('legacy','admin@example.test','Admin','disabled','admin',0)").execute(&db).await?;
    let mut tx = db.begin().await?;
    save(&mut tx,"site.brand",&json!({"name":"Example Shop","revision":"V1"})).await?;
    tx.commit().await?;
    migrate(&db).await?;
    migrate(&db).await?;
    assert_eq!(setting(&db,"site.brand").await?["name"],"Example Shop");
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM users WHERE role_code='admin'").fetch_one(&db).await?,1);
    let dir = env::temp_dir().join(id("rustidc-upgrade-"));
    fs::create_dir(&dir)?;
    let public = dir.join("public");
    fs::create_dir(&public)?;
    let path = dir.join("developer.key");
    let first = persistent_key(&db,&dir,&public).await?;
    assert!(first == persistent_key(&db,&dir,&public).await?);
    fs::write(&path,"ff".repeat(32))?;
    assert!(persistent_key(&db,&dir,&public).await.is_err());
    fs::remove_file(&path)?;
    assert!(persistent_key(&db,&dir,&public).await.is_err());
    assert!(!path.exists());
    let path = dir.join(CONNECTIONS);
    connection_key(&db,&dir,&public).await?;
    connection_key(&db,&dir,&public).await?;
    fs::write(&path,"ff".repeat(32))?;
    assert!(connection_key(&db,&dir,&public).await.is_err());
    fs::remove_file(&path)?;
    assert!(connection_key(&db,&dir,&public).await.is_err());
    assert!(!path.exists());
    fs::remove_dir(public)?;
    fs::remove_dir(dir)?;
    q("INSERT INTO schema_log VALUES(?, 'future', 0)").bind(MIGRATIONS.len() as i32 + 1).execute(&db).await?;
    migrate(&db).await?;
    assert!(schema_ready(&db).await);
    q("UPDATE schema_log SET digest='changed' WHERE version_no=1").execute(&db).await?;
    assert!(!schema_ready(&db).await);
    assert!(migrate(&db).await.is_err());
    Ok(())
}

pub(crate) fn derive(key: &[u8; 32], label: &[u8]) -> hmac::Tag {
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256,key), label)
}

fn cipher(key: &[u8; 32]) -> Result<aead::LessSafeKey> {
    let subkey = derive(key,b"developer/v1/encryption");
    let raw = aead::UnboundKey::new(&aead::AES_256_GCM,subkey.as_ref()).map_err(|_|unavailable())?;
    Ok(aead::LessSafeKey::new(raw))
}

fn seal(key: &[u8; 32], uid: &str, digest: &str, token: &str) -> Result<Vec<u8>> {
    let mut nonce = [0;12];
    rand::rngs::OsRng.try_fill_bytes(&mut nonce).map_err(|_|unavailable())?;
    let mut data = token.as_bytes().to_vec();
    let aad = format!("developer/v1:{uid}:{digest}");
    cipher(key)?.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(nonce),
        aead::Aad::from(aad.as_bytes()), &mut data).map_err(|_|unavailable())?;
    let mut sealed = nonce.to_vec();
    sealed.extend(data);
    Ok(sealed)
}

fn unseal(key: &[u8; 32], uid: &str, digest: &str, mut sealed: Vec<u8>) -> Result<String> {
    if sealed.len() != 12 + 67 + 16 { return Err(unavailable()); }
    let (nonce,data) = sealed.split_at_mut(12);
    let aad = format!("developer/v1:{uid}:{digest}");
    let token = cipher(key)?.open_in_place(aead::Nonce::try_assume_unique_for_key(nonce).map_err(|_|unavailable())?,
        aead::Aad::from(aad.as_bytes()),data).map_err(|_|unavailable())?;
    if hash(&*token) != digest { return Err(unavailable()); }
    Ok(std::str::from_utf8(token).map_err(|_|unavailable())?.to_owned())
}

fn proof(key: &[u8; 32], rid: &str, uid: &str, email: &str, digest: &str, code: &str) -> String {
    let subkey = derive(key,b"developer/v1/reveal-code");
    let input = format!("{rid}:{uid}:{}:{digest}:{code}",hash(email));
    let tag = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256,subkey.as_ref()),input.as_bytes());
    hash(tag.as_ref())
}

fn hint(email: &str) -> String {
    let Some((name,domain)) = email.split_once('@') else { return String::new() };
    let first = if name.len()>1 { name.chars().next().unwrap_or('*') } else { '*' };
    format!("{first}***@{domain}")
}

pub async fn info(db:&Pool,uid:&str)->Result<V>{
    let row=q("SELECT u.email,k.suffix,k.power,k.spend,k.created,k.last_used AS lastUsed,v.uid AS vault_uid
        FROM users u LEFT JOIN developer_keys k ON k.uid=u.id AND k.digest IS NOT NULL
        LEFT JOIN developer_vault v ON v.uid=k.uid AND v.digest=k.digest WHERE u.id=?")
        .bind(uid).fetch_one(db).await?;
    let mut out=json!({"emailHint":hint(row.try_get("email")?),
        "recoverable":row.try_get::<Option<String>,_>("vault_uid")?.is_some()});
    if let Some(suffix)=row.try_get::<Option<String>,_>("suffix")? {
        out["suffix"]=json!(suffix);
        for col in ["power","spend","created","lastUsed"] {
            out[col]=json!(row.try_get::<Option<i64>,_>(col)?);
        }
    }
    Ok(out)
}

async fn retire(t:&mut Tx<'_>,uid:&str)->Result<()> {
    q("UPDATE password_resets SET used_at=? WHERE uid=? AND purpose='developer_reveal' AND used_at IS NULL")
        .bind(now()).bind(uid).execute(&mut **t).await?;
    Ok(())
}

pub async fn change(s:&App,uid:&str,v:&V)->Result<V>{
    let action=st(v,"action");
    match action {
        "sendCode" => auth::throttle(format!("developer-send:{uid}"),8)?,
        "reveal" => auth::throttle(format!("developer-check:{uid}"),15)?,
        "issue"|"revoke" => {
            auth::confirm_owner(s,uid,v).await?;
            mfa::verify_if_enabled(&s.db,uid,st(v,"totpCode")).await?;
        }
        _=>return Err(bad("请选择密钥操作"))
    }
    // Serialize all four actions with email changes, then lock the current key.
    let mut t=s.db.begin().await?;
    let email:String=scalar("SELECT email FROM users WHERE id=? FOR UPDATE")
        .bind(uid).fetch_one(&mut *t).await?;
    if matches!(action,"sendCode"|"reveal") {
        let row=q("SELECT k.digest,v.sealed FROM developer_keys k LEFT JOIN developer_vault v
            ON v.uid=k.uid AND v.digest=k.digest WHERE k.uid=? AND k.digest IS NOT NULL FOR UPDATE")
            .bind(uid).fetch_optional(&mut *t).await?.ok_or_else(||bad("当前没有有效密钥"))?;
        let digest:String=row.try_get(0)?;
        let sealed:Vec<u8>=row.try_get::<Option<Vec<u8>>,_>(1)?
            .ok_or_else(||fail(409,"KEY_LEGACY","旧密钥仅保存摘要，轮换后才可再次查看"))?;
        let key=master()?;
        let address=auth::code_email_key(&email);
        if action=="sendCode" {
            if q("SELECT id FROM password_resets WHERE uid=? AND purpose='developer_reveal' AND created>? LIMIT 1")
                .bind(uid).bind(now()-60000).fetch_optional(&mut *t).await?.is_some() {
                return Err(fail(429,"RATE","请在 60 秒后重新获取验证码"));
            }
            retire(&mut t,uid).await?;
            let rid=id("P");
            let code=format!("{:06}",rand::rngs::OsRng.gen_range(0..1_000_000u32));
            let at=now();
            // Reserve the cooldown without keeping locks during SMTP. An empty proof
            // can never verify. A concurrent revocation also prevents activation.
            q("INSERT INTO password_resets(id,uid,email,purpose,code_hash,expires_at,created)
               VALUES(?,?,?,'developer_reveal','',?,?)")
                .bind(&rid).bind(uid).bind(address).bind(at+300000).bind(at).execute(&mut *t).await?;
            t.commit().await?;
            mailer::developer_code(s,&email,&code).await?;
            let result=q("UPDATE password_resets SET code_hash=? WHERE id=? AND used_at IS NULL AND expires_at>?")
                .bind(proof(&key,&rid,uid,&email,&digest,&code)).bind(&rid).bind(now()).execute(&s.db).await?;
            if result.rows_affected()!=1 {return Err(conflict());}
            return Ok(json!({"retryAfter":60}));
        }
        let code=auth::six_digits(v)?;
        let row=q("SELECT id,code_hash,attempts FROM password_resets WHERE uid=? AND email=?
            AND purpose='developer_reveal' AND used_at IS NULL AND expires_at>? AND code_hash<>''
            ORDER BY created DESC LIMIT 1 FOR UPDATE")
            .bind(uid).bind(address).bind(now()).fetch_optional(&mut *t).await?.ok_or_else(auth::invalid_code)?;
        let rid:&str=row.try_get(0)?;
        let attempts:i32=row.try_get(2)?;
        if attempts>=5 {return Err(auth::invalid_code());}
        if !auth::code_matches(row.try_get(1)?,&proof(&key,rid,uid,&email,&digest,code)) {
            q("UPDATE password_resets SET attempts=?,used_at=? WHERE id=?")
                .bind(attempts+1).bind((attempts>=4).then(now)).bind(rid).execute(&mut *t).await?;
            t.commit().await?;
            return Err(auth::invalid_code());
        }
        retire(&mut t,uid).await?;
        let token=unseal(&key,uid,&digest,sealed);
        if token.is_ok() {audit(&mut t,uid,"查看 API 密钥",uid,"").await?;}
        t.commit().await?;
        return Ok(json!({"token":token?}));
    }
    retire(&mut t,uid).await?;
    let out=match action {
        "issue"=>{
            let token=format!("by_{}{}",id(""),id(""));
            let digest=hash(&token);
            let sealed=seal(&master()?,uid,&digest,&token)?;
            let power=v["power"]==true;
            let spend=v["spend"]==true;
            q("INSERT INTO developer_keys VALUES(?,?,?,?,?,?,NULL) ON DUPLICATE KEY UPDATE digest=VALUES(digest),suffix=VALUES(suffix),power=VALUES(power),spend=VALUES(spend),created=VALUES(created),last_used=NULL")
                .bind(uid).bind(&digest).bind(&token[token.len()-6..]).bind(power).bind(spend).bind(now()).execute(&mut *t).await?;
            q("INSERT INTO developer_vault(uid,digest,sealed) VALUES(?,?,?) ON DUPLICATE KEY UPDATE digest=VALUES(digest),sealed=VALUES(sealed)")
                .bind(uid).bind(digest).bind(sealed).execute(&mut *t).await?;
            audit(&mut t,uid,"签发 API 密钥",uid,&format!("power={power} spend={spend}")).await?;
            json!({"token":token})
        }
        "revoke"=>{
            q("UPDATE developer_keys SET digest=NULL,suffix='',power=0,spend=0 WHERE uid=?").bind(uid).execute(&mut *t).await?;
            q("DELETE FROM developer_vault WHERE uid=?").bind(uid).execute(&mut *t).await?;
            audit(&mut t,uid,"撤销 API 密钥",uid,"").await?;
            json!({"revoked":true})
        }
        _=>unreachable!()
    };
    t.commit().await?;
    Ok(out)
}

// An API token never becomes a browser session, including for an administrator.
pub async fn open(s:&App,h:&HeaderMap,method:&str,path:&str,key:&str,v:&V)->Result<Response>{
    let denied=||fail(401,"TOKEN","密钥无效或已撤销");
    let token=header_value(h,"authorization").strip_prefix("Bearer by_").filter(|x|x.len()==64&&x.bytes().all(|b|b.is_ascii_hexdigit())).ok_or_else(denied)?;
    let digest=hash(format!("by_{token}"));
    let r=q("SELECT k.uid,k.power,k.spend FROM developer_keys k JOIN users u ON u.id=k.uid LEFT JOIN customer_profiles p ON p.uid=k.uid WHERE k.digest=? AND COALESCE(p.disabled,0)=0")
        .bind(&digest).fetch_optional(&s.db).await?.ok_or_else(denied)?;
    let uid:String=r.get(0);
    site_ops::check_restriction(&s.db, &uid, "open-api").await?;
    auth::throttle(format!("open:{uid}"),60)?;
    let power=r.get::<i64,_>(1)==1;
    let spend=r.get::<i64,_>(2)==1;
    q("UPDATE developer_keys SET last_used=? WHERE digest=? AND (last_used IS NULL OR last_used<?)").bind(now()).bind(digest).bind(now()-60000).execute(&s.db).await?;
    let scope=||fail(403,"SCOPE","密钥未授权此操作");
    let parts=path.split('/').collect::<Vec<_>>();
    if method=="POST" && parts.as_slice()==["orders"] {
        site_ops::check_restriction(&s.db,&uid,"order").await?;
    }
    let key=hash(format!("open/{key}"));
    let out=match (method,parts.as_slice()){
        ("GET",["wallet"])=>views::wallet(&s.db,&uid).await?,
        ("GET",["offers"])=>json!(market::offers(s,false).await?),
        ("GET",["orders"])=>json!(views::orders(&s.db,Some(&uid),None).await?),
        ("GET",["instances"])=>json!(views::instances(&s.db,Some(&uid)).await?),
        ("GET",["instances",rid])=>views::public_instance(views::instance(&s.db,&uid,rid).await?),
        ("GET",["exchange"])=>exchange::open_list(&s.db,&uid).await?,
        ("POST",["instances",rid,"actions"])=>{
            if !power{return Err(scope());}
            worker::action(s,&uid,rid,v,&key).await?
        }
        ("POST",["exchange",_,"buy"]|["instances",_,"stock-renew"])=>{
            if !spend{return Err(scope());}
            sales::write(s,&uid,method,&parts,&key,v).await?
        }
        _=>return Err(missing())
    };
    Ok(Json(out).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_rejects_tampering_and_substitution() -> Result<()> {
        assert!(parse_key("").is_err());
        assert!(parse_key(&"z".repeat(64)).is_err());
        let key=parse_key(&"ab".repeat(32))?;
        let token=format!("by_{}{}",id(""),id(""));
        let digest=hash(&token);
        let mut data=seal(&key,"U1",&digest,&token)?;
        assert!(data!=seal(&key,"U1",&digest,&token)?);
        assert!(unseal(&key,"U1",&digest,data.clone())?==token);
        assert!(unseal(&key,"U2",&digest,data.clone()).is_err());
        assert!(unseal(&key,"U1",&hash("other"),data.clone()).is_err());
        assert!(unseal(&[1;32],"U1",&digest,data.clone()).is_err());
        assert!(unseal(&key,"U1",&digest,vec![]).is_err());
        data[15]^=1;
        assert!(unseal(&key,"U1",&digest,data).is_err());
        Ok(())
    }

    #[test]
    fn reveal_proof_is_bound_to_request_owner_address_and_key() {
        let k=[3;32];
        let p=proof(&k,"P","U","abc@example.test","digest","000001");
        for other in [
            proof(&k,"Q","U","abc@example.test","digest","000001"),
            proof(&k,"P","V","abc@example.test","digest","000001"),
            proof(&k,"P","U","xyz@example.test","digest","000001"),
            proof(&k,"P","U","abc@example.test","other","000001"),
            proof(&k,"P","U","abc@example.test","digest","000002"),
        ] {assert!(!auth::code_matches(&p,&other));}
        assert_eq!(hint("abc@example.test"),"a***@example.test");
        assert!(!hint("x@example.test").starts_with('x'));
    }
}
