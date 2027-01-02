use crate::*;
use super::{SupplyPlugin, UnitPrice};
pub mod provider;
pub mod remote;
pub struct Mofang;
impl SupplyPlugin for Mofang {
    async fn selection(s: &App, o: &V) -> Result<V> {
        let public = market::public_display(s,o.clone()).await?;
        Ok(json!({"version":public["version"],"periods":public["periods"],"options":public["options"]}))
    }
    async fn price(s: &App, o: &mut V, _: &V, a: &mut V) -> Result<UnitPrice> {
        let renew = !a["instanceId"].is_null();
        let (cost, setup) = wholesale(s, o, a, renew).await?;
        let recurring = market::rate(o, cost, renew)?;
        if recurring < cost && !pricing::verify_runtime_loss_consent(&s.db,pricing::supplier(o),Some(st(o,"id")),cost,recurring).await? {
            return Err(fail(409,"PRICE_CHANGED","此配置的售价需要商家复核"));
        }
        Ok(UnitPrice { cost, setup, recurring })
    }
}
pub async fn wholesale(s: &App, o: &V, v: &V, renew: bool) -> Result<(i64, i64)> {
    if (o["merchant"] != s.merchant && !connections::dynamic(st(o,"merchant"))) || o["stale"] != false || !renew && o["active"] != true {
        return Err(conflict());
    }
    if !renew && o["stock"].as_i64().is_some_and(|x| x < num(v, "quantity")) {
        return Err(fail(409, "SOLD_OUT", "当前库存不足"));
    }
    let _slot = s.remote_slots.acquire().await?;
    if connections::dynamic(st(o,"merchant")) {
        return connections::quote(s,o,v).await
    }
    #[cfg(feature = "lab")]
    {
        if v["options"]["1"] != "1" || v["period"] != "monthly" {
            return Err(bad("无效选项"));
        }
        Ok((990, 0))
    }
    #[cfg(not(feature = "lab"))]
    {
        let p = s.up.as_ref().ok_or_else(upstream)?;
        if renew {
            let input = json!({"externalId":v["externalId"],"period":v["period"],"pid":o["pid"],"before":v["before"]});
            let r = remote::run(p, "renew_quote", &input)
                .await
                .map_err(|_| fail(422, "CAPABILITY_UNAVAILABLE", "暂时无法续费"))?;
            return Ok((num(&r, "cost"), 0));
        }
        let r = p
            .quote(o, v)
            .await
            .map_err(|_| fail(422, "QUOTE_INVALID", "该配置暂不可用，请检查库存和选项"))?;
        Ok((num(&r, "unitRecurring"), num(&r, "unitSetup")))
    }
}
pub mod owned;
