//! Rainyun RCS. Never pass an arbitrary response, secret or password to the job ledger.
use super::*;

pub(crate) fn eligible(a:&V)->bool {
    a["_pid"]=="ry.rcs.1197" && a["family"]=="rcs" && a["zone"]=="cn-hk1"
        && a["quantity"]==1 && a["period"]=="monthly" && a["ipCount"]==1
        && a["options"]==json!({"ip":"ipv4","os":"152","disk_type":"ssd","add_disk_size":"0"})
        && a.get("dataDisks").is_none_or(|d|d.as_array().is_some_and(Vec::is_empty))
        && a.get("trafficPackGB").is_none() && num(a,"dataDiskAmount")==0 && num(a,"trafficPackAmount")==0
        && ["try","with_coupon_id","couponId","downstream","autoRenew","auto"].iter().all(|k|a.get(k).is_none())
        && st(a,"couponCode").is_empty() && num(a,"discountFen")==0 && a["_adminManual"]!=true
}

pub(super) fn fen(v:&V)->Result<i64>{
    let s=match v {V::Number(n)=>n.to_string(),V::String(s)=>s.clone(),_=>return Err(unavailable())};
    let (whole,frac)=s.split_once('.').unwrap_or((&s,""));
    if whole.is_empty() || frac.len()>2 || s.ends_with('.') || !whole.bytes().chain(frac.bytes()).all(|b|b.is_ascii_digit()){
        return Err(unavailable())
    }
    format!("{whole}{frac:0<2}").parse().map_err(|_|unavailable())
}

pub(super) async fn request(path:&str,query:&V,body:Option<&V>)->Result<V>{
    request_status(path,query,body,&mut V::Null,true).await
}
pub(super) async fn request_status(path:&str,query:&V,body:Option<&V>,status_out:&mut V,retry_reads:bool)->Result<V>{
    if body.is_some(){ensure_writes()?}
    if body.is_some()&&!path.ends_with("/stop")&&!path.ends_with("/poweroff")&&!after::allowed(){return Err(bad("本站采购未授权"))}
    let key=secret("rainyun.key").ok_or_else(unavailable)?;
    #[cfg(any(test,feature="lab"))]
    let base={
        if key!="fixture" {return Err(unavailable())}
        let port=secret("rain.mock.port").ok_or_else(unavailable)?.parse::<u16>()?;
        format!("http://127.0.0.1:{port}")
    };
    #[cfg(not(any(test,feature="lab")))]
    let base=api_base(Some(&key))?;
    let client=CLIENT.get_or_init(||wire::builder().build().expect("http client"));
    let url=format!("{base}/{path}");
    let req=match body {Some(b)=>client.post(url).json(b),None if query.is_null()=>client.get(url),None=>client.get(url).query(query)};
    let req=if wire::anonymous(path){req}else{req.headers(wire::headers(&key)?)};
    let mut r=wire::send(req,retry_reads).await?;
    let status=r.status();
    *status_out=json!({"http":status.as_u16()});
    if body.is_some()&&status.as_u16()==444{return Err(fail(503,"SEND_UNKNOWN","操作结果待确认"))}
    let mut bytes=Vec::new();
    while let Some(c)=r.chunk().await.map_err(|_|unavailable())? {
        if bytes.len()+c.len()>8*1024*1024 {return Err(unavailable())}
        bytes.extend_from_slice(&c)
    }
    let mut v:V=serde_json::from_slice(&bytes).map_err(|_|unavailable())?;
    status_out["code"]=json!(v["code"].as_i64());
    if path.ends_with("/changeos")&&status==400&&v["code"]==70027{return Err(fail(409,"NOT_STOPPED","请确认已关机后重试"))}
    if status==401||status==403||matches!(v["code"].as_i64(),Some(401|403|30093)){
        if status!=401&&status!=403{wire::denied_key(path).await?}
        return Err(fail(403,"RAIN_AUTH","请核对密钥权限和来源 IP"))
    }
    if (status==429||v["code"]==429)&&body.is_none(){return Err(fail(429,"RATE_LIMIT","请求过于频繁，已延后重试"))}
    if status.is_client_error()&&matches!(path,"product/rcs/"|"product/rbm/"|"product/rgs/")&&body.is_some_and(|b|b["try"]==true)&&v["data"]["ID"].is_null()&&v["data"]["id"].is_null()&&!v["data"].is_number()&&v["data"].as_str().is_none_or(|x|x.parse::<i64>().is_err()){
        if status==400&&v["code"]==70001{return Err(fail(409,"TRIAL_STOCK","试用库存不足"))}
        return Err(fail_detail(409,"TRIAL_REJECT","待核对开通结果",json!({"code":v["code"].as_i64()})))
    }
    if status!=200 || v["code"]!=200 || v["data"].is_null(){return Err(unavailable())}
    Ok(v["data"].take())
}

