use super::*;

const DAY: i64 = 86_400_000;
const POLICY: &str = "lifecycle.policy";

fn defaults() -> V {
    json!({"reminderDays":[15,7,3,1],"graceDays":3,"reclaimAfterDays":7,
        "autoSuspendEnabled":true,"autoReclaimEnabled":false})
}

fn validate(v: &V) -> Result<V> {
    let days = vals(&v["reminderDays"])?;
    if days.len() > 8
        || !matches!(v["graceDays"].as_i64(), Some(0..=30))
        || !matches!(v["reclaimAfterDays"].as_i64(), Some(1..=90))
        || !v["autoSuspendEnabled"].is_boolean()
        || !v["autoReclaimEnabled"].is_boolean()
    {
        return Err(bad("生命周期策略参数无效"));
    }
    let mut stages = Vec::new();
    for d in days {
        stages.push(
            d.as_i64()
                .filter(|n| (1..=90).contains(n))
                .ok_or_else(|| bad("提醒天数应为 1 至 90 的整数"))?,
        );
    }
    stages.sort_unstable_by(|a, b| b.cmp(a));
    stages.dedup();
    Ok(json!({"reminderDays":stages,"graceDays":v["graceDays"],
        "reclaimAfterDays":v["reclaimAfterDays"],"autoSuspendEnabled":v["autoSuspendEnabled"],
        "autoReclaimEnabled":v["autoReclaimEnabled"]}))
}

async fn policy(db: &Pool) -> Result<V> {
    let v = setting(db, POLICY).await?;
    if v.is_null() {
        Ok(defaults())
    } else {
        validate(&v)
    }
}

fn stage(p: &V, expires: i64, at: i64) -> Option<i64> {
    let left = expires.checked_sub(at)?;
    p["reminderDays"]
        .as_array()?
        .iter()
        .rev()
        .filter_map(V::as_i64)
        .find(|d| left > 0 && left <= d * DAY)
}

fn reminder_key(rid: &str, expires: i64, stage: i64) -> String {
    format!("rem-{rid}-{expires}-{stage}d")
}

fn due(start: i64, days: i64, at: i64) -> bool {
    start > 0 && start.checked_add(days * DAY).is_some_and(|end| end <= at)
}

fn terminal(o: &V) -> bool {
    matches!(st(o, "_lifecycle"), "terminated" | "cancelled")
        || o["state"] == "terminated"
        || o["active"] == false
        || matches!(st(o, "status"), "已回收" | "已退订" | "已删除" | "已终止")
}

fn active(o: &V) -> bool {
    matches!(st(o, "status"), "运行中" | "已激活" | "已关机")
        && matches!(st(o, "_lifecycle"), "" | "active")
        && st(o, "suspendReason").is_empty()
}

fn state(o: &V) -> &str {
    if st(o, "_lifecycle").is_empty() {
        if o["status"] == "已暂停" {
            "suspended"
        } else {
            "active"
        }
    } else {
        st(o, "_lifecycle")
    }
}

fn suspend(o: &mut V, reason: &str, at: i64) {
    if o.get("_powerBeforeSuspend").is_none() {
        o["_powerBeforeSuspend"] = o["policy"]["power"].clone();
    }
    o["policy"]["power"] = json!(false);
    o["status"] = json!("已暂停");
    o["_lifecycle"] = json!("suspended");
    o["suspendReason"] = json!(reason);
    o["suspendedAt"] = json!(at);
}

fn resume(o: &mut V) {
    o["status"] = json!("运行中");
    o["_lifecycle"] = json!("active");
    let obj = o.as_object_mut().unwrap();
    obj.remove("suspendReason");
    obj.remove("suspendedAt");
    if let Some(power) = obj.remove("_powerBeforeSuspend") {
        if power.is_null() {
            if let Some(p) = o["policy"].as_object_mut() {
                p.remove("power");
            }
        } else {
            o["policy"]["power"] = power;
        }
    }
}

fn finish(o: &mut V, cancelled: bool) {
    o["status"] = json!(if cancelled { "已退订" } else { "已回收" });
    o["_lifecycle"] = json!(if cancelled { "cancelled" } else { "terminated" });
    o["policy"] = json!({"power":false,"renew":false,"traffic":false,"access":false});
    o["capabilities"] = json!([]);
    o["auto"] = json!(false);
}

fn transition(o: &mut V, p: &V, at: i64) -> Option<&'static str> {
    if o["rainTrial"]["enabled"]==true{
        if active(o)&&due(num(o,"expires"),0,at){suspend(o,"overdue",at);return Some("auto_suspended")}
        return None
    }
    if terminal(o) || o["suspendExempt"] == true || !due(num(o, "expires"), 0, at) {
        return None;
    }
    if active(o)
        && p["autoSuspendEnabled"] == true
        && due(num(o, "expires"), num(p, "graceDays"), at)
    {
        suspend(o, "overdue", at);
        return Some("auto_suspended");
    }
    if o["suspendReason"] == "overdue"
        && o["status"] == "已暂停"
        && matches!(state(o), "suspended" | "reclaim_review")
        && due(num(o, "suspendedAt"), num(p, "reclaimAfterDays"), at)
    {
        if p["autoReclaimEnabled"] == true {
            finish(o, false);
            return Some("auto_reclaimed");
        }
        if state(o) != "reclaim_review" {
            o["_lifecycle"] = json!("reclaim_review");
            return Some("reclaim_pending");
        }
    }
    None
}

