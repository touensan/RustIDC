//! 魔方财务商户连接。不得记录上游响应、凭据和请求参数。
use anyhow::{anyhow, ensure, Context, Result};
use regex::Regex;
use reqwest::{redirect::Policy, Client, Response};
use serde_json::{json, Value};
use std::{collections::HashSet, time::Duration};
use tokio::sync::Mutex;

const TOTAL: &str = "/cart/get_total";

pub struct Provider {
    origin: String,
    readonly: bool,
    client: Client,
    username: String,
    key: String,
    token: Mutex<Option<String>>,
}

fn integer(v: &Value) -> Result<i64> {
    v.as_i64()
        .or_else(|| v.as_str()?.parse().ok())
        .context("上游整数无效")
}

fn id(v: &Value) -> Result<String> {
    let n = integer(v)?;
    ensure!(n > 0, "上游 ID 无效");
    Ok(n.to_string())
}

fn list(v: &Value) -> Result<&[Value]> {
    v.as_array().map(Vec::as_slice).context("上游列表无效")
}

fn string(v: &Value) -> Result<&str> {
    v.as_str()
        .filter(|s| !s.trim().is_empty())
        .context("字段缺失")
}

// Parse decimal yuan without rounding a floating point product.
fn cents(v: &Value) -> Result<i64> {
    let raw = v.to_string();
    let s = v.as_str().unwrap_or(&raw);
    let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
    ensure!(
        !whole.is_empty()
            && frac.len() <= 2
            && !s.ends_with('.')
            && whole
                .bytes()
                .chain(frac.bytes())
                .all(|b| b.is_ascii_digit()),
        "金额无效"
    );
    let digits = format!("{whole}{frac:0<2}");
    Ok(digits.parse()?)
}

fn success(v: &Value) -> Result<()> {
    let code = integer(&v["status"])?;
    ensure!(code == 200, "上游业务错误 {code}");
    Ok(())
}

async fn decode(mut response: Response, limited:bool) -> Result<Value> {
    let status = response.status();
    ensure!(status.is_success(), "上游 HTTP {status}");
    if limited {
        let mut bytes=Vec::new();
        while let Some(chunk)=response.chunk().await? {
            ensure!(bytes.len()+chunk.len()<=2_097_152,"响应过大");
            bytes.extend_from_slice(&chunk);
        }
        return Ok(serde_json::from_slice(&bytes)?)
    }
    response
        .json()
        .await
        .map_err(|_| anyhow!("上游响应格式错误"))
}

impl Provider {
    pub fn new(username: String, key: String, base: &str, socket: Option<std::path::PathBuf>) -> Result<Self> {
        ensure!(
            !username.trim().is_empty() && !key.trim().is_empty(),
            "缺少上游凭据"
        );
        // The private connector has no DNS or TCP fallback. The socket is inside
        // the service's private state directory and forwarded through SSH.
        let builder = Client::builder();
        let (origin, builder) = match socket {
            Some(path) => {
                let url = reqwest::Url::parse(base)?;
                let origin = url.origin().ascii_serialization();
                ensure!(url.scheme()=="http" && base.trim_end_matches('/')==origin, "invalid socket origin");
                (origin, builder.unix_socket(path))
            }
            None => (crate::endpoints::origin(base)?, builder.https_only(true)),
        };
        Ok(Self {
            origin, readonly:false,
            client: builder
                .no_proxy()
                .redirect(Policy::none())
                .timeout(Duration::from_secs(25))
                .build()?,
            username,
            key,
            token: Mutex::new(None),
        })
    }

    pub(crate) fn connection(origin:String,client:Client,username:String,key:String)->Self {
        Self{origin,client,username,key,readonly:true,token:Mutex::new(None)}
    }
    async fn login(&self) -> Result<String> {
        let mut token = self.token.lock().await;
        if let Some(jwt) = token.as_ref() {
            return Ok(jwt.clone());
        }
        let response = self
            .client
            .post(format!("{}/zjmf_api_login", self.origin))
            .form(&[
                ("username", self.username.trim()),
                ("password", self.key.trim()),
            ])
            .send()
            .await
            .map_err(|_| anyhow!("上游认证连接失败"))?;
        let body = decode(response,self.readonly).await?;
        success(&body)?;
        let jwt = string(&body["jwt"])?.to_owned();
        *token = Some(jwt.clone());
        Ok(jwt)
    }

