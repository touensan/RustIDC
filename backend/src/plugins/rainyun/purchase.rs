//! Normalize each product's purchase fields once for pricing and fulfilment.
//! Only GETs are sent. The paid job contains the operator's creation instructions.
use super::*;
use crate::plugins::{SupplyPlugin, UnitPrice};

pub struct Rainyun;

fn duration(o: &V, a: &V) -> Result<i64> {
    list(&periods(o)).iter().find(|p| p["code"] == a["period"])
        .map(|p| num(p, "months"))
        .ok_or_else(|| bad("请选择有效购买时长"))
}

pub(super) fn parameters(o: &V, a: &V, months: i64) -> Result<V> {
    let k = st(o, "family");
    let opts = &a["options"];
    let mut args = json!({"plan_id":o["remote"],"duration":months});
    if k == "ros" { return Ok(args); }
    args["with_eip_num"] = json!(ip_count(o,a)?);
    let flag = st(opts,"ip");
    if !matches!(flag, ""|"nat"|"ipv4") { args["with_eip_flags"]=json!(flag); }
    match k {
        "rcs" if opts["disk_type"].is_string() => {
            args["disk_type"]=opts["disk_type"].clone();
            args["add_disk_size"]=json!(st(opts,"add_disk_size").parse::<i64>()?);
        }
        "rgs" => {
            let mut cfg = json!({});
            for opt in list(&o["options"]).iter().filter(|v| v["kind"] == "range") {
                let key = st(opt, "key");
                cfg[key] = json!(st(opts, key).parse::<i64>()?);
            }
            args["config"]=cfg;
            args["pay_mode"]=json!("month");
        }
        "rbm"|"rcs" => (),
        _ => return Err(unavailable()),
    }
    Ok(args)
}

// The system disk belongs to the host. Data disks are separate EDisk actions
// on that instance, billed here for the same term and repeated per machine.
fn disks(a: &mut V, input: &V, rates: &V, months: i64) -> Result<i64> {
    let count = num(a,"quantity");
    let (summary, monthly) = planned_disks(input, rates, count)?;
    let total = monthly.checked_mul(months).filter(|n| (1..=1_000_000_000).contains(n))
        .ok_or_else(|| bad("数据盘费用超出允许范围"))?;
    let actions: Vec<_> = list(input).iter().map(|d|
        json!({"type":"create","action":{"size_in_gb":d["gb"],"disk_type":d["kind"],"backup":false,"tag":""}})
    ).collect();
    a["_fulfilment"]["edisk"]=json!({"actions":actions});
    a["dataDisks"]=input.clone();
    a["dataDiskSummary"]=json!(summary);
    a["dataDiskAmount"]=json!(total);
    Ok(total/count)
}

// One additional pack per machine at activation, independent of the host term.
pub(crate) fn pack_fee(facts: &V, gb: i64) -> Result<i64> {
    list(&facts["packs"]).iter()
        .find(|p| gb > 0 && num(facts, "traffic") > 0 && num(p, "gb") == gb)
        .map(|p| num(p, "fen")).filter(|n| (1..=100_000_000).contains(n))
        .ok_or_else(|| bad("流量包已更新，请重新选择"))
}

fn traffic(a: &mut V, facts: &V, gb: i64) -> Result<i64> {
    let fee = pack_fee(facts, gb)?;
    a["trafficPackGB"] = json!(gb);
    a["trafficPackAmount"] = json!(fee * num(a, "quantity"));
    a["_fulfilment"]["traffic"] = json!({"traffic_in_gb":gb});
    Ok(fee)
}

fn split(public: &V, base: Option<&V>, standard: i64) -> V {
    let detail = &public["detail"]["per_scene"];
    let ip = cents(&detail["create_eip"]) + cents(&detail["eip"]);
    let extra = base.map_or(0, |p| standard - cents(&p["price"]));
    // Never invent an allocation if a tariff cannot be reconciled.
    if ip < 0 || extra < 0 || ip + extra >= standard
        || cents(&detail["create"]) + ip != standard {
        return json!({"package":standard});
    }
    json!({"package":standard-ip-extra,"ip":ip,"expansion":extra})
}

