use super::*;
use std::collections::BTreeMap;

fn integer(v: &V, key: &str, default: i64, min: i64, max: i64) -> Result<i64> {
    v.get(key)
        .map_or(Some(default), V::as_i64)
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| bad("金额、数量或时间范围无效"))
}

async fn customer(t: &mut Tx<'_>, v: &V) -> Result<String> {
    // All supplied identifiers must point at the same active customer.
    if ["uid", "email"]
        .iter()
        .any(|&k| !v[k].is_null() && !v[k].is_string())
    {
        return Err(bad("客户标识无效"));
    }
    let uid = st(v, "uid").trim();
    let email = st(v, "email").trim();
    let account = match v.get("accountNo") {
        None | Some(V::Null) => None,
        Some(V::String(a)) if a.trim().is_empty() => None,
        Some(a) => Some(
            a.as_i64()
                .or_else(|| a.as_str()?.trim().parse().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| bad("账号无效"))?,
        ),
    };
    if uid.is_empty() && email.is_empty() && account.is_none() {
        return Err(bad("请指定客户"));
    }
    scalar(
        "SELECT u.id FROM users u LEFT JOIN account_numbers n ON n.uid=u.id
        LEFT JOIN customer_profiles p ON p.uid=u.id
        WHERE u.role_code='user' AND COALESCE(p.disabled,0)=0
        AND (?='' OR u.id=?) AND (?='' OR u.email=?) AND (? IS NULL OR n.account_no=?)
        LOCK IN SHARE MODE",
    )
    .bind(uid)
    .bind(uid)
    .bind(email)
    .bind(email)
    .bind(account)
    .bind(account)
    .fetch_optional(&mut **t)
    .await?
    .ok_or_else(missing)
}

