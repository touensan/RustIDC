use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
fn term(a: &V) -> Result<i64> {
    let days = if a["instanceId"].is_string() && num(a, "unitRecurring") == 0 {
        num(&a["_native"], "freeDays")
    } else {
        st(a, "period").parse()?
    };
    if !(1..=3650).contains(&days) {
        return Err(conflict());
    }
    Ok(days * DAY)
}
pub async fn paid(t: &mut Tx<'_>, uid: &str, oid: &str, total: i64) -> Result<V> {
    let j=q("SELECT id,payload,price FROM jobs WHERE order_id=? AND uid=? AND state='unpaid' FOR UPDATE").bind(oid).bind(uid).fetch_one(&mut **t).await?;
    let a = parse(j.get(1))?;
    let jid = j.get::<&str, _>(0);
    if !is(&a) || total < 0 || j.get::<i64, _>(2) != total || num(&a, "amount") != total {
        return Err(conflict());
    }
    if total > 0 {
        sales::post(
            t,
            uid,
            &format!("hold-{jid}"),
            Some(oid),
            "冻结",
            "主机订单",
            0,
            total,
        )
        .await?;
    }
    if q("UPDATE orders SET state='待开通',paid=IF(total>0,?,NULL),held=total WHERE id=? AND uid=? AND state='待支付' AND total=?").bind(now()).bind(oid).bind(uid).bind(total).execute(&mut **t).await?.rows_affected()!=1{return Err(conflict())}
    q("UPDATE jobs SET state='native',step='待节点确认',updated=? WHERE id=?")
        .bind(now())
        .bind(jid)
        .execute(&mut **t)
        .await?;
    if let Some(rid) = a["instanceId"].as_str() {
        let mut i = parse(
            scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending=? FOR UPDATE")
                .bind(rid)
                .bind(uid)
                .bind(oid)
                .fetch_optional(&mut **t)
                .await?
                .ok_or_else(conflict)?,
        )?;
        if i["expires"] != a["before"] || i["policy"]["renew"] == false {
            return Err(conflict());
        }
        i["expires"] = json!(now().max(num(&i, "expires")) + term(&a)?);
        q("UPDATE instances SET body=?,pending=NULL,updated=? WHERE id=?")
            .bind(i.to_string())
            .bind(now())
            .bind(rid)
            .execute(&mut **t)
            .await?;
        q("UPDATE host_allocations SET warned=0,reminded=0,due=0 WHERE id=?")
            .bind(rid)
            .execute(&mut **t)
            .await?;
        settle(t, jid, rid, true).await?;
        restore(t, rid).await?;
    } else {
        let r = q(
            "SELECT id,snapshot FROM host_allocations WHERE job_id=? AND state='unpaid' FOR UPDATE",
        )
        .bind(jid)
        .fetch_one(&mut **t)
        .await?;
        let rid = r.get::<&str, _>(0);
        let o = parse(r.get(1))?;
        let (cfg, vm) = node::select(t, &o)
            .await?
            .ok_or_else(|| fail(409, "CAPACITY", "暂无可用节点，未扣费"))?;
        let key = st(&cfg, "id");
        // A direct DNS record must point to the public address, even behind NAT.
        let address = if hosting::direct_mode(t).await? {
            "public"
        } else {
            "source"
        };
        let entry = hosting::register(
            t,
            rid,
            uid,
            st(&cfg, address).parse()?,
            num(&cfg, "port") as u16,
            st(&cfg, "region"),
            num(&o["spec"], "domain_limit") as i32,
        )
        .await?;
        q("UPDATE host_nodes SET high_vm=? WHERE id=?")
            .bind(vm)
            .bind(key)
            .execute(&mut **t)
            .await?;
        q("UPDATE host_allocations SET node_id=?,vm=?,entry=?,state='creating' WHERE id=?")
            .bind(key)
            .bind(vm)
            .bind(entry)
            .bind(rid)
            .execute(&mut **t)
            .await?;
        let body = node::spec(t, rid).await?;
        node::queue(t, rid, "create", body, 0).await?;
    }
    audit(
        t,
        uid,
        "自营主机下单",
        oid,
        if total == 0 {
            "零元免支付"
        } else {
            "余额"
        },
    )
    .await?;
    Ok(json!({"id":oid}))
}
async fn settle(t: &mut Tx<'_>, jid: &str, rid: &str, success: bool) -> Result<()> {
    let r =
        q("SELECT order_id,uid,price,payload FROM jobs WHERE id=? AND state='native' FOR UPDATE")
            .bind(jid)
            .fetch_optional(&mut **t)
            .await?
            .ok_or_else(conflict)?;
    let oid = r.get::<&str, _>(0);
    let uid = r.get::<&str, _>(1);
    let price = r.get::<i64, _>(2);
    let a = parse(r.get(3))?;
    let kind = if !success {
        "释放"
    } else if a["instanceId"].is_string() {
        "续费"
    } else {
        "新购"
    };
    let cap = if success { price } else { 0 };
    if price > 0 {
        sales::post(
            t,
            uid,
            &format!("settle-{jid}"),
            Some(oid),
            kind,
            st(&a, "name"),
            -cap,
            -price,
        )
        .await?;
    }
    q("UPDATE jobs SET state=?,instance_id=?,step=?,updated=? WHERE id=?")
        .bind(if success { "done" } else { "released" })
        .bind(success.then_some(rid))
        .bind(kind)
        .bind(now())
        .bind(jid)
        .execute(&mut **t)
        .await?;
    if q("UPDATE orders SET held=0,captured=?,released=?,state=? WHERE id=? AND held=? AND total=?")
        .bind(cap)
        .bind(price - cap)
        .bind(if !success {
            "已释放"
        } else if price == 0 {
            "已完成"
        } else {
            "已支付"
        })
        .bind(oid)
        .bind(price)
        .bind(price)
        .execute(&mut **t)
        .await?
        .rows_affected()
        != 1
    {
        return Err(conflict());
    }
    q("UPDATE invoices SET applied=?,cancelled=? WHERE order_id=?")
        .bind(cap)
        .bind(price - cap)
        .bind(oid)
        .execute(&mut **t)
        .await?;
    if price > 0 {
        coupons::finalize_in_tx(t, oid, success).await?;
        if success {
            promotion::on_job_reconciled(t, jid, oid, uid, price, num(&a, "listPrice"), price)
                .await?;
        }
    }
    messages::push_system_in_tx(
        t,
        uid,
        "order",
        if success {
            "主机交付完成"
        } else {
            "主机开通失败，订单已释放"
        },
        st(&a, "name"),
        oid,
    )
    .await?;
    audit(t, "system", kind, jid, "主机任务结算").await
}
pub(super) async fn deliver(t: &mut Tx<'_>, rid: &str) -> Result<()> {
    let r=q("SELECT a.job_id,a.uid,j.payload FROM host_allocations a JOIN jobs j ON j.id=a.job_id WHERE a.id=? AND a.state='creating' FOR UPDATE").bind(rid).fetch_one(&mut **t).await?;
    let a = parse(r.get(2))?;
    let uid = r.get::<&str, _>(1);
    let jid = r.get::<&str, _>(0);
    let ext = format!("native-{rid}");
    let i = json!({"id":rid,"externalId":ext,"merchant":"native","pid":a["_pid"],"type":"static","family":"static","offerId":a["offerId"],"name":a["name"],"spec":a["summary"],"period":a["period"],"created":now(),"expires":now()+term(&a)?,"status":"运行中","quantity":1,"capabilities":[],"policy":{"renew":true,"access":false,"traffic":false,"power":false}});
    q("INSERT INTO instances VALUES(?,?,?,?,?,NULL,?)")
        .bind(rid)
        .bind(uid)
        .bind(ext)
        .bind(jid)
        .bind(i.to_string())
        .bind(now())
        .execute(&mut **t)
        .await?;
    q("UPDATE host_allocations SET state='running' WHERE id=?")
        .bind(rid)
        .execute(&mut **t)
        .await?;
    settle(t, jid, rid, true).await
}
pub(super) async fn release(t: &mut Tx<'_>, rid: &str) -> Result<()> {
    let jid: String =
        scalar("SELECT job_id FROM host_allocations WHERE id=? AND state='creating' FOR UPDATE")
            .bind(rid)
            .fetch_one(&mut **t)
            .await?;
    q("UPDATE host_allocations SET state='released' WHERE id=?")
        .bind(rid)
        .execute(&mut **t)
        .await?;
    settle(t, &jid, rid, false).await
}
pub(super) async fn applied(t: &mut Tx<'_>, rid: &str, op: &str, rev: i64) -> Result<()> {
    if rev >= 0 {
        if op == "configure" {
            q("UPDATE host_allocations SET configured=? WHERE id=?")
                .bind(rev)
                .bind(rid)
                .execute(&mut **t)
                .await?;
            let d = hosting::desired(t, rid).await?;
            let r=q("SELECT a.state,a.admin_hold,i.body FROM host_allocations a JOIN instances i ON i.id=a.id WHERE a.id=?").bind(rid).fetch_one(&mut **t).await?;
            if d["paused"] == true && r.get::<&str, _>(0) == "running"
                || d["paused"] == false
                    && r.get::<&str, _>(0) == "suspended"
                    && r.get::<&str, _>(1).is_empty()
                    && num(&parse(r.get(2))?, "expires") > now()
            {
                return Ok(());
            }
        }
        hosting::node_applied(t, rid, rev).await?;
    }
    let (state, label) = match op {
        "suspend" => ("suspended", "已暂停"),
        "isolate" => ("isolated", "已隔离"),
        "resume" => ("running", "运行中"),
        "purge" => ("purged", "已删除"),
        "delete" => ("deleted", "已删除"),
        _ => return Ok(()),
    };
    let r=q("SELECT i.body,a.admin_hold,CAST(a.network_hold AS SIGNED),a.uid FROM host_allocations a JOIN instances i ON i.id=a.id WHERE a.id=? FOR UPDATE").bind(rid).fetch_one(&mut **t).await?;
    let mut i = parse(r.get(0))?;
    let hold = r.get::<&str, _>(1);
    i["status"] = json!(label);
    i["suspendReason"] = json!(if op == "resume" {
        ""
    } else if !hold.is_empty() {
        hold
    } else if r.get::<i64, _>(2) != 0 {
        "域名服务已暂停"
    } else {
        "租期已到"
    });
    if matches!(op, "delete" | "purge") {
        i["_lifecycle"] = json!("terminated");
        i["policy"]["renew"] = json!(false);
    }
    q("UPDATE instances SET body=?,updated=? WHERE id=?")
        .bind(i.to_string())
        .bind(now())
        .bind(rid)
        .execute(&mut **t)
        .await?;
    q("UPDATE host_allocations SET state=IF(state='deleting' AND ?='isolated','retiring',?),due=0 WHERE id=?").bind(state).bind(state).bind(rid).execute(&mut **t).await?;
    messages::push_system_in_tx(t, r.get(3), "order", label, st(&i, "name"), rid).await?;
    Ok(())
}
async fn restore(t: &mut Tx<'_>, rid: &str) -> Result<()> {
    if q("SELECT id FROM host_allocations WHERE id=? AND state IN ('isolated','suspended') AND admin_hold='' AND network_hold=0 FOR UPDATE").bind(rid).fetch_optional(&mut **t).await?.is_some()&&!node::busy(t,rid).await?{
        node::queue(t,rid,"resume",json!({}),-1).await?
    }
    Ok(())
}
pub async fn action(t: &mut Tx<'_>, uid: &str, v: &V, admin: bool) -> Result<V> {
    let rid = field(v, "id", 40)?;
    let op = field(v, "op", 16)?;
    if admin && op == "cancelCleanup" {
        let reason = field(v, "reason", 180)?;
        q("SELECT id FROM host_allocations WHERE id=? AND state IN ('retiring','attention','purging') FOR UPDATE").bind(rid).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
        q("DELETE FROM host_tasks WHERE host_id=? AND op='purge' AND state='ready'")
            .bind(rid)
            .execute(&mut **t)
            .await?;
        if node::busy(t, rid).await? {
            return Err(bad("清盘指令已发出，不能取消"));
        }
        hosting::cancel_retire(t, rid).await?;
        q("UPDATE host_allocations SET state='isolated',retire_since=0,warned=0,due=?,admin_hold='管理员取消清理' WHERE id=?").bind(now()+60000).bind(rid).execute(&mut **t).await?;
        audit(t, uid, "取消主机清理", rid, reason).await?;
        return Ok(json!({"id":rid}));
    }
    let r=q("SELECT i.body,a.state,a.snapshot,CAST(a.network_hold AS SIGNED) FROM host_allocations a JOIN instances i ON i.id=a.id WHERE a.id=? AND (? OR a.uid=?) AND i.pending IS NULL AND a.state IN ('running','suspended','isolated') FOR UPDATE").bind(rid).bind(admin).bind(uid).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    if node::busy(t, rid).await? {
        return Err(conflict());
    }
    let mut i = parse(r.get(0))?;
    let mut body = json!({});
    if admin {
        let reason = field(v, "reason", 180)?;
        match op {
            "extend" => {
                i["expires"] =
                    json!(now().max(num(&i, "expires")) + int(v, "days", 1, 3650)? * DAY);
                q("UPDATE instances SET body=?,updated=? WHERE id=?")
                    .bind(i.to_string())
                    .bind(now())
                    .bind(rid)
                    .execute(&mut **t)
                    .await?;
                q("UPDATE host_allocations SET warned=0,reminded=0,due=0 WHERE id=?")
                    .bind(rid)
                    .execute(&mut **t)
                    .await?;
                restore(t, rid).await?;
            }
            "resume"
                if num(&i, "expires") > now()
                    && r.get::<i64, _>(3) == 0
                    && r.get::<&str, _>(1) != "running" =>
            {
                q("UPDATE host_allocations SET admin_hold='' WHERE id=?")
                    .bind(rid)
                    .execute(&mut **t)
                    .await?;
            }
            "delete" => {
                if v["confirm"] != rid {
                    return Err(conflict());
                }
                let isolated = r.get::<&str, _>(1) == "isolated";
                q("UPDATE host_allocations SET admin_hold=?,retire_since=?,state=?,due=0 WHERE id=?").bind(reason).bind(now()).bind(if isolated{"retiring"}else{"deleting"}).bind(rid).execute(&mut **t).await?;
                if !isolated {
                    node::queue(t, rid, "isolate", json!({}), -1).await?
                }
            }
            "suspend" if r.get::<&str, _>(1) == "running" => {
                q("UPDATE host_allocations SET admin_hold=? WHERE id=?")
                    .bind(reason)
                    .bind(rid)
                    .execute(&mut **t)
                    .await?;
            }
            _ => return Err(bad("请检查主机状态、到期时间和网络限制")),
        }
        audit(t, uid, op, rid, reason).await?;
    } else {
        if r.get::<&str, _>(1) != "running" || num(&i, "expires") <= now() {
            return Err(conflict());
        }
        match op {
            "rollback" => {}
            "upload" | "publish" | "part" => {
                if op == "upload" || op == "part" && !v["name"].is_null() {
                    let name = field(v, "name", 240)?;
                    if name.contains(['\\', ':'])
                        || name.chars().any(char::is_control)
                        || name.split('/').any(|p| matches!(p, "" | "." | ".."))
                    {
                        return Err(bad("请使用站内相对路径"));
                    }
                    body["name"] = json!(name);
                }
                let data = STANDARD
                    .decode(st(v, "data"))
                    .map_err(|_| bad("文件编码错误"))?;
                if data.is_empty()
                    || data.len() > 11 * 1024 * 1024
                    || data.len() as i64 > num(&parse(r.get(2))?["spec"], "disk_bytes")
                    || op == "publish" && !data.starts_with(b"PK\x03\x04")
                {
                    return Err(bad("请核对文件大小或 ZIP 格式"));
                }
                body["data"] = v["data"].clone();
                if op == "part" {
                    let total = int(
                        v,
                        "fileSize",
                        1,
                        num(&parse(r.get(2))?["spec"], "disk_bytes"),
                    )?;
                    let offset = int(v, "offset", 0, total - 1)?;
                    if data.len() > 8388608 || offset + data.len() as i64 > total {
                        return Err(bad("分片大小无效"));
                    }
                    for (key, n) in [("upload", 32), ("sha256", 64)] {
                        if st(v, key).len() != n
                            || !st(v, key).bytes().all(|b| b.is_ascii_hexdigit())
                        {
                            return Err(conflict());
                        }
                        body[key] = v[key].clone();
                    }
                    body["offset"] = json!(offset);
                    body["total"] = json!(total);
                } else {
                    body["sha256"] = json!(hash(&data));
                }
            }
            _ => return Err(missing()),
        }
        audit(t, uid, op, rid, "站点版本").await?;
    }
    if !matches!(op, "extend" | "delete") {
        node::queue(t, rid, op, body, -1).await?
    }
    Ok(json!({"id":rid}))
}
async fn lifecycle_step(s: &App, rid: &str) -> Result<()> {
    let mut t = s.db.begin().await?;
    let Some(r)=q("SELECT a.uid,a.state,a.snapshot,a.warned,a.reminded,i.body,i.pending,a.admin_hold FROM host_allocations a JOIN instances i ON i.id=a.id WHERE a.id=? AND a.state IN ('running','suspended','isolated') AND a.due<=? FOR UPDATE").bind(rid).bind(now()).fetch_optional(&mut *t).await?else{return Ok(())};
    let uid = r.get::<&str, _>(0);
    let state = r.get::<&str, _>(1);
    let o = parse(r.get(2))?;
    let p = &o["expiry"];
    let i = parse(r.get(5))?;
    let e = num(&i, "expires");
    let at = now();
    q("UPDATE host_allocations SET due=? WHERE id=?")
        .bind(at + 60000)
        .bind(rid)
        .execute(&mut *t)
        .await?;
    if r.get::<Option<String>, _>(6).is_some() || node::busy(&mut t, rid).await? {
        t.commit().await?;
        return Ok(());
    }
    if at >= e
        && at < e + num(p, "purge") * DAY
        && r.get::<&str, _>(7).is_empty()
        && (o["renew"] == "auto"
            || (o["renew"] == "freeManual" && num(&o["prices"], st(&i, "period")) > 0))
    {
        // A failed renewal must leave neither a pending order nor an unpaid hold.
        // Leave the expiry policy in force when the wallet has insufficient funds.
        use sqlx::Acquire;
        let mut savepoint = t.begin().await?;
        let auto = async {
            site_ops::check_maintenance_in_tx(&mut savepoint).await?;
            site_ops::restriction_in_tx(&mut savepoint, uid, "order").await?;
            let a = quote(&mut savepoint, uid, &json!({"instanceId":rid})).await?;
            let order = sales::order(&mut savepoint, s, uid, &a).await?;
            if num(&order, "total") > 0 {
                sales::change(&mut savepoint, s, uid, st(&order, "id"), true).await?;
            }
            Result::<()>::Ok(())
        }
        .await;
        if auto.is_ok() {
            savepoint.commit().await?;
            t.commit().await?;
            return Ok(());
        }
        savepoint.rollback().await?;
    }
    if at >= e - num(p, "remind") * DAY && r.get::<i64, _>(4) != e {
        lifecycle::native_notice(&mut t, rid, e, "到期提醒").await?;
        q("UPDATE host_allocations SET reminded=? WHERE id=?")
            .bind(e)
            .bind(rid)
            .execute(&mut *t)
            .await?;
    }
    let cleanup = e + num(p, "purge") * DAY;
    if at >= cleanup - DAY && r.get::<i64, _>(3) == 0 {
        lifecycle::native_notice(&mut t, rid, e, "主机即将清理，请及时续期或备份").await?;
        q("UPDATE host_allocations SET warned=? WHERE id=?")
            .bind(at)
            .bind(rid)
            .execute(&mut *t)
            .await?;
    }
    if at >= cleanup
        && state == "isolated"
        && r.get::<i64, _>(3) > 0
        && at - r.get::<i64, _>(3) >= DAY
    {
        // Locking the instance and switching state together excludes later renewal orders.
        q("UPDATE host_allocations SET state='retiring',retire_since=?,due=0 WHERE id=?")
            .bind(at)
            .bind(rid)
            .execute(&mut *t)
            .await?;
    } else if at >= e + num(p, "isolate") * DAY && state != "isolated" {
        node::queue(&mut t, rid, "isolate", json!({}), -1).await?;
    } else if at >= e + num(p, "suspend") * DAY && state == "running" {
        node::queue(&mut t, rid, "suspend", json!({}), -1).await?;
    } else if at < e {
        restore(&mut t, rid).await?
    }
    t.commit().await?;
    Ok(())
}
async fn network(s: &App, rid: &str) -> Result<()> {
    let mut t = s.db.begin().await?;
    let Some(r)=q("SELECT a.state,a.admin_hold,i.body,a.configured FROM host_allocations a JOIN instances i ON i.id=a.id WHERE a.id=? AND a.state IN ('running','suspended','isolated') FOR UPDATE").bind(rid).fetch_optional(&mut *t).await?else{return Ok(())};
    if node::busy(&mut t, rid).await? {
        return Ok(());
    }
    let d = hosting::desired(&mut t, rid).await?;
    let paused = d["paused"] == true;
    q("UPDATE host_allocations SET network_hold=? WHERE id=?")
        .bind(paused)
        .bind(rid)
        .execute(&mut *t)
        .await?;
    let state = r.get::<&str, _>(0);
    let (op, body) = if r.get::<i64, _>(3) != num(&d, "revision") {
        ("configure", node::spec(&mut t, rid).await?)
    } else if paused && state == "running" {
        ("suspend", json!({}))
    } else if !paused
        && state == "suspended"
        && r.get::<&str, _>(1).is_empty()
        && num(&parse(r.get(2))?, "expires") > now()
    {
        ("resume", json!({}))
    } else {
        ("configure", node::spec(&mut t, rid).await?)
    };
    node::queue(&mut t, rid, op, body, num(&d, "revision")).await?;
    t.commit().await?;
    Ok(())
}
async fn retire_step(db: &Pool, rid: &str) -> Result<()> {
    let mut t = db.begin().await?;
    let Some(r)=q("SELECT a.retire_since,i.pending FROM host_allocations a JOIN instances i ON i.id=a.id WHERE a.id=? AND a.state IN ('retiring','attention') AND a.due<=? FOR UPDATE").bind(rid).bind(now()).fetch_optional(&mut *t).await?else{return Ok(())};
    if r.get::<Option<String>, _>(1).is_some() || node::busy(&mut t, rid).await? {
        return Err(conflict());
    }
    if hosting::retire(&mut t, rid).await? {
        q("UPDATE host_allocations SET state='purging' WHERE id=?")
            .bind(rid)
            .execute(&mut *t)
            .await?;
        node::queue(&mut t, rid, "purge", json!({}), -1).await?;
    } else if now() - r.get::<i64, _>(0) >= 900000 {
        attention(&mut t, rid).await?;
    } else {
        q("UPDATE host_allocations SET due=? WHERE id=?")
            .bind(now() + 60000)
            .bind(rid)
            .execute(&mut *t)
            .await?;
    }
    t.commit().await?;
    Ok(())
}
async fn attention(t: &mut Tx<'_>, rid: &str) -> Result<()> {
    let changed =
        q("UPDATE host_allocations SET state='attention',due=? WHERE id=? AND state='retiring'")
            .bind(now() + 300000)
            .bind(rid)
            .execute(&mut **t)
            .await?;
    if changed.rows_affected() == 1 {
        alert(t, rid, "主机撤站待核对，已保留文件和容量").await?
    } else {
        q("UPDATE host_allocations SET due=? WHERE id=? AND state='attention'")
            .bind(now() + 300000)
            .bind(rid)
            .execute(&mut **t)
            .await?;
    }
    Ok(())
}
pub(super) async fn alert(t: &mut Tx<'_>, key: &str, msg: &str) -> Result<()> {
    for admin in scalar::<_, String>("SELECT id FROM users WHERE role_code='admin'")
        .fetch_all(&mut **t)
        .await?
    {
        messages::push_system_in_tx(t, &admin, "system", msg, key, key).await?;
    }
    audit(t, "system", msg, key, "自营主机").await
}
pub async fn tick(s: &App) -> Result<()> {
    let mut t = s.db.begin().await?;
    for key in scalar::<_, String>(
        "SELECT id FROM host_nodes WHERE seen>0 AND seen<=? AND enabled=1 AND alerted=0 FOR UPDATE",
    )
    .bind(now() - 15000)
    .fetch_all(&mut *t)
    .await?
    {
        alert(&mut t, &key, "主机节点离线，已停止调度").await?;
        q("UPDATE host_nodes SET alerted=1 WHERE id=?")
            .bind(key)
            .execute(&mut *t)
            .await?;
    }
    t.commit().await?;
    let mut failed = false;
    for rid in scalar::<_,String>("SELECT id FROM host_allocations WHERE state IN ('running','suspended','isolated') AND due<=? ORDER BY due,id LIMIT 100").bind(now()).fetch_all(&s.db).await?{
        if lifecycle_step(s,&rid).await.is_err(){failed=true}
    }
    for rid in scalar::<_,String>("SELECT id FROM host_allocations WHERE state IN ('retiring','attention') AND due<=? ORDER BY due,id LIMIT 100").bind(now()).fetch_all(&s.db).await?{
        if retire_step(&s.db,&rid).await.is_err(){let mut t=s.db.begin().await?;attention(&mut t,&rid).await?;t.commit().await?;failed=true}
    }
    for rid in hosting::pending_batch(&s.db).await? {
        if network(s, &rid).await.is_err() {
            failed = true
        }
    }
    if failed {
        return Err(conflict());
    }
    Ok(())
}
