mod recovery;
mod trial;
use recovery::second_review;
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
    // Select without locking the queue range, then recheck only the winning primary key.
    let Some(id)=scalar::<_,String>("SELECT id FROM jobs WHERE state IN ('ready','working') AND due<=? AND lease<=? ORDER BY due,id LIMIT 1")
        .bind(now()).bind(now()).fetch_optional(&mut *t).await? else{return Ok(None)};
    let Some(r)=q("SELECT * FROM jobs WHERE id=? AND state IN ('ready','working') AND due<=? AND lease<=? FOR UPDATE")
        .bind(id).bind(now()).bind(now()).fetch_optional(&mut *t).await? else{return Ok(None)};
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
    recovery::claim_binding(&mut t,j).await?;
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
    if j.line["_merchant"]!=rain::MERCHANT && matches!(j.step.as_str(), "付款待确认" | "核实交付") && (0..5).contains(&attempts) {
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
    if j.proof["rainReceipt"].is_number() {
        // Preserve the receipt even if the host is already claimed by a different job.
        recovery::save(&mut t,j).await?;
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
    if j.proof["autoRenewAlert"]==true {
        audit(&mut t,"worker","待核对",&j.jid,"AutoRenew").await?;
    }
    audit(&mut t, "worker", "待核对", &j.jid, why).await?;
    t.commit().await?;
    Ok(())
}
fn manual_capabilities(line: &V, external: &str) -> V {
    if connections::dynamic(st(line,"_merchant")){return json!(["renew"])}
    let mut caps = vec!["renew"];
    if line["_merchant"] == rain::MERCHANT
        && external.parse::<i64>().is_ok_and(|n| n > 0)
        && rain::trial::kind(st(line,"_pid")).is_ok_and(|k| line["family"]==k) {
        caps.push("power");
    }
    json!(caps)
}

async fn deliver(t: &mut Tx<'_>, j: &Job, h: &V) -> Result<String> {
    let a = &j.line;
    let external = field(h, "externalId", 80)?;
    let expires = num(h, "expires");
    recovery::validate(j,h)?;
    if st(h,"status").is_empty(){return Err(conflict())}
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
            || old["merchant"] != a["_merchant"] || old["pid"]!=a["_pid"] || old["offerId"]!=a["offerId"]
            || old["policy"]["renew"] == false
            || (connections::dynamic(st(a,"_merchant")) && !connections::renewable(&old,a))
            || (old["merchant"] == rain::MERCHANT && !rain::renewable(&old,a))
            || (old["expires"] != a["before"] && old["expires"] != h["expires"])
        {
            return Err(conflict());
        }
        old
    } else {
        if !matches!(st(h, "status"), "已激活" | "运行中") {
            return Err(conflict());
        }
        let family = a["family"].as_str().filter(|k| !k.is_empty()).unwrap_or("rcs");
        json!({"id":id("I"),"externalId":external,"merchant":a["_merchant"],"pid":a["_pid"],"type":family,"family":family,"ipCount":a["ipCount"],"offerId":a["offerId"],"name":a["name"],"region":a["region"],"spec":a["summary"],"image":a["image"],"created":when,"options":a["options"],"quantity":1,"auto":false})
    };
    if rain::trial::is(a){
        if a["rainMode"]=="trial"{
            obj["_trialSpec"]=a["_trialSpec"].clone();
            for key in ["trafficBytes","trafficUpdated","trafficToday","trafficReset"]{obj[key]=h[key].clone()}
            if h["_credential"].is_array(){obj["_credential"]=h["_credential"].clone()}
            obj["rainTrial"]=a["rainTrial"].clone();obj["_trialZone"]=j.proof["rainIntent"]["zone"].clone();
            obj["_claim"]=json!(j.oid);
            q("UPDATE rain_claims SET until_ms=? WHERE oid=?").bind(expires).bind(&j.oid).execute(&mut **t).await?;
        }else{
            q("UPDATE rain_claims SET until_ms=? WHERE oid=?").bind(now()).bind(st(&obj,"_claim")).execute(&mut **t).await?;
            obj["rainTrial"]=V::Null;
        }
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
    if j.renew() && (connections::dynamic(st(a,"_merchant")) || a["_merchant"] == rain::MERCHANT || !st(&obj,"suspendReason").is_empty()
        || !matches!(st(&obj,"_lifecycle"),"" | "active")) {
        if rain::after::is(&obj){rain::after::receipt::renewed(&mut obj,when)}
        obj["expires"] = json!(expires);
        obj["period"] = a["period"].clone();
    } else {
        merge(&mut obj, h);
    }
    if j.renew() && obj["status"] == "已暂停" && st(&obj,"suspendReason").is_empty()
        && matches!(st(&obj,"_lifecycle"),"" | "active") && a["_merchant"] != rain::MERCHANT {
        obj["status"] = json!("续费已确认，恢复处理中")
    }
    if rain::after::is(a){rain::after::deliver(t,&j.oid,a,&mut obj,when,expires,num(h,"_renewCheck")).await?;}
    let rid = st(&obj, "id").to_owned();
    if j.renew() {
        q("UPDATE instances SET body=?,pending=NULL,updated=? WHERE id=?")
            .bind(obj.to_string())
            .bind(when)
            .bind(&rid)
            .execute(&mut **t)
            .await?;
    } else {
        connections::claim(t,st(a,"_merchant"),"host",external,&rid).await?;
        q("INSERT INTO instances VALUES(?,?,?,?,?,NULL,?)")
            .bind(&rid)
            .bind(&j.uid)
            .bind(connections::scoped(st(a,"_merchant"),external))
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

pub async fn manual(s:&App,t:&mut Tx<'_>,actor:&str,jid:&str,v:&V)->Result<V>{
    let row=q("SELECT * FROM jobs WHERE id=? AND state='manual' FOR UPDATE")
        .bind(jid).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
    if !checkout::supported(&read_job(&row)?.line){return Err(conflict())}
    let mut body=json!({"evidenceNote":field(v,"reason",200)?,"completeDelivery":true,
        "upstreamHost":v["externalId"],"expenseId":v["reference"],"hostIp":v["address"],
        "expiresAt":v["expires"],"disksDelivered":v["disksDelivered"],"trafficDelivered":v["trafficDelivered"]});
    if connections::dynamic(st(&read_job(&row)?.line,"_merchant")){
        body["upstreamInvoice"]=body["expenseId"].take();
    }
    match st(v,"decision") {
        "deliver"=>bind_in_tx(s,t,actor,jid,&body).await,
        "release"=>{body["confirmedNoUpstreamCharge"]=v["confirmedNoUpstreamCharge"].clone();release_in_tx(s,t,actor,jid,&body).await},
        _=>Err(conflict())
    }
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
        if !trial::verified(j)&&(j.proof["paid"] != true || !recovery::has_payment(j)) {
            return Err(conflict());
        }
        recovery::claim_binding(t,j).await?;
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
    if state=="done" {
        q("UPDATE procurement_reserves SET settled=? WHERE job_id=? AND settled=0").bind(now()).bind(&j.jid).execute(&mut **t).await?;
    } else if actor=="worker" {
        q("DELETE FROM procurement_reserves WHERE job_id=? AND settled=0").bind(&j.jid).execute(&mut **t).await?;
    }
    let held = r.get::<i64, _>(0) - j.price;
    let captured = r.get::<i64, _>(1) + cap;
    let released = r.get::<i64, _>(2) + rel;
    if held < 0 || held + captured + released != r.get::<i64, _>(3) {
        return Err(conflict());
    }
    if rain::after::is(&j.line)&&state=="released"{q("UPDATE rain_after SET stage='failed',reserve_fen=0 WHERE oid=? AND stage='held'").bind(&j.oid).execute(&mut **t).await?;}
    if rain::trial::is(&j.line)&&state=="released"{q("UPDATE rain_claims SET until_ms=-1 WHERE oid=?").bind(&j.oid).execute(&mut **t).await?;}
    if j.price!=0 || !rain::trial::is(&j.line){sales::post(
        t,
        &j.uid,
        &format!("settle-{}", j.jid),
        Some(&j.oid),
        kind,
        st(&j.line, "name"),
        -cap,
        -j.price,
    )
    .await?;}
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
    } else if captured == 0 && state!="done" {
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
        let instructions=if !j.renew()&&rain::after::is(&j.line){
            let i=parse(scalar("SELECT body FROM instances WHERE id=?").bind(rid).fetch_one(&mut **t).await?)?;
            rain::after::receipt::notice(&i)
        }else{String::new()};
        crate::notify::enqueue_event_in_tx(t, &format!("{code}:{}",j.jid), code, &j.uid, &email,
            &json!({"instructions":instructions,"orderId":j.oid,"instanceId":rid,"instanceName":name,"expiresAt":expires_at,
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
    if j.proof["adminRecovery"] == true || (state=="released" && rain::after::is(&j.line)) {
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
            Ok(json!({"paid":n>0,"invoiceId":bill,"externalId":host,"cost":j.cost,"verifiedHost":true,"unpaidVerified":n==0,"void":name=="cancelled"}))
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
            json!({"externalId":host,"pid":j.line["_pid"],"period":j.line["period"],"ip":format!("192.0.2.{}",j.unit),"status":if name=="slow-resume"&&j.renew(){"已暂停"}else if name=="slow-host" && num(&j.proof,"rechecks")==0 || name=="never-ready" {"待审核"}else{"运行中"},"expires":recovery::due_at(if j.renew(){num(&j.line,"before")}else{num(&j.proof,"created")},st(&j.line,"period")),"capabilities":["start","stop","reboot","sync","renew","access"]}),
        ),
        _ => Err(upstream()),
    }
}
#[cfg(not(feature = "lab"))]
async fn supplier(s: &App, j: &Job, action: &str, offer: &V) -> Result<V> {
    let p = s.up.as_ref().ok_or_else(upstream)?;
    let writing=matches!(action,"create"|"renew"|"settle"|"pay");
    if writing {
        if j.proof["readOnly"]==true {return Err(conflict())}
        gate::before_write(s,&j.jid,&j.uid,&j.oid,&j.line,j.cost).await?;
    }
    let mut input = j.reference();
    input["watch"]=json!(j.proof["releaseCheck"].is_object() && action=="invoice");
    input["choice"] = j.line.clone();
    input["choice"]
        .as_object_mut()
        .ok_or_else(conflict)?
        .remove("_alias");
    input["choice"]["quantity"] = json!(1);
    input["config"] = offer.clone();
    if writing {remote::write(s,p,action,&input).await}
    else {remote::run(p, action, &input).await}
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

async fn rain_intent(s:&App,j:&mut Job)->Result<V>{
    use rain::provision as r;
    let auto=j.line["_trialGrant"].is_string();
    if (!auto && !gate::rain_scope(s,&j.uid,&j.oid,&j.line)) || j.proof["readOnly"]==true || !j.proof["rainIntent"].is_null(){return Err(conflict())}
    gate::check_stop(s,rain::MERCHANT).await?;
    rain::allow(s,"rainyun").await?;
    let grant=if auto{gate::auto_config(&s.db).await?}else{gate::grant()};
    let body=r::parameters(&j.line,&grant)?;
    let zone=if rain::trial::is(&j.line){field(&j.line,"zone",40)?.to_owned()}else{field(&grant,"zone",40)?.to_owned()};
    if !rain::trial::is(&j.line){r::plan(!j.renew()).await?;}
    let kind=rain::trial::kind(st(&j.line,"_pid"))?;
    let baseline=r::ids(kind).await?;
    let mut old_ip=String::new();
    if j.renew(){
        let id=st(&j.line,"externalId").parse::<i64>()?;
        let info=r::detail(kind,id).await?;
        if info["Data"]["AutoRenew"]!=false {
            j.proof["autoRenewAlert"]=json!(true);
            step(&s.db,j,"付款待确认").await?;
            return Err(conflict())
        }
        let (ip,due)=if rain::trial::is(&j.line){r::read_trial(&info,id,&j.line,&zone,true)?}else{r::inspect(&info,id,&zone)?};
        if !baseline.contains(&id) || due<=now() || j.line["before"]!=due || j.line["_rainRenewFen"]!=j.cost{return Err(conflict())}
        old_ip=ip;
    }
    let fresh=r::price(&j.line).await?;
    if rain::after::is(&j.line){
        if fresh>num(&j.line,"_trialCap"){return Err(fail(409,"TRIAL_PRICE","开通成本超过容差"))}
    }else if fresh!=j.cost{return Err(conflict())}
    let observed=now();
    let funds=if auto{r::balance().await?}else{gate::observe(s).await?;0};
    if auto&&rain::after::is(&j.line)&&funds<fresh{return Err(fail(409,"TRIAL_FUNDS","开通余额不足"))}
    let mut t=s.db.begin().await?;
    let balance=if auto{
        if fresh!=j.cost{
            gate::locked(&mut t,rain::MERCHANT).await?;
            lock(&mut t,j).await?;
            if fresh<=0||q("UPDATE procurement_reserves SET cost=? WHERE job_id=? AND channel='trial' AND settled=0 AND cost=?").bind(fresh).bind(&j.jid).bind(j.cost).execute(&mut *t).await?.rows_affected()!=1{return Err(conflict())}
            if q("UPDATE rain_claims SET cost=? WHERE oid=? AND cost=? AND automatic=1 AND until_ms=0").bind(fresh).bind(&j.oid).bind(j.cost).execute(&mut *t).await?.rows_affected()!=1{return Err(conflict())}
            let mut payload=j.line.clone();payload["_cost"]=json!(fresh);
            q("UPDATE jobs SET cost=?,payload=? WHERE id=?").bind(fresh).bind(payload.to_string()).bind(&j.jid).execute(&mut *t).await?;
            if rain::funds::rolling(&grant)&&!rain::funds::fits(&grant,&rain::funds::snapshot(&mut t,funds).await?){return Err(fail(409,"TRIAL_PRICE","开通成本变化后超出预算"))}
        }
        gate::auto_intent(&mut t,&j.line,&j.oid,&j.jid,fresh,&grant,funds).await?;
        j.cost=fresh;j.line["_cost"]=json!(fresh);
        funds
    }else{
    let balance=gate::check_reserved(&mut t,s,rain::MERCHANT,&j.jid,&j.uid,&j.oid,&j.line,j.cost).await?;
    let checked:i64=scalar("SELECT checked FROM procurement_gates WHERE merchant='rainyun' FOR UPDATE").fetch_one(&mut *t).await?;
    if checked<observed || gate::grant()!=grant {return Err(conflict())}
    balance};
    lock(&mut t,j).await?;
    let o=parse(scalar("SELECT body FROM offers WHERE id=? LOCK IN SHARE MODE").bind(st(&j.line,"offerId")).fetch_one(&mut *t).await?)?;
    if o["merchant"]!=rain::MERCHANT || o["pid"]!=j.line["_pid"]{return Err(conflict())}
    // A paid order keeps its terms while it waits. Price and stock are checked again at purchase.
    if !rain::after::is(&j.line)&&(o["version"]!=j.line["version"]
        || o["stale"]!=false || (!j.renew() && o["active"]!=true)){return Err(conflict())}
    pricing::guard_job(&mut t,&j.line,j.cost,j.price).await?;
    if j.renew(){
        let old=parse(scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending=? AND external_id=? FOR UPDATE")
            .bind(st(&j.line,"instanceId")).bind(&j.uid).bind(&j.oid).bind(st(&j.line,"externalId")).fetch_one(&mut *t).await?)?;
        if !rain::renewable(&old,&j.line) || old["expires"]!=j.line["before"] || old["ip"]!=old_ip
            || old["period"]!="monthly" || old["auto"]==true || !old["dataDisks"].is_null() && !old["dataDisks"].as_array().is_some_and(Vec::is_empty){return Err(conflict())}
        let key=recovery::renew_key(j);
        q("INSERT INTO config_store(item,body,updated) VALUES(?,?,?)").bind(key).bind(json!(j.jid).to_string()).bind(now()).execute(&mut *t).await?;
        j.proof["externalId"]=j.line["externalId"].clone();
    }
    j.proof["created"]=json!(now());
    j.proof["rainIntent"]=json!({"at":j.proof["created"],"baseline":baseline,"before":j.line["before"],"balanceFen":balance,
        "zone":zone,"cost":j.cost,"digest":hash(json!([body,j.line["externalId"],j.cost]).to_string())});
    j.proof["paymentUnknown"]=json!(true);
    j.proof["readOnly"]=json!(true);
    let changed=q("UPDATE jobs SET step='创建待确认',receipt=?,lease=?,updated=? WHERE id=? AND step='待采购'")
        .bind(j.proof.to_string()).bind(now()+90000).bind(now()).bind(&j.jid).execute(&mut *t).await?;
    if changed.rows_affected()!=1{return Err(conflict())}
    audit(&mut t,"worker","创建待确认",&j.jid,st(&j.proof["rainIntent"],"digest")).await?;
    t.commit().await?;
    j.step="创建待确认".into();
    Ok(body)
}

fn rain_month(base:i64,expires:i64)->bool {
    base>0 && expires>base && recovery::due_at(base,"monthly").is_some_and(|due|due.abs_diff(expires)<=86400000)
}

#[test]
fn rain_calendar_tolerance(){
    let base=1800000000000i64;
    let due=recovery::due_at(base,"monthly").unwrap();
    for seconds in [-86400,-5,0,5,86400] {assert!(rain_month(base,due+seconds*1000))}
    for v in [base+1000,due-90000000,due+90000000] {assert!(!rain_month(base,v))}
}

async fn rain_delivery(j:&Job)->Result<(String,i64)>{
    use rain::provision as r;
    let id=st(&j.proof,"externalId").parse::<i64>()?;
    let intent=&j.proof["rainIntent"];
    let info=r::detail(rain::trial::kind(st(&j.line,"_pid"))?,id).await?;
    if info["Data"]["AutoRenew"]!=false {return Err(fail(409,"AUTO_RENEW","凭据待核对"))}
    let (ip,expires)=if rain::trial::is(&j.line){r::read_trial(&info,id,&j.line,st(intent,"zone"),!j.renew())?}else{r::inspect(&info,id,st(intent,"zone"))?};
    let base=if j.renew(){
        if j.line["externalId"]!=j.proof["externalId"] || (!j.proof["renewedTo"].is_null() && j.proof["renewedTo"]!=expires){return Err(conflict())}
        num(&j.line,"before")
    }else{
        let created=num(&info["Data"],"CreateDate").checked_mul(1000).ok_or_else(conflict)?;
        if vals(&intent["baseline"])?.contains(&json!(id)) || created<num(&j.proof,"created")-60000 || created>now()+60000{return Err(conflict())}
        created
    };
    if expires<=now() || expires<=base || (!rain::trial::is(&j.line)&&!rain_month(base,expires)) || (j.line["rainMode"]=="convert" && j.line["_trialIp"]!=ip){return Err(conflict())}
    Ok((ip,expires))
}

async fn rain_execute(s:&App,j:&mut Job)->Result<()> {
    use rain::provision as r;
    if j.step=="待采购" {
        if !rain::after::allowed()||rain::after::only()&&!rain::after::is(&j.line){return Err(conflict())}
        let paid=j.line["_trialGrant"].is_string()&&rain::after::is(&j.line);
        if paid&&trial::overdue(s,j).await?{return trial::expire(s,j).await}
        if j.line["_trialGrant"].is_string()&&gate::auto_config(&s.db).await?["pending"].is_string(){
            q("UPDATE jobs SET state='ready',due=?,lease=0 WHERE id=? AND generation=? AND state='working'").bind(now()+5000).bind(&j.jid).bind(j.gen).execute(&s.db).await?;return Ok(())
        }
        let body=match rain_intent(s,j).await{
            Err(e) if e.downcast_ref::<Fault>().is_some_and(|f|f.1=="TRIAL_PRICE")=>return trial::reject(s,j,"开通报价超过容差，已退回",false).await,
            // Nothing was recorded or sent, so retrying cannot buy twice.
            Err(e) if paid&&j.step=="待采购"&&j.proof["rainIntent"].is_null()=>{
                let short=e.downcast_ref::<Fault>().is_some_and(|f|f.1=="TRIAL_FUNDS");
                return trial::wait(s,j,short).await
            },
            x=>x?
        };
        gate::check_stop(s,rain::MERCHANT).await?;
        if j.line["_trialGrant"].is_string(){
            let c=gate::auto_config(&s.db).await?;
            if c["enabled"]!=true || c["pending"]!=j.oid || !gate::granted(&c,&j.line){return Err(conflict())}
        }
        let sent=r::send_once(&j.line,&body).await;
        if sent.as_ref().is_err_and(|e|e.downcast_ref::<Fault>().is_some_and(|f|f.1=="TRIAL_STOCK")){return trial::stock(s,j).await}
        if let Some(f)=sent.as_ref().err().and_then(|e|e.downcast_ref::<DetailFault>()).filter(|f|f.1=="TRIAL_REJECT"){
            j.proof["create4xx"]=json!(true);
            let code=num(&f.3,"code");
            j.proof["rejectCode"]=json!(code);
            step(&s.db,j,"核实交付").await?;
            if matches!(code,70003|70006|70035|70052|70028)&&trial::unchanged(j).await.unwrap_or(false){
                if paid&&code!=70028{return trial::wait(s,j,code==70003).await}
                return trial::reject(s,j,match code{70003=>"雨云余额不足，请充值",70006=>"雨云账号需实名认证",70035=>"雨云账号需绑定微信",70052=>"雨云账号需补充资料",_=>"公网 IP 不可用"},code==70003).await
            }
        }
        if let Ok(value)=sent {
            if j.line["_trialGrant"].is_string(){j.proof["balanceAfter"]=json!(r::balance().await.ok())}
            j.proof["rainReceipt"]=json!(value);
            if j.renew(){j.proof["renewedTo"]=json!(value)}
            else if !vals(&j.proof["rainIntent"]["baseline"])?.contains(&json!(value)){
                j.proof["externalId"]=json!(value.to_string());
            }
            step(&s.db,j,"付款待确认").await?;
        }
    }
    if !j.proof["rainIntent"].is_object(){return Err(conflict())}
    if j.line["_trialGrant"].is_string() && j.proof["rainReceipt"].is_number(){return trial::confirm(s,j).await}
    if j.proof["externalId"].is_null(){
        let base=vals(&j.proof["rainIntent"]["baseline"])?;
        let candidates=r::ids(rain::trial::kind(st(&j.line,"_pid"))?).await?.into_iter().filter(|n|!base.contains(&json!(n))).take(50).collect::<Vec<_>>();
        j.proof["rainCandidates"]=json!(candidates);
        if j.line["_trialGrant"].is_string(){j.proof["balanceAfter"]=json!(r::balance().await.ok())}
    }else{
        match rain_delivery(j).await {
            Ok((_,due))=>j.proof["verifiedDue"]=json!(due),
            Err(e)=>{
                j.proof["deliveryAlert"]=json!(true);
                if e.downcast_ref::<Fault>().is_some_and(|f|f.1=="AUTO_RENEW"){j.proof["autoRenewAlert"]=json!(true)}
            },
        }
    }
    // Never infer payment from a host, balance delta, expiration, or an HTTP 200.
    if r::proven_charge(&j.proof){return Err(conflict())}
    step(&s.db,j,"核实交付").await?;

    uncertain(&s.db,j,"凭据待核对").await
}

async fn execute(s: &App, j: &mut Job) -> Result<()> {
    // Serialize this merchant across rolling processes. Connection teardown releases the lock even on cancellation.
    #[cfg(not(feature = "lab"))]
    let _guard = {
        let mut conn = s.db.acquire().await?;
        conn.close_on_drop();
        let merchant=if j.line["_merchant"]==rain::MERCHANT {rain::MERCHANT}else{&s.merchant};
        let lock_name = format!("rustidc-{}", &merchant[..merchant.len().min(42)]);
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

    if connections::dynamic(st(&j.line,"_merchant")){return Err(conflict())}
    if j.line["_merchant"]==rain::MERCHANT {return rain_execute(s,j).await}
    if rain::after::only()&&j.proof["readOnly"]!=true{return Err(bad("本站仅开放雨云售后商品"))}
    if j.line["_merchant"] != s.merchant {
        return Err(conflict());
    }
    // A delisted offer must not block read-only receipt checks.
    if j.step!="待采购" && gate::check_stop(s,&s.merchant).await.is_err() {j.proof["readOnly"]=json!(true);}
    let offer = if j.proof["readOnly"] == true || matches!(j.step.as_str(),"核实交付"|"付款待确认") {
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
        let can = gate::check_stop(s,&s.merchant).await.is_ok() && s.procurement.allows(&j.uid, &j.oid)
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
                Ok(_) => {
                    j.proof["readOnly"]=json!(true);
                    step(db,j,"购物车冲突").await?;
                    return uncertain(db,j,"上游购物车非空，须人工核对").await;
                }
                Err(_) => return finish(db, j, None, "发起前余额、商户或购物车未通过校验").await,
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

// Only untouched checkout jobs and evidence staged here qualify. Unknown fields
// must never let a new worker protocol silently inherit the single-operator path.
pub(crate) fn pure_manual(state:&str,step:&str,line:&V,proof:&V,reserved:bool,invoice:Option<&str>,generation:i64,attempts:i64)->bool {
    if reserved || generation!=0 || attempts!=0 || !matches!(state,"manual"|"review")
        || !matches!(step,"待人工开通"|"待人工续费") || (step=="待人工续费")!=line["instanceId"].is_string()
        || st(line,"_merchant").is_empty() || st(line,"period").is_empty() {return false}
    const FIELDS:&str="name offerId version period options quantity type offerName region spec instanceId externalId before _alias _pid _merchant family category zone supplier ipCount _fulfilment dataDisks dataDiskSummary dataDiskAmount trafficPackGB trafficPackAmount charges listPrice listAmount payRateBps agentTier discountSource image summary quoteId unitRecurring unitSetup currency amount expiresAt _cost _rainRenewFen listTotal couponCode discountFen unitPricesFen _adminManual periodDays invoice amountFen wholesalePriceFen";
    fn trace(value:&V)->bool {
        match value {
            V::Object(obj)=>obj.iter().any(|(key,v)|matches!(key.as_str(),"payAttempted"|"paymentAttempted"|"paymentUnknown"|"uncertainPay"|"lookupCreate"|"invoiceId"|"orderId"|"upstreamInvoice"|"upstreamOrder"|"paid"|"expenseId") || trace(v)),
            V::Array(a)=>a.iter().any(trace),
            _=>false,
        }
    }
    if !line.as_object().is_some_and(|o|o.keys().all(|k|FIELDS.split_whitespace().any(|f|f==k)))
        || (step=="待人工开通" && line.get("externalId").is_some()) || trace(line) {return false}
    let Some(obj)=proof.as_object() else{return false};
    if obj.is_empty(){return invoice.is_none()}
    state=="review" && proof["manualStage"]==true && proof["adminRecovery"]==true
        && proof["readOnly"]==true && invoice==proof["invoiceId"].as_str()
        && obj.keys().all(|k|matches!(k.as_str(),"manualStage"|"adminRecovery"|"readOnly"|"cost"|"created"|"actor"|"invoiceId"|"externalId"|"expenseId"))
}

async fn recovery_job(t: &mut Tx<'_>, actor: &str, jid: &str, release: bool) -> Result<(Job,bool)> {
    let row = q("SELECT * FROM jobs WHERE id=? FOR UPDATE").bind(jid)
        .fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    let mut j = read_job(&row)?;
    let state: String = row.get("state");
    if j.jid != jid || j.uid == actor || j.price < 0 || (j.price==0 && !rain::trial::is(&j.line))
        || !(matches!(state.as_str(),"review"|"manual"|"failed")
            || (!release && state == "frozen"))
    {
        return Err(conflict());
    }
    let created: i64 = scalar("SELECT created FROM orders WHERE id=? AND uid=? AND held>=? FOR UPDATE")
        .bind(&j.oid).bind(&j.uid).bind(j.price).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
    let reserved=q("SELECT job_id FROM procurement_reserves WHERE job_id=? FOR UPDATE")
        .bind(jid).fetch_optional(&mut **t).await?.is_some();
    let invoice=row.get::<Option<String>,_>("remote_invoice");
    let invoice=if connections::dynamic(st(&j.line,"_merchant")){
        let prefix=format!("{}:",st(&j.line,"_merchant"));
        invoice.map(|x|x.strip_prefix(&prefix).map(str::to_owned).ok_or_else(conflict)).transpose()?
    }else{invoice};
    let pure=pure_manual(&state,&j.step,&j.line,&j.proof,reserved,invoice.as_deref(),j.gen,row.get("attempts"));
    if connections::dynamic(st(&j.line,"_merchant")){
        if !pure{return Err(conflict())}
        connections::paid_snapshot(t,&j.line).await?;
    }
    if let Some(bill)=invoice {
        if !j.proof["invoiceId"].is_null() && j.proof["invoiceId"]!=bill {return Err(conflict())}
        j.proof["invoiceId"]=json!(bill);
    }
    if j.proof["created"].is_null() { j.proof["created"] = json!(created); }
    j.proof["adminRecovery"] = json!(true);
    j.proof["actor"] = json!(actor);
    Ok((j,pure))
}

fn binding(v: &V, key: &str) -> Result<Option<String>> {
    if v[key].is_null() || v[key] == "" { return Ok(None); }
    let value = v[key].as_u64().map(|n| n.to_string()).unwrap_or_else(||st(v,key).trim().to_owned());
    if value.is_empty() || value.len() > 80 || value.chars().any(char::is_control) {
        return Err(bad("上游编号无效"));
    }
    Ok(Some(value))
}

pub async fn admin_bind_upstream(s:&App,actor:&str,jid:&str,v:&V)->Result<V> {
    auth::confirm_sensitive(s,actor,v).await?;
    let mut t=s.db.begin().await?;
    let result=bind_in_tx(s,&mut t,actor,jid,v).await?;
    t.commit().await?;
    Ok(result)
}

async fn bind_in_tx(s:&App,t:&mut Tx<'_>,actor:&str,jid:&str,v:&V)->Result<V>{
    let note=evidence(v,2)?;
    let complete=v["completeDelivery"].as_bool().ok_or_else(conflict)?;
    let (mut j,pure)=recovery_job(t,actor,jid,false).await?;
    pricing::guard_job(t,&j.line,j.cost,j.price).await?;
    if !connections::dynamic(st(&j.line,"_merchant")) && j.line["_merchant"]!=rain::MERCHANT && j.line["_merchant"]!=s.merchant {return Err(conflict())}
    for (field,key) in [("upstreamInvoice","invoiceId"),("expenseId","expenseId"),("upstreamHost","externalId")] {
        if let Some(value)=binding(v,field)? {
            if !j.proof[key].is_null() && j.proof[key]!=value {return Err(conflict())}
            if key=="externalId" && !cfg!(feature="lab") && !value.parse::<u64>().is_ok_and(|n|n>0 && n.to_string()==value) {
                return Err(bad("主机编号无效"))
            }
            j.proof[key]=json!(value);
        }
    }
    if j.line["_merchant"]==rain::MERCHANT && !pure && !j.proof["invoiceId"].is_null(){return Err(conflict())}
    if !recovery::has_payment(&j) && j.proof["externalId"].is_null(){return Err(bad("请填写上游凭据"))}
    j.proof["readOnly"]=json!(true);
    j.proof["cost"]=json!(j.cost);
    recovery::claim_binding(t,&j).await?;
    recovery::save(t,&j).await?;
    audit(t,actor,"绑定上游凭据",jid,note).await?;
    let mut h=json!({"merchant":j.line["_merchant"],"externalId":j.proof["externalId"],"pid":j.line["_pid"],
        "period":j.line["period"],"status":"已激活","ip":st(v,"hostIp").trim(),"expires":v["expiresAt"],
        "capabilities":manual_capabilities(&j.line,st(&j.proof,"externalId"))});
    if complete && connections::dynamic(st(&j.line,"_merchant")){recovery::validate(&j,&h)?}
    if !complete || recovery::validate(&j,&h).is_err(){
        if pure {j.proof["manualStage"]=json!(true)}
        if j.proof["secondReview"].is_object(){return Err(conflict())}
        recovery::save(t,&j).await?;
        q("UPDATE jobs SET state='review',err='凭据待核对',lease=0 WHERE id=?").bind(jid).execute(&mut **t).await?;
        q("UPDATE orders SET state='核对中' WHERE id=?").bind(&j.oid).execute(&mut **t).await?;
        return Ok(json!({"id":jid,"state":"review","readOnly":true}))
    }
    for (amount,confirmed) in [("dataDiskAmount","disksDelivered"),("trafficPackAmount","trafficDelivered")] {
        if num(&j.line,amount)>0 {
            if v[confirmed]!=true {return Err(bad("请核实订单内加购项目已交付"))}
            j.proof[confirmed]=json!(true);
        }
    }
    if !st(v,"hostUser").is_empty(){h["hostUser"]=json!(field(v,"hostUser",64)?)}
    if let Some(b)=recovery::bill(s,&mut j).await? {
        if b["paid"]!=true {return Err(bad("上游账单未付"))}
        j.proof.as_object_mut().ok_or_else(conflict)?.extend(b.as_object().ok_or_else(conflict)?.clone());
        h=supplier(s,&j,"lookup",&V::Null).await?;
    } else {
        if j.proof["rainIntent"].is_object(){
            let (ip,due)=rain_delivery(&j).await?;
            if h["ip"]!=ip || h["expires"]!=due || st(&j.proof,"expenseId").is_empty(){return Err(conflict())}
        }else if j.line["_merchant"]==rain::MERCHANT {rain::check_delivery(&h).await?}
        if !pure && !second_review(t,&mut j,actor,"deliver",&h,note).await? {return Ok(recovery::waiting(&j))}
    }
    j.proof["paid"]=json!(true);
    j.proof["secondReview"]=V::Null;
    recovery::save(t,&j).await?;
    reconcile(t,&j,Some(h),note,actor).await?;
    Ok(json!({"id":jid,"state":"done","readOnly":true}))
}

pub async fn admin_resolve_release(s:&App,actor:&str,jid:&str,v:&V)->Result<V>{
    auth::confirm_sensitive(s,actor,v).await?;
    let mut t=s.db.begin().await?;
    let result=release_in_tx(s,&mut t,actor,jid,v).await?;
    t.commit().await?;
    if result["state"]=="paidReview" {return Err(bad("上游已付款，已转交付核对"))}
    Ok(result)
}

async fn release_in_tx(s:&App,t:&mut Tx<'_>,actor:&str,jid:&str,v:&V)->Result<V>{
    let note=evidence(v,4)?;
    if v["confirmedNoUpstreamCharge"]!=true {return Err(bad("请确认上游未扣款"))}
    let (mut j,pure)=recovery_job(t,actor,jid,true).await?;
    if j.proof["paid"]==true || j.proof["priorPaid"]==true || j.proof["secondReview"]["decision"]=="deliver" || !st(&j.proof,"expenseId").is_empty() {
        return Err(bad("已有上游付款或交付凭据，不能按未扣款释放"))
    }
    if j.line["lookupCreate"]["candidates"].as_array().into_iter().flatten().any(|c|c["paid"]==true) {
        return Err(bad("发现已付款候选，请先核对交付"));
    }
    if j.proof["create4xx"]==true&&j.line["_trialGrant"].is_string()&&j.proof["rainReceipt"].is_null()&&j.proof["externalId"].is_null(){
        if !trial::unchanged(&j).await?{return Err(bad("余额或实例发生变化，必须人工查证"))}
        trial::delist(t,&j).await?;
        gate::auto_done(t,&j.oid,false).await?;
        reconcile(t,&j,None,note,actor).await?;
        audit(t,actor,"查证无新增与未扣款，解冻并停售",&j.oid,note).await?;
        return Ok(json!({"state":"released"}))
    }
    let b=recovery::bill(s,&mut j).await?;
    if b.as_ref().is_some_and(|b|b["paid"]==true){
        j.proof["paid"]=json!(true);
        j.proof["readOnly"]=json!(true);
        j.proof["secondReview"]=V::Null;
        recovery::save(t,&j).await?;
        q("UPDATE jobs SET state='review',step='付款待确认',err='已付待核对交付' WHERE id=?").bind(jid).execute(&mut **t).await?;
        q("UPDATE orders SET state='核对中' WHERE id=?").bind(&j.oid).execute(&mut **t).await?;
        audit(t,actor,"查到已付拒绝释放",jid,note).await?;
        return Ok(json!({"state":"paidReview"}))
    }
    if pure {
        if recovery::has_payment(&j){return Err(bad("已录入付款凭据，不能按未扣款释放"))}
    } else {
        evidence(v,8)?;
        let details=if j.proof["rainIntent"].is_object() {
            recovery::rain_release(t,&j,actor,v).await?
        }else{json!({"invoice":j.proof["invoiceId"],"result":if b.is_some() {"unpaid"} else {"unknown"}})};
        if !second_review(t,&mut j,actor,"release",&details,note).await? {return Ok(recovery::waiting(&j))}
        q("INSERT INTO procurement_watch(job_id,first_actor,second_actor,released) VALUES(?,?,?,?)")
            .bind(jid).bind(st(&j.proof["secondReview"],"actor")).bind(actor).bind(now()).execute(&mut **t).await?;
        if j.renew() && j.proof["rainIntent"].is_object(){
            let removed=q("DELETE FROM config_store WHERE item=? AND body=?")
                .bind(recovery::renew_key(&j)).bind(json!(j.jid).to_string()).execute(&mut **t).await?;
            if removed.rows_affected()!=1{return Err(conflict())}
        }
        j.proof["releaseCheck"]=details;
    }
    j.proof["secondReview"]=V::Null;
    recovery::save(t,&j).await?;
    audit(t,actor,if pure {"人工确认未扣款释放"} else {"uncertain_pay_manual_release"},jid,note).await?;
    reconcile(t,&j,None,note,actor).await?;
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
    if proof["secondReview"].is_object(){return Err(conflict())}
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
    let trial_host=o["merchant"]==rain::MERCHANT && o["_credential"].is_array() && o["_transferred"]!=true;
    if o["_maintenance"].is_object() || o["policy"]["access"] == false
        || (!trial_host && o["merchant"] != s.merchant)
        || !vals(&o["capabilities"])?.iter().any(|a| a == "access")
        || !matches!(st(&o, "status"), "已激活" | "运行中")
        || num(&o, "expires") <= now()
    {
        return Err(bad("当前状态无法获取连接信息，请先同步实例"));
    }
    let _slot = s.remote_slots.acquire().await?;
    #[cfg(not(feature = "lab"))]
    let credentials = if trial_host {
        let bytes:Vec<u8>=serde_json::from_value(o["_credential"].clone())?;
        let plain=connections::vault(&format!("rain|{uid}|{}",st(&o,"externalId")),&bytes,false)?;
        json!({"username":st(&o,"hostUser"),"password":String::from_utf8(plain)?})
    }else{remote::access(s.up.as_ref().ok_or_else(upstream)?, &o).await.map_err(|_| upstream())?};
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
    if o["merchant"]=="native"{return Err(bad("请从网站主机面板操作"))}
    if act != "sync" && o["policy"]["power"] == false {
        return Err(bad("电源操作未开放"));
    }
    if o["merchant"] == rain::MERCHANT {
        if rain::after::is(&o)&&matches!(act,"start"|"stop"|"reboot"){
            return rain::after::power::action(s,uid,rid,&o,act,key).await
        }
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
    q("UPDATE operations SET state='待核对',message='未收到确认，请同步状态' WHERE state='处理中' AND action_name NOT IN ('reset','reinstall') AND created<?").bind(now()-180000).execute(&mut *t).await?;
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
        AND JSON_UNQUOTE(JSON_EXTRACT(body,'$.merchant')) NOT IN ('rainyun','native')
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
        // A claimed delivery must record its SMTP result before we exit.
        crate::lifecycle::tick_scheduler(&s).await;
        if sleep_or_stop(&mut stop, Duration::from_secs(30)).await { break; }
    }
}

async fn periodic(s: App, mut stop: Stop) {
    while !sleep_or_stop(&mut stop, Duration::from_secs(30)).await {
        if recovery::monitor(&s).await.is_err(){record_error("release monitoring deferred")}
        if native::tick(&s).await.is_err(){record_error("native hosting deferred")}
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
        hosting::run(&s, stop.clone()),
        rain::catalog::run(&s,stop.clone()),
        scheduler(s.clone(), stop.clone()),
        rain::funds::run(&s,stop.clone()),
        rain::after::run(&s,stop.clone()),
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
