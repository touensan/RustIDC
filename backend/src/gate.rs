use super::*;

pub(crate) fn grant() -> V {
    secret("purchase_grant").and_then(|v| parse(v).ok()).unwrap_or(V::Null)
}

fn matches_grant(g:&V, merchant:&str, line:&V, uid:&str, oid:&str, channel:&str) -> bool {
    let action=if line["instanceId"].is_null() {"create"} else {"renew"};
    !merchant.is_empty() && g["merchant"]==merchant && line["_merchant"]==merchant
        && !st(g,"offerId").is_empty() && g["offerId"]==line["offerId"]
        && !st(g,"pid").is_empty() && g["pid"]==line["_pid"]
        && (if merchant==rain::MERCHANT {g["proofKind"]=="expense" && channel=="web" && g["uid"]==uid && g["orderId"]==oid && !st(g,"zone").is_empty() && (action=="create" || (num(line,"_rainRenewFen")>0 && line["_rainRenewFen"]==line["_cost"])) && rain::provision::parameters(line,g).is_ok()} else {g["proofKind"]=="invoice"}) && g["action"]==action && g["channel"]==channel && matches!(channel,"web"|"api")
        && num(line,"quantity")==1 && num(g,"dailyFen")>0
        && ((!st(g,"uid").is_empty() && g["uid"]==uid) || (!st(g,"orderId").is_empty() && g["orderId"]==oid))
        && (g["uid"].is_null() || g["uid"]==uid)
        && (g["orderId"].is_null() || g["orderId"]==oid)
}

fn denied() -> anyhow::Error { fail(403,"NOT_OPEN","采购范围、余额或限额未通过检查") }

// Match RBAC's legacy fallback only for genuinely unassigned administrators.
// Recovery rejects the buyer, so do not count that account for its own order.
async fn reviewers_ready(t:&mut Tx<'_>,buyer:&str)->Result<bool>{
    Ok(reviewers(t,buyer).await?.len()>=2)
}

