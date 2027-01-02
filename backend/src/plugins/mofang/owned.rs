// Existing stock is independent of customer orders and provisioning.
use super::{provider::Provider, remote};
use crate::*;

fn connection() -> Result<(Provider, V)> {
    let c = parse(secret("mofang-owned.json").ok_or_else(missing)?)?;
    for k in ["host", "product", "customer"] {
        if !st(&c,k).parse::<u64>().is_ok_and(|x| x > 0) { return Err(upstream()); }
    }
    Ok((Provider::new(st(&c,"username").into(),st(&c,"password").into(),st(&c,"origin"),None)?, c))
}
fn code(v:&V) -> String {
    v.as_u64().map(|n| n.to_string()).unwrap_or_else(||v.as_str().unwrap_or("").into())
}
fn bound(c:&V, h:&V) -> bool {
    h["type"]=="dcimcloud" && [("host","host_id"),("product","productid"),("customer","uid")]
        .iter().all(|&(k,id)| code(&h[id])==st(c,k))
}
async fn command(p:&Provider,c:&V,func:&str)->Result<V>{
    p.request("POST","/provision/default",&[("id".into(),st(c,"host").into()),("func".into(),func.into())]).await
}
async fn read(p:&Provider,c:&V)->Result<V>{
    let reply=p.request("GET","/host/product",&[("host_id".into(),st(c,"host").into())]).await.map_err(|_|upstream())?;
    if code(&reply["status"])!="200" {return Err(upstream());}
    let h=remote::one(&reply["data"]["host_data"]).map_err(|_|upstream())?;
    if !bound(c,h){return Err(fail(409,"BINDING","上游实例归属或产品已变化，请重新核对"));}
    let active=h["domainstatus"]=="Active";
    let power=if active {remote::power_state(&command(p,c,"status").await.map_err(|_|upstream())?)} else {"unknown"};
    Ok(json!({"id":c["host"],"image":st(h,"os").split('^').next_back().unwrap_or(""),"name":st(h,"productname"),"ip":st(h,"dedicatedip"),
        "expires":code(&h["nextduedate"]).parse::<i64>().unwrap_or(0).saturating_mul(1000),
        "status":if active {"已激活"} else {"不可用"},"powerStatus":power}))
}
pub async fn snapshot(s:&App)->Result<V>{
    let _slot=s.remote_slots.acquire().await?;
    let (p,c)=connection()?;
    let mut h=read(&p,&c).await?;
    let owner:Option<String>=scalar("SELECT uid FROM instances WHERE external_id=?").bind(external(&c)).fetch_optional(&s.db).await?;
    h["owner"]=json!(owner);
    Ok(h)
}
pub async fn catalog(s:&App)->Result<V>{
    let _slot=s.remote_slots.acquire().await?;
    let (p,_)=connection()?;
    let r=p.request("GET","/cart/all",&[]).await.map_err(|_|upstream())?;
    if code(&r["status"])!="200" {return Err(upstream());}
    let mut rows=vec![];
    for group in r["data"]["products"].as_array().ok_or_else(upstream)? {
        for item in group["products"].as_array().into_iter().flatten(){
            rows.push(json!({"id":code(&item["id"]),"name":st(item,"name"),"group":st(group,"name")}));
        }
    }
    Ok(json!(rows))
}
fn allowed(action:&str,state:&str)->bool{
    matches!((action,state),("on","off")|("off"|"reboot","on"))
}
pub async fn control(s:&App,uid:&str,key:&str,v:&V)->Result<V>{
    let (p,c)=connection()?;
    let action=st(v,"action");
    if !matches!(action,"on"|"off"|"reboot") || v["id"]!=c["host"] || v["confirmed"]!=true {
        return Err(bad("请核对操作和实例"));
    }
    auth::confirm(s,uid,v).await?;
    let _slot=s.remote_slots.acquire().await?;
    let row=read(&p,&c).await?;
    if !allowed(action,st(&row,"powerStatus")){return Err(conflict());}
    // Reserve before dispatch. A timeout or crash never replays a power command.
    let mut t=s.db.begin().await?;
    let lock="ownedMofang.power";
    let last=desk::locked(&mut t,lock).await?;
    if num(&last,"until")>now(){return Err(fail(409,"BUSY","已下发操作，请稍后同步状态"));}
    let used:Option<String>=scalar("SELECT signature FROM intents WHERE uid=? AND request_key=? FOR UPDATE")
        .bind(uid).bind(key).fetch_optional(&mut *t).await?;
    if used.is_some(){return Err(conflict());}
    let target=format!("Mofang/{}",st(&c,"host"));
    q("INSERT INTO intents VALUES(?,?,?,'{}',?)").bind(uid).bind(key).bind(hash(format!("{target}/{action}"))).bind(now()).execute(&mut *t).await?;
    save(&mut t,lock,&json!({"until":now()+60000})).await?;
    audit(&mut t,uid,"ownedMofang.request",&target,action).await?;
    t.commit().await?;
    gate::check_stop(s,"ownedMofang").await?;
    let result=match command(&p,&c,action).await {
        Ok(r) if code(&r["status"])=="200"=>"accepted",
        Ok(r) if !code(&r["status"]).is_empty()=>"rejected",
        _=>"unknown"
    };
    let mut t=s.db.begin().await?;
    audit(&mut t,uid,"ownedMofang.result",&target,&format!("{action}: {result}")).await?;
    t.commit().await?;
    Ok(json!({"result":result}))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn restrict_power(){
        assert!(allowed("on","off") && allowed("off","on") && allowed("reboot","on"));
        for a in ["hard_off","hard_reboot","reinstall","crack_pass","on","anything"]{assert!(!allowed(a,"on"));}
        assert!(!allowed("off","unknown") && !allowed("reboot","off"));
        let c=json!({"host":"1","customer":"2","product":"3"});
        let h=json!({"host_id":1,"uid":"2","productid":3,"type":"dcimcloud"});
        assert!(bound(&c,&h));
        for k in ["host_id","uid","productid","type"]{let mut other=h.clone();other[k]=json!(4);assert!(!bound(&c,&other));}
    }
}