struct Instance {
    rid: String,
    uid: String,
    body: V,
}

impl Instance {
    async fn lock(t: &mut Tx<'_>, rid: &str) -> Result<Self> {
        let row = q("SELECT id,uid,body,pending FROM instances WHERE id=? FOR UPDATE")
            .bind(rid)
            .fetch_optional(&mut **t)
            .await?
            .ok_or_else(missing)?;
        let body = parse(row.get(2))?;
        if row.get::<Option<String>, _>(3).is_some()
            || !body["listing"].is_null()
            || !body.is_object()
            || !(body["policy"].is_null() || body["policy"].is_object())
        {
            return Err(conflict());
        }
        Ok(Self {
            rid: row.get(0),
            uid: row.get(1),
            body,
        })
    }

    fn check_expected(&self, v: &V) -> Result<()> {
        if v.get("expectedOwner").is_some_and(|x| x.as_str() != Some(self.uid.as_str()))
            || v.get("expectedVersion").is_some_and(|x| x.as_i64() != Some(num(&self.body, "_version")))
            || v.get("expectedLifecycle").is_some_and(|x| x.as_str() != Some(state(&self.body)))
        {
            return Err(fail(409, "CONFLICT", "实例归属或状态已变更，请刷新后重试"));
        }
        Ok(())
    }

    async fn write(&mut self, t: &mut Tx<'_>) -> Result<()> {
        self.body["_version"] = json!(num(&self.body, "_version").checked_add(1).ok_or_else(conflict)?);
        q("UPDATE instances SET body=?,updated=? WHERE id=? AND uid=?")
            .bind(self.body.to_string())
            .bind(now())
            .bind(&self.rid)
            .bind(&self.uid)
            .execute(&mut **t)
            .await?;
        Ok(())
    }

