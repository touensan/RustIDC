use crate::*;

pub async fn info(db:&Pool,uid:&str)->Result<V>{
    let rows=q("SELECT suffix,power,spend,created,last_used AS lastUsed FROM developer_keys WHERE uid=? AND digest IS NOT NULL")
        .bind(uid).fetch_all(db).await?;
    Ok(views::many(rows,"suffix","power spend created lastUsed")?.pop().unwrap_or(json!({})))
}
pub async fn change(s:&App,uid:&str,v:&V)->Result<V>{
    auth::confirm_owner(s,uid,v).await?;
    let mut t=s.db.begin().await?;
    let out=match st(v,"action"){
        "issue"=>{
            let token=format!("by_{}{}",id(""),id(""));
            let power=v["power"]==true;
            let spend=v["spend"]==true;
            q("INSERT INTO developer_keys VALUES(?,?,?,?,?,?,NULL) ON DUPLICATE KEY UPDATE digest=VALUES(digest),suffix=VALUES(suffix),power=VALUES(power),spend=VALUES(spend),created=VALUES(created),last_used=NULL")
                .bind(uid).bind(hash(&token)).bind(&token[token.len()-6..]).bind(power).bind(spend).bind(now()).execute(&mut *t).await?;
            audit(&mut t,uid,"签发 API 密钥",uid,&format!("power={power} spend={spend}")).await?;
            json!({"token":token})
        }
        "revoke"=>{
            q("UPDATE developer_keys SET digest=NULL,suffix='',power=0,spend=0 WHERE uid=?").bind(uid).execute(&mut *t).await?;
            audit(&mut t,uid,"撤销 API 密钥",uid,"").await?;
            json!({"revoked":true})
        }
        _=>return Err(bad("请选择密钥操作"))
    };
    t.commit().await?;
    Ok(out)
}

// An API token never becomes a browser session, including for an administrator.
pub async fn open(s:&App,h:&HeaderMap,method:&str,path:&str,key:&str,v:&V)->Result<Response>{
    let denied=||fail(401,"TOKEN","密钥无效或已撤销");
    let token=header_value(h,"authorization").strip_prefix("Bearer by_").filter(|x|x.len()==64&&x.bytes().all(|b|b.is_ascii_hexdigit())).ok_or_else(denied)?;
    let digest=hash(format!("by_{token}"));
    let r=q("SELECT k.uid,k.power,k.spend FROM developer_keys k JOIN users u ON u.id=k.uid LEFT JOIN customer_profiles p ON p.uid=k.uid WHERE k.digest=? AND COALESCE(p.disabled,0)=0")
        .bind(&digest).fetch_optional(&s.db).await?.ok_or_else(denied)?;
    let uid:String=r.get(0);
    auth::throttle(format!("open:{uid}"),60)?;
    let power=r.get::<i64,_>(1)==1;
    let spend=r.get::<i64,_>(2)==1;
    q("UPDATE developer_keys SET last_used=? WHERE digest=? AND (last_used IS NULL OR last_used<?)").bind(now()).bind(digest).bind(now()-60000).execute(&s.db).await?;
    let scope=||fail(403,"SCOPE","密钥未授权此操作");
    let parts=path.split('/').collect::<Vec<_>>();
    let key=hash(format!("open/{key}"));
    let out=match (method,parts.as_slice()){
        ("GET",["wallet"])=>views::wallet(&s.db,&uid).await?,
        ("GET",["offers"])=>json!(market::offers(s,false).await?),
        ("GET",["orders"])=>json!(views::orders(&s.db,Some(&uid),None).await?),
        ("GET",["instances"])=>json!(views::instances(&s.db,Some(&uid)).await?),
        ("GET",["instances",rid])=>views::public_instance(views::instance(&s.db,&uid,rid).await?),
        ("GET",["exchange"])=>exchange::list(&s.db,&uid,false).await?,
        ("POST",["instances",rid,"actions"])=>{
            if !power{return Err(scope());}
            worker::action(s,&uid,rid,v,&key).await?
        }
        ("POST",["exchange",_,"buy"]|["instances",_,"stock-renew"])=>{
            if !spend{return Err(scope());}
            sales::write(s,&uid,method,&parts,&key,v).await?
        }
        _=>return Err(missing())
    };
    Ok(Json(out).into_response())
}
