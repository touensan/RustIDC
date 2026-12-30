use super::*;
use rand::Rng;
use base64::{engine::general_purpose::STANDARD, Engine};

fn valid_number(s: &str) -> bool {
    (5..=12).contains(&s.len()) && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit())
}

fn qq_from_email(email: &str) -> Option<String> {
    let (number, domain) = email.trim().split_once('@')?;
    (domain.eq_ignore_ascii_case("qq.com") && valid_number(number)).then(|| number.to_owned())
}

pub fn preset_only(preset_id: u8) -> u8 {
    preset_id.clamp(1, 10)
}

pub fn legacy_preset(uid: &str) -> u8 {
    let digest = Sha256::digest(uid.as_bytes());
    (u16::from_be_bytes([digest[0], digest[1]]) % 10) as u8 + 1
}

fn avatar_json(kind: &str, preset_id: u8, qq_number: &str) -> V {
    let qq = kind == "qq" && valid_number(qq_number);
    let url = if qq {
        format!("https://q1.qlogo.cn/g?b=qq&nk={qq_number}&s=100")
    } else {
        String::new()
    };
    json!({"kind":if qq {"qq"} else {"svg"}, "presetId":preset_only(preset_id), "url":url,"hasCustom":false})
}

pub fn fallback(uid: &str, email: &str) -> V {
    let number = qq_from_email(email).unwrap_or_default();
    avatar_json("qq", legacy_preset(uid), &number)
}

async fn store(t: &mut Tx<'_>, uid: &str, email: &str, preset: u8, sync: bool) -> Result<()> {
    let number = qq_from_email(email).unwrap_or_default();
    let kind = if number.is_empty() { "svg" } else { "qq" };
    let at = now();
    let update = if sync {
        "kind=IF(kind='custom','custom',VALUES(kind)),qq_number=VALUES(qq_number),updated=VALUES(updated)"
    } else {
        "uid=uid"
    };
    q(&format!(
        "INSERT INTO user_avatars(uid,kind,preset_id,qq_number,created,updated)
        VALUES(?,?,?,?,?,?) ON DUPLICATE KEY UPDATE {update}"
    ))
    .bind(uid)
    .bind(kind)
    .bind(preset)
    .bind(number)
    .bind(at)
    .bind(at)
    .execute(&mut **t)
    .await?;
    Ok(())
}

pub async fn assign_in_tx(t: &mut Tx<'_>, uid: &str, email: &str) -> Result<()> {
    let preset = rand::rngs::OsRng.gen_range(1..=10);
    store(t, uid, email, preset, false).await
}

pub async fn sync_email_in_tx(t: &mut Tx<'_>, uid: &str, email: &str) -> Result<()> {
    store(t, uid, email, legacy_preset(uid), true).await
}

fn from_row(row: &MySqlRow) -> V {
    if let Some(url) = custom_url(row.get("uid"),row.get("kind"),row.get("custom_hash")) {
        return json!({"kind":"custom","presetId":preset_only(row.get("preset_id")),"url":url,"hasCustom":true});
    }
    avatar_json(row.get("kind"), row.get("preset_id"), row.get("qq_number"))
}

// All reads, including ordinary sessions, leave historical accounts untouched.
pub async fn for_user<'e>(
    db: impl sqlx::Executor<'e, Database = sqlx::MySql>,
    uid: &str,
    email: &str,
    _read_only: bool,
) -> Result<V> {
    let row = q("SELECT uid,kind,preset_id,qq_number,custom_hash FROM user_avatars WHERE uid=?")
        .bind(uid)
        .fetch_optional(db)
        .await?;
    Ok(row
        .as_ref()
        .map(from_row)
        .unwrap_or_else(|| fallback(uid, email)))
}

pub async fn for_users(
    db: &mut sqlx::MySqlConnection,
    users: &[(String, String)],
) -> Result<Vec<V>> {
    if users.is_empty() {
        return Ok(vec![]);
    }
    let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new(
        "SELECT uid,kind,preset_id,qq_number,custom_hash FROM user_avatars WHERE uid IN (",
    );
    let mut ids = query.separated(",");
    for (uid, _) in users {
        ids.push_bind(uid);
    }
    query.push(")");
    let mut found = std::collections::HashMap::new();
    for row in query.build().fetch_all(db).await? {
        found.insert(row.get::<String, _>("uid"), from_row(&row));
    }
    Ok(users
        .iter()
        .map(|(uid, email)| found.remove(uid).unwrap_or_else(|| fallback(uid, email)))
        .collect())
}

