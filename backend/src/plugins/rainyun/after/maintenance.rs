// The durable record lives on its owning instance. Only ciphertext is persisted.
// A committed send phase is followed only by observation, including after a crash.
use super::*;
use rand::{Rng,seq::SliceRandom};
pub(crate) const UNVERIFIED:&str="请提交工单确认";
const RESET:&str="正在重置密码";
const INSTALL:&str="正在重装";
const CHECK:&str="结果待核对，请提交工单";
const WAIT:&str="操作繁忙，请稍后再试";

fn password()->String{
    let mut rng=rand::rngs::OsRng;
    let sets:[&[u8];4]=[b"ABCDEFGHJKLMNPQRSTUVWXYZ",b"abcdefghijkmnpqrstuvwxyz",b"23456789",b"@%_-+"];
    let mut p:Vec<u8>=sets.iter().map(|s|*s.choose(&mut rng).unwrap()).collect();
    let chars=sets.concat();
    for _ in 4..20{p.push(chars[rng.gen_range(0..chars.len())])}
    p.shuffle(&mut rng);
    String::from_utf8(p).unwrap()
}

fn username(d:&V,image:&V)->&'static str{
    if d["OsID"].as_i64().is_none_or(|id|id<=0||id.to_string()!=st(image,"id")) ||
        d["_osById"]!=true&&d["OsInfo"]["os_type"]!=image["osType"] {return UNVERIFIED}
    match st(image,"osType"){"windows"=>"Administrator","linux"=>"root","macos"=>"admin",_=>UNVERIFIED}
}
fn choices(options:&V)->&[V]{
    list(options).iter().find(|x|x["key"]=="os").map(|x|list(&x["values"])).unwrap_or_default()
}
pub(crate) async fn login_user(db:&Pool,pid:&str,d:&V)->Result<&'static str>{
    let options=setting(db,pid).await?;
    Ok(choices(&options).iter().find(|x|x["id"]==d["OsID"].to_string()).map(|x|username(d,x)).unwrap_or(UNVERIFIED))
}
async fn available(db:&Pool,i:&V)->Result<Vec<V>>{
    let body:String=scalar("SELECT body FROM offers WHERE id=? AND pid=?").bind(st(i,"offerId")).bind(st(i,"pid")).fetch_optional(db).await?.ok_or_else(missing)?;
    let o=parse(body)?;
    let options=setting(db,st(i,"pid")).await?;
    if o["merchant"]!=MERCHANT||!trial::machine(st(&o,"family"))||o["unavailable"]==true||o["selectionHash"]!=hash(options.to_string())||o["zone"]!=i["_trialZone"]{return Err(conflict())}
    let rules=setting(db,TIERS).await?;
    Ok(choices(&options).iter().filter(|x|matches!(st(x,"osType"),"linux"|"windows"|"macos")&&st(x,"id").parse::<i64>().is_ok_and(|v|v>0)&&!st(x,"label").is_empty()&&!customer_view::restricted(st(x,"label"),&rules))
        .map(|x|json!({"id":x["id"],"label":x["label"],"osType":x["osType"]})).collect())
}
pub(crate) async fn images(s:&App,uid:&str,rid:&str)->Result<V>{
    let i=views::instance(&s.db,uid,rid).await?;
    if !is(&i)||!syncable(&i)||!list(&i["capabilities"]).contains(&json!("reinstall")){return Err(missing())}
    Ok(json!({"images":available(&s.db,&i).await?}))
}
async fn store(t:&mut Tx<'_>,rid:&str,i:&V)->Result<()>{
    q("UPDATE instances SET body=?,updated=? WHERE id=?").bind(i.to_string()).bind(now()).bind(rid).execute(&mut **t).await?;
    Ok(())
}
pub(crate) async fn request(s:&App,uid:&str,rid:&str,v:&V,key:&str)->Result<V>{
    let act=field(v,"action",16)?;
    if !matches!(act,"reset"|"reinstall")||!allowed(){return Err(bad("当前无法操作该实例"))}
    auth::confirm_owner(s,uid,v).await?;
    let old=views::instance(&s.db,uid,rid).await?;
    let op=format!("A{}",&hash(format!("{uid}/{key}"))[..32]);
    let reset=act=="reset";
    let image=if reset{V::Null}else{
        if v["erase"]!=true{return Err(bad("请确认清空系统盘"))}
        available(&s.db,&old).await?.into_iter().find(|x|x["id"]==v["image"]).ok_or_else(||bad("所选镜像暂不可用"))?
    };
    let mut t=s.db.begin().await?;
    let mut i=power::locked(&mut t,uid,rid,&old,act).await?;
    if let Some(row)=q("SELECT instance_id,action_name FROM operations WHERE id=? FOR UPDATE").bind(&op).fetch_optional(&mut *t).await?{
        if row.get::<&str,_>("instance_id")!=rid||row.get::<&str,_>("action_name")!=act{return Err(conflict())}
        return Ok(json!({"id":op}))
    }
    if i["policy"]["access"]==false||i["_transferred"]==true||!i["_credential"].is_array()||reset&&i["status"]!="运行中"{return Err(bad("当前状态无法操作"))}
    if i["_maintenance"].is_object()||q("SELECT id FROM operations WHERE uid=? AND instance_id=? AND created>? AND state IN ('处理中','待核对','已下发') LIMIT 1 FOR UPDATE")
        .bind(uid).bind(rid).bind(now()-60000).fetch_optional(&mut *t).await?.is_some(){return Err(bad("已有操作，请稍后再试"))}
    let msg=if reset{RESET}else{INSTALL};
    let now=now();
    let mut m=json!({"op":op,"phase":"prepare","image":image,"created":now,"next":0});
    let token=if reset{
        let token=id("");
        m["proof"]=json!(hash(&token));
        // Dedicated servers choose their own new password, read back afterwards.
        if trial::kind(st(&i,"pid"))?!="rbm"{m["cipher"]=json!(connections::vault(&format!("rain|{uid}|{}",st(&i,"externalId")),password().as_bytes(),true)?)}
        Some(token)
    }else{None};
    i["_loginGrant"]=V::Null;
    i["_maintenance"]=m;
    i["maintenance"]=json!(msg);
    q("INSERT INTO operations VALUES(?,?,?,?,'处理中',?,?)").bind(&op).bind(uid).bind(rid).bind(act).bind(msg).bind(now).execute(&mut *t).await?;
    store(&mut t,rid,&i).await?;
    audit(&mut t,uid,act,rid,msg).await?;
    t.commit().await?;
    Ok(json!({"id":op,"proof":token}))
}