async fn adjustment(
    t: &mut Tx<'_>,
    actor: &str,
    uid: &str,
    oid: &str,
    kind: &str,
    totals: (i64, i64),
    reason: &str,
    title: &str,
) -> Result<()> {
    let (old, new) = totals;
    q("INSERT INTO order_adjustments(id,order_id,kind,old_total_fen,new_total_fen,reason,admin_uid,created)
        VALUES(?,?,?,?,?,?,?,?)")
        .bind(id("A")).bind(oid).bind(kind).bind(old).bind(new).bind(reason).bind(actor)
        .bind(now()).execute(&mut **t).await?;
    messages::push_system_in_tx(
        t,
        uid,
        "order",
        title,
        &format!("订单 {oid}，原金额 {old} 分，调整后金额 {new} 分。"),
        oid,
    )
    .await?;
    audit(t, actor, title, oid, &format!("{old} → {new} 分，{reason}")).await
}

// ':' is outside the public key alphabet, so raw keys cannot occupy this namespace.
pub(crate) async fn admin_intent(t: &mut Tx<'_>, actor: &str, route: &str, key: &str, v: &V) -> Result<(String, Option<V>)> {
    let scoped = format!("{route}:{}", hash(key));
    let mut body = v.clone();
    let fields = body.as_object_mut().ok_or_else(conflict)?;
    fields.remove("password");
    fields.remove("totpCode");
    let signature = hash(body.to_string());
    q("INSERT INTO intents VALUES(?,?,?,'',?) ON DUPLICATE KEY UPDATE request_key=request_key")
        .bind(actor).bind(&scoped).bind(&signature).bind(now()).execute(&mut **t).await?;
    let row = q("SELECT signature,result FROM intents WHERE uid=? AND request_key=? FOR UPDATE")
        .bind(actor).bind(&scoped).fetch_one(&mut **t).await?;
    if row.get::<&str,_>("signature") != signature {
        return Err(conflict());
    }
    let raw: String = row.get("result");
    Ok((scoped, if raw.is_empty() { None } else { Some(parse(raw)?) }))
}

pub(crate) async fn save_intent(t: &mut Tx<'_>, actor: &str, scoped: &str, result: &V) -> Result<()> {
    let saved = q("UPDATE intents SET result=? WHERE uid=? AND request_key=? AND result=''")
        .bind(result.to_string()).bind(actor).bind(scoped).execute(&mut **t).await?;
    if saved.rows_affected() != 1 { return Err(conflict()); }
    Ok(())
}

pub async fn manual_create_order(s: &App, admin_uid: &str, v: &V, key: &str) -> Result<V> {
    auth::confirm_sensitive(s, admin_uid, v).await?;
    let title = field(v, "title", 96)?;
    let reason = field(v, "reason", 300)?;
    let quantity = integer(v, "quantity", 1, 1, 20)?;
    let days = integer(v, "periodDays", 30, 1, 3650)?;
    let total = integer(v, "amountFen", 0, quantity, 100_000_000)?;
    let cost = integer(v, "costFen", 0, 0, 100_000_000)?;
    let mode = match v.get("paymentMode") {
        None => "unpaid",
        Some(V::String(m)) if matches!(m.as_str(), "wallet" | "offline" | "unpaid") => m.as_str(),
        _ => return Err(bad("付款方式无效")),
    };
    let paid = v
        .get("markPaid")
        .map_or(Some(false), V::as_bool)
        .ok_or_else(|| bad("付款标记无效"))?
        && mode != "unpaid";
    let offer = match v.get("offerId") {
        None | Some(V::Null) => "",
        Some(V::String(a)) if a.trim().is_empty() => "",
        _ => field(v, "offerId", 40)?,
    };
    let mut t = s.db.begin().await?;
    let (intent, prior) = admin_intent(&mut t, admin_uid, "admin/orders/manual-create", key, v).await?;
    if let Some(result) = prior { return Ok(result); }
    let uid = customer(&mut t, v).await?;
    let oid = id("B");
    let at = now();
    let split = |n: i64| {
        (0..quantity)
            .map(|i| n / quantity + i64::from(i < n % quantity))
            .collect::<Vec<_>>()
    };
    let prices = split(total);
    let mut line = json!({"_adminManual":true,"_merchant":rain::MERCHANT,"_pid":"","family":"rcs",
        "offerId":offer,"name":title,"periodDays":days,"period":format!("{days}天"),
        "quantity":quantity,"amount":total,"listTotal":total,"unitPricesFen":prices,
        "invoice":{"total":total,"listTotal":total,"discountFen":0,"couponCode":""}});
    if !offer.is_empty() {
        let o = parse(
            scalar("SELECT body FROM offers WHERE id=? FOR UPDATE")
                .bind(offer)
                .fetch_optional(&mut *t)
                .await?
                .ok_or_else(missing)?,
        )?;
        line["_pid"] = o["pid"].clone();
        line["family"] = o["family"].clone();
        line["version"] = o["version"].clone();
        checkout::available(&mut t, std::slice::from_ref(&line), true).await?;
    }
    q(
        "INSERT INTO orders(id,uid,label,kind,state,total,items,created,expires)
        VALUES(?,?,?,'新购','待支付',?,?,?,?)",
    )
    .bind(&oid)
    .bind(&uid)
    .bind(title)
    .bind(total)
    .bind(json!([line]).to_string())
    .bind(at)
    .bind(at + 86_400_000)
    .execute(&mut *t)
    .await?;
    q("INSERT INTO invoices(order_id,total) VALUES(?,?)")
        .bind(&oid)
        .bind(total)
        .execute(&mut *t)
        .await?;
    for (i, (&price, unit_cost)) in prices.iter().zip(split(cost)).enumerate() {
        line["_cost"] = json!(unit_cost);
        line["listPrice"] = json!(price);
        pricing::guard_job(&mut t, &line, unit_cost, price).await?;
        q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,updated,due)
            VALUES(?,?,?,?,?,?,'unpaid','待支付',?,'{}',?,?)")
            .bind(id("J")).bind(&oid).bind(&uid).bind(i as i64+1).bind(price).bind(unit_cost)
            .bind(line.to_string()).bind(at).bind(at).execute(&mut *t).await?;
    }
    if paid {
        // Match checkout::review: external receipts fund the hold, then worker captures once.
        if mode == "offline" {
            sales::credit(
                &mut t,
                admin_uid,
                &json!({"amount":total,"kind":"人工充值","userId":uid,
                "reference":format!("offline-{oid}"),"reason":format!("手工订单 {oid} 线下收款")}),
                None,
            )
            .await?;
        }
        checkout::hold(
            &mut t,
            &uid,
            &oid,
            total,
            if mode == "offline" {
                "线下转账"
            } else {
                "余额支付"
            },
        )
        .await?;
    }
    adjustment(
        &mut t,
        admin_uid,
        &uid,
        &oid,
        "manual_create",
        (0, total),
        reason,
        match (paid, mode) {
            (true, "offline") => "手工开单（已线下收款）",
            (true, _) => "手工开单（已冻结余额）",
            _ => "手工开单（待支付）",
        },
    )
    .await?;
    let result = json!({"id":oid,"orderId":oid,"total":total,"state":if paid {"待开通"} else {"待支付"}});
    save_intent(&mut t, admin_uid, &intent, &result).await?;
    t.commit().await?;
    Ok(result)
}

