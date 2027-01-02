use super::*;

pub(super) fn has_payment(j:&Job)->bool {
    !st(&j.proof,"invoiceId").trim().is_empty() ||
        (j.line["_merchant"]==rain::MERCHANT && !st(&j.proof,"expenseId").trim().is_empty())
}

pub(super) fn due_at(base:i64,period:&str)->Option<i64>{
    let months=match period {
        "monthly"=>1,"quarterly"=>3,"semiannually"=>6,"annually"=>12,
        "biennially"=>24,"triennially"=>36,_=>return None,
    };
    let zone=chrono::FixedOffset::east_opt(8*3600)?;
    let start=chrono::DateTime::from_timestamp_millis(base)?.with_timezone(&zone);
    Some(start.checked_add_months(chrono::Months::new(months))?.timestamp_millis())
}

pub(super) fn validate(j:&Job,h:&V)->Result<()> {
    let expires=num(h,"expires");
    if j.line["_merchant"]!=rain::MERCHANT {
        let base=if j.renew(){num(&j.line,"before")}else{num(&j.proof,"created")};
        // Allow midnight billing and provisioning latency, never a rolling now()+month.
        if base<=0 || !due_at(base,st(&j.line,"period")).is_some_and(|due|due.abs_diff(expires)<=86400000) {
            return Err(conflict())
        }
    }
    if (!has_payment(j)&&!trial::verified(j)) || st(h,"externalId").trim().is_empty()
        || st(&j.line,"_merchant").is_empty() || st(&j.line,"_pid").is_empty() || st(&j.line,"period").is_empty()
        || j.line["_pid"]!=h["pid"] || j.line["period"]!=h["period"]
        || (!h["merchant"].is_null() && h["merchant"]!=j.line["_merchant"])
        || (!j.proof["externalId"].is_null() && j.proof["externalId"]!=h["externalId"])
        || (j.renew() && j.line["externalId"]!=h["externalId"])
        || expires<=now() || expires<=num(&j.line,"before") || expires>now()+10*366*86400000i64
        || (!j.renew() && st(h,"ip").parse::<std::net::IpAddr>().is_err()) {
        return Err(bad("请核实原单、付款凭据、主机、IP 和未来到期时间"));
    }
    Ok(())
}

pub(super) async fn claim_binding(t:&mut Tx<'_>,j:&Job)->Result<()> {
    let host=st(&j.proof,"externalId");
    let bill=st(&j.proof,"invoiceId");
    let expense=st(&j.proof,"expenseId");
    if !expense.is_empty(){
        if !bill.is_empty() || j.line["_merchant"]!=rain::MERCHANT {return Err(conflict())}
        // Store the unique expense claim separately. remote_invoice remains NULL.
        let key=format!("expense.{}",&hash(json!([j.line["_merchant"],expense.to_lowercase()]).to_string())[..52]);
        q("INSERT INTO config_store(item,body,updated) VALUES(?,?,?) ON DUPLICATE KEY UPDATE item=item")
            .bind(&key).bind(json!(j.jid).to_string()).bind(now()).execute(&mut **t).await?;
        if parse(scalar("SELECT body FROM config_store WHERE item=? FOR UPDATE").bind(key).fetch_one(&mut **t).await?)?!=j.jid {return Err(conflict())}
    }
    let key=st(&j.line,"_merchant");
    if connections::dynamic(key) && [bill,host].iter().any(|x|!x.is_empty()&&!x.parse::<u64>().is_ok_and(|n|n>0&&n.to_string()==*x)){return Err(conflict())}
    if !bill.is_empty(){connections::claim(t,key,"invoice",bill,&j.jid).await?}
    if !bill.is_empty() && q("SELECT id FROM jobs WHERE remote_invoice=? AND id<>? FOR UPDATE")
        .bind(connections::scoped(key,bill)).bind(&j.jid).fetch_optional(&mut **t).await?.is_some(){return Err(conflict())}
    if host.is_empty(){return Ok(())}
    if j.renew() {
        if j.line["externalId"]!=host {return Err(conflict())}
        return Ok(())
    }
    // Snapshot only for legacy claims. All new claims serialize on the unique
    // procurement_hosts key below, without taking every other worker's job lock.
    for row in q("SELECT payload,receipt FROM jobs WHERE state IN ('review','ready','working','manual','failed','frozen') AND id<>?")
        .bind(&j.jid).fetch_all(&mut **t).await? {
        let line=parse(row.get("payload"))?;
        let proof=parse(row.get("receipt"))?;
        if line["_merchant"]==j.line["_merchant"] && (proof["externalId"]==host || line["upstreamHost"]==host) {return Err(conflict())}
    }
    if q("SELECT id FROM instances WHERE external_id=? FOR UPDATE").bind(connections::scoped(key,host)).fetch_optional(&mut **t).await?.is_some(){return Err(conflict())}
    q("INSERT INTO procurement_hosts(merchant,host_id,job_id) VALUES(?,?,?) ON DUPLICATE KEY UPDATE job_id=job_id")
        .bind(st(&j.line,"_merchant")).bind(host).bind(&j.jid).execute(&mut **t).await?;
    if q("SELECT job_id FROM procurement_hosts WHERE merchant=? AND host_id=? AND job_id=? FOR UPDATE")
        .bind(st(&j.line,"_merchant")).bind(host).bind(&j.jid).fetch_optional(&mut **t).await?.is_none(){return Err(conflict())}
    Ok(())
}

