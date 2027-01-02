use crate::*;

fn rate(bps: i64) -> Result<i64> {
    if !(7500..=10000).contains(&bps) {
        return Err(fail(400,"INVALID_SUPPLY_RATE","供货支付比例须在 7500 至 10000 基点之间"));
    }
    Ok(bps)
}

fn issue() -> String {
    use rand::{distributions::Alphanumeric, Rng};
    let secret: String = rand::rngs::OsRng
        .sample_iter(Alphanumeric)
        .take(33)
        .map(char::from)
        .collect();
    format!("by_sup_{secret}")
}

fn digest(h: &HeaderMap) -> Result<String> {
    let auth = header_value(h, "authorization");
    let supply = header_value(h, "x-supply-key");
    let key = if auth.is_empty() {
        supply
    } else if supply.is_empty() {
        auth.strip_prefix("Bearer ").unwrap_or("")
    } else {
        ""
    };
    if key.len() != 40
        || !key
            .strip_prefix("by_sup_")
            .is_some_and(|x| x.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err(denied());
    }
    Ok(hash(key))
}

fn denied() -> anyhow::Error {
    fail(401, "SUPPLY_KEY", "供货密钥无效或已停用")
}

fn allowed(ids: &V, oid: &str) -> bool {
    ids.as_array().is_some_and(|a| a.iter().any(|id| id == oid))
}

fn day_start(at: i64) -> i64 {
    // Daily merchant limits reset at midnight in China.
    const OFFSET: i64 = 8 * 3600000;
    (at + OFFSET).div_euclid(86400000) * 86400000 - OFFSET
}

