use crate::*;

struct Order {
    id: String,
    uid: String,
    paid: i64,
    refunded: i64,
    remaining: i64,
    items: String,
    instances: std::collections::BTreeSet<String>,
}

fn remaining(paid: i64, committed: i64, pending: i64) -> i64 {
    paid.saturating_sub(committed).saturating_sub(pending).max(0)
}

fn amount(value: Option<&V>, limit: i64) -> Result<i64> {
    let n = match value {
        Some(v) => v.as_i64().ok_or_else(|| bad("退款金额须为整数分"))?,
        None => limit,
    };
    if !(1..=limit).contains(&n) {
        return Err(bad("退款金额超出可退范围"));
    }
    Ok(n)
}

fn check_kind(kind: &str, items: &V, linked: bool) -> Result<()> {
    if native::is(&items[0]) && items[0]["_native"]["refund"]!=true{return Err(bad("该主机下单时不允许退款"))}
    if linked || kind == "二手交易" || items.as_array().is_some_and(|lines| lines.iter().any(|line|
        line.get("exchange_fee_fen").is_some() || line.get("seller_net_fen").is_some()
        || line["summary"] == "二手实例 · 剩余租期")) {
        return Err(bad("二手交易订单不支持通用退款，请走争议核查与专项冲正流程"));
    }
    if !matches!(kind, "新购" | "续费" | "手工开单") {
        return Err(bad("该订单类型不支持通用退款"));
    }
    Ok(())
}

