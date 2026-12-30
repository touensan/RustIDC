//! Built-in service extensions. All mutations run in the caller's idempotent
//! transaction. Never put ticket text or internal notes in the audit feed.
use super::*;

const KEYS: [&str; 5] = ["support", "quick", "news", "knowledge", "expiry"];
fn defaults() -> V {
    let mut m = json!({});
    for k in KEYS {
        m[k] = json!({"enabled":true,"version":0});
    }
    m["expiry"]["days"] = json!(7);
    m["support"]["departments"] = json!(["技术支持", "订单与财务", "售前咨询"]);
    m
}
fn registry(v: V) -> V {
    if v.is_null() {
        defaults()
    } else {
        v
    }
}

pub(crate) async fn locked(t: &mut Tx<'_>, k: &str) -> Result<V> {
    q("INSERT INTO config_store VALUES(?,'null',?) ON DUPLICATE KEY UPDATE item=item")
        .bind(k)
        .bind(now())
        .execute(&mut **t)
        .await?;
    parse(
        scalar("SELECT body FROM config_store WHERE item=? FOR UPDATE")
            .bind(k)
            .fetch_one(&mut **t)
            .await?,
    )
}

pub async fn snapshot(db: &Pool, uid: Option<&str>) -> Result<V> {
    let plugins = registry(setting(db, "desk.plugins").await?);
    let tickets=views::many(q("SELECT id, uid AS userId, subject, department, urgency, related_id AS related, assignee, state AS status, revision AS version, created, updated, answered FROM service_cases WHERE (? IS NULL OR uid=?) ORDER BY updated DESC,id")
        .bind(uid).bind(uid).fetch_all(db).await?,
        "id userId subject department urgency related assignee status","version created updated answered")?;
    let admin = uid.is_none();
    let mut items=views::many(q("SELECT id, kind, title, category, content, state AS status, revision AS version, updated FROM service_content WHERE ? OR (kind IN ('news','knowledge') AND state='发布') ORDER BY updated DESC,id").bind(admin).fetch_all(db).await?,
        "id kind title category content status","version updated")?;
    if !admin {
        items.retain(|v| plugins[st(v, "kind")]["enabled"] == true);
    }
    let read = if let Some(user) = uid {
        setting(db, &format!("reads.{user}")).await?
    } else {
        V::Null
    };
    let mut tickets = tickets;
    if !admin {
        for row in &mut tickets {
            row.as_object_mut().unwrap().remove("assignee");
        }
    }
    let unread = match uid {
        Some(user) => messages::unread_count(db,user).await.unwrap_or(0),
        None => 0,
    };
    Ok(json!({"unreadMessages":unread,"plugins":plugins,"tickets":tickets,"items":items,"read":read}))
}

pub async fn thread(db: &Pool, uid: Option<&str>, tid: &str) -> Result<V> {
    // Filter staff-only messages in SQL, before serialization.
    let rows=views::many(q("SELECT m.source, m.message, m.created FROM case_messages m JOIN service_cases c ON c.id=m.case_id WHERE c.id=? AND (? IS NULL OR (c.uid=? AND m.source<>'note')) ORDER BY m.seq")
        .bind(tid).bind(uid).bind(uid).fetch_all(db).await?,
        "source message","created")?;
    if rows.is_empty() {
        return Err(missing());
    }
    Ok(json!({"messages":rows}))
}

pub async fn mark(t: &mut Tx<'_>, uid: &str, v: &V) -> Result<V> {
    let ids = vals(&v["ids"])?;
    if ids.is_empty() || ids.len() > 200 {
        return Err(bad("请选择 1 至 200 条消息"));
    }
    let key = format!("reads.{uid}");
    let old = locked(t, &key).await?;
    let mut all = Vec::new();
    for x in ids.iter().chain(old.as_array().into_iter().flatten()) {
        let id = x.as_str().unwrap_or_default().into_checked(96)?;
        if !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(bad("消息编号格式错误"));
        }
        if !all.contains(&id) {
            all.push(id)
        }
        if all.len() >= 500 {
            break;
        }
    }
    save(t, &key, &json!(all)).await?;
    Ok(json!({"ok":true}))
}

