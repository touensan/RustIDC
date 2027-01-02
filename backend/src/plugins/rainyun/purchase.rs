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
        "rgs" if o["_trialSpec"]["config"].is_object() => {
            args["config"]=o["_trialSpec"]["config"].clone();
            args["pay_mode"]=json!("month");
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
            query=game::quotable(query);
        }
        a["_fulfilment"]=json!({"family":k,"create":create});
        if v["customerTrial"]==true {
            if v.get("trafficPackGB").is_some() || !list(&v["dataDisks"]).is_empty(){return Err(bad("试用不含附加服务"))}
            let _slot=s.remote_slots.acquire().await?;
            return trial::quote(o,a,None).await
        }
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
        let unit=if o["_shelf"]==true{
            let price=catalog::retail(o,standard,months)?;
            a["charges"]=if price==standard{split(&public,base.as_ref(),standard)}else{json!({"package":price})};
            price
        }else if o["mode"]=="retail" {
            a["charges"]=split(&public,base.as_ref(),standard);
            standard
        } else { market::rate(o,cost,false)? };
        if unit < cost
            && !pricing::verify_runtime_loss_consent(&s.db,MERCHANT,Some(st(o,"id")),cost,unit).await?
        {
            return Err(fail(409,"PRICE_CHANGED","此配置的售价需要商家复核"));
        }
        if o["afterSale"]["enabled"]==true{
            if fee!=0 || once!=0 || !matches!(months,1|3|6|12) || unit<=0{return Err(bad("售后期只支持基础配置，订单金额须高于扣费"))}
            let mut cfg=o.clone();
            cfg["rainTrial"]=o["afterSale"].clone();
            cfg["rainTrial"]["price"]=json!(unit);
            cfg["_trialCap"]=json!(1000000000);
            a["afterSale"]=o["afterSale"].clone();
            a["_months"]=json!(months);
            let table=setting(&s.db,after::TIERS).await?;
            if !after::matches(o,&table){return Err(bad("售后规则已变更，请联系商家"))}
            let bps=num(&table,"reserveBps").clamp(0,10000);
            a["_renewReserve"]=json!(cost+(cost*bps+9999)/10000);

            a["_reserveBps"]=json!(bps);
            a["_nominalBytes"]=json!(num(&setting(&s.db,"rain.facts").await?[st(o,"pid")],"traffic").saturating_mul(1073741824));
            a["_fulfilment"]["create"]["duration"]=json!(1);
            let result=trial::quote(&cfg,a,None).await?;
            a["_afterCost"]=json!(result.cost);
            a["_trialCap"]=json!(result.cost+num(&table,"toleranceFen"));
            let deduction=after::disclose(&mut a["afterSale"],result.cost,unit)?;
            if o["_shelf"]==true&&(deduction<result.cost||unit<result.cost+cost){return Err(bad("此配置价格需复核，请更换套餐"))}
            if deduction>=unit{return Err(bad("折旧费已达到实付金额，无法提供售后退款，请联系商家"))}
            a["rainTrial"]=V::Null;
            return Ok(result)
        }
        Ok(UnitPrice { cost:cost+fee, setup:once, recurring:unit+fee })
    }
}

// Display-only totals for every term of one configuration. Public tariffs only,
// so these reads never spend the merchant key's allowance. Checkout re-quotes.
static TARIFFS:std::sync::Mutex<BTreeMap<String,(i64,i64)>>=std::sync::Mutex::new(BTreeMap::new());
static READS:tokio::sync::Semaphore=tokio::sync::Semaphore::const_new(6);
const TARIFF_MS:i64=600000;
async fn tariff(kind:&str,query:V)->Option<i64>{
    let key=format!("{kind}{query}");
    let hit=||TARIFFS.lock().unwrap_or_else(|e|e.into_inner()).get(&key).filter(|(_,until)|*until>now()).map(|(fen,_)|*fen);
    if let Some(fen)=hit(){return Some(fen)}
    let _slot=READS.acquire().await.ok()?;
    if let Some(fen)=hit(){return Some(fen)}
    let fen=cents(&fetch(&format!("{kind}/price"),&query,None).await.ok()?["price"]);
    if !(1..=1_000_000_000).contains(&fen){return None}
    let mut rows=TARIFFS.lock().unwrap_or_else(|e|e.into_inner());
    if rows.len()>=4000{rows.clear()}
    rows.insert(key,(fen,now()+TARIFF_MS));
    Some(fen)
}
pub async fn terms(s:&App,v:&V)->Result<V>{
    let mut o=market::fetch(s,field(v,"offerId",40)?).await?;
    if o["merchant"]!=MERCHANT||!trial::machine(st(&o,"family"))||!after::is(&o)||o["active"]!=true||o["stale"]!=false
        ||!commerce_ops::visible(&o,true){return Err(missing())}
    if v["version"]!=o["version"]{return Err(fail(409,"STALE","套餐库存或配置已更新，请刷新后重新选择"))}
    let (options,_)=options(s,&o).await?;
    validate(&options,&v["options"])?;
    o["options"]=options;
    let a=json!({"options":v["options"],"ipCount":1});
    let mut jobs=tokio::task::JoinSet::new();
    for p in list(&periods(&o)){
        let (code,months)=(st(p,"code").to_owned(),num(p,"months"));
        let mut query=game::quotable(parameters(&o,&a,months)?);
        query["scene"]=json!("create");query["ignore_agent"]=json!(true);
        let kind=trial::kind(st(&o,"pid"))?;
        jobs.spawn(async move{(code,months,tariff(kind,query).await)});
    }
    let mut out=json!({});
    while let Some(job)=jobs.join_next().await{
        let (code,months,fen)=job?;
        if let Some(price)=fen.and_then(|n|catalog::retail(&o,n,months).ok()){out[code]=json!(price)}
    }
    Ok(json!({"terms":out,"version":o["version"]}))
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
        let tier=json!({"family":"rgs","remote":1,"_trialSpec":{"config":{"cpu":4}}});
        assert_eq!(parameters(&tier,&json!({"options":{"ip":"ipv4"}}),3).unwrap(),json!({"plan_id":1,"duration":3,"with_eip_num":1,"config":{"cpu":4},"pay_mode":"month"}));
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