// A short-lived, single-use receipt permits the originating tab to show the
// verified new login without retaining the customer's account password.
pub(crate) async fn result(s:&App,uid:&str,rid:&str,v:&V)->Result<V>{
    let proof=hash(field(v,"proof",64)?);
    let mut t=s.db.begin().await?;
    let mut i=parse(scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending IS NULL FOR UPDATE").bind(rid).bind(uid).fetch_optional(&mut *t).await?.ok_or_else(missing)?)?;
    if !syncable(&i)||!is(&i)||i["listing"].is_string()||i["policy"]["access"]==false||i["_transferred"]==true||!list(&i["capabilities"]).contains(&json!("access")){return Err(missing())}
    if i["_maintenance"]["proof"]==proof{return Ok(json!({"pending":true}))}
    if i["_loginGrant"]["proof"]!=proof||num(&i["_loginGrant"],"until")<=now(){return Err(missing())}
    let bytes:Vec<u8>=serde_json::from_value(i["_credential"].clone())?;
    let plain=connections::vault(&format!("rain|{uid}|{}",st(&i,"externalId")),&bytes,false)?;
    i["_loginGrant"]=V::Null;
    store(&mut t,rid,&i).await?;
    audit(&mut t,uid,"查看连接信息",rid,"重置后一次性查看").await?;
    t.commit().await?;
    Ok(json!({"username":i["hostUser"],"password":String::from_utf8(plain)?}))
}

async fn end(t:&mut Tx<'_>,uid:&str,rid:&str,act:&str,i:&mut V,state:&str,msg:&str)->Result<()>{
    power::finish(t,st(&i["_maintenance"],"op"),uid,rid,act,state,msg).await?;
    i["_maintenance"]=V::Null;
    i["maintenance"]=V::Null;
    store(t,rid,i).await
}

pub(crate) async fn tick(s:&App)->Result<()>{
    let rows=q("SELECT id,uid,instance_id,action_name FROM operations WHERE state='处理中' AND action_name IN ('reset','reinstall') AND message IN (?,?) ORDER BY created")
        .bind(RESET).bind(INSTALL).fetch_all(&s.db).await?;
    for row in rows{
        let uid:&str=row.get("uid");
        let rid:&str=row.get("instance_id");
        let act:&str=row.get("action_name");
        let op:&str=row.get("id");
        let _=wire::limited(90,advance(s,uid,rid,act,op)).await;
    }
    Ok(())
}

async fn advance(s:&App,uid:&str,rid:&str,act:&str,op:&str)->Result<()>{
    let old=views::instance(&s.db,uid,rid).await?;
    let m=&old["_maintenance"];
    if m["op"]!=op||num(m,"next")>now(){return Ok(())}
    let (kind,plan)=trial::target(st(&old,"pid"))?;
    let physical=kind=="rbm";
    let patience=if physical&&act=="reinstall"{3600000}else{600000};
    let mut t=s.db.begin().await?;
    let oid=st(&old,"_claim");
    if now()-num(m,"created")>=patience&&m["alerted"]!=true{
        q("SELECT oid FROM rain_after WHERE oid=? FOR UPDATE").bind(oid).fetch_one(&mut *t).await?;
        let mut i=parse(scalar("SELECT body FROM instances WHERE id=? AND uid=? FOR UPDATE").bind(rid).bind(uid).fetch_one(&mut *t).await?)?;
        if i["_maintenance"]!=*m{return Ok(())}
        notify(&mut t,oid,if act=="reset"{"重置密码超时，请人工核对"}else{"重装超时，请人工核对"}).await?;
        if m["phase"]=="sent"{
            i["_maintenance"]["alerted"]=json!(true);
            i["maintenance"]=json!(CHECK);
            store(&mut t,rid,&i).await?;
        }else{
            end(&mut t,uid,rid,act,&mut i,"待核对",CHECK).await?;
        }
        return Ok(t.commit().await?)
    }
    let mut i=power::locked(&mut t,uid,rid,&old,act).await?;
    if i["_maintenance"]!=*m||i["_transferred"]==true||i["policy"]["access"]==false{return Ok(())}
    let timestamp=now();
    i["_maintenance"]["next"]=json!(timestamp+if m["alerted"]==true{60000}else{6000});
    store(&mut t,rid,&i).await?;
    t.commit().await?;
    let _slot=s.remote_slots.try_acquire().map_err(|_|unavailable())?;
    let remote=st(&i,"externalId").parse::<i64>()?;
    let detail=match r::detail(kind,remote).await{
        Err(e) if power::busy(&e)&&m["phase"]=="prepare"&&timestamp-num(m,"created")>=10000=>{
            let mut t=s.db.begin().await?;
            let mut latest=power::locked(&mut t,uid,rid,&i,act).await?;
            if latest["_maintenance"]==i["_maintenance"]{
                end(&mut t,uid,rid,act,&mut latest,"未下发",WAIT).await?;
                t.commit().await?;
            }
            return Ok(())
        }
        v=>v?,
    };
    let d=&detail["Data"];
    if d["ID"]!=remote||d["PlanID"]!=plan||d["Plan"]["region"]!=i["_trialZone"]||
        d["Try"]!=trial::on_trial(&i){return Err(conflict())}
    let phase=st(m,"phase");
    let reset=act=="reset";
    let running=d["Status"]=="running";
    let stopped=d["Status"]=="stopped";
    let aad=format!("rain|{uid}|{remote}");
    let observed=if phase=="sent"{
        if physical&&!running&&m["busy"]!=true{
            // Proof that the installer really ran, even if the login stays the same.
            let mut t=s.db.begin().await?;
            let mut latest=power::locked(&mut t,uid,rid,&i,act).await?;
            if latest["_maintenance"]==i["_maintenance"]{
                latest["_maintenance"]["busy"]=json!(true);
                store(&mut t,rid,&latest).await?;t.commit().await?;
            }
            return Ok(())
        }
        if !running||!reset&&d["OsID"].to_string()!=m["image"]["id"]{return Ok(())}
        r::request(&format!("product/{kind}/{remote}/password"),&V::Null,None).await?
    }else{V::Null};
    let mut t=s.db.begin().await?;
    let mut current=power::locked(&mut t,uid,rid,&i,act).await?;
    if current["_maintenance"]!=i["_maintenance"]||current["afterSale"]["stage"]!=i["afterSale"]["stage"]{return Ok(())}
    if phase=="sent"{
        let value=st(&observed,"password");
        if value.is_empty(){return Ok(())}
        let old_cipher:Vec<u8>=serde_json::from_value(current["_credential"].clone())?;
        let same=connections::vault(&aad,&old_cipher,false)?==value.as_bytes();
        if reset&&physical{
            if same{return Ok(())}
            current["_credential"]=json!(connections::vault(&aad,value.as_bytes(),true)?);
            current["_loginGrant"]=json!({"proof":m["proof"],"until":timestamp+60000});
            current["hostUser"]=json!(login_user(&s.db,st(&i,"pid"),d).await?);
        }else if reset{
            let pending:Vec<u8>=serde_json::from_value(m["cipher"].clone())?;
            if connections::vault(&aad,&pending,false)?!=value.as_bytes(){
                if timestamp-num(m,"created")>=60000&&same{
                    end(&mut t,uid,rid,act,&mut current,"未生效","密码仍为原值，请稍后核对").await?;
                    t.commit().await?;
                }
                return Ok(())
            }
            current["_credential"]=m["cipher"].clone();
            current["_loginGrant"]=json!({"proof":m["proof"],"until":timestamp+60000});
            current["hostUser"]=json!(login_user(&s.db,st(&i,"pid"),d).await?);
        }else{
            if same&&(!physical||m["busy"]!=true){return Ok(())}
            current["_credential"]=json!(connections::vault(&aad,value.as_bytes(),true)?);
            current["image"]=m["image"]["label"].clone();
            current["options"]["os"]=m["image"]["id"].clone();
            current["hostUser"]=json!(username(d,&m["image"]));
        }
        if current["hostUser"]==UNVERIFIED{notify(&mut t,oid,"请核对镜像与登录用户名").await?}
        current["status"]=json!("运行中");
        end(&mut t,uid,rid,act,&mut current,"已完成",if reset{"密码已重置"}else{"系统已重装，请查看新登录信息"}).await?;
        return Ok(t.commit().await?)
    }
    if reset&&!running{
        end(&mut t,uid,rid,act,&mut current,"未下发","请在运行中重置密码").await?;
        return Ok(t.commit().await?)
    }
    if !reset&&!available(&s.db,&current).await?.contains(&m["image"]){
        end(&mut t,uid,rid,act,&mut current,"未下发","所选镜像暂不可用").await?;
        return Ok(t.commit().await?)
    }
    let (path,body,next)=if reset&&physical{("reset-password",json!({}),"sent")}
    else if physical&&(running||stopped){
        ("changeos",json!({"os_id":st(&m["image"],"id").parse::<i64>()?}),"sent")
    }else if reset{
        let cipher:Vec<u8>=serde_json::from_value(m["cipher"].clone())?;
        ("reset-password",json!({"password":String::from_utf8(connections::vault(&aad,&cipher,false)?)?}),"sent")
    }else if phase=="prepare"&&running{
        ("stop",json!({}),"stopping")
    }else if stopped{
        ("changeos",json!({"os_id":st(&m["image"],"id").parse::<i64>()?}),"sent")
    }else{return Ok(())};
    crate::gate::check_stop(s,MERCHANT).await?;
    current["_maintenance"]["phase"]=json!(next);
    store(&mut t,rid,&current).await?;
    t.commit().await?;
    // The intent is committed first. If interrupted before sending, never guess
    // that a write was lost. Re-check the refund lock before the one POST.
    let mut t=s.db.begin().await?;
    let mut latest=power::locked(&mut t,uid,rid,&current,act).await?;
    if latest["_maintenance"]!=current["_maintenance"]{return Ok(())}
    let res=r::request(&format!("product/{kind}/{remote}/{path}"),&V::Null,Some(&body)).await;
    if res.as_ref().is_err_and(power::busy){
        // POWER_BUSY can only come from the atomic local quota check, before I/O.
        if timestamp-num(m,"created")>=10000{end(&mut t,uid,rid,act,&mut latest,"未下发",WAIT).await?}
        else{latest["_maintenance"]["phase"]=json!(phase);store(&mut t,rid,&latest).await?}
    }else if res.as_ref().is_err_and(|e|e.downcast_ref::<Fault>().is_some_and(|f|f.1=="NOT_STOPPED")){
        end(&mut t,uid,rid,act,&mut latest,"未生效","请确认已关机后重试").await?;
    }
    t.commit().await?;
    Ok(())
}

#[test]
fn login_type_and_random_password(){
    for (kind,name) in [("linux","root"),("windows","Administrator"),("macos","admin"),("mac",UNVERIFIED)]{
        let d=json!({"OsID":2,"OsInfo":{"os_type":kind}});
        assert_eq!(username(&d,&json!({"id":"2","osType":kind})),name);
        assert_eq!(username(&d,&json!({"id":"3","osType":kind})),UNVERIFIED);
        assert_eq!(username(&json!({"OsID":2,"_osById":true}),&json!({"id":"2","osType":kind})),name);
        assert_eq!(username(&d,&json!({"id":"2","osType":"other"})),UNVERIFIED);
    }
    for _ in 0..24{
        let p=password();
        assert!(p.len()>=16&&p.contains(|c:char|c.is_ascii_uppercase())&&p.contains(|c:char|c.is_ascii_lowercase())&&p.contains(|c:char|c.is_ascii_digit())&&p.contains(['@','%','_','-','+']));
    }
}
