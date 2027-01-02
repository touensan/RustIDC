//! 魔方财务前台。只返回白名单字段，原始响应可能包含服务器密码。
use super::provider::Provider;
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};

fn scalar(v: &Value) -> Result<String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        _ => bail!("SCHEMA 缺少标量"),
    }
}

fn id(v: &Value) -> Result<String> {
    let s = scalar(v)?;
    ensure!(
        !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u64>().is_ok(),
        "SCHEMA 无效数字 ID"
    );
    Ok(s)
}

fn required(input: &Value, key: &str) -> Result<String> {
    id(&input[key]).map_err(|_| anyhow::anyhow!("INPUT 缺少或无效的 {key}"))
}

pub(super) fn one(v: &Value) -> Result<&Value> {
    let row = match v.as_array().map(Vec::as_slice) {
        Some([row]) => row,
        None => v,
        _ => bail!("REVIEW 记录不唯一"),
    };
    ensure!(row.is_object(), "SCHEMA 缺少记录");
    Ok(row)
}

async fn read(p: &Provider, path: &str, fields: &[(String, String)]) -> Result<Value> {
    let mut reply = p
        .request("GET", path, fields)
        .await
        .map_err(|_| anyhow::anyhow!("READ 上游查询失败，保留原状态"))?;
    match scalar(&reply["status"])?.as_str() {
        "200" => (),
        "401" | "403" => bail!("AUTH 上游鉴权或权限异常"),
        "429" | "500" | "502" | "503" | "504" => bail!("READ 上游暂不可用"),
        _ => bail!("REVIEW 上游业务结果未确认"),
    }
    ensure!(reply["data"].is_object(), "SCHEMA 缺少 data");
    Ok(reply["data"].take())
}

fn cents(v: &Value) -> Result<i64> {
    let s = scalar(v)?;
    let (a, b) = s.split_once('.').unwrap_or((&s, ""));
    ensure!(
        !a.is_empty()
            && (!s.contains('.') || !b.is_empty())
            && b.len() <= 2
            && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()),
        "SCHEMA 金额格式错误"
    );
    format!("{a}{b:0<2}").parse().context("SCHEMA 金额越界")
}

fn invoice(data: &Value, expected: &str, input: &Value) -> Result<Value> {
    let row = one(&data["invoices"])?;
    ensure!(id(&row["id"])? == expected, "REVIEW 账单不匹配");
    let void=matches!(row["status"].as_str(),Some("Cancelled"|"Expired"));
    let paid = match row["status"].as_str() {
        _ if void && input["watch"]==true => false,
        Some("Paid") => true,
        Some("Unpaid") => false,
        _ => bail!("REVIEW 账单已取消、退款或状态未知"),
    };
    let mut out = json!({"invoiceId":expected, "paid":paid});
    if void {out["void"]=json!(true);}
    // 详情文档未保证返回币种。绝不以本地预期金额或币种填补。
    let mut confirmed = false;
    for currency in [&row["currency"], &data["currency"]] {
        if !currency.is_null() {
            ensure!(
                currency == "CNY" || currency["code"] == "CNY",
                "REVIEW 账单币种未确认"
            );
            confirmed = true;
        }
    }
    ensure!(confirmed || input["cost"].is_null(), "REVIEW 缺少账单币种");
    if confirmed {
        let cost = cents(&row["subtotal"])?;
        ensure!(
            input["cost"].is_null() || input["cost"].as_i64() == Some(cost),
            "REVIEW 账单金额不符"
        );
        out["cost"] = json!(cost);
    }
    Ok(out)
}

fn host_id(h: &Value) -> Result<String> {
    let value = if h["host_id"].is_null() {
        &h["id"]
    } else {
        &h["host_id"]
    };
    let host = id(value)?;
    if !h["id"].is_null() {
        ensure!(id(&h["id"])? == host, "REVIEW 主机标识冲突");
    }
    Ok(host)
}

fn instance(data: &Value, external: &str, input: &Value) -> Result<Value> {
    let h = one(&data["host_data"])?;
    if !h["id"].is_null() || !h["host_id"].is_null() {
        ensure!(host_id(h)? == external, "REVIEW 主机不匹配");
    }
    if !input["uid"].is_null() && !h["uid"].is_null() {
        ensure!(
            id(&h["uid"])? == required(input, "uid")?,
            "REVIEW 主机商户不符"
        );
    }
    let mut out = json!({"externalId":external,"capabilities":[]});
    for (key, field) in [("orderId", "ordernum"), ("pid", "productid")] {
        if !input[key].is_null() || !h[field].is_null() {
            let actual = id(&h[field])?;
            ensure!(
                input[key].is_null() || required(input, key)? == actual,
                "REVIEW 主机归属不符"
            );
            out[key] = json!(actual);
        }
    }
    if let Some(period) = h["billingcycle"].as_str() {
        out["period"] = json!(period);
    }
    out["status"] = json!(match h["domainstatus"].as_str() {
        Some("Pending") => "待开通",
        Some("Deleted") if input["id"].is_string() => "已删除",
        Some("Active") => "已激活",
        Some("Suspended") => "已暂停",
        Some("Terminated") => "已终止",
        Some("Cancelled") => "已取消",
        Some("Fraud") => "风控异常",
        Some("Completed") => "已完成",
        _ => bail!("SCHEMA 未知服务状态"),
    });
    if let Some(ip) = h["dedicatedip"]
        .as_str()
        .filter(|s| s.parse::<std::net::IpAddr>().is_ok())
    {
        out["ip"] = json!(ip);
    }
    if let Some(os) = h["os"].as_str().filter(|s| !s.is_empty() && s.len() <= 256) {
        out["image"] = json!(os);
    }
    if !h["nextduedate"].is_null() {
        let t = scalar(&h["nextduedate"])?;
        match t.parse::<i64>() {
            Ok(n @ 1_000_000_000..=9_999_999_999) => out["expires"] = json!(n * 1000),
            Ok(n @ 1_000_000_000_000..=9_999_999_999_999) => out["expires"] = json!(n),
            Ok(0) => (),
            _ => bail!("SCHEMA 到期时间单位或时区不明"),
        }
    }
    Ok(out)
}

