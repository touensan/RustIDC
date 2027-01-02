use crate::*;
use chrono::Datelike;
const QUARTER: i64 = 90 * 86_400_000;
const DIRECT_VOLUME: &str = "SUM(IF(level_no IN (0,1) OR kind IN ('self_volume','commission','spread','direct_volume'),volume_fen,0))";

fn decode_template(r: MySqlRow) -> Result<V> {
    let mut v = parse(r.get("body"))?;
    v["id"] = json!("tpl_default");
    v["name"] = json!(r.get::<String, _>("name"));
    v["minPayBps"] = json!(r.get::<i32, _>("min_pay_bps"));
    v["version"] = json!(r.get::<i64, _>("version"));
    Ok(v)
}
const TEMPLATE: &str =
    "SELECT name,min_pay_bps,body,version FROM agency_templates WHERE id='tpl_default'";
pub(crate) async fn template_tx(t: &mut Tx<'_>) -> Result<V> {
    decode_template(
        q(&format!("{TEMPLATE} LOCK IN SHARE MODE"))
            .fetch_one(&mut **t)
            .await?,
    )
}
async fn template(db: &Pool) -> Result<V> {
    decode_template(q(TEMPLATE).fetch_one(db).await?)
}
pub(crate) fn tier<'a>(tpl: &'a V, code: &str) -> Result<&'a V> {
    vals(&tpl["tiers"])?
        .iter()
        .find(|x| x["code"] == code)
        .ok_or_else(|| bad("代理等级无效"))
}
fn optional<'a>(v: &'a V, key: &str, max: usize) -> Result<&'a str> {
    let value = st(v, key).trim();
    if value.is_empty() {
        Ok("")
    } else {
        value.into_checked(max)
    }
}

pub async fn ensure_profile_in_tx(t: &mut Tx<'_>, uid: &str) -> Result<()> {
    // Base codes are longer than any custom code, so concurrent inserts cannot
    // collide across the two unique indexes.
    let code = hash(uid)[..16].to_ascii_uppercase();
    q("INSERT INTO agency_profiles(uid,template_id,tier_code,member_level,promo_code,updated) SELECT id,'tpl_default','promoter','V0',?,? FROM users WHERE id=? ON DUPLICATE KEY UPDATE updated=agency_profiles.updated")
        .bind(code).bind(now()).bind(uid).execute(&mut **t).await?;
    q("SELECT uid FROM agency_profiles WHERE uid=? FOR UPDATE")
        .bind(uid)
        .fetch_optional(&mut **t)
        .await?
        .ok_or_else(missing)?;
    Ok(())
}

fn distinct(buyer: &str, owner: &str) -> Result<()> {
    if buyer.eq_ignore_ascii_case(owner) {
        return Err(bad("不能邀请自己或循环邀请"));
    }
    Ok(())
}

struct Event<'a> {
    buyer: &'a str,
    order: &'a str,
    job: &'a str,
    source: &'a str,
}
impl Event<'_> {
    async fn record(
        &self,
        t: &mut Tx<'_>,
        key: &str,
        owner: &str,
        kind: &str,
        amount: i64,
        volume: i64,
        level: i64,
    ) -> Result<bool> {
        let at = now();
        let pending = kind == "register";
        let result=q("INSERT INTO commission_entries(id,event_key,beneficiary_uid,buyer_uid,order_id,job_id,kind,amount_fen,volume_fen,level_no,status,source_tag,created,settled) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id("E")).bind(key).bind(owner).bind(self.buyer).bind(self.order).bind(self.job).bind(kind).bind(amount).bind(volume).bind(level)
            .bind(if pending { "pending" } else { "settled" }).bind(self.source).bind(at).bind((!pending).then_some(at)).execute(&mut **t).await;
        match result {
            Ok(_) => Ok(true),
            Err(e)
                if e.as_database_error()
                    .is_some_and(|d| d.is_unique_violation()) =>
            {
                Ok(false)
            }
            Err(e) => Err(e.into()),
        }
    }
}

pub async fn bind_referral_in_tx(
    t: &mut Tx<'_>,
    new_uid: &str,
    ref_code: Option<&str>,
    source: Option<&str>,
) -> Result<()> {
    let code = ref_code.unwrap_or("").trim();
    let source = source.unwrap_or("").trim();
    if !source.is_empty() {
        source.into_checked(64)?;
    }
    if code.is_empty() {
        return Ok(());
    }
    code.into_checked(24)?;
    let owner:String=scalar("SELECT uid FROM agency_profiles WHERE (promo_code=? OR custom_code=?) AND status='active' LOCK IN SHARE MODE")
        .bind(code).bind(code).fetch_optional(&mut **t).await?.ok_or_else(||bad("邀请码无效"))?;
    let mut seen = std::collections::HashSet::new();
    let mut next = Some(owner.clone());
    while let Some(node) = next {
        distinct(new_uid, &node)?;
        if !seen.insert(node.clone()) {
            return Err(conflict());
        }
        next = scalar("SELECT inviter_uid FROM referrals WHERE invitee_uid=? LOCK IN SHARE MODE")
            .bind(node)
            .fetch_optional(&mut **t)
            .await?;
    }
    if let Some(old) =
        scalar::<_, String>("SELECT inviter_uid FROM referrals WHERE invitee_uid=? FOR UPDATE")
            .bind(new_uid)
            .fetch_optional(&mut **t)
            .await?
    {
        return if old == owner {
            Ok(())
        } else {
            Err(conflict())
        };
    }
    q("INSERT INTO referrals(invitee_uid,inviter_uid,code_used,source_tag,created) VALUES(?,?,?,?,?)")
        .bind(new_uid).bind(&owner).bind(code).bind(source).bind(now()).execute(&mut **t).await?;
    let reward = num(&template_tx(t).await?, "registerRewardFen");
    if reward > 0 {
        Event {
            buyer: new_uid,
            order: "",
            job: "",
            source,
        }
        .record(
            t,
            &format!("register:{new_uid}"),
            &owner,
            "register",
            reward,
            0,
            1,
        )
        .await?;
    }
    messages::push_system_in_tx(
        t,
        &owner,
        "referral",
        "新客户注册",
        &format!("您邀请的客户已注册，注册奖励 {reward} 分，达到有效消费门槛后结算。"),
        new_uid,
    )
    .await
}

async fn active_tier<'a>(t: &mut Tx<'_>, tpl: &'a V, uid: &str) -> Result<Option<&'a V>> {
    let code: Option<String> = scalar(
        "SELECT tier_code FROM agency_profiles WHERE uid=? AND status='active' LOCK IN SHARE MODE",
    )
    .bind(uid)
    .fetch_optional(&mut **t)
    .await?;
    code.map(|c| tier(tpl, &c)).transpose()
}
fn commission(paid: i64, bps: i64) -> i64 {
    (paid as i128 * bps as i128 / 10000) as i64
}

