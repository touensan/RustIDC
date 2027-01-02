use crate::*;

pub const DEFAULT_AGENT_MIN_PAY_BPS: i64 = 7500;

pub fn apply_rate_bps(price_fen: i64, pay_rate_bps: i64) -> i64 {
    if price_fen <= 0 {
        return 0;
    }
    ((i128::from(price_fen) * i128::from(pay_rate_bps) + 9999) / 10000)
        .clamp(1, i128::from(i64::MAX)) as i64
}

const FLOOR_SQL: &str = "SELECT CAST(min_pay_bps AS SIGNED) FROM agency_templates WHERE is_default=1 ORDER BY id LIMIT 1";
fn floor(value: Option<i64>) -> i64 {
    value.unwrap_or(DEFAULT_AGENT_MIN_PAY_BPS).clamp(1000, 10000)
}
pub async fn current_agent_min_pay_bps(db: &Pool) -> Result<i64> {
    Ok(floor(scalar(FLOOR_SQL).fetch_optional(db).await?))
}

pub(crate) fn checked_rate(value: &V) -> Result<i64> {
    value.as_i64().filter(|n| (1000..=10000).contains(n))
        .ok_or_else(|| bad("折扣比例必须是 1000 至 10000 的整数"))
}
pub(crate) fn profile_rate(profile: &V) -> Result<i64> {
    Ok(profile.get("upstreamMinRateBps").map(checked_rate).transpose()?.unwrap_or(10000))
}
pub async fn supplier_upstream_min_rate_bps(db: &Pool, supplier_key: &str) -> Result<i64> {
    profile_rate(&setting(db, "supplier.profiles").await?[supplier_key])
}

fn effective_rate_bps(tier: &V, minimum: i64) -> i64 {
    tier["payRateBps"].as_i64().filter(|n| (1..=10000).contains(n))
        .unwrap_or(10000).max(minimum).max(DEFAULT_AGENT_MIN_PAY_BPS)
}