pub async fn admin_list_merchants(db: &Pool) -> Result<V> {
    let rows=q("SELECT m.id,m.uid,m.name,m.key_suffix AS keySuffix,m.status,m.discount_bps AS discountBps,m.daily_limit_fen AS dailyLimitFen,
        m.allowed_offers_json AS allowedOfferIds,m.note,m.created,m.updated,u.email FROM downstream_merchants m JOIN users u ON u.id=m.uid ORDER BY m.created DESC").fetch_all(db).await?;
    let mut merchants = views::many(
        rows,
        "id uid name keySuffix status allowedOfferIds note email",
        "discountBps dailyLimitFen created updated",
    )?;
    for m in &mut merchants {
        m["allowedOfferIds"] = parse(st(m, "allowedOfferIds").to_owned())?;
    }
    let recent = admin_orders(db, &json!({"pageSize":20})).await?;
    let total: i64 =
        scalar("SELECT CAST(COALESCE(SUM(amount_fen),0) AS SIGNED) FROM downstream_orders")
            .fetch_one(db)
            .await?;
    Ok(
        json!({"merchants":merchants,"recentOrders":recent["orders"],"summary":{"merchantCount":merchants.len(),
        "activeCount":merchants.iter().filter(|x|x["status"]=="active").count(),"orderCount":recent["total"],"amountFen":total}}),
    )
}

pub async fn admin_save_merchant(s: &App, uid: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, uid, v).await?;
    let mut t = s.db.begin().await?;
    let create = v.get("id").is_none_or(|x| x.is_null() || x == "");
    let mid = if create {
        id("D")
    } else {
        field(v, "id", 40)?.to_owned()
    };
    let mut m = if create {
        json!({"status":"active","discountBps":8500,"dailyLimitFen":500000,"allowedOfferIds":[],"note":""})
    } else {
        let r=q("SELECT uid,name,status,discount_bps,daily_limit_fen,allowed_offers_json,note FROM downstream_merchants WHERE id=? FOR UPDATE")
            .bind(&mid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
        json!({"uid":r.try_get::<String,_>(0)?,"name":r.try_get::<String,_>(1)?,"status":r.try_get::<String,_>(2)?,
            "discountBps":r.try_get::<i64,_>(3)?,"dailyLimitFen":r.try_get::<i64,_>(4)?,"allowedOfferIds":parse(r.try_get(5)?)?,"note":r.try_get::<String,_>(6)?})
    };
    if !create && v.get("uid").is_some_and(|id| id != &m["uid"]) {
        return Err(bad("不可更改已绑定的客户"));
    }
    for k in [
        "name",
        "uid",
        "status",
        "discountBps",
        "dailyLimitFen",
        "allowedOfferIds",
        "note",
    ] {
        if let Some(value) = v.get(k) {
            m[k] = value.clone();
        }
    }
    let customer = field(&m, "uid", 40)?;
    let name = field(&m, "name", 80)?;
    let status = field(&m, "status", 20)?;
    let bps = rate(num(&m, "discountBps"))?;
    let limit = m["dailyLimitFen"]
        .as_i64()
        .filter(|x| (0..=1_000_000_000_000).contains(x))
        .ok_or_else(|| bad("每日限额无效"))?;
    let note = st(&m, "note");
    if !matches!(status, "active" | "disabled" | "suspended") || note.chars().count() > 300 {
        return Err(bad("状态或备注无效"));
    }
    q("SELECT u.id FROM users u JOIN wallets w ON w.uid=u.id WHERE u.id=? AND u.role_code='user' FOR UPDATE")
        .bind(customer).fetch_optional(&mut *t).await?.ok_or_else(||bad("请绑定有效客户"))?;
    let ids = vals(&m["allowedOfferIds"])?;
    if ids.len() > 500 {
        return Err(bad("授权商品过多"));
    }
    for x in ids {
        let oid = x.as_str().ok_or_else(missing)?.into_checked(40)?;
        q("SELECT id FROM offers WHERE id=?")
            .bind(oid)
            .fetch_optional(&mut *t)
            .await?
            .ok_or_else(missing)?;
    }
    let plain = (create || v["rotateKey"] == true).then(issue);
    let hashed = plain.as_ref().map(hash);
    let suffix = plain.as_ref().map(|x| &x[x.len() - 6..]);
    let at = now();
    if create {
        q("INSERT INTO downstream_merchants(id,uid,name,api_key_hash,key_suffix,status,discount_bps,daily_limit_fen,allowed_offers_json,note,created,updated) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(&mid).bind(customer).bind(name).bind(hashed).bind(suffix).bind(status).bind(bps).bind(limit).bind(m["allowedOfferIds"].to_string()).bind(note).bind(at).bind(at).execute(&mut *t).await?;
    } else {
        q("UPDATE downstream_merchants SET name=?,api_key_hash=COALESCE(?,api_key_hash),key_suffix=COALESCE(?,key_suffix),status=?,discount_bps=?,daily_limit_fen=?,allowed_offers_json=?,note=?,updated=? WHERE id=?")
            .bind(name).bind(hashed).bind(suffix).bind(status).bind(bps).bind(limit).bind(m["allowedOfferIds"].to_string()).bind(note).bind(at).bind(&mid).execute(&mut *t).await?;
    }
    audit(
        &mut t,
        uid,
        "供货商户设置",
        &mid,
        &format!(
            "{customer} / {status} / {bps} / {limit} / rotate={}",
            plain.is_some()
        ),
    )
    .await?;
    t.commit().await?;
    let mut out = json!({"id":mid,"uid":customer,"status":status});
    if let Some(key) = plain {
        out["apiKey"] = json!(key);
    }
    Ok(out)
}

// MySQL 5.7 marks JSON_UNQUOTE as binary. Return text so SQLx can decode
// both pending mappings and fulfilled instances through views::many.
const MAPPING:&str="SELECT d.id,d.merchant_id AS merchantId,d.external_order_no AS externalOrderId,d.external_order_no AS externalOrderNo,d.local_order_id AS localOrderId,
    COALESCE(NULLIF(d.instance_id,''),j.instance_id,'') AS instanceId,d.amount_fen AS amountFen,COALESCE(o.state,d.status) AS status,
    CAST(COALESCE(JSON_UNQUOTE(JSON_EXTRACT(i.body,'$.status')),'') AS CHAR CHARACTER SET utf8mb4) COLLATE utf8mb4_unicode_ci AS instanceStatus,
    d.created,GREATEST(d.updated,COALESCE(j.updated,0)) AS updated
    FROM downstream_orders d LEFT JOIN orders o ON o.id=d.local_order_id LEFT JOIN jobs j ON j.order_id=o.id AND j.unit_no=1
    LEFT JOIN instances i ON i.id=COALESCE(NULLIF(d.instance_id,''),j.instance_id) AND i.uid=o.uid";

fn mappings(rows: Vec<MySqlRow>) -> Result<Vec<V>> {
    views::many(
        rows,
        "id merchantId externalOrderId externalOrderNo localOrderId instanceId status instanceStatus",
        "amountFen created updated",
    )
}

pub async fn admin_orders(db: &Pool, v: &V) -> Result<V> {
    let page = num(v, "page").clamp(1, 1_000_000);
    let size = v["pageSize"].as_i64().unwrap_or(20).clamp(1, 100);
    let mid = st(v, "merchantId");
    let total: i64 = scalar("SELECT COUNT(*) FROM downstream_orders WHERE (?='' OR merchant_id=?)")
        .bind(mid)
        .bind(mid)
        .fetch_one(db)
        .await?;
    let rows=q(&format!("{MAPPING} WHERE (?='' OR d.merchant_id=?) ORDER BY d.created DESC,d.id DESC LIMIT ? OFFSET ?"))
        .bind(mid).bind(mid).bind(size).bind((page-1)*size).fetch_all(db).await?;
    Ok(json!({"orders":mappings(rows)?,"page":page,"pageSize":size,"total":total}))
}

struct Merchant {
    id: String,
    uid: String,
    bps: i64,
    limit: i64,
    ids: V,
}

async fn merchant(t: &mut Tx<'_>, token: &str, lock: bool) -> Result<Merchant> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    let r=q(&format!("SELECT m.id,m.uid,m.discount_bps,m.daily_limit_fen,m.allowed_offers_json FROM downstream_merchants m
        JOIN users u ON u.id=m.uid LEFT JOIN customer_profiles p ON p.uid=m.uid LEFT JOIN customer_restrictions c ON c.uid=m.uid
        WHERE m.api_key_hash=? AND m.status='active' AND u.role_code='user' AND COALESCE(p.disabled,0)=0 AND COALESCE(c.block_api,0)=0{suffix}"))
        .bind(token).fetch_optional(&mut **t).await?.ok_or_else(denied)?;
    Ok(Merchant {
        id: r.try_get(0)?,
        uid: r.try_get(1)?,
        bps: rate(r.try_get(2)?)?,
        limit: r.try_get(3)?,
        ids: parse(r.try_get(4)?)?,
    })
}

async fn spend(t: &mut Tx<'_>, mid: &str, at: i64) -> Result<i64> {
    Ok(scalar("SELECT CAST(COALESCE(SUM(amount_fen),0) AS SIGNED) FROM downstream_orders WHERE merchant_id=? AND created>=?")
        .bind(mid).bind(day_start(at)).fetch_one(&mut **t).await?)
}

async fn mapping(t: &mut Tx<'_>, mid: &str, external: &str) -> Result<Option<V>> {
    let rows = q(&format!(
        "{MAPPING} WHERE d.merchant_id=? AND d.external_order_no=?"
    ))
    .bind(mid)
    .bind(external)
    .fetch_all(&mut **t)
    .await?;
    Ok(mappings(rows)?.pop())
}

async fn catalog(s: &App, m: &Merchant) -> Result<V> {
    if rain::after::only(){return Ok(json!({"offers":[],"discountBps":m.bps}))}
    let mut out = vec![];
    let entries = setting(&s.db, "rain.entry").await?;
    for raw in scalar::<_, String>("SELECT body FROM offers ORDER BY id")
        .fetch_all(&s.db)
        .await?
    {
        let mut o = parse(raw)?;
        if !allowed(&m.ids, st(&o, "id"))
            || !commerce_ops::visible(&o, false)
            || (o["merchant"] != s.merchant && o["merchant"] != rain::MERCHANT)
        {
            continue;
        }
        let entry = num(&entries[st(&o, "pid")], "price");
        if o["mode"] == "retail" && o["periods"][0]["code"] == "monthly" && entry > 0 {
            o["periods"][0]["price"] = json!(entry);
        }
        let mut item = market::public_display(s, o).await?;
        if let Some(periods) = item["periods"].as_array_mut() {
            for p in periods {
                p["publicPriceFen"] = p["price"].clone();
                p["price"] = json!(pricing::apply_rate_bps(num(p, "price"), m.bps));
                p["wholesalePriceFen"] = p["price"].clone();
            }
        }
        item["wholesalePriceFen"] = item["periods"][0]["price"].clone();
        out.push(item);
    }
    Ok(json!({"offers":out,"discountBps":m.bps}))
}

// One machine per external order keeps the external-to-instance mapping unambiguous.
async fn quote(s: &App, m: &Merchant, v: &V) -> Result<V> {
    let oid = field(v, "offerId", 40)?;
    if !allowed(&m.ids, oid) {
        return Err(fail(403, "OFFER_DENIED", "未授权该商品"));
    }
    if v.get("quantity").is_some_and(|n| n != 1) {
        return Err(bad("每个外部订单限一台实例"));
    }
    let mut o = market::fetch(s, oid).await?;
    if rain::after::is(&o)||!commerce_ops::visible(&o, true)
        || o["id"] != oid
        || v.get("version").is_some_and(|x| x != &o["version"])
    {
        return Err(conflict());
    }
    let mut request = v.clone();
    request["version"] = o["version"].clone();
    let period = v["period"]
        .as_str()
        .unwrap_or_else(|| st(&o["periods"][0], "code"));
    let alias = v["name"].as_str().unwrap_or("供货实例").into_checked(64)?;
    if alias.chars().any(char::is_control) {
        return Err(bad("实例名称无效"));
    }
    let mut a = json!({"offerId":oid,"version":o["version"],"period":period,"quantity":1,"options":v["options"],
        "name":format!("by-{:08x}",rand::random::<u32>()),"_alias":alias,"offerName":o["name"],"type":"rcs",
        "spec":o["spec"],"summary":o["spec"],"region":o["region"],"_merchant":o["merchant"],"_pid":o["pid"],"currency":"CNY"});
    let plugins::UnitPrice {
        cost,
        setup,
        recurring,
    } = plugins::price(s, &mut o, &request, &mut a).await?;
    let disk = num(&a, "dataDiskAmount");
    let unit = pricing::apply_rate_bps(recurring - disk, m.bps) + disk;
    let amount = unit + setup;
    if !(1..=1_000_000_000).contains(&amount)
        || cost <= 0
        || setup < 0
        || disk < 0
        || disk > recurring
    {
        return Err(conflict());
    }
    if a["family"].is_string() {
        a["type"] = a["family"].clone();
    }
    a.as_object_mut().ok_or_else(conflict)?.extend(json!({"listPrice":recurring+setup,"listAmount":recurring+setup,
        "unitSetup":setup,"unitRecurring":unit,"amount":amount,"amountFen":amount,"wholesalePriceFen":amount,
        "payRateBps":m.bps,"_cost":cost+setup,"unitPricesFen":[amount]}).as_object().ok_or_else(conflict)?.clone());
    Ok(a)
}

fn external_id(v: &V) -> Result<&str> {
    let read = |key: &str| v.get(key).map(|x| x.as_str().map(str::trim).ok_or_else(||fail(400,"INVALID_ORDER_ID","外部订单号无效"))).transpose();
    let (id,legacy) = (read("externalOrderId")?,read("externalOrderNo")?);
    if id.is_some() && legacy.is_some() && id != legacy { return Err(fail(400,"ORDER_ID_MISMATCH","外部订单号不一致")); }
    external_no(id.or(legacy).unwrap_or_default())
}

fn external_no(raw: &str) -> Result<&str> {
    if raw.is_empty()
        || raw.len() > 80
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(bad("外部订单号无效"));
    }
    Ok(raw)
}

async fn purchase(
    s: &App,
    token: &str,
    initial: &Merchant,
    v: &V,
    external: Option<&str>,
) -> Result<V> {
    // Supplier requests may be slow. Revalidate authorization and price under lock afterwards.
    let mut line = quote(s, initial, v).await?;
    let mut t = s.db.begin().await?;
    let m = merchant(&mut t, token, true).await?;
    if m.id != initial.id
        || m.uid != initial.uid
        || m.bps != initial.bps
        || !allowed(&m.ids, st(&line, "offerId"))
    {
        return Err(conflict());
    }
    if let Some(no) = external {
        if let Some(old) = mapping(&mut t, &m.id, no).await? {
            return Ok(old);
        }
    }
    let offer = parse(
        scalar("SELECT body FROM offers WHERE id=? FOR UPDATE")
            .bind(st(&line, "offerId"))
            .fetch_one(&mut *t)
            .await?,
    )?;
    if rain::after::is(&offer)||offer["version"] != line["version"] || !commerce_ops::visible(&offer, true) {
        return Err(conflict());
    }
    site_ops::check_maintenance_in_tx(&mut t).await?;
    commerce_ops::order_gate(&mut t, &m.uid, &offer, 1).await?;
    let amount = num(&line, "amount");
    let cost = num(&line, "_cost");
    if amount < cost { return Err(fail(409,"BELOW_COST","供货价低于成本")); }
    pricing::guard_job(&mut t, &line, cost, amount).await?;
    let Some(no) = external else {
        return Ok(market::public_line(line));
    };
    if v.get("amountFen")
        .is_some_and(|x| x.as_i64() != Some(amount))
    {
        return Err(fail(409, "PRICE_CHANGED", "请重新报价"));
    }
    let at = now();
    if spend(&mut t, &m.id, at).await? > m.limit - amount {
        return Err(fail(409, "DAILY_LIMIT", "超过商户每日限额"));
    }
    let oid = id("B");
    let jid = id("J");
    let manual = checkout::supported(&line);
    if manual {
        if amount > 100_000_000 {
            return Err(bad("超出单笔支付限额"));
        }
        checkout::available(&mut t, std::slice::from_ref(&line), false).await?;
    } else if line["_merchant"] == rain::MERCHANT
        || !s.procurement.allows(&m.uid, &oid)
        || cost > s.limit
    {
        return Err(fail(403, "NOT_OPEN", "该商品尚未开放采购或超出采购限额"));
    }
    if !manual && !cfg!(feature="lab") {
        gate::reserve(&mut t,s,&jid,&m.uid,&oid,&line,"api",cost).await?;
    }
    line["invoice"] =
        json!({"total":amount,"listTotal":line["listAmount"],"discountFen":0,"couponCode":""});
    q("INSERT INTO orders(id,uid,label,kind,state,total,items,created,expires) VALUES(?,?,?,'新购','待支付',?,?,?,?)")
        .bind(&oid).bind(&m.uid).bind(st(&line,"_alias")).bind(amount).bind(json!([line]).to_string()).bind(at).bind(at+86400000).execute(&mut *t).await?;
    q("INSERT INTO invoices(order_id,total) VALUES(?,?)")
        .bind(&oid)
        .bind(amount)
        .execute(&mut *t)
        .await?;
    q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,updated,due) VALUES(?,?,?,1,?,?,'unpaid','待支付',?,'{}',?,?)")
        .bind(&jid).bind(&oid).bind(&m.uid).bind(amount).bind(cost).bind(line.to_string()).bind(at).bind(at).execute(&mut *t).await?;
    if manual {
        checkout::hold(&mut t, &m.uid, &oid, amount, "供货余额支付").await?;
    } else {
        sales::post(
            &mut t,
            &m.uid,
            &format!("hold-{jid}"),
            Some(&oid),
            "冻结",
            "供货余额支付",
            0,
            amount,
        )
        .await?;
        q("UPDATE orders SET state='已冻结',held=total WHERE id=?")
            .bind(&oid)
            .execute(&mut *t)
            .await?;
        q("UPDATE jobs SET state='ready',step='待采购' WHERE id=?")
            .bind(&jid)
            .execute(&mut *t)
            .await?;
    }
    q("INSERT INTO downstream_orders(id,merchant_id,external_order_no,local_order_id,amount_fen,status,created,updated) VALUES(?,?,?,?,?,'paid',?,?)")
        .bind(id("D")).bind(&m.id).bind(no).bind(&oid).bind(amount).bind(at).bind(at).execute(&mut *t).await?;
    audit(
        &mut t,
        &m.uid,
        "下游供货下单",
        &oid,
        &format!("{} / {no} / {amount}", m.id),
    )
    .await?;
    let out = mapping(&mut t, &m.id, no).await?.ok_or_else(conflict)?;
    t.commit().await?;
    Ok(out)
}

