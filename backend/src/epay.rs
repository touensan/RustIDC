// Epay V1 page submit. Only the asynchronous notification can settle an order.
use super::*;
use md5::Md5;
use std::collections::BTreeMap;

const SUBJECT: &str = "云服务余额充值";
type Params = BTreeMap<String, String>;

struct Config {
    pid: String,
    key: String,
    submit: String,
    rate: i64, // millionths, i.e. four fractional digits of a percent
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn decimal(s: &str, places: usize) -> Option<i64> {
    let (whole, fraction) = match s.split_once('.') {
        Some((w, f)) if digits(f) && f.len() <= places => (w, f),
        Some(_) => return None,
        None => (s, ""),
    };
    if !digits(whole) || whole.len() > 8 {
        return None;
    }
    format!("{whole}{fraction:0<places$}").parse().ok()
}

fn parse_config(v: &V) -> Option<Config> {
    let pid = st(v, "pid");
    let key = st(v, "v1Key");
    let url = reqwest::Url::parse(st(v, "apiUrl")).ok()?;
    let rate_text = match &v["feeRatePercent"] {
        V::String(s) => s.clone(),
        V::Number(n) => n.to_string(),
        _ => return None,
    };
    let rate = decimal(&rate_text, 4)?;
    if v["enabled"] != true || !st(v, "mode").eq_ignore_ascii_case("V1")
        || !digits(pid) || pid.len() > 32 || key.trim().is_empty() || key.trim() != key
        || rate >= 1_000_000 || url.scheme() != "https" || url.host_str().is_none()
        || !url.username().is_empty() || url.password().is_some()
        || url.query().is_some() || url.fragment().is_some()
    {
        return None;
    }
    let base = url.as_str().trim_end_matches('/');
    let submit = if base.ends_with("/submit.php") {
        base.to_owned()
    } else {
        format!("{base}/submit.php")
    };
    Some(Config { pid: pid.into(), key: key.into(), submit, rate })
}

pub fn enabled() -> bool { config().is_ok() }

fn config() -> Result<Config> {
    secret("epay.json")
        .and_then(|s| serde_json::from_str::<V>(&s).ok())
        .and_then(|v| parse_config(&v))
        .ok_or_else(|| fail(503, "EPAY_DISABLED", "支付宝充值暂不可用"))
}

// Match EpayFeeCalculator: half-up at eight decimal yuan, then two decimal yuan.
fn gateway_amount(amount: i64, rate: i64) -> i64 {
    let divisor = 1_000_000 + i128::from(rate);
    let micros = (i128::from(amount) * 1_000_000_000_000 + divisor / 2) / divisor;
    ((micros + 500_000) / 1_000_000) as i64
}

// The gateway adds its
// commission to our submission. Never change wallet credit or an issued bill.
// Scope overrides to a merchant and endpoint, and leave the V1 secret on disk.
fn fee_slot(c:&Config)->String{
    format!("epay.fee.{}",&hash(format!("{}|{}",c.submit,c.pid))[..24])
}
fn rate_text(rate:i64)->String{
    format!("{}.{:04}",rate/10_000,rate%10_000).trim_end_matches('0').trim_end_matches('.').into()
}
fn rate_input(v:&V)->Result<i64>{
    decimal(st(v,"feeRatePercent").trim(),4).filter(|n|*n<1_000_000)
        .ok_or_else(||bad("费率须小于 100%，最多四位小数"))
}
async fn applied_rate(db:&Pool,c:&Config)->Result<i64>{
    let value=setting(db,&fee_slot(c)).await?;
    if value.is_null(){Ok(c.rate)}else{rate_input(&value)}
}
pub async fn configure_fees(db:&Pool,uid:&str,v:&V)->Result<V>{
    let c=config()?;
    let rate=rate_input(v)?;
    let key=fee_slot(&c);
    let mut t=db.begin().await?;
    let data=json!({"feeRatePercent":rate_text(rate)});
    save(&mut t,&key,&data).await?;
    audit(&mut t,uid,"修改易支付通道费率","支付宝",&format!("{}%，平台承担",rate_text(rate))).await?;
    t.commit().await?;
    Ok(data)
}
pub async fn fees(db:&Pool)->Result<V>{
    let c=config()?;
    let rate=applied_rate(db,&c).await?;
    let rows=q("SELECT CONVERT(id USING utf8mb4) AS id,amount,gateway_amount AS gatewayAmount,amount-gateway_amount AS fee,paid_at AS paidAt FROM epay_orders WHERE pid=? AND paid_at IS NOT NULL ORDER BY paid_at DESC,id DESC LIMIT 10")
        .bind(&c.pid).fetch_all(db).await?;
    let rows=views::many(rows,"id","amount gatewayAmount fee paidAt")?;
    Ok(json!({"feeRatePercent":rate_text(rate),"recent":rows}))
}

fn sign(params: &Params, key: &str) -> String {
    let mut digest = Md5::new();
    let mut first = true;
    for (k, v) in params {
        if matches!(k.as_str(), "sign" | "sign_type") || v.trim().is_empty() {
            continue;
        }
        if !first {
            digest.update(b"&");
        }
        first = false;
        digest.update(k.as_bytes());
        digest.update(b"=");
        digest.update(v.as_bytes());
    }
    digest.update(key.as_bytes());
    format!("{:x}", digest.finalize())
}

fn submit_url(c: &Config, oid: &str, fen: i64, subject: &str, channel:&str) -> Result<String> {
    let site = endpoints::site()?;
    let mut p = Params::from([
        ("pid".into(), c.pid.clone()),
        ("type".into(), if channel=="wechat" {"wxpay"}else{"alipay"}.into()),
        ("out_trade_no".into(), oid.into()),
        ("notify_url".into(), format!("{site}/api/v1/epay/notify")),
        ("return_url".into(), format!("{site}/api/v1/epay/return")),
        ("name".into(), subject.into()),
        ("money".into(), format!("{}.{:02}", fen / 100, fen % 100)),
        ("sign_type".into(), "MD5".into()),
    ]);
    p.insert("sign".into(), sign(&p, &c.key));
    Ok(format!("{}?{}", c.submit, serde_urlencoded::to_string(p)?))
}

fn valid_id(id: &str) -> bool {
    id.strip_prefix("RIDC").is_some_and(|s| {
        s.len() == 28 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

fn denomination(v: &V) -> Result<i64> {
    if v.as_object().map(|o| o.len()) != Some(1) {
        return Err(bad("请选择充值金额"));
    }
    if let Some(fen)=v["amount"].as_i64() {
        return if (100..=100_000).contains(&fen){Ok(fen)}else{Err(bad("请输入 1 至 1000 元的充值金额"))};
    }
    match st(v, "plan") {
        "a" => Ok(1_000),
        "b" => Ok(5_000),
        "c" => Ok(10_000),
        "d" => Ok(20_000),
        "e" => Ok(50_000),
        "f" => Ok(100_000),
        _ => Err(bad("请选择充值金额")),
    }
}

pub const WINDOW: i64 = 300_000;

pub fn expired() -> anyhow::Error {
    fail(410, "PAY_EXPIRED", "支付链接已过期")
}

// Call with the payment row or its parent wallet/order locked. Reopening a
// checkout cannot extend a link. A product invoice can outlive that link.
async fn link(t: &mut Tx<'_>, payment: &str, until: i64) -> Result<V> {
    let time = now();
    if until <= time { return Err(expired()); }
    let previous = q("SELECT CONVERT(token USING utf8mb4),expires FROM payment_links WHERE payment_id=? FOR UPDATE")
        .bind(payment).fetch_optional(&mut **t).await?;
    let (token,expires) = if let Some(r) = previous.filter(|r| r.get::<i64,_>(1)>time) {
        (r.get::<String,_>(0),r.get::<i64,_>(1))
    } else {
        let expires = until.min(time + WINDOW);
        let token = id("");
        q("DELETE FROM payment_links WHERE payment_id=?").bind(payment).execute(&mut **t).await?;
        q("INSERT INTO payment_links(payment_id,token,expires) VALUES(?,?,?)")
            .bind(payment).bind(&token).bind(expires).execute(&mut **t).await?;
        (token,expires)
    };
    let site = endpoints::site()?;
    Ok(json!({"id":payment,"payUrl":format!("{site}/api/v1/epay/pay/{token}"),"expiresAt":expires,"serverTime":time}))
}

pub async fn resume(db: &Pool, uid: &str, oid: &str) -> Result<V> {
    if !valid_id(oid) {return Err(missing());}
    let mut t=db.begin().await?;
    let r=q("SELECT amount,created,paid_at,COALESCE((SELECT channel FROM recharge_details WHERE payment_id=epay_orders.id),'alipay') FROM epay_orders WHERE uid=? AND id=? AND pid=? AND request_key NOT LIKE 'sale:%' FOR UPDATE")
        .bind(uid).bind(oid).bind(config()?.pid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    if r.get::<Option<i64>,_>(2).is_some(){return Err(conflict());}
    let channel:String=r.get(3);
    recharge::require(db,&channel).await?;
    let mut out=link(&mut t,oid,r.get::<i64,_>(1)+WINDOW).await?;
    out["channel"]=json!(channel);
    out["amount"]=json!(r.get::<i64,_>(0));
    t.commit().await?;
    Ok(out)
}

async fn destination(db:&Pool, token:&str)->Result<String>{
    if token.len()!=32 || !token.bytes().all(|b|b.is_ascii_hexdigit()) {return Err(missing());}
    let c=config()?;
    let r=q("SELECT CONVERT(e.id USING utf8mb4),e.gateway_amount,e.created,l.expires,CONVERT(e.request_key USING utf8mb4),e.uid,e.amount,COALESCE((SELECT channel FROM recharge_details WHERE payment_id=e.id),'alipay')
        FROM payment_links l JOIN epay_orders e ON e.id=l.payment_id
        WHERE l.token=? AND e.pid=? AND e.paid_at IS NULL")
        .bind(token).bind(&c.pid).fetch_optional(db).await?.ok_or_else(expired)?;
    let key=r.get::<String,_>(4);
    let sale=key.starts_with("sale:");
    let until=if let Some(order)=key.strip_prefix("sale:"){
        scalar("SELECT expires FROM orders WHERE uid=? AND id=? AND state='支付宝待付' AND total=?")
            .bind(r.get::<String,_>(5)).bind(order).bind(r.get::<i64,_>(6))
            .fetch_optional(db).await?.ok_or_else(expired)?
    } else {r.get::<i64,_>(2)+WINDOW};
    let channel:String=r.get(7);
    if !sale {recharge::require(db,&channel).await?;}
    if now()>=until.min(r.get::<i64,_>(3)){return Err(expired());}
    submit_url(&c,&r.get::<String,_>(0),r.get(1),&format!("{} {}",branding::current().name,if sale {"云服务订单"}else{SUBJECT}),&channel)
}

// A QR scan on another device has no login cookie. Expose only the redirect,
// never the purchaser's identity or account data.
pub async fn pay(State(s):State<App>,axum::extract::Path(token):axum::extract::Path<String>)->Response{
    let mut res=match destination(&s.db,&token).await {
        Ok(url)=>axum::response::Redirect::to(&url).into_response(),
        Err(e) if e.downcast_ref::<Fault>().is_some_and(|x|x.0<500)=>(StatusCode::GONE,"支付链接已失效，请返回我的订单查看。 Payment link expired or closed.").into_response(),
        Err(_)=>(StatusCode::SERVICE_UNAVAILABLE,"支付暂不可用。 Payment unavailable.").into_response()
    };
    res.headers_mut().insert(header::CACHE_CONTROL,"no-store".parse().unwrap());
    res.headers_mut().insert(header::REFERRER_POLICY,"no-referrer".parse().unwrap());
    res
}

pub async fn history(db:&Pool,uid:&str)->Result<Vec<V>>{
    let rows=q("SELECT CONVERT(e.id USING utf8mb4) id,amount,created,paid_at AS paidAt,COALESCE(d.channel,'alipay') AS channel,COALESCE(d.review_state,'open') AS review FROM epay_orders e LEFT JOIN recharge_details d ON d.payment_id=e.id WHERE uid=? AND request_key NOT LIKE 'sale:%' ORDER BY created DESC,id DESC")
        .bind(uid).fetch_all(db).await?;
    let mut out=views::many(rows,"id channel review","amount created paidAt")?;
    for row in &mut out {
        row["expiresAt"]=json!(num(row,"created")+WINDOW);
    }
    Ok(out)
}

pub async fn create(db: &Pool, uid: &str, key: &str, v: &V) -> Result<V> {
    let mut input=v.clone();
    let method=input.as_object_mut().and_then(|o|o.remove("channel")).unwrap_or(json!("alipay"));
    let channel=method.as_str().ok_or_else(conflict)?;
    recharge::require(db,channel).await?;
    let amount = denomination(&input)?;
    let (pid,rate)=if channel=="offline"{("manual".to_owned(),0)}else{
        let c=config()?;
        let rate=applied_rate(db,&c).await?;
        (c.pid,rate)
    };
    let mut t = db.begin().await?;
    // Serialize creation per wallet before establishing a consistent read snapshot.
    q("SELECT uid FROM wallets WHERE uid=? FOR UPDATE")
        .bind(uid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    let prior = q("SELECT CONVERT(id USING utf8mb4) AS id,CONVERT(pid USING utf8mb4) AS pid,amount,created,paid_at,COALESCE((SELECT channel FROM recharge_details WHERE payment_id=epay_orders.id),'alipay') FROM epay_orders WHERE uid=? AND request_key=?")
        .bind(uid).bind(key).fetch_optional(&mut *t).await?;
    let (oid, created) = if let Some(r) = prior {
        if r.try_get::<String,_>("pid")? != pid || r.get::<String,_>(5)!=channel || r.try_get::<i64,_>("amount")? != amount
            || r.try_get::<Option<i64>,_>("paid_at")?.is_some()
        {
            return Err(conflict());
        }
        (r.try_get::<String,_>("id")?, r.try_get::<i64,_>("created")?)
    } else {
        let ts = now();
        let recent: i64 = scalar("SELECT COUNT(*) FROM epay_orders WHERE uid=? AND created>=?")
            .bind(uid).bind(ts - 60_000).fetch_one(&mut *t).await?;
        if recent >= 5 {
            return Err(fail(429, "RATE", "充值订单过多，请一分钟后再试"));
        }
        let oid = format!("RIDC{:028x}", rand::random::<u128>() >> 16);
        let fen = gateway_amount(amount, rate);
        q("INSERT INTO epay_orders(id,uid,request_key,pid,amount,gateway_amount,created) VALUES(?,?,?,?,?,?,?)")
            .bind(&oid).bind(uid).bind(key).bind(&pid).bind(amount).bind(fen).bind(ts)
            .execute(&mut *t).await?;
        q("INSERT INTO recharge_details(payment_id,channel) VALUES(?,?)").bind(&oid).bind(channel).execute(&mut *t).await?;
        (oid, ts)
    };
    if created+WINDOW<=now(){return Err(expired());}
    let mut out=if channel=="offline" {
        json!({"id":oid,"serverTime":now(),"expiresAt":created+WINDOW})
    }else{link(&mut t,&oid,created+WINDOW).await?};
    out["channel"]=json!(channel);
    out["amount"]=json!(amount);
    t.commit().await?;
    Ok(out)
}

// Use the canonical order key, even across tabs or a lost HTTP response.
pub async fn purchase(s: &App, uid: &str, oid: &str) -> Result<V> {
    let c = config()?;
    let rate=applied_rate(&s.db,&c).await?;
    let mut t = s.db.begin().await?;
    let state: String=scalar("SELECT state FROM orders WHERE uid=? AND id=? FOR UPDATE")
        .bind(uid).bind(oid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    if !matches!(state.as_str(),"待支付"|"支付宝待付") {return Err(conflict());}
    let amount=checkout::check(&mut t,uid,oid,&state).await?;
    let key=checkout::payment_key(oid);
    let payment=if state=="支付宝待付" {
        let r=q("SELECT CONVERT(id USING utf8mb4) AS id FROM epay_orders WHERE uid=? AND request_key=? AND pid=? AND amount=? AND paid_at IS NULL FOR UPDATE")
            .bind(uid).bind(&key).bind(&c.pid).bind(amount).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
        r.get::<String,_>("id")
    } else {
        let id=format!("RIDC{:028x}",rand::random::<u128>() >> 16);
        let fen=gateway_amount(amount,rate);
        q("INSERT INTO epay_orders(id,uid,request_key,pid,amount,gateway_amount,created) VALUES(?,?,?,?,?,?,?)")
            .bind(&id).bind(uid).bind(&key).bind(&c.pid).bind(amount).bind(fen).bind(now()).execute(&mut *t).await?;
        q("UPDATE orders SET state='支付宝待付' WHERE id=?").bind(oid).execute(&mut *t).await?;
        audit(&mut t,uid,"选择支付宝",oid,&id).await?;
        id
    };
    let until=scalar("SELECT expires FROM orders WHERE uid=? AND id=?").bind(uid).bind(oid).fetch_one(&mut *t).await?;
    let mut out=link(&mut t,&payment,until).await?;
    out["amount"]=json!(amount);
    out["orderId"]=json!(oid);
    t.commit().await?;
    Ok(out)
}

pub async fn status(db: &Pool, uid: &str, oid: &str) -> Result<V> {
    if !valid_id(oid) {
        return Err(missing());
    }
    let r = q("SELECT amount,paid_at FROM epay_orders WHERE id=? AND uid=?")
        .bind(oid).bind(uid).fetch_optional(db).await?.ok_or_else(missing)?;
    Ok(json!({"id":oid,"amount":r.try_get::<i64,_>("amount")?,"paid":r.try_get::<Option<i64>,_>("paid_at")?.is_some()}))
}

fn decode(raw: &[u8]) -> Option<Params> {
    if raw.is_empty() || raw.len() > 8192 {
        return None;
    }
    let pairs = serde_urlencoded::from_bytes::<Vec<(String,String)>>(raw).ok()?;
    let mut p = Params::new();
    for (k,v) in pairs {
        // V1 signs unescaped k=v pairs. Reject ambiguous separators and duplicate keys.
        if k.is_empty() || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || v.contains('&') || v.contains('\u{fffd}') || v.chars().any(char::is_control)
            || p.insert(k, v).is_some()
        {
            return None;
        }
    }
    Some(p)
}

struct Notice {
    channel: String,
    oid: String,
    trade: String,
    fen: i64,
}

fn verify(c: &Config, p: &Params) -> Option<Notice> {
    let oid = p.get("out_trade_no")?;
    let trade = p.get("trade_no")?;
    let signature = p.get("sign")?;
    let fen = decimal(p.get("money")?, 2)?;
    if !valid_id(oid) || trade.is_empty() || trade.len() > 96
        || !trade.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        || p.get("pid")? != &c.pid || !matches!(p.get("type")?.as_str(),"alipay"|"wxpay")
        || !matches!(p.get("trade_status")?.as_str(), "TRADE_SUCCESS" | "TRADE_FINISHED")
        || !p.get("sign_type")?.eq_ignore_ascii_case("MD5") || fen <= 0
        || signature.len() != 32 || !signature.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let expected = sign(p, &c.key);
    let diff = signature.bytes().zip(expected.bytes())
        .fold(0u8, |d,(a,b)| d | (a.to_ascii_lowercase() ^ b));
    (diff == 0).then(|| Notice { channel:if p["type"]=="wxpay"{"wechat"}else{"alipay"}.into(), oid: oid.clone(), trade: trade.clone(), fen })
}

fn needs_credit(n: &Notice, expected: i64, prior: Option<&str>) -> Result<bool> {
    if n.fen != expected || prior.is_some_and(|t| t != n.trade) {
        return Err(conflict());
    }
    Ok(prior.is_none())
}

async fn settle(db: &Pool, pid: &str, n: Notice) -> Result<()> {
    let mut t = db.begin().await?;
    let r = q("SELECT uid,amount,gateway_amount,CONVERT(request_key USING utf8mb4) AS request_key,CONVERT(trade_no USING utf8mb4) AS trade_no,COALESCE((SELECT channel FROM recharge_details WHERE payment_id=epay_orders.id),'alipay') FROM epay_orders WHERE id=? AND pid=? FOR UPDATE")
        .bind(&n.oid).bind(pid).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    if r.get::<String,_>(5)!=n.channel{return Err(conflict());}
    let prior = r.try_get::<Option<String>,_>("trade_no")?;
    if needs_credit(&n, r.try_get("gateway_amount")?, prior.as_deref())? {
        // A trade belonging to a different order fails the unique constraint before posting.
        let changed = q("UPDATE epay_orders SET trade_no=?,paid_at=? WHERE id=? AND trade_no IS NULL")
            .bind(&n.trade).bind(now()).bind(&n.oid).execute(&mut *t).await?;
        if changed.rows_affected() != 1 {
            return Err(conflict());
        }
        let uid = r.try_get::<String,_>("uid")?;
        let amount = r.try_get::<i64,_>("amount")?;
        let key = r.try_get::<String,_>("request_key")?;
        let sale = key.strip_prefix("sale:");
        let mut reserve=false;
        if let Some(oid)=sale {
            match checkout::check(&mut t,&uid,oid,"支付宝待付").await {
                Ok(total) if total==amount => reserve=true,
                // A verified payment must still reach the wallet after cancellation,
                // expiry or a stock change. Never fulfil a stale order.
                Err(e) if e.downcast_ref::<Fault>().is_some_and(|f| f.0==409) => {
                    let state:String=scalar("SELECT state FROM orders WHERE id=? AND uid=? FOR UPDATE")
                        .bind(oid).bind(&uid).fetch_one(&mut *t).await?;
                    if state=="支付宝待付" {sales::cancel(&mut t,&uid,oid,"已取消").await?;}
                    audit(&mut t,&uid,"订单失效，转入余额",oid,&n.oid).await?;
                }
                Err(e)=>return Err(e),
                _=>return Err(conflict()),
            }
        }
        let label=match sale {
            Some(oid) if reserve => format!("支付宝付款 {oid}"),
            Some(oid) => format!("订单失效，转入余额 {oid}"),
            None=>format!("账户充值 {}",n.oid),
        };
        sales::post(&mut t,&uid,&format!("epay:{}", n.oid),None,
            if reserve {"支付宝付款"} else if n.channel=="wechat" {"微信充值"}else {"支付宝充值"},&label,amount,0).await?;
        if let Some(oid)=sale.filter(|_|reserve) {
            checkout::hold(&mut t,&uid,oid,amount,"支付宝付款").await?;
        }
    }
    t.commit().await?;
    Ok(())
}

pub async fn notify(State(s): State<App>, method: Method, uri: Uri, h: HeaderMap, body: Bytes) -> &'static str {
    let raw = match method {
        Method::GET if body.is_empty() => uri.query().unwrap_or_default().as_bytes(),
        Method::POST if uri.query().is_none() && header_value(&h, "content-type")
            .split(';').next().unwrap_or_default().trim().eq_ignore_ascii_case("application/x-www-form-urlencoded") => body.as_ref(),
        _ => return "fail",
    };
    let Some(p) = decode(raw) else { return "fail" };
    let Ok(c) = config() else { return "fail" };
    let Some(n) = verify(&c, &p) else { return "fail" };
    if auth::limit(&format!("epay-notify:{}", n.oid)).is_ok() && settle(&s.db, &c.pid, n).await.is_ok() {
        "success"
    } else {
        "fail"
    }
}

pub async fn returned(State(s): State<App>, uri: Uri) -> axum::response::Redirect {
    let oid = decode(uri.query().unwrap_or_default().as_bytes())
        .and_then(|mut p| p.remove("out_trade_no")).filter(|id| valid_id(id));
    if let Some(ref payment)=oid {
        // The return only navigates. A redirect never proves payment.
        if let Ok(Some(key))=scalar::<_,String>("SELECT CONVERT(request_key USING utf8mb4) FROM epay_orders WHERE id=?")
            .bind(payment).fetch_optional(&s.db).await {
            if let Some(order)=key.strip_prefix("sale:") {
                return axum::response::Redirect::to(&format!("/#/order/{order}/return"));
            }
        }
    }
    let path = oid.map(|id| format!("/#/finance/flows/{id}"))
        .unwrap_or_else(|| "/#/finance/flows".into());
    axum::response::Redirect::to(&path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER: &str = "RIDC0123456789abcdef0123456789ab";

    fn config_fixture() -> Config {
        parse_config(&json!({"enabled":true, "mode":"V1", "pid":"123", "v1Key":"test-only",
            "apiUrl":"https://example.invalid/pay/", "feeRatePercent":"5"})).unwrap()
    }

    fn callback() -> Params {
        let mut p = decode(format!("pid=123&type=alipay&out_trade_no={ORDER}&trade_no=T12&trade_status=TRADE_SUCCESS&money=23.81&sign_type=MD5").as_bytes()).unwrap();
        p.insert("sign".into(), sign(&p, "test-only"));
        p
    }

    #[test]
    fn v1_utf8_signature_and_page_submit() {
        let c = config_fixture();
        let p = decode("pid=123&name=云服务&money=23.81&empty=&sign=x&sign_type=MD5".as_bytes()).unwrap();
        assert_eq!(sign(&p, &c.key), "4002afc6c1a95f0e8743029d9c4ac5e9");
        let url = submit_url(&c, ORDER, 1001, SUBJECT,"alipay").unwrap();
        assert!(url.starts_with("https://example.invalid/pay/submit.php?"));
        assert!(!url.contains("test-only"));
        let p = decode(url.split_once('?').unwrap().1.as_bytes()).unwrap();
        assert_eq!(p["money"], "10.01");
        assert_eq!(p["sign"], sign(&p, &c.key));
        assert_eq!(p["notify_url"], "https://idc.example.invalid/api/v1/epay/notify");
        assert!(verify(&c, &p).is_none());
    }

    #[test]
    fn exact_fen_and_server_denominations() {
        assert_eq!(rate_text(0),"0");
        assert_eq!(rate_text(32_500),"3.25");
        assert_eq!(rate_text(50_000),"5");
        assert_eq!(rate_input(&json!({"feeRatePercent":"3.2512"})).unwrap(),32512);
        for value in ["-1","100","1.23456","NaN",""]{assert!(rate_input(&json!({"feeRatePercent":value})).is_err())}
        assert_eq!(gateway_amount(2500, 50_000), 2381);
        assert_eq!(gateway_amount(1001, 32_500), 969);
        assert_eq!(gateway_amount(3500, 0), 3500);
        assert_eq!(gateway_amount(100_000_000,50_000),95_238_095);
        assert_eq!(decimal("0.01", 2), Some(1));
        assert_eq!(decimal("2.5", 2), Some(250));
        assert_eq!(decimal("3.2512", 4), Some(32512));
        for s in ["", " 1", "1.", "-1", "+1", "1e2", ".2", "0.001", "1.2.3", "100000000"] {
            assert_eq!(decimal(s, 2), None);
        }
        assert_eq!(denomination(&json!({"plan":"a"})).unwrap(), 1000);
        for v in [json!({"plan":"z"}), json!({"amount":1}), json!({"plan":"a","uid":"U1"})] {
            assert!(denomination(&v).is_err());
        }
    }

    #[test]
    fn reject_ambiguous_or_forged_notifications() {
        for raw in ["money=1&%6doney=2", "name=a%26pid%3D123", "a%3Db=x", "pid=%FF"] {
            assert!(decode(raw.as_bytes()).is_none());
        }
        let c = config_fixture();
        let mut p = callback();
        assert!(verify(&c, &p).is_some());
        p.insert("money".into(), "99.99".into());
        assert!(verify(&c, &p).is_none());
        for (k,v) in [("pid","124"), ("type","other"), ("trade_status","WAIT_BUYER_PAY"),
            ("out_trade_no","DNS123"), ("trade_no",""), ("sign_type","RSA"), ("money","0.00")] {
            let mut p = callback();
            p.insert(k.into(), v.into());
            p.insert("sign".into(), sign(&p, &c.key));
            assert!(verify(&c, &p).is_none(), "{k}");
        }
        for k in callback().keys() {
            let mut p = callback();
            p.remove(k);
            assert!(verify(&c, &p).is_none(), "{k}");
        }
    }

    #[test]
    fn only_first_matching_notice_can_post() {
        let n = verify(&config_fixture(), &callback()).unwrap();
        assert!(needs_credit(&n, 2381, None).unwrap());
        assert!(!needs_credit(&n, 2381, Some("T12")).unwrap());
        assert!(needs_credit(&n, 2381, Some("T13")).is_err());
        assert!(needs_credit(&n, 2500, None).is_err());
        assert!(needs_credit(&n, 2500, Some("T12")).is_err());
    }
}