pub async fn on_job_reconciled(
    t: &mut Tx<'_>,
    job_id: &str,
    order_id: &str,
    buyer_uid: &str,
    paid_fen: i64,
    list_price_fen: i64,
    delivered_total: i64,
) -> Result<()> {
    if paid_fen <= 0 {
        return Ok(());
    }
    let tpl = template_tx(t).await?;
    let mut event = Event {
        buyer: buyer_uid,
        order: order_id,
        job: job_id,
        source: "",
    };
    if active_tier(t, &tpl, buyer_uid)
        .await?
        .is_some_and(|x| x["code"] != "promoter")
    {
        event
            .record(
                t,
                &format!("self:{job_id}"),
                buyer_uid,
                "self_volume",
                0,
                paid_fen,
                1,
            )
            .await?;
    }
    let Some(r)=q("SELECT inviter_uid,source_tag,first_order_rewarded FROM referrals WHERE invitee_uid=? AND valid_flag=1 FOR UPDATE")
        .bind(buyer_uid).fetch_optional(&mut **t).await? else{return Ok(())};
    let owner: String = r.get(0);
    let source: String = r.get(1);
    event.source = &source;
    // The order row is locked by reconcile. captured includes this job and only done jobs.
    let qualified = delivered_total >= num(&tpl, "validConsumeMinFen");
    if qualified {
        q("UPDATE commission_entries SET status='settled',settled=? WHERE beneficiary_uid=? AND buyer_uid=? AND kind='register' AND status='pending'")
            .bind(now()).bind(&owner).bind(buyer_uid).execute(&mut **t).await?;
    }
    if let Some(agent) = active_tier(t, &tpl, &owner).await? {
        let rate = num(agent, "payRateBps").max(num(&tpl, "minPayBps"));
        let (kind, amount) = if rate < 10000 {
            (
                "spread",
                (paid_fen - pricing::apply_rate_bps(list_price_fen, rate)).max(0),
            )
        } else {
            (
                "primary",
                commission(paid_fen, num(&tpl, "baseCommissionBps")),
            )
        };
        if event
            .record(
                t,
                &format!("direct:{job_id}"),
                &owner,
                kind,
                amount,
                paid_fen,
                1,
            )
            .await?
        {
            let mut bonus = 0;
            if r.get::<i8, _>(2) == 0 && qualified {
                bonus = num(&tpl, "consumeRewardFen");
                if bonus > 0 {
                    event
                        .record(
                            t,
                            &format!("first-consume-{order_id}-{owner}"),
                            &owner,
                            "consume",
                            bonus,
                            0,
                            1,
                        )
                        .await?;
                }
                q("UPDATE referrals SET first_order_rewarded=1 WHERE invitee_uid=?")
                    .bind(buyer_uid)
                    .execute(&mut **t)
                    .await?;
            }
            messages::push_system_in_tx(
                t,
                &owner,
                "commission",
                "推广收益已结算",
                &format!("本次佣金 {amount} 分，首购奖励 {bonus} 分。"),
                order_id,
            )
            .await?;
        }
    }
    if let Some(parent)=q("SELECT inviter_uid,source_tag FROM referrals WHERE invitee_uid=? AND valid_flag=1 LOCK IN SHARE MODE").bind(&owner).fetch_optional(&mut **t).await?{
        let upper:String=parent.get(0);
        let tag:String=parent.get(1);
        let bps = active_tier(t,&tpl,&upper).await?.map_or(0, |agent| num(agent,"secondaryBps"));
        let amount = commission(paid_fen,bps);
        event.source = &tag;
        if event.record(t,&format!("second:{job_id}"),&upper,"secondary",amount,paid_fen,2).await? && amount > 0 {
            messages::push_system_in_tx(t,&upper,"commission","二级佣金已结算",&format!("本次二级佣金 {amount} 分。"),order_id).await?;
        }
    }
    Ok(())
}

#[test]
fn rejects_self_referral() {
    assert!(distinct("Uabc", "UABC").is_err());
    assert!(distinct("Uabc", "Udef").is_ok());
}

const APPLICATIONS:&str="SELECT id,uid,target_tier targetTier,current_tier currentTier,status,contact,note,reject_reason rejectReason,reviewer,created,reviewed FROM agency_applications";
const PAYOUTS:&str="SELECT id,uid,channel,amount_fen amountFen,account_info accountInfo,status,note,reviewer,created,updated FROM commission_payouts";
fn applications(rows: Vec<MySqlRow>) -> Result<Vec<V>> {
    views::many(
        rows,
        "id uid targetTier currentTier status contact note rejectReason reviewer",
        "created reviewed",
    )
}
fn payouts(rows: Vec<MySqlRow>) -> Result<Vec<V>> {
    views::many(
        rows,
        "id uid channel accountInfo status note reviewer",
        "amountFen created updated",
    )
}
async fn balance(t: &mut Tx<'_>, uid: &str, lock: bool) -> Result<(i64, i64, i64)> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    let earned:i64=scalar(&format!("SELECT CAST(COALESCE(SUM(amount_fen),0) AS SIGNED) FROM commission_entries WHERE beneficiary_uid=? AND status='settled'{suffix}")).bind(uid).fetch_one(&mut **t).await?;
    let r=q(&format!("SELECT CAST(COALESCE(SUM(amount_fen),0) AS SIGNED),CAST(COALESCE(SUM(IF(status='pending',amount_fen,0)),0) AS SIGNED) FROM commission_payouts WHERE uid=? AND status IN ('pending','approved','paid'){suffix}"))
        .bind(uid).fetch_one(&mut **t).await?;
    Ok((earned, earned - r.get::<i64, _>(0), r.get(1)))
}

