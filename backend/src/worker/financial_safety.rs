use super::*;

fn status<T>(result: Result<T>) -> u16 {
    result.err().expect("expected rejection").downcast::<Fault>().unwrap().0
}

#[tokio::test]
#[ignore = "requires a fresh disposable rustidc_test_* MySQL database"]
async fn financial_safety_mysql() -> Result<()> {
    let db = MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    let name: String = scalar("SELECT DATABASE()").fetch_one(&db).await?;
    anyhow::ensure!(name.starts_with("rustidc_test_"));
    migrate(&db).await?;
    anyhow::ensure!(scalar::<_,i64>("SELECT COUNT(*) FROM users").fetch_one(&db).await? == 0);
    let s = Arc::new(Server {
        db:db.clone(), mofang:false, catalog_key:"catalog", provider_name:"fixture",
        up:None, origin:String::new(), procurement:Procurement::Closed, limit:0, merchant:"private".into(),
        guest_slots:tokio::sync::Semaphore::new(1), hash_slots:tokio::sync::Semaphore::new(1),
        remote_slots:tokio::sync::Semaphore::new(1),
    });
    let password = id("Pass");
    let digest = auth::pass(&password)?;
    let mut t = db.begin().await?;
    let admin = &auth::create(&mut t,"finance@example.test","finance",&digest,"admin").await?;
    t.commit().await?;
    assert_eq!(gate::status(&s).await?["reviewersReady"],false);
    let mut t=db.begin().await?;
    let reviewer = &auth::create(&mut t,"reviewer@example.test","reviewer",&digest,"admin").await?;
    t.commit().await?;
    assert_eq!(gate::status(&s).await?["reviewersReady"],true);
    let mut t=db.begin().await?;
    let ops = &auth::create(&mut t,"ops@example.test","ops",&digest,"admin").await?;
    let uid = &auth::create(&mut t,"buyer@example.test","buyer",&digest,"user").await?;
    for (oid, kind) in [("sale","新购"),("second","二手交易"),("linked","续费")] {
        q("INSERT INTO orders(id,uid,label,kind,state,total,captured,items,created,expires)
            VALUES(?,?,'test',?,'已支付',10000,10000,'[{}]',0,0)")
            .bind(oid).bind(uid).bind(kind).execute(&mut *t).await?;
    }
    q("INSERT INTO exchange_items(id,rid,seller,order_id,state,terms,created,deadline,updated)
        VALUES('x','r','seller','linked','sold','{}',0,0,0)").execute(&mut *t).await?;
    q("INSERT INTO refund_requests(id,order_id,uid,amount_fen,max_refundable_fen,channel,status,instance_action,created,updated)
        VALUES('old','linked',?,1,10000,'wallet','pending','none',0,0)").bind(uid).execute(&mut *t).await?;
    q("INSERT INTO agency_profiles(uid,template_id,tier_code,member_level,promo_code,updated)
        VALUES('agent','tpl_default','promoter','V0','agentcode',0)").execute(&mut *t).await?;
    q("INSERT INTO commission_entries(id,event_key,beneficiary_uid,buyer_uid,order_id,kind,amount_fen,status,created)
        VALUES('e','e','agent',?,'sale','sale',100,'settled',0)").bind(uid).execute(&mut *t).await?;
    q("INSERT INTO commission_payouts(id,uid,channel,amount_fen,status,created,updated)
        VALUES('p','agent','withdraw',90,'pending',0,0),('other','agent','withdraw',10,'pending',0,0)").execute(&mut *t).await?;
    t.commit().await?;

    let decision = json!({"password":password,"action":"approve"});
    for oid in ["second","linked"] {
        let v = json!({"orderId":oid,"reason":"测试","amountFen":1});
        assert_eq!(status(refunds::customer_request(&s,uid,oid,&v).await),422);
        assert_eq!(status(refunds::admin_create(&s,admin,&v,"exchange").await),422);
    }
    assert_eq!(status(refunds::admin_review(&s,admin,"old",&decision).await),422);
    let mut refund = json!({"orderId":"sale","reason":"测试","amountFen":1,"approveNow":true,"password":password});
    let key = "same-key";
    let first = refunds::admin_create(&s,admin,&refund,key).await?;
    refund["totpCode"] = json!("123456");
    assert_eq!(refunds::admin_create(&s,admin,&refund,key).await?,first);
    for n in 2..=10 {
        let result = refunds::admin_create(&s,admin,&refund,&id("K")).await?;
        assert_eq!(result["refundedFen"],n);
        assert_eq!(result["commission"]["totalReversedFen"],0);
    }
    refund["amountFen"] = json!(90);
    assert_eq!(status(refunds::admin_create(&s,admin,&refund,key).await),409);
    let result = refunds::admin_create(&s,admin,&refund,&id("K")).await?;
    assert_eq!(result["commission"]["totalReversedFen"],1);
    assert_eq!(status(promotion::admin_review_payout(&s,admin,"p",&decision).await),409);
    assert_eq!(scalar::<_,String>("SELECT status FROM commission_payouts WHERE id='p'").fetch_one(&db).await?,"pending");
    promotion::admin_review_payout(&s,admin,"other",&json!({"password":password,"action":"reject"})).await?;
    promotion::admin_review_payout(&s,admin,"p",&decision).await?;

    let mut v = json!({"uid":uid,"title":"fixture","reason":"order","amountFen":100,"password":password});
    let (a,b) = tokio::join!(finance_ops::manual_create_order(&s,admin,&v,key),finance_ops::manual_create_order(&s,admin,&v,key));
    let order = a?;
    assert_eq!(order,b?);
    v["amountFen"] = json!(101);
    assert_eq!(status(finance_ops::manual_create_order(&s,admin,&v,key).await),409);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM jobs").fetch_one(&db).await?,1);
    let oid = st(&order,"id");
    q("UPDATE orders SET held=100 WHERE id=?").bind(oid).execute(&db).await?;
    q("UPDATE wallets SET frozen=100 WHERE uid=?").bind(uid).execute(&db).await?;
    let mut release = json!({"password":password,"evidenceNote":"核实未扣","confirmedNoUpstreamCharge":true});
    let jid:String=scalar("SELECT id FROM jobs WHERE order_id=?").bind(oid).fetch_one(&db).await?;
    for state in ["ready","frozen","working"] {
        q("UPDATE jobs SET state=?,step='创建待确认',lease=? WHERE id=?").bind(state).bind(now()+60000).bind(&jid).execute(&db).await?;
        assert_eq!(status(admin_resolve_release(&s,ops,&jid,&release).await),409);
    }
    let mut j = read_job(&q("SELECT * FROM jobs WHERE id=?").bind(&jid).fetch_one(&db).await?)?;
    record_lookup(&mut j,&json!({"candidates":[{"invoiceId":"81","hostId":"42","paid":true}]}));
    uncertain(&db,&j,"lookup").await?;
    let row = q("SELECT * FROM jobs WHERE id=?").bind(&jid).fetch_one(&db).await?;
    assert_eq!(row.get::<&str,_>("state"),"review");
    assert!(row.get::<Option<String>,_>("remote_invoice").is_none());
    assert!(row.get::<Option<String>,_>("instance_id").is_none());
    assert_eq!(read_job(&row)?.line["lookupCreate"]["candidates"][0]["invoiceId"],"81");
    q("UPDATE jobs SET payload=JSON_SET(payload,'$.payAttempted',CAST('true' AS JSON)) WHERE id=?").bind(&jid).execute(&db).await?;
    assert_eq!(status(admin_resolve_release(&s,ops,&jid,&release).await),422);
    release["evidenceNote"] = json!("独立核实上游账单未扣款");
    assert_eq!(status(admin_resolve_release(&s,ops,&jid,&release).await),422);
    // A separate unknown-payment scenario with no positive candidate.
    q("UPDATE jobs SET payload=JSON_REMOVE(payload,'$.lookupCreate') WHERE id=?").bind(&jid).execute(&db).await?;
    let pending=admin_resolve_release(&s,ops,&jid,&release).await?;
    assert_eq!(pending["state"],"pendingReview");
    assert_eq!(status(admin_resolve_release(&s,ops,&jid,&release).await),422);
    assert_eq!(scalar::<_,i64>("SELECT frozen FROM wallets WHERE uid=?").bind(uid).fetch_one(&db).await?,100);
    let (a,b)=tokio::join!(admin_resolve_release(&s,reviewer,&jid,&release),admin_resolve_release(&s,reviewer,&jid,&release));
    assert_ne!(a.is_ok(),b.is_ok(),"{a:?} {b:?}");
    assert_eq!(scalar::<_,i64>("SELECT frozen FROM wallets WHERE uid=?").bind(uid).fetch_one(&db).await?,0);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM procurement_watch WHERE job_id=?").bind(&jid).fetch_one(&db).await?,1);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM audit_events WHERE action_name='uncertain_pay_manual_release' AND target=?").bind(&jid).fetch_one(&db).await?,1);

    q("INSERT INTO admin_role_members(uid,role_id,created,updated) VALUES(?,'role_finance',0,0)").bind(admin).execute(&db).await?;
    for (permission,path,write) in [
        ("finance.credit",vec!["admin","refunds","query"],vec!["admin","payments","exceptions","id","resolve"]),
        ("finance.read",vec!["admin","payments","exceptions"],vec!["admin","refunds","id","review"]),
    ] {
        q("UPDATE admin_roles SET permissions_json=? WHERE id='role_finance'").bind(json!([permission]).to_string()).execute(&db).await?;
        let perms = rbac::user_permissions(&db,admin,true).await?.2;
        assert!(rbac::allows_route(&perms,"POST",&path));
        assert!(!rbac::allows_route(&perms,"POST",&write));
    }
    Ok(())
}

#[test]
fn delivery_evidence_is_bound() {
    let mut j=Job{jid:"j".into(),oid:"o".into(),uid:"u".into(),gen:0,unit:1,price:100,cost:90,
        step:"核实交付".into(),line:json!({"_merchant":"m","_pid":"p","period":"monthly"}),
        proof:json!({"invoiceId":"42","externalId":"7","paid":true,"created":now()})};
    let h=json!({"merchant":"m","externalId":"7","period":"monthly","pid":"p","ip":"192.0.2.1","expires":recovery::due_at(now(),"monthly")});
    assert!(recovery::validate(&j,&h).is_ok());
    for (field,v) in [("merchant",json!("other")),("externalId",json!("8")),("pid",json!("other")),
        ("period",json!("yearly")),("expires",json!(now()-1)),("expires",V::Null),("ip",V::Null)] {
        let mut wrong=h.clone(); wrong[field]=v;
        assert!(recovery::validate(&j,&wrong).is_err());
    }
    j.proof["invoiceId"]=V::Null;
    assert!(recovery::validate(&j,&h).is_err());
    j.proof["expenseId"]=json!("expense-1");
    assert!(!recovery::has_payment(&j));
    j.line["_merchant"]=json!(rain::MERCHANT);
    assert!(recovery::has_payment(&j));
}

#[tokio::test]
#[ignore="fresh rustidc_test_* MySQL database required"]
async fn pure_manual_mysql()->Result<()> {
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_"));
    migrate(&db).await?;
    migrate(&db).await?;
    let s=Arc::new(Server{db:db.clone(),mofang:false,catalog_key:"catalog",provider_name:"fixture",up:None,
        origin:String::new(),procurement:Procurement::Closed,limit:0,merchant:"fixture".into(),
        guest_slots:tokio::sync::Semaphore::new(1),hash_slots:tokio::sync::Semaphore::new(1),remote_slots:tokio::sync::Semaphore::new(1)});
    let password=id("Pass");
    let digest=auth::pass(&password)?;
    let mut t=db.begin().await?;
    let a=auth::create(&mut t,"finance@example.test","finance",&digest,"admin").await?;
    let uid=auth::create(&mut t,"buyer@example.test","buyer",&digest,"user").await?;
    let line=json!({"name":"host","quantity":1,"amount":100,"_merchant":"rainyun","_pid":"ry.rcs.7","family":"rcs","period":"monthly","options":{},"offerId":"o"});
    q("UPDATE wallets SET frozen=500 WHERE uid=?").bind(&uid).execute(&mut *t).await?;
    for jid in ["direct","refund","staged","reserved","attempt"] {
        q("INSERT INTO orders(id,uid,label,kind,state,total,held,items,created,expires) VALUES(?,?,'test','新购','核对中',100,100,'[{}]',0,0)").bind(jid).bind(&uid).execute(&mut *t).await?;
        q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,updated,due) VALUES(?,?,?,1,100,90,'manual','待人工开通',?,'{}',0,0)")
            .bind(jid).bind(jid).bind(&uid).bind(line.to_string()).execute(&mut *t).await?;
    }
    q("INSERT INTO procurement_reserves(job_id,merchant,channel,cost) VALUES('reserved','rainyun','web',90)").execute(&mut *t).await?;
    q("UPDATE jobs SET state='review',payload=JSON_SET(payload,'$.payAttempted',1) WHERE id='attempt'").execute(&mut *t).await?;
    t.commit().await?;
    let mut v=json!({"password":password,"upstreamHost":"41","expenseId":"expense1","completeDelivery":true,"hostIp":"192.0.2.1","expiresAt":now()+86400000,"evidenceNote":"核对消费明细"});
    let release=json!({"password":password,"confirmedNoUpstreamCharge":true,"evidenceNote":"核实上游确实未扣款"});
    assert_eq!(admin_bind_upstream(&s,&a,"direct",&v).await?["state"],"done");
    assert_eq!(admin_resolve_release(&s,&a,"refund",&release).await?["state"],"released");
    v["upstreamHost"]=json!("42");
    v["expenseId"]=json!("expense2");
    v["completeDelivery"]=json!(false);
    assert_eq!(admin_bind_upstream(&s,&a,"staged",&v).await?["state"],"review");
    assert_eq!(status(admin_resolve_release(&s,&a,"staged",&release).await),422);
    v["completeDelivery"]=json!(true);
    assert_eq!(admin_bind_upstream(&s,&a,"staged",&v).await?["state"],"done");
    let mut t=db.begin().await?;
    assert!(bind_in_tx(&s,&mut t,&a,"direct",&v).await.is_err());
    assert!(release_in_tx(&s,&mut t,&a,"refund",&release).await.is_err());
    for id in ["reserved","attempt"] {
        assert_eq!(release_in_tx(&s,&mut t,&a,id,&release).await?["state"],"pendingReview");
        assert!(release_in_tx(&s,&mut t,&a,id,&release).await.is_err());
    }
    t.commit().await?;
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM instances").fetch_one(&db).await?,2);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM ledger WHERE event_key LIKE 'settle-%'").fetch_one(&db).await?,3);
    assert_eq!(scalar::<_,i64>("SELECT frozen FROM wallets WHERE uid=?").bind(&uid).fetch_one(&db).await?,200);
    Ok(())
}

#[test]
fn manual_requires_pristine_checkout(){
    let line=json!({"_merchant":"rainyun","period":"monthly"});
    let clean=json!({});
    let pure=|l:&V,p:&V|pure_manual("manual","待人工开通",l,p,false,None,0,0);
    assert!(pure(&line,&clean));
    for field in ["payAttempted","paymentAttempted","paymentUnknown","uncertainPay","lookupCreate","orderId","invoiceId","unrecognized"] {
        let mut suspect=line.clone();
        suspect[field]=json!(false);
        assert!(!pure(&suspect,&clean));
        assert!(!pure(&line,&json!({(field):false})));
    }
    assert!(!pure_manual("manual","待人工开通",&line,&clean,false,Some("1"),0,0));
    assert!(!pure_manual("manual","待人工开通",&line,&clean,false,None,0,1));
}

#[tokio::test]
#[ignore="fresh rustidc_test_* MySQL database required"]
async fn binding_and_budget_mysql()->Result<()> {
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_"));
    migrate(&db).await?;
    migrate(&db).await?;
    let mut j=Job{jid:"j1".into(),oid:"o".into(),uid:"u".into(),gen:0,unit:1,price:100,cost:90,
        step:"核实交付".into(),line:json!({"_merchant":"m","_pid":"p","period":"monthly"}),
        proof:json!({"invoiceId":"42","externalId":"7","paid":true})};
    let mut t=db.begin().await?;
    recovery::claim_binding(&mut t,&j).await?;
    j.jid="j2".into();
    assert!(recovery::claim_binding(&mut t,&j).await.is_err());
    t.commit().await?;
    let s=Arc::new(Server{db:db.clone(),mofang:false,catalog_key:"catalog",provider_name:"fixture",up:None,
        origin:String::new(),procurement:Procurement::Closed,limit:0,merchant:"fixture".into(),
        guest_slots:tokio::sync::Semaphore::new(1),hash_slots:tokio::sync::Semaphore::new(1),remote_slots:tokio::sync::Semaphore::new(1)});
    let password=id("Pass");
    let digest=auth::pass(&password)?;
    let mut t=db.begin().await?;
    let a=auth::create(&mut t,"finance@example.test","finance",&digest,"admin").await?;
    let b=auth::create(&mut t,"review@example.test","review",&digest,"admin").await?;
    let uid=auth::create(&mut t,"buyer@example.test","buyer",&digest,"user").await?;
    q("UPDATE wallets SET frozen=100 WHERE uid=?").bind(&uid).execute(&mut *t).await?;
    q("INSERT INTO orders(id,uid,label,kind,state,total,held,items,created,expires) VALUES('o',?,'test','新购','核对中',100,100,'[{}]',0,0)").bind(&uid).execute(&mut *t).await?;
    let line=json!({"paymentUnknown":true,"name":"host","quantity":1,"amount":100,"_merchant":"rainyun","_pid":"ry.rcs.7","family":"rcs","period":"monthly","options":{},"offerId":"o"});
    q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,updated,due) VALUES('j','o',?,1,100,90,'review','待人工开通',?,'{}',0,0)")
        .bind(&uid).bind(line.to_string()).execute(&mut *t).await?;
    t.commit().await?;
    let mut v=json!({"password":password,"upstreamHost":"42","completeDelivery":true,"hostIp":"192.0.2.1","expiresAt":now()+86400000,"evidenceNote":"核对消费明细"});
    assert_eq!(admin_bind_upstream(&s,&a,"j",&v).await?["state"],"review");
    v["expenseId"]=json!("charge-7");
    assert_eq!(admin_bind_upstream(&s,&a,"j",&v).await?["state"],"pendingReview");
    assert!(admin_bind_upstream(&s,&a,"j",&v).await.is_err());
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM instances").fetch_one(&db).await?,0);
    let (left,right)=tokio::join!(admin_bind_upstream(&s,&b,"j",&v),admin_bind_upstream(&s,&b,"j",&v));
    assert_ne!(left.is_ok(),right.is_ok(),"{left:?} {right:?}");
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM instances").fetch_one(&db).await?,1);
    assert_eq!(scalar::<_,i64>("SELECT captured FROM orders WHERE id='o'").fetch_one(&db).await?,100);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM ledger WHERE event_key='settle-j'").fetch_one(&db).await?,1);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(remote_invoice) FROM jobs").fetch_one(&db).await?,0);
    gate::record(&s,now(),None).await?;
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM supplier_alerts WHERE status='open'").fetch_one(&db).await?,1);
    gate::budget_race(&db).await?;
    Ok(())
}

