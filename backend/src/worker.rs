use super::*;
struct Job {
    jid: String,
    oid: String,
    uid: String,
    gen: i64,
    unit: i64,
    price: i64,
    cost: i64,
    line: V,
    step: String,
    proof: V,
}
impl Job {
    fn renew(&self) -> bool {
        !self.line["instanceId"].is_null()
    }
    fn reference(&self) -> V {
        json!({"created":self.proof["created"],"unit":self.unit,"ref":self.jid,"position":self.proof["position"],"uid":self.proof["uid"],"verifiedHost":self.proof["verifiedHost"],"invoiceId":self.proof["invoiceId"],"externalId":if self.renew(){&self.line["externalId"]}else{&self.proof["externalId"]},"orderId":self.proof["orderId"],"pid":self.line["_pid"],"period":self.line["period"],"cost":self.cost,"before":self.line["before"]})
    }
}
fn read_job(r: &MySqlRow) -> Result<Job> {
    Ok(Job {
        jid: r.get("id"),
        oid: r.get("order_id"),
        uid: r.get("uid"),
        gen: r.get::<i64, _>("generation"),
        unit: r.get("unit_no"),
        price: r.get("price"),
        cost: r.get("cost"),
        line: parse(r.get("payload"))?,
        step: r.get("step"),
        proof: parse(r.get("receipt"))?,
    })
}
async fn claim(db: &Pool, stop: &Stop) -> Result<Option<Job>> {
    let mut t = db.begin().await?;
    let Some(r)=q("SELECT * FROM jobs WHERE state IN ('ready','working') AND due<=? AND lease<=? ORDER BY due,id LIMIT 1 FOR UPDATE").bind(now()).bind(now()).fetch_optional(&mut *t).await? else{t.rollback().await?;return Ok(None)};
    if stopping(stop) {
        t.rollback().await?;
        return Ok(None);
    }
    let mut j = read_job(&r)?;
    j.gen += 1;
    if j.proof["created"].is_null() {
        j.proof["created"] = json!(r.get::<i64,_>("updated"));
    }
    q("UPDATE jobs SET state='working',generation=?,lease=?,attempts=attempts+1,updated=? WHERE id=?").bind(j.gen).bind(now()+90000).bind(now()).bind(&j.jid).execute(&mut *t).await?;
    q("UPDATE orders SET state='开通中' WHERE id=? AND state='已冻结'")
        .bind(&j.oid)
        .execute(&mut *t)
        .await?;
    if stopping(stop) {
        t.rollback().await?;
        return Ok(None);
    }
    t.commit().await?;
    Ok(Some(j))
}
async fn lock(t: &mut Tx<'_>, j: &Job) -> Result<()> {
    q("SELECT id FROM jobs WHERE id=? AND generation=? AND state='working' AND lease>? FOR UPDATE").bind(&j.jid).bind(j.gen).bind(now()).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
    Ok(())
}
// A sent step can only be resumed by querying a receipt, never by repeating the mutation.
async fn step(db: &Pool, j: &mut Job, next: &str) -> Result<()> {
    let mut t = db.begin().await?;
    lock(&mut t, j).await?;
    q("UPDATE jobs SET step=?,receipt=?,remote_invoice=?,lease=?,updated=? WHERE id=?")
        .bind(next)
        .bind(j.proof.to_string())
        .bind(j.proof["invoiceId"].as_str())
        .bind(now() + 90000)
        .bind(now())
        .bind(&j.jid)
        .execute(&mut *t)
        .await?;
    audit(
        &mut t,
        "worker",
        next,
        &j.jid,
        &format!("{} / {}", j.gen, st(&j.proof, "invoiceId")),
    )
    .await?;
    t.commit().await?;
    j.step = next.into();
    Ok(())
}
async fn uncertain(db: &Pool, j: &Job, why: &str) -> Result<()> {
    let mut t = db.begin().await?;
    lock(&mut t, j).await?;
    // Both positions resume with a read only. Never replay a supplier mutation.
    let attempts = num(&j.proof, "rechecks");
    if matches!(j.step.as_str(), "付款待确认" | "核实交付") && (0..5).contains(&attempts) {
        let mut receipt = j.proof.clone();
        receipt["rechecks"] = json!(attempts + 1);
        let wait = if cfg!(feature = "lab") {
            200
        } else {
            (4000_i64 << attempts) + i64::from(rand::random::<u16>() % 1800)
        };
        q("UPDATE jobs SET state='ready',receipt=?,lease=0,due=?,updated=?,err=? WHERE id=?")
            .bind(receipt.to_string())
            .bind(now() + wait)
            .bind(now())
            .bind("等候上游确认，将自动复查")
            .bind(&j.jid)
            .execute(&mut *t)
            .await?;
        audit(&mut t, "worker", "延后查证", &j.jid, &j.step).await?;
        t.commit().await?;
        return Ok(());
    }
    if j.proof["lookupCreate"].is_object() {
        q("UPDATE jobs SET payload=?,receipt=? WHERE id=?")
            .bind(j.line.to_string()).bind(j.proof.to_string()).bind(&j.jid)
            .execute(&mut *t).await?;
    }
    let why = if j.proof["needs_manual_verify"] == true {
        "发现疑似上游匹配候选，为防跨客户误交付已转人工核对确认，请核实后通过「补录上游单号」处理"
    } else { why };
    q("UPDATE jobs SET state='review',err=?,lease=0,updated=? WHERE id=?")
        .bind(why)
        .bind(now())
        .bind(&j.jid)
        .execute(&mut *t)
        .await?;
    q("UPDATE orders SET state='核对中' WHERE id=?")
        .bind(&j.oid)
        .execute(&mut *t)
        .await?;
    audit(&mut t, "worker", "待核对", &j.jid, why).await?;
    t.commit().await?;
    Ok(())
}
fn manual_capabilities(line: &V, external: &str) -> V {
    let mut caps = vec!["renew"];
    if line["_merchant"] == rain::MERCHANT
        && matches!(st(line,"family"), "rcs" | "rbm")
        && external.parse::<i64>().is_ok_and(|n| n > 0)
        && st(line,"_pid").strip_prefix(&format!("ry.{}.",st(line,"family")))
            .is_some_and(|pid| pid.parse::<i64>().is_ok_and(|n| n > 0)) {
        caps.push("power");
    }
    json!(caps)
}