async fn agent_rate(db: &Pool, uid: &str) -> Result<(i64, Option<String>)> {
    let row = q("SELECT p.tier_code, CAST(t.min_pay_bps AS SIGNED), t.body
        FROM agency_profiles p JOIN agency_templates t ON t.id=p.template_id
        WHERE p.uid=? AND p.status='active' AND p.tier_code<>'promoter'")
        .bind(uid).fetch_optional(db).await?;
    if let Some(row) = row {
        let code: String = row.try_get(0)?;
        let body = parse(row.try_get(2)?)?;
        if let Some(tier) = body["tiers"].as_array()
            .and_then(|tiers| tiers.iter().find(|tier| tier["code"] == code))
        {
            return Ok((effective_rate_bps(tier, floor(Some(row.try_get(1)?))), Some(code)));
        }
    }
    Ok((10000, None))
}

pub async fn customer_pricing(db: &Pool, uid: &str) -> Result<V> {
    let (rate,tier) = agent_rate(db,uid).await?;
    let (gid,name,_) = site_ops::customer_group(db,uid).await?;
    let source = if rate < 10000 { "agent" } else { "none" };
    Ok(json!({"payRateBps":rate,"tierCode":tier,"groupId":gid,"groupName":name,
        "groupDiscountBps":10000,"discountSource":source}))
}

pub async fn me(s: &App, uid: &str) -> Result<V> {
    customer_pricing(&s.db,uid).await
}

#[test]
fn agent_rate_respects_template_and_platform_floors() {
    for (rate, minimum, expected) in [(8500,7500,8500),(7000,6500,7500),(8000,8500,8500),(0,7500,10000)] {
        assert_eq!(effective_rate_bps(&json!({"payRateBps":rate}),minimum), expected);
    }
}

pub(crate) fn supplier(o: &V) -> &str {
    for k in ["_merchant","merchant","supplier"] {
        if connections::dynamic(st(o,k)){return st(o,k)}
    }
    if o["_merchant"] == rain::MERCHANT || o["merchant"] == rain::MERCHANT || o["supplier"] == rain::MERCHANT {
        rain::MERCHANT
    } else {
        "primary"
    }
}

fn percent(rate: i64) -> String {
    format!("{}.{:02}", rate / 100, rate % 100).trim_end_matches('0').trim_end_matches('.').to_owned()
}

struct Rates<'a> {
    key: &'a str,
    merchant: &'a str,
    upstream: i64,
    agent: i64,
}
impl Rates<'_> {
    fn warning(&self) -> String {
        format!("按照标准价销售并叠加本站最低代理折扣 {}% 后，折后售价将低于上游设置的 {}% 进货价，存在亏本风险",
            percent(self.agent), percent(self.upstream))
    }

    // Count each offer once, retaining its worst period and purchase/renewal price.
    fn inspect(&self, o: &V, retail: Option<i64>, risks: &mut Risks) -> Result<()> {
        let mut worst: Option<V> = None;
        let mut prices = vec![o["cost"].as_i64().unwrap_or_else(|| num(&o["periods"][0],"price"))];
        if let Some(periods) = o["periods"].as_array() {
            prices.extend(periods.iter().skip(1).map(|p| num(p, "price")));
        }
        let mut fingerprint = Vec::new();
        for (index, cost) in prices.into_iter().enumerate() {
            for (label, mode_key, value_key) in [("新购","mode","value"), ("续费","renewMode","renewValue")] {
                let mode = st(o, mode_key);
                if mode_key == "renewMode" && mode.is_empty() { continue; }
                let value = num(o, value_key);
                let (sale, estimate) = if mode == "retail" {
                    let reference = (if index == 0 { retail } else { Some(cost) })
                        .filter(|n| *n > 0).unwrap_or(10000);
                    (reference, cost.max(apply_rate_bps(reference, self.upstream)))
                } else {
                    (market::raw_price(cost, mode, value)?, cost)
                };
                let discounted = apply_rate_bps(sale, self.agent);
                let margin = discounted - estimate;
                fingerprint.push(json!([label,index,mode,value,cost,sale,discounted,estimate]));
                let mut reasons = Vec::new();
                if sale < estimate { reasons.push("公开售价低于进货成本"); }
                if margin < 0 { reasons.push("最低代理折后售价低于进货成本"); }
                if self.upstream > self.agent { reasons.push("上游进货比例高于最低代理支付比例"); }
                if reasons.is_empty() { continue; }
                let reason = reasons.join("、");
                if worst.as_ref().is_none_or(|v| margin < num(v, "worstMarginFen")) {
                    worst = Some(json!({"offerId":o["id"],"offerName":o["name"],"supplier":self.key,
                        "publicPriceFen":sale,"minAgentPriceFen":discounted,"estimatedCostFen":estimate,
                        "worstMarginFen":margin,"marginBps":(i128::from(margin)*10000/i128::from(estimate.max(1))) as i64,
                        "reason":format!("{label}：{reason}")}));
                }
            }
        }
        risks.prints.push(hash(json!([o["id"],o["name"],o["merchant"],fingerprint]).to_string()));
        if let Some(sample) = worst { risks.samples.push(sample); }
        Ok(())
    }

    fn finish(&self, mut risks: Risks, baseline: bool) -> V {
        let benchmark = baseline && risks.prints.is_empty() && self.upstream > self.agent;
        risks.prints.sort_unstable();
        sort_samples(&mut risks.samples);
        let count = risks.samples.len();
        let worst = risks.samples.first().map(|v| num(v,"worstMarginFen"))
            .unwrap_or(if benchmark { self.agent - self.upstream } else { 0 });
        let snapshot = hash(json!([self.key,self.merchant,self.upstream,self.agent,count,worst,risks.prints]).to_string());
        risks.samples.truncate(12);
        let summary = if benchmark { self.warning() }
            else if count > 0 && worst >= 0 { self.warning() }
            else if count > 0 { format!("共 {count} 款商品存在亏本风险，最大预计亏损 {} 分", -worst) }
            else { "未检测到亏本风险".to_owned() };
        json!({"hasLossRisk":benchmark || count>0,"upstreamMinRateBps":self.upstream,
            "agentMinPayBps":self.agent,"affectedCount":count,"worstMarginFen":worst,
            "snapshotHash":snapshot,"summary":summary,"samples":risks.samples})
    }
}
#[derive(Default)]
struct Risks {
    prints: Vec<String>,
    samples: Vec<V>,
}
fn sort_samples(samples: &mut [V]) {
    samples.sort_by(|a,b| num(a,"worstMarginFen").cmp(&num(b,"worstMarginFen"))
        .then_with(|| st(a,"offerId").cmp(st(b,"offerId"))));
}
fn reference(o: &V, entries: &V) -> Option<i64> {
    let entry = if supplier(o) == rain::MERCHANT && o["periods"][0]["code"] == "monthly" {
        num(&entries[st(o,"pid")],"price")
    } else { 0 };
    [entry, num(o,"retailFen"), num(&o["periods"][0],"price")].into_iter().find(|p| *p > 0)
}
fn merchant<'a>(primary: &'a str, key: &'a str) -> &'a str {
    if key == rain::MERCHANT || connections::dynamic(key) { key } else { primary }
}

