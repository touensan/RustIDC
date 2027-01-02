use super::*;

// Validate the unified social credit code alphabet and administrative division field.
// Ownership and license authenticity are checked by the reviewer.
fn credit_code(raw: &str) -> Result<String> {
    let code = raw.trim().to_ascii_uppercase();
    let bytes = code.as_bytes();
    if bytes.len() != 18 || !bytes.iter().all(|b| b"0123456789ABCDEFGHJKLMNPQRTUWXY".contains(b))
        || !bytes[2..8].iter().all(u8::is_ascii_digit) || bytes.iter().all(|b| *b==b'0')
    {
        return Err(bad("请核对18位统一社会信用代码"));
    }
    Ok(code)
}

fn details(v: &V) -> Result<(&str, String, &str, &str, &str)> {
    let company = field(v, "companyName", 120)?;
    let code = credit_code(field(v, "creditCode", 18)?)?;
    let person = field(v, "legalPerson", 64)?;
    let phone = field(v, "contactPhone", 32)?;
    let note = st(v, "licenseNote").trim();
    if company.chars().count()<2 || !company.chars().any(char::is_alphabetic)
        || company.chars().any(char::is_control)
    {
        return Err(bad("请填写营业执照上的企业名称"));
    }
    if !person.chars().any(char::is_alphabetic)
        || !person.chars().all(|c| c.is_alphabetic() || " ·•-'".contains(c))
    {
        return Err(bad("请填写法定代表人姓名"));
    }
    let digits = phone.strip_prefix('+').unwrap_or(phone);
    if !digits.bytes().all(|b| b.is_ascii_digit() || matches!(b,b' '|b'-'))
        || !(7..=15).contains(&digits.bytes().filter(u8::is_ascii_digit).count())
        || !digits.starts_with(|c: char| c.is_ascii_digit()) || !digits.ends_with(|c: char| c.is_ascii_digit())
    {
        return Err(bad("请输入有效的联系电话"));
    }
    if v.get("licenseNote").is_some_and(|x| !x.is_string()) || note.chars().count()>300 || note.contains('\0') {
        return Err(bad("营业执照说明格式无效或过长"));
    }
    Ok((company, code, person, phone, note))
}