// Clamp sub-cent shares first, then use largest remainders with stable unit order.
fn allocate(weights: &[i64], total: i64) -> Result<Vec<i64>> {
    if weights.is_empty() || total < weights.len() as i64 || weights.iter().any(|w| *w <= 0) {
        return Err(bad("每个交付任务至少需保留一分"));
    }
    let mut remaining = total;
    let mut out = vec![0; weights.len()];
    let mut active: Vec<_> = (0..weights.len()).collect();
    active.sort_by_key(|&i| std::cmp::Reverse(weights[i]));
    let mut sum = weights.iter().map(|&w| i128::from(w)).sum::<i128>();
    while let Some(&i) = active.last() {
        if i128::from(weights[i]) * i128::from(remaining) >= sum {
            break;
        }
        out[i] = 1;
        remaining -= 1;
        sum -= i128::from(weights[i]);
        active.pop();
    }
    let mut fractions = Vec::new();
    for i in active {
        let n = i128::from(weights[i]) * i128::from(remaining);
        out[i] = (n / sum) as i64;
        fractions.push((std::cmp::Reverse(n % sum), i));
    }
    fractions.sort_unstable();
    for (_, i) in fractions
        .into_iter()
        .take((total - out.iter().sum::<i64>()) as usize)
    {
        out[i] += 1;
    }
    Ok(out)
}

async fn locked_order(t: &mut Tx<'_>, oid: &str, void: bool) -> Result<MySqlRow> {
    let row=q("SELECT id,uid,total,items,state,held,captured,paid,released FROM orders WHERE id=? FOR UPDATE")
        .bind(oid).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    let state: String = row.try_get("state")?;
    if row.try_get::<String, _>("id")? != oid
        || row.try_get::<Option<i64>, _>("paid")?.is_some()
        || row.try_get::<i64, _>("captured")? != 0
        || row.try_get::<i64, _>("released")? != 0
        || !(matches!(state.as_str(), "待支付" | "unpaid" | "支付宝待付")
            || void
                && matches!(
                    state.as_str(),
                    "待核款" | "pending_offline" | "waiting"
                ))
        || !void && row.try_get::<i64, _>("held")? != 0
    {
        return Err(conflict());
    }
    let invoice: Option<i64> = scalar(
        "SELECT total FROM invoices WHERE order_id=? AND applied=0 AND cancelled=0 FOR UPDATE",
    )
    .bind(oid)
    .fetch_optional(&mut **t)
    .await?;
    if invoice != Some(row.try_get("total")?) {
        return Err(conflict());
    }
    Ok(row)
}

