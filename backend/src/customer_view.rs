// Fields allowed to leave the console boundary in a managed catalogue.
// The order body, fulfilment data and administrator views keep the full record.
use super::*;
fn fields(v:&mut V,names:&str){
    if let Some(obj)=v.as_object_mut(){obj.retain(|k,_|names.split_ascii_whitespace().any(|name|name==k))}
}
fn policy(v:&mut V){
    if let Some(p)=v.get_mut("afterSale"){
        fields(p,"enabled minutes text version fee channel acceptedAt stage orderId deadline receipt monthlyGB firstDayGB confirmedAt confirmedBy");
    }
}
pub fn line(v:&mut V){
    fields(v,"name offerId offerName version period periodDays options quantity type region spec description instanceId family category ipCount dataDisks dataDiskSummary dataDiskAmount trafficPackGB trafficPackAmount charges listPrice listAmount payRateBps discountSource image summary quoteId unitRecurring unitSetup currency amount expiresAt afterSale cartId couponCode discountFen unitPricesFen invoice amountFen listTotal");
    policy(v)
}
pub fn instance(v:&mut V){
    fields(v,"id name offerId type family ipCount region spec image created options quantity auto trafficBytes trafficUpdated trafficToday trafficReset status powerStatus capabilities period expires ip hostUser maintenance listing policy pending suspendReason lifecycleVersion afterSale initialTrafficGB dataDisks dataDiskSummary stockRate renewPeriod trafficUsedBytes");
    policy(v)
}
pub fn offer(v:&mut V){
    let out=v["stock"]==0;
    // The series code stays private. Only its customer-facing name leaves.
    if st(v,"cpuLabel").is_empty(){v["cpuLabel"]=json!(rain::cpu_label(v));}
    let note=v["trialNote"].clone();
    fields(v,"id name presentation description region version stock periods options spec category group family line charge cpuLabel networkTags metered recommended requireKyc afterSale hardware configurable ipLimit");
    v["soldOut"]=json!(out);
    v["purchaseNote"]=note;
    policy(v);
    if let Some(h)=v.get_mut("hardware"){
        fields(h,"in out traffic packs storage ipRates dedicated disks media backup diskRates dataDiskRates gpu cores memoryGB");
    }
}
pub fn identity(mut v:V)->V{
    if rain::after::only(){
        if let Some(o)=v.as_object_mut(){
            for (from,to) in [("provider","method"),("providers","methods")]{
                if let Some(a)=o.remove(from){o.insert(to.into(),a);}
            }
        }
    }
    v
}
pub fn restricted(text:&str,rules:&V)->bool{
    let s=text.to_lowercase();
    rules["blockedWords"].as_array().into_iter().flatten().filter_map(V::as_str).any(|word|!word.is_empty()&&s.contains(&word.to_lowercase()))
}
pub fn fault(code:&str,msg:&str)->bool{
    ["RAIN","TRIAL","UPSTREAM","SUPPLIER","PROVIDER"].iter().any(|p|code.contains(*p))||
    ["上游","供应商","试用","转正","进货","代理"].iter().any(|p|msg.contains(*p))
}
#[test]
fn separate_public_records(){
    let mut row=json!({"name":"A","stock":0,"supplier":"x","pid":88,"merchant":"m","trialIp":"flag","afterSale":{"enabled":true,"strict":true,"ratioBps":10,"text":"a"}});
    offer(&mut row);
    assert_eq!(row,json!({"name":"A","stock":0,"cpuLabel":"","soldOut":true,"purchaseNote":null,"afterSale":{"enabled":true,"text":"a"}}));
    assert!(restricted("image EXAMPLE",&json!({"blockedWords":["Example"]})));
    let mut row=json!({"name":"A","stock":14,"machine":"G6v2","zone":"cn-x"});
    offer(&mut row);
    assert_eq!((&row["stock"],&row["cpuLabel"]),(&json!(14),&json!("Intel Xeon Gold 第二代")));
    assert!(row.get("machine").is_none()&&row.get("zone").is_none());
    // A physical machine keeps its model with the hardware facts.
    let mut row=json!({"name":"A","stock":1,"family":"rbm","hardware":{"model":"2650v4","out":50}});
    offer(&mut row);
    assert!(row["cpuLabel"]=="双路 Intel Xeon E5-2650 v4"&&row["hardware"].get("model").is_none());
    for f in [instance,line]{
        let mut r=json!({"id":"a","externalId":"42","provider":"p","_credential":"private","plan_id":87,"name":"Customer","rainMode":"trial","afterSale":{"enabled":true,"deadline":70,"productType":"rcs"}});
        f(&mut r);
        assert_eq!(r["name"],"Customer");
        assert_eq!(r["afterSale"],json!({"enabled":true,"deadline":70}));
        for k in ["externalId","provider","plan_id","_credential","rainMode"]{assert!(r.get(k).is_none())}
    }
}
