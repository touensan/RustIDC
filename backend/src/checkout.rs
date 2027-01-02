// Service payments and fulfilment share the wallet ledger with automatic orders.
// A manual job is never claimable by the purchasing worker.
use super::*;

pub fn supported(line: &V) -> bool {
    if connections::dynamic(st(line,"_merchant")) {
        return (line["instanceId"].is_null() || (line["instanceId"].is_string() && num(line,"quantity")==1)) && num(line,"amount")>0 && !st(line,"offerId").is_empty()
    }
    line["_merchant"] == rain::MERCHANT
        && matches!(st(line, "family"), "rcs" | "rgs" | "rbm" | "ros")
        && (line["instanceId"].is_null()
            || (!st(line, "instanceId").is_empty() && num(line, "quantity") == 1
                && num(line, "before") > 0 && !st(line, "externalId").is_empty()))
        && (num(line,"amount")>0 || (rain::trial::is(line)&&line["amount"]==0))
}

pub async fn available(t: &mut Tx<'_>, lines: &[V], issued: bool) -> Result<()> {
    let mut counts = std::collections::BTreeMap::new();
    for a in lines {
        if rain::after::only()&&!rain::after::orderable(a){return Err(missing())}
        if !supported(a) {
            return Err(bad("请选择同类可订购的商品结算"));
        }
        if issued && a["_adminManual"] == true && st(a, "offerId").is_empty() {
            continue;
        }
        let count = counts.entry(st(a, "offerId")).or_insert(0i64);
        if a["instanceId"].is_null() {
            *count += num(a, "quantity");
        }
    }
    for (offer, count) in counts {
        let o = parse(scalar("SELECT body FROM offers WHERE id=? FOR UPDATE")
            .bind(offer).fetch_optional(&mut **t).await?.ok_or_else(missing)?)?;
        let dynamic=connections::dynamic(st(&o,"merchant"));
        connections::active(t,st(&o,"merchant")).await?;
        if (count > 0 && o["active"] != true) || o["stale"] != false || (!dynamic && o["merchant"] != rain::MERCHANT)
            || lines.iter().any(|a| st(a, "offerId")==offer &&
                ((dynamic && (a["_fulfilment"]["connection"]!=o["merchant"] || a["_fulfilment"]["site"]!=o["_site"]
                    || a["_fulfilment"]["pid"]!=o["remotePid"])) || a["_merchant"]!=o["merchant"] || ((!issued || dynamic) && a["version"] != o["version"]) || a["_pid"] != o["pid"] || a["family"] != o["family"])) {
            return Err(fail(409,"STALE","商品已更新，请重新选择配置"));
        }
        if count == 0 { continue; }
        if let Some(stock) = o["stock"].as_i64() {
            let reserved: i64 = scalar("SELECT COUNT(*) FROM jobs WHERE state='manual' AND JSON_EXTRACT(payload,'$.instanceId') IS NULL AND JSON_UNQUOTE(JSON_EXTRACT(payload,'$.offerId'))=? FOR UPDATE")
                .bind(offer).fetch_one(&mut **t).await?;
            if count <= 0 || count + reserved > stock {
                return Err(fail(409, "SOLD_OUT", "可用库存不足，请减少数量或更换套餐"));
            }
        }
    }
    Ok(())
}

// The reserved ':' cannot occur in a client-supplied idempotency key.
pub fn payment_key(oid: &str) -> String { format!("sale:{oid}") }

// Shared by checkout and the expiry sweep. A manual payment request alone
// does not prove that the customer submitted a receipt for this sale.
pub const PENDING_PROOF: &str = "EXISTS (
    SELECT 1 FROM epay_orders e JOIN recharge_details d ON d.payment_id=e.id
    WHERE e.uid=o.uid AND e.request_key=CONVERT(CONCAT('sale:',o.id) USING ascii)
    AND e.paid_at IS NULL AND d.channel='offline' AND d.review_state='pending'
    AND d.submitted IS NOT NULL AND OCTET_LENGTH(d.proof)>0)";

fn expired(expires: i64, at: i64, pending_proof: bool) -> bool {
    expires <= at && !pending_proof
}

#[test]
fn expiry_requires_submitted_proof() {
    assert!(!expired(10, 9, false));
    assert!(expired(10, 10, false));
    assert!(expired(10, 11, false));
    assert!(!expired(10, 11, true));
}

