use crate::*;

fn terms(kind: &str, value: i64, min: i64, floor: i64) -> Result<()> {
    if min < 0
        || value <= 0
        || !match kind {
            "percent" => (floor..10000).contains(&value),
            "fixed" => min > value && min - value >= pricing::apply_rate_bps(min, floor),
            _ => false,
        }
    {
        return Err(bad("优惠券折扣超出允许范围，请检查折扣或最低消费金额"));
    }
    Ok(())
}

async fn floor_for(t: &mut Tx<'_>, issuer: Option<&str>) -> Result<i64> {
    let template = promotion::template_tx(t).await?;
    let floor = num(&template, "minPayBps");
    if let Some(uid) = issuer {
        let code:String=scalar("SELECT tier_code FROM agency_profiles WHERE uid=? AND status='active' LOCK IN SHARE MODE")
            .bind(uid).fetch_optional(&mut **t).await?.ok_or_else(||bad("代理资格无效"))?;
        let rate = num(promotion::tier(&template, &code)?, "payRateBps");
        if rate >= 10000 || code == "promoter" {
            return Err(bad("仅已生效的代理可发券"));
        }
        return Ok(rate.max(floor));
    }
    Ok(floor)
}

async fn check(
    t: &mut Tx<'_>,
    uid: &str,
    code: &str,
    subtotal: i64,
    list: i64,
    lock: bool,
) -> Result<V> {
    if subtotal <= 0 || list < subtotal {
        return Err(bad("订单金额无效"));
    }
    let suffix = if lock { "FOR UPDATE" } else { "" };
    let row=q(&format!("SELECT id,code,title,issuer_uid,scope,target_uid,kind,value_num,min_order_fen FROM promo_coupons WHERE code=? AND active=1 AND expires_at>? AND used_count<max_uses {suffix}"))
        .bind(code.trim().into_checked(32)?).bind(now()).fetch_optional(&mut **t).await?.ok_or_else(||bad("优惠券无效、已过期或已用完"))?;
    let issuer: String = row.get("issuer_uid");
    let agent = row.get::<String, _>("scope") == "agent";
    if row
        .get::<Option<String>, _>("target_uid")
        .is_some_and(|target| target != uid)
    {
        return Err(missing());
    }
    if agent {
        client(t, &issuer, uid).await?;
    }
    let floor = floor_for(t, agent.then_some(issuer.as_str())).await?;
    let kind: String = row.get("kind");
    let value: i64 = row.get("value_num");
    let min: i64 = row.get("min_order_fen");
    terms(&kind, value, min, floor)?;
    if subtotal < min {
        return Err(bad("未达到最低消费金额"));
    }
    let payable = if kind == "percent" {
        pricing::apply_rate_bps(subtotal, value)
    } else {
        subtotal - value
    };
    if payable < 1 || payable >= subtotal || payable < pricing::apply_rate_bps(list, floor) {
        return Err(bad("优惠后金额低于折扣下限或无可用优惠"));
    }
    Ok(
        json!({"valid":true,"couponId":row.get::<String,_>("id"),"code":row.get::<String,_>("code"),
        "title":row.get::<String,_>("title"),"discountFen":subtotal-payable,"payableFen":payable,"issuerUid":issuer}),
    )
}

pub async fn preview_coupon(
    db: &Pool,
    uid: &str,
    code: &str,
    subtotal_fen: i64,
    list_subtotal_fen: i64,
) -> Result<V> {
    let mut t = db.begin().await?;
    let result = check(&mut t, uid, code, subtotal_fen, list_subtotal_fen, false).await?;
    t.commit().await?;
    Ok(result)
}

pub async fn redeem_in_tx(
    t: &mut Tx<'_>,
    uid: &str,
    order_id: &str,
    code: &str,
    subtotal_fen: i64,
    list_subtotal_fen: i64,
) -> Result<i64> {
    let info = check(t, uid, code, subtotal_fen, list_subtotal_fen, true).await?;
    let cid = st(&info, "couponId");
    let discount = num(&info, "discountFen");
    q("UPDATE promo_coupons SET used_count=used_count+1 WHERE id=?")
        .bind(cid)
        .execute(&mut **t)
        .await?;
    q("INSERT INTO coupon_redemptions(id,coupon_id,uid,order_id,discount_fen,status,created,updated) VALUES(?,?,?,?,?,'locked',?,?)")
        .bind(id("D")).bind(cid).bind(uid).bind(order_id).bind(discount).bind(now()).bind(now()).execute(&mut **t).await?;
    Ok(discount)
}

pub async fn finalize_in_tx(t: &mut Tx<'_>, order_id: &str, consumed: bool) -> Result<()> {
    if !consumed {
        return restore_in_tx(t, order_id).await;
    }
    q("UPDATE coupon_redemptions SET status='consumed',updated=? WHERE order_id=? AND status='locked'")
        .bind(now()).bind(order_id).execute(&mut **t).await?;
    Ok(())
}