async fn deliver(t: &mut Tx<'_>, j: &Job, h: &V) -> Result<String> {
    let a = &j.line;
    let external = field(h, "externalId", 80)?;
    let expires = num(h, "expires");
    let metadata_pending = !j.renew() && j.proof["adminDelivery"] == true && h["expires"].is_null();
    if (!metadata_pending && (expires <= num(a, "before") || expires <= 0))
        || st(h, "status").is_empty()
        || h["pid"] != a["_pid"]
        || h["period"] != a["period"]
    {
        return Err(conflict());
    }
    let when = now();
    let mut obj = if j.renew() {
        let old = parse(
            scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending=? FOR UPDATE")
                .bind(st(a, "instanceId"))
                .bind(&j.uid)
                .bind(&j.oid)
                .fetch_one(&mut **t)
                .await?,
        )?;
        if old["externalId"] != external
            || old["merchant"] != a["_merchant"]
            || old["policy"]["renew"] == false
            || (old["merchant"] == rain::MERCHANT && !rain::renewable(&old,a))
            || (old["expires"] != a["before"] && old["expires"] != h["expires"])
        {
            return Err(conflict());
        }
        old
    } else {
        if !matches!(st(h, "status"), "已激活" | "运行中") || (st(h, "ip").is_empty() && j.proof["adminDelivery"] != true) {
            return Err(conflict());
        }
        let family = a["family"].as_str().filter(|k| !k.is_empty()).unwrap_or("rcs");
        json!({"id":id("I"),"externalId":external,"merchant":a["_merchant"],"pid":a["_pid"],"type":family,"family":family,"ipCount":a["ipCount"],"offerId":a["offerId"],"name":a["name"],"region":a["region"],"spec":a["summary"],"image":a["image"],"created":when,"options":a["options"],"quantity":1,"auto":false})
    };
    if metadata_pending || (!j.renew() && st(h,"ip").is_empty()) {
        obj["metadataPending"] = json!(true);
    }
    if !j.renew() {
        if a["_alias"].is_string() {
            obj["_alias"] = a["_alias"].clone();
        }
        if num(a, "trafficPackAmount") > 0 {
            obj["initialTrafficGB"] = a["trafficPackGB"].clone();
        }
    }
    if !j.renew() && num(a, "dataDiskAmount") > 0 {
        obj["dataDisks"] = a["dataDisks"].clone();
        obj["dataDiskSummary"] = a["dataDiskSummary"].clone();
        obj["spec"] = json!(format!(
            "{} · 数据盘 {}",
            st(a, "summary"),
            st(a, "dataDiskSummary")
        ));
    }
    // Only lifecycle may resume a locally suspended service.
    if j.renew() && (a["_merchant"] == rain::MERCHANT || !st(&obj,"suspendReason").is_empty()
        || !matches!(st(&obj,"_lifecycle"),"" | "active")) {
        obj["expires"] = json!(expires);
        obj["period"] = a["period"].clone();
    } else {
        merge(&mut obj, h);
    }
    if j.renew() && obj["status"] == "已暂停" && st(&obj,"suspendReason").is_empty()
        && matches!(st(&obj,"_lifecycle"),"" | "active") && a["_merchant"] != rain::MERCHANT {
        obj["status"] = json!("续费已确认，恢复处理中")
    }
    let rid = st(&obj, "id").to_owned();
    if j.renew() {
        q("UPDATE instances SET body=?,pending=NULL,updated=? WHERE id=?")
            .bind(obj.to_string())
            .bind(when)
            .bind(&rid)
            .execute(&mut **t)
            .await?;
    } else {
        q("INSERT INTO instances VALUES(?,?,?,?,?,NULL,?)")
            .bind(&rid)
            .bind(&j.uid)
            .bind(external)
            .bind(&j.jid)
            .bind(obj.to_string())
            .bind(when)
            .execute(&mut **t)
            .await?;
    }
    Ok(rid)
}
fn check_customer_operation(o: &V) -> Result<()> {
    if !st(o, "suspendReason").is_empty()
        || matches!(st(o, "_lifecycle"), "suspended" | "terminated" | "cancelled" | "reclaim_review")
    {
        return Err(fail(403, "FORBIDDEN", "实例已暂停或终止，无法访问凭据或执行电源操作"));
    }
    Ok(())
}

fn merge(instance: &mut V, h: &V) {
    let protected = check_customer_operation(instance).is_err();
    for k in [
        "ip",
        "hostUser",
        "image",
        "status",
        "powerStatus",
        "capabilities",
        "period",
        "expires",
    ] {
        if protected && matches!(k, "status" | "capabilities") {
            continue;
        }
        if !h[k].is_null() {
            instance[k] = h[k].clone()
        }
    }
    instance["syncedAt"] = json!(now());
}
async fn finish(db: &Pool, j: &Job, host: Option<V>, reason: &str) -> Result<()> {
    let mut t = db.begin().await?;
    lock(&mut t, j).await?;
    reconcile(&mut t, j, host, reason, "worker").await?;
    t.commit().await?;
    Ok(())
}

pub async fn manual(t: &mut Tx<'_>, actor: &str, jid: &str, v: &V) -> Result<V> {
    let r = q("SELECT * FROM jobs WHERE id=? AND state='manual' FOR UPDATE")
        .bind(jid)
        .fetch_optional(&mut **t)
        .await?
        .ok_or_else(conflict)?;
    let mut j = read_job(&r)?;
    if j.uid == actor || !checkout::supported(&j.line) || j.jid != jid {
        return Err(conflict());
    }
    let reason = field(v, "reason", 200)?;
    let host = match st(v, "decision") {
        "release" => None,
        "deliver" => {
            pricing::guard_job(t, &j.line, j.cost, j.price).await?;
            let expires = num(v, "expires");
            let external = field(v, "externalId", 60)?;
            let address = if j.renew() { "" } else { field(v, "address", 160)? };
            let receipt = field(v, "reference", 80)?;
            if expires <= now()
                || expires > now() + 10 * 366 * 86_400_000i64
                || external
                    .parse::<u64>()
                    .ok()
                    .filter(|x| *x > 0)
                    .map(|x| x.to_string())
                    .as_deref()
                    != Some(external)
            {
                return Err(bad("请填写有效实例编号和到期日期"));
            }
            let disks = num(&j.line, "dataDiskAmount") > 0;
            if disks && v["disksDelivered"] != true {
                return Err(bad("请核实此实例已挂载订单内的全部数据盘"));
            }
            let traffic = num(&j.line, "trafficPackAmount") > 0;
            if traffic && v["trafficDelivered"] != true {
                return Err(bad("请核实此实例的加购流量包已经到账"));
            }
            j.proof = json!({"paid":true,"trafficDelivered":traffic,"invoiceId":receipt,"actor":actor,"manual":true,"disksDelivered":disks});
            q("UPDATE jobs SET remote_invoice=?,receipt=? WHERE id=?")
                .bind(receipt)
                .bind(j.proof.to_string())
                .bind(jid)
                .execute(&mut **t)
                .await?;
            Some(
                json!({"externalId":external,"pid":j.line["_pid"],"period":j.line["period"],
                "status":"已激活","ip":address,"expires":expires,"capabilities":manual_capabilities(&j.line,external)}),
            )
        }
        _ => return Err(bad("请选择开通或释放")),
    };
    reconcile(t, &j, host, reason, actor).await?;
    Ok(json!({"id":jid}))
}