pub(super) async fn save(t:&mut Tx<'_>,j:&Job)->Result<()> {
    q("UPDATE jobs SET receipt=?,remote_invoice=?,updated=? WHERE id=?")
        .bind(j.proof.to_string()).bind(j.proof["invoiceId"].as_str().map(|n|connections::scoped(st(&j.line,"_merchant"),n))).bind(now()).bind(&j.jid).execute(&mut **t).await?;
    Ok(())
}

// The caller holds the job row until both the wallet and the audit log commit.
pub(super) async fn second_review(t:&mut Tx<'_>,j:&mut Job,actor:&str,decision:&str,details:&V,note:&str)->Result<bool>{
    let fingerprint=hash(json!([j.jid,j.oid,j.uid,j.price,j.cost,j.line,decision,j.proof["expenseId"],j.proof["invoiceId"],j.proof["externalId"],details]).to_string());
    let prior=&j.proof["secondReview"];
    if prior["digest"]==fingerprint {
        if prior["actor"]==actor {return Err(bad("须由另一位管理员复核，单管理员站点请先增加授权管理员"))}
        audit(t,actor,"复核采购凭据",&j.jid,note).await?;
        return Ok(true)
    }
    j.proof["secondReview"]=json!({"digest":fingerprint,"actor":actor,"decision":decision,"details":details,"at":now()});
    save(t,j).await?;
    audit(t,actor,"申请独立复核",&j.jid,note).await?;
    Ok(false)
}

pub(super) fn waiting(j:&Job)->V{
    json!({"id":j.jid,"state":"pendingReview","message":"等待另一位管理员复核，单管理员站点请先增加授权管理员"})
}

pub(super) async fn bill(s:&App,j:&mut Job)->Result<Option<V>> {
    if connections::dynamic(st(&j.line,"_merchant")) || j.line["_merchant"]==rain::MERCHANT {return Ok(None)}
    if j.line["_merchant"]!=s.merchant || s.merchant.is_empty(){return Err(conflict())}
    #[cfg(not(feature="lab"))]
    {
        let Some(p)=s.up.as_ref() else {return Ok(None)};
        let Ok(owner)=remote::merchant_id(p).await else {return Ok(None)};
        if !j.proof["uid"].is_null() && j.proof["uid"]!=owner {return Err(conflict())}
        j.proof["uid"]=json!(owner);
    }
    if st(&j.proof,"invoiceId").is_empty(){
        if let Ok(found)=supplier(s,j,"lookup_create",&V::Null).await {
            if found["paid"]==true || found["candidates"].as_array().into_iter().flatten().any(|c|c["paid"]==true) {return Err(bad("查到可能已付账单，须先核对交付"))}
        }
        return Ok(None)
    }
    if !cfg!(feature="lab") && !st(&j.proof,"invoiceId").parse::<u64>().is_ok_and(|n|n>0 && n.to_string()==st(&j.proof,"invoiceId")) {return Err(conflict())}
    match supplier(s,j,"invoice",&V::Null).await {
        Ok(b) if b["invoiceId"]==j.proof["invoiceId"] && num(&b,"cost")==j.cost
            && (j.proof["externalId"].is_null() || b["externalId"]==j.proof["externalId"])=>Ok(Some(b)),
        Ok(_)=>Err(conflict()),
        Err(e) if e.chain().any(|cause|cause.to_string().contains("REVIEW") || cause.to_string().contains("SCHEMA"))=>Err(conflict()),
        Err(_)=>Ok(None)
    }
}

pub(super) fn renew_key(j:&Job)->String {
    format!("ry.renew.{}",&hash(json!([j.line["externalId"],j.line["before"]]).to_string())[..48])
}