pub(crate) async fn balance()->Result<i64>{
    let user=request("user/",&json!({"no_cache":true}),None).await?;
    funds(&user)
}

fn host(a:&V)->Result<i64>{
    let id=st(a,"externalId").parse::<i64>()?;
    if id<=0 || id.to_string()!=st(a,"externalId"){return Err(conflict())}
    Ok(id)
}

pub(crate) async fn price(a:&V)->Result<i64>{
    if trial::is(a)&&a["rainMode"]=="trial"{return trial_cost(st(a,"_pid"),&a["_trialSpec"]["config"]).await}
    let q=if a["instanceId"].is_null(){
        json!({"scene":"create","duration":1,"plan_id":1197,"with_eip_num":1,"disk_type":"ssd","add_disk_size":0})
    }else{json!({"scene":"renew","duration":1,"product_id":host(a)?})};
    let v=request("product/rcs/price",&q,None).await?;
    let n=fen(&v["price"])?;
    if n<=0 || n>1_000_000_000 || fen(&v["detail"]["coupon_value"])?!=0 {return Err(conflict())}
    Ok(n)
}

pub(crate) async fn ids(kind:&str)->Result<Vec<i64>>{
    let mut ids=std::collections::BTreeSet::new();
    let mut total=None;
    for page in 1..=20 {
        let q=json!({"options":json!({"page":page,"perPage":100}).to_string()});
        let v=request(&format!("product/{kind}/"),&q,None).await?;
        let n=v["TotalRecords"].as_u64().filter(|n|*n<=2000).ok_or_else(conflict)?;
        if total.replace(n).is_some_and(|old|old!=n){return Err(conflict())}
        let records=vals(&v["Records"])?;
        for r in records {
            let id=num(r,"ID");
            if id<=0 || !ids.insert(id){return Err(conflict())}
        }
        if ids.len() as u64==n {return Ok(ids.into_iter().collect())}
        if records.is_empty() || ids.len() as u64>n {break}
    }
    Err(conflict())
}

pub(crate) async fn plan(create:bool)->Result<()> {
    let v=request("product/rcs/plans",&json!({}),None).await?;
    if !list(&v).iter().any(|p|p["id"]==1197 && p["region"]=="cn-hk1" && p["line"]=="opt"
        && p["charge_type"]=="package" && p["subtype"]=="kvm" && p["disk_size"]["ssd"]==30
        && (!create || (p["is_selling"]==true && num(p,"available_stock")>0))) {return Err(conflict())}
    Ok(())
}

pub(crate) fn parameters(a:&V,g:&V)->Result<V>{
    if trial::is(a){
        if g["customerTrial"]!=true || a["quantity"]!=1 || (a["period"]!="monthly" && !after::is(a)) || num(a,"discountFen")!=0{return Err(conflict())}
        if a["rainMode"]=="convert"{host(a)?;return Ok(json!({"duration":1}))}
        let mut b=a["_fulfilment"]["create"].clone();
        if b["plan_id"]!=trial::plan(st(a,"_pid"))? || b["try"]!=true || num(&b,"os_id")<=0{return Err(conflict())}
        let extra=if after::is(a){st(&a["options"],"add_disk_size").parse::<i64>().unwrap_or(0)}else{0};
        if extra<0||num(&b,"add_disk_size")!=extra{return Err(conflict())}
        b.as_object_mut().ok_or_else(conflict)?.remove("key_pair_ids");
        if !st(g,"zone").is_empty(){b["zone"]=g["zone"].clone();}
        return Ok(b)
    }
    if g["customerTrial"]==true || !eligible(a) {return Err(conflict())}
    if !a["instanceId"].is_null(){host(a)?;return Ok(json!({"duration":1}))}
    Ok(json!({"plan_id":1197,"os_id":152,"duration":1,"with_eip_num":1,
        "disk_type":"ssd","add_disk_size":0,"zone":field(g,"zone",40)?}))
}

pub(crate) async fn send_once(a:&V,body:&V)->Result<i64>{
    let create=a["instanceId"].is_null();
    let kind=trial::kind(st(a,"_pid"))?;
    let path=if create {format!("product/{kind}/")}else{format!("product/{kind}/{}/renew/",host(a)?)};
    let v=request(&path,&V::Null,Some(body)).await?;
    if create {v["ID"].as_i64().filter(|id|*id>0).ok_or_else(conflict)}else{millis(&v)}
}

