use crate::*;

pub async fn list(db:&Pool,uid:&str,admin:bool)->Result<V>{
    let mut items=Vec::new();
    for row in q("SELECT * FROM exchange_items WHERE ? OR seller=? OR buyer=? OR (state='listed' AND deadline>?) ORDER BY created DESC")
        .bind(admin).bind(uid).bind(uid).bind(now()).fetch_all(db).await?{
        let seller:String=row.get("seller");
        let buyer:Option<String>=row.get("buyer");
        let mut item=parse(row.get("terms"))?;
        item["id"]=json!(row.get::<String,_>("id"));
        item["state"]=json!(row.get::<String,_>("state"));
        item["deadline"]=json!(row.get::<i64,_>("deadline"));
        item["created"]=json!(row.get::<i64,_>("created"));
        item["mine"]=json!(uid==seller);
        if buyer.as_deref()==Some(uid)||admin {
            item["orderId"]=json!(row.get::<Option<String>,_>("order_id"));
            item["instanceId"]=json!(row.get::<String,_>("rid"));
        }
        if admin{item["seller"]=json!(seller);item["buyer"]=json!(buyer);}
        items.push(item);
    }
    Ok(json!(items))
}
pub async fn publish(t:&mut Tx<'_>,uid:&str,v:&V)->Result<V>{
    let rid=field(v,"instanceId",40)?;
    let price=num(v,"ask");
    if !(1..=100_000_000).contains(&price)||v["confirmed"]!=true{return Err(bad("请确认转让价格及数据清理"));}
    let mut o=parse(scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending IS NULL FOR UPDATE")
        .bind(rid).bind(uid).fetch_optional(&mut **t).await?.ok_or_else(conflict)?)?;
    let ts=now();
    if o["merchant"]!="ownedMofang" || o["status"]!="已激活" || !matches!(st(&o,"powerStatus"),"on"|"off")
        || num(&o,"expires")<=ts+86400000 || !o["_awaiting"].is_null() || o["policy"]["power"]!=true
        || q("SELECT id FROM operations WHERE instance_id=? AND state='处理中' LIMIT 1 FOR UPDATE").bind(rid).fetch_optional(&mut **t).await?.is_some(){
        return Err(bad("仅可上架无待处理操作、剩余超过一天且开放电源的自有实例"));
    }
    let lid=id("T");
    let terms=json!({"name":o["spec"],"region":o["region"],"image":o["image"],"expires":o["expires"],"rate":o["stockRate"],"renew":o["policy"]["renew"]==true,"ask":price});
    q("INSERT INTO exchange_items(id,rid,seller,state,terms,created,deadline,updated) VALUES(?,?,?,'review',?,?,?,?)")
        .bind(&lid).bind(rid).bind(uid).bind(terms.to_string()).bind(ts).bind(ts+86400000).bind(ts).execute(&mut **t).await?;
    o["listing"]=json!(lid);
    q("UPDATE instances SET pending=?,body=? WHERE id=?").bind(&lid).bind(o.to_string()).bind(rid).execute(&mut **t).await?;
    audit(t,uid,"申请上架",rid,&lid).await?;
    Ok(json!({"id":lid}))
}
pub async fn expire(t:&mut Tx<'_>)->Result<()> {
    for lid in scalar::<_,String>("SELECT id FROM exchange_items WHERE state IN ('listed','review') AND deadline<=? LIMIT 50 FOR UPDATE")
        .bind(now()).fetch_all(&mut **t).await?{
        change(None,t,"system",&lid,"expire",&V::Null).await?;
    }
    Ok(())
}
pub async fn change(app:Option<&App>,t:&mut Tx<'_>,uid:&str,lid:&str,action:&str,v:&V)->Result<V>{
    let r=q("SELECT * FROM exchange_items WHERE id=? FOR UPDATE").bind(lid).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    let rid:String=r.get("rid");
    let seller:String=r.get("seller");
    let state:String=r.get("state");
    let terms=parse(r.get("terms"))?;
    let ts=now();
    if !matches!(state.as_str(),"review"|"listed"){return Err(conflict());}
    let mut o=parse(scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending=? FOR UPDATE")
        .bind(&rid).bind(&seller).bind(lid).fetch_optional(&mut **t).await?.ok_or_else(conflict)?)?;
    if o["listing"]!=lid{return Err(conflict());}
    let mut owner=seller.clone();
    let mut order=None;
    let next=match action{
        "approve"|"buy"=>{
            if v["confirmed"]!=true || r.get::<i64,_>("deadline")<=ts || o["expires"]!=terms["expires"] || num(&o,"expires")<=ts
                || q("SELECT uid FROM customer_profiles WHERE uid=? AND disabled=1 FOR UPDATE").bind(&seller).fetch_optional(&mut **t).await?.is_some(){return Err(conflict());}
            if action=="approve"{
                if state!="review"{return Err(conflict());}
                "listed"
            }else{
                if state!="listed" || uid==seller || v["ask"]!=terms["ask"]{return Err(conflict());}
                let price=num(&terms,"ask");
                plugins::mofang::owned::check_sale(app.ok_or_else(conflict)?,&o).await?;
                let oid=id("B");
                let line=json!({"name":terms["name"],"amount":price,"unitRecurring":price,"unitSetup":0,"quantity":1,"instanceId":rid,"summary":"二手实例 · 剩余租期","expires":terms["expires"]});
                q("INSERT INTO orders(id,uid,label,kind,state,total,captured,cost,items,instance_id,created,expires,paid) VALUES(?,?,?,'二手交易','已支付',?,?,?,?,?,?,?,?)")
                    .bind(&oid).bind(uid).bind(st(&terms,"name")).bind(price).bind(price).bind(price).bind(json!([line]).to_string()).bind(&rid).bind(ts).bind(ts).bind(ts).execute(&mut **t).await?;
                q("INSERT INTO invoices(order_id,total,applied) VALUES(?,?,?)").bind(&oid).bind(price).bind(price).execute(&mut **t).await?;
                q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,instance_id,updated,due) VALUES(?,?,?,1,?,?,'done','二手过户',?,'{}',?,?,?)")
                    .bind(id("J")).bind(&oid).bind(uid).bind(price).bind(price).bind(line.to_string()).bind(&rid).bind(ts).bind(ts).execute(&mut **t).await?;
                sales::post(t,uid,&oid,Some(&oid),"二手购买",st(&terms,"name"),-price,0).await?;
                sales::post(t,&seller,lid,None,"二手出售",st(&terms,"name"),price,0).await?;
                owner=uid.into();
                order=Some(oid);
                o["_transferred"]=json!(true);
                o["name"]=terms["name"].clone();
                o.as_object_mut().unwrap().remove("_alias");
                o["auto"]=json!(false);
                "sold"
            }
        }
        "withdraw" if seller==uid=>"withdrawn",
        "reject"=>"rejected",
        "expire"=>"expired",
        _=>return Err(missing())
    };
    if next!="listed"{
        o.as_object_mut().unwrap().remove("listing");
        q("UPDATE instances SET uid=?,pending=NULL,body=?,updated=? WHERE id=?").bind(&owner).bind(o.to_string()).bind(ts).bind(&rid).execute(&mut **t).await?;
    }
    q("UPDATE exchange_items SET state=?,buyer=?,order_id=?,updated=? WHERE id=?").bind(next).bind(order.as_ref().map(|_|uid)).bind(&order).bind(ts).bind(lid).execute(&mut **t).await?;
    audit(t,uid,"二手交易",lid,&format!("{next} · {rid}")).await?;
    Ok(json!({"id":lid,"state":next,"orderId":order}))
}
