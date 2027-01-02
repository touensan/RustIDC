use crate::*;

const DAY: i64 = 86_400_000;

pub fn visible(o: &V, direct: bool) -> bool {
    rain::after::visible(o) && o["active"] == true
        && o["stale"] == false
        && o["unavailable"] != true
        && match o.get("visibility") {
            None => true,
            Some(x) => x == "public" || direct && x == "unlisted",
        }
}

pub fn apply_offer_metadata(o: &mut V, v: &V) -> Result<()> {
    for (key, default) in [
        ("visibility", json!("public")),
        ("maxPerUser", json!(0)),
        ("requireKyc", json!(false)),
    ] {
        o[key] = v
            .get(key)
            .or_else(|| o.get(key))
            .cloned()
            .unwrap_or(default);
    }
    if !matches!(st(o, "visibility"), "public" | "unlisted" | "hidden")
        || !o["requireKyc"].is_boolean()
        || !o["maxPerUser"].as_i64().is_some_and(|x| x >= 0)
    {
        return Err(bad("商品可见性、限购或实名设置无效"));
    }
    Ok(())
}

fn live(i: &V) -> bool {
    !matches!(st(i, "_lifecycle"), "terminated" | "cancelled")
        && i["state"] != "terminated"
        && i["active"] != false
        && !matches!(
            st(i, "status"),
            "已回收" | "已退订" | "已删除" | "已终止" | "terminated"
        )
}