pub(crate) fn millis(v:&V)->Result<i64>{
    v.as_i64().filter(|n|(1_000_000_000..10_000_000_000).contains(n)).map(|n|n*1000).ok_or_else(conflict)
}

pub(crate) async fn detail(kind:&str,id:i64)->Result<V>{
    if id<=0 {return Err(conflict())}
    let v=request(&format!("product/{kind}/{id}/"),&json!({}),None).await?;
    Ok(match kind{"rbm"=>dedicated(v),"rgs"=>game::detail(v),_=>v})
}
// Dedicated servers report their size on the plan and their power separately.
// Present them in the cloud server's shape so every later check stays shared.
pub(crate) fn dedicated(mut v:V)->V{
    let access=v["MachinePasswordAvailable"].clone();
    let d=&mut v["Data"];
    if !d.is_object(){return v}
    let status=match (st(d,"Status"),st(d,"power_status")){
        ("ready","on")=>"running",
        ("ready","off")=>"stopped",
        ("failed deployment"|"test_failed"|"banned",_)=>"failed",
        _=>"creating"
    };
    d["Status"]=json!(status);
    for (to,from) in [("CPU","cpu"),("Memory","memory"),("Disk","storage")]{d[to]=d["Plan"][from].clone();}
    d["MachinePasswordAvailable"]=access;
    v
}
// Ask the system to shut down first. Cut the power only when it does not respond.
pub(crate) async fn halt(kind:&str,id:i64,force:bool)->Result<V>{
    if kind=="rbm"{return request(&format!("product/rbm/{id}/poweroff"),&V::Null,Some(&json!({"stop_mode":if force{"hard"}else{"soft"}}))).await}
    request(&format!("product/{kind}/{id}/stop"),&V::Null,Some(&json!({}))).await
}

pub(crate) fn inspect(info:&V,id:i64,zone:&str)->Result<(String,i64)> {
    let d=&info["Data"];
    let ip=st(d,"MainIPv4");
    let addr=ip.parse::<std::net::Ipv4Addr>()?;
    if addr.is_private() || addr.is_loopback() || addr.is_unspecified() || addr.is_link_local()
        || addr.is_multicast() || addr.is_broadcast() || addr.octets()[0]==0 || addr.octets()[0]>=240
        || (addr.octets()[0]==100 && (64..128).contains(&addr.octets()[1]))
        || d["ID"]!=id || d["PlanID"]!=1197 || d["OsID"]!=152 || zone.is_empty() || d["Zone"]!=zone
        || d["Disk"]!=30 || d["Try"]!=false || d["AutoRenew"]!=false || d["Status"]!="running"
        || !matches!(list(&info["EIPList"]),[e] if e["IP"]==ip)
        || ["EDiskList","NatList"].iter().any(|k|info.get(k).is_none_or(|v|!v.is_null() && !v.as_array().is_some_and(Vec::is_empty))) {
        return Err(conflict())
    }
    Ok((ip.into(),millis(&d["ExpDate"])?))
}

// A successful mutation is not a verified charge. Require independent expense review.
pub(crate) fn proven_charge(_receipt:&V)->bool {false}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn amounts_and_units(){
        for n in [V::Null,json!(""),json!("-2"),json!("1.001"),json!("x"),json!(false)] {assert!(fen(&n).is_err())}
        assert_eq!(fen(&json!(19.5)).unwrap(),1950);
        assert_ne!(fen(&json!("19.51")).unwrap(),1950);
        for (m,p,n) in [(json!(29.005),json!(0),2900),(json!("29.999"),json!(0.129),3011),(json!(0.1),V::from(3),310),(json!(-0.004),json!(1),100),(json!(7),json!(0),700)]{
            assert_eq!(funds(&json!({"Money":m,"MoneyFromPoint":p})).unwrap(),n);
        }
        for m in [V::Null,json!("x.123"),json!("1."),json!("1.2x4"),json!("-"),json!(true)]{assert!(funds(&json!({"Money":m,"MoneyFromPoint":0})).is_err())}
        assert_eq!(millis(&json!(1800000000)).unwrap(),1800000000000);
        assert!(millis(&json!(1800000000000i64)).is_err());
    }
    #[test]
    fn strict_detail(){
        let v=json!({"Data":{"ID":7,"MainIPv4":"8.8.8.8","PlanID":1197,"OsID":152,"Zone":"hk","Disk":30,
            "Try":false,"AutoRenew":false,"Status":"running","ExpDate":1800000000},
            "EIPList":[{"IP":"8.8.8.8"}],"EDiskList":[],"NatList":[]});
        assert!(inspect(&v,7,"hk").is_ok());
        for (k,x) in [("ID",json!(8)),("OsID",json!(153)),("PlanID",json!(1)),("AutoRenew",json!(true)),("AutoRenew",V::Null),("Zone",json!("x")),("Status",json!("off"))]{
            let mut other=v.clone();other["Data"][k]=x;assert!(inspect(&other,7,"hk").is_err());
        }
        assert!(!proven_charge(&v));
    }
}

