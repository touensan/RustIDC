use crate::*;

const RECIPIENT_LIMIT: usize = 190;

// Plain text only. The mailer escapes HTML at the output boundary.
// Never scan a substituted value again or expand beyond MySQL TEXT capacity.
pub fn render_template(tpl: &str, vars: &V) -> String {
    fn append(out: &mut String, text: &str) {
        let mut n = text.len().min(65535 - out.len());
        while !text.is_char_boundary(n) {
            n -= 1;
        }
        out.push_str(&text[..n]);
    }
    let mut out = String::new();
    let mut rest = tpl;
    while let Some((before, tail)) = rest.split_once("{{") {
        let Some((key, after)) = tail.split_once("}}") else {
            break;
        };
        append(&mut out, before);
        if !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            match vars.get(key) {
                Some(V::String(value)) => append(&mut out, value),
                Some(value @ (V::Number(_) | V::Bool(_))) => append(&mut out, &value.to_string()),
                _ => {}
            }
        }
        rest = after;
    }
    append(&mut out, rest);
    out
}

fn render(subject: &str, body: &str, vars: &V) -> (String, String) {
    let mut normalized;
    let vars = if let Some(at) = vars.get("expiresAt").or_else(|| vars.get("expires"))
        .and_then(V::as_i64).and_then(chrono::DateTime::from_timestamp_millis)
        .and_then(|at| at.checked_add_signed(chrono::Duration::hours(8)))
    {
        normalized = vars.clone();
        normalized["expiresAt"] = json!(at.format("%Y-%m-%d %H:%M (北京时间)").to_string());
        &normalized
    } else {
        vars
    };
    let title = render_template(subject, vars)
        .chars().filter(|c| !c.is_control()).take(160).collect();
    (title, render_template(body, vars))
}

pub async fn enqueue_event_in_tx(
    t: &mut Tx<'_>,
    event_key: &str,
    event_code: &str,
    recipient_uid: &str,
    recipient_email: &str,
    vars: &V,
) -> Result<()> {
    let Some(row) = q("SELECT subject,body,channel_site,channel_email FROM notification_templates WHERE event_code=? AND enabled=1")
        .bind(event_code).fetch_optional(&mut **t).await? else {
        return Ok(());
    };
    event_key.into_checked(96)?;
    let (subject, mut body) = render(row.try_get("subject")?, row.try_get("body")?, vars);
    if event_code=="order_delivered"&&!st(vars,"instructions").is_empty(){
        let note=st(vars,"instructions");
        if !body.contains(note){
            let mut end=body.len().min(65534usize.saturating_sub(note.len()));
            while !body.is_char_boundary(end){end-=1}
            body.truncate(end);body.push('\n');body.push_str(note);
        }
    }
    let ts = now();
    if row.try_get::<i8,_>("channel_site")? == 1 {
        // The sent record and the message commit together. Separate keys allow both channels.
        let digest = hash(event_key);
        let inserted = q("INSERT IGNORE INTO notification_deliveries(id,event_key,event_code,recipient_uid,channel,subject,body,status,attempts,created,sent_at,updated) VALUES(?,?,?,?,'site',?,?,'sent',1,?,?,?)")
            .bind(id("N")).bind(format!("site:{digest}")).bind(event_code).bind(recipient_uid)
            .bind(&subject).bind(&body).bind(ts).bind(ts).bind(ts).execute(&mut **t).await?;
        if inserted.rows_affected() == 1 {
            let title: String = subject.chars().take(120).collect();
            let reference = if event_key.chars().count() > 64 { &digest } else { event_key };
            messages::push_system_in_tx(t, recipient_uid, event_code, &title, &body, reference).await?;
        }
    }
    if row.try_get::<i8,_>("channel_email")? == 1 && !recipient_email.is_empty() {
        // INSERT IGNORE must never silently truncate a destination into another address.
        // Older accounts may exceed the new column width. Preserve the business
        // transaction and record the failure without storing a partial address.
        if recipient_email.chars().count() > RECIPIENT_LIMIT {
            q("INSERT IGNORE INTO notification_deliveries(id,event_key,event_code,recipient_uid,channel,subject,body,status,last_error,created,updated) VALUES(?,?,?,?,'email',?,?,'failed','邮箱地址超过长度限制',?,?)")
                .bind(id("N")).bind(event_key).bind(event_code).bind(recipient_uid)
                .bind(subject).bind(body).bind(ts).bind(ts).execute(&mut **t).await?;
            return Ok(());
        }
        q("INSERT IGNORE INTO notification_deliveries(id,event_key,event_code,recipient_uid,recipient_email,channel,subject,body,status,attempts,max_attempts,next_retry_at,created,updated) VALUES(?,?,?,?,?,'email',?,?,'pending',0,5,?,?,?)")
            .bind(id("N")).bind(event_key).bind(event_code).bind(recipient_uid).bind(recipient_email)
            .bind(subject).bind(body).bind(ts).bind(ts).bind(ts).execute(&mut **t).await?;
    }
    Ok(())
}

