// Run against a fresh disposable database, with no background procurement worker.
use super::*;

struct Fixture {
    server: App,
    base: String,
    client: reqwest::Client,
    admin: String,
    user: String,
    password: String,
}
impl Fixture {
    async fn new() -> Result<Self> {
        let db = MySqlPoolOptions::new()
            .max_connections(24)
            .connect(&env::var("ISOLATED_TEST_DATABASE_URL")?)
            .await?;
        let name: String = scalar("SELECT DATABASE()").fetch_one(&db).await?;
        anyhow::ensure!(name.starts_with("rustidc_test_"));
        migrate(&db).await?;
        assert_eq!(
            scalar::<_, i64>("SELECT COUNT(*) FROM schema_log")
                .fetch_one(&db)
                .await?,
            MIGRATIONS.len() as i64
        );
        assert_eq!(
            scalar::<_, i64>("SELECT COUNT(*) FROM users")
                .fetch_one(&db)
                .await?,
            0
        );
        let password = id("P");
        let digest = auth::pass(&password)?;
        let mut t = db.begin().await?;
        let admin = auth::create(&mut t, "admin@example.test", "Root", &digest, "admin").await?;
        let user = auth::create(&mut t, "user@example.test", "Customer", &digest, "user").await?;
        let other = auth::create(&mut t, "other@example.test", "Other", &digest, "user").await?;
        let auditor = auth::create(&mut t, "audit@example.test", "Audit", &digest, "admin").await?;
        q("INSERT INTO admin_role_members VALUES(?,'role_auditor','',0,0)")
            .bind(&auditor)
            .execute(&mut *t)
            .await?;
        for (session, uid) in [
            ("admin", &admin),
            ("other_admin", &admin),
            ("user", &user),
            ("other", &other),
            ("audit", &auditor),
        ] {
            q("INSERT INTO sessions VALUES(?,?,?)")
                .bind(hash(session))
                .bind(uid)
                .bind(now() + 600000)
                .execute(&mut *t)
                .await?;
        }
        sales::post(&mut t, &user, "fixture", None, "充值", "fixture", 100000, 0).await?;
        for (oid, price) in [("low", 1000), ("high", 2000)] {
            let o = json!({"id":oid,"pid":oid,"merchant":"fixture","family":"vm","active":true,"stale":false,
                "name":oid,"spec":{"cpu":price/500},"options":[],"stock":100,"version":1,"mode":"fixed","value":price,
                "renewMode":"fixed","renewValue":price,"periods":[{"code":"monthly","months":1,"price":990}]});
            q("INSERT INTO offers VALUES(?,?,?,1,0)")
                .bind(oid)
                .bind(oid)
                .bind(o.to_string())
                .execute(&mut *t)
                .await?;
        }
        q("INSERT INTO instances VALUES('I',?,'external','job',?,NULL,0)").bind(&user)
            .bind(json!({"id":"I","offerId":"low","merchant":"fixture","period":"monthly","expires":now()+75*86400000i64}).to_string())
            .execute(&mut *t).await?;
        t.commit().await?;
        let server = Arc::new(Server {
            db,
            up: None,
            mofang: false,
            merchant: "fixture".into(),
            catalog_key: "catalog",
            provider_name: "fixture",
            origin: String::new(),
            limit: 100000,
            procurement: Procurement::Public,
            guest_slots: tokio::sync::Semaphore::new(1),
            hash_slots: tokio::sync::Semaphore::new(2),
            remote_slots: tokio::sync::Semaphore::new(4),
        });
        let app = Router::new()
            .route("/api/v1/{*path}", axum::routing::any(api))
            .layer(DefaultBodyLimit::max(64 * 1024))
            .route("/api/v1/me/avatar", avatar_routes())
            .route("/api/v1/tickets/{tid}/attachments",attachment_routes())
            .layer(axum::middleware::from_fn(headers))
            .with_state(server.clone());
        let socket = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let base = format!("http://{}/api/v1", socket.local_addr()?);
        tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        Ok(Self {
            server,
            base,
            client: reqwest::Client::builder().no_proxy().build()?,
            admin,
            user,
            password,
        })
    }
    fn req(&self, session: &str, path: &str, data: V) -> reqwest::RequestBuilder {
        let url = format!("{}/{path}", self.base);
        let req = if data.is_null() {
            self.client.get(url)
        } else {
            self.client
                .post(url)
                .json(&data)
                .header("x-rustidc", "1")
                .header("idempotency-key", id(""))
        };
        req.header("cookie", format!("rustidc_session={session}"))
            .header("x-real-ip", "192.0.2.1")
    }
    async fn call(&self, session: &str, path: &str, data: V, status: u16) -> Result<V> {
        expect(self.req(session, path, data), status).await
    }
}
async fn expect(req: reqwest::RequestBuilder, status: u16) -> Result<V> {
    let res = req.send().await?;
    let got = res.status().as_u16();
    let path = res.url().path().to_owned();
    let body = res.json::<V>().await?;
    assert_eq!(got, status, "{path} error {}", body["code"]);
    Ok(body)
}