#[cfg(feature="lab")]
#[tokio::test]
#[ignore="fresh rustidc_test_* MySQL database required"]
async fn late_bill_and_stop_mysql()->Result<()> {
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_"));
    migrate(&db).await?;
    let s=Arc::new(Server{db:db.clone(),mofang:false,catalog_key:"catalog",provider_name:"fixture",up:None,
        origin:String::new(),procurement:Procurement::Closed,limit:0,merchant:"fixture".into(),
        guest_slots:tokio::sync::Semaphore::new(1),hash_slots:tokio::sync::Semaphore::new(1),remote_slots:tokio::sync::Semaphore::new(1)});
    let password=id("Pass");
    let digest=auth::pass(&password)?;
    let mut t=db.begin().await?;
    let a=auth::create(&mut t,"finance@example.test","finance",&digest,"admin").await?;
    let b=auth::create(&mut t,"review@example.test","review",&digest,"admin").await?;
    let uid=auth::create(&mut t,"buyer@example.test","buyer",&digest,"user").await?;
    q("UPDATE wallets SET frozen=100 WHERE uid=?").bind(&uid).execute(&mut *t).await?;
    q("INSERT INTO orders(id,uid,label,kind,state,total,held,items,created,expires) VALUES('o',?,'test','新购','核对中',100,100,'[{}]',0,0)").bind(&uid).execute(&mut *t).await?;
    q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,updated,due) VALUES('j','o',?,1,100,90,'review','付款待确认',?,?,0,0)")
        .bind(&uid).bind(json!({"_merchant":"fixture","_pid":"7","period":"monthly"}).to_string())
        .bind(json!({"invoiceId":"bill-j","payAttempted":true}).to_string()).execute(&mut *t).await?;
    t.commit().await?;
    let v=json!({"password":password,"confirmedNoUpstreamCharge":true,"evidenceNote":"第一次核对未发现扣款"});
    assert_eq!(admin_resolve_release(&s,&a,"j",&v).await?["state"],"pendingReview");
    gate::stop(&s,&a,&json!({"password":password,"supplier":"primary","confirmStop":true})).await?;
    assert!(gate::check_stop(&s,&s.merchant).await.is_err());
    q("INSERT INTO lab_calls(ref_id,op) VALUES('j','pay')").execute(&db).await?;
    assert!(admin_resolve_release(&s,&b,"j",&v).await.is_err());
    let j=read_job(&q("SELECT * FROM jobs WHERE id='j'").fetch_one(&db).await?)?;
    assert_eq!(j.proof["paid"],true);
    assert_eq!(scalar::<_,i64>("SELECT frozen FROM wallets WHERE uid=?").bind(uid).fetch_one(&db).await?,100);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM lab_calls").fetch_one(&db).await?,1);
    Ok(())
}