pub(crate) async fn reviewers(t:&mut Tx<'_>,buyer:&str)->Result<std::collections::HashSet<String>>{
    let rows=q("SELECT m.uid,r.permissions_json,u.id FROM users u
        LEFT JOIN customer_profiles p ON p.uid=u.id LEFT JOIN admin_role_members m ON m.uid=u.id
        LEFT JOIN admin_roles r ON r.id=m.role_id
        WHERE u.role_code='admin' AND u.id<>? AND COALESCE(p.disabled,0)=0 LOCK IN SHARE MODE")
        .bind(buyer).fetch_all(&mut **t).await?;
    let mut ids=std::collections::HashSet::new();
    for row in rows {
        if row.try_get::<Option<String>,_>(0)?.is_none() ||
            row.try_get::<Option<String>,_>(1)?.and_then(|v|serde_json::from_str::<Vec<String>>(&v).ok())
                .is_some_and(|p|rbac::allows(&p,"orders.review")) {
            ids.insert(row.get(2));
        }
    }
    Ok(ids)
}

pub(crate) async fn locked(t:&mut Tx<'_>, merchant:&str) -> Result<MySqlRow> {
    q("INSERT INTO procurement_gates(merchant) VALUES(?) ON DUPLICATE KEY UPDATE merchant=merchant")
        .bind(merchant).execute(&mut **t).await?;
    Ok(q("SELECT * FROM procurement_gates WHERE merchant=? FOR UPDATE").bind(merchant).fetch_one(&mut **t).await?)
}

pub(crate) async fn trial_pending(t:&mut Tx<'_>)->Result<i64>{
    let mut total=0i64;
    for row in q("SELECT cost FROM procurement_reserves WHERE merchant='rainyun' AND settled=0 FOR UPDATE").fetch_all(&mut **t).await?{total=total.checked_add(row.get("cost")).ok_or_else(denied)?}
    Ok(total)
}
pub(crate) async fn usage(t:&mut Tx<'_>, merchant:&str)->Result<(i64,i64)> {
    // UTC days. Carry unresolved reservations across midnight. Current reads are
    // essential even when an earlier order query already created a snapshot.
    let rows=q("SELECT cost,settled FROM procurement_reserves WHERE merchant=? AND settled>=? OR (merchant=? AND settled=0) FOR UPDATE")
        .bind(merchant).bind(now().div_euclid(86400000)*86400000).bind(merchant).fetch_all(&mut **t).await?;
    let (mut daily,mut pending)=(0i64,0i64);
    for row in rows {
        let cost:i64=row.get("cost");
        daily=daily.checked_add(cost).ok_or_else(denied)?;
        if row.get::<i64,_>("settled")==0 { pending+=cost; }
    }
    // Pre-020 in-flight jobs have no reservation row. Count them until terminal.
    let old=q("SELECT j.cost,j.payload,j.state FROM jobs j LEFT JOIN procurement_reserves r ON r.job_id=j.id
        WHERE r.job_id IS NULL AND (j.state IN ('working','ready','review','failed','frozen') OR (j.state='done' AND j.updated>=?)) FOR UPDATE")
        .bind(now().div_euclid(86400000)*86400000).fetch_all(&mut **t).await?;
    for row in old {
        if parse(row.get("payload"))?["_merchant"]==merchant {
            let cost:i64=row.get("cost");
            daily=daily.checked_add(cost.max(0)).ok_or_else(denied)?;
            if row.get::<&str,_>("state")!="done" {pending=pending.checked_add(cost.max(0)).ok_or_else(denied)?;}
        }
    }
    if merchant==rain::MERCHANT{
        for r in q("SELECT reserve_fen FROM rain_after WHERE reserve_fen>0 FOR UPDATE").fetch_all(&mut **t).await?{pending=pending.checked_add(r.get("reserve_fen")).ok_or_else(denied)?;}
    }
    Ok((daily,pending))
}

pub(crate) async fn threshold(t:&mut Tx<'_>)->Result<i64>{
    let site=scalar::<_,String>("SELECT body FROM config_store WHERE item='site.settings' LOCK IN SHARE MODE")
        .fetch_optional(&mut **t).await?.map(parse).transpose()?.unwrap_or(V::Null);
    Ok(site["upstreamBalanceAlertFen"].as_i64().unwrap_or(10000).max(0))
}

fn capacity(balance:Option<i64>, floor:i64, daily:i64, pending:i64, extra:i64, limit:i64)->bool {
    daily.checked_add(extra).is_some_and(|n| n<=limit)
        && balance.is_some_and(|b| b.saturating_sub(pending).saturating_sub(extra)>=floor)
}

pub fn rain_scope(s:&App, uid:&str, oid:&str, line:&V)->bool {
    matches!(s.procurement,Procurement::Trial{..}) && s.procurement.allows(uid,oid)
        && matches_grant(&grant(),rain::MERCHANT,line,uid,oid,"web")
}

pub fn rain_quote(uid:&str,offer:&str)->bool {
    let g=grant();
    g["merchant"]==rain::MERCHANT && g["uid"]==uid && g["offerId"]==offer && g["action"]=="renew" && g["proofKind"]=="expense"
}

pub async fn reserve(t:&mut Tx<'_>,s:&App,jid:&str,uid:&str,oid:&str,line:&V,channel:&str,cost:i64)->Result<()> {
    if connections::dynamic(st(line,"_merchant")){return Err(denied())}
    let merchant=if line["_merchant"]==rain::MERCHANT {
        if channel!="web" || !rain_scope(s,uid,oid,line) {return Err(denied())}
        rain::MERCHANT
    } else {s.merchant.as_str()};
    let g=grant();
    if !s.procurement.allows(uid,oid) || cost<=0 || cost>s.limit || !matches_grant(&g,merchant,line,uid,oid,channel) {return Err(denied())}
    if !reviewers_ready(t,uid).await? {return Err(denied())}
    let row=locked(t,merchant).await?;
    let (daily,pending)=usage(t,merchant).await?;
    if row.get::<i8,_>("stopped")!=0 || !(0..=90000).contains(&(now()-row.get::<i64,_>("checked")))
        || !capacity(row.get("balance"),threshold(t).await?,daily,pending,cost,num(&g,"dailyFen")) {return Err(denied())}
    q("INSERT INTO procurement_reserves(job_id,merchant,channel,cost) VALUES(?,?,?,?)")
        .bind(jid).bind(merchant).bind(channel).bind(cost).execute(&mut **t).await?;
    Ok(())
}

pub async fn observe(s:&App)->Result<()> {
    if grant()["merchant"]==rain::MERCHANT && matches!(s.procurement,Procurement::Trial{..}) {
        let at=now();
        record_for(s,rain::MERCHANT,at,rain::provision::balance().await.ok()).await?;
        return Ok(())
    }
    let Some(p)=&s.up else {return Ok(())};
    let at=now();
    let balance=remote::preflight(p,0).await.ok().and_then(|v|v["balance"].as_i64());
    record(s,at,balance).await
}

pub async fn record(s:&App,at:i64,balance:Option<i64>)->Result<()> {
    record_for(s,&s.merchant,at,balance).await
}

async fn record_for(s:&App,merchant:&str,at:i64,balance:Option<i64>)->Result<()> {
    let mut t=s.db.begin().await?;
    if locked(&mut t,merchant).await?.get::<i64,_>("checked")>at {return Ok(())}
    let pending=usage(&mut t,merchant).await?.1;
    q("UPDATE procurement_gates SET balance=?,checked=? WHERE merchant=?")
        .bind(balance).bind(at).bind(merchant).execute(&mut *t).await?;
    t.commit().await?;
    commerce_ops::check_and_record_balance_alert(&s.db,if merchant==rain::MERCHANT {"rainyun"}else{"primary"},merchant,
        balance.map(|b|b.saturating_sub(pending)).unwrap_or(i64::MIN)).await?;
    Ok(())
}

pub async fn before_write(s:&App,jid:&str,uid:&str,oid:&str,line:&V,cost:i64)->Result<()> {
    observe(s).await?;
    let mut t=s.db.begin().await?;
    check_reserved(&mut t,s,&s.merchant,jid,uid,oid,line,cost).await?;
    t.commit().await?;
    Ok(())
}

pub async fn check_reserved(t:&mut Tx<'_>,s:&App,merchant:&str,jid:&str,uid:&str,oid:&str,line:&V,cost:i64)->Result<i64>{
    if merchant==rain::MERCHANT && !rain_scope(s,uid,oid,line){return Err(denied())}
    if !reviewers_ready(t,uid).await? {return Err(denied())}
    let row=locked(t,merchant).await?;
    let channel=scalar::<_,String>("SELECT channel FROM procurement_reserves WHERE job_id=? AND merchant=? AND cost=? AND settled=0 FOR UPDATE")
        .bind(jid).bind(merchant).bind(cost).fetch_optional(&mut **t).await?.ok_or_else(denied)?;
    let g=grant();
    let (daily,pending)=usage(t,merchant).await?;
    if row.get::<i8,_>("stopped")!=0 || !(0..=90000).contains(&(now()-row.get::<i64,_>("checked"))) || !s.procurement.allows(uid,oid) || cost>s.limit
        || !matches_grant(&g,merchant,line,uid,oid,&channel)
        || !capacity(row.get("balance"),threshold(t).await?,daily,pending,0,num(&g,"dailyFen")) {return Err(denied())}
    row.get::<Option<i64>,_>("balance").ok_or_else(denied)
}

pub async fn status(s:&App)->Result<V> {
    let mut t=s.db.begin().await?;
    let mut out=json!({"reviewersReady":reviewers_ready(&mut t,"").await?});
    t.commit().await?;
    for (key,merchant) in [("primary",s.merchant.as_str()),("rainyun",rain::MERCHANT),("ownedMofang","ownedMofang")] {
        let row=q("SELECT stopped,balance,checked FROM procurement_gates WHERE merchant=?").bind(merchant).fetch_optional(&s.db).await?;
        let stopped=row.as_ref().is_some_and(|r|r.get::<i8,_>(0)!=0);
        let totals=q("SELECT CAST(COALESCE(SUM(IF(settled=0,cost,0)),0) AS SIGNED),CAST(COALESCE(SUM(cost),0) AS SIGNED) FROM procurement_reserves WHERE merchant=? AND (settled=0 OR settled>=?)")
            .bind(merchant).bind(now().div_euclid(86400000)*86400000).fetch_one(&s.db).await?;
        let pending:i64=totals.get(0);
        out[key]=json!({"stopped":stopped,"balanceFen":row.as_ref().and_then(|r|r.get::<Option<i64>,_>(1)),
            "checked":row.as_ref().map(|r|r.get::<i64,_>(2)),"pendingFen":pending,"dailyUsedFen":totals.get::<i64,_>(1)});
    }
    let g=grant();
    if g["merchant"]==s.merchant || g["merchant"]==rain::MERCHANT {
        let key=if g["merchant"]==rain::MERCHANT {"rainyun"}else{"primary"};
        for k in ["dailyFen","offerId","action","channel","uid","orderId"] {out[key][k]=g[k].clone();}
    }
    out["latePaid"]=json!(scalar::<_,i64>("SELECT COUNT(*) FROM procurement_watch WHERE alerted>0").fetch_one(&s.db).await?);
    Ok(out)
}

pub async fn stop(s:&App,actor:&str,v:&V)->Result<V>{
    auth::confirm_sensitive(s,actor,v).await?;
    let key=field(v,"supplier",16)?;
    let merchant=match key {"primary" if !s.merchant.is_empty()=>s.merchant.as_str(),"rainyun"=>rain::MERCHANT,"ownedMofang"=>"ownedMofang",_=>return Err(conflict())};
    if v["confirmStop"]!=true {return Err(bad("请确认停止上游写入"))}
    let mut t=s.db.begin().await?;
    locked(&mut t,merchant).await?;
    q("UPDATE procurement_gates SET stopped=1 WHERE merchant=?").bind(merchant).execute(&mut *t).await?;
    audit(&mut t,actor,"停止上游写入",key,merchant).await?;
    t.commit().await?;
    Ok(json!({"stopped":true}))
}

pub async fn check_stop(s:&App,merchant:&str)->Result<()> {
    if scalar::<_,i8>("SELECT stopped FROM procurement_gates WHERE merchant=?").bind(merchant).fetch_optional(&s.db).await?.unwrap_or(0)!=0 {return Err(denied())}
    Ok(())
}

pub fn configured(merchant:&str)->bool{
    let g=grant();
    if g["merchant"]==rain::MERCHANT {
        return g["proofKind"]=="expense" && (g["pid"]=="ry.rcs.1197"||g["customerTrial"]==true&&rain::trial::plan(st(&g,"pid")).is_ok()) && g["channel"]=="web"
            && matches!(st(&g,"action"),"create"|"renew") && num(&g,"dailyFen")>0
            && ["uid","orderId","offerId"].iter().all(|k|!st(&g,k).is_empty())
    }
    !merchant.is_empty() && g["merchant"]==merchant && g["proofKind"]=="invoice"
        && !st(&g,"offerId").is_empty() && !st(&g,"pid").is_empty()
        && matches!(st(&g,"channel"),"web"|"api") && matches!(st(&g,"action"),"create"|"renew")
        && num(&g,"dailyFen")>0 && (!st(&g,"uid").is_empty() || !st(&g,"orderId").is_empty())
}

pub fn visible(s:&App, uid:&str, order:&V)->bool {
    let g=grant();
    let line=&order["items"][0];
    cfg!(feature="lab") || (g["merchant"]==s.merchant && g["channel"]=="web"
        && g["offerId"]==line["offerId"] && num(&g,"dailyFen")>0
        && g["action"]==if line["instanceId"].is_null() {"create"} else {"renew"}
        && (g["uid"]==uid || g["orderId"]==order["id"])
        && (g["uid"].is_null() || g["uid"]==uid)
        && (g["orderId"].is_null() || g["orderId"]==order["id"]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_scope() {
        let g=json!({"proofKind":"invoice","merchant":"m","offerId":"o","pid":"p","action":"create","channel":"web","uid":"u","orderId":"b","dailyFen":20});
        let l=json!({"_merchant":"m","offerId":"o","_pid":"p","quantity":1});
        let ok=|g:&V,l:&V,u:&str,b:&str,ch:&str|matches_grant(g,"m",l,u,b,ch);
        assert!(ok(&g,&l,"u","b","web"));
        assert!(!ok(&g,&l,"other","b","web"));
        assert!(!ok(&g,&l,"u","other","web"));
        assert!(!ok(&g,&l,"u","b","api"));
        for k in ["merchant","offerId","pid","action","channel","dailyFen","proofKind"] {
            let mut partial=g.clone();partial[k]=V::Null;
            assert!(!ok(&partial,&l,"u","b","web"));
        }
        for (k,v) in [("quantity",json!(2)),("instanceId",json!("r")),("_pid",json!("other")),("_merchant",json!("other"))] {
            let mut other=l.clone(); other[k]=v;
            assert!(!ok(&g,&other,"u","b","web"));
        }
        for action in ["traffic","resize"] {
            let mut other=g.clone();other["action"]=json!(action);
            assert!(!ok(&other,&l,"u","b","web"));
        }
    }
    #[test]
    fn water_and_daily_limit() {
        assert!(capacity(Some(150),50,50,50,50,100));
        assert!(!capacity(Some(149),50,50,50,50,100));
        assert!(!capacity(Some(99),50,50,50,0,100));
        assert!(!capacity(None,0,0,0,0,100));
        assert!(!capacity(Some(999),0,100,50,1,100));
    }
}

#[cfg(test)]
pub(crate) async fn budget_race(db:&Pool)->Result<()> {
    async fn attempt(db:&Pool,jid:&str)->Result<bool>{
        let mut t=db.begin().await?;
        locked(&mut t,"m").await?;
        let (daily,pending)=usage(&mut t,"m").await?;
        if !capacity(Some(1000),0,daily,pending,60,100){return Ok(false)}
        q("INSERT INTO procurement_reserves(job_id,merchant,channel,cost) VALUES(?,'m','web',60)")
            .bind(jid).execute(&mut *t).await?;
        t.commit().await?;
        Ok(true)
    }
    let (a,b)=tokio::try_join!(attempt(db,"a"),attempt(db,"b"))?;
    assert_ne!(a,b);
    Ok(())
}

// A separate, opt-in trial-only budget. Serialize reservations and the one
// in-flight write on the same merchant lock as ordinary Rainyun purchases.
pub(crate) const AUTO:&str="rain.trial.auto";
pub(crate) async fn policy(t:&mut Tx<'_>)->Result<V>{
    Ok(scalar::<_,String>("SELECT body FROM config_store WHERE item=? FOR UPDATE").bind(AUTO).fetch_optional(&mut **t).await?.map(parse).transpose()?.unwrap_or(json!({"enabled":false})))
}
fn supported_mysql(version:&str)->bool{
    let mut n=version.split('.').take(2).filter_map(|x|x.parse::<u32>().ok());
    matches!((n.next(),n.next()),(Some(a),Some(b)) if (a,b)>=(5,7))
}
#[test]
fn automatic_requires_json(){
    for (v,ok) in [("5.6.51-log",false),("5.7.43",true),("8.0.40",true),("",false)]{assert_eq!(supported_mysql(v),ok)}
}
pub async fn trial_policy(s:&App,actor:&str,input:Option<&V>)->Result<V>{
    if let Some(v)=input{auth::confirm_sensitive(s,actor,v).await?}
    let supported=supported_mysql(&scalar::<_,String>("SELECT VERSION()").fetch_one(&s.db).await?);
    if let Some(v)=input.filter(|v|v["catalog"].is_array()||matches!(st(v,"action"),"stock"|"full")){return rain::catalog::queue(s,v,actor).await}
    let mut t=s.db.begin().await?;
    if let Some(v)=input{
        locked(&mut t,rain::MERCHANT).await?;
        let mut c=policy(&mut t).await?;
        let on=v["enabled"].as_bool().ok_or_else(conflict)?;

        if v["editTiers"]==true{
            rain::after::update_rules(&mut t,v,actor).await?;
            t.commit().await?;
            return Ok(json!({"saved":true}))
        }
        if on{
            if !supported{return Err(bad("自动开通要求 MySQL 5.7 或以上版本"))}
            if !rain::after::allowed(){return Err(bad("本站尚未授权雨云采购"))}
            if let Some(oid)=c["pending"].as_str(){
                let state:Option<String>=scalar("SELECT state FROM jobs WHERE order_id=? FOR UPDATE").bind(oid).fetch_optional(&mut *t).await?;
                if !matches!(state.as_deref(),Some("done"|"released")){return Err(bad("请先完成未确认试用单的查证"))}
            }
            c=json!({"enabled":true,"customerTrial":true,"revision":id("G")});
            if v["renewEnabled"]==true{
                c["renewEnabled"]=json!(true);
                c["funding"]=json!(if rain::funds::rolling(v){"rolling"}else{"prepaid"});
                if rain::funds::rolling(v){
                    for k in ["gapFen","gapCount"]{c[k]=json!(v[k].as_i64().filter(|n|(1..=1000000000).contains(n)).ok_or_else(||bad("请填写待充值金额及台数上限"))?)}
                }
                for k in ["renewFen","renewCount","observeMinutes"]{c[k]=json!(v[k].as_i64().filter(|x|(1..=1000000000).contains(x)).ok_or_else(||bad("请核对转正限额和首单提前量"))?)}
            }
            for k in ["dailyFen","dailyCount"]{
                c[k]=json!(v[k].as_i64().filter(|x|(1..=1_000_000_000).contains(x)).ok_or_else(||bad("请填写每日采购金额和台数"))?)
            }
        }else{c["enabled"]=json!(false)}
        save(&mut t,AUTO,&c).await?;
        audit(&mut t,actor,"试用自动开通",AUTO,&format!("开关 {on}，每日 {} 分 / {} 台",num(&c,"dailyFen"),num(&c,"dailyCount"))).await?;
        t.commit().await?;
        return Ok(c)
    }
    let mut c=policy(&mut t).await?;
    c["mysqlSupported"]=json!(supported);
    c["shelf"]=rain::catalog::status(&s.db).await?;
    c["rules"]=rain::after::rules(&mut t).await?;
    c["acceptOrders"]=json!(rain::after::accepting()&&!rain::wire::blocked(&mut t).await?);
    c["siteAllowed"]=json!(rain::after::allowed());
    if c["siteAllowed"]==true&&c["renewEnabled"]==true{
        if let Ok(balance)=rain::provision::balance().await{c["plan"]=rain::funds::snapshot(&mut t,balance).await?}
    }
    let alerts=q("SELECT oid,notice,stage,spent,observation FROM rain_after WHERE notice<>'' ORDER BY deadline DESC LIMIT 20").fetch_all(&mut *t).await?;
    c["alerts"]=json!(views::many(alerts,"oid notice stage","spent")?);
    let mut early=vec![];
    for row in q("SELECT oid,deadline,policy FROM rain_after WHERE stage IN ('window','sent','review') AND deadline>0 ORDER BY deadline").fetch_all(&mut *t).await?{
        if parse(row.get("policy"))?["confirmedBy"]=="customer"{
            early.push(json!({"oid":row.get::<&str,_>("oid"),"deadline":row.get::<i64,_>("deadline")}));
        }
    }
    c["earlyReceipts"]=json!(early);
    c["keyError"]=json!(rain::trial::key_error(&mut t).await);
    Ok(c)
}
fn trial_only(a:&V)->bool{
    rain::trial::is(a)&&a["rainMode"]=="trial" && a["instanceId"].is_null() && a["quantity"]==1 && rain::trial::machine(st(a,"family")) && a["_fulfilment"]["create"]["try"]==true
}
fn enabled(c:&V,a:&V)->Result<()>{
    if !trial_only(a)||c["enabled"]!=true||c["customerTrial"]!=true{return Err(bad("试用采购已暂停，请稍后再试"))}
    Ok(())
}
async fn auto_limit(t:&mut Tx<'_>,c:&V,at:i64,extra:i64)->Result<()>{
    let mut amount=extra;
    let mut count=i64::from(extra>0);
    for row in q("SELECT cost FROM rain_claims WHERE automatic=1 AND reserved_at>=? FOR UPDATE").bind(at.div_euclid(86400000)*86400000).fetch_all(&mut **t).await?{
        amount=amount.checked_add(row.get("cost")).ok_or_else(denied)?;count+=1;
    }
    if amount>num(c,"dailyFen")||count>num(c,"dailyCount"){return Err(bad("已达每日试用采购限额"))}
    Ok(())
}
pub async fn auto_reserve(t:&mut Tx<'_>,jid:&str,oid:&str,a:&mut V,cost:i64)->Result<()>{
    let row=locked(t,rain::MERCHANT).await?;
    let c=policy(t).await?;
    if !rain::after::accepting()||rain::wire::blocked(t).await?{return Err(denied())}
    enabled(&c,a)?;
    rain::provision::parameters(a,&c)?;
    let at=now();
    auto_limit(t,&c,at,cost).await?;
    if rain::after::is(a){
        let table=rain::after::rules(t).await?;
        if num(a,"_reserveBps")!=num(&table,"reserveBps")||a["_afterCost"]!=cost{return Err(denied())}
        if c["renewEnabled"]!=true || num(a,"_renewReserve")<=0 || num(a,"_renewReserve")>num(&c,"renewFen"){return Err(denied())}
        a["_cash"]=json!(rain::funds::cash(t,oid,num(a,"amount")).await?);
        a["_funding"]=c["funding"].clone();
        q("INSERT INTO rain_after(oid,policy,reserve_fen) VALUES(?,?,?)").bind(oid).bind(a.to_string()).bind(num(a,"_renewReserve")).execute(&mut **t).await?;
    }
    let rolling=rain::funds::rolling(&c)&&rain::after::is(a);
    // The balance is checked again right before the purchase, so a failed read must not stop a payment.
    let balance=match rain::provision::balance().await{Err(_) if rolling=>0,x=>x?};
    if cost<=0||row.get::<i8,_>("stopped")!=0{return Err(denied())}
    if rolling{
        let free=balance.saturating_sub(trial_pending(t).await?).saturating_sub(cost);
        // Low balance does not turn a paying customer away. The order waits for a top-up.
        if !rain::funds::fits(&c,&rain::funds::plan(t,free).await?){return Err(bad("待充值额度已用完，暂停接单"))}
    }else if !capacity(Some(balance),threshold(t).await?,0,usage(t,rain::MERCHANT).await?.1,cost,i64::MAX){return Err(denied())}
    if q("UPDATE rain_claims SET automatic=1,reserved_at=? WHERE oid=? AND automatic=0 AND until_ms=0 AND cost=?").bind(at).bind(oid).bind(cost).execute(&mut **t).await?.rows_affected()!=1{return Err(denied())}
    a["_trialGrant"]=c["revision"].clone();
    q("UPDATE jobs SET payload=? WHERE id=? AND order_id=? AND state='unpaid'").bind(a.to_string()).bind(jid).bind(oid).execute(&mut **t).await?;
    q("INSERT INTO procurement_reserves(job_id,merchant,channel,cost) VALUES(?,'rainyun','trial',?)").bind(jid).bind(cost).execute(&mut **t).await?;
    audit(t,"worker","试用采购预留",oid,&format!("{cost} 分")).await
}
pub async fn auto_intent(t:&mut Tx<'_>,a:&V,oid:&str,jid:&str,cost:i64,g:&V,balance:i64)->Result<()>{
    let row=locked(t,rain::MERCHANT).await?;
    let mut c=policy(t).await?;
    enabled(&c,a)?;
    let rolling=rain::funds::rolling(&c)&&rain::after::is(a);
    let need=if rolling{cost}else{threshold(t).await?.saturating_add(usage(t,rain::MERCHANT).await?.1)};
    if !c["pending"].is_null()||c!=*g || !granted(&c,a) || row.get::<i8,_>("stopped")!=0 || balance<need{return Err(denied())}
    let at=now();
    q("SELECT oid FROM rain_claims c JOIN procurement_reserves p ON p.job_id=? WHERE c.oid=? AND c.automatic=1 AND c.until_ms=0 AND p.cost=? AND p.settled=0 AND p.channel='trial' FOR UPDATE").bind(jid).bind(oid).bind(cost).fetch_optional(&mut **t).await?.ok_or_else(denied)?;
    q("UPDATE rain_claims SET reserved_at=?,balance_before=? WHERE oid=?").bind(at).bind(balance).bind(oid).execute(&mut **t).await?;
    auto_limit(t,&c,at,0).await?;
    c["pending"]=json!(oid);save(t,AUTO,&c).await
}
/// A paid after-sale order stays valid when staff saves the sales switch again.
pub fn granted(c:&V,a:&V)->bool{
    c["revision"]==a["_trialGrant"]||rain::funds::rolling(c)&&rain::after::is(a)&&a["_trialGrant"].is_string()
}
pub async fn auto_config(db:&Pool)->Result<V>{setting(db,AUTO).await}
pub async fn auto_done(t:&mut Tx<'_>,oid:&str,abnormal:bool)->Result<()>{
    let mut c=policy(t).await?;
    if c["pending"]==oid{
        c["pending"]=V::Null;
        if abnormal&&rain::funds::rolling(&c){
            audit(t,"worker","开通后余额与预期不符",oid,"销售继续，需人工核对").await?;
            rain::funds::email(t,&format!("{oid}:balance"),"雨云余额变化与订单成本不一致",&format!("订单 {oid} 已开通，但雨云余额变化与开通成本不一致。可能是同一账号的其他消费，请核对雨云账单。销售未停止。")).await?;
        }else if abnormal{c["enabled"]=json!(false);audit(t,"worker","试用余额异常停购",oid,"需人工核销").await?}
        save(t,AUTO,&c).await?;
    }
    Ok(())
}
#[tokio::test]
#[ignore="fresh isolated trial budget database"]
async fn trial_budget_mysql()->Result<()>{
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_"));
    migrate(&db).await?;
    for (count,amount) in [(1,1000),(10,100)]{
        q("DELETE FROM rain_claims").execute(&db).await?;
        let attempt=|uid:&'static str|{let db=db.clone();async move{
            let mut t=db.begin().await?;
            locked(&mut t,rain::MERCHANT).await?;
            let at=now();
            let c=json!({"dailyFen":amount,"dailyCount":count});
            if auto_limit(&mut t,&c,at,100).await.is_err(){return Ok::<_,anyhow::Error>(false)}
            q("INSERT INTO rain_claims(oid,uid,offer,subject,created,cost,automatic,reserved_at) VALUES(?,?,'o','',?,100,1,?)").bind(uid).bind(uid).bind(at).bind(at).execute(&mut *t).await?;
            t.commit().await?;
            Ok(true)
        }};
        let (x,y)=tokio::join!(attempt("a"),attempt("b"));assert_ne!(x?,y?);
    }
    assert!(enabled(&json!({"enabled":true,"customerTrial":true}),&json!({"_merchant":"rainyun","family":"rcs","quantity":1})).is_err());
    Ok(())
}
