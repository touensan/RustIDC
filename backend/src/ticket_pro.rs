use crate::*;
use base64::{engine::general_purpose::STANDARD, Engine};

const LIMIT: usize = 2 * 1024 * 1024;
const HOUR: i64 = 3_600_000;

fn validate(filename: &str, mime: &str, data: &str) -> Result<usize> {
    if filename.is_empty()
        || filename.chars().count() > 160
        || filename.trim() != filename
        || filename.starts_with('.')
        || filename.ends_with('.')
        || filename.contains("..")
        || filename.contains(['/', '\\', ':', '%', '"'])
        || filename.chars().any(char::is_control)
    {
        return Err(bad("附件名称无效"));
    }
    if data.is_empty() || data.len() > LIMIT.div_ceil(3) * 4 {
        return Err(bad("附件不能为空或超过 2 MiB"));
    }
    let bytes = STANDARD.decode(data).map_err(|_| bad("附件编码无效"))?;
    if bytes.len() > LIMIT {
        return Err(bad("附件超过 2 MiB"));
    }
    let valid = match mime {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(&[255, 216, 255]),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..]),
        "application/pdf" => bytes.starts_with(b"%PDF-"),
        "text/plain" => std::str::from_utf8(&bytes).is_ok() && !bytes.contains(&0),
        _ => false,
    };
    if !valid {
        return Err(bad("附件类型不支持或内容不匹配"));
    }
    Ok(bytes.len())
}

pub async fn upload_attachment(s: &App, uid: &str, is_admin: bool, tid: &str, v: &V) -> Result<V> {
    let internal = v
        .get("internalOnly")
        .map(|x| x.as_bool().ok_or_else(|| bad("附件可见性无效")))
        .transpose()?
        .unwrap_or(false);
    if internal && !is_admin {
        return Err(fail(403, "FORBIDDEN", "无权上传内部附件"));
    }
    let mut t = s.db.begin().await?;
    q("SELECT id FROM service_cases WHERE id=? AND (? OR uid=?) FOR UPDATE")
        .bind(tid)
        .bind(is_admin)
        .bind(uid)
        .fetch_optional(&mut *t)
        .await?
        .ok_or_else(missing)?;
    let mid = st(v, "messageId");
    if !mid.is_empty() {
        let seq = mid.parse::<i64>().map_err(|_| bad("消息编号无效"))?;
        q("SELECT seq FROM case_messages WHERE case_id=? AND seq=? AND (source<>'note' OR ?)")
            .bind(tid)
            .bind(seq)
            .bind(internal)
            .fetch_optional(&mut *t)
            .await?
            .ok_or_else(missing)?;
        if mid.len() > 40 {
            return Err(bad("消息编号无效"));
        }
    }
    let name = st(v, "filename");
    let mime = st(v, "mimeType");
    let data = v["contentBase64"]
        .as_str()
        .unwrap_or_else(|| st(v, "contentB64"));
    let size = validate(name, mime, data)?;
    let aid = id("A");
    let at = now();
    q("INSERT INTO ticket_attachments(id,ticket_id,message_id,uploader_uid,internal_only,filename,mime_type,size_bytes,content_b64,created) VALUES(?,?,?,?,?,?,?,?,?,?)")
        .bind(&aid).bind(tid).bind(mid).bind(uid).bind(internal).bind(name).bind(mime).bind(size as i64).bind(data).bind(at).execute(&mut *t).await?;
    t.commit().await?;
    Ok(
        json!({"id":aid,"ticketId":tid,"messageId":mid,"internalOnly":internal,"filename":name,"mimeType":mime,"sizeBytes":size,"created":at}),
    )
}

