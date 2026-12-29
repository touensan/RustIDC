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
        json!({"unit":self.unit,"ref":self.jid,"position":self.proof["position"],"uid":self.proof["uid"],"verifiedHost":self.proof["verifiedHost"],"invoiceId":self.proof["invoiceId"],"externalId":if self.renew(){&self.line["externalId"]}else{&self.proof["externalId"]},"orderId":self.proof["orderId"],"pid":self.line["_pid"],"period":self.line["period"],"cost":self.cost,"before":self.line["before"]})
    }
}
async fn claim(db: &Pool) -> Result<Option<Job>> {
    let mut t = db.begin().await?;
    let Some(r)=q("SELECT * FROM jobs WHERE state IN ('ready','working') AND due<=? AND lease<=? ORDER BY due,id LIMIT 1 FOR UPDATE").bind(now()).bind(now()).fetch_optional(&mut *t).await? else{t.rollback().await?;return Ok(None)};
    let j = Job {
        jid: r.get("id"),
        oid: r.get("order_id"),
        uid: r.get("uid"),
        gen: r.get::<i64, _>("generation") + 1,
        unit: r.get("unit_no"),
        price: r.get("price"),
        cost: r.get("cost"),
        line: parse(r.get("payload"))?,
        step: r.get("step"),
        proof: parse(r.get("receipt"))?,
    };
    q("UPDATE jobs SET state='working',generation=?,lease=?,attempts=attempts+1,updated=? WHERE id=?").bind(j.gen).bind(now()+90000).bind(now()).bind(&j.jid).execute(&mut *t).await?;
    q("UPDATE orders SET state='开通中' WHERE id=? AND state='已冻结'")
        .bind(&j.oid)
        .execute(&mut *t)
        .await?;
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
async fn deliver(t: &mut Tx<'_>, j: &Job, h: &V) -> Result<String> {
    let a = &j.line;
    let external = field(h, "externalId", 80)?;
    let expires = num(h, "expires");
    if expires <= num(a, "before")
        || expires <= 0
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
            || (old["expires"] != a["before"] && old["expires"] != h["expires"])
        {
            return Err(conflict());
        }
        old
    } else {
        if !matches!(st(h, "status"), "已激活" | "运行中") || st(h, "ip").is_empty() {
            return Err(conflict());
        }
        json!({"id":id("I"),"externalId":external,"merchant":a["_merchant"],"pid":a["_pid"],"type":"rcs","offerId":a["offerId"],"name":a["name"],"region":a["region"],"spec":a["summary"],"image":a["image"],"created":when,"options":a["options"],"quantity":1,"auto":false})
    };
    if !j.renew() {
        if a["_alias"].is_string() { obj["_alias"] = a["_alias"].clone(); }
        if num(a,"trafficPackAmount") > 0 { obj["initialTrafficGB"] = a["trafficPackGB"].clone(); }
    }
    if !j.renew() && num(a,"dataDiskAmount") > 0 {
        obj["dataDisks"] = a["dataDisks"].clone();
        obj["dataDiskSummary"] = a["dataDiskSummary"].clone();
        obj["spec"] = json!(format!("{} · 数据盘 {}", st(a,"summary"), st(a,"dataDiskSummary")));
    }
    merge(&mut obj, h);
    if j.renew() && obj["status"] == "已暂停" {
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
fn merge(instance: &mut V, h: &V) {
    for k in ["ip", "image", "status", "powerStatus", "capabilities", "period", "expires"] {
        if !h[k].is_null() {
            instance[k] = h[k].clone()
        }
    }
    instance["syncedAt"] = json!(now());
}
async fn finish(db: &Pool, j: &Job, host: Option<V>, reason: &str) -> Result<()> {
    let mut t = db.begin().await?;
    lock(&mut t, j).await?;
    reconcile(&mut t,j,host,reason,"worker").await?;
    t.commit().await?;
    Ok(())
}

pub async fn manual(t: &mut Tx<'_>, actor:&str, jid:&str, v:&V) -> Result<V> {
    let r=q("SELECT * FROM jobs WHERE id=? AND state='manual' FOR UPDATE")
        .bind(jid).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
    let mut j=Job{jid:r.get("id"),oid:r.get("order_id"),uid:r.get("uid"),gen:r.get("generation"),
        unit:r.get("unit_no"),price:r.get("price"),cost:r.get("cost"),line:parse(r.get("payload"))?,
        step:r.get("step"),proof:json!({})};
    if j.uid==actor || !checkout::supported(&j.line) || j.jid!=jid {return Err(conflict());}
    let reason=field(v,"reason",200)?;
    let host=match st(v,"decision") {
        "release"=>None,
        "deliver"=>{
            let expires=num(v,"expires");
            let external=field(v,"externalId",60)?;
            let address=field(v,"address",160)?;
            let receipt=field(v,"reference",80)?;
            if expires<=now() || expires>now()+10*366*86_400_000i64 || external.parse::<u64>().ok().filter(|x|*x>0).map(|x|x.to_string()).as_deref()!=Some(external) {
                return Err(bad("请填写有效实例编号和到期日期"));
            }
            let disks = num(&j.line, "dataDiskAmount") > 0;
            if disks && v["disksDelivered"] != true {
                return Err(bad("请核实此实例已挂载订单内的全部数据盘"));
            }
            let traffic = num(&j.line,"trafficPackAmount") > 0;
            if traffic && v["trafficDelivered"] != true {
                return Err(bad("请核实此实例的加购流量包已经到账"));
            }
            j.proof=json!({"paid":true,"trafficDelivered":traffic,"invoiceId":receipt,"actor":actor,"manual":true,"disksDelivered":disks});
            q("UPDATE jobs SET remote_invoice=?,receipt=? WHERE id=?").bind(receipt)
                .bind(j.proof.to_string()).bind(jid).execute(&mut **t).await?;
            Some(json!({"externalId":external,"pid":j.line["_pid"],"period":j.line["period"],
                "status":"已激活","ip":address,"expires":expires,"capabilities":[]}))
        }
        _=>return Err(bad("请选择开通或释放")),
    };
    reconcile(t,&j,host,reason,actor).await?;
    Ok(json!({"id":jid}))
}

async fn reconcile(t: &mut Tx<'_>, j: &Job, host: Option<V>, reason: &str, actor:&str) -> Result<()> {
    let r = q("SELECT held,captured,released,total FROM orders WHERE id=? AND uid=? FOR UPDATE")
        .bind(&j.oid)
        .bind(&j.uid)
        .fetch_one(&mut **t)
        .await?;
    let (rid, cap, rel, cost, state, kind) = if let Some(h) = host {
        if j.proof["paid"] != true || st(&j.proof, "invoiceId").is_empty() {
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
        .bind(rid)
        .bind(kind)
        .bind(reason)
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
    audit(t,actor,kind,&j.jid,reason).await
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
            Ok(evidence)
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
    input["choice"].as_object_mut().ok_or_else(conflict)?.remove("_alias");
    input["choice"]["quantity"] = json!(1);
    input["config"] = offer.clone();
    remote::run(p, action, &input).await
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

    if j.line["_merchant"] != s.merchant {
        return Err(conflict());
    }
    let offer = market::fetch(s, st(&j.line, "offerId")).await?;
    let db = &s.db;
    if j.step == "待采购" {
        let mut choice = j.line.clone();
        choice.as_object_mut().ok_or_else(conflict)?.remove("_alias");
        choice["quantity"] = json!(1);
        let can = s.procurement.allows(&j.uid, &j.oid)
            && s.limit >= j.cost
            && j.cost <= j.price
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
            j.proof = supplier(s, j, "lookup_create", &offer).await?;
        }
        if st(&j.proof, "invoiceId").is_empty() || num(&j.proof, "cost") != j.cost {
            return Err(conflict());
        }
        step(db, j, "已创建").await?;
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
            {
                return Err(conflict());
            }
            step(db, j, "付款待确认").await?;
            let _ = supplier(s, j, "pay", &offer).await;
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
    if j.renew() && host["externalId"] != j.line["externalId"] {
        return Err(conflict());
    }
    finish(db, j, Some(host), "").await
}
pub async fn review(s: &App, actor: &str, jid: &str, v: &V) -> Result<V> {
    let reason = field(v, "reason", 240)?;
    let decision = field(v, "decision", 20)?;
    let mut t = s.db.begin().await?;
    let r =
        q("SELECT step,remote_invoice,receipt FROM jobs WHERE id=? AND state='review' FOR UPDATE")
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
    auth::confirm_owner(s, uid, v).await?;
    if o["policy"]["access"]==false || o["merchant"] != s.merchant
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
    if o["merchant"]=="ownedMofang" {return plugins::mofang::owned::observe(s,o,act).await;}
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
    if act!="sync" && o["policy"]["power"]==false{return Err(bad("电源操作未开放"));}
    if o["merchant"]==rain::MERCHANT {return Err(bad("此实例请通过工单申请操作"));}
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
    let ids = scalar::<_, String>(
        "SELECT id FROM orders WHERE state IN ('待支付','支付宝待付','待核款') AND expires<=? LIMIT 50 FOR UPDATE",
    )
    .bind(now())
    .fetch_all(&mut *t)
    .await?;
    for oid in ids {
        sales::cancel(&mut t, "system", &oid, "已过期").await?
    }
    q("DELETE FROM sessions WHERE expires<? LIMIT 200")
        .bind(now())
        .execute(&mut *t)
        .await?;
    q("UPDATE operations SET state='待核对',message='未收到确认，请同步状态' WHERE state='处理中' AND created<?").bind(now()-180000).execute(&mut *t).await?;
    t.commit().await?;
    Ok(())
}
async fn periodic(s: App) {
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        if maintain(&s).await.is_err() {
            eprintln!("maintenance deferred")
        }
        #[cfg(not(feature = "lab"))]
        if s.up.is_some() {
            let cutoff = now() - 3600000;
            if let Ok(Some(ts)) = scalar::<_, i64>("SELECT updated FROM config_store WHERE item=?")
                .bind(s.catalog_key)
                .fetch_optional(&s.db)
                .await
            {
                if ts < cutoff {
                    let _ = market::sync(&s, "system").await;
                }
            }
            if let Ok(rows)=q("SELECT uid,id FROM instances WHERE updated<? AND pending IS NULL AND JSON_UNQUOTE(JSON_EXTRACT(body,'$.merchant'))<>'rainyun' ORDER BY updated LIMIT 12").bind(now()-600000).fetch_all(&s.db).await{
 for r in rows{let _=action(&s,&r.get::<String,_>(0),&r.get::<String,_>(1),&json!({"action":"sync"}),&id("S")).await;}
 }
        }
    }
}
pub async fn background(s: App) {
    tokio::spawn(periodic(s.clone()));
    #[cfg(feature = "lab")]
    if env::var_os("LAB_NO_CLAIM").is_some() {
        return;
    }
    loop {
        match claim(&s.db).await {
            Ok(Some(mut j)) => {
                if execute(&s, &mut j).await.is_err() {
                    let _ = uncertain(&s.db, &j, "凭据或上游结果待核对，禁止重复发送").await;
                }
                continue;
            }
            Err(_) => eprintln!("queue unavailable"),
            _ => {}
        }
        tokio::time::sleep(Duration::from_millis(if cfg!(feature = "lab") {
            150
        } else {
            1200
        }))
        .await;
    }
}