async fn reconcile(
    t: &mut Tx<'_>,
    j: &Job,
    host: Option<V>,
    reason: &str,
    actor: &str,
) -> Result<()> {
    let r = q("SELECT held,captured,released,total FROM orders WHERE id=? AND uid=? FOR UPDATE")
        .bind(&j.oid)
        .bind(&j.uid)
        .fetch_one(&mut **t)
        .await?;
    let expires = host.as_ref().and_then(|h| h["expires"].as_i64());
    let (rid, cap, rel, cost, state, kind) = if let Some(h) = host {
        if j.proof["paid"] != true || (st(&j.proof, "invoiceId").is_empty() && j.proof["adminDelivery"] != true) {
            return Err(conflict());
        }
        (
            Some(deliver(t, j, &h).await?),
            j.price,
            0,
            j.cost,
            "done",
            if j.renew() { "续费" } else { "新购" },
        )
    } else {
        if j.renew() {
            q("UPDATE instances SET pending=NULL WHERE id=? AND pending=?")
                .bind(st(&j.line, "instanceId"))
                .bind(&j.oid)
                .execute(&mut **t)
                .await?;
        }
        (None, 0, j.price, 0, "released", "释放")
    };
    let held = r.get::<i64, _>(0) - j.price;
    let captured = r.get::<i64, _>(1) + cap;
    let released = r.get::<i64, _>(2) + rel;
    if held < 0 || held + captured + released != r.get::<i64, _>(3) {
        return Err(conflict());
    }
    sales::post(
        t,
        &j.uid,
        &format!("settle-{}", j.jid),
        Some(&j.oid),
        kind,
        st(&j.line, "name"),
        -cap,
        -j.price,
    )
    .await?;
    q("UPDATE jobs SET state=?,instance_id=?,step=?,err=?,updated=?,lease=0 WHERE id=?")
        .bind(state)
        .bind(&rid)
        .bind(kind)
        .bind(reason.chars().take(240).collect::<String>())
        .bind(now())
        .bind(&j.jid)
        .execute(&mut **t)
        .await?;
    let status = if held > 0 {
        let review: i64 = scalar("SELECT COUNT(*) FROM jobs WHERE order_id=? AND state='review'")
            .bind(&j.oid)
            .fetch_one(&mut **t)
            .await?;
        if review > 0 {
            "核对中"
        } else {
            "开通中"
        }
    } else if captured == 0 {
        "已释放"
    } else if released > 0 {
        "部分交付"
    } else {
        "已支付"
    };
    q("UPDATE orders SET held=?,captured=?,released=?,cost=cost+?,state=?,paid=IF(? > 0,COALESCE(paid,?),paid) WHERE id=?").bind(held).bind(captured).bind(released).bind(cost).bind(status).bind(cap).bind(now()).bind(&j.oid).execute(&mut **t).await?;
    q("UPDATE invoices SET applied=?,cancelled=? WHERE order_id=?")
        .bind(captured)
        .bind(released)
        .bind(&j.oid)
        .execute(&mut **t)
        .await?;
    // allocate guarantees a positive price for each job, so held=0 means all are terminal.
    if held == 0 {
        coupons::finalize_in_tx(t, &j.oid, captured > 0).await?;
    }
    if state == "done" {
        let rid = rid.as_deref().ok_or_else(conflict)?;
        let code = if j.renew() {
            crate::lifecycle::on_instance_renewed_in_tx(t, rid, &j.uid, expires.ok_or_else(conflict)?).await?;
            "order_renewed"
        } else {
            "order_delivered"
        };
        let email: String = scalar("SELECT email FROM users WHERE id=?")
            .bind(&j.uid).fetch_one(&mut **t).await?;
        let name = j.line["_alias"].as_str().unwrap_or_else(|| st(&j.line,"name"));
        let expires_at = expires.and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis)
            .map(|dt| dt.format("%Y-%m-%d %H:%M UTC").to_string()).unwrap_or_else(|| "待确认".into());
        crate::notify::enqueue_event_in_tx(t, &format!("{code}:{}",j.jid), code, &j.uid, &email,
            &json!({"orderId":j.oid,"instanceId":rid,"instanceName":name,"expiresAt":expires_at,
                "amount":format!("{}.{:02}",j.price/100,j.price%100)})).await?;
        let list_price = j.line["listPrice"]
            .as_i64()
            .filter(|n| *n > 0)
            .or_else(|| j.line["listPriceFen"].as_i64().filter(|n| *n > 0))
            .unwrap_or(j.price);
        crate::promotion::on_job_reconciled(
            t, &j.jid, &j.oid, &j.uid, j.price, list_price, captured,
        )
        .await?;
    }
    if j.proof["adminRecovery"] == true {
        let title = if state == "done" {"订单已交付"} else {"订单冻结金额已退回"};
        messages::push_system_in_tx(t,&j.uid,"order",title,
            &format!("订单 {}，{}，金额 {}.{:02} 元",j.oid,title,j.price/100,j.price%100),&j.oid).await?;
    }
    audit(t, actor, kind, &j.jid, reason).await
}
#[cfg(feature = "lab")]
async fn supplier(s: &App, j: &Job, action: &str, _offer: &V) -> Result<V> {
    let db = &s.db;
    let name = st(&j.line, "name");
    let bill = format!("bill-{}", j.jid);
    let host = if j.renew() {
        st(&j.line, "externalId").to_string()
    } else {
        format!("host-{}", j.jid)
    };
    let evidence = json!({"invoiceId":bill,"externalId":host,"orderId":j.jid,"cost":j.cost});
    match action {
        "create" | "renew" => {
            q("INSERT INTO lab_calls(ref_id,op) VALUES(?,'create')")
                .bind(&j.jid)
                .execute(db)
                .await?;
            if name == "lost-create" || name == "unresolved" {
                return Err(upstream());
            }
            Ok(evidence)
        }
        "lookup_create" => {
            if name == "unresolved" {
                return Err(upstream());
            }
            q("SELECT ref_id FROM lab_calls WHERE ref_id=? AND op='create'")
                .bind(&j.jid)
                .fetch_one(db)
                .await?;
            Ok(json!({"found":true,"invoiceId":bill,"hostId":host,"cost":j.cost,"orderId":j.jid,"paid":false,"status":"Unpaid"}))
        }
        "invoice" => {
            let n: i64 = scalar("SELECT COUNT(*) FROM lab_calls WHERE ref_id=? AND op='pay'")
                .bind(&j.jid)
                .fetch_one(db)
                .await?;
            Ok(json!({"paid":n==1,"invoiceId":bill,"cost":j.cost}))
        }
        "pay" => {
            q("INSERT INTO lab_calls(ref_id,op) VALUES(?,'pay')")
                .bind(&j.jid)
                .execute(db)
                .await?;
            if name == "lost-pay" {
                return Err(upstream());
            }
            Ok(json!({}))
        }
        "lookup" => Ok(
            json!({"externalId":host,"pid":j.line["_pid"],"period":j.line["period"],"ip":format!("192.0.2.{}",j.unit),"status":if name=="slow-resume"&&j.renew(){"已暂停"}else if name=="slow-host" && num(&j.proof,"rechecks")==0 || name=="never-ready" {"待审核"}else{"运行中"},"expires":num(&j.line,"before").max(now())+2592000000_i64,"capabilities":["start","stop","reboot","sync","renew","access"]}),
        ),
        _ => Err(upstream()),
    }
}
#[cfg(not(feature = "lab"))]
async fn supplier(s: &App, j: &Job, action: &str, offer: &V) -> Result<V> {
    let p = s.up.as_ref().ok_or_else(upstream)?;
    let mut input = j.reference();
    input["choice"] = j.line.clone();
    input["choice"]
        .as_object_mut()
        .ok_or_else(conflict)?
        .remove("_alias");
    input["choice"]["quantity"] = json!(1);
    input["config"] = offer.clone();
    remote::run(p, action, &input).await
}
// A search result is evidence only, even when it contains a single paid invoice.
fn record_lookup(j: &mut Job, found: &V) {
    let mut evidence = found.clone();
    if found["found"] == true && !found["candidates"].is_array() {
        evidence["candidates"] = json!([found]);
    }
    let review = found["ambiguous"] == true || found["incomplete"] == true
        || evidence["candidates"].as_array().is_some_and(|rows| !rows.is_empty());
    j.line["lookupCreate"] = evidence.clone();
    j.line["needs_manual_verify"] = json!(review);
    // The full list belongs in MEDIUMTEXT payload. Keep receipt bounded.
    j.proof["lookupCreate"] = json!({"ambiguous":found["ambiguous"],"incomplete":found["incomplete"],
        "count":evidence["candidates"].as_array().map_or(0, Vec::len)});
    j.proof["needs_manual_verify"] = json!(review);
    j.proof["readOnly"] = json!(true);
}