#[tokio::test]
#[ignore = "fresh rustidc_test_* MySQL database required"]
async fn upgrade_and_security_boundaries() -> Result<()> {
    let f = Fixture::new().await?;
    let db = &f.server.db;
    let ids: Vec<String> = scalar("SELECT id FROM agreement_versions WHERE active=1")
        .fetch_all(db)
        .await?;
    let pin = f.register_pin("new@example.test").await?;
    for (accepted, status) in [
        (json!([]), 400),
        (json!(["agr_tos_v1"]), 400),
        (json!(["agr_tos_v1", "agr_privacy_v1", "expired"]), 400),
        (json!(ids), 200),
    ] {
        let (cookie, proof) = challenge::fixture_proof(db, "auth/register").await?;
        let data = json!({"email":"new@example.test","emailCode":pin,"password":f.password,"acceptedAgreementIds":accepted,"challenge":proof});
        let out = f
            .call(&format!("guest; {cookie}"), "auth/register", data, status)
            .await?;
        if status == 400 {
            assert_eq!(out["code"], "AGREEMENT_REQUIRED");
        }
    }
    assert_eq!(
        scalar::<_, i64>("SELECT COUNT(*) FROM agreement_acceptances WHERE ip='192.0.2.1'")
            .fetch_one(db)
            .await?,
        3
    );
    #[cfg(not(feature = "lab"))]
    if secret("qq.json").is_some() {
        let subject = hash("fixture-qq");
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, "rustidc_session=guest".parse()?);
        let pending = qq::finish_verified(
            &f.server,
            &h,
            "12345",
            "first",
            String::new(),
            subject.clone(),
        )
        .await?;
        let qq_cookie = pending.headers()[header::SET_COOKIE]
            .to_str()?
            .split(';')
            .next()
            .unwrap();
        let pin = f.register_pin("qq@example.test").await?;
        for status in [400, 200] {
            let (cookie, proof) = challenge::fixture_proof(db, "auth/qq/register").await?;
            let mut data =
                json!({"email":"qq@example.test","emailCode":pin,"password":f.password,"challenge":proof});
            if status == 200 {
                data["acceptedAgreementIds"] = json!(ids);
            }
            let out = f
                .call(
                    &format!("guest; {cookie}; {qq_cookie}"),
                    "auth/qq/register",
                    data,
                    status,
                )
                .await?;
            if status == 400 {
                assert_eq!(out["code"], "AGREEMENT_REQUIRED");
                continue;
            }
            let uid = st(&out, "id");
            assert_eq!(
                scalar::<_, i64>("SELECT COUNT(*) FROM agreement_acceptances WHERE uid=?")
                    .bind(uid)
                    .fetch_one(db)
                    .await?,
                3
            );
            site_ops::admin_save_restriction(&f.server, &f.admin, uid, &json!({"blockLogin":true}))
                .await?;
            let error = qq::finish_verified(
                &f.server,
                &h,
                "12345",
                "second",
                String::new(),
                subject.clone(),
            )
            .await
            .unwrap_err();
            assert_eq!(error.downcast::<Fault>()?.1, "CUSTOMER_RESTRICTED");
        }
    }
    let staff = f
        .call("admin", "admin/tickets/assignees", V::Null, 200)
        .await?;
    assert_eq!(staff["assignees"].as_array().unwrap().len(), 1);
    assert_eq!(staff["assignees"][0]["id"], f.admin);
    assert_eq!(staff["assignees"][0].as_object().unwrap().len(), 4);
    for path in ["admin/tickets/assignees", "admin/upgrades"] {
        f.call("audit", path, V::Null, 403).await?;
    }
    q("INSERT INTO service_cases(id,uid,subject,department,urgency,related_id,state,revision,created,updated)
        VALUES('T',?,'case','sales','normal','','open',1,0,0)").bind(&f.user).execute(db).await?;
    for internal in [false, true] {
        let file = f
            .call(
                "admin",
                "tickets/T/attachments",
                json!({"internalOnly":internal,"filename":"证据.txt",
            "mimeType":"text/plain","contentBase64":"YWJj"}),
                200,
            )
            .await?;
        let path = format!("tickets/T/attachments/{}", st(&file, "id"));
        f.call("other", &path, V::Null, 404).await?;
        f.call(
            "user",
            &format!("{path}?format=json"),
            V::Null,
            if internal { 404 } else { 200 },
        )
        .await?;
        if internal {
            f.call("user", &path, V::Null, 404).await?;
            continue;
        }
        let res = f.req("user", &path, V::Null).send().await?;
        for (k, v) in [
            ("content-type", "text/plain"),
            ("content-disposition", "attachment; filename=\"__.txt\""),
            ("x-content-type-options", "nosniff"),
            ("cache-control", "private, no-store"),
        ] {
            assert_eq!(res.headers()[k], v);
        }
        assert_eq!(&res.bytes().await?[..], b"abc");
    }
    let balance = || {
        scalar::<_, i64>("SELECT balance FROM wallets WHERE uid=?")
            .bind(&f.user)
            .fetch_one(db)
    };
    for (target, decision) in [
        ("high", "reject"),
        ("high", "complete"),
        ("low", "reject"),
        ("low", "complete"),
    ] {
        let before = balance().await?;
        let line = f
            .call(
                "user",
                "instances/I/upgrade",
                json!({"targetOfferId":target}),
                200,
            )
            .await?;
        let delta = num(&line, "deltaFen");
        assert!(line["remainingCycles"].as_f64().unwrap() > 2.0 && delta.abs() > 2000);
        assert_eq!(balance().await?, before - delta.max(0));
        assert_eq!(
            f.call("admin", "admin/upgrades", V::Null, 200).await?["items"][0]["orderId"],
            line["orderId"]
        );
        assert_eq!(
            f.call("admin", "admin/overview", V::Null, 200).await?["todos"]["pendingUpgrades"],
            1
        );
        assert_eq!(
            f.call("audit", "admin/overview", V::Null, 200).await?["todos"]["pendingUpgrades"],
            0
        );
        let path = format!("admin/upgrades/{}/resolve", st(&line, "orderId"));
        let data = json!({"password":f.password,"decision":decision,"reason":"fixture"});
        f.call(
            "admin",
            &path,
            json!({"password":"wrong","decision":decision}),
            403,
        )
        .await?;
        f.call("audit", &path, data.clone(), 403).await?;
        assert_eq!(balance().await?, before - delta.max(0));
        let (a, b) = tokio::join!(
            f.req("admin", &path, data.clone()).send(),
            f.req("admin", &path, data).send()
        );
        let mut statuses = [a?.status().as_u16(), b?.status().as_u16()];
        statuses.sort();
        assert_eq!(statuses, [200, 409]);
        assert_eq!(
            balance().await?,
            if decision == "reject" {
                before
            } else {
                before - delta
            }
        );
        let body = parse(
            scalar("SELECT body FROM instances WHERE id='I' AND pending IS NULL")
                .fetch_one(db)
                .await?,
        )?;
        if decision == "complete" {
            assert_eq!(body["offerId"], target);
            assert!(body["spec"]["cpu"].is_number());
        }
    }
    assert_eq!(
        f.call("admin", "admin/upgrades?status=rejected", V::Null, 200)
            .await?["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        f.call("admin", "admin/overview", V::Null, 200).await?["reconcile"]["discrepancyCount"],
        0
    );
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM notification_deliveries WHERE event_code='upgrade_resolved' AND channel='site'").fetch_one(db).await?,4);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM ledger WHERE event_key LIKE 'upgrade-credit:%' OR event_key LIKE 'upgrade-refund:%'").fetch_one(db).await?,2);
    assert_eq!(
        scalar::<_, i64>("SELECT COUNT(*) FROM operations WHERE state IN ('已完成','已驳回')")
            .fetch_one(db)
            .await?,
        4
    );
    let instance = views::instance(db, &f.user, "I").await?;
    assert_eq!(instance["_version"], 4);
    let path = format!("admin/customers/{}/impersonate", f.user);
    let data = json!({"password":f.password,"reason":"fixture"});
    let imp = f.call("admin", &path, data.clone(), 200).await?;
    let token = st(&imp, "token");
    let read = |session: &str, t: &str| {
        f.req(session, "auth/state", V::Null)
            .header("x-impersonation-token", t)
    };
    assert_eq!(
        expect(read("admin", token), 200).await?["user"]["id"],
        f.user
    );
    for session in ["other_admin", "user", "audit"] {
        expect(read(session, token), 403).await?;
    }
    expect(read("admin", &hash("forged")), 403).await?;
    for p in [
        "orders",
        "me/password",
        "admin/site",
        "auth/logout",
        "supply/orders",
        "open/orders",
    ] {
        expect(
            f.req("admin", p, json!({}))
                .header("x-impersonation-token", token),
            403,
        )
        .await?;
    }
    expect(
        f.req("admin", "admin/overview", V::Null)
            .header("x-impersonation-token", token),
        403,
    )
    .await?;
    let key = developer::change(
        &f.server,
        &f.user,
        &json!({"action":"issue","password":f.password,"spend":true}),
    )
    .await?;
    let auth = format!("Bearer {}", st(&key, "token"));
    site_ops::admin_save_restriction(
        &f.server,
        &f.admin,
        &f.user,
        &json!({"blockOrder":true,"blockExchange":true,"blockWithdraw":true}),
    )
    .await?;
    for p in [
        "orders",
        "instances/I/upgrade",
        "instances/I/traffic",
        "promotion/payout",
        "exchange",
        "exchange/X/buy",
        "exchange/X/push/accept",
    ] {
        f.call("user", p, json!({}), 403).await?;
    }
    for p in ["open/orders", "open/instances/I/stock-renew"] {
        expect(f.req("", p, json!({})).header("authorization", &auth), 403).await?;
    }
    site_ops::admin_save_restriction(
        &f.server,
        &f.admin,
        &f.user,
        &json!({"blockLogin":true,"blockApi":true}),
    )
    .await?;
    expect(
        f.req("", "open/wallet", V::Null)
            .header("authorization", &auth),
        403,
    )
    .await?;
    expect(read("admin", token), 403).await?;
    f.call("admin", &path, data, 403).await?;
    f.call("user", "orders", V::Null, 401).await?;
    let (cookie, proof) = challenge::fixture_proof(db, "auth/login").await?;
    let out = f
        .call(
            &format!("guest; {cookie}"),
            "auth/login",
            json!({"email":"user@example.test","password":f.password,"challenge":proof}),
            403,
        )
        .await?;
    assert_eq!(out["code"], "CUSTOMER_RESTRICTED");
    let mut tx = db.begin().await?;
    assert!(auth::issue(&mut tx, &HeaderMap::new(), &f.user)
        .await
        .is_err());
    Ok(())
}