    /// Server-defined paths only. Caller checks the business status before use.
    pub async fn request(
        &self,
        method: &str,
        path: &str,
        fields: &[(String, String)],
    ) -> Result<Value> {
        ensure!(
            path.starts_with('/')
                && !path.starts_with("//")
                && !path.contains('\\')
                && !path.contains('#')
                && !path.chars().any(char::is_control),
            "上游路径无效"
        );
        let url = reqwest::Url::parse(&format!("{}{path}", self.origin))?;
        ensure!(
            url.origin().ascii_serialization() == self.origin && url.path() != "/zjmf_api_login",
            "上游地址无效"
        );
        ensure!(!self.readonly || matches!((method,path),
            ("GET","/cart/all"|"/cart/get_product_config"|"/cart/get_shop_data"|"/cart/check_page"|"/host/renewpage"|"/get_invoices_detail") |
            ("POST",TOTAL)), "仅允许只读查询");
        let safe = method == "GET" || (method == "POST" && path == TOTAL);
        for attempt in 0..2 {
            let req = match method {
                "GET" => self.client.get(url.clone()).query(fields),
                "POST" => self.client.post(url.clone()).form(fields),
                _ => return Err(anyhow!("上游请求方法无效")),
            };
            let jwt = self.login().await?;
            let response = req
                .bearer_auth(&jwt)
                .send()
                .await
                .map_err(|_| anyhow!("上游通信失败，请核对请求结果"))?;
            if self.readonly && path=="/host/renewpage" && response.status().as_u16()==404{
                return Ok(serde_json::json!({"status":404}))
            }
            let body = if response.status().as_u16() == 401 {
                None
            } else {
                Some(decode(response,self.readonly).await?)
            };
            if let Some(v) = body {
                if integer(&v["status"]).ok() != Some(401) {
                    return Ok(v);
                }
            }
            let mut cached = self.token.lock().await;
            if cached.as_ref() == Some(&jwt) {
                *cached = None;
            }
            ensure!(safe && attempt == 0, "上游认证失效");
        }
        Err(anyhow!("上游认证失败"))
    }

    pub async fn catalog(&self) -> Result<Value> {
        let body = self.request("GET", "/cart/all", &[]).await?;
        success(&body)?;
        let data = &body["data"];
        let reported = integer(&data["count"])?;
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        for group in list(&data["products"])? {
            for product in list(&group["products"])? {
                let pid = id(&product["id"])?;
                if seen.insert(pid.clone()) {
                    items.push(json!({"pid":pid,"name":string(&product["name"])?,
                        "group":string(&group["name"])?,"type":string(&product["type"])?}));
                }
            }
        }
        ensure!(reported > 0 && !items.is_empty(), "上游目录异常为空");
        Ok(json!({"items":items,"reported":reported}))
    }

    pub async fn config(&self, pid: &str) -> Result<Value> {
        ensure!(id(&json!(pid))? == pid, "商品编号无效");
        let body = self
            .request(
                "GET",
                "/cart/get_product_config",
                &[("pid".into(), pid.to_owned())],
            )
            .await?;
        success(&body)?;
        offer(pid, &body["data"])
    }

    pub async fn quote(&self, config: &Value, choice: &Value) -> Result<Value> {
        let fields = quote_fields(config, choice)?;
        let body = self.request("POST", TOTAL, &fields).await?;
        success(&body)?;
        check_total(config, choice, &body)
    }
}

fn stock(p: &Value) -> Result<Option<i64>> {
    match integer(&p["stock_control"])? {
        0 => Ok(None),
        1 => Ok(Some(integer(&p["qty"])?.max(0))),
        _ => Err(anyhow!("库存状态未知")),
    }
}