fn backoff_ms(attempts: i32) -> i64 {
    (60_000 * 3_i64.pow((attempts.clamp(1, 5) - 1) as u32)).min(3_600_000)
}

async fn send_notice(s: &App, email: &str, subject: &str, body: &str) -> Option<&'static str> {
    let lines: Vec<String> = body.lines().map(String::from).collect();
    match mailer::send_notice_email(s, email, subject, subject, &lines).await {
        Ok(true) => None,
        Ok(false) => Some("SMTP 未配置或未启用"),
        Err(_) => Some("邮件投递失败，未确认服务器接收"),
    }
}

pub async fn flush_outbox(s: &App, limit: i64) -> Result<(i64, i64)> {
    let cutoff = now();
    // A crash during the final send must not create an unbounded retry loop.
    q("UPDATE notification_deliveries SET status='failed',next_retry_at=NULL,
        last_error='投递租约过期，未确认服务器接收',updated=? WHERE channel='email'
        AND status='sending' AND next_retry_at<=? AND attempts>=max_attempts")
        .bind(cutoff).bind(cutoff).execute(&s.db).await?;
    let rows = q("SELECT id,recipient_email,subject,body,attempts,max_attempts FROM notification_deliveries WHERE channel='email' AND status IN ('pending','retrying','sending') AND attempts<max_attempts AND (next_retry_at IS NULL OR next_retry_at<=?) ORDER BY created ASC,id LIMIT ?")
        .bind(cutoff).bind(limit.max(0)).fetch_all(&s.db).await?;
    let (mut processed, mut failed) = (0, 0);
    for row in rows {
        if crate::draining() { break; }
        let did: &str = row.try_get("id")?;
        let attempts: i32 = row.try_get("attempts")?;
        let max_attempts: i32 = row.try_get("max_attempts")?;
        // Lease beyond the mailer's timeout, without holding a DB lock during SMTP.
        // A crashed sender becomes eligible again when the lease expires.
        let lease = now() + 300_000;
        // Pool execution autocommits the attempt before SMTP starts.
        let claim = q("UPDATE notification_deliveries SET attempts=attempts+1,status='sending',next_retry_at=?,updated=? WHERE id=? AND attempts=? AND attempts<max_attempts AND status IN ('pending','retrying','sending') AND (next_retry_at IS NULL OR next_retry_at<=?)")
            .bind(lease).bind(now()).bind(did).bind(attempts).bind(cutoff).execute(&s.db).await?;
        if claim.rows_affected() == 0 {
            continue;
        }
        let error = send_notice(s, row.try_get("recipient_email")?, row.try_get("subject")?, row.try_get("body")?).await;
        let ts = now();
        let (status, retry, sent) = match error {
            None => ("sent", None, Some(ts)),
            Some(_) if attempts + 1 >= max_attempts => ("failed", None, None),
            Some(_) => ("retrying", Some(ts + backoff_ms(attempts + 1)), None),
        };
        let result = q("UPDATE notification_deliveries SET status=?,next_retry_at=?,sent_at=?,last_error=?,updated=? WHERE id=? AND status='sending' AND next_retry_at=? AND attempts=?")
            .bind(status).bind(retry).bind(sent).bind(error.unwrap_or_default()).bind(ts)
            .bind(did).bind(lease).bind(attempts + 1).execute(&s.db).await?;
        if result.rows_affected() != 1 {
            return Err(conflict());
        }
        processed += 1;
        if error.is_some() {
            failed += 1;
        }
    }
    Ok((processed, failed))
}

pub async fn admin_templates(db: &Pool) -> Result<V> {
    let rows = q("SELECT id,event_code eventCode,name,channel_email channelEmail,channel_site channelSite,enabled,subject,body,variables_json variablesJson,updated FROM notification_templates ORDER BY event_code")
        .fetch_all(db).await?;
    let mut items = views::many(rows, "id eventCode name subject body variablesJson", "channelEmail channelSite enabled updated")?;
    for item in &mut items {
        item["variables"] = serde_json::from_str(st(item, "variablesJson"))?;
        for key in ["channelEmail", "channelSite", "enabled"] {
            item[key] = json!(item[key] == 1);
        }
    }
    Ok(json!({"items":items}))
}

fn flag(v: &V, key: &str) -> Result<Option<bool>> {
    match v.get(key) {
        None => Ok(None),
        Some(V::Bool(b)) => Ok(Some(*b)),
        Some(n) if n == 1 => Ok(Some(true)),
        Some(n) if n == 0 => Ok(Some(false)),
        _ => Err(bad("通知开关无效")),
    }
}

fn template_field<'a>(v: &'a V, key: &str, max: usize) -> Result<Option<&'a str>> {
    if v.get(key).is_none() {
        return Ok(None);
    }
    let text = field(v, key, max)?;
    if text.len() > 65535 || (key == "subject" && text.chars().any(char::is_control)) {
        return Err(bad("通知模板内容无效"));
    }
    Ok(Some(text))
}

