//! Provider-specific traffic tiers, resource binding and one-shot submission.
//! The caller owns authorization, idempotency, ledger holds and reconciliation.
use super::*;

pub(super) fn binding(local: &V) -> Result<(String, i64, i64)> {
    let mut parts = st(local, "pid").split('.');
    let (Some("ry"), Some(family @ ("rcs" | "rbm")), Some(pid), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(missing());
    };
    let remote = st(local, "externalId").parse::<i64>().unwrap_or_default();
    let plan = pid.parse::<i64>().unwrap_or_default();
    if remote <= 0
        || plan <= 0
        || local["merchant"] != MERCHANT
        || num(local, "expires") <= now()
        || !matches!(st(local, "status"), "已激活" | "运行中" | "已关机")
    {
        return Err(bad("当前实例不支持加购流量"));
    }
    Ok((family.to_owned(), remote, plan))
}
pub async fn inspect(s: &App, local: &V) -> Result<V> {
    let (kind, remote, plan) = binding(local)?;
    allow(s, MERCHANT).await?;
    let _slot = s.remote_slots.try_acquire().map_err(|_| upstream())?;
    let path = format!("{kind}/{remote}/");
    let (info, plans) = tokio::try_join!(get(&path, &V::Null), public_plans(&kind))?;
    let data = &info["Data"];
    if data["ID"].as_i64().or_else(|| data["id"].as_i64()) != Some(remote)
        || data["PlanID"]
            .as_i64()
            .or_else(|| data["plan_id"].as_i64())
            .or_else(|| data["Plan"]["id"].as_i64())
            != Some(plan)
    {
        return Err(conflict());
    }
    let p = vals(&plans)?
        .iter()
        .find(|p| num(p, "id") == plan)
        .ok_or_else(missing)?;
    if data["Plan"]["charge_type"]
        .as_str()
        .is_some_and(|k| k != "package_traffic")
    {
        return Err(conflict());
    }
    if data["Plan"]["traffic_price"].is_object() && packs(&data["Plan"]) != packs(p) {
        return Err(conflict());
    }
    let remaining = data["TrafficBytes"]
        .as_i64()
        .or_else(|| data["traffic_bytes"].as_i64());
    Ok(json!({"packs":packs(p),"remaining":remaining}))
}

pub struct TrafficCharge(reqwest::RequestBuilder);
impl TrafficCharge {
    // Bind the only permitted target before freezing funds. No I/O until submit.
    pub fn prepare(local: &V, gb: i64) -> Result<Self> {
        let (family, remote, _) = binding(local)?;
        if gb <= 0 {return Err(bad("请选择有效流量包"));}
        let mut token = reqwest::header::HeaderValue::from_str(
            &secret("rainyun.key").ok_or_else(upstream)?)?;
        token.set_sensitive(true);
        let request = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()?
            .post(format!("https://api.v2.rainyun.com/product/{family}/{remote}/traffic/charge"))
            .header("X-Api-Key", token)
            .json(&json!({"traffic_in_gb":gb}));
        Ok(Self(request))
    }

    pub async fn submit(self) -> Result<()> {
        let receipt: V = self.0.send().await?.error_for_status()?.json().await?;
        anyhow::ensure!(
            receipt["code"] == 200 && receipt["data"] == "ok",
            "receipt needs review"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packs_are_typed_and_sorted() {
        let mut plan = json!({"charge_type":"package_traffic","traffic_price":{"100":25,"20":5.5,"0":4,"NaN":23,"32":-2}});
        assert_eq!(
            json!(packs(&plan)),
            json!([{"gb":20,"fen":550},{"gb":100,"fen":2500}])
        );
        plan["charge_type"] = json!("package");
        assert!(packs(&plan).is_empty());
    }
    #[test]
    fn only_mapped_active_instances() {
        let mut r = json!({"pid":"ry.rcs.123","merchant":"rainyun","externalId":"42","expires":now()+20000,"status":"运行中"});
        assert_eq!(binding(&r).unwrap(), ("rcs".into(), 42, 123));
        for pid in ["ry.rcs.123/", "ry.ros.123", "ry.rbm.0", "ry.rcs.123.45"] {
            r["pid"] = json!(pid);
            assert!(binding(&r).is_err())
        }
    }
}