async fn execute(s: &App, j: &mut Job) -> Result<()> {
    // Serialize this merchant across rolling processes. Connection teardown releases the lock even on cancellation.
    #[cfg(not(feature = "lab"))]
    let _guard = {
        let mut conn = s.db.acquire().await?;
        conn.close_on_drop();
        let lock_name = format!("rustidc-{}", &s.merchant[..s.merchant.len().min(42)]);
        let got: i64 = scalar("SELECT CAST(GET_LOCK(?,4) AS SIGNED)")
            .bind(lock_name)
            .fetch_one(&mut *conn)
            .await?;
        if got != 1 {
            q("UPDATE jobs SET lease=0,due=? WHERE id=? AND generation=? AND state='working'")
                .bind(now() + 2500)
                .bind(&j.jid)
                .bind(j.gen)
                .execute(&s.db)
                .await?;
            return Ok(());
        }
        conn
    };

    if j.line["_merchant"] == rain::MERCHANT || j.line["_merchant"] != s.merchant {
        return Err(conflict());
    }
    // A delisted offer must not block read-only receipt checks.
    let offer = if j.proof["readOnly"] == true {
        V::Null
    } else {
        market::fetch(s, st(&j.line, "offerId")).await?
    };
    #[cfg(not(feature = "lab"))]
    if j.proof["adminRecovery"] == true && j.proof["uid"].is_null() {
        j.proof["uid"] = json!(remote::merchant_id(s.up.as_ref().ok_or_else(upstream)?).await?);
    }
    let db = &s.db;
    if j.step == "待采购" {
        if j.proof["readOnly"] == true { return Err(conflict()); }
        let mut choice = j.line.clone();
        choice
            .as_object_mut()
            .ok_or_else(conflict)?
            .remove("_alias");
        choice["quantity"] = json!(1);
        let can = s.procurement.allows(&j.uid, &j.oid)
            && s.limit >= j.cost
            && (j.cost <= j.price
                || pricing::verify_runtime_loss_consent(
                    db,
                    pricing::supplier(&offer),
                    Some(st(&j.line, "offerId")),
                    j.cost,
                    j.price,
                )
                .await?)
            && j.line["version"] == offer["version"];
        #[cfg(feature = "lab")]
        let can = can && !(choice["name"] == "partial" && j.unit == 2);
        if !can
            || !matches!(market::wholesale(s,&offer,&choice,j.renew()).await,Ok((c,f)) if c+f==j.cost)
        {
            return finish(db, j, None, "发起前检查未通过，已释放预留").await;
        }
        #[cfg(not(feature = "lab"))]
        {
            let result = remote::preflight(s.up.as_ref().ok_or_else(upstream)?, j.cost).await;
            match result {
                Ok(meta) if meta["empty"] == true => {
                    j.proof["uid"] = meta["uid"].clone();
                }
                _ => return finish(db, j, None, "发起前余额、商户或购物车未通过校验").await,
            }
        }
        j.proof["created"] = json!(now());
        step(db, j, "创建待确认").await?;
        let action = if j.renew() { "renew" } else { "create" };
        if let Ok(receipt) = supplier(s, j, action, &offer).await {
            j.proof
                .as_object_mut()
                .unwrap()
                .extend(receipt.as_object().ok_or_else(conflict)?.clone());
            #[cfg(not(feature = "lab"))]
            if !j.renew() {
                step(db, j, "结算待确认").await?;
                let bill = supplier(s, j, "settle", &offer).await?;
                j.proof
                    .as_object_mut()
                    .unwrap()
                    .extend(bill.as_object().ok_or_else(conflict)?.clone());
            }
        }
    }
    if j.step == "创建待确认" || j.step == "结算待确认" {
        if j.proof["invoiceId"].is_null() {
            let found = supplier(s, j, "lookup_create", &offer).await?;
            record_lookup(j, &found);
            return uncertain(db,j,"上游查单未匹配，禁止重复发送").await;
        }
        if st(&j.proof, "invoiceId").is_empty() || num(&j.proof, "cost") != j.cost {
            return Err(conflict());
        }
        let next = if j.proof["readOnly"] == true { "付款待确认" } else { "已创建" };
        step(db, j, next).await?;
    }
    if j.step == "已创建" {
        let bill = supplier(s, j, "invoice", &offer).await?;
        if bill["invoiceId"] != j.proof["invoiceId"] || num(&bill, "cost") != j.cost {
            return Err(conflict());
        }
        j.proof
            .as_object_mut()
            .unwrap()
            .extend(bill.as_object().ok_or_else(conflict)?.clone());
        if bill["paid"] == false {
            if !s.procurement.allows(&j.uid, &j.oid)
                || j.cost > s.limit
                || j.proof["readOnly"] == true
                || (j.cost > j.price
                    && !pricing::verify_runtime_loss_consent(
                        db,
                        pricing::supplier(&offer),
                        Some(st(&j.line, "offerId")),
                        j.cost,
                        j.price,
                    )
                    .await?)
            {
                return Err(conflict());
            }
            j.proof["payAttempted"] = json!(true);
            step(db, j, "付款待确认").await?;
            if supplier(s, j, "pay", &offer).await.is_err() {
                record_error("payment response unavailable, checking receipt");
            }
        }
    }
    if j.step == "付款待确认" || j.step == "已创建" {
        let bill = supplier(s, j, "invoice", &offer).await?;
        if bill["paid"] != true
            || bill["invoiceId"] != j.proof["invoiceId"]
            || num(&bill, "cost") != j.cost
        {
            return Err(conflict());
        }
        j.proof
            .as_object_mut()
            .unwrap()
            .extend(bill.as_object().ok_or_else(conflict)?.clone());
        j.proof["paid"] = json!(true);
        step(db, j, "核实交付").await?;
    }
    if j.step != "核实交付" {
        return Err(conflict());
    }
    let host = supplier(s, j, "lookup", &offer).await?;
    if (!j.proof["externalId"].is_null() && host["externalId"] != j.proof["externalId"])
        || (j.renew() && host["externalId"] != j.line["externalId"]) {
        return Err(conflict());
    }
    finish(db, j, Some(host), "").await
}
fn evidence(v: &V, min: usize) -> Result<&str> {
    let note = field(v,"evidenceNote",300)?;
    if note.chars().count() < min { return Err(bad("核对凭证说明过短")); }
    Ok(note)
}

async fn recovery_job(t: &mut Tx<'_>, actor: &str, jid: &str, release: bool) -> Result<Job> {
    let row = q("SELECT * FROM jobs WHERE id=? FOR UPDATE").bind(jid)
        .fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    let mut j = read_job(&row)?;
    let state: String = row.get("state");
    if j.jid != jid || j.uid == actor || j.price <= 0
        || !(matches!(state.as_str(),"review"|"manual"|"failed")
            || (!release && state == "frozen"))
    {
        return Err(conflict());
    }
    let created: i64 = scalar("SELECT created FROM orders WHERE id=? AND uid=? AND held>=? FOR UPDATE")
        .bind(&j.oid).bind(&j.uid).bind(j.price).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
    if j.proof["created"].is_null() { j.proof["created"] = json!(created); }
    j.proof["adminRecovery"] = json!(true);
    j.proof["actor"] = json!(actor);
    Ok(j)
}

fn binding(v: &V, key: &str) -> Result<Option<String>> {
    if v[key].is_null() || v[key] == "" { return Ok(None); }
    let value = v[key].as_u64().map(|n| n.to_string()).unwrap_or_else(||st(v,key).trim().to_owned());
    if value.is_empty() || value.len() > 80 || value.chars().any(char::is_control) {
        return Err(bad("上游编号无效"));
    }
    Ok(Some(value))
}