pub async fn admin_save_template(s: &App, uid: &str, code: &str, v: &V) -> Result<V> {
    let mut t = s.db.begin().await?;
    let template_id: String = scalar("SELECT id FROM notification_templates WHERE event_code=? FOR UPDATE")
        .bind(code).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    q("UPDATE notification_templates SET name=COALESCE(?,name),subject=COALESCE(?,subject),body=COALESCE(?,body),enabled=COALESCE(?,enabled),channel_email=COALESCE(?,channel_email),channel_site=COALESCE(?,channel_site),updated=? WHERE id=?")
        .bind(template_field(v, "name", 80)?).bind(template_field(v, "subject", 160)?)
        .bind(template_field(v, "body", 65535)?).bind(flag(v, "enabled")?)
        .bind(flag(v, "channelEmail")?).bind(flag(v, "channelSite")?)
        .bind(now()).bind(template_id).execute(&mut *t).await?;
    audit(&mut t, uid, "notify.template.save", code, "更新通知模板").await?;
    t.commit().await?;
    Ok(json!({"ok":true}))
}

pub async fn admin_preview(db: &Pool, v: &V) -> Result<V> {
    let code = st(v, "eventCode");
    let stored = if code.is_empty() {
        None
    } else {
        Some(q("SELECT subject,body FROM notification_templates WHERE event_code=?")
            .bind(code).fetch_optional(db).await?.ok_or_else(missing)?)
    };
    let source = |key: &str, max| -> Result<&str> {
        if let Some(text) = template_field(v, key, max)? {
            return Ok(text);
        }
        Ok(stored.as_ref().ok_or_else(|| bad("请指定通知模板或填写标题和正文"))?.try_get(key)?)
    };
    let vars = v.get("vars").unwrap_or(&v["variables"]);
    let (subject, body) = render(source("subject", 160)?, source("body", 65535)?, vars);
    Ok(json!({"subject":subject,"body":body}))
}

pub async fn admin_test_send(s: &App, uid: &str, v: &V) -> Result<V> {
    let email = if v.get("email").is_some() {
        auth::email(v)?
    } else {
        auth::email(&json!({"email":v["testEmail"]}))?
    };
    let preview = admin_preview(&s.db, v).await?;
    auth::throttle(format!("notify-test:{uid}"), 5)?;
    let mut t = s.db.begin().await?;
    audit(&mut t, uid, "notify.test", &hash(&email), "请求发送测试邮件").await?;
    t.commit().await?;
    let error = send_notice(s, &email, st(&preview, "subject"), st(&preview, "body")).await;
    if let Some(message) = error {
        return Err(fail(502, "MAIL_FAILED", message));
    }
    Ok(json!({"ok":true,"sent":true}))
}

