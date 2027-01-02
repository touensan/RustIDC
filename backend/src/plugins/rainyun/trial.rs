//! Customer trials. The one-order acceptance grant is an independent control.
use super::*;
use std::os::unix::fs::{OpenOptionsExt,PermissionsExt};
use std::io::Write;
use ring::hmac;
const KEY:&str="rain.subject.key";
fn lost()->anyhow::Error{bad("试用实名密钥缺失或不匹配，请管理员恢复原密钥")}
pub(super) async fn key(t:&mut Tx<'_>,init:bool)->Result<Option<Vec<u8>>>{
    let existing:Option<String>=scalar("SELECT body FROM config_store WHERE item='rain.subject.id' LOCK IN SHARE MODE").fetch_optional(&mut **t).await?;
    if existing.is_none()&&!init{return Ok(None)}
    let path=config_root().join(KEY);
    if existing.is_none(){
        if q("SELECT 1 FROM rain_subjects LIMIT 1 LOCK IN SHARE MODE").fetch_optional(&mut **t).await?.is_some() || q("SELECT 1 FROM rain_claims LIMIT 1 LOCK IN SHARE MODE").fetch_optional(&mut **t).await?.is_some(){return Err(lost())}
        if !path.try_exists()? {
            let mut f=std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|_|lost())?;
            f.write_all(&rand::random::<[u8;32]>())?;
            f.sync_all()?;
        }
    }
    let m=path.symlink_metadata().map_err(|_|lost())?;
    if !m.is_file() || m.permissions().mode()&0o777!=0o600 || m.len()!=32{return Err(lost())}
    let bytes=std::fs::read(path).map_err(|_|lost())?;
    let tag=json!(hash(&bytes));
    if let Some(raw)=existing{if parse(raw)?!=tag{return Err(lost())}}else{save(t,"rain.subject.id",&tag).await?}
    Ok(Some(bytes))
}
fn fingerprint(k:&[u8],kind:&str,number:&str)->String{
    let tag=hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256,k),format!("{kind}\0{}",number.trim().to_ascii_uppercase()).as_bytes());
    tag.as_ref().iter().map(|b|format!("{b:02x}")).collect()
}
async fn remember(t:&mut Tx<'_>,uid:&str,attempt:&str,k:&[u8],subject:&str)->Result<()>{
    q("INSERT IGNORE INTO rain_subjects VALUES(?,?,?,?)").bind(attempt).bind(uid).bind(hash(k)).bind(subject).execute(&mut **t).await?;
    Ok(())
}
pub async fn personal(t:&mut Tx<'_>,uid:&str,rid:&str,card:&str)->Result<()>{
    // Pending attempts never participate in a limit until verified.
    if let Some(k)=key(t,false).await? {remember(t,uid,rid,&k,&fingerprint(&k,"personal",card)).await?}
    Ok(())
}
pub async fn legacy(t:&mut Tx<'_>,uid:&str)->Result<bool>{
    Ok(key(t,false).await?.is_some() && q("SELECT 1 FROM rain_subjects s JOIN identity_attempts a ON a.id=s.attempt WHERE a.uid=? AND a.state='passed' LIMIT 1").bind(uid).fetch_optional(&mut **t).await?.is_none())
}
pub fn is(a:&V)->bool{a["_merchant"]==MERCHANT && matches!(st(a,"rainMode"),"trial"|"convert")}
// Cloud servers and dedicated machines share the whole order flow. Only the
// supplier paths and a few fields differ.
pub fn machine(family:&str)->bool{matches!(family,"rcs"|"rbm")||game::OPEN&&family=="rgs"}
// A game server tier carries its size after the plan number, as in ry.rgs.349-4.
pub fn target(pid:&str)->Result<(&'static str,i64)>{
    let (kind,id)=match pid.strip_prefix("ry.").and_then(|s|s.split_once('.')){
        Some(("rcs",id))=>("rcs",id),
        Some(("rbm",id))=>("rbm",id),
        Some(("rgs",tier))=>("rgs",tier.split_once('-').filter(|(_,n)|n.parse::<i64>().is_ok_and(|n|n>0)).ok_or_else(conflict)?.0),
        _=>return Err(conflict())
    };
    Ok((kind,id.parse::<i64>().ok().filter(|n|*n>0).ok_or_else(conflict)?))
}
/// Whether the supplier should still report this delivered machine as a trial.
pub fn on_trial(i:&V)->bool{i["afterSale"]["stage"]=="window"&&!i["_converted"].is_number()}
pub fn plan(pid:&str)->Result<i64>{Ok(target(pid)?.1)}
pub fn kind(pid:&str)->Result<&'static str>{Ok(target(pid)?.0)}
pub async fn configure(t:&mut Tx<'_>,o:&mut V,v:&V,eval:&mut V)->Result<()>{
    let Some(c)=v.get("rainTrial") else{return Ok(())};
    if o["merchant"]!=MERCHANT || !machine(st(o,"family")){return Err(conflict())}
    if c["enabled"]==false{o["rainTrial"]=V::Null;return Ok(())}
    for b in ["enabled","requireKyc","strict","convert"]{if !c[b].is_boolean(){return Err(bad("请检查试用开关"))}}
    let mut cfg=json!({"enabled":true,"requireKyc":c["requireKyc"],"strict":c["strict"],"convert":c["convert"]});
    for k in ["retentionHours","monthRetentionDays","ipRetentionDays"]{cfg[k]=json!(c[k].as_i64().filter(|x|(1..=8760).contains(x)).ok_or_else(||bad("请核对过期保留时长"))?)}
    cfg["refundNote"]=json!(field(c,"refundNote",150)?);
    for k in ["price","limit","daily","active","hours","convertPrice"]{
        if k=="convertPrice"&&c["convert"]==false{continue}
        let min=if k=="hours"{1}else{0};
        cfg[k]=json!(c[k].as_i64().filter(|x|(min..=100_000_000).contains(x)).ok_or_else(||bad("请填写有效的试用价格、时长和限额"))?);
    }
    let cost=provision::trial_cost(st(o,"pid"),&o["_trialSpec"]["config"]).await.ok();
    let sale=num(&cfg,"price");
    let cap=cost.unwrap_or(sale).max(sale);
    if cost.is_none()||cap>sale{
        eval["hasLossRisk"]=json!(true);
        eval["affectedCount"]=json!(1);
        eval["worstMarginFen"]=json!(num(eval,"worstMarginFen").min(sale-cap));
        eval["summary"]=json!(format!("{} 试用售价 {sale} 分，{}。下单时成本超过 {cap} 分将拒绝收款。",st(eval,"summary"),cost.map(|n|format!("实时报价 {n} 分")).unwrap_or("暂时无法报价".into())));
        eval["snapshotHash"]=json!(hash(json!([eval["snapshotHash"],o["id"],cfg,cost]).to_string()));
    }
    key(t,true).await?;
    o["_trialSoldOut"]=json!(false);
    o["rainTrial"]=cfg;o["_trialCap"]=json!(cap);
    Ok(())
}
pub fn guard(a:&V,cost:i64,sale:i64)->Result<()>{
    if cost<=0 || cost>num(a,"_trialCap") || sale!=num(a,"_trialSale"){return Err(bad("试用或转正成本变动，请联系商家复核价格"))}Ok(())
}
pub async fn reprice(a:&V,ordering:bool)->Result<()>{
    if is(a){
        if a["rainMode"]=="convert"{provision::before_convert(a).await?}
        let cost=provision::price(a).await?;
        guard(a,cost,num(a,"amount"))?;
        if (ordering||!after::is(a))&&cost!=num(a,"_cost"){return Err(bad("上游报价已变，请重新下单"))}
    }
    Ok(())
}
pub(super) async fn verified(t:&mut Tx<'_>,uid:&str)->Result<(Vec<String>,bool)>{
    let k=key(t,false).await?.ok_or_else(lost)?;
    let mut subjects=Vec::new();
    if let Some(r)=q("SELECT id,credit_code FROM enterprise_kyc WHERE uid=? AND status='approved' FOR UPDATE").bind(uid).fetch_optional(&mut **t).await?{
        let s=fingerprint(&k,"enterprise",r.get("credit_code"));
        remember(t,uid,r.get("id"),&k,&s).await?;
        subjects.push(s)
    }
    let personal=q("SELECT s.subject FROM identity_attempts a LEFT JOIN rain_subjects s ON a.id=s.attempt WHERE a.uid=? AND a.state='passed' AND a.verified_at IS NOT NULL FOR UPDATE").bind(uid).fetch_all(&mut **t).await?;
    for r in &personal {if let Some(s)=r.get::<Option<String>,_>(0){subjects.push(s)}}
    if let Some(subject)=subjects.first(){
        q("UPDATE rain_claims SET subject=? WHERE uid=? AND subject=''").bind(subject).bind(uid).execute(&mut **t).await?;
    }
    Ok((subjects,!personal.is_empty()))
}
pub async fn claim(t:&mut Tx<'_>,uid:&str,oid:&str,a:&V)->Result<()>{
    let o=parse(scalar("SELECT body FROM offers WHERE id=? FOR UPDATE").bind(st(a,"offerId")).fetch_one(&mut **t).await?)?;
    let c=if after::is(a){&o["afterSale"]}else{&o["rainTrial"]};
    if after::is(a)&&(!after::visible(&o)||!after::matches(&o,&after::rules(t).await?)){return Err(conflict())}
    if o["_trialSoldOut"]==true || c["enabled"]!=true || o["version"]!=a["version"]{return Err(conflict())}
    if after::is(a)&&!catalog::available(&o){return Err(bad("暂时缺货"))}
    let (subjects,personal)=verified(t,uid).await?;
    if after::is(a)&&subjects.is_empty()&&!personal{
        let rules=after::rules(t).await?;
        let limit=rules["unverifiedLimit"].as_i64().unwrap_or(3);
        q("SELECT id FROM users WHERE id=? FOR UPDATE").bind(uid).fetch_optional(&mut **t).await?;
        let active=q("SELECT c.oid FROM rain_claims c LEFT JOIN rain_after a ON a.oid=c.oid WHERE c.uid=? AND c.until_ms>=0 AND ((c.until_ms=0 AND a.oid IS NULL) OR a.stage='held' OR (a.stage='window' AND a.deadline>?)) FOR UPDATE").bind(uid).bind(now()).fetch_all(&mut **t).await?;
        if active.len() as i64>=limit{return Err(bad("已达到未实名账号同时处于售后期的台数上限"))}
    }
    if subjects.is_empty() && ((c["requireKyc"]==true&&!personal) || (c["strict"]==true&&(num(c,"limit")>0||after::is(a)))){return Err(bad("购买此商品需完成实名认证"))}
    let mut users=std::collections::HashSet::from([uid.to_string()]);
    for s in &subjects{
        for r in q("SELECT s.uid FROM rain_subjects s LEFT JOIN identity_attempts a ON a.id=s.attempt LEFT JOIN enterprise_kyc e ON e.id=s.attempt WHERE s.subject=? AND (a.state='passed' OR e.status='approved') LOCK IN SHARE MODE").bind(s).fetch_all(&mut **t).await?{users.insert(r.get(0));}
    }
    let at=now();
    let mut counts=[0i64;3];
    for r in q("SELECT uid,subject,created,until_ms FROM rain_claims WHERE offer=? AND until_ms>=0 FOR UPDATE").bind(st(a,"offerId")).fetch_all(&mut **t).await?{
        let until:i64=r.get("until_ms");
        counts[0]+=i64::from(users.contains(r.get::<&str,_>("uid"))||subjects.contains(&r.get("subject")));
        counts[1]+=i64::from(r.get::<i64,_>("created")/86400000==at/86400000);
        counts[2]+=i64::from(until==0||until>at);
    }
    for (name,n) in ["limit","daily","active"].into_iter().zip(counts){if num(c,name)>0&&n>=num(c,name){return Err(bad("已达试用限额"))}}
    q("INSERT INTO rain_claims(oid,uid,offer,subject,created,cost) VALUES(?,?,?,?,?,?)").bind(oid).bind(uid).bind(st(a,"offerId")).bind(subjects.first().cloned().unwrap_or_default()).bind(at).bind(num(a,"_cost")).execute(&mut **t).await?;
    Ok(())
}
pub async fn quote(o:&V,a:&mut V,old:Option<&V>)->Result<plugins::UnitPrice>{
    let c=old.map_or(&o["rainTrial"],|i|&i["rainTrial"]);
    if c["enabled"]!=true || o["merchant"]!=MERCHANT || !machine(st(o,"family")) || (a["period"]!="monthly"&&!after::is(a)) || a["quantity"]!=1 || a["ipCount"].as_i64().is_some_and(|n|n>1) || !after::is(a) && !matches!(st(&a["options"],"add_disk_size"),""|"0") {return Err(bad("试用仅支持单台基础配置"))}
    a["_pid"]=o["pid"].clone();a["_merchant"]=json!(MERCHANT);
    let sale=if let Some(i)=old{
        if c["convert"]!=true || i["auto"]!=false{return Err(bad("该试用不支持转正"))}
        a["_trialSpec"]=i["_trialSpec"].clone();a["rainMode"]=json!("convert");a["_trialIp"]=i["ip"].clone();a["_trialZone"]=i["_trialZone"].clone();
        provision::before_convert(a).await?;
        a["_trialCap"]=c["convertPrice"].clone();
        num(c,"convertPrice")
    }else{
        after::check_ip(o,a)?;
        if o["_trialSoldOut"]==true{return Err(bad("此套餐试用暂时缺货"))}
        a["_trialIpKind"]=a["options"]["ip"].clone();
        a["_trialSpec"]=o["_trialSpec"].clone();
        if !a["_trialSpec"].is_object(){return Err(bad("请商家先同步套餐规格"))}
        // A dedicated machine has fixed disks, recorded when its plan was synced.
        if o["family"]=="rcs"{a["_trialSpec"]["Disk"]=list(&o["options"]).iter().find(|x|x["key"]=="disk_type").and_then(|op|list(&op["values"]).iter().find(|x|x["id"]==a["options"]["disk_type"])).map(|d|json!(num(d,"base")+st(&a["options"],"add_disk_size").parse::<i64>().unwrap_or(0))).unwrap_or(V::Null);}
        if ["CPU","Memory","Disk"].iter().any(|k|num(&a["_trialSpec"],k)<=0){return Err(bad("套餐规格待同步"))}
        a["rainMode"]=json!("trial");a["_trialCap"]=o["_trialCap"].clone();
        a["rainTrial"]=c.clone();
        a["_fulfilment"]["create"]["try"]=json!(true);
        num(c,"price")
    };
    a["_trialSale"]=json!(sale);
    let cost=provision::price(a).await?;
    guard(a,cost,sale)?;
    if old.is_some(){a["_rainRenewFen"]=json!(cost)}
    Ok(plugins::UnitPrice{cost,setup:0,recurring:sale})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn trial_delivery_and_conversion(){
        let mut a=json!({"rainMode":"trial","_merchant":"rainyun","_pid":"ry.rcs.500","quantity":1,"period":"monthly","options":{"os":"12"},"_trialCap":100,"_trialSale":0,"_fulfilment":{"create":{"try":true,"os_id":12,"plan_id":500}}});
        let grant=json!({"zone":"z","customerTrial":true});
        assert!(provision::parameters(&a,&grant).unwrap().get("key_pair_ids").is_none());
        assert!(provision::parameters(&a,&V::Null).is_err());
        assert_eq!(provision::parameters(&a,&grant).unwrap()["try"],true);
        for (size,after,ok) in [(20,true,true),(30,true,false),(20,false,false)]{
            let mut b=a.clone();
            b["options"]["add_disk_size"]=json!("20");b["_fulfilment"]["create"]["add_disk_size"]=json!(size);
            b["afterSale"]=json!({"enabled":after});
            assert_eq!(provision::parameters(&b,&grant).is_ok(),ok);
        }
        assert!(guard(&a,100,0).is_ok()&&guard(&a,101,0).is_err());
        a["_trialSpec"]=json!({"CPU":2,"Memory":4096,"Disk":30});
        let mut v=json!({"EIPList":[{"Type":"IPv4","IP":"192.0.2.1"}],"Data":{"Plan":{"region":"z"},"CPU":2,"Memory":4096,"Disk":30,"Zone":"其他","ID":8,"PlanID":500,"OsID":12,"MainIPv4":"192.0.2.1","Status":"running","Try":true,"AutoRenew":false,"ExpDate":1800000000}});
        assert_eq!(provision::read_trial(&v,8,&a,"z",true).unwrap().1,1800000000000);
        v["Data"]["AutoRenew"]=json!(true);
        assert!(provision::read_trial(&v,8,&a,"z",true).is_err());
        v["Data"]["AutoRenew"]=json!(false);v["Data"]["Try"]=json!(false);
        assert!(provision::read_trial(&v,8,&a,"z",true).is_err());
        // The dedicated server detail reports its size on the plan and its power apart.
        let mut real=json!({"MachinePasswordAvailable":true,"EIPList":[{"Type":"IPv4","IP":"192.0.2.1"}],"Data":{"Plan":{"region":"z","cpu":48,"memory":32,"storage":480},"ID":8,"PlanID":500,"OsID":12,"MainIPv4":"192.0.2.1","Status":"ready","power_status":"on","Try":true,"AutoRenew":false,"ExpDate":1800000000}});
        let mut b=a.clone();b["_pid"]=json!("ry.rbm.500");b["_trialSpec"]=json!({"CPU":48,"Memory":32,"Disk":480});
        let seen=provision::dedicated(real.clone());
        assert_eq!((&seen["Data"]["Status"],&seen["Data"]["MachinePasswordAvailable"]),(&json!("running"),&json!(true)));
        assert!(provision::read_trial(&seen,8,&b,"z",true).is_ok());
        for (state,power,want) in [("ready","off","stopped"),("ready","booting","creating"),("deploying","on","creating"),("failed deployment","off","failed")]{
            real["Data"]["Status"]=json!(state);real["Data"]["power_status"]=json!(power);
            let seen=provision::dedicated(real.clone());
            assert_eq!(seen["Data"]["Status"],want);assert!(provision::read_trial(&seen,8,&b,"z",true).is_err());
        }
        assert_eq!((target("ry.rcs.7").unwrap(),target("ry.rbm.7").unwrap()),(("rcs",7),("rbm",7)));
        assert_eq!(target("ry.rgs.349-4").unwrap(),("rgs",349));
        for pid in ["ry.rgs.7","ry.rgs.7-0","ry.rgs.-4","ry.rcs.7-4","ry.rbm.0","ry.rbm.x","rbm.7"]{assert!(target(pid).is_err())}
        a["rainMode"]=json!("convert");a["instanceId"]=json!("i");a["externalId"]=json!("8");
        assert_eq!(provision::parameters(&a,&grant).unwrap(),json!({"duration":1}));
        assert!(provision::read_trial(&v,8,&a,"z",false).is_ok());
        assert!(provision::read_trial(&v,9,&a,"z",false).is_err());
    }
    #[tokio::test]
    #[ignore="isolated rain trial database and private config"]
    async fn trial_mysql()->Result<()>{
        let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
        anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_"));
        anyhow::ensure!(secret("rainyun.key").as_deref()==Some("fixture"));
        migrate(&db).await?;migrate(&db).await?;
        let mut t=db.begin().await?;
        key(&mut t,true).await?;
        let o=json!({"id":"o","version":1,"rainTrial":{"enabled":true,"requireKyc":true,"limit":1}});
        q("INSERT INTO offers VALUES('o','ry.rcs.500',?,1,0)").bind(o.to_string()).execute(&mut *t).await?;
        let a=json!({"offerId":"o","version":1,"_cost":100});
        assert!(claim(&mut t,"n","no",&a).await.is_err());
        for u in ["a","b","legacy"]{
            q("INSERT INTO identity_attempts(id,uid,request_hash,provider_hash,consent_at,state,verified_at) VALUES(?,?,'h','p',1,'passed',2)").bind(u).bind(u).execute(&mut *t).await?;
            if u!="legacy"{personal(&mut t,u,u,"fixture").await?}
        }
        claim(&mut t,"legacy","first",&a).await?;
        assert!(claim(&mut t,"legacy","second",&a).await.is_err());
        t.commit().await?;
        let attempt=|uid:&'static str|{let db=db.clone();let a=a.clone();async move{
            let mut t=db.begin().await?;
            claim(&mut t,uid,uid,&a).await?;t.commit().await?;
            Ok::<_,anyhow::Error>(())
        }};
        let (x,y)=tokio::join!(attempt("a"),attempt("b"));assert_ne!(x.is_ok(),y.is_ok());
        let mut t=db.begin().await?;
        q("UPDATE rain_claims SET until_ms=-1 WHERE oid!='first'").execute(&mut *t).await?;
        personal(&mut t,"legacy","legacy","fixture").await?;
        assert!(claim(&mut t,"a","new",&a).await.is_err());
        let path=config_root().join(KEY);
        std::fs::write(&path,[0u8;32])?;
        assert!(key(&mut t,true).await.is_err());
        std::fs::remove_file(path)?;
        assert!(key(&mut t,true).await.is_err());
        Ok(())
    }
}
pub async fn key_error(t:&mut Tx<'_>)->bool{key(t,false).await.is_err()}
