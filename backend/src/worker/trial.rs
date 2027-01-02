use super::*;
use rain::provision as r;
// One observed host changed IP about 34s after running. Two reads 45s apart
// are a bounded precaution, not an upstream stability guarantee.
const IP_WAIT:i64=45_000;
pub(super) fn verified(j:&Job)->bool{
    rain::trial::is(&j.line)&&!j.renew()&&j.line["rainMode"]=="trial"&&j.line["_trialGrant"].is_string()
        && j.proof["trialVerified"]==true && j.proof["rainReceipt"].as_i64().is_some_and(|id|id>0&&j.proof["externalId"]==id.to_string())
}
pub(super) async fn unchanged(j:&Job)->Result<bool>{
    let baseline=vals(&j.proof["rainIntent"]["baseline"])?;
    if r::ids(rain::trial::kind(st(&j.line,"_pid"))?).await?.iter().any(|id|!baseline.contains(&json!(id))){return Ok(false)}
    Ok(j.proof["rainIntent"]["balanceFen"]==r::balance().await?)
}
pub(super) async fn delist(t:&mut Tx<'_>,j:&Job)->Result<()>{
    let mut o=parse(scalar("SELECT body FROM offers WHERE id=? FOR UPDATE").bind(st(&j.line,"offerId")).fetch_one(&mut **t).await?)?;
    if o["pid"]==j.line["_pid"]{
        o["_trialSoldOut"]=json!(true);
        if rain::after::is(&j.line){o["active"]=json!(false);o["_manualOff"]=json!(true)}
        market::store_offer(t,&mut o,false).await?;
    }
    Ok(())
}
pub(super) async fn reject(s:&App,j:&Job,why:&str,short:bool)->Result<()>{
    release(s,j,why,short,false).await
}
async fn release(s:&App,j:&Job,why:&str,short:bool,sold:bool)->Result<()>{
    let mut t=s.db.begin().await?;
    lock(&mut t,j).await?;
    if sold&&rain::after::is(&j.line){
        let mut o=parse(scalar("SELECT body FROM offers WHERE id=? FOR UPDATE").bind(st(&j.line,"offerId")).fetch_one(&mut *t).await?)?;
        if o["pid"]==j.line["_pid"]{
            rain::catalog::cooldown(&mut o,now());
            if num(&o,"_failures")==4{rain::funds::email(&mut t,&j.oid,"云服务器连续缺货","已暂停此款下单 24 小时，请核对库存。").await?}
            market::store_offer(&mut t,&mut o,false).await?;
        }
    }else if !short{delist(&mut t,j).await?}
    gate::auto_done(&mut t,&j.oid,false).await?;
    reconcile(&mut t,j,None,why,"worker").await?;
    t.commit().await?;Ok(())
}
const PROMISE:i64=86_400_000;
// A cloud server is ready within minutes. Dedicated hardware installs its system first.
fn patience(kind:&str)->i64{match kind{"rbm"=>7_200_000,"rgs"=>1_800_000,_=>600_000}}
const RETRY:i64=120_000;
pub(super) async fn overdue(s:&App,j:&Job)->Result<bool>{
    let paid:Option<i64>=scalar("SELECT paid FROM orders WHERE id=?").bind(&j.oid).fetch_one(&s.db).await?;
    Ok(paid.is_some_and(|at|now()-at>=PROMISE))
}
pub(super) async fn expire(s:&App,j:&Job)->Result<()>{
    release(s,j,"未能在 24 小时内开通，款项已退回",true,false).await
}
// The customer has paid, so an order that provably never reached the supplier
// keeps retrying until the promised time, then refunds in full.
pub(super) async fn wait(s:&App,j:&mut Job,funds:bool)->Result<()>{
    if overdue(s,j).await?{return expire(s,j).await}
    let first=j.proof["waiting"].as_i64().unwrap_or_else(now);
    for k in ["created","rainIntent","paymentUnknown","readOnly","create4xx","rejectCode","balanceAfter"]{
        if let Some(o)=j.proof.as_object_mut(){o.remove(k);}
    }
    j.proof["waiting"]=json!(first);
    let mut t=s.db.begin().await?;
    lock(&mut t,j).await?;
    gate::auto_done(&mut t,&j.oid,false).await?;
    q("UPDATE jobs SET state='ready',step='待采购',receipt=?,err='系统审核中，将自动重试',due=?,lease=0,updated=? WHERE id=?")
        .bind(j.proof.to_string()).bind(now()+RETRY).bind(now()).bind(&j.jid).execute(&mut *t).await?;
    let waited=now()-first;
    // A single network failure is not worth a message. Low balance always is.
    if funds||waited>=600_000{
        let paid:i64=scalar("SELECT paid FROM orders WHERE id=?").bind(&j.oid).fetch_one(&mut *t).await?;
        let limit=chrono::DateTime::from_timestamp_millis(paid+PROMISE).ok_or_else(conflict)?.with_timezone(&chrono::FixedOffset::east_opt(28800).unwrap()).format("%Y-%m-%d %H:%M");
        let (title,body)=if funds{("雨云余额不足，有订单等待开通",format!("订单 {} 已付款，开通需 {:.2} 元。请在 {limit}（北京时间）前给雨云充值，到账后自动开通。逾期将全额退款。",j.oid,j.cost as f64/100.))}
            else{("订单未能自动开通，正在重试",format!("订单 {} 已付款，系统每两分钟重试一次。请检查雨云账号和接口。{limit}（北京时间）仍未开通将全额退款。",j.oid))};
        rain::funds::email(&mut t,&format!("{}:wait:{funds}:{}",j.oid,waited/21_600_000),title,&body).await?;
    }
    t.commit().await?;Ok(())
}
pub(super) async fn stock(s:&App,j:&Job)->Result<()>{
    release(s,j,"暂时缺货，已取消并退回款项",false,true).await
}
async fn later(db:&Pool,j:&Job,delay:i64)->Result<()>{
    let mut t=db.begin().await?;
    lock(&mut t,j).await?;
    recovery::save(&mut t,j).await?;
    q("UPDATE jobs SET state='ready',step='核实交付',due=?,lease=0,updated=? WHERE id=?").bind(now()+delay).bind(now()).bind(&j.jid).execute(&mut *t).await?;
    t.commit().await?;
    Ok(())
}
pub(super) async fn confirm(s:&App,j:&mut Job)->Result<()>{
    let id=j.proof["rainReceipt"].as_i64().ok_or_else(conflict)?;
    if id<=0||j.proof["externalId"]!=id.to_string()||vals(&j.proof["rainIntent"]["baseline"])?.contains(&json!(id)){return Err(conflict())}
    let region=st(&j.line,"zone");
    if setting(&s.db,"rain.auth.block").await?["blocked"]==true{
        return later(&s.db,j,60000).await
    }
    let kind=rain::trial::kind(st(&j.line,"_pid"))?;
    let info=r::detail(kind,id).await;
    let read=match &info{
        Ok(v)=>r::read_trial(v,id,&j.line,region,true),
        Err(_)=>Err(fail(409,"TRIAL_PENDING","待查证"))
    };
    let (ip,due)=match read{
        Ok(x)=>x,
        Err(e) if e.downcast_ref::<Fault>().is_some_and(|f|f.1=="TRIAL_PENDING") && now()-num(&j.proof,"created")<patience(kind)=>return later(&s.db,j,if kind=="rbm"{30000}else{10000}).await,
        Err(e)=>{
            j.proof["deliveryAlert"]=json!(true);
            if info.as_ref().is_ok_and(|v|v["Data"]["AutoRenew"]==true){j.proof["autoRenewAlert"]=json!(true)}
            return Err(e)
        }
    };
    if due<=now(){return Err(conflict())}
    let at=now();
    if j.proof["trialIp"]!=ip && at-num(&j.proof,"created")<patience(kind){
        j.proof["trialIp"]=json!(ip);j.proof["trialIpAt"]=json!(at);
        return later(&s.db,j,IP_WAIT).await
    }
    let elapsed=at-num(&j.proof,"trialIpAt");
    if elapsed<IP_WAIT{return later(&s.db,j,IP_WAIT-elapsed).await}
    let info=info?;
    let d=&info["Data"];
    let Some(password)=r::delivery_password(kind,id,d).await else{
        return later(&s.db,j,30000).await
    };
    let mut caps=if kind=="rbm"&&rain::after::is(&j.line){vec!["start","stop","reset","reinstall"]}else if rain::after::is(&j.line){vec!["start","stop","reboot","reset","reinstall"]}else{vec!["power"]};
    if j.line["rainTrial"]["convert"]==true{caps.push("renew")}
    let mut h=json!({"externalId":id.to_string(),"ip":ip,"expires":due,"pid":j.line["_pid"],"period":j.line["period"],"status":"运行中","trafficBytes":d["TrafficBytes"].as_u64()});
    {
        rain::after::receipt::sample(&mut h,d,at);
        let aad=format!("rain|{}|{}",j.uid,id);
        h["_credential"]=json!(connections::vault(&aad,password.as_bytes(),true)?);
        caps.push("access");
    }
    if rain::after::is(&j.line){
        h["hostUser"]=json!(rain::after::maintenance::login_user(&s.db,st(&j.line,"_pid"),d).await?);
        h["_renewCheck"]=json!(rain::after::renew_cost(kind,id,num(&j.line,"_months"),st(&j.line["options"],"ip")).await.ok());
    }
    h["capabilities"]=json!(caps);
    j.proof["trialVerified"]=json!(true);
    j.proof["verifiedDue"]=json!(due);
    let after=j.proof["balanceAfter"].as_i64();
    let before=num(&j.proof["rainIntent"],"balanceFen");
    let abnormal=after!=Some(before-j.cost);
    let mut t=s.db.begin().await?;
    lock(&mut t,j).await?;
    recovery::save(&mut t,j).await?;
    q("UPDATE rain_claims SET settlement=?,balance_after=? WHERE oid=?").bind(if abnormal{"exception"}else{"estimated"}).bind(after).bind(&j.oid).execute(&mut *t).await?;
    gate::auto_done(&mut t,&j.oid,abnormal).await?;
    reconcile(&mut t,j,Some(h),"按报价暂估，未核销","worker").await?;
    t.commit().await?;
    Ok(())
}