async fn config_tx(t: &mut Tx<'_>, key: &str) -> Result<V> {
    scalar::<_,String>("SELECT body FROM config_store WHERE item=? LOCK IN SHARE MODE")
        .bind(key).fetch_optional(&mut **t).await?.map(parse).transpose().map(|v| v.unwrap_or(V::Null))
}

pub(crate) async fn floor_tx(t: &mut Tx<'_>) -> Result<i64> {
    Ok(floor(scalar(&format!("{FLOOR_SQL} LOCK IN SHARE MODE")).fetch_optional(&mut **t).await?))
}

pub(crate) async fn evaluate_supplier_loss(t: &mut Tx<'_>, s: &App, supplier_key: &str, upstream_min_rate_bps: i64,
    override_agent_min_pay_bps: Option<i64>) -> Result<V> {
    let agent = match override_agent_min_pay_bps {
        Some(n) => checked_rate(&json!(n))?,
        None => floor_tx(t).await?,
    };
    let rates = Rates { key:supplier_key, merchant:merchant(&s.merchant,supplier_key),
        upstream:checked_rate(&json!(upstream_min_rate_bps))?, agent };
    let entries = if supplier_key == rain::MERCHANT { config_tx(t,"rain.entry").await? } else { V::Null };
    let mut risks = Risks::default();
    for body in scalar::<_,String>("SELECT body FROM offers ORDER BY id LOCK IN SHARE MODE").fetch_all(&mut **t).await? {
        let o = parse(body)?;
        if supplier(&o) == supplier_key {
            rates.inspect(&o, reference(&o,&entries), &mut risks)?;
        }
    }
    Ok(rates.finish(risks,true))
}

pub async fn evaluate_offer_loss(s: &App, supplier_key: &str, offer_id: &str, offer_name: &str,
    mode: &str, value: i64, renew_mode: &str, renew_value: i64, cost_fen: i64, retail_fen: Option<i64>) -> Result<V> {
    let rates = Rates { key:supplier_key, merchant:merchant(&s.merchant,supplier_key),
        upstream:supplier_upstream_min_rate_bps(&s.db,supplier_key).await?,
        agent:current_agent_min_pay_bps(&s.db).await? };
    let o = json!({"id":offer_id,"name":offer_name,"merchant":rates.merchant,"mode":mode,"value":value,
        "renewMode":renew_mode,"renewValue":renew_value,"cost":cost_fen});
    let mut risks = Risks::default();
    rates.inspect(&o, retail_fen, &mut risks)?;
    Ok(rates.finish(risks,false))
}

// Use the existing edit transaction and locked offer, including all billing periods.
pub(crate) async fn offer_in_tx(t: &mut Tx<'_>, o: &V) -> Result<V> {
    let key = supplier(o);
    let agent = floor_tx(t).await?;
    let upstream = profile_rate(&config_tx(t,"supplier.profiles").await?[key])?;
    let entries = if key == rain::MERCHANT { config_tx(t,"rain.entry").await? } else { V::Null };
    let rates = Rates { key,merchant:st(o,"merchant"),upstream,agent };
    let mut risks = Risks::default();
    rates.inspect(o,reference(o,&entries),&mut risks)?;
    Ok(rates.finish(risks,false))
}

