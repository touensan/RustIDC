//! Product catalog, quote and fixed-path traffic pack adapter.
use crate::*;
mod purchase;
mod keys;
pub(crate) mod wire;
pub(crate) mod catalog;
fn ensure_writes()->Result<()>{
    if cfg!(feature="rain-rehearsal"){return Err(bad("演练禁止上游写入"))}
    Ok(())
}
#[cfg(not(feature="rain-rehearsal"))]
fn api_base(_:Option<&str>)->Result<String>{Ok("https://api.v2.rainyun.com".into())}
#[cfg(feature="rain-rehearsal")]
fn api_base(key:Option<&str>)->Result<String>{
    if key.is_some_and(|k|k!="fixture"){return Err(unavailable())}
    let raw=secret("rain.rehearsal.origin").ok_or_else(unavailable)?;
    let u=reqwest::Url::parse(&raw).map_err(|_|unavailable())?;
    let ip=u.host_str().and_then(|v|v.parse::<std::net::Ipv4Addr>().ok()).ok_or_else(unavailable)?;
    if !(ip.is_private()||ip.is_loopback())||u.scheme()!="http"||raw!=u.origin().ascii_serialization(){return Err(unavailable())}
    Ok(raw)
}
pub(crate) mod after;
pub(crate) mod funds;
pub(crate) mod trial;
pub(crate) mod provision;
mod entry;
pub(crate) mod game;
pub mod discover;
pub use entry::refresh_entries;
pub mod traffic;
pub use purchase::Rainyun;
pub(crate) use purchase::{pack_fee, terms};
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;
pub const MERCHANT: &str = "rainyun";
const CATALOG: &str = "rain.catalog";
static SYNC: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
fn unavailable() -> anyhow::Error {
    fail(503, "RAIN", "商品信息暂不可用，请稍后重试")
}
pub(crate) async fn get(path: &str, params: &V) -> Result<V> {
    let key = secret("rainyun.key").ok_or_else(|| bad("该商品暂不可用"))?;
    #[cfg(test)]
    if key=="fixture"&&secret("rain.mock.port").is_some(){
        return provision::request(&format!("product/{path}"),params,None).await
    }
    fetch(path,params,Some(&key)).await
}
async fn fetch(path:&str, params:&V, key:Option<&str>)->Result<V> {
    let client=CLIENT.get_or_init(||wire::builder().build().expect("http client"));
    let mut req=client.get(format!("{}/product/{path}",api_base(key)?));
    if let Some(key)=key {
        if !matches!(path,"rcs/plans"|"rcs/os-templates"){req=req.headers(wire::headers(key)?);}
    }
    if !params.is_null() {
        req = req.query(params)
    }
    let mut r = wire::send(req,true).await?;
    if r.status()==429{return Err(fail(429,"RATE_LIMIT","请求过于频繁，已延后重试"))}
    let mut body = Vec::new();
    while let Some(bytes) = r.chunk().await.map_err(|_| unavailable())? {
        if body.len() + bytes.len() > 8 * 1024 * 1024 {
            return Err(unavailable());
        }
        body.extend_from_slice(&bytes)
    }
    let mut response: V = serde_json::from_slice(&body).map_err(|_| unavailable())?;
    if !r.status().is_success() || response["code"] != 200 || response["data"].is_null() {
        return Err(if path.ends_with("/price") {
            fail(
                422,
                "QUOTE_INVALID",
                "该配置暂不可用，请检查套餐、库存和网络",
            )
        } else {
            unavailable()
        });
    }
    Ok(response["data"].take())
}
fn cents(v: &V) -> i64 {
    (v.as_f64().unwrap_or_default() * 100.).round() as i64
}
fn area(code: &str) -> &str {
    match code {
        "cn-nb1" => "浙江宁波",
        "cn-wz1" => "浙江温州",
        "cn-sx1" => "浙江绍兴",
        "cn-cq1" => "重庆",
        "cn-sq1" => "江苏宿迁",
        "cn-zj1" => "江苏镇江",
        "cn-xy1" => "湖北襄阳",
        "cn-sy1" => "湖北十堰",
        "cn-sz1" => "广东深圳",
        "cn-hk1" => "中国香港",
        "jp-tk1" => "日本东京",
        "de-ff1" => "德国法兰克福",
        "kr-st1" => "韩国",
        "us-la2" => "美国洛杉矶",
        _ => code,
    }
}
fn line(code: &str) -> &str {
    match code {
        "bgp" => "三线 BGP",
        "single" => "单线",
        "opt" => "优化三网",
        "global" => "国际大带宽",
        "iij" => "IIJ 大带宽",
        "sb" => "软银",
        "3c" => "极速三网",
        "2c" => "极速双线",
        "4837" => "联通 4837",
        "9929" => "精品 9929",
        "" => "默认线路",
        _ => code,
    }
}
fn group(region: &str, l: &str) -> String {
    match (region, l) {
        ("cn-hk1", "opt") => "香港二区".into(),
        ("cn-hk1", "3c") => "香港三区".into(),
        ("cn-hk1", "iij") => "香港四区".into(),
        ("cn-hk1", "global") => "香港五区".into(),
        (_, "") => area(region).into(),
        _ => format!("{} · {}", area(region), line(l)),
    }
}
fn choice(id: &str, label: &str) -> V {
    json!({"id":id,"label":label})
}
fn select(key: &str, label: &str, values: Vec<V>) -> V {
    json!({"key":key,"label":label,"kind":"select","default":values[0]["id"],"values":values})
}
fn range(key: &str, label: &str, min: i64, max: i64, step: i64, unit: &str) -> V {
    json!({"key":key,"label":label,"kind":"range","min":min,"max":max,"step":step,"unit":unit,"default":min.to_string(),"values":[]})
}
fn list(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn ips(k: &str, p: &V) -> Vec<V> {
    let reg = st(p, "region");
    let l = st(p, "line");
    let nat = match k {
        "rcs" => matches!(reg, "cn-sq1" | "cn-cq1"),
        "rgs" => {
            st(p, "subtype") != "kvm" || matches!(reg, "cn-zj1" | "cn-sq1" | "cn-cq1" | "cn-wz1")
        }
        _ => false,
    };
    let line_flag = match (reg, l) {
        ("cn-nb1", "bgp") => "nb_bgpip",
        ("cn-sy1", "bgp") => "sy_bgpip",
        ("cn-sz1", "bgp") => "sz_txip",
        ("cn-sx1", "bgp") => "sx_bgpip",
        ("cn-wz1", "bgp") => "wz_bgpddosip",
        ("kr-st1", _) => "native",
        _ => "",
    };
    let mut v = vec![];
    if nat {
        v.push(choice("nat", "共享公网 · NAT"))
    }
    if k == "rgs" && st(p, "subtype") != "kvm" {
        return v;
    }
    // Dedicated servers can list a price for an address type that is not on sale.
    let on_sale = list(&p["ip_selling"]);
    for flag in std::iter::once(line_flag).chain(on_sale.iter().filter_map(V::as_str))
    {
        if flag == "ipv6"
            || k == "rbm" && !on_sale.is_empty() && !on_sale.contains(&json!(flag))
            || !p["ip_prices"][flag].as_f64().is_some_and(|x| (0.0..=10_000_000.0).contains(&x))
        {
            continue;
        }
        let key = if flag.is_empty() { "ipv4" } else { flag };
        if v.iter().any(|o| o["id"] == key) {
            continue;
        }
        let label = match flag {
            "" if reg=="cn-sx1" => "50G 电信防御 IP",
            "sx_bgpip" => "100G BGP 高防 IP",
            "" if reg=="cn-wz1" => "100G 电信高防 IP",
            "wz_cmip" => "100G 移动高防 IP",
            "hk_ddosip" | "jp_ddosip" | "us_ddosip" => "300G 高防 IP（封 UDP）",
            "" => "独立 IPv4",
            "native" => "原生 IPv4",
            "home_ip" => "住宅 IP",
            "nb_cmip" => "移动 IP",
            "nb_cuip" => "联通 IP",
            "nb_cntcpip" => "电信 IP",
            "zj_cnip" => "多线 IP",
            "zj_dxip" => "电信 IP",
            "sz_txip" => "腾讯 BGP",
            "nb_ddosip" => "电信高防 IP",
            "nb_cmddosip" => "移动高防 IP",
            "nb_ddosip200" => "200G 高防 IP",
            "nb_ddosip300" => "300G 高防 IP",
            "nb_ddosip400" => "400G 高防 IP",
            f if f.contains("ddos") => "高防 IP",
            f if f.contains("bgp") => "BGP 独立 IP",
            f => f,
        };
        v.push(choice(key, label))
    }
    if v.is_empty() {
        v.push(choice("ipv4", "独立 IPv4"))
    }
    // A line-specific address can be a paid upgrade. Keep NAT first on ties.
    v.sort_by_key(|opt| match st(opt,"id") {
        "nat" => (0,0),
        "ipv4" => (cents(&p["ip_prices"][""]),1),
        flag => (cents(&p["ip_prices"][flag]),2),
    });
    v
}
fn game(p: &V, opts: &mut Vec<V>) -> String {
    let c = &p["config"][0];
    for (key, label, unit) in [
        ("cpu", "处理器", "核"),
        ("memory", "内存", "GB"),
        ("net_in", "入站带宽", "Mbps"),
        ("net_out", "出站带宽", "Mbps"),
        ("base_disk", "系统盘", "GB"),
        ("data_disk", "数据盘", "GB"),
        ("allocation", "端口", "个"),
        ("database", "数据库", "个"),
        ("backup", "备份", "份"),
    ] {
        if c[key].is_null() {
            continue;
        }
        let min = num(c, &format!("{key}_min")).max(num(c, key));
        let max = list(&p["config"])
            .iter()
            .map(|r| num(r, &format!("{key}_max")).max(num(r, key)))
            .max()
            .unwrap_or(min)
            .max(min);
        let mut option = range(key, label, min, max, 1, unit);
        if key == "cpu" {
            // Only project resource values. Never expose tier prices in the public selector.
            let presets: Vec<_> = list(&p["config"])
                .iter()
                .map(|r| {
                    let cpu = num(r, "cpu").max(min);
                    let memory = num(r, "memory").max(num(c, "memory_min"));
                    let bandwidth = num(r, "net_out").max(num(c, "net_out_min"));
                    json!({"cpu":cpu,"memory":memory,"net_out":bandwidth})
                })
                .collect();
            option["presets"] = json!(presets);
        }
        opts.push(option)
    }
    let label = match st(p, "subtype") {
        "kvm" => "独立 VPS",
        "mcsm" => "MCSM 面板",
        _ => "容器面板",
    };
    format!(
        "{} · {} · {} GB 起 · {} Mbps 起",
        label,
        if p["charge_type"] == "elastic" {
            "固定计费"
        } else {
            "动态计费"
        },
        c["memory"],
        c["net_out"]
    )
}
fn plans(k: &str, p: &V, images: &V) -> Result<V> {
    let r = st(p, "region");
    let l = st(p, "line");
    let mut opts = vec![];
    let mut price = cents(&p["price"]);
    let category = match k {
        "rcs"
            if num(p, "gpu_memory_size") > 0
                || !st(p, "dgpu_dev_type").is_empty()
                || p["webbar_config"].is_object() =>
        {
            "显卡云电脑"
        }
        "rcs" => "云服务器",
        "rgs" => "游戏云",
        "rbm" => "物理机",
        _ => "对象存储",
    };
    let fixed = p["_config"].is_object();
    let spec = match k {
        "rgs" if !fixed => {
            price = cents(&p["config"][0]["base_price"]);
            game(p, &mut opts)
        }
        "ros" => format!(
            "{} GB 存储 · {} Mbps · {}",
            p["storage_size"],
            p["bandwidth"],
            st(p, "cluster_type")
        ),
        _ => {
            let disk = if k == "rcs" {
                let disks = disk_choices(p);
                let base = disks.first().map(|d| num(d, "base")).unwrap_or_default();
                if !disks.is_empty() {
                    let types = disks.iter().map(|d| choice(st(d,"id"),st(d,"label"))).collect();
                    opts.push(select("disk_type", "系统盘类型", types));
                    opts.push(range("add_disk_size", "系统盘扩容", 0, max_extra(&disks), 10, "GB"))
                }
                base
            } else {
                num(p, "storage")
            };
            let mem = num(p, "memory") as f64 / if k == "rcs" { 1024. } else { 1. };
            // Dedicated x86 servers are counted in threads, Apple chips in cores.
            let unit = if k == "rbm" && !st(p, "machine").starts_with("mac") { "线程" } else { "核" };
            let mut s = format!("{} {unit} · {mem} GB 内存", p["cpu"]);
            if disk > 0 {
                s += &format!(" · {disk} GB 硬盘")
            }
            s += &format!(" · {} Mbps", p["net_out"]);
            if num(p, "traffic_base_gb") > 0 {
                s += &format!(" · {} GB 流量", p["traffic_base_gb"])
            }
            if num(p, "gpu_memory_size") > 0 {
                s += &format!(
                    " · {} {} MB 显存",
                    st(p, "dgpu_dev_type"),
                    p["gpu_memory_size"]
                )
            }
            s
        }
    };
    if k != "ros" {
        let ip = ips(k, p);
        let f = st(&ip[0], "id");
        if f != "nat" {
            price += cents(&p["ip_prices"][if f == "ipv4" { "" } else { f }])
        }
        opts.push(select("ip", "公网 IP", ip));
        let mut os = vec![];
        for i in list(images).iter().filter(|i| {
            i["region"] == r
                && i["is_available"] == true
                && i["is_eol"] != true
                && (k == "rbm" || i["subtype"] == p["subtype"])
                && (st(i, "machine").is_empty() || st(i, "machine").split(',').any(|m| p["machine"] == m))
        }) {
            os.push(choice(&i["id"].to_string(), st(i, "chinese_name")))
        }
        os.sort_by_key(|i| !st(i, "label").contains("Debian 12"));
        if !os.is_empty() {
            opts.insert(0, select("os", "系统镜像", os))
        }
    }
    let mut item = json!({"pid":game::pid(k,p),"remote":p["id"],"family":k,"category":category,"group":group(r,l),"region":area(r),"zone":r,"line":line(l),"machine":p["machine"],"charge":p["charge_type"],"stock":p["available_stock"],"name":p["chinese"],"spec":spec,"options":opts,"guide":price});
    if k=="rcs"{item["_trialSpec"]=json!({"CPU":p["cpu"],"Memory":p["memory"]})}
    if k=="rbm"{
        item["_trialSpec"]=json!({"CPU":p["cpu"],"Memory":p["memory"],"Disk":p["storage"]});
        item["model"]=p["plan_name"].clone();
    }
    if fixed {
        item["_trialSpec"]=json!({"CPU":p["cpu"],"Memory":p["memory"],"Disk":p["storage"],"config":p["_config"]});
        item["name"]=json!(game::name(p));
    }
    if item["name"] == "" {
        item["name"] = p["plan_name"].clone()
    }
    Ok(item)
}
fn extra(k: &str, id: &str, name: &str, spec: &str, price: i64) -> V {
    let (cat, g) = match k {
        "ssl" => ("SSL 证书", "证书服务"),
        "domain" => ("域名注册", "域名后缀"),
        "drop" => ("雨点", "云应用"),
        "rca" => ("云应用", "按量计费"),
        _ => ("AI 模型", "按量计费"),
    };
    json!({"pid":format!("ry.{k}.{id}"),"family":k,"category":cat,"group":g,"region":"全球","name":name,"spec":spec,"guide":price,"options":[],"metered":matches!(k,"rca"|"ai")||price==0})
}
fn flags(p: &V, key: &str, label: &str) -> Option<V> {
    let v: Vec<_> = list(&p[key])
        .iter()
        .filter_map(V::as_str)
        .map(|s| {
            choice(
                s,
                match s {
                    "dns" => "DNS 解析",
                    "file" => "文件验证",
                    _ => s,
                },
            )
        })
        .collect();
    if v.is_empty() {
        None
    } else {
        Some(select(key, label, v))
    }
}
async fn load() -> Result<(Vec<V>, usize)> {
    let (mut all, mut history) = (vec![], 0);
    for k in ["rcs", "rgs", "rbm", "ros", "more"] {
        let (rows, skipped) = load_family(k).await?;
        all.extend(rows);
        history += skipped;
    }
    let mut ids = HashSet::new();
    for p in &all {
        if !ids.insert(field(p, "pid", 32)?) || st(p, "name").is_empty() || num(p, "guide") < 0 {
            return Err(unavailable());
        }
    }
    Ok((all, history))
}
pub(crate) async fn load_family(k: &str) -> Result<(Vec<V>, usize)> {
    let mut all = vec![];
    let mut history = 0;
    if k != "more" {
        let path = format!("{k}/{}", if k == "rbm" { "models" } else { "plans" });
        let img = format!("{k}/os-templates");
        let (planset, images) = tokio::try_join!(get(&path, &V::Null), async {
            if k == "ros" {
                Ok(V::Null)
            } else {
                get(&img, &V::Null).await
            }
        })?;
        if list(&planset).is_empty() || k != "ros" && list(&images).is_empty() {
            return Err(unavailable());
        }
        for p in list(&planset) {
            if p["is_selling"] != true {
                history += 1;
                continue;
            }
            // A managed shop sells each fixed size as its own product.
            let sizes = if k == "rgs" && game::OPEN && after::only() { game::tiers(p) } else { vec![] };
            if sizes.is_empty() { all.push(plans(k, p, &images)?); }
            for size in &sizes { all.push(plans(k, size, &images)?); }
        }
        return Ok((all, history));
    }
    let (domains, ssl, drops) = tokio::try_join!(
        get("domain/recommend-list", &V::Null),
        get("sslcenter/product", &V::Null),
        get("rca/raindrop/plans", &V::Null)
    )?;
    let (apps, models) = tokio::try_join!(get("rca/region", &V::Null), get("ai/models", &V::Null))?;
    let suffix = domains.as_object().ok_or_else(unavailable)?;
    if suffix.is_empty()
        || [&ssl, &drops, &apps, &models["models"]]
            .iter()
            .any(|a| list(a).is_empty())
    {
        return Err(unavailable());
    }
    for (name, p) in suffix {
        let mut i = extra(
            "domain",
            &hash(name)[..15],
            name,
            &format!("首年注册 · 续费参考 ¥{} / 年", p["renew_price"]),
            cents(&p["first_year_price"]),
        );
        i["options"] = json!([{"key":"domain","label":"域名前缀","kind":"domain","default":"","values":[],"unit":name}]);
        all.push(i)
    }
    for p in list(&ssl) {
        if p["isOnSale"] != true {
            history += 1;
            continue;
        }
        let mut i = extra(
            "ssl",
            &p["id"].to_string(),
            st(p, "name"),
            if p["wildcard"] == true {
                "通配符证书"
            } else if p["multiDomain"] == true {
                "多域名证书 · 基础价格"
            } else {
                "单域名证书"
            },
            cents(&p["priceMap"]["12"]),
        );
        i["options"] = json!([
            flags(p, "algorithms", "加密算法"),
            flags(p, "verifyMethods", "验证方式")
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>());
        all.push(i)
    }
    for p in list(&drops) {
        if p["is_selling"] != true {
            history += 1;
            continue;
        }
        all.push(extra(
            "drop",
            &p["id"].to_string(),
            st(p, "chinese"),
            &format!("{} 雨点 · 一次性购买", p["amount"]),
            cents(&p["price"]),
        ))
    }
    for p in list(&apps) {
        let info = &p["price_info"];
        let mut i = extra(
            "rca",
            &p["id"].to_string(),
            st(p, "chinese_name"),
            &format!(
                "CPU ¥{} / 核时 · 内存 ¥{} / GB 时 · 磁盘 ¥{} / GB 时",
                info["cpu"], info["memory"], info["disk"]
            ),
            0,
        );
        i["zone"] = p["name"].clone();
        i["region"] = json!(area(st(p, "name")));
        i["group"] = i["region"].clone();
        all.push(i);
    }
    for m in list(&models["models"]) {
        let name = st(m, "model_name");
        let mut i = extra(
            "ai",
            &hash(name)[..15],
            name,
            &st(m, "description").chars().take(105).collect::<String>(),
            0,
        );
        if let Some(v) = list(&models["vendors"])
            .iter()
            .find(|v| v["id"] == m["vendor_id"])
        {
            i["group"] = v["name"].clone()
        }
        all.push(i)
    }
    Ok((all, history))
}
fn product(i: &V, old: Option<&V>, publish: bool) -> V {
    let (code, label, months) = match st(i, "family") {
        "domain" | "ssl" => ("annually", "年付", 12),
        "drop" => ("once", "一次性", 0),
        _ if i["metered"] == true => ("usage", "按量", 0),
        _ => ("monthly", "月付", 1),
    };
    let mut o = json!({"id":id("P"),"pid":i["pid"],"merchant":MERCHANT,"supplier":MERCHANT,"version":0,"mode":"retail","value":0,"renewMode":"retail","renewValue":0,"options":[],"description":"","active":publish,"stale":false,"unavailable":false,"cost":i["guide"],"periods":[{"code":code,"label":label,"months":months,"price":i["guide"]}]});
    for key in [
        "name",
        "spec",
        "category",
        "group",
        "region",
        "family",
        "stock",
        "line",
        "charge",
        "machine",
        "zone",
        "remote",
        "metered",
        "selectionHash",
        "_trialSpec",
        "model",
    ] {
        o[key] = i[key].clone()
    }
    if let Some(prev) = old {
        for k in ["_planIp","rainTrial","afterSale","_afterCost","_afterCap","trialSupport","_trialSoldOut","_trialCap","maxPerUser","requireKyc","visibility"]{if let Some(value)=prev.get(k){o[k]=value.clone()}}
        for key in [
            "id",
            "version",
            "name",
            "category",
            "group",
            "region",
            "description",
            "presentation",
            "cpuLabel",
            "networkTags",
            "active",
            "stale",
            "mode",
            "value",
            "renewMode",
            "renewValue",
        ] {
            o[key] = prev[key].clone()
        }
        if prev["mode"] != "retail" && o["cost"] != prev["cost"] {
            o["stale"] = json!(true);
            o["active"] = json!(false)
        }
    }
    o
}
pub async fn summary(s: &App) -> Result<V> {
    let mut c = setting(&s.db, CATALOG).await?;
    if c.is_null() {
        c = json!({})
    }
    let found = setting(&s.db, discover::FOUND).await?;
    if found["items"].is_array() { c = found; }
    if let Some(rows) = c["items"].as_array_mut() {
        for o in rows { o["trial"] = json!(discover::trialable(o)); }
    }
    c["configured"] = json!(secret("rainyun.key").is_some());
    c["afterOnly"] = json!(after::only());
    c["upstreamMinRateBps"] = json!(pricing::supplier_upstream_min_rate_bps(&s.db,MERCHANT).await?);
    c["lossConsent"] = pricing::supplier_consent(&s.db,MERCHANT).await?;
    Ok(c)
}
pub async fn test() -> Result<V> {
    if after::only(){return wire::health().await}
    let p = get(
        "ros/price",
        &json!({"scene":"create","duration":1,"plan_id":1}),
    )
    .await?;
    if !p["detail"]["agent_price"].is_number() {
        return Err(unavailable());
    }
    Ok(json!({"message":"雨云接口已连接，代理询价正常"}))
}
pub async fn sync(s: &App, uid: &str, init: bool) -> Result<V> {
    if after::only(){return catalog::queue(s,&json!({"action":"full"}),uid).await}
    allow(s, MERCHANT).await?;
    let _guard = SYNC.try_lock().map_err(|_| bad("正在同步，请稍后刷新"))?;
    test().await?;
    let (mut items, history) = load().await?;
    let (specs,entries)=load_facts().await?;
    let mut t = s.db.begin().await?;
    let _ = scalar::<_, String>("SELECT body FROM config_store WHERE item=? FOR UPDATE")
        .bind(CATALOG)
        .fetch_optional(&mut *t)
        .await?;
    let mut prev = BTreeMap::new();
    for raw in
        scalar::<_, String>("SELECT body FROM offers WHERE pid LIKE 'ry.%' ORDER BY id FOR UPDATE")
            .fetch_all(&mut *t)
            .await?
    {
        let o = parse(raw)?;
        prev.insert(st(&o, "pid").to_owned(), o);
    }
    let rules=after::rules(&mut t).await?;
    let mut changed = 0;
    for i in &mut items {
        let pid = st(i, "pid").to_owned();
        let old = prev.remove(&pid);
        let opt = i
            .as_object_mut()
            .unwrap()
            .remove("options")
            .unwrap_or(json!([]));
        i["selectionHash"] = json!(hash(opt.to_string()));
        if old.is_none()
            || old
                .as_ref()
                .is_some_and(|o| o["selectionHash"] != i["selectionHash"])
        {
            save(&mut t, &pid, &opt).await?
        }
        if init || old.is_some() {
            let mut o = product(i, old.as_ref(), false);
            after::apply_region(&mut o,&rules);
            if !after::visible(&o){o["active"]=json!(false)}
            if Some(&o) != old.as_ref() {
                market::store_offer(&mut t, &mut o, old.is_none()).await?;
                changed += 1
            }
        }
    }
    for (_, mut o) in prev {
        if o["unavailable"] != true {
            o["active"] = json!(false);
            o["unavailable"] = json!(true);
            o["stale"] = json!(true);
            market::store_offer(&mut t, &mut o, false).await?;
            changed += 1
        }
    }
    let count = items.len();
    let c = json!({"items":items,"lastSync":now(),"total":count,"history":history});
    save(&mut t, CATALOG, &c).await?;
    save(&mut t,"rain.facts",&specs).await?;
    save(&mut t,entry::KEY,&entries).await?;
    audit(
        &mut t,
        uid,
        "同步供应商",
        "雨云",
        &format!("供应商目录 {count} 项，更新 {changed} 项"),
    )
    .await?;
    t.commit().await?;
    Ok(json!({"total":count,"changed":changed,"history":history}))
}
pub fn classify(o: &mut V, v: &V) -> Result<()> {
    for k in ["category", "group"] {
        if v.get(k).is_some() {
            o[k] = json!(field(v, k, 40)?)
        }
    }
    Ok(())
}
pub async fn assign(s: &App, uid: &str, v: &V) -> Result<V> {
    let rows = vals(&v["items"])?;
    if rows.iter().any(|r| r["version"].is_null()) {
        allow(s, MERCHANT).await?;
    }
    if !(1..=200).contains(&rows.len()) {
        return Err(bad("每次可选择 1 至 200 项"));
    }
    let mut t = s.db.begin().await?;
    let c = scalar::<_, String>("SELECT body FROM config_store WHERE item=? LOCK IN SHARE MODE")
        .bind(CATALOG)
        .fetch_optional(&mut *t)
        .await?
        .map(parse)
        .transpose()?
        .unwrap_or(V::Null);
    let mut seen = HashSet::new();
    for row in rows {
        let pid = field(row, "pid", 32)?;
        if !seen.insert(pid) {
            return Err(conflict());
        }
        let old = scalar::<_, String>("SELECT body FROM offers WHERE pid=? FOR UPDATE")
            .bind(pid)
            .fetch_optional(&mut *t)
            .await?
            .map(parse)
            .transpose()?;
        let mut o = if let Some(mut o) = old {
            if (o["merchant"] != MERCHANT && o["merchant"] != s.merchant && !connections::dynamic(st(&o,"merchant")))
                || o["version"] != row["version"]
            {
                return Err(conflict());
            }
            o["version"] = row["version"].clone();
            o
        } else {
            if row["version"].is_number() {
                return Err(conflict());
            }
            let i = list(&c["items"])
                .iter()
                .find(|i| i["pid"] == pid)
                .ok_or_else(missing)?;
            product(i, None, false)
        };
        let before = o.clone();
        after::apply_region(&mut o,&after::rules(&mut t).await?);
        classify(&mut o, v)?;
        if o["version"] == 0 || before != o {
            let insert = o["version"] == 0;
            market::store_offer(&mut t, &mut o, insert).await?
        }
    }
    audit(
        &mut t,
        uid,
        "商品分类与导入",
        "供应商",
        &format!("选择 {} 项", rows.len()),
    )
    .await?;
    t.commit().await?;
    Ok(json!({"count":rows.len()}))
}
fn periods(o: &V) -> V {
    if !matches!(st(o, "family"), "rcs" | "rgs" | "ros" | "rbm") {
        return o["periods"].clone();
    }
    json!([{"code":"monthly","label":"1 个月","months":1},{"code":"quarterly","label":"3 个月","months":3},{"code":"halfyear","label":"6 个月","months":6},{"code":"annually","label":"1 年","months":12}])
}
// Prices in fen per GB per month. No optional backup on data volumes.
fn data_disk_rates(p: &V) -> Vec<V> {
    let factor = if p["is_vds"] == true { 2 } else { 1 };
    list(&p["disk_selling"]).iter().filter_map(|v| {
        let id = v.as_str()?;
        let (name, cap) = match id {
            "ssd" => ("本地 SSD", 250),
            "cloud-ssd" => ("云 SSD", 200),
            "cloud-hdd" => ("高效云盘", 1000),
            "hdd" => ("本地 HDD", 1000),
            "chdd" => ("机械盘", 250),
            _ => return None,
        };
        let price = cents(&p["disk_price"][id]);
        if price <= 0 { return None }
        Some(json!({"id":id,"name":name,"min":10,"max":cap*factor,"step":5,"fen":price}))
    }).collect()
}
// Only media with an included capacity can be used as the system disk.
fn disk_choices(p: &V) -> Vec<V> {
    let backup = if p["no_backup"] == false { 10 } else { 0 };
    data_disk_rates(p).into_iter().filter_map(|rate| {
        let id = st(&rate,"id");
        let name = st(&rate,"name");
        let base = num(&p["disk_size"], id);
        let max = num(&rate,"max");
        if base <= 0 || base > max { return None }
        Some(json!({"id":id, "name":name, "label":format!("{base} GB {name}"),
            "base":base, "max":max, "fen":num(&rate,"fen")+backup, "backupFen":backup}))
    }).collect()
}
// Four slots including system slot 0. EDisk creation requires a provisioned instance.
pub fn planned_disks(input: &V, rates: &V, quantity: i64) -> Result<(String,i64)> {
    let invalid = || bad("请检查数据盘的类型、容量和数量");
    let disks = input.as_array().ok_or_else(invalid)?;
    if disks.is_empty() || disks.len() > 3 { return Err(invalid()) }
    let mut names = Vec::new();
    let mut total = 0i64;
    for disk in disks {
        if disk.as_object().map(|d| d.len()) != Some(2) { return Err(invalid()) }
        let rate = list(rates).iter().find(|r| r["id"] == disk["kind"]).ok_or_else(invalid)?;
        let gb = disk["gb"].as_i64().ok_or_else(invalid)?;
        let (min,max,step) = (num(rate,"min"),num(rate,"max"),num(rate,"step"));
        let price = num(rate,"fen");
        if min <= 0 || gb < min || gb > max || step <= 0 || (gb-min)%step != 0 || price <= 0 {
            return Err(invalid());
        }
        let fee = gb.checked_mul(price).ok_or_else(invalid)?;
        total = total.checked_add(fee).ok_or_else(invalid)?;
        names.push(format!("{} {gb} GB", st(rate,"name")));
    }
    Ok((names.join("、"),total.checked_mul(quantity).ok_or_else(invalid)?))
}
fn max_extra(disks: &[V]) -> i64 {
    disks.iter().map(|d| num(d,"max")-num(d,"base")).max().unwrap_or_default()
}
fn ip_rates(k: &str, p: &V) -> Vec<V> {
    ips(k,p).into_iter().map(|mut opt| {
        let id = st(&opt,"id");
        let value = &p["ip_prices"][if id == "ipv4" { "" } else { id }];
        if id=="nat" { opt["fen"]=json!(0); }
        else if value.is_number() && value.as_f64().is_some_and(|x| x>=0.) {
            opt["fen"]=json!(cents(value));
        }
        opt
    }).collect()
}
// Reconcile the original, hash-checked selection with current public limits.
// Never introduce a new option ID to a published offer without a catalogue sync.
fn constrain_disks(opt: &mut V, facts: &V) -> Result<()> {
    let Some(rows) = opt.as_array_mut() else { return Err(conflict()) };
    let Some(disk) = rows.iter_mut().find(|r| r["key"]=="disk_type") else { return Ok(()) };
    let choices: Vec<_> = list(&facts["diskRates"]).iter()
        .filter(|d|list(&disk["values"]).iter().any(|v| v["id"]==d["id"]))
        .cloned().collect();
    if choices.is_empty() { return Err(bad("此套餐的系统盘暂不可选，请刷新或更换套餐")) }
    let extra = max_extra(&choices);
    *disk = select("disk_type","系统盘类型",choices);
    if let Some(size) = rows.iter_mut().find(|r| r["key"]=="add_disk_size") {
        *size = range("add_disk_size","系统盘容量",0,extra,10,"GB");
    }
    Ok(())
}
pub async fn options(s: &App, o: &V) -> Result<(V,V)> {
    let mut opt = setting(&s.db, st(o, "pid")).await?;
    if o["selectionHash"] != hash(opt.to_string()) {
        return Err(conflict());
    }
    if matches!(st(o,"family"),"rcs"|"rbm"|"rgs") {
        let entries=setting(&s.db,entry::KEY).await?;
        entry::apply_ip(&mut opt,&entries[st(o,"pid")])?;
    }
    if trial::machine(st(o,"family")) {
        let mut facts=setting(&s.db,"rain.facts").await?;
        constrain_disks(&mut opt, &facts[st(o,"pid")])?;
        if after::is(o){
            let rows=opt.as_array_mut().ok_or_else(conflict)?;
            let ip=rows.iter_mut().find(|p|p["key"]=="ip").ok_or_else(conflict)?;
            let choices:Vec<V>=list(&ip["values"]).iter().filter(|x|after::address(st(x,"id"))).cloned().collect();
            if choices.is_empty(){return Err(bad("公网 IP 暂不可选，请联系商家"))}
            *ip=select("ip","公网 IP",choices);
            return Ok((opt,json!([])))
        }
        let mut rates = facts[st(o,"pid")]["dataDiskRates"].take();
        // Existing catalog snapshots may still have the old 5 GB minimum.
        if let Some(media) = rates.as_array_mut() {
            for r in media { r["min"] = json!(num(r, "min").max(10)); }
        }
        return Ok((opt, if rates.is_array() { rates } else { json!([]) }));
    }
    Ok((opt,json!([])))
}
async fn selection(s: &App, o: &V) -> Result<V> {
    if o["merchant"] != MERCHANT || o["active"] != true || o["stale"] != false {
        return Err(missing());
    }
    let (opt, rates) = options(s, &o).await?;
    let mut ps = periods(&o);
    for p in ps.as_array_mut().ok_or_else(missing)? {
        p.as_object_mut().unwrap().remove("price");
    }
    Ok(json!({"options":opt,"periods":ps,"version":o["version"],"dataDiskRates":rates,"ipLimit":ip_limit(&o)}))
}
fn validate(opts: &V, v: &V) -> Result<()> {
    let invalid = || bad("请按商品规格选择有效配置");
    let map = v.as_object().ok_or_else(invalid)?;
    if vals(opts)?.len() != map.len() {
        return Err(invalid());
    }
    for opt in vals(opts)? {
        let val = map
            .get(st(opt, "key"))
            .and_then(V::as_str)
            .ok_or_else(invalid)?;
        match st(opt, "kind") {
            "domain" => {
                if !(1..=63).contains(&val.len())
                    || val.starts_with('-')
                    || val.ends_with('-')
                    || !val.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err(bad("请输入域名前缀，可使用英文、数字和短横线"));
                }
            }
            "range" => {
                let n = val.parse::<i64>().map_err(|_| invalid())?;
                let min = num(opt, "min");
                if !(min..=num(opt, "max")).contains(&n) || (n - min) % num(opt, "step").max(1) != 0
                {
                    return Err(invalid());
                }
            }
            "select" => {
                let item=list(&opt["values"]).iter().find(|e| e["id"]==val).ok_or_else(invalid)?;
                if opt["key"]=="disk_type" && item["base"].is_number() {
                    let extra=st(v,"add_disk_size").parse::<i64>().map_err(|_|invalid())?;
                    if extra>num(item,"max")-num(item,"base") {
                        return Err(bad("系统盘容量超出所选硬盘上限"));
                    }
                }
            }
            _ => return Err(invalid()),
        }
    }
    Ok(())
}
// Per-instance IPv4 limits by product and zone, from RegionIPLimit in
// the supplied selector. Unlisted regions use the same one-address default.
pub fn ip_limit(o:&V)->i64 {
    if after::is(o){return 1}
    match (st(o,"family"),st(o,"zone")) {
        ("rcs","cn-sy1"|"cn-hk1"|"kr-st1"|"jp-tk1"|"cn-nb1"|"us-la1"|"us-la2"|"cn-xy1"|"cn-sz1")
        | ("rgs","cn-nb1"|"cn-sy1"|"cn-xy1"|"cn-sz1")
        | ("rbm","cn-sy1"|"cn-wz1"|"cn-sx1") => 3,
        ("rcs","cn-sq1"|"de-ff1"|"cn-cq1"|"cn-wz1"|"cn-sx1")
        | ("rgs","cn-sq1"|"cn-wz1"|"cn-sx1") | ("rbm","cn-cq1") => 2,
        ("rbm","cn-xy1") => 20,
        ("rbm","cn-sz1"|"de-ff1") => 5,
        ("rbm","cn-hk1"|"kr-st1"|"jp-tk1"|"cn-nb1"|"us-la2") => 32,
        _=>1
    }
}
pub fn ip_count(o:&V,v:&V)->Result<i64>{
    let dedicated=!matches!(st(&v["options"],"ip"),""|"nat");
    let n=match v.get("ipCount"){
        None=>i64::from(dedicated),
        Some(x)=>x.as_i64().ok_or_else(||bad("请填写有效的 IP 数量"))?,
    };
    if dedicated && !(1..=ip_limit(o)).contains(&n) || !dedicated && n!=0 {
        return Err(bad("独立 IP 数量超出本地域可选范围"));
    }
    Ok(n)
}

// Customer-facing processor name. Unknown codes stay blank instead of leaking.
pub fn cpu_label(o:&V)->String {
    if o["family"]=="rbm" {
        let model=if st(o,"model").is_empty(){st(&o["hardware"],"model")}else{st(o,"model")};
        return match model {
            "2650Lv3" => "双路 Intel Xeon E5-2650L v3",
            "2650v4" => "双路 Intel Xeon E5-2650 v4",
            "2680v4" => "双路 Intel Xeon E5-2680 v4",
            "G6252" => "双路 Intel Xeon Gold 6252",
            m if m.starts_with("macmini-m4") => "Apple M4",
            _ => "",
        }.into()
    }
    if o["family"]=="rgs" { return game::cpu(st(o,"machine")).1.into() }
    match st(o,"machine") {
        "P8v4" if st(o,"name").contains("8470") => "Intel Xeon Platinum 8470",
        "G6v1" => "Intel Xeon Gold 第一代",
        "G6v2" => "Intel Xeon Gold 第二代",
        "EPYCv2" => "AMD EPYC 7K62 / 7702 系列",
        "EPYCv3" => "AMD EPYC 7A23 系列",
        "P8v2" => "Intel Xeon Platinum 8272CL / 8171M 系列",
        "P8v4" => "Intel Xeon Platinum 第四代",
        "E5v4" => "Intel Xeon E5 v4",
        _ => "",
    }.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn address_limits() {
        let o=json!({"family":"rcs","zone":"cn-cq1"});
        assert_eq!(ip_count(&o,&json!({"options":{"ip":"nat"}})).unwrap(),0);
        assert_eq!(ip_count(&o,&json!({"options":{"ip":"ipv4"}})).unwrap(),1);
        assert_eq!(ip_count(&o,&json!({"ipCount":2,"options":{"ip":"ipv4"}})).unwrap(),2);
        for n in [json!(-1),json!(0),json!(1.5),json!("2"),json!(3)] {
            assert!(ip_count(&o,&json!({"ipCount":n,"options":{"ip":"ipv4"}})).is_err());
        }
        assert!(ip_count(&o,&json!({"ipCount":1,"options":{"ip":"nat"}})).is_err());
        assert_eq!(ip_limit(&json!({"family":"rcs","zone":"other"})),1);
    }
    #[test]
    fn no_unknown_options() {
        let opts = json!([
            range("disk", "磁盘", 0, 200, 10, "GB"),
            select("ip", "公网", vec![choice("a", "A")])
        ]);
        assert!(validate(&opts, &json!({"disk":"20","ip":"a"})).is_ok());
        for v in [
            json!({"disk":"15","ip":"a"}),
            json!({"disk":"20","ip":"b"}),
            json!({"disk":"10","ip":"a","price":"1"}),
        ] {
            assert!(validate(&opts, &v).is_err())
        }
    }
    #[test]
    fn preserves_classification() {
        let p = extra("drop", "1", "微雨", "雨点", 800);
        let mut old = product(&p, None, false);
        classify(&mut old, &json!({"category":"应用","group":"常用"})).unwrap();
        let new = product(&p, Some(&old), true);
        assert_eq!(new["group"], "常用");
        assert_eq!(new["active"], false);
    }
    #[test]
    fn preview_rates_and_disk_limits() {
        let mut p=json!({"region":"us-la2","ip_prices":{"":5,"home_ip":25,"us_ddosip":25},
            "ip_selling":["","home_ip","us_ddosip"],"disk_price":{"ssd":0.4,"cloud-hdd":0.1,"hdd":0.1},
            "disk_size":{"ssd":30,"cloud-hdd":100},"disk_selling":["hdd","ssd","cloud-hdd"],"no_backup":false});
        let rates=ip_rates("rcs",&p);
        assert_eq!(rates.iter().map(|r| num(r,"fen")).collect::<Vec<_>>(),[500,2500,2500]);
        let disks=disk_choices(&p);
        assert_eq!(disks.len(),2);
        let media=json!(data_disk_rates(&p));
        let plan=json!([{"kind":"ssd","gb":50},{"kind":"hdd","gb":100}]);
        assert_eq!(planned_disks(&plan,&media,2).unwrap(),("本地 SSD 50 GB、本地 HDD 100 GB".to_string(),6000));
        for invalid in [json!({"kind":"ssd","gb":0}),json!({"kind":"ssd","gb":6}),
            json!({"kind":"hdd","gb":1005}),json!({"kind":"cloud-ssd","gb":10}),
            json!({"kind":"ssd","gb":10,"fen":1})] {
            assert!(planned_disks(&json!([invalid]),&media,1).is_err());
        }
        assert!(planned_disks(&json!(vec![&plan[0];6]),&media,1).is_err());
        assert!(planned_disks(&plan,&json!([]),1).is_err());
        assert_eq!(disks[0]["fen"],50);
        let mut opt=json!([select("disk_type","系统盘",vec![choice("hdd","0 GB HDD"),choice("ssd","SSD"),choice("cloud-hdd","云盘")]),
            range("add_disk_size","系统盘扩容",0,500,10,"GB")]);
        constrain_disks(&mut opt,&json!({"diskRates":disks})).unwrap();
        assert_eq!(opt[0]["default"],"ssd");
        for (t,n,ok) in [("ssd","220",true),("ssd","230",false),("hdd","0",false),
            ("cloud-hdd","900",true),("cloud-hdd","910",false),("ssd","1",false)] {
            assert_eq!(validate(&opt,&json!({"disk_type":t,"add_disk_size":n})).is_ok(),ok);
        }
        p["no_backup"]=json!(true);
        p["is_vds"]=json!(true);
        let d=disk_choices(&p);
        assert_eq!(d[0]["fen"],40);
        assert_eq!(d[0]["max"],500);
    }
    #[test]
    fn region_network() {
        assert_eq!(group("cn-hk1", "opt"), "香港二区");
        let p = json!({"region":"cn-sq1","ip_prices":{"":150}});
        assert_eq!(ips("rcs", &p)[0]["id"], "nat");
        assert_ne!(ips("rbm", &p)[0]["id"], "nat")
    }
}

pub async fn profiles(s: &App) -> Result<V> {
    let mut current = setting(&s.db, "supplier.profiles").await?;
    if current.is_null() { current = json!({}); }
    for key in ["primary", MERCHANT] {
        let rate = pricing::profile_rate(&current[key])?;
        current[key]["upstreamMinRateBps"] = json!(rate);
        current[key]["lossConsent"] = pricing::supplier_consent(&s.db,key).await?;
    }
    if current.as_object().is_some_and(|m|m.keys().any(|k|connections::dynamic(k))) {
        for site in vals(&connections::list(s).await?["items"])? {
            let key=st(site,"key");
            current[key]["connection"]=site.clone();
            current[key]["lossConsent"]=pricing::supplier_consent(&s.db,key).await?;
        }
    }
    Ok(current)
}
pub async fn allow(s: &App, key: &str) -> Result<()> {
    if setting(&s.db,"supplier.profiles").await?[key]["paused"] == true {
        return Err(bad("此供应商暂停同步和导入，请先在供应商管理中恢复"));
    }
    Ok(())
}
pub async fn update(s: &App, uid: &str, v: &V) -> Result<V> {
    let key = field(v, "key", 32)?;
    if !connections::dynamic(key) && !matches!(key, "primary" | "rainyun") {
        return Err(missing());
    }
    let name = field(v, "name", 40)?;
    let note = st(v, "note").trim();
    if note.chars().count() > 120 {
        return Err(bad("备注最多 120 个字"));
    }
    let paused = v["paused"].as_bool().ok_or_else(conflict)?;
    let merchant = if connections::dynamic(key) {connections::exists(&s.db,key).await?;key} else if key == MERCHANT { MERCHANT } else { s.merchant.as_str() };
    let mut t = s.db.begin().await?;
    let agent = pricing::floor_tx(&mut t).await?;
    let mut data = scalar::<_, String>(
        "SELECT body FROM config_store WHERE item='supplier.profiles' FOR UPDATE",
    )
    .fetch_optional(&mut *t)
    .await?
    .map(parse)
    .transpose()?
    .unwrap_or(json!({}));
    if num(&data[key], "version") != num(v, "version") {
        return Err(conflict());
    }
    let rate = match v.get("upstreamMinRateBps") {
        Some(n) => pricing::checked_rate(n)?,
        None => pricing::profile_rate(&data[key])?,
    };
    let eval = pricing::evaluate_supplier_loss(&mut t,s,key,rate,Some(agent)).await?;
    pricing::enforce_loss_consent(&mut t,uid,"supplier",key,merchant,&eval,&v["lossConsent"]).await?;
    data[key]["name"] = json!(name);
    data[key]["note"] = json!(note);
    data[key]["paused"] = json!(paused);
    data[key]["upstreamMinRateBps"] = json!(rate);
    data[key]["version"] = json!(num(v,"version")+1);
    save(&mut t, "supplier.profiles", &data).await?;
    audit(
        &mut t,
        uid,
        "修改供应商",
        key,
        if paused {
            "暂停同步和导入"
        } else {
            "允许同步和导入"
        },
    )
    .await?;
    t.commit().await?;
    data[key]["lossConsent"] = pricing::supplier_consent(&s.db,key).await?;
    Ok(json!({"message":"供应商设置已更新","profile":data[key],"lossEvaluation":eval}))
}

// Separate descriptive data from commissioned prices and the order's offer version.
pub(crate) fn packs(plan:&V)->Vec<V>{
    if st(plan,"charge_type")!="package_traffic"{return vec![]}
    let mut list=Vec::new();
    if let Some(prices)=plan["traffic_price"].as_object(){
        for (size,price) in prices{
            let gb=size.parse::<i64>().unwrap_or_default();
            let fen=cents(price);
            if (1..=1_000_000).contains(&gb) && (1..=100_000_000).contains(&fen){
                list.push(json!({"gb":gb,"fen":fen}));
            }
        }
    }
    list.sort_by_key(|x|num(x,"gb"));
    list
}
pub(crate) async fn public_plans(k:&str)->Result<V>{
    let route=match k{"rcs"=>"rcs/plans","rbm"=>"rbm/models","ros"=>"ros/plans","rgs"=>"rgs/plans",_=>return Err(missing())};
    #[cfg(test)]
    let data=if secret("rain.mock.port").is_some(){provision::request(&format!("product/{route}"),&V::Null,None).await?}else{fetch(route,&V::Null,None).await?};
    #[cfg(not(test))]
    let data=fetch(route,&V::Null,None).await?;
    if list(&data).is_empty(){return Err(unavailable())}
    Ok(data)
}
async fn load_facts()->Result<(V,V)>{
    let (rcs,rbm,ros,rgs)=tokio::try_join!(public_plans("rcs"),public_plans("rbm"),public_plans("ros"),public_plans("rgs"))?;
    let mut out=json!({});
    let mut entries=entry::Snapshot::default();
    for (k,plans) in [("rcs",rcs),("rbm",rbm),("ros",ros),("rgs",rgs)]{
        for p in list(&plans){
            if p["is_selling"]!=true || num(p,"id")<=0{continue}
            let mut data=json!({"in":p["net_in"],"out":p["net_out"],"traffic":p["traffic_base_gb"],"packs":packs(p)});
            if k!="ros" { data["ipRates"]=json!(ip_rates(k,p)); }
            match k {
                "rbm"=> data["model"]=p["plan_name"].clone(),
                "rcs"=>{data["dedicated"]=p["is_vds"].clone();data["disks"]=p["disk_size"].clone();data["media"]=p["disk_selling"].clone();
                    data["backup"]=json!(p["no_backup"]==false);
                    data["diskRates"]=json!(disk_choices(p));
                    data["dataDiskRates"]=json!(data_disk_rates(p));}
                "ros"=>data=json!({"storage":p["storage_size"],"cluster":p["cluster_type"],"out":p["bandwidth"],
                    "extraStorage":cents(&p["extra_storage_price"]),"extraTransfer":cents(&p["extra_transfer_price"])}),
                _=> {
                    data["platform"]=p["subtype"].clone();
                    for key in ["base_disk","data_disk"] {
                        let rate=cents(&p[format!("{key}_price")]);
                        let config=&p["config"][0];
                        if rate>0 && num(config,&format!("{key}_max"))>0 {
                            data[key]=json!({"fen":rate,"base":num(config,key).max(num(config,&format!("{key}_min")))});
                        }
                    }
                }
            }
            let pid=format!("ry.{k}.{}",p["id"]);
            entries.add(&pid,k,p,&data)?;
            out[pid]=data;
        }
    }
    Ok((out,entries.finish().await?))
}
pub async fn refresh_facts(s:&App)->Result<()>{
    let (data,entries)=load_facts().await?;
    let count=data.as_object().context("missing specs")?.len();
    anyhow::ensure!(count>0,"empty catalog");
    let mut t=s.db.begin().await?;
    save(&mut t,"rain.facts",&data).await?;
    save(&mut t,entry::KEY,&entries).await?;
    t.commit().await?;
    println!("refreshed {count} public specification sheets");
    Ok(())
}

// Only commands whose wire format is defined for this product. Never retry a write.
async fn control_binding(s:&App,o:&V,customer:bool)->Result<(String,i64)>{
    ensure_writes()?;
    if o["afterSale"]["stage"]=="refunded"{return Err(conflict())}
    let (kind,id,plan)=traffic::binding(o)?;
    allow(s,MERCHANT).await?;
    let _slot=s.remote_slots.try_acquire().map_err(|_|upstream())?;
    let info=get(&format!("{kind}/{id}/"),&V::Null).await?;
    let data=&info["Data"];
    if data["ID"].as_i64().or_else(||data["id"].as_i64())!=Some(id)
        || data["PlanID"].as_i64().or_else(||data["plan_id"].as_i64()).or_else(||data["Plan"]["id"].as_i64())!=Some(plan){return Err(conflict());}
    if customer&&data["Try"]!=trial::on_trial(o){return Err(conflict())}
    Ok((kind,id))
}
pub async fn control(s:&App,o:&V,act:&str,password:&str)->Result<()>{
    let (kind,id)=control_binding(s,o,false).await?;
    control_send(s,&kind,id,act,password,false).await
}
async fn control_send(s:&App,kind:&str,id:i64,act:&str,password:&str,customer:bool)->Result<()>{
    ensure_writes()?;
    let _slot=s.remote_slots.try_acquire().map_err(|_|upstream())?;
    if act=="ssh"{
        return keys::bind(s,&kind,id,password).await;
    }
    let path=match (kind,act){
        ("rcs"|"rgs","start"|"stop"|"reboot")=>act,
        ("rcs"|"rgs","reset")=>"reset-password",
        ("rbm","start")=>"poweron",
        ("rbm","stop")=>"poweroff",
        _=>return Err(bad("此产品未开放该操作"))
    };
    if customer&&matches!(act,"start"|"stop"|"reboot"){
        crate::gate::check_stop(s,MERCHANT).await?;
        let body=if path=="poweroff"{json!({"stop_mode":"soft"})}else{json!({})};
        provision::request(&format!("product/{kind}/{id}/{path}"),&V::Null,Some(&body)).await?;
        return Ok(());
    }
    let mut req=wire::builder().build()?.post(format!("{}/product/{kind}/{id}/{path}",api_base(None)?))
        .headers(wire::headers(&secret("rainyun.key").ok_or_else(upstream)?)?);
    if path=="reset-password"{req=req.json(&json!({"password":password}));}
    if path=="poweroff"{req=req.json(&json!({"stop_mode":"soft"}));}
    crate::gate::check_stop(s,MERCHANT).await?;
    let reply:V=wire::send(req,false).await?.error_for_status().map_err(|_|upstream())?.json().await.map_err(|_|upstream())?;
    if reply["code"]!=200{return Err(bad("未获上游确认，请检查实例状态和接口权限，勿重复提交"));}
    Ok(())
}

pub(crate) fn renewable(old: &V, line: &V) -> bool {
    if after::restricted(old){return false}
    old["merchant"] == MERCHANT && old["pid"] == line["_pid"]
        && old["offerId"] == line["offerId"] && old["options"] == line["options"]
        && old["externalId"] == line["externalId"]
        && st(old,"externalId").parse::<i64>().is_ok_and(|n| n > 0)
        && num(old,"expires") > 0 && old["policy"]["renew"] != false
        && list(&old["capabilities"]).iter().any(|c| c == "renew")
        && !matches!(st(old,"_lifecycle"), "terminated" | "cancelled")
        && old["state"] != "terminated" && old["active"] != false
        && !matches!(st(old,"status"), "已回收" | "已退订" | "已删除" | "已终止")
}

// Use the issued catalogue tariff. No create request or upstream mutation is
// necessary for manual renewal, including when credentials are unavailable.
fn renewal_tariff(o: &V, code: &str) -> Result<(i64,i64,i64)> {
    let months = list(&periods(o)).iter().find(|p| p["code"] == code)
        .map(|p| num(p,"months")).filter(|m| (1..=12).contains(m)).ok_or_else(conflict)?;
    let rates = list(&o["periods"]);
    let exact = rates.iter().find(|p| p["code"] == code);
    let monthly = rates.iter().find(|p| p["code"] == "monthly")
        .map_or_else(|| num(o,"cost"), |p| num(p,"price"));
    let cost = match exact {
        Some(p) => num(p,"price"),
        None => monthly.checked_mul(months).ok_or_else(conflict)?,
    };
    if !(1..=1_000_000_000).contains(&cost) { return Err(conflict()); }
    let price = match st(o,"renewMode") {
        "" | "retail" => cost,
        _ => market::rate(o,cost,true)?,
    };
    Ok((months,cost,price))
}

pub(crate) async fn renewal_price(s: &App, o: &V, old: &V, v: &V, a: &mut V) -> Result<plugins::UnitPrice> {
    if !renewable(old,a) || o["stale"] != false || o["metered"] == true || o["unavailable"] == true
        || !matches!(st(o,"family"), "rcs" | "rbm" | "rgs" | "ros")
        || (v.get("version").is_some() && v["version"] != o["version"])
        || v.get("trafficPackGB").is_some()
        || v.get("dataDisks").is_some_and(|d| !d.as_array().is_some_and(Vec::is_empty)) {
        return Err(conflict());
    }
    let (months,cost,price) = renewal_tariff(o,st(a,"period"))?;
    let mut disk = 0;
    if !list(&old["dataDisks"]).is_empty() {
        let facts = setting(&s.db,"rain.facts").await?;
        let (summary,monthly) = planned_disks(&old["dataDisks"],&facts[st(o,"pid")]["dataDiskRates"],1)?;
        disk = monthly.checked_mul(months).filter(|n| *n <= 1_000_000_000).ok_or_else(conflict)?;
        a["dataDisks"] = old["dataDisks"].clone();
        a["dataDiskAmount"] = json!(disk);
        a["dataDiskSummary"] = json!(summary);
    }
    for key in ["family","category","zone"] { a[key] = o[key].clone(); }
    a["supplier"] = json!(MERCHANT);
    a["ipCount"] = old["ipCount"].clone();
    Ok(plugins::UnitPrice {cost:cost+disk, setup:0, recurring:price+disk})
}

fn syncable(o: &V) -> bool {
    o["merchant"] == MERCHANT && o["active"] != false && num(o,"expires") > now()
        && matches!(st(o,"status"),"已激活" | "运行中" | "已关机")
        && matches!(st(o,"_lifecycle"),"" | "active")
        && !matches!(st(o,"state"),"terminated" | "cancelled" | "suspended")
        && st(o,"suspendReason").is_empty()
}

fn merge_snapshot(o: &mut V, info: &V, remote: i64, plan: i64) -> bool {
    merge_snapshot_at(o,info,remote,plan,now())
}

fn merge_snapshot_at(o: &mut V, info: &V, remote: i64, plan: i64, at: i64) -> bool {
    if !syncable(o) || at<num(o,"syncedAt").max(num(o,"trafficUpdated")).max(num(o,"_renewedAt")) { return false; }
    let data = &info["Data"];
    if data["ID"].as_i64().or_else(|| data["id"].as_i64()) != Some(remote)
        || data["PlanID"].as_i64().or_else(|| data["plan_id"].as_i64())
            .or_else(|| data["Plan"]["id"].as_i64()) != Some(plan) {
        return false;
    }
    if after::is(o) {
        let Ok(due)=provision::millis(&data["ExpDate"]) else{return false};
        if data["Try"]!=trial::on_trial(o){return false}
        // Store the observed expiry separately from the contract.
        o["_upDue"]=json!(due);
        after::receipt::sample(o,data,at);
    }
    let status = [st(info,"Status"),st(data,"Status"),st(data,"status"),st(data,"PowerStatus")]
        .into_iter().find(|s| !s.is_empty()).unwrap_or_default().to_ascii_lowercase();
    match status.as_str() {
        "running" | "on" | "运行中" => o["status"] = json!("运行中"),
        "stopped" | "off" | "shutdown" | "已关机" => o["status"] = json!("已关机"),
        "active" | "已激活" => o["status"] = json!("已激活"),
        _ => {}
    }
    if o["_claim"].is_string(){
        if let Some(ip)=provision::ipv4(info){o["ip"]=json!(ip)}
    }else if let Some(ip) = ["MainIP","MainIp","IP","ip","main_ip"].iter()
        .find_map(|k| st(data,k).parse::<std::net::IpAddr>().ok()) {
        o["ip"] = json!(ip.to_string());
    }
    if !after::is(o) {
        if let Some(bytes) = data["TrafficBytes"].as_u64().or_else(|| data["traffic_bytes"].as_u64()) {
            o["trafficBytes"] = json!(bytes);
        }
    }
    o["syncedAt"] = json!(at);
    true
}

pub async fn sync_instances_batch(s: &App) -> Result<(i64,i64)> {
    let Some(key) = secret("rainyun.key") else { return Ok((0,0)); };
    let rows = q("SELECT id,uid,external_id,body FROM instances WHERE pending IS NULL
        AND external_id REGEXP '^[1-9][0-9]{0,18}$'
        AND JSON_UNQUOTE(JSON_EXTRACT(body,'$.merchant'))='rainyun'
        AND JSON_UNQUOTE(JSON_EXTRACT(body,'$.status')) IN ('运行中','已激活','已关机')
        AND COALESCE(JSON_UNQUOTE(JSON_EXTRACT(body,'$._lifecycle')),'') IN ('','active')
        AND COALESCE(JSON_UNQUOTE(JSON_EXTRACT(body,'$.suspendReason')),'')=''
        AND CAST(JSON_UNQUOTE(JSON_EXTRACT(body,'$.expires')) AS SIGNED)>?
        ORDER BY COALESCE(CAST(JSON_UNQUOTE(JSON_EXTRACT(body,'$._lastRainSync')) AS UNSIGNED),0),id LIMIT 20").bind(now()).fetch_all(&s.db).await?;
    if rows.is_empty() { return Ok((0,0)); }
    allow(s,MERCHANT).await?;
    let (mut processed,mut failed) = (0,0);
    for r in rows {
        if crate::draining() { break; }
        let before: String = r.get("body");
        let external: &str = r.get("external_id");
        let mut o = parse(before.clone())?;
        // Rotate even invalid bindings and failed GETs. Never replace a concurrent edit.
        o["_lastRainSync"] = json!(now());
        let attempted = o.to_string();
        let claimed = q("UPDATE instances SET body=? WHERE id=? AND uid=? AND external_id=?
            AND pending IS NULL AND BINARY body=?")
            .bind(&attempted).bind(r.get::<&str,_>("id")).bind(r.get::<&str,_>("uid"))
            .bind(external).bind(before).execute(&s.db).await?;
        if claimed.rows_affected() != 1 { continue; }
        if !syncable(&o) || o["externalId"] != external { continue; }
        if after::is(&o) {
            match after::receipt::read_snapshot(s,r.get("id"),Some(r.get("uid")),true).await {
                Ok(true)=>processed+=1,Ok(false)=>{},Err(_)=>failed+=1,
            }
            continue;
        }
        let mut parts = st(&o,"pid").split('.');
        let (Some("ry"),Some(kind @ ("rcs"|"rbm"|"rgs"|"ros")),Some(pid),None) =
            (parts.next(),parts.next(),parts.next(),parts.next()) else { continue; };
        let (Ok(remote),Ok(plan)) = (external.parse::<i64>(),pid.parse::<i64>()) else { continue; };
        if remote <= 0 || plan <= 0 { continue; }
        let sampled_at=now();
        let result = {
            let _slot = s.remote_slots.acquire().await?;
            fetch(&format!("{kind}/{remote}/"),&V::Null,Some(&key)).await
        };
        if !result.is_ok_and(|info| merge_snapshot_at(&mut o,&info,remote,plan,sampled_at)) {
            failed += 1;
            continue;
        }
        // A suspension, transfer, refund or pending renewal during the GET wins.
        let mut t=s.db.begin().await?;
        let changed = q("UPDATE instances SET body=?,updated=? WHERE id=? AND uid=? AND external_id=?
            AND pending IS NULL AND BINARY body=?")
            .bind(o.to_string()).bind(now()).bind(r.get::<&str,_>("id")).bind(r.get::<&str,_>("uid"))
            .bind(external).bind(&attempted).execute(&mut *t).await?;
        if changed.rows_affected() == 1 {
            let old=parse(attempted)?;
            if o["_claim"].is_string() && o["ip"]!=old["ip"]{
                let rid=r.get::<&str,_>("id");
                messages::push_system_in_tx(&mut t,r.get("uid"),"order","公网地址变更",&format!("实例 {rid} 的公网地址已经更新，请前往实例页查看并更新解析。"),rid).await?;
                audit(&mut t,"worker","公网地址变更",rid,&format!("{} → {}",hash(st(&old,"ip")),hash(st(&o,"ip")))).await?;
            }
            t.commit().await?;processed += 1;
        } else { failed += 1; }
    }
    Ok((processed,failed))
}

#[cfg(test)]
mod renewal_tests {
    use super::*;
    #[test]
    fn renewal_uses_catalogue_period_and_renewal_rate() {
        let o = json!({"family":"rcs","periods":[{"code":"monthly","price":100},
            {"code":"quarterly","price":280}],"renewMode":"markup","renewValue":1000});
        assert_eq!(renewal_tariff(&o,"quarterly").unwrap(),(3,280,308));
        assert_eq!(renewal_tariff(&o,"annually").unwrap(),(12,1200,1320));
        assert!(renewal_tariff(&o,"once").is_err());
    }
    #[test]
    fn sync_never_overwrites_violation_or_termination() {
        let mut o = json!({"merchant":"rainyun","expires":now()+60000,"status":"已激活"});
        let info = json!({"Data":{"ID":7,"PlanID":3,"Status":"running","MainIP":"192.0.2.1","TrafficBytes":123}});
        assert!(!merge_snapshot(&mut o,&info,8,3));
        assert!(merge_snapshot(&mut o,&info,7,3));
        assert_eq!(o["trafficBytes"],123);
        assert_eq!(o["ip"],"192.0.2.1");
        assert_eq!(o["status"],"运行中");
        for (key,value) in [("suspendReason","violation"),("_lifecycle","terminated"),("state","terminated")] {
            let mut blocked = o.clone();
            blocked[key] = json!(value);
            let before = blocked.clone();
            assert!(!merge_snapshot(&mut blocked,&info,7,3));
            assert_eq!(blocked,before);
        }
    }
}

// The existing instance endpoint identifies the account's host and plan, but
// cannot attest the payment or the billing cycle. Independent review remains required.
pub(crate) async fn check_delivery(h:&V)->Result<()> {
    if secret("rainyun.key").is_none(){return Ok(())}
    let Ok((kind,id,plan))=traffic::binding(h) else {return Ok(())};
    let Ok(info)=get(&format!("{kind}/{id}/"),&V::Null).await else {return Ok(())};
    let mut actual=h.clone();
    if !merge_snapshot(&mut actual,&info,id,plan) || (!st(h,"ip").is_empty() && actual["ip"]!=h["ip"]) || actual["status"]=="已关机" {
        return Err(conflict())
    }
    Ok(())
}