fn visible(v: &Value) -> Result<bool> {
    ensure!(
        integer(&v["linkage_pid"])? == 0
            && integer(&v["linkage_top_pid"])? == 0
            && integer(&v["linkage_level"])? == 0,
        "暂不支持联动选项"
    );
    Ok(integer(&v["hidden"])? == 0)
}

fn label(v: &Value) -> Result<String> {
    let raw = string(&v["option_name"])?;
    Ok(raw
        .split_once('|')
        .map_or(raw, |(_, s)| s)
        .replace('^', " "))
}

fn offer(pid: &str, data: &Value) -> Result<Value> {
    let p = &data["products"];
    ensure!(
        id(&p["id"])? == pid
            && p["type"] == "dcimcloud"
            && integer(&p["hidden"])? == 0
            && integer(&p["retired"])? == 0
            && integer(&p["prorata_billing"])? == 0,
        "商品不可用或计价模式未核实"
    );
    ensure!(
        list(&data["customfields"])?.is_empty() && list(&data["advanced"])?.is_empty(),
        "暂不支持自定义字段或高级配置"
    );
    let prices = list(&data["product_pricings"])?
        .iter()
        .find(|r| r["code"] == "CNY")
        .context("缺少人民币价格")?;
    ensure!(id(&prices["relid"])? == pid, "价格归属异常");
    let currency = id(&prices["currency"])?;
    let mut periods = Vec::new();
    for (code, months, title) in [
        ("monthly", 1, "月付"),
        ("quarterly", 3, "季付"),
        ("semiannually", 6, "半年付"),
        ("annually", 12, "年付"),
        ("biennially", 24, "两年付"),
        ("triennially", 36, "三年付"),
    ] {
        if let Ok(price) = cents(&prices[code]) {
            periods.push(json!({"code":code,"months":months,"label":title,"price":price}));
        }
    }
    ensure!(!periods.is_empty(), "无可用周期");
    let mut options = Vec::new();
    let mut keys = HashSet::new();
    let mut labels = HashSet::new();
    let mut region = String::new();
    let mut os_key = None;
    let mut specs = Vec::new();
    let links = list(&data["config_links"])?;
    let groups = list(&data["config_groups"])?;
    ensure!(links.len() == groups.len(), "配置组不完整");
    for group in groups {
        ensure!(links.contains(&group["id"]), "配置组关联异常");
        for opt in list(&group["options"])? {
            ensure!(visible(opt)?, "隐藏选项需要复核");
            let key = id(&opt["id"])?;
            let title = label(opt)?;
            ensure!(
                keys.insert(key.clone()) && labels.insert(title.clone()),
                "选项重复"
            );
            let kind = integer(&opt["option_type"])?;
            let subs = list(&opt["sub"])?;
            let mut values = Vec::new();
            for sub in subs {
                ensure!(id(&sub["config_id"])? == key, "子项归属错误");
                if visible(sub)? {
                    values.push(json!({"id":id(&sub["id"])?,"label":label(sub)?}));
                }
            }
            let first = values.first().context("没有可用子项")?;
            let entry = match kind {
                14 => {
                    let min = integer(&opt["qty_minimum"])?;
                    let max = integer(&opt["qty_maximum"])?;
                    let step = integer(&opt["qty_stage"])?;
                    ensure!(
                        subs.len() == 1
                            && min >= 0
                            && max >= min
                            && step > 0
                            && integer(&subs[0]["qty_minimum"])? == min
                            && integer(&subs[0]["qty_maximum"])? == max,
                        "数量范围未核实"
                    );
                    json!({"key":key,"label":title,"kind":"number","values":[],
                        "min":min,"max":max,"step":step,"default":min.to_string()})
                }
                5 | 6 | 8 | 10 | 12 | 13 => {
                    let display = string(&first["label"])?;
                    match string(&opt["option_name"])?.split('|').next() {
                        Some("area") => region = display.to_owned(),
                        Some("cpu" | "memory" | "system_disk_size" | "bw") => {
                            specs.push(format!("{title} {display}"))
                        }
                        _ => {}
                    }
                    if kind == 5 {
                        os_key = Some(key.clone());
                    }
                    let default = values
                        .iter()
                        .find(|x| {
                            x["label"]
                                .as_str()
                                .is_some_and(|s| kind == 5 && s.contains("Debian-12."))
                        })
                        .unwrap_or(first);
                    json!({"key":key,"label":title,"kind":"select","values":values,
                        "min":0,"max":0,"step":1,"default":default["id"]})
                }
                _ => return Err(anyhow!("未核实的配置类型 {kind}")),
            };
            options.push(entry);
        }
    }
    ensure!(!options.is_empty(), "配置为空");
    let raw = p["description"]
        .as_str()
        .unwrap_or("")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    let tags = Regex::new(r"<[^>]*>")?;
    let description = tags
        .replace_all(&raw, " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let name = string(&p["name"])?;
    Ok(
        json!({"pid":pid,"name":name,"region":region,"spec":specs.join(" · "),
        "description":description,"stock":stock(p)?,"periods":periods,"options":options,
        "_private":{"osKey":os_key,"currency":currency,"name":name,"allowQty":integer(&p["allow_qty"])? == 1}}),
    )
}

pub(super) fn quote_fields(config: &Value, choice: &Value) -> Result<Vec<(String, String)>> {
    let count = choice["quantity"].as_i64().context("数量须为整数")?;
    ensure!(
        count > 0 && (count == 1 || config["_private"]["allowQty"] == true),
        "购买数量无效"
    );
    ensure!(
        config["stock"].is_null() || count <= integer(&config["stock"])?,
        "库存不足"
    );
    let period = string(&choice["period"])?;
    ensure!(
        list(&config["periods"])?
            .iter()
            .any(|p| p["code"] == period),
        "周期不可用"
    );
    let mut fields = vec![
        ("pid".into(), id(&config["pid"])?),
        ("currencyid".into(), id(&config["_private"]["currency"])?),
        ("billingcycle".into(), period.to_owned()),
        ("qty".into(), count.to_string()),
    ];
    let selected = choice["options"].as_object().context("缺少选项")?;
    let options = list(&config["options"])?;
    ensure!(selected.len() == options.len(), "选项数量不符");
    for opt in options {
        let key = string(&opt["key"])?;
        let value = string(selected.get(key).context("缺少配置项")?)?;
        match string(&opt["kind"])? {
            "select" => ensure!(
                list(&opt["values"])?.iter().any(|v| v["id"] == value),
                "无效子项"
            ),
            "number" => {
                let n = value.parse::<i64>().context("选项须为整数")?;
                let min = integer(&opt["min"])?;
                let step = integer(&opt["step"])?;
                ensure!(
                    n.to_string() == value
                        && min >= 0
                        && n >= min
                        && n <= integer(&opt["max"])?
                        && step > 0
                        && (n - min) % step == 0,
                    "选项超出范围或步长不符"
                );
            }
            _ => return Err(anyhow!("未知选项")),
        }
        fields.push((format!("configoption[{key}]"), value.to_owned()));
    }
    Ok(fields)
}

fn check_total(config: &Value, choice: &Value, body: &Value) -> Result<Value> {
    let p = &body["products"];
    let count = integer(&choice["quantity"])?;
    ensure!(
        body["currency"]["code"] == "CNY"
            && id(&body["currency"]["id"])? == string(&config["_private"]["currency"])?
            && p["billingcycle"] == choice["period"]
            && p["product_name"] == config["_private"]["name"],
        "报价商品、周期或币种不符"
    );
    // products.qty is remaining stock, even when requested qty differs.
    let available = stock(p)?;
    ensure!(
        available.is_none() == config["stock"].is_null() && available.map_or(true, |n| n >= count),
        "库存变化，请刷新"
    );
    let children = list(&p["child"])?;
    let mut matched = 0;
    for opt in list(&config["options"])? {
        let value = string(&choice["options"][string(&opt["key"])?])?;
        let child = children.iter().find(|c| c["option_name"] == opt["label"]);
        if opt["kind"] == "number" && value == "0" && child.is_none() {
            continue;
        }
        let row = child.context("报价缺少选项")?;
        if opt["kind"] == "number" {
            ensure!(
                integer(&row["qty"])? == value.parse::<i64>()?,
                "报价数量项不符"
            );
        } else {
            ensure!(
                list(&opt["values"])?
                    .iter()
                    .any(|v| v["id"] == value && v["label"] == row["suboption_name"]),
                "报价子项不符"
            );
        }
        matched += 1;
    }
    ensure!(matched == children.len(), "报价存在额外选项");
    // Only the undiscounted, zero-setup response has been verified on this merchant.
    let unit = cents(&p["signal_price"])?;
    let setup = cents(&p["signal_setupfee"])?;
    let amount = cents(&p["sale_total"])?;
    ensure!(
        setup == 0
            && cents(&p["setupfee_total"])? == 0
            && cents(&p["sale_setupfee_total"])? == 0
            && amount > 0
            && cents(&p["total"])? == amount
            && unit.checked_mul(count) == Some(amount),
        "上游价格组成未核实，暂不能报价"
    );
    Ok(json!({"unitRecurring":unit,"unitSetup":setup,"amount":amount,"currency":"CNY"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_money() {
        assert_eq!(cents(&json!("9.90")).unwrap(), 990);
        assert_eq!(cents(&json!(9.9)).unwrap(), 990);
        assert_eq!(cents(&json!("0.01")).unwrap(), 1);
        for bad in [
            json!("-1.00"),
            json!("9.901"),
            json!(null),
            json!("92233720368547759"),
        ] {
            assert!(cents(&bad).is_err());
        }
    }

    #[test]
    fn validate_before_request() {
        let cfg = json!({"pid":"2071","stock":1,"periods":[{"code":"monthly"}],
            "_private":{"currency":"1","allowQty":true},
            "options":[{"key":"1","kind":"select","values":[{"id":"11"}]},
                {"key":"2","kind":"number","min":0,"max":10,"step":2}]});
        let mut choice = json!({"quantity":1,"period":"monthly","options":{"1":"11","2":"0"}});
        assert_eq!(quote_fields(&cfg, &choice).unwrap().last().unwrap().1, "0");
        for bad in ["-2", "1", "12", "00", "1.5"] {
            choice["options"]["2"] = json!(bad);
            assert!(quote_fields(&cfg, &choice).is_err());
        }
        choice["options"]["2"] = json!("2");
        choice["options"]["1"] = json!("12");
        assert!(quote_fields(&cfg, &choice).is_err());
        choice["options"]["1"] = json!("11");
        choice["quantity"] = json!(2);
        assert!(quote_fields(&cfg, &choice).is_err());
    }
}

#[test]
fn quote_requires_cny_and_selected_period(){
    let cfg=json!({"stock":1,"options":[],"_private":{"currency":"1","name":"vm"}});
    let choice=json!({"quantity":1,"period":"monthly"});
    let body=json!({"currency":{"code":"CNY","id":1},"products":{"billingcycle":"monthly","product_name":"vm",
        "stock_control":1,"qty":1,"child":[],"signal_price":"9.90","signal_setupfee":"0","sale_total":"9.90",
        "total":"9.90","setupfee_total":"0","sale_setupfee_total":"0"}});
    assert_eq!(check_total(&cfg,&choice,&body).unwrap()["amount"],990);
    for (path,value) in [("/currency/code",json!("USD")),("/currency/code",Value::Null),
        ("/products/billingcycle",json!("quarterly")),("/products/sale_total",json!("9.89"))] {
        let mut bad=body.clone();
        *bad.pointer_mut(path).unwrap()=value;
        assert!(check_total(&cfg,&choice,&bad).is_err());
    }
}
