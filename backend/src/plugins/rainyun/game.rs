// Game servers are priced by fixed tiers inside one supplier plan. Each tier becomes
// its own product, so a customer picks a finished size just like a cloud server.
// Reserved: nothing is read, listed or sold while OPEN is false. Before opening it,
// confirm that the supplier really accepts a one-day start for these plans.
use super::*;
pub const OPEN:bool=false;
const KEYS:[&str;6]=["cpu","memory","net_in","net_out","base_disk","data_disk"];

// Only virtual machines with a fixed monthly price. Metered plans slow down once
// their allowance runs out, and panel products hand over no machine login.
pub fn tiers(p:&V)->Vec<V>{
    if p["subtype"]!="kvm"||p["charge_type"]!="elastic"||p["is_free"]==true{return vec![]}
    let rows=list(&p["config"]);
    let Some(first)=rows.first() else{return vec![]};
    let mut out:Vec<V>=vec![];
    for row in rows{
        if num(row,"cpu")<=0||cents(&row["base_price"])<=0||out.iter().any(|x|x["cpu"]==row["cpu"]){continue}
        let mut cfg=json!({});
        for k in KEYS{cfg[k]=json!(num(if row[k].is_number(){row}else{first},k));}
        if KEYS.iter().any(|k|num(&cfg,k)<=0){continue}
        let mut x=p.clone();
        for k in KEYS{x[k]=cfg[k].clone()}
        x["price"]=row["base_price"].clone();
        x["storage"]=json!(num(&cfg,"base_disk")+num(&cfg,"data_disk"));
        x["_config"]=cfg;
        out.push(x);
    }
    out
}
pub fn pid(kind:&str,p:&V)->String{
    if p["_config"].is_object(){format!("ry.{kind}.{}-{}",p["id"],p["cpu"])}else{format!("ry.{kind}.{}",p["id"])}
}
/// The price endpoint expects this nested object as JSON text.
pub fn quotable(mut query:V)->V{
    if query["config"].is_object(){query["config"]=json!(query["config"].to_string())}
    query
}
// Report system and data disk together and keep the login flag beside the machine,
// in the same shape as a cloud server.
pub fn detail(mut v:V)->V{
    let access=v["MachinePasswordAvailable"].clone();
    let d=&mut v["Data"];
    if !d.is_object(){return v}
    if let (Some(a),Some(b))=(d["BaseDisk"].as_i64(),d["DataDisk"].as_i64()){d["Disk"]=json!(a+b)}
    if access.is_boolean(){d["MachinePasswordAvailable"]=access}
    // The image id alone identifies the system when its type is not repeated here.
    if d["OsInfo"]["os_type"].is_null(){d["_osById"]=json!(true)}
    v
}
pub fn cpu(machine:&str)->(&'static str,&'static str){
    match machine{
        "14900K"=>("i9-14900K","Intel Core i9-14900K"),
        "13900K"=>("i9-13900K","Intel Core i9-13900K"),
        "5900X"=>("R9 5900X","AMD Ryzen 9 5900X"),
        "7950X"=>("R9 7950X","AMD Ryzen 9 7950X"),
        "9950X"=>("R9 9950X","AMD Ryzen 9 9950X"),
        "2666v3"=>("E5-2666 v3","Intel Xeon E5-2666 v3"),
        "G6146"=>("Gold 6146","Intel Xeon Gold 6146"),
        "P8275"=>("Platinum 8275CL","Intel Xeon Platinum 8275CL"),
        "EPYC7a23"=>("EPYC 7A23","AMD EPYC 7A23"),
        "EPYC7702"=>("EPYC 7702","AMD EPYC 7702"),
        "3495X"=>("Xeon w9-3495X","Intel Xeon w9-3495X"),
        _=>("",""),
    }
}
pub fn name(p:&V)->String{
    let short=cpu(st(p,"machine")).0;
    format!("{} · {} 核 {} GB",if short.is_empty(){st(p,"chinese")}else{short},p["cpu"],p["memory"])
}
#[cfg(test)]
pub fn fixture(id:i64,region:&str,stock:i64)->V{
    json!({"id":id,"region":region,"line":"single","subtype":"kvm","plan_name":"large","machine":"14900K","charge_type":"elastic","chinese":"I9 14900K","is_free":false,"is_selling":true,"ip_prices":{"":60},"ip_selling":[""],"available_stock":stock,"config":[
        {"cpu":0,"memory":2,"net_in":100,"net_out":5,"base_disk":30,"data_disk":20,"cpu_min":1,"cpu_max":6},
        {"cpu":2,"memory":4,"net_out":10,"base_price":160},{"cpu":4,"memory":8,"net_out":15,"base_price":280}]})
}
#[test]
fn fixed_tiers(){
    let p=fixture(349,"cn-wz1",3);
    let rows=tiers(&p);
    assert_eq!(rows.iter().map(|r|pid("rgs",r)).collect::<Vec<_>>(),["ry.rgs.349-2","ry.rgs.349-4"]);
    assert_eq!(rows[1]["_config"],json!({"cpu":4,"memory":8,"net_in":100,"net_out":15,"base_disk":30,"data_disk":20}));
    let item=plans("rgs",&rows[1],&json!([{"id":8,"region":"cn-wz1","subtype":"kvm","is_available":true,"os_type":"linux","chinese_name":"Debian 12"}])).unwrap();
    assert_eq!((&item["pid"],&item["name"],&item["spec"],&item["guide"]),(&json!("ry.rgs.349-4"),&json!("i9-14900K · 4 核 8 GB"),&json!("4 核 · 8 GB 内存 · 50 GB 硬盘 · 15 Mbps"),&json!(28000)));
    assert_eq!(list(&item["options"]).iter().map(|o|st(o,"key")).collect::<Vec<_>>(),["os","ip"]);
    assert_eq!(item["_trialSpec"]["Disk"],50);
    for (k,v) in [("charge_type",json!("elastic_dynamic")),("subtype",json!("mcsm")),("config",json!([]))]{
        let mut other=p.clone();other[k]=v;assert!(tiers(&other).is_empty());
    }
    let seen=detail(json!({"MachinePasswordAvailable":true,"Data":{"BaseDisk":30,"DataDisk":20}}));
    assert!(seen["Data"]["Disk"]==50&&seen["Data"]["MachinePasswordAvailable"]==true&&seen["Data"]["_osById"]==true);
    assert_eq!(quotable(json!({"config":{"cpu":2}}))["config"],"{\"cpu\":2}");
}