#[cfg(feature="lab")]
#[tokio::test]
#[ignore="fresh rustidc_test_* MySQL database required"]
async fn unpaid_watch_mysql()->Result<()> {
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_"));
    migrate(&db).await?;
    let s=Arc::new(Server{db:db.clone(),mofang:false,catalog_key:"catalog",provider_name:"fixture",up:None,
        origin:String::new(),procurement:Procurement::Closed,limit:0,merchant:"fixture".into(),
        guest_slots:tokio::sync::Semaphore::new(1),hash_slots:tokio::sync::Semaphore::new(1),remote_slots:tokio::sync::Semaphore::new(1)});
    let day=86400000i64;
    let start=now()-4*day;
    for id in ["clear","missing","conflict","paid","recent","cancelled"] {
        let bill=format!("bill-{id}");
        let mut proof=json!({"invoiceId":bill,"payAttempted":true,"uid":"11","externalId":format!("host-{id}")});
        if id=="missing" {proof["invoiceId"]=V::Null}
        if id=="conflict" {proof["externalId"]=json!("another")}
        q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,updated,due,remote_invoice) VALUES(?,?, 'u',1,100,90,'released','付款待确认',?,?,0,0,?)")
            .bind(id).bind(id).bind(json!({"_merchant":"fixture","_pid":"7","period":"monthly","name":id}).to_string())
            .bind(proof.to_string()).bind(proof["invoiceId"].as_str()).execute(&db).await?;
        q("INSERT INTO procurement_reserves(job_id,merchant,channel,cost) VALUES(?,'fixture','web',90)").bind(id).execute(&db).await?;
        q("INSERT INTO procurement_watch(job_id,first_actor,second_actor,released) VALUES(?,'a','b',?)")
            .bind(id).bind(if id=="recent"{now()}else{start}).execute(&db).await?;
    }
    q("INSERT INTO lab_calls(ref_id,op) VALUES('paid','pay')").execute(&db).await?;
    for n in 0..3 {
        if n>0 {
            q("UPDATE procurement_watch SET checked=0").execute(&db).await?;
            q("UPDATE jobs SET receipt=JSON_SET(receipt,'$.unpaid.last',?,'$.unpaid.first',?) WHERE id='clear'")
                .bind(start+n*day).bind(start).execute(&db).await?;
        }
        let (a,b)=tokio::join!(recovery::monitor(&s),recovery::monitor(&s));
        a?;b?;
        let ids=scalar::<_,String>("SELECT job_id FROM procurement_reserves ORDER BY job_id").fetch_all(&db).await?;
        assert_eq!(ids.contains(&"clear".to_string()),n<2);
        for keep in ["missing","conflict","paid","recent"] {assert!(ids.iter().any(|id|id==keep))}
    }
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM procurement_reserves WHERE job_id='cancelled'").fetch_one(&db).await?,0);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM audit_events WHERE action_name='上游未付预留销账'").fetch_one(&db).await?,2);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM ledger").fetch_one(&db).await?,0);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM procurement_watch WHERE alerted>0").fetch_one(&db).await?,2);
    Ok(())
}

