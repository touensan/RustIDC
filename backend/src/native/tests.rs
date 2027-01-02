use super::*;
fn offer() -> V {
    json!({"name":"Static","active":true,"kind":"static","stock":2,"prices":{"30":0},"requireKyc":false,"maxPerUser":1,"confirmFree":true,"target":"group:lab","cpu":500,"memory":512,"disk":200,"traffic":10,"mbps":5,"inode":4096,"domains":5,"concurrency":8,"renew":"manual","freeDays":17,"expiry":{"remind":7,"window":7,"suspend":0,"isolate":7,"purge":30}})
}
fn capacity() -> V {
    json!({"total":{"cpu_millis":2000,"memory_mib":2048,"disk_bytes":10000000000i64,"mbps":10},"available_mib":1300,"free_gib":8,"accepting":true})
}
fn config() -> V {
    json!({"id":"lab","name":"Example","group":"lab","region":"overseas","source":"192.0.2.1","public":"192.0.2.2","port":18443,"water":20,"enabled":true,"limits":{"ram_floor":128,"disk_floor":1,"psi":50,"swap_pages":256},"rates":{"cpu_millis":800,"memory_mib":150,"disk_bytes":200,"mbps":100}})
}
#[test]
fn product_and_capacity() {
    let o = product(&offer()).unwrap();
    assert!(node::fits(&config(), &capacity(), &V::Null, &o["spec"]));
    assert!(!node::fits(&config(), &capacity(), &o["spec"], &o["spec"]));
    for (k, v) in [
        ("kind", json!("box")),
        ("prices", json!({})),
        ("confirmFree", json!(false)),
        ("stock", json!(0)),
        ("mbps", json!(0)),
    ] {
        let mut f = offer();
        f[k] = v;
        assert!(product(&f).is_err())
    }
    let mut invalid = offer();
    invalid["expiry"]["purge"] = json!(7);
    assert!(product(&invalid).is_err());
}
#[test]
fn kyc_and_node_modes() {
    for (site, product, expected) in [
        (false, false, false),
        (true, false, true),
        (false, true, true),
        (true, true, true),
    ] {
        assert_eq!(
            enterprise_kyc::identity_required(&json!({"requireIdentityBeforeOrder":site}), product),
            expected
        );
    }
    assert!(node::valid_port(443, true));
    assert!(!node::valid_port(443, false));
    for direct in [true, false] {
        assert!(node::valid_port(18443, direct));
        for port in [0, 80, 8080, 19092, 65536] {
            assert!(!node::valid_port(port, direct))
        }
    }
}
struct Mock {
    db: Pool,
    token: String,
    stamp: i64,
    machines: V,
}
impl Mock {
    async fn poll(&mut self, result: V) -> Result<V> {
        self.stamp = (self.stamp + 1).min(now() / 1000 + 12);
        node::heartbeat(&self.db,&self.token,&json!({"node_id":"lab","at":self.stamp,"capacity":capacity(),"machines":self.machines,"result":result})).await
    }
    async fn task(&mut self, op: &str, status: &str) -> Result<()> {
        let task = self.poll(V::Null).await?["task"].take();
        assert_eq!(task["op"], op);
        let receipt = json!({"id":task["id"],"vm":task["vm"],"generation":task["generation"],"status":status,"reason":if status=="failed"{"certificate_invalid"}else{"bogus\nNOT_FOR_STORAGE"}});
        if status == "success" {
            self.machines[task["vm"].to_string()] = json!({"generation":task["generation"],"actual":"running","desired":"running","period":"202701","bytes":123,"gap":false})
        }
        assert_eq!(self.poll(receipt.clone()).await?["ack"], receipt["id"]);
        self.stamp -= 1;
        assert_eq!(self.poll(receipt.clone()).await?["ack"], receipt["id"]);
        Ok(())
    }
}
async fn order(s: &App, uid: &str, q: &V) -> Result<V> {
    sales::write(
        s,
        uid,
        "POST",
        &["orders"],
        &id("K"),
        &json!({"quoteId":q["quoteId"]}),
    )
    .await
}
async fn ask(s: &App, uid: &str, v: V) -> Result<V> {
    sales::write(s, uid, "POST", &["native", "quote"], &id("K"), &v).await
}
#[tokio::test]
#[ignore = "fresh isolated MySQL only"]
async fn native_mysql() -> Result<()> {
    let db = MySqlPoolOptions::new()
        .max_connections(12)
        .connect(&env::var("ISOLATED_TEST_DATABASE_URL")?)
        .await?;
    let name: String = scalar("SELECT DATABASE()").fetch_one(&db).await?;
    anyhow::ensure!(name.starts_with("rustidc_test_"));
    env::set_var("RUSTIDC_HOSTING", "mock");
    migrate(&db).await?;
    migrate(&db).await?;
    let s = Arc::new(Server {
        db: db.clone(),
        up: None,
        mofang: false,
        merchant: "fixture".into(),
        catalog_key: "catalog",
        provider_name: "fixture",
        origin: String::new(),
        limit: 0,
        procurement: Procurement::Closed,
        guest_slots: tokio::sync::Semaphore::new(1),
        hash_slots: tokio::sync::Semaphore::new(2),
        remote_slots: tokio::sync::Semaphore::new(2),
    });
    let mut t = db.begin().await?;
    let uid = auth::create(&mut t, "native@example.test", "Test", "fixture", "user").await?;
    let other = auth::create(&mut t, "second@example.test", "Other", "fixture", "user").await?;
    node::save(&mut t, "system", &config()).await?;
    let ticket = format!("{}{}", id(""), id(""));
    q("UPDATE host_nodes SET enroll_hash=?,deadline=? WHERE id='lab'")
        .bind(hash(&ticket))
        .bind(now() + 60000)
        .execute(&mut *t)
        .await?;
    t.commit().await?;
    let token = node::exchange(&db, &ticket).await?;
    assert!(node::exchange(&db, &ticket).await.is_err());
    let mut m = Mock {
        db: db.clone(),
        token: st(&token, "token").into(),
        stamp: now() / 1000 - 12,
        machines: json!({}),
    };
    m.poll(V::Null).await?;
    let mut t = db.begin().await?;
    let saved = edit(&mut t, "system", "new", &offer()).await?;
    let mut paid = offer();
    paid["prices"]["30"] = json!(300);
    paid["stock"] = json!(1);
    paid["refund"] = json!(true);
    paid["renew"] = json!("auto");
    paid["maxPerUser"] = json!(0);
    let p = edit(&mut t, "system", "new", &paid).await?;
    let mut k = offer();
    k["requireKyc"] = json!(true);
    let kyc = edit(&mut t, "system", "new", &k).await?;
    t.commit().await?;
    let buy = |o: &V| json!({"offerId":o["id"],"period":"30"});
    assert!(order(&s, &uid, &ask(&s, &uid, buy(&kyc)).await?)
        .await
        .is_err());
    let prior_quote = ask(&s, &uid, buy(&saved)).await?;
    let mut observed = capacity();
    observed["address"] =
        json!({"source":"192.0.2.1","public":"192.0.2.2","usable":true,"global":[],"revision":0});
    for step in 0..4 {
        if step == 1 {
            observed["address"]["global"] = json!(["8.8.8.8"]);
        }
        if step == 3 {
            observed["address"]["revision"] = json!(1);
        }
        m.stamp += 1;
        let reply = node::heartbeat(
            &db,
            &m.token,
            &json!({"node_id":"lab","at":m.stamp,"capacity":observed,"machines":{},"result":null}),
        )
        .await?;
        if step == 1 {
            assert!(order(&s, &uid, &prior_quote).await.is_err());
            assert!(ask(&s, &uid, buy(&saved)).await.is_err());
            let mut cfg = config();
            cfg["confirmAddress"] = json!(true);
            let mut t = db.begin().await?;
            assert!(node::save(&mut t, "system", &cfg).await.is_err());
            cfg["capacity"] = parse(
                scalar("SELECT capacity FROM host_nodes WHERE id='lab'")
                    .fetch_one(&mut *t)
                    .await?,
            )?;
            node::save(&mut t, "system", &cfg).await?;
            t.commit().await?;
        }
        if step == 2 {
            assert_eq!(reply["address"]["revision"], 1);
            assert!(ask(&s, &uid, buy(&saved)).await.is_err());
        }
    }
    let a = ask(&s, &uid, buy(&saved)).await?;
    let b = ask(&s, &uid, buy(&saved)).await?;
    let (a, b) = tokio::join!(order(&s, &uid, &a), order(&s, &uid, &b));
    assert_ne!(a.is_ok(), b.is_ok());
    let free = a.or(b)?;
    assert_eq!(free["total"], 0);
    assert_eq!(
        scalar::<_, i64>("SELECT COUNT(*) FROM ledger")
            .fetch_one(&db)
            .await?,
        0
    );
    let a = ask(&s, &uid, buy(&p)).await?;
    let b = ask(&s, &other, buy(&p)).await?;
    let (a, b) = tokio::join!(order(&s, &uid, &a), order(&s, &other, &b));
    assert_ne!(a.is_ok(), b.is_ok());
    let owner = if a.is_ok() { &uid } else { &other };
    let sale = a.or(b)?;
    let pay = ["orders", st(&sale, "id"), "pay"];
    q("UPDATE wallets SET balance=1000 WHERE uid=?")
        .bind(owner)
        .execute(&db)
        .await?;
    assert!(sales::write(&s, owner, "POST", &pay, &id("K"), &json!({}))
        .await
        .is_err());
    assert_eq!(
        scalar::<_, i64>("SELECT balance FROM wallets WHERE uid=?")
            .bind(owner)
            .fetch_one(&db)
            .await?,
        1000
    );
    m.task("create", "success").await?;
    let rid: String = scalar("SELECT id FROM instances WHERE uid=?")
        .bind(&uid)
        .fetch_one(&db)
        .await?;
    assert!(ask(&s, &other, json!({"instanceId":rid})).await.is_err());
    assert!(
        refunds::customer_request(&s, &uid, st(&free, "id"), &json!({"reason":"test"}))
            .await
            .is_err()
    );
    let mut t = db.begin().await?;
    let mut f = offer();
    f["version"] = json!(1);
    f["active"] = json!(false);
    f["freeDays"] = json!(2);
    f["disk"] = json!(900);
    f["traffic"] = json!(40);
    f["prices"]["30"] = json!(799);
    edit(&mut t, "system", st(&saved, "id"), &f).await?;
    t.commit().await?;
    let mine = list(&db, Some(&uid)).await?;
    let instance = &mine["hosts"][0];
    assert_eq!(instance["id"], rid);
    assert_eq!(instance["limits"]["diskBytes"], 200000000);
    assert_eq!(instance["limits"]["trafficBytes"], 10737418240_i64);
    assert_eq!(instance["price"], 0);
    assert!(instance.get("node").is_none());
    assert!(list(&db, Some(&other)).await?["hosts"]
        .as_array()
        .unwrap()
        .is_empty());
    let set_age = |n: i64| {
        let db = db.clone();
        let rid = rid.clone();
        async move {
            let mut i = parse(
                scalar("SELECT body FROM instances WHERE id=?")
                    .bind(&rid)
                    .fetch_one(&db)
                    .await?,
            )?;
            i["expires"] = json!(now() - n * DAY);
            q("UPDATE instances SET body=? WHERE id=?")
                .bind(i.to_string())
                .bind(&rid)
                .execute(&db)
                .await?;
            q("UPDATE host_allocations SET due=0 WHERE id=?")
                .bind(&rid)
                .execute(&db)
                .await?;
            Result::<()>::Ok(())
        }
    };
    hosting::mock_bind(&db, &uid, &rid, "native.example.org").await?;
    tick(&s).await?;
    m.task("configure", "success").await?;
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM hosting_sites WHERE id=? AND state='active' AND generation=acknowledged AND site_id IS NOT NULL").bind(&rid).fetch_one(&db).await?,1);
    set_age(1).await?;
    tick(&s).await?;
    m.task("suspend", "success").await?;
    order(&s, &uid, &ask(&s, &uid, json!({"instanceId":rid})).await?).await?;
    let h = list(&db, Some(&uid)).await?;
    assert!(num(&h["hosts"][0], "expires") > now() + 16 * DAY);
    m.task("resume", "success").await?;
    set_age(31).await?;
    tick(&s).await?;
    m.task("isolate", "success").await?;
    tick(&s).await?;
    assert!(m.poll(V::Null).await?["task"].is_null());
    q("UPDATE host_allocations SET warned=?,due=0 WHERE id=?")
        .bind(now() - 2 * DAY)
        .bind(&rid)
        .execute(&db)
        .await?;
    tick(&s).await?;
    assert!(ask(&s, &uid, json!({"instanceId":rid})).await.is_err());
    let mut t = db.begin().await?;
    action(
        &mut t,
        "system",
        &json!({"id":rid,"op":"cancelCleanup","reason":"test"}),
        true,
    )
    .await?;
    t.commit().await?;
    assert!(m.poll(V::Null).await?["task"].is_null());
    let renewal = ask(&s, &uid, json!({"instanceId":rid})).await?;
    q("UPDATE host_allocations SET warned=?,due=0 WHERE id=?")
        .bind(now() - 2 * DAY)
        .bind(&rid)
        .execute(&db)
        .await?;
    q("UPDATE hosting_sites SET current_task='fixture' WHERE id=?")
        .bind(&rid)
        .execute(&db)
        .await?;
    tick(&s).await?;
    assert!(order(&s, &uid, &renewal).await.is_err());
    q("UPDATE host_allocations SET retire_since=1,due=0 WHERE id=?")
        .bind(&rid)
        .execute(&db)
        .await?;
    tick(&s).await?;
    assert_eq!(
        list(&db, Some(&uid)).await?["hosts"][0]["state"],
        "attention"
    );
    assert!(m.poll(V::Null).await?["task"].is_null());
    q("UPDATE hosting_sites SET current_task='' WHERE id=?")
        .bind(&rid)
        .execute(&db)
        .await?;
    q("UPDATE host_allocations SET due=0 WHERE id=?")
        .bind(&rid)
        .execute(&db)
        .await?;
    tick(&s).await?;
    assert!(m.poll(V::Null).await?["task"].is_null());
    hosting::mock_drain(&db).await?;
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM hosting_sites WHERE id=? AND state='retired' AND site_id IS NULL AND dns_id IS NULL").bind(&rid).fetch_one(&db).await?,1);
    assert_eq!(
        scalar::<_, i64>("SELECT COUNT(*) FROM hosting_domains WHERE host_id=?")
            .bind(&rid)
            .fetch_one(&db)
            .await?,
        0
    );
    q("UPDATE host_allocations SET due=0 WHERE id=?")
        .bind(&rid)
        .execute(&db)
        .await?;
    tick(&s).await?;
    m.task("purge", "success").await?;
    eprintln!("mock CDN binding, acknowledged configuration, expiry, renewal, isolation, retirement, purge OK");
    q("UPDATE host_nodes SET seen=1, stamp=0").execute(&db).await?;
    assert!(sales::write(&s, owner, "POST", &pay, &id("K"), &json!({}))
        .await
        .is_err());
    m.poll(V::Null).await?;
    sales::write(&s, owner, "POST", &pay, &id("K"), &json!({})).await?;
    m.task("create", "success").await?;
    assert_eq!(
        scalar::<_, i64>("SELECT captured FROM orders WHERE id=?")
            .bind(st(&sale, "id"))
            .fetch_one(&db)
            .await?,
        300
    );
    let request =
        refunds::customer_request(&s, owner, st(&sale, "id"), &json!({"reason":"test"})).await?;
    let password = id("P");
    let mut t = db.begin().await?;
    let reviewer = auth::create(
        &mut t,
        "review@example.test",
        "QA",
        &auth::pass(&password)?,
        "admin",
    )
    .await?;
    t.commit().await?;
    let review = json!({"password":password,"action":"approve","adminNote":"test"});
    refunds::admin_review(&s, &reviewer, st(&request, "id"), &review).await?;
    assert!(
        refunds::admin_review(&s, &reviewer, st(&request, "id"), &review)
            .await
            .is_err()
    );
    let balance = || {
        scalar::<_, i64>("SELECT balance FROM wallets WHERE uid=?")
            .bind(owner)
            .fetch_one(&db)
    };
    assert_eq!(balance().await?, 1000);
    let host = list(&db, Some(owner)).await?["hosts"][0]["id"].clone();
    let iid = host.as_str().unwrap();
    let mut i = parse(
        scalar("SELECT body FROM instances WHERE id=?")
            .bind(iid)
            .fetch_one(&db)
            .await?,
    )?;
    i["expires"] = json!(now() - 1000);
    q("UPDATE instances SET body=? WHERE id=?")
        .bind(i.to_string())
        .bind(iid)
        .execute(&db)
        .await?;
    q("UPDATE host_allocations SET due=0 WHERE id=?")
        .bind(iid)
        .execute(&db)
        .await?;
    tick(&s).await?;
    tick(&s).await?;
    assert_eq!(balance().await?, 700);
    assert!(num(&list(&db, Some(owner)).await?["hosts"][0], "expires") > now() + 29 * DAY);
    for status in ["failed", "success"] {
        let mut t = db.begin().await?;
        action(
            &mut t,
            owner,
            &json!({"id":host,"op":"upload","name":"index.html","data":"T0s="}),
            false,
        )
        .await?;
        t.commit().await?;
        m.task("upload", status).await?;
        for audience in [Some(owner.as_str()), None] {
            let value = list(&db, audience).await?;
            let h = value["hosts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|h| h["id"] == host)
                .unwrap();
            if status == "failed" {
                assert!(h["taskReason"]
                    .as_str()
                    .unwrap()
                    .contains(if audience.is_some() {
                        "网站证书"
                    } else {
                        "私钥匹配"
                    }));
            } else {
                assert!(h["taskReason"].is_null());
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    let mut t = db.begin().await?;
    action(
        &mut t,
        owner,
        &json!({"id":host,"op":"upload","name":"index.html","data":"T0s="}),
        false,
    )
    .await?;
    t.commit().await?;
    m.task("upload", "unknown").await?;
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM host_tasks WHERE host_id=? AND reason='unknown' AND state='unknown' AND body='{}'").bind(host.as_str().unwrap()).fetch_one(&db).await?,1);
    assert!(m.poll(V::Null).await?["task"].is_null());
    assert!(sales::write(
        &s,
        owner,
        "POST",
        &["native", "files"],
        &id("K"),
        &json!({"id":host,"op":"rollback"})
    )
    .await
    .is_err());
    let request = json!({"id":"lab","password":password});
    let unused = rotate(&s, &reviewer, &request).await?;
    assert_eq!(unused["command"], "sudo /opt/rustidc-node/install rotate");
    m.poll(V::Null).await?;
    q("UPDATE host_nodes SET deadline=1 WHERE id='lab'")
        .execute(&db)
        .await?;
    assert!(node::exchange(&db, st(&unused, "ticket")).await.is_err());
    m.poll(V::Null).await?;
    let fresh = rotate(&s, &reviewer, &request).await?;
    m.poll(V::Null).await?;
    let replacement = node::exchange(&db, st(&fresh, "ticket")).await?;
    assert!(m.poll(V::Null).await.is_err());
    m.token = st(&replacement, "token").into();
    m.stamp = now() / 1000 - 1;
    m.poll(V::Null).await?;
    let pending = rotate(&s, &reviewer, &request).await?;
    rotate(
        &s,
        &reviewer,
        &json!({"id":"lab","password":password,"revoke":true}),
    )
    .await?;
    assert!(node::exchange(&db, st(&pending, "ticket")).await.is_err());
    assert!(m.poll(V::Null).await.is_err());
    eprintln!("unused/expired code preserves old bearer, consumed code replaces it, revocation invalidates both OK");
    Ok(())
}

#[test]
fn task_reason_is_not_driver_text() {
    for s in [
        "certificate_bad",
        "a\ndisk",
        "disk\r",
        "<b>",
        "证书",
        "",
        &"x".repeat(200),
    ] {
        assert_eq!(node::failure(s).0, "unknown");
    }
    assert_eq!(node::failure("certificate_invalid").0, "certificate");
    assert_ne!(node::failure("capacity").1, node::failure("capacity").2);
}

#[test]
fn address_baseline_nat_drift_and_confirmation() {
    let mut cfg = config();
    cfg["source"] = json!("10.0.0.2");
    let nat = json!({"source":cfg["source"],"public":cfg["public"],"global":[],"usable":true,"revision":0});
    let mut cap = capacity();
    assert!(node::observe(&cap, &V::Null, &cfg, false)
        .unwrap()
        .is_null());
    cap["address"] = node::observe(&cap, &nat, &cfg, false).unwrap();
    assert_eq!(cap["address"]["blocked"], false);
    let mut drift = nat.clone();
    drift["global"] = json!(["8.8.8.8"]);
    cap["address"] = node::observe(&cap, &drift, &cfg, false).unwrap();
    assert_eq!(cap["address"]["blocked"], true);
    assert!(!node::fits(
        &cfg,
        &cap,
        &V::Null,
        &product(&offer()).unwrap()["spec"]
    ));
    assert_eq!(
        node::observe(&cap, &nat, &cfg, false).unwrap()["blocked"],
        true
    );
    drift["revision"] = json!(1);
    cap["address"]["pending"] = drift.clone();
    assert_eq!(
        node::observe(&cap, &drift, &cfg, true).unwrap()["blocked"],
        true
    );
    cap["address"] = node::observe(&cap, &drift, &cfg, false).unwrap();
    assert_eq!(cap["address"]["blocked"], false);
    drift["usable"] = json!(false);
    assert_eq!(
        node::observe(&cap, &drift, &cfg, false).unwrap()["blocked"],
        true
    );
    drift["global"] = json!(["not-ip"]);
    assert!(node::observe(&cap, &drift, &cfg, false).is_err());
}
