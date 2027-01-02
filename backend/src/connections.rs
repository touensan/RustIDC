use crate::*;
use ring::aead;
use rand::RngCore;
use std::{net::{IpAddr,SocketAddr},time::Duration};

pub fn dynamic(k:&str)->bool {
    k.len()==27 && k.starts_with("mf_") && k[3..].bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase())
}
pub fn scoped(k:&str,raw:&str)->String{
    if dynamic(k){format!("{k}:{raw}")}else{raw.to_owned()}
}
fn origin(raw:&str)->Result<String>{
    let u=reqwest::Url::parse(raw).map_err(|_|bad("请填写 HTTPS 站点地址"))?;
    let host=u.domain().ok_or_else(conflict)?;
    if u.scheme()!="https" || u.port().is_some() || !host.contains('.') || host.ends_with('.')
        || host.len()>245 || !host.split('.').all(|l| !l.is_empty() && l.len()<=63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'))
        || ![format!("https://{host}"),format!("https://{host}:443")].contains(&raw.trim_end_matches('/').to_ascii_lowercase()){
        return Err(bad("仅支持 HTTPS 443 域名"))
    }
    Ok(u.origin().ascii_serialization())
}
// IPv4-only transport. Reject the entire answer set on any non-public address.
fn public(ip:IpAddr)->bool{
    match ip{
        IpAddr::V4(v)=>!matches!(v.octets(),[0|10|127|224..=255,..]|[100,64..=127,..]|[169,254,..]|
            [172,16..=31,..]|[192,0,0|2,_]|[192,88,99,_]|[192,168,..]|[198,18|19,..]|[198,51,100,_]|[203,0,113,_]),
        IpAddr::V6(v)=>matches!(v.segments(),[0x2000..=0x3fff,..]) &&
            !matches!(v.segments(),[0x2001,0..=0x1ff|0xdb8,..]|[0x2002,..]|[0x3fff,0..=0xfff,..]),
    }
}
pub(crate) fn pin(addrs:Vec<SocketAddr>)->Result<SocketAddr>{
    if addrs.iter().any(|a|!public(a.ip())||a.port()!=443){return Err(upstream())}
    addrs.into_iter().find(SocketAddr::is_ipv4).ok_or_else(upstream)
}
pub(crate) fn vault(aad:&str,data:&[u8],encrypt:bool)->Result<Vec<u8>>{
    let key=developer::parse_key(&secret("connections.key").ok_or_else(upstream)?)?;
    let sub=developer::derive(&key,b"mofang/v1/encryption");
    let cipher=aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM,sub.as_ref()).map_err(|_|upstream())?);
    let aad=aead::Aad::from(aad.as_bytes());
    if encrypt {
        let mut nonce=[0;12];
        rand::rngs::OsRng.try_fill_bytes(&mut nonce).map_err(|_|upstream())?;
        let mut body=data.to_vec();
        cipher.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(nonce),aad,&mut body).map_err(|_|upstream())?;
        let mut out=nonce.to_vec();out.extend(body);Ok(out)
    }else{
        if data.len()<28{return Err(upstream())}
        let mut body=data[12..].to_vec();
        Ok(cipher.open_in_place(aead::Nonce::try_assume_unique_for_key(&data[..12]).map_err(|_|upstream())?,aad,&mut body).map_err(|_|upstream())?.to_vec())
    }
}
fn seal(v:&V,k:&str,url:&str,owner:&str)->Result<Vec<u8>>{
    let pair=json!([field(v,"login",128)?,field(v,"apiKey",512)?]);
    vault(&format!("{k}|{url}|{owner}"),pair.to_string().as_bytes(),true)
}
pub async fn exists(db:&Pool,k:&str)->Result<()>{
    if !dynamic(k)||q("SELECT id FROM supplier_connections WHERE id=?").bind(k).fetch_optional(db).await?.is_none(){return Err(missing())}
    Ok(())
}
pub async fn active(t:&mut Tx<'_>,k:&str)->Result<()>{
    if dynamic(k) && q("SELECT id FROM supplier_connections WHERE id=? AND enabled=1 AND verified=1 LOCK IN SHARE MODE")
        .bind(k).fetch_optional(&mut **t).await?.is_none(){return Err(conflict())}
    Ok(())
}
pub async fn list(s:&App)->Result<V>{
    let mut items=vec![];
    for r in q("SELECT id,origin,merchant_uid,enabled,verified,checked,balance FROM supplier_connections ORDER BY id").fetch_all(&s.db).await?{
        let k:String=r.get("id");
        let catalog=setting(&s.db,&format!("catalog.{k}")).await?;
        items.push(json!({"key":k,"driver":"mofang","platform":"魔方财务","origin":r.get::<String,_>("origin"),
            "owner":r.get::<String,_>("merchant_uid"),"configured":r.get::<i8,_>("enabled")==1,
            "verified":r.get::<i8,_>("verified")==1,"checked":r.get::<i64,_>("checked"),"balance":r.get::<Option<i64>,_>("balance"),
            "items":catalog["items"],"total":catalog["reported"],"lastSync":catalog["lastSync"]}));
    }
    Ok(json!({"items":items}))
}
#[cfg(test)]
pub static MOCK:std::sync::OnceLock<SocketAddr>=std::sync::OnceLock::new();
struct Site{ k:String, url:String, owner:String, generation:i64, sealed:Vec<u8>,verified:bool }
impl Site{
    async fn load(s:&App,k:&str)->Result<Self>{
        if !dynamic(k){return Err(missing())}
        let r=q("SELECT * FROM supplier_connections WHERE id=? AND enabled=1 AND driver='mofang'").bind(k).fetch_optional(&s.db).await?.ok_or_else(missing)?;
        Ok(Self{k:k.into(),url:origin(r.get("origin"))?,owner:r.get("merchant_uid"),generation:r.get("generation"),sealed:r.get("vault"),verified:r.get::<i8,_>("verified")==1})
    }
    async fn connect(&self)->Result<(provider::Provider,i64)>{
        let (url,client)=Self::transport(&self.url).await?;
        self.authenticate(url,client).await
    }
    fn builder()->reqwest::ClientBuilder{
        reqwest::Client::builder().no_proxy().no_gzip().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(8))
    }
    async fn transport(url:&str)->Result<(String,reqwest::Client)>{
        #[cfg(test)]
        if url.ends_with(".invalid"){
            let addr=MOCK.get().ok_or_else(upstream)?;
            return Ok((format!("http://{addr}"),reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(3)).build()?))
        }
        let host=&url[8..];
        let addr=pin(tokio::time::timeout(Duration::from_secs(3),tokio::net::lookup_host((host,443))).await.map_err(|_|upstream())?.map_err(|_|upstream())?.collect())?;
        let client=Self::builder().https_only(true)
            .resolve(host,addr).timeout(Duration::from_secs(8)).build().map_err(|_|upstream())?;
        Ok((url.to_owned(),client))
    }
    async fn authenticate(&self,url:String,client:reqwest::Client)->Result<(provider::Provider,i64)>{
        let pair:V=serde_json::from_slice(&vault(&format!("{}|{}|{}",self.k,self.url,self.owner),&self.sealed,false)?).map_err(|_|upstream())?;
        let p=provider::Provider::connection(url,client,pair[0].as_str().ok_or_else(upstream)?.into(),pair[1].as_str().ok_or_else(upstream)?.into());
        let meta=remote::preflight(&p,0).await.map_err(|_|upstream())?;
        if meta["uid"]!=self.owner{return Err(upstream())}
        Ok((p,num(&meta,"balance")))
    }
    async fn lock(&self,t:&mut Tx<'_>)->Result<()>{
        if q("SELECT id FROM supplier_connections WHERE id=? AND enabled=1 AND generation=? FOR UPDATE").bind(&self.k).bind(self.generation).fetch_optional(&mut **t).await?.is_none(){return Err(conflict())}
        Ok(())
    }
}
pub async fn manage(s:&App,uid:&str,action:&str,v:&V)->Result<V>{
    if matches!(action,"sync"|"test"){return probe(s,uid,field(v,"connection",32)?,action=="sync").await}
    auth::confirm_sensitive(s,uid,v).await?;
    let mut t;
    let k=if action=="create"{
        
        if v["driver"]!="mofang"{return Err(conflict())}
        let url=origin(field(v,"origin",255)?)?;
        let rate=pricing::checked_rate(&v["upstreamMinRateBps"])?;
        let name=field(v,"name",40)?;
        let login=field(v,"login",128)?;
        let api_key=field(v,"apiKey",512)?;
        let expected=match &v["owner"]{V::Null=>"",V::String(x)=>x.trim(),_=>return Err(bad("请填写商户编号"))};
        let meta={
            let _slot=s.remote_slots.acquire().await?;
            let (endpoint,client)=Site::transport(&url).await.map_err(|_|bad("无法连接上游站点"))?;
            let p=provider::Provider::connection(endpoint,client,login.into(),api_key.into());
            remote::preflight(&p,0).await.map_err(|_|bad("上游登录或账户验证失败"))?
        };
        let owner=field(&meta,"uid",20)?;
        if !owner.parse::<u64>().is_ok_and(|n|n>0&&n.to_string()==owner) || (!expected.is_empty() && expected!=owner){
            return Err(bad("商户编号不匹配"))
        }
        // Stable identity lets the pricing confirmation cover an exact retry.
        let k=format!("mf_{}",&hash(format!("{url}|{owner}"))[..24]);
        let sealed=seal(v,&k,&url,owner)?;
        t=s.db.begin().await?;
        let mut profiles=scalar::<_,String>("SELECT body FROM config_store WHERE item='supplier.profiles' FOR UPDATE").fetch_optional(&mut *t).await?.map(parse).transpose()?.unwrap_or(json!({}));
        if !profiles[&k].is_null(){return Err(conflict())}
        let eval=pricing::evaluate_supplier_loss(&mut t,s,&k,rate,None).await?;
        pricing::enforce_loss_consent(&mut t,uid,"supplier",&k,&k,&eval,&v["lossConsent"]).await?;
        profiles[&k]=json!({"name":name,"upstreamMinRateBps":rate,"version":1,"paused":false});
        save(&mut t,"supplier.profiles",&profiles).await?;
        q("INSERT INTO supplier_connections(id,driver,origin,merchant_uid,vault) VALUES(?,'mofang',?,?,?)").bind(&k).bind(url).bind(owner).bind(sealed).execute(&mut *t).await.map_err(|_|conflict())?;
        q("INSERT INTO procurement_gates(merchant,stopped) VALUES(?,1)").bind(&k).execute(&mut *t).await?;
        k
    }else{
        let k=field(v,"connection",32)?;
        if !dynamic(k){return Err(missing())}
        t=s.db.begin().await?;
        let row=q("SELECT origin,merchant_uid FROM supplier_connections WHERE id=? FOR UPDATE").bind(k).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
        match action{
            "rotate"=>{let data=seal(v,k,row.get("origin"),row.get("merchant_uid"))?;
                q("UPDATE supplier_connections SET vault=? WHERE id=?").bind(data).bind(k).execute(&mut *t).await?;}
            "disable"|"enable"=>{q("UPDATE supplier_connections SET enabled=? WHERE id=?").bind(action=="enable").bind(k).execute(&mut *t).await?;}
            _=>return Err(missing())
        }
        q("UPDATE supplier_connections SET generation=generation+1,verified=0,checked=0,balance=NULL WHERE id=?").bind(k).execute(&mut *t).await?;
        k.to_owned()
    };
    audit(&mut t,uid,"魔方连接",&k,action).await?;
    t.commit().await?;
    Ok(json!({"key":k}))
}
fn pid(k:&str,raw:&str)->String{format!("mf.{}",&hash(scoped(k,raw))[..24])}
async fn probe(s:&App,uid:&str,k:&str,sync:bool)->Result<V>{
    let _slot=s.remote_slots.acquire().await?;
    let site=Site::load(s,k).await?;
    if sync{if !site.verified{return Err(conflict())} rain::allow(s,k).await?}
    let result=async{
        let (p,balance)=site.connect().await?;
        let mut c=p.catalog().await.map_err(|_|upstream())?;
        for item in c["items"].as_array_mut().ok_or_else(upstream)?{
            item["remotePid"]=item["pid"].clone();
            item["pid"]=json!(pid(k,st(item,"remotePid")));
        }
        Ok::<_,anyhow::Error>((p,balance,c))
    }.await;
    let mut t=s.db.begin().await?;
    site.lock(&mut t).await?;
    let balance=result.as_ref().ok().map(|x|x.1);
    q("UPDATE supplier_connections SET checked=?,verified=?,balance=?,generation=generation+1 WHERE id=?")
        .bind(now()).bind(result.is_ok()).bind(balance).bind(k).execute(&mut *t).await?;
    audit(&mut t,uid,if sync{"同步上游"}else{"测试连接"},k,if result.is_ok(){"通过"}else{"失败"}).await?;
    t.commit().await?;
    let (p,balance,mut c)=result.map_err(|_|upstream())?;
    commerce_ops::check_and_record_balance_alert(&s.db,k,k,balance).await?;
    if sync{
        let mut changes=vec![];
        for body in scalar::<_,String>("SELECT o.body FROM offers o JOIN supplier_refs r ON r.local_id=o.id WHERE r.kind='pid' AND r.connection_id=?").bind(k).fetch_all(&s.db).await?{
            let mut o=parse(body)?;
            if o["merchant"]!=k{return Err(conflict())}
            let new=if vals(&c["items"])?.iter().any(|i|i["pid"]==o["pid"]&&i["type"]=="dcimcloud"){
                p.config(st(&o,"remotePid")).await.ok()
            }else{None};
            market::apply_remote(&mut o,new,k);
            changes.push(o);
        }
        let mut t=s.db.begin().await?;
        let mut current=site;current.generation+=1;current.lock(&mut t).await?;
        c["lastSync"]=json!(now());
        save(&mut t,&format!("catalog.{k}"),&c).await?;
        for mut o in changes{market::store_offer(&mut t,&mut o,false).await?}
        t.commit().await?;
    }
    Ok(json!({"message":if sync{"目录已同步"}else{"连接正常"},"balance":balance,"total":c["reported"]}))
}
pub async fn import(s:&App,uid:&str,v:&V)->Result<V>{
    let k=field(v,"connection",32)?;
    let local=field(v,"pid",32)?;
    rain::allow(s,k).await?;
    let site=Site::load(s,k).await?;
    if !site.verified{return Err(conflict())}
    let c=setting(&s.db,&format!("catalog.{k}")).await?;
    let item=vals(&c["items"])?.iter().find(|i|i["pid"]==local&&i["type"]=="dcimcloud").ok_or_else(missing)?;
    let raw=field(item,"remotePid",20)?;
    if pid(k,raw)!=local{return Err(conflict())}
    let _slot=s.remote_slots.acquire().await?;
    let (p,_)=site.connect().await?;
    let mut o=p.config(raw).await.map_err(|_|upstream())?;
    let oid=id("P");
    o.as_object_mut().ok_or_else(conflict)?.extend(json!({"id":oid,"version":0,"merchant":k,"supplier":k,"pid":local,"remotePid":raw,"_site":{"origin":site.url,"owner":site.owner},
        "category":"云服务器","group":"默认分组","active":false,"stale":false,"mode":"markup","value":3000,"renewMode":"markup","renewValue":3000}).as_object().unwrap().clone());
    let mut t=s.db.begin().await?;
    site.lock(&mut t).await?;
    q("INSERT INTO supplier_refs VALUES(?,'pid',?,?)").bind(k).bind(raw).bind(&oid).execute(&mut *t).await.map_err(|_|conflict())?;
    market::store_offer(&mut t,&mut o,true).await?;
    audit(&mut t,uid,"导入商品",&oid,k).await?;
    t.commit().await?;
    market::display(o,true)
}
pub fn renewable(old:&V,a:&V)->bool{
    old["id"]==a["instanceId"] && old["merchant"]==a["_merchant"] && old["pid"]==a["_pid"]
        && old["externalId"]==a["externalId"] && old["offerId"]==a["offerId"]
        && old["expires"]==a["before"] && old["period"]==a["period"] && old["options"]==a["options"]
        && old["policy"]["renew"]!=false && old["auto"]==false && !old["listing"].is_string()
        && old["capabilities"].as_array().is_some_and(|c|c.iter().any(|x|x=="renew"))
}
pub async fn paid_snapshot(t:&mut Tx<'_>,a:&V)->Result<()>{
    let k=st(a,"_merchant");
    let snap=&a["_fulfilment"];
    if snap["connection"]!=k || snap["period"]!=a["period"] || snap["options"]!=a["options"]
        || pid(k,field(snap,"pid",20)?)!=a["_pid"] {return Err(conflict())}
    if a["instanceId"].is_string() && (snap["host"]!=a["externalId"] || snap["before"]!=a["before"]){return Err(conflict())}
    let r=q("SELECT origin,merchant_uid FROM supplier_connections WHERE id=? AND driver='mofang' LOCK IN SHARE MODE")
        .bind(k).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
    if snap["site"]["origin"]!=r.get::<String,_>("origin") || snap["site"]["owner"]!=r.get::<String,_>("merchant_uid"){return Err(conflict())}
    Ok(())
}
pub async fn quote(s:&App,o:&V,v:&V)->Result<(i64,i64)>{
    let site=Site::load(s,st(o,"merchant")).await?;
    if o["_site"]["origin"]!=site.url || o["_site"]["owner"]!=site.owner || !site.verified || pid(&site.k,st(o,"remotePid"))!=o["pid"]{return Err(conflict())}
    let (p,_)=site.connect().await?;
    let renew=v["instanceId"].is_string();
    if renew{
        let input=json!({"pid":o["remotePid"],"uid":site.owner,"period":v["period"],"externalId":v["externalId"],"before":v["before"]});
        if let Some(cost)=remote::manual_renewal(&p,&input).await.map_err(|_|upstream())?{return Ok((cost,0))}
    }
    let mut config=o.clone();
    config["pid"]=o["remotePid"].clone();
    let r=p.quote(&config,v).await.map_err(|_|upstream())?;
    Ok((num(&r,"unitRecurring"),if renew{0}else{num(&r,"unitSetup")}))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[tokio::test]
    async fn redirects_are_rejected()->Result<()>{
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr=listener.local_addr()?;
        let router=Router::new().route("/zjmf_api_login",axum::routing::post(||async{axum::response::Redirect::temporary("/elsewhere")}))
            .route("/elsewhere",axum::routing::post(||async{Json(json!({"status":200,"jwt":id("mock")}))}))
            .route("/cart/all",get(||async{Json(json!({"status":200}))}));
        let handle=tokio::spawn(async move{axum::serve(listener,router).await.unwrap()});
        let p=provider::Provider::connection(format!("http://{addr}"),Site::builder().build()?,id("L"),id("K"));
        assert!(p.request("GET","/cart/all",&[]).await.is_err());
        assert!(p.request("POST","/cart/checkout",&[]).await.is_err());
        handle.abort();
        Ok(())
    }
    #[test]fn addresses(){
        for u in ["http://example.org","https://127.0.0.1","https://example.org:444","https://a@b.org","https://example.org/path"]{assert!(origin(u).is_err())}
        let a="1.1.1.1:443".parse().unwrap();
        for ip in ["127.0.0.1","10.0.0.1","169.254.169.254","::1","fc00::1","192.0.2.1","::ffff:10.0.0.1"]{
            assert!(pin(vec![a,SocketAddr::new(ip.parse().unwrap(),443)]).is_err())
        }
        assert_eq!(pin(vec![a]).unwrap(),a);
    }
}
pub async fn claim(t:&mut Tx<'_>,k:&str,kind:&str,raw:&str,local:&str)->Result<()>{
    if !dynamic(k){return Ok(())}
    q("INSERT INTO supplier_refs VALUES(?,?,?,?) ON DUPLICATE KEY UPDATE local_id=local_id")
        .bind(k).bind(kind).bind(raw).bind(local).execute(&mut **t).await?;
    if scalar::<_,String>("SELECT local_id FROM supplier_refs WHERE connection_id=? AND kind=? AND remote_id=? FOR UPDATE")
        .bind(k).bind(kind).bind(raw).fetch_optional(&mut **t).await?.as_deref()!=Some(local){return Err(conflict())}
    Ok(())
}
