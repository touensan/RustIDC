//! Built-in supply plugins. Selection and pricing are dispatched only from
//! server-owned offer metadata. Customer input cannot choose a transport.
use crate::*;
pub mod mofang;
pub mod transfer;
pub mod rainyun;

pub struct UnitPrice {
    pub cost: i64,
    pub setup: i64,
    pub recurring: i64,
}
pub trait SupplyPlugin {
    async fn selection(s: &App, offer: &V) -> Result<V>;
    async fn price(s: &App, offer: &mut V, request: &V, line: &mut V) -> Result<UnitPrice>;
}

enum Driver { Mofang, Rainyun }
fn driver(s: &App, o: &V) -> Result<Driver> {
    match st(o, "merchant") {
        rainyun::MERCHANT => Ok(Driver::Rainyun),
        id if connections::dynamic(id) || !id.is_empty() && id == s.merchant => Ok(Driver::Mofang),
        _ => Err(missing()),
    }
}

pub async fn selection(s: &App, id: &str) -> Result<V> {
    let o = market::fetch(s, id).await?;
    if connections::dynamic(st(&o,"merchant")) {connections::active(&mut s.db.begin().await?,st(&o,"merchant")).await?;}
    if !commerce_ops::visible(&o, true) { return Err(missing()); }
    match driver(s, &o)? {
        Driver::Mofang => mofang::Mofang::selection(s, &o).await,
        Driver::Rainyun => rainyun::Rainyun::selection(s, &o).await,
    }
}

pub async fn price(s: &App, o: &mut V, request: &V, line: &mut V) -> Result<UnitPrice> {
    if request.get("trafficPackGB").is_some()
        && (o["merchant"] != rainyun::MERCHANT || !matches!(st(o,"family"), "rcs" | "rbm")
            || o["charge"] != "package_traffic" || !line["instanceId"].is_null()) {
        return Err(bad("此套餐不支持加购流量包"));
    }
    if request.get("dataDisks").is_some_and(|d| !d.as_array().is_some_and(Vec::is_empty))
        && (o["merchant"] != rainyun::MERCHANT || o["family"] != "rcs" || !line["instanceId"].is_null()) {
        return Err(bad("此商品不支持添加独立数据盘"));
    }
    match driver(s, o)? {
        Driver::Rainyun => rainyun::Rainyun::price(s, o, request, line).await,
        Driver::Mofang => mofang::Mofang::price(s, o, request, line).await,
    }
}