#[test]
fn qq_email_boundaries() {
    for number in ["12345", "123456789012"] {
        for domain in ["qq.com", "QQ.COM", "Qq.Com"] {
            assert_eq!(
                qq_from_email(&format!(" {number}@{domain}\t")).as_deref(),
                Some(number)
            );
        }
    }
    for email in [
        "1234@qq.com",
        "1234567890123@qq.com",
        "012345@qq.com",
        "abc@qq.com",
        "12345@qq.cn",
        "12345@qq.com.cn",
        "12345@@qq.com",
        "12345 @qq.com",
        "１２３４５@qq.com",
        "12٣45@qq.com",
        "12345",
        "@qq.com",
    ] {
        assert_eq!(qq_from_email(email), None);
        assert_eq!(fallback("old", email)["kind"], "svg");
    }
}

pub fn custom_url(uid: &str, kind: &str, digest: &str) -> Option<String> {
    (kind == "custom" && digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("/api/v1/avatars/{uid}?v={digest}"))
}

const MAX_BYTES: usize = 524_288;

fn detect(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() > MAX_BYTES {
        None
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

fn decode(data: &str) -> Option<(&'static str, Vec<u8>)> {
    let encoded = if let Some(rest) = data.strip_prefix("data:image/") {
        let (subtype, payload) = rest.split_once(";base64,")?;
        if subtype.is_empty() || !subtype.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        payload
    } else { data };
    if encoded.len() > MAX_BYTES.div_ceil(3) * 4 {
        return None;
    }
    let bytes = STANDARD.decode(encoded).ok()?;
    Some((detect(&bytes)?, bytes))
}

pub async fn change(db: &Pool, uid: &str, upload: Option<&V>) -> Result<V> {
    let image = upload.map(|v| decode(st(v,"dataBase64")).ok_or_else(||
        fail(400,"AVATAR_INVALID_FORMAT","头像仅支持不超过 512 KiB 的 PNG、JPEG 或 WebP 图片"))).transpose()?;
    let mut t = db.begin().await?;
    let email: String = scalar("SELECT email FROM users WHERE id=? FOR UPDATE")
        .bind(uid).fetch_one(&mut *t).await?;
    sync_email_in_tx(&mut t, uid, &email).await?;
    let action = if let Some((mime,bytes)) = image {
        q("UPDATE user_avatars SET kind='custom',custom_mime=?,custom_data=?,custom_hash=? WHERE uid=?")
            .bind(mime).bind(STANDARD.encode(&bytes)).bind(hash(&bytes)).bind(uid)
            .execute(&mut *t).await?;
        "上传自定义头像"
    } else {
        q("UPDATE user_avatars SET kind=IF(qq_number='','svg','qq'),custom_mime='',custom_data=NULL,custom_hash='' WHERE uid=?")
            .bind(uid).execute(&mut *t).await?;
        "恢复默认头像"
    };
    audit(&mut t,uid,action,uid,"").await?;
    let avatar = for_user(&mut *t, uid, &email, false).await?;
    t.commit().await?;
    Ok(json!({"avatar":avatar}))
}

pub async fn image(db: &Pool, uid: &str, query: &str) -> Result<Response> {
    let row = q("SELECT custom_data,custom_hash FROM user_avatars WHERE uid=? AND kind='custom' AND custom_data IS NOT NULL")
        .bind(uid).fetch_optional(db).await?.ok_or_else(missing)?;
    let (mime,bytes) = decode(row.try_get("custom_data")?).ok_or_else(missing)?;
    let digest: &str = row.try_get("custom_hash")?;
    if hash(&bytes) != digest { return Err(missing()); }
    let cache = if query.split('&').any(|kv| kv.strip_prefix("v=") == Some(digest)) {
        "public, max-age=31536000, immutable"
    } else { "private, max-age=300" };
    Ok(([(header::CONTENT_TYPE,mime),(header::X_CONTENT_TYPE_OPTIONS,"nosniff"),
        (header::CONTENT_SECURITY_POLICY,"default-src 'none'; sandbox"),(header::CACHE_CONTROL,cache)],bytes).into_response())
}

#[test]
fn magic_and_size() {
    for invalid in ["","%%%","R0lGODlh","PHN2Zy8+","data:text/html;base64,PGh0bWw+","/9j/!"] {
        assert!(decode(invalid).is_none());
    }
    let mut bytes = vec![0; MAX_BYTES];
    bytes[..3].copy_from_slice(b"\xff\xd8\xff");
    assert_eq!(decode(&STANDARD.encode(&bytes)).unwrap().0,"image/jpeg");
    bytes.push(0);
    assert!(decode(&STANDARD.encode(&bytes)).is_none());
}