pub async fn evaluate_template_loss(t: &mut Tx<'_>, s: &App, proposed_min_pay_bps: i64) -> Result<V> {
    let mut samples = vec![];
    let mut evaluations = vec![];
    let mut count: i64 = 0;
    let mut worst: i64 = 0;
    let mut upstream: i64 = 0;
    let mut warnings = vec![];
    if proposed_min_pay_bps < DEFAULT_AGENT_MIN_PAY_BPS {
        warnings.push("最低代理支付比例低于系统默认的 75%".to_owned());
    }
    let profiles = config_tx(t,"supplier.profiles").await?;
    for key in ["primary",rain::MERCHANT].into_iter().chain(profiles.as_object().into_iter().flat_map(|m|m.keys()).map(String::as_str).filter(|k|connections::dynamic(k))) {
        let rate = profile_rate(&profiles[key])?;
        let eval = evaluate_supplier_loss(t,s,key,rate,Some(proposed_min_pay_bps)).await?;
        upstream = upstream.max(rate);
        count += num(&eval,"affectedCount");
        worst = worst.min(num(&eval,"worstMarginFen"));
        samples.extend(vals(&eval["samples"])?.iter().cloned());
        if eval["hasLossRisk"] == true {
            warnings.push(format!("{key}：{}",st(&eval,"summary")));
        }
        evaluations.push(eval["snapshotHash"].clone());
    }
    sort_samples(&mut samples);
    samples.truncate(12);
    let summary = if warnings.is_empty() { "未检测到亏本风险".to_owned() } else { warnings.join("；") };
    Ok(json!({"hasLossRisk":!warnings.is_empty(),"affectedCount":count,"worstMarginFen":worst,
        "agentMinPayBps":proposed_min_pay_bps,"upstreamMinRateBps":upstream,"samples":samples,
        "snapshotHash":hash(json!(["template",evaluations]).to_string()),"summary":summary}))
}

pub async fn enforce_loss_consent(t: &mut Tx<'_>, admin_uid: &str, scope: &str, target_key: &str,
    merchant: &str, eval: &V, consent: &V) -> Result<()> {
    if eval["hasLossRisk"] != true {
        q("UPDATE loss_consents SET active=0 WHERE scope=? AND target_key=? AND active=1")
            .bind(scope).bind(target_key).execute(&mut **t).await?;
        return Ok(());
    }
    let snapshot = st(eval,"snapshotHash");
    if consent["acknowledged"] != true || snapshot.is_empty() || st(consent,"snapshotHash") != snapshot {
        return Err(fail_detail(409,"LOSS_RISK_CONFIRM_REQUIRED",
            "检测到定价低于上游进货成本的亏本风险，请核对明细并手动勾选同意后继续",eval.clone()));
    }
    let reason = st(consent,"reason").trim();
    let reason = if reason.is_empty() { st(eval,"summary") } else { reason };
    if reason.chars().count() > 300 { return Err(bad("确认原因最多 300 个字")); }
    q("UPDATE loss_consents SET active=0 WHERE scope=? AND target_key=? AND active=1")
        .bind(scope).bind(target_key).execute(&mut **t).await?;
    let cid = id("L");
    q("INSERT INTO loss_consents(id,scope,target_key,merchant,snapshot_hash,upstream_min_rate_bps,agent_min_pay_bps,worst_margin_fen,affected_count,reason,admin_uid,active,created) VALUES(?,?,?,?,?,?,?,?,?,?,?,1,?)")
        .bind(&cid).bind(scope).bind(target_key).bind(merchant).bind(snapshot)
        .bind(num(eval,"upstreamMinRateBps")).bind(num(eval,"agentMinPayBps"))
        .bind(num(eval,"worstMarginFen")).bind(num(eval,"affectedCount")).bind(reason)
        .bind(admin_uid).bind(now()).execute(&mut **t).await?;
    audit(t,admin_uid,"pricing.loss_consent",target_key,&format!("{scope} / {cid} / {snapshot}")).await
}

fn covers(current: (i64,i64,i64), consent: (i64,i64,i64)) -> bool {
    current.0 == consent.0 && current.1 == consent.1 && current.2 >= consent.2
}

pub async fn verify_runtime_loss_consent(db: &Pool, key: &str, oid: Option<&str>, cost: i64, price: i64) -> Result<bool> {
    let mut t = db.begin().await?;
    let valid = verify_in_tx(&mut t,key,oid,None,cost,price).await?;
    t.commit().await?;
    Ok(valid)
}

pub(crate) async fn guard_job(t: &mut Tx<'_>, line: &V, cost: i64, price: i64) -> Result<()> {
    if rain::trial::is(line){return rain::trial::guard(line,cost,price)}
    if price < cost && !verify_in_tx(t,supplier(line),Some(st(line,"offerId")),Some(st(line,"_merchant")),cost,price).await? {
        return Err(fail(409,"LOSS_NOT_AUTHORIZED", if st(line,"couponCode").is_empty() {
            "实付低于商品成本且未获站长亏损授权"
        } else { "优惠券叠加后实付低于商品成本且未获站长亏损授权" }));
    }
    Ok(())
}