pub(crate) async fn check_per_user_limit(
    t: &mut Tx<'_>,
    uid: &str,
    offer_id: &str,
    add_qty: i64,
    max_per_user: i64,
) -> Result<()> {
    if add_qty < 1 || max_per_user < 0 {
        return Err(bad("限购数量无效"));
    }
    if max_per_user == 0 {
        return Ok(());
    }
    q("SELECT id FROM users WHERE id=? FOR UPDATE")
        .bind(uid)
        .fetch_optional(&mut **t)
        .await?
        .ok_or_else(missing)?;
    let instances=scalar::<_,String>("SELECT body FROM instances WHERE uid=? AND JSON_UNQUOTE(JSON_EXTRACT(body,'$.offerId'))=? FOR UPDATE")
        .bind(uid).bind(offer_id).fetch_all(&mut **t).await?;
    let mut existing = 0i64;
    for raw in instances {
        existing += i64::from(live(&parse(raw)?));
    }
    let jobs:i64=scalar("SELECT COUNT(*) FROM jobs WHERE uid=? AND instance_id IS NULL
        AND state NOT IN ('done','released','cancelled','failed','refunded','expired')
        AND COALESCE(JSON_UNQUOTE(JSON_EXTRACT(payload,'$.instanceId')),'') IN ('','null') AND JSON_UNQUOTE(JSON_EXTRACT(payload,'$.offerId'))=? FOR UPDATE")
        .bind(uid).bind(offer_id).fetch_one(&mut **t).await?;
    if existing.saturating_add(jobs) > max_per_user - add_qty {
        return Err(fail(409, "PER_USER_LIMIT", "已超出该商品每人限购数量"));
    }
    Ok(())
}

pub(crate) async fn order_gate(t: &mut Tx<'_>, uid: &str, o: &V, count: i64) -> Result<()> {
    let blocked = q(
        "SELECT uid FROM customer_restrictions WHERE uid=? AND block_order=1 LOCK IN SHARE MODE",
    )
    .bind(uid)
    .fetch_optional(&mut **t)
    .await?;
    if blocked.is_some() {
        return Err(fail(403, "ORDER_BLOCKED", "账户已限制下单"));
    }
    let site = scalar::<_, String>(
        "SELECT body FROM config_store WHERE item='site.settings' LOCK IN SHARE MODE",
    )
    .fetch_optional(&mut **t)
    .await?
    .map(parse)
    .transpose()?
    .unwrap_or(V::Null);
    if o["requireKyc"] == true || site["requireIdentityBeforeOrder"] == true {
        q("SELECT id FROM identity_attempts WHERE uid=? AND state='passed' AND verified_at IS NOT NULL UNION ALL SELECT id FROM enterprise_kyc WHERE uid=? AND status='approved' LIMIT 1")
            .bind(uid).bind(uid).fetch_optional(&mut **t).await?.ok_or_else(||fail(403,"KYC_REQUIRED","请先完成实名认证"))?;
    }
    check_per_user_limit(t, uid, st(o, "id"), count, num(o, "maxPerUser")).await
}

fn aggregate(evals: &[V]) -> V {
    let mut samples: Vec<_> = evals
        .iter()
        .flat_map(|e| e["samples"].as_array().into_iter().flatten())
        .collect();
    samples.sort_by_key(|x| num(x, "worstMarginFen"));
    let count = samples.len();
    let worst = samples.first().map_or(0, |x| num(x, "worstMarginFen"));
    samples.truncate(12);
    json!({"hasLossRisk":count>0,"affectedCount":count,"worstMarginFen":worst,"samples":samples,
        "summary":format!("共 {count} 款商品存在亏本风险"),"snapshotHash":hash(json!(evals).to_string()),
        "agentMinPayBps":evals[0]["agentMinPayBps"],"upstreamMinRateBps":evals.iter().map(|x|num(x,"upstreamMinRateBps")).max()})
}

pub async fn admin_batch_price(s: &App, admin_uid: &str, v: &V) -> Result<V> {
    let dry = v["dryRun"]
        .as_bool()
        .ok_or_else(|| bad("请指定预览或提交"))?;
    let mut ids = vals(&v["offerIds"])?
        .iter()
        .map(|x| x.as_str().ok_or_else(missing)?.into_checked(40))
        .collect::<Result<Vec<_>>>()?;
    if !(1..=200).contains(&ids.len()) {
        return Err(bad("请选择 1 到 200 款商品"));
    }
    ids.sort_unstable();
    ids.dedup();
    let entries = setting(&s.db, "rain.entry").await?;
    let mut offers = vec![];
    let mut preview = vec![];
    for oid in ids {
        let mut o = market::fetch(s, oid).await?;
        if o["id"] != oid || (o["merchant"] != s.merchant && o["merchant"] != rain::MERCHANT && !connections::dynamic(st(&o,"merchant"))) {
            return Err(missing());
        }
        let cost = num(&o, "cost");
        let entry = num(&entries[st(&o, "pid")], "price");
        let retail =
            if o["merchant"] == rain::MERCHANT && o["periods"][0]["code"] == "monthly" && entry > 0
            {
                entry
            } else {
                cost
            };
        let price =
            |x: &V| market::rate(x, if x["mode"] == "retail" { retail } else { cost }, false);
        let old = price(&o)?;
        for k in ["mode", "value", "renewMode", "renewValue"] {
            o[k] = v[k].clone();
        }
        for k in ["value", "renewValue"] {
            if !o[k].is_i64() {
                return Err(bad("定价参数无效"));
            }
        }
        let new = price(&o)?;
        market::rate(&o, cost, true)?;
        let base = pricing::evaluate_offer_loss(
            s,
            pricing::supplier(&o),
            oid,
            st(&o, "name"),
            st(&o, "mode"),
            num(&o, "value"),
            st(&o, "renewMode"),
            num(&o, "renewValue"),
            cost,
            Some(retail),
        )
        .await?;
        preview.push(json!({"offerId":oid,"name":o["name"],"oldPriceFen":old,"newPriceFen":new,"costFen":cost,"marginFen":new-cost}));
        offers.push((o, base));
    }
    // Lock in stable order, then evaluate all periods under the same pricing policy.
    let mut t = s.db.begin().await?;
    let mut evaluations = vec![];
    for (o, base) in &offers {
        let revision: i64 = scalar("SELECT revision FROM offers WHERE id=? FOR UPDATE")
            .bind(st(o, "id"))
            .fetch_one(&mut *t)
            .await?;
        if revision != num(o, "version") {
            return Err(conflict());
        }
        let full = pricing::offer_in_tx(&mut t, o).await?;
        if full["agentMinPayBps"] != base["agentMinPayBps"]
            || full["upstreamMinRateBps"] != base["upstreamMinRateBps"]
        {
            return Err(conflict());
        }
        evaluations.push(full);
    }
    let eval = aggregate(&evaluations);
    if !dry {
        let consent = &v["lossConsent"];
        if eval["hasLossRisk"] == true
            && (consent["acknowledged"] != true || consent["snapshotHash"] != eval["snapshotHash"])
        {
            return Err(fail_detail(
                409,
                "LOSS_RISK_CONFIRM_REQUIRED",
                "请确认本批次亏损风险",
                eval,
            ));
        }
        for ((o, _), item) in offers.iter_mut().zip(&evaluations) {
            let oid = st(o, "id").to_owned();
            let approval = json!({"acknowledged":consent["acknowledged"],"reason":consent["reason"],"snapshotHash":item["snapshotHash"]});
            pricing::enforce_loss_consent(
                &mut t,
                admin_uid,
                "offer",
                &oid,
                st(o, "merchant"),
                item,
                &approval,
            )
            .await?;
            market::store_offer(&mut t, o, false).await?;
            audit(
                &mut t,
                admin_uid,
                "批量调价",
                &oid,
                &format!("v{} / {}", o["version"], st(&eval, "snapshotHash")),
            )
            .await?;
        }
    }
    t.commit().await?;
    Ok(json!({"dryRun":dry,"preview":preview,"lossEvaluation":eval}))
}

// Signed fen, truncated toward zero once after multiplication. Negative means credit.
pub fn proration_delta_fen(
    old_period_fen: i64,
    new_period_fen: i64,
    remaining_ms: i64,
    cycle_ms: i64,
) -> Result<i64> {
    if !(1..=3653*DAY).contains(&remaining_ms) || !(1..=3653*DAY).contains(&cycle_ms) {
        return Err(fail(400,"MANUAL_QUOTE_REQUIRED","预付期或计费周期无效或超过十年，请联系人工报价"));
    }
    let diff = i128::from(new_period_fen) - i128::from(old_period_fen);
    i64::try_from(diff * i128::from(remaining_ms) / i128::from(cycle_ms))
        .map_err(|_| fail(400,"MANUAL_QUOTE_REQUIRED","差价超出范围，请联系人工报价"))
}

fn tariff(o: &V, code: &str) -> Result<(i64, i64)> {
    let periods = vals(&o["periods"])?;
    let (months, cost) = if let Some(p) = periods.iter().find(|p| p["code"] == code) {
        (num(p, "months"), num(p, "price"))
    } else if o["merchant"] == rain::MERCHANT {
        let m = match code {
            "quarterly" => 3,
            "halfyear" => 6,
            "annually" => 12,
            _ => return Err(conflict()),
        };
        let monthly = periods
            .iter()
            .find(|p| p["code"] == "monthly")
            .ok_or_else(conflict)?;
        (
            m,
            num(monthly, "price").checked_mul(m).ok_or_else(conflict)?,
        )
    } else {
        return Err(conflict());
    };
    if !(1..=120).contains(&months) || !(1..=1_000_000_000).contains(&cost) {
        return Err(conflict());
    }
    Ok((months, market::rate(o, cost, true)?))
}

fn capped_delta(delta: i64, net: i64) -> i64 {
    delta.max(-net.max(0))
}

fn upgradeable(i: &V, at: i64) -> bool {
    !rain::after::is(i) && live(i) && num(i,"expires") > at
        && (i["suspendReason"].is_null() || i["suspendReason"] == "")
        && ["_lifecycle","state","status"].iter().all(|key| !matches!(st(i,key),
            "suspended" | "reclaim_review" | "terminated" | "cancelled" | "expired"
            | "已暂停" | "待回收" | "已到期" | "已过期"))
}

// The instance lock serializes changes to its paid value. Use consistent reads
// after that lock, never acquire a second order lock while holding the instance.
// A multi-unit purchase contributes only the delivered job's allocated price.
pub(crate) async fn prepaid(t: &mut Tx<'_>, uid: &str, rid: &str) -> Result<(i64,i64)> {
    let rows = q("SELECT o.kind,o.captured,o.items,o.state,
        (SELECT CAST(SUM(j.price) AS SIGNED) FROM jobs j WHERE j.order_id=o.id
            AND j.uid=o.uid AND j.instance_id=? AND j.state='done') AS allocated,
        (SELECT CAST(SUM(r.amount_fen) AS SIGNED) FROM refund_requests r
            WHERE r.order_id=o.id AND r.status IN ('approved','completed')) AS refunded
        FROM orders o WHERE o.uid=? AND (o.instance_id=? OR EXISTS
            (SELECT 1 FROM jobs j WHERE j.order_id=o.id AND j.uid=o.uid AND j.instance_id=? AND j.state='done'))
        AND o.kind IN ('新购','续费','升级','降级')")
        .bind(rid).bind(uid).bind(rid).bind(rid).fetch_all(&mut **t).await?;
    let (mut net,mut credits) = (0_i64,0_i64);
    for row in rows {
        let captured = row.try_get::<i64,_>("captured")?.max(0);
        let state: &str = row.try_get("state")?;
        let amount = match row.try_get::<&str,_>("kind")? {
            "降级" if state=="已完成" => {
                let items = parse(row.try_get("items")?)?;
                let n = items[0]["creditedFen"].as_i64().filter(|n| *n>=0).ok_or_else(conflict)?;
                credits = credits.checked_add(n).ok_or_else(conflict)?;
                -n
            }
            "升级" if state=="已完成" => captured,
            "新购" | "续费" if matches!(state,"已支付"|"部分交付"|"已完成"|"已交付"|"paid"|
                    "completed"|"partial"|"delivered"|"partial_refund"|"done") => {
                let paid = captured.min(row.try_get::<Option<i64>,_>("allocated")?.unwrap_or(captured));
                let refunded = row.try_get::<Option<i64>,_>("refunded")?.unwrap_or(0);
                paid.saturating_sub(refunded.max(0)).max(0)
            }
            _ => 0,
        };
        net = net.checked_add(amount).ok_or_else(conflict)?;
    }
    Ok((net.max(0),credits))
}

async fn upgrade(t: &mut Tx<'_>, s: &App, uid: &str, rid: &str, v: &V) -> Result<V> {
    let target = field(v, "targetOfferId", 40)?;
    let row = q("SELECT body,pending FROM instances WHERE id=? AND uid=? FOR UPDATE")
        .bind(rid)
        .bind(uid)
        .fetch_optional(&mut **t)
        .await?
        .ok_or_else(missing)?;
    let i = parse(row.try_get(0)?)?;
    if row.try_get::<Option<String>, _>(1)?.is_some()
        || !upgradeable(&i,now())
        || i["listing"].is_string()
        || !i["_awaiting"].is_null()
        || i["policy"]["upgrade"] == false
        || i["offerId"] == target
    {
        return Err(conflict());
    }
    for sql in [
        "SELECT id FROM exchange_items WHERE rid=? AND state IN ('listed','review') LIMIT 1 FOR UPDATE",
        "SELECT id FROM service_cancellations WHERE instance_id=? AND status IN ('pending','approved') LIMIT 1 FOR UPDATE",
        "SELECT id FROM operations WHERE instance_id=? AND state='处理中' LIMIT 1 FOR UPDATE",
    ] {
        if q(sql).bind(rid).fetch_optional(&mut **t).await?.is_some() {
            return Err(fail(409, "INSTANCE_BUSY", "实例存在待处理的交易、退订或操作"));
        }
    }
    let mut offers = vec![];
    for oid in [field(&i, "offerId", 40)?, target] {
        let o = parse(
            scalar("SELECT body FROM offers WHERE id=? LOCK IN SHARE MODE")
                .bind(oid)
                .fetch_optional(&mut **t)
                .await?
                .ok_or_else(missing)?,
        )?;
        if o["id"] != oid
            || o["merchant"] != i["merchant"]
            || (o["merchant"] != s.merchant && o["merchant"] != rain::MERCHANT && !connections::dynamic(st(&o,"merchant")))
        {
            return Err(conflict());
        }
        offers.push(o);
    }
    let (old, new) = (&offers[0], &offers[1]);
    if rain::after::is(new)||!visible(new, true) || new["family"] != old["family"] || new["stock"] == 0 {
        return Err(conflict());
    }
    order_gate(t, uid, new, 1).await?;
    let code = field(&i, "period", 22)?;
    let (months, from) = tariff(old, code)?;
    let (other, to) = tariff(new, code)?;
    if months != other {
        return Err(conflict());
    }
    let expiry = num(&i, "expires");
    let at = now();
    if expiry <= at {
        return Err(fail(409, "EXPIRED", "实例已过期"));
    }
    if expiry - at > 3653*DAY {
        return Err(fail(400,"MANUAL_QUOTE_REQUIRED","预付期超过十年，请联系人工报价"));
    }
    let end = chrono::DateTime::from_timestamp_millis(expiry).ok_or_else(conflict)?;
    let start = end
        .checked_sub_months(chrono::Months::new(months as u32))
        .ok_or_else(conflict)?
        .timestamp_millis();
    let cycle = expiry - start;
    let remaining = expiry - at;
    let raw = proration_delta_fen(from, to, remaining, cycle)?;
    let delta = if raw < 0 { capped_delta(raw,prepaid(t,uid,rid).await?.0) } else { raw };
    Ok(
        json!({"instanceId":rid,"offerId":old["id"],"targetOfferId":target,"name":new["name"],"period":code,
        "fromPlan":old["name"],"toPlan":new["name"],"targetSpec":new["spec"],"_targetPid":new["pid"],
        "cycleDays":cycle as f64/DAY as f64,"remainingCycles":remaining as f64/cycle as f64,
        "oldPeriodFen":from,"newPeriodFen":to,"expires":expiry,"remainingMs":remaining,"cycleMs":cycle,
        "remainingDays":remaining as f64/DAY as f64,"deltaFen":delta,"payableFen":delta.max(0),"creditFen":(-delta).max(0),
        "creditCapped":delta!=raw,"creditReview":raw<0,"quantity":1,"amount":delta.max(0),"quotedAt":at}),
    )
}

pub async fn customer_upgrade_quote(s: &App, uid: &str, rid: &str, v: &V) -> Result<V> {
    let mut t = s.db.begin().await?;
    let out = upgrade(&mut t, s, uid, rid, v).await?;
    t.rollback().await?;
    Ok(market::public_line(out))
}

pub async fn customer_upgrade_submit(s: &App, uid: &str, rid: &str, v: &V, key: &str) -> Result<V> {
    if key.trim().is_empty() {
        return Err(bad("请提供幂等键"));
    }
    site_ops::check_restriction(&s.db,uid,"order").await?;
    let mut t = s.db.begin().await?;
    let (token, prior) = finance_ops::admin_intent(
        &mut t,
        uid,
        "upgrade",
        key,
        &json!({"instanceId":rid,"request":v}),
    )
    .await?;
    if let Some(old) = prior {
        return Ok(old);
    }
    site_ops::check_maintenance_in_tx(&mut t).await?;
    let mut line = upgrade(&mut t, s, uid, rid, v).await?;
    let amount = num(&line, "payableFen");
    if v.get("payableFen")
        .is_some_and(|n| n.as_i64().is_none_or(|cap| cap < amount))
    {
        return Err(conflict());
    }
    let oid = id("B");
    let task = id("O");
    let at = now();
    let kind = if num(&line, "newPeriodFen") < num(&line, "oldPeriodFen") {
        "降级"
    } else {
        "升级"
    };
    line["orderId"] = json!(oid);
    line["taskId"] = json!(task);
    q("INSERT INTO orders(id,uid,label,kind,state,total,captured,items,instance_id,created,expires,paid) VALUES(?,?,?,?,'待人工处理',?,?,?,?,?,?,?)")
        .bind(&oid).bind(uid).bind(st(&line,"name")).bind(kind).bind(amount).bind(amount).bind(json!([line]).to_string()).bind(rid).bind(at).bind(num(&line,"expires")).bind(at).execute(&mut *t).await?;
    q("INSERT INTO invoices(order_id,total,applied) VALUES(?,?,?)")
        .bind(&oid)
        .bind(amount)
        .bind(amount)
        .execute(&mut *t)
        .await?;
    if amount > 0 {
        sales::post(
            &mut t,
            uid,
            &format!("upgrade-{oid}"),
            Some(&oid),
            kind,
            "实例升级补差",
            -amount,
            0,
        )
        .await?;
    }
    let detail = format!(
        "{oid} / {} / 补差 {amount} 分 / 待审核退差 {} 分",
        st(&line, "targetOfferId"),
        num(&line, "creditFen")
    );
    q("INSERT INTO operations(id,uid,instance_id,action_name,state,message,created) VALUES(?,?,?,?,'manual',?,?)")
        .bind(&task).bind(uid).bind(rid).bind(kind).bind(&detail).bind(at).execute(&mut *t).await?;
    q("UPDATE instances SET pending=? WHERE id=?")
        .bind(&oid)
        .bind(rid)
        .execute(&mut *t)
        .await?;
    audit(&mut t, uid, kind, &oid, &detail).await?;
    let line = market::public_line(line);
    finance_ops::save_intent(&mut t, uid, &token, &line).await?;
    t.commit().await?;
    Ok(line)
}

pub async fn admin_upgrades(db: &Pool, status: &str) -> Result<V> {
    let state = match status {
        "" | "all" | "全部" => "",
        "pending" | "待人工处理" => "待人工处理",
        "complete" | "completed" | "已完成" => "已完成",
        "reject" | "rejected" | "已驳回" => "已驳回",
        _ => return Err(bad("无效的升降配状态")),
    };
    let rows = q("SELECT o.id,o.instance_id,o.uid,u.name,o.items,o.state,o.created FROM orders o
        JOIN users u ON u.id=o.uid WHERE o.kind IN ('升级','降级') AND (?='' OR o.state=?)
        ORDER BY o.created DESC,o.id").bind(state).bind(state).fetch_all(db).await?;
    let mut items = Vec::new();
    for row in rows {
        let lines = parse(row.try_get(4)?)?;
        let line = &lines[0];
        let created: i64 = row.try_get(6)?;
        items.push(json!({"orderId":row.try_get::<String,_>(0)?,"instanceId":row.try_get::<String,_>(1)?,
            "uid":row.try_get::<String,_>(2)?,"customerName":row.try_get::<String,_>(3)?,
            "fromOfferId":line["offerId"],"fromPlan":line["fromPlan"],"toOfferId":line["targetOfferId"],
            "toPlan":line["name"],"deltaFen":line["deltaFen"],"remainingDays":line["remainingDays"],
            "status":row.try_get::<String,_>(5)?,"reason":st(line,"reason"),"created":created,
            "updated":line["updated"].as_i64().unwrap_or(created)}));
    }
    Ok(json!({"items":items}))
}

pub async fn resolve_upgrade(s: &App, admin_uid: &str, oid: &str, v: &V) -> Result<V> {
    let complete = match st(v,"decision") {
        "complete" => true, "reject" => false, _ => return Err(bad("请选择办结或驳回")),
    };
    let reason = st(v,"reason").trim();
    if v.get("reason").is_some_and(|x| !x.is_string()) || reason.chars().count()>180 || reason.chars().any(char::is_control) {
        return Err(bad("原因格式无效或超过180字"));
    }
    auth::confirm_sensitive(s,admin_uid,v).await?;
    let mut t = s.db.begin().await?;
    let row = q("SELECT uid,instance_id,items,state,captured,kind FROM orders WHERE id=? AND kind IN ('升级','降级') FOR UPDATE")
        .bind(oid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    if row.try_get::<&str,_>(3)? != "待人工处理" {
        return Err(fail(409,"UPGRADE_RESOLVED","升降配订单已处理，请勿重复提交"));
    }
    let uid: &str = row.try_get(0)?;
    let rid: &str = row.try_get(1)?;
    let kind: &str = row.try_get(5)?;
    let mut lines = parse(row.try_get(2)?)?;
    let line = lines.get_mut(0).ok_or_else(conflict)?;
    let delta = line["deltaFen"].as_i64().ok_or_else(conflict)?;
    if line["orderId"]!=oid || line["instanceId"]!=rid || row.try_get::<i64,_>(4)?!=delta.max(0) {
        return Err(conflict());
    }
    let mut instance = parse(scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending=? FOR UPDATE")
        .bind(rid).bind(uid).bind(oid).fetch_optional(&mut *t).await?.ok_or_else(conflict)?)?;
    q("SELECT uid FROM wallets WHERE uid=? FOR UPDATE").bind(uid).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    let task = field(line,"taskId",40)?.to_owned();
    q("SELECT id FROM operations WHERE id=? AND uid=? AND instance_id=? AND action_name=? AND state='manual' FOR UPDATE")
        .bind(&task).bind(uid).bind(rid).bind(kind).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    let at = now();
    if complete {
        if !upgradeable(&instance,at) || instance["offerId"]!=line["offerId"] || !line["targetOfferId"].is_string() {
            return Err(conflict());
        }
        instance["offerId"] = line["targetOfferId"].clone();
        instance["offerName"] = line["name"].clone();
        instance["plan"] = line["name"].clone();
        if let Some(spec) = line.get("targetSpec") { instance["spec"] = spec.clone(); }
        if line["_targetPid"].is_string() { instance["pid"] = line["_targetPid"].clone(); }
    }
    instance["_version"] = json!(num(&instance,"_version").checked_add(1).ok_or_else(conflict)?);
    q("UPDATE instances SET body=?,pending=NULL,updated=? WHERE id=?")
        .bind(instance.to_string()).bind(at).bind(rid).execute(&mut *t).await?;
    let status = if complete { "已完成" } else { "已驳回" };
    let credit = if complete && delta < 0 {
        let cap = prepaid(&mut t, uid, rid).await?.0;
        let allowed = capped_delta(delta,cap);
        if allowed != delta {
            line["creditCapped"] = json!(true);
            line["creditFen"] = json!(cap);
            line["deltaFen"] = json!(-cap);
        }
        -allowed
    } else if complete { 0 } else { delta.max(0) };
    if credit>0 {
        let (prefix,label) = if complete { ("upgrade-credit","降配退差") } else { ("upgrade-refund","升配驳回退款") };
        sales::post(&mut t,uid,&format!("{prefix}:{oid}"),Some(oid),"退款",label,credit,0).await?;
    }
    if !complete {
        q("UPDATE invoices SET cancelled=total,applied=0 WHERE order_id=?").bind(oid).execute(&mut *t).await?;
    }
    line["reason"] = json!(reason);
    line["updated"] = json!(at);
    line["creditedFen"] = json!(credit);
    q("UPDATE orders SET state=?,items=?,released=released+?,captured=captured-? WHERE id=?")
        .bind(status).bind(lines.to_string()).bind(if complete {0} else {credit}).bind(if complete {0} else {credit})
        .bind(oid).execute(&mut *t).await?;
    let detail = format!("{kind}{status}，退回 {credit} 分。{reason}");
    q("UPDATE operations SET state=?,message=? WHERE id=?").bind(status).bind(&detail).bind(&task).execute(&mut *t).await?;
    q("INSERT IGNORE INTO notification_templates(id,event_code,name,subject,body,variables_json,updated)
        VALUES('nt_upgrade','upgrade_resolved','升降配处理通知','升降配处理结果','订单 {{orderId}} {{detail}}','[\"orderId\",\"detail\"]',?)")
        .bind(at).execute(&mut *t).await?;
    let email: String = scalar("SELECT email FROM users WHERE id=?").bind(uid).fetch_one(&mut *t).await?;
    notify::enqueue_event_in_tx(&mut t,&format!("upgrade:{oid}"),"upgrade_resolved",uid,&email,
        &json!({"orderId":oid,"detail":detail})).await?;
    audit(&mut t,admin_uid,"处理升降配",oid,&detail).await?;
    t.commit().await?;
    Ok(json!({"orderId":oid,"instanceId":rid,"status":status,"reason":reason,"creditedFen":credit,"updated":at}))
}

pub async fn check_and_record_balance_alert(
    db: &Pool,
    supplier_key: &str,
    merchant: &str,
    balance_fen: i64,
) -> Result<V> {
    supplier_key.into_checked(32)?;
    if merchant.chars().count() > 64 {
        return Err(bad("供应商商户编号无效"));
    }
    let mut t = db.begin().await?;
    // The alerts index is non-unique. Serialize even the first observation per supplier.
    let mutex = format!("alert.lock.{supplier_key}");
    q("INSERT INTO config_store(item,body,updated) VALUES(?,'{}',?) ON DUPLICATE KEY UPDATE item=item")
        .bind(mutex).bind(now()).execute(&mut *t).await?;
    let site = scalar::<_, String>(
        "SELECT body FROM config_store WHERE item='site.settings' LOCK IN SHARE MODE",
    )
    .fetch_optional(&mut *t)
    .await?
    .map(parse)
    .transpose()?
    .unwrap_or(V::Null);
    let threshold = site["upstreamBalanceAlertFen"].as_i64().unwrap_or(10000);
    let low = balance_fen < threshold;
    let at = now();
    if low {
        let msg = if balance_fen==i64::MIN {"供应商余额不可查，已暂停新采购".to_owned()} else {format!("扣除在途后余额 {balance_fen} 分，低于预警阈值 {threshold} 分")};
        let open:Option<String>=scalar("SELECT id FROM supplier_alerts WHERE supplier_key=? AND merchant=? AND status='open' LIMIT 1 FOR UPDATE")
            .bind(supplier_key).bind(merchant).fetch_optional(&mut *t).await?;
        if let Some(aid) = open {
            q("UPDATE supplier_alerts SET balance_fen=?,threshold_fen=?,message=? WHERE id=?")
                .bind(balance_fen)
                .bind(threshold)
                .bind(msg)
                .bind(aid)
                .execute(&mut *t)
                .await?;
        } else {
            q("INSERT INTO supplier_alerts(id,supplier_key,merchant,balance_fen,threshold_fen,message,created) VALUES(?,?,?,?,?,?,?)")
                .bind(id("A")).bind(supplier_key).bind(merchant).bind(balance_fen).bind(threshold).bind(msg).bind(at).execute(&mut *t).await?;
        }
    } else {
        q("UPDATE supplier_alerts SET status='resolved',resolved=? WHERE supplier_key=? AND merchant=? AND status='open'")
            .bind(at).bind(supplier_key).bind(merchant).execute(&mut *t).await?;
    }
    t.commit().await?;
    Ok(
        json!({"supplierKey":supplier_key,"merchant":merchant,"balanceFen":balance_fen,"thresholdFen":threshold,"low":low}),
    )
}

pub async fn admin_supplier_alerts(db: &Pool) -> Result<V> {
    let rows=q("SELECT id,supplier_key AS supplierKey,merchant,balance_fen AS balanceFen,threshold_fen AS thresholdFen,status,message,created,resolved
        FROM supplier_alerts ORDER BY status='open' DESC,created DESC LIMIT 500").fetch_all(db).await?;
    let alerts = views::many(
        rows,
        "id supplierKey merchant status message",
        "balanceFen thresholdFen created resolved",
    )?;
    Ok(json!({"alerts":alerts,"openCount":alerts.iter().filter(|x|x["status"]=="open").count()}))
}

pub async fn admin_resolve_alert(s: &App, uid: &str, aid: &str) -> Result<V> {
    let mut t = s.db.begin().await?;
    if q("UPDATE supplier_alerts SET status='resolved',resolved=? WHERE id=? AND status='open'")
        .bind(now())
        .bind(aid)
        .execute(&mut *t)
        .await?
        .rows_affected()
        == 0
    {
        return Err(missing());
    }
    audit(&mut t, uid, "解决供应商余额预警", aid, "").await?;
    t.commit().await?;
    Ok(json!({"id":aid,"status":"resolved"}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_live_unrestricted_prepaid_instances_can_change_plan() {
        let mut i = json!({"expires":101});
        assert!(upgradeable(&i,100));
        assert!(!upgradeable(&i,101));
        for stage in ["window","converted"]{
            assert!(!upgradeable(&json!({"expires":101,"afterSale":{"enabled":true,"stage":stage}}),100));
        }
        for (key,value) in [("_lifecycle","suspended"),("_lifecycle","reclaim_review"),
            ("state","terminated"),("state","suspended"),("status","已暂停"),
            ("suspendReason","violation"),("suspendReason","arrears")] {
            i[key] = json!(value);
            assert!(!upgradeable(&i,100));
            i.as_object_mut().unwrap().remove(key);
        }
    }

    #[test]
    fn credit_never_exceeds_net_capture() {
        for (raw,net,expected) in [(-9000,7500,-7500),(-9000,0,0),(-100,7500,-100),
            (-9000,-1,0),(100,0,100),(i64::MIN,100,-100)] {
            assert_eq!(capped_delta(raw,net),expected);
        }
    }

    #[test]
    fn prorate() {
        for (old,new,remaining,cycle,expected) in [
            (500,1000,15*DAY,30*DAY,250),(1000,500,75*DAY,30*DAY,-1250),
            (0,100,1,3,33),(100,0,1,3,-33),(1,2,3,1,3)] {
            assert_eq!(proration_delta_fen(old,new,remaining,cycle).unwrap(),expected);
        }
        for (remaining,cycle) in [(-1,1),(0,1),(1,0),(3654*DAY,DAY)] {
            assert!(proration_delta_fen(1,2,remaining,cycle).is_err());
        }
        assert!(proration_delta_fen(i64::MIN,i64::MAX,1,1).is_err());
    }
    #[test]
    fn visibility() {
        let mut o = json!({"active":true,"stale":false});
        assert!(visible(&o, false));
        apply_offer_metadata(&mut o, &json!({"visibility":"unlisted"})).unwrap();
        assert!(!visible(&o, false) && visible(&o, true));
        o["visibility"] = json!("hidden");
        assert!(!visible(&o, true));
        assert!(apply_offer_metadata(&mut o, &json!({"maxPerUser":-1})).is_err());
    }
    #[test]
    fn batch_snapshot_binds_every_offer() {
        let a = json!({"samples":[],"snapshotHash":"a"});
        let b = json!({"samples":[{"worstMarginFen":-25}],"snapshotHash":"b"});
        let all = aggregate(&[a, b.clone()]);
        assert_eq!(all["affectedCount"], 1);
        assert_ne!(all["snapshotHash"], aggregate(&[b])["snapshotHash"]);
    }
}
