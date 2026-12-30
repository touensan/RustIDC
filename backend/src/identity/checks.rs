use super::*;
use tokio::sync::{Notify, Semaphore};

const FIXTURE: Plugin = Plugin {
    id: "fixture",
    name: "Test channel",
    description: "Test only",
    consent: "Test consent",
    credential: || Ok((reqwest::Url::parse("https://example.invalid/")?, "fixture-key".into())),
    begin: |_, _, _| Box::pin(async { Ok((id("T"), None)) }),
    poll: |_, _| Box::pin(async { Ok("passed") }),
};

#[test]
fn registry_filters_and_rejects_unknown_channels() {
    let plugins = [Plugin { id: LEGACY, credential: || Err(unavailable()), ..FIXTURE }, FIXTURE];
    assert_eq!(select(&plugins, &json!({})).unwrap().id, LEGACY);
    for value in [V::Null, json!(false), json!(""), json!("unknown")] {
        assert!(select(&plugins, &json!({"provider":value})).is_err());
    }
    assert_eq!(available(&plugins), vec![json!({"id":"fixture","name":"Test channel",
        "description":"Test only","consent":"Test consent"})]);
    assert!(available(&plugins[..1]).is_empty());
}

#[test]
fn masks_unicode_names_and_birth_date() {
    let card = "000000200001010005";
    for (name, expected) in [("李","*"), ("测试","测*"), ("𠮷某某","𠮷**")] {
        let (masked, number) = preview(name, card);
        assert_eq!(masked, expected);
        assert_eq!(number, "000***********0005");
    }
}

fn expect_conflict(result: Result<V>, code: &str) {
    let err = result.unwrap_err();
    let fault = err.downcast_ref::<Fault>().expect("expected API conflict");
    assert_eq!((fault.0, fault.1), (409, code));
}

#[tokio::test]
#[ignore = "fresh rustidc_test_* MySQL database required"]
async fn identity_preview_and_enterprise_race() -> Result<()> {
    let db = MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    let database: String = scalar("SELECT DATABASE()").fetch_one(&db).await?;
    anyhow::ensure!(database.starts_with("rustidc_test_"));
    migrate(&db).await?;
    assert_eq!(scalar::<_, i64>("SELECT COUNT(*) FROM users").fetch_one(&db).await?, 0);
    let mut tx = db.begin().await?;
    let admin = auth::create(&mut tx,"admin@example.test","Admin","disabled","admin").await?;
    let uid = auth::create(&mut tx,"user@example.test","User","disabled","user").await?;
    let other = auth::create(&mut tx,"other@example.test","Other","disabled","user").await?;
    let old = auth::create(&mut tx,"old@example.test","Old","disabled","user").await?;
    tx.commit().await?;
    let s = Arc::new(Server {
        db, up: None, mofang: false, merchant: "fixture".into(), catalog_key: "catalog",
        provider_name: "fixture", origin: String::new(), limit: 0, procurement: Procurement::Closed,
        guest_slots: Semaphore::new(1), hash_slots: Semaphore::new(1), remote_slots: Semaphore::new(1),
    });
    let person = json!({"provider":"fixture","consent":true,"realName":"测试","idCard":"000000200001010005"});
    let company = json!({"companyName":"示例有限公司","creditCode":"91000000M000100Y43",
        "legalPerson":"示例","contactPhone":"202-555-0100"});
    let approve = json!({"action":"approve"});
    let plugins = [FIXTURE];
    assert_eq!(status_with(&s,&uid,&plugins).await?["provider"],"fixture");
    assert_eq!(status_with(&s,&uid,&[]).await?["provider"],V::Null);
    let attempt = start_with(&s,&uid,&person,"first",&plugins).await?;
    let pending = status_with(&s,&uid,&plugins).await?;
    assert_eq!(pending["status"],"pending");
    assert_eq!(pending["maskedName"],V::Null);
    assert_eq!(pending["maskedIdCard"],V::Null);
    let query = json!({"id":attempt["id"],"provider":"alipay"});
    assert_eq!(query_with(&s,&other,&query,&plugins).await?["status"],"none");
    let passed = query_with(&s,&uid,&query,&plugins).await?;
    assert_eq!(passed["provider"],"fixture");
    assert_eq!(passed["maskedName"],"测*");
    assert_eq!(passed["maskedIdCard"],"000***********0005");
    let upgrade = enterprise_kyc::customer_submit(&s,&uid,&company).await?;
    enterprise_kyc::admin_review(&s,&admin,st(&upgrade,"id"),&approve).await?;
    assert_eq!(status_with(&s,&uid,&plugins).await?["status"],"passed");
    let offline = [Plugin { credential: || Err(unavailable()), ..FIXTURE }];
    expect_conflict(start_with(&s,&uid,&person,"again",&offline).await,"KYC_APPROVED");

    // Suspend an in-flight poll until the enterprise transaction has committed.
    static ENTERED: Notify = Notify::const_new();
    static RELEASE: Notify = Notify::const_new();
    let slow = [Plugin { poll: |_, _| Box::pin(async {
        ENTERED.notify_one();
        RELEASE.notified().await;
        Ok("passed")
    }), ..FIXTURE }];
    let attempt = start_with(&s,&other,&person,"second",&slow).await?;
    let review = async {
        ENTERED.notified().await;
        let application = enterprise_kyc::customer_submit(&s,&other,&company).await?;
        expect_conflict(start_with(&s,&other,&person,"blocked",&slow).await,"KYC_PENDING");
        enterprise_kyc::admin_review(&s,&admin,st(&application,"id"),&approve).await?;
        RELEASE.notify_one();
        Ok::<(), anyhow::Error>(())
    };
    let (late, reviewed) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(query_with(&s,&other,&attempt,&slow), review)
    }).await?;
    reviewed?;
    expect_conflict(late,"KYC_APPROVED");
    assert_eq!(status_with(&s,&other,&slow).await?["status"],"superseded");

    q("INSERT INTO identity_attempts(id,uid,request_hash,provider_hash,consent_at,state,verified_at)
       VALUES(?,?,?,?,?,'passed',?)").bind(id("I")).bind(&old).bind(hash("old"))
        .bind(hash("legacy")).bind(now()).bind(now()).execute(&s.db).await?;
    let legacy = status_with(&s,&old,&plugins).await?;
    assert_eq!(legacy["status"],"passed");
    assert_eq!(legacy["provider"],"fixture");
    assert_eq!(legacy["maskedName"],V::Null);
    assert_eq!(legacy["maskedIdCard"],V::Null);
    Ok(())
}