pub async fn restore_in_tx(t: &mut Tx<'_>, order_id: &str) -> Result<()> {
    if let Some(cid) = scalar::<_, String>(
        "SELECT coupon_id FROM coupon_redemptions WHERE order_id=? AND status='locked' FOR UPDATE",
    )
    .bind(order_id)
    .fetch_optional(&mut **t)
    .await?
    {
        q("UPDATE coupon_redemptions SET status='restored',updated=? WHERE order_id=?")
            .bind(now())
            .bind(order_id)
            .execute(&mut **t)
            .await?;
        q("UPDATE promo_coupons SET used_count=GREATEST(used_count-1,0) WHERE id=?")
            .bind(cid)
            .execute(&mut **t)
            .await?;
    }
    Ok(())
}

// Split cumulative totals to avoid independent rounding errors. Reserve a cent
// per job first so even a heavily discounted order can be fulfilled.
pub(crate) fn allocate(prices: &[i64], discount: i64) -> Result<Vec<i64>> {
    let capacity = prices.iter().map(|&p| p as i128 - 1).sum::<i128>();
    if prices.is_empty()
        || prices.iter().any(|&p| p < 1)
        || discount < 0
        || discount as i128 > capacity
    {
        return Err(bad("每台商品优惠后须至少支付一分"));
    }
    let (mut sum, mut prior) = (0i128, 0i128);
    Ok(prices
        .iter()
        .map(|&p| {
            sum += p as i128 - 1;
            let next = sum * discount as i128 / capacity.max(1);
            let price = p - (next - prior) as i64;
            prior = next;
            price
        })
        .collect())
}

async fn client(t: &mut Tx<'_>, owner: &str, target: &str) -> Result<()> {
    let found:Option<String>=scalar("SELECT invitee_uid FROM referrals WHERE inviter_uid=? AND invitee_uid=? AND valid_flag=1 LOCK IN SHARE MODE")
        .bind(owner).bind(target).fetch_optional(&mut **t).await?;
    if found.as_deref() != Some(target) {
        return Err(missing());
    }
    Ok(())
}