#[tokio::test]
#[ignore="fresh isolated database and mock upstream only"]
async fn automatic_mysql()->Result<()>{exercise(false).await}
#[tokio::test]
#[ignore="isolated database and loopback fixtures only"]
async fn after_mysql()->Result<()>{exercise(true).await}
#[cfg(test)]
async fn exercise(after:bool)->Result<()>{
    use std::sync::atomic::{AtomicUsize,Ordering::SeqCst};
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_")&&secret("rainyun.key").as_deref()==Some("fixture"));
    migrate(&db).await?;
    let s=Arc::new(Server{db:db.clone(),mofang:false,catalog_key:"catalog",provider_name:"fixture",up:None,origin:String::new(),procurement:Procurement::Closed,limit:0,merchant:"fixture".into(),guest_slots:tokio::sync::Semaphore::new(1),hash_slots:tokio::sync::Semaphore::new(1),remote_slots:tokio::sync::Semaphore::new(1)});
    assert_eq!(ready(State(s.clone())).await.status(),StatusCode::OK);
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let path=config_root().join("rain.mock.port");
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_file(&self.0);}}
    let _guard=Cleanup(path.clone());
    std::fs::write(path,listener.local_addr()?.port().to_string())?;
    let key_type=config_root().join("rainyun.key.type");
    let _type_guard=Cleanup(key_type.clone());
    if after{std::fs::write(&key_type,"bearer")?;}
    let hits=Arc::new(AtomicUsize::new(0));
    let calls=hits.clone();
    let mode=Arc::new(AtomicUsize::new(0));
    let renew=Arc::new(AtomicUsize::new(0));
    let renewals=renew.clone();
    let stops=Arc::new(AtomicUsize::new(0));
    let stopped=stops.clone();
    let changes=Arc::new(AtomicUsize::new(0));
    let writes=changes.clone();
    let fake_result=Arc::new(std::sync::Mutex::new(String::new()));
    let credential=fake_result.clone();
    let power_calls=Arc::new(AtomicUsize::new(0));
    let power_hits=power_calls.clone();
    let requests=Arc::new(AtomicUsize::new(0));
    let seen=requests.clone();
    let expire=now()/1000+86400;
    let flag=mode.clone();
    let app=axum::Router::new().fallback(axum::routing::any(move |method:Method,u:axum::http::Uri,h:HeaderMap,body:axum::body::Bytes|{
        assert_eq!(h[header::USER_AGENT],concat!("RustIDC/",env!("CARGO_PKG_VERSION")));
        // The plan list is public, so it is read without credentials.
        if u.path()=="/product/rcs/plans"{assert!(!h.contains_key("authorization")&&!h.contains_key("x-api-key"))}
        else if after{assert!(h.get("authorization").is_some_and(|x|x=="Bearer fixture")&&!h.contains_key("x-api-key"))}
        else{assert!(h.get("x-api-key").is_some_and(|x|x=="fixture")&&!h.contains_key("authorization"))}
        let n=flag.compare_exchange(25,26,SeqCst,SeqCst).unwrap_or_else(|x|x);let calls=calls.clone();
        let renew=renewals.clone();let stops=stopped.clone();
        let posted=power_hits.clone();
        let credential=credential.clone();let writes=writes.clone();
        seen.fetch_add(1,SeqCst);
        let remote=if n==14{5}else if n==12{10}else if matches!(n,13|16|17|18|19|27|28|29|33|34){9}else if n==30{10}else if n==31{5}else if n>=5{n}else{7};
        let converted=matches!(n,9|13|16|17|18|19|27|28|29|33|34)&&renew.load(SeqCst)>1||matches!(n,10|30)&&renew.load(SeqCst)>2;
        async move{
            let mut status=StatusCode::OK;
            let data=match u.path(){
                "/product/rcs/9/reset-password" if method==Method::POST=>{
                    let value:V=serde_json::from_slice(&body).unwrap();
                    assert!(st(&value,"password").len()>=16);
                    *credential.lock().unwrap()=st(&value,"password").to_owned();
                    writes.fetch_add(1,SeqCst);
                    status=StatusCode::from_u16(444).unwrap();json!({})
                }
                "/product/rcs/9/changeos" if method==Method::POST=>{
                    let value:V=serde_json::from_slice(&body).unwrap();
                    assert!(value["os_id"]==134);
                    writes.fetch_add(1,SeqCst);
                    if n==29{return (StatusCode::BAD_REQUEST,Json(json!({"code":70027,"message":"internal"})))}
                    status=StatusCode::from_u16(444).unwrap();json!({})
                }
                "/product/rcs/9/password" if n==18=>json!({"password":credential.lock().unwrap().clone()}),
                "/product/rcs/9/password" if n==19=>json!({"password":"synthetic-reinstalled"}),
                "/product/rcs/plans"=>json!([{"id":500,"charge_type":"package_traffic","traffic_price":{"20":20,"100":100}}]),
                "/product/rcs/9/traffic/charge" if method==Method::POST=>{
                    assert_eq!(serde_json::from_slice::<V>(&body).unwrap(),json!({"traffic_in_gb":20}));
                    if n==33{status=StatusCode::BAD_REQUEST}
                    if n==34{status=StatusCode::BAD_GATEWAY}
                    json!("ok")
                }
                "/product/rcs/5/start"=>{posted.fetch_add(1,SeqCst);json!("ok")},
                _ if u.path().ends_with("/password")=>{
                    if n==23{tokio::time::sleep(std::time::Duration::from_secs(14)).await;}
                    if n==21{status=StatusCode::FORBIDDEN}
                    if n==22{status=StatusCode::from_u16(444).unwrap()}
                    json!({"password":if n==20{""}else{"fixture-password"}})
                }
                "/product/rcs/" if method==Method::POST=>{
                    calls.fetch_add(1,SeqCst);
                    if n==1{status=StatusCode::BAD_REQUEST;return (status,Json(json!({"code":70001,"data":null})))}
                    if n==2{return (StatusCode::from_u16(444).unwrap(),Json(json!({"code":70001,"data":null})))}
                    json!({"ID":remote,"MainIPv4":"192.0.2.77","Node":{"AuthKey":"fixture-leak"}})
                },
                "/product/rcs/"=>json!({"TotalRecords":0,"Records":[]}),
                _ if u.path()==format!("/product/rcs/{remote}/renew/")&&method==Method::POST=>{renew.fetch_add(1,SeqCst);status=StatusCode::from_u16(444).unwrap();json!({})},
                _ if matches!(n,9|16|17)&&method==Method::POST&&["start","stop","reboot"].iter().any(|a|u.path()==format!("/product/rcs/{remote}/{a}"))=>{
                    posted.fetch_add(1,SeqCst);
                    if n==17{status=StatusCode::from_u16(444).unwrap()}
                    json!("ok")
                },
                _ if u.path()==format!("/product/rcs/{remote}/stop")&&method==Method::POST=>{stops.fetch_add(1,SeqCst);if n!=14{status=StatusCode::BAD_GATEWAY;}json!({})},
                _ if u.path()==format!("/product/rcs/{remote}/")=>json!({"Data":{"ID":remote,"OsID":if matches!(n,10|12|19|27){134}else{12},"OsInfo":{"os_type":if matches!(n,10|12|19|27){"windows"}else{"linux"}},"Try":!converted,"TrafficBytes":if n==13{V::Null}else if converted{json!(600)}else{json!(300)},"TrafficBytesToday":9,"TrafficResetDate":expire,"PlanID":500,"Status":if matches!(n,16|29){"stopped"}else if matches!(n,27|30|31){"creating"}else{"running"},"AutoRenew":false,"CPU":2,"Memory":4096,"Disk":30,"Plan":{"region":"z"},"ExpDate":if converted{expire+80*86400}else{expire},"MainIPv4":"192.0.2.1","MachinePasswordAvailable":true,"DefaultPass":if after{""}else{"fixture-password"},"Node":{"AuthKey":"fixture-leak"}},"EIPList":[{"Type":"IPv4","IP":"192.0.2.1"}]}),
                "/product/rcs/price" if n==3=>V::Null,
                "/product/rcs/price" if u.query().unwrap_or("").contains("scene=try")=>json!({"price":if n==4{2}else{1}}),
                "/product/rcs/price" if u.query().unwrap_or("").contains("scene=renew")=>json!({"price":if n==7{100}else{2}}),
                "/user/" if n==25=>return (StatusCode::TOO_MANY_REQUESTS,Json(json!({"code":429}))),
                "/user/" if n==12=>json!({"Money":0,"MoneyFromPoint":0}),
                "/user/"=>json!({"Money":0,"MoneyFromPoint":500-calls.load(SeqCst)}),
                _=>V::Null
            };
            (status,Json(json!({"code":if status==StatusCode::BAD_REQUEST{70001}else{200},"data":data})))
        }
    })).layer(axum::middleware::map_response(|mut response:axum::response::Response|async move{
        if response.status()==StatusCode::TOO_MANY_REQUESTS{response.headers_mut().insert("retry-after","1".parse().unwrap());}
        response
    }));
    tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
    let mut t=db.begin().await?;
    let uid=auth::create(&mut t,"user@example.test","buyer","fixture","user").await?;
    q("UPDATE wallets SET balance=10000 WHERE uid=?").bind(&uid).execute(&mut *t).await?;
    let mut o=json!({"trialSupport":"yes","trialIp":"ipv4","id":"o","active":true,"stale":false,"merchant":"rainyun","family":"rcs","pid":"ry.rcs.500","version":0,"periods":[{"price":2000}],"stock":20});
    let cfg=json!({"enabled":true,"limit":0,"hours":24,"price":200,"daily":0,"active":0,"strict":false,"convert":false,"requireKyc":false,"retentionHours":12,"monthRetentionDays":14,"ipRetentionDays":3,"refundNote":"fixture"});
    rain::trial::configure(&mut t,&mut o,&json!({"rainTrial":cfg}),&mut json!({})).await?;
    if after{
        save(&mut t,rain::after::TIERS,&json!({"reserveBps":0,"ratioBps":5000,"minimumFen":0})).await?;
        rain::after::configure(&mut t,&mut o,&json!({"afterSale":{"enabled":true,"hours":24,"lead":60,"fee":50,"days":30,"count":1,"channel":"wallet"}}),&mut json!({})).await?;
        o["afterSale"]["requireKyc"]=json!(false);
        let templates=json!([{"key":"os","values":[{"id":"12","label":"Debian 12","osType":"linux"},{"id":"134","label":"Windows","osType":"windows"}]}]);
        save(&mut t,"ry.rcs.500",&templates).await?;
        o["selectionHash"]=json!(hash(templates.to_string()));o["zone"]=json!("z");
        q("UPDATE users SET digest=? WHERE id=?").bind(auth::pass("synthetic-login")?).bind(&uid).execute(&mut *t).await?;
    }
    market::store_offer(&mut t,&mut o,true).await?;
    let g=json!({"enabled":true,"customerTrial":true,"revision":"r","renewEnabled":true,"renewFen":10000,"renewCount":10,"observeMinutes":180,"dailyFen":10000,"dailyCount":30,"keyPairId":1});
    save(&mut t,"rain.trial.auto",&g).await?;
    t.commit().await?;
    if after{
        q("INSERT INTO rain_returns VALUES('o1','group','refunded',100,'',1),('o2','group','refunded',200,'',1),('o3','different','refunded',300,'',1)").execute(&db).await?;
        let report=refunds::rain_report(&db,&json!({"q":"group","size":10})).await?;
        assert!(report["total"]==2&&report["upstream"]==300);
    }
    if after{
        rain::wire::init(&db);
        mode.store(25,SeqCst);
        let before=now();
        r::balance().await?;
        assert!(now()>=before+1000&&mode.load(SeqCst)==26);
        mode.store(23,SeqCst);
        let started=std::time::Instant::now();
        assert!(rain::provision::delivery_password("rcs",7,&json!({"ID":7,"MachinePasswordAvailable":true})).await.is_none());
        assert!(started.elapsed().as_secs()>=12);
    }
    for n in [20,21,22]{
        mode.store(n,SeqCst);
        assert!(rain::provision::delivery_password("rcs",7,&json!({"ID":7,"MachinePasswordAvailable":true})).await.is_none());
    }
    assert!(rain::provision::delivery_password("rcs",7,&json!({"ID":7,"MachinePasswordAvailable":false,"DefaultPass":"ignored"})).await.is_none());
    assert!(rain::provision::delivery_password("rcs",7,&json!({"ID":8,"MachinePasswordAvailable":true})).await.is_none());
    if after{
        let auth=setting(&db,"rain.auth.block").await?;
        assert!(auth["blocked"]==true&&st(&auth,"message").contains("rcs:credentials:read"));
        q("DELETE FROM config_store WHERE item='rain.auth.block'").execute(&db).await?;
    }
    let (_tx,stop)=tokio::sync::watch::channel(false);
    for n in if after{vec![5,6,7,8,9,10,11]}else{vec![3,4,0,1,2]}{
        mode.store(n,SeqCst);
        let mut t=db.begin().await?;
        if n==2{
            o["_trialSoldOut"]=json!(false);o["version"]=json!(2);market::store_offer(&mut t,&mut o,false).await?;
        }
        let price=if n==0{0}else{200};
        let mut line=json!({"rainMode":"trial","rainTrial":cfg,"_trialSpec":{"CPU":2,"Memory":4096,"Disk":30},"_trialCap":100,"_trialSale":price,"name":"test","quantity":1,"amount":price,"_cost":100,"_merchant":"rainyun","_pid":"ry.rcs.500","family":"rcs","period":"monthly","options":{"ip":"ipv4","os":"12"},"ipCount":1,"offerId":"o","zone":"z","version":o["version"],"expiresAt":now()+60000,"_fulfilment":{"create":{"try":true,"os_id":12,"plan_id":500}}});
        if after{
            save(&mut t,"rain.trial.auto",&g).await?;
            if n==10{line["options"]["os"]=json!("134");line["_fulfilment"]["create"]["os_id"]=json!(134)}
            line["rainTrial"]=V::Null;line["afterSale"]=o["afterSale"].clone();
            line["_nominalBytes"]=json!(1073741824i64);line["_reserveBps"]=json!(0);line["_afterCost"]=json!(100);line["_renewReserve"]=json!(200);line["_months"]=json!(3);line["period"]=json!("quarterly");
        }
        let qid=id("Q");
        q("INSERT INTO quotes VALUES (?,?,?,?,NULL)").bind(&qid).bind(&uid).bind(line.to_string()).bind(now()+60000).execute(&mut *t).await?;
        if after{assert!(sales::order(&mut t,&s,&uid,&json!({"quoteId":qid})).await.is_err())}
        let order=sales::order(&mut t,&s,&uid,&json!({"quoteId":qid,"afterAck":o["afterSale"]["version"]})).await;
        if matches!(n,3|4){assert!(order.is_err());continue}
        let order=order?;let oid=st(&order,"id");
        if price>0{sales::change(&mut t,&s,&uid,oid,true).await?;}
        t.commit().await?;
        let mut j=claim(&db,&stop).await?.ok_or_else(conflict)?;
        rain_execute(&s,&mut j).await?;
        if n==0||after{
            assert!(j.proof["trialIp"]=="192.0.2.1");
            q("UPDATE jobs SET due=0 WHERE id=?").bind(&j.jid).execute(&db).await?;
            let mut retry=claim(&db,&stop).await?.ok_or_else(conflict)?;
            retry.proof["trialIpAt"]=json!(now()-IP_WAIT);
            rain_execute(&s,&mut retry).await?;
            let raw:String=scalar("SELECT body FROM instances WHERE source_job=?").bind(&j.jid).fetch_one(&db).await?;
            let ledger:String=scalar("SELECT CONCAT(payload,receipt,err) FROM jobs WHERE id=?").bind(&j.jid).fetch_one(&db).await?;
            assert!(!ledger.contains("fixture-password")&&!ledger.contains("fixture-leak"));
            assert!(!raw.contains("fixture-password")&&!raw.contains("fixture-leak"));
            let delivered=parse(raw)?;
            assert!(delivered["ip"]=="192.0.2.1");
            if after{assert_eq!(delivered["hostUser"],if n==10{"Administrator"}else{"root"})}
            if !after{assert_eq!(hits.load(SeqCst),1);continue}
            let stage=||scalar::<_,String>("SELECT stage FROM rain_after WHERE oid=?").bind(oid).fetch_one(&db);
            assert_eq!(stage().await?,"window");
            let policy=parse(scalar("SELECT policy FROM rain_after WHERE oid=?").bind(oid).fetch_one(&db).await?)?;
            assert!(num(&policy["afterSale"],"acceptedAt")>0&&st(&policy["afterSale"],"text").contains("24 小时"));
            let input=json!({"acceptFee":50,"reason":"售后退款"});
            let deadline=scalar::<_,i64>("SELECT deadline FROM rain_after WHERE oid=?").bind(oid).fetch_one(&db).await?;
            use rain::after::receipt;
            if n==11{
                q("UPDATE rain_after SET refund_at=0 WHERE refund_at>0").execute(&db).await?;
                let (x,y)=tokio::join!(refunds::customer_request(&s,&uid,oid,&input),receipt::confirm(&s,Some(&uid),oid));
                assert_ne!(x.is_ok(),y.is_ok());
                assert_eq!(stage().await?,if x.is_ok(){"stop"}else{"window"});
                continue
            }
            if matches!(n,9|10){
                assert!(receipt::confirm(&s,Some("other"),oid).await.is_err());
                let (a,b)=tokio::join!(receipt::confirm(&s,Some(&uid),oid),receipt::confirm(&s,Some(&uid),oid));
                let a=a?;assert_eq!(a,b?);assert_eq!(a["deadline"],deadline);
                assert!(refunds::customer_request(&s,&uid,oid,&input).await.is_err());
            }else{
                q("UPDATE rain_after SET deadline=?,next_at=0 WHERE oid=?").bind(now()+if n<=6{1000}else{-1000}).bind(oid).execute(&db).await?;
            }
            if n==5{
                let pending=scalar::<_,String>("SELECT rid FROM rain_after WHERE oid=?").bind(oid).fetch_one(&db).await?;
                let start=json!({"action":"start"});
                // A competing owner action must re-check the lock after its detail GET.
                let mut tx=db.begin().await?;
                save(&mut tx,"rain.auth.window",&json!({"calls":vec![now();90]})).await?;
                tx.commit().await?;
                let refund=async{
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    let result=tokio::join!(refunds::customer_request(&s,&uid,oid,&input),refunds::customer_request(&s,&uid,oid,&input));
                    q("UPDATE config_store SET body='{}' WHERE item='rain.auth.window'").execute(&db).await.unwrap();
                    result
                };
                let ((x,y),blocked)=tokio::join!(refund,super::action(&s,&uid,&pending,&start,"competing"));
                assert!(blocked.is_err());assert_eq!(power_calls.load(SeqCst),0);
                assert_ne!(x.is_ok(),y.is_ok(),"{x:?} {y:?}");
                assert_eq!(stage().await?,"stop");assert_eq!(stops.load(SeqCst),1);
                let instance=parse(scalar("SELECT body FROM instances WHERE source_job=?").bind(&j.jid).fetch_one(&db).await?)?;
                assert_eq!(instance["afterSale"]["stage"],"refunded");
                assert!(super::action(&s,&uid,st(&instance,"id"),&json!({"action":"start"}),"refund-block").await.is_err());
                assert!(!receipt::read_snapshot(&s,st(&instance,"id"),Some(&uid),true).await?);
                mode.store(31,SeqCst);
                q("UPDATE rain_after SET next_at=0 WHERE oid=?").bind(oid).execute(&db).await?;
                rain::after::process(&s,oid).await?;
                assert_eq!(stage().await?,"stop");assert_eq!(stops.load(SeqCst),1);
                mode.store(14,SeqCst);
                q("UPDATE rain_after SET stage='stopped',next_at=0 WHERE oid=?").bind(oid).execute(&db).await?;
                rain::after::process(&s,oid).await?;
                assert_eq!(stops.load(SeqCst),2);
                assert_eq!(stage().await?,"stop");
                assert!(scalar::<_,String>("SELECT notice FROM rain_after WHERE oid=?").bind(oid).fetch_one(&db).await?.contains("再次开机"));
                assert!(check_customer_operation(&instance).is_err()&&!rain::renewable(&instance,&line));
                assert_eq!(scalar::<_,i64>("SELECT amount_fen FROM refund_requests WHERE order_id=?").bind(oid).fetch_one(&db).await?,150);
            }else if n==6{
                assert!(refunds::customer_request(&s,&uid,oid,&input).await.is_err());
                assert_eq!(stage().await?,"window");
                let mut t=db.begin().await?;
                assert!(rain::after::merchant_refund(&mut t,oid,false).await.is_err());
                rain::after::merchant_refund(&mut t,oid,true).await?;
                t.commit().await?;
                assert_eq!(stage().await?,"stop");
                assert_eq!(scalar::<_,i64>("SELECT reserve_fen FROM rain_after WHERE oid=?").bind(oid).fetch_one(&db).await?,0);
            }else{
                if n==10{mode.store(12,SeqCst);}
                let (x,y)=tokio::join!(refunds::customer_request(&s,&uid,oid,&input),rain::after::process(&s,oid));
                y?;assert!(x.is_err());
                let saved=parse(scalar("SELECT policy FROM rain_after WHERE oid=?").bind(oid).fetch_one(&db).await?)?;
                assert_eq!(saved["confirmedBy"],if n>=9{"customer"}else{"automatic"});
                if n==7{assert_eq!(stage().await?,"review");continue}
                if n==10{
                    assert_eq!(stage().await?,"window");assert_eq!(renew.load(SeqCst),2);
                    let queued=parse(scalar("SELECT body FROM instances WHERE source_job=?").bind(&j.jid).fetch_one(&db).await?)?;
                    assert!(queued["afterSale"]["stage"]=="window"&&queued["afterSale"]["confirmedAt"].is_number());
                    assert!(num(&queued,"syncedAt")>now()-300000&&queued["_fullSnapshotAt"].is_null());
                    assert!(receipt::read_snapshot(&s,st(&queued,"id"),Some(&uid),true).await?);
                    assert!(!receipt::refresh(&s,st(&queued,"id"),Some(&uid)).await?);
                    let mut t=db.begin().await?;
                    let p=rain::funds::plan(&mut t,0).await?;
                    let row=p["orders"].as_array().unwrap().iter().find(|r|r["oid"]==oid).unwrap();
                    // Money is due when the machine renews, a little before the customer's deadline.
                    let by=scalar::<_,i64>("SELECT observe_at FROM rain_after WHERE oid=?").bind(oid).fetch_one(&mut *t).await?;
                    assert!(row["deadline"]==by&&by<deadline&&row["confirmedEarly"]==true);
                    t.commit().await?;
                    // A change of OsID while creating must not block conversion or settlement.
                    mode.store(30,SeqCst);
                    q("UPDATE rain_after SET next_at=0 WHERE oid=?").bind(oid).execute(&db).await?;
                    rain::after::process(&s,oid).await?;
                }
                assert_eq!(stage().await?,"sent");
                let pending=scalar::<_,String>("SELECT rid FROM rain_after WHERE oid=?").bind(oid).fetch_one(&db).await?;
                assert!(super::action(&s,&uid,&pending,&json!({"action":"start"}),"sent-block").await.is_err());
                assert!(!receipt::read_snapshot(&s,&pending,Some(&uid),true).await?);
                for _ in 0..2{
                    q("UPDATE rain_after SET next_at=0 WHERE oid=?").bind(oid).execute(&db).await?;
                    rain::after::process(&s,oid).await?;
                }
                assert_eq!(stage().await?,if n>=9{"converted"}else{"sent"});
                assert_eq!(renew.load(SeqCst),n-7);
                if n==9{
                    let get=||scalar::<_,String>("SELECT body FROM instances WHERE source_job=?").bind(&j.jid).fetch_one(&db);
                    let note=||scalar::<_,String>("SELECT notice FROM rain_after WHERE oid=?").bind(oid).fetch_one(&db);
                    let mut i=parse(get().await?)?;
                    let rid=st(&i,"id").to_owned();
                    assert!(i["trafficBytes"]==600&&i["trafficToday"]==9);
                    assert!(!note().await?.contains("30 分钟"));
                    // Separate quota contention from missing-telemetry recovery.
                    let fill=|stamp:i64|q("UPDATE config_store SET body=? WHERE item='rain.auth.window'").bind(json!({"calls":vec![stamp;75]}).to_string()).execute(&db);
                    fill(now()).await?;
                    assert!(!receipt::refresh(&s,&rid,Some(&uid)).await?);
                    let skipped=parse(get().await?)?;
                    assert!(num(&skipped,"_trafficAttempt")>0&&skipped["trafficUpdated"]==i["trafficUpdated"]);
                    assert_eq!(setting(&db,"rain.auth.window").await?["calls"].as_array().unwrap().len(),75);
                    fill(now()-60001).await?;
                    for (state,aged) in [(13,false),(9,false),(9,true)]{
                        i["trafficUpdated"]=json!(1);i["_trafficAttempt"]=json!(1);i["_fullSnapshotAt"]=json!(1);
                        i["status"]=json!("已关机");i["ip"]=json!("192.0.2.77");i["_upDue"]=json!(1);
                        if aged{i["_trafficStart"]=json!(now()-1800001)}
                        q("UPDATE instances SET body=? WHERE id=?").bind(i.to_string()).bind(&rid).execute(&db).await?;
                        mode.store(state,SeqCst);
                        let (x,y)=tokio::join!(receipt::refresh(&s,&rid,Some(&uid)),receipt::refresh(&s,&rid,Some(&uid)));
                        let calls=setting(&db,"rain.auth.window").await?["calls"].as_array().map(Vec::len);
                        assert_ne!(x?,y?,"state={state} calls={calls:?} blocked={} stage={} start={} status={}",setting(&db,"rain.auth.block").await?["blocked"],stage().await?,i["_trafficStart"],i["status"]);
                        i=parse(get().await?)?;
                        assert!(i["status"]=="运行中"&&i["ip"]=="192.0.2.1"&&num(&i,"_upDue")>1);
                        assert!(!receipt::refresh(&s,&rid,Some(&uid)).await?);
                        assert_eq!(i["trafficBytes"],600);
                        assert_eq!(i["trafficUpdated"]==1,state==13);
                        assert_eq!(note().await?.contains("30 分钟"),aged);
                    }
                    use rain::after::power;
                    // Packs are visible at once, sold only by a site that may purchase, and
                    // only a clear refusal returns the money without staff.
                    use crate::traffic;
                    let shown=traffic::options(&s,&uid,&rid).await?;
                    assert!(shown["packs"]==json!([{"gb":20,"fen":2000},{"gb":100,"fen":10000}])&&shown["enabled"]==false&&shown["remaining"]==600);
                    let buy=json!({"gb":20,"expected":2000,"password":"synthetic-login"});
                    assert!(traffic::charge(&s,&uid,&rid,"closed",&buy).await.is_err());
                    let flag=config_root().join("catalog.mode");
                    std::fs::write(&flag,"rain-after")?;
                    let open=Cleanup(flag);
                    let money=||async{let r=q("SELECT balance,frozen FROM wallets WHERE uid=?").bind(&uid).fetch_one(&db).await?;Ok::<_,anyhow::Error>((r.get::<i64,_>(0),r.get::<i64,_>(1)))};
                    let start=money().await?;
                    assert!(traffic::charge(&s,&uid,&rid,"price",&json!({"gb":20,"expected":1,"password":"synthetic-login"})).await.is_err());
                    for (code,want,paid,held) in [(9,"done",2000,0),(33,"released",2000,0),(34,"pending",4000,2000)]{
                        mode.store(code,SeqCst);
                        q("UPDATE traffic_orders SET created=0").execute(&db).await?;
                        let key=format!("pack{code}");
                        let r=traffic::charge(&s,&uid,&rid,&key,&buy).await?;
                        assert_eq!(r["state"],want);
                        assert_eq!(traffic::charge(&s,&uid,&rid,&key,&buy).await?["id"],r["id"]);
                        assert_eq!(money().await?,(start.0-paid,start.1+held));
                    }
                    q("UPDATE traffic_orders SET created=0").execute(&db).await?;
                    assert!(traffic::charge(&s,&uid,&rid,"twice",&buy).await.is_err());
                    let waiting:String=scalar("SELECT id FROM traffic_orders WHERE state='pending'").fetch_one(&db).await?;
                    let mut t=db.begin().await?;
                    traffic::resolve(&mut t,"admin",&waiting,&json!({"delivered":false,"reason":"核对"})).await?;
                    t.commit().await?;
                    assert_eq!(money().await?,(start.0-2000,start.1));
                    drop(open);
                    mode.store(9,SeqCst);
                    let stop=json!({"action":"stop"});
                    let start=json!({"action":"start"});
                    let reboot=json!({"action":"reboot"});
                    assert!(super::action(&s,"not-owner",&rid,&stop,"wrong").await.is_err());
                    let file=config_root().join("rain.purchase");
                    let original=std::fs::read(&file)?;
                    std::fs::remove_file(&file)?;
                    assert!(super::action(&s,&uid,&rid,&stop,"absent").await.is_err());
                    std::fs::write(&file,json!({"enabled":true,"origin":"https://other.invalid"}).to_string())?;
                    assert!(super::action(&s,&uid,&rid,&stop,"origin").await.is_err());
                    let mut cfg:V=serde_json::from_slice(&original)?;
                    cfg["acceptOrders"]=json!(false);
                    std::fs::write(&file,cfg.to_string())?;
                    assert!(!rain::after::accepting()&&rain::after::allowed());
                    power::quota_cases(&db).await?;
                    mode.store(9,SeqCst);
                    let before=requests.load(SeqCst);
                    let stamp=now();
                    let e=super::action(&s,&uid,&rid,&stop,"busy").await.unwrap_err();
                    assert!(e.downcast_ref::<Fault>().is_some_and(|f|f.2.contains("操作繁忙"))&&now()-stamp>=9700,"{e:?}");
                    assert_eq!(requests.load(SeqCst),before);
                    fill(0).await?;
                    let op=super::action(&s,&uid,&rid,&stop,"power1").await?;
                    assert_eq!(super::action(&s,&uid,&rid,&stop,"power1").await?,op);
                    assert!(super::action(&s,&uid,&rid,&start,"duplicate").await.is_err());
                    let age=|ms:i64|q("UPDATE operations SET created=? WHERE instance_id=?").bind(now()-ms).bind(&rid).execute(&db);
                    let state=|id:String|scalar::<_,String>("SELECT state FROM operations WHERE id=?").bind(id).fetch_one(&db);
                    for (n,expected,op) in [(16,"已关机",op),(9,"运行中",V::Null)]{
                        let op=if n==9{super::action(&s,&uid,&rid,&start,"power2").await?}else{op};
                        mode.store(n,SeqCst);
                        let mut i=parse(get().await?)?;
                        i["_powerCheck"]=json!(0);
                        q("UPDATE instances SET body=? WHERE id=?").bind(i.to_string()).bind(&rid).execute(&db).await?;
                        age(12000).await?;
                        power::tick(&s).await?;
                        assert_eq!(state(st(&op,"id").to_owned()).await?,"已完成");
                        assert_eq!(parse(get().await?)?["status"],expected);
                    }
                    let op=super::action(&s,&uid,&rid,&reboot,"power3").await?;
                    assert_eq!(state(st(&op,"id").to_owned()).await?,"已下发");
                    assert_eq!(power_calls.load(SeqCst),3);
                    age(61000).await?;
                    mode.store(17,SeqCst);
                    let op=super::action(&s,&uid,&rid,&reboot,"power4").await?;
                    assert_eq!(state(st(&op,"id").to_owned()).await?,"待核对");
                    assert_eq!(op,super::action(&s,&uid,&rid,&reboot,"power4").await?);
                    power::tick(&s).await?;
                    assert_eq!(power_calls.load(SeqCst),4);
                    use rain::after::maintenance as m;
                    age(61000).await?;
                    mode.store(9,SeqCst);
                    assert!(parse(get().await?)?["hostUser"]=="root");
                    let reset=json!({"action":"reset","password":"synthetic-login"});
                    assert!(m::request(&s,&uid,&rid,&json!({"action":"reset","password":"wrong"}),"invalid").await.is_err());
                    let result=m::request(&s,&uid,&rid,&reset,"reset").await?;
                    assert!(result["proof"].is_string());
                    let advance=|n:usize|{mode.store(n,SeqCst);async{
                        let mut i=parse(get().await?)?;
                        i["_maintenance"]["next"]=json!(0);
                        q("UPDATE instances SET body=? WHERE id=?").bind(i.to_string()).bind(&rid).execute(&db).await?;
                        m::tick(&s).await?;
                        Ok::<_,anyhow::Error>(())
                    }};
                    m::tick(&s).await?;
                    assert_eq!(changes.load(SeqCst),1);
                    assert!(super::action(&s,&uid,&rid,&stop,"during-reset").await.is_err());
                    assert!(m::result(&s,&uid,&rid,&result).await?["pending"]==true);
                    advance(9).await?;
                    assert_eq!(changes.load(SeqCst),1);
                    advance(18).await?;
                    let next=m::result(&s,&uid,&rid,&result).await?;
                    assert!(next["username"]=="root"&&st(&next,"password")==fake_result.lock().unwrap().as_str());
                    assert!(m::result(&s,&uid,&rid,&result).await.is_err());
                    assert!(!get().await?.contains(st(&next,"password")));
                    let mut safe=views::public_instance(parse(get().await?)?);
                    customer_view::instance(&mut safe);
                    assert!(safe.get("_credential").is_none()&&safe.get("_loginGrant").is_none()&&safe.get("_maintenance").is_none());
                    assert!(m::result(&s,"not-owner",&rid,&result).await.is_err());
                    assert!(!json!(views::ops(&db,&uid).await?).to_string().contains(st(&next,"password")));
                    let mut install=json!({"action":"reinstall","password":"synthetic-login","image":"134"});
                    assert!(m::request(&s,&uid,&rid,&install,"no-erase").await.is_err());
                    install["erase"]=json!(true);
                    assert_eq!(m::images(&s,&uid,&rid).await?["images"].as_array().unwrap().len(),2);
                    let op=m::request(&s,&uid,&rid,&install,"install").await?;
                    advance(9).await?;
                    assert_eq!(power_calls.load(SeqCst),5);
                    advance(16).await?;
                    assert_eq!(changes.load(SeqCst),2);
                    advance(27).await?;
                    assert!(parse(get().await?)?["maintenance"]=="正在重装");
                    let mut stalled=parse(get().await?)?;
                    stalled["_maintenance"]["created"]=json!(now()-601000);
                    q("UPDATE instances SET body=? WHERE id=?").bind(stalled.to_string()).bind(&rid).execute(&db).await?;
                    advance(27).await?;
                    assert!(note().await?.contains("重装超时"));
                    assert!(parse(get().await?)?["_maintenance"]["alerted"]==true);
                    advance(19).await?;
                    let done=parse(get().await?)?;
                    assert!(done["hostUser"]=="Administrator"&&done["image"]=="Windows"&&done["options"]["os"]=="134");
                    assert_eq!(state(st(&op,"id").to_owned()).await?,"已完成");
                    assert_eq!(changes.load(SeqCst),2);
                    let op=m::request(&s,&uid,&rid,&install,"rejected").await?;
                    advance(29).await?;
                    assert_eq!(state(st(&op,"id").to_owned()).await?,"未生效");
                    assert!(!json!(views::ops(&db,&uid).await?).to_string().contains("70027"));
                    eprintln!("PASS power, competing refund, 75/90/100 quota, 0 requests while busy, reset unknown + once, reinstall unknown + restart + 10min alert, 70027 redaction");
                    std::fs::write(&file,original)?;
                    fill(0).await?;

                }
            }
        }else if n==1{
            assert_eq!(scalar::<_,i64>("SELECT frozen FROM wallets WHERE uid=?").bind(&uid).fetch_one(&db).await?,0);
            assert_eq!(scalar::<_,i64>("SELECT until_ms FROM rain_claims WHERE oid=?").bind(oid).fetch_one(&db).await?,-1);
        }else{
            assert_eq!(gate::auto_config(&db).await?["pending"],oid);
            assert_eq!(hits.load(SeqCst),3);
            assert_eq!(scalar::<_,String>("SELECT state FROM jobs WHERE id=?").bind(&j.jid).fetch_one(&db).await?,"review");
        }
    }
    Ok(())
}