pub fn balance_only(line:&V)->bool{
    rain::trial::is(line) || connections::dynamic(st(line,"_merchant")) && line["instanceId"].is_string()
}
pub async fn check(t: &mut Tx<'_>, uid: &str, oid: &str, state: &str, wallet:bool) -> Result<i64> {
    let sql = format!("SELECT id,state,total,expires,items,CAST({PENDING_PROOF} AS SIGNED) AS pending_proof
                       FROM orders o WHERE uid=? AND id=? FOR UPDATE");
    let r = q(&sql)
        .bind(uid).bind(oid).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    if r.get::<String,_>("id") != oid || r.get::<String,_>("state") != state {
        return Err(conflict());
    }
    // Only a previously submitted offline payment may await review past expiry.
    if expired(r.get("expires"), now(), r.try_get::<i64,_>("pending_proof")? == 1) {
        return Err(fail(409,"EXPIRED","订单已过期，请重新下单"));
    }
    let items = parse(r.get("items"))?;
    let lines = vals(&items)?;
    if !wallet && lines.iter().any(balance_only){return Err(conflict())}
    let total = r.get::<i64,_>("total");
    if lines.is_empty() || (!(1..=100_000_000).contains(&total) && !(lines.len()==1 && rain::trial::is(&lines[0]) && total==0))
        || lines.iter().map(|a| num(a,"amount")).sum::<i64>() != total {
        return Err(bad("请拆分订单后支付"));
    }
    available(t, lines, true).await?;
    for line in lines.iter().filter(|a| !a["instanceId"].is_null()) {
        let body = parse(scalar("SELECT body FROM instances WHERE id=? AND uid=? AND pending=? AND external_id=? FOR UPDATE")
            .bind(st(line,"instanceId")).bind(uid).bind(oid).bind(connections::scoped(st(line,"_merchant"),st(line,"externalId")))
            .fetch_optional(&mut **t).await?.ok_or_else(conflict)?)?;
        if balance_only(line)&&!rain::trial::is(line){
            if !connections::renewable(&body,line){return Err(conflict())}
        }else if !rain::renewable(&body, line) || body["expires"] != line["before"] {
            return Err(conflict());
        }
    }
    if state=="待支付" {
        let existing: Option<String> = scalar("SELECT CONVERT(id USING utf8mb4) FROM epay_orders WHERE uid=? AND request_key=? FOR UPDATE")
            .bind(uid).bind(payment_key(oid)).fetch_optional(&mut **t).await?;
        if existing.is_some() {
            return Err(bad("此单已选择支付宝，请继续支付或取消订单"));
        }
    }
    Ok(total)
}

pub async fn hold(t: &mut Tx<'_>, uid: &str, oid: &str, total: i64, method: &str) -> Result<V> {
    let rows = q("SELECT id,price,payload,cost FROM jobs WHERE order_id=? AND uid=? AND state='unpaid' ORDER BY unit_no FOR UPDATE")
        .bind(oid).bind(uid).fetch_all(&mut **t).await?;
    if rows.is_empty() || rows.iter().map(|r| r.get::<i64,_>("price")).sum::<i64>()!=total {
        return Err(conflict());
    }
    for r in rows {
        let payload=parse(r.get("payload"))?;
        if connections::dynamic(st(&payload,"_merchant")){
            connections::active(t,st(&payload,"_merchant")).await?;
            pricing::guard_job(t,&payload,r.get("cost"),r.get("price")).await?;
        }
        if rain::trial::is(&payload)&&total==0{continue}
        let key = format!("hold-{}",r.get::<String,_>("id"));
        sales::post(t,uid,&key,Some(oid),"冻结",method,0,r.get("price")).await?;
        if rain::after::only()&&payload["instanceId"].is_string(){rain::after::renewal_due(t,oid,num(&payload,"before")).await?}
    }
    q("UPDATE orders SET state='待开通',paid=?,held=total WHERE id=?")
        .bind(now()).bind(oid).execute(&mut **t).await?;
    q("UPDATE jobs SET state='manual',step=IF(JSON_EXTRACT(payload,'$.instanceId') IS NULL,'待人工开通','待人工续费'),updated=? WHERE order_id=? AND state='unpaid'")
        .bind(now()).bind(oid).execute(&mut **t).await?;
    audit(t,uid,method,oid,&format!("{total} 分，待开通")).await?;
    Ok(json!({"id":oid}))
}

pub async fn offline(t: &mut Tx<'_>, uid: &str, oid: &str) -> Result<V> {
    check(t,uid,oid,"待支付",false).await?;
    q("UPDATE orders SET state='待核款' WHERE id=?")
        .bind(oid).execute(&mut **t).await?;
    audit(t,uid,"申请线下付款",oid,"").await?;
    Ok(json!({"id":oid}))
}

pub async fn review(t: &mut Tx<'_>, actor: &str, oid: &str, v: &V) -> Result<V> {
    let uid: String = scalar("SELECT uid FROM orders WHERE id=? AND state='待核款' FOR UPDATE")
        .bind(oid).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
    if uid==actor { return Err(bad("不可核对自己的订单")); }
    if v["decision"]=="reject" {
        // Shared cancellation restores locked coupons together with the invoice.
        sales::cancel(t,actor,oid,"已取消").await?;
        audit(t,actor,"驳回线下付款",oid,field(v,"reason",200)?).await?;
        return Ok(json!({"id":oid}));
    }
    let total=check(t,&uid,oid,"待核款",false).await?;
    if v["decision"]!="received" || num(v,"receivedFen")!=total {
        return Err(bad("请核对实际收款金额"));
    }
    let reference=field(v,"reference",96)?;
    sales::credit(t,actor,&json!({"amount":total,"kind":"人工充值","userId":uid,
        "reference":reference,"reason":format!("订单 {oid} 线下收款")}),None).await?;
    audit(t,actor,"确认收款",oid,reference).await?;
    hold(t,&uid,oid,total,"线下转账").await
}
