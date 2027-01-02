use crate::*;
use std::{collections::BTreeSet, sync::OnceLock};

const SETTINGS: &str = "exchange.settings";
const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
const MAX: i64 = 100_000_000;

fn settings(raw: &V) -> Result<V> {
    let mut c = json!({"enabled":true,"requireReview":true,"pushEnabled":true,"allowFreePush":true,
        "feeBps":0,"minFeeFen":0,"listingHours":72,"minRemainHours":24,
        "minAskFen":1,"maxAskFen":MAX,"allowedProviders":["ownedMofang"]});
    if !raw.is_null() && !raw.is_object() {
        return Err(bad("交易配置格式错误"));
    }
    for (k, x) in c.as_object_mut().unwrap() {
        if let Some(y) = raw.get(k) {
            if x.is_boolean() && !y.is_boolean() {
                return Err(bad("交易开关格式错误"));
            }
            *x = y.clone();
        }
    }
    for (k, min, max) in [
        ("feeBps", 0, 3000),
        ("minFeeFen", 0, MAX),
        ("listingHours", 6, 720),
        ("minRemainHours", 0, 87600),
        ("minAskFen", 1, MAX),
        ("maxAskFen", 1, MAX),
    ] {
        if !c[k].as_i64().is_some_and(|x| (min..=max).contains(&x)) {
            return Err(bad("交易配置数值超出范围"));
        }
    }
    let p = vals(&c["allowedProviders"])?;
    if num(&c, "minAskFen") > num(&c, "maxAskFen")
        || p.len() > 3
        || p.iter()
            .enumerate()
            .any(|(i, x)| !matches!(x.as_str(), Some("ownedMofang" | "mofang" | "rainyun")) || p[..i].contains(x))
    {
        return Err(bad("请检查交易价格范围及供应商"));
    }
    Ok(c)
}
pub async fn get_settings(db: &Pool) -> Result<V> {
    settings(&setting(db, SETTINGS).await?)
}
async fn policy(t: &mut Tx<'_>) -> Result<V> {
    let raw: Option<String> = scalar("SELECT body FROM config_store WHERE item=? LOCK IN SHARE MODE")
        .bind(SETTINGS)
        .fetch_optional(&mut **t)
        .await?;
    settings(&raw.map(parse).transpose()?.unwrap_or(V::Null))
}
pub async fn save_settings(s: &App, uid: &str, v: &V) -> Result<V> {
    let mut t = s.db.begin().await?;
    let mut c = settings(&desk::locked(&mut t, SETTINGS).await?)?;
    for (k, x) in v.as_object().ok_or_else(|| bad("交易配置格式错误"))? {
        if c.get(k).is_some() {
            c[k] = x.clone();
        }
    }
    let c = settings(&c)?;
    save(&mut t, SETTINGS, &c).await?;
    audit(&mut t, uid, "交易设置", SETTINGS, &c.to_string()).await?;
    t.commit().await?;
    Ok(c)
}
fn quote(c: &V, mode: &str, price: i64) -> Result<(i64, i64)> {
    if c["enabled"] != true || (mode == "push" && c["pushEnabled"] != true) {
        return Err(bad("交易或定向 Push 未开放"));
    }
    if price == 0 && mode == "push" && c["allowFreePush"] == true {
        return Ok((0, 0));
    }
    if !(num(c, "minAskFen")..=num(c, "maxAskFen")).contains(&price) {
        return Err(bad("转让价格超出允许范围"));
    }
    let fee = num(c, "minFeeFen")
        .max((price * num(c, "feeBps") + 5000) / 10000)
        .min(price - 1);
    Ok((fee, price - fee))
}
fn check_fee(v: &V, fee: i64) -> Result<()> {
    if v.get("expectedFeeFen").is_some_and(|x| x.as_i64() != Some(fee)) {
        return Err(fail(409, "CONFLICT", "市场手续费规则已变更，请刷新核对预计到账后重新提交"));
    }
    Ok(())
}
fn check_review(v: &V, updated: i64, ask: i64) -> Result<()> {
    if v.get("expectedUpdated").is_some_and(|x| x.as_i64() != Some(updated))
        || v.get("expectedAsk").is_some_and(|x| x.as_i64() != Some(ask))
    {
        return Err(fail(409, "CONFLICT", "挂牌价格或备注在审核期间已变动，请刷新后重新核对"));
    }
    Ok(())
}
fn clean(x: &str, max: usize) -> Result<&str> {
    static UNSAFE: OnceLock<regex::Regex> = OnceLock::new();
    let pattern=UNSAFE.get_or_init(||regex::Regex::new(r"(?i)(?:[0-9]{1,3}\s*[.。．]\s*){3}[0-9]{1,3}|::|(?:[a-f0-9]{1,4}:){3}|ssh-|private key|password|密码|密钥|root\s*[:=@]|[<>@]").unwrap());
    if x.chars().any(char::is_control) || x.chars().count() > max || pattern.is_match(x) {
        return Err(bad("请使用简短纯文本，不得包含地址、凭据或控制字符"));
    }
    Ok(x.trim())
}
fn remark(v: &V) -> Result<&str> {
    clean(v["remark"].as_str().ok_or_else(|| bad("备注格式错误"))?, 200)
}
fn text(x: &str, limit: usize) -> String {
    clean(x, 4096).unwrap_or("").chars().take(limit).collect()
}
fn provider(o: &V) -> &'static str {
    match st(o, "merchant") {
        "ownedMofang" => "ownedMofang",
        "rainyun" => "rainyun",
        "mofang" => "mofang",
        x if x.len() == 64 && x.bytes().all(|b| b.is_ascii_hexdigit()) => "mofang",
        _ => "unknown",
    }
}
fn specs(o: &V, p: &str) -> V {
    let metric = |keys: &[&str]| {
        [o, &o["specs"], &o["spec"], &o["options"]]
            .iter()
            .find_map(|obj| {
                keys.iter().find_map(|&k| {
                    let x = &obj[k];
                    x.as_i64()
                        .or_else(|| x.as_str()?.parse().ok())
                        .filter(|n| (0..=i32::MAX as i64).contains(n))
                })
            })
            .unwrap_or(0)
    };
    let label = |k: &str, n| text(o[k].as_str().unwrap_or_else(|| st(&o["specs"], k)), n);
    let name = text(o["spec"].as_str().unwrap_or_else(|| st(o, "name")), 72);
    json!({"provider":p,"name":if name.is_empty(){"云服务器"}else{&name},
        "region":label("region",64),"zone":label("zone",32),"line":label("line",64),"image":label("image",96),
        "cpu":metric(&["cpu","cores","cpuCores"]),"memoryGb":metric(&["memoryGb","memoryGB","memory","ram"]),
        "diskGb":metric(&["diskGb","diskGB","disk","system_disk_size"]),
        "bandwidthMbps":metric(&["bandwidthMbps","bandwidth","bw","net_out"]),
        "trafficGb":metric(&["trafficGb","trafficGB","traffic","initialTrafficGB"]),
        "renewFen":metric(&["stockRate","renewFen","rate"]),
        "renewable":o["policy"]["renew"].as_bool().or(o["renewable"].as_bool()).or(o["renew"].as_bool()).unwrap_or(false),
        "expiresAt":o["expires"].as_i64().unwrap_or_else(||num(o,"expiresAt"))})
}
fn costs(price: i64, ms: i64) -> (i64, i64) {
    if ms <= 0 {
        return (0, 0);
    }
    let cost = |days: i128| {
        ((price as i128 * days * DAY as i128 + ms as i128 / 2) / ms as i128).clamp(0, i64::MAX as i128) as i64
    };
    (cost(1), cost(30))
}
fn label(role: &str, uid: &str, no: Option<i64>) -> String {
    format!(
        "{role} #{}",
        no.map(|n| n.to_string())
            .unwrap_or_else(|| hash(uid)[..8].to_owned())
    )
}
fn reason(o: &V, c: &V, ts: i64, busy: bool, new: bool) -> Option<&'static str> {
    if rain::after::restricted(o){return Some("售后期内无法转让")}
    if o["merchant"]=="native"{return Some("自营主机暂不支持转让")}
    let p = provider(o);
    if c["enabled"] != true {
        return Some("交易市场未开放");
    }
    if !c["allowedProviders"].as_array()?.iter().any(|x| x == p) {
        return Some("该实例暂未开放转让");
    }
    if busy || !o["_awaiting"].is_null() || (new && !o["listing"].is_null()) {
        return Some("实例已锁定或有待处理操作");
    }
    if !matches!(st(o, "status"), "已激活" | "运行中") || st(o, "externalId").is_empty() {
        return Some("实例未激活或未绑定");
    }
    if p == "ownedMofang"
        && (o["status"] != "已激活"
            || !matches!(st(o, "powerStatus"), "on" | "off")
            || o["policy"]["power"] != true)
    {
        return Some("自有实例电源不可用");
    }
    if num(o, "expires") <= ts + if new { num(c, "minRemainHours") * HOUR } else { 0 } {
        return Some("剩余租期不足");
    }
    None
}
pub async fn eligible(db: &Pool, uid: &str) -> Result<V> {
    let c = get_settings(db).await?;
    let ts = now();
    let mut out = vec![];
    for r in q("SELECT i.id,i.body,i.pending,CAST(EXISTS(SELECT 1 FROM operations WHERE instance_id=i.id AND state='处理中') AS SIGNED) busy FROM instances i WHERE uid=? ORDER BY updated DESC")
        .bind(uid).fetch_all(db).await?{
        let o=parse(r.get("body"))?;
        let mut x=specs(&o,provider(&o));
        x.as_object_mut().unwrap().remove("provider");
        let busy=r.get::<Option<String>,_>("pending").is_some() || r.get::<i64,_>("busy")!=0;
        let why=reason(&o,&c,ts,busy,true);
        let value=(num(&x,"renewFen") as i128*num(&x,"expiresAt").saturating_sub(ts).max(0) as i128/(30*DAY) as i128) as i64;
        out.push(json!({"instanceId":r.get::<String,_>("id"),"name":x["name"],
            "region":x["region"],"zone":x["zone"],"image":x["image"],"expires":x["expiresAt"],
            "rate":x["renewFen"],"renew":x["renewable"],"specs":x,"eligible":why.is_none(),"reason":why.unwrap_or(""),"estimatedValueFen":value}));
    }
    Ok(json!(out))
}