    async fn event(
        &self,
        t: &mut Tx<'_>,
        key: &str,
        kind: &str,
        from: &str,
        reason: &str,
        actor: &str,
        notification: &str,
        extra: V,
    ) -> Result<bool> {
        let inserted = q("INSERT IGNORE INTO instance_lifecycle_events
            (id,instance_id,uid,event_key,kind,from_state,to_state,reason,actor_uid,created)
            VALUES(?,?,?,?,?,?,?,?,?,?)")
        .bind(id("E"))
        .bind(&self.rid)
        .bind(&self.uid)
        .bind(key)
        .bind(kind)
        .bind(from)
        .bind(state(&self.body))
        .bind(reason)
        .bind(if actor.is_empty() { "system" } else { actor })
        .bind(now())
        .execute(&mut **t)
        .await?
        .rows_affected();
        if inserted == 0 {
            if kind == "expiry_reminder" {
                return Ok(false);
            }
            return Err(conflict());
        }
        if !notification.is_empty() {
            let email: String = scalar("SELECT email FROM users WHERE id=?")
                .bind(&self.uid)
                .fetch_one(&mut **t)
                .await?;
            let expires_at =
                chrono::DateTime::<chrono::Utc>::from_timestamp_millis(num(&self.body, "expires"))
                    .map(|dt| dt.format("%Y-%m-%d %H:%M UTC").to_string())
                    .unwrap_or_default();
            let mut vars = json!({"instanceId":self.rid,"name":self.body["name"],
                "expiresAt":expires_at,"instanceName":self.body["name"],"expires":self.body["expires"],
                "status":self.body["status"],"reason":reason});
            if let Some(fields) = extra.as_object() {
                vars.as_object_mut().unwrap().extend(fields.clone());
            }
            crate::notify::enqueue_event_in_tx(t, key, notification, &self.uid, &email, &vars)
                .await?;
        }
        Ok(true)
    }
}

async fn process_expiry(db: &Pool, rid: &str, reminders: bool) -> Result<bool> {
    let mut t = db.begin().await?;
    let mut i = Instance::lock(&mut t, rid).await?;
    if i.body["merchant"]=="native"{return Ok(false)}
    // A policy change disabling reclamation must also affect an already running batch.
    let raw: Option<String> =
        scalar("SELECT body FROM config_store WHERE item=? LOCK IN SHARE MODE")
            .bind(POLICY)
            .fetch_optional(&mut *t)
            .await?;
    let p = match raw {
        Some(raw) => validate(&parse(raw)?)?,
        None => defaults(),
    };
    let at = now();
    let from = state(&i.body).to_owned();
    let expires = num(&i.body, "expires");
    let changed = if reminders {
        if terminal(&i.body) || !active(&i.body) {
            return Ok(false);
        }
        let Some(d) = stage(&p, expires, at) else {
            return Ok(false);
        };
        let key = reminder_key(&i.rid, expires, d);
        i.event(
            &mut t,
            &key,
            "expiry_reminder",
            &from,
            "到期提醒",
            "",
            "expiry_reminder",
            json!({"stage":d,"days":(expires-at+DAY-1)/DAY,"daysLeft":(expires-at+DAY-1)/DAY}),
        )
        .await?
    } else {
        // sales::order reserves instances.pending until the renewal job settles.
        let Some(kind) = transition(&mut i.body, &p, at) else {
            return Ok(false);
        };
        i.write(&mut t).await?;
        let notice = if kind == "auto_suspended" {
            "instance_suspended"
        } else {
            ""
        };
        i.event(
            &mut t,
            &id("E"),
            kind,
            &from,
            "overdue",
            "",
            notice,
            V::Null,
        )
        .await?
    };
    t.commit().await?;
    Ok(changed)
}

async fn expiry_batch(s: &App, reminders: bool) -> Result<(i64, i64)> {
    let p = policy(&s.db).await?;
    let at = now();
    let end = if reminders {
        at + p["reminderDays"][0].as_i64().unwrap_or(0) * DAY
    } else {
        at
    };
    let ids = scalar::<_,String>("SELECT id FROM instances WHERE pending IS NULL AND
        CAST(JSON_UNQUOTE(JSON_EXTRACT(body,'$.expires')) AS SIGNED) BETWEEN ? AND ?
        AND JSON_UNQUOTE(JSON_EXTRACT(body,'$.status')) IN ('运行中','已激活','已关机',?) ORDER BY id")
        .bind(if reminders { at+1 } else { 1 }).bind(end)
        .bind(if reminders { "运行中" } else { "已暂停" }).fetch_all(&s.db).await?;
    let (mut processed, mut failed) = (0, 0);
    for rid in ids {
        if crate::draining() { break; }
        match process_expiry(&s.db, &rid, reminders).await {
            Ok(true) => processed += 1,
            Ok(false) => (),
            Err(_) => failed += 1,
        }
    }
    Ok((processed, failed))
}

pub async fn run_expiry_reminders(s: &App) -> Result<(i64, i64)> {
    expiry_batch(s, true).await
}

pub async fn run_expiry_lifecycle(s: &App) -> Result<(i64, i64)> {
    expiry_batch(s, false).await
}

fn renewable(o: &V, expires: i64, at: i64) -> bool {
    !terminal(o) && o["suspendReason"] == "overdue" && expires > at && expires >= num(o, "expires")
}

fn superseded(mode: &str, effective: i64, expires: i64) -> bool {
    mode == "end_of_period" && effective < expires
}

// Always lock the instance first, including when a due task races renewal.
async fn withdraw_superseded(t: &mut Tx<'_>, i: &Instance, expires: i64, only: Option<&str>) -> Result<bool> {
    let rows = q("SELECT id,mode,effective_at FROM service_cancellations
        WHERE instance_id=? AND status IN ('pending','approved') AND (? IS NULL OR id=?) FOR UPDATE")
        .bind(&i.rid).bind(only).bind(only).fetch_all(&mut **t).await?;
    let mut withdrawn = false;
    for row in rows {
        if !superseded(row.try_get("mode")?, row.try_get("effective_at")?, expires) {
            continue;
        }
        let cid: &str = row.try_get("id")?;
        let note = "实例已续费，原到期退订已自动取消";
        q("UPDATE service_cancellations SET status='withdrawn',admin_note=?,updated=? WHERE id=?")
            .bind(note).bind(now()).bind(cid).execute(&mut **t).await?;
        i.event(t, &format!("superseded-{cid}"), "cancellation_superseded",
            state(&i.body), note, "system", "", V::Null).await?;
        withdrawn = true;
    }
    Ok(withdrawn)
}

pub async fn on_instance_renewed_in_tx(
    t: &mut Tx<'_>,
    rid: &str,
    uid: &str,
    new_expires: i64,
) -> Result<()> {
    // Call after the worker writes the new expiry and clears its reservation.
    let mut i = Instance::lock(t, rid).await?;
    if i.uid != uid {
        return Err(conflict());
    }
    withdraw_superseded(t, &i, new_expires, None).await?;
    if !renewable(&i.body, new_expires, now()) {
        i.write(t).await?;
        return Ok(());
    }
    let from = state(&i.body).to_owned();
    resume(&mut i.body);
    i.body["expires"] = json!(new_expires);
    i.write(t).await?;
    i.event(
        t,
        &id("E"),
        "auto_resumed",
        &from,
        "续费成功",
        "",
        "instance_resumed",
        V::Null,
    )
    .await?;
    Ok(())
}

pub async fn customer_cancel_request(s: &App, uid: &str, rid: &str, v: &V) -> Result<V> {
    let mode = field(v, "mode", 24)?;
    let reason = field(v, "reason", 400)?;
    let mut t = s.db.begin().await?;
    let i = Instance::lock(&mut t, rid).await?;
    if i.body["merchant"]=="native"{return Err(conflict())}
    if uid != i.uid {
        return Err(missing());
    }
    if rain::after::is(&i.body)&&(rain::after::restricted(&i.body)||mode!="end_of_period"){
        return Err(bad("确认收货并完成续费后才可申请到期退订"));
    }
    if terminal(&i.body) || q("SELECT id FROM exchange_items WHERE rid=? AND state IN ('listed','review') LIMIT 1 FOR UPDATE")
        .bind(rid).fetch_optional(&mut *t).await?.is_some()
    { return Err(bad("实例已结束或正在交易中")); }
    if q("SELECT id FROM service_cancellations WHERE instance_id=? AND status IN ('pending','approved') LIMIT 1 FOR UPDATE")
        .bind(rid).fetch_optional(&mut *t).await?.is_some()
    { return Err(bad("已有待处理的退订申请")); }
    let at = now();
    let effective = match mode {
        "immediate" => at,
        "end_of_period" if num(&i.body, "expires") > 0 => num(&i.body, "expires"),
        _ => return Err(bad("退订方式或到期时间无效")),
    };
    let cid = id("C");
    q("INSERT INTO service_cancellations(id,instance_id,uid,mode,status,reason,effective_at,created,updated)
        VALUES(?,?,?,?,'pending',?,?,?,?)")
        .bind(&cid).bind(rid).bind(uid).bind(mode).bind(reason).bind(effective).bind(at).bind(at)
        .execute(&mut *t).await?;
    t.commit().await?;
    Ok(json!({"id":cid,"status":"pending","effectiveAt":effective,"message":"已提交退订申请"}))
}

pub async fn customer_cancel_withdraw(s: &App, uid: &str, rid: &str) -> Result<V> {
    let changed = q(
        "UPDATE service_cancellations SET status='withdrawn',updated=?
        WHERE instance_id=? AND uid=? AND status='pending'",
    )
    .bind(now())
    .bind(rid)
    .bind(uid)
    .execute(&s.db)
    .await?;
    if changed.rows_affected() == 0 {
        return Err(conflict());
    }
    Ok(json!({"status":"withdrawn","message":"退订申请已撤回"}))
}

async fn cancellation_rows(
    db: &Pool,
    owner: Option<&str>,
    status: &str,
    rid: &str,
    admin: bool,
) -> Result<V> {
    let rows = q(
        "SELECT id,instance_id AS instanceId,uid,mode,status,reason,effective_at AS effectiveAt,
        admin_note AS adminNote,reviewer,created,executed_at AS executedAt,updated
        FROM service_cancellations WHERE (? IS NULL OR uid=?) AND (?='' OR status=?)
        AND (?='' OR instance_id=?) ORDER BY created DESC LIMIT 300",
    )
    .bind(owner)
    .bind(owner)
    .bind(status)
    .bind(status)
    .bind(rid)
    .bind(rid)
    .fetch_all(db)
    .await?;
    let fields = if !admin {
        "id instanceId mode status reason adminNote"
    } else {
        "id instanceId uid mode status reason adminNote reviewer"
    };
    let items = views::many(rows, fields, "effectiveAt created executedAt updated")?;
    Ok(json!({"items":items,"total":items.len()}))
}

pub async fn customer_cancellations(db: &Pool, uid: &str) -> Result<V> {
    cancellation_rows(db, Some(uid), "", "", false).await
}

pub async fn admin_cancellations(db: &Pool, v: &V) -> Result<V> {
    cancellation_rows(
        db,
        v["uid"].as_str().filter(|s| !s.is_empty()),
        st(v, "status"),
        st(v, "instanceId"),
        true,
    )
    .await
}

async fn execute_cancel(t: &mut Tx<'_>, i: &mut Instance, cid: &str, actor: &str) -> Result<()> {
    let at = now();
    let result = q(
        "UPDATE service_cancellations SET status='executed',executed_at=?,updated=?
        WHERE id=? AND instance_id=? AND uid=? AND status='approved' AND effective_at<=?",
    )
    .bind(at)
    .bind(at)
    .bind(cid)
    .bind(&i.rid)
    .bind(&i.uid)
    .bind(at)
    .execute(&mut **t)
    .await?;
    if result.rows_affected() != 1 || terminal(&i.body) {
        return Err(conflict());
    }
    let from = state(&i.body).to_owned();
    finish(&mut i.body, true);
    i.write(t).await?;
    i.event(
        t,
        &format!("cancel-{cid}"),
        "cancellation_executed",
        &from,
        "退订生效",
        actor,
        "cancellation_updated",
        json!({"status":"已退订","cancellationId":cid}),
    )
    .await?;
    Ok(())
}

async fn run_cancel(db: &Pool, rid: &str, cid: &str) -> Result<()> {
    let mut t = db.begin().await?;
    let mut i = Instance::lock(&mut t, rid).await?;
    if !withdraw_superseded(&mut t, &i, num(&i.body, "expires"), Some(cid)).await? {
        execute_cancel(&mut t, &mut i, cid, "system").await?;
    }
    t.commit().await?;
    Ok(())
}

pub async fn run_due_cancellations(s: &App) -> Result<(i64, i64)> {
    let rows = q("SELECT id,instance_id FROM service_cancellations WHERE status='approved' AND effective_at<=? ORDER BY effective_at")
        .bind(now()).fetch_all(&s.db).await?;
    let (mut processed, mut failed) = (0, 0);
    for row in rows {
        if crate::draining() { break; }
        if run_cancel(&s.db, row.try_get("instance_id")?, row.try_get("id")?)
            .await
            .is_ok()
        {
            processed += 1;
        } else {
            failed += 1;
        }
    }
    Ok((processed, failed))
}

pub async fn admin_review_cancellation(s: &App, uid: &str, cid: &str, v: &V) -> Result<V> {
    let approved = match st(v, "action") {
        "approve" | "approved" => true,
        "reject" | "rejected" => false,
        _ => return Err(bad("审核操作无效")),
    };
    let note = st(v, "adminNote").trim();
    if note.chars().count() > 300 {
        return Err(bad("审核备注过长"));
    }
    let rid: String = scalar("SELECT instance_id FROM service_cancellations WHERE id=?")
        .bind(cid)
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(missing)?;
    let mut t = s.db.begin().await?;
    let mut i = Instance::lock(&mut t, &rid).await?;
    let row = q("SELECT uid,mode FROM service_cancellations WHERE id=? AND instance_id=? AND status='pending' FOR UPDATE")
        .bind(cid).bind(&rid).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    if i.uid != row.try_get::<String, _>(0)? || terminal(&i.body) {
        return Err(conflict());
    }
    let mut status = if approved { "approved" } else { "rejected" };
    q("UPDATE service_cancellations SET status=?,reviewer=?,admin_note=?,updated=? WHERE id=?")
        .bind(status)
        .bind(uid)
        .bind(note)
        .bind(now())
        .bind(cid)
        .execute(&mut *t)
        .await?;
    if approved && row.try_get::<String, _>(1)? == "immediate" {
        execute_cancel(&mut t, &mut i, cid, uid).await?;
        status = "executed";
    } else {
        i.event(
            &mut t,
            &format!("review-{cid}"),
            "cancellation_reviewed",
            state(&i.body),
            note,
            uid,
            "cancellation_updated",
            json!({"status":if approved {"已批准"} else {"已拒绝"},"cancellationId":cid}),
        )
        .await?;
    }
    audit(&mut t, uid, "退订审核", cid, &format!("{status} · {note}")).await?;
    t.commit().await?;
    Ok(json!({"status":status,"message":"审核已完成"}))
}

pub async fn admin_instance_lifecycle(s: &App, uid: &str, rid: &str, v: &V) -> Result<V> {
    let action = field(v, "action", 24)?;
    let reason = field(v, "reason", 200)?;
    if action == "reclaim" {
        auth::confirm_sensitive(s, uid, v).await?;
    }
    let mut t = s.db.begin().await?;
    let mut i = Instance::lock(&mut t, rid).await?;
    if i.body["merchant"]=="native"{return Err(conflict())}
    i.check_expected(v)?;
    if terminal(&i.body) {
        return Err(conflict());
    }
    let from = state(&i.body).to_owned();
    let (kind, notice) = match action {
        "set_exempt" => {
            let exempt = v["suspendExempt"]
                .as_bool()
                .or_else(|| v["exempt"].as_bool())
                .ok_or_else(|| bad("请选择是否豁免"))?;
            i.body["suspendExempt"] = json!(exempt);
            ("set_exempt", "")
        }
        "suspend" => {
            let why = field(v, "suspendReason", 16)?;
            if !matches!(why, "overdue" | "violation")
                || (i.body["suspendReason"] == "violation" && why != "violation")
            {
                return Err(bad("暂停原因无效或需先人工解除违规暂停"));
            }
            suspend(&mut i.body, why, now());
            (
                "admin_suspended",
                if why == "overdue" {
                    "instance_suspended"
                } else {
                    ""
                },
            )
        }
        "resume" if matches!(from.as_str(), "suspended" | "reclaim_review") => {
            resume(&mut i.body);
            ("admin_resumed", "instance_resumed")
        }
        "reclaim" if matches!(from.as_str(), "suspended" | "reclaim_review") => {
            finish(&mut i.body, false);
            ("admin_reclaimed", "")
        }
        _ => return Err(bad("当前状态不允许该操作")),
    };
    i.write(&mut t).await?;
    i.event(&mut t, &id("E"), kind, &from, reason, uid, notice, V::Null)
        .await?;
    audit(&mut t, uid, kind, rid, reason).await?;
    t.commit().await?;
    Ok(json!({"message":"实例生命周期已更新","lifecycle":state(&i.body),"status":i.body["status"]}))
}

pub async fn admin_instance_events(db: &Pool, rid: &str) -> Result<V> {
    let events = views::many(
        q(
            "SELECT id,instance_id AS instanceId,uid,event_key AS eventKey,kind,
        from_state AS fromState,to_state AS toState,reason,actor_uid AS actorUid,created
        FROM instance_lifecycle_events WHERE instance_id=? ORDER BY created DESC LIMIT 200",
        )
        .bind(rid)
        .fetch_all(db)
        .await?,
        "id instanceId uid eventKey kind fromState toState reason actorUid",
        "created",
    )?;
    Ok(json!({"events":events}))
}

async fn maintenance(db: &Pool) -> Result<(i64, i64)> {
    let at = now();
    let mut t = db.begin().await?;
    let mut count = 0;
    for sql in [
        "DELETE FROM sessions WHERE expires<=? LIMIT 1000",
        "DELETE FROM session_meta WHERE NOT EXISTS (SELECT 1 FROM sessions s WHERE s.token=session_meta.session_id AND s.expires>?) LIMIT 1000",
        "DELETE FROM password_resets WHERE expires_at<=? LIMIT 1000",
    ] {
        count += q(sql).bind(at).execute(&mut *t).await?.rows_affected() as i64;
    }
    t.commit().await?;
    Ok((count, 0))
}

async fn dispatch(s: &App, code: &str) -> Result<(i64, i64)> {
    match code {
        "expiry_reminders" => run_expiry_reminders(s).await,
        "expiry_lifecycle" => run_expiry_lifecycle(s).await,
        "cancellations" => run_due_cancellations(s).await,
        "notification_outbox" => crate::notify::flush_outbox(s, 50).await,
        "rainyun_sync" => crate::plugins::rainyun::sync_instances_batch(s).await,
        "session_maintenance" => maintenance(&s.db).await,
        _ => Err(bad("未知任务")),
    }
}

pub async fn execute_task(s: &App, code: &str, trigger_by: &str) -> Result<V> {
    let cron = trigger_by == "cron";
    let run = id("T");
    let mut t = s.db.begin().await?;
    let task = q("SELECT enabled,next_run_at,last_status,last_run_at FROM scheduled_tasks WHERE code=? FOR UPDATE")
        .bind(code).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    let start = now();
    if cron
        && (crate::draining() || task.try_get::<i8, _>(0)? != 1
            || task.try_get::<Option<i64>, _>(1)?.unwrap_or(0) > start)
    {
        return Ok(json!({"status":"skipped"}));
    }
    if task.try_get::<String, _>(2)? == "running" {
        if task.try_get::<Option<i64>, _>(3)?.unwrap_or(0) > start - 3_600_000 {
            if cron {
                return Ok(json!({"status":"skipped"}));
            }
            return Err(conflict());
        }
        let stale = q(
            "UPDATE task_runs SET status='failed',finished_at=?,duration_ms=?-started_at,
            failed=1,error_detail='任务执行超时' WHERE task_code=? AND status='running'",
        )
        .bind(start)
        .bind(start)
        .bind(code)
        .execute(&mut *t)
        .await?
        .rows_affected();
        q("UPDATE scheduled_tasks SET fail_count=fail_count+?,run_count=run_count+? WHERE code=?")
            .bind(stale)
            .bind(stale)
            .bind(code)
            .execute(&mut *t)
            .await?;
    }
    q("UPDATE scheduled_tasks SET last_status='running',last_run_at=?,updated=? WHERE code=?")
        .bind(start)
        .bind(start)
        .bind(code)
        .execute(&mut *t)
        .await?;
    q("INSERT INTO task_runs(id,task_code,trigger_by,status,started_at) VALUES(?,?,?,'running',?)")
        .bind(&run).bind(code).bind(trigger_by).bind(start).execute(&mut *t).await?;
    if !cron {
        audit(&mut t, trigger_by, "手动运行定时任务", code, &run).await?;
    }
    t.commit().await?;

    let timer = std::time::Instant::now();
    let (processed, failed, error) = match dispatch(s, code).await {
        Ok((n, 0)) => (n, 0, ""),
        Ok((n, f)) => (n, f, "部分记录处理失败"),
        Err(_) => (0, 1, "任务执行失败"),
    };
    let duration = timer.elapsed().as_millis() as i64;
    let end = now();
    let status = if failed == 0 { "success" } else { "failed" };
    let summary = format!("已处理 {processed}，失败 {failed}");
    let mut t = s.db.begin().await?;
    let changed = q(
        "UPDATE scheduled_tasks SET last_status=?,last_error=?,last_duration_ms=?,
        last_success_at=IF(?=0,?,last_success_at),next_run_at=?+interval_secs*1000,
        run_count=run_count+1,fail_count=fail_count+IF(?=0,0,1),updated=?
        WHERE code=? AND last_run_at=? AND last_status='running'",
    )
    .bind(status)
    .bind(error)
    .bind(duration)
    .bind(failed)
    .bind(end)
    .bind(end)
    .bind(failed)
    .bind(end)
    .bind(code)
    .bind(start)
    .execute(&mut *t)
    .await?;
    if changed.rows_affected() != 1 {
        return Err(conflict());
    }
    q("UPDATE task_runs SET status=?,finished_at=?,duration_ms=?,processed=?,failed=?,summary=?,error_detail=? WHERE id=?")
        .bind(status).bind(end).bind(duration).bind(processed).bind(failed).bind(&summary)
        .bind(error).bind(&run).execute(&mut *t).await?;
    t.commit().await?;
    Ok(
        json!({"id":run,"code":code,"status":status,"processed":processed,"failed":failed,
        "durationMs":duration,"summary":summary,"errorDetail":error,"message":summary}),
    )
}

pub async fn tick_scheduler(s: &App) {
    if gate::observe(s).await.is_err(){eprintln!("scheduler: supplier balance unavailable")}
    let rows = scalar::<_, String>(
        "SELECT code FROM scheduled_tasks WHERE enabled=1
        AND (next_run_at IS NULL OR next_run_at<=?) ORDER BY next_run_at,code",
    )
    .bind(now())
    .fetch_all(&s.db)
    .await;
    let Ok(codes) = rows else {
        eprintln!("scheduler: task query failed");
        return;
    };
    for code in codes {
        if crate::draining() { break; }
        if execute_task(s, &code, "cron").await.is_err() {
            eprintln!("scheduler: failed to run {code}");
        }
    }
}

pub async fn admin_tasks(db: &Pool) -> Result<V> {
    let mut tasks = views::many(q("SELECT id,code,name,description,CAST(interval_secs AS SIGNED) AS intervalSecs,
        CAST(enabled AS SIGNED) AS enabled,last_run_at AS lastRunAt,last_success_at AS lastSuccessAt,
        last_duration_ms AS lastDurationMs,last_status AS lastStatus,last_error AS lastError,
        next_run_at AS nextRunAt,run_count AS runCount,fail_count AS failCount,updated FROM scheduled_tasks ORDER BY code")
        .fetch_all(db).await?,"id code name description lastStatus lastError",
        "intervalSecs enabled lastRunAt lastSuccessAt lastDurationMs nextRunAt runCount failCount updated")?;
    for task in &mut tasks {
        task["enabled"] = json!(task["enabled"] == 1);
    }
    let runs = views::many(q("SELECT id,task_code AS taskCode,trigger_by AS triggerBy,status,
        started_at AS startedAt,finished_at AS finishedAt,duration_ms AS durationMs,
        CAST(processed AS SIGNED) AS processed,CAST(failed AS SIGNED) AS failed,summary,error_detail AS errorDetail
        FROM task_runs ORDER BY started_at DESC LIMIT 100").fetch_all(db).await?,
        "id taskCode triggerBy status summary errorDetail","startedAt finishedAt durationMs processed failed")?;
    let pending: i64 = scalar("SELECT COUNT(*) FROM instances WHERE JSON_UNQUOTE(JSON_EXTRACT(body,'$._lifecycle'))='reclaim_review'")
        .fetch_one(db).await?;
    let p = policy(db).await?;
    Ok(json!({"tasks":tasks,"runs":runs,"policy":p,"reclaimPendingCount":pending}))
}

pub async fn admin_toggle_task(s: &App, uid: &str, code: &str, v: &V) -> Result<V> {
    let enabled = v["enabled"].as_bool().ok_or_else(|| bad("任务开关无效"))?;
    let mut t = s.db.begin().await?;
    q("SELECT id FROM scheduled_tasks WHERE code=? FOR UPDATE")
        .bind(code)
        .fetch_optional(&mut *t)
        .await?
        .ok_or_else(missing)?;
    q("UPDATE scheduled_tasks SET enabled=?,updated=? WHERE code=?")
        .bind(enabled)
        .bind(now())
        .bind(code)
        .execute(&mut *t)
        .await?;
    audit(
        &mut t,
        uid,
        "定时任务开关",
        code,
        if enabled { "启用" } else { "停用" },
    )
    .await?;
    t.commit().await?;
    Ok(json!({"enabled":enabled,"message":"任务设置已保存"}))
}

pub async fn admin_run_task(s: &App, uid: &str, code: &str) -> Result<V> {
    execute_task(s, code, uid).await
}

pub async fn admin_save_policy(s: &App, uid: &str, v: &V) -> Result<V> {
    let p = validate(v.get("policy").unwrap_or(v))?;
    if p["autoReclaimEnabled"] == true {
        auth::confirm_sensitive(s, uid, v).await?;
    }
    let mut t = s.db.begin().await?;
    save(&mut t, POLICY, &p).await?;
    audit(&mut t, uid, "生命周期策略", POLICY, &p.to_string()).await?;
    t.commit().await?;
    Ok(json!({"policy":p,"message":"生命周期策略已保存"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renewal_supersedes_only_an_earlier_period_end() {
        assert!(superseded("end_of_period", 100, 101));
        assert!(!superseded("end_of_period", 100, 100));
        assert!(!superseded("immediate", 100, 101));
    }

    #[test]
    fn stale_version_conflicts() {
        let i = Instance { rid:"r".into(), uid:"u".into(), body:json!({"_version":2}) };
        for v in [json!({"expectedVersion":1}), json!({"expectedOwner":"old"}), json!({"expectedLifecycle":"suspended"})] {
            assert_eq!(i.check_expected(&v).unwrap_err().downcast::<Fault>().unwrap().0, 409);
        }
        i.check_expected(&json!({"expectedVersion":2,"expectedOwner":"u","expectedLifecycle":"active"})).unwrap();
    }

    #[test]
    fn closest_stage_only_and_expiry_specific_key() {
        let p = defaults();
        let at = 100 * DAY;
        for (left, expected) in [
            (-1, None),
            (0, None),
            (1, Some(1)),
            (DAY, Some(1)),
            (DAY + 1, Some(3)),
            (3 * DAY, Some(3)),
            (3 * DAY + 1, Some(7)),
            (7 * DAY, Some(7)),
            (7 * DAY + 1, Some(15)),
            (15 * DAY, Some(15)),
            (15 * DAY + 1, None),
        ] {
            assert_eq!(stage(&p, at + left, at), expected);
        }
        let key = reminder_key("I1", 100, 3);
        assert_eq!(key, "rem-I1-100-3d");
        assert_eq!(key, reminder_key("I1", 100, 3));
        assert_ne!(key, reminder_key("I1", 101, 3));
        assert_ne!(key, reminder_key("I1", 100, 1));
        assert_ne!(key, reminder_key("I2", 100, 3));
    }

    #[test]
    fn policy_bounds_and_normalization() {
        let mut p = defaults();
        assert_eq!(validate(&p).unwrap(), p);
        assert_eq!(p["autoReclaimEnabled"], false);
        for (key, value) in [
            ("graceDays", json!(-1)),
            ("graceDays", json!(31)),
            ("graceDays", V::Null),
            ("reclaimAfterDays", json!(0)),
            ("reclaimAfterDays", json!(91)),
            ("reminderDays", json!([0])),
            ("reminderDays", json!([91])),
            ("reminderDays", json!([1, 2, 3, 4, 5, 6, 7, 8, 9])),
            ("reminderDays", json!([1.5])),
            ("autoSuspendEnabled", json!(1)),
            ("autoReclaimEnabled", json!("true")),
        ] {
            let mut invalid = p.clone();
            invalid[key] = value;
            assert!(validate(&invalid).is_err(), "{key}");
        }
        p["reminderDays"] = json!([1, 90, 7, 7]);
        p["graceDays"] = json!(0);
        p["reclaimAfterDays"] = json!(1);
        assert_eq!(validate(&p).unwrap()["reminderDays"], json!([90, 7, 1]));
        p["graceDays"] = json!(30);
        p["reclaimAfterDays"] = json!(90);
        p["reminderDays"] = json!([]);
        assert_eq!(stage(&validate(&p).unwrap(), DAY, 1), None);
    }

    #[test]
    fn only_overdue_can_resume_and_original_permissions_survive() {
        for power in [true, false] {
            let mut o = json!({"status":"运行中","policy":{"power":power},"expires":1});
            assert!(!renewable(&o, DAY, 2));
            suspend(&mut o, "violation", 2);
            assert!(!renewable(&o, DAY, 2));
            let mut p = defaults();
            p["autoReclaimEnabled"] = json!(true);
            assert_eq!(transition(&mut o, &p, 10 * DAY), None);
            o["suspendReason"] = json!("overdue");
            assert!(!renewable(&o, 2, 2));
            assert!(renewable(&o, DAY, 2));
            o["_lifecycle"] = json!("reclaim_review");
            assert!(renewable(&o, DAY, 2));
            resume(&mut o);
            assert_eq!(o["policy"]["power"], power);
            assert_eq!(state(&o), "active");
            assert!(o.get("suspendedAt").is_none() && o.get("suspendReason").is_none());
            suspend(&mut o, "overdue", 2);
            finish(&mut o, false);
            assert!(!renewable(&o, DAY, 2));
        }
    }

    #[test]
    fn grace_then_review_then_explicit_opt_in() {
        let mut o = json!({"status":"已关机","expires":DAY});
        let mut p = defaults();
        assert_eq!(transition(&mut o, &p, 4 * DAY - 1), None);
        assert_eq!(transition(&mut o, &p, 4 * DAY), Some("auto_suspended"));
        assert_eq!(o["policy"]["power"], false);
        assert_eq!(transition(&mut o, &p, 11 * DAY - 1), None);
        assert_eq!(transition(&mut o, &p, 11 * DAY), Some("reclaim_pending"));
        assert_eq!(state(&o), "reclaim_review");
        assert_eq!(transition(&mut o, &p, 100 * DAY), None);
        p["autoReclaimEnabled"] = json!(true);
        assert_eq!(transition(&mut o, &p, 100 * DAY), Some("auto_reclaimed"));
        assert_eq!(transition(&mut o, &p, 101 * DAY), None);
        assert_eq!(o["policy"]["renew"], false);
    }

    #[test]
    fn zero_grace_exemption_and_invalid_dates() {
        let mut p = defaults();
        p["graceDays"] = json!(0);
        let mut o = json!({"status":"已激活","expires":DAY,"suspendExempt":true});
        assert_eq!(transition(&mut o, &p, DAY), None);
        o["suspendExempt"] = json!(false);
        p["autoSuspendEnabled"] = json!(false);
        assert_eq!(transition(&mut o, &p, DAY), None);
        p["autoSuspendEnabled"] = json!(true);
        assert_eq!(transition(&mut o, &p, DAY), Some("auto_suspended"));
        assert!(!due(0, 0, DAY));
        assert!(!due(i64::MAX, 1, i64::MAX));
    }
}

pub(crate) async fn native_notice(t:&mut Tx<'_>,rid:&str,expires:i64,reason:&str)->Result<()> {
    let i=Instance::lock(t,rid).await?;
    let key=format!("native:{rid}:{expires}:{}", &hash(reason)[..8]);
    let days=(expires-now()+DAY-1)/DAY;
    if i.event(t,&key,"expiry_reminder",state(&i.body),reason,"","expiry_reminder",json!({"days":days,"daysLeft":days})).await?{
        messages::push_system_in_tx(t,&i.uid,"order",reason,st(&i.body,"name"),rid).await?;
    }
    Ok(())
}

#[test]
fn rain_trial_expiry(){
    let mut i=json!({"rainTrial":{"enabled":true},"active":true,"status":"运行中","expires":1800000000000i64});
    assert_eq!(transition(&mut i,&defaults(),1799999999999),None);
    assert_eq!(transition(&mut i,&defaults(),1800000000000),Some("auto_suspended"));
}