pub(super) fn power_state(reply: &Value) -> &'static str {
    if !matches!(scalar(&reply["status"]).as_deref(), Ok("200")) {
        return "unknown";
    }
    match reply["data"]["status"].as_str() {
        Some("process") => "process",
        Some("on") => "on",
        Some("off") => "off",
        Some("waiting") => "waiting",
        Some("suspend") => "suspend",
        Some("wait_reboot") => "wait_reboot",
        Some("wait") => "wait",
        Some("cold_migrate") => "cold_migrate",
        Some("hot_migrate") => "hot_migrate",
        _ => "unknown",
    }
}

pub(crate) async fn write(s:&crate::App,p:&Provider,action:&str,input:&Value)->Result<Value>{
    match action {
        "create"=>place(s,p,input).await,
        "settle"=>settle(s,p,input).await,
        "renew"=>renew(s,p,input).await,
        "pay"=>pay(s,p,input).await,
        _=>bail!("unsupported supplier write"),
    }
}

pub async fn run(p: &Provider, action: &str, input: &Value) -> Result<Value> {
    match action {
        "lookup_create" => lookup_create(p, input).await,
        "invoice" => verified_bill(p, input).await,
        "renew_quote" => renewal_quote(p, input).await,
        "lookup" | "instance" => {
            if action == "lookup" && input["verifiedHost"] != true {
                ensure!(
                    !input["externalId"].is_null() && !input["orderId"].is_null(),
                    "REVIEW 无法按业务引用唯一查单，需上游主机和订单 ID"
                );
            }
            let host = required(input, "externalId")?;
            let data = read(p, "/host/product", &[("host_id".into(), host.clone())]).await?;
            let mut r = instance(&data, &host, input)?;
            ensure!(
                host_id(one(&data["host_data"])?)? == host,
                "REVIEW 实例归属缺失"
            );
            r["capabilities"] = json!(["sync"]);
            if action == "instance" && input["id"].is_string() {
                let state = if r["status"] == "已激活" {
                    let fields = [("id".into(), host.clone()), ("func".into(), "status".into())];
                    match p.request("POST", "/provision/default", &fields).await {
                        Ok(reply) => power_state(&reply),
                        Err(_) => "unknown",
                    }
                } else {
                    "unknown"
                };
                r["powerStatus"] = json!(state);
            }
            if action == "lookup" && renewal_quote(p, &r).await.is_ok() {
                r["capabilities"] = json!(["sync", "renew"]);
            }
            if login_fields(one(&data["host_data"])?).is_some() {
                r["capabilities"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!("access"));
            }
            Ok(r)
        }
        "start" | "stop" | "reboot" => bail!("UNSUPPORTED 未确认实例模块及操作权限"),
        _ => bail!("INPUT 未知上游动作"),
    }
}

