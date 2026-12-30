use crate::*;

pub async fn push_system_in_tx(
    t: &mut Tx<'_>,
    recipient_uid: &str,
    kind: &str,
    title: &str,
    body: &str,
    ref_id: &str,
) -> Result<()> {
    q("INSERT INTO site_messages(id,recipient_uid,sender_name,kind,title,body,ref_id,created) VALUES(?,?,'系统通知',?,?,?,?,?)")
        .bind(id("M")).bind(recipient_uid).bind(kind).bind(title).bind(body).bind(ref_id).bind(now()).execute(&mut **t).await?;
    Ok(())
}

pub async fn unread_count(db: &Pool, uid: &str) -> Result<i64> {
    Ok(
        scalar("SELECT COUNT(*) FROM site_messages WHERE recipient_uid=? AND read_at IS NULL")
            .bind(uid)
            .fetch_one(db)
            .await?,
    )
}

async fn history(db: &Pool, uid: &str, sent: bool) -> Result<Vec<V>> {
    let owner = if sent { "sender_uid" } else { "recipient_uid" };
    views::many(q(&format!("SELECT id,recipient_uid recipientUid,sender_uid senderUid,sender_name senderName,kind,title,body,ref_id refId,read_at readAt,created FROM site_messages WHERE {owner}=? ORDER BY created DESC,id LIMIT 200"))
        .bind(uid).fetch_all(db).await?,"id recipientUid senderUid senderName kind title body refId","readAt created")
}

pub async fn inbox(db: &Pool, uid: &str) -> Result<V> {
    Ok(json!({"items":history(db,uid,false).await?,"unread":unread_count(db,uid).await?}))
}

pub async fn agent_sent(db: &Pool, uid: &str) -> Result<V> {
    Ok(json!({"items":history(db,uid,true).await?}))
}

pub async fn mark_read(db: &Pool, uid: &str, v: &V) -> Result<V> {
    if v.get("ids").is_some() {
        let mut t = db.begin().await?;
        desk::mark(&mut t, uid, v).await?;
        let ids = vals(&v["ids"])?;
        let placeholders = vec!["?"; ids.len()].join(",");
        let sql = format!("UPDATE site_messages SET read_at=? WHERE recipient_uid=? AND read_at IS NULL AND id IN ({placeholders})");
        let mut update = q(&sql).bind(now()).bind(uid);
        for mid in ids {
            update = update.bind(mid.as_str().ok_or_else(conflict)?);
        }
        update.execute(&mut *t).await?;
        t.commit().await?;
    } else {
        let all = v["all"] == true;
        let mid = if all { "" } else { field(v, "id", 40)? };
        q("UPDATE site_messages SET read_at=? WHERE recipient_uid=? AND read_at IS NULL AND (? OR id=?)")
            .bind(now()).bind(uid).bind(all).bind(mid).execute(db).await?;
    }
    Ok(json!({"ok":true,"unread":unread_count(db,uid).await?}))
}

pub async fn agent_send(s: &App, uid: &str, v: &V) -> Result<V> {
    let all = v["allClients"] == true;
    if all && !st(v, "recipientUid").is_empty() {
        return Err(bad("请选择一种收件方式"));
    }
    let to = if all {
        ""
    } else {
        field(v, "recipientUid", 40)?
    };
    let title = field(v, "title", 120)?;
    let body = field(v, "body", 2000)?;
    auth::throttle(format!("message:{uid}"), 5)?;
    if all {
        auth::throttle(format!("broadcast:{uid}"), 1)?;
    }
    let mut t = s.db.begin().await?;
    promotion::ensure_profile_in_tx(&mut t, uid).await?;
    let name:String=scalar("SELECT u.name FROM users u JOIN agency_profiles p ON p.uid=u.id WHERE p.uid=? AND p.status='active' FOR UPDATE")
        .bind(uid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    let clients:Vec<String>=scalar("SELECT invitee_uid FROM referrals WHERE inviter_uid=? AND valid_flag=1 AND (? OR invitee_uid=?) LOCK IN SHARE MODE")
        .bind(uid).bind(all).bind(to).fetch_all(&mut *t).await?;
    if clients.is_empty() {
        return Err(missing());
    }
    let batch = id("S");
    for client in &clients {
        q("INSERT INTO site_messages(id,recipient_uid,sender_uid,sender_name,kind,title,body,ref_id,created) VALUES(?,?,?,?,'agent',?,?,?,?)")
            .bind(id("M")).bind(client).bind(uid).bind(&name).bind(title).bind(body).bind(&batch).bind(now()).execute(&mut *t).await?;
    }
    t.commit().await?;
    Ok(json!({"sent":clients.len(),"id":batch}))
}
