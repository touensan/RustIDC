use super::*;
use base64::{engine::general_purpose::STANDARD,Engine};

pub async fn channels(db:&Pool)->Result<V>{
    let mut v=setting(db,"recharge.channels").await?;
    if v.is_null(){
        v=json!({"alipay":true,"wechat":false,"offline":false,"contact":"","qr":""});
    }
    if !epay::enabled(){v["alipay"]=json!(false);v["wechat"]=json!(false);}
    Ok(json!({"alipay":v["alipay"],"wechat":v["wechat"],"offline":v["offline"],"transferVersion":num(&v,"transferVersion")}))
}
pub async fn require(db:&Pool,method:&str)->Result<()>{
    if !matches!(method,"alipay"|"wechat"|"offline") || channels(db).await?[method]!=true {
        return Err(bad("该付款方式未开放，请重新选择"));
    }
    Ok(())
}
pub async fn configure(db:&Pool,admin:&str,v:&V)->Result<V>{
    if ["alipay","wechat","offline"].iter().any(|k|!v[*k].is_boolean())
        || (!epay::enabled() && (v["alipay"]==true||v["wechat"]==true)){
        return Err(bad("请检查支付配置"));
    }
    let mut t=db.begin().await?;
    let mut data=desk::locked(&mut t,"recharge.channels").await?;
    if data.is_null(){data=json!({"offline":false});}
    let version=num(&data,"transferVersion");
    if num(v,"transferVersion")!=version{return Err(conflict());}
    if v["offline"]==true && data["hasImage"]!=true && ["contact","qr","html"].iter().all(|k|st(&data,k).is_empty()){
        return Err(bad("请先在人工转账插件中设置收款信息"));
    }
    if data["offline"]!=v["offline"]{data["transferVersion"]=json!(version+1);}
    for k in ["alipay","wechat","offline"]{data[k]=v[k].clone();}
    save(&mut t,"recharge.channels",&data).await?;
    audit(&mut t,admin,"修改充值方式","recharge.channels",&format!("支付宝 {} 微信 {} 人工 {}",v["alipay"],v["wechat"],v["offline"])).await?;
    t.commit().await?;
    channels(db).await
}
pub async fn submit(db:&Pool,uid:&str,id:&str,v:&V)->Result<V>{
    let mut t=db.begin().await?;
    let r=q("SELECT e.created,n.account_no FROM epay_orders e JOIN account_numbers n ON e.uid=n.uid JOIN recharge_details d ON d.payment_id=e.id WHERE e.uid=? AND e.id=? AND d.channel='offline' AND d.review_state='open' AND e.paid_at IS NULL FOR UPDATE")
        .bind(uid).bind(id).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    if st(v,"accountNo")!=r.get::<i64,_>(1).to_string(){return Err(bad("请确认本人的用户 ID"));}
    let image=STANDARD.decode(st(v,"proof")).map_err(|_|bad("截图格式错误"))?;
    if image.len()<128 || image.len()>600000 || !image.starts_with(&[255,216,255]) || !image.ends_with(&[255,217]){
        return Err(bad("请重新上传有效付款截图"));
    }
    let ts=now();
    if ts>=r.get::<i64,_>(0)+epay::WINDOW{return Err(epay::expired());}
    q("UPDATE recharge_details SET proof=?,submitted=?,review_state='pending' WHERE payment_id=?")
        .bind(image).bind(ts).bind(id).execute(&mut *t).await?;
    audit(&mut t,uid,"提交充值凭证",id,"待核款").await?;
    t.commit().await?;
    Ok(json!({"ok":true}))
}
pub async fn pending(db:&Pool)->Result<V>{
    let rows=q("SELECT CONVERT(e.id USING utf8mb4) id,e.amount,n.account_no AS accountNo,d.submitted FROM recharge_details d JOIN epay_orders e ON e.id=d.payment_id JOIN account_numbers n ON e.uid=n.uid WHERE d.review_state='pending' ORDER BY d.submitted LIMIT 100").fetch_all(db).await?;
    Ok(json!(views::many(rows,"id","amount accountNo submitted")?))
}
pub async fn proof(db:&Pool,id:&str)->Result<V>{
    let data:Vec<u8>=scalar("SELECT proof FROM recharge_details WHERE payment_id=? AND review_state='pending'").bind(id).fetch_optional(db).await?.ok_or_else(missing)?;
    Ok(json!({"proof":STANDARD.encode(data)}))
}
pub async fn review(s:&App,admin:&str,id:&str,v:&V)->Result<V>{
    auth::confirm_sensitive(s,admin,v).await?;
    let db=&s.db;
    let mut t=db.begin().await?;
    let r=q("SELECT e.uid,e.amount FROM recharge_details d JOIN epay_orders e ON e.id=d.payment_id WHERE e.id=? AND d.channel='offline' AND d.review_state='pending' AND e.paid_at IS NULL FOR UPDATE")
        .bind(id).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    let uid:String=r.get(0);
    if uid==admin{return Err(bad("不能审核自己的充值"));}
    let approve=v["approve"].as_bool().ok_or_else(conflict)?;
    let receipt=st(v,"receipt").trim();
    if approve{
        if !(6..=64).contains(&receipt.len()) || !receipt.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_".contains(&b)){
            return Err(bad("请填写收款流水号"));
        }
        q("UPDATE recharge_details SET review_state='approved',receipt=? WHERE payment_id=?")
            .bind(receipt).bind(id).execute(&mut *t).await?;
        q("UPDATE epay_orders SET paid_at=?,trade_no=? WHERE id=?").bind(now()).bind(format!("manual:{id}")).bind(id).execute(&mut *t).await?;
        sales::post(&mut t,&uid,&format!("epay:{id}"),None,"人工转账",&format!("账户充值 {id}"),r.get(1),0).await?;
    }else{
        q("UPDATE recharge_details SET review_state='rejected' WHERE payment_id=?").bind(id).execute(&mut *t).await?;
    }
    audit(&mut t,admin,if approve{"人工充值入账"}else{"驳回充值"},id,&uid).await?;
    t.commit().await?;
    Ok(json!({"ok":true}))
}
