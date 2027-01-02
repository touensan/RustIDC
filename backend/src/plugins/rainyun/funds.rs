// Confirmed wallet receipts are a conservative lower bound. Prior debits and
// active holds consume cash first. Do not treat promotional credits as cash.
use super::*;
pub async fn cash(t:&mut Tx<'_>,oid:&str,amount:i64)->Result<i64>{
    let uid:String=scalar("SELECT uid FROM rain_claims WHERE oid=? FOR UPDATE").bind(oid).fetch_one(&mut **t).await?;
    let frozen:i64=scalar("SELECT frozen FROM wallets WHERE uid=? FOR UPDATE").bind(&uid).fetch_one(&mut **t).await?;
    let mut paid=0i64;
    for row in q("SELECT amount,kind FROM ledger WHERE uid=? ORDER BY created,id FOR UPDATE").bind(&uid).fetch_all(&mut **t).await?{
        let n:i64=row.get("amount");
        if n<0||matches!(row.get::<&str,_>("kind"),"支付宝充值"|"微信充值"|"人工转账"|"支付宝付款"){paid=paid.saturating_add(n)}
    }
    Ok((paid-frozen).clamp(0,amount))
}
pub fn rolling(c:&V)->bool{c["funding"]=="rolling"}
pub fn fits(c:&V,p:&V)->bool{
    !rolling(c)||(num(c,"gapFen")>0&&num(c,"gapCount")>0&&num(p,"gap")<=num(c,"gapFen")&&num(p,"count")<=num(c,"gapCount"))
}
pub async fn plan(t:&mut Tx<'_>,mut free:i64)->Result<V>{
    let mut rows=vec![];
    let mut gap=0i64;
    let mut first=0;
    let mut count=0;
    let mut cash=0i64;
    let mut other=0i64;
    let mut total=0i64;
    let mut unknown=0i64;
    for r in q("SELECT oid,stage,IF(observe_at>0,LEAST(observe_at,deadline),deadline) AS deadline,policy,reserve_fen,calibrated,spent,observation,notice,upstream_due FROM rain_after WHERE reserve_fen>0 ORDER BY deadline=0,deadline,oid FOR UPDATE").fetch_all(&mut **t).await?{
        let a=parse(r.get("policy"))?;
        let deadline:i64=r.get("deadline");
        let quoted:i64=r.get("calibrated");
        let stage:&str=r.get("stage");
        if stage=="sent"{unknown+=1;free=free.saturating_sub(r.get::<i64,_>("spent"));continue}
        let due=if quoted>0{quoted}else{r.get("reserve_fen")};
        let lack=(due-free.max(0)).max(0);
        total=total.checked_add(due).ok_or_else(conflict)?;
        free=free.saturating_sub(due);
        if lack==0{continue}
        gap+=lack;count+=1;
        if first==0{first=deadline}
        if stage!="held"{cash+=num(&a,"_cash");other+=num(&a,"amount")-num(&a,"_cash")}
        rows.push(json!({"oid":r.get::<&str,_>("oid"),"stage":stage,"confirmedEarly":a["confirmedBy"]=="customer","due":due,"estimate":quoted<=0,"gap":lack,"deadline":deadline,"cash":num(&a,"_cash"),"amount":a["amount"],"observation":r.get::<i8,_>("observation")==1,"notice":r.get::<&str,_>("notice"),"upDue":r.get::<i64,_>("upstream_due")}));
    }
    Ok(json!({"gap":gap,"count":count,"deadline":first,"received":cash,"other":other,"orders":rows,"total":total,"unknown":unknown}))
}
pub async fn email(t:&mut Tx<'_>,key:&str,title:&str,body:&str)->Result<()>{
    for r in q("SELECT id,email FROM users WHERE role_code='admin' AND email<>''").fetch_all(&mut **t).await?{
        let uid:&str=r.get("id");let email:&str=r.get("email");
        if email.chars().count()>190{continue}
        let at=now();
        q("INSERT IGNORE INTO notification_deliveries(id,event_key,event_code,recipient_uid,recipient_email,channel,subject,body,status,attempts,max_attempts,next_retry_at,created,updated) VALUES(?,?,'rain_funds',?,?,'email',?,?,'pending',0,5,?,?,?)")
            .bind(id("N")).bind(hash(format!("rain:{key}:{uid}"))).bind(uid).bind(email).bind(title).bind(body).bind(at).bind(at).bind(at).execute(&mut **t).await?;
    }
    Ok(())
}
pub async fn snapshot(t:&mut Tx<'_>,balance:i64)->Result<V>{
    let unpaid=gate::trial_pending(t).await?;
    let mut p=plan(t,balance.saturating_sub(unpaid)).await?;
    p["balance"]=json!(balance);p["checked"]=json!(now());p["unpaid"]=json!(unpaid);
    Ok(p)
}
fn threshold(left:i64)->i64{[1,3,6,12].into_iter().find(|h|left<=h*3600000).unwrap_or(24)}
async fn refresh(s:&App)->Result<()>{
    if !allowed_site(){return Ok(())}
    let cfg=gate::auto_config(&s.db).await?;
    if !rolling(&cfg){return Ok(())}
    if q("SELECT oid FROM rain_after WHERE reserve_fen>0 LIMIT 1").fetch_optional(&s.db).await?.is_none(){return Ok(())}
    // Rotate through delivered machines. Never keep a database lock during a price lookup.
    let rows=q("SELECT a.oid,a.policy,i.external_id FROM rain_after a JOIN instances i ON i.id=a.rid WHERE a.stage='window' AND a.reserve_fen>0 AND a.deadline>? ORDER BY a.deadline,a.oid").bind(now()).fetch_all(&s.db).await?;
    if !rows.is_empty(){
        let start=(now()/60000) as usize * 4 % rows.len();
        for row in rows.iter().cycle().skip(start).take(rows.len().min(4)){
            let oid:&str=row.get("oid");
            let a=parse(row.get("policy"))?;
            let id=row.get::<&str,_>("external_id").parse::<i64>()?;
            let Ok(kind)=super::trial::kind(st(&a,"_pid")) else{continue};
            let Ok(cost)=after::renew_cost(kind,id,num(&a,"_months"),st(&a["options"],"ip")).await else{continue};
            let mut t=s.db.begin().await?;
            gate::locked(&mut t,MERCHANT).await?;
            let changed=q("UPDATE rain_after SET calibrated=?,reserve_fen=GREATEST(reserve_fen,?) WHERE oid=? AND stage='window' AND reserve_fen>0 AND calibrated<>?").bind(cost).bind(cost).bind(oid).bind(cost).execute(&mut *t).await?;
            if changed.rows_affected()==1&&cost>num(&a,"_renewReserve"){
                after::notify(&mut t,oid,"续费报价已超预留，请立即核对").await?;
            }
            t.commit().await?;
        }
    }
    let balance=provision::balance().await?;
    let mut t=s.db.begin().await?;
    gate::locked(&mut t,MERCHANT).await?;
    let p=snapshot(&mut t,balance).await?;
    let deadline=num(&p,"deadline");
    if num(&p,"gap")>0&&deadline>0{
        let hrs=threshold(deadline-now());
        let target=chrono::DateTime::from_timestamp_millis(deadline).ok_or_else(conflict)?.with_timezone(&chrono::FixedOffset::east_opt(28800).unwrap());
        let body=format!("共 {} 台还缺 {:.2} 元，请在 {}（北京时间）前充值。已核实到账 {:.2} 元，赠送或未核实 {:.2} 元。",p["count"],num(&p,"gap") as f64/100.,target.format("%F %T"),num(&p,"received") as f64/100.,num(&p,"other") as f64/100.);
        email(&mut t,&format!("{}:{hrs}",p["orders"][0]["oid"]),"雨云续费待充值",&body).await?;
    }
    t.commit().await?;Ok(())
}
fn allowed_site()->bool{after::allowed()}
pub async fn run(s:&App,mut stop:tokio::sync::watch::Receiver<bool>){
    loop{
        tokio::select!{_=stop.changed()=>break,_=tokio::time::sleep(std::time::Duration::from_secs(60))=>{}}
        if refresh(s).await.is_err(){eprintln!("rain funding check deferred")}
    }
}
#[cfg(test)]
#[test]
fn reminder_bands(){
    for h in [1,3,6,12,24]{assert_eq!(threshold(h*3600000),h)}
    assert_eq!(threshold(3600001),3);
}
#[tokio::test]
#[ignore="fresh, fixture-only database"]
async fn rolling_mysql()->Result<()>{
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_"));
    migrate(&db).await?;
    let mut t=db.begin().await?;
    let uid=auth::create(&mut t,"fund@example.test","fund","fixture","user").await?;
    sales::post(&mut t,&uid,"gift",None,"赠送","fixture",500,0).await?;
    q("INSERT INTO rain_claims(oid,uid,offer,subject,created,cost) VALUES('cash',?,'o','',1,100)").bind(&uid).execute(&mut *t).await?;
    assert_eq!(cash(&mut t,"cash",500).await?,0);
    sales::post(&mut t,&uid,"epay:1",None,"人工转账","fixture",300,0).await?;
    assert_eq!(cash(&mut t,"cash",500).await?,300);
    t.commit().await?;
    async fn attempt(db:&Pool,n:i64,balance:i64,count:i64)->Result<bool>{
        let mut t=db.begin().await?;
        gate::locked(&mut t,MERCHANT).await?;
        let key=format!("t{n}");
        let c=json!({"funding":"rolling","gapFen":1000000,"gapCount":count});
        let free=balance-gate::trial_pending(&mut t).await?-100;
        if free<0{return Ok(false)}
        q("INSERT INTO rain_after(oid,policy,reserve_fen,calibrated,deadline,stage) VALUES(?,'{}',3900,3900,?,'window')").bind(&key).bind(n).execute(&mut *t).await?;
        if !fits(&c,&plan(&mut t,free).await?){return Ok(false)}
        q("INSERT INTO procurement_reserves(job_id,merchant,channel,cost) VALUES(?,'rainyun','trial',100)").bind(key).execute(&mut *t).await?;
        t.commit().await?;Ok(true)
    }
    for n in 1..=29{assert!(attempt(&db,n,2900,30).await?)}
    assert!(!attempt(&db,30,2900,30).await?);
    let (a,b)=tokio::join!(attempt(&db,30,5000,30),attempt(&db,31,5000,30));
    assert_ne!(a?,b?);
    let mut t=db.begin().await?;
    assert_eq!(plan(&mut t,3900).await?["orders"][0]["oid"],"t2");
    assert_eq!(plan(&mut t,117000).await?["gap"],0);
    Ok(())
}
