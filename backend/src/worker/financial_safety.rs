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
    admin_resolve_release(&s,ops,&jid,&release).await?;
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