impl SupplyPlugin for Rainyun {
    async fn selection(s: &App, o: &V) -> Result<V> { super::selection(s, o).await }
    async fn price(s: &App, o: &mut V, v: &V, a: &mut V) -> Result<UnitPrice> {
        if !a["instanceId"].is_null() || o["active"] != true || o["stale"] != false
            || v["version"] != o["version"] { return Err(conflict()); }
        if o["stock"].as_i64().is_some_and(|x| x < num(a,"quantity")) {
            return Err(fail(409,"SOLD_OUT","当前库存不足"));
        }
        if o["metered"]==true { return Err(bad("该服务暂仅提供目录展示")); }
        let (options,rates)=options(s,o).await?;
        validate(&options,&a["options"])?;
        o["options"]=options;
        a["ipCount"]=json!(ip_count(o,v)?);
        a["supplier"]=json!(MERCHANT);
        for key in ["family","category","zone"] { a[key]=o[key].clone(); }
        let months=duration(o,a)?;
        let k=st(o,"family");
        if !matches!(k,"rcs"|"rgs"|"rbm"|"ros") {
            let cost=num(o,"cost");
            let recurring = market::rate(o,cost,false)?;
            if recurring < cost && !pricing::verify_runtime_loss_consent(&s.db,MERCHANT,Some(st(o,"id")),cost,recurring).await? {
                return Err(fail(409,"PRICE_CHANGED","此配置的售价需要商家复核"));
            }
            return Ok(UnitPrice{cost, setup:0, recurring});
        }
        let mut query=parameters(o,a,months)?;
        let mut create=query.clone();
        if let Some(os)=a["options"]["os"].as_str() {
            create["os_id"]=json!(os.parse::<u64>().map_err(|_|bad("请选择有效系统镜像"))?);
        }
        if k=="rgs" {
            let info=setting(&s.db,"rain.facts").await?;
            create["subtype"]=info[st(o,"pid")]["platform"].clone();
            query["config"]=json!(query["config"].to_string());
        }
        a["_fulfilment"]=json!({"family":k,"create":create});
        let fee=if list(&v["dataDisks"]).is_empty() && v.get("dataDisks").is_none_or(V::is_array) {
            0
        } else { disks(a,&v["dataDisks"],&rates,months)? };
        let once = if v.get("trafficPackGB").is_some() {
            let facts = setting(&s.db, "rain.facts").await?;
            traffic(a, &facts[st(o,"pid")], num(v,"trafficPackGB"))?
        } else { 0 };
        let _slot=s.remote_slots.acquire().await?;
        query["scene"]=json!("create");
        let path=format!("{k}/price");
        let mut retail=query.clone();
        retail["ignore_agent"]=json!(true);
        let reference=async {
            if num(&retail,"add_disk_size")<=0 || o["mode"]!="retail" {return None;}
            let mut base=retail.clone();
            base["add_disk_size"]=json!(0);
            get(&path,&base).await.ok()
        };
        let (cost,public,base)=tokio::join!(get(&path,&query),get(&path,&retail),reference);
        let cost=cents(&cost?["price"]);
        let public=public?;
        let standard=cents(&public["price"]);
        if !(1..=1_000_000_000).contains(&cost) || !(1..=1_000_000_000).contains(&standard) {
            return Err(unavailable());
        }
        let unit=if o["mode"]=="retail" {
            a["charges"]=split(&public,base.as_ref(),standard);
            standard
        } else { market::rate(o,cost,false)? };
        if unit < cost
            && !pricing::verify_runtime_loss_consent(&s.db,MERCHANT,Some(st(o,"id")),cost,unit).await?
        {
            return Err(fail(409,"PRICE_CHANGED","此配置的售价需要商家复核"));
        }
        Ok(UnitPrice { cost:cost+fee, setup:once, recurring:unit+fee })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_and_volume_payloads() {
        let o=json!({"family":"rcs","remote":23,"zone":"cn-cq1"});
        let mut a=json!({"period":"quarterly","quantity":2,"ipCount":2,
            "options":{"disk_type":"ssd","add_disk_size":"20","ip":"ipv4"}});
        let months=duration(&o,&a).unwrap();
        let create=parameters(&o,&a,months).unwrap();
        assert_eq!(create,json!({"plan_id":23,"duration":3,"disk_type":"ssd","add_disk_size":20,"with_eip_num":2}));
        let rates=json!([{"id":"ssd","name":"SSD","fen":40,"min":10,"step":5,"max":250}]);
        let disk=json!({"kind":"ssd","gb":35});
        assert_eq!(disks(&mut a,&json!([disk]),&rates,months).unwrap(),4200);
        assert_eq!(a["dataDiskAmount"],8400);
        assert_eq!(a["_fulfilment"]["edisk"]["actions"][0]["action"]["size_in_gb"],35);
        assert!(disks(&mut a,&json!(vec![&disk;4]),&rates,months).is_err());
        assert!(disks(&mut a,&json!([disk]),&rates,i64::MAX).is_err());
    }
    #[test]
    fn game_and_bare_metal() {
        let g=json!({"family":"rgs","remote":1,"options":[{"kind":"range","key":"data_disk"}]});
        let a=json!({"options":{"data_disk":"15","ip":"nat"}});
        let game=parameters(&g,&a,6).unwrap();
        assert_eq!(game["config"]["data_disk"],15);
        assert_eq!(game["pay_mode"],"month");
        let bare=parameters(&json!({"family":"rbm","remote":5}),&json!({"options":{"ip":"ipv4"}}),1).unwrap();
        assert_eq!(bare,json!({"plan_id":5,"duration":1,"with_eip_num":1}));
    }
    #[test]
    fn extra_traffic_is_once_per_unit() {
        let facts=json!({"traffic":50,"packs":[{"gb":20,"fen":2000},{"gb":100,"fen":0}]});
        let mut a=json!({"quantity":2,"period":"quarterly","_fulfilment":{"create":{}}});
        assert_eq!(traffic(&mut a,&facts,20).unwrap(),2000);
        assert_eq!(a["trafficPackAmount"],4000);
        assert_eq!(a["_fulfilment"]["traffic"]["traffic_in_gb"],20);
        for gb in [-1,0,50,100] { assert!(pack_fee(&facts,gb).is_err()); }
        assert!(pack_fee(&V::Null,20).is_err());
    }
    #[test]
    fn price_breakdown() {
        let p=json!({"detail":{"per_scene":{"create":170.1,"create_eip":13.5,"eip":15}}});
        assert_eq!(split(&p,Some(&json!({"price":185.1})),19860),json!({"package":15660,"ip":2850,"expansion":1350}));
        assert_eq!(split(&p,None,17000),json!({"package":17000}));
    }
}