pub async fn admin_bind_upstream(s: &App, admin_uid: &str, jid: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s,admin_uid,v).await?;
    let note = evidence(v,2)?;
    let complete = v["completeDelivery"].as_bool().ok_or_else(||bad("请选择是否完成交付"))?;
    let invoice = binding(v,"upstreamInvoice")?;
    let host = binding(v,"upstreamHost")?;
    if (complete || invoice.is_none()) && host.is_none() {
        return Err(bad("请填写上游主机编号"));
    }
    let mut t = s.db.begin().await?;
    let mut j = recovery_job(&mut t,admin_uid,jid,false).await?;
    pricing::guard_job(&mut t,&j.line,j.cost,j.price).await?;
    if let Some(value) = invoice {
        j.proof["invoiceId"] = json!(value);
    }
    if let Some(value) = host {
        if j.renew() && j.line["externalId"] != value { return Err(conflict()); }
        j.proof["externalId"] = json!(value);
    }
    j.proof["upstreamInvoice"] = j.proof["invoiceId"].clone();
    j.proof["upstreamHost"] = j.proof["externalId"].clone();
    j.proof["readOnly"] = json!(true);
    j.proof["cost"] = json!(j.cost);
    j.proof["rechecks"] = json!(0);
    j.proof["lookupCreate"] = V::Null;
    j.proof["needs_manual_verify"] = json!(false);
    j.line["needs_manual_verify"] = json!(false);
    j.proof["orderId"] = V::Null;
    j.proof["verifiedHost"] = json!(false);
    if !complete && j.proof["paid"] == true {
        j.proof["priorPaid"] = json!(true);
    }
    j.proof["paid"] = json!(complete);
    j.proof["adminDelivery"] = json!(complete);
    if complete {
        for (amount,confirmed) in [("dataDiskAmount","disksDelivered"),("trafficPackAmount","trafficDelivered")] {
            if num(&j.line,amount)>0 {
                if v[confirmed] != true { return Err(bad("请核实订单内加购项目已交付")); }
                j.proof[confirmed] = json!(true);
            }
        }
    }
    j.line["upstreamInvoice"] = j.proof["invoiceId"].clone();
    j.line["upstreamHost"] = j.proof["externalId"].clone();
    j.line["evidenceNote"] = json!(note);
    let next = if j.proof["invoiceId"].is_null() {"创建待确认"} else {"付款待确认"};
    q("UPDATE jobs SET payload=?,receipt=?,remote_invoice=?,step=?,state='ready',lease=0,due=?,updated=?,err='' WHERE id=?")
        .bind(j.line.to_string()).bind(j.proof.to_string()).bind(j.proof["invoiceId"].as_str())
        .bind(next).bind(now()).bind(now()).bind(jid).execute(&mut *t).await?;
    audit(&mut t,admin_uid,"绑定上游凭据",jid,note).await?;
    if complete {
        let ip = st(v,"hostIp").trim();
        if !ip.is_empty() && ip.parse::<std::net::IpAddr>().is_err() { return Err(bad("主机 IP 无效")); }
        let user = st(v,"hostUser").trim();
        if user.len()>64 || user.chars().any(char::is_control) { return Err(bad("主机用户名无效")); }
        let mut delivery = json!({"externalId":j.proof["externalId"],"pid":j.line["_pid"],
            "period":j.line["period"],"status":"已激活","capabilities":manual_capabilities(&j.line,st(&j.proof,"externalId"))});
        if !ip.is_empty() { delivery["ip"] = json!(ip); }
        if !user.is_empty() { delivery["hostUser"] = json!(user); }
        if !v["expiresAt"].is_null() {
            let expires = num(v,"expiresAt");
            if expires <= now() || expires > now()+10*366*86_400_000i64 { return Err(bad("到期时间无效")); }
            delivery["expires"] = json!(expires);
        }
        reconcile(&mut t,&j,Some(delivery),note,admin_uid).await?;
    }
    t.commit().await?;
    Ok(json!({"id":jid,"state":if complete {"done"} else {"ready"},"readOnly":true}))
}

pub async fn admin_resolve_release(s: &App, admin_uid: &str, jid: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s,admin_uid,v).await?;
    let note = evidence(v,4)?;
    if v["confirmedNoUpstreamCharge"] != true { return Err(bad("请确认上游未扣款")); }
    let mut t = s.db.begin().await?;
    let j = recovery_job(&mut t,admin_uid,jid,true).await?;
    if j.proof["paid"] == true || j.proof["priorPaid"] == true { return Err(bad("已有上游付款凭据，不能按未扣款释放")); }
    let uncertain_pay = matches!(j.step.as_str(), "付款待确认" | "核实交付")
        || [&j.line, &j.proof].iter().any(|data|
            ["payAttempted","paymentAttempted","paymentUnknown","uncertainPay"].iter().any(|&k| data[k] == true));
    if uncertain_pay {
        evidence(v,8)?;
        audit(&mut t, admin_uid, "uncertain_pay_manual_release", jid, note).await?;
    }
    reconcile(&mut t,&j,None,note,admin_uid).await?;
    t.commit().await?;
    Ok(json!({"id":jid,"state":"released","released":j.price}))
}

