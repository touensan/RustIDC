// Manual wallet funding. Keep the image out of routine console snapshots.
use crate::*;
use base64::{engine::general_purpose::STANDARD,Engine};
const KEY:&str="recharge.channels";
const IMAGE:&str="transfer.image";

pub async fn read(db:&Pool,order:Option<(&str,&str)>)->Result<V>{
    if let Some((uid,oid))=order{
        q("SELECT e.id FROM epay_orders e JOIN recharge_details d ON d.payment_id=e.id WHERE e.uid=? AND e.id=? AND d.channel='offline' AND d.review_state='open' AND e.created>? AND e.paid_at IS NULL")
            .bind(uid).bind(oid).bind(now()-epay::WINDOW).fetch_optional(db).await?.ok_or_else(epay::expired)?;
    }
    let mut t=db.begin().await?;
    let raw:Option<String>=scalar("SELECT body FROM config_store WHERE item=? LOCK IN SHARE MODE").bind(KEY).fetch_optional(&mut *t).await?;
    let v=raw.map(parse).transpose()?.unwrap_or(V::Null);
    let mut image=String::new();
    if v["hasImage"]==true{
        let body:String=scalar("SELECT body FROM config_store WHERE item=? LOCK IN SHARE MODE").bind(IMAGE).fetch_one(&mut *t).await?;
        image=st(&parse(body)?,"jpeg").to_owned();
    }
    t.commit().await?;
    Ok(json!({"enabled":v["offline"]==true,"version":num(&v,"transferVersion"),"html":st(&v,"html"),"image":image,"contact":st(&v,"contact"),"qr":st(&v,"qr")}))
}

pub async fn configure(s:&App,admin:&str,v:&V)->Result<V>{
    auth::confirm_sensitive(s,admin,v).await?;
    let db=&s.db;
    let enabled=v["enabled"].as_bool().ok_or_else(conflict)?;
    let html=st(v,"html").trim();
    let contact=st(v,"contact").trim();
    let qr=st(v,"qr").trim();
    let image=st(v,"image");
    if html.len()>24000 || contact.len()>240 || qr.len()>1024 || (!qr.is_empty() && !qr.starts_with("wxp://") && !qr.starts_with("https://"))
        || (enabled && [html,contact,qr,image].iter().all(|s|s.is_empty())){
        return Err(bad("请检查收款说明，启用时至少填写一项收款信息"));
    }
    if !image.is_empty(){
        let bytes=STANDARD.decode(image).map_err(|_|bad("收款码图片无效"))?;
        if bytes.len()<128 || bytes.len()>540000 || !bytes.starts_with(&[255,216,255]) || !bytes.ends_with(&[255,217]){
            return Err(bad("请重新上传收款码图片"));
        }
    }
    let mut t=db.begin().await?;
    let mut data=desk::locked(&mut t,KEY).await?;
    if data.is_null(){data=json!({"alipay":true,"wechat":false});}
    let version=num(&data,"transferVersion");
    if v["version"]!=version{return Err(conflict());}
    data["transferVersion"]=json!(version+1);
    data["offline"]=json!(enabled);
    data["html"]=json!(html);
    data["contact"]=json!(contact);
    data["qr"]=json!(qr);
    data["hasImage"]=json!(!image.is_empty());
    save(&mut t,KEY,&data).await?;
    save(&mut t,IMAGE,&json!({"jpeg":image})).await?;
    audit(&mut t,admin,"修改人工转账插件",KEY,if enabled{"启用"}else{"停用"}).await?;
    t.commit().await?;
    Ok(json!({"version":version+1,"enabled":enabled}))
}
