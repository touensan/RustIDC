// The contractual cutoff never moves. Confirmation only advances the worker's next wakeup.
use super::*;

pub fn terms(a:&mut V,rules:&V){
    let gb=num(a,"_nominalBytes")/1073741824;
    let c=&mut a["afterSale"];
    if gb>0{
        let first=rules["firstDayGB"].as_i64().unwrap_or(30);
        let first_line=if gb>first{format!("开通首日流量约 {first} GB，以实例页为准。")}else{"开通首日流量以实例页为准。".into()};
        let mut lines=st(c,"text").lines().map(str::to_owned).collect::<Vec<_>>();
        let idx=lines.len().min(1);
        lines.insert(idx,format!("{first_line}确认收货后，每月流量为 {gb} GB。"));
        let text=lines.join("\n");
        c["monthlyGB"]=json!(gb);c["firstDayGB"]=json!(first);
        c["version"]=json!(hash(&text));c["text"]=json!(text);
    }
}
pub fn renewed(i:&mut V,at:i64){
    i["_renewedAt"]=json!(at);
    for k in ["trafficBytes","trafficUpdated","trafficToday","trafficReset","_fullSnapshotAt","_trafficAttempt"]{
        i.as_object_mut().unwrap().remove(k);
    }
}
pub fn sample(i:&mut V,d:&V,at:i64)->bool{
    if at<num(i,"trafficUpdated").max(num(i,"_renewedAt")){return false}
    let Some(left)=d["TrafficBytes"].as_u64() else{return false};
    i["trafficBytes"]=json!(left);i["trafficUpdated"]=json!(at);
    i["trafficToday"]=json!(d["TrafficBytesToday"].as_u64());
    i["trafficReset"]=json!(r::millis(&d["TrafficResetDate"]).ok().filter(|v|*v>0));
    true
}
pub fn notice(i:&V)->String{
    let a=&i["afterSale"];
    if a["receipt"]!=true{return String::new()}
    let Some(dt)=chrono::DateTime::from_timestamp_millis(num(a,"deadline")) else{return String::new()};
    let when=dt.with_timezone(&chrono::FixedOffset::east_opt(28800).unwrap()).format("%Y-%m-%d %H:%M:%S");
    let mut msg=format!("售后期截止 {when}（北京时间），到时未申请退订将自动确认收货。可在实例页提前确认，确认后不再接受个人原因退款。");
    let monthly=num(a,"monthlyGB");
    if monthly>0{
        let remaining=i["trafficBytes"].as_u64().map(|n|format!("剩余 {:.2} GB",n as f64/1073741824.)).unwrap_or_else(||"以实例页为准".to_string());
        msg+=&format!("首日流量{remaining}。确认收货后，每月流量为 {monthly} GB。");
    }
    msg
}
pub async fn confirm(s:&App,owner:Option<&str>,oid:&str)->Result<V>{
    let mut t=s.db.begin().await?;
    let uid:String=scalar("SELECT uid FROM orders WHERE id=? FOR UPDATE").bind(oid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    if owner.is_some_and(|u|u!=uid){return Err(missing())}
    let row=q("SELECT rid,stage,deadline,policy FROM rain_after WHERE oid=? FOR UPDATE").bind(oid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    let stage:&str=row.get("stage");
    let deadline:i64=row.get("deadline");
    let mut policy=parse(row.get("policy"))?;
    if owner.is_none()&&stage!="window"{return Ok(V::Null)}
    if matches!(stage,"stop"|"stopped"|"closed"){return Err(bad("退款已受理，无法确认收货"))}
    if policy["confirmedAt"].is_number(){return Ok(json!({"confirmedAt":policy["confirmedAt"],"deadline":deadline}))}
    let at=now();
    if owner.is_none()&&(stage!="window"||at<deadline||policy["afterSale"]["receipt"]!=true){return Ok(V::Null)}
    if stage!="window"||policy["afterSale"]["receipt"]!=true{return Err(bad("此订单暂不可确认收货"))}
    let rid:&str=row.get("rid");
    let mut i=parse(scalar("SELECT body FROM instances WHERE id=? AND uid=? FOR UPDATE").bind(rid).bind(&uid).fetch_one(&mut *t).await?)?;
    if i["_claim"]!=oid||i["afterSale"]["orderId"]!=oid||i["afterSale"]["stage"]!="window"{return Err(conflict())}
    let active=owner.is_some()&&at<deadline;
    let method=if active{"customer"}else{"automatic"};
    for v in [&mut policy,&mut i["afterSale"]]{
        v["confirmedAt"]=json!(at);v["confirmedBy"]=json!(method);
    }
    q("UPDATE rain_after SET policy=?,next_at=? WHERE oid=?").bind(policy.to_string()).bind(at).bind(oid).execute(&mut *t).await?;
    q("UPDATE instances SET body=?,updated=? WHERE id=?").bind(i.to_string()).bind(at).bind(rid).execute(&mut *t).await?;
    audit(&mut t,if active{&uid}else{"system"},if active{"客户确认收货"}else{"自动确认收货"},oid,"已进入续费队列").await?;
    t.commit().await?;
    Ok(json!({"confirmedAt":at,"deadline":deadline}))
}

// A committed timestamp is a cross-process lease, also throttling failed reads.
pub async fn refresh(s:&App,rid:&str,owner:Option<&str>)->Result<bool>{
    read_snapshot(s,rid,owner,false).await
}
pub(crate) async fn read_snapshot(s:&App,rid:&str,owner:Option<&str>,periodic:bool)->Result<bool>{
    fetch(s,rid,owner,periodic,false).await
}
pub(super) async fn fetch(s:&App,rid:&str,owner:Option<&str>,periodic:bool,power:bool)->Result<bool>{
    let at=now();
    let mut t=s.db.begin().await?;
    let body=parse(scalar("SELECT body FROM instances WHERE id=? AND (? IS NULL OR uid=?)").bind(rid).bind(owner).bind(owner).fetch_optional(&mut *t).await?.ok_or_else(missing)?)?;
    let oid=st(&body,"_claim").to_owned();
    if oid.is_empty(){return Ok(false)}
    let row=q("SELECT policy,stage,next_at FROM rain_after WHERE oid=? FOR UPDATE").bind(&oid).fetch_one(&mut *t).await?;
    let check=owner.is_none();
    if !matches!(row.get::<&str,_>("stage"),"window"|"converted")||check&&(row.get::<&str,_>("stage")!="converted"||row.get::<i64,_>("next_at")>at||row.get::<i64,_>("next_at")==0){return Ok(false)}
    let a=parse(row.get("policy"))?;
    if check&&(num(&a,"_nominalBytes")<=0||num(&body,"_trafficStart")==0){
        q("UPDATE rain_after SET next_at=0 WHERE oid=?").bind(&oid).execute(&mut *t).await?;
        t.commit().await?;
        return Ok(false)
    }
    let mut i=parse(scalar("SELECT body FROM instances WHERE id=? AND pending IS NULL AND (? IS NULL OR uid=?) FOR UPDATE").bind(rid).bind(owner).bind(owner).fetch_optional(&mut *t).await?.ok_or_else(missing)?)?;
    if i["_claim"]!=oid||i["merchant"]!=MERCHANT{return Err(conflict())}
    let start=num(&i,"_trafficStart");
    let id=st(&i,"externalId").parse::<i64>()?;
    if id<=0{return Err(conflict())}
    if !syncable(&i) {
        if check{
            q("UPDATE rain_after SET next_at=? WHERE oid=?").bind(at+300000).bind(&oid).execute(&mut *t).await?;
            t.commit().await?;
        }
        return Ok(false)
    }
    // Failed page reads throttle further page reads, not the next scheduled sync.
    let lease=if periodic{60000}else{300000};
    // Generic operation receipts also set syncedAt but do not contain the whole detail.
    let next=(num(&i,"_trafficAttempt")+lease).max(num(&i,"_fullSnapshotAt")+300000);
    if if power{at<num(&i,"_powerCheck")+9000}else{at<next}{
        if check{q("UPDATE rain_after SET next_at=? WHERE oid=?").bind(next).bind(&oid).execute(&mut *t).await?;t.commit().await?}
        return Ok(false)
    }
    if check{q("UPDATE rain_after SET next_at=? WHERE oid=?").bind(at+300000).bind(&oid).execute(&mut *t).await?;}
    i["_trafficAttempt"]=json!(at);
    if power{i["_powerCheck"]=json!(at)}
    q("UPDATE instances SET body=? WHERE id=?").bind(i.to_string()).bind(rid).execute(&mut *t).await?;
    t.commit().await?;
    if setting(&s.db,"rain.auth.block").await?["blocked"]==true{return Ok(false)}
    let _slot=s.remote_slots.acquire().await?;
    let (kind,plan)=trial::target(st(&a,"_pid"))?;
    let reply=match wire::limited(75,r::detail(kind,id)).await{
        Err(e) if e.downcast_ref::<Fault>().is_some_and(|f|f.1=="POWER_BUSY")=>return Ok(false),
        result=>result?,
    };
    let d=&reply["Data"];
    if d["ID"]!=id||d["PlanID"]!=plan||d["Plan"]["region"]!=a["zone"]{return Err(conflict())}
    let mut t=s.db.begin().await?;
    let stage:String=scalar("SELECT stage FROM rain_after WHERE oid=? FOR UPDATE").bind(&oid).fetch_one(&mut *t).await?;
    let current=q("SELECT body,uid FROM instances WHERE id=? AND external_id=? AND pending IS NULL FOR UPDATE").bind(rid).bind(id.to_string()).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    let uid:&str=current.get("uid");
    let mut i=parse(current.get("body"))?;
    let old_ip=st(&i,"ip").to_owned();
    if !matches!(stage.as_str(),"window"|"converted")||i["_claim"]!=oid||num(&i,"_trafficAttempt")!=at||num(&i,"_trafficStart")!=start||owner.is_some_and(|u|uid!=u)||i["externalId"]!=id.to_string()
        ||!merge_snapshot_at(&mut i,&reply,id,plan,at){return Ok(false)}
    i["_fullSnapshotAt"]=json!(at);
    if i["ip"]!=old_ip{
        messages::push_system_in_tx(&mut t,uid,"order","公网地址变更",&format!("实例 {rid} 的公网地址已经更新，请前往实例页查看并更新解析。"),rid).await?;
        audit(&mut t,"worker","公网地址变更",rid,&format!("{} → {}",hash(&old_ip),hash(st(&i,"ip")))).await?;
    }
    // A machine renewed ahead of its deadline has already used some of the new allowance.
    let early=num(&a,"converted")>0&&num(&a,"converted")<num(&a,"confirmedAt");
    let need=num(&a,"_nominalBytes")/if early{2}else{1};
    if num(&i,"trafficUpdated")==at&&start>0&&stage=="converted"&&(num(&i,"trafficBytes")>=need||at>=start+1800000){
        if num(&i,"trafficBytes")<need{notify(&mut t,&oid,"续费超过 30 分钟，剩余流量低于套餐流量，请查看使用记录与补充情况").await?}
        q("UPDATE rain_after SET next_at=0 WHERE oid=?").bind(&oid).execute(&mut *t).await?;
        i.as_object_mut().unwrap().remove("_trafficStart");
    }
    q("UPDATE instances SET body=?,updated=? WHERE id=?").bind(i.to_string()).bind(now()).bind(rid).execute(&mut *t).await?;
    t.commit().await?;Ok(true)
}
pub async fn tick(s:&App)->Result<()>{
    if let Some(rid)=scalar::<_,String>("SELECT a.rid FROM rain_after a JOIN instances i ON i.id=a.rid WHERE a.stage='converted' AND i.pending IS NULL AND a.next_at>0 AND a.next_at<=? ORDER BY a.next_at LIMIT 1").bind(now()).fetch_optional(&s.db).await?{
        refresh(s,&rid,None).await?;
    }
    Ok(())
}
#[test]
fn usage_contract(){
    let mut i=json!({"afterSale":{"receipt":true,"deadline":1800000000000i64,"text":"确认收货"}});
    terms(&mut i,&V::Null);assert!(!notice(&i).contains("流量")&&!st(&i["afterSale"],"text").contains("流量"));
    i["_nominalBytes"]=json!(100*1073741824i64);
    terms(&mut i,&V::Null);assert!(st(&i["afterSale"],"text").contains("30 GB"));
    assert!(sample(&mut i,&json!({"TrafficBytes":300}),15));
    assert!(!sample(&mut i,&json!({"TrafficBytes":2}),14));
    i["_renewedAt"]=json!(20);
    assert!(!sample(&mut i,&json!({"TrafficBytes":3}),19));
    assert!(!sample(&mut i,&V::Null,21));assert_eq!(i["trafficUpdated"],15);
}

#[test]
fn monthly_terms(){
    for gb in [0i64,20,30,50,100]{
        let mut i=json!({"_nominalBytes":gb*1073741824,"afterSale":{"minutes":1440,"days":30,"count":1,"channel":"wallet","ratioBps":20000}});
        disclose(&mut i["afterSale"],100,2000).unwrap();
        terms(&mut i,&V::Null);
        let text=st(&i["afterSale"],"text");
        assert!(text.starts_with("开通后 24 小时内")&&!text.contains("0 分钟"));
        assert_eq!(text.contains("首日流量约"),gb>30);
        assert_eq!(text.contains("首日流量"),gb>0);
        if gb>0{assert!(text.lines().nth(1).unwrap().ends_with(&format!("每月流量为 {gb} GB。")))}
        assert_eq!(text.matches("个人原因退款").count(),1);
    }
}