pub async fn review(s: &App, actor: &str, jid: &str, v: &V) -> Result<V> {
    let reason = field(v, "reason", 240)?;
    let decision = field(v, "decision", 20)?;
    let mut t = s.db.begin().await?;
    let r =
        q("SELECT step,remote_invoice,receipt,payload,cost,price FROM jobs WHERE id=? AND state='review' FOR UPDATE")
            .bind(jid)
            .fetch_optional(&mut *t)
            .await?
            .ok_or_else(conflict)?;
    let supplied = st(v, "externalId").trim();
    if !supplied.is_empty() && r.get::<Option<String>, _>(1).as_deref() != Some(supplied) {
        return Err(bad("外部单号与已保存凭据不符"));
    }
    if !matches!(decision, "check" | "delivered") || r.get::<String, _>(0) == "待采购" {
        return Err(bad("尚无可证明无采购义务的回执，不能直接释放或补单"));
    }
    if decision == "delivered" {
        pricing::guard_job(&mut t, &parse(r.get(3))?, r.get(4), r.get(5)).await?;
    }
    let mut proof = parse(r.get(2))?;
    proof["readOnly"] = json!(true);
    q("UPDATE jobs SET state='ready',due=?,updated=?,err='',receipt=? WHERE id=?")
        .bind(now())
        .bind(now())
        .bind(proof.to_string())
        .bind(jid)
        .execute(&mut *t)
        .await?;
    audit(&mut t, actor, "申请查证", jid, reason).await?;
    t.commit().await?;
    Ok(json!({"message":"已重新排队核验，确认后自动结算"}))
}
pub async fn access(s: &App, uid: &str, rid: &str, v: &V) -> Result<V> {
    let o = views::instance(&s.db, uid, rid).await?;
    check_customer_operation(&o)?;
    auth::confirm_owner(s, uid, v).await?;
    if o["policy"]["access"] == false
        || o["merchant"] != s.merchant
        || !vals(&o["capabilities"])?.iter().any(|a| a == "access")
        || !matches!(st(&o, "status"), "已激活" | "运行中")
        || num(&o, "expires") <= now()
    {
        return Err(bad("当前状态无法获取连接信息，请先同步实例"));
    }
    let _slot = s.remote_slots.acquire().await?;
    #[cfg(not(feature = "lab"))]
    let credentials = remote::access(s.up.as_ref().ok_or_else(upstream)?, &o)
        .await
        .map_err(|_| upstream())?;
    #[cfg(feature = "lab")]
    let credentials = json!({"username":"lab-user","password":id("synthetic-")});
    let mut t = s.db.begin().await?;
    // Re-check the binding and lifecycle after the network round trip.
    let current:Option<String> = scalar("SELECT i.body FROM instances i JOIN jobs j ON i.source_job=j.id AND (j.uid=i.uid OR JSON_EXTRACT(i.body,'$._transferred')=true) AND j.instance_id=i.id AND j.state='done' WHERE i.uid=? AND i.id=? AND i.external_id=? AND i.pending IS NULL FOR UPDATE")
        .bind(uid).bind(rid).bind(st(&o,"externalId")).fetch_optional(&mut *t).await?;
    if current.as_deref() != Some(&o.to_string()) {
        return Err(conflict());
    }
    audit(&mut t, uid, "查看连接信息", rid, "本人密码复核").await?;
    t.commit().await?;
    Ok(credentials)
}
async fn observe(s: &App, o: &V, act: &str) -> Result<V> {
    if o["merchant"] == "ownedMofang" {
        return plugins::mofang::owned::observe(s, o, act).await;
    }
    if o["merchant"] != s.merchant || !vals(&o["capabilities"])?.iter().any(|a| a == act) {
        return Err(bad("该实例不支持此操作"));
    }
    #[cfg(feature = "lab")]
    {
        Ok(
            json!({"status":match act{"stop"=>"已关机","start"|"reboot"=>"运行中",_ if o["status"]=="续费已确认，恢复处理中"=>"运行中",_=>st(o,"status")}}),
        )
    }
    #[cfg(not(feature = "lab"))]
    {
        let p = s.up.as_ref().ok_or_else(upstream)?;
        if act != "sync" {
            remote::run(p, act, o).await.map_err(|_| upstream())?;
        }
        let mut h = remote::run(p, "instance", o)
            .await
            .map_err(|_| upstream())?;
        if h["status"] != "已删除" && vals(&o["capabilities"])?.iter().any(|a| a == "renew") {
            h["capabilities"]
                .as_array_mut()
                .ok_or_else(upstream)?
                .push(json!("renew"));
        }
        Ok(h)
    }
}
pub async fn action(s: &App, uid: &str, rid: &str, v: &V, key: &str) -> Result<V> {
    let act = field(v, "action", 16)?;
    if !matches!(act, "sync" | "start" | "stop" | "reboot") {
        return Err(bad("不支持此操作"));
    }
    let mut o = views::instance(&s.db, uid, rid).await?;
    check_customer_operation(&o)?;
    if act != "sync" && o["policy"]["power"] == false {
        return Err(bad("电源操作未开放"));
    }
    if o["merchant"] == rain::MERCHANT {
        return Err(bad("此实例请通过工单申请操作"));
    }
    let op = format!("A{}", &hash(format!("{uid}/{key}"))[..32]);
    let mut t = s.db.begin().await?;
    q("INSERT INTO operations VALUES(?,?,?,?,'处理中','',?) ON DUPLICATE KEY UPDATE id=id")
        .bind(&op)
        .bind(uid)
        .bind(rid)
        .bind(act)
        .bind(now())
        .execute(&mut *t)
        .await?;
    let r = q("SELECT instance_id,action_name,state,message FROM operations WHERE id=? FOR UPDATE")
        .bind(&op)
        .fetch_one(&mut *t)
        .await?;
    if r.get::<String, _>(0) != rid || r.get::<String, _>(1) != act {
        return Err(conflict());
    }
    if !r.get::<String, _>(3).is_empty() {
        return Ok(json!({"id":op}));
    }
    let previous: Option<String> =
        scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending IS NULL FOR UPDATE")
            .bind(rid)
            .bind(uid)
            .fetch_optional(&mut *t)
            .await?;
    if previous.as_deref() != Some(&o.to_string()) {
        return Err(conflict());
    }
    q("UPDATE operations SET message='已受理' WHERE id=?")
        .bind(&op)
        .execute(&mut *t)
        .await?;
    t.commit().await?;
    let result = observe(s, &o, act).await;
    let mut t = s.db.begin().await?;
    let mut ok = false;
    if let Ok(h) = &result {
        let prev = o.to_string();
        merge(&mut o, h);
        if num(&o, "expires") >= num(&parse(prev.clone())?, "expires") {
            ok=q("UPDATE instances SET body=?,updated=? WHERE id=? AND uid=? AND BINARY body=? AND pending IS NULL").bind(o.to_string()).bind(now()).bind(rid).bind(uid).bind(prev).execute(&mut *t).await?.rows_affected()==1;
        }
    }
    let msg = if ok {
        "状态已更新"
    } else {
        "状态未确认，请同步后核对"
    };
    q("UPDATE operations SET state=?,message=? WHERE id=?")
        .bind(if ok { "已完成" } else { "待核对" })
        .bind(msg)
        .bind(&op)
        .execute(&mut *t)
        .await?;
    audit(&mut t, uid, act, rid, msg).await?;
    t.commit().await?;
    result?;
    if !ok {
        return Err(conflict());
    }
    Ok(json!({"id":op}))
}
async fn maintain(s: &App) -> Result<()> {
    let mut t = s.db.begin().await?;
    exchange::expire(&mut t).await?;
    let sql = format!(
        "SELECT o.id FROM orders o WHERE o.state IN ('待支付','支付宝待付','待核款') AND o.expires<=?
         AND NOT {} LIMIT 50 FOR UPDATE", checkout::PENDING_PROOF
    );
    let ids = scalar::<_, String>(&sql)
    .bind(now())
    .fetch_all(&mut *t)
    .await?;
    for oid in ids {
        sales::cancel(&mut t, "system", &oid, "已过期").await?
    }
    q("DELETE FROM sessions WHERE expires<=? LIMIT 200")
        .bind(now())
        .execute(&mut *t)
        .await?;
    q("DELETE FROM session_meta WHERE NOT EXISTS
       (SELECT 1 FROM sessions s WHERE s.token=session_meta.session_id AND s.expires>?) LIMIT 200")
        .bind(now())
        .execute(&mut *t)
        .await?;
    q("UPDATE operations SET state='待核对',message='未收到确认，请同步状态' WHERE state='处理中' AND created<?").bind(now()-180000).execute(&mut *t).await?;
    t.commit().await?;
    Ok(())
}
use std::sync::{Mutex, MutexGuard, OnceLock};
type Stop = tokio::sync::watch::Receiver<bool>;

#[derive(Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkerTelemetry {
    started_at: i64,
    last_tick_at: i64,
    ticks_total: u64,
    jobs_processed: u64,
    jobs_failed: u64,
    last_sync_at: i64,
    last_sync_error: Option<&'static str>,
    last_maintenance_at: i64,
    in_flight_jobs: u64,
    shutting_down: bool,
}

fn telemetry() -> MutexGuard<'static, WorkerTelemetry> {
    static HEALTH: OnceLock<Mutex<WorkerTelemetry>> = OnceLock::new();
    HEALTH
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub fn in_flight_jobs() -> u64 {
    telemetry().in_flight_jobs
}

pub fn health_snapshot() -> V {
    json!(&*telemetry())
}

// Only fixed labels are exposed to the API. SQL, upstream responses and
// credentials must not end up in the snapshot.
fn record_error(message: &'static str) {
    telemetry().last_sync_error = Some(message);
    eprintln!("worker: {message}");
}

