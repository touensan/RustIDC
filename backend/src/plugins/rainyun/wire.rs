// Only idempotent reads may be replayed. A lost POST response is not a rejection.
use super::*;
use std::sync::Mutex;
static GATEWAY:Mutex<std::collections::VecDeque<i64>>=Mutex::new(std::collections::VecDeque::new());
pub(super) fn builder()->reqwest::ClientBuilder{
    reqwest::Client::builder()
        .user_agent(concat!("RustIDC/",env!("CARGO_PKG_VERSION")))
        .https_only(!cfg!(any(feature="rain-rehearsal",test,feature="lab")))
        .no_proxy().redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never()).timeout(Duration::from_secs(12))
}
fn record(add:bool)->usize{
    let mut recent=GATEWAY.lock().unwrap_or_else(|e|e.into_inner());
    let at=now();
    while recent.front().is_some_and(|t|*t<=at-3600000){recent.pop_front();}
    if add{
        if recent.len()>=10000{recent.pop_front();}
        recent.push_back(at);
    }
    recent.len()
}
pub(super) fn recent()->usize{record(false)}
pub(super) async fn alarm(db:&Pool)->Result<()>{
    let n=recent();
    if n==0{return Ok(())}
    let rules=setting(db,after::TIERS).await?;
    if n<rules["gatewayLimit"].as_u64().unwrap_or(5) as usize{return Ok(())}
    let mut t=db.begin().await?;
    funds::email(&mut t,&format!("gateway-{}",now()/3600000),"接口网关异常",&format!("本进程近一小时收到 {n} 次 HTTP 444，请核对网络、限频和未确认的采购。")).await?;
    t.commit().await?;Ok(())
}
// Only interactive control and instance snapshots opt into a lower ceiling.
// A busy caller releases any service locks before deciding whether to wait.
tokio::task_local! { static CEILING: u64; }
pub(super) async fn limited<T>(percent:u64,f:impl std::future::Future<Output=T>)->T{
    CEILING.scope(percent,f).await
}
pub(super) async fn send(req:reqwest::RequestBuilder,retry_reads:bool)->Result<reqwest::Response>{
    let (client,request)=req.build_split();
    let mut req=request.map_err(|_|unavailable())?;
    let path=req.url().path().to_owned();
    let keyed=req.headers().contains_key("x-api-key")||req.headers().contains_key("authorization");
    let read=req.method()==reqwest::Method::GET;
    for attempt in 0..=3{
        let next=if read&&retry_reads&&attempt<3{req.try_clone()}else{None};
        if keyed{quota(None,CEILING.try_with(|v|*v).unwrap_or(100)).await?}
        let result=client.execute(req).await.map_err(|_|unavailable());
        if let Ok(r)=&result{
            let status=r.status().as_u16();
            if status==444{record(true);}
            if keyed&&matches!(status,401|403){denied_key(&path).await?}
            if keyed&&status==429{
                quota(Some(retry_at(r.headers().get("retry-after").and_then(|v|v.to_str().ok()).unwrap_or(""),now())),100).await?;
            }
            if !matches!(status,429|444|502|503|504){return result}
        }
        let Some(copy)=next else{return result};
        req=copy;
        if !cfg!(test){tokio::time::sleep(Duration::from_millis(650<<attempt)).await}
    }
    Err(unavailable())
}