// Only this operation returns the host login. Do not retain it in a snapshot or a receipt.
fn login_fields(h: &Value) -> Option<(&str, &str)> {
    let name = h["username"].as_str()?;
    let password = h["password"].as_str()?;
    if name.is_empty()
        || name.len() > 64
        || name.chars().any(char::is_control)
        || password.is_empty()
        || password.len() > 512
        || password.chars().any(char::is_control)
        || password.contains("***")
        || password.contains("•••")
    {
        return None;
    }
    Some((name, password))
}
#[cfg(not(feature = "lab"))]
pub async fn access(p: &Provider, input: &Value) -> Result<Value> {
    let host = required(input, "externalId")?;
    let data = read(p, "/host/product", &[("host_id".into(), host.clone())]).await?;
    let h = one(&data["host_data"])?;
    let checked = instance(&data, &host, input)?;
    ensure!(
        host_id(h)? == host
            && checked["status"] == "已激活"
            && checked["ip"].is_string()
            && checked["ip"] == input["ip"]
            && checked["pid"] == input["pid"]
            && checked["period"] == input["period"]
            && checked["expires"]
                .as_i64()
                .is_some_and(|x| x > crate::now())
            && checked["expires"] == input["expires"],
        "REVIEW 需先同步主机"
    );
    let (username, password) = login_fields(h).context("REVIEW 无可用的实例凭据")?;
    Ok(json!({"username":username,"password":password}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_create_matches_only_recent_exact_invoices() {
        let input = json!({"created":1800000000500_i64,"pid":"12","cost":990});
        let row = json!({"id":81,"status":"Paid","create_time":1800000001,"pid":12,"subtotal":"9.90"});
        let until = 1800000002000_i64;
        assert_eq!(recent_invoice(&row,&input,until).unwrap().as_deref(),Some("81"));
        for (k,v) in [("pid",json!(13)),("subtotal",json!("9.91")),("create_time",json!(1799999999)),("create_time",json!(1800000003))] {
            let mut wrong = row.clone();
            wrong[k]=v;
            assert!(recent_invoice(&wrong,&input,until).unwrap().is_none());
        }
        let item = json!({"invoiceId":"81","hostId":"42","paid":true,"status":"Paid"});
        assert_eq!(lookup_result(vec![],false)["ambiguous"],false);
        let single = lookup_result(vec![item.clone()],false);
        assert_eq!(single["found"],false);
        assert_eq!(single["candidates"][0]["hostId"],"42");
        let truncated = lookup_result(vec![item.clone()],true);
        assert_eq!(truncated["ambiguous"],true);
        assert_eq!(truncated["incomplete"],true);
        let multiple = lookup_result(vec![item,json!({"invoiceId":"82"})],false);
        assert_eq!(multiple["found"],false);
        assert_eq!(multiple["ambiguous"],true);
        assert_eq!(multiple["candidates"].as_array().unwrap().len(),2);
    }

    #[test]
    fn bill_evidence() {
        let mut data = json!({"invoices":[{"id":7,"status":"Unpaid","subtotal":"12.3"}]});
        assert_eq!(
            invoice(&data, "7", &json!({})).unwrap(),
            json!({"invoiceId":"7","paid":false})
        );
        let expected = json!({"cost":1230});
        assert!(invoice(&data, "7", &expected).is_err());
        data["currency"] = json!({"code":"CNY"});
        assert_eq!(invoice(&data, "7", &expected).unwrap()["cost"], 1230);
        assert!(invoice(&data, "8", &expected).is_err());
        assert!(invoice(&data, "7", &json!({"cost":123})).is_err());
        data["invoices"][0]["status"] = json!("Refunded");
        assert!(invoice(&data, "7", &expected).is_err());
        assert!(cents(&json!("0.001")).is_err());
    }

    #[test]
    fn separate_service_and_power() {
        for code in ["on", "off", "waiting", "process", "suspend", "wait_reboot", "wait", "cold_migrate", "hot_migrate"] {
            assert_eq!(power_state(&json!({"status":200,"data":{"status":code}})), code);
        }
        assert_eq!(power_state(&json!({"status":403,"data":{"status":"on"}})), "unknown");
        assert_eq!(power_state(&json!({"status":200,"data":{"status":"new"}})), "unknown");
        let removed = json!({"host_data":[{"domainstatus":"Deleted"}]});
        assert_eq!(instance(&removed, "42", &json!({"id":"I42"})).unwrap()["status"], "已删除");
        assert!(instance(&removed, "42", &json!({})).is_err());
    }

    #[test]
    fn host_evidence() {
        let data = json!({"host_data":[{"ordernum":"88","domainstatus":"Active",
            "nextduedate":"1800000000","password":"REDACT","username":"REDACT"}]});
        let out = instance(&data, "42", &json!({"orderId":"88"})).unwrap();
        assert_eq!(
            out,
            json!({"externalId":"42","orderId":"88","status":"已激活",
            "expires":1800000000000_i64,"capabilities":[]})
        );
        assert!(instance(&data, "42", &json!({"orderId":"89"})).is_err());
        assert!(one(&json!([{}, {}])).is_err());
        assert!(id(&json!("1/2")).is_err());
    }
}

// Merchant-side calls use only state written by the worker. Never forward a client path or body.
#[cfg(not(feature = "lab"))]
pub async fn merchant_id(p: &Provider) -> Result<String> {
    let page = read(p, "/cart/check_page", &[]).await?;
    ensure!(page["user_login"] == true, "REVIEW 商户登录失效");
    required(&page["user_info"], "id")
}

pub async fn preflight(p: &Provider, cost: i64) -> Result<Value> {
    let cart = read(p, "/cart/get_shop_data", &[]).await?;
    let page = read(p, "/cart/check_page", &[]).await?;
    ensure!(
        cart["currency"]["code"] == "CNY" && page["user_login"] == true,
        "REVIEW 商户登录或币种异常"
    );
    let rows = cart["cart_products"]
        .as_array()
        .context("REVIEW 购物车字段")?;
    let uid = required(&page["user_info"], "id")?;
    let balance = cents(&page["user_info"]["credit"])?;
    ensure!(balance >= cost, "BALANCE 上游可用余额不足");
    Ok(json!({"uid":uid,"empty":rows.is_empty(),"balance":balance}))
}
fn expected(i: &Value) -> Result<i64> {
    i["cost"]
        .as_i64()
        .filter(|n| *n > 0)
        .context("INPUT 无有效预算")
}
async fn send(p: &Provider, path: &str, fields: &[(String, String)]) -> Result<Value> {
    let mut r = p.request("POST", path, fields).await?;
    ensure!(scalar(&r["status"])? == "200", "REVIEW 上游未明确成功");
    Ok(r["data"].take())
}
async fn place(s:&crate::App,p: &Provider, i: &Value) -> Result<Value> {
    let c = &i["config"];
    let a = &i["choice"];
    ensure!(
        c["pid"] == i["pid"] && a["quantity"] == 1 && c["_private"]["currency"].is_string(),
        "INPUT 配置有误"
    );
    let mut fields = super::provider::quote_fields(c, a)?;
    let key = c["_private"]["osKey"]
        .as_str()
        .context("INPUT 镜像选择缺失")?;
    let os = c["options"]
        .as_array()
        .context("INPUT options")?
        .iter()
        .find(|x| x["key"] == key)
        .context("INPUT os")?;
    let label = os["values"]
        .as_array()
        .context("INPUT images")?
        .iter()
        .find(|x| x["id"] == a["options"][key])
        .and_then(|x| x["label"].as_str())
        .context("INPUT 镜像缺失")?;
    fields.extend([
        ("checkout".into(), "1".into()),
        ("os[id]".into(), label.into()),
    ]);
    crate::gate::check_stop(s,&s.merchant).await?;
    let data = send(p, "/cart/add_to_shop", &fields).await?;
    ensure!(scalar(&data["i"])? == "0", "REVIEW 非独立购物车位置");
    Ok(json!({"position":"0"}))
}
fn check_cart(cart: &Value, i: &Value) -> Result<()> {
    ensure!(
        i["position"] == "0" && cart["currency"]["code"] == "CNY",
        "REVIEW 非独立人民币结算"
    );
    let [r] = cart["cart_products"]
        .as_array()
        .context("SCHEMA 购物车")?
        .as_slice()
    else {
        bail!("REVIEW 购物车数量冲突")
    };
    ensure!(
        id(&r["productid"])? == required(i, "pid")?
            && r["billingcycle"] == i["period"]
            && scalar(&r["qty"])? == "1"
            && cents(&r["pricing"])? + cents(&r["setup_pricing"])? == expected(i)?,
        "REVIEW 金额或商品已变化"
    );
    let opts = i["choice"]["options"]
        .as_object()
        .context("INPUT 选项缺失")?;
    let actual = r["configoptions"]
        .as_object()
        .context("REVIEW 上游未返回可核对选项")?;
    ensure!(
        !opts.is_empty() && opts.len() == actual.len(),
        "REVIEW 配置项缺失"
    );
    for (k, v) in opts {
        ensure!(scalar(&actual[k])? == scalar(v)?, "REVIEW 配置项变化");
    }
    Ok(())
}
// V3.7.4 的列表省略选项，编辑页按购物车位置返回已选值，字段名确为 billingcyle。
fn bind_selection(cart: &mut Value, page: &Value, i: &Value) -> Result<()> {
    let row = &mut cart["cart_products"][0];
    ensure!(
        scalar(&page["status"])? == "200"
            && id(&page["product"]["id"])? == required(i, "pid")?
            && page["billingcyle"] == i["period"]
            && scalar(&page["qty"])? == "1"
            && page["custom_fields_value"]
                .as_array()
                .is_some_and(Vec::is_empty)
            && row["configoptions"].is_null(),
        "REVIEW 编辑页未确认所选商品"
    );
    row["configoptions"] = page["config_options"].clone();
    check_cart(cart, i)
}
async fn settle(s:&crate::App,p: &Provider, i: &Value) -> Result<Value> {
    let mut cart = read(p, "/cart/get_shop_data", &[]).await?;
    if cart["cart_products"][0].get("configoptions").is_none() {
        ensure!(
            i["position"] == "0"
                && cart["cart_products"]
                    .as_array()
                    .is_some_and(|a| a.len() == 1 && a[0].is_object()),
            "REVIEW 购物车位置不唯一"
        );
        let selection = p
            .request(
                "GET",
                "/cart/edit_to_shop_page",
                &[("i".into(), "0".into())],
            )
            .await?;
        bind_selection(&mut cart, &selection, i)?;
    } else {
        check_cart(&cart, i)?;
    }
    let page = read(p, "/cart/check_page", &[("pos[]".into(), "0".into())]).await?;
    let cost = expected(i)?;
    check_terms(&[&page],i)?;
    ensure!(
        page["user_login"] == true
            && required(&page["user_info"], "id")? == required(i, "uid")?
            && cents(&page["total_price"])? == cost
            && cents(&page["user_info"]["credit"])? >= cost,
        "REVIEW 结算校验不通过"
    );
    crate::gate::check_stop(s,&s.merchant).await?;
    let d = send(
        p,
        "/cart/settle",
        &[
            ("pos[]".into(), "0".into()),
            ("checkout".into(), "1".into()),
        ],
    )
    .await?;
    Ok(json!({"invoiceId":required(&d,"invoiceid")?,"cost":cost}))
}
// Some 3.7.4 invoices only identify the cycle through their unique host.
// An explicit cycle or currency anywhere on the bill must never contradict it.
fn check_terms(rows:&[&Value],i:&Value)->Result<()> {
    for row in rows {
        for key in ["billingcycle","billingcyle","period"] {
            if let Some(value)=row.get(key) {
                ensure!(value.is_string() && *value==i["period"],"REVIEW 账单周期不符");
            }
        }
        if let Some(c)=row.get("currency").filter(|c|!c.is_null()) {
            ensure!(c=="CNY" || c["code"]=="CNY","REVIEW 币种不符");
        }
    }
    Ok(())
}
fn bill_host(data: &Value, i: &Value) -> Result<String> {
    let row = one(&data["invoices"])?;
    ensure!(
        required(row, "uid")? == required(i, "uid")?,
        "REVIEW 商户不匹配"
    );
    // V3.7.4 按主机 ID 分组，必须唯一且与账单明细的 rel_id 相符。
    let group = data["host"]
        .as_object()
        .filter(|obj| !obj.contains_key("num"));
    let item = if let Some(groups) = group {
        ensure!(groups.len() == 1, "REVIEW 账单主机不唯一");
        let (key, rows) = groups.iter().next().context("REVIEW 空明细")?;
        let item = one(rows)?;
        ensure!(
            required(item, "rel_id")? == *key && item["type"] == bill_kind(i),
            "REVIEW 明细归属不符"
        );
        item
    } else {
        one(&data["host"])?
    };
    check_terms(&[data,row,item],i)?;
    ensure!(
        cents(&item["amount"])? == expected(i)?,
        "REVIEW 账单项目不匹配"
    );
    let host = match &item["num"] {
        Value::Null if group.is_some() => required(item, "rel_id")?,
        Value::Array(a) if a.len() == 1 => id(&a[0])?,
        n => id(n)?,
    };
    if !i["externalId"].is_null() {
        ensure!(host == required(i, "externalId")?, "REVIEW 关联产品不符");
    }
    Ok(host)
}
fn bill_kind(i: &Value) -> &'static str {
    if i["before"].is_number() {
        "renew"
    } else {
        "host"
    }
}

// 账单主表不含币种时，用同编号的消费详情交叉核实。绝不以本地币种补缺。
fn confirm_detail(data: &mut Value, details: &Value, host: &str, i: &Value) -> Result<()> {
    let row = one(&data["invoices"])?;
    let detail = one(&details["detail"])?;
    let item = one(&details["invoice_items"])?;
    let amount = expected(i)?;
    check_terms(&[details,detail,item],i)?;
    let (due, credit) = match row["status"].as_str() {
        Some("Cancelled"|"Expired") if i["watch"]==true => (0,0),
        Some("Paid") => (0, amount),
        Some("Unpaid") => (amount, 0),
        _ => bail!("REVIEW 账单状态不明确"),
    };
    ensure!(
        details["currency"]["code"] == "CNY"
            && required(detail, "id")? == required(row, "id")?
            && detail["status"] == row["status"]
            && cents(&detail["subtotal"])? == amount
            && cents(&detail["total"])? == due
            && cents(&detail["credit"])? == credit
            && cents(&row["credit"])? == credit
            && scalar(&detail["use_credit_limit"])? == "0"
            && required(item, "rel_id")? == host
            && item["type"] == bill_kind(i)
            && cents(&item["amount"])? == amount,
        "REVIEW 账单明细未匹配"
    );
    data["currency"] = details["currency"].clone();
    Ok(())
}
fn recent_invoice(row: &Value, input: &Value, until: i64) -> Result<Option<String>> {
    let start = input["created"].as_i64().filter(|n| *n > 0 && *n <= until)
        .context("REVIEW 缺少采购时间")?;
    let timestamp = ["create_time", "created", "date", "createtime"].iter()
        .find_map(|k| row.get(*k)).context("REVIEW 缺少账单时间")?;
    let time = scalar(timestamp)?.parse::<i64>()?;
    let in_window = match time {
        1_000_000_000..=9_999_999_999 => (start / 1000..=until / 1000).contains(&time),
        1_000_000_000_000..=9_999_999_999_999 => (start..=until).contains(&time),
        _ => bail!("REVIEW 账单时间单位不明"),
    };
    if !in_window || !matches!(row["status"].as_str(), Some("Paid" | "Unpaid")) {
        return Ok(None);
    }
    if let Some(amount) = row.get("subtotal").or_else(|| row.get("amount")) {
        if cents(amount)? != expected(input)? { return Ok(None); }
    }
    if let Some(pid) = row.get("productid").or_else(|| row.get("pid")) {
        if id(pid)? != required(input, "pid")? { return Ok(None); }
    }
    Ok(Some(required(row, "id")?))
}

fn lookup_result(candidates: Vec<Value>, incomplete: bool) -> Value {
    json!({"found":false,"ambiguous":incomplete || candidates.len()>1,
        "incomplete":incomplete,"candidates":candidates})
}

// GET only. Never infer uniqueness from an incomplete page or failed detail read.
async fn lookup_create(p: &Provider, input: &Value) -> Result<Value> {
    let until = crate::now();
    let mut candidates = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut expected_total = None;
    for page in 1..=10 {
        let data = read(p, "/invoices", &[("page".into(),page.to_string()),("limit".into(),"100".into())]).await?;
        let rows = ["invoices","list","rows"].iter().find_map(|k| data[*k].as_array())
            .context("REVIEW 缺少账单列表")?;
        let total = data.get("count").or_else(||data.get("total"))
            .map(|v| scalar(v)?.parse::<usize>().context("REVIEW 账单数量无效")).transpose()?;
        for row in rows {
            if !seen.insert(required(row,"id")?) { return Ok(lookup_result(candidates,true)); }
            let Some(bill) = recent_invoice(row,input,until)? else { continue };
            let mut request = input.clone();
            request["invoiceId"] = json!(bill);
            if let Some(mut item) = check_bill(p,&request,true).await? {
                item["hostId"] = item["externalId"].clone();
                item["status"] = json!(if item["paid"] == true {"Paid"} else {"Unpaid"});
                candidates.push(item);
            }
        }
        if total.is_none() || (expected_total.is_some() && total != expected_total) {
            return Ok(lookup_result(candidates, page > 1 || rows.len() >= 100));
        }
        expected_total = total;
        if total == Some(seen.len()) { return Ok(lookup_result(candidates,false)); }
        if rows.is_empty() || total < Some(seen.len()) { break; }
    }
    Ok(lookup_result(candidates,true))
}

async fn verified_bill(p: &Provider, i: &Value) -> Result<Value> {
    check_bill(p,i,false).await?.context("REVIEW 账单关联主机不符")
}

async fn check_bill(p: &Provider, i: &Value, searching: bool) -> Result<Option<Value>> {
    let bill = required(i, "invoiceId")?;
    let mut data = read(p, &format!("/invoices/{bill}"), &[]).await?;
    if searching && cents(&one(&data["invoices"])?["subtotal"])? != expected(i)? {
        return Ok(None);
    }
    let host = bill_host(&data, i)?;
    if i["watch"]==true || (data["currency"].is_null() && one(&data["invoices"])?["currency"].is_null()) {
        let detail = read(p, "/get_invoices_detail", &[("id".into(), bill.clone())]).await?;
        confirm_detail(&mut data, &detail, &host, i)?;
    }
    let mut out = invoice(&data, &bill, i)?;
    let h = read(p, "/host/product", &[("host_id".into(), host.clone())]).await?;
    let product = one(&h["host_data"])?;
    if i["watch"]==true && out["paid"]==false {
        ensure!(required(product,"uid")?==required(i,"uid")?,"REVIEW 主机商户缺失");
        out["unpaidVerified"]=json!(true);
    }
    if searching && required(product,"productid")? != required(i,"pid")? {
        return Ok(None);
    }
    ensure!(
        host_id(product)? == host
            && required(product, "productid")? == required(i, "pid")?
            && (product["uid"].is_null() || required(product, "uid")? == required(i, "uid")?),
        "REVIEW 账单关联主机不符"
    );
    ensure!(
        product["billingcycle"] == i["period"] || i["before"].is_number(),
        "REVIEW 周期不符"
    );
    out["externalId"] = json!(host);
    out["verifiedHost"] = json!(true);
    if !product["ordernum"].is_null() {
        out["orderId"] = json!(id(&product["ordernum"])?);
    }
    Ok(Some(out))
}
async fn pay(s:&crate::App,p: &Provider, i: &Value) -> Result<Value> {
    let b = required(i, "invoiceId")?;
    let page = send(p, "/invoice_page", &[("invoiceid".into(), b.clone())]).await?;
    let amount = expected(i)?;
    check_terms(&[&page,one(&page["item_data"])?],i)?;
    ensure!(
        i["verifiedHost"] == true
            && cents(&page["invoice_credit"])? == 0
            && cents(&page["invoice_total"])? == amount
            && cents(&page["invoice_subtotal"])? == amount
            && cents(&page["user_credit"])? >= amount
            && cents(&one(&page["item_data"])?["amount"])? == amount,
        "REVIEW 付款校验不通过"
    );
    crate::gate::check_stop(s,&s.merchant).await?;
    let reply = p
        .request(
            "POST",
            "/apply_credit",
            &[
                ("invoiceid".into(), b),
                ("use_credit".into(), "1".into()),
                ("enough".into(), "1".into()),
            ],
        )
        .await?;
    // 1001 仅表示已受理。worker 总是重新查询账单并确认 Paid 后才继续交付。
    ensure!(
        matches!(scalar(&reply["status"])?.as_str(), "200" | "1001"),
        "REVIEW 付款结果待确认"
    );
    Ok(json!({}))
}
async fn renewal_quote(p: &Provider, i: &Value) -> Result<Value> {
    let host = required(i, "externalId")?;
    let d = read(p, "/host/renewpage", &[("hostid".into(), host.clone())]).await?;
    renewal_page(p,i,host,d).await
}
// Only an absent endpoint permits a catalogue fallback. A mismatched reply fails closed.
pub async fn manual_renewal(p:&Provider,i:&Value)->Result<Option<i64>>{
    let host=required(i,"externalId")?;
    let reply=p.request("GET","/host/renewpage",&[("hostid".into(),host.clone())]).await?;
    if scalar(&reply["status"])?=="404"{return Ok(None)}
    ensure!(scalar(&reply["status"])?=="200","REVIEW 续费不可用");
    let d=&reply["data"];
    let h=one(&d["host"])?;
    for (field,key) in [("productid","pid"),("uid","uid")]{
        if !h[field].is_null(){ensure!(required(h,field)?==required(i,key)?,"REVIEW 续费身份不符")}
    }
    if !h["nextduedate"].is_null(){
        ensure!(scalar(&h["nextduedate"])?.parse::<i64>()?.checked_mul(1000)==i["before"].as_i64(),"REVIEW 原到期不符")
    }
    let quote=renewal_page(p,i,host,d.clone()).await?;
    Ok(Some(quote["cost"].as_i64().context("REVIEW 续费价格无效")?))
}
async fn renewal_page(p:&Provider,i:&Value,host:String,d:Value)->Result<Value>{
    ensure!(d["currency"]["code"] == "CNY", "REVIEW 续费币种不明");
    let subject = one(&d["host"])?;
    let period = i["period"].as_str().context("INPUT 周期缺失")?;
    let cycle = d["cycle"]
        .as_array()
        .context("REVIEW 续费结构不明")?
        .iter()
        .filter(|c| c["billingcycle"] == period)
        .collect::<Vec<_>>();
    let [row] = cycle.as_slice() else {
        bail!("REVIEW 续费周期不明确")
    };
    let price = cents(&row["price"])?;
    ensure!(price > 0, "REVIEW 续费价格无效");
    let code = if !row["id"].is_null() {
        ensure!(host_id(subject)? == host, "REVIEW 续费主机不符");
        required(row, "id")?
    } else {
        // 3.7.4 的 host.id 是关联账单号，周期参数使用 billingcycle。
        let bill = required(subject, "id")?;
        let detail = read(p, "/get_invoices_detail", &[("id".into(), bill)]).await?;
        check_renewal(subject, &detail, i, row, price)?;
        period.to_owned()
    };
    Ok(json!({"cost":price,"period":period,"cycle":code}))
}

fn check_renewal(
    subject: &Value,
    detail: &Value,
    i: &Value,
    row: &Value,
    price: i64,
) -> Result<()> {
    let item = one(&detail["invoice_items"])?;
    let expiry = scalar(&subject["nextduedate"])?
        .parse::<i64>()?
        .checked_mul(1000)
        .context("REVIEW 到期时间溢出")?;
    ensure!(
        detail["currency"]["code"] == "CNY"
            && required(&detail["detail"], "id")? == required(subject, "id")?
            && detail["detail"]["status"] == "Paid"
            && matches!(item["type"].as_str(), Some("host" | "renew"))
            && required(item, "rel_id")? == required(i, "externalId")?
            && required(subject, "productid")? == required(i, "pid")?
            && (i["uid"].is_null() || required(subject, "uid")? == required(i, "uid")?)
            && (i["before"].is_null() || i["before"].as_i64() == Some(expiry))
            && (i["expires"].is_null() || i["expires"].as_i64() == Some(expiry))
            && matches!(
                subject["domainstatus"].as_str(),
                Some("Active" | "Suspended")
            )
            && cents(&row["setup_fee"])? == 0
            && cents(&row["amount"])? == price
            && row["billingcycle"] == i["period"],
        "REVIEW 续费主机、到期时间或价格不符"
    );
    Ok(())
}
fn renewal_cycle(quote: &Value) -> Result<String> {
    let cycle = scalar(&quote["cycle"])?;
    if matches!(
        cycle.as_str(),
        "monthly" | "quarterly" | "semiannually" | "annually" | "biennially" | "triennially"
    ) {
        ensure!(quote["period"] == cycle, "REVIEW 续费周期不符");
        Ok(cycle)
    } else {
        id(&quote["cycle"])
    }
}
async fn renew(s:&crate::App,p: &Provider, i: &Value) -> Result<Value> {
    let quote = renewal_quote(p, i).await?;
    ensure!(expected(&quote)? == expected(i)?, "REVIEW 续费价已变");
    crate::gate::check_stop(s,&s.merchant).await?;
    let out = send(
        p,
        "/host/renew",
        &[
            ("hostid".into(), required(i, "externalId")?),
            ("billingcycles".into(), renewal_cycle(&quote)?),
        ],
    )
    .await?;
    Ok(json!({"invoiceId":required(&out,"invoiceid")?,"cost":expected(i)?}))
}
#[cfg(test)]
mod checkout_tests {
    use super::*;
    #[test]
    fn cycle_is_selected_token_or_numeric_id() {
        let mut q = json!({"period":"monthly","cycle":"monthly"});
        assert_eq!(renewal_cycle(&q).unwrap(), "monthly");
        q["cycle"] = json!(17);
        assert_eq!(renewal_cycle(&q).unwrap(), "17");
        for token in ["annually", "monthly&other=1", "", "0"] {
            q["cycle"] = json!(token);
            assert!(renewal_cycle(&q).is_err());
        }
    }
    #[test]
    fn mf374_selected_cart() {
        let cart = json!({"currency":{"code":"CNY"},"cart_products":[{"productid":"12","qty":1,"billingcycle":"monthly","pricing":"9.90","setup_pricing":"0.00"}]});
        let i = json!({"position":"0","pid":"12","period":"monthly","cost":990,"choice":{"options":{"9":"11"}}});
        let mut page = json!({"status":200,"product":{"id":12},"qty":1,"billingcyle":"monthly","custom_fields_value":[],"config_options":{"9":"11"}});
        bind_selection(&mut cart.clone(), &page, &i).unwrap();
        page["config_options"]["9"] = json!("12");
        assert!(bind_selection(&mut cart.clone(), &page, &i).is_err());
        page["config_options"]["9"] = json!("11");
        page["product"]["id"] = json!(13);
        assert!(bind_selection(&mut cart.clone(), &page, &i).is_err());
    }

    #[test]
    fn mf374_cross_check_receipts() {
        let i = json!({"uid": "1","cost":990,"externalId":"42","pid":"12","before":1800000000000_i64,"period":"monthly"});
        let b = json!({"invoices":{"id":81,"uid":1,"status":"Paid","subtotal":"9.90","credit":"9.90"},"host":{"42":[{"rel_id":42,"type":"renew","amount":"9.90"}]}});
        let mut d = json!({"currency":{"code":"CNY"},"detail":{"id":81,"status":"Paid","subtotal":"9.90","total":"0","credit":"9.90","use_credit_limit":0},"invoice_items":[{"type":"renew","rel_id":42,"amount":"9.90"}]});
        let h = bill_host(&b, &i).unwrap();
        let mut merged = b.clone();
        confirm_detail(&mut merged, &d, &h, &i).unwrap();
        assert_eq!(invoice(&merged, "81", &i).unwrap()["paid"], true);
        let subject = json!({"id":81,"uid":1,"productid":12,"nextduedate":1800000000,"domainstatus":"Active"});
        let period = json!({"billingcycle":"monthly","amount":"9.90","setup_fee":"0.00"});
        check_renewal(&subject, &d, &i, &period, 990).unwrap();
        for (path, wrong) in [
            ("/detail/id", json!(82)),
            ("/invoice_items/0/rel_id", json!(43)),
            ("/currency/code", json!("USD")),
        ] {
            let mut bad = d.clone();
            *bad.pointer_mut(path).unwrap() = wrong;
            assert!(confirm_detail(&mut b.clone(), &bad, &h, &i).is_err());
            assert!(check_renewal(&subject, &bad, &i, &period, 990).is_err());
        }
        d["detail"]["credit"] = json!("9.89");
        assert!(confirm_detail(&mut b.clone(), &d, &h, &i).is_err());
        assert!(host_id(&json!({"host_id":42,"id":43})).is_err());
        assert_eq!(host_id(&json!({"host_id":42})).unwrap(), "42");
    }

    #[test]
    fn no_cart_mix() {
        let mut i = json!({"position":"0","pid":"12","period":"monthly","cost":990,"choice":{"options":{"9":"11"}}});
        let mut c = json!({"currency":{"code":"CNY"},"cart_products":[{"productid":"12","qty":"1","billingcycle":"monthly","pricing":"9.90","setup_pricing":"0","configoptions":{"9":11}}]});
        check_cart(&c, &i).unwrap();
        for (path,value) in [("/currency/code",json!("USD")),("/cart_products/0/billingcycle",json!("quarterly")),
            ("/cart_products/0/pricing",json!("9.89")),("/cart_products/0/pricing",json!("9.91")),("/cart_products",json!([]))] {
            let mut bad=c.clone();
            *bad.pointer_mut(path).unwrap()=value;
            assert!(check_cart(&bad,&i).is_err());
        }
        i["cost"] = json!(980);
        assert!(check_cart(&c, &i).is_err());
        i["cost"] = json!(990);
        i["choice"]["options"]["9"] = json!("10");
        assert!(check_cart(&c, &i).is_err());
        i["choice"]["options"]["9"] = json!("11");
        let extra = c["cart_products"][0].clone();
        c["cart_products"].as_array_mut().unwrap().push(extra);
        assert!(check_cart(&c, &i).is_err());
    }
    #[test]
    fn owner_binding() {
        let b = json!({"invoices":[{"uid":32}],"host":[{"amount":"9.90","num":[88]}]});
        let mut i = json!({"uid":"32","cost":990,"externalId":"88"});
        assert_eq!(bill_host(&b, &i).unwrap(), "88");
        i["uid"] = json!("33");
        assert!(bill_host(&b, &i).is_err());
        i["uid"] = json!("32");
        i["externalId"] = json!("89");
        assert!(bill_host(&b, &i).is_err());
    }
}

#[test]
fn same_price_wrong_invoice_cycle() {
    let i=json!({"cost":990,"uid":"32","period":"monthly"});
    let mut b=json!({"invoices":[{"uid":32}],"host":[{"amount":"9.90","num":[88],"billingcycle":"quarterly"}]});
    assert!(bill_host(&b,&i).is_err());
    b["host"][0]["billingcycle"]=json!("monthly");
    assert_eq!(bill_host(&b,&i).unwrap(),"88");
    b["host"][0]["amount"]=json!("9.91");
    assert!(bill_host(&b,&i).is_err());
}

#[test]
fn cancelled_is_never_payable(){
    let mut i=json!({"uid":"1","cost":990,"period":"monthly"});
    let mut data=json!({"invoices":{"id":81,"uid":1,"status":"Cancelled","subtotal":"9.90","credit":"0"}});
    let mut details=json!({"currency":{"code":"CNY"},"detail":{"id":81,"status":"Cancelled","subtotal":"9.90","total":"0","credit":"0","use_credit_limit":0},"invoice_items":[{"type":"host","rel_id":42,"amount":"9.90","billingcycle":"monthly"}]});
    assert!(invoice(&data,"81",&i).is_err());
    i["watch"]=json!(true);
    confirm_detail(&mut data,&details,"42",&i).unwrap();
    assert_eq!(invoice(&data,"81",&i).unwrap()["void"],true);
    details["detail"]["credit"]=json!("0.01");
    assert!(confirm_detail(&mut data,&details,"42",&i).is_err());
}