fn configure_one(old: &V, k: &str, v: &V) -> Result<V> {
    if !KEYS.contains(&k) {
        return Err(missing());
    }
    if old["version"] != v["version"] {
        return Err(conflict());
    }
    let enabled = v["enabled"]
        .as_bool()
        .ok_or_else(|| bad("请指定启用状态"))?;
    let mut cfg = json!({"enabled":enabled,"version":num(old,"version")+1});
    if k == "expiry" {
        if !(1..=30).contains(&num(v, "days")) {
            return Err(bad("提醒天数为 1 到 30 天"));
        }
        cfg["days"] = v["days"].clone()
    }
    if k == "support" {
        let mut deps = Vec::new();
        for x in vals(&v["departments"])? {
            let d = x.as_str().unwrap_or_default().trim().into_checked(24)?;
            if deps.contains(&d) || d.contains(['\n', '\r']) {
                return Err(bad("请填写不同的部门名称"));
            }
            deps.push(d)
        }
        if !(1..=10).contains(&deps.len()) {
            return Err(bad("请配置 1 到 10 个受理部门"));
        }
        cfg["departments"] = json!(deps);
    }
    Ok(cfg)
}
pub async fn configure(t: &mut Tx<'_>, uid: &str, k: &str, v: &V) -> Result<V> {
    let mut plugins = registry(locked(t, "desk.plugins").await?);
    let new = configure_one(&plugins[k], k, v)?;
    let detail = if new["enabled"] == true {
        "已启用"
    } else {
        "已停用"
    };
    plugins[k] = new;
    save(t, "desk.plugins", &plugins).await?;
    audit(t, uid, "插件配置", k, detail).await?;
    Ok(json!({"message":"插件设置已保存"}))
}

pub async fn publish(t: &mut Tx<'_>, uid: &str, v: &V) -> Result<V> {
    let kind = field(v, "kind", 16)?;
    let title = field(v, "title", 80)?;
    let category = field(v, "category", 30)?;
    let content = field(v, "content", 4000)?;
    let status = field(v, "status", 12)?;
    if !matches!(kind, "news" | "quick" | "knowledge")
        || !matches!(status, "草稿" | "发布" | "归档")
    {
        return Err(bad("栏目或发布状态无效"));
    }
    let mut cid = st(v, "id").to_owned();
    if cid.is_empty() {
        cid = id("K");
        q("INSERT INTO service_content(id,kind,title,category,content,state,revision,updated) VALUES(?,?,?,?,?,?,1,?)")
            .bind(&cid).bind(kind).bind(title).bind(category).bind(content).bind(status).bind(now()).execute(&mut **t).await?;
    } else {
        let change=q("UPDATE service_content SET title=?,category=?,content=?,state=?,revision=revision+1,updated=? WHERE id=? AND kind=? AND revision=?")
            .bind(title).bind(category).bind(content).bind(status).bind(now()).bind(&cid).bind(kind).bind(num(v,"version")).execute(&mut **t).await?;
        if change.rows_affected() != 1 {
            return Err(conflict());
        }
    }
    audit(t, uid, "更新内容", &cid, &format!("{kind} · {status}")).await?;
    Ok(json!({"id":cid,"message":"已保存内容"}))
}