const DAY:i64=86_400_000;
fn external(c:&V)->String{format!("Mofang/{}",st(c,"host"))}
fn binding(c:&V)->String{hash(json!([c["origin"],c["customer"],c["product"],c["host"]]).to_string())}
fn verify(o:&V,c:&V)->Result<()> {
    if o["merchant"]!="ownedMofang" || o["externalId"]!=external(c) || o["_binding"]!=binding(c) {return Err(conflict());}
    Ok(())
}
async fn reserve(t:&mut Tx<'_>)->Result<()> {
    let last=desk::locked(t,"ownedMofang.power").await?;
    if num(&last,"until")>now(){return Err(fail(409,"BUSY","请稍后同步电源状态"));}
    save(t,"ownedMofang.power",&json!({"until":now()+60000})).await
}
pub async fn observe(s:&App,o:&V,act:&str)->Result<V>{
    let _slot=s.remote_slots.acquire().await?;
    let (p,c)=connection()?;
    verify(o,&c)?;
    let mut h=read(&p,&c).await?;
    h.as_object_mut().unwrap().remove("expires");
    if num(o,"expires")<=now(){
        if act!="sync"{return Err(bad("服务已到期"));}
        h["status"]=json!("已到期");
    }
    if act!="sync" {
        let func=match act{"start"=>"on","stop"=>"off","reboot"=>"reboot",_=>return Err(conflict())};
        if !allowed(func,st(&h,"powerStatus")){return Err(conflict());}
        let mut t=s.db.begin().await?;
        reserve(&mut t).await?;
        t.commit().await?;
        gate::check_stop(s,"ownedMofang").await?;
        let reply=command(&p,&c,func).await.map_err(|_|upstream())?;
        if code(&reply["status"])!="200"{return Err(upstream());}
        h["powerStatus"]=json!("process");
    }
    Ok(h)
}