// A dedicated server takes longer, powers off in two ways and picks its own
// password. The upstream here keeps state so each step is observed, not assumed.
#[tokio::test]
#[ignore="fresh isolated database and loopback fixture only"]
async fn physical_mysql()->Result<()>{
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_")&&secret("rainyun.key").as_deref()==Some("fixture"));
    migrate(&db).await?;
    let s=Arc::new(Server{db:db.clone(),mofang:false,catalog_key:"catalog",provider_name:"fixture",up:None,origin:String::new(),procurement:Procurement::Closed,limit:0,merchant:"fixture".into(),guest_slots:tokio::sync::Semaphore::new(1),hash_slots:tokio::sync::Semaphore::new(1),remote_slots:tokio::sync::Semaphore::new(1)});
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let path=config_root().join("rain.mock.port");
    struct Cleanup(PathBuf);
    impl Drop for Cleanup{fn drop(&mut self){let _=std::fs::remove_file(&self.0);}}
    let _guard=Cleanup(path.clone());
    std::fs::write(path,listener.local_addr()?.port().to_string())?;
    let first=now()/1000+86400;
    let box_=Arc::new(std::sync::Mutex::new(json!({"id":0,"status":"deploying","power":"off","os":12,"password":"","try":true,"due":first,"calls":[]})));
    let state=box_.clone();
    let app=axum::Router::new().fallback(axum::routing::any(move |method:Method,u:axum::http::Uri,body:axum::body::Bytes|{
        let state=state.clone();
        async move{
            let mut m=state.lock().unwrap();
            let id=num(&m,"id");
            let sent:V=serde_json::from_slice(&body).unwrap_or(V::Null);
            if method==Method::POST{m["calls"].as_array_mut().unwrap().push(json!([u.path(),sent]));}
            let own=|tail:&str|u.path()==format!("/product/rbm/{id}{tail}");
            let data=match (&method,u.path()){
                (&Method::POST,"/product/rbm/")=>{
                    assert!(sent["try"]==true&&sent["plan_id"]==51&&sent["os_id"]==12&&sent["with_eip_num"]==1&&sent.get("disk_type").is_none());
                    let next=id.max(8000)+1;
                    for (k,v) in [("id",json!(next)),("status",json!("deploying")),("power",json!("off")),("os",json!(12)),("password",json!("machine-one")),("try",json!(true)),("due",json!(first))]{m[k]=v}
                    json!({"ID":next})
                }
                (_,"/product/rbm/")=>json!({"TotalRecords":1,"Records":[{"ID":42}]}),
                (_,"/product/rbm/price")=>{
                    let q=u.query().unwrap_or_default();
                    json!({"price":if q.contains("scene=try"){30}else{200},"detail":{"coupon_value":0,"default_price":300}})
                }
                (_,"/user/")=>{let made=m["calls"].as_array().unwrap().iter().filter(|c|c[0]=="/product/rbm/").count() as i64;json!({"Money":5000-30*made,"MoneyFromPoint":0})}
                (&Method::POST,_) if own("/poweroff")=>{if sent["stop_mode"]=="hard"{m["power"]=json!("off")}json!("ok")}
                (&Method::POST,_) if own("/poweron")=>{m["power"]=json!("on");json!("ok")}
                (&Method::POST,_) if own("/renew/")=>{let due=num(&m,"due")+30*86400;m["due"]=json!(due);m["try"]=json!(false);json!(due)}
                (&Method::POST,_) if own("/reset-password")=>{m["password"]=json!("machine-two");json!("ok")}
                (&Method::POST,_) if own("/changeos")=>{m["os"]=sent["os_id"].clone();m["status"]=json!("disk erasing");json!("ok")}
                (_,_) if own("/password")=>json!({"password":m["password"]}),
                (_,_) if own("/")=>json!({"MachinePasswordAvailable":true,"EIPList":[{"Type":"IPv4","IP":"192.0.2.9"}],"Data":{"ID":id,"PlanID":51,"OsID":m["os"],"OsInfo":{"os_type":"linux"},"Status":m["status"],"power_status":m["power"],"Try":m["try"],"AutoRenew":false,"ExpDate":m["due"],"MainIPv4":"192.0.2.9","TrafficBytes":9,"DefaultPass":"","Plan":{"region":"cn-hk1","cpu":48,"memory":64,"storage":480},"ipmi_admin_password":"fixture-leak"}}),
                _=>panic!("unexpected {method} {u}")
            };
            Json(json!({"code":200,"data":data}))
        }
    }));
    tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
    let set=|k:&str,v:V|{box_.lock().unwrap()[k]=v;};
    let calls=||box_.lock().unwrap()["calls"].as_array().unwrap().clone();
    let mut t=db.begin().await?;
    let uid=auth::create(&mut t,"box@example.test","buyer","fixture","user").await?;
    q("UPDATE wallets SET balance=90000 WHERE uid=?").bind(&uid).execute(&mut *t).await?;
    q("UPDATE users SET digest=? WHERE id=?").bind(auth::pass("synthetic-login")?).bind(&uid).execute(&mut *t).await?;
    save(&mut t,rain::after::TIERS,&json!({"reserveBps":0,"ratioBps":20000,"minimumFen":0})).await?;
    let menu=json!([{"key":"os","values":[{"id":"12","label":"Debian 12","osType":"linux"}]}]);
    save(&mut t,"ry.rbm.51",&menu).await?;
    let mut o=json!({"trialSupport":"yes","trialIp":"ipv4","id":"o","active":true,"stale":false,"merchant":"rainyun","family":"rbm","pid":"ry.rbm.51","version":0,"periods":[{"price":30000}],"stock":2,"zone":"cn-hk1","selectionHash":hash(menu.to_string())});
    rain::after::configure(&mut t,&mut o,&json!({"afterSale":{"enabled":true,"hours":24,"lead":60,"days":30,"count":5,"channel":"wallet"}}),&mut json!({})).await?;
    assert_eq!(o["afterSale"]["fee"],6000);
    o["afterSale"]["requireKyc"]=json!(false);
    market::store_offer(&mut t,&mut o,true).await?;
    save(&mut t,"rain.trial.auto",&json!({"enabled":true,"customerTrial":true,"revision":"r","renewEnabled":true,"renewFen":100000,"renewCount":10,"observeMinutes":180,"dailyFen":100000,"dailyCount":30,"keyPairId":1})).await?;
    t.commit().await?;
    let (_tx,stop)=tokio::sync::watch::channel(false);
    for case in ["return","keep","early-return","early-keep"]{
        let mut t=db.begin().await?;
        let mut line=json!({"rainMode":"trial","rainTrial":V::Null,"_trialSpec":{"CPU":48,"Memory":64,"Disk":480},"_trialCap":3000,"_trialSale":30000,"name":"test","quantity":1,"amount":30000,"_cost":3000,"_merchant":"rainyun","_pid":"ry.rbm.51","family":"rbm","period":"monthly","options":{"ip":"ipv4","os":"12"},"ipCount":1,"offerId":"o","zone":"cn-hk1","version":o["version"],"expiresAt":now()+60000,"_fulfilment":{"create":{"try":true,"os_id":12,"plan_id":51,"duration":1,"with_eip_num":1}}});
        line["afterSale"]=o["afterSale"].clone();
        for (k,v) in [("_nominalBytes",0),("_reserveBps",0),("_afterCost",3000),("_renewReserve",20000),("_months",1)]{line[k]=json!(v)}
        let qid=id("Q");
        q("INSERT INTO quotes VALUES (?,?,?,?,NULL)").bind(&qid).bind(&uid).bind(line.to_string()).bind(now()+60000).execute(&mut *t).await?;
        let order=sales::order(&mut t,&s,&uid,&json!({"quoteId":qid,"afterAck":o["afterSale"]["version"]})).await?;
        let oid=st(&order,"id").to_owned();
        sales::change(&mut t,&s,&uid,&oid,true).await?;
        t.commit().await?;
        let mut j=claim(&db,&stop).await?.ok_or_else(conflict)?;
        rain_execute(&s,&mut j).await?;
        let again=||async{
            q("UPDATE jobs SET due=0 WHERE id=?").bind(&j.jid).execute(&db).await?;
            claim(&db,&stop).await?.ok_or_else(conflict)
        };
        // Still installing after half an hour is normal for hardware.
        let mut retry=again().await?;
        retry.proof["created"]=json!(now()-1800000);
        rain_execute(&s,&mut retry).await?;
        assert_eq!(scalar::<_,String>("SELECT state FROM jobs WHERE id=?").bind(&j.jid).fetch_one(&db).await?,"ready");
        set("status",json!("ready"));set("power",json!("on"));
        rain_execute(&s,&mut again().await?).await?;
        let mut retry=again().await?;
        retry.proof["trialIpAt"]=json!(now()-IP_WAIT);
        rain_execute(&s,&mut retry).await?;
        let get=||scalar::<_,String>("SELECT body FROM instances WHERE source_job=?").bind(&j.jid).fetch_one(&db);
        let i=parse(get().await?)?;
        let rid=st(&i,"id").to_owned();
        assert!(i["ip"]=="192.0.2.9"&&i["hostUser"]=="root"&&i["family"]=="rbm"&&!get().await?.contains("fixture-leak")&&!get().await?.contains("machine-one"));
        assert_eq!(i["capabilities"],json!(["start","stop","reset","reinstall","access"]));
        let stage=||scalar::<_,String>("SELECT stage FROM rain_after WHERE oid=?").bind(&oid).fetch_one(&db);
        let wake=||q("UPDATE rain_after SET next_at=0 WHERE oid=?").bind(&oid).execute(&db);
        let count=|tail:&str|calls().iter().filter(|c|c[0].as_str().is_some_and(|p|p.ends_with(tail))).count();
        if case=="return"{
            assert!(super::action(&s,&uid,&rid,&json!({"action":"reboot"}),"no-reboot").await.is_err());
            refunds::customer_request(&s,&uid,&oid,&json!({"acceptFee":6000,"reason":"售后退款"})).await?;
            wake().await?;rain::after::process(&s,&oid).await?;
            assert_eq!(stage().await?,"stop");
            assert_eq!(calls().last().unwrap()[1],json!({"stop_mode":"soft"}));
            // The system ignored the request, so the power is cut after three minutes.
            q("UPDATE rain_after SET refund_at=? WHERE oid=?").bind(now()-200000).bind(&oid).execute(&db).await?;
            wake().await?;rain::after::process(&s,&oid).await?;
            assert_eq!(calls().last().unwrap()[1],json!({"stop_mode":"hard"}));
            wake().await?;rain::after::process(&s,&oid).await?;
            assert_eq!(stage().await?,"stopped");
            assert_eq!(count("/renew/"),0);
            continue
        }
        if case.starts_with("early"){
            // The term is paid behind the scenes shortly before the first day ends,
            // while the customer's full 24 hours to return the machine keep running.
            let paid=count("/renew/");
            let deadline:i64=scalar("SELECT deadline FROM rain_after WHERE oid=?").bind(&oid).fetch_one(&db).await?;
            assert!((deadline-now()-86_400_000).abs()<60_000);
            wake().await?;rain::after::process(&s,&oid).await?;
            assert_eq!(count("/renew/"),paid);
            q("UPDATE rain_after SET observe_at=1,next_at=0 WHERE oid=?").bind(&oid).execute(&db).await?;
            rain::after::process(&s,&oid).await?;
            assert!(stage().await?=="sent"&&count("/renew/")==paid+1);
            let e=refunds::customer_request(&s,&uid,&oid,&json!({"acceptFee":6000,"reason":"售后退款"})).await.unwrap_err();
            assert!(e.downcast_ref::<Fault>().is_some_and(|f|f.2.contains("一分钟")));
            wake().await?;rain::after::process(&s,&oid).await?;
            let i=parse(get().await?)?;
            assert!(stage().await?=="window"&&i["afterSale"]["stage"]=="window"&&!rain::trial::on_trial(&i));
            let books=||async{let r=q("SELECT a.next_at,a.reserve_fen,o.cost FROM rain_after a JOIN orders o ON o.id=a.oid WHERE a.oid=?").bind(&oid).fetch_one(&db).await?;Ok::<_,anyhow::Error>((r.get::<i64,_>(0),r.get::<i64,_>(1),r.get::<i64,_>(2)))};
            assert_eq!(books().await?,(deadline,0,23000));
            assert!(rain::after::receipt::refresh(&s,&rid,Some(&uid)).await?);
            if case=="early-return"{
                refunds::customer_request(&s,&uid,&oid,&json!({"acceptFee":6000,"reason":"售后退款"})).await?;
                wake().await?;rain::after::process(&s,&oid).await?;
                set("power",json!("off"));
                wake().await?;rain::after::process(&s,&oid).await?;
                assert_eq!(stage().await?,"closed");
                assert!(scalar::<_,String>("SELECT notice FROM rain_after WHERE oid=?").bind(&oid).fetch_one(&db).await?.contains("7 天内"));
                assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM rain_after WHERE oid=? AND JSON_EXTRACT(policy,'$.converted') IS NOT NULL AND spent=20000").bind(&oid).fetch_one(&db).await?,1);
            }else{
                q("UPDATE rain_after SET deadline=?,next_at=0 WHERE oid=?").bind(now()-1).bind(&oid).execute(&db).await?;
                rain::after::process(&s,&oid).await?;
                let i=parse(get().await?)?;
                assert!(stage().await?=="converted"&&i["afterSale"]["stage"]=="converted"&&i["capabilities"].as_array().unwrap().contains(&json!("renew")));
                assert!(refunds::customer_request(&s,&uid,&oid,&json!({"acceptFee":6000,"reason":"售后退款"})).await.is_err());
            }
            assert!(books().await?.2==23000&&count("/renew/")==paid+1);
            continue
        }
        rain::after::receipt::confirm(&s,Some(&uid),&oid).await?;
        for _ in 0..2{wake().await?;rain::after::process(&s,&oid).await?;}
        assert_eq!(stage().await?,"converted");assert_eq!(count("/renew/"),1);
        super::action(&s,&uid,&rid,&json!({"action":"stop"}),"off").await?;
        assert_eq!(calls().last().unwrap()[1],json!({"stop_mode":"soft"}));
        set("power",json!("off"));
        q("UPDATE operations SET created=? WHERE instance_id=?").bind(now()-120000).bind(&rid).execute(&db).await?;
        rain::after::power::tick(&s).await?;
        assert_eq!(parse(get().await?)?["status"],"已关机");
        set("power",json!("on"));
        let mut i=parse(get().await?)?;i["status"]=json!("运行中");
        q("UPDATE instances SET body=? WHERE id=?").bind(i.to_string()).bind(&rid).execute(&db).await?;
        use rain::after::maintenance as m;
        let advance=||async{
            let mut i=parse(get().await?)?;
            i["_maintenance"]["next"]=json!(0);
            q("UPDATE instances SET body=? WHERE id=?").bind(i.to_string()).bind(&rid).execute(&db).await?;
            m::tick(&s).await
        };
        let proof=m::request(&s,&uid,&rid,&json!({"action":"reset","password":"synthetic-login"}),"reset").await?;
        for _ in 0..2{advance().await?}
        let login=m::result(&s,&uid,&rid,&proof).await?;
        assert!(login["username"]=="root"&&login["password"]=="machine-two"&&count("/reset-password")==1);
        q("UPDATE operations SET created=0 WHERE instance_id=?").bind(&rid).execute(&db).await?;
        assert_eq!(m::images(&s,&uid,&rid).await?["images"].as_array().unwrap().len(),1);
        m::request(&s,&uid,&rid,&json!({"action":"reinstall","password":"synthetic-login","image":"12","erase":true}),"install").await?;
        for _ in 0..3{advance().await?}
        assert_eq!(parse(get().await?)?["maintenance"],"正在重装");
        set("status",json!("ready"));
        advance().await?;
        // The same image and login still complete because the installer was seen running.
        let done=parse(get().await?)?;
        assert!(done["maintenance"].is_null()&&done["status"]=="运行中"&&count("/changeos")==1);
    }
    assert!(!calls().iter().any(|c|c[0].as_str().unwrap().contains("/rcs/")||c[0].as_str().unwrap().contains("/42")));
    Ok(())
}
