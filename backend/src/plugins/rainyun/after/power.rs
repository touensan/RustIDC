// Save a non-replayable intent before sending. The refund lock covers the final
// eligibility check through the one POST, never the quota retry delay.
use super::*;
const BUSY:&str="操作繁忙，请稍后再试";
const ACCEPTED:&str="正在核对电源指令";
const VERIFY:&str="电源指令已提交，正在核对状态";
// Dedicated hardware takes minutes to shut down or start.
const SLOW:&str="电源指令已提交，物理机开关机需要几分钟";
const UNKNOWN:&str="电源指令结果暂未确认，请稍后核对状态";
const REBOOT:&str="重启指令已提交，请稍后连接确认";

pub(super) fn busy(e:&anyhow::Error)->bool{
    e.downcast_ref::<Fault>().is_some_and(|f|f.1=="POWER_BUSY")
}
fn eligible(i:&V,act:&str)->bool{
    is(i)&&syncable(i)&&trial::machine(st(i,"family"))&&i["policy"]["power"]!=false&&i["listing"].is_null()
        &&i["_claim"].is_string()&&i["_claim"]==i["afterSale"]["orderId"]
        &&matches!(act,"start"|"stop"|"reboot"|"reset"|"reinstall")&&list(&i["capabilities"]).contains(&json!(act))
}
pub(super) async fn locked(t:&mut Tx<'_>,uid:&str,rid:&str,old:&V,act:&str)->Result<V>{
    let oid=st(old,"_claim");
    let row=q("SELECT stage,policy FROM rain_after WHERE oid=? AND rid=? FOR UPDATE").bind(oid).bind(rid).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    let stage:&str=row.get("stage");
    if stage=="sent"{return Err(bad("正在确认续费，请稍后再试"))}
    if !matches!(stage,"window"|"converted"){return Err(conflict())}
    let body=scalar::<_,String>("SELECT i.body FROM instances i JOIN jobs j ON i.source_job=j.id AND j.instance_id=i.id AND j.state='done' AND j.order_id=? WHERE i.uid=? AND i.id=? AND i.external_id=? AND i.pending IS NULL FOR UPDATE")
        .bind(oid).bind(uid).bind(rid).bind(st(old,"externalId")).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    let i=parse(body)?;
    let policy=parse(row.get("policy"))?;
    if !allowed()||!eligible(&i,act)||i["_claim"]!=oid||i["externalId"]!=old["externalId"]||i["pid"]!=old["pid"]||i["pid"]!=policy["_pid"]||i["afterSale"]["stage"]!=stage||wire::blocked(t).await?{
        return Err(bad("当前无法操作该实例，请稍后再试"))
    }
    Ok(i)
}

pub(super) async fn finish(t:&mut Tx<'_>,op:&str,uid:&str,rid:&str,act:&str,state:&str,msg:&str)->Result<()>{
    let changed=q("UPDATE operations SET state=?,message=? WHERE id=? AND state='处理中'").bind(state).bind(msg).bind(op).execute(&mut **t).await?;
    if changed.rows_affected()==1{audit(t,uid,act,rid,msg).await?}
    Ok(())
}
pub(crate) async fn action(s:&App,uid:&str,rid:&str,o:&V,act:&str,key:&str)->Result<V>{
    if !eligible(o,act)||!allowed()||ensure_writes().is_err(){return Err(bad("当前无法操作该实例"))}
    let op=format!("A{}",&hash(format!("{uid}/{key}"))[..32]);
    let mut t=s.db.begin().await?;
    let i=locked(&mut t,uid,rid,o,act).await?;
    if i["_maintenance"].is_object(){return Err(bad("正在处理其他操作，请稍后再试"))}
    if let Some(row)=q("SELECT instance_id,action_name FROM operations WHERE id=? FOR UPDATE").bind(&op).fetch_optional(&mut *t).await?{
        if row.get::<&str,_>("instance_id")!=rid||row.get::<&str,_>("action_name")!=act{return Err(conflict())}
        return Ok(json!({"id":op}))
    }
    let at=now();
    if q("SELECT id FROM operations WHERE uid=? AND instance_id=? AND created>? AND action_name IN ('start','stop','reboot') AND state IN ('处理中','待核对','已下发') LIMIT 1 FOR UPDATE")
        .bind(uid).bind(rid).bind(at-60000).fetch_optional(&mut *t).await?.is_some(){return Err(bad("已有电源操作，请稍后再试"))}
    q("INSERT INTO operations VALUES(?,?,?,?,'处理中',?,?)").bind(&op).bind(uid).bind(rid).bind(act).bind(ACCEPTED).bind(at).execute(&mut *t).await?;
    t.commit().await?;
    let result=wire::limited(90,dispatch(s,uid,rid,&i,act,&op,at)).await;
    if let Err(e)=result{
        if e.downcast_ref::<Fault>().is_some_and(|f|f.1=="POWER_UNCERTAIN"){return Ok(json!({"id":op}))}
        let msg=if busy(&e){BUSY}else{"操作未下发，请核对实例状态后再试"};
        let mut t=s.db.begin().await?;
        finish(&mut t,&op,uid,rid,act,"未下发",msg).await?;
        t.commit().await?;
        return Err(bad(msg))
    }
    Ok(json!({"id":op}))
}
async fn wait_slot(start:i64)->Result<()>{
    if now()-start>=9800{return Err(fail(429,"POWER_BUSY",BUSY))}
    tokio::time::sleep(Duration::from_millis(200)).await;
    Ok(())
}
async fn dispatch(s:&App,uid:&str,rid:&str,i:&V,act:&str,op:&str,at:i64)->Result<()>{
    let (kind,id)=loop{
        match control_binding(s,i,true).await{
            Err(e) if busy(&e)=>wait_slot(at).await?,
            v=>break v?,
        }
    };
    if !trial::machine(&kind){return Err(conflict())}
    loop{
        let mut t=s.db.begin().await?;
        if locked(&mut t,uid,rid,i,act).await?["_maintenance"].is_object(){return Err(conflict())}
        if now()-at>45000{return Err(conflict())}
        let sent=control_send(s,&kind,id,act,"",true).await;
        if sent.as_ref().is_err_and(busy){
            t.rollback().await?;
            wait_slot(at).await?;
            continue
        }
        let (state,msg)=match (act,sent.is_ok()){
            ("reboot",true)=>("已下发",REBOOT),
            ("reboot",false)=>("待核对","重启结果暂未确认，请稍后连接核对"),
            (_,true)=>("处理中",if kind=="rbm"{SLOW}else{VERIFY}),
            (_,false)=>("处理中",UNKNOWN),
        };
        if finish(&mut t,op,uid,rid,act,state,msg).await.is_err()||t.commit().await.is_err(){
            return Err(fail(503,"POWER_UNCERTAIN",UNKNOWN))
        }
        return Ok(())
    }
}

