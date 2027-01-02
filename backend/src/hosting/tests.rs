use super::*;
use driver::MOCK;

#[test]
fn origin_verification_requires_explicit_readback() {
    for (value, status) in [
        (json!(1), "enabled"),
        (json!(0), "disabled"),
        (json!("1"), "unknown"),
        (json!(true), "unknown"),
        (json!(null), "unknown"),
    ] {
        let data = json!({"proxy_ssl_verify":value});
        assert_eq!(driver::verify_status(&data), status);
    }
    assert_eq!(driver::verify_status(&json!({})), "unknown");
}

#[test]
fn normalization_and_platform_exclusions() {
    for name in [
        "*.test.org",
        "127.0.0.1",
        "a..com",
        "https://www.example.org",
        "a:80.com",
        "-a.example",
    ] {
        assert!(valid(name).is_err())
    }
    assert_eq!(valid("Www.Example.org.").unwrap(), "www.example.org");
    let cfg = json!({"reserved":"example.com","alias_root":"alias.example.net"});
    assert!(network::reserved(&cfg, "www.example.com"));
    assert!(network::reserved(&cfg, "alias.example.net"));
    assert!(!network::reserved(&cfg, "notexample.com"));
    assert_ne!(challenge(), challenge());
    assert!(finding(b"ordinary login form").is_none());
    assert!(finding(b"webassembly stratum+tcp://").is_some());
}

#[test]
fn cdn_requires_public_address_after_activation() {
    assert!(driver::routed_response(404, b"Not found"));
    assert!(driver::routed_response(302, b""));
    assert!(!driver::routed_response(421, b""));
    assert!(!driver::routed_response(503, b""));
    assert!(!driver::routed_response(
        200,
        b"<script src=\"/_guard/html.js?js=slider_html\"></script>"
    ));
    assert_eq!(driver::coverage(11, 15), Coverage::Partial);
    assert_eq!(driver::coverage(2, 4), Coverage::Missing);
    assert_eq!(driver::coverage(1, 1), Coverage::Full);
    assert!(!driver::public_answer(""));
    assert!(!driver::public_answer("edge.example.org."));
    assert!(!driver::public_answer("8.8.8.8\n127.0.0.1"));
    assert!(driver::public_answer("edge.example.org.\n8.8.8.8"));
}

