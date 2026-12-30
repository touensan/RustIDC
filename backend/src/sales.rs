use super::*;
// balance is spendable. amount changes total ownership, df only transfers to/from frozen.
pub async fn post(
    t: &mut Tx<'_>,
    uid: &str,
    event: &str,
    order: Option<&str>,
    kind: &str,
    label: &str,
    amount: i64,
    df: i64,
) -> Result<()> {
    let r = q("SELECT balance,frozen FROM wallets WHERE uid=? FOR UPDATE")
        .bind(uid)
        .fetch_optional(&mut **t)
        .await?
        .ok_or_else(missing)?;
    let b = r.get::<i64, _>(0) + amount - df;
    let f = r.get::<i64, _>(1) + df;
    if b < 0 {
        return Err(fail(402, "INSUFFICIENT", "可用余额不足"));
    }
    if f < 0 || b + f > 1_000_000_000_000 {
        return Err(bad("余额超出允许范围"));
    }
    q("UPDATE wallets SET balance=?,frozen=? WHERE uid=?")
        .bind(b)
        .bind(f)
        .bind(uid)
        .execute(&mut **t)
        .await?;
    q("INSERT INTO ledger VALUES(?,?,?,?,?,?,?,?,?,?,?)")
        .bind(id("F"))
        .bind(event)
        .bind(uid)
        .bind(order)
        .bind(kind)
        .bind(label)
        .bind(amount)
        .bind(df)
        .bind(b)
        .bind(f)
        .bind(now())
        .execute(&mut **t)
        .await?;
    Ok(())
}
pub(super) async fn credit(t: &mut Tx<'_>, actor: &str, v: &V, original: Option<&str>) -> Result<V> {
    let reason = field(v, "reason", 240)?;
    let reference = field(v, "reference", 96)?;
    let (uid, amount, kind) = if let Some(source) = original {
        let r = q("SELECT uid,amount FROM credits WHERE id=? AND amount>0 FOR UPDATE")
            .bind(source)
            .fetch_optional(&mut **t)
            .await?
            .ok_or_else(missing)?;
        (r.get::<String, _>(0), -r.get::<i64, _>(1), "冲正")
    } else {
        let n = num(v, "amount");
        let kind = st(v, "kind");
        if !(1..=100_000_000).contains(&n) || !matches!(kind, "人工充值" | "赠送") {
            return Err(bad("入账金额或类型无效"));
        }
        (field(v, "userId", 40)?.to_owned(), n, kind)
    };
    if uid == actor {
        return Err(bad("不可为自己加款"));
    }
    let cid = id("C");
    q("INSERT INTO credits VALUES(?,?,?,?,?,?,?,?,?)")
        .bind(&cid)
        .bind(reference)
        .bind(&uid)
        .bind(actor)
        .bind(original)
        .bind(amount)
        .bind(kind)
        .bind(reason)
        .bind(now())
        .execute(&mut **t)
        .await?;
    post(t, &uid, &cid, None, kind, kind, amount, 0).await?;
    audit(
        t,
        actor,
        kind,
        &uid,
        &format!(
            "{amount} 分，凭据 {reference}，原单 {}，{reason}",
            original.unwrap_or("无")
        ),
    )
    .await?;
    Ok(json!({"id":cid,"message":"已记入钱包流水"}))
}
async fn quote(t: &mut Tx<'_>, uid: &str, qid: &str) -> Result<V> {
    let a = parse(
        scalar("SELECT body FROM quotes WHERE uid=? AND id=? AND used_by IS NULL FOR UPDATE")
            .bind(uid)
            .bind(qid)
            .fetch_optional(&mut **t)
            .await?
            .ok_or_else(missing)?,
    )?;
    if num(&a, "expiresAt") <= now() {
        return Err(fail(409, "EXPIRED", "请重新核对商品金额"));
    }
    Ok(a)
}
async fn valid(t: &mut Tx<'_>, s: &App, a: &V, issued: bool) -> Result<V> {
    let o = parse(
        scalar("SELECT body FROM offers WHERE id=? LOCK IN SHARE MODE")
            .bind(st(a, "offerId"))
            .fetch_optional(&mut **t)
            .await?
            .ok_or_else(missing)?,
    )?;
    if !issued && a.get("trafficPackGB").is_some() {
        let facts = parse(scalar("SELECT body FROM config_store WHERE item='rain.facts' LOCK IN SHARE MODE")
            .fetch_optional(&mut **t).await?.ok_or_else(conflict)?)?;
        let fee = rain::pack_fee(&facts[st(&o,"pid")],num(a,"trafficPackGB"))?;
        if o["charge"]!="package_traffic" || fee != num(a,"unitSetup")
            || fee * num(a,"quantity") != num(a,"trafficPackAmount") { return Err(conflict()); }
    }
    if (!issued && a["version"] != o["version"])
        || (!issued && a["dataDisks"].as_array().is_some_and(|d| !d.is_empty()) && num(a,"dataDiskAmount")<=0)
        || a["_pid"] != o["pid"]
        || a["_merchant"] != o["merchant"]
        || (a["_merchant"] != s.merchant && a["_merchant"] != rain::MERCHANT)
        || o["stale"] != false
        || a["instanceId"].is_null() && o["active"] != true
    {
        return Err(fail(409, "STALE", "配置或价格有变，请重新选择"));
    }
    Ok(o)
}
async fn remove(t: &mut Tx<'_>, uid: &str, cid: &str) -> Result<()> {
    let qid: String = scalar("SELECT quote_id FROM cart_lines WHERE uid=? AND id=? FOR UPDATE")
        .bind(uid)
        .bind(cid)
        .fetch_optional(&mut **t)
        .await?
        .ok_or_else(missing)?;
    q("UPDATE quotes SET used_by='removed' WHERE id=? AND used_by IS NULL")
        .bind(&qid)
        .execute(&mut **t)
        .await?;
    q("DELETE FROM cart_lines WHERE id=?")
        .bind(cid)
        .execute(&mut **t)
        .await?;
    Ok(())
}
async fn add(t: &mut Tx<'_>, s: &App, uid: &str, v: &V) -> Result<V> {
    let qid = field(v, "quoteId", 40)?;
    let cid = if !st(v, "cartId").is_empty() {
        let cid = field(v, "cartId", 40)?;
        remove(t, uid, cid).await?;
        cid.to_string()
    } else {
        id("K")
    };
    let a = quote(t, uid, qid).await?;
    if !a["instanceId"].is_null() {
        return Err(bad("续费请从实例直接下单"));
    }
    valid(t, s, &a, false).await?;
    q("INSERT INTO cart_lines VALUES(?,?,?,?)")
        .bind(&cid)
        .bind(uid)
        .bind(qid)
        .bind(now())
        .execute(&mut **t)
        .await?;
    Ok(json!({"id":cid}))
}
async fn order(t: &mut Tx<'_>, s: &App, uid: &str, v: &V) -> Result<V> {
    let mut quantities = std::collections::BTreeMap::<String, (i64, i64)>::new();
    let mut require_kyc = false;
    let oid = id("B");
    let mut ids = Vec::new();
    if !v["quoteId"].is_null() {
        if !v["cartIds"].is_null() {
            return Err(bad("只可选择一种结算方式"));
        }
        ids.push(field(v, "quoteId", 40)?.to_owned());
    } else {
        let lines = vals(&v["cartIds"])?;
        if !(1..=20).contains(&lines.len()) {
            return Err(bad("每次请选择 1 至 20 行商品"));
        }
        let confirmed = vals(&v["cartQuoteIds"])?;
        if confirmed.len() != lines.len() { return Err(conflict()); }
        for (item, expected) in lines.iter().zip(confirmed) {
            let cid = item.as_str().ok_or_else(missing)?;
            let qid: String =
                scalar("SELECT quote_id FROM cart_lines WHERE id=? AND uid=? FOR UPDATE")
                    .bind(cid)
                    .bind(uid)
                    .fetch_optional(&mut **t)
                    .await?
                    .ok_or_else(missing)?;
            if expected.as_str() != Some(qid.as_str()) { return Err(conflict()); }
            ids.push(qid)
        }
    }
    let mut items = Vec::new();
    let mut amount = 0;

    let mut units = 0;
    let mut rid = None;
    for qid in ids {
        let a = quote(t, uid, &qid).await?;
        let offer = valid(t, s, &a, false).await?;
        require_kyc |= offer["requireKyc"] == true;
        if let Some(i) = a["instanceId"].as_str() {
            let r = q("SELECT body,pending FROM instances WHERE id=? AND uid=? FOR UPDATE")
                .bind(i)
                .bind(uid)
                .fetch_optional(&mut **t)
                .await?
                .ok_or_else(missing)?;
            if r.get::<Option<String>, _>("pending").is_some()
                || parse(r.get(0))?["policy"]["renew"]==false
                || parse(r.get(0))?["expires"] != a["before"]
            {
                return Err(fail(409, "RENEW_PENDING", "存在待处理续费或到期时间已更新"));
            }
            q("UPDATE instances SET pending=? WHERE id=?")
                .bind(&oid)
                .bind(i)
                .execute(&mut **t)
                .await?;
            rid = Some(i.to_owned());
        }
        q("UPDATE quotes SET used_by=? WHERE id=?")
            .bind(&oid)
            .bind(&qid)
            .execute(&mut **t)
            .await?;
        q("DELETE FROM cart_lines WHERE quote_id=? AND uid=?")
            .bind(&qid)
            .bind(uid)
            .execute(&mut **t)
            .await?;
        let count = num(&a, "quantity");
        if !(1..=20).contains(&count) || units + count > 20 {
            return Err(bad("每单最多 20 台"));
        }
        if a["instanceId"].is_null() {
            if !commerce_ops::visible(&offer, true) { return Err(missing()); }
            let entry = quantities.entry(st(&offer, "id").to_owned())
                .or_insert((0, num(&offer, "maxPerUser")));
            entry.0 += count;
        }
        units += count;
        amount += num(&a, "amount");
        items.push(a);
    }
    enterprise_kyc::check_order_identity_gate(&s.db, uid, require_kyc).await?;
    for (offer_id, (count, max)) in quantities {
        commerce_ops::check_per_user_limit(t, uid, &offer_id, count, max).await?;
    }
    let code = match v.get("couponCode") {
        None | Some(V::Null) => "",
        Some(V::String(value)) => value.trim(),
        _ => return Err(bad("优惠券码格式无效")),
    };
    let mut prices = Vec::new();
    let mut list_total = 0;
    let list_amount = |line: &V| {
        num(line, "listAmount")
            .max(num(line, "listPrice") * num(line, "quantity"))
            .max(num(line, "amount"))
    };
    for line in &items {
        let count = num(line, "quantity");
        let subtotal = num(line, "amount");
        let list = list_amount(line);
        list_total += list;
        for i in 0..count {
            prices.push(subtotal / count + i64::from(i < subtotal % count));
        }
    }
    let discount = if code.is_empty() {
        0
    } else {
        coupons::redeem_in_tx(t, uid, &oid, code, amount, list_total).await?
    };
    let paid = coupons::allocate(&prices, discount)?;
    amount -= discount;
    let mut start = 0;
    for line in &mut items {
        let count = num(line, "quantity") as usize;
        let end = start + count;
        let subtotal = num(line, "amount");
        let list = list_amount(line);
        let line_paid = paid[start..end].iter().sum::<i64>();
        line["amount"] = json!(line_paid);
        line["listTotal"] = json!(list);
        line["couponCode"] = json!(code);
        line["discountFen"] = json!(subtotal - line_paid);
        line["unitPricesFen"] = json!(&paid[start..end]);
        for (index, price) in paid[start..end].iter().enumerate() {
            pricing::guard_job(t,line,num(line,"_cost"),*price).await?;
            let mut job_line = line.clone();
            job_line["listPrice"] =
                json!(list / count as i64 + i64::from((index as i64) < list % count as i64));
            if count > 1 && line["_alias"].is_string() {
                let stem: String = st(line, "_alias").chars().take(61).collect();
                job_line["_alias"] = json!(format!("{stem}-{}", index + 1));
            }
            q("INSERT INTO jobs(id,order_id,uid,unit_no,price,cost,state,step,payload,receipt,updated,due) VALUES(?,?,?,?,?,?,'unpaid','待支付',?,'{}',?,?)")
                .bind(id("J")).bind(&oid).bind(uid).bind((start+index+1) as i64).bind(*price).bind(num(line,"_cost"))
                .bind(job_line.to_string()).bind(now()).bind(now()).execute(&mut **t).await?;
        }
        start = end;
    }
    // invoices.order_id shares the order's immutable item body. Keep a single
    // invoice snapshot in the first item without changing the array contract.
    let invoice =
        json!({"couponCode":code,"discountFen":discount,"listTotal":list_total,"total":amount});
    items[0]["invoice"] = invoice.clone();
    if items.iter().any(|a| a["_merchant"]==rain::MERCHANT) {
        checkout::available(t,&items,false).await?;
        if !(1..=100_000_000).contains(&amount) {return Err(bad("请拆分订单后支付"));}
    }
    let label = if units == 1 {
        st(&items[0], "name").to_owned()
    } else {
        format!("云服务 × {units}")
    };
    let kind = if rid.is_some() { "续费" } else { "新购" };
    // A cart is a saved configuration. Only the issued invoice fixes its amount.
    let created = now();
    let exp = created + 86_400_000;
    q("INSERT INTO orders(id,uid,label,kind,state,total,items,instance_id,created,expires) VALUES(?,?,?,?,'待支付',?,?,?,?,?)").bind(&oid).bind(uid).bind(&label).bind(kind).bind(amount).bind(json!(items).to_string()).bind(rid).bind(created).bind(exp).execute(&mut **t).await?;
    q("INSERT INTO invoices(order_id,total) VALUES(?,?)")
        .bind(&oid)
        .bind(amount)
        .execute(&mut **t)
        .await?;
    audit(t, uid, "提交订单", &oid, kind).await?;
    Ok(json!({"id":oid,"couponCode":code,"discountFen":discount,"listTotal":list_total,"total":amount}))
}
pub async fn cancel(t: &mut Tx<'_>, actor: &str, oid: &str, state: &str) -> Result<()> {
    let changed=q("UPDATE orders SET state=? WHERE id=? AND state IN ('待支付','待核款','支付宝待付')")
        .bind(state)
        .bind(oid)
        .execute(&mut **t)
        .await?;
    if changed.rows_affected()!=1 {return Err(conflict());}
    coupons::restore_in_tx(t,oid).await?;
    q("UPDATE invoices SET cancelled=total WHERE order_id=?")
        .bind(oid)
        .execute(&mut **t)
        .await?;
    q("UPDATE jobs SET state='cancelled',step=?,updated=? WHERE order_id=? AND state='unpaid'")
        .bind(state)
        .bind(now())
        .bind(oid)
        .execute(&mut **t)
        .await?;
    q("UPDATE instances SET pending=NULL WHERE pending=?")
        .bind(oid)
        .execute(&mut **t)
        .await?;
    audit(t, actor, state, oid, "").await
}
async fn change(t: &mut Tx<'_>, s: &App, uid: &str, oid: &str, pay: bool) -> Result<V> {
    let r = q("SELECT state,total,expires,items FROM orders WHERE uid=? AND id=? FOR UPDATE")
        .bind(uid)
        .bind(oid)
        .fetch_optional(&mut **t)
        .await?
        .ok_or_else(missing)?;
    if !pay && matches!(r.get::<String,_>(0).as_str(),"待核款"|"支付宝待付") {
        cancel(t,uid,oid,"已取消").await?;
        return Ok(json!({"id":oid}));
    }
    if r.get::<String, _>(0) != "待支付" {
        return Err(conflict());
    }
    if !pay {
        cancel(t, uid, oid, "已取消").await?;
        return Ok(json!({"id":oid}));
    }
    if vals(&parse(r.get(3))?)?.iter().any(checkout::supported) {
        let total=checkout::check(t,uid,oid,"待支付").await?;
        return checkout::hold(t,uid,oid,total,"余额支付").await;
    }
    if !s.procurement.allows(uid, oid) {
        return Err(fail(403, "NOT_OPEN", "该商品尚未开放支付，余额未扣除"));
    }
    if r.get::<i64, _>(2) <= now() {
        return Err(fail(409, "EXPIRED", "订单已过期，请重新下单"));
    }
    for item in vals(&parse(r.get(3))?)? {
        valid(t, s, item, true).await?;
    }
    let rows=q("SELECT id,price,cost FROM jobs WHERE order_id=? AND state='unpaid' ORDER BY unit_no FOR UPDATE").bind(oid).fetch_all(&mut **t).await?;
    let total = r.get::<i64, _>(1);
    let cost = rows.iter().map(|r| r.get::<i64, _>(2)).sum::<i64>();
    if (matches!(s.procurement, Procurement::Trial { .. }) && rows.len() != 1)
        || cost > s.limit
        || cost <= 0
        || rows.iter().map(|r| r.get::<i64, _>(1)).sum::<i64>() != total
    {
        return Err(bad("订单超出当前采购限额"));
    }
    for job in &rows {
        let j = job.get::<String, _>(0);
        post(
            t,
            uid,
            &format!("hold-{j}"),
            Some(oid),
            "冻结",
            "订单支付冻结",
            0,
            job.get(1),
        )
        .await?;
    }
    q("UPDATE orders SET state='已冻结',held=total WHERE id=?")
        .bind(oid)
        .execute(&mut **t)
        .await?;
    q("UPDATE jobs SET state='ready',step='待采购',due=?,updated=? WHERE order_id=? AND state='unpaid'").bind(now()).bind(now()).bind(oid).execute(&mut **t).await?;
    audit(t, uid, "订单冻结", oid, &format!("{total} 分")).await?;
    Ok(json!({"id":oid}))
}
pub async fn write(s: &App, uid: &str, method: &str, p: &[&str], key: &str, v: &V) -> Result<V> {
    if method=="POST" && matches!(p,["orders"] | ["instances",_,"stock-renew"]) {
        site_ops::check_restriction(&s.db,uid,"order").await?;
    }
    if matches!(p, ["admin","exchange",_,_] | ["admin","ownedMofang","assign"] | ["admin", "credits", ..] | ["admin","customers","change" | "create"] | ["admin","traffic",_] | ["admin","orders",_,"offline"] | ["admin","jobs",_,"manual"]) {
        auth::confirm_sensitive(s, uid, v).await?
    }
    if v.get("amount").is_some() && p != ["admin", "credits"]
        || ["price", "total", "cost", "unitRecurring", "unitSetup"]
            .iter()
            .any(|k| v.get(k).is_some())
    {
        return Err(bad("请使用服务器报价"));
    }
    let mut params = v.clone();
    if let Some(m) = params.as_object_mut() {
        m.remove("password");
        m.remove("totpCode");
        m.remove("initialPassword");
    }
    let sig = hash(json!([method, p, params]).to_string());
    let mut t = s.db.begin().await?;
    if method=="POST" && matches!(p,["orders"] | ["instances",_,"stock-renew" | "renew"]) {
        site_ops::check_maintenance_in_tx(&mut t).await?;
        site_ops::restriction_in_tx(&mut t,uid,"order").await?;
    }
    q("INSERT INTO intents VALUES(?,?,?,'',?) ON DUPLICATE KEY UPDATE request_key=request_key")
        .bind(uid)
        .bind(key)
        .bind(&sig)
        .bind(now())
        .execute(&mut *t)
        .await?;
    let row = q("SELECT signature,result FROM intents WHERE uid=? AND request_key=? FOR UPDATE")
        .bind(uid)
        .bind(key)
        .fetch_one(&mut *t)
        .await?;
    if row.get::<String, _>(0) != sig {
        return Err(conflict());
    }
    let old = row.get::<String, _>(1);
    if !old.is_empty() {
        t.rollback().await?;
        return parse(old);
    }
    let res = match (method, p) {
        ("POST", ["exchange"]) => exchange::publish(&mut t,uid,v).await?,
        ("POST", ["exchange",lid,act @ ("withdraw"|"buy")]) => exchange::change(Some(s),&mut t,uid,lid,act,v).await?,
        ("POST", ["admin","exchange",lid,act @ ("approve"|"reject")]) => exchange::change(Some(s),&mut t,uid,lid,act,v).await?,
        ("POST", ["admin","ownedMofang","assign"]) => plugins::mofang::owned::assign(s,&mut t,uid,v).await?,
        ("POST", ["instances",rid,"stock-renew"]) => plugins::mofang::owned::renew(s,&mut t,uid,rid,v).await?,
        ("POST", ["admin","customers","create"]) => customers::create(s,&mut t,uid,v).await?,
        ("POST", ["admin","customers","change"]) => customers::change(s,&mut t,uid,v).await?,
        ("POST", ["admin","traffic",id]) => traffic::resolve(&mut t,uid,id,v).await?,
        ("POST", ["tickets"]) => desk::open(&mut t, uid, v).await?,
        ("POST", ["tickets", tid]) => desk::act(&mut t, uid, tid, false, v).await?,
        ("POST", ["admin", "tickets", tid]) => desk::act(&mut t, uid, tid, true, v).await?,
        ("POST", ["admin", "plugins", plugin]) => desk::configure(&mut t, uid, plugin, v).await?,
        ("POST", ["admin", "content"]) => desk::publish(&mut t, uid, v).await?,
        ("POST", ["messages", "read"]) => desk::mark(&mut t, uid, v).await?,
        ("PATCH", ["instances", rid, "name"]) => {
            let name = field(v,"name",64)?;
            if name.chars().any(char::is_control) {return Err(bad("请填写有效的资源名称"));}
            let mut item = parse(scalar("SELECT body FROM instances WHERE id=? AND uid=? FOR UPDATE")
                .bind(rid).bind(uid).fetch_optional(&mut *t).await?.ok_or_else(missing)?)?;
            item["_alias"] = json!(name);
            q("UPDATE instances SET body=? WHERE id=? AND uid=?")
                .bind(item.to_string()).bind(rid).bind(uid).execute(&mut *t).await?;
            json!({"name":name})
        }
        ("PATCH", ["me"]) => {
            let name = field(v, "name", 32)?;
            q("UPDATE users SET name=? WHERE id=?")
                .bind(name)
                .bind(uid)
                .execute(&mut *t)
                .await?;
            if let Some(value)=v.get("username") {
                let value=value.as_str().ok_or_else(||bad("用户名无效"))?.trim();
                let username=if value.is_empty(){None}else{Some(auth::username(value)?)};
                q("UPDATE account_numbers SET username=? WHERE uid=?")
                    .bind(username).bind(uid).execute(&mut *t).await.map_err(|e| {
                        if e.as_database_error().is_some_and(|d|d.is_unique_violation()){
                            fail(409,"NAME_TAKEN","用户名已被使用")
                        }else{e.into()}
                    })?;
            }
            if let Some(value)=v.get("phone") {
                let phone=value.as_str().ok_or_else(||bad("手机号格式有误"))?.trim();
                let digits=phone.strip_prefix('+').unwrap_or(phone);
                if !phone.is_empty() && (!(6..=20).contains(&digits.len()) || !digits.bytes().all(|b|b.is_ascii_digit())) {
                    return Err(bad("手机号格式有误"));
                }
                q("INSERT INTO customer_profiles(customer_key,uid,phone,display_name,revision) VALUES(?,?,?,?,1)
                   ON DUPLICATE KEY UPDATE phone=?,display_name=?,revision=revision+1")
                    .bind(uid).bind(uid).bind(phone).bind(name).bind(phone).bind(name).execute(&mut *t).await?;
            }
            audit(&mut t, uid, "更新个人资料", uid, "").await?;
            json!({"id":uid})
        }
        ("POST", ["admin", "settings"]) => {
            let f = st(v, "funding").trim();
            if f.chars().count() > 2000 {
                return Err(bad("说明过长"));
            }
            save(&mut t, "funding", &json!(f)).await?;
            audit(&mut t, uid, "更新收款说明", "funding", "").await?;
            json!({"message":"已保存收款说明"})
        }
        ("POST", ["admin", "offers", oid]) => {
            market::edit(&mut t, &s.merchant, uid, oid, v).await?
        }
        ("POST", ["admin", "credits"]) => credit(&mut t, uid, v, None).await?,
        ("POST", ["admin", "credits", cid, "reverse"]) => credit(&mut t, uid, v, Some(cid)).await?,
        ("POST", ["cart", "lines"]) => add(&mut t, s, uid, v).await?,
        ("DELETE", ["cart", "lines", cid]) => {
            remove(&mut t, uid, cid).await?;
            json!({"id":cid})
        }
        ("POST", ["orders",oid,"offline"]) if *v==json!({}) => checkout::offline(&mut t,uid,oid).await?,
        ("POST", ["admin","orders",oid,"offline"]) => checkout::review(&mut t,uid,oid,v).await?,
        ("POST", ["admin","jobs",jid,"manual"]) => worker::manual(&mut t,uid,jid,v).await?,
        ("POST", ["orders"]) => order(&mut t, s, uid, v).await?,
        ("POST", ["orders", oid, action @ ("pay" | "cancel")]) if *v==json!({}) => {
            change(&mut t, s, uid, oid, *action == "pay").await?
        }
        _ => return Err(missing()),
    };
    q("UPDATE intents SET result=? WHERE uid=? AND request_key=?")
        .bind(res.to_string())
        .bind(uid)
        .bind(key)
        .execute(&mut *t)
        .await?;
    t.commit().await?;
    Ok(res)
}