pub fn canonical_route(route: &str) -> &str {
    let path = route.trim_matches('/');
    let path = path.strip_prefix("api/v1/").unwrap_or(path);
    path.strip_prefix("supply/").unwrap_or(path)
}

pub async fn supply_dispatch(
    s: &App,
    h: &HeaderMap,
    method: &str,
    route: &str,
    _key: &str,
    v: &V,
) -> Result<Response> {
    let token = digest(h)?;
    let mut t = s.db.begin().await?;
    let m = merchant(&mut t, &token, false).await?;
    auth::throttle(format!("supply:{}", m.id), 60)?;
    let path = canonical_route(route);
    if method=="POST" && path=="orders" {
        if q("SELECT uid FROM customer_restrictions WHERE uid=? AND block_order=1")
            .bind(&m.uid).fetch_optional(&mut *t).await?.is_some() {
            return Err(fail(403,"ORDER_BLOCKED","账户已限制下单"));
        }
    }
    let parts = path.split('/').collect::<Vec<_>>();
    let out = match (method, parts.as_slice()) {
        ("GET", ["balance"]) => {
            let balance: i64 = scalar("SELECT balance FROM wallets WHERE uid=?")
                .bind(&m.uid)
                .fetch_one(&mut *t)
                .await?;
            json!({"balanceFen":balance,"dailyLimitFen":m.limit,"todaySpendFen":spend(&mut t,&m.id,now()).await?})
        }
        ("GET", ["catalog"]) => {
            t.rollback().await?;
            catalog(s, &m).await?
        }
        ("GET", ["orders", no]) => mapping(&mut t, &m.id, external_no(no)?)
            .await?
            .ok_or_else(missing)?,
        ("POST", ["quote"]) => {
            t.rollback().await?;
            purchase(s, &token, &m, v, None).await?
        }
        ("POST", ["orders"]) => {
            let no = external_id(v)?;
            if let Some(old) = mapping(&mut t, &m.id, no).await? {
                old
            } else {
                t.rollback().await?;
                purchase(s, &token, &m, v, Some(no)).await?
            }
        }
        _ => return Err(missing()),
    };
    Ok(Json(out).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_credentials() {
        let key = issue();
        assert_eq!(key.len(), 40);
        assert_ne!(key, issue());
        let mut h = HeaderMap::new();
        assert!(digest(&h).is_err());
        h.insert("authorization", "Bearer by_123".parse().unwrap());
        assert!(digest(&h).is_err());
        h.insert("authorization", format!("Bearer {key}").parse().unwrap());
        assert_eq!(digest(&h).unwrap(), hash(&key));
        h.insert("x-supply-key", key.parse().unwrap());
        assert!(digest(&h).is_err());
        h.remove("authorization");
        assert_eq!(digest(&h).unwrap().len(), 64);
        assert_eq!(digest(&h).unwrap(), hash(key));
    }
    #[test]
    fn price_and_whitelist() {
        for n in [0, 7499, 10001] {
            assert!(rate(n).is_err());
        }
        assert_eq!(pricing::apply_rate_bps(101, rate(7500).unwrap()), 76);
        assert_eq!(rate(10000).unwrap(), 10000);
        assert!(!allowed(&json!([]), "P1"));
        assert!(!allowed(&json!(["P10"]), "P1"));
        assert!(allowed(&json!(["P1"]), "P1"));
    }
    #[test]
    fn reset_and_external_id() {
        assert_eq!(external_id(&json!({"externalOrderId":" a ","externalOrderNo":"a"})).unwrap(),"a");
        assert!(external_id(&json!({"externalOrderId":"a","externalOrderNo":"b"})).is_err());
        assert_eq!(day_start(16 * 3600000 - 1), -8 * 3600000);
        assert_eq!(day_start(16 * 3600000), 16 * 3600000);
        assert!(external_no("abc_01-9").is_ok());
        for x in ["", "a/b", "a b", &"x".repeat(81)] {
            assert!(external_no(x).is_err());
        }
    }
}