// Every writer locks the order first. During review exclude only this request's reservation.
async fn refundable_info(t: &mut Tx<'_>, oid: &str, reviewing: Option<&str>) -> Result<Order> {
    let row = q("SELECT id,uid,kind,state,captured,held,items,instance_id FROM orders WHERE id=? FOR UPDATE")
        .bind(oid).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    // No snapshot reads before these locks, including on MySQL REPEATABLE READ.
    let uid: &str = row.get("uid");
    let mut ids: std::collections::BTreeSet<String> = scalar::<_,String>(
        "SELECT instance_id FROM jobs WHERE order_id=? AND uid=? AND instance_id IS NOT NULL FOR UPDATE")
        .bind(oid).bind(uid).fetch_all(&mut **t).await?.into_iter().collect();
    ids.extend(row.get::<Option<String>,_>("instance_id"));
    for iid in &ids {
        if let Some(instance) = q("SELECT pending FROM instances WHERE id=? FOR UPDATE")
            .bind(iid).fetch_optional(&mut **t).await? {
            if instance.try_get::<Option<String>,_>(0)?.is_some() {
                return Err(fail(409,"INSTANCE_BUSY","请先处理实例在途升降配或交易"));
            }
        }
    }
    let linked = q("SELECT 1 FROM exchange_items WHERE order_id=? LIMIT 1")
        .bind(oid).fetch_optional(&mut **t).await?.is_some();
    check_kind(row.get("kind"), &parse(row.get("items"))?, linked)?;
    if q("SELECT 1 FROM jobs WHERE order_id=? AND state IN ('review','working','manual','ready','frozen','failed') LIMIT 1 FOR UPDATE")
        .bind(oid).fetch_optional(&mut **t).await?.is_some(){ return Err(conflict()); }
    let paid: i64 = row.get("captured");
    let eligible = row.get::<i64,_>("held") == 0 && matches!(row.get::<&str,_>("state"),
        "已支付" | "部分交付" | "已完成" | "已交付" | "paid" | "completed" | "partial" |
        "delivered" | "partial_refund" | "done");
    let rows = q("SELECT id,status,amount_fen FROM refund_requests
        WHERE order_id=? AND status IN ('pending','approved','completed') FOR UPDATE")
        .bind(oid).fetch_all(&mut **t).await?;
    let (mut refunded, mut pending) = (0_i64, 0_i64);
    for r in rows {
        let n: i64 = r.get("amount_fen");
        if n <= 0 {
            return Err(conflict());
        }
        if r.get::<&str,_>("status") == "pending" {
            if Some(r.get::<&str,_>("id")) != reviewing {
                pending = pending.checked_add(n).ok_or_else(conflict)?;
            }
        } else {
            refunded = refunded.checked_add(n).ok_or_else(conflict)?;
        }
    }
    let mut limit = if eligible { remaining(paid, refunded, pending) } else { 0 };
    for iid in &ids {
        let (net,credits) = commerce_ops::prepaid(t,uid,iid).await?;
        if credits > 0 {
            limit = limit.min(net.saturating_sub(pending).max(0));
        }
    }
    Ok(Order {
        id: row.get("id"), uid: row.get("uid"), paid, refunded,
        remaining: limit,
        items: row.get("items"), instances: ids,
    })
}

fn optional<'a>(v: &'a V, key: &str, default: &'a str, max: usize) -> Result<&'a str> {
    match v.get(key) {
        None => Ok(default),
        Some(x) if x.as_str().is_some_and(|s| s.trim().is_empty()) => Ok(""),
        Some(_) => field(v, key, max),
    }
}

fn action<'a>(v: &'a V, default: &'a str) -> Result<&'a str> {
    match optional(v, "instanceAction", default, 24)? {
        a @ ("none" | "suspend" | "terminate") => Ok(a),
        _ => Err(bad("实例处理方式无效")),
    }
}

pub async fn customer_request(s: &App, uid: &str, oid: &str, v: &V) -> Result<V> {
    create(s, uid, oid, v, None, false).await
}

pub async fn admin_create(s: &App, admin_uid: &str, v: &V, key: &str) -> Result<V> {
    let oid = field(v, "orderId", 40)?;
    let immediate = match v.get("approveNow") {
        None => false,
        Some(x) => x.as_bool().ok_or_else(|| bad("approveNow 须为布尔值"))?,
    };
    if immediate {
        auth::confirm_sensitive(s, admin_uid, v).await?;
    }
    create(s, admin_uid, oid, v, Some(key), immediate).await
}

async fn create(s: &App, actor: &str, oid: &str, v: &V, key: Option<&str>, immediate: bool) -> Result<V> {
    let admin = key.is_some();
    let reason = field(v, "reason", 300)?;
    if reason.chars().count() < 2 {
        return Err(bad("退款原因至少两个字符"));
    }
    let channel = optional(v, "channel", "wallet", 24)?;
    if !matches!(channel, "wallet" | "original") {
        return Err(bad("退款渠道无效"));
    }
    let (operation, reference, note) = if admin {
        (action(v, "none")?, optional(v, "externalRefundNo", "", 120)?, optional(v, "adminNote", "", 400)?)
    } else {
        ("none", "", "")
    };
    let mut t = s.db.begin().await?;
    let intent = if let Some(key) = key {
        let (scoped, prior) = finance_ops::admin_intent(&mut t, actor, "admin/refunds", key, v).await?;
        if let Some(result) = prior { return Ok(result); }
        Some(scoped)
    } else { None };
    let order = refundable_info(&mut t, oid, None).await?;
    if !admin && actor != order.uid {
        return Err(missing());
    }
    if admin && v.get("amountFen").is_none() {
        return Err(bad("请填写退款金额"));
    }
    let after=if admin{None}else{rain::after::refund(&mut t,actor,oid).await?};
    let (n,channel,immediate)=if let Some((fee,dest))=&after{
        if v["acceptFee"]!=*fee || order.paid!=order.remaining{return Err(bad("请核对售后扣费与订单状态"))}
        (amount(Some(&json!(order.paid-fee)),order.remaining)?,dest.as_str(),dest=="wallet")
    }else{(amount(v.get("amountFen"),order.remaining)?,channel,immediate)};
    if admin{rain::after::merchant_refund(&mut t,oid,n==order.paid&&immediate&&operation=="none").await?}
    let rid = id("R");
    let at = now();
    q("INSERT INTO refund_requests(id,order_id,invoice_id,uid,amount_fen,max_refundable_fen,
        channel,status,instance_action,reason,external_refund_no,admin_note,created,updated)
        VALUES(?,?,?,?,?,?,?,'pending',?,?,?,?,?,?)")
        .bind(&rid).bind(&order.id).bind(&order.id).bind(&order.uid).bind(n).bind(order.remaining)
        .bind(channel).bind(operation).bind(reason).bind(reference).bind(note).bind(at).bind(at)
        .execute(&mut *t).await?;
    audit(&mut t, actor, "申请退款", &rid, &format!("{} {channel} {n} 分 {reason}", order.id)).await?;
    let result = if immediate {
        let safe=json!({}); review(&mut t, actor, &rid, if admin{v}else{&safe}, true, order).await?
    } else {
        json!({"id":rid,"orderId":order.id,"invoiceId":order.id,"uid":order.uid,"amountFen":n,
            "maxRefundableFen":order.remaining,"channel":channel,"instanceAction":operation,
            "status":"pending","reason":reason,"created":at,"updated":at})
    };
    if let Some(scoped) = intent {
        finance_ops::save_intent(&mut t, actor, &scoped, &result).await?;
    }
    t.commit().await?;
    if after.is_some(){let _=rain::after::process(s,oid).await;}
    Ok(result)
}

const COLUMNS: &str = "r.id,r.order_id orderId,r.invoice_id invoiceId,r.uid,r.amount_fen amountFen,
    r.max_refundable_fen maxRefundableFen,r.channel,r.status,r.instance_action instanceAction,
    r.reason,r.admin_note adminNote,r.created,r.updated,r.reviewed";
const TEXT: &str = "id orderId invoiceId uid channel status instanceAction reason adminNote";
const NUMBERS: &str = "amountFen maxRefundableFen created updated reviewed";

pub async fn customer_list(db: &Pool, uid: &str) -> Result<V> {
    let rows = q(&format!("SELECT {COLUMNS} FROM refund_requests r WHERE r.uid=?
        ORDER BY r.created DESC,r.id DESC LIMIT 100")).bind(uid).fetch_all(db).await?;
    Ok(json!({"items":views::many(rows, TEXT, NUMBERS)?}))
}

pub async fn admin_query(db: &Pool, v: &V) -> Result<V> {
    if v["trialCosts"]==true{return cost_report(db,v).await}
    if v["rain"]==true{return rain_report(db,v).await}
    let page = num(v, "page").clamp(1, i64::MAX / 100);
    let size = v["size"].as_i64().unwrap_or(20).clamp(1, 100);
    let status = optional(v, "status", "", 24)?;
    let uid = optional(v, "uid", "", 40)?;
    let term = optional(v, "q", "", 190)?;
    let filter = "FROM refund_requests r JOIN users u ON u.id=r.uid
        LEFT JOIN account_numbers a ON a.uid=u.id JOIN orders o ON o.id=r.order_id
        WHERE (?='' OR r.status=?) AND (?='' OR r.uid=?)
        AND (?='' OR LOCATE(?,CONCAT_WS(' ',r.id,r.order_id,r.uid,r.external_refund_no,
            r.reason,u.email,u.name,a.username,a.account_no,o.label))>0)";
    let mut t = db.begin().await?;
    let stats = q(&format!("SELECT COUNT(*),COUNT(IF(r.status='pending',1,NULL)),
        CAST(COALESCE(SUM(IF(r.status IN ('approved','completed'),r.amount_fen,0)),0) AS SIGNED) {filter}"))
        .bind(status).bind(status).bind(uid).bind(uid).bind(term).bind(term).fetch_one(&mut *t).await?;
    let rows = q(&format!("SELECT {COLUMNS},r.external_refund_no externalRefundNo,r.reviewer,
        u.email,COALESCE(a.username,u.name) username,a.account_no accountNo,o.label orderLabel,
        o.state orderState,o.total orderTotalFen,o.captured paidFen {filter}
        ORDER BY r.created DESC,r.id DESC LIMIT ? OFFSET ?"))
        .bind(status).bind(status).bind(uid).bind(uid).bind(term).bind(term)
        .bind(size).bind((page - 1) * size).fetch_all(&mut *t).await?;
    t.commit().await?;
    let items = views::many(rows,
        &format!("{TEXT} externalRefundNo reviewer email username orderLabel orderState"),
        &format!("{NUMBERS} accountNo orderTotalFen paidFen"))?;
    Ok(json!({"items":items,"page":page,"size":size,"total":stats.get::<i64,_>(0),
        "summary":{"pendingCount":stats.get::<i64,_>(1),"approvedTotalFen":stats.get::<i64,_>(2)}}))
}

pub async fn admin_review(s: &App, admin_uid: &str, rid: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, admin_uid, v).await?;
    let approve = match st(v, "action") {
        "approve" => true,
        "reject" => false,
        _ => return Err(bad("请选择审核结果")),
    };
    // Resolve canonical IDs without taking the child lock ahead of the order.
    let link = q("SELECT id,order_id FROM refund_requests WHERE id=?")
        .bind(rid).fetch_optional(&s.db).await?.ok_or_else(missing)?;
    let mut t = s.db.begin().await?;
    let rid: &str = link.get("id");
    let order = refundable_info(&mut t, link.get("order_id"), Some(rid)).await?;
    let result = review(&mut t, admin_uid, rid, v, approve, order).await?;
    t.commit().await?;
    Ok(result)
}

async fn review(t: &mut Tx<'_>, actor: &str, rid: &str, v: &V, approve: bool, order: Order) -> Result<V> {
    let r = q("SELECT amount_fen,channel,instance_action,external_refund_no,admin_note
        FROM refund_requests WHERE id=? AND order_id=? AND uid=? AND status='pending' FOR UPDATE")
        .bind(rid).bind(&order.id).bind(&order.uid).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
    let note = optional(v, "adminNote", r.get("admin_note"), 400)?;
    let n: i64 = r.get("amount_fen");
    let channel: &str = r.get("channel");
    let mut operation: &str = r.get("instance_action");
    let mut reference: &str = r.get("external_refund_no");
    let mut result = json!({"id":rid,"orderId":order.id,"amountFen":n,"channel":channel});
    let (status, title) = if approve {
        amount(Some(&json!(n)), order.remaining)?;
        operation = action(v, operation)?;
        let detail = format!("订单 {} 退款 {n} 分", order.id);
        result["affectedInstances"] = json!(instances(t, actor, &order, rid, operation, note).await?);
        match channel {
            "wallet" => {
                sales::post(t, &order.uid, &format!("refund-{rid}"), Some(&order.id),
                    "refund", &detail, n, 0).await?;
            }
            "original" => {
                reference = optional(v, "externalRefundNo", reference, 120)?;
                if reference.is_empty() || reference == "manual-original" {
                    if note.is_empty() {
                        return Err(bad("请填写原路退款流水号或人工退款说明"));
                    }
                    reference = "manual-original";
                }
                audit(t, actor, "原路退款凭证", rid,
                    &json!({"orderId":order.id,"uid":order.uid,"amountFen":n,
                        "externalRefundNo":reference,"adminNote":note}).to_string()).await?;
            }
            _ => return Err(conflict()),
        }
        result["commission"] = promotion::reverse_for_refund_in_tx(t, rid, &order.id, order.refunded + n, order.paid).await?;
        let refunded = order.refunded + n;
        let state = if refunded == order.paid { "refunded" } else { "partial_refund" };
        // Order metadata lives on the first line alongside the immutable invoice snapshot.
        let mut items = parse(order.items)?;
        let lines = items.as_array_mut().ok_or_else(conflict)?;
        if lines.is_empty() {
            lines.push(json!({}));
        }
        let first = lines[0].as_object_mut().ok_or_else(conflict)?;
        first.insert("refundedFen".into(), json!(refunded));
        q("UPDATE orders SET state=?,items=? WHERE id=? AND uid=?")
            .bind(state).bind(items.to_string()).bind(&order.id).bind(&order.uid)
            .execute(&mut **t).await?;
        result["refundedFen"] = json!(refunded);
        result["orderState"] = json!(state);
        ("completed", "退款已完成")
    } else {
        ("rejected", "退款申请已驳回")
    };
    let at = now();
    let changed = q("UPDATE refund_requests SET status=?,reviewer=?,reviewed=?,updated=?,admin_note=?,
        instance_action=?,external_refund_no=? WHERE id=? AND status='pending'")
        .bind(status).bind(actor).bind(at).bind(at).bind(note).bind(operation).bind(reference)
        .bind(rid).execute(&mut **t).await?;
    if changed.rows_affected() != 1 {
        return Err(conflict());
    }
    if status == "completed" {
        let email: String = scalar("SELECT email FROM users WHERE id=?")
            .bind(&order.uid).fetch_one(&mut **t).await?;
        crate::notify::enqueue_event_in_tx(t, &format!("refund_completed:{rid}"),
            "refund_completed", &order.uid, &email, &json!({"orderId":order.id,
            "refundId":rid,"amount":format!("{}.{:02}",n/100,n%100)})).await?;
    } else {
        let detail = format!("订单 {} 的退款申请未通过。{note}", order.id);
        messages::push_system_in_tx(t, &order.uid, "refund", title, &detail, rid).await?;
    }
    result["status"] = json!(status);
    result["instanceAction"] = json!(operation);
    audit(t, actor, title, rid, &result.to_string()).await?;
    Ok(result)
}

async fn instances(t: &mut Tx<'_>, actor: &str, order: &Order, rid: &str, operation: &str, note: &str) -> Result<usize> {
    if operation == "none" {
        return Ok(0);
    }
    let mut changed = 0;
    for iid in &order.instances {
        let Some(row) = q("SELECT body FROM instances WHERE id=? AND uid=? FOR UPDATE")
            .bind(&iid).bind(&order.uid).fetch_optional(&mut **t).await? else { continue };
        let mut body = parse(row.get("body"))?;
        if !body.is_object() {
            return Err(conflict());
        }
        if body["merchant"]=="native"{
            native::action(t,actor,&json!({"id":iid,"op":if operation=="terminate"{"delete"}else{"suspend"},"reason":"退款处理","confirm":iid}),true).await?;
            changed+=1;
            continue;
        }
        if body["refundAction"] == "terminate" {
            continue;
        }
        body["refundAction"] = json!(operation);
        body["refundId"] = json!(rid);
        body["capabilities"] = json!([]);
        if operation == "terminate" {
            body["status"] = json!("已终止");
            body["state"] = json!("terminated");
            body["active"] = json!(false);
        } else {
            body["status"] = json!("已暂停");
            body["state"] = json!("suspended");
        }
        q("UPDATE instances SET body=?,updated=? WHERE id=? AND uid=?")
            .bind(body.to_string()).bind(now()).bind(&iid).bind(&order.uid).execute(&mut **t).await?;
        audit(t, actor, "退款处理实例", &iid, &format!("{rid} {operation} {note}")).await?;
        changed += 1;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::promotion::{proportional_clawback as claw, withdrawable};

    #[test]
    fn rejects_exchange_by_kind_line_or_link() {
        for (kind, lines, linked) in [("二手交易",json!([]),false),("新购",json!([{"exchange_fee_fen":0}]),false),("续费",json!([]),true)] {
            assert_eq!(check_kind(kind,&lines,linked).unwrap_err().downcast_ref::<Fault>().unwrap().0,422);
        }
        assert!(check_kind("新购",&json!([{"_adminManual":true}]),false).is_ok());
    }

    #[test]
    fn proportional_uses_cumulative_floor() {
        let mut reversed = 0;
        for cumulative in 1..=10 {
            reversed += claw(100, cumulative, 10_000, reversed);
        }
        assert_eq!(reversed, 0);
        assert_eq!(claw(10, 1, 3, 0), 3);
        assert_eq!(claw(10, 2, 3, 3), 3);
        assert_eq!(claw(10, 3, 3, 6), 4);
        assert_eq!(claw(10, 1, 3, 8), 0);
        assert_eq!(claw(i64::MAX, i64::MAX, i64::MAX, 0), i64::MAX);
        assert_eq!(claw(42, 0, 100, 0), 0);
        assert_eq!(claw(42, 100, 0, 0), 0);
    }

    #[test]
    fn partial_reservations_cannot_exceed_capture() {
        let limit = remaining(700, 150, 200);
        assert_eq!(limit, 350);
        assert_eq!(amount(None, limit).unwrap(), 350);
        for n in [1, 350] {
            assert_eq!(amount(Some(&json!(n)), limit).unwrap(), n);
        }
        for v in [json!(-1), json!(0), json!(351), json!(1.5), json!("1"), V::Null] {
            assert!(amount(Some(&v), limit).is_err());
        }
        assert_eq!(remaining(700, 700, 1), 0);
        assert_eq!(remaining(0, 0, 0), 0);
        assert!(amount(None, 0).is_err());
        assert!(amount(Some(&json!(350)), remaining(700, 151, 200)).is_err());
    }

    #[test]
    fn payouts_and_clawbacks_are_offset_before_new_withdrawals() {
        let earned = 500;
        let reserved_or_paid = 450;
        let clawback = 120;
        let net = earned - reserved_or_paid - clawback;
        assert_eq!(withdrawable(net), (0, 70));
        assert_eq!(withdrawable(net + 69), (0, 1));
        assert_eq!(withdrawable(net + 70), (0, 0));
        assert_eq!(withdrawable(net + 90), (20, 0));
        assert_eq!(withdrawable(net - 5), (0, 75));
    }
}

// Upstream credits do not mutate a customer's ledger or service.
pub async fn rain_return(s:&App,actor:&str,v:&V)->Result<V>{
    auth::confirm_sensitive(s,actor,v).await?;
    let oid=field(v,"orderId",40)?;
    let ticket=field(v,"ticket",80)?;
    let state=field(v,"status",16)?;
    let note=optional(v,"note","",300)?;
    let mut t=s.db.begin().await?;
    let cost:i64=scalar("SELECT cost FROM orders WHERE id=? FOR UPDATE").bind(oid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    let jobs=q("SELECT payload,cost FROM jobs WHERE order_id=? AND state='done' FOR UPDATE").bind(oid).fetch_all(&mut *t).await?;
    let mut max=0i64;
    for job in jobs {
        if parse(job.get("payload"))?["_merchant"]==rain::MERCHANT {max=max.checked_add(job.get("cost")).ok_or_else(conflict)?}
    }
    if let Some(spent)=scalar::<_,i64>("SELECT spent FROM rain_after WHERE oid=? AND (stage='converted' OR JSON_EXTRACT(policy,'$.converted') IS NOT NULL) FOR UPDATE").bind(oid).fetch_optional(&mut *t).await?{max=max.checked_add(spent).ok_or_else(conflict)?}
    if max<=0 || max>cost {return Err(bad("请填写已交付的雨云订单号"))}
    let n=return_amount(state,&v["amountFen"],max)?;
    let row=q("SELECT ticket,state FROM rain_returns WHERE oid=? FOR UPDATE").bind(oid).fetch_optional(&mut *t).await?;
    if let Some(row)=row {
        if row.get::<String,_>(0)!=ticket || row.get::<String,_>(1)!="submitted" {return Err(conflict())}
        q("UPDATE rain_returns SET state=?,amount=?,note=?,updated=? WHERE oid=?").bind(state).bind(n).bind(note).bind(now()).bind(oid).execute(&mut *t).await?;
    }else{
        q("INSERT INTO rain_returns VALUES(?,?,?,?,?,?)").bind(oid).bind(ticket).bind(state).bind(n).bind(note).bind(now()).execute(&mut *t).await?;
    }
    audit(&mut t,actor,"雨云工单登记",oid,&format!("{state} {n} 分")).await?;
    t.commit().await?;
    Ok(json!({"id":oid}))
}
fn return_amount(state:&str,v:&V,max:i64)->Result<i64>{
    match state {
        "refunded"=>amount(Some(v),max),
        "submitted"|"rejected" if v==0=>Ok(0),
        _=>Err(bad("请核对工单状态与上游实退金额"))
    }
}
pub(crate) async fn rain_report(db:&Pool,v:&V)->Result<V>{
    let term=optional(v,"q","",80)?;
    let size=num(v,"size").clamp(1,100);
    let offset=(num(v,"page").clamp(1,10000000)-1)*size;
    let filter="FROM rain_returns r LEFT JOIN (SELECT order_id,SUM(amount_fen) n FROM refund_requests WHERE status IN ('approved','completed') GROUP BY order_id) c ON r.oid=c.order_id WHERE ?='' OR LOCATE(?,CONCAT_WS(' ',r.oid,r.ticket))>0";
    let mut t=db.begin().await?;
    let stats=q(&format!("SELECT COUNT(*),CAST(COALESCE(SUM(amount),0) AS SIGNED),CAST(COALESCE(SUM(c.n),0) AS SIGNED) {filter}")).bind(term).bind(term).fetch_one(&mut *t).await?;
    let rows=q(&format!("SELECT oid,ticket,state,amount,note,CAST(COALESCE(c.n,0) AS SIGNED) customer {filter} ORDER BY updated DESC,oid LIMIT ? OFFSET ?")).bind(term).bind(term).bind(size).bind(offset).fetch_all(&mut *t).await?;
    let items=views::many(rows,"oid ticket state note","amount customer")?;
    Ok(json!({"items":items,"total":stats.get::<i64,_>(0),"upstream":stats.get::<i64,_>(1),"customer":stats.get::<i64,_>(2)}))
}
#[test]
fn rain_return_bounds(){
    for x in [json!(-1),json!(0),json!(501),json!(0.9),V::Null] {assert!(return_amount("refunded",&x,500).is_err())}
    assert!(return_amount("refunded",&json!(500),500).is_ok());
    assert!(return_amount("rejected",&json!(1),500).is_err());
}
pub async fn trial_costs(s:&App,actor:&str,v:&V)->Result<V>{
    auth::confirm_sensitive(s,actor,v).await?;
    let oid=field(v,"orderId",40)?;
    let note=field(v,"note",300)?;
    let mut t=s.db.begin().await?;
    if q("UPDATE rain_claims SET settlement='reviewed',review_note=? WHERE oid=? AND settlement IN ('estimated','exception') AND cost=?")
        .bind(note).bind(oid).bind(v["cost"].as_i64().ok_or_else(conflict)?).execute(&mut *t).await?.rows_affected()!=1{return Err(conflict())}
    audit(&mut t,actor,"人工核销试用成本",oid,"已核对报价成本").await?;
    t.commit().await?;
    Ok(json!({"id":oid}))
}
async fn cost_report(db:&Pool,v:&V)->Result<V>{
    let page=num(v,"page").clamp(1,10000000);
    let term=optional(v,"q","",40)?;
    let filter="FROM rain_claims WHERE settlement<>'' AND LOCATE(?,oid)>0";
    let rows=q(&format!("SELECT oid,settlement,cost,balance_before beforeFen,balance_after afterFen,review_note note {filter} ORDER BY created DESC,oid LIMIT 10 OFFSET ?")).bind(term).bind((page-1)*10).fetch_all(db).await?;
    let items=views::many(rows,"oid settlement note","cost beforeFen afterFen")?;
    let total:i64=scalar(&format!("SELECT COUNT(*) {filter}")).bind(term).fetch_one(db).await?;
    Ok(json!({"items":items,"total":total}))
}