async fn close_payment(t: &mut Tx<'_>, uid: &str, oid: &str, repricing: bool) -> Result<()> {
    // epay_orders has no status column. Retire the unique sale key and expire
    // the token. Keep voided sales linked for late-payment reconciliation.
    let Some(row)=q("SELECT CONVERT(id USING utf8mb4),paid_at,CAST(trade_no IS NOT NULL AS SIGNED) FROM epay_orders
        WHERE uid=? AND request_key=? FOR UPDATE")
        .bind(uid).bind(checkout::payment_key(oid)).fetch_optional(&mut **t).await? else {return Ok(())};
    if row.try_get::<Option<i64>, _>(1)?.is_some() || row.try_get::<i64, _>(2)? != 0 {
        return Err(conflict());
    }
    let pid: String = row.try_get(0)?;
    q("UPDATE payment_links SET expires=0 WHERE payment_id=?")
        .bind(&pid)
        .execute(&mut **t)
        .await?;
    q("UPDATE recharge_details SET review_state='closed' WHERE payment_id=?")
        .bind(&pid)
        .execute(&mut **t)
        .await?;
    if !repricing {
        return Ok(());
    }
    q("UPDATE epay_orders SET request_key=CONCAT('sale:closed:',id) WHERE id=? AND paid_at IS NULL")
        .bind(pid).execute(&mut **t).await?;
    Ok(())
}

pub async fn adjust_order_price(s: &App, admin_uid: &str, oid: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, admin_uid, v).await?;
    let total = integer(v, "newTotalFen", 0, 1, 100_000_000)?;
    let reason = field(v, "reason", 300)?;
    let mut t = s.db.begin().await?;
    let order = locked_order(&mut t, oid, false).await?;
    let uid: String = order.try_get("uid")?;
    let old: i64 = order.try_get("total")?;
    let mut body = parse(order.try_get("items")?)?;
    let items = body.as_array_mut().ok_or_else(conflict)?;
    let jobs = q("SELECT id,uid,state,price,cost,payload FROM jobs WHERE order_id=? ORDER BY unit_no FOR UPDATE")
        .bind(oid).fetch_all(&mut *t).await?;
    let weights: Vec<_> = jobs.iter().map(|j| j.get::<i64, _>("price")).collect();
    if jobs
        .iter()
        .any(|j| j.get::<String, _>("uid") != uid || j.get::<String, _>("state") != "unpaid")
        || weights.iter().map(|&w| i128::from(w)).sum::<i128>() != i128::from(old)
    {
        return Err(conflict());
    }
    let prices = allocate(&weights, total)?;
    let mut start = 0;
    for line in items.iter_mut() {
        let count = num(line, "quantity");
        if !(1..=20).contains(&count) {
            return Err(conflict());
        }
        let end = start + count as usize;
        if end > jobs.len() || weights[start..end].iter().sum::<i64>() != num(line, "amount") {
            return Err(conflict());
        }
        line["amount"] = json!(prices[start..end].iter().sum::<i64>());
        line["unitPricesFen"] = json!(&prices[start..end]);
        for i in start..end {
            let job = &jobs[i];
            let mut payload = parse(job.try_get("payload")?)?;
            if !payload.is_object() {
                return Err(conflict());
            }
            payload["amount"] = line["amount"].clone();
            payload["unitPricesFen"] = line["unitPricesFen"].clone();
            if payload["invoice"].is_object() {
                payload["invoice"]["total"] = json!(total);
            }
            pricing::guard_job(&mut t, &payload, job.try_get("cost")?, prices[i]).await?;
            q("UPDATE jobs SET price=?,payload=?,updated=? WHERE id=?")
                .bind(prices[i])
                .bind(payload.to_string())
                .bind(now())
                .bind(job.try_get::<String, _>("id")?)
                .execute(&mut *t)
                .await?;
        }
        start = end;
    }
    if start != jobs.len() {
        return Err(conflict());
    }
    if !items[0]["invoice"].is_object() {
        items[0]["invoice"] = json!({});
    }
    items[0]["invoice"]["total"] = json!(total);
    close_payment(&mut t, &uid, oid, true).await?;
    q("UPDATE orders SET total=?,items=?,state=IF(state='支付宝待付','待支付',state) WHERE id=?")
        .bind(total)
        .bind(body.to_string())
        .bind(oid)
        .execute(&mut *t)
        .await?;
    q("UPDATE invoices SET total=? WHERE order_id=?")
        .bind(total)
        .bind(oid)
        .execute(&mut *t)
        .await?;
    adjustment(
        &mut t,
        admin_uid,
        &uid,
        oid,
        "adjust_price",
        (old, total),
        reason,
        "订单调价",
    )
    .await?;
    t.commit().await?;
    Ok(json!({"id":oid,"oldTotalFen":old,"newTotalFen":total,"total":total}))
}