#[tokio::test]
#[ignore = "fresh rustidc_test_* MySQL database required"]
async fn hosting_mysql() -> Result<()> {
    let db = Pool::connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    let name: String = scalar("SELECT DATABASE()").fetch_one(&db).await?;
    anyhow::ensure!(name.starts_with("rustidc_test_"));
    env::set_var("RUSTIDC_HOSTING", "mock");
    migrate(&db).await?;
    migrate(&db).await?;
    let mut t = db.begin().await?;
    let entry = register(
        &mut t,
        "h",
        "owner",
        "192.0.2.1".parse()?,
        18443,
        "mainland",
        2,
    )
    .await?;
    register(
        &mut t,
        "b",
        "other",
        "192.0.2.2".parse()?,
        443,
        "overseas",
        1,
    )
    .await?;
    t.commit().await?;
    assert_eq!(entry.len(), 12);
    assert_eq!(
        scalar::<_, i32>("SELECT origin_port FROM hosting_sites WHERE id='h'")
            .fetch_one(&db)
            .await?,
        18443
    );
    let a = json!({"domain":"a.example.org"});
    let b = json!({"domain":"b.example.org"});
    assert!(write(&db, "other", "h", "add", &a, "other", false)
        .await
        .is_err());
    assert!(write(&db, "owner", "h", "pause", &a, "pause", false)
        .await
        .is_err());
    let (x, y) = tokio::join!(
        write(&db, "owner", "h", "add", &a, "add1", false),
        write(&db, "owner", "h", "add", &a, "add2", false)
    );
    assert_ne!(x.is_ok(), y.is_ok());
    let key = if x.is_ok() { "add1" } else { "add2" };
    write(&db, "owner", "h", "add", &a, key, false).await?;
    assert!(write(&db, "other", "b", "add", &a, "steal", false)
        .await
        .is_err());
    q("UPDATE hosting_domains SET expires=0")
        .execute(&db)
        .await?;
    write(&db, "owner", "h", "verify", &a, "expired", false).await?;
    assert!(write(&db, "owner", "h", "verify", &a, "bad", false)
        .await
        .is_err());
    async fn drain(db: &Pool) -> Result<()> {
        for _ in 0..15 {
            if !step(db).await? {
                return Ok(());
            }
        }
        Err(conflict())
    }
    async fn verify(db: &Pool, entry: &str, v: &V) -> Result<()> {
        let d = st(v, "domain");
        let txt: String = scalar("SELECT challenge FROM hosting_domains WHERE domain=?")
            .bind(d)
            .fetch_one(db)
            .await?;
        MOCK.lock()
            .unwrap()
            .answers
            .insert(d.into(), (txt, format!("{entry}.host.example.com")));
        write(db, "owner", "h", "verify", v, &id("K"), false).await?;
        drain(db).await
    }
    MOCK.lock().unwrap().unreachable = true;
    assert!(verify(&db, &entry, &a).await.is_err());
    let state =
        || scalar::<_, String>("SELECT state FROM hosting_sites WHERE id='h'").fetch_one(&db);
    assert_eq!(state().await?, "syncing");
    MOCK.lock().unwrap().sites.get_mut("1").unwrap().synced = false;
    MOCK.lock().unwrap().unreachable = false;
    {
        let mut m = MOCK.lock().unwrap();
        m.majority = true;
        m.sites.get_mut("1").unwrap().failed = true;
    }
    assert!(step(&db).await?);
    assert_eq!(state().await?, "partial");
    assert!(MOCK.lock().unwrap().sites["1"].enabled);
    MOCK.lock().unwrap().sites.get_mut("1").unwrap().synced = true;
    assert!(step(&db).await?);
    assert_eq!(state().await?, "partial");
    q("UPDATE hosting_tasks SET partial_since=? WHERE host_id='h' AND state='ready'")
        .bind(now() - 2_700_001)
        .execute(&db)
        .await?;
    assert!(step(&db).await?);
    assert_eq!(state().await?, "partial_error");
    assert_eq!(
        list(&db, None).await?["failures"].as_array().unwrap().len(),
        0
    );
    assert!(step(&db).await?);
    assert_eq!(state().await?, "partial_error");
    MOCK.lock().unwrap().majority = false;
    assert_eq!(MOCK.lock().unwrap().creates, 1);
    MOCK.lock().unwrap().sites.get_mut("1").unwrap().synced = true;
    assert_eq!(state().await?, "partial_error");
    drain(&db).await?;
    assert_eq!(state().await?, "active");
    let admin = list(&db, None).await?;
    let recovered = admin["sites"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "h")
        .unwrap();
    assert_eq!(recovered["audit"], "正常");
    assert_eq!(recovered["verify_status"], "unknown");
    let proof = setting(&db, &format!("hosting.verify.{entry}")).await?;
    assert_eq!(proof, json!({"site":"1","status":"unknown"}));
    assert_eq!(verify_summary(&db).await?, "unknown");
    write(&db, "owner", "h", "add", &b, "addb", false).await?;
    verify(&db, &entry, &b).await?;
    assert_eq!(
        MOCK.lock().unwrap().sites["1"].domains,
        "a.example.org b.example.org"
    );
    write(
        &db,
        "other",
        "",
        "report",
        &json!({"domain":"a.example.org","reason":"公开页面举报"}),
        "report",
        false,
    )
    .await?;
    let rid = list(&db, None).await?["reports"][0]["id"].clone();
    write(
        &db,
        "admin",
        "h",
        "resolve",
        &json!({"report":rid,"reason":"已核对"}),
        "resolve",
        true,
    )
    .await?;
    for (action, observed) in [("pause", "disabled"), ("resume", "enabled")] {
        MOCK.lock()
            .unwrap()
            .sites
            .get_mut("1")
            .unwrap()
            .verify_status = observed;
        write(
            &db,
            "admin",
            "h",
            action,
            &json!({"reason":"人工复核"}),
            action,
            true,
        )
        .await?;
        drain(&db).await?;
        assert_eq!(MOCK.lock().unwrap().sites["1"].enabled, action == "resume");
        let cfg = write(&db, "admin", "network", "settings", &json!({}), "", true).await?;
        assert_eq!(cfg["verify_status"], observed);
        let sites = list(&db, Some("owner")).await?;
        assert_eq!(sites["sites"][0]["verify_status"], observed);
        assert_eq!(
            list(&db, Some("owner")).await?["sites"][0]["domains"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }
    write(&db, "owner", "h", "unbind", &a, "rm-a", false).await?;
    drain(&db).await?;
    assert_eq!(MOCK.lock().unwrap().sites["1"].domains, "b.example.org");
    {
        let mut m = MOCK.lock().unwrap();
        let remote = m.sites["1"].clone();
        m.sites.insert("99".into(), remote);
    }
    write(&db, "owner", "h", "unbind", &b, "rm-b", false).await?;
    drain(&db).await?;
    assert_eq!(verify_summary(&db).await?, "unknown");
    let proof = setting(&db, &format!("hosting.verify.{entry}")).await?;
    assert!(proof.is_null());
    {
        let mut m = MOCK.lock().unwrap();
        assert!(m.sites.contains_key("99") && !m.sites.contains_key("1") && m.records.is_empty());
    }
    write(&db, "owner", "h", "add", &a, "retire-demo", false).await?;
    verify(&db, &entry, &a).await?;
    let mut t = db.begin().await?;
    assert!(!retire(&mut t, "h").await?);
    assert!(!retire(&mut t, "h").await?);
    cancel_retire(&mut t, "h").await?;
    t.commit().await?;
    assert_eq!(state().await?, "active");
    let mut t = db.begin().await?;
    assert!(!retire(&mut t, "h").await?);
    t.commit().await?;
    drain(&db).await?;
    let mut t = db.begin().await?;
    assert!(retire(&mut t, "h").await?);
    assert!(retire(&mut t, "h").await?);
    cancel_retire(&mut t, "h").await?;
    t.commit().await?;
    assert_eq!(state().await?, "rebind");
    {
        let mut m = MOCK.lock().unwrap();
        assert!(m.sites.contains_key("99") && !m.sites.contains_key("2") && m.records.is_empty());
        m.lose = true;
    }
    write(&db, "owner", "h", "add", &a, "again", false).await?;
    verify(&db, &entry, &a).await?;
    assert_eq!(list(&db, None).await?["failures"][0]["state"], "unknown");
    assert!(write(&db, "admin", "h", "retry", &json!({}), "retry", true)
        .await
        .is_err());
    let m = MOCK.lock().unwrap();
    assert_eq!((m.creates, m.reconciles), (3, 1));
    Ok(())
}

#[test]
fn rainbow_list_requires_complete_success() {
    assert!(driver::checked_rows(&json!({"total":0,"rows":[]}))
        .unwrap()
        .is_empty());
    assert!(driver::checked_rows(&json!({"total":2,"rows":[{}]})).is_err());
    assert!(driver::checked_rows(&json!({"code":1,"total":0,"rows":[]})).is_err());
    assert!(driver::checked_rows(&json!({"code":0})).is_err());
}

#[tokio::test]
#[ignore = "fresh rustidc_test_* MySQL database required"]
async fn network_mysql() -> Result<()> {
    let db = Pool::connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    let name: String = scalar("SELECT DATABASE()").fetch_one(&db).await?;
    anyhow::ensure!(name.starts_with("rustidc_test_"));
    env::remove_var("RUSTIDC_HOSTING");
    migrate(&db).await?;
    let mut options = network::admin(&db, "admin", "settings", &json!({})).await?;
    assert_eq!(options["provider"], "direct");
    assert!(
        write(&db, "customer", "network", "save", &options, "1", false)
            .await
            .is_err()
    );
    options["domain_limit"] = json!(123);
    options["reserved"] = json!("internal.example.org");
    network::admin(&db, "admin", "test", &options).await?;
    network::admin(&db, "admin", "save", &options).await?;
    assert!(network::admin(&db, "admin", "save", &options)
        .await
        .is_err());
    let mut t = db.begin().await?;
    register(
        &mut t,
        "unit",
        "user",
        "192.0.2.2".parse()?,
        443,
        "overseas",
        0,
    )
    .await?;
    assert_eq!(desired(&mut t, "unit").await?["domain_limit"], 123);
    assert!(origin_key(&mut t, "unit").await?.is_none());
    t.commit().await?;
    assert!(write(
        &db,
        "user",
        "unit",
        "add",
        &json!({"domain":"app.internal.example.org"}),
        "x",
        false
    )
    .await
    .is_err());
    write(
        &db,
        "admin",
        "unit",
        "pause",
        &json!({"reason":"review"}),
        "p",
        true,
    )
    .await?;
    assert_eq!(pending(&db).await?.as_deref(), Some("unit"));
    assert!(!step(&db).await?);
    let mut t = db.begin().await?;
    let snapshot = desired(&mut t, "unit").await?;
    assert_eq!(snapshot["paused"], true);
    assert!(node_applied(&mut t, "unit", 2).await.is_err());
    node_applied(&mut t, "unit", 1).await?;
    node_applied(&mut t, "unit", 1).await?;
    t.commit().await?;
    assert!(step(&db).await?);
    assert!(pending(&db).await?.is_none());
    let mut t = db.begin().await?;
    assert!(retire(&mut t, "unit").await?);
    cancel_retire(&mut t, "unit").await?;
    t.commit().await?;
    let secret = id("test");
    let cdn = json!({"version":1,"provider":"cdnfly","dns":"manual","cdn_url":"https://cdn.example.net","account":1,"package":2,"cname_suffix":"cdn.example.net","alias_root":"host.example.net","api_key":"test-key","api_secret":secret});
    let saved = network::admin(&db, "admin", "save", &cdn).await?;
    assert!(!saved.to_string().contains(&secret) && saved["api_secret_saved"] == true);
    let options: String = scalar("SELECT options FROM hosting_network")
        .fetch_one(&db)
        .await?;
    assert!(!options.contains(&secret));
    let mut bad = saved.clone();
    bad["cdn_url"] = json!("https://other.example.net");
    assert!(network::admin(&db, "admin", "save", &bad).await.is_err());
    let next = network::admin(&db, "admin", "save", &saved).await?;
    assert_eq!(next["api_key_saved"], true);
    Ok(())
}