pub async fn admin_deliveries(db: &Pool, v: &V) -> Result<V> {
    let page = num(v, "page").max(1);
    let size = if num(v, "size") <= 0 { 20 } else { num(v, "size").min(100) };
    let offset = (page - 1).saturating_mul(size);
    let status = st(v, "status");
    let channel = st(v, "channel");
    let code = st(v, "eventCode");
    let uid = st(v, "recipientUid");
    let keyword = st(v, "keyword");
    let filter = " FROM notification_deliveries WHERE (?='' OR status=?) AND (?='' OR channel=?) AND (?='' OR event_code=?) AND (?='' OR recipient_uid=?) AND (?='' OR LOCATE(?,recipient_email)>0 OR LOCATE(?,subject)>0 OR LOCATE(?,recipient_uid)>0)";
    let params = [status, status, channel, channel, code, code, uid, uid, keyword, keyword, keyword, keyword];
    let mut t = db.begin().await?;
    let counts_sql = format!("SELECT status,COUNT(*) n{filter} GROUP BY status");
    let mut counts = q(&counts_sql);
    for value in params {
        counts = counts.bind(value);
    }
    let mut summary = json!({"pending":0,"sending":0,"retrying":0,"sent":0,"failed":0});
    let mut total = 0_i64;
    for row in counts.fetch_all(&mut *t).await? {
        let n: i64 = row.try_get("n")?;
        summary[row.try_get::<&str,_>("status")?] = json!(n);
        total += n;
    }
    let sql = format!("SELECT id,event_key eventKey,event_code eventCode,recipient_uid recipientUid,recipient_email recipientEmail,channel,subject,body,status,attempts,max_attempts maxAttempts,next_retry_at nextRetryAt,last_error lastError,created,sent_at sentAt,updated{filter} ORDER BY created DESC,id DESC LIMIT ? OFFSET ?");
    let mut query = q(&sql);
    for value in params {
        query = query.bind(value);
    }
    let rows = query.bind(size).bind(offset).fetch_all(&mut *t).await?;
    t.commit().await?;
    let items = views::many(rows,
        "id eventKey eventCode recipientUid recipientEmail channel subject body status lastError",
        "attempts maxAttempts nextRetryAt created sentAt updated")?;
    Ok(json!({"items":items,"total":total,"page":page,"size":size,"summary":summary}))
}

pub async fn admin_retry_delivery(s: &App, uid: &str, did: &str) -> Result<V> {
    let mut t = s.db.begin().await?;
    let ts = now();
    let email: String = scalar("SELECT recipient_email FROM notification_deliveries WHERE id=? AND channel='email' AND status='failed' FOR UPDATE")
        .bind(did).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    if email.trim().is_empty() {
        return Err(bad("收件邮箱不能为空"));
    }
    let result = q("UPDATE notification_deliveries SET status='pending',attempts=0,next_retry_at=?,last_error='',updated=? WHERE id=? AND channel='email' AND status='failed'")
        .bind(ts).bind(ts).bind(did).execute(&mut *t).await?;
    if result.rows_affected() != 1 {
        return Err(conflict());
    }
    audit(&mut t, uid, "notify.delivery.retry", did, "重新排队失败邮件").await?;
    t.commit().await?;
    Ok(json!({"ok":true}))
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn recipient_supports_full_account_email() {
        let address = format!("{}@{}.{}.com", "a".repeat(64), "b".repeat(60), "c".repeat(60));
        assert_eq!(address.len(), RECIPIENT_LIMIT);
        assert!(include_str!("../migrations/015_sprint3_lifecycle_notify.sql")
            .contains("recipient_email VARCHAR(190)"));
    }

    #[test]
    fn interpolation_is_scalar_and_single_pass() {
        let vars = json!({"user_1":"{{days}}","days":3,"ok":true,"x.y":"hidden"});
        assert_eq!(render_template("你好{{user_1}} {{days}} {{ok}} {{x.y}}", &vars),
            "你好{{days}} 3 true ");
        assert_eq!(render("{{name}}", "", &json!({"name":"A\r\nB"})).0, "AB");
    }

    #[test]
    fn missing_empty_and_complex_values_are_clean() {
        assert_eq!(render("{{expiresAt}}", "", &json!({"expires":0})).0, "1970-01-01 08:00 (北京时间)");
        assert_eq!(render_template("a{{}}b{{unknown}}c", &V::Null), "abc");
        let vars = json!({"a":null,"b":[],"c":{},"d":""});
        assert_eq!(render_template("{{a}}{{b}}{{c}}{{d}}", &vars), "");
        assert_eq!(render_template("未闭合{{a", &vars), "未闭合{{a");
        assert_eq!(render_template("{{x}}", &json!({"x":"字".repeat(30000)})).len(), 65535);
    }

    #[test]
    fn backoff_is_in_milliseconds_and_capped() {
        assert_eq!([1, 2, 3, 4, 5, i32::MAX].map(backoff_ms),
            [60_000, 180_000, 540_000, 1_620_000, 3_600_000, 3_600_000]);
    }
}
