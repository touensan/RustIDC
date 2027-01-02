use super::*;
// Only columns explicitly selected for this audience are serialized.
fn data(r: &MySqlRow, strings: &str, ints: &str) -> Result<V> {
    let mut o = json!({});
    for k in strings.split_whitespace() {
        o[k] = json!(r.try_get::<Option<String>, _>(k)?);
    }
    for k in ints.split_whitespace() {
        o[k] = json!(r.try_get::<Option<i64>, _>(k)?);
    }
    Ok(o)
}
pub(super) fn many(rows: Vec<MySqlRow>, strings: &str, ints: &str) -> Result<Vec<V>> {
    rows.iter().map(|r| data(r, strings, ints)).collect()
}
pub async fn wallet(db: &Pool, uid: &str) -> Result<V> {
    data(
        &q("SELECT balance,frozen FROM wallets WHERE uid=?")
            .bind(uid)
            .fetch_one(db)
            .await?,
        "",
        "balance frozen",
    )
}
pub async fn ledger(db: &Pool, uid: &str) -> Result<Vec<V>> {
    many(q("SELECT id,order_id AS orderId,kind,label AS name,amount,delta_frozen AS deltaFrozen,balance,frozen,created AS time FROM ledger WHERE uid=? ORDER BY created DESC").bind(uid).fetch_all(db).await?,"id orderId kind name","amount deltaFrozen balance frozen time")
}
pub async fn invoices(db: &Pool, uid: &str) -> Result<Vec<V>> {
    many(q("SELECT order_id AS orderId,i.total,applied,cancelled FROM invoices i JOIN orders o ON o.id=i.order_id WHERE o.uid=? ORDER BY o.created DESC").bind(uid).fetch_all(db).await?,"orderId","total applied cancelled")
}
pub async fn cart(db: &Pool, uid: &str) -> Result<Vec<V>> {
    let mut out = vec![];
    for r in q("SELECT c.id,q.body FROM cart_lines c JOIN quotes q ON q.id=c.quote_id AND q.uid=c.uid WHERE c.uid=? ORDER BY c.updated DESC").bind(uid).fetch_all(db).await?{
 let mut row=market::public_line(parse(r.get("body"))?);row["cartId"]=json!(r.get::<String,_>(0));out.push(row)
 }
    Ok(out)
}
pub async fn orders(db: &Pool, uid: Option<&str>, oid: Option<&str>) -> Result<Vec<V>> {
    order_rows(db, uid, oid, uid.is_some()).await
}
pub async fn order_rows(
    db: &Pool,
    uid: Option<&str>,
    oid: Option<&str>,
    owner: bool,
) -> Result<Vec<V>> {
    let mut out = vec![];
    for r in q("SELECT o.*,label AS name,state AS status,total AS amount,instance_id AS resource, (SELECT GROUP_CONCAT(j.instance_id ORDER BY j.unit_no) FROM jobs j WHERE j.order_id=o.id AND j.state='done') AS delivered FROM orders o WHERE (? IS NULL OR uid=?) AND (? IS NULL OR id=?) ORDER BY created DESC").bind(uid).bind(uid).bind(oid).bind(oid).fetch_all(db).await?{
 out.push(order_data(&r,uid.is_none(),owner)?)
 }
    Ok(out)
}
pub(super) fn order_data(r: &MySqlRow, admin: bool, owner: bool) -> Result<V> {
    let mut o = data(
        r,
        "id name kind status resource",
        "amount created paid held captured released expires",
    )?;
    if admin {
        o["userId"] = json!(r.get::<String, _>("uid"));
        o["cost"] = json!(r.get::<i64, _>("cost"));
    }
    let items = parse(r.get("items"))?;
    if vals(&items)?.iter().any(checkout::balance_only){o["balanceOnly"]=json!(true)}
    o["manual"] = json!(!vals(&items)?.is_empty() && vals(&items)?.iter().all(checkout::supported));
    o["type"] = json!("rcs");
    if native::is(&items[0]){
        o["native"]=json!(true);
        o["balanceOnly"]=json!(true);
        o["refundAllowed"]=items[0]["_native"]["refund"].clone();
    }
    o["resourceIds"] = json!(r
        .get::<Option<String>, _>("delivered")
        .unwrap_or_default()
        .split(',')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>());
    o["items"] = json!(vals(&items)?
        .iter()
        .cloned()
        .map(|mut line| {
            if !owner {
                line.as_object_mut().unwrap().remove("_alias");
            }
            market::public_line(line)
        })
        .collect::<Vec<_>>());
    if owner
        && o["items"][0]["quantity"] == 1
        && items[0]["_alias"].is_string()
        && vals(&items)?.len() == 1
    {
        o["name"] = items[0]["_alias"].clone();
    }
    Ok(o)
}
pub async fn instance(db: &Pool, uid: &str, rid: &str) -> Result<V> {
    parse(
        scalar("SELECT body FROM instances WHERE uid=? AND id=?")
            .bind(uid)
            .bind(rid)
            .fetch_optional(db)
            .await?
            .ok_or_else(missing)?,
    )
}
pub fn public_instance(v:V)->V{instance_view(v,false)}
fn instance_view(mut v: V,staff:bool) -> V {
    if connections::dynamic(st(&v,"merchant")){v["renewPeriod"]=v["period"].clone()}
    v["lifecycleVersion"] = json!(num(&v, "_version"));
    if let Some(alias) = v.as_object_mut().and_then(|o| o.remove("_alias")) {
        if alias.is_string() {
            v["name"] = alias;
        }
    }
    let policy = v["policy"].clone();
    if v["listing"].is_string() {
        v["capabilities"] = json!([]);
    }
    if let Some(caps) = v["capabilities"].as_array_mut() {
        caps.retain(|cap| {
            policy[match cap.as_str().unwrap_or("") {
                "start" | "stop" | "reboot" => "power",
                k => k,
            }] != false
        });
    }
    market::customer_copy(&mut v);
    if !staff&&rain::after::only(){customer_view::instance(&mut v);return v}
    v.as_object_mut().unwrap().retain(|k, _| {
        !k.starts_with('_') && !matches!(k.as_str(), "merchant" | "externalId" | "pid" | "cost")
    });
    v
}
pub async fn instances(db: &Pool, uid: Option<&str>) -> Result<Vec<V>> {
    instance_rows(db, uid, uid.is_some()).await
}
pub async fn instance_rows(db: &Pool, uid: Option<&str>, owner: bool) -> Result<Vec<V>> {
    let mut out = vec![];
    for r in q("SELECT uid,body FROM instances WHERE (? IS NULL OR uid=?) ORDER BY updated DESC")
        .bind(uid)
        .bind(uid)
        .fetch_all(db)
        .await?
    {
        out.push(instance_data(&r, uid.is_none(), owner)?)
    }
    Ok(out)
}
pub(super) fn instance_data(r: &MySqlRow, admin: bool, owner: bool) -> Result<V> {
    let raw: String = r.get("body");
    let mut body = parse(raw.clone())?;
    if admin {
        body["awaiting"] = body["_awaiting"].clone();
        body["revision"] = json!(hash(raw));
        body["control"] = json!(manage::family(&body));
    }
    if !owner {
        body.as_object_mut().unwrap().remove("_alias");
    }
    let mut o = instance_view(body,admin);
    if admin {
        o["userId"] = json!(r.get::<String, _>("uid"));
    }
    Ok(o)
}
pub async fn ops(db: &Pool, uid: &str) -> Result<Vec<V>> {
    many(q("SELECT id,instance_id AS instanceId,action_name AS action,state AS status,message,created FROM operations WHERE uid=? ORDER BY created DESC LIMIT 100").bind(uid).fetch_all(db).await?,"id instanceId action status message","created")
}
pub async fn console(s: &App, u: &V, read_only: bool) -> Result<V> {
    let db = &s.db;
    let uid = st(u, "id");
    let (offers, funding, resources, operations, mut orders, cart, flows, w, avatar) = tokio::try_join!(
        market::offers(s, false),
        setting(db, "funding"),
        instances(db, Some(uid)),
        ops(db, uid),
        orders(db, Some(uid), None),
        cart(db, uid),
        ledger(db, uid),
        wallet(db, uid),
        avatars::for_user(db, uid, st(u,"email"), read_only)
    )?;
    let profile="SELECT account_no,username,COALESCE(p.phone,'') FROM account_numbers n LEFT JOIN customer_profiles p ON p.uid=n.uid WHERE n.uid=?";
    let number = match q(profile).bind(uid).fetch_optional(db).await? {
        Some(row) => Some(row),
        None if read_only => None,
        None => {
            // A concurrent registration by the previous release during cutover.
            q("INSERT INTO account_numbers(uid) VALUES(?) ON DUPLICATE KEY UPDATE uid=uid")
                .bind(uid)
                .execute(db)
                .await?;
            Some(q(profile).bind(uid).fetch_one(db).await?)
        }
    };
    let recharges = epay::history(db, uid).await?;
    let points = scalar::<_, i64>("SELECT points FROM customer_profiles WHERE uid=?")
        .bind(uid)
        .fetch_optional(db)
        .await?
        .unwrap_or_default();
    for order in &mut orders {
        let single = vals(&order["items"])?
            .iter()
            .map(|line| num(line, "quantity"))
            .sum::<i64>()
            == 1;
        order["payAllowed"] = json!(
            (order["manual"] == true || order["native"] == true)
                && matches!(st(order, "status"), "待支付" | "支付宝待付")
                && num(order, "expires") > now()
                || order["manual"] != true
                    && st(order, "status") == "待支付"
                    && num(order, "expires") > now()
                    && s.procurement.allows(uid, st(order, "id"))
                    && (single || cfg!(feature="lab") && s.procurement == Procurement::Public)
                    && gate::visible(s,uid,order)
        );
    }
    Ok(
        json!({"avatar":avatar,"desk":desk::snapshot(db,Some(uid)).await?,"user":u["name"],"account":uid,"accountNo":number.as_ref().map_or(0,|r|r.get::<i64,_>(0)),"username":number.as_ref().and_then(|r|r.get::<Option<String>,_>(1)),"phone":number.as_ref().map(|r|r.get::<String,_>(2)).unwrap_or_default(),"recharges":recharges,"serverTime":now(),"email":u["email"],"admin":u["admin"],"role":if u["admin"]==true{"管理员"}else{"个人用户"},
 "rechargeChannels":recharge::channels(db).await?,"alipay":epay::enabled(),"points":points,"balance":w["balance"],"frozen":w["frozen"],"funding":funding.as_str().unwrap_or_default(),"version":1,"next":0,
 "offers":offers,"resources":resources,"operations":operations,"orders":orders,"cart":cart,"flows":flows,"logs":[],"tickets":[],"notices":[],"reminders":{},"identity":null,"company":"","purchaseEnabled":cfg!(feature="lab") && s.procurement==Procurement::Public}),
    )
}
pub(super) fn job_data(r: &MySqlRow) -> Result<V> {
    let mut job = data(
        r,
        "id userId orderId status step externalId error instanceId",
        "updated cost unitNo",
    )?;
    if job["status"] == "manual" {
        let item = parse(r.get("payload"))?;
        job["fulfilment"] = item["_fulfilment"].clone();
        if num(&item, "trafficPackAmount") > 0 {
            job["trafficPackGB"] = item["trafficPackGB"].clone();
        }
        if num(&item, "dataDiskAmount") > 0 {
            job["dataDiskSummary"] = item["dataDiskSummary"].clone();
        }
    }
    let receipt = parse(r.get("receipt"))?;
    let open = matches!(
        st(&job, "status"),
        "ready" | "working" | "review" | "manual"
    );
    let paid = receipt["paid"] == true;

    let line=parse(r.get("payload"))?;
    if connections::dynamic(st(&line,"_merchant")){
        job["connection"]=line["_merchant"].clone();
        job["externalId"]=receipt["invoiceId"].clone();
        job["fulfilment"]=line["_fulfilment"].clone();
    }
    job["requiresSecondReview"]=json!(!worker::pure_manual(st(&job,"status"),st(&job,"step"),&line,&receipt,
        r.get::<i64,_>("reserved")!=0,job["externalId"].as_str(),r.get("generation"),r.get("attempts")));
    job["rainyun"]=json!(line["_merchant"]==rain::MERCHANT);
    job["paymentReference"]=json!({"invoice":receipt["invoiceId"],"expense":receipt["expenseId"],"host":receipt["externalId"]});
    if receipt["rainIntent"].is_object() || receipt["autoRenewAlert"]==true {
        if receipt["rainIntent"].is_object(){
            job["rainReleaseAt"]=json!(receipt["rainIntent"]["at"].as_i64().unwrap_or(num(&receipt,"created")).saturating_add(72*3600000));
            if receipt["create4xx"]==true&&line["_trialGrant"].is_string(){job["rainReleaseAt"]=V::Null;job["requiresSecondReview"]=json!(false);job["verifyAndStop"]=json!(true)}
            job["rainReceipt"]=json!(!receipt["rainReceipt"].is_null() || !receipt["renewedTo"].is_null()
                || !receipt["verifiedDue"].is_null() || (line["instanceId"].is_null() && !receipt["externalId"].is_null()));
        }
        job["autoRenewAlert"]=json!(receipt["autoRenewAlert"]==true);
        job["deliveryAlert"]=json!(receipt["deliveryAlert"]==true);
        job["rainCandidates"]=receipt["rainCandidates"].clone();
        job["verifiedDue"]=receipt["verifiedDue"].clone();
    }
    job["reviewPending"]=receipt["secondReview"].clone();
    job["supplierPaid"] = json!(paid);
    job["overdue"] = json!(open && now() - r.get::<i64, _>("created") > 900_000);
    Ok(job)
}