async fn append(t: &mut Tx<'_>, tid: &str, source: &str, body: &str, at: i64) -> Result<()> {
    q("INSERT INTO case_messages(case_id,source,message,created) VALUES(?,?,?,?)")
        .bind(tid)
        .bind(source)
        .bind(body)
        .bind(at)
        .execute(&mut **t)
        .await?;
    Ok(())
}
pub async fn open(t: &mut Tx<'_>, uid: &str, v: &V) -> Result<V> {
    let subject = field(v, "subject", 80)?;
    let dep = field(v, "department", 24)?;
    let urgency = field(v, "urgency", 12)?;
    let body = field(v, "message", 3000)?;
    if !matches!(urgency, "普通" | "紧急" | "低") {
        return Err(bad("优先级无效"));
    }
    let related = st(v, "related");
    if !related.is_empty() {
        let sql = match related.as_bytes().first() {
            Some(b'B') => "SELECT id FROM orders WHERE uid=? AND id=?",
            Some(b'I') => "SELECT id FROM instances WHERE uid=? AND id=?",
            _ => return Err(missing()),
        };
        let found: Option<String> = scalar(sql)
            .bind(uid)
            .bind(related)
            .fetch_optional(&mut **t)
            .await?;
        if found.as_deref() != Some(related) {
            return Err(missing());
        }
    }
    let raw: Option<String> =
        scalar("SELECT body FROM config_store WHERE item='desk.plugins' LOCK IN SHARE MODE")
            .fetch_optional(&mut **t)
            .await?;
    let plugins = registry(raw.map(parse).transpose()?.unwrap_or(V::Null));
    if plugins["support"]["enabled"] != true {
        return Err(bad("暂未开放新工单"));
    }
    if !vals(&plugins["support"]["departments"])?
        .iter()
        .any(|d| d == dep)
    {
        return Err(bad("请选择有效的受理部门"));
    }
    let tid = id("T");
    let at = now();
    q("INSERT INTO service_cases(id,uid,subject,department,urgency,related_id,state,revision,created,updated) VALUES(?,?,?,?,?,?,'待处理',1,?,?)")
      .bind(&tid).bind(uid).bind(subject).bind(dep).bind(urgency).bind(related).bind(at).bind(at).execute(&mut **t).await?;
    ticket_pro::ensure_sla_in_tx(t, &tid, urgency).await?;
    append(t, &tid, "user", body, at).await?;
    audit(t, uid, "提交工单", &tid, dep).await?;
    Ok(json!({"id":tid}))
}
fn transition(status: &str, staff: bool, action: &str) -> Result<&'static str> {
    match (status, staff, action) {
        ("已关闭", _, "reopen") => Ok("待处理"),
        ("已关闭", _, _) => Err(conflict()),
        (_, _, "close") => Ok("已关闭"),
        (_, true, "claim") => Ok("处理中"),
        (_, true, "reply") => Ok("待客户回复"),
        (_, false, "reply") => Ok("待处理"),
        _ => Err(bad("不支持此工单操作")),
    }
}
pub async fn act(t: &mut Tx<'_>, uid: &str, tid: &str, staff: bool, v: &V) -> Result<V> {
    let action = field(v, "action", 12)?;
    let r = q(
        "SELECT state,revision,assignee,uid,subject FROM service_cases WHERE id=? AND (? OR uid=?) FOR UPDATE",
    )
    .bind(tid)
    .bind(staff)
    .bind(uid)
    .fetch_optional(&mut **t)
    .await?
    .ok_or_else(missing)?;
    if num(v, "version") != r.get::<i64, _>("revision") {
        return Err(conflict());
    }
    let at = now();
    if staff && action == "note" {
        append(t, tid, "note", field(v, "message", 3000)?, at).await?;
        audit(t, uid, "内部备注", tid, "").await?;
    } else {
        let status = transition(&r.get::<String, _>("state"), staff, action)?;
        let mut assignee = r.get::<String, _>("assignee");
        if staff && matches!(action, "claim" | "reply") {
            if !assignee.is_empty() && assignee != uid {
                return Err(fail(409, "ASSIGNED", "其他管理员已接单"));
            }
            assignee = uid.to_string();
        }
        let source = if staff { "staff" } else { "user" };
        let label = match action {
            "close" => "关闭工单",
            "reopen" => "重新打开工单",
            "claim" => "接单",
            _ => "回复工单",
        };
        if action == "reply" {
            append(t, tid, source, field(v, "message", 3000)?, at).await?;
            if staff {
                ticket_pro::mark_first_response_in_tx(t, tid).await?;
                let customer: &str = r.get("uid");
                let email: String = scalar("SELECT email FROM users WHERE id=?")
                    .bind(customer).fetch_one(&mut **t).await?;
                let key = format!("ticket_replied:{tid}:{}", r.get::<i64,_>("revision"));
                crate::notify::enqueue_event_in_tx(t, &key, "ticket_replied", customer, &email,
                    &json!({"ticketId":tid,"subject":r.get::<&str,_>("subject")})).await?;
            }
        } else {
            let actor = if staff { "客服" } else { "用户" };
            append(t, tid, "event", &format!("{actor} · {label}"), at).await?;
        }
        if action == "reopen" {
            assignee.clear()
        }
        q("UPDATE service_cases SET state=?,assignee=?,updated=?,revision=revision+1,answered=IF(answered=0 AND ?,?,answered) WHERE id=?")
            .bind(status).bind(assignee).bind(at).bind(staff && action=="reply").bind(at).bind(tid).execute(&mut **t).await?;
        audit(t, uid, label, tid, status).await?;
    }
    Ok(json!({"id":tid,"message":"工单已更新"}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closed_requires_explicit_reopen() {
        for staff in [true, false] {
            assert!(transition("已关闭", staff, "reply").is_err());
            assert_eq!(transition("已关闭", staff, "reopen").unwrap(), "待处理");
        }
        assert!(transition("待处理", false, "claim").is_err());
        assert!(transition("待处理", false, "note").is_err());
        assert_eq!(transition("处理中", true, "reply").unwrap(), "待客户回复");
    }
    #[test]
    fn config_rejects_stale_unknown_or_invalid() {
        let d = defaults();
        for (k, v) in [
            ("expiry", json!({"version":0,"enabled":true,"days":31})),
            (
                "support",
                json!({"version":0,"enabled":true,"departments":["技术","技术"]}),
            ),
            ("other", V::Null),
            ("news", json!({"version":2,"enabled":true})),
        ] {
            assert!(configure_one(&d[k], k, &v).is_err())
        }
    }
}
