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
    order_rows(db,uid,oid,uid.is_some()).await
}
pub async fn order_rows(db: &Pool, uid: Option<&str>, oid: Option<&str>, owner: bool) -> Result<Vec<V>> {
    let mut out = vec![];
    for r in q("SELECT o.*,label AS name,state AS status,total AS amount,instance_id AS resource, (SELECT GROUP_CONCAT(j.instance_id ORDER BY j.unit_no) FROM jobs j WHERE j.order_id=o.id AND j.state='done') AS delivered FROM orders o WHERE (? IS NULL OR uid=?) AND (? IS NULL OR id=?) ORDER BY created DESC").bind(uid).bind(uid).bind(oid).bind(oid).fetch_all(db).await?{
 let mut o=data(&r,"id name kind status resource","amount created paid held captured released expires")?;
 if uid.is_none(){o["userId"]=json!(r.get::<String,_>("uid"));o["cost"]=json!(r.get::<i64,_>("cost"));}
 let items=parse(r.get("items"))?;
 o["manual"]=json!(!vals(&items)?.is_empty() && vals(&items)?.iter().all(checkout::supported));
 o["type"]=json!("rcs");
 o["resourceIds"]=json!(r.get::<Option<String>,_>("delivered").unwrap_or_default().split(',').filter(|x|!x.is_empty()).collect::<Vec<_>>());
 o["items"]=json!(vals(&items)?.iter().cloned().map(|mut line| {
     if !owner { line.as_object_mut().unwrap().remove("_alias"); }
     market::public_line(line)
 }).collect::<Vec<_>>());
 if owner && o["items"][0]["quantity"]==1 && items[0]["_alias"].is_string() && vals(&items)?.len()==1 {
     o["name"]=items[0]["_alias"].clone();
 }
 out.push(o)
 }
    Ok(out)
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
pub fn public_instance(mut v: V) -> V {
    if let Some(alias) = v.as_object_mut().and_then(|o| o.remove("_alias")) {
        if alias.is_string() { v["name"]=alias; }
    }
    let policy=v["policy"].clone();
    if v["listing"].is_string(){v["capabilities"]=json!([]);}
    if let Some(caps)=v["capabilities"].as_array_mut(){
        caps.retain(|cap|policy[match cap.as_str().unwrap_or(""){"start"|"stop"|"reboot"=>"power",k=>k}]!=false);
    }
    market::customer_copy(&mut v);
    v.as_object_mut()
        .unwrap()
        .retain(|k, _| !k.starts_with('_') && !matches!(k.as_str(), "merchant" | "externalId" | "pid" | "cost"));
    v
}
pub async fn instances(db: &Pool, uid: Option<&str>) -> Result<Vec<V>> {
    instance_rows(db,uid,uid.is_some()).await
}
pub async fn instance_rows(db: &Pool, uid: Option<&str>, owner: bool) -> Result<Vec<V>> {
    let mut out = vec![];
    for r in q("SELECT uid,body FROM instances WHERE (? IS NULL OR uid=?) ORDER BY updated DESC")
        .bind(uid)
        .bind(uid)
        .fetch_all(db)
        .await?
    {
        let raw:String=r.get("body");
        let mut body = parse(raw.clone())?;
        if uid.is_none(){
            body["awaiting"]=body["_awaiting"].clone();
            body["revision"]=json!(hash(raw));
            body["control"]=json!(manage::family(&body));
        }
        if !owner { body.as_object_mut().unwrap().remove("_alias"); }
        let mut o = public_instance(body);
        if uid.is_none() {
            o["userId"] = json!(r.get::<String, _>("uid"));
        }
        out.push(o)
    }
    Ok(out)
}
pub async fn ops(db: &Pool, uid: &str) -> Result<Vec<V>> {
    many(q("SELECT id,instance_id AS instanceId,action_name AS action,state AS status,message,created FROM operations WHERE uid=? ORDER BY created DESC LIMIT 100").bind(uid).fetch_all(db).await?,"id instanceId action status message","created")
}
pub async fn console(s: &App, u: &V) -> Result<V> {
    let db = &s.db;
    let uid = st(u, "id");
    let (offers, funding, resources, operations, mut orders, cart, flows, w) = tokio::try_join!(
        market::offers(s, false),
        setting(db, "funding"),
        instances(db, Some(uid)),
        ops(db, uid),
        orders(db, Some(uid), None),
        cart(db, uid),
        ledger(db, uid),
        wallet(db, uid)
    )?;
    let profile="SELECT account_no,username,COALESCE(p.phone,'') FROM account_numbers n LEFT JOIN customer_profiles p ON p.uid=n.uid WHERE n.uid=?";
    let number=match q(profile).bind(uid).fetch_optional(db).await? {
        Some(row)=>row,
        None=>{
            // A concurrent registration by the previous release during cutover.
            q("INSERT INTO account_numbers(uid) VALUES(?) ON DUPLICATE KEY UPDATE uid=uid")
                .bind(uid).execute(db).await?;
            q(profile).bind(uid).fetch_one(db).await?
        }
    };
    let recharges=epay::history(db,uid).await?;
    let points=scalar::<_,i64>("SELECT points FROM customer_profiles WHERE uid=?").bind(uid).fetch_optional(db).await?.unwrap_or_default();
    for order in &mut orders {
        let single = vals(&order["items"])?
            .iter()
            .map(|line| num(line, "quantity"))
            .sum::<i64>()
            == 1;
        order["payAllowed"] = json!(
            order["manual"]==true && matches!(st(order,"status"),"待支付"|"支付宝待付") && num(order,"expires")>now()
            || order["manual"]!=true && st(order, "status") == "待支付"
                && num(order,"expires")>now() && s.procurement.allows(uid, st(order, "id"))
                && (single || s.procurement == Procurement::Public)
        );
    }
    Ok(
        json!({"desk":desk::snapshot(db,Some(uid)).await?,"user":u["name"],"account":uid,"accountNo":number.get::<i64,_>(0),"username":number.get::<Option<String>,_>(1),"phone":number.get::<String,_>(2),"recharges":recharges,"serverTime":now(),"email":u["email"],"admin":u["admin"],"role":if u["admin"]==true{"管理员"}else{"个人用户"},
 "rechargeChannels":recharge::channels(db).await?,"alipay":epay::enabled(),"points":points,"balance":w["balance"],"frozen":w["frozen"],"funding":funding.as_str().unwrap_or_default(),"version":1,"next":0,
 "offers":offers,"resources":resources,"operations":operations,"orders":orders,"cart":cart,"flows":flows,"logs":[],"tickets":[],"notices":[],"reminders":{},"identity":null,"company":"","purchaseEnabled":s.procurement==Procurement::Public}),
    )
}
// A single statement reads order, bill, unit and ledger totals at the same instant.
// Never infer a refund, release or charge from a mismatch.
async fn discrepancies(db: &Pool) -> Result<Vec<String>> {
    Ok(scalar(
        r#"SELECT o.id FROM orders o
        LEFT JOIN invoices i ON i.order_id=o.id
        LEFT JOIN (SELECT j.order_id, SUM(j.price) AS total,
          SUM(IF(j.state='done',j.cost,0)) AS cost,
          SUM(IF(j.state='done',j.price,0)) AS delivered,
          SUM(IF(j.state IN ('working','ready','review','manual'),j.price,0)) AS held,
          SUM(IF(j.state IN ('released','cancelled'),j.price,0)) AS cancelled,
          SUM(IF(j.state='done' AND r.id IS NULL,1,0)) AS missing
          FROM jobs j LEFT JOIN instances r ON r.id=j.instance_id AND (j.uid=r.uid OR JSON_EXTRACT(r.body,'$._transferred')=true)
          GROUP BY j.order_id) a ON a.order_id=o.id
        LEFT JOIN (SELECT order_id, SUM(amount) AS net,SUM(delta_frozen) AS frozen
          FROM ledger WHERE order_id IS NOT NULL GROUP BY order_id) l ON l.order_id=o.id
        WHERE i.order_id IS NULL OR a.order_id IS NULL OR a.total<>o.total OR o.total<>i.total
          OR o.captured<>i.applied OR i.cancelled<>a.cancelled OR a.missing>0
          OR o.captured<>a.delivered OR o.held<>a.held OR o.cost<>a.cost
          OR (o.state NOT IN ('已取消','已过期') AND o.released<>a.cancelled)
          OR o.captured<>-COALESCE(l.net,0) OR o.held<>COALESCE(l.frozen,0)"#,
    )
    .fetch_all(db)
    .await?)
}
pub async fn overview(s: &App) -> Result<V> {
    let db = &s.db;
    let users=many(q("SELECT id,name,email,role_code AS role,balance,frozen,created FROM users JOIN wallets ON uid=id ORDER BY created DESC").fetch_all(db).await?,"id name email role","balance frozen created")?;
    let events=many(q("SELECT id,actor,action_name AS action,target,detail,created AS time FROM audit_events ORDER BY created DESC LIMIT 250").fetch_all(db).await?,"id actor action target detail","time")?;
    let credits=many(q("SELECT id,original_id AS originalId,uid AS userId,amount,kind,ref_no AS reference,reason,created AS time FROM credits ORDER BY created DESC").fetch_all(db).await?,"id originalId userId kind reference reason","amount time")?;
    let rows = q("SELECT j.id,j.unit_no AS unitNo,j.uid AS userId,j.order_id AS orderId,j.state AS status,j.step,j.remote_invoice AS externalId,j.err AS error,j.updated,j.cost,j.instance_id AS instanceId,j.receipt,j.payload,o.created FROM jobs j JOIN orders o ON o.id=j.order_id ORDER BY j.updated DESC").fetch_all(db).await?;
    let mut jobs = Vec::new();
    let mut pending_paid = 0i64;
    for r in rows {
        let mut job = data(
            &r,
            "id userId orderId status step externalId error instanceId",
            "updated cost unitNo",
        )?;
        if job["status"] == "manual" {
            let item = parse(r.get("payload"))?;
            job["fulfilment"] = item["_fulfilment"].clone();
            if num(&item,"trafficPackAmount") > 0 {
                job["trafficPackGB"] = item["trafficPackGB"].clone();
            }
            if num(&item, "dataDiskAmount") > 0 {
                job["dataDiskSummary"] = item["dataDiskSummary"].clone();
            }
        }
        let receipt = parse(r.get("receipt"))?;
        let open = matches!(st(&job, "status"), "ready" | "working" | "review" | "manual");
        let paid = receipt["paid"] == true;
        if open && paid {
            pending_paid += num(&job, "cost");
        }
        job["supplierPaid"] = json!(paid);
        job["overdue"] = json!(open && now() - r.get::<i64, _>("created") > 900_000);
        jobs.push(job);
    }
    let ledger=many(q("SELECT id,order_id AS orderId,uid AS userId,kind,label AS name,amount,delta_frozen AS deltaFrozen,balance,frozen,created AS time FROM ledger ORDER BY created DESC LIMIT 1000").fetch_all(db).await?,"id orderId userId kind name","amount deltaFrozen balance frozen time")?;
    let bills=many(q("SELECT i.order_id AS orderId,o.uid AS userId,o.label AS name,o.state AS status,i.total,i.applied,i.cancelled,o.created FROM invoices i JOIN orders o ON o.id=i.order_id ORDER BY o.created DESC").fetch_all(db).await?,"orderId userId name status","total applied cancelled created")?;
    let traffic=many(q("SELECT id,uid AS userId,instance_id AS instanceId,pack_gb AS gb,amount,state,created FROM traffic_orders WHERE state='pending' ORDER BY created").fetch_all(db).await?,"id userId instanceId state","gb amount created")?;
    let differences = discrepancies(db).await?;
    let offers = market::offers(s, true).await?;
    let orders = orders(db, None, None).await?;
    let instances = instances(db, None).await?;
    let sum = |k: &str| orders.iter().map(|o| num(o, k)).sum::<i64>();
    let c = setting(db, s.catalog_key).await?;
    let time: Option<i64> = scalar("SELECT updated FROM config_store WHERE item=?")
        .bind(s.catalog_key)
        .fetch_optional(db)
        .await?;
    let funding = setting(db, "funding").await?;
    Ok(
        json!({"traffic":traffic,"channels":{"epay":epay::enabled(),"identity":identity::enabled()},"desk":desk::snapshot(db,None).await?,"discrepancies":differences,"stats":{"users":users.len(),"offers":offers.len(),"orders":orders.len(),"sales":sum("captured"),"cost":sum("cost"),"pendingPaid":pending_paid,"held":sum("held")},
 "ownedMofang":secret("mofang-owned.json").is_some(),"supplierProfiles":rain::profiles(s).await?,"provider":{"name":s.provider_name,"internal":s.mofang,"configured":s.up.is_some()||cfg!(feature="lab"),"enabled":!cfg!(feature="lab")&&s.procurement!=Procurement::Closed,"trial":matches!(s.procurement,Procurement::Trial{..}),"lastSync":time,"reported":c["reported"],"total":c["items"].as_array().map_or(0,Vec::len),"error":""},
 "funding":funding.as_str().unwrap_or_default(),"users":users,"ledger":ledger,"bills":bills,"offers":offers,"orders":orders,"jobs":jobs,"audit":events,"instances":instances,"credits":credits}),
    )
}