pub async fn trial_cost(pid:&str,config:&V)->Result<i64>{
    let (kind,id)=trial::target(pid)?;
    let mut query=json!({"scene":"try","plan_id":id});
    if config.is_object(){query["config"]=config.clone()}
    let v=request(&format!("product/{kind}/price"),&game::quotable(query),None).await?;
    let n=fen(&v["price"])?;
    if !(1..=1_000_000_000).contains(&n) || v["detail"].get("coupon_value").is_some_and(|x|fen(x).ok()!=Some(0)){return Err(conflict())}
    Ok(n)
}
fn funds(u:&V)->Result<i64>{
    spendable(&u["Money"])?.checked_add(spendable(&u["MoneyFromPoint"])?).ok_or_else(conflict)
}
// The live balance carries fractions of a cent. Only whole cents can be spent.
fn spendable(v:&V)->Result<i64>{
    let s=match v {V::Number(n)=>n.to_string(),V::String(s)=>s.clone(),_=>return Err(unavailable())};
    if let Some(rest)=s.strip_prefix('-'){return spendable(&json!(rest)).map(|_|0)}
    let Some((whole,frac))=s.split_once('.') else{return fen(&json!(s))};
    if frac.is_empty()||!frac.bytes().all(|b|b.is_ascii_digit()){return Err(unavailable())}
    fen(&json!(format!("{whole}.{}",&frac[..frac.len().min(2)])))
}
pub fn ipv4(info:&V)->Option<&str>{
    let ip=st(&info["Data"],"MainIPv4");
    let addr=ip.parse::<std::net::Ipv4Addr>().ok()?;
    let mut matched=list(&info["EIPList"]).iter().filter(|e|e["Type"]=="IPv4");
    (!addr.is_loopback()&&!addr.is_unspecified()&&!addr.is_private()&&!addr.is_multicast() && matched.next()?["IP"]==ip && matched.next().is_none()).then_some(ip)
}
pub fn read_trial(info:&V,id:i64,a:&V,region:&str,expected:bool)->Result<(String,i64)>{
    let d=&info["Data"];
    let pending=||fail(409,"TRIAL_PENDING","正在等候上游配置");
    if ["ID","PlanID","OsID","CPU","Memory","Disk","Try","AutoRenew","Status","ExpDate"].iter().any(|k|d[*k].is_null()) || d["Plan"]["region"].is_null(){return Err(pending())}
    if region.is_empty() || d["Plan"]["region"]!=region || d["ID"]!=id || d["PlanID"]!=trial::plan(st(a,"_pid"))?
        || d["OsID"]!=st(&a["options"],"os").parse::<i64>()? || d["Try"]!=expected
        || d["AutoRenew"]!=false || ["CPU","Memory","Disk"].iter().any(|k|num(d,k)<=0||d[*k]!=a["_trialSpec"][*k]){return Err(conflict())}
    if d["Status"]!="running"{return Err(pending())}
    let ip=ipv4(info).ok_or_else(pending)?;
    Ok((ip.into(),millis(&d["ExpDate"])?))
}
pub async fn before_convert(a:&V)->Result<()>{
    let id=host(a)?;
    let (ip,due)=read_trial(&detail(trial::kind(st(a,"_pid"))?,id).await?,id,a,st(a,"_trialZone"),true)?;
    if due<=now() || a["before"]!=due || a["_trialIp"]!=ip{return Err(conflict())}
    Ok(())
}

pub(crate) async fn delivery_password(kind:&str,id:i64,d:&V)->Option<String>{
    if d["ID"].as_i64()!=Some(id)||id<=0||d["MachinePasswordAvailable"]==false{return None}
    if let Some(old)=d["DefaultPass"].as_str().filter(|v|!v.is_empty()){return Some(old.to_owned())}
    if d["MachinePasswordAvailable"]!=true{return None}
    let result=request(&format!("product/{kind}/{id}/password"),&V::Null,None).await.ok()?;
    result["password"].as_str().filter(|v|!v.is_empty()).map(str::to_owned)
}