pub async fn void_order(s: &App, admin_uid: &str, oid: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, admin_uid, v).await?;
    let reason = field(v, "reason", 300)?;
    let mut t = s.db.begin().await?;
    let order = locked_order(&mut t, oid, true).await?;
    let uid: String = order.try_get("uid")?;
    let total: i64 = order.try_get("total")?;
    let held: i64 = order.try_get("held")?;
    let jobs =
        q("SELECT state,instance_id,remote_invoice,receipt,step FROM jobs WHERE order_id=? FOR UPDATE")
            .bind(oid)
            .fetch_all(&mut *t)
            .await?;
    for j in jobs {
        if !matches!(
            j.get::<String, _>("state").as_str(),
            "unpaid" | "waiting" | "pending_offline" | "manual" | "ready" | "cancelled"
        ) || j.try_get::<Option<String>, _>("instance_id")?.is_some()
            || j.try_get::<Option<String>, _>("remote_invoice")?.is_some()
            || parse(j.try_get("receipt")?)? != json!({})
            || (j.get::<&str,_>("state")=="ready" && j.get::<&str,_>("step")!="待采购")
        {
            return Err(conflict());
        }
    }
    q("DELETE r FROM procurement_reserves r JOIN jobs j ON j.id=r.job_id WHERE j.order_id=? AND r.settled=0").bind(oid).execute(&mut *t).await?;
    close_payment(&mut t, &uid, oid, false).await?;
    if held < 0 || held > total {
        return Err(conflict());
    }
    if held > 0 {
        let frozen:i64=scalar("SELECT CAST(COALESCE(SUM(delta_frozen),0) AS SIGNED) FROM ledger WHERE order_id=? AND uid=?")
            .bind(oid).bind(&uid).fetch_one(&mut *t).await?;
        if frozen != held {
            return Err(conflict());
        }
        sales::post(
            &mut t,
            &uid,
            &format!("void-{oid}"),
            Some(oid),
            "解冻",
            "订单作废",
            0,
            -held,
        )
        .await?;
    }
    q("UPDATE orders SET state='已取消',held=0,released=? WHERE id=?")
        .bind(held)
        .bind(oid)
        .execute(&mut *t)
        .await?;
    q("UPDATE invoices SET cancelled=total WHERE order_id=?")
        .bind(oid)
        .execute(&mut *t)
        .await?;
    q("UPDATE jobs SET state='cancelled',step='已作废',updated=? WHERE order_id=? AND state<>'done'")
        .bind(now()).bind(oid).execute(&mut *t).await?;
    q("UPDATE instances SET pending=NULL WHERE pending=?")
        .bind(oid)
        .execute(&mut *t)
        .await?;
    coupons::restore_in_tx(&mut t, oid).await?;
    adjustment(
        &mut t,
        admin_uid,
        &uid,
        oid,
        "void",
        (total, 0),
        reason,
        "订单作废",
    )
    .await?;
    t.commit().await?;
    Ok(json!({"id":oid,"state":"已取消","releasedFen":held}))
}