#[cfg(feature = "lab")]
#[tokio::test]
#[ignore = "fresh rustidc_test_* MySQL database and synthetic supplier required"]
async fn supply_concurrency_and_pricing() -> Result<()> {
    let f = Fixture::new().await?;
    let db = &f.server.db;
    site_ops::admin_save_restriction(&f.server, &f.admin, &f.user, &json!({"groupId":"grp_vip"}))
        .await?;
    let rates = f.call("user", "pricing/me", V::Null, 200).await?;
    assert_eq!(rates["groupId"], "grp_vip");
    assert_eq!(rates["groupDiscountBps"], 10000);
    assert_eq!(rates["payRateBps"], 10000);
    assert_eq!(rates["discountSource"], "none");
    let mut body = json!({"name":"fixture","offerId":"high","quantity":1,"period":"monthly","options":{"1":"1"}});
    assert_eq!(
        f.call("user", "quotes", body.clone(), 200).await?["amount"],
        2000
    );
    q("INSERT INTO agency_profiles(uid,template_id,tier_code,member_level,promo_code,status,updated)
        VALUES(?,'tpl_default','junior','V1','fixture','pending',0)").bind(&f.user).execute(db).await?;
    assert_eq!(f.call("user","pricing/me",V::Null,200).await?["payRateBps"],10000);
    q("UPDATE agency_profiles SET status='active',tier_code='promoter' WHERE uid=?")
        .bind(&f.user).execute(db).await?;
    assert_eq!(f.call("user","pricing/me",V::Null,200).await?["discountSource"],"none");
    q("UPDATE agency_profiles SET tier_code='junior',approved_by=? WHERE uid=?")
        .bind(&f.admin).bind(&f.user).execute(db).await?;
    let agent = f.call("user","pricing/me",V::Null,200).await?;
    assert_eq!(agent["discountSource"],"agent");
    assert_eq!(agent["payRateBps"],8500);
    assert_eq!(agent["groupDiscountBps"],10000);
    assert_eq!(f.call("user","quotes",body.clone(),200).await?["amount"],1700);
    body["offerId"] = json!("low");
    assert_eq!(
        f.call("user", "quotes", body.clone(), 200).await?["amount"],
        990
    );
    let key = format!("by_sup_{}", id("s"));
    q("INSERT INTO downstream_merchants(id,uid,name,api_key_hash,discount_bps,daily_limit_fen,allowed_offers_json,created,updated)
        VALUES('M',?,'fixture',?,7500,3000,?,0,0)").bind(&f.user).bind(hash(&key)).bind(json!(["low","high"]).to_string()).execute(db).await?;
    let supply = |v: V| f.req("", "supply/orders", v).header("x-supply-key", &key);
    body["externalOrderId"] = json!(" A ");
    assert_eq!(
        expect(supply(body.clone()), 409).await?["code"],
        "BELOW_COST"
    );
    body["offerId"] = json!("high");
    body["externalOrderNo"] = json!("B");
    expect(supply(body.clone()), 400).await?;
    body.as_object_mut().unwrap().remove("externalOrderNo");
    q("UPDATE downstream_merchants SET discount_bps=7499")
        .execute(db)
        .await?;
    expect(supply(body.clone()), 400).await?;
    q("UPDATE downstream_merchants SET discount_bps=7500")
        .execute(db)
        .await?;
    let (a, b, c) = tokio::join!(
        expect(supply(body.clone()), 200),
        expect(supply(body.clone()), 200),
        expect(supply(body.clone()), 200)
    );
    let a = a?;
    assert_eq!(a, b?);
    assert_eq!(a, c?);
    assert_eq!(a["externalOrderId"], "A");
    assert_eq!(a["externalOrderNo"], "A");
    assert_eq!(a["amountFen"], 1500);
    body.as_object_mut().unwrap().remove("externalOrderId");
    body["externalOrderNo"] = json!("A");
    assert_eq!(a, expect(supply(body.clone()), 200).await?);
    let mut other = body.clone();
    other["externalOrderNo"] = json!("B");
    body["externalOrderNo"] = json!("C");
    let (x, y) = tokio::join!(supply(body.clone()).send(), supply(other).send());
    let mut statuses = [x?.status().as_u16(), y?.status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 409]);
    assert_eq!(
        scalar::<_, i64>("SELECT COUNT(*) FROM downstream_orders")
            .fetch_one(db)
            .await?,
        2
    );
    assert_eq!(
        scalar::<_, i64>("SELECT frozen FROM wallets WHERE uid=?")
            .bind(&f.user)
            .fetch_one(db)
            .await?,
        3000
    );
    assert_eq!(
        scalar::<_, i64>("SELECT COUNT(*) FROM ledger WHERE delta_frozen=1500")
            .fetch_one(db)
            .await?,
        2
    );
    site_ops::admin_save_restriction(&f.server, &f.admin, &f.user, &json!({"blockOrder":true}))
        .await?;
    expect(supply(body.clone()), 403).await?;
    site_ops::admin_save_restriction(
        &f.server,
        &f.admin,
        &f.user,
        &json!({"blockOrder":false,"blockApi":true}),
    )
    .await?;
    expect(supply(body.clone()), 401).await?;
    let mut tx = db.begin().await?;
    save(&mut tx, "site.settings", &json!({"maintenanceMode":true})).await?;
    tx.commit().await?;
    expect(supply(body), 503).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "fresh rustidc_test_* MySQL database required"]
async fn final_security_boundaries() -> Result<()> {
    let f = Fixture::new().await?;
    let db = &f.server.db;
    let base = json!({"offerId":"high","merchant":"fixture","period":"monthly",
        "expires":now()+31*86400000_i64,"id":"I"});
    let set = |body: V| q("UPDATE instances SET body=? WHERE id='I'")
        .bind(body.to_string()).execute(db);
    let change = json!({"targetOfferId":"low"});
    let mut suspended = base.clone();
    suspended["_lifecycle"] = json!("suspended");
    suspended["suspendReason"] = json!("violation");
    set(suspended.clone()).await?;
    for p in ["instances/I/upgrade-quote","instances/I/upgrade"] {
        f.call("user",p,change.clone(),409).await?;
    }
    set(base.clone()).await?;
    let quote = f.call("user","instances/I/upgrade-quote",change.clone(),200).await?;
    assert_eq!(quote["creditFen"],0);
    assert_eq!(quote["creditCapped"],true);
    q("UPDATE offers SET body=JSON_SET(body,'$.value',10000,'$.renewValue',10000) WHERE id='high'").execute(db).await?;
    q("INSERT INTO orders(id,uid,label,kind,state,total,captured,items,created,expires,paid)
        VALUES('Bpaid',?,'fixture','新购','已支付',7500,7500,'[{}]',0,0,1)").bind(&f.user).execute(db).await?;
    q("INSERT INTO invoices(order_id,total,applied) VALUES('Bpaid',7500,7500)").execute(db).await?;
    q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,instance_id,updated,due)
        VALUES('job','Bpaid',?,1,7500,0,'done','','{}','','I',0,0)").bind(&f.user).execute(db).await?;
    let quote = f.call("user","instances/I/upgrade-quote",change.clone(),200).await?;
    assert_eq!(quote["creditFen"],7500);
    assert_eq!(quote["creditCapped"],true);
    let refund = json!({"orderId":"Bpaid","reason":"fixture","amountFen":1000,"password":f.password,"approveNow":true});
    f.call("admin","admin/refunds",refund.clone(),200).await?;
    let request = f.call("user","orders/Bpaid/refund-request",json!({"amountFen":100,"reason":"fixture"}),200).await?;
    let review = format!("admin/refunds/{}/review",st(&request,"id"));
    let approve = json!({"password":f.password,"action":"approve"});
    let line = f.call("user","instances/I/upgrade",change,200).await?;
    assert_eq!(line["creditFen"],6500);
    let resolve = format!("admin/upgrades/{}/resolve",st(&line,"orderId"));
    let done = json!({"password":f.password,"decision":"complete"});
    set(suspended).await?;
    f.call("admin",&resolve,done.clone(),409).await?;
    f.call("admin","admin/refunds",refund.clone(),409).await?;
    f.call("admin",&review,approve.clone(),409).await?;
    set(base.clone()).await?;
    // Simulate a legacy uncapped pending order, then race its completion with refund approval.
    q("UPDATE orders SET items=JSON_SET(items,'$[0].deltaFen',-9000) WHERE id=?")
        .bind(st(&line,"orderId")).execute(db).await?;
    let (a,b) = tokio::time::timeout(std::time::Duration::from_secs(12),async {
        tokio::join!(f.req("admin",&resolve,done).send(),f.req("admin",&review,approve).send())
    }).await?;
    assert_eq!(a?.status(),200);
    let status = b?.status().as_u16();
    assert!(matches!(status,422|409),"refund response {status}");
    assert_eq!(scalar::<_,i64>("SELECT balance FROM wallets WHERE uid=?").bind(&f.user).fetch_one(db).await?,107500);
    f.call("admin","admin/refunds",refund,422).await?;
    let up = f.call("user","instances/I/upgrade",json!({"targetOfferId":"high"}),200).await?;
    assert!(num(&up,"payableFen")>0);
    let mut expired = base.clone();
    expired["expires"] = json!(now()-1);
    expired["offerId"] = json!("low");
    set(expired).await?;
    f.call("admin",&format!("admin/upgrades/{}/resolve",st(&up,"orderId")),
        json!({"password":f.password,"decision":"reject"}),200).await?;
    assert_eq!(scalar::<_,i64>("SELECT balance FROM wallets WHERE uid=?").bind(&f.user).fetch_one(db).await?,107500);

    let mut market = base;
    market["merchant"] = json!("rainyun");
    market["status"] = json!("运行中");
    market["externalId"] = json!("external");
    set(market).await?;
    exchange::save_settings(&f.server,&f.admin,&json!({"allowedProviders":["rainyun"],"requireReview":false})).await?;
    let listing = f.call("user","exchange",json!({"instanceId":"I","ask":500,"confirmed":true}),200).await?;
    let lid = st(&listing,"id");
    let mut stale = db.begin().await?;
    q("SELECT uid FROM customer_restrictions WHERE uid=?").bind(&f.user).fetch_optional(&mut *stale).await?;
    site_ops::admin_save_restriction(&f.server,&f.admin,&f.user,
        &json!({"blockExchange":true,"blockOrder":true,"blockWithdraw":true})).await?;
    for action in ["order","withdraw","exchange"] {
        let err = site_ops::restriction_in_tx(&mut stale,&f.user,action).await.unwrap_err();
        assert_eq!(err.downcast_ref::<Fault>().unwrap().0,403);
    }
    stale.rollback().await?;
    for (who,act) in [("user","reprice"),("other","buy")] {
        let out = f.call(who,&format!("exchange/{lid}/{act}"),json!({"ask":600,"confirmed":true}),403).await?;
        assert_eq!(out["code"],"CUSTOMER_RESTRICTED");
    }
    q("UPDATE exchange_items SET state='review' WHERE id=?").bind(lid).execute(db).await?;
    let out = f.call("admin",&format!("admin/exchange/{lid}/approve"),
        json!({"password":f.password,"confirmed":true}),403).await?;
    assert_eq!(out["code"],"CUSTOMER_RESTRICTED");
    f.call("user",&format!("exchange/{lid}/withdraw"),json!({}),200).await?;

    let imp = f.call("admin",&format!("admin/customers/{}/impersonate",f.user),
        json!({"password":f.password,"reason":"fixture"}),200).await?;
    q("INSERT INTO session_meta(session_id,uid,last_seen,created) VALUES(?,?,0,0)")
        .bind(hash("admin")).bind(&f.admin).execute(db).await?;
    for table in ["agency_profiles","account_numbers"] {
        q(&format!("DELETE FROM {table} WHERE uid=?")).bind(&f.user).execute(db).await?;
    }
    for p in ["console","promotion"] {
        expect(f.req("admin",p,V::Null).header("x-impersonation-token",st(&imp,"token")),200).await?;
    }
    for table in ["agency_profiles","account_numbers"] {
        assert_eq!(scalar::<_,i64>(&format!("SELECT COUNT(*) FROM {table} WHERE uid=?"))
            .bind(&f.user).fetch_one(db).await?,0);
    }
    assert_eq!(scalar::<_,i64>("SELECT last_seen FROM session_meta WHERE session_id=?")
        .bind(hash("admin")).fetch_one(db).await?,0);
    q("UPDATE agreement_versions SET active=0 WHERE kind='tos'").execute(db).await?;
    let (cookie,proof) = challenge::fixture_proof(db,"auth/register").await?;
    let out = f.call(&format!("guest; {cookie}"),"auth/register",
        json!({"password":f.password,"email":"missing@example.test","emailCode":f.register_pin("missing@example.test").await?,"challenge":proof,"acceptedAgreementIds":["agr_privacy_v1"]}),503).await?;
    assert_eq!(out["code"],"AGREEMENT_CONFIG_MISSING");
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM users WHERE email='missing@example.test'").fetch_one(db).await?,0);
    for (method,size,blocked) in [(Method::GET,65536,false),(Method::GET,65537,true),
        (Method::POST,65537,false),(Method::POST,3*1024*1024+1,true)] {
        let r = f.client.request(method,format!("{}/tickets/T/attachments",f.base))
            .body(vec![b' ';size]).send().await?;
        assert_eq!(r.status()==413,blocked);
    }
    let mut tx = db.begin().await?;
    save(&mut tx,"site.settings",&json!({"maintenanceMode":true})).await?;
    tx.commit().await?;
    for p in ["orders","open/orders","supply/orders","instances/I/upgrade","instances/I/renew",
        "open/instances/I/renew","instances/I/traffic","exchange/E/buy","exchange/E/push/accept"] {
        f.call("user",p,json!({}),503).await?;
    }
    q("INSERT INTO orders(id,uid,label,kind,state,total,items,created,expires)
        VALUES('Bopen',?,'fixture','新购','待支付',1000,?,0,?)").bind(&f.user)
        .bind(json!([{"offerId":"low","_pid":"low","_merchant":"fixture","quantity":1}]).to_string())
        .bind(now()+60000).execute(db).await?;
    q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,updated,due)
        VALUES('unpaid','Bopen',?,1,1000,990,'unpaid','','{}','{}',0,0)").bind(&f.user).execute(db).await?;
    // Maintenance alone permits an existing order. A legacy Public grant without
    // item/channel scope must still fail closed outside the synthetic driver.
    let synthetic=cfg!(feature="lab");
    let result=f.call("user","orders/Bopen/pay",json!({}),if synthetic {202}else{403}).await?;
    if !synthetic {assert_eq!(result["code"],"NOT_OPEN");}
    assert_eq!(scalar::<_,i64>("SELECT held FROM orders WHERE id='Bopen'").fetch_one(db).await?,if synthetic {1000}else{0});
    Ok(())
}

#[tokio::test]
#[ignore = "fresh rustidc_test_* MySQL database required"]
async fn avatar_contract_mysql() -> Result<()> {
    let f = Fixture::new().await?;
    let db = &f.server.db;
    assert_eq!(MIGRATIONS.len(), 24);
    let ids: Vec<String> = scalar("SELECT id FROM agreement_versions WHERE active=1")
        .fetch_all(db).await?;
    let (cookie, proof) = challenge::fixture_proof(db, "auth/register").await?;
    let registered = f.call(&format!("guest; {cookie}"), "auth/register",
        json!({"email":"123456@qq.com","emailCode":f.register_pin("123456@qq.com").await?,"password":f.password,"acceptedAgreementIds":ids,"challenge":proof}),200).await?;
    let uid = st(&registered,"id");
    let preset = num(&registered["avatar"],"presetId");
    assert!((1..=10).contains(&preset));
    assert_eq!(registered["avatar"],json!({"kind":"qq","hasCustom":false,"presetId":preset,"url":"https://q1.qlogo.cn/g?b=qq&nk=123456&s=100"}));
    let mut t = db.begin().await?;
    avatars::assign_in_tx(&mut t, uid, "other@example.test").await?;
    promotion::ensure_profile_in_tx(&mut t, uid).await?;
    q("INSERT INTO commission_entries(id,event_key,beneficiary_uid,buyer_uid,order_id,kind,amount_fen,status,created)
        VALUES('e','e',?,?,'sale','sale',100,'settled',?)")
        .bind(uid).bind(&f.user).bind(now()).execute(&mut *t).await?;
    t.commit().await?;
    for _ in 0..3 {
        assert_eq!(avatars::for_user(db,uid,"",true).await?,registered["avatar"]);
    }
    let board = f.call("user","promotion/leaderboard",V::Null,200).await?;
    assert_eq!(board["items"][0]["avatarPreset"],preset);
    assert!(board["items"][0].get("avatar").is_none());
    for secret in ["123456","nk=","qlogo.cn","qq_number"] {
        assert!(!board.to_string().contains(secret));
    }
    let list = f.call("admin","admin/customers",json!({"query":"123456@qq.com"}),200).await?;
    assert_eq!(list["rows"][0]["avatar"],registered["avatar"]);
    let detail = f.call("admin","admin/customers/detail",json!({"id":uid,"origin":"current"}),200).await?;
    assert_eq!(detail["avatar"],registered["avatar"]);
    let original = f.call("user","auth/state",V::Null,200).await?["user"]["avatar"].clone();
    assert_eq!(original["kind"],"svg");
    for (email,kind,number) in [("987654@qq.com","qq","987654"),("plain@example.test","svg","")] {
        let mut t = db.begin().await?;
        q("UPDATE users SET email=? WHERE id=?").bind(email).bind(&f.user).execute(&mut *t).await?;
        avatars::sync_email_in_tx(&mut t,&f.user,email).await?;
        t.commit().await?;
        let a = f.call("user","console",V::Null,200).await?["avatar"].clone();
        assert_eq!(a["presetId"],original["presetId"]);
        assert_eq!(a["kind"],kind);
        assert_eq!(a["url"],if number.is_empty() {""} else {"https://q1.qlogo.cn/g?b=qq&nk=987654&s=100"});
        assert_eq!(scalar::<_,String>("SELECT qq_number FROM user_avatars WHERE uid=?")
            .bind(&f.user).fetch_one(db).await?,number);
        let profile = f.call("user","promotion",V::Null,200).await?["profile"].clone();
        assert_eq!(profile["avatar"],a);
        assert_eq!(profile["avatarPreset"],a["presetId"]);
    }
    use base64::{engine::general_purpose::STANDARD, Engine};
    let delete = || f.client.delete(format!("{}/me/avatar", f.base))
        .header("cookie","rustidc_session=user").header("x-rustidc","1")
        .header("idempotency-key",id("")).json(&json!({}));
    for data in [STANDARD.encode("<svg/>"),STANDARD.encode("<html>"),STANDARD.encode("GIF89a"),
        STANDARD.encode([b"\xff\xd8\xff".as_slice(), &vec![0;524286]].concat())] {
        let rejected = f.call("user","me/avatar",json!({"mime":"image/png","dataBase64":data}),400).await?;
        assert_eq!(rejected["code"],"AVATAR_INVALID_FORMAT");
    }
    let mut uploaded = V::Null;
    for (mime,data) in [
        ("image/png","iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mNgYGAAAAAEAAHI6uv5AAAAAElFTkSuQmCC"),
        ("image/jpeg","/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAABAAEDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAj/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFAEBAAAAAAAAAAAAAAAAAAAAAP/EABQRAQAAAAAAAAAAAAAAAAAAAAD/2gAMAwEAAhEDEQA/AJ/AB//Z"),
        ("image/webp","UklGRiQAAABXRUJQVlA4IBgAAAAwAQCdASoBAAEAAUAmJaQAA3AA/v02aAA=")] {
        let payload = if mime=="image/png" { format!("data:image/png;base64,{data}") } else {data.to_owned()};
        uploaded = f.call("user","me/avatar",json!({"mime":"image/png","dataBase64":payload}),200).await?["avatar"].clone();
        assert_eq!(uploaded["kind"],"custom");
        assert_eq!(uploaded["hasCustom"],true);
        assert_eq!(uploaded["presetId"],original["presetId"]);
        let url = format!("avatars/{}?v={}",f.user,hash(STANDARD.decode(data)?));
        assert_eq!(uploaded["url"],format!("/api/v1/{url}"));
        let res = f.req("",&url,V::Null).send().await?;
        assert_eq!(res.status(),200);
        for (key,value) in [("content-type",mime),("x-content-type-options","nosniff"),
            ("content-security-policy","default-src 'none'; sandbox"),("cache-control","public, max-age=31536000, immutable")] {
            assert_eq!(res.headers()[key],value);
        }
        assert_eq!(res.bytes().await?.as_ref(),STANDARD.decode(data)?);
        if mime=="image/png" {
            assert_eq!(expect(delete(),200).await?["avatar"],original);
            assert_eq!(f.req("",&url,V::Null).send().await?.status(),404);
        }
    }
    let unversioned = f.req("",&format!("avatars/{}?v=wrong",f.user),V::Null).send().await?;
    assert_eq!(unversioned.headers()["cache-control"],"private, max-age=300");
    let mut t = db.begin().await?;
    q("UPDATE users SET email='876543@qq.com' WHERE id=?").bind(&f.user).execute(&mut *t).await?;
    avatars::sync_email_in_tx(&mut t,&f.user,"876543@qq.com").await?;
    q("INSERT INTO commission_entries(id,event_key,beneficiary_uid,buyer_uid,order_id,kind,amount_fen,status,created)
        VALUES('e2','e2',?,?,'sale2','sale',200,'settled',?)")
        .bind(&f.user).bind(uid).bind(now()).execute(&mut *t).await?;
    t.commit().await?;
    assert_eq!(f.call("user","console",V::Null,200).await?["avatar"],uploaded);
    let public = f.call("other","promotion/leaderboard",V::Null,200).await?;
    assert_eq!(public["items"][0]["customAvatarUrl"],uploaded["url"]);
    assert!(!public.to_string().contains("nk="));
    let restored = expect(delete(),200).await?["avatar"].clone();
    assert_eq!(restored["kind"],"qq");
    assert_eq!(restored["url"],"https://q1.qlogo.cn/g?b=qq&nk=876543&s=100");
    assert_eq!(restored["presetId"],original["presetId"]);
    assert_eq!(restored["hasCustom"],false);
    assert_eq!(f.req("user","me/avatar",json!({"dataBase64":"x".repeat(1048576)})).send().await?.status(),413);
    assert_eq!(f.req("user","me/password",json!({"data":"x".repeat(65536)})).send().await?.status(),413);
    let imp = f.call("admin",&format!("admin/customers/{}/impersonate",f.user),
        json!({"password":f.password,"reason":"fixture"}),200).await?;
    for req in [delete(),f.req("admin","me/avatar",json!({}))] {
        let denied = expect(req.header("x-impersonation-token",st(&imp,"token")),403).await?;
        assert_eq!(denied["code"],"IMPERSONATION_READ_ONLY");
    }
    for table in ["agency_profiles","account_numbers","user_avatars"] {
        q(&format!("DELETE FROM {table} WHERE uid=?")).bind(&f.user).execute(db).await?;
    }
    let expected = avatars::fallback(&f.user,"876543@qq.com");
    // Make every pooled connection reject writes, including updates to existing rows.
    let mut connections = Vec::new();
    for _ in 0..db.options().get_max_connections() {
        let mut conn = db.acquire().await?;
        q("SET SESSION TRANSACTION READ ONLY").execute(&mut *conn).await?;
        connections.push(conn);
    }
    drop(connections);
    for path in ["console","promotion"] {
        let res = f.req("admin",path,V::Null).header("x-impersonation-token",st(&imp,"token")).send().await?;
        assert_eq!(res.status(),200);
        assert!(res.headers()["content-security-policy"].to_str()?.split("; ")
            .any(|d| d == "img-src 'self' data: https://q1.qlogo.cn"));
        let body = res.json::<V>().await?;
        let value = if path=="promotion" { &body["profile"] } else { &body };
        assert_eq!(value["avatar"],expected);
    }
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM user_avatars WHERE uid=?").bind(&f.user).fetch_one(db).await?,0);
    Ok(())
}

impl Fixture {
    async fn send_pin(&self, mail: &str, action: &str, status: u16) -> Result<V> {
        let (cookie, proof) = challenge::fixture_proof(&self.server.db, &format!("auth/{action}-code")).await?;
        self.call(&format!("guest; {cookie}"), &format!("auth/{action}/email-code"),
            json!({"email":mail,"challenge":proof}), status).await
    }

    async fn register_pin(&self, mail: &str) -> Result<String> {
        let reply = self.send_pin(mail, "register", 200).await?;
        assert_eq!(reply["expiresSeconds"], 600);
        assert_eq!(reply["cooldownSeconds"], 60);
        Ok(mailer::TEST_MAIL.lock().unwrap().remove(mail).unwrap())
    }
}

#[tokio::test]
#[ignore = "fresh rustidc_test_* MySQL database required"]
async fn email_auth_mysql() -> Result<()> {
    let f = Fixture::new().await?;
    let db = &f.server.db;
    for path in ["public/site","admin/site"] {
        let site = f.call("admin",path,V::Null,200).await?;
        assert_eq!(site["requireEmailVerifyOnRegister"],true);
        assert_eq!(site["emailCodeLoginEnabled"],true);
    }
    let ids: Vec<String> = scalar("SELECT id FROM agreement_versions WHERE active=1").fetch_all(db).await?;
    let mail = "signup@example.test";
    let mut data = json!({"email":mail,"password":f.password,"acceptedAgreementIds":ids});
    let missing = f.call("guest","auth/register",data.clone(),400).await?;
    assert_eq!(missing["code"],"EMAIL_CODE_REQUIRED");
    f.call("guest","auth/register/email-code",json!({"email":"no-proof@example.test"}),422).await?;
    f.send_pin("fail@example.test","register",503).await?;
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM password_resets WHERE email='fail@example.test'").fetch_one(db).await?,0);
    let pin = f.register_pin(mail).await?;
    f.send_pin(mail,"register",429).await?;
    data["emailCode"] = json!(if pin == "000000" { "000001" } else { "000000" });
    for _ in 0..5 {
        f.call("guest","auth/register",data.clone(),400).await?;
    }
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM password_resets WHERE email=? AND attempts=5 AND used_at IS NOT NULL")
        .bind(mail).fetch_one(db).await?,1);
    data["emailCode"] = json!(pin);
    f.call("guest","auth/register",data.clone(),400).await?;
    q("UPDATE password_resets SET created=created-61000 WHERE email=?").bind(mail).execute(db).await?;
    data["emailCode"] = json!(f.register_pin(mail).await?);
    let registered = f.call("guest","auth/register",data.clone(),200).await?;
    let uid = st(&registered,"id");
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM user_security WHERE uid=? AND email_verified_at IS NOT NULL AND password_changed_at IS NOT NULL")
        .bind(uid).fetch_one(db).await?,1);
    f.call("guest","auth/register",data.clone(),400).await?;
    assert_eq!(f.send_pin(mail,"register",409).await?["code"],"EMAIL_EXISTS");

    q("UPDATE user_security SET email_verified_at=NULL WHERE uid=?").bind(uid).execute(db).await?;
    let generic = f.send_pin(mail,"login",200).await?;
    assert_eq!(generic,f.send_pin(mail,"login",200).await?);
    let code = tokio::time::timeout(std::time::Duration::from_secs(2),async {
        loop {
            if let Some(code) = mailer::TEST_MAIL.lock().unwrap().remove(mail) { break code; }
            tokio::task::yield_now().await;
        }
    }).await?;
    let login = json!({"email":mail,"code":code});
    let res = f.req("guest","auth/login/email",login.clone()).send().await?;
    assert_eq!(res.status(),200);
    let cookie = res.headers()[header::SET_COOKIE].to_str()?.split(';').next().unwrap()
        .strip_prefix("rustidc_session=").unwrap().to_owned();
    assert_eq!(res.json::<V>().await?,registered);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM session_meta m JOIN sessions s ON s.token=m.session_id
        JOIN user_security u ON u.uid=m.uid WHERE m.session_id=? AND m.uid=? AND u.email_verified_at IS NOT NULL")
        .bind(hash(cookie)).bind(uid).fetch_one(db).await?,1);
    f.call("guest","auth/login/email",login,400).await?;
    q("INSERT INTO customer_restrictions(uid,block_login,updated) VALUES(?,1,?)")
        .bind(&f.user).bind(now()).execute(db).await?;
    q("INSERT INTO customer_profiles(customer_key,uid,disabled) SELECT id,id,1 FROM users WHERE email='other@example.test'")
        .execute(db).await?;
    for address in ["admin@example.test","user@example.test","other@example.test","nobody@example.test"] {
        assert_eq!(generic,f.send_pin(address,"login",200).await?);
        assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM password_resets WHERE email=? AND purpose='login'")
            .bind(address).fetch_one(db).await?,0);
        // Even a previously valid code must fail after promotion or a login block.
        q("INSERT INTO password_resets(id,uid,email,purpose,code_hash,expires_at,created)
            SELECT ?,id,email,'login',SHA2(CONCAT('login:',id,':123456'),256),?,? FROM users WHERE email=?")
            .bind(id("P")).bind(now()+600000).bind(now()).bind(address).execute(db).await?;
        let denied = f.call("guest","auth/login/email",json!({"email":address,"code":"123456"}),400).await?;
        assert_eq!(denied["code"],"CODE_INVALID");
    }
    let settings = json!({"requireEmailVerifyOnRegister":false,"emailCodeLoginEnabled":false});
    expect(f.client.put(format!("{}/admin/site",f.base)).header("cookie","rustidc_session=admin")
        .header("x-rustidc","1").header("idempotency-key",id("")).json(&settings),200).await?;
    assert_eq!(f.call("guest","public/site",V::Null,200).await?["requireEmailVerifyOnRegister"],false);
    f.call("guest","auth/login/email-code",json!({"email":mail}),403).await?;
    f.call("guest","auth/login/email",json!({"email":mail,"code":"123456"}),403).await?;
    let mut legacy = json!({"email":"legacy@example.test","password":f.password,"acceptedAgreementIds":ids});
    f.call("guest","auth/register",legacy.clone(),422).await?;
    let (cookie,proof) = challenge::fixture_proof(db,"auth/register").await?;
    legacy["challenge"] = proof;
    f.call(&format!("guest; {cookie}"),"auth/register",legacy,200).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "fresh rustidc_test_* MySQL database and isolated developer.key required"]
