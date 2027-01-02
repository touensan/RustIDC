use super::*;

pub fn family(o:&V)->&'static str{
    if o["merchant"]==rain::MERCHANT {
        match st(o,"pid").split('.').collect::<Vec<_>>().as_slice(){
            ["ry","rcs",_]=>"rcs",["ry","rbm",_]=>"rbm",["ry","rgs",tier] if tier.contains('-')=>"rgs",_=>"manual"
        }
    }else{"manual"}
}

pub async fn change(s:&App,actor:&str,rid:&str,v:&V,key:&str)->Result<V>{
    auth::confirm(s,actor,v).await?;
    let act=field(v,"action",20)?;
    let reason=field(v,"reason",180)?;
    let mut t=s.db.begin().await?;
    let row=q("SELECT uid,body,external_id FROM instances WHERE id=? AND pending IS NULL FOR UPDATE")
        .bind(rid).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    let uid:String=row.get(0);
    let raw:String=row.get(1);
    let mut o=parse(raw.clone())?;
    if o["afterSale"]["stage"]=="refunded"||rain::after::restricted(&o)&&act=="transfer"{return Err(conflict())}
    if o["merchant"]=="native"{return Err(bad("请从自营主机管理操作"))}
    if v["owner"]!=uid || v["revision"]!=hash(&raw) || o["id"]!=rid || o["externalId"]!=row.get::<String,_>(2){return Err(conflict());}
    if q("SELECT id FROM operations WHERE instance_id=? AND state='处理中' LIMIT 1 FOR UPDATE").bind(rid).fetch_optional(&mut *t).await?.is_some()
        || q("SELECT id FROM traffic_orders WHERE instance_id=? AND state='pending' LIMIT 1 FOR UPDATE").bind(rid).fetch_optional(&mut *t).await?.is_some(){return Err(conflict());}
    let op=format!("M{}",&hash(format!("{actor}/{key}"))[..32]);
    let remote=matches!(act,"start"|"stop"|"reboot"|"reset"|"ssh");
    if !o["_awaiting"].is_null() && (remote||act=="transfer"){
        return Err(bad("请先核对上一笔上游操作"));
    }
    let mut owner=uid.clone();
    let mut detail=reason.to_owned();
    match act{
        "permissions"=>{
            let mut policy=json!({});
            for k in ["access","renew","traffic","power"]{
                policy[k]=json!(v["policy"][k].as_bool().ok_or_else(conflict)?);
            }
            detail=format!("{policy} · {reason}");
            o["policy"]=policy;
        }
        "resolve"=>{
            let task=field(&o,"_awaiting",16)?.to_owned();
            if v["confirmed"]!=true || !v["success"].is_boolean(){return Err(conflict());}
            detail=format!("{task} · 成功 {} · {} · {reason}",v["success"],field(v,"reference",64)?);
            if v["success"]==true && matches!(task.as_str(),"start"|"stop"|"reboot"){
                o.as_object_mut().unwrap().remove("powerStatus");
                o["status"]=json!(if task=="stop"{"已关机"}else{"运行中"});
            }
            q("UPDATE operations SET state=?,message='经管理员核实' WHERE id=? AND instance_id=? AND state='待核对'")
                .bind(if v["success"]==true{"已完成"}else{"未完成"}).bind(st(&o,"_operation")).bind(rid).execute(&mut *t).await?;
            o.as_object_mut().unwrap().remove("_awaiting");
            o.as_object_mut().unwrap().remove("_operation");
        }
        "edit"=>{o["name"]=json!(field(v,"name",64)?);}
        "extend"=>{
            if o["merchant"]=="ownedMofang"{return Err(bad("自有实例请使用租期续费"));}
            let days=num(v,"days");
            if !(1..=3650).contains(&days)||v["confirmed"]!=true{return Err(bad("请先确认上游有效期"));}
            let end=num(&o,"expires").max(now())+days*86400000;
            detail=format!("{} → {end} · {reason}",o["expires"]);
            o["expires"]=json!(end);
        }
        "transfer"=>{
            if v["confirmed"]!=true{return Err(bad("请核实转移授权和原登录凭据已撤销"));}
            owner=scalar("SELECT u.id FROM users u LEFT JOIN customer_profiles p ON p.uid=u.id WHERE u.id=? AND u.role_code='user' AND COALESCE(p.disabled,0)=0 FOR UPDATE")
                .bind(field(v,"target",40)?).fetch_optional(&mut *t).await?.ok_or_else(||bad("请选择可用的现站客户"))?;
            if owner==uid{return Err(conflict());}
            detail=format!("{uid} → {owner} · {reason}");
            o.as_object_mut().unwrap().remove("_alias");
            o["auto"]=json!(false);
            o["_transferred"]=json!(true);
        }
        "record"=>{
            let task=field(v,"task",16)?;
            if v["confirmed"]!=true||!matches!(task,"start"|"stop"|"reboot"|"reset"|"ssh"){return Err(conflict());}
            detail=format!("{task} · {} · {reason}",field(v,"reference",64)?);
            if matches!(task,"start"|"stop"|"reboot"){o.as_object_mut().unwrap().remove("powerStatus");
                o["status"]=json!(if task=="stop"{"已关机"}else{"运行中"});}
        }
        _ if remote=>{
            if v["confirmed"]!=true || family(&o)=="manual" || (family(&o)=="rbm"&&matches!(act,"reset"|"reboot")){return Err(bad("该实例不支持此接口"));}
            if act=="ssh"{
                let public=field(v,"publicKey",4096)?;
                if public.contains(['\n','\r']) || !matches!(public.split_whitespace().next(),Some("ssh-ed25519"|"ssh-rsa"|"ecdsa-sha2-nistp256"))||public.split_whitespace().count()<2||public.contains("PRIVATE KEY"){
                    return Err(bad("仅接受单行 OpenSSH 公钥"));
                }
            }
            o["_awaiting"]=json!(act);
            o["_operation"]=json!(op);
            if act=="reset"{
                let pw=st(v,"newPassword");
                if !(12..=64).contains(&pw.len())||!pw.bytes().all(|b|b.is_ascii_graphic())||![pw.bytes().any(|b|b.is_ascii_uppercase()),pw.bytes().any(|b|b.is_ascii_lowercase()),pw.bytes().any(|b|b.is_ascii_digit()),pw.bytes().any(|b|b.is_ascii_punctuation())].into_iter().all(|x|x){return Err(bad("新密码需 12 至 64 位，含大小写字母、数字和符号"));}
            }
        }
        _=>return Err(bad("无效操作"))
    }
    q("INSERT INTO operations VALUES(?,?,?,?,?,?,?)").bind(&op).bind(&uid).bind(rid).bind(act)
        .bind(if remote{"处理中"}else{"已完成"}).bind("管理员操作").bind(now()).execute(&mut *t).await?;
    {
        q("UPDATE instances SET uid=?,body=?,updated=? WHERE id=?").bind(&owner).bind(o.to_string()).bind(now()).bind(rid).execute(&mut *t).await?;
    }
    audit(&mut t,actor,&format!("实例 {act}"),rid,&detail).await?;
    t.commit().await?;
    if !remote{return Ok(json!({"message":"已保存"}));}
    let result=rain::control(s,&o,act,if act=="ssh"{st(v,"publicKey")}else{st(v,"newPassword")}).await;
    let msg=if result.is_ok(){"上游已受理，请核实执行结果"}else{"上游未确认，请核对后再操作"};
    let mut t=s.db.begin().await?;
    q("UPDATE operations SET state='待核对',message=? WHERE id=?").bind(msg).bind(&op).execute(&mut *t).await?;
    audit(&mut t,actor,act,rid,msg).await?;
    t.commit().await?;
    result?;
    Ok(json!({"message":msg}))
}