pub async fn wallet_debit(s: &App, admin_uid: &str, v: &V, key: &str) -> Result<V> {
    auth::confirm_sensitive(s, admin_uid, v).await?;
    let amount = integer(v, "amountFen", 0, 1, 100_000_000)?;
    let category = field(v, "category", 16)?;
    let reason = field(v, "reason", 300)?;
    if !matches!(category, "correction" | "fee" | "clawback" | "other")
        || reason.chars().count() < 2
        || key.trim().is_empty()
        || key.len() > 96
        || !key.is_ascii()
    {
        return Err(bad("扣款类别、原因或幂等键无效"));
    }
    let event_key = format!("admin-debit-{key}");
    let mut t = s.db.begin().await?;
    let uid = customer(&mut t, v).await?;
    let sig = hash(json!(["admin_debit", uid, category, amount, reason]).to_string());
    q(
        "INSERT INTO intents(uid,request_key,signature,result,created) VALUES(?,?,?,'',?)
        ON DUPLICATE KEY UPDATE request_key=request_key",
    )
    .bind(admin_uid)
    .bind(key)
    .bind(&sig)
    .bind(now())
    .execute(&mut *t)
    .await?;
    let intent = q("SELECT signature,result FROM intents WHERE uid=? AND request_key=? FOR UPDATE")
        .bind(admin_uid)
        .bind(key)
        .fetch_one(&mut *t)
        .await?;
    if intent.try_get::<String, _>(0)? != sig {
        return Err(conflict());
    }
    let prior: String = intent.try_get(1)?;
    if !prior.is_empty() {
        t.rollback().await?;
        return parse(prior);
    }
    let balance: i64 = scalar("SELECT balance FROM wallets WHERE uid=? FOR UPDATE")
        .bind(&uid)
        .fetch_optional(&mut *t)
        .await?
        .ok_or_else(missing)?;
    if balance < amount {
        return Err(fail(409, "INSUFFICIENT", "客户可用余额不足"));
    }
    let detail = format!("{category}，{reason}");
    let label: String = detail.chars().take(100).collect();
    sales::post(
        &mut t,
        &uid,
        &event_key,
        None,
        "admin_debit",
        &label,
        -amount,
        0,
    )
    .await
    .map_err(|e| {
        if e.downcast_ref::<sqlx::Error>()
            .and_then(|e| e.as_database_error())
            .is_some_and(|db| db.is_unique_violation())
        {
            conflict()
        } else {
            e
        }
    })?;
    let flow: String = scalar("SELECT id FROM ledger WHERE event_key=?")
        .bind(&event_key)
        .fetch_one(&mut *t)
        .await?;
    messages::push_system_in_tx(
        &mut t,
        &uid,
        "finance",
        "钱包扣款",
        &format!("已扣除 {amount} 分，{detail}"),
        &flow,
    )
    .await?;
    audit(
        &mut t,
        admin_uid,
        "钱包扣款",
        &uid,
        &format!("{flow}，{amount} 分，{detail}"),
    )
    .await?;
    let result = json!({"id":flow,"uid":uid,"amountFen":amount,"balanceFen":balance-amount});
    q("UPDATE intents SET result=? WHERE uid=? AND request_key=?")
        .bind(result.to_string())
        .bind(admin_uid)
        .bind(key)
        .execute(&mut *t)
        .await?;
    t.commit().await?;
    Ok(result)
}

#[derive(Default)]
struct Totals {
    new_sales: i64,
    renew: i64,
    exchange: i64,
    recharge: i64,
    refunds: i64,
    cost: i64,
    fees: i64,
    commission: i64,
    reversed: i64,
    orders: i64,
    refund_count: i64,
}

impl Totals {
    fn profit(&self) -> i64 {
        self.new_sales + self.renew + self.exchange
            - self.refunds
            - self.cost
            - self.fees
            - (self.commission - self.reversed)
    }

    fn value(&self) -> V {
        json!({"newSalesFen":self.new_sales,"renewSalesFen":self.renew,
            "totalSalesFen":self.new_sales+self.renew,"exchangeFeeFen":self.exchange,
            "rechargeFen":self.recharge,"refundFen":self.refunds,"procurementCostFen":self.cost,
            "gatewayFeeFen":self.fees,"commissionFen":self.commission,
            "commissionReversedFen":self.reversed,"netProfitFen":self.profit(),
            "orderCount":self.orders,"refundCount":self.refund_count})
    }
}