async fn developer_reveal_mysql() -> Result<()> {
    let f=Fixture::new().await?;
    let db=&f.server.db;
    let mail="user@example.test";
    let send=json!({"action":"sendCode","email":"other@example.test"});
    let issue=json!({"action":"issue","password":f.password,"power":true});
    let reveal=|code:&str|json!({"action":"reveal","code":code});
    let next_pin=||async {
        q("UPDATE password_resets SET created=created-61000 WHERE uid=? AND purpose='developer_reveal'")
            .bind(&f.user).execute(db).await?;
        let sent=f.call("user","developer",send.clone(),200).await?;
        assert_eq!(sent,json!({"retryAfter":60}));
        Ok::<String,anyhow::Error>(mailer::TEST_MAIL.lock().unwrap().remove(mail).unwrap())
    };
    let legacy=format!("by_{}{}",id(""),id(""));
    q("INSERT INTO developer_keys VALUES(?,?,?,0,0,?,NULL)").bind(&f.user).bind(hash(&legacy))
        .bind(&legacy[61..]).bind(now()).execute(db).await?;
    let info=f.call("user","developer",V::Null,200).await?;
    assert_eq!(info["recoverable"],false);
    assert_eq!(info["emailHint"],"u***@example.test");
    q("INSERT INTO admin_mfa(uid,secret_b32,enabled,recovery_hashes,updated) VALUES(?,'JBSWY3DPEHPK3PXP',1,'[]',0)")
        .bind(&f.admin).execute(db).await?;
    assert_eq!(f.call("admin","developer",issue.clone(),401).await?["code"],"MFA_REQUIRED");
    assert_eq!(f.call("user","developer",send.clone(),409).await?["code"],"KEY_LEGACY");
    expect(f.req("guest","open/wallet",V::Null).bearer_auth(&legacy),200).await?;
    f.call("user","developer",json!({"action":"issue","password":"wrong"}),403).await?;
    let issued=f.call("user","developer",issue.clone(),200).await?;
    let token=st(&issued,"token");
    assert_eq!(token.len(),67);
    let sealed:Vec<u8>=scalar("SELECT sealed FROM developer_vault WHERE uid=?").bind(&f.user).fetch_one(db).await?;
    assert!(!sealed.windows(token.len()).any(|w|w==token.as_bytes()));
    let info=f.call("user","developer",V::Null,200).await?;
    assert!(info["recoverable"]==true && info["power"]==1 && !info.to_string().contains(token));
    expect(f.req("guest","open/wallet",V::Null).bearer_auth(&legacy),401).await?;
    expect(f.req("admin","developer",send.clone()).header("x-impersonation-token","blocked"),403).await?;
    let pin=next_pin().await?;
    f.call("user","developer",send.clone(),429).await?;
    f.call("user","auth/login/email",json!({"email":mail,"code":pin}),400).await?;
    f.call("user","me/email-verify/confirm",json!({"code":pin}),400).await?;
    let a=f.req("user","developer",reveal(&pin));
    let b=f.req("user","developer",reveal(&pin));
    let (a,b)=tokio::try_join!(a.send(),b.send())?;
    let (ok,denied)=if a.status().is_success(){(a,b)}else{(b,a)};
    assert_eq!(ok.status().as_u16(),200);
    assert_eq!(denied.status().as_u16(),400);
    for resp in [&ok,&denied] {
        assert!(resp.headers()["cache-control"].to_str()?.contains("no-store"));
    }
    assert!(st(&ok.json::<V>().await?,"token")==token);
    f.call("user","developer",reveal(&pin),400).await?;
    let pin=next_pin().await?;
    let wrong=if pin=="000000" {"000001"} else {"000000"};
    for _ in 0..5 {f.call("user","developer",reveal(wrong),400).await?;}
    f.call("user","developer",reveal(&pin),400).await?;
    let pin=next_pin().await?;
    q("UPDATE password_resets SET expires_at=0 WHERE uid=? AND purpose='developer_reveal'")
        .bind(&f.user).execute(db).await?;
    f.call("user","developer",reveal(&pin),400).await?;
    let pin=next_pin().await?;
    f.call("user","developer",issue,200).await?;
    f.call("user","developer",reveal(&pin),400).await?;
    let pin=next_pin().await?;
    f.call("user","developer",json!({"action":"revoke","password":f.password}),200).await?;
    f.call("user","developer",reveal(&pin),422).await?;
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM developer_vault WHERE uid=?").bind(&f.user).fetch_one(db).await?,0);
    q("UPDATE users SET email='fail@example.test' WHERE email='other@example.test'").execute(db).await?;
    f.call("other","developer",json!({"action":"issue","password":f.password}),200).await?;
    f.call("other","developer",send.clone(),502).await?;
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM password_resets WHERE email='fail@example.test'
        AND purpose='developer_reveal' AND code_hash<>''").fetch_one(db).await?,0);
    Ok(())
}