fn quarter(tpl: &V, code: &str, direct: i64, second: i64) -> Result<V> {
    let tiers = vals(&tpl["tiers"])?;
    let index = tiers
        .iter()
        .position(|x| x["code"] == code)
        .ok_or_else(missing)?;
    let next = tiers.get(index + 1).unwrap_or(&V::Null);
    let d = num(next, "directTargetFen");
    let s = num(next, "secondTargetFen");
    let progress = |amount: i64, goal: i64| {
        if goal > 0 {
            (amount.saturating_mul(100) / goal).min(100)
        } else {
            100
        }
    };
    Ok(
        json!({"directVolumeFen":direct,"secondVolumeFen":second,"nextTierName":next["name"],"nextTierCode":next["code"],
        "nextDirectTargetFen":d,"nextSecondTargetFen":s,"progressPct":progress(direct,d).min(progress(second,s))}),
    )
}
const PROFILE:&str="SELECT p.*,COALESCE(n.username,u.name) display_name,n.account_no FROM agency_profiles p JOIN users u ON u.id=p.uid JOIN account_numbers n ON n.uid=p.uid";
fn certificate(r: &MySqlRow, tpl: &V) -> Result<V> {
    let code: String = r.get("tier_code");
    let number: Option<String> = r.get("cert_no");
    let active = number.is_some()
        && code != "promoter"
        && r.get::<String, _>("status") == "active"
        && r.get::<Option<i64>, _>("cert_revoked").is_none();
    Ok(
        json!({"certNo":number,"issuedAt":r.get::<Option<i64>,_>("cert_issued"),"active":active,
        "holderName":r.get::<String,_>("display_name"),"tierName":tier(tpl,&code)?["name"]}),
    )
}
fn customer_template(mut tpl:V)->V{
    if rain::after::only(){
        tpl["name"]=json!("推广规则");
        if let Some(rows)=tpl["tiers"].as_array_mut(){
            for row in rows{
                if st(row,"name").contains("代理"){
                    row["name"]=json!(format!("合作伙伴 {}",st(row,"memberLevel")));
                }
            }
        }
    }
    tpl
}
pub async fn verify_certificate(db: &Pool, cert_no: &str) -> Result<V> {
    let row = q(&format!("{PROFILE} WHERE p.cert_no=?"))
        .bind(cert_no.into_checked(40)?)
        .fetch_optional(db)
        .await?
        .ok_or_else(missing)?;
    certificate(&row, &customer_template(template(db).await?))
}

pub async fn overview(s: &App, uid: &str, email: &str, read_only: bool) -> Result<V> {
    let avatar = avatars::for_user(&s.db, uid, email, read_only).await?;
    let mut t = s.db.begin().await?;
    if !read_only { ensure_profile_in_tx(&mut t, uid).await?; }
    let tpl = customer_template(template_tx(&mut t).await?);
    let Some(r) = q(&format!("{PROFILE} WHERE p.uid=?"))
        .bind(uid).fetch_optional(&mut *t).await? else {
        if !read_only { return Err(missing()); }
        return Ok(json!({"profile":{"uid":uid,"username":"","avatar":avatar,"avatarPreset":avatar["presetId"],"accountNo":0,
            "tierCode":"promoter","tierName":tier(&tpl,"promoter")?["name"],"memberLevel":"V0",
            "memberLabel":"V0","status":"inactive","payRateBps":10000,"secondaryBps":0,
            "promoCode":"","customCode":null,"promoUrl":"","customLogo":"","cert":null},
            "quarter":quarter(&tpl,"promoter",0,0)?,"metrics":{"monthEarningsFen":0,"totalEarningsFen":0,
            "availableFen":0,"clawbackDebtFen":0,"pendingPayoutFen":0,"todayVolumeFen":0,
            "monthVolumeFen":0,"monthNewClients":0,"totalClients":0},"template":tpl,"applications":[]}));
    };
    let code: String = r.get("tier_code");
    let level: String = r.get("member_level");
    let label = vals(&tpl["memberLevels"])?
        .iter()
        .find(|x| x["code"] == level)
        .map(|x| st(x, "name"))
        .unwrap_or(&level);
    let current = tier(&tpl, &code)?;
    let promo: String = r.get("promo_code");
    let custom: Option<String> = r.get("custom_code");
    let url = format!(
        "{}/?ref={}#/register",
        s.origin.trim_end_matches('/'),
        custom.as_deref().unwrap_or(&promo)
    );
    let active = r.get::<String, _>("status") == "active";
    let profile = json!({"uid":uid,"username":r.get::<String,_>("display_name"),"avatar":avatar,"avatarPreset":avatar["presetId"],"accountNo":r.get::<i64,_>("account_no"),
        "tierCode":code,"tierName":current["name"],"memberLevel":level,"memberLabel":label,"status":r.get::<String,_>("status"),
        "payRateBps":if active {num(current,"payRateBps").max(num(&tpl,"minPayBps"))}else{10000},
        "secondaryBps":if active {num(current,"secondaryBps")}else{0},"promoCode":promo,"customCode":custom,"promoUrl":url,
        "customLogo":r.get::<String,_>("custom_logo"),"cert":certificate(&r,&tpl)?});
    let (total, net, pending) = balance(&mut t, uid, false).await?;
    let (available, debt) = withdrawable(net);
    let local = chrono::Utc::now() + chrono::Duration::hours(8);
    let today = local
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
        .timestamp_millis()
        - 28_800_000;
    let month = today - i64::from(local.day0()) * 86_400_000;
    let start = now() - QUARTER;
    let stats = q(&format!(
        "SELECT CAST(COALESCE(SUM(IF(created>=?,amount_fen,0)),0) AS SIGNED),
        CAST(COALESCE(SUM(IF(created>=?,volume_fen,0)),0) AS SIGNED),
        CAST(COALESCE(SUM(IF(created>=?,volume_fen,0)),0) AS SIGNED),
        CAST(COALESCE({DIRECT_VOLUME},0) AS SIGNED),
        CAST(COALESCE(SUM(IF(level_no=2,volume_fen,0)),0) AS SIGNED)
        FROM commission_entries WHERE beneficiary_uid=? AND status='settled' AND created>=?",
    ))
    .bind(month)
    .bind(today)
    .bind(month)
    .bind(uid)
    .bind(start)
    .fetch_one(&mut *t)
    .await?;
    let counts=q("SELECT COUNT(*),COUNT(IF(created>=?,1,NULL)) FROM referrals WHERE inviter_uid=? AND valid_flag=1")
        .bind(month).bind(uid).fetch_one(&mut *t).await?;
    let metrics = json!({"monthEarningsFen":stats.get::<i64,_>(0),"totalEarningsFen":total,"availableFen":available,"clawbackDebtFen":debt,"pendingPayoutFen":pending,
        "todayVolumeFen":stats.get::<i64,_>(1),"monthVolumeFen":stats.get::<i64,_>(2),"monthNewClients":counts.get::<i64,_>(1),"totalClients":counts.get::<i64,_>(0)});
    let apps = applications(
        q(&format!("{APPLICATIONS} WHERE uid=? ORDER BY created DESC"))
            .bind(uid)
            .fetch_all(&mut *t)
            .await?,
    )?;
    t.commit().await?;
    Ok(
        json!({"profile":profile,"quarter":quarter(&tpl,&code,stats.get(3),stats.get(4))?,"metrics":metrics,"template":tpl,"applications":apps}),
    )
}