#[tokio::test]
#[ignore="fresh rustidc_test_* MySQL database and isolated config required"]
async fn rain_release_mysql()->Result<()> {
    let db=MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    anyhow::ensure!(scalar::<_,String>("SELECT DATABASE()").fetch_one(&db).await?.starts_with("rustidc_test_"));
    anyhow::ensure!(secret("rainyun.key").as_deref()==Some("fixture"));
    migrate(&db).await?;
    let s=Arc::new(Server{db:db.clone(),mofang:false,catalog_key:"catalog",provider_name:"fixture",up:None,
        origin:String::new(),procurement:Procurement::Closed,limit:0,merchant:"fixture".into(),
        guest_slots:tokio::sync::Semaphore::new(1),hash_slots:tokio::sync::Semaphore::new(1),remote_slots:tokio::sync::Semaphore::new(1)});
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let path=config_root().join("rain.mock.port");
    std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_file(&self.0);}}
    let _guard=Cleanup(path.clone());
    std::fs::write(path,listener.local_addr()?.port().to_string())?;
    let mode=Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let state=mode.clone();
    use std::sync::atomic::Ordering::SeqCst;
    let app=axum::Router::new().fallback(axum::routing::get(move |uri:axum::http::Uri|{
        let n=state.load(SeqCst);
        async move {
            let data=match uri.path(){
                "/product/rcs/" if n==1=>json!({"TotalRecords":1,"Records":[{"ID":9}]}),
                "/product/rcs/"=>json!({"TotalRecords":0,"Records":[]}),
                "/product/rcs/7/"=>json!({"Data":{"ID":7,"ExpDate":if n==3 {1800000001}else{1800000000}}}),
                _=>V::Null,
            };
            axum::Json(json!({"code":if n==2{503}else{200},"data":data}))
        }
    }));
    let mock=tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
    let password=id("Pass");
    let digest=auth::pass(&password)?;
    let mut t=db.begin().await?;
    let a=auth::create(&mut t,"finance@example.test","finance",&digest,"admin").await?;
    let b=auth::create(&mut t,"review@example.test","review",&digest,"admin").await?;
    let uid=auth::create(&mut t,"buyer@example.test","buyer",&digest,"user").await?;
    q("UPDATE wallets SET frozen=200 WHERE uid=?").bind(&uid).execute(&mut *t).await?;
    let mut v=json!({"password":password,"confirmedNoUpstreamCharge":true,"evidenceNote":"官方核实原单没有扣款","verificationId":"CASE-42"});
    let base=now()-73*3600000;
    for jid in ["new","renew"] {
        let mut line=json!({"_merchant":"rainyun","_pid":"ry.rcs.1197","period":"monthly","name":"fixture"});
        let mut proof=json!({"rainIntent":{"at":base,"baseline":[]},"paymentUnknown":true,"readOnly":true,"created":base});
        if jid=="renew" {
            line["instanceId"]=json!("i");line["externalId"]=json!("7");line["before"]=json!(1800000000000i64);
            proof["externalId"]=json!("7");proof["rainIntent"]["before"]=line["before"].clone();
            q("INSERT INTO instances VALUES('i',?,'7','initial','{}','renew',0)").bind(&uid).execute(&mut *t).await?;
            let key=format!("ry.renew.{}",&hash(json!(["7",1800000000000i64]).to_string())[..48]);
            q("INSERT INTO config_store VALUES(?,?,0)").bind(key).bind(json!(jid).to_string()).execute(&mut *t).await?;
        }
        q("INSERT INTO orders(id,uid,label,kind,state,total,held,items,created,expires) VALUES(?,?,'test','新购','核对中',100,100,'[{}]',0,0)").bind(jid).bind(&uid).execute(&mut *t).await?;
        q("INSERT INTO invoices(order_id,total) VALUES(?,100)").bind(jid).execute(&mut *t).await?;
        q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,updated,due) VALUES(?,?,?,1,100,90,'review','创建待确认',?,?,0,0)")
            .bind(jid).bind(jid).bind(&uid).bind(line.to_string()).bind(proof.to_string()).execute(&mut *t).await?;
        q("INSERT INTO procurement_reserves(job_id,merchant,channel,cost) VALUES(?,'rainyun','web',90)").bind(jid).execute(&mut *t).await?;
    }
    t.commit().await?;
    for (jid,key,val) in [("new","$.rainIntent.at",json!(now())),("new","$.externalId",json!("9")),
        ("new","$.expenseId",json!("expense")),("new","$.rainReceipt",json!(9)),("renew","$.renewedTo",json!(1800000000000i64))] {
        let mut t=db.begin().await?;
        q("UPDATE jobs SET receipt=JSON_SET(receipt,?,CAST(? AS JSON)) WHERE id=?").bind(key).bind(val.to_string()).bind(jid).execute(&mut *t).await?;
        assert!(release_in_tx(&s,&mut t,&a,jid,&v).await.is_err(),"{key}");
        t.rollback().await?;
    }
    v["verificationId"]=V::Null;
    assert!(admin_resolve_release(&s,&a,"new",&v).await.is_err());
    v["verificationId"]=json!("CASE-42");
    for (jid,fault) in [("new",1),("renew",3)] {
        mode.store(fault,SeqCst);
        assert!(admin_resolve_release(&s,&a,jid,&v).await.is_err());
        mode.store(0,SeqCst);
        assert_eq!(admin_resolve_release(&s,&a,jid,&v).await?["state"],"pendingReview");
        assert!(admin_resolve_release(&s,&a,jid,&v).await.is_err());
        for fail in [fault,2] {
            mode.store(fail,SeqCst);
            assert!(admin_resolve_release(&s,&b,jid,&v).await.is_err());
        }
        assert_eq!(scalar::<_,i64>("SELECT held FROM orders WHERE id=?").bind(jid).fetch_one(&db).await?,100);
        mode.store(0,SeqCst);
        let (one,two)=tokio::join!(admin_resolve_release(&s,&b,jid,&v),admin_resolve_release(&s,&b,jid,&v));
        assert_ne!(one.is_ok(),two.is_ok(),"{one:?} {two:?}");
    }
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM instances WHERE id='i' AND pending IS NULL").fetch_one(&db).await?,1);
    let key=format!("ry.renew.{}",&hash(json!(["7",1800000000000i64]).to_string())[..48]);
    q("INSERT INTO config_store VALUES(?,?,0)").bind(key).bind(json!("next").to_string()).execute(&db).await?;
    for n in [2,0,1,3] {
        mode.store(n,SeqCst);
        q("UPDATE procurement_watch SET checked=0").execute(&db).await?;
        recovery::monitor(&s).await?;
        assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM procurement_watch WHERE alerted>0").fetch_one(&db).await?,match n {1=>1,3=>2,_=>0});
    }
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM procurement_reserves WHERE settled=0").fetch_one(&db).await?,2);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM ledger WHERE event_key LIKE 'settle-%'").fetch_one(&db).await?,2);
    assert_eq!(scalar::<_,i64>("SELECT balance FROM wallets WHERE uid=?").bind(&uid).fetch_one(&db).await?,200);
    assert_eq!(scalar::<_,i64>("SELECT frozen FROM wallets WHERE uid=?").bind(uid).fetch_one(&db).await?,0);
    mock.abort();
    Ok(())
}