// Sample the latest 500 orders. The derived table's LIMIT prevents merging
// it into the outer join. Jobs and ledger use their order_id indexes.
async fn discrepancies(db: &Pool) -> Result<(i64, Vec<String>)> {
    let rows=q(r#"SELECT o.id,
        CAST(IF(o.kind IN ('升级','降级'),
         i.order_id IS NULL OR o.total<>i.total OR o.captured<>i.applied OR o.released<>i.cancelled
         OR o.captured+o.released<>o.total OR o.held<>0 OR COUNT(j.id)<>0
         OR o.captured-COALESCE(o.credit_fen
             * (o.state='已完成'),0)<>COALESCE((SELECT SUM(f.amount_fen) FROM refund_requests f WHERE f.order_id=o.id AND f.status='completed' AND f.channel='wallet'),0)
            -COALESCE((SELECT SUM(l.amount) FROM ledger l WHERE l.order_id=o.id),0),
         i.order_id IS NULL OR COUNT(j.id)=0 OR SUM(j.price)<>o.total OR o.total<>i.total
         OR o.captured<>i.applied OR i.cancelled<>SUM(IF(j.state IN ('released','cancelled'),j.price,0))
         OR SUM(IF(j.state='done' AND r.id IS NULL,1,0))>0
         OR o.captured<>SUM(IF(j.state='done',j.price,0))
         OR o.held<>SUM(IF(j.state IN ('working','ready','review','manual'),j.price,0))
         OR o.cost<>SUM(IF(j.state='done',j.cost,0))
            +COALESCE((SELECT a.spent FROM rain_after a WHERE a.oid=o.id AND (a.stage='converted' OR JSON_EXTRACT(a.policy,'$.converted') IS NOT NULL)),0)
         OR (o.state NOT IN ('已取消','已过期') AND o.released<>i.cancelled)
         OR o.captured<>COALESCE((SELECT SUM(f.amount_fen) FROM refund_requests f WHERE f.order_id=o.id AND f.status='completed' AND f.channel='wallet'),0)
            -COALESCE((SELECT SUM(l.amount) FROM ledger l WHERE l.order_id=o.id),0)
         OR o.held<>COALESCE((SELECT SUM(l.delta_frozen) FROM ledger l WHERE l.order_id=o.id),0)) AS SIGNED) AS mismatch
        FROM (SELECT id,kind,IF(kind IN ('升级','降级'),CAST(JSON_UNQUOTE(JSON_EXTRACT(items,'$[0].creditFen')) AS SIGNED),0) credit_fen,total,captured,held,cost,state,released,created FROM orders ORDER BY created DESC,id DESC LIMIT 500) o
        LEFT JOIN invoices i ON i.order_id=o.id
        LEFT JOIN jobs j ON j.order_id=o.id
        LEFT JOIN instances r ON r.id=j.instance_id AND (j.uid=r.uid OR JSON_EXTRACT(r.body,'$._transferred')=true)
        GROUP BY o.id,o.kind,o.credit_fen,o.total,o.captured,o.held,o.cost,o.state,o.released,o.created,i.order_id,i.total,i.applied,i.cancelled
        ORDER BY o.created DESC,o.id DESC"#).fetch_all(db).await?;
    let checked = rows.len() as i64;
    let mut ids = Vec::new();
    for row in rows {
        if row.try_get::<i64, _>("mismatch")? != 0 {
            ids.push(row.try_get("id")?);
        }
    }
    Ok((checked, ids))
}

async fn instance_counts(db: &Pool, uid: Option<&str>, at: i64) -> Result<(i64, i64)> {
    let mut sql=String::from("SELECT COUNT(*),COUNT(IF(CAST(JSON_UNQUOTE(JSON_EXTRACT(body,'$.expires')) AS SIGNED)<=?,1,NULL)
        ) FROM instances WHERE JSON_UNQUOTE(JSON_EXTRACT(body,'$.status')) IN ('运行中','已激活','已关机')
        AND CAST(JSON_UNQUOTE(JSON_EXTRACT(body,'$.expires')) AS SIGNED)>?");
    if uid.is_some() {
        sql.push_str(" AND uid=?");
    }
    let mut query = q(&sql).bind(at + 7 * 86_400_000).bind(at);
    if let Some(id) = uid {
        query = query.bind(id);
    }
    let row = query.fetch_one(db).await?;
    Ok((row.try_get(0)?, row.try_get(1)?))
}

pub async fn runtime_metrics(s: &App, uid: &str, is_admin: bool) -> Result<V> {
    let db = &s.db;
    let at = now();
    let (active, soon) = instance_counts(db, (!is_admin).then_some(uid), at).await?;
    if is_admin {
        let sessions: i64 = scalar("SELECT COUNT(*) FROM sessions WHERE expires>?")
            .bind(at)
            .fetch_one(db)
            .await?;
        let jobs: i64 = scalar(
            "SELECT COUNT(*) FROM jobs WHERE state IN ('ready','working','manual','review')",
        )
        .fetch_one(db)
        .await?;
        Ok(
            json!({"worker":worker::health_snapshot(),"dbPoolSize":db.size(),"dbIdle":db.num_idle(),
            "activeSessions":sessions,"pendingJobs":jobs,"expiring7dInstances":soon,"timestamp":at}),
        )
    } else {
        let unpaid:i64=scalar("SELECT COUNT(*) FROM orders WHERE uid=? AND state IN ('待支付','支付宝待付') AND expires>?")
            .bind(uid).bind(at).fetch_one(db).await?;
        Ok(
            json!({"activeInstances":active,"expiringSoon":soon,"unpaidOrders":unpaid,
            "unreadMessages":messages::unread_count(db,uid).await?,"timestamp":at}),
        )
    }
}

fn prune_counts(perms: &[String], stats: &mut V, todos: &mut V) {
    let can = |key| rbac::allows(perms, key);
    let finance = can("finance.read");
    let orders = can("orders.read");
    let jobs = orders || can("orders.review");
    for (field, allowed) in [
        ("orders", orders), ("offers", can("products.read")),
        ("users", can("customers.read")), ("activeInstances", can("instances.read")),
    ] {
        if !allowed { stats[field] = json!(0); }
    }
    if !finance {
        for field in ["sales", "cost", "held", "todaySales", "monthSales", "pendingPaid",
                      "manualCredits", "gifts", "anomalyCount"] {
            stats[field] = json!(0);
        }
    }
    for (field, allowed) in [
        ("pendingUpgrades", can("instance.manage")), ("pendingPayments", orders), ("reviewJobs", jobs), ("manualJobs", jobs),
        ("openTickets", can("tickets.read")), ("pendingApplications", can("promotion.read")),
        ("pendingEnterpriseKyc", can("customers.read") || can("customers.write")),
        ("openSupplierAlerts", can("suppliers.read")),
        ("breachedTickets", can("tickets.read") || can("tickets.manage")),
        ("pendingExchange", can("exchange.read")), ("expiring7dInstances", can("instances.read")),
        ("frozenOverdue", finance), ("pendingRecharges", finance || can("finance.recharge")),
        ("pendingCancellations", can("instances.read")), ("reclaimPending", can("instances.read")),
        ("failedNotifications", can("content.manage")),
        ("pendingRefunds", finance || can("finance.credit")),
        ("openPaymentExceptions", finance || can("finance.recharge")),
        ("pendingPayouts", finance || can("finance.payout")),
    ] {
        if !allowed { todos[field] = json!(0); }
    }
}

#[cfg(test)]
#[test]
fn overview_permissions_are_independent() {
    let mut stats = json!({"orders":7,"sales":8,"users":3});
    let mut todos = json!({"pendingRecharges":1,"pendingPayouts":2,"manualJobs":3,"openTickets":4,"pendingCancellations":5,"reclaimPending":6,"failedNotifications":7});
    let original = (stats.clone(), todos.clone());
    prune_counts(&["*".into()], &mut stats, &mut todos);
    assert_eq!((&stats, &todos), (&original.0, &original.1));
    prune_counts(&["orders.review".into(), "finance.payout".into()], &mut stats, &mut todos);
    assert_eq!(stats["orders"], 0);
    assert_eq!(stats["sales"], 0);
    assert_eq!(stats["users"], 0);
    assert_eq!(todos["pendingRecharges"], 0);
    assert_eq!(todos["pendingPayouts"], 2);
    assert_eq!(todos["manualJobs"], 3);
    assert_eq!(todos["openTickets"], 0);
    for field in ["pendingCancellations", "reclaimPending", "failedNotifications"] {
        assert_eq!(todos[field], 0);
    }
}

async fn permitted_recent(db: &Pool, allowed: bool, kind: &str, state: &str) -> Result<Vec<V>> {
    if allowed { records::recent(db, kind, state).await } else { Ok(Vec::new()) }
}

pub async fn overview(s: &App, perms: &[String]) -> Result<V> {
    let can = |key| rbac::allows(perms, key);
    let finance = can("finance.read");
    let suppliers = can("suppliers.read");
    let read_jobs = can("orders.read") || can("orders.review");
    use chrono::Datelike;
    let db = &s.db;
    let at = now();
    // Use the Chinese business calendar independently of the database timezone.
    let local =
        chrono::DateTime::from_timestamp_millis(at).context("clock")? + chrono::Duration::hours(8);
    let today = local
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .context("date")?
        .and_utc()
        .timestamp_millis()
        - 8 * 3_600_000;
    let month = today - i64::from(local.day0()) * 86_400_000;
    let totals=q("SELECT COUNT(*) AS orders,CAST(COALESCE(SUM(captured),0) AS SIGNED) AS sales,
            CAST(COALESCE(SUM(cost),0) AS SIGNED) AS cost,CAST(COALESCE(SUM(held),0) AS SIGNED) AS held,
            COUNT(IF(held>0 AND created<?,1,NULL)) AS frozenOverdue,
            COUNT(IF(state='待核款',1,NULL)) AS pendingPayments FROM orders")
        .bind(at-900_000).fetch_one(db).await?;
    let mut stats = data(&totals, "", "orders sales cost held")?;
    // A multi-unit order may settle on different days. Count each capture once.
    let settled = q(
        "SELECT CAST(COALESCE(-SUM(IF(created>=?,amount,0)),0) AS SIGNED) AS todaySales,
        CAST(COALESCE(-SUM(amount),0) AS SIGNED) AS monthSales FROM ledger
        WHERE created>=? AND order_id IS NOT NULL AND kind IN ('新购','续费')",
    )
    .bind(today)
    .bind(month)
    .fetch_one(db)
    .await?;
    let jobs=q("SELECT COUNT(IF(state='review',1,NULL)) AS reviewJobs,COUNT(IF(state='manual',1,NULL)) AS manualJobs,
        CAST(COALESCE(SUM(IF(JSON_UNQUOTE(JSON_EXTRACT(receipt,'$.paid'))='true',cost,0)),0) AS SIGNED) AS pendingPaid
        FROM jobs WHERE state IN ('ready','working','manual','review')").fetch_one(db).await?;
    let counts = q(
        "SELECT (SELECT COUNT(*) FROM users WHERE role_code<>'admin') AS customers,
        (SELECT COUNT(*) FROM enterprise_kyc WHERE status='pending') AS pendingEnterpriseKyc,
        (SELECT COUNT(*) FROM supplier_alerts WHERE status='open') AS openSupplierAlerts,
        (SELECT COUNT(*) FROM service_cancellations WHERE status='pending') AS pendingCancellations,
        (SELECT COUNT(*) FROM instances WHERE JSON_UNQUOTE(JSON_EXTRACT(body,'$._lifecycle'))='reclaim_review'
            AND COALESCE(JSON_UNQUOTE(JSON_EXTRACT(body,'$.active')), 'true') <> 'false'
            AND COALESCE(JSON_UNQUOTE(JSON_EXTRACT(body,'$.state')), '') <> 'terminated'
            AND COALESCE(JSON_UNQUOTE(JSON_EXTRACT(body,'$.status')), '') NOT IN ('已回收','已退订','已删除','已终止')) AS reclaimPending,
        (SELECT COUNT(*) FROM notification_deliveries WHERE status='failed') AS failedNotifications,
        (SELECT COUNT(*) FROM refund_requests WHERE status='pending') AS pendingRefunds,
        (SELECT COUNT(*) FROM payment_exceptions WHERE status='open') AS openPaymentExceptions,
        (SELECT COUNT(*) FROM recharge_details WHERE review_state='pending') AS pendingRecharges,
        (SELECT COUNT(*) FROM service_cases WHERE state<>'已关闭') AS openTickets,
        (SELECT COUNT(*) FROM agency_applications WHERE status='pending') AS pendingApplications,
        (SELECT COUNT(*) FROM commission_payouts WHERE status='pending') AS pendingPayouts,
        (SELECT COUNT(*) FROM exchange_items WHERE state='review') AS pendingExchange",
    )
    .fetch_one(db)
    .await?;
    let credits = q(
        "SELECT CAST(COALESCE(SUM(IF(c.kind='人工充值',c.amount,0)),0) AS SIGNED),
        CAST(COALESCE(SUM(IF(c.kind='赠送',c.amount,0)),0) AS SIGNED)
        FROM credits c LEFT JOIN credits rev ON rev.original_id=c.id WHERE rev.id IS NULL",
    )
    .fetch_one(db)
    .await?;
    let (active, soon) = instance_counts(db, None, at).await?;
    let (checked, mut differences) = if finance { discrepancies(db).await? } else { (0, Vec::new()) };
    let anomalies = differences.len();
    differences.truncate(15);
    let mut todos = data(
        &counts,
        "",
        "pendingEnterpriseKyc openSupplierAlerts pendingCancellations reclaimPending failedNotifications pendingRefunds openPaymentExceptions pendingRecharges openTickets pendingApplications pendingPayouts pendingExchange",
    )?;
    if can("tickets.read") || can("tickets.manage") {
        todos["breachedTickets"] = ticket_pro::admin_sla_overview(db).await?["breachedCount"].clone();
    }
    if can("instance.manage") {
        todos["pendingUpgrades"] = json!(scalar::<_,i64>("SELECT COUNT(*) FROM orders WHERE kind IN ('升级','降级') AND state='待人工处理'").fetch_one(db).await?);
    }
    todos["pendingPayments"] = json!(totals.try_get::<i64, _>("pendingPayments")?);
    todos["reviewJobs"] = json!(jobs.try_get::<i64, _>("reviewJobs")?);
    todos["manualJobs"] = json!(jobs.try_get::<i64, _>("manualJobs")?);
    todos["expiring7dInstances"] = json!(soon);
    todos["frozenOverdue"] = json!(totals.try_get::<i64, _>("frozenOverdue")?);
    let (recent_jobs, manual, review, orders, audits) = tokio::try_join!(
        permitted_recent(db, read_jobs, "jobs", ""),
        permitted_recent(db, read_jobs, "jobs", "manual"),
        permitted_recent(db, read_jobs, "jobs", "review"),
        permitted_recent(db, can("orders.read"), "orders", ""),
        permitted_recent(db, can("audit.read"), "audit", "")
    )?;
    let traffic = if can("instances.manage") { many(q("SELECT id,uid AS userId,instance_id AS instanceId,pack_gb AS gb,amount,state,created FROM traffic_orders WHERE state='pending' ORDER BY created LIMIT 15").fetch_all(db).await?,"id userId instanceId state","gb amount created")? } else { Vec::new() };
    let offers = if can("products.read") { market::offers(s, true).await? } else { Vec::new() };
    stats["offers"] = json!(offers.len());
    stats["users"] = json!(counts.try_get::<i64, _>("customers")?);
    stats["activeInstances"] = json!(active);
    stats["todaySales"] = json!(settled.try_get::<i64, _>(0)?);
    stats["monthSales"] = json!(settled.try_get::<i64, _>(1)?);
    stats["pendingPaid"] = json!(jobs.try_get::<i64, _>("pendingPaid")?);
    stats["manualCredits"] = json!(credits.try_get::<i64, _>(0)?);
    stats["gifts"] = json!(credits.try_get::<i64, _>(1)?);
    stats["anomalyCount"] = json!(anomalies);
    let catalog=q("SELECT updated,CAST(JSON_EXTRACT(body,'$.reported') AS CHAR CHARACTER SET utf8mb4),CAST(JSON_LENGTH(body,'$.items') AS SIGNED) FROM config_store WHERE item=?")
        .bind(s.catalog_key).fetch_optional(db).await?;
    let mut time = None;
    let mut reported = V::Null;
    let mut total = 0i64;
    if let Some(row) = catalog {
        time = Some(row.try_get::<i64, _>(0)?);
        if let Some(raw) = row.try_get::<Option<String>, _>(1)? {
            reported = parse(raw)?;
        }
        total = row.try_get::<Option<i64>, _>(2)?.unwrap_or_default();
    }
    prune_counts(perms, &mut stats, &mut todos);
    let funding = if finance { setting(db, "funding").await? } else { V::Null };
    let mut desk = if can("tickets.read") || can("content.manage") {
        desk::snapshot(db, None).await?
    } else { json!({}) };
    if !can("tickets.read") { desk["tickets"] = json!([]); }
    if !can("content.manage") {
        desk["items"] = json!([]);
        desk["plugins"] = json!({});
    }
    let mut overview = json!({
        "stats":stats,"todos":todos,"worker":worker::health_snapshot(),
        "reconcile":{"checked":checked,"discrepancyCount":anomalies,"limit":500,"discrepancies":differences},
        "recentJobs":recent_jobs,"recentManual":manual,"recentReview":review,"recentOrders":orders,"recentAudits":audits,
        "traffic":traffic,"channels":{"epay":epay::enabled(),"identity":identity::enabled()},
        "desk":desk,"discrepancies":differences,
        "procurement":match s.procurement {Procurement::Closed=>"closed",Procurement::Public=>"public",Procurement::Trial{..}=>"trial"},
        "merchant":s.merchant,"mofang":s.mofang,"ownedMofang":secret("mofang-owned.json").is_some(),
        "supplierProfiles":if suppliers { rain::profiles(s).await? } else { json!([]) },"provider":{"name":s.provider_name,"internal":s.mofang,
        "configured":s.up.is_some()||cfg!(feature="lab"),"enabled":!cfg!(feature="lab")&&s.procurement!=Procurement::Closed,
        "trial":matches!(s.procurement,Procurement::Trial{..}),"lastSync":time,"reported":reported,"total":total,"error":""},
        "funding":funding.as_str().unwrap_or_default(),"offers":offers,
        "users":[],"ledger":[],"bills":[],"orders":orders,"jobs":recent_jobs,"audit":audits,"instances":[],"credits":[]
    });
    if suppliers { overview["provider"]["gates"]=gate::status(s).await?; }
    if !suppliers {
        for key in ["procurement", "merchant", "mofang", "ownedMofang", "provider"] {
            overview[key] = V::Null;
        }
    }
    if !finance {
        overview["reconcile"] = V::Null;
        overview["channels"]["epay"] = V::Null;
    }
    if !can("customers.read") { overview["channels"]["identity"] = V::Null; }
    if !read_jobs && !suppliers { overview["worker"] = V::Null; }
    Ok(overview)
}
