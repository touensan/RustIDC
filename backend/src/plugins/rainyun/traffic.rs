//! Provider-specific traffic tiers, resource binding and one-shot submission.
//! The caller owns authorization, idempotency, ledger holds and reconciliation.
use super::*;

pub(super) fn binding(local: &V) -> Result<(String, i64, i64)> {
    let (family, plan) = trial::target(st(local, "pid")).map_err(|_| missing())?;
    let remote = st(local, "externalId").parse::<i64>().unwrap_or_default();
    if remote <= 0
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
    // Game servers are not limited by traffic, so there is nothing to top up.
    if kind == "rgs" { return Err(missing()); }
    allow(s, MERCHANT).await?;
    let _slot = s.remote_slots.try_acquire().map_err(|_| upstream())?;
    let path = format!("{kind}/{remote}/");
    let (info, plans) = tokio::try_join!(get(&path, &V::Null), public_plans(&kind))?;
    let data = &info["Data"];
    if after::is(local) && data["Try"] != trial::on_trial(local) {
        return Err(conflict());
    }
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

// What is known after the one request. Only an explicit refusal is safe to release.
pub enum Charged { Done, Refused, Unknown }
pub struct TrafficCharge(String, i64);
impl TrafficCharge {
    // Bind the only permitted target before freezing funds. No I/O until submit.
    pub fn prepare(local: &V, gb: i64) -> Result<Self> {
        ensure_writes()?;
        let (family, remote, _) = binding(local)?;
        if gb <= 0 || family=="rgs" {return Err(bad("请选择有效流量包"));}
        Ok(Self(format!("product/{family}/{remote}/traffic/charge"),gb))
    }

    pub async fn submit(self) -> Charged {
        if ensure_writes().is_err()||!after::allowed(){return Charged::Refused}
        let mut status=V::Null;
        let sent=provision::request_status(&self.0,&V::Null,Some(&json!({"traffic_in_gb":self.1})),&mut status,false).await;
        outcome(sent.is_ok(),&status)
    }
}
fn outcome(ok:bool,status:&V)->Charged{
    if ok{return Charged::Done}
    // A business code with a client error means the request was read and declined.
    let http=num(status,"http");
    if status["code"].as_i64().is_some_and(|c|c!=200)&&((400..500).contains(&http)&&!matches!(http,408|429|444)||http==200){return Charged::Refused}
    Charged::Unknown
}
/// The operator pays from a prepaid balance, so an empty one must not take orders.
pub async fn affordable(fen:i64)->bool{provision::balance().await.is_ok_and(|n|n>=fen)}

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
    fn only_a_refusal_releases_the_hold() {
        assert!(matches!(outcome(true,&V::Null),Charged::Done));
        for (http,code) in [(400,json!(70003)),(403,json!(30093)),(200,json!(500))]{
            assert!(matches!(outcome(false,&json!({"http":http,"code":code})),Charged::Refused));
        }
        for (http,code) in [(444,V::Null),(502,V::Null),(500,json!(1)),(429,json!(429)),(400,V::Null)]{
            assert!(matches!(outcome(false,&json!({"http":http,"code":code})),Charged::Unknown));
        }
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