fn stopping(stop: &Stop) -> bool {
    if *stop.borrow() || stop.has_changed().is_err() {
        telemetry().shutting_down = true;
        true
    } else {
        false
    }
}

async fn wait_stop(mut stop: Stop) {
    while !stopping(&stop) {
        if stop.changed().await.is_err() {
            break;
        }
    }
    telemetry().shutting_down = true;
}

async fn sleep_or_stop(stop: &mut Stop, delay: Duration) -> bool {
    if stopping(stop) {
        return true;
    }
    tokio::select! {
        _=tokio::time::sleep(delay)=>stopping(stop),
        _=stop.changed()=>stopping(stop),
    }
}

#[cfg(not(feature = "lab"))]
async fn sync(s: &App, stop: &Stop) {
    let time = scalar::<_, i64>("SELECT updated FROM config_store WHERE item=?")
        .bind(s.catalog_key)
        .fetch_optional(&s.db)
        .await;
    match time {
        Ok(Some(ts)) if ts < now() - 3600000 && !stopping(stop) => {
            match market::sync(s, "system").await {
                Ok(_) => telemetry().last_sync_at = now(),
                Err(_) => record_error("catalog sync failed"),
            }
        }
        Err(_) => record_error("catalog timestamp unavailable"),
        _ => {}
    }
    if stopping(stop) {
        return;
    }
    // Blocked instances would otherwise occupy the oldest twelve slots forever.
    let rows = q("SELECT uid,id FROM instances WHERE updated<? AND pending IS NULL
        AND JSON_UNQUOTE(JSON_EXTRACT(body,'$.merchant'))<>'rainyun'
        AND COALESCE(JSON_UNQUOTE(JSON_EXTRACT(body,'$.suspendReason')),'')=''
        AND COALESCE(JSON_UNQUOTE(JSON_EXTRACT(body,'$._lifecycle')),'')
            NOT IN ('suspended','terminated','cancelled','reclaim_review')
        ORDER BY updated LIMIT 12")
        .bind(now()-600000).fetch_all(&s.db).await;
    let Ok(rows) = rows else {
        return record_error("instance sync queue unavailable");
    };
    for r in rows {
        if stopping(stop) {
            break;
        }
        match action(
            s,
            &r.get::<String, _>(0),
            &r.get::<String, _>(1),
            &json!({"action":"sync"}),
            &id("S"),
        )
        .await
        {
            Ok(_) => telemetry().last_sync_at = now(),
            Err(_) => record_error("instance sync failed"),
        }
    }
}

async fn scheduler(s: App, mut stop: Stop) {
    while !stopping(&stop) {
        tokio::select! {
            biased;
            _ = wait_stop(stop.clone()) => break,
            _ = crate::lifecycle::tick_scheduler(&s) => {}
        }
        if sleep_or_stop(&mut stop, Duration::from_secs(30)).await { break; }
    }
}

async fn periodic(s: App, mut stop: Stop) {
    while !sleep_or_stop(&mut stop, Duration::from_secs(30)).await {
        match maintain(&s).await {
            Ok(()) => telemetry().last_maintenance_at = now(),
            Err(_) => record_error("maintenance deferred"),
        }
        #[cfg(not(feature = "lab"))]
        if s.up.is_some() && !stopping(&stop) {
            sync(&s, &stop).await;
        }
    }
}

async fn process(s: &App, stop: &mut Stop) {
    let delay = Duration::from_millis(if cfg!(feature = "lab") { 150 } else { 1200 });
    while !stopping(stop) {
        {
            let mut health = telemetry();
            health.last_tick_at = now();
            health.ticks_total += 1;
        }
        #[cfg(feature = "lab")]
        if env::var_os("LAB_NO_CLAIM").is_some() {
            if sleep_or_stop(stop, delay).await {
                break;
            }
            continue;
        }
        match claim(&s.db, stop).await {
            Ok(Some(mut j)) => {
                // Never cancel an acquired job or an external mutation mid-flight.
                telemetry().in_flight_jobs += 1;
                let failed = execute(s, &mut j).await.is_err();
                if failed {
                    record_error("job execution requires verification");
                    if uncertain(&s.db, &j, "凭据或上游结果待核对，禁止重复发送")
                        .await
                        .is_err()
                    {
                        record_error("job verification could not be scheduled");
                    }
                }
                let mut health = telemetry();
                health.in_flight_jobs -= 1;
                health.jobs_processed += 1;
                if failed {
                    health.jobs_failed += 1;
                }
                continue;
            }
            Err(_) => record_error("queue unavailable"),
            Ok(None) => {}
        }
        if sleep_or_stop(stop, delay).await {
            break;
        }
    }
}

pub async fn run(s: App, mut stop: tokio::sync::watch::Receiver<bool>) {
    *telemetry() = WorkerTelemetry {
        started_at: now(),
        ..Default::default()
    };
    // The watcher marks shutdown immediately even when both loops are busy.
    tokio::join!(
        wait_stop(stop.clone()),
        scheduler(s.clone(), stop.clone()),
        periodic(s.clone(), stop.clone()),
        process(&s, &mut stop)
    );
    eprintln!("worker gracefully stopped");
}

#[cfg(test)]
mod health_tests {
    use super::*;
    #[test]
    fn violation_blocks_credentials_and_preserves_local_controls() {
        let mut o = json!({"suspendReason":"violation","status":"已暂停","capabilities":[]});
        assert_eq!(check_customer_operation(&o).unwrap_err().downcast::<Fault>().unwrap().0, 403);
        merge(&mut o, &json!({"status":"运行中","capabilities":["access","start"]}));
        assert_eq!(o["status"], "已暂停");
        assert_eq!(o["capabilities"], json!([]));
        for state in ["suspended", "terminated", "cancelled", "reclaim_review"] {
            assert!(check_customer_operation(&json!({"_lifecycle":state})).is_err());
        }
    }

    #[test]
    fn manual_rainyun_capabilities_require_a_managed_binding_for_power() {
        let mut line = json!({"_merchant":"rainyun","_pid":"ry.rbm.17","family":"rbm"});
        assert_eq!(manual_capabilities(&line,"7"),json!(["renew","power"]));
        assert_eq!(manual_capabilities(&line,""),json!(["renew"]));
        line["family"] = json!("ros");
        assert_eq!(manual_capabilities(&line,"7"),json!(["renew"]));
        line["_merchant"] = json!("manual");
        assert_eq!(manual_capabilities(&line,"7"),json!(["renew"]));
    }

    #[test]
    fn recovery_never_discards_owner_or_replays_uncertain_jobs() {
        let mut j = Job { jid:"J1".into(),oid:"O1".into(),uid:"U1".into(),gen:1,unit:1,
            price:1000,cost:990,line:json!({}),step:"创建待确认".into(),proof:json!({"uid":"17"}) };
        for ambiguous in [true,false] {
            record_lookup(&mut j,&json!({"found":false,"ambiguous":ambiguous}));
            assert_eq!(j.proof["readOnly"],true);
            assert_eq!(j.proof["lookupCreate"]["ambiguous"],ambiguous);
        }
        record_lookup(&mut j,&json!({"found":true,"invoiceId":"81","hostId":"42","cost":990,"paid":true}));
        assert_eq!(j.proof["uid"],"17");
        assert_eq!(j.line["lookupCreate"]["candidates"][0]["invoiceId"],"81");
        assert_eq!(j.line["needs_manual_verify"],true);
        for key in ["upstreamHost","upstreamInvoice","externalId","invoiceId","paid"] {
            assert!(j.proof[key].is_null());
        }
        assert_eq!(j.proof["readOnly"],true);
        assert!(evidence(&json!({"evidenceNote":"  短  "}),2).is_err());
    }

    #[tokio::test]
    async fn health_and_graceful_stop() {
        let (tx, mut stop) = tokio::sync::watch::channel(false);
        let before = health_snapshot();
        for key in [
            "startedAt",
            "lastTickAt",
            "ticksTotal",
            "jobsProcessed",
            "jobsFailed",
            "lastSyncAt",
            "lastMaintenanceAt",
            "inFlightJobs",
        ] {
            assert!(before[key].is_number(), "{key}");
        }
        assert!(before.get("lastSyncError").is_some());
        assert_eq!(before["shuttingDown"], false);
        let (stopped, ()) =
            tokio::join!(sleep_or_stop(&mut stop, Duration::from_secs(60)), async {
                tx.send(true).unwrap();
            });
        assert!(stopped);
        assert_eq!(health_snapshot()["shuttingDown"], true);
        telemetry().shutting_down = false;
    }
}


#[cfg(test)]
mod financial_safety;

#[cfg(test)]
#[tokio::test]
#[ignore = "requires fresh rustidc_test_* MySQL and isolated fixture config"]
async fn lifecycle_safety_mysql() -> Result<()> {
    use crate::{lifecycle, notify, rbac};
    let db = MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    let name: String = scalar("SELECT DATABASE()").fetch_one(&db).await?;
    anyhow::ensure!(name.starts_with("rustidc_test_") && secret("smtp.json").is_none()
        && secret("rainyun.key").as_deref() == Some("fixture"));
    anyhow::ensure!(scalar::<_,i64>("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE()").fetch_one(&db).await? == 0);
    migrate(&db).await?;
    let s = Arc::new(Server {
        db:db.clone(), mofang:false, catalog_key:"catalog", provider_name:"fixture",
        up:None, origin:String::new(), procurement:Procurement::Closed, limit:0, merchant:"private".into(),
        guest_slots:tokio::sync::Semaphore::new(1), hash_slots:tokio::sync::Semaphore::new(1),
        remote_slots:tokio::sync::Semaphore::new(1),
    });
    let expires = now() + 86400000;
    let body = json!({"status":"已暂停","suspendReason":"violation","_lifecycle":"suspended","expires":expires,"capabilities":[]});
    q("INSERT INTO instances(id,uid,external_id,source_job,body,updated) VALUES('r','u','ext','j',?,0)")
        .bind(body.to_string()).execute(&db).await?;
    assert_eq!(access(&s,"u","r",&V::Null).await.unwrap_err().downcast::<Fault>()?.0,403);
    for act in ["sync","start","stop","reboot"] {
        assert_eq!(action(&s,"u","r",&json!({"action":act}),"k").await.unwrap_err().downcast::<Fault>()?.0,403);
    }
    let mut snapshot = views::instance(&db,"u","r").await?;
    merge(&mut snapshot,&json!({"status":"运行中","capabilities":["access"]}));
    assert_eq!(snapshot["status"],"已暂停");
    assert_eq!(snapshot["capabilities"],json!([]));
    let op = json!({"action":"set_exempt","exempt":true,"reason":"test","expectedVersion":0,
        "expectedOwner":"u","expectedLifecycle":"suspended"});
    lifecycle::admin_instance_lifecycle(&s,"admin","r",&op).await?;
    assert_eq!(lifecycle::admin_instance_lifecycle(&s,"admin","r",&op).await.unwrap_err().downcast::<Fault>()?.0,409);
    let insert = "INSERT INTO service_cancellations(id,instance_id,uid,mode,status,effective_at,created,updated)
        VALUES(?,'r','u','end_of_period',?,1,0,0)";
    for status in ["pending","approved"] {
        q(insert).bind(status).bind(status).execute(&db).await?;
    }
    let mut t = db.begin().await?;
    lifecycle::on_instance_renewed_in_tx(&mut t,"r","u",expires).await?;
    t.commit().await?;
    q(insert).bind("due").bind("approved").execute(&db).await?;
    assert_eq!(lifecycle::run_due_cancellations(&s).await?,(1,0));
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM service_cancellations WHERE status='withdrawn' AND admin_note='实例已续费，原到期退订已自动取消'").fetch_one(&db).await?,3);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM instance_lifecycle_events WHERE kind='cancellation_superseded'").fetch_one(&db).await?,3);
    assert_eq!(views::instance(&db,"u","r").await?["suspendReason"],"violation");

    let email = format!("{}@{}.{}.com","a".repeat(64),"b".repeat(60),"c".repeat(60));
    q("UPDATE notification_templates SET channel_email=1,channel_site=0 WHERE event_code='cancellation_updated'").execute(&db).await?;
    let mut t = db.begin().await?;
    notify::enqueue_event_in_tx(&mut t,"notice","cancellation_updated","u",&email,&json!({})).await?;
    t.commit().await?;
    assert_eq!(scalar::<_,String>("SELECT recipient_email FROM notification_deliveries").fetch_one(&db).await?,email);
    q("CREATE TABLE claims (attempts INT, lease BIGINT)").execute(&db).await?;
    sqlx::raw_sql("CREATE TRIGGER claim_log AFTER UPDATE ON notification_deliveries FOR EACH ROW
        INSERT INTO claims SELECT NEW.attempts,NEW.next_retry_at-NEW.updated FROM DUAL WHERE NEW.status='sending'").execute(&db).await?;
    assert_eq!(notify::flush_outbox(&s,1).await?,(1,1));
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM claims WHERE attempts=1 AND lease BETWEEN 299000 AND 300000").fetch_one(&db).await?,1);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM notification_deliveries WHERE attempts=1 AND status='retrying'").fetch_one(&db).await?,1);
    q("UPDATE notification_deliveries SET status='sending',attempts=4,next_retry_at=0").execute(&db).await?;
    assert_eq!(notify::flush_outbox(&s,1).await?,(1,1));
    let did: String = scalar("SELECT id FROM notification_deliveries WHERE attempts=5 AND status='failed'").fetch_one(&db).await?;
    q("UPDATE notification_deliveries SET recipient_email=''").execute(&db).await?;
    assert_eq!(notify::admin_retry_delivery(&s,"admin",&did).await.unwrap_err().downcast::<Fault>()?.0,422);

    q("INSERT INTO admin_roles(id,code,name,permissions_json,updated) VALUES('manager','manager','manager','[\"instances.manage\"]',0)").execute(&db).await?;
    q("INSERT INTO admin_role_members(uid,role_id,created,updated) VALUES('admin','manager',0,0)").execute(&db).await?;
    let perms = rbac::user_permissions(&db,"admin",true).await?.2;
    for (m,path) in [("GET","admin/automation/tasks"),("POST","admin/cancellations/query"),("GET","admin/instances/r/lifecycle")] {
        assert!(rbac::allows_route(&perms,m,&path.split('/').collect::<Vec<_>>()));
    }
    for n in 1..=21 {
        let o = json!({"merchant":"rainyun","status":"运行中","expires":expires,"externalId":n.to_string(),"pid":"invalid"});
        q("INSERT INTO instances(id,uid,external_id,source_job,body,updated) VALUES(?,'u',?,?,?,0)")
            .bind(format!("rr{n:02}")).bind(n.to_string()).bind(format!("j{n}")).bind(o.to_string()).execute(&db).await?;
    }
    for count in [20,21] {
        rain::sync_instances_batch(&s).await?;
        assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM instances WHERE JSON_EXTRACT(body,'$._lastRainSync') IS NOT NULL").fetch_one(&db).await?,count);
    }
    Ok(())
}