const SELECT:&str="SELECT e.*,m.mode,m.provider,m.target_uid,m.target_label,m.specs_json,m.fee_bps,m.fee_fen,m.remark,m.reject_reason,m.sold_at,
    sn.account_no seller_no,bn.account_no buyer_no FROM exchange_items e
    LEFT JOIN exchange_meta m ON m.listing_id=e.id COLLATE utf8mb4_unicode_ci
    LEFT JOIN account_numbers sn ON sn.uid=e.seller LEFT JOIN account_numbers bn ON bn.uid=e.buyer";
fn project(r: &MySqlRow, uid: &str, staff: bool, ts: i64) -> Result<V> {
    let terms = parse(r.get("terms"))?;
    let seller: String = r.get("seller");
    let buyer: Option<String> = r.get("buyer");
    let mut mode = r
        .get::<Option<String>, _>("mode")
        .unwrap_or_else(|| "public".into());
    // Missing metadata is public only for legacy or explicitly public rows.
    if terms["mode"] == "push" {
        mode = "push".into();
    }
    let p = r
        .get::<Option<String>, _>("provider")
        .unwrap_or_else(|| "ownedMofang".into());
    let raw = r.get::<Option<String>, _>("specs_json").map(parse).transpose()?;
    let x = specs(raw.as_ref().unwrap_or(&terms), &p);
    let price = num(&terms, "ask");
    let fee = r.get::<Option<i64>, _>("fee_fen").unwrap_or(0);
    let remain = num(&terms, "expires").saturating_sub(ts).max(0);
    let (daily, monthly) = costs(price, remain);
    let mine = seller == uid;
    let bought = buyer.as_deref() == Some(uid);
    let target =
        mode == "push" && !uid.is_empty() && r.get::<Option<String>, _>("target_uid").as_deref() == Some(uid);
    let mut item = json!({"id":r.get::<String,_>("id"),"state":r.get::<String,_>("state"),
        "soldAt":r.get::<Option<i64>,_>("sold_at"),"updated":r.get::<i64,_>("updated"),
        "deadline":r.get::<i64,_>("deadline"),"created":r.get::<i64,_>("created"),"mine":mine,
        "mode":mode,"provider":p,"specs":x,"name":x["name"],"region":x["region"],"image":x["image"],
        "expires":num(&terms,"expires"),"rate":x["renewFen"],"renew":x["renewable"],"ask":price,
        "remainingDays":(remain as f64*10.0/DAY as f64).round()/10.0,"dailyCostFen":daily,"monthlyEqFen":monthly,
        "renewDiffFen":(x["renewable"]==true && num(&x,"renewFen")>0).then(||monthly-num(&x,"renewFen")),
        "feeBps":r.get::<Option<i32>,_>("fee_bps").unwrap_or(0),"feeFen":fee,"sellerNetFen":price-fee,
        "sellerLabel":label("卖家",&seller,r.get("seller_no")),"targetLabel":"","isTarget":target,
        "remark":text(&r.get::<Option<String>,_>("remark").unwrap_or_default(),200),"rejectReason":""});
    if mine || bought || target || staff {
        item["rejectReason"] = json!(r.get::<Option<String>, _>("reject_reason").unwrap_or_default());
        if mode == "push" {
            item["targetLabel"] = json!(r.get::<Option<String>, _>("target_label").unwrap_or_default());
        }
    }
    if bought || staff {
        item["orderId"] = json!(r.get::<Option<String>, _>("order_id"));
        item["instanceId"] = json!(r.get::<String, _>("rid"));
    }
    if staff {
        item["seller"] = json!(seller);
        item["buyer"] = json!(buyer);
        item["buyerLabel"] = json!(buyer.as_ref().map(|b| label("买家", b, r.get("buyer_no"))));
    }
    if !staff{
        item.as_object_mut().unwrap().remove("provider");
        item["specs"].as_object_mut().unwrap().remove("provider");
    }
    Ok(item)
}
async fn visible(
    db: &Pool,
    uid: &str,
    staff: bool,
    open: bool,
    lid: Option<&str>,
    ts: i64,
) -> Result<Vec<V>> {
    let sql = format!(
        "{SELECT} WHERE (? IS NULL OR e.id=?) AND
        (? OR e.seller=? OR e.buyer=? OR (m.mode='push' AND m.target_uid=?) OR
        (COALESCE(m.mode,'public')='public' AND e.state='listed' AND e.deadline>?))
        AND (? OR COALESCE(m.mode,'public')='public') ORDER BY e.created DESC,e.id DESC"
    );
    let rows = q(&sql)
        .bind(lid)
        .bind(lid)
        .bind(staff)
        .bind(uid)
        .bind(uid)
        .bind(uid)
        .bind(ts)
        .bind(!open)
        .fetch_all(db)
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let item = project(&row, uid, staff, ts)?;
        if item["mode"] != "public"
            && (open || !(staff || item["mine"] == true || item["isTarget"] == true || item["orderId"].is_string()))
        {
            continue;
        }
        items.push(item);
    }
    Ok(items)
}
pub async fn list(db: &Pool, uid: &str, staff: bool) -> Result<V> {
    Ok(V::Array(visible(db, uid, staff, false, None, now()).await?))
}
pub async fn open_list(db: &Pool, uid: &str) -> Result<V> {
    Ok(V::Array(visible(db, uid, false, true, None, now()).await?))
}
pub async fn detail(db: &Pool, uid: &str, staff: bool, lid: &str) -> Result<V> {
    let mut item = visible(db, uid, staff, false, Some(lid), now())
        .await?
        .pop()
        .ok_or_else(missing)?;
    let mut events = vec![];
    if staff || item["mine"] == true || item["isTarget"] == true || item["orderId"].is_string() {
        for r in q("SELECT action,detail,created FROM exchange_events WHERE listing_id=? ORDER BY created,id")
            .bind(lid)
            .fetch_all(db)
            .await?
        {
            events.push(json!({"action":r.get::<String,_>(0),"detail":r.get::<String,_>(1),"created":r.get::<i64,_>(2)}));
        }
    }
    item["events"] = V::Array(events);
    Ok(item)
}
fn matches_filter(x: &V, v: &V, keyword: &str, ts: i64) -> bool {
    let state = if st(v, "state").is_empty() {
        st(v, "status")
    } else {
        st(v, "state")
    };
    let days = v["minRemainDays"].as_f64().unwrap_or(0.0).max(0.0);
    (state.is_empty() || state == "all" || x["state"] == state)
        && ["provider", "region", "mode"]
            .iter()
            .all(|&k| matches!(st(v, k), "" | "all") || v[k] == x[k])
        && num(x, "ask") >= num(v, "minAskFen")
        && num(x, "ask") <= v["maxAskFen"].as_i64().unwrap_or(i64::MAX)
        && num(x, "expires").saturating_sub(ts).max(0) as f64 >= days * DAY as f64
        && num(&x["specs"], "cpu") >= num(v, "minCpu")
        && num(&x["specs"], "memoryGb") >= num(v, "minMemoryGb")
        && (v["renewableOnly"] != true || x["renew"] == true)
        && (keyword.is_empty()
            || [
                "name",
                "region",
                "id",
                "remark",
                "sellerLabel",
                "buyerLabel",
                "orderId",
                "seller",
                "buyer",
                "instanceId",
            ]
            .iter()
            .any(|&k| st(x, k).to_lowercase().contains(keyword)))
}
fn page(mut rows: Vec<V>, v: &V, ts: i64) -> V {
    let keyword = v["q"]
        .as_str()
        .unwrap_or_else(|| st(v, "keyword"))
        .trim()
        .to_lowercase();
    rows.retain(|x| matches_filter(x, v, &keyword, ts));
    match st(v, "sort") {
        "price_asc" => rows.sort_by_key(|x| num(x, "ask")),
        "price_desc" => rows.sort_by_key(|x| std::cmp::Reverse(num(x, "ask"))),
        "daily_asc" => rows.sort_by_key(|x| num(x, "dailyCostFen")),
        "expiry_desc" => rows.sort_by_key(|x| std::cmp::Reverse(num(x, "expires"))),
        _ => (),
    }
    let total = rows.len();
    let page = num(v, "page").clamp(1, i32::MAX as i64);
    let size = v["size"].as_i64().unwrap_or(20).clamp(1, 50);
    let items = rows
        .into_iter()
        .skip(((page - 1) * size) as usize)
        .take(size as usize)
        .collect::<Vec<_>>();
    json!({"items":items,"total":total,"page":page,"size":size})
}
pub async fn market(db: &Pool, uid: &str, v: &V) -> Result<V> {
    let ts = now();
    let mut rows = visible(db, uid, false, false, None, ts).await?;
    let hall = |x: &V| x["mode"] == "public" && x["state"] == "listed" && num(x, "deadline") > ts;
    let pending = |x: &V| matches!(st(x, "state"), "listed" | "review") && num(x, "deadline") > ts;
    let today = (ts + 8 * HOUR) / DAY * DAY - 8 * HOUR;
    let sold:i64=scalar("SELECT COUNT(*) FROM exchange_items e LEFT JOIN exchange_meta m ON m.listing_id=e.id COLLATE utf8mb4_unicode_ci WHERE e.state='sold' AND e.updated>=? AND COALESCE(m.mode,'public')='public'")
        .bind(today).fetch_one(db).await?;
    let listed = rows.iter().filter(|x| hall(x)).collect::<Vec<_>>();
    let summary = json!({"listedCount":listed.len(),"todaySoldCount":sold,
        "lowestAskFen":listed.iter().map(|x|num(x,"ask")).min(),"lowestDailyFen":listed.iter().map(|x|num(x,"dailyCostFen")).min(),
        "mySellingCount":rows.iter().filter(|x|x["mine"]==true && pending(x)).count(),
        "myPendingPushCount":rows.iter().filter(|x|x["isTarget"]==true && pending(x)).count(),
        "myTotalEarnedFen":rows.iter().filter(|x|x["mine"]==true && x["state"]=="sold").map(|x|num(x,"sellerNetFen")).sum::<i64>()});
    rows.retain(|x| match st(v, "tab") {
        "selling" => x["mine"] == true,
        "bought" => x["orderId"].is_string(),
        "push" => x["mode"] == "push",
        _ => hall(x),
    });
    let facets = |k: &str| {
        rows.iter()
            .map(|x| st(x, k).to_owned())
            .filter(|s| !s.is_empty())
            .collect::<BTreeSet<_>>()
    };
    let regions=facets("region");
    let mut out = page(rows, v, ts);
    out["regions"] = json!(regions);

    let mut public = get_settings(db).await?;
    public.as_object_mut().unwrap().retain(|k, _| matches!(k.as_str(),
        "enabled" | "pushEnabled" | "allowFreePush" | "feeBps" | "minFeeFen" | "listingHours" | "minRemainHours"
        | "minAskFen" | "maxAskFen"));
    out["settings"] = public;
    out["summary"] = summary;
    Ok(out)
}
pub async fn admin_query(db: &Pool, v: &V) -> Result<V> {
    let ts = now();
    let rows = visible(db, "", true, false, None, ts).await?;
    let count = |state: &str| rows.iter().filter(|x| x["state"] == state).count();
    let sum = |k: &str| {
        rows.iter()
            .filter(|x| x["state"] == "sold")
            .map(|x| num(x, k))
            .sum::<i64>()
    };
    let stale:i64=scalar("SELECT COUNT(*) FROM exchange_items e LEFT JOIN instances i ON i.id=e.rid WHERE
        (e.state IN ('review','listed') AND (e.deadline<=? OR i.id IS NULL OR i.uid<>e.seller OR i.pending IS NULL OR i.pending<>e.id))
        OR (e.state NOT IN ('review','listed') AND i.pending=e.id)").bind(ts).fetch_one(db).await?;
    let stats = json!({"reviewCount":count("review"),"listedCount":count("listed"),"soldCount":count("sold"),
        "totalVolumeFen":sum("ask"),"totalFeeFen":sum("feeFen"),"staleLockCount":stale});
    let mut out = page(rows, v, ts);
    out["stats"] = stats;
    Ok(out)
}

async fn event(t: &mut Tx<'_>, lid: &str, uid: &str, action: &str, detail: &str) -> Result<()> {
    q("INSERT INTO exchange_events(id,listing_id,actor_uid,action,detail,created) VALUES(?,?,?,?,?,?)")
        .bind(id("E"))
        .bind(lid)
        .bind(uid)
        .bind(action)
        .bind(detail)
        .bind(now())
        .execute(&mut **t)
        .await?;
    Ok(())
}
async fn active(t: &mut Tx<'_>, uid: &str) -> Result<()> {
    if q("SELECT u.id FROM users u LEFT JOIN customer_profiles p ON p.uid=u.id WHERE u.id=? AND COALESCE(p.disabled,0)=0 FOR UPDATE")
        .bind(uid).fetch_optional(&mut **t).await?.is_none(){return Err(conflict());}
    Ok(())
}
async fn target(t: &mut Tx<'_>, v: &V, seller: &str) -> Result<(String, String)> {
    let number = v["targetAccount"].as_u64().map(|n| n.to_string());
    let account = match number.as_deref() {
        Some(n) => n,
        None => field(v, "targetAccount", 190)?,
    };
    let rows = q(
        "SELECT u.id,n.account_no FROM users u LEFT JOIN account_numbers n ON n.uid=u.id
        LEFT JOIN customer_profiles p ON p.uid=u.id WHERE (n.username=? OR n.account_no=? OR u.email=?)
        AND u.role_code='user' AND COALESCE(p.disabled,0)=0 LIMIT 2 FOR UPDATE",
    )
    .bind(account)
    .bind(account.parse::<i64>().ok())
    .bind(account)
    .fetch_all(&mut **t)
    .await?;
    if rows.len() != 1 || rows[0].get::<String, _>(0) == seller {
        return Err(bad("请选择唯一、有效且非本人的接收账号"));
    }
    let uid: String = rows[0].get(0);
    let name = label("接收方", &uid, rows[0].get(1));
    Ok((uid, name))
}
async fn check(t: &mut Tx<'_>, rid: &str, o: &V, c: &V, new: bool) -> Result<()> {
    let busy = q("SELECT id FROM operations WHERE instance_id=? AND state='处理中' LIMIT 1 FOR UPDATE")
        .bind(rid)
        .fetch_optional(&mut **t)
        .await?
        .is_some();
    if let Some(msg) = reason(o, c, now(), busy, new) {
        return Err(bad(msg));
    }
    Ok(())
}
async fn insert_meta(
    t: &mut Tx<'_>,
    lid: &str,
    seller: &str,
    mode: &str,
    dest: &(String, String),
    x: &V,
    price: i64,
    bps: i64,
    fee: i64,
    note: &str,
    listed: bool,
) -> Result<()> {
    let no: Option<i64> = scalar("SELECT account_no FROM account_numbers WHERE uid=?")
        .bind(seller)
        .fetch_optional(&mut **t)
        .await?;
    let ts = now();
    q("INSERT INTO exchange_meta(listing_id,mode,provider,target_uid,target_label,seller_label,region,zone,
        cpu,memory_gb,disk_gb,bandwidth_mbps,traffic_gb,ask_fen,fee_bps,fee_fen,seller_net_fen,renew_fen,
        renewable,expires_at,remark,specs_json,approved_at,updated) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(lid).bind(mode).bind(st(x,"provider")).bind(&dest.0).bind(&dest.1).bind(label("卖家",seller,no))
        .bind(st(x,"region")).bind(st(x,"zone")).bind(num(x,"cpu")).bind(num(x,"memoryGb")).bind(num(x,"diskGb"))
        .bind(num(x,"bandwidthMbps")).bind(num(x,"trafficGb")).bind(price).bind(bps).bind(fee).bind(price-fee)
        .bind(num(x,"renewFen")).bind(x["renewable"]==true).bind(num(x,"expiresAt")).bind(note).bind(x.to_string())
        .bind(listed.then_some(ts)).bind(ts).execute(&mut **t).await?;
    Ok(())
}
pub async fn publish(t: &mut Tx<'_>, uid: &str, v: &V) -> Result<V> {
    site_ops::restriction_in_tx(t,uid,"exchange").await?;
    let rid = field(v, "instanceId", 40)?;
    let mode = match v.get("mode") {
        None => "public",
        Some(x) if x == "public" || x == "push" => st(v, "mode"),
        _ => return Err(bad("交易类型无效")),
    };
    if v["confirmed"] != true {
        return Err(bad("请确认转让价格及数据清理"));
    }
    let price = v["ask"].as_i64().ok_or_else(|| bad("请用整数分填写价格"))?;
    let note = if v.get("remark").is_some() { remark(v)? } else { "" };
    let c = policy(t).await?;
    let (fee, _) = quote(&c, mode, price)?;
    check_fee(v, fee)?;
    let mut o = parse(
        scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending IS NULL FOR UPDATE")
            .bind(rid)
            .bind(uid)
            .fetch_optional(&mut **t)
            .await?
            .ok_or_else(conflict)?,
    )?;
    check(t, rid, &o, &c, true).await?;
    active(t, uid).await?;
    let dest = if mode == "push" {
        target(t, v, uid).await?
    } else {
        Default::default()
    };
    let ts = now();
    let lid = id("T");
    let x = specs(&o, provider(&o));
    let state = if c["requireReview"] == true {
        "review"
    } else {
        "listed"
    };
    let deadline = (ts + num(&c, "listingHours") * HOUR).min(num(&o, "expires"));
    let terms = json!({"name":x["name"],"region":x["region"],"image":x["image"],"expires":o["expires"],
        "rate":x["renewFen"],"renew":x["renewable"],"ask":price,"mode":mode});
    q("INSERT INTO exchange_items(id,rid,seller,state,terms,created,deadline,updated) VALUES(?,?,?,?,?,?,?,?)")
        .bind(&lid).bind(rid).bind(uid).bind(state).bind(terms.to_string()).bind(ts).bind(deadline).bind(ts).execute(&mut **t).await?;
    insert_meta(
        t,
        &lid,
        uid,
        mode,
        &dest,
        &x,
        price,
        num(&c, "feeBps"),
        fee,
        note,
        state == "listed",
    )
    .await?;
    o["listing"] = json!(lid);
    q("UPDATE instances SET pending=?,body=?,updated=? WHERE id=?")
        .bind(&lid)
        .bind(o.to_string())
        .bind(ts)
        .bind(rid)
        .execute(&mut **t)
        .await?;
    event(t, &lid, uid, "created", &format!("{mode} · {price} 分")).await?;
    if mode == "push" {
        messages::push_system_in_tx(
            t,
            &dest.0,
            "exchange",
            "收到定向 Push",
            &format!("收到实例转让申请，报价 {price} 分，请核对后处理。"),
            &lid,
        )
        .await?;
    }
    audit(t, uid, "申请上架", rid, &lid).await?;
    Ok(json!({"id":lid,"state":state}))
}

async fn settle(
    t: &mut Tx<'_>,
    uid: &str,
    seller: &str,
    lid: &str,
    rid: &str,
    terms: &V,
    fee: i64,
) -> Result<String> {
    let price = num(terms, "ask");
    let net = price - fee;
    let oid = id("B");
    let ts = now();
    let name = text(st(terms, "name"), 72);
    let mut line = json!({"name":name,"amount":price,"unitRecurring":price,"unitSetup":0,"quantity":1,"instanceId":rid,"summary":"二手实例 · 剩余租期","expires":terms["expires"]});
    let mut ledger = name.clone();
    if fee > 0 {
        line["exchange_fee_fen"] = json!(fee);
        line["seller_net_fen"] = json!(net);
        ledger = format!(
            "{} · exchange_fee_fen={fee}",
            name.chars().take(64).collect::<String>()
        );
    }
    q("INSERT INTO orders(id,uid,label,kind,state,total,captured,cost,items,instance_id,created,expires,paid) VALUES(?,?,?,'二手交易','已支付',?,?,?,?,?,?,?,?)")
        .bind(&oid).bind(uid).bind(&name).bind(price).bind(price).bind(net).bind(json!([line]).to_string()).bind(rid).bind(ts).bind(ts).bind(ts).execute(&mut **t).await?;
    q("INSERT INTO invoices(order_id,total,applied) VALUES(?,?,?)")
        .bind(&oid)
        .bind(price)
        .bind(price)
        .execute(&mut **t)
        .await?;
    q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,instance_id,updated,due) VALUES(?,?,?,1,?,?,'done','二手过户',?,'{}',?,?,?)")
        .bind(id("J")).bind(&oid).bind(uid).bind(price).bind(net).bind(line.to_string()).bind(rid).bind(ts).bind(ts).execute(&mut **t).await?;
    if price > 0 {
        sales::post(t, uid, &oid, Some(&oid), "二手购买", &name, -price, 0).await?;
        sales::post(t, seller, lid, None, "二手出售", &ledger, net, 0).await?;
    }
    Ok(oid)
}
pub async fn expire(t: &mut Tx<'_>) -> Result<()> {
    for lid in scalar::<_,String>("SELECT id FROM exchange_items WHERE state IN ('listed','review') AND deadline<=? LIMIT 50 FOR UPDATE")
        .bind(now()).fetch_all(&mut **t).await?{
        change(None,t,"system",&lid,"expire",&V::Null).await?;
    }
    Ok(())
}