// Sell only time that is already covered by the supplier's paid term.
pub async fn assign(s:&App,t:&mut Tx<'_>,actor:&str,v:&V)->Result<V>{
    let uid=field(v,"target",40)?;
    let days=num(v,"days");
    let price=num(v,"rate");
    let (p,c)=connection()?;
    if v["confirmed"]!=true || v["id"]!=c["host"] || !(1..=3650).contains(&days) || !(1..=100_000_000).contains(&price){return Err(bad("请核对实例、租期和续费价格"));}
    let _slot=s.remote_slots.acquire().await?;
    let h=read(&p,&c).await?;
    let ts=now();
    let end=ts+days*DAY;
    if h["status"]!="已激活" || end>num(&h,"expires"){return Err(bad("实例不可用或租期超过上游有效期"));}
    let ext=external(&c);
    if q("SELECT id FROM instances WHERE external_id=? FOR UPDATE").bind(&ext).fetch_optional(&mut **t).await?.is_some(){return Err(conflict());}
    if q("SELECT u.id FROM users u LEFT JOIN customer_profiles p ON p.uid=u.id WHERE u.id=? AND u.role_code='user' AND COALESCE(p.disabled,0)=0 FOR UPDATE")
        .bind(uid).fetch_optional(&mut **t).await?.is_none(){return Err(bad("请选择已启用的普通客户"));}
    let rid=id("I");
    let o=json!({"id":rid,"externalId":ext,"merchant":"ownedMofang","_binding":binding(&c),"type":"rcs","family":"rcs",
        "name":h["name"],"spec":h["name"],"ip":h["ip"],"region":"美国","image":h["image"],
        "created":ts,"syncedAt":ts,"status":h["status"],"powerStatus":h["powerStatus"],"auto":false,
        "expires":end,"stockRate":price,"period":"30 天","capabilities":["sync","start","stop","reboot","renew"],
        "policy":{"power":true,"renew":true,"access":false,"traffic":false}});
    q("INSERT INTO instances VALUES(?,?,?,?,?,NULL,?)").bind(&rid).bind(uid).bind(&ext).bind(id("Stock")).bind(o.to_string()).bind(ts).execute(&mut **t).await?;
    audit(t,actor,"分配自有实例",&rid,&format!("{ext} → {uid} · {days} 天 · {price} 分/30天")).await?;
    Ok(json!({"id":rid}))
}
pub async fn renew(s:&App,t:&mut Tx<'_>,uid:&str,rid:&str,v:&V)->Result<V>{
    let raw:String=scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending IS NULL")
        .bind(rid).bind(uid).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    let mut o=parse(raw.clone())?;
    let (p,c)=connection()?;
    verify(&o,&c)?;
    let price=num(&o,"stockRate");
    if v["confirmed"]!=true || o["policy"]["renew"]!=true || v["before"]!=o["expires"] || v["rate"]!=price || price<1 {return Err(conflict());}
    let _slot=s.remote_slots.acquire().await?;
    let h=read(&p,&c).await?;
    let ts=now();
    let end=num(&o,"expires")+30*DAY;
    if num(&o,"expires")<=ts || h["status"]!="已激活" || end>num(&h,"expires"){return Err(bad("可用租期不足，请联系管理员，未扣费"));}
    o["expires"]=json!(end);
    if q("UPDATE instances SET body=?,updated=? WHERE id=? AND uid=? AND BINARY body=? AND pending IS NULL")
        .bind(o.to_string()).bind(ts).bind(rid).bind(uid).bind(raw).execute(&mut **t).await?.rows_affected()!=1{return Err(conflict());}
    let oid=id("B");
    let line=json!({"name":o["name"],"instanceId":rid,"summary":"自有实例续费 30 天","quantity":1,"period":"30 天","unitRecurring":price,"unitSetup":0,"amount":price,"before":v["before"],"expires":end});
    q("INSERT INTO orders(id,uid,label,kind,state,total,captured,items,instance_id,created,expires,paid) VALUES(?,?,?,'续费','已支付',?,?,?,?,?,?,?)")
        .bind(&oid).bind(uid).bind(st(&o,"name")).bind(price).bind(price).bind(json!([line]).to_string()).bind(rid).bind(ts).bind(ts).bind(ts).execute(&mut **t).await?;
    q("INSERT INTO invoices(order_id,total,applied) VALUES(?,?,?)").bind(&oid).bind(price).bind(price).execute(&mut **t).await?;
    q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,instance_id,updated,due) VALUES(?,?,?,1,?,0,'done','自有租期续费',?,'{}',?,?,?)")
        .bind(id("J")).bind(&oid).bind(uid).bind(price).bind(line.to_string()).bind(rid).bind(ts).bind(ts).execute(&mut **t).await?;
    sales::post(t,uid,&oid,Some(&oid),"续费",st(&o,"name"),-price,0).await?;
    audit(t,uid,"自有实例续费",rid,&format!("{oid} · 到期 {end}")).await?;
    Ok(json!({"id":oid,"expires":end}))
}

pub async fn check_sale(s:&App,o:&V)->Result<()> {
    let _slot=s.remote_slots.acquire().await?;
    let (p,c)=connection()?;
    verify(o,&c)?;
    let h=read(&p,&c).await?;
    if h["status"]!="已激活" || !matches!(st(&h,"powerStatus"),"on"|"off")
        || h["ip"]!=o["ip"] || num(&h,"expires")<num(o,"expires"){
        return Err(bad("上游状态或租期已变动，请重新核对"));
    }
    Ok(())
}
