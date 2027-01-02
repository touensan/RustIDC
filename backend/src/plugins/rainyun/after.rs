// Positive-price orders with a contractual cooling-off period. The order lock
// arbitrates refunds and conversion. A committed send intent is never retried.
use super::*;
use provision as r;
pub(crate) mod receipt;
pub(crate) mod power;
pub(crate) mod maintenance;
pub fn is(a:&V)->bool{a["afterSale"]["enabled"]==true}
pub fn restricted(i:&V)->bool{is(i)&&i["afterSale"]["stage"]!="converted"}
pub async fn configure(t:&mut Tx<'_>,o:&mut V,v:&V,eval:&mut V)->Result<()>{
    let Some(c)=v.get("afterSale") else{return Ok(())};
    if o["merchant"]!=MERCHANT||!trial::machine(st(o,"family")){return Err(conflict())}
    if c["enabled"]==false{o["afterSale"]=V::Null;return Ok(())}
    if c["enabled"]!=true||!matches!(st(c,"channel"),"wallet"|"original"){return Err(bad("请检查售后设置"))}
    let kyc=v["requireKyc"].as_bool().unwrap_or(o["requireKyc"]==true);
    let mut cfg=json!({"enabled":true,"requireKyc":kyc,"strict":kyc&&c["strict"]==true,"channel":c["channel"]});
    for (name,min,max) in [("hours",1,720),("lead",1,43200),("days",1,3650),("count",1,100000)]{
        cfg[name]=json!(c[name].as_i64().filter(|n|(min..=max).contains(n)).ok_or_else(||bad("请检查售后时长、提前量、扣费与次数"))?)
    }
    // The customer's window is the full length. The lead only decides how early the
    // machine is renewed behind it, so that it never pauses when the first day ends.
    let mins=num(c,"hours")*60;
    if mins<=num(c,"lead"){return Err(bad("续费提前量须小于上游首段时长"))}
    let cost=r::trial_cost(st(o,"pid"),&o["_trialSpec"]["config"]).await?;
    let table=rules(t).await?;
    cfg["override"]=json!(c["override"]==true);
    cfg["productType"]=o["family"].clone();
    cfg["minutes"]=json!(mins);
    let params=if c["override"]==true{c}else{&table};
    for k in ["ratioBps","minimumFen"]{
        cfg[k]=json!(params[k].as_i64().unwrap_or(if k=="ratioBps"{20000}else{0}));
    }
    let fee=disclose(&mut cfg,cost,100000000)?;
    if cost>fee{
        eval["hasLossRisk"]=json!(true);
        eval["affectedCount"]=json!(1);
        eval["worstMarginFen"]=json!(num(eval,"worstMarginFen").min(fee-cost));
        eval["summary"]=json!(format!("{} 售后扣费 {fee} 分，首段实时报价 {cost} 分，退款将亏损。",st(eval,"summary")));
        eval["snapshotHash"]=json!(hash(json!([eval["snapshotHash"],o["id"],cfg,cost]).to_string()));
    }
    trial::key(t,true).await?;
    o["_trialSoldOut"]=json!(false);o["afterSale"]=cfg;
    Ok(())
}
pub(super) async fn notify(t:&mut Tx<'_>,oid:&str,msg:&str)->Result<()>{
    if q("UPDATE rain_after SET notice=? WHERE oid=? AND notice<>?").bind(msg).bind(oid).bind(msg).execute(&mut **t).await?.rows_affected()==0{return Ok(())}
    for admin in scalar::<_,String>("SELECT id FROM users WHERE role_code='admin'").fetch_all(&mut **t).await?{
        messages::push_system_in_tx(t,&admin,"system","雨云售后 · 紧急核查",&format!("{oid} {msg}"),oid).await?;
    }
    funds::email(t,&format!("{oid}:{msg}"),"雨云售后 · 紧急核查",&format!("{oid} {msg}")).await?;
    audit(t,"system","雨云售后",oid,msg).await
}
fn term(start:i64,months:i64)->Result<i64>{
    if !matches!(months,1|3|6|12){return Err(conflict())}
    let d=chrono::DateTime::from_timestamp_millis(start).ok_or_else(conflict)?.with_timezone(&chrono::FixedOffset::east_opt(28800).unwrap());
    Ok(d.checked_add_months(chrono::Months::new(months as u32)).ok_or_else(conflict)?.timestamp_millis())
}
pub async fn deliver(t:&mut Tx<'_>,oid:&str,a:&V,i:&mut V,at:i64,due:i64,checked:i64)->Result<()>{
    catalog::delivered(t,st(a,"offerId")).await?;
    let c=&a["afterSale"];
    let deadline=at+num(c,"minutes")*60000;
    let end=term(at,num(a,"_months"))?;
    let gate=gate::policy(t).await?;
    let first=q("SELECT oid FROM rain_after WHERE observation=1 AND refund_at=0 LIMIT 1 FOR UPDATE").fetch_optional(&mut **t).await?.is_none();
    let lead=if first{num(&gate,"observeMinutes").clamp(1,43200)}else{num(c,"lead")};
    let convert=deadline.min(due-lead*60000).max(at);
    if q("UPDATE rain_after SET rid=?,stage='window',deadline=?,upstream_due=?,customer_due=?,next_at=?,observation=? WHERE oid=? AND stage='held'").bind(st(i,"id")).bind(deadline).bind(due).bind(end).bind(convert).bind(first).bind(oid).execute(&mut **t).await?.rows_affected()!=1{return Err(conflict())}
    q("UPDATE rain_after SET calibrated=?,observe_at=?,reserve_fen=GREATEST(reserve_fen,?) WHERE oid=?").bind(checked).bind(convert).bind(checked).bind(oid).execute(&mut **t).await?;
    if checked<=0||checked>num(a,"_renewReserve"){
        notify(t,oid,"交付时续费报价缺失或超出预留，请立即核对").await?;
    }
    if i["hostUser"]==maintenance::UNVERIFIED{notify(t,oid,"请核对镜像与登录用户名").await?}
    i["expires"]=json!(end);i["_upDue"]=json!(due);
    i["afterSale"]=json!({"enabled":true,"stage":"window","deadline":deadline,"orderId":oid,"text":c["text"],"channel":c["channel"],"fee":c["fee"],"receipt":c["receipt"],"monthlyGB":c["monthlyGB"]});
    if i["trafficBytes"].is_number(){i["trafficUpdated"]=json!(at)}
    if due<at+lead*60000{notify(t,oid,"上游到期提前，续费余量不足。客户承诺不变，请立即核对。").await?}
    Ok(())
}
pub async fn refund(t:&mut Tx<'_>,uid:&str,oid:&str)->Result<Option<(i64,String)>>{
    let Some(row)=q("SELECT * FROM rain_after WHERE oid=? FOR UPDATE").bind(oid).fetch_optional(&mut **t).await? else{return Ok(None)};
    let a=parse(row.get("policy"))?;let c=&a["afterSale"];
    let rid:&str=row.get("rid");
    let mut i=parse(scalar("SELECT body FROM instances WHERE id=? AND uid=? FOR UPDATE").bind(rid).bind(uid).fetch_one(&mut **t).await?)?;
    gate::locked(t,MERCHANT).await?;
    let at=now();
    if a["confirmedAt"].is_number(){return Err(bad("已确认收货，不能因个人原因退款"))}
    if row.get::<&str,_>("stage")=="sent"&&at<row.get::<i64,_>("deadline"){return Err(bad("实例正在更新到期时间，请一分钟后再申请退订"))}
    if row.get::<&str,_>("stage")!="window"||at>=row.get::<i64,_>("deadline"){return Err(bad("当前无法自助退款，服务故障请联系支持"))}
    trial::verified(t,uid).await?;
    let subject:String=scalar("SELECT subject FROM rain_claims WHERE oid=? FOR UPDATE").bind(oid).fetch_one(&mut **t).await?;
    let rows=q("SELECT a.oid FROM rain_after a JOIN rain_claims c ON a.oid=c.oid WHERE a.refund_at>=? AND (c.uid=? OR (?<>'' AND (c.subject=? OR c.uid IN (SELECT s.uid FROM rain_subjects s LEFT JOIN identity_attempts p ON p.id=s.attempt LEFT JOIN enterprise_kyc e ON e.id=s.attempt WHERE s.subject=? AND ((p.state='passed' AND p.verified_at IS NOT NULL) OR e.status='approved'))))) FOR UPDATE").bind(at-num(c,"days")*86400000).bind(uid).bind(&subject).bind(&subject).bind(&subject).fetch_all(&mut **t).await?;
    if rows.len() as i64>=num(c,"count"){return Err(bad("已达售后退款次数上限"))}
    disable(t,oid,rid,&mut i,at).await?;
    Ok(Some((num(c,"fee"),st(c,"channel").to_owned())))
}
pub async fn merchant_refund(t:&mut Tx<'_>,oid:&str,full:bool)->Result<()>{
    let Some(row)=q("SELECT rid,stage FROM rain_after WHERE oid=? FOR UPDATE").bind(oid).fetch_optional(&mut **t).await? else{return Ok(())};
    let stage:&str=row.get("stage");
    if matches!(stage,"converted"|"stop"|"stopped"|"closed"){return Ok(())}
    if !full||!matches!(stage,"window"|"review"){return Err(bad("请先核对转正状态，未转正的订单须全额退款"))}
    let rid:&str=row.get("rid");
    let mut i=parse(scalar("SELECT body FROM instances WHERE id=? FOR UPDATE").bind(rid).fetch_one(&mut **t).await?)?;
    disable(t,oid,rid,&mut i,now()).await?;
    q("UPDATE rain_after SET refund_at=0,observation=0 WHERE oid=?").bind(oid).execute(&mut **t).await?;
    Ok(())
}
async fn disable(t:&mut Tx<'_>,oid:&str,rid:&str,i:&mut V,at:i64)->Result<()>{
    i["afterSale"]["stage"]=json!("refunded");i["active"]=json!(false);i["auto"]=json!(false);
    if let Some(m)=i.as_object_mut().unwrap().remove("_maintenance"){
        q("UPDATE operations SET state='已取消',message='已申请退款' WHERE id=? AND state='处理中'").bind(st(&m,"op")).execute(&mut **t).await?;
        i["maintenance"]=V::Null;
    }
    i["_loginGrant"]=V::Null;
    i["_lifecycle"]=json!("cancelled");i["suspendReason"]=json!("after_refund");i["status"]=json!("售后退款，已停用");i["capabilities"]=json!([]);i["_credential"]=V::Null;
    q("UPDATE instances SET body=?,updated=? WHERE id=?").bind(i.to_string()).bind(at).bind(rid).execute(&mut **t).await?;
    q("UPDATE rain_after SET stage='stop',refund_at=?,reserve_fen=0,next_at=? WHERE oid=?").bind(at).bind(at).bind(oid).execute(&mut **t).await?;
    Ok(())
}
async fn block(db:&Pool,oid:&str,msg:&str,review:bool)->Result<()>{
    let mut t=db.begin().await?;
    gate::locked(&mut t,MERCHANT).await?;
    // Before the deadline the customer may still return the machine, so keep retrying
    // instead of handing the order to staff.
    q("UPDATE rain_after SET stage=IF(stage='window' AND ((? AND (deadline<=? OR JSON_EXTRACT(policy,'$.confirmedAt') IS NOT NULL)) OR upstream_due+43200000<=?), 'review',stage),next_at=? WHERE oid=?").bind(review).bind(now()).bind(now()).bind(now()+60000).bind(oid).execute(&mut *t).await?;
    notify(&mut t,oid,msg).await?;
    t.commit().await?;Ok(())
}
async fn step(s:&App,oid:&str)->Result<()>{
    let mut t=s.db.begin().await?;
    q("SELECT id FROM orders WHERE id=? FOR UPDATE").bind(oid).fetch_one(&mut *t).await?;
    let row=q("SELECT * FROM rain_after WHERE oid=? FOR UPDATE").bind(oid).fetch_one(&mut *t).await?;
    let stage:&str=row.get("stage");
    let at=now();
    if row.get::<i64,_>("next_at")>at||!matches!(stage,"stop"|"stopped"|"window"|"sent"){return Ok(())}
    let rid:&str=row.get("rid");
    let mut i=parse(scalar("SELECT body FROM instances WHERE id=? FOR UPDATE").bind(rid).fetch_one(&mut *t).await?)?;
    let a=parse(row.get("policy"))?;
    let id=st(&i,"externalId").parse::<i64>()?;
    let due:i64=row.get("upstream_due");
    let end:i64=row.get("customer_due");
    if i["_claim"]!=oid||i["merchant"]!=MERCHANT||id<=0{return Err(conflict())}
    let renewed=a["converted"].is_number();
    if stage=="window"&&renewed{
        if !a["confirmedAt"].is_number(){return Ok(())}
        // Already paid for the whole term. Receipt closes the order without another charge.
        settled(&mut i)?;
        let check=i["_trafficStart"].is_number();
        q("UPDATE instances SET body=?,updated=? WHERE id=?").bind(i.to_string()).bind(at).bind(rid).execute(&mut *t).await?;
        q("UPDATE rain_after SET stage='converted',reserve_fen=0,next_at=? WHERE oid=?").bind(if check{at+1000}else{0}).bind(oid).execute(&mut *t).await?;
        t.commit().await?;return Ok(())
    }
    if stage=="window"&&at<row.get::<i64,_>("observe_at")&&!a["confirmedAt"].is_number(){return Ok(())}
    let kind=trial::kind(st(&a,"_pid"))?;
    let info=r::detail(kind,id).await?;let d=&info["Data"];
    if d["ID"]!=id||d["Plan"]["region"]!=a["zone"]||["CPU","Memory","Disk"].iter().any(|k|d[*k]!=a["_trialSpec"][*k])||d["PlanID"]!=trial::plan(st(&a,"_pid"))?||d["AutoRenew"]!=false{return Err(conflict())}
    if matches!(stage,"stop"|"stopped"){
        if d["Try"]!=!renewed{return Err(conflict())}
        let mut next="stopped";
        if d["Status"]=="running"{
            if stage=="stop"&&at-row.get::<i64,_>("next_at")>=0&&row.get::<i64,_>("refund_at")<at-60000{notify(&mut t,oid,"退款后仍未确认停机，请立即核查").await?}
            if stage=="stopped"{notify(&mut t,oid,"已退款主机再次开机，正在重新关机").await?}
            next="stop";
            r::halt(kind,id,row.get::<i64,_>("refund_at")<at-180000).await?;
        }else if d["Status"]=="creating"{
            next="stop";
            if at-row.get::<i64,_>("refund_at")>=600000{notify(&mut t,oid,"退款后仍在重装，等待停机，请立即核查").await?}
        }else if !matches!(st(d,"Status"),"stopped"|"shutdown"|"off"){return Err(conflict())}
        if next=="stopped"&&(renewed||now()>=due){next="closed"}
        // The supplier only takes back a paid term on its own site, within seven days.
        if next=="closed"&&renewed{notify(&mut t,oid,&format!("客户已退订，机器已关机。请在 7 天内到雨云控制台退订{} {id}，再到“退款管理 - 雨云工单”登记。",match kind{"rbm"=>"物理机","rgs"=>"游戏云",_=>"云服务器"})).await?}
        q("UPDATE rain_after SET stage=?,next_at=? WHERE oid=?").bind(next).bind(now()+30000).bind(oid).execute(&mut *t).await?;
        t.commit().await?;return Ok(())
    }
    let actual=r::millis(&d["ExpDate"])?;
    if stage=="sent"{
        if actual<=due||d["Try"]!=false{return Err(conflict())}
        let months=num(&a,"_months");
        let base=if (term(due,months)?-actual).abs()<60000{"首段到期顺延"}else if (term(row.get("sent_at"),months)?-actual).abs()<60000{"续费时刻起算"}else{"起算待核实"};

        let short=(end-actual).max(0);
        let note=format!("{}{}，流量字节 {} → {}，上游少 {} 天。",if row.get::<i8,_>("observation")==1{"首单观察，"}else{""},base,i["trafficBytes"],d["TrafficBytes"],(short+86399999)/86400000);
        receipt::renewed(&mut i,at);
        receipt::sample(&mut i,d,at);
        let check=num(&a,"_nominalBytes")>0;
        if check{i["_trafficStart"]=json!(at);}
        i["_upDue"]=json!(actual);
        i["_converted"]=json!(at);
        if i["status"]=="商家续费延误"{i["status"]=json!(if d["Status"]=="running"{"运行中"}else{"已关机"})}
        // A renewal ahead of the deadline leaves the customer's return window open.
        let confirmed=a["confirmedAt"].is_number();
        if confirmed{settled(&mut i)?}
        let mut policy=a.clone();policy["converted"]=json!(at);
        q("UPDATE instances SET body=?,updated=? WHERE id=?").bind(i.to_string()).bind(at).bind(rid).execute(&mut *t).await?;
        let next=if !confirmed{row.get::<i64,_>("deadline").max(at)}else if check{at+300000}else{0};
        q("UPDATE rain_after SET stage=?,policy=?,reserve_fen=0,next_at=?,upstream_due=? WHERE oid=?").bind(if confirmed{"converted"}else{"window"}).bind(policy.to_string()).bind(next).bind(actual).bind(oid).execute(&mut *t).await?;
        q("UPDATE orders SET cost=cost+? WHERE id=?").bind(row.get::<i64,_>("spent")).bind(oid).execute(&mut *t).await?;
        if short>0||row.get::<i8,_>("observation")==1{notify(&mut t,oid,&note).await?}
        t.commit().await?;return Ok(())
    }
    if actual!=due||at>=due+43200000||d["Try"]!=true||i["afterSale"]["stage"]!="window"{return Err(conflict())}
    let months=num(&a,"_months");
    if !allowed(){return Err(bad("本站采购未授权"))}
    allow(s,MERCHANT).await?;
    let cost=renew_cost(kind,id,months,st(&a["options"],"ip")).await?;
    if cost<=0||cost>num(&a,"_renewReserve"){return Err(bad("转正报价超过预留金额"))}
    let lock=gate::locked(&mut t,MERCHANT).await?;
    let c=gate::policy(&mut t).await?;
    if c["enabled"]!=true||c["renewEnabled"]!=true||lock.get::<i8,_>("stopped")!=0{return Err(bad("转正开关已停"))}
    let mut spent=cost;
    let sent=q("SELECT spent FROM rain_after WHERE sent_at>=? FOR UPDATE").bind(at.div_euclid(86400000)*86400000).fetch_all(&mut *t).await?;
    for x in &sent{spent=spent.checked_add(x.get("spent")).ok_or_else(conflict)?}
    if spent>num(&c,"renewFen")||sent.len() as i64>=num(&c,"renewCount"){return Err(bad("转正超过每日限额"))}
    let balance=r::balance().await?;
    let enough=if funds::rolling(&c){balance.saturating_sub(gate::trial_pending(&mut t).await?)>=cost}else{balance.saturating_sub(gate::usage(&mut t,MERCHANT).await?.1)>=gate::threshold(&mut t).await?};
    if !enough{
        q("UPDATE rain_after SET calibrated=?,next_at=? WHERE oid=?").bind(cost).bind(now()+60000).bind(oid).execute(&mut *t).await?;
        if now()>=due{
            i["afterSale"]["merchantFault"]=json!(true);
            i["status"]=json!("商家续费延误");
            q("UPDATE instances SET body=?,updated=? WHERE id=?").bind(i.to_string()).bind(now()).bind(rid).execute(&mut *t).await?;
            notify(&mut t,oid,"商家充值延误，已过期。请立即全额退款或补偿，不扣折旧。").await?;
        }else{notify(&mut t,oid,"转正余额不足，未发送续费，正在复查余额").await?}
        t.commit().await?;return Ok(())
    }
    if now()>=due+43200000{return Err(conflict())}
    q("UPDATE rain_after SET stage='sent',sent_at=?,spent=?,next_at=? WHERE oid=?").bind(now()).bind(cost).bind(now()+1000).bind(oid).execute(&mut *t).await?;
    t.commit().await?;
    let _=r::request(&format!("product/{kind}/{id}/renew/"),&V::Null,Some(&json!({"duration":months}))).await;
    Ok(())
}
fn settled(i:&mut V)->Result<()>{
    i["afterSale"]["stage"]=json!("converted");
    if !list(&i["capabilities"]).contains(&json!("renew")){i["capabilities"].as_array_mut().ok_or_else(conflict)?.push(json!("renew"))}
    Ok(())
}
pub async fn process(s:&App,oid:&str)->Result<()>{
    receipt::confirm(s,None,oid).await?;
    if let Err(e)=step(s,oid).await{
        let msg=match e.downcast_ref::<Fault>(){Some(f) if f.1=="INVALID"=>f.2,_=>"关机或转正未确认，请立即核对实例到期及状态，禁止重复续费"};
        block(&s.db,oid,msg,e.downcast_ref::<Fault>().is_some_and(|f|f.1=="CONFLICT"||f.2=="转正报价超过预留金额")).await?;
    }
    Ok(())
}
pub async fn run(s:&App,mut stop:tokio::sync::watch::Receiver<bool>){
    let mut usage=stop.clone();
    tokio::join!(async{
        loop{tokio::select!{_=usage.changed()=>break,_=tokio::time::sleep(Duration::from_secs(3))=>{let _=power::tick(s).await;let _=maintenance::tick(s).await;let _=receipt::tick(s).await;}}}
    },async{
    loop{
        tokio::select!{_=stop.changed()=>break,_=tokio::time::sleep(std::time::Duration::from_secs(2))=>{}}
        if let Ok(ids)=scalar::<_,String>("SELECT oid FROM rain_after WHERE stage IN ('window','sent','stop','stopped') AND next_at<=? ORDER BY deadline,oid LIMIT 24").bind(now()).fetch_all(&s.db).await{
            for oid in ids{if *stop.borrow(){return}let _=process(s,&oid).await;}
        }
    }
    });
}
/// A paid later term waits for staff, and the machine stops if nobody notices.
pub async fn renewal_due(t:&mut Tx<'_>,oid:&str,before:i64)->Result<()>{
    let due=chrono::DateTime::from_timestamp_millis(before).ok_or_else(conflict)?.with_timezone(&chrono::FixedOffset::east_opt(28800).unwrap()).format("%Y-%m-%d %H:%M");
    let text=format!("{oid} 客户已付款续费，机器 {due}（北京时间）到期。请在此之前到雨云续费，再到订单里核销。");
    for admin in scalar::<_,String>("SELECT id FROM users WHERE role_code='admin'").fetch_all(&mut **t).await?{
        messages::push_system_in_tx(t,&admin,"system","待人工续费",&text,oid).await?;
    }
    funds::email(t,&format!("{oid}:renewal"),"待人工续费",&text).await
}
// A later term of a delivered machine has no after-sale window of its own. The
// quote already proved ownership and that receipt was confirmed.
pub fn orderable(a:&V)->bool{
    is(a)||a["_merchant"]==MERCHANT&&!trial::is(a)&&num(a,"quantity")==1&&num(a,"before")>0
        &&!st(a,"instanceId").is_empty()&&!st(a,"externalId").is_empty()
}
pub fn only()->bool{secret("catalog.mode").is_some_and(|s|s=="rain-after")}
// The file wins. A panel install can turn purchasing on with a plain switch instead.
fn purchase()->Option<V>{
    if let Some(v)=secret("rain.purchase"){return parse(v).ok()}
    if env::var("RUSTIDC_RAINYUN_PURCHASE").ok()?!="on"{return None}
    Some(json!({"enabled":true,"acceptOrders":true,"origin":endpoints::site().ok()?}))
}
pub fn allowed()->bool{
    if cfg!(feature="rain-rehearsal"){return false}
    let Some(c)=purchase()else{return false};
    c["enabled"]==true&&endpoints::site().is_ok_and(|origin|c["origin"]==origin)
}
pub fn visible(o:&V)->bool{
    if (is(o)||o["rainTrial"]["enabled"]==true)&&(o["_trialSoldOut"]==true||o["trialSupport"]!="yes"){return false}
    !only()||o["merchant"]==MERCHANT&&trial::machine(st(o,"family"))&&is(o)
}
pub async fn renew_cost(kind:&str,id:i64,months:i64,ip:&str)->Result<i64>{
    if id<=0||!matches!(months,1|3|6|12){return Err(conflict())}
    let mut query=json!({"scene":"renew","duration":months,"product_id":id,"with_eip_num":1});
    if !address(ip){return Err(conflict())}
    if ip!="ipv4"{query["with_eip_flags"]=json!(ip)}
    let quote=r::request(&format!("product/{kind}/price"),&query,None).await?;
    if quote["detail"].get("coupon_value").is_some_and(|x|r::fen(x).ok()!=Some(0)){return Err(conflict())}
    let cost=r::fen(&quote["price"])?;
    if !(1..=1000000000).contains(&cost){return Err(conflict())}
    Ok(cost)
}
pub const TIERS:&str="rain.after.tiers";
pub fn disclose(c:&mut V,cost:i64,paid:i64)->Result<i64>{
    let ratio=num(c,"ratioBps");
    let min=num(c,"minimumFen");
    if !(0..=1000000).contains(&ratio)||!(0..=100000000).contains(&min)||paid<=0||!(1..=1000000000).contains(&cost){return Err(bad("请核对折旧费倍率和最低金额"))}
    let fee=((cost*ratio+9999)/10000).max(min).min(paid);
    let mins=num(c,"minutes");
    c["fee"]=json!(fee);
    let channel=if c["channel"]=="wallet"{"其余款项退至余额"}else{"其余款项登记原路退款，由人工办理"};
    let duration=match (mins/60,mins%60){
        (0,m)=>format!("{m} 分钟"),(h,0)=>format!("{h} 小时"),(h,m)=>format!("{h} 小时 {m} 分钟")
    };
    let text=format!("开通后 {duration}内可退订，扣除折旧费 {:.2} 元，{channel}。\n超过 {duration}未申请退订，系统自动确认收货。也可以提前在实例页确认。\n确认收货（含自动确认）后，不再接受个人原因退款。\n退订后立即停机，数据不保留，请先备份。\n同一账号或实名主体每 {} 天可自助退订 {} 次。\n因本站或机房故障导致的问题，由本站负责处理。",fee as f64/100.,num(c,"days"),num(c,"count"));
    c["receipt"]=json!(true);c["minutes"]=json!(mins);c["text"]=json!(text);c["version"]=json!(hash(text));
    Ok(fee)
}
pub fn matches(o:&V,rules:&V)->bool{
    !is(o)||o["afterSale"]["override"]==true||o["afterSale"]["ratioBps"]==rules["ratioBps"].as_i64().unwrap_or(20000)&&num(&o["afterSale"],"minimumFen")==num(rules,"minimumFen")
}
pub async fn rules(t:&mut Tx<'_>)->Result<V>{
    scalar::<_,String>("SELECT body FROM config_store WHERE item=? LOCK IN SHARE MODE").bind(TIERS).fetch_optional(&mut **t).await?.map(parse).transpose().map(|x|x.unwrap_or(V::Null))
}
pub async fn update_rules(t:&mut Tx<'_>,v:&V,actor:&str)->Result<()>{
    let mut value=rules(t).await?;
    if !value.is_object(){value=json!({})}
    for (name,max) in [("ratioBps",1000000),("minimumFen",100000000),("reserveBps",10000),("toleranceFen",100000000)]{
        value[name]=json!(v[name].as_i64().filter(|x|(0..=max).contains(x)).ok_or_else(||bad("请核对倍率、最低扣费、容差和预留比例"))?);
    }
    for (name,default,min,max) in [("stockMinutes",10,5,1440),("quoteMinutes",360,5,43200),("quoteGapMs",600,100,5000),("gatewayLimit",5,1,10000),("firstDayGB",30,1,1000000),("soldPercent",75,1,100),("dropPercent",30,1,100),("markupBps",0,0,1000000),("unverifiedLimit",3,1,1000000)]{
        let n=v.get(name).unwrap_or(&value[name]).as_i64().unwrap_or(default);
        if !(min..=max).contains(&n){return Err(bad("请检查同步频率、骤减保护、加价及限购数量"))}
        value[name]=json!(n);
    }
    value["syncEnabled"]=json!(v["syncEnabled"].as_bool().unwrap_or(value["syncEnabled"]==true));
    if v["identityNote"].is_string(){value["identityNote"]=json!(field(v,"identityNote",120)?)}
    if let Some(words)=v.get("blockedWords"){
        let words=vals(words)?;
        if words.len()>100||words.iter().any(|w|w.as_str().is_none_or(|x|x.trim().is_empty()||x.len()>100)){return Err(bad("请检查禁用词"))}
        value["blockedWords"]=json!(words);
    }
    if let Some(regions)=v.get("regions"){
        let mut names=HashSet::new();
        let mut mapped=vec![];
        for region in vals(regions)?{
            let zone=field(region,"zone",32)?;
            if !names.insert(zone)||!region["enabled"].is_boolean()||!address(st(region,"ip"))||st(region,"note").chars().count()>120{return Err(bad("请核对地区规则和 IP 类型"))}
            mapped.push(json!({"zone":zone,"enabled":region["enabled"],"ip":region["ip"],"requireKyc":region["requireKyc"]!=false,"note":st(region,"note")}))
        }
        value["regions"]=json!(mapped);
        if !names.is_empty(){value["source"]=json!(field(v,"source",120)?);value["date"]=json!(field(v,"date",20)?)}
        for raw in scalar::<_,String>("SELECT body FROM offers WHERE pid LIKE 'ry.rcs.%' OR pid LIKE 'ry.rbm.%' OR pid LIKE 'ry.rgs.%' ORDER BY id FOR UPDATE").fetch_all(&mut **t).await?{
            let mut o=parse(raw)?;let prev=o.clone();apply_region(&mut o,&value);
            if o!=prev{
                if (is(&o)||o["rainTrial"]["enabled"]==true)&&(o["trialSupport"]!="yes"||o["trialIp"]!=prev["trialIp"]){o["active"]=json!(false)}
                market::store_offer(t,&mut o,false).await?;
            }
        }
    }
    save(t,TIERS,&value).await?;
    audit(t,actor,"售后折旧规则",TIERS,&value.to_string()).await
}
#[test]
fn later_terms_stay_orderable(){
    let line=json!({"_merchant":MERCHANT,"quantity":1,"before":9,"instanceId":"i","externalId":"7"});
    assert!(orderable(&line));
    assert!(orderable(&json!({"afterSale":{"enabled":true}})));
    for (k,v) in [("_merchant",json!("other")),("quantity",json!(2)),("before",json!(0)),("instanceId",V::Null),("externalId",json!("")),("rainMode",json!("trial"))]{
        let mut a=line.clone();a[k]=v;
        assert!(!orderable(&a),"{k}");
    }
}
#[test]
fn tiers_and_calendar(){
    let mut c=json!({"ratioBps":20000,"minutes":1440});
    for n in [100,500,1000,2000,3000]{assert_eq!(disclose(&mut c,n,20000).unwrap(),n*2)}
    c["ratioBps"]=json!(10201);
    assert_eq!(disclose(&mut c,101,500).unwrap(),104);
    c["minimumFen"]=json!(199);
    assert_eq!(disclose(&mut c,101,120).unwrap(),120);
    for n in [1,3,6,12]{assert!(term(now(),n).unwrap()>now()+n*27*86400000);}
    assert!(term(now(),2).is_err());
}
pub fn accepting()->bool{
    allowed()&&purchase().is_some_and(|v|v["acceptOrders"]==true)
}
pub fn apply_region(o:&mut V,rules:&V){
    if !trial::machine(st(o,"family"))||o["merchant"]!=MERCHANT{return}
    let region=list(&rules["regions"]).iter().find(|r|!st(o,"zone").is_empty()&&r["zone"]==o["zone"]);
    if is(o){
        let required=region.is_none()||o["_kycOverride"].as_bool().unwrap_or_else(||region.is_none_or(|r|r["requireKyc"]!=false));
        o["requireKyc"]=json!(required);
        o["afterSale"]["requireKyc"]=json!(required);
        if !required{o["afterSale"]["strict"]=json!(false)}
    }
    o["trialSupport"]=json!(match region{Some(r) if r["enabled"]==true=>"yes",Some(_)=>"no",None=>"unknown"});
    o["trialIp"]=if o["_planIp"].is_string(){o["_planIp"].clone()}else{region.map_or(V::Null,|r|r["ip"].clone())};
    o["trialNote"]=if o["zone"]=="cn-sx1"||o["trialIp"]=="sx_bgpip"{json!("使用 HTTP 或 HTTPS 搭建网站前，域名需先加入白名单。")}else{region.map_or(V::Null,|r|r["note"].clone())};
}
// Dedicated IPv4 types that may open with an after-sale window. Residential
// addresses, IPv6 and shared NAT cannot.
pub fn address(ip:&str)->bool{
    !ip.is_empty()&&ip.len()<=32&&ip.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'_')&&!matches!(ip,"home_ip"|"ipv6"|"nat")
}
pub fn check_ip(o:&V,a:&V)->Result<()>{
    if o["trialSupport"]!="yes"||a["ipCount"]!=1||a["quantity"]!=1||!address(st(&a["options"],"ip")){
        return Err(bad("请选择单个独立 IP"))
    }
    Ok(())
}
#[tokio::test]
#[ignore="fresh database and loopback mock"]
async fn catalog_mysql()->Result<()>{
    use std::sync::atomic::{AtomicUsize,Ordering::SeqCst};
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_")&&secret("rainyun.key").as_deref()==Some("fixture"));
    migrate(&db).await?;
    migrate(&db).await?;
    let s=Arc::new(Server{db:db.clone(),mofang:false,catalog_key:"catalog",provider_name:"fixture",up:None,origin:String::new(),procurement:Procurement::Closed,limit:0,merchant:"fixture".into(),guest_slots:tokio::sync::Semaphore::new(1),hash_slots:tokio::sync::Semaphore::new(1),remote_slots:tokio::sync::Semaphore::new(2)});
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let path=config_root().join("rain.mock.port");
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_file(&self.0);}}
    let _guard=Cleanup(path.clone());
    std::fs::write(path,listener.local_addr()?.port().to_string())?;
    let count=Arc::new(AtomicUsize::new(6));let n=count.clone();
    let mode=Arc::new(AtomicUsize::new(0));let fault=mode.clone();
    let attempts=Arc::new(AtomicUsize::new(0));let total=attempts.clone();
    let app=Router::new().fallback(axum::routing::get(move |uri:Uri,h:axum::http::HeaderMap|{
        assert!(!h.contains_key("authorization")&&h.contains_key("x-api-key")==uri.path().ends_with("/price"));
        let n=n.load(SeqCst);let fault=fault.clone();let total=total.clone();
        async move{
            let data=match uri.path(){
                "/product/rcs/plans"=>json!((1..=n).map(|id|json!({"id":id,"cpu":1,"memory":1024,"machine":"m","is_selling":true,"price":12,"chinese":"fixture","region":if id==2{"foreign"}else{"local"},"available_stock":if id==3{0}else{3},"ip_prices":{"":1},"disk_selling":if id==1&&fault.load(SeqCst)==31{V::Null}else if id==1&&matches!(fault.load(SeqCst),30|32){json!([])}else{json!(["ssd"])},"disk_size":{"ssd":30},"disk_price":{"ssd":1}})).collect::<Vec<_>>()),
                "/product/rcs/os-templates"=>json!([{"id":1,"is_available":true,"os_type":"linux","region":"local","chinese_name":"Debian 12"},{"id":2,"is_available":true,"os_type":"linux","region":"foreign","chinese_name":"Debian 12"}]),
                "/product/rbm/models"=>json!([
                    {"id":1,"cpu":48,"memory":64,"storage":480,"machine":"generic","plan_name":"2650v4","is_selling":true,"price":100,"chinese":"标准型v4","region":"local","available_stock":2,"hide_on_empty":false,"ip_prices":{"":5,"extra":1},"ip_selling":[""],"net_in":50,"net_out":20,"traffic_base_gb":100,"charge_type":"package_traffic","traffic_price":{"100":100}},
                    {"id":2,"cpu":8,"memory":16,"storage":500,"machine":"generic","plan_name":"old","is_selling":true,"price":100,"chinese":"Old","region":"local","available_stock":0,"hide_on_empty":true,"ip_prices":{"":5}},
                    {"id":3,"cpu":8,"memory":16,"storage":500,"machine":"generic","plan_name":"far","is_selling":true,"price":100,"chinese":"Far","region":"cn-sz1","available_stock":4,"ip_prices":{"":5}}]),
                "/product/rbm/os-templates"=>json!([{"id":9,"is_available":true,"os_type":"linux","region":"local","machine":"other,generic","chinese_name":"Debian 12"},{"id":10,"is_available":true,"os_type":"macos","region":"local","machine":"macmini","chinese_name":"macOS"}]),
                "/product/rbm/price"=>{
                    if fault.load(SeqCst)==33{return (StatusCode::BAD_REQUEST,Json(json!({"code":30093})))}
                    json!({"price":if uri.query().unwrap_or_default().contains("scene=try"){30}else{68},"detail":{"default_price":105,"coupon_value":0}})
                }
                "/product/rcs/price"=>{
                    let q=uri.query().unwrap_or_default();
                    total.fetch_add(1,SeqCst);
                    let f=fault.load(SeqCst);
                    if f==30&&q.contains("plan_id=1"){return (StatusCode::BAD_GATEWAY,Json(json!({"code":50201})))}
                    if f==1&&q.contains("plan_id=2"){return (StatusCode::BAD_GATEWAY,Json(json!({"code":50201})))}
                    if f==2&&!q.contains("plan_id=1"){return (StatusCode::BAD_GATEWAY,Json(json!({"code":50202})))}
                    if matches!(f,429|444|401){
                        fault.store(0,SeqCst);return (StatusCode::from_u16(f as u16).unwrap(),Json(json!({"code":f})))
                    }
                    json!({"price":if q.contains("scene=try"){1}else if q.contains("plan_id=4"){15}else{9},"detail":{"default_price":13}})
                }
                _=>panic!("unexpected route")
            };
            (StatusCode::OK,Json(json!({"code":200,"data":data})))
        }
    }));
    tokio::spawn(async move{let _=axum::serve(listener,app).await;});
    let rows=(1..=6).map(|id|json!({"family":"rcs","plan_id":id,"with_eip_num":1,"ui_trial":true,"region":if id==2{"foreign"}else{"local"}})).collect::<Vec<_>>();
    let v=json!({"catalog":rows,"source":"fixture","date":"2027-01-01","publish":true,"regions":[{"zone":"foreign","requireKyc":false}],"recommended":[2]});
    mode.store(30,SeqCst);
    let initial=catalog::sync(&s,&v,"system").await?;
    assert_eq!(initial["count"],7);assert_eq!(initial["empty"],2);
    let item=||scalar::<_,String>("SELECT body FROM offers WHERE pid='ry.rcs.1'").fetch_one(&db);
    let mut out=parse(item().await?)?;
    assert!(out["stock"]==0&&out["cost"]==1300&&st(&out,"spec").contains("30 GB"));
    customer_view::offer(&mut out);assert!(out["soldOut"]==true&&out["stock"]==0);
    mode.store(0,SeqCst);
    let first=catalog::sync(&s,&v,"system").await?;
    assert_eq!(first["count"],7);assert_eq!(first["listed"],6);assert_eq!(first["empty"],1);
    let second=catalog::sync(&s,&v,"system").await?;
    assert_eq!(second["changed"],0);
    for code in [31,32]{
        mode.store(code,SeqCst);
        let x=catalog::sync(&s,&json!({"action":"stock"}),"system").await?;
        assert!(x["count"]==7&&x["empty"]==2&&x["priced"]==0);
        mode.store(0,SeqCst);
        let x=catalog::sync(&s,&json!({"action":"stock"}),"system").await?;
        assert!(x["count"]==7&&x["empty"]==1&&x["priced"]==1);
    }
    mode.store(1,SeqCst);
    let partial=catalog::sync(&s,&v,"system").await?;
    assert_eq!(partial["pending"],json!(["ry.rcs.2"]));assert_eq!(partial["listed"],6);
    assert_eq!(catalog::status(&db).await?["responses"][0]["code"],50201);
    mode.store(2,SeqCst);
    assert!(catalog::sync(&s,&v,"system").await.is_err());
    assert_eq!(catalog::status(&db).await?["result"],partial);
    attempts.store(0,SeqCst);
    mode.store(429,SeqCst);
    let resumed=catalog::sync(&s,&v,"system").await?;
    assert_eq!(resumed["priced"],5);assert_eq!(attempts.load(SeqCst),9);
    assert_eq!(catalog::status(&db).await?["responses"][0]["http"],429);
    mode.store(401,SeqCst);
    assert!(catalog::sync(&s,&v,"system").await.is_err());
    mode.store(444,SeqCst);
    assert_eq!(catalog::sync(&s,&v,"system").await?["changed"],0);
    assert_eq!(catalog::status(&db).await?["responses"][0]["http"],444);
    // A dedicated server sells like any other model, with its own facts.
    let sold=parse(scalar("SELECT body FROM offers WHERE pid='ry.rbm.1'").fetch_one(&db).await?)?;
    assert!(sold["active"]==true&&sold["family"]=="rbm"&&sold["afterSale"]["fee"]==6000&&sold["afterSale"]["productType"]=="rbm");
    assert_eq!(sold["_trialSpec"],json!({"CPU":48,"Memory":64,"Disk":480}));
    assert!(st(&sold,"spec").starts_with("48 线程")&&cpu_label(&sold)=="双路 Intel Xeon E5-2650 v4");
    let (menu,_)=options(&s,&sold).await?;
    let ids=|key:&str|list(&menu).iter().find(|x|x["key"]==key).map(|x|list(&x["values"]).iter().map(|v|st(v,"id").to_owned()).collect::<Vec<_>>()).unwrap_or_default();
    assert_eq!((ids("os"),ids("ip"),ids("disk_type")),(vec!["9".to_string()],vec!["ipv4".to_string()],vec![]));
    assert_eq!(setting(&db,"rain.facts").await?["ry.rbm.1"]["packs"],json!([{"gb":100,"fen":10000}]));
    for pid in ["ry.rbm.2","ry.rbm.3"]{assert!(q("SELECT id FROM offers WHERE pid=?").bind(pid).fetch_optional(&db).await?.is_none())}
    // A missing permission keeps the last price and never blocks cloud servers.
    mode.store(33,SeqCst);
    let limited=catalog::sync(&s,&v,"system").await?;
    assert_eq!(limited["pending"],json!(["ry.rbm.1"]));assert_eq!(limited["listed"],6);
    assert!(setting(&db,"rain.auth.block").await?["blocked"]!=true);
    mode.store(0,SeqCst);
    assert_eq!(catalog::sync(&s,&v,"system").await?["changed"],0);
    count.store(3,SeqCst);
    assert!(catalog::sync(&s,&json!({"action":"stock"}),"system").await.is_err());
    assert_eq!(catalog::status(&db).await?["count"],7);
    count.store(7,SeqCst);
    let mut t=db.begin().await?;
    let mut rules=rules(&mut t).await?;rules["syncEnabled"]=json!(true);save(&mut t,TIERS,&rules).await?;
    t.commit().await?;
    let added=catalog::sync(&s,&json!({"action":"stock"}),"system").await?;
    assert_eq!(added["count"],8);assert_eq!(added["priced"],1);
    let mut t=db.begin().await?;
    let mut uid=String::new();
    for raw in scalar::<_,String>("SELECT body FROM offers ORDER BY pid").fetch_all(&mut *t).await?{
        let mut o=parse(raw)?;
        let mut a=json!({"options":{"ip":"ipv4"},"ipCount":1,"quantity":1,"offerId":o["id"],"version":o["version"],"afterSale":o["afterSale"]});
        check_ip(&o,&a)?;
        a["options"]["ip"]=json!("home_ip");assert!(check_ip(&o,&a).is_err());
        a["options"]["ip"]=json!("ipv4");
        if o["remote"]==2{
            assert_eq!(o["requireKyc"],false);assert_eq!(o["recommended"],true);
            uid="unverified".into();
            for id in ["one","two","three"]{trial::claim(&mut t,&uid,id,&a).await?}
            assert!(trial::claim(&mut t,&uid,"four",&a).await.is_err());
            q("INSERT INTO identity_attempts(id,uid,request_hash,provider_hash,consent_at,state,verified_at) VALUES('verified',?,'h','p',1,'passed',2)").bind(&uid).execute(&mut *t).await?;
            trial::personal(&mut t,&uid,"verified","fixture").await?;
            trial::claim(&mut t,&uid,"verified-order",&a).await?;
            let merged:i64=scalar("SELECT COUNT(*) FROM rain_claims WHERE uid=? AND subject<>''").bind(&uid).fetch_one(&mut *t).await?;
            assert_eq!(merged,4);
        }else{
            assert_eq!(o["requireKyc"],true);
            assert!(trial::claim(&mut t,"another","no",&a).await.is_err());
        }
        apply_region(&mut o,&V::Null);assert_eq!(o["requireKyc"],true);
        if o["remote"]==3{assert!(!catalog::available(&o))}
    }
    assert!(!uid.is_empty());
    Ok(())
}