static DB:OnceLock<Pool>=OnceLock::new();
pub(crate) fn init(db:&Pool){let _=DB.set(db.clone());}
const BLOCK:&str="rain.auth.block";
const WINDOW:&str="rain.auth.window";
pub(crate) fn kind()->String{secret("rainyun.key.type").unwrap_or_else(||"legacy".into())}
pub(crate) fn rpm()->u64{secret("rainyun.key.rpm").and_then(|v|v.parse().ok()).unwrap_or(100u64).clamp(1,600)}
pub(super) fn headers(key:&str)->Result<reqwest::header::HeaderMap>{auth(&kind(),key)}
fn auth(kind:&str,key:&str)->Result<reqwest::header::HeaderMap>{
    if key.is_empty(){return Err(unavailable())}
    let (name,value)=match kind{
        "legacy"=>("x-api-key",key.to_owned()),
        "bearer"=>("authorization",format!("Bearer {key}")),
        _=>return Err(bad("请检查密钥类型"))
    };
    let mut value=reqwest::header::HeaderValue::from_str(&value).map_err(|_|unavailable())?;
    value.set_sensitive(true);
    let mut h=reqwest::header::HeaderMap::new();h.insert(name,value);Ok(h)
}
pub(super) fn anonymous(path:&str)->bool{
    matches!(path.trim_start_matches('/'),"product/rcs/plans"|"product/rcs/os-templates"|"product/rbm/models"|"product/rbm/os-templates"|"product/rgs/plans"|"product/rgs/os-templates")
}
fn retry_at(value:&str,at:i64)->i64{
    if let Ok(n)=value.parse::<i64>(){return at.saturating_add(n.max(1).saturating_mul(1000))}
    chrono::DateTime::parse_from_rfc2822(value).map(|d|d.timestamp_millis().max(at+1000)).unwrap_or(at+60000)
}
// All workers and API processes share one rolling window for the configured credential.
// Nothing has been sent when this runs, so losing a lock race is safe to repeat.
pub(super) async fn quota(backoff:Option<i64>,percent:u64)->Result<()>{
    let mut tries=0u64;
    loop{
        match take(backoff,percent).await{
            Err(e) if tries<8&&contended(&e)=>{
                tries+=1;
                tokio::time::sleep(Duration::from_millis(tries*5+rand::random::<u64>()%20)).await;
            }
            result=>return result
        }
    }
}
fn contended(e:&anyhow::Error)->bool{
    matches!(e.downcast_ref::<sqlx::Error>(),Some(sqlx::Error::Database(d)) if d.code().as_deref()==Some("40001"))
}
async fn take(backoff:Option<i64>,percent:u64)->Result<()>{
    let Some(db)=DB.get() else{return Ok(())};
    loop{
        let mut t=db.begin().await?;
        // INSERT IGNORE takes a shared lock on the existing row, and two callers
        // upgrading it deadlock. This form is exclusive from the start.
        q("INSERT INTO config_store VALUES (?, '{}', 0) ON DUPLICATE KEY UPDATE updated=updated").bind(WINDOW).execute(&mut *t).await?;
        let mut w=parse(scalar("SELECT body FROM config_store WHERE item=? FOR UPDATE").bind(WINDOW).fetch_one(&mut *t).await?)?;
        let at=now();
        let mut calls:Vec<i64>=w["calls"].as_array().into_iter().flatten().filter_map(V::as_i64).filter(|x|*x>at-60000).collect();
        let mut until=num(&w,"until");
        if let Some(deadline)=backoff{until=until.max(deadline);w["until"]=json!(until)}
        else{
            let capacity=(rpm()*percent.min(100)/100).max(1) as usize;
            if calls.len()>=capacity{until=until.max(calls[0]+60000)}
            if until>at{
                t.rollback().await?;
                if percent<100{return Err(fail(429,"POWER_BUSY","操作繁忙，请稍后再试"))}
                if until-at>60000{return Err(fail(429,"RATE_LIMIT","请求过于频繁，已延后重试"))}
                tokio::time::sleep(Duration::from_millis((until-at) as u64)).await;
                continue
            }
            calls.push(at);
        }
        w["calls"]=json!(calls);
        save(&mut t,WINDOW,&w).await?;
        t.commit().await?;return Ok(())
    }
}
pub(crate) async fn blocked(t:&mut Tx<'_>)->Result<bool>{
    let raw:Option<String>=scalar("SELECT body FROM config_store WHERE item=?").bind(BLOCK).fetch_optional(&mut **t).await?;
    Ok(raw.map(parse).transpose()?.is_some_and(|v|v["blocked"]==true))
}
// One harmless authenticated read with a key that is not stored yet.
pub(super) async fn probe(kind:&str,key:&str)->Result<()>{
    let client=builder().build().map_err(|_|unavailable())?;
    let r=client.get(format!("{}/user/",api_base(Some(key))?)).headers(auth(kind,key)?).send().await.map_err(|_|unavailable())?;
    let status=r.status().as_u16();
    let body:V=serde_json::from_str(&r.text().await.map_err(|_|unavailable())?).unwrap_or(V::Null);
    if status==200&&body["code"]==200{return Ok(())}
    Err(if matches!(status,429|444|500..=599){unavailable()}else{bad("密钥无效，或未授权当前服务器的 IP，请核对后重试")})
}
pub(super) async fn unblock(t:&mut Tx<'_>)->Result<()>{save(t,BLOCK,&V::Null).await}
pub(super) async fn denied_key(path:&str)->Result<()>{
    let Some(db)=DB.get() else{return Ok(())};
    // Cloud servers keep selling when only another family lacks a permission.
    if let Some((kind,name))=[("rbm","物理机"),("rgs","游戏云")].into_iter().find(|(k,_)|path.contains(&format!("product/{k}"))){
        let mut t=db.begin().await?;
        funds::email(&mut t,&format!("key-{kind}-{}",now()/86400000),&format!("{name}接口未授权"),&format!("请给接口密钥添加{name}（{kind}）权限。云服务器销售不受影响。")).await?;
        t.commit().await?;return Ok(())
    }
    let msg=if path.ends_with("/password"){"密码读取未授权，请检查 rcs:credentials:read 和来源 IP，交付任务已保留"}else{"请核对密钥、权限及来源 IP，暂停接单"};
    let mut t=db.begin().await?;
    save(&mut t,BLOCK,&json!({"blocked":true,"message":msg,"at":now()})).await?;
    funds::email(&mut t,&format!("key-{}-{}",path.ends_with("/password"),now()/3600000),"接口授权异常",msg).await?;
    t.commit().await?;Ok(())
}
pub(super) async fn health()->Result<V>{
    let mut checks=vec![];let mut ok=true;
    let plans=provision::request("product/rcs/plans",&V::Null,None).await.unwrap_or_default();
    let id=plans.as_array().and_then(|rows|rows.first()).and_then(|r|r["id"].as_i64().or_else(||r["ID"].as_i64())).unwrap_or(1);

    for (name,path,query) in [
        ("user:read:self","user/",V::Null),
        ("rcs:read","product/rcs/",json!({"options":"{\"page\":1,\"per_page\":1}"})),
        ("rcs:pricing:read","product/rcs/price",json!({"plan_id":id,"scene":"create","duration":1,"with_eip_num":1})),
        ("rbm:read","product/rbm/",json!({"options":"{\"page\":1,\"per_page\":1}"})),
        ("user:key_pair:read","user/key_pairs",json!({"product_type":"rcs"}))
    ]{
        let mut status=json!({});
        let result=provision::request_status(path,&query,None,&mut status,true).await;
        ok&=result.is_ok()||name=="rbm:read";
        checks.push(format!("{name} {}",if result.is_ok(){"已验证"}else if status["code"]==30093{"缺权限"}else if status["http"]==403{"请检查来源 IP 或权限"}else{"未验证，请检查连接"}))
    }
    // Never read a customer's password as a connectivity probe.

    if ok{
        if let Some(db)=DB.get(){
            let mut t=db.begin().await?;
            save(&mut t,BLOCK,&json!({"blocked":false})).await?;
            t.commit().await?;
        }
    }
    Ok(json!({"message":format!("{} · {}。rcs:credentials:read 交付时核验。写权限未实测。",kind(),checks.join("，")),"verified":ok}))
}
#[test]
fn credential_headers(){
    for (kind,name,value) in [("legacy","x-api-key","fixture"),("bearer","authorization","Bearer fixture")]{
        let h=auth(kind,"fixture").unwrap();assert_eq!(h.len(),1);assert_eq!(h[name],value);assert!(h[name].is_sensitive());
    }
    assert!(auth("guess","fixture").is_err()&&auth("legacy","").is_err());
    assert_eq!(retry_at("25",30),25030);assert_eq!(retry_at("Thu, 01 Jan 1970 00:01:00 GMT",0),60000);
    assert!(anonymous("product/rcs/plans")&&anonymous("/product/rcs/os-templates")&&!anonymous("product/rcs/price"));
}