pub async fn leaderboard(db: &Pool) -> Result<V> {
    let tpl = customer_template(template(db).await?);
    if tpl["leaderboardEnabled"] != true {
        return Ok(json!({"enabled":false,"items":[]}));
    }
    let rows=q("SELECT COALESCE(n.username,u.name),p.tier_code,p.member_level,e.quarterFen,e.totalFen,p.uid,a.preset_id,a.kind,a.custom_hash FROM
        (SELECT beneficiary_uid,CAST(SUM(IF(created>=?,amount_fen,0)) AS SIGNED) quarterFen,CAST(SUM(amount_fen) AS SIGNED) totalFen FROM commission_entries WHERE status='settled' GROUP BY beneficiary_uid) e
        JOIN agency_profiles p ON p.uid=e.beneficiary_uid JOIN users u ON u.id=p.uid JOIN account_numbers n ON n.uid=p.uid LEFT JOIN user_avatars a ON a.uid=p.uid WHERE p.status='active' AND e.quarterFen>0 ORDER BY e.quarterFen DESC,e.totalFen DESC,p.uid LIMIT 20")
        .bind(now()-QUARTER).fetch_all(db).await?;
    let mut items = vec![];
    for r in rows {
        let name: String = r.get(0);
        let masked = format!(
            "{}***{}",
            name.chars().next().unwrap_or('*'),
            if name.chars().count() > 2 {
                name.chars().last().unwrap().to_string()
            } else {
                String::new()
            }
        );
        let code: String = r.get(1);
        let preset = r.get::<Option<u8>,_>(6).unwrap_or_else(|| avatars::legacy_preset(r.get(5)));
        let mut item = json!({"avatarPreset":avatars::preset_only(preset),"rank":items.len()+1,"username":masked,"displayName":masked,"tierCode":code,"tierName":tier(&tpl,&code)?["name"],
            "memberLevel":r.get::<String,_>(2),"quarterEarningsFen":r.get::<i64,_>(3),"totalEarningsFen":r.get::<i64,_>(4)});
        if let Some(url) = avatars::custom_url(r.get(5), r.get::<Option<&str>,_>(7).unwrap_or_default(),
            r.get::<Option<&str>,_>(8).unwrap_or_default()) {
            item["customAvatarUrl"] = json!(url);
        }
        items.push(item);
    }
    Ok(json!({"enabled":true,"items":items}))
}
pub async fn update_code(s: &App, uid: &str, v: &V) -> Result<V> {
    let mut t = s.db.begin().await?;
    ensure_profile_in_tx(&mut t, uid).await?;
    let row=q("SELECT tier_code,custom_code,custom_logo FROM agency_profiles WHERE uid=? AND status='active' FOR UPDATE")
        .bind(uid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    let mut custom: Option<String> = row.get(1);
    let mut logo: String = row.get(2);
    if v.get("customCode").is_some() {
        let code = field(v, "customCode", 8)?;
        if !(2..=8).contains(&code.len())
            || !code
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        {
            return Err(bad("推广码需为 2 到 8 位字母、数字、横线或下划线"));
        }
        let taken:Option<String>=scalar("SELECT uid FROM agency_profiles WHERE promo_code=? OR (custom_code=? AND uid<>?) LIMIT 1")
            .bind(code).bind(code).bind(uid).fetch_optional(&mut *t).await?;
        if taken.is_some() {
            return Err(conflict());
        }
        custom = Some(code.to_owned());
    }
    if v.get("customLogo").is_some() {
        logo = optional(v, "customLogo", 255)?.to_owned();
        if row.get::<String, _>(0) == "promoter"
            || (!logo.is_empty()
                && !reqwest::Url::parse(&logo)
                    .is_ok_and(|u| u.scheme() == "https" && u.host().is_some()))
        {
            return Err(bad("仅代理可设置 HTTPS 标志图片"));
        }
    }
    q("UPDATE agency_profiles SET custom_code=?,custom_logo=?,updated=? WHERE uid=?")
        .bind(&custom)
        .bind(&logo)
        .bind(now())
        .bind(uid)
        .execute(&mut *t)
        .await?;
    t.commit().await?;
    Ok(json!({"customCode":custom,"customLogo":logo}))
}
pub async fn apply_tier(s: &App, uid: &str, v: &V) -> Result<V> {
    let target = field(v, "targetTier", 32)?;
    let mut t = s.db.begin().await?;
    ensure_profile_in_tx(&mut t, uid).await?;
    let current: String =
        scalar("SELECT tier_code FROM agency_profiles WHERE uid=? AND status='active' FOR UPDATE")
            .bind(uid)
            .fetch_optional(&mut *t)
            .await?
            .ok_or_else(missing)?;
    let tpl = template_tx(&mut t).await?;
    // The next tier is reviewed manually, including below-threshold requests.
    if quarter(&tpl, &current, 0, 0)?["nextTierCode"] != target {
        return Err(bad("请按顺序申请下一代理等级"));
    }
    if q("SELECT id FROM agency_applications WHERE uid=? AND status='pending' FOR UPDATE")
        .bind(uid)
        .fetch_optional(&mut *t)
        .await?
        .is_some()
    {
        return Err(conflict());
    }
    let aid = id("A");
    q("INSERT INTO agency_applications(id,uid,target_tier,current_tier,status,contact,note,created) VALUES(?,?,?,?,'pending',?,?,?)")
        .bind(&aid).bind(uid).bind(target).bind(current).bind(optional(v,"contact",120)?).bind(optional(v,"note",500)?).bind(now()).execute(&mut *t).await?;
    t.commit().await?;
    Ok(json!({"id":aid,"status":"pending"}))
}

fn page(v: &V) -> (i64, i64, i64) {
    let page = num(v, "page").clamp(1, 1_000_000);
    let size = v["pageSize"].as_i64().unwrap_or(20).clamp(1, 100);
    (page, size, (page - 1) * size)
}
pub async fn earnings(db: &Pool, uid: &str, v: &V) -> Result<V> {
    let (page, size, offset) = page(v);
    let kind = match st(v, "type") {
        "all" => "",
        "" => st(v, "kind"),
        k => k,
    };
    let filter = "FROM commission_entries WHERE beneficiary_uid=? AND (?='' OR kind=?)";
    let total: i64 = scalar(&format!("SELECT COUNT(*) {filter}"))
        .bind(uid)
        .bind(kind)
        .bind(kind)
        .fetch_one(db)
        .await?;
    let items=views::many(q(&format!("SELECT id,buyer_uid buyerUid,order_id orderId,job_id jobId,kind,amount_fen amountFen,volume_fen volumeFen,CAST(level_no AS SIGNED) levelNo,status,source_tag s,detail,created,settled {filter} ORDER BY created DESC,id LIMIT ? OFFSET ?"))
        .bind(uid).bind(kind).bind(kind).bind(size).bind(offset).fetch_all(db).await?,
        "id buyerUid orderId jobId kind status s detail","amountFen volumeFen levelNo created settled")?;
    let payout_total: i64 = scalar("SELECT COUNT(*) FROM commission_payouts WHERE uid=?")
        .bind(uid)
        .fetch_one(db)
        .await?;
    let history = payouts(
        q(&format!(
            "{PAYOUTS} WHERE uid=? ORDER BY created DESC,id LIMIT ? OFFSET ?"
        ))
        .bind(uid)
        .bind(size)
        .bind(offset)
        .fetch_all(db)
        .await?,
    )?;
    Ok(
        json!({"items":items,"total":total,"payouts":history,"payoutTotal":payout_total,"page":page,"pageSize":size}),
    )
}

pub async fn client_orders(db: &Pool, uid: &str, v: &V) -> Result<V> {
    let (page, size, offset) = page(v);
    let tag = optional(v, "s", 64)?;
    let client = optional(v, "clientUid", 40)?;
    let filter="FROM referrals r JOIN orders o ON o.uid=r.invitee_uid WHERE r.inviter_uid=? AND r.valid_flag=1 AND o.captured>0 AND (?='' OR r.source_tag=?) AND (?='' OR r.invitee_uid=?)";
    let total: i64 = scalar(&format!("SELECT COUNT(*) {filter}"))
        .bind(uid)
        .bind(tag)
        .bind(tag)
        .bind(client)
        .bind(client)
        .fetch_one(db)
        .await?;
    let items=views::many(q(&format!("SELECT o.id,o.id orderId,o.uid clientUid,o.label,o.kind,o.state status,o.captured paidFen,o.created,o.paid,r.source_tag s {filter} ORDER BY o.created DESC,o.id LIMIT ? OFFSET ?"))
        .bind(uid).bind(tag).bind(tag).bind(client).bind(client).bind(size).bind(offset).fetch_all(db).await?,
        "id orderId clientUid label kind status s","paidFen created paid")?;
    Ok(json!({"items":items,"total":total,"page":page,"pageSize":size}))
}

pub async fn clients(db: &Pool, uid: &str, v: &V) -> Result<V> {
    let (page, size, offset) = page(v);
    let tag = optional(v, "s", 64)?;
    let filter="FROM referrals r JOIN users u ON u.id=r.invitee_uid WHERE r.inviter_uid=? AND (?='' OR r.source_tag=?)";
    let total: i64 = scalar(&format!("SELECT COUNT(*) {filter}"))
        .bind(uid)
        .bind(tag)
        .bind(tag)
        .fetch_one(db)
        .await?;
    let mut items=views::many(q(&format!("SELECT u.id uid,u.name username,r.source_tag s,r.created,CAST(r.valid_flag AS SIGNED) valid,
        (SELECT CAST(COALESCE(SUM(captured),0) AS SIGNED) FROM orders WHERE uid=u.id) totalSpendFen,
        (SELECT MAX(COALESCE(paid,created)) FROM orders WHERE uid=u.id AND captured>0) lastOrderAt
        {filter} ORDER BY r.created DESC,u.id LIMIT ? OFFSET ?"))
        .bind(uid).bind(tag).bind(tag).bind(size).bind(offset).fetch_all(db).await?,"uid username s","created valid totalSpendFen lastOrderAt")?;
    for item in &mut items {
        item["valid"] = json!(item["valid"] == 1);
    }
    Ok(json!({"items":items,"total":total,"page":page,"pageSize":size}))
}

pub async fn request_payout(s: &App, uid: &str, v: &V) -> Result<V> {
    site_ops::check_restriction(&s.db, uid, "withdraw").await?;
    let channel = field(v, "channel", 24)?;
    let amount = num(v, "amountFen");
    if !matches!(channel, "wallet" | "withdraw") || !(1..=1_000_000_000_000).contains(&amount) {
        return Err(bad("结算渠道或金额无效"));
    }
    let account = if channel == "withdraw" {
        field(v, "accountInfo", 240)?
    } else {
        ""
    };
    let key = if v["requestKey"].is_string() {
        field(v, "requestKey", 96)?
    } else {
        field(v, "idempotencyKey", 96)?
    };
    let pid = format!("P{}", &hash(json!([uid, key]).to_string())[..32]);
    let mut t = s.db.begin().await?;
    site_ops::restriction_in_tx(&mut t,uid,"withdraw").await?;
    // The profile lock must precede the first consistent read. A concurrent
    // payout then sees the previous committed reservation even at REPEATABLE READ.
    let status: String = scalar("SELECT status FROM agency_profiles WHERE uid=? FOR UPDATE")
        .bind(uid)
        .fetch_optional(&mut *t)
        .await?
        .ok_or_else(missing)?;
    if status != "active" {
        return Err(bad("推广账户已暂停"));
    }
    if let Some(r)=q("SELECT uid,channel,amount_fen,account_info,status FROM commission_payouts WHERE id=? FOR UPDATE").bind(&pid).fetch_optional(&mut *t).await?{
        if r.get::<String,_>(0)!=uid || r.get::<String,_>(1)!=channel || r.get::<i64,_>(2)!=amount || r.get::<String,_>(3)!=account{return Err(conflict());}
        return Ok(json!({"id":pid,"status":r.get::<String,_>(4)}));
    }
    if withdrawable(balance(&mut t, uid, false).await?.1).0 < amount {
        return Err(bad("可用佣金不足"));
    }
    let state = if channel == "wallet" {
        "paid"
    } else {
        "pending"
    };
    q("INSERT INTO commission_payouts(id,uid,channel,amount_fen,account_info,status,created,updated) VALUES(?,?,?,?,?,?,?,?)")
        .bind(&pid).bind(uid).bind(channel).bind(amount).bind(account).bind(state).bind(now()).bind(now()).execute(&mut *t).await?;
    if channel == "wallet" {
        sales::post(
            &mut t,
            uid,
            &pid,
            None,
            "佣金",
            "推广佣金转入余额",
            amount,
            0,
        )
        .await?;
    }
    audit(&mut t, uid, "佣金结算", &pid, channel).await?;
    t.commit().await?;
    Ok(json!({"id":pid,"status":state}))
}

pub async fn admin_overview(s: &App) -> Result<V> {
    let db = &s.db;
    let tpl = template(db).await?;
    let apps = applications(
        q(&format!(
            "{APPLICATIONS} ORDER BY (status='pending') DESC,created DESC,id LIMIT 50"
        ))
        .fetch_all(db)
        .await?,
    )?;
    let recent_payouts = payouts(
        q(&format!(
            "{PAYOUTS} ORDER BY (status='pending') DESC,created DESC,id LIMIT 50"
        ))
        .fetch_all(db)
        .await?,
    )?;
    let pending = q("SELECT (SELECT COUNT(*) FROM agency_applications WHERE status='pending'),
        COUNT(*),CAST(COALESCE(SUM(amount_fen),0) AS SIGNED) FROM commission_payouts WHERE status='pending'")
        .fetch_one(db).await?;
    let agents = views::many(
        q(&format!("SELECT p.uid,u.name username,p.tier_code tierCode,p.member_level memberLevel,
            p.promo_code promoCode,p.custom_code customCode,p.status,p.cert_no certNo,
            p.cert_issued certIssued,p.cert_revoked certRevoked,p.updated,
            CAST(COALESCE(v.volume,0) AS SIGNED) quarterVolumeFen,
            CAST(COALESCE(v.volume,0) AS SIGNED) directVolumeFen
            FROM agency_profiles p JOIN users u ON u.id=p.uid LEFT JOIN (
                SELECT beneficiary_uid,{DIRECT_VOLUME} volume FROM commission_entries
                WHERE status='settled' AND created>=? GROUP BY beneficiary_uid
            ) v ON v.beneficiary_uid=p.uid ORDER BY p.updated DESC"))
            .bind(now() - QUARTER).fetch_all(db).await?,
        "uid username tierCode memberLevel promoCode customCode status certNo",
        "certIssued certRevoked updated quarterVolumeFen directVolumeFen",
    )?;
    let totals=q("SELECT CAST(COALESCE(SUM(amount_fen),0) AS SIGNED),CAST(COALESCE(SUM(IF(level_no=1,volume_fen,0)),0) AS SIGNED) FROM commission_entries WHERE status='settled'").fetch_one(db).await?;
    let clients: i64 = scalar("SELECT COUNT(*) FROM referrals WHERE valid_flag=1")
        .fetch_one(db)
        .await?;
    let summary = json!({"agents":agents.iter().filter(|x|x["tierCode"]!="promoter" && x["status"]=="active").count(),"totalClients":clients,
        "pendingApplications":pending.get::<i64,_>(0),"pendingPayouts":pending.get::<i64,_>(1),"pendingPayoutFen":pending.get::<i64,_>(2),
        "totalEarningsFen":totals.get::<i64,_>(0),"totalVolumeFen":totals.get::<i64,_>(1)});
    Ok(
        json!({"template":tpl,"applications":apps,"agents":agents,"payouts":recent_payouts,"summary":summary}),
    )
}

fn validate_template(tpl: &V) -> Result<()> {
    let floor = num(tpl, "minPayBps");
    if !(1000..=10000).contains(&floor) || !tpl["leaderboardEnabled"].is_boolean() {
        return Err(bad("最低折扣或榜单开关无效"));
    }
    for key in [
        "registerRewardFen",
        "consumeRewardFen",
        "validConsumeMinFen",
        "baseCommissionBps",
    ] {
        let max = if key == "baseCommissionBps" {
            10000
        } else {
            100_000_000
        };
        if !tpl[key].as_i64().is_some_and(|n| (0..=max).contains(&n)) {
            return Err(bad("奖励或佣金配置无效"));
        }
    }
    let mut levels = std::collections::HashSet::new();
    for level in vals(&tpl["memberLevels"])? {
        field(level, "name", 80)?;
        if !levels.insert(field(level, "code", 16)?) {
            return Err(bad("会员等级重复"));
        }
    }
    let tiers = vals(&tpl["tiers"])?;
    if tiers.first().is_none_or(|x| x["code"] != "promoter") || !levels.contains("V0") {
        return Err(bad("请保留基础推广员和 V0 会员"));
    }
    let mut codes = std::collections::HashSet::new();
    for x in tiers {
        field(x, "name", 80)?;
        let code = field(x, "code", 32)?;
        if !codes.insert(code.to_ascii_lowercase())
            || !levels.contains(st(x, "memberLevel"))
            || !(floor..=10000).contains(&num(x, "payRateBps"))
            || !(0..=10000).contains(&num(x, "secondaryBps"))
            || num(x, "directTargetFen") < 0
            || num(x, "secondTargetFen") < 0
            || code == "promoter" && num(x, "payRateBps") != 10000
        {
            return Err(bad("代理等级、折扣或业绩配置无效"));
        }
    }
    Ok(())
}
pub async fn admin_save_template(s: &App, uid: &str, v: &V) -> Result<V> {
    let input = if v["template"].is_object() {
        &v["template"]
    } else {
        v
    };
    let mut tpl = template(&s.db).await?;
    let version = num(&tpl, "version");
    if input.get("version").is_some() && num(input, "version") != version {
        return Err(conflict());
    }
    for key in [
        "name",
        "minPayBps",
        "baseCommissionBps",
        "registerRewardFen",
        "consumeRewardFen",
        "validConsumeMinFen",
        "announcement",
        "tips",
        "rules",
        "cases",
        "methods",
        "tiers",
        "memberLevels",
        "leaderboardEnabled",
    ] {
        if let Some(value) = input.get(key) {
            tpl[key] = value.clone();
        }
    }
    // A floor-only update also raises existing rates below the new minimum.
    if input.get("tiers").is_none() {
        let minimum = num(&tpl, "minPayBps");
        if let Some(tiers) = tpl["tiers"].as_array_mut() {
            for entry in tiers {
                if num(entry, "payRateBps") < minimum {
                    entry["payRateBps"] = json!(minimum);
                }
            }
        }
    }
    validate_template(&tpl)?;
    let name = field(&tpl, "name", 80)?;
    let floor = num(&tpl, "minPayBps");
    let mut t = s.db.begin().await?;
    let old = decode_template(
        q(&format!("{TEMPLATE} FOR UPDATE"))
            .fetch_one(&mut *t)
            .await?,
    )?;
    if num(&old, "version") != version {
        return Err(conflict());
    }
    for x in vals(&old["tiers"])? {
        let code = st(x, "code");
        if tier(&tpl, code).is_err()
            && q("SELECT uid FROM agency_profiles WHERE tier_code=? LIMIT 1")
                .bind(code)
                .fetch_optional(&mut *t)
                .await?
                .is_some()
        {
            return Err(bad("不能删除正在使用的代理等级"));
        }
    }
    let eval = pricing::evaluate_template_loss(&mut t, s, floor).await?;
    pricing::enforce_loss_consent(
        &mut t,
        uid,
        "template",
        "tpl_default",
        &s.merchant,
        &eval,
        &v["lossConsent"],
    )
    .await?;
    let mut body = tpl.clone();
    for k in ["name", "version", "id", "minPayBps"] {
        body.as_object_mut().unwrap().remove(k);
    }
    q("UPDATE agency_templates SET name=?,min_pay_bps=?,body=?,version=version+1,updated=? WHERE id='tpl_default'")
        .bind(name).bind(floor).bind(body.to_string()).bind(now()).execute(&mut *t).await?;
    audit(
        &mut t,
        uid,
        "更新代理模板",
        "tpl_default",
        &format!("最低支付比例 {floor} bps"),
    )
    .await?;
    t.commit().await?;
    tpl["version"] = json!(version + 1);
    Ok(json!({"template":tpl}))
}

async fn set_agent(
    t: &mut Tx<'_>,
    actor: &str,
    target: &str,
    v: &V,
    expected: Option<&str>,
) -> Result<()> {
    ensure_profile_in_tx(t, target).await?;
    let row=q("SELECT tier_code,status,cert_no,cert_issued,cert_revoked,member_level FROM agency_profiles WHERE uid=? FOR UPDATE")
        .bind(target).fetch_one(&mut **t).await?;
    let old: String = row.get(0);
    let status: String = row.get(1);
    let tpl = template_tx(t).await?;
    let code = v["tierCode"].as_str().unwrap_or(&old);
    if let Some(expected) = expected {
        if expected != old
            || status != "active"
            || quarter(&tpl, &old, 0, 0)?["nextTierCode"] != code
        {
            return Err(conflict());
        }
    }
    let chosen = tier(&tpl, code)?;
    let previous_level: String = row.get(5);
    let level = v["memberLevel"].as_str().unwrap_or_else(|| {
        if old == code {
            &previous_level
        } else {
            st(chosen, "memberLevel")
        }
    });
    if !vals(&tpl["memberLevels"])?
        .iter()
        .any(|x| x["code"] == level)
    {
        return Err(bad("会员等级无效"));
    }
    let state = match st(v, "action") {
        "suspend" => "suspended",
        "activate" => "active",
        _ => v["status"].as_str().unwrap_or(&status),
    };
    if !matches!(state, "active" | "suspended") {
        return Err(bad("代理状态无效"));
    }
    let mut cert: Option<String> = row.get(2);
    let mut issued: Option<i64> = row.get(3);
    let mut revoked: Option<i64> = row.get(4);
    let action = v["certAction"].as_str().unwrap_or(st(v, "action"));
    let reissue = matches!(action, "issue" | "reissue" | "reissueCert") || v["reissueCert"] == true;
    if code == "promoter" || matches!(action, "revoke" | "revokeCert") || v["revokeCert"] == true {
        if cert.is_some() {
            revoked = Some(now());
        }
    } else if reissue || cert.is_none() || (old == "promoter" && revoked.is_some()) {
        cert = Some(id("RIDC"));
        issued = Some(now());
        revoked = None;
    }
    q("UPDATE agency_profiles SET tier_code=?,member_level=?,status=?,cert_no=?,cert_issued=?,cert_revoked=?,approved_by=?,updated=? WHERE uid=?")
        .bind(code).bind(level).bind(state).bind(cert).bind(issued).bind(revoked).bind(actor).bind(now()).bind(target).execute(&mut **t).await?;
    let detail = format!(
        "{} → {code}，{level}，{state}，证书{}",
        old,
        if revoked.is_some() || code == "promoter" {
            "未生效"
        } else {
            "已签发"
        }
    );
    audit(t, actor, "更新代理资格", target, &detail).await?;
    messages::push_system_in_tx(t, target, "agency", "合作伙伴资格已更新", &detail, target).await
}

pub async fn admin_set_agent(s: &App, uid: &str, target_uid: &str, v: &V) -> Result<V> {
    let mut t = s.db.begin().await?;
    set_agent(&mut t, uid, target_uid, v, None).await?;
    t.commit().await?;
    Ok(json!({"uid":target_uid,"ok":true}))
}

pub async fn admin_review_app(s: &App, uid: &str, app_id: &str, v: &V) -> Result<V> {
    let mut t = s.db.begin().await?;
    let r=q("SELECT uid,target_tier,current_tier FROM agency_applications WHERE id=? AND status='pending' FOR UPDATE").bind(app_id).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    let owner: String = r.get(0);
    if owner == uid {
        return Err(bad("不可审核自己的申请"));
    }
    let (state, reason) = match v["decision"].as_str().unwrap_or(st(v, "action")) {
        "approve" => {
            set_agent(
                &mut t,
                uid,
                &owner,
                &json!({"tierCode":r.get::<String,_>(1)}),
                Some(&r.get::<String, _>(2)),
            )
            .await?;
            ("approved", "")
        }
        "reject" => {
            let reason = field(
                v,
                if v.get("rejectReason").is_some() {
                    "rejectReason"
                } else {
                    "reason"
                },
                300,
            )?;
            messages::push_system_in_tx(&mut t, &owner, "agency", "合作伙伴申请未通过", reason, app_id)
                .await?;
            ("rejected", reason)
        }
        _ => return Err(bad("请选择审核结果")),
    };
    q("UPDATE agency_applications SET status=?,reject_reason=?,reviewer=?,reviewed=? WHERE id=?")
        .bind(state)
        .bind(reason)
        .bind(uid)
        .bind(now())
        .bind(app_id)
        .execute(&mut *t)
        .await?;
    audit(&mut t, uid, "审核代理申请", app_id, state).await?;
    t.commit().await?;
    Ok(json!({"id":app_id,"status":state}))
}

fn check_payout(net_after_reservations: i64, amount: i64) -> Result<()> {
    if amount <= 0 || net_after_reservations < 0 {
        return Err(fail(409,"CONFLICT","因关联订单退款已发生佣金冲正，当前净可提余额不足，无法批准打款，请驳回此提现申请"));
    }
    Ok(())
}

#[test]
fn clawback_blocks_pending_payout() {
    assert!(check_payout(500 - 450 - 50, 450).is_ok());
    assert_eq!(check_payout(500 - 450 - 51, 450).unwrap_err().downcast_ref::<Fault>().unwrap().0,409);
}

pub async fn admin_review_payout(s: &App, uid: &str, pid: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, uid, v).await?;
    // Resolve the owner outside the transaction. Take the same profile lock as
    // request_payout and clawback before establishing a repeatable-read snapshot.
    let owner:String=scalar("SELECT uid FROM commission_payouts WHERE id=?")
        .bind(pid).fetch_optional(&s.db).await?.ok_or_else(conflict)?;
    let mut t = s.db.begin().await?;
    q("SELECT uid FROM agency_profiles WHERE uid=? FOR UPDATE")
        .bind(&owner).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    let amount:i64=scalar("SELECT amount_fen FROM commission_payouts WHERE id=? AND uid=? AND channel='withdraw' AND status='pending' FOR UPDATE")
        .bind(pid).bind(&owner).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    if owner == uid {
        return Err(bad("不可审核自己的提现"));
    }
    let (state, title) = match v["decision"].as_str().unwrap_or(st(v, "action")) {
        "approve" | "paid" => ("paid", "佣金提现已打款"),
        "reject" => ("rejected", "佣金提现已驳回，金额已退回可用佣金"),
        _ => return Err(bad("请选择提现处理结果")),
    };
    if state == "paid" {
        // balance already subtracts this pending request along with all others.
        check_payout(balance(&mut t, &owner, false).await?.1, amount)?;
    }
    let note = optional(
        v,
        if v.get("note").is_some() {
            "note"
        } else {
            "reason"
        },
        300,
    )?;
    q("UPDATE commission_payouts SET status=?,note=?,reviewer=?,updated=? WHERE id=?")
        .bind(state)
        .bind(note)
        .bind(uid)
        .bind(now())
        .bind(pid)
        .execute(&mut *t)
        .await?;
    messages::push_system_in_tx(
        &mut t,
        &owner,
        "payout",
        title,
        if note.is_empty() { title } else { note },
        pid,
    )
    .await?;
    audit(&mut t, uid, "处理佣金提现", pid, state).await?;
    t.commit().await?;
    Ok(json!({"id":pid,"status":state}))
}

#[tokio::test]
#[ignore = "requires a migrated isolated MySQL database"]
async fn registration_waits_for_cumulative_delivery() -> Result<()> {
    let db = MySqlPoolOptions::new().connect(&env::var("ISOLATED_TEST_DATABASE_URL")?).await?;
    let mut t = db.begin().await?;
    q("UPDATE agency_templates SET body=JSON_SET(body,'$.registerRewardFen',50,'$.validConsumeMinFen',1000,'$.consumeRewardFen',10) WHERE id='tpl_default'")
        .execute(&mut *t).await?;
    q("INSERT INTO agency_profiles(uid,template_id,tier_code,member_level,promo_code,updated) VALUES('parent','tpl_default','promoter','V0','parentcode',0),('upper','tpl_default','promoter','V0','uppercode',0)")
        .execute(&mut *t).await?;
    bind_referral_in_tx(&mut t,"parent",Some("uppercode"),None).await?;
    bind_referral_in_tx(&mut t,"child",Some("parentcode"),None).await?;
    let status = "SELECT status FROM commission_entries WHERE event_key='register:child'";
    assert_eq!(scalar::<_,String>(status).fetch_one(&mut *t).await?, "pending");
    for (job,total,expected) in [("j1",500,"pending"),("j2",1000,"settled"),("j2",1000,"settled")] {
        on_job_reconciled(&mut t,job,"order","child",500,500,total).await?;
        assert_eq!(scalar::<_,String>(status).fetch_one(&mut *t).await?, expected);
    }
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM commission_entries WHERE event_key='first-consume-order-parent' AND settled IS NOT NULL").fetch_one(&mut *t).await?,1);
    assert_eq!(scalar::<_,i64>("SELECT COUNT(*) FROM commission_entries WHERE beneficiary_uid='upper' AND level_no=2 AND volume_fen=500 AND amount_fen=0").fetch_one(&mut *t).await?,2);
    t.rollback().await?;
    Ok(())
}

pub(crate) fn withdrawable(net: i64) -> (i64, i64) {
    (net.max(0), net.saturating_neg().max(0))
}

pub(crate) fn proportional_clawback(entry: i64, refund: i64, paid: i64, reversed: i64) -> i64 {
    if paid <= 0 || refund <= 0 || entry <= 0 || reversed >= entry {
        return 0;
    }
    let denominator = i128::from(paid);
    let target = i128::from(entry) * i128::from(refund.min(paid)) / denominator;
    (target as i64 - reversed.max(0)).max(0)
}

pub async fn reverse_for_refund_in_tx(
    t: &mut Tx<'_>,
    refund_id: &str,
    order_id: &str,
    cumulative_refund_fen: i64,
    order_total_fen: i64,
) -> Result<V> {
    if !(1..=order_total_fen).contains(&cumulative_refund_fen) {
        return Err(bad("退款金额无效"));
    }
    let entries = q("SELECT id,beneficiary_uid,buyer_uid,job_id,source_tag,amount_fen
        FROM commission_entries WHERE order_id=? AND amount_fen>0 AND status IN ('pending','settled')
        ORDER BY beneficiary_uid,id FOR UPDATE")
        .bind(order_id).fetch_all(&mut **t).await?;
    let history = q("SELECT refund_id,original_entry_id,amount_fen FROM commission_reversals
        WHERE order_id=? FOR UPDATE").bind(order_id).fetch_all(&mut **t).await?;
    let mut reversed = std::collections::HashMap::<String, i64>::new();
    for row in history {
        if row.get::<String,_>("refund_id") == refund_id {
            return Ok(json!({"reversedCount":0,"totalReversedFen":0,"totalDebtFen":0}));
        }
        let sum = reversed.entry(row.get("original_entry_id")).or_default();
        *sum = sum.checked_add(row.get("amount_fen")).ok_or_else(conflict)?;
    }
    let (mut count, mut total, mut debt) = (0_i64, 0_i64, 0_i64);
    let mut current = String::new();
    let mut available = 0;
    for row in entries {
        let entry: String = row.get("id");
        let owner: String = row.get("beneficiary_uid");
        let claw = proportional_clawback(row.get("amount_fen"), cumulative_refund_fen, order_total_fen,
            reversed.get(&entry).copied().unwrap_or_default());
        if claw == 0 {
            continue;
        }
        if current != owner {
            // Serialize with request_payout and use current reads even after a previous snapshot.
            q("SELECT uid FROM agency_profiles WHERE uid=? FOR UPDATE")
                .bind(&owner).fetch_one(&mut **t).await?;
            available = withdrawable(balance(t, &owner, true).await?.1).0;
            current = owner.clone();
        }
        let covered = available.min(claw);
        available -= covered;
        let shortfall = claw - covered;
        let event = Event {
            buyer: row.get("buyer_uid"),
            order: order_id,
            job: row.get("job_id"),
            source: row.get("source_tag"),
        };
        let key = format!("refund-clawback-{refund_id}-{entry}");
        if !event.record(t, &key, &owner, "clawback", -claw, 0, 1).await? {
            return Err(conflict());
        }
        q("INSERT INTO commission_reversals(id,refund_id,order_id,beneficiary_uid,original_entry_id,
            amount_fen,settled_deducted_fen,clawback_debt_fen,status,created)
            VALUES(?,?,?,?,?,?,?,?,'completed',?)")
            .bind(id("CR")).bind(refund_id).bind(order_id).bind(&owner).bind(&entry)
            .bind(claw).bind(covered).bind(shortfall).bind(now()).execute(&mut **t).await?;
        messages::push_system_in_tx(t, &owner, "clawback", "订单退款扣回佣金",
            &format!("订单 {order_id} 扣回佣金 {claw} 分，其中 {shortfall} 分由后续佣金抵扣。"),
            refund_id).await?;
        count += 1;
        total = total.checked_add(claw).ok_or_else(conflict)?;
        debt = debt.checked_add(shortfall).ok_or_else(conflict)?;
    }
    Ok(json!({"reversedCount":count,"totalReversedFen":total,"totalDebtFen":debt}))
}