#[tokio::test]
#[ignore = "fresh rustidc_test_* MySQL database required"]
async fn enterprise_blocks_personal_mysql() -> Result<()> {
    let f=Fixture::new().await?;
    let db=&f.server.db;
    q("INSERT INTO enterprise_kyc(id,uid,company_name,credit_code,legal_person,status,created,updated)
       VALUES('fixture',?,'测试企业','fixture','测试','approved',0,0)")
        .bind(&f.user).execute(db).await?;
    let result=f.call("user","identity/start",
        json!({"realName":"测试","idCard":"000000200001010005","consent":true}),409).await?;
    assert_eq!(result["code"],"KYC_APPROVED");
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM identity_attempts WHERE uid=?").bind(&f.user).fetch_one(db).await?,0);
    Ok(())
}

#[tokio::test]
#[ignore="fresh rustidc_test_* MySQL database and isolated config required"]
async fn connections_mysql()->Result<()>{
    let f=Fixture::new().await?;
    let db=&f.server.db;
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    connections::MOCK.set(listener.local_addr()?).unwrap();
    static LEGACY:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering::SeqCst;
    let mock=Router::new().fallback(|uri:Uri| async move {
        let data=match uri.path(){
            "/zjmf_api_login"=>return Json(json!({"status":200,"jwt":id("mock")})).into_response(),
            "/cart/get_shop_data"=>json!({"currency":{"code":"CNY"},"cart_products":[]}),
            "/cart/check_page"=>json!({"user_login":true,"user_info":{"id":17,"credit":"80.00"}}),
            "/host/renewpage" if !LEGACY.load(SeqCst)=>json!({"currency":{"code":"CNY"},"host":{"id":7,"productid":7,"uid":17},"cycle":[{"id":2,"price":"12.00","billingcycle":"monthly"}]}),
            "/cart/all"=>json!({"count":1,"products":[{"name":"Cloud","products":[{"name":"VM","type":"dcimcloud","id":7}]}]}),
            "/cart/get_product_config"=>json!({"products":{"id":7,"name":"VM","type":"dcimcloud","hidden":0,"retired":0,"prorata_billing":0,"stock_control":0,"allow_qty":0},
                "customfields":[],"advanced":[],"product_pricings":[{"code":"CNY","currency":1,"relid":7,"monthly":"10.00"}],
                "config_links":[1],"config_groups":[{"id":1,"options":[{"id":2,"option_name":"area|Region","linkage_pid":0,"linkage_top_pid":0,"linkage_level":0,"hidden":0,"option_type":6,
                    "sub":[{"id":3,"config_id":2,"linkage_pid":0,"linkage_top_pid":0,"linkage_level":0,"hidden":0,"option_name":"HK"}]}]}]}),
            "/cart/get_total"=>return Json(json!({"status":200,"currency":{"code":"CNY","id":1},"products":{"billingcycle":"monthly","product_name":"VM","stock_control":0,
                "child":[{"option_name":"Region","suboption_name":"HK"}],"signal_price":"10","signal_setupfee":"0","sale_total":"10","setupfee_total":"0","sale_setupfee_total":"0","total":"10"}})).into_response(),
            _=>return StatusCode::NOT_FOUND.into_response()
        };
        Json(json!({"status":200,"data":data})).into_response()
    });
    tokio::spawn(async move{axum::serve(listener,mock).await.unwrap()});
    let key=id("K");
    let base="admin/providers/connections";
    let create=format!("{base}/create");
    let mut body=json!({"name":"A","driver":"mofang","origin":"https://a.invalid","owner":"17","login":id("L"),"apiKey":key});
    f.call("audit",&create,body.clone(),403).await?;
    f.call("admin",&create,body.clone(),403).await?;
    body["password"]=json!(f.password);
    f.call("admin",&create,body.clone(),422).await?;
    body["upstreamMinRateBps"]=json!(9000);
    body["owner"]=json!("18");
    f.call("admin",&create,body.clone(),422).await?;
    let mut keys=vec![];
    let mut lines=vec![];
    for name in ["a","b"]{
        body["owner"]=json!(if name=="a"{""}else{"17"});
        LEGACY.store(name=="b",SeqCst);
        body["origin"]=json!(format!("https://{name}.invalid"));
        body["lossConsent"]=V::Null;
        let risk=f.call("admin",&create,body.clone(),409).await?;
        assert_eq!(risk["code"],"LOSS_RISK_CONFIRM_REQUIRED");
        body["lossConsent"]=json!({"acknowledged":true,"snapshotHash":risk["details"]["snapshotHash"]});
        let response=f.call("admin",&create,body.clone(),200).await?;
        assert!(!response.to_string().contains(&key));
        let k=field(&response,"key",32)?.to_owned();
        let data=json!({"connection":k});
        f.call("admin",&format!("{base}/sync"),data.clone(),409).await?;
        for action in ["test","sync"]{f.call("admin",&format!("{base}/{action}"),data.clone(),200).await?;}
        let profiles=rain::profiles(&f.server).await?;
        assert!(!profiles.to_string().contains(&key));
        assert_eq!(profiles[&k]["connection"]["owner"],"17");
        let pid=&profiles[&k]["connection"]["items"][0]["pid"];
        let offer=f.call("admin","admin/offers/import",json!({"connection":k,"pid":pid}),200).await?;
        let mut o=market::fetch(&f.server,st(&offer,"id")).await?;
        assert_eq!(connections::quote(&f.server,&o,&json!({"quantity":1,"period":"monthly","options":{"2":"3"}})).await?,(1000,0));
        let mut tx=db.begin().await?;
        o["mode"]=json!("fixed");o["value"]=json!(500);
        let eval=pricing::offer_in_tx(&mut tx,&o).await?;
        assert!(eval["hasLossRisk"]==true);
        assert!(pricing::enforce_loss_consent(&mut tx,&f.admin,"offer",st(&o,"id"),&k,&eval,&V::Null).await.is_err());
        let line=json!({"_merchant":k,"_pid":pid,"offerId":o["id"],"amount":1500,"quantity":1,"version":1,"period":"monthly"});
        assert!(checkout::supported(&line));
        assert!(gate::reserve(&mut tx,&f.server,"j",&f.user,"b",&line,"web",1000).await.is_err());
        tx.rollback().await?;
        let mut o=market::fetch(&f.server,st(&offer,"id")).await?;
        o["active"]=json!(true);o["value"]=json!(5000);
        let mut tx=db.begin().await?;
        market::store_offer(&mut tx,&mut o,false).await?;
        tx.commit().await?;
        let public=market::offer_rows(&f.server,false,Some(st(&o,"id"))).await?;
        assert_eq!(public[0]["manualFulfilment"],true);
        assert!(public[0]["supplier"].is_null());
        let quoted=f.call("user","quotes",json!({"offerId":o["id"],"name":"test","quantity":1,"period":"monthly","options":{"2":"3"}}),200).await?;
        let order=f.call("user","orders",json!({"quoteId":quoted["quoteId"]}),200).await?;
        let oid=field(&order,"id",40)?;
        f.call("user",&format!("orders/{oid}/pay"),json!({}),202).await?;
        let jid:String=scalar("SELECT id FROM jobs WHERE order_id=? AND state='manual'").bind(oid).fetch_one(db).await?;
        let expires=chrono::Utc::now().checked_add_months(chrono::Months::new(1)).unwrap().timestamp_millis();
        let request=json!({"offerId":o["id"],"name":"test","quantity":1,"period":"monthly","options":{"2":"3"}});
        let disable=|off:bool|q("UPDATE supplier_connections SET enabled=? WHERE id=?").bind(!off).bind(k.clone()).execute(db);
        let release=json!({"password":f.password,"decision":"release","confirmedNoUpstreamCharge":true,"reason":"模拟未扣款退回"});
        if name=="a"{
            let spare=f.call("user","quotes",request.clone(),200).await?;
            let spare=f.call("user","orders",json!({"quoteId":spare["quoteId"]}),200).await?;
            let id=st(&spare,"id");
            f.call("user",&format!("orders/{id}/pay"),json!({}),202).await?;
            let extra:String=scalar("SELECT id FROM jobs WHERE order_id=?").bind(id).fetch_one(db).await?;
            disable(true).await?;
            f.call("admin",&format!("admin/jobs/{extra}/manual"),release.clone(),200).await?;
            assert_eq!(scalar::<_,i64>("SELECT released-total FROM orders WHERE id=?").bind(id).fetch_one(db).await?,0);
        }
        let delivered=f.call("admin",&format!("admin/jobs/{jid}/manual"),json!({"password":f.password,"reference":"7","decision":"deliver",
            "externalId":"7","reason":"模拟交付核对","address":"192.0.2.7","expires":expires}),200).await?;
        assert_eq!(delivered["state"],"done");
        let saved:String=scalar("SELECT external_id FROM instances WHERE source_job=?").bind(&jid).fetch_one(db).await?;
        assert_eq!(saved,connections::scoped(&k,"7"));
        let rid:String=scalar("SELECT id FROM instances WHERE source_job=?").bind(&jid).fetch_one(db).await?;
        let renew=format!("instances/{rid}/renewal-quotes");
        if name=="a"{
            f.call("user",&renew,request.clone(),404).await?;
            disable(false).await?;
        }
        let wallet=||scalar::<_,i64>("SELECT balance FROM wallets WHERE uid=?").bind(&f.user).fetch_one(db);
        let initial=wallet().await?;
        for refund in [true,false]{
            if refund && name!="a"{continue}
            let quoted=f.call("user",&renew,request.clone(),200).await?;
            let amount=num(&quoted,"amount");
            assert_eq!(amount,if name=="a"{1560}else{1300});
            let duplicate=f.call("user",&renew,request.clone(),200).await?;
            let order=f.call("user","orders",json!({"quoteId":quoted["quoteId"]}),200).await?;
            let oid=field(&order,"id",40)?;
            f.call("user","orders",json!({"quoteId":duplicate["quoteId"]}),409).await?;
            f.call("user",&format!("orders/{oid}/offline"),json!({}),409).await?;
            f.call("user",&format!("orders/{oid}/pay"),json!({}),202).await?;
            f.call("user",&format!("orders/{oid}/pay"),json!({}),409).await?;
            let id:String=scalar("SELECT id FROM jobs WHERE order_id=? AND state='manual' AND step='待人工续费'").bind(oid).fetch_one(db).await?;
            let path=format!("admin/jobs/{id}/manual");
            let mut snapshot=parse(scalar("SELECT payload FROM jobs WHERE id=?").bind(&id).fetch_one(db).await?)?;
            let mut tx=db.begin().await?;
            connections::paid_snapshot(&mut tx,&snapshot).await?;
            snapshot["_fulfilment"]["site"]["origin"]=json!("https://other.invalid");
            assert!(connections::paid_snapshot(&mut tx,&snapshot).await.is_err());
            tx.rollback().await?;
            if name=="a"{disable(true).await?;}
            if refund{
                f.call("admin",&path,release.clone(),200).await?;
                assert_eq!(wallet().await?,initial);
                assert_eq!(views::instance(db,&f.user,&rid).await?["expires"],expires);
                disable(false).await?;
                continue
            }
            let due=chrono::DateTime::from_timestamp_millis(expires).unwrap().checked_add_months(chrono::Months::new(1)).unwrap().timestamp_millis();
            let mut proof=json!({"password":f.password,"reference":"8","decision":"deliver","externalId":"7","reason":"模拟续费核对","expires":due});
            if name=="a"{
                proof["externalId"]=json!("9");
                f.call("admin",&path,proof.clone(),409).await?;
                proof["externalId"]=json!("7");proof["expires"]=json!(expires+86400000);
                f.call("admin",&path,proof.clone(),409).await?;
                proof["expires"]=json!(due);
            }
            f.call("admin",&path,proof,200).await?;
            assert_eq!(wallet().await?,initial-amount);
            let host=views::instance(db,&f.user,&rid).await?;
            assert_eq!(host["expires"],due);
            assert_eq!(host["capabilities"],json!(["renew"]));
            assert_eq!(host["auto"],false);
            assert_eq!(host["merchant"],k);
            assert_eq!(host["externalId"],"7");
        }
        if name=="a"{
            let mut host=views::instance(db,&f.user,&rid).await?;
            host["expires"]=json!(now()+86400000);
            q("UPDATE instances SET body=? WHERE id=?").bind(host.to_string()).bind(&rid).execute(db).await?;
            assert_eq!(lifecycle::run_expiry_reminders(&f.server).await?,(1,0));
            assert_eq!(lifecycle::run_expiry_reminders(&f.server).await?,(0,0));
        }
        keys.push(k);lines.push(line);
    }
    assert_ne!(lines[0]["_pid"],lines[1]["_pid"]);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM supplier_refs WHERE remote_id='8' AND kind='invoice'").fetch_one(db).await?,2);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM supplier_refs WHERE remote_id='7'").fetch_one(db).await?,6);
    f.call("admin",&format!("{base}/disable"),json!({"connection":keys[0],"password":f.password}),200).await?;
    let mut t=db.begin().await?;
    assert!(connections::active(&mut t,&keys[0]).await.is_err());
    connections::active(&mut t,&keys[1]).await?;
    assert!(checkout::available(&mut t,&lines[..1],true).await.is_err());
    assert_eq!(lines[0]["_merchant"],keys[0]);
    Ok(())
}