pub async fn report(s: &App, v: &V) -> Result<V> {
    let at = now();
    let from = integer(v, "from", at - 30 * 86_400_000, 0, 253_402_271_999_999)?;
    let to = integer(v, "to", at, from, 253_402_271_999_999)?;
    let fmt = match v.get("granularity").map(V::as_str) {
        None | Some(Some("day")) => "%Y-%m-%d",
        Some(Some("month")) => "%Y-%m",
        _ => return Err(bad("请选择按日或按月统计")),
    };
    // Beijing calendar boundaries without relying on MySQL time zone tables.
    let bucket = |time: &str| {
        format!("DATE_FORMAT(TIMESTAMPADD(SECOND,({time}) DIV 1000,'1970-01-01 08:00:00'),'{fmt}')")
    };
    let mut t = s.db.begin().await?;
    let mut periods = BTreeMap::<String, Totals>::new();
    let mut summary = Totals::default();
    // Recognize captured services only. Exchange turnover is pass-through.
    // Group independent event streams before combining them to avoid join fan-out.
    for (time, source, filter, metric, amount) in [
        (
            "paid",
            "orders",
            "captured>0 AND kind IN ('新购','续费')",
            "IF(kind='续费','renew','new')",
            "captured",
        ),
        (
            "COALESCE(reviewed,updated)",
            "refund_requests",
            "status IN ('approved','completed')",
            "'refund'",
            "amount_fen",
        ),
        (
            "sold_at",
            "exchange_meta",
            "sold_at IS NOT NULL",
            "'exchange'",
            "fee_fen",
        ),
        (
            "COALESCE(settled,created)",
            "commission_entries",
            "status='settled' AND kind<>'clawback'",
            "'commission'",
            "amount_fen",
        ),
        (
            "created",
            "commission_reversals",
            "status='completed'",
            "'reversed'",
            "amount_fen",
        ),
    ] {
        let sql = format!(
            "SELECT {} AS period_key,CONVERT({metric} USING utf8mb4) AS metric_key,
            CAST(SUM({amount}) AS SIGNED),CAST(COUNT(*) AS SIGNED) FROM {source}
            WHERE {time} BETWEEN ? AND ? AND {filter} GROUP BY period_key,metric_key",
            bucket(time)
        );
        for row in q(&sql).bind(from).bind(to).fetch_all(&mut *t).await? {
            let period = periods.entry(row.try_get(0)?).or_default();
            let kind: String = row.try_get(1)?;
            let n: i64 = row.try_get(2)?;
            let count: i64 = row.try_get(3)?;
            for target in [period, &mut summary] {
                match kind.as_str() {
                    "new" => {
                        target.new_sales += n;
                        target.orders += count;
                    }
                    "renew" => {
                        target.renew += n;
                        target.orders += count;
                    }
                    "refund" => {
                        target.refunds += n;
                        target.refund_count += count;
                    }
                    "exchange" => target.exchange += n,
                    "commission" => target.commission += n,
                    "reversed" => target.reversed += n,
                    _ => return Err(conflict()),
                }
            }
        }
    }
    let mut channels = BTreeMap::<String, (i64, i64, i64)>::new();
    let sql = format!(
        "SELECT {} AS period_key,COALESCE(d.channel,'alipay') AS channel_key,
        CAST(COUNT(*) AS SIGNED),CAST(SUM(e.amount) AS SIGNED),
        CAST(SUM(e.amount-e.gateway_amount) AS SIGNED),
        CAST(SUM(IF(e.request_key LIKE 'sale:%',0,e.amount)) AS SIGNED)
        FROM epay_orders e LEFT JOIN recharge_details d ON d.payment_id=e.id
        WHERE e.paid_at BETWEEN ? AND ? GROUP BY period_key,channel_key",
        bucket("e.paid_at")
    );
    for row in q(&sql).bind(from).bind(to).fetch_all(&mut *t).await? {
        let channel = channels.entry(row.try_get(1)?).or_default();
        let fee: i64 = row.try_get(4)?;
        let recharge: i64 = row.try_get(5)?;
        channel.0 += row.try_get::<i64, _>(2)?;
        channel.1 += row.try_get::<i64, _>(3)?;
        channel.2 += fee;
        for target in [periods.entry(row.try_get(0)?).or_default(), &mut summary] {
            target.fees += fee;
            target.recharge += recharge;
        }
    }
    let mut suppliers = BTreeMap::<String, (i64, i64, i64)>::new();
    let sql=format!("SELECT {} AS period_key,
        CONVERT(CASE WHEN JSON_EXTRACT(j.payload,'$._adminManual')=true AND JSON_UNQUOTE(JSON_EXTRACT(j.payload,'$.offerId'))='' THEN 'manual'
        ELSE COALESCE(NULLIF(JSON_UNQUOTE(JSON_EXTRACT(j.payload,'$.supplier')),''),
            NULLIF(JSON_UNQUOTE(JSON_EXTRACT(j.payload,'$._merchant')),''),'primary') END USING utf8mb4) AS supplier_key,
        CAST(COUNT(*) AS SIGNED),CAST(SUM(j.price) AS SIGNED),CAST(SUM(j.cost) AS SIGNED)
        FROM orders o JOIN jobs j ON j.order_id=o.id
        WHERE o.paid BETWEEN ? AND ? AND o.captured>0 AND o.kind IN ('新购','续费') AND j.state='done'
        GROUP BY period_key,supplier_key",bucket("o.paid"));
    for row in q(&sql).bind(from).bind(to).fetch_all(&mut *t).await? {
        let supplier = suppliers.entry(row.try_get(1)?).or_default();
        let cost: i64 = row.try_get(4)?;
        supplier.0 += row.try_get::<i64, _>(2)?;
        supplier.1 += row.try_get::<i64, _>(3)?;
        supplier.2 += cost;
        periods.entry(row.try_get(0)?).or_default().cost += cost;
        summary.cost += cost;
    }
    t.commit().await?;
    let series = periods
        .into_iter()
        .map(|(key, totals)| {
            let mut row = totals.value();
            row["bucket"] = json!(key);
            row
        })
        .collect::<Vec<_>>();
    let channels=channels.into_iter().map(|(channel,(count,amount,fee))|
        json!({"channel":channel,"count":count,"amountFen":amount,"feeFen":fee})).collect::<Vec<_>>();
    let suppliers=suppliers.into_iter().map(|(supplier,(count,sales,cost))|
        json!({"supplier":supplier,"count":count,"salesFen":sales,"costFen":cost,"marginFen":sales-cost})).collect::<Vec<_>>();
    Ok(
        json!({"summary":summary.value(),"series":series,"byChannel":channels,"bySupplier":suppliers}),
    )
}

fn csv_cell(value: &V) -> String {
    if let V::Number(n) = value {
        return n.to_string();
    }
    let text = value.as_str().unwrap_or_default();
    let prefix = if text.starts_with(['\t', '\r', '\n'])
        || text
            .trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
            .starts_with(['=', '+', '-', '@'])
    {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{}\"", text.replace('"', "\"\""))
}

pub async fn export_report(s: &App, v: &V) -> Result<V> {
    let data = report(s, v).await?;
    let keys = [
        "bucket",
        "newSalesFen",
        "renewSalesFen",
        "totalSalesFen",
        "exchangeFeeFen",
        "rechargeFen",
        "refundFen",
        "procurementCostFen",
        "gatewayFeeFen",
        "commissionFen",
        "commissionReversedFen",
        "netProfitFen",
        "orderCount",
        "refundCount",
    ];
    let mut csv = format!("\u{feff}{}\r\n", keys.join(","));
    let series = vals(&data["series"])?;
    for row in series {
        csv.push_str(
            &keys
                .iter()
                .map(|&k| csv_cell(&row[k]))
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push_str("\r\n");
    }
    Ok(json!({"filename":format!("finance-{}.csv",now()),"count":series.len(),"csv":csv}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proportional_repricing() {
        let weights = [1, 10, 10, 79];
        for total in 4..=301 {
            let prices = allocate(&weights, total).unwrap();
            assert!(prices.iter().all(|&p| p >= 1));
            let lines = [
                prices[..2].iter().sum::<i64>(),
                prices[2..].iter().sum::<i64>(),
            ];
            assert_eq!(lines.iter().sum::<i64>(), total);
        }
        assert_eq!(allocate(&weights, 200).unwrap(), [2, 20, 20, 158]);
        assert_eq!(allocate(&[10, 10, 10], 10).unwrap(), [4, 3, 3]);
        assert!(allocate(&weights, 3).is_err());
    }

    #[test]
    fn refunds_and_reversals() {
        let totals = Totals {
            new_sales: 1000,
            renew: 200,
            exchange: 30,
            recharge: 9000,
            refunds: 500,
            cost: 400,
            fees: 10,
            commission: 80,
            reversed: 35,
            ..Totals::default()
        };
        assert_eq!(totals.profit(), 275);
    }

    #[test]
    fn csv_numbers_and_strings() {
        assert_eq!(csv_cell(&json!(-100)), "-100");
        assert_eq!(csv_cell(&json!("-100")), "\"'-100\"");
        assert_eq!(csv_cell(&json!(" =1,2\"")), "\"' =1,2\"\"\"");
        assert_eq!(csv_cell(&json!("a\r\nb")), "\"a\r\nb\"");
    }
}