async fn verify_in_tx(t: &mut Tx<'_>, key: &str, oid: Option<&str>, expected: Option<&str>, cost: i64, price: i64) -> Result<bool> {
    let agent = floor_tx(t).await?;
    let upstream = profile_rate(&config_tx(t,"supplier.profiles").await?[key])?;
    let mut merchant = String::new();
    if let Some(id) = oid {
        let Some(body) = scalar::<_,String>("SELECT body FROM offers WHERE id=? LOCK IN SHARE MODE")
            .bind(id).fetch_optional(&mut **t).await? else { return Ok(false) };
        let offer = parse(body)?;
        merchant = st(&offer,"merchant").to_owned();
        if supplier(&offer) != key || merchant.is_empty() || expected.is_some_and(|m| m != merchant) {
            return Ok(false);
        }
    }
    let rows = q("SELECT CAST(upstream_min_rate_bps AS SIGNED),CAST(agent_min_pay_bps AS SIGNED),worst_margin_fen
        FROM loss_consents WHERE active=1 AND ((scope='offer' AND target_key=? AND BINARY merchant=BINARY ?)
        OR (scope='supplier' AND target_key=?) OR (scope='template' AND target_key='tpl_default')) LOCK IN SHARE MODE")
        .bind(oid).bind(merchant).bind(key).fetch_all(&mut **t).await?;
    Ok(rows.iter().any(|r| covers((upstream,agent,price-cost),(r.get(0),r.get(1),r.get(2)))))
}

#[test]
fn runtime_consent_bounds() {
    let approved = (8000,7500,-50);
    assert!(covers(approved,approved));
    for current in [(8000,7500,-51),(8100,7500,-50),(8000,7400,-49)] {
        assert!(!covers(current,approved));
    }
}

pub(crate) async fn supplier_consent(db: &Pool, key: &str) -> Result<V> {
    let Some(row) = q("SELECT id,snapshot_hash,CAST(upstream_min_rate_bps AS SIGNED),CAST(agent_min_pay_bps AS SIGNED),worst_margin_fen,CAST(affected_count AS SIGNED),admin_uid,created FROM loss_consents WHERE scope='supplier' AND target_key=? AND active=1 ORDER BY created DESC,id DESC LIMIT 1")
        .bind(key).fetch_optional(db).await? else { return Ok(V::Null) };
    Ok(json!({"active":true,"id":row.try_get::<String,_>(0)?,"snapshotHash":row.try_get::<String,_>(1)?,
        "upstreamMinRateBps":row.try_get::<i64,_>(2)?,"agentMinPayBps":row.try_get::<i64,_>(3)?,
        "worstMarginFen":row.try_get::<i64,_>(4)?,"affectedCount":row.try_get::<i64,_>(5)?,
        "adminUid":row.try_get::<String,_>(6)?,"created":row.try_get::<i64,_>(7)?}))
}

pub async fn admin_check(s: &App, v: &V) -> Result<V> {
    let key = ["supplierKey","supplier","key"].into_iter().map(|k| st(v,k))
        .find(|key| !key.is_empty()).unwrap_or("primary");
    if !connections::dynamic(key) && !matches!(key,"primary"|"rainyun") { return Err(bad("供应商无效")); }
    match st(v,"kind") {
        "supplier" => {
            let rate = match v.get("upstreamMinRateBps") {
                Some(n) => checked_rate(n)?,
                None => supplier_upstream_min_rate_bps(&s.db,key).await?,
            };
            let mut tx = s.db.begin().await?;
            evaluate_supplier_loss(&mut tx,s,key,rate,None).await
        }
        "template" => evaluate_template_loss(&mut s.db.begin().await?,s,checked_rate(v.get("minPayBps").unwrap_or(&v["agentMinPayBps"]))?).await,
        "offer" => {
            let oid = v.get("offerId").unwrap_or(&v["id"]).as_str().unwrap_or_default();
            if oid.is_empty() {
                return evaluate_offer_loss(s,key,oid,st(v,"offerName"),st(v,"mode"),num(v,"value"),
                    st(v,"renewMode"),num(v,"renewValue"),num(v,"costFen"),v["retailFen"].as_i64()).await;
            }
            let mut o = market::fetch(s,oid).await?;
            if o["merchant"] != s.merchant && o["merchant"] != rain::MERCHANT && !connections::dynamic(st(&o,"merchant")) { return Err(missing()); }
            for k in ["name","mode","value","renewMode","renewValue"] {
                if let Some(value) = v.get(k) { o[k] = value.clone(); }
            }
            if let Some(name) = v["name"].as_str().or_else(|| v["offerName"].as_str()) {
                o["name"] = json!(name.trim());
            }
            let mut t = s.db.begin().await?;
            let result = offer_in_tx(&mut t,&o).await?;
            t.commit().await?;
            Ok(result)
        }
        _ => Err(bad("请选择供应商、商品或代理模板")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rates(upstream: i64) -> Rates<'static> {
        Rates { key:"primary", merchant:"shop", upstream, agent:DEFAULT_AGENT_MIN_PAY_BPS }
    }
    #[test]
    fn floor_and_rounding() {
        assert_eq!(floor(None),7500);
        assert_eq!(apply_rate_bps(101,7500),76);
        assert_eq!(apply_rate_bps(1,1000),1);
        assert_eq!(apply_rate_bps(0,7500),0);
        assert_eq!(apply_rate_bps(i64::MAX,10000),i64::MAX);
    }
    #[test]
    fn benchmark_and_retail() {
        for (rate,risk) in [(8000,true),(7000,false),(7500,false)] {
            let r = rates(rate);
            assert_eq!(r.finish(Risks::default(),true)["hasLossRisk"],risk);
            let mut rows = Risks::default();
            r.inspect(&json!({"mode":"retail","cost":0}),Some(10000),&mut rows).unwrap();
            assert_eq!(r.finish(rows,false)["hasLossRisk"],risk);
        }
    }
    #[test]
    fn baseline_includes_profitable_non_retail_modes() {
        for (mode,value) in [("fixed",2000),("add",1000),("markup",10000)] {
            let r = rates(8000);
            let mut rows = Risks::default();
            r.inspect(&json!({"cost":1000,"mode":mode,"value":value}),None,&mut rows).unwrap();
            assert_eq!(r.finish(rows,false)["hasLossRisk"],true);
        }
    }
    #[test]
    fn actual_cost_and_agent_only_loss() {
        let r = rates(7000);
        let mut rows = Risks::default();
        r.inspect(&json!({"cost":8000,"mode":"retail"}),Some(10000),&mut rows).unwrap();
        r.inspect(&json!({"cost":1000,"mode":"markup","value":3000}),None,&mut rows).unwrap();
        let result = r.finish(rows,false);
        assert_eq!(result["affectedCount"],2);
        assert_eq!(result["worstMarginFen"],-500);
        assert_eq!(result["samples"][1]["worstMarginFen"],-25);
        assert_eq!(profile_rate(&V::Null).unwrap(),10000);
        for bad in [json!(999),json!(10001),json!("7500"),V::Null] {
            assert!(checked_rate(&bad).is_err());
        }
    }
    #[test]
    fn direct_loss_and_renewal() {
        let r = rates(7000);
        for (mode,value) in [("fixed",900),("markup",-1000),("add",-100)] {
            let mut rows = Risks::default();
            r.inspect(&json!({"cost":1000,"mode":"fixed","value":2000,"renewMode":mode,"renewValue":value}),None,&mut rows).unwrap();
            let result = r.finish(rows,false);
            assert_eq!(result["affectedCount"],1);
            assert_eq!(result["worstMarginFen"],-325);
            assert_eq!(result["samples"][0]["publicPriceFen"],900);
        }
    }
    #[test]
    fn stable_snapshot_includes_unshown_prices() {
        let evaluate = |ids: Vec<i64>, value| {
            let r = rates(8000);
            let mut rows = Risks::default();
            for id in ids {
                r.inspect(&json!({"id":id.to_string(),"mode":"fixed","cost":1000,
                    "value":if id==13 {value} else {900}}),None,&mut rows).unwrap();
            }
            r.finish(rows,true)
        };
        let a = evaluate((1..=13).collect(),1100);
        assert_eq!(a,evaluate((1..=13).rev().collect(),1100));
        assert_eq!(a["samples"].as_array().unwrap().len(),12);
        assert_ne!(a["snapshotHash"],evaluate((1..=13).collect(),1110)["snapshotHash"]);
    }
}