pub async fn customer_status(db: &Pool, uid: &str) -> Result<V> {
    let r = q("SELECT id,company_name,credit_code,legal_person,contact_phone,license_note,status,
        reject_reason,created,reviewed,updated FROM enterprise_kyc WHERE uid=? ORDER BY created DESC,id DESC LIMIT 1")
        .bind(uid).fetch_optional(db).await?;
    let Some(r) = r else { return Ok(json!({"status":"none"})); };
    Ok(json!({"id":r.get::<String,_>(0),"companyName":r.get::<String,_>(1),
        "creditCode":r.get::<String,_>(2),"legalPerson":r.get::<String,_>(3),
        "contactPhone":r.get::<String,_>(4),"licenseNote":r.get::<String,_>(5),
        "status":r.get::<String,_>(6),"rejectReason":r.get::<String,_>(7),
        "created":r.get::<i64,_>(8),"reviewed":r.get::<Option<i64>,_>(9),"updated":r.get::<i64,_>(10)}))
}

// Keep the same lock order across submission, review and both sides of personal provider I/O.
async fn lock_account(t: &mut Tx<'_>, uid: &str) -> Result<()> {
    q("SELECT id FROM users WHERE id=? FOR UPDATE").bind(uid).fetch_one(&mut **t).await?;
    Ok(())
}

pub(super) async fn lock_available(t: &mut Tx<'_>, uid: &str) -> Result<()> {
    lock_account(t, uid).await?;
    let existing: Option<String> = scalar("SELECT status FROM enterprise_kyc
        WHERE uid=? AND status IN ('pending','approved') LIMIT 1 FOR UPDATE")
        .bind(uid).fetch_optional(&mut **t).await?;
    match existing.as_deref() {
        Some("pending") => return Err(fail(409,"KYC_PENDING","已有待审核的企业认证申请")),
        Some("approved") => return Err(fail(409,"KYC_APPROVED","当前账号已通过企业认证")),
        _ => {}
    }
    Ok(())
}

async fn cancel_personal(t: &mut Tx<'_>, uid: &str) -> Result<()> {
    q("UPDATE identity_attempts SET state='superseded',verify_id=NULL
        WHERE uid=? AND state IN ('starting','pending')")
        .bind(uid).execute(&mut **t).await?;
    Ok(())
}

pub async fn customer_submit(s: &App, uid: &str, v: &V) -> Result<V> {
    let (company, code, person, phone, note) = details(v)?;
    let mut t = s.db.begin().await?;
    lock_available(&mut t, uid).await?;
    cancel_personal(&mut t, uid).await?;
    let kid = id("K");
    let at = now();
    q("INSERT INTO enterprise_kyc(id,uid,company_name,credit_code,legal_person,contact_phone,license_note,created,updated)
       VALUES(?,?,?,?,?,?,?,?,?)").bind(&kid).bind(uid).bind(company).bind(code).bind(person)
        .bind(phone).bind(note).bind(at).bind(at).execute(&mut *t).await?;
    audit(&mut t, uid, "提交企业认证", &kid, "待审核").await?;
    t.commit().await?;
    Ok(json!({"id":kid,"status":"pending","created":at}))
}

pub async fn admin_query(db: &Pool, v: &V) -> Result<V> {
    let page = num(v,"page").clamp(1,1_000_000);
    let size = v["size"].as_i64().unwrap_or(20).clamp(1,100);
    let kind = match st(v,"kind") {
        "" | "all" => "",
        "personal" | "enterprise" => st(v,"kind"),
        _ => return Err(bad("认证类型无效")),
    };
    let status = match st(v,"status") {
        "" | "all" => "",
        "passed" => "approved",
        "approved" | "pending" | "rejected" | "expired" | "failed" | "superseded" | "starting" => st(v,"status"),
        _ => return Err(bad("认证状态无效")),
    };
    let query = st(v,"query").trim();
    if query.chars().count()>190 { return Err(bad("搜索内容过长")); }
    // Normalize Alipay's successful state and apply the same timeouts as identity::status.
    // Keep provider identifiers and all identity evidence out of the result.
    let from = "FROM (
        SELECT id,uid,'enterprise' kind,status,created,reviewed FROM enterprise_kyc
        UNION ALL
        SELECT id,uid,'personal',CASE
          WHEN state='passed' THEN 'approved'
          WHEN state='starting' AND consent_at<=? THEN 'failed'
          WHEN state='pending' AND consent_at<=? THEN 'expired'
          ELSE state END, consent_at,verified_at FROM identity_attempts
        ) k JOIN users u ON u.id=k.uid
        LEFT JOIN enterprise_kyc e ON k.kind='enterprise' AND e.id=k.id
        WHERE (?='' OR k.kind=?) AND (?='' OR k.status=?)
        AND (?='' OR k.uid=? OR k.id=? OR LOCATE(?,u.email)>0 OR LOCATE(?,u.name)>0
             OR LOCATE(?,e.company_name)>0 OR e.credit_code=?)";
    let at = now();
    let count_sql = format!("SELECT COUNT(*) {from}");
    let list_sql = format!("SELECT k.id,k.uid,k.kind,k.status,k.created,k.reviewed,u.email,u.name,
        e.company_name companyName,e.credit_code creditCode,e.legal_person legalPerson,
        e.contact_phone contactPhone,e.license_note licenseNote,e.reject_reason rejectReason,e.reviewer
        {from} ORDER BY k.created DESC,k.id DESC LIMIT ? OFFSET ?");
    let bind = |sql| q(sql).bind(at-45_000).bind(at-30*60_000)
        .bind(kind).bind(kind).bind(status).bind(status)
        .bind(query).bind(query).bind(query).bind(query).bind(query).bind(query).bind(query);
    let mut t = db.begin().await?;
    let total: i64 = bind(&count_sql).fetch_one(&mut *t).await?.get(0);
    let rows = bind(&list_sql).bind(size).bind((page-1)*size).fetch_all(&mut *t).await?;
    t.commit().await?;
    let items = views::many(rows,
        "id uid kind status email name companyName creditCode legalPerson contactPhone licenseNote rejectReason reviewer",
        "created reviewed")?;
    Ok(json!({"items":items,"page":page,"size":size,"total":total}))
}

pub async fn admin_review(s: &App, admin_uid: &str, kid: &str, v: &V) -> Result<V> {
    let (status, reason, body) = match st(v,"action") {
        "approve" => ("approved", "", "您的企业实名认证已通过。".to_owned()),
        "reject" => {
            let reason = field(v,"rejectReason",300)?;
            ("rejected",reason,format!("您的企业实名认证未通过，原因：{reason}"))
        }
        _ => return Err(bad("请选择审核结果")),
    };
    let mut t = s.db.begin().await?;
    let uid: String = scalar("SELECT uid FROM enterprise_kyc WHERE id=?")
        .bind(kid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    lock_account(&mut t, &uid).await?;
    let r = q("SELECT id,uid,status FROM enterprise_kyc WHERE id=? AND uid=? FOR UPDATE")
        .bind(kid).bind(&uid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    if r.get::<String,_>(2)!="pending" { return Err(conflict()); }
    let kid: String = r.get(0);
    // Also cover legacy pending applications created before personal attempts were cancelled.
    cancel_personal(&mut t, &uid).await?;
    let at = now();
    q("UPDATE enterprise_kyc SET status=?,reject_reason=?,reviewer=?,reviewed=?,updated=? WHERE id=? AND status='pending'")
        .bind(status).bind(reason).bind(admin_uid).bind(at).bind(at).bind(&kid).execute(&mut *t).await?;
    messages::push_system_in_tx(&mut t,&uid,"kyc","企业实名认证审核结果",&body,&kid).await?;
    audit(&mut t,admin_uid,"审核企业认证",&kid,&format!("{uid} {status}")).await?;
    t.commit().await?;
    Ok(json!({"id":kid,"status":status,"reviewed":at}))
}

pub(crate) fn identity_required(site:&V, offer_requires_kyc:bool) -> bool {
    offer_requires_kyc || site["requireIdentityBeforeOrder"] == true
}

pub async fn check_order_identity_gate(db: &Pool, uid: &str, offer_requires_kyc: bool) -> Result<()> {
    if !identity_required(&site_ops::admin_get_site(db).await?, offer_requires_kyc) {
        return Ok(());
    }
    let verified = q("SELECT id FROM identity_attempts WHERE uid=? AND state='passed' AND verified_at IS NOT NULL
        UNION ALL SELECT id FROM enterprise_kyc WHERE uid=? AND status='approved' LIMIT 1")
        .bind(uid).bind(uid).fetch_optional(db).await?;
    if verified.is_none() {
        return Err(fail(403,"KYC_REQUIRED","购买此商品前请先完成个人或企业实名认证"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_credit_code_format() {
        assert_eq!(credit_code("91000000m000100y43").unwrap(),"91000000M000100Y43");
        for value in ["","91000000M000100Y4","91000000M000100Y432","91000000I000100Y43",
            "91000000M000100Y4!","91A00000M000100Y43","000000000000000000","91000000M000100中"] {
            assert!(credit_code(value).is_err(),"{value}");
        }
    }

    #[test]
    fn validate_before_submit() {
        let mut v = json!({"companyName":"示例有限公司","creditCode":"91000000M000100Y43",
            "legalPerson":"示例","contactPhone":"+1 202 555 0100"});
        assert!(details(&v).is_ok());
        v["contactPhone"] = json!("1234");
        assert!(details(&v).is_err());
        v["contactPhone"] = json!("202-555-0100");
        v["legalPerson"] = json!("123");
        assert!(details(&v).is_err());
    }
}