async fn create(s: &App, uid: &str, v: &V, admin: bool) -> Result<V> {
    let title = field(v, "title", 80)?;
    let kind = field(v, "kind", 20)?;
    let value = num(v, "valueNum");
    let min = num(v, "minOrderFen");
    let max = v.get("maxUses").map_or(1, |_| num(v, "maxUses"));
    let exp = num(v, "expiresAt");
    let target = st(v, "targetUid").trim();
    let mut code = st(v, "code").trim().to_ascii_uppercase();
    if code.is_empty() {
        code = id("C")[..13].to_ascii_uppercase();
    }
    if code.len() > 32
        || !code
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        || !(1..=1_000_000).contains(&max)
        || exp <= now()
    {
        return Err(bad("券码、使用次数或有效期无效"));
    }
    auth::throttle(format!("coupon:{uid}"), 20)?;
    let mut t = s.db.begin().await?;
    let floor = floor_for(&mut t, (!admin).then_some(uid)).await?;
    terms(kind, value, min, floor)?;
    if !target.is_empty() {
        if admin {
            let found: Option<String> = scalar("SELECT id FROM users WHERE id=?")
                .bind(target)
                .fetch_optional(&mut *t)
                .await?;
            if found.as_deref() != Some(target) {
                return Err(missing());
            }
        } else {
            client(&mut t, uid, target).await?;
        }
    }
    let cid = id("C");
    q("INSERT INTO promo_coupons(id,code,issuer_uid,scope,title,kind,value_num,min_order_fen,max_uses,target_uid,expires_at,created) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&cid).bind(&code).bind(uid).bind(if admin {"admin"}else{"agent"}).bind(title).bind(kind).bind(value).bind(min).bind(max)
        .bind((!target.is_empty()).then_some(target)).bind(exp).bind(now()).execute(&mut *t).await?;
    if !target.is_empty() {
        messages::push_system_in_tx(
            &mut t,
            target,
            "coupon",
            "收到优惠券",
            &format!("{title}，券码 {code}"),
            &cid,
        )
        .await?;
    }
    audit(&mut t, uid, "创建优惠券", &cid, kind).await?;
    t.commit().await?;
    Ok(json!({"id":cid,"code":code}))
}
pub async fn create_by_agent(s: &App, uid: &str, v: &V) -> Result<V> {
    create(s, uid, v, false).await
}
pub async fn admin_create(s: &App, uid: &str, v: &V) -> Result<V> {
    create(s, uid, v, true).await
}

async fn toggle(s: &App, uid: &str, cid: &str, v: &V, admin: bool) -> Result<V> {
    let active = v["active"].as_bool().ok_or_else(|| bad("请指定启用状态"))?;
    let mut t = s.db.begin().await?;
    let r=q("SELECT issuer_uid,scope,kind,value_num,min_order_fen FROM promo_coupons WHERE id=? AND (? OR (issuer_uid=? AND scope='agent')) FOR UPDATE")
        .bind(cid).bind(admin).bind(uid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    if active {
        let issuer: String = r.get(0);
        let floor = floor_for(
            &mut t,
            (r.get::<String, _>(1) == "agent").then_some(issuer.as_str()),
        )
        .await?;
        terms(&r.get::<String, _>(2), r.get(3), r.get(4), floor)?;
    }
    q("UPDATE promo_coupons SET active=? WHERE id=?")
        .bind(active)
        .bind(cid)
        .execute(&mut *t)
        .await?;
    audit(
        &mut t,
        uid,
        "更新优惠券",
        cid,
        if active { "启用" } else { "停用" },
    )
    .await?;
    t.commit().await?;
    Ok(json!({"id":cid,"active":active}))
}
pub async fn toggle_by_agent(s: &App, uid: &str, cid: &str, v: &V) -> Result<V> {
    toggle(s, uid, cid, v, false).await
}
pub async fn admin_toggle(s: &App, uid: &str, cid: &str, v: &V) -> Result<V> {
    toggle(s, uid, cid, v, true).await
}

async fn list(db: &Pool, uid: &str, filter: &str) -> Result<V> {
    let mut items=views::many(q(&format!("SELECT id,code,issuer_uid issuerUid,scope,title,kind,value_num valueNum,min_order_fen minOrderFen,CAST(max_uses AS SIGNED) maxUses,CAST(used_count AS SIGNED) usedCount,target_uid targetUid,CAST(active AS SIGNED) active,expires_at expiresAt,created FROM promo_coupons WHERE {filter} ORDER BY created DESC LIMIT 500"))
        .bind(uid).fetch_all(db).await?,"id code issuerUid scope title kind targetUid","valueNum minOrderFen maxUses usedCount active expiresAt created")?;
    for item in &mut items {
        item["active"] = json!(item["active"] == 1);
    }
    Ok(json!({"items":items}))
}
pub async fn list_for_agent(db: &Pool, uid: &str) -> Result<V> {
    list(db, uid, "issuer_uid=? AND scope='agent'").await
}
pub async fn admin_list(db: &Pool) -> Result<V> {
    list(db, "", "?=''").await
}
pub async fn customer_available(db: &Pool, uid: &str) -> Result<V> {
    list(db,uid,&format!("active=1 AND used_count<max_uses AND expires_at>{} AND EXISTS (SELECT 1 FROM users u WHERE u.id=? AND (target_uid=u.id OR (target_uid IS NULL AND (scope='admin' OR issuer_uid IN (SELECT inviter_uid FROM referrals WHERE invitee_uid=u.id AND valid_flag=1)))))",now())).await
}
pub async fn customer_preview(db: &Pool, uid: &str, v: &V) -> Result<V> {
    let subtotal = num(v, "subtotalFen");
    preview_coupon(
        db,
        uid,
        field(v, "code", 32)?,
        subtotal,
        v["listSubtotalFen"].as_i64().unwrap_or(subtotal),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coupon_floor() {
        let floor = pricing::DEFAULT_AGENT_MIN_PAY_BPS;
        assert_eq!(floor, 7500);
        assert!(terms("percent", 7499, 0, floor).is_err());
        assert!(terms("percent", 7500, 0, floor).is_ok());
        assert!(terms("percent", 8500, 0, 9000).is_err());
        assert!(terms("fixed", 500, 2000, floor).is_ok());
        assert!(terms("fixed", 500, 1999, floor).is_err());
    }
    #[test]
    fn multi_quantity_cents() {
        let jobs = [1, 1, 77, 77, 77, 220, 220];
        let total = jobs.iter().sum::<i64>();
        for discount in 0..=total - jobs.len() as i64 {
            let paid = allocate(&jobs, discount).unwrap();
            assert!(paid.iter().zip(jobs).all(|(&p, old)| p >= 1 && p <= old));
            assert_eq!(paid.iter().sum::<i64>(), total - discount);
        }
        assert!(allocate(&jobs, total - 1).is_err());
    }
}

#[tokio::test]
#[ignore = "requires a migrated isolated MySQL database"]
async fn coupon_terminal_states_are_idempotent() -> Result<()> {
    let db = MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    let mut t = db.begin().await?;
    q("INSERT INTO promo_coupons(id,code,issuer_uid,scope,title,kind,value_num,max_uses,expires_at,created) VALUES('testcoupon','TESTCODE','admin','platform','test','percent',9000,2,?,0)")
        .bind(now()+60000).execute(&mut *t).await?;
    for (order,consumed,status) in [("success",true,"consumed"),("failed",false,"restored")] {
        redeem_in_tx(&mut t,"buyer",order,"TESTCODE",1000,1000).await?;
        for decision in [consumed,consumed,!consumed] {
            finalize_in_tx(&mut t,order,decision).await?;
        }
        assert_eq!(scalar::<_,String>("SELECT status FROM coupon_redemptions WHERE order_id=?").bind(order).fetch_one(&mut *t).await?,status);
    }
    assert_eq!(scalar::<_,i32>("SELECT used_count FROM promo_coupons WHERE id='testcoupon'").fetch_one(&mut *t).await?,1);
    t.rollback().await?;
    Ok(())
}