pub async fn list_attachments(db: &Pool, uid: &str, is_admin: bool, tid: &str) -> Result<V> {
    q("SELECT id FROM service_cases WHERE id=? AND (? OR uid=?)")
        .bind(tid)
        .bind(is_admin)
        .bind(uid)
        .fetch_optional(db)
        .await?
        .ok_or_else(missing)?;
    let rows=q("SELECT a.id,a.ticket_id AS ticketId,a.message_id AS messageId,a.internal_only AS internalOnly,a.filename,a.mime_type AS mimeType,a.size_bytes AS sizeBytes,a.created
        FROM ticket_attachments a JOIN service_cases c ON c.id=a.ticket_id WHERE c.id=? AND (? OR (c.uid=? AND a.internal_only=0)) ORDER BY a.created,a.id")
        .bind(tid).bind(is_admin).bind(uid).fetch_all(db).await?;
    let mut items = views::many(
        rows,
        "id ticketId messageId filename mimeType",
        "internalOnly sizeBytes created",
    )?;
    for a in &mut items {
        a["internalOnly"] = json!(a["internalOnly"] == 1);
    }
    Ok(json!({"attachments":items}))
}

pub async fn admin_assignees(db: &Pool) -> Result<V> {
    let rows = q("SELECT u.id,u.name,IF(m.uid IS NULL,'super_admin',r.code),
        IF(m.uid IS NULL,'超级管理员',r.name),IF(m.uid IS NULL,'[\"*\"]',r.permissions_json)
        FROM users u LEFT JOIN customer_profiles p ON p.uid=u.id
        LEFT JOIN admin_role_members m ON m.uid=u.id LEFT JOIN admin_roles r ON r.id=m.role_id
        WHERE u.role_code='admin' AND COALESCE(p.disabled,0)=0 AND (m.uid IS NULL OR r.id IS NOT NULL)
        ORDER BY u.name,u.id").fetch_all(db).await?;
    let mut staff = Vec::new();
    for row in rows {
        let permissions: Vec<String> = serde_json::from_str(&row.try_get::<String,_>(4)?)?;
        if rbac::allows(&permissions,"ticket.manage") {
            staff.push(json!({"id":row.try_get::<String,_>(0)?,"name":row.try_get::<String,_>(1)?,
                "roleCode":row.try_get::<String,_>(2)?,"roleName":row.try_get::<String,_>(3)?}));
        }
    }
    Ok(json!({"assignees":staff}))
}

pub fn binary_attachment(item: &V) -> Result<Response> {
    let (name,mime,data) = (st(item,"filename"),st(item,"mimeType"),st(item,"contentBase64"));
    let size = validate(name,mime,data)?;
    if size as i64 != num(item,"sizeBytes") { return Err(conflict()); }
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c,'.'|'-'|'_') { c } else { '_' }).collect();
    let disposition = format!(r#"attachment; filename="{safe}""#);
    Ok(([(header::CONTENT_TYPE,mime),(header::CONTENT_DISPOSITION,disposition.as_str()),
        (header::X_CONTENT_TYPE_OPTIONS,"nosniff"),(header::CACHE_CONTROL,"private, no-store")],
        STANDARD.decode(data)?).into_response())
}

pub async fn download_attachment(db: &Pool, uid: &str, is_admin: bool, aid: &str) -> Result<V> {
    let r=q("SELECT a.id,a.ticket_id,a.filename,a.mime_type,a.size_bytes,a.content_b64 FROM ticket_attachments a
        JOIN service_cases c ON c.id=a.ticket_id WHERE a.id=? AND (? OR (c.uid=? AND a.internal_only=0))")
        .bind(aid).bind(is_admin).bind(uid).fetch_optional(db).await?.ok_or_else(missing)?;
    Ok(
        json!({"id":r.try_get::<String,_>(0)?,"ticketId":r.try_get::<String,_>(1)?,"filename":r.try_get::<String,_>(2)?,
        "mimeType":r.try_get::<String,_>(3)?,"sizeBytes":r.try_get::<i64,_>(4)?,"contentBase64":r.try_get::<String,_>(5)?}),
    )
}

fn deadlines(priority: &str, created: i64) -> Result<(&'static str, &'static str, i64, i64)> {
    let (code, label, first, resolve) = match priority {
        "urgent" | "紧急" => ("urgent", "紧急", 1, 8),
        "high" | "高" => ("high", "高", 4, 24),
        "normal" | "普通" => ("normal", "普通", 12, 72),
        "low" | "低" => ("low", "低", 24, 120),
        _ => return Err(bad("优先级无效")),
    };
    Ok((
        code,
        label,
        created + first * HOUR,
        created + resolve * HOUR,
    ))
}

pub async fn ensure_sla_in_tx(t: &mut Tx<'_>, tid: &str, priority: &str) -> Result<()> {
    let r = q("SELECT created,answered,assignee FROM service_cases WHERE id=? FOR UPDATE")
        .bind(tid)
        .fetch_optional(&mut **t)
        .await?
        .ok_or_else(missing)?;
    let (code, _, first, resolve) = deadlines(priority, r.try_get(0)?)?;
    q("INSERT INTO ticket_sla_meta(ticket_id,assigned_uid,priority,first_response_due,resolution_due,first_responded_at,updated)
        VALUES(?,?,?,?,?,NULLIF(?,0),?) ON DUPLICATE KEY UPDATE ticket_id=ticket_id")
        .bind(tid).bind(r.try_get::<String,_>(2)?).bind(code).bind(first).bind(resolve).bind(r.try_get::<i64,_>(1)?).bind(now()).execute(&mut **t).await?;
    Ok(())
}

pub async fn mark_first_response_in_tx(t: &mut Tx<'_>, tid: &str) -> Result<()> {
    let priority: String = scalar("SELECT urgency FROM service_cases WHERE id=? FOR UPDATE")
        .bind(tid)
        .fetch_one(&mut **t)
        .await?;
    ensure_sla_in_tx(t, tid, &priority).await?;
    let at = now();
    q("UPDATE ticket_sla_meta SET breached=IF(COALESCE(first_responded_at,?)>first_response_due,1,breached),
        first_responded_at=COALESCE(first_responded_at,?),updated=? WHERE ticket_id=?")
        .bind(at).bind(at).bind(at).bind(tid).execute(&mut **t).await?;
    Ok(())
}

pub async fn admin_assign_ticket(s: &App, actor_uid: &str, tid: &str, v: &V) -> Result<V> {
    let to = field(v, "assignedUid", 40)?;
    let mut t = s.db.begin().await?;
    let r=q("SELECT state,urgency,department,created,subject,revision FROM service_cases WHERE id=? FOR UPDATE")
        .bind(tid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    if r.try_get::<&str, _>(0)? == "已关闭"
        || v.get("version").is_some() && num(v, "version") != r.try_get::<i64, _>(5)?
    {
        return Err(conflict());
    }
    let name:String=scalar("SELECT u.name FROM users u LEFT JOIN customer_profiles p ON p.uid=u.id WHERE u.id=? AND u.role_code='admin' AND COALESCE(p.disabled,0)=0 FOR UPDATE")
        .bind(to).fetch_optional(&mut *t).await?.ok_or_else(||bad("请选择在职员工"))?;
    let (_,_,perms) = rbac::user_permissions(&s.db,to,true).await?;
    if !rbac::allows(&perms,"ticket.manage") { return Err(bad("员工无工单处理权限")); }
    let priority = if v.get("priority").is_some() {
        field(v, "priority", 16)?
    } else {
        r.try_get(1)?
    };
    let dep = if v.get("department").is_some() {
        field(v, "department", 24)?
    } else {
        r.try_get(2)?
    };
    let (code, label, first, resolve) = deadlines(priority, r.try_get(3)?)?;
    ensure_sla_in_tx(&mut t, tid, code).await?;
    let at = now();
    q("UPDATE service_cases SET assignee=?,urgency=?,department=?,state='处理中',revision=revision+1,updated=? WHERE id=?")
        .bind(to).bind(label).bind(dep).bind(at).bind(tid).execute(&mut *t).await?;
    q("UPDATE ticket_sla_meta SET assigned_uid=?,assigned_name=?,priority=?,first_response_due=?,resolution_due=?,
        breached=IF(COALESCE(first_responded_at,?)>? OR ?>?,1,0),updated=? WHERE ticket_id=?")
        .bind(to).bind(name).bind(code).bind(first).bind(resolve).bind(at).bind(first).bind(at).bind(resolve).bind(at).bind(tid).execute(&mut *t).await?;
    messages::push_system_in_tx(&mut t, to, "ticket", "有工单转交给您", r.try_get(4)?, tid).await?;
    audit(
        &mut t,
        actor_uid,
        "转交工单",
        tid,
        &format!("{to} / {dep} / {code}"),
    )
    .await?;
    t.commit().await?;
    Ok(
        json!({"id":tid,"assignedUid":to,"priority":code,"department":dep,"version":r.try_get::<i64,_>(5)?+1}),
    )
}

pub async fn admin_sla_overview(db: &Pool) -> Result<V> {
    let rows=q("SELECT c.id,c.assignee,COALESCE(u.name,''),c.urgency,c.created,c.answered,m.first_responded_at,m.first_response_due,m.resolution_due,m.priority
        FROM service_cases c LEFT JOIN ticket_sla_meta m ON m.ticket_id=c.id LEFT JOIN users u ON u.id=c.assignee WHERE c.state<>'已关闭'").fetch_all(db).await?;
    let at = now();
    let mut meta = json!({});
    let (mut breached, mut soon, mut unassigned) = (0, 0, 0);
    for r in rows {
        let (code, _, a, b) = deadlines(
            r.try_get::<Option<&str>, _>(9)?.unwrap_or(r.try_get(3)?),
            r.try_get(4)?,
        )?;
        let first = r.try_get::<Option<i64>, _>(7)?.unwrap_or(a);
        let resolve = r.try_get::<Option<i64>, _>(8)?.unwrap_or(b);
        let answered = r.try_get::<Option<i64>, _>(6)?.unwrap_or(r.try_get(5)?);
        let late = (if answered > 0 { answered } else { at }) > first || at > resolve;
        let due = !late && (if answered > 0 { resolve } else { first }) <= at + HOUR;
        let uid: &str = r.try_get(1)?;
        if late {
            breached += 1;
        }
        if due {
            soon += 1;
        }
        if uid.is_empty() {
            unassigned += 1;
        }
        meta[r.try_get::<&str, _>(0)?] = json!({"assignedUid":uid,"assignedName":r.try_get::<&str,_>(2)?,"priority":code,
            "firstResponseDue":first,"resolutionDue":resolve,"firstRespondedAt":(answered>0).then_some(answered),"breached":late,"dueSoon":due});
    }
    Ok(
        json!({"meta":meta,"breachedCount":breached,"dueSoonCount":soon,"unassignedCount":unassigned}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attachment_boundary() {
        let data = STANDARD.encode(vec![b'x'; LIMIT]);
        assert_eq!(validate("说明.txt", "text/plain", &data).unwrap(), LIMIT);
        assert!(validate("x", "text/plain", &STANDARD.encode(vec![b'x'; LIMIT + 1])).is_err());
        for path in ["../x", "..\\x", "/x", "C:x", "a/b", "a%2fb", ".", "x\r\n"] {
            assert!(validate(path, "text/plain", "eA==").is_err());
        }
    }
    #[test]
    fn mime_and_encoding() {
        for mime in [
            "text/html",
            "image/svg+xml",
            "image/png",
            "image/jpeg",
            "application/pdf",
            "image/webp",
        ] {
            assert!(validate("x", mime, "eA==").is_err());
        }
        assert!(validate("x", "image/png", &STANDARD.encode(b"\x89PNG\r\n\x1a\n")).is_ok());
        assert!(validate("x", "text/plain", "%%%").is_err());
        assert!(validate("x", "text/plain", "").is_err());
    }
    #[test]
    fn sla_targets() {
        for (p, a, b) in [
            ("urgent", 1, 8),
            ("high", 4, 24),
            ("normal", 12, 72),
            ("low", 24, 120),
            ("紧急", 1, 8),
        ] {
            let (_, _, first, end) = deadlines(p, 123).unwrap();
            assert_eq!((first, end), (123 + a * HOUR, 123 + b * HOUR));
        }
        assert!(deadlines("unknown", 0).is_err());
    }
}