// A running machine cannot prove that a reboot happened. Only converge explicit
// on/off targets from a fresh, identity-checked detail response.
pub(crate) async fn tick(s:&App)->Result<()>{
    let at=now();
    q("UPDATE operations SET state='待核对',message=? WHERE state='处理中' AND message IN (?,?,?) AND created<=?")
        .bind(UNKNOWN).bind(ACCEPTED).bind(VERIFY).bind(UNKNOWN).bind(at-60000).execute(&s.db).await?;
    q("UPDATE operations SET state='待核对',message=? WHERE state='处理中' AND message=? AND created<=?")
        .bind(UNKNOWN).bind(SLOW).bind(at-900000).execute(&s.db).await?;
    let rows=q("SELECT id,uid,instance_id,action_name FROM operations WHERE state='处理中' AND message IN (?,?,?) AND created<=? ORDER BY created LIMIT 16")
        .bind(VERIFY).bind(SLOW).bind(UNKNOWN).bind(at-7000).fetch_all(&s.db).await?;
    for row in rows{
        let uid:&str=row.get("uid");
        let rid:&str=row.get("instance_id");
        let act:&str=row.get("action_name");
        let expected=match act{"start"=>"运行中","stop"=>"已关机",_=>continue};
        if !receipt::fetch(s,rid,Some(uid),false,true).await.unwrap_or(false){continue}
        let current=views::instance(&s.db,uid,rid).await?;
        if current["status"]==expected{
            let mut t=s.db.begin().await?;
            finish(&mut t,row.get("id"),uid,rid,act,"已完成",expected).await?;
            t.commit().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) async fn quota_cases(db:&Pool)->Result<()>{
    let fill=|n:usize|q("UPDATE config_store SET body=? WHERE item='rain.auth.window'").bind(json!({"calls":vec![now();n]}).to_string()).execute(db);
    fill(75).await?;
    assert!(wire::quota(None,75).await.is_err_and(|e|busy(&e)));
    wire::quota(None,90).await?;
    wire::quota(None,100).await?;
    fill(89).await?;
    let (a,b)=tokio::join!(wire::quota(None,90),wire::quota(None,90));
    assert_ne!(a.is_ok(),b.is_ok());
    for cap in [75,90]{assert!(wire::quota(None,cap).await.is_err_and(|e|busy(&e)))}
    wire::quota(None,100).await?;
    fill(100).await?;
    for cap in [75,90]{assert!(wire::quota(None,cap).await.is_err_and(|e|busy(&e)))}
    assert!(tokio::time::timeout(Duration::from_millis(100),wire::quota(None,100)).await.is_err());
    // A missing row and an existing row take different locks. Neither may deadlock.
    for reset in ["DELETE FROM config_store WHERE item='rain.auth.window'","UPDATE config_store SET body='{}' WHERE item='rain.auth.window'"]{
        q(reset).execute(db).await?;
        let calls=(0..24).map(|_|tokio::spawn(wire::quota(None,100))).collect::<Vec<_>>();
        for call in calls{call.await??}
        assert_eq!(setting(db,"rain.auth.window").await?["calls"].as_array().map(Vec::len),Some(24));
    }
    // Callers go on to assert the exhausted window.
    fill(100).await?;
    Ok(())
}