// Read only. Missing fields, partial pages or a failed lookup never prove non-delivery.
async fn rain_unchanged(t:&mut Tx<'_>,j:&Job)->Result<bool>{
    use rain::provision as r;
    let intent=&j.proof["rainIntent"];
    let kind=rain::trial::kind(st(&j.line,"_pid"))?;
    if j.line["_merchant"]!=rain::MERCHANT || !intent.is_object(){return Err(conflict())}
    if j.renew(){
        let id=st(&j.line,"externalId").parse::<i64>()?;
        let info=r::detail(kind,id).await?;
        if info["Data"]["ID"]!=id || j.proof["externalId"]!=j.line["externalId"]
            || intent["before"]!=j.line["before"] {return Err(conflict())}
        return Ok(r::millis(&info["Data"]["ExpDate"])?==num(intent,"before"))
    }
    let base=vals(&intent["baseline"])?;
    if base.iter().any(|v|!v.as_i64().is_some_and(|n|n>0)){return Err(conflict())}
    let mut current=r::ids(kind).await?;
    if !j.proof["rainCandidates"].is_null(){
        for value in vals(&j.proof["rainCandidates"])? {
            current.push(value.as_i64().filter(|n|*n>0).ok_or_else(conflict)?);
        }
    }
    current.sort_unstable();
    current.dedup();
    for id in current {
        if base.contains(&json!(id)){continue}
        let host=id.to_string();
        let other=q("SELECT job_id FROM procurement_hosts WHERE merchant='rainyun' AND host_id=? AND job_id<>?")
            .bind(&host).bind(&j.jid).fetch_optional(&mut **t).await?;
        if other.is_some(){continue}
        let instance=q("SELECT body FROM instances WHERE external_id=? AND source_job<>?")
            .bind(&host).bind(&j.jid).fetch_optional(&mut **t).await?;
        let Some(row)=instance else{return Ok(false)};
        let body=parse(row.get("body"))?;
        if body["merchant"]!=rain::MERCHANT || body["externalId"]!=host {return Ok(false)}
    }
    Ok(true)
}

pub(super) async fn rain_release(t:&mut Tx<'_>,j:&Job,actor:&str,v:&V)->Result<V>{
    let at=j.proof["rainIntent"]["at"].as_i64().unwrap_or(num(&j.proof,"created"));
    if at<=0 || at>now()-72*3600000 || !j.proof["paymentUnknown"].as_bool().unwrap_or(false)
        || ["rainReceipt","renewedTo","verifiedDue","expenseId","invoiceId"].iter().any(|k|!j.proof[k].is_null())
        || (!j.renew() && !j.proof["externalId"].is_null()) {return Err(conflict())}
    let code=field(v,"verificationId",64)?;
    if !code.bytes().all(|c|c.is_ascii_alphanumeric() || matches!(c,b'-'|b'_'|b'.'|b'/')) {return Err(conflict())}
    let admins=gate::reviewers(t,&j.uid).await?;
    let prior=&j.proof["secondReview"];
    if admins.len()<2 || !admins.contains(actor) || (prior.is_object() &&
        (prior["decision"]!="release" || prior["details"]["verificationId"]!=code || !admins.contains(st(prior,"actor")))) {
        return Err(conflict())
    }
    if !rain_unchanged(t,j).await? {return Err(conflict())}
    audit(t,actor,"雨云未扣款核实编号",&j.jid,code).await?;
    Ok(json!({"verificationId":code,"result":"unchanged"}))
}