pub async fn change(
    app: Option<&App>,
    t: &mut Tx<'_>,
    uid: &str,
    lid: &str,
    action: &str,
    v: &V,
) -> Result<V> {
    if action == "buy" {
        site_ops::check_restriction(&app.ok_or_else(missing)?.db, uid, "exchange").await?;
    }
    let r = q("SELECT * FROM exchange_items WHERE id=? FOR UPDATE")
        .bind(lid)
        .fetch_optional(&mut **t)
        .await?
        .ok_or_else(missing)?;
    let canonical: String = r.get("id");
    let lid = canonical.as_str();
    let rid: String = r.get("rid");
    let seller: String = r.get("seller");
    let state: String = r.get("state");
    let mut terms = parse(r.get("terms"))?;
    if action == "approve" {
        check_review(v, r.get("updated"), num(&terms, "ask"))?;
    }
    let meta = q("SELECT * FROM exchange_meta WHERE listing_id=? FOR UPDATE")
        .bind(lid)
        .fetch_optional(&mut **t)
        .await?;
    let mode = meta
        .as_ref()
        .map(|m| m.get::<String, _>("mode"))
        .unwrap_or_else(|| "public".into());
    let push = mode == "push";
    if (action == "buy" && mode != "public")
        || (matches!(action, "accept" | "decline")
            && (!push
                || !meta
                    .as_ref()
                    .is_some_and(|m| m.get::<String, _>("target_uid") == uid)))
        || (matches!(action, "withdraw" | "reprice") && seller != uid)
    {
        return Err(missing());
    }
    if !matches!(state.as_str(), "review" | "listed") {
        return Err(conflict());
    }
    let mut o = parse(
        scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending=? FOR UPDATE")
            .bind(&rid)
            .bind(&seller)
            .bind(lid)
            .fetch_optional(&mut **t)
            .await?
            .ok_or_else(conflict)?,
    )?;
    if o["listing"] != lid {
        return Err(conflict());
    }
    let ts = now();
    let deadline: i64 = r.get("deadline");
    let mut order = None;
    let mut reason = String::new();
    let mut detail = String::new();
    let mut notify = None;
    let mut event_name = action;
    let mut price = num(&terms, "ask");
    if meta.is_none() && terms["mode"] != "push" {
        insert_meta(
            t,
            lid,
            &seller,
            "public",
            &Default::default(),
            &specs(&terms, "ownedMofang"),
            price,
            0,
            0,
            "",
            state == "listed",
        )
        .await?;
    }
    let next = match action {
        "approve" | "buy" | "accept" | "reprice" => {
            if deadline <= ts
                || o["expires"] != terms["expires"]
                || (terms.get("mode").is_some() && terms["mode"] != mode)
                || (action != "reprice" && v["confirmed"] != true)
            {
                return Err(conflict());
            }
            let c = policy(t).await?;
            check(t, &rid, &o, &c, false).await?;
            if matches!(action, "buy" | "accept") {
                site_ops::check_maintenance_in_tx(t).await?;
                let mut parties = [uid, seller.as_str()];
                parties.sort_unstable();
                for party in parties {
                    active(t, party).await?;
                    site_ops::restriction_in_tx(t,party,"exchange").await?;
                }
                for party in parties {
                    q("SELECT uid FROM wallets WHERE uid=? FOR UPDATE")
                        .bind(party).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
                }
            } else {
                active(t, &seller).await?;
                site_ops::restriction_in_tx(t,&seller,"exchange").await?;
            }
            if push && c["pushEnabled"] != true {
                return Err(conflict());
            }
            if meta
                .as_ref()
                .is_some_and(|m| m.get::<String, _>("provider") != provider(&o))
            {
                return Err(conflict());
            }
            if action == "reprice" {
                if v.get("ask").is_none() && v.get("remark").is_none() {
                    return Err(bad("请输入新价格或备注"));
                }
                let old = price;
                if let Some(x) = v.get("ask") {
                    price = x.as_i64().ok_or_else(|| bad("请用整数分填写价格"))?;
                }
                let note = if v.get("remark").is_some() {
                    remark(v)?.to_owned()
                } else {
                    meta.as_ref()
                        .map(|m| m.get::<String, _>("remark"))
                        .unwrap_or_default()
                };
                let (fee, net) = quote(&c, &mode, price)?;
                check_fee(v, fee)?;
                terms["ask"] = json!(price);
                terms["remark"] = json!(note);
                q("UPDATE exchange_meta SET ask_fen=?,fee_bps=?,fee_fen=?,seller_net_fen=?,remark=?,updated=? WHERE listing_id=?")
                    .bind(price).bind(num(&c,"feeBps")).bind(fee).bind(net).bind(note).bind(ts).bind(lid).execute(&mut **t).await?;
                // Edited descriptions and prices must pass the same review as new offers.
                let next = if c["requireReview"] == true {
                    "review"
                } else {
                    state.as_str()
                };
                q("UPDATE exchange_items SET terms=?,state=?,updated=GREATEST(updated+1,?) WHERE id=?")
                    .bind(terms.to_string())
                    .bind(next)
                    .bind(ts)
                    .bind(lid)
                    .execute(&mut **t)
                    .await?;
                if next == "review" {
                    q("UPDATE exchange_meta SET approved_at=NULL WHERE listing_id=?")
                        .bind(lid)
                        .execute(&mut **t)
                        .await?;
                }
                let msg = format!("{old} → {price} 分");
                event(t, lid, uid, "reprice", &msg).await?;
                audit(t, uid, "交易改价", lid, &msg).await?;
                return Ok(json!({"id":lid,"state":next,"ask":price,"feeFen":fee,"sellerNetFen":net}));
            }
            // Validate current limits but honor the fee snapshot, including legacy zero fees.
            quote(&c, &mode, price)?;
            if action == "approve" {
                if state != "review" {
                    return Err(conflict());
                }
                detail = clean(st(v, "reason"), 240)?.to_owned();
                q("UPDATE exchange_meta SET approved_at=? WHERE listing_id=?")
                    .bind(ts)
                    .bind(lid)
                    .execute(&mut **t)
                    .await?;
                notify = Some("交易审核通过");
                if push {
                    let dest: String = meta.as_ref().ok_or_else(conflict)?.get("target_uid");
                    messages::push_system_in_tx(
                        t,
                        &dest,
                        "exchange",
                        "定向 Push 已通过审核",
                        "请核对价格后处理转让。",
                        lid,
                    )
                    .await?;
                }
                "listed"
            } else {
                if state != "listed" || uid == seller || v["ask"].as_i64() != Some(price) {
                    return Err(conflict());
                }
                let fee = meta.as_ref().map(|m| m.get::<i64, _>("fee_fen")).unwrap_or(0);
                if fee < 0
                    || fee > price.saturating_sub(1).max(0)
                    || meta.as_ref().is_some_and(|m| {
                        m.get::<i64, _>("ask_fen") != price
                            || m.get::<i64, _>("seller_net_fen") != price - fee
                    })
                {
                    return Err(conflict());
                }
                let s = app.ok_or_else(conflict)?;
                match provider(&o) {
                    "ownedMofang" => plugins::mofang::owned::check_sale(s, &o).await?,
                    "mofang" if !s.merchant.is_empty() && o["merchant"] == s.merchant => (),
                    "rainyun" if o["merchant"] == rain::MERCHANT => (),
                    _ => return Err(conflict()),
                }
                if deadline <= now() || num(&o, "expires") <= now() {
                    return Err(conflict());
                }
                order = Some(settle(t, uid, &seller, lid, &rid, &terms, fee).await?);
                o["_transferred"] = json!(true);
                o["name"] = terms["name"].clone();
                o.as_object_mut().ok_or_else(conflict)?.remove("_alias");
                o["auto"] = json!(false);
                q("UPDATE exchange_meta SET sold_at=? WHERE listing_id=?")
                    .bind(now())
                    .bind(lid)
                    .execute(&mut **t)
                    .await?;
                event_name = "sold";
                detail = format!("成交 {price} 分，手续费 {fee} 分，到账 {} 分", price - fee);
                notify = Some("实例转让成功");
                "sold"
            }
        }
        "withdraw" => "withdrawn",
        "reject" | "decline" => {
            reason = if action == "decline" {
                event_name = "push_declined";
                "接收方已拒绝定向 Push".into()
            } else {
                clean(st(v, "reason"), 240)?.to_owned()
            };
            detail = reason.clone();
            notify = Some(if action == "decline" {
                "定向 Push 已拒绝"
            } else {
                "交易审核未通过"
            });
            "rejected"
        }
        "expire" if deadline <= ts => "expired",
        _ => return Err(missing()),
    };
    let buyer = order.as_ref().map(|_| uid);
    if next != "listed" {
        o.as_object_mut().ok_or_else(conflict)?.remove("listing");
        q("UPDATE instances SET uid=?,pending=NULL,body=?,updated=? WHERE id=?")
            .bind(buyer.unwrap_or(&seller))
            .bind(o.to_string())
            .bind(ts)
            .bind(&rid)
            .execute(&mut **t)
            .await?;
    }
    q("UPDATE exchange_items SET state=?,buyer=?,order_id=?,updated=? WHERE id=?")
        .bind(next)
        .bind(buyer)
        .bind(&order)
        .bind(ts)
        .bind(lid)
        .execute(&mut **t)
        .await?;
    q("UPDATE exchange_meta SET reject_reason=?,updated=? WHERE listing_id=?")
        .bind(reason)
        .bind(ts)
        .bind(lid)
        .execute(&mut **t)
        .await?;
    event(t, lid, uid, event_name, &detail).await?;
    if let Some(title) = notify {
        messages::push_system_in_tx(
            t,
            &seller,
            "exchange",
            title,
            if detail.is_empty() { title } else { &detail },
            lid,
        )
        .await?;
    }
    audit(t, uid, "二手交易", lid, &format!("{next} · {rid}")).await?;
    Ok(json!({"id":lid,"state":next,"orderId":order}))
}
async fn edit(s: &App, uid: &str, lid: &str, v: &V, action: &str) -> Result<V> {
    let mut t = s.db.begin().await?;
    let out = change(Some(s), &mut t, uid, lid, action, v).await?;
    t.commit().await?;
    Ok(out)
}
pub async fn reprice(s: &App, uid: &str, lid: &str, v: &V) -> Result<V> {
    edit(s, uid, lid, v, "reprice").await
}
pub async fn decline_push(s: &App, uid: &str, lid: &str, v: &V) -> Result<V> {
    edit(s, uid, lid, v, "decline").await
}
pub async fn accept_push(s: &App, uid: &str, lid: &str, v: &V, key: &str) -> Result<V> {
    site_ops::check_restriction(&s.db, uid, "exchange").await?;
    if key.is_empty() || key.len() > 96 || !key.is_ascii() {
        return Err(bad("需要有效幂等键"));
    }
    let sig = hash(json!(["exchange/push/accept", lid, v]).to_string());
    let mut t = s.db.begin().await?;
    q("INSERT INTO intents VALUES(?,?,?,'',?) ON DUPLICATE KEY UPDATE request_key=request_key")
        .bind(uid)
        .bind(key)
        .bind(&sig)
        .bind(now())
        .execute(&mut *t)
        .await?;
    let r = q("SELECT signature,result FROM intents WHERE uid=? AND request_key=? FOR UPDATE")
        .bind(uid)
        .bind(key)
        .fetch_one(&mut *t)
        .await?;
    if r.get::<String, _>(0) != sig {
        return Err(conflict());
    }
    let old: String = r.get(1);
    if !old.is_empty() {
        t.rollback().await?;
        return parse(old);
    }
    let out = change(Some(s), &mut t, uid, lid, "accept", v).await?;
    q("UPDATE intents SET result=? WHERE uid=? AND request_key=?")
        .bind(out.to_string())
        .bind(uid)
        .bind(key)
        .execute(&mut *t)
        .await?;
    t.commit().await?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seller_fee_expectation() {
        check_fee(&json!({}), 12).unwrap();
        check_fee(&json!({"expectedFeeFen":12}), 12).unwrap();
        let err = check_fee(&json!({"expectedFeeFen":0}), 12).unwrap_err();
        assert_eq!(err.downcast_ref::<Fault>().unwrap().0, 409);
    }
    #[test]
    fn review_expectations() {
        check_review(&json!({}), 10, 20).unwrap();
        check_review(&json!({"expectedUpdated":10,"expectedAsk":20}), 10, 20).unwrap();
        for v in [json!({"expectedUpdated":9}), json!({"expectedAsk":21})] {
            let err = check_review(&v, 10, 20).unwrap_err();
            assert_eq!(err.downcast_ref::<Fault>().unwrap().0, 409);
        }
    }
    #[test]
    fn ask_bounds() {
        for v in [json!({"minAskFen":0}), json!({"maxAskFen":MAX+1}),
                  json!({"minAskFen":3,"maxAskFen":2}), json!({"minAskFen":1.5})] {
            assert!(settings(&v).is_err());
        }
        let c = settings(&json!({"minAskFen":MAX,"maxAskFen":MAX})).unwrap();
        assert!(quote(&c, "public", MAX).is_ok());
        assert!(quote(&c, "public", MAX - 1).is_err());
    }
    #[test]
    fn fee_rounding_caps_and_free_push() {
        let mut c = settings(&V::Null).unwrap();
        assert_eq!(quote(&c, "public", 800).unwrap(), (0, 800));
        assert!(quote(&c, "public", 0).is_err());
        assert!(quote(&c, "push", -1).is_err());
        c["feeBps"] = json!(100);
        assert_eq!(quote(&c, "public", 49).unwrap(), (0, 49));
        assert_eq!(quote(&c, "public", 50).unwrap(), (1, 49));
        c["minFeeFen"] = json!(30);
        assert_eq!(quote(&c, "public", 1).unwrap(), (0, 1));
        assert_eq!(quote(&c, "public", 22).unwrap(), (21, 1));
        assert_eq!(quote(&c, "public", 800).unwrap(), (30, 770));
        assert_eq!(quote(&c, "push", 0).unwrap(), (0, 0));
        c["allowFreePush"] = json!(false);
        assert!(quote(&c, "push", 0).is_err());
        c["feeBps"] = json!(3000);
        assert_eq!(quote(&c, "public", MAX).unwrap(), (30_000_000, 70_000_000));
        assert!(quote(&c, "public", MAX + 1).is_err());
        assert!(settings(&json!({"feeBps":3001})).is_err());
        assert!(settings(&json!({"requireReview":0})).is_err());
        assert!(settings(&json!({"allowedProviders":["unknown"]})).is_err());
    }
    #[test]
    fn valuation_uses_unrounded_remaining_time() {
        assert_eq!(costs(800, 30 * DAY), (27, 800));
        assert_eq!(costs(1, 2 * DAY), (1, 15));
        assert_eq!(costs(500, 12 * HOUR), (1000, 30000));
        assert_eq!(costs(MAX, 1), (8_640_000_000_000_000, 259_200_000_000_000_000));
        assert_eq!(costs(800, 0), (0, 0));
        assert_eq!(costs(0, DAY), (0, 0));
    }
    #[test]
    fn remark_privacy() {
        for value in [
            "IP:192.0.2.1:22",
            "1 . 2 . 3 . 4",
            "2001:db8::1",
            "x\ny",
            "<script>",
            "ssh-ed25519 key",
            "root@example.com",
        ] {
            assert!(remark(&json!({"remark":value})).is_err());
            assert_eq!(text(value, 72), "");
        }
        assert!(clean(&"云".repeat(201), 200).is_err());
        assert_eq!(clean("  香港双线  ", 200).unwrap(), "香港双线");
    }
    #[test]
    fn specs_only_copy_safe_scalars() {
        let body = json!({"merchant":"ownedMofang","name":"private alias","spec":"双线云主机","ip":"192.0.2.1",
            "image":"Debian 12","region":"深圳","zone":"A","stockRate":750,"expires":12345,
            "policy":{"renew":true},"cpu":"2","specs":{"memoryGb":4,"diskGb":80,"password":"secret"},
            "options":{"bw":20,"traffic":300},"line":{"root":"secret"},"target_uid":"hidden"});
        let x = specs(&body, provider(&body));
        assert_eq!(
            x,
            json!({"name":"双线云主机","provider":"ownedMofang","image":"Debian 12","region":"深圳",
            "zone":"A","line":"","renewFen":750,"expiresAt":12345,"renewable":true,
            "cpu":2,"memoryGb":4,"diskGb":80,"bandwidthMbps":20,"trafficGb":300})
        );
        assert_eq!(specs(&x, "ownedMofang"), x);
        let legacy = specs(&json!({"name":"192.0.2.4","renew":true,"rate":500}), "ownedMofang");
        assert_eq!(legacy["name"], "云服务器");
        assert_eq!(legacy["renewFen"], 500);
    }
}