pub(super) async fn monitor(s:&App)->Result<()> {
    const DAY:i64=86400000;
    let rows=q("SELECT j.*,w.checked AS seen,w.released AS since,w.first_actor,w.second_actor
        FROM procurement_watch w JOIN jobs j ON j.id=w.job_id
        WHERE w.alerted=0 AND w.checked<? AND j.state='released' ORDER BY w.checked LIMIT 8")
        .bind(now()-300000).fetch_all(&s.db).await?;
    for row in rows {
        let mut j=read_job(&row)?;
        let since:i64=row.get("since");
        let at=now();
        let same=row.get::<Option<String>,_>("remote_invoice").as_deref()==j.proof["invoiceId"].as_str()
            && row.get::<&str,_>("first_actor")!=row.get::<&str,_>("second_actor")
            && j.proof["paid"]!=true && j.proof["priorPaid"]!=true;
        let rain=j.proof["rainIntent"].is_object();
        let result=if same && !rain {bill(s,&mut j).await} else {Ok(None)};
        let mut t=s.db.begin().await?;
        let changed=if rain && same {
            match rain_unchanged(&mut t,&j).await {
                Ok(unchanged)=>!unchanged,
                Err(_)=>{
                    // A read failure must not permanently silence future late-success checks.
                    q("UPDATE procurement_watch SET checked=? WHERE job_id=? AND checked=? AND alerted=0")
                        .bind(at).bind(&j.jid).bind(row.get::<i64,_>("seen")).execute(&mut *t).await?;
                    t.commit().await?;
                    continue
                }
            }
        }else{false};
        let alert= !same || changed || match &result {
            Ok(Some(b))=>b["paid"]!=false,
            Err(_)=>true,
            _=>false,
        };
        // A stale parallel observation cannot advance the counter or repeat a deletion.
        if q("UPDATE procurement_watch SET checked=?,alerted=? WHERE job_id=? AND alerted=0 AND checked=?")
            .bind(at).bind(if alert {at} else {0}).bind(&j.jid).bind(row.get::<i64,_>("seen"))
            .execute(&mut *t).await?.rows_affected()!=1 {continue}
        if alert {
            audit(&mut t,"worker","释放后发现付款或凭据冲突",&j.jid,"请立即核账，禁止自动补扣").await?;
        } else if !rain && j.proof["reserveCleared"].is_null() {
            let prior=&j.proof["unpaid"];
            let last=num(prior,"last");
            if let Some(b)=result.ok().flatten().filter(|b| b["unpaidVerified"]==true && b["verifiedHost"]==true
                && !st(&b,"externalId").is_empty() && !st(&j.proof,"uid").is_empty()
                && since>0 && since<=at) {
                let void=b["void"]==true;
                if void || last==0 || at-last>=DAY {
                    let first=if last==0 {at}else{num(prior,"first")};
                    let count=num(prior,"count")+1;
                    j.proof["externalId"]=b["externalId"].clone();
                    j.proof["unpaid"]=json!({"first":first,"last":at,"count":count});
                    audit(&mut t,"worker","释放后核实未付",&j.jid,if void{"已取消或失效，抵扣为零"}else{"未付，抵扣为零"}).await?;
                    if (void || (count>=3 && first>=since && at-first>=2*DAY && at-since>=3*DAY))
                        && q("DELETE FROM procurement_reserves WHERE job_id=? AND merchant=? AND cost=? AND settled=0")
                            .bind(&j.jid).bind(&s.merchant).bind(j.cost).execute(&mut *t).await?.rows_affected()==1 {
                        j.proof["reserveCleared"]=json!(at);
                        audit(&mut t,"worker","上游未付预留销账",&j.jid,&format!("成本 {} 分，未付 {} 次，终态 {}，不补扣",j.cost,count,void)).await?;
                    }
                    save(&mut t,&j).await?;
                }
            } else if !prior.is_null() || row.get::<i64,_>("seen")==0 {
                j.proof["unpaid"]=V::Null;
                save(&mut t,&j).await?;
                audit(&mut t,"worker","释放后证据不足",&j.jid,"保留预留，重计观察期").await?;
            }
        }
        t.commit().await?;
    }
    Ok(())
}

#[test]
fn monthly_delivery_requires_a_calendar_month() {
    let j=Job{jid:"j".into(),oid:"o".into(),uid:"u".into(),gen:1,unit:1,price:100,cost:90,
        line:json!({"_merchant":"starvm","_pid":"1","period":"monthly"}),step:"核实交付".into(),
        proof:json!({"invoiceId":"42","created":now()})};
    let mut h=json!({"pid":"1","period":"monthly","externalId":"2","ip":"192.0.2.1","expires":now()+86400000});
    assert!(validate(&j,&h).is_err());
    h["expires"]=json!(now()+90*86400000i64);
    assert!(validate(&j,&h).is_err());
}

#[test]
fn shanghai_month_end_and_leap_day(){
    let ms=|s:&str|chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis();
    for (start,period,end) in [
        ("2028-01-31T00:15:00+08:00","monthly","2028-02-29T00:15:00+08:00"),
        ("2028-02-29T23:59:00+08:00","annually","2029-02-28T23:59:00+08:00"),
        ("2027-11-30T12:00:00+08:00","quarterly","2028-02-29T12:00:00+08:00"),
        ("2027-02-01T00:00:00+08:00","monthly","2027-03-01T00:00:00+08:00"),
    ] {assert_eq!(due_at(ms(start),period),Some(ms(end)))}
    assert_eq!(due_at(now(),"unknown"),None);
}
