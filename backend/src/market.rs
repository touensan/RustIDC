use super::*;
pub async fn catalog(s: &App) -> Result<V> {
    #[cfg(feature = "lab")]
    {
        let _ = s;
        Ok(
            json!({"items":[{"pid":"2071","name":"回归云主机","group":"云服务器","type":"dcimcloud"}],"reported":1}),
        )
    }
    #[cfg(not(feature = "lab"))]
    {
        s.up.as_ref()
            .ok_or_else(upstream)?
            .catalog()
            .await
            .map_err(|_| upstream())
    }
}
async fn config(s: &App, pid: &str) -> Result<V> {
    #[cfg(feature = "lab")]
    {
        let _ = s;
        Ok(
            json!({"pid":pid,"name":"云主机","region":"香港","description":"隔离业务验证","spec":"1C 1G","stock":10,
 "periods":[{"code":"monthly","months":1,"label":"月付","price":990}],
 "options":[{"key":"1","label":"镜像","kind":"select","default":"1","values":[{"id":"1","label":"Debian 12"}]}]}),
        )
    }
    #[cfg(not(feature = "lab"))]
    {
        s.up.as_ref()
            .ok_or_else(upstream)?
            .config(pid)
            .await
            .map_err(|_| fail(422, "CONFIG", "暂不支持该商品或上游配置不可用"))
    }
}
pub(crate) fn apply_remote(o: &mut V, t_new: Option<V>, merchant: &str) -> bool {
    let mut needs_review = true;
    o["unavailable"] = json!(t_new.is_none() || o["merchant"] != merchant);
    if let Some(new) = t_new {
        needs_review = o["options"] != new["options"]
            || o["periods"] != new["periods"]
            || o["merchant"] != merchant;
        for k in ["periods", "stock", "options", "spec", "_private"] {
            o[k] = new[k].clone()
        }
    }
    if needs_review {
        o["stale"] = json!(true);
        o["active"] = json!(false);
    }
    needs_review
}
pub async fn sync(s: &App, uid: &str) -> Result<V> {
    let _slot = s.remote_slots.acquire().await?;
    let c = catalog(s).await?;
    if vals(&c["items"])?.is_empty() {
        return Err(upstream());
    }
    let mut t = s.db.begin().await?;
    save(&mut t, s.catalog_key, &c).await?;
    audit(
        &mut t,
        uid,
        "同步上游",
        s.provider_name,
        &format!("实际 {} 项", vals(&c["items"])?.len()),
    )
    .await?;
    t.commit().await?;
    let ids = scalar::<_, String>("SELECT body FROM offers")
        .fetch_all(&s.db)
        .await?;
    let mut changed = 0;
    for b in ids {
        let mut o = parse(b.clone())?;
        if o["merchant"] != s.merchant {
            continue;
        }
        let pid = st(&o, "pid").to_owned();
        let mut t_new = None;
        if vals(&c["items"])?.iter().any(|i| i["pid"] == pid) {
            if let Ok(new) = config(s, &pid).await {
                t_new = Some(new)
            }
        }
        let needs_review = apply_remote(&mut o, t_new, &s.merchant);
        if o.to_string() != b {
            let mut t = s.db.begin().await?;
            store_offer(&mut t, &mut o, false).await?;
            audit(
                &mut t,
                uid,
                "上游配置变更",
                st(&o, "id"),
                if needs_review {
                    "需人工复核"
                } else {
                    "刷新库存"
                },
            )
            .await?;
            t.commit().await?;
            changed += 1
        }
    }
    Ok(json!({"message":format!("已同步 {} 项，更新 {changed} 款",vals(&c["items"])?.len())}))
}
pub(crate) async fn store_offer(t: &mut Tx<'_>, o: &mut V, new: bool) -> Result<()> {
    let old = num(o, "version");
    o["version"] = json!(old + 1);
    o["cost"] = o["periods"][0]["price"].clone();
    let body = o.to_string();
    let oid = st(o, "id");
    if new {
        q("INSERT INTO offers VALUES(?,?,?,?,?)")
            .bind(oid)
            .bind(st(o, "pid"))
            .bind(&body)
            .bind(old + 1)
            .bind(now())
            .execute(&mut **t)
            .await?;
    } else if q("UPDATE offers SET body=?,revision=?,updated=? WHERE id=? AND revision=?")
        .bind(&body)
        .bind(old + 1)
        .bind(now())
        .bind(oid)
        .bind(old)
        .execute(&mut **t)
        .await?
        .rows_affected()
        != 1
    {
        return Err(conflict());
    }
    q("INSERT INTO offer_versions VALUES(?,?,?)")
        .bind(oid)
        .bind(old + 1)
        .bind(&body)
        .execute(&mut **t)
        .await?;
    Ok(())
}
pub async fn import(s: &App, uid: &str, pid: &str) -> Result<V> {
    if let Some(raw) = scalar::<_, String>("SELECT body FROM offers WHERE pid=?")
        .bind(pid)
        .fetch_optional(&s.db)
        .await?
    {
        let old = parse(raw)?;
        if old["merchant"] != s.merchant {
            return Err(bad("该编号已由其他上游使用"));
        }
        return display(old, true);
    }
    let catalog = setting(&s.db, s.catalog_key).await?;
    if !vals(&catalog["items"])?
        .iter()
        .any(|i| i["pid"] == pid && i["type"] == "dcimcloud")
    {
        return Err(bad("请先同步目录并选择云服务器"));
    }
    let mut o = config(s, pid).await?;
    o.as_object_mut().unwrap().extend(json!({"id":id("P"),"version":0,"merchant":s.merchant,"active":false,"stale":false,"mode":"markup","value":3000,"renewMode":"markup","renewValue":3000}).as_object().unwrap().clone());
    let mut t = s.db.begin().await?;
    store_offer(&mut t, &mut o, true).await?;
    audit(&mut t, uid, "导入商品", st(&o, "id"), pid).await?;
    t.commit().await?;
    display(o, true)
}
pub(crate) fn raw_price(cost: i64, mode: &str, value: i64) -> Result<i64> {
    if !(1..=1_000_000_000).contains(&cost) || !(-1_000_000_000..=1_000_000_000).contains(&value) {
        return Err(bad("金额超出范围"));
    }
    let p = match mode {
        "add" => cost + value,
        "fixed" => value,
        "markup" if (-9999..=1000000).contains(&value) => (cost * (10000 + value) + 9999) / 10000,
        _ => return Err(bad("定价方式无效")),
    };
    if !(1..=1_000_000_000).contains(&p) {
        return Err(fail(409, "PRICE_CHANGED", "此配置的售价需要商家复核"));
    }
    Ok(p)
}
pub(crate) fn rate(o: &V, c: i64, renew: bool) -> Result<i64> {
    if o["supplier"] == rain::MERCHANT && o[if renew { "renewMode" } else { "mode" }] == "retail" {
        if !renew&&o["_shelf"]==true{return rain::catalog::retail(o,c,1)}
        return Ok(c);
    }
    let (mode, value) = if renew {
        ("renewMode", "renewValue")
    } else {
        ("mode", "value")
    };
    raw_price(
        c,
        st(o, mode),
        o[value].as_i64().ok_or_else(|| bad("请填写完整价格"))?,
    )
}
// Preserve the test designation and model identifiers. Only adapt imported
// catalogue copy, never the customer's resource name or order input.
pub fn customer_copy(item: &mut V) {
    for key in ["description", "spec"] {
        if let Some(V::String(text)) = item.get_mut(key) {
            if text.contains("魔方财务内部测试套餐") {
                *text = text.replace("魔方财务内部测试套餐", "内部测试套餐");
            }
            if text.contains("路由到上游新模型") {
                *text = text.replace("路由到上游新模型", "路由到新模型");
            }
        }
    }
}
pub(crate) fn display(mut o: V, admin: bool) -> Result<V> {
    let map = o.as_object_mut().context("offer")?;
    map.remove("_private");
    map.remove("_site");
    map.remove("selectionHash");
    if map.get("supplier").is_none() {
        map.insert("supplier".into(), json!("primary"));
        map.entry("category").or_insert(json!("云服务器"));
        map.entry("group").or_insert(json!("默认分组"));
    }
    map.remove("merchant");
    if !admin {
        customer_copy(&mut o);
        if rain::after::only(){o["rainTrial"]=V::Null;}
        if o["_trialSoldOut"]==true{o["rainTrial"]=V::Null;}
        let mut ps = Vec::new();
        for p in vals(&o["periods"])? {
            if let Ok(price) = rate(&o, num(p, "price"), false) {
                let mut p = p.clone();
                p["price"] = json!(price);
                ps.push(p);
            }
        }
        o["periods"] = json!(ps);
        o.as_object_mut().unwrap().retain(|k, _| {
            matches!(
                k.as_str(),
                "id" | "name"
                    | "recommended" | "requireKyc" | "presentation" | "rainTrial" | "afterSale" | "trialIp" | "trialNote"
                    | "description"
                    | "region"
                    | "version"
                    | "stock"
                    | "periods"
                    | "options"
                    | "spec"
                    | "supplier"
                    | "category"
                    | "group"
                    | "family"
                    | "zone"
                    | "line"
                    | "charge"
                    | "machine"
                    | "cpuLabel"
                    | "networkTags"
                    | "metered"
            )
        });
    }
    Ok(o)
}
pub(crate) async fn public_display(s: &App, mut o: V) -> Result<V> {
    let mut allowed = Vec::new();
    for period in vals(&o["periods"])? {
        let cost = num(period,"price");
        if let Ok(sale) = rate(&o,cost,false) {
            if sale < cost && !pricing::verify_runtime_loss_consent(&s.db,pricing::supplier(&o),Some(st(&o,"id")),cost,sale).await? {
                continue;
            }
        }
        allowed.push(period.clone());
    }
    o["periods"] = json!(allowed);
    display(o,false)
}

pub async fn offers(s: &App, admin: bool) -> Result<Vec<V>> {
    offer_rows(s, admin, None).await
}
pub async fn offer_rows(s: &App, admin: bool, direct: Option<&str>) -> Result<Vec<V>> {
    let mut out = vec![];
    let specs=setting(&s.db,"rain.facts").await?;
    let rules=setting(&s.db,rain::after::TIERS).await?;
    let entries=setting(&s.db,"rain.entry").await?;
    let shelf=setting(&s.db,"rain.shelf").await?;
    for b in scalar::<_, String>("SELECT body FROM offers ORDER BY updated DESC")
        .fetch_all(&s.db)
        .await?
    {
        let mut o = parse(b)?;
        let key=st(&o,"merchant");
        let dynamic=connections::dynamic(key) && (admin || q("SELECT id FROM supplier_connections WHERE id=? AND enabled=1 AND verified=1").bind(key).fetch_optional(&s.db).await?.is_some());
        if (o["merchant"] == s.merchant || o["merchant"] == rain::MERCHANT || dynamic)
            && direct.is_none_or(|id| o["id"] == id)
            && (admin || commerce_ops::visible(&o, direct.is_some()) && rain::after::matches(&o,&rules))
        {
            let detail=&specs[st(&o,"pid")];
            let entry=&entries[st(&o,"pid")];
            // The stored flag only changes when a model sells out or returns, so a
            // moving count never invalidates a quote. Show the last synced count.
            if o["_shelf"]==true&&num(&o,"stock")>0{
                o["stock"]=json!(num(&shelf["prices"][st(&o,"pid")],"stock").max(1));
            }
            if !admin && o["merchant"]==rain::MERCHANT && o["mode"]=="retail"
                && o["periods"][0]["code"]=="monthly" && entry.is_object() {
                o["periods"][0]["price"]=entry["price"].clone();
            }
            let mut item = if admin { display(o,true)? } else { public_display(s,o).await? };
            if item["supplier"]==rain::MERCHANT && detail.is_object() {
                item["hardware"]=detail.clone();
                for key in ["ipRates","gpu","cores","memoryGB"] {
                    if !entry[key].is_null() { item["hardware"][key]=entry[key].clone(); }
                }
                if let Some(media)=item["hardware"]["dataDiskRates"].as_array_mut() {
                    for r in media { r["min"]=json!(num(r,"min").max(10)); }
                }
            }
            if !admin {
                if dynamic{item["manualFulfilment"]=json!(true)}
                if item["supplier"]==rain::MERCHANT {
                    item["configurable"]=json!(true);
                    item["ipLimit"]=json!(rain::ip_limit(&item));
                }
                item.as_object_mut().unwrap().remove("supplier");
                if rain::after::only(){
                    customer_view::offer(&mut item);
                    if customer_view::restricted(&item.to_string(),&rules){continue}
                }
            }
            out.push(item);
        }
    }
    Ok(out)
}
pub async fn edit(t: &mut Tx<'_>, merchant: &str, uid: &str, oid: &str, v: &V) -> Result<V> {
    let mut o = parse(
        scalar("SELECT body FROM offers WHERE id=? FOR UPDATE")
            .bind(oid)
            .fetch_optional(&mut **t)
            .await?
            .ok_or_else(missing)?,
    )?;
    if (o["merchant"] != merchant && o["merchant"] != rain::MERCHANT && !connections::dynamic(st(&o,"merchant")))
        || o["version"] != v["version"]
    {
        return Err(conflict());
    }
    rain::classify(&mut o, v)?;
    if o["merchant"] == rain::MERCHANT {
        for key in ["cpuLabel", "networkTags"] {
            if let Some(value) = v.get(key) {
                let text = value.as_str().ok_or_else(conflict)?.trim();
                if text.chars().count()>64 || text.chars().any(char::is_control) {
                    return Err(bad("处理器名称或线路标签过长或格式不正确"));
                }
                o[key] = json!(text);
            }
        }
    }
    for (k, size) in [("name", 64), ("region", 60)] {
        o[k] = json!(field(v, k, size)?)
    }
    if st(v, "description").len() > 8000 {
        return Err(bad("商品介绍过长"));
    }
    o["description"] = json!(st(v, "description"));
    if let Some(x)=v.get("presentation"){
        let ip=st(x,"ip").trim();
        if !matches!(st(x,"template"),"default"|"cloud"|"physical"|"domain"|"custom")
            || st(x,"html").len()>16000 || st(x,"note").len()>4000
            || (!ip.is_empty() && ip.parse::<std::net::IpAddr>().is_err()){
            return Err(bad("请检查展示模板、HTML 长度或测试 IP"));
        }
        o["presentation"]=json!({"template":x["template"],"html":st(x,"html"),"note":st(x,"note"),"ip":ip});
    }
    for k in ["mode", "value", "renewMode", "renewValue"] {
        o[k] = v[k].clone()
    }
    let active = v["active"].as_bool().ok_or_else(conflict)?;
    if active { connections::active(t,st(&o,"merchant")).await?; }
    for r in [true, false] {
        rate(&o, num(&o, "cost"), r)?;
    }
    let mut eval = pricing::offer_in_tx(t,&o).await?;
    rain::after::apply_region(&mut o,&rain::after::rules(t).await?);
    rain::trial::configure(t,&mut o,v,&mut eval).await?;
    rain::after::configure(t,&mut o,v,&mut eval).await?;
    if active&&!rain::after::visible(&o){return Err(bad("此站点不允许该商品上架，或尚未确认试用支持"))}
    pricing::enforce_loss_consent(t,uid,"offer",oid,st(&o,"merchant"),&eval,&v["lossConsent"]).await?;

    commerce_ops::apply_offer_metadata(&mut o, v)?;
    if o["_shelf"]==true {
        if active&&!rain::after::is(&o){return Err(bad("请开启售后规则"))}
        o["_manualOff"]=json!(!active);
        if v["overrideKyc"].is_boolean(){o["_kycOverride"]=if v["overrideKyc"]==true{o["requireKyc"].clone()}else{V::Null}}
        rain::after::apply_region(&mut o,&rain::after::rules(t).await?);
        if active&&rate(&o,num(&o,"cost"),false)?<num(&o,"_minimumSale"){return Err(bad("当前售价不足以支付开通与首月续费，已阻止上架"))}
    }
    o["active"] = json!(active);
    if active {
        if o["unavailable"] == true {
            return Err(bad("上游配置不可用，请同步后再试"));
        }
        o["stale"] = json!(false)
    }
    store_offer(t, &mut o, false).await?;
    audit(
        t,
        uid,
        "商品定价与发布",
        oid,
        &format!(
            "v{} / {}",
            o["version"],
            if active { "上架" } else { "下架" }
        ),
    )
    .await?;
    Ok(json!({"message":"商品已更新","lossEvaluation":eval}))
}
pub async fn fetch(s: &App, oid: &str) -> Result<V> {
    parse(
        scalar("SELECT body FROM offers WHERE id=?")
            .bind(oid)
            .fetch_optional(&s.db)
            .await?
            .ok_or_else(missing)?,
    )
}
pub async fn wholesale_preview(s: &App, o: &V, line: &V) -> Result<(i64, i64)> {
    let mut copy = o.clone();
    copy["active"] = json!(true);
    wholesale(s, &copy, line, false).await
}
pub use plugins::mofang::wholesale;
pub async fn quote(s: &App, uid: &str, v: &V, rid: Option<&&str>) -> Result<V> {
    calculate(s, Some(uid), v, rid).await
}
// Guest quotes are ephemeral and can never be submitted to the orders API.
pub async fn preview_quote(s: &App, v: &V) -> Result<V> {
    calculate(s, None, v, None).await
}
async fn calculate(s: &App, customer: Option<&str>, v: &V, rid: Option<&&str>) -> Result<V> {
    if ["listPrice", "listAmount", "listPriceFen", "payRateBps", "agentTier", "amount", "unitRecurring", "unitSetup", "price", "cost", "dataDiskEstimate", "dataDiskSummary", "dataDiskAmount", "charges", "dataDiskMonthly", "trafficPackAmount", "trafficPackPrice", "trafficPackFee"]
        .iter()
        .any(|k| v.get(k).is_some())
    {
        return Err(bad("请使用服务器报价"));
    }
    let oid = field(v, "offerId", 40)?;
    let mut o = fetch(s, oid).await?;
    if rain::after::only()&&(v["customerTrial"]==true||!rain::after::is(&o)){return Err(missing())}
    if rid.is_none()&&!rain::catalog::available(&o){return Err(bad("暂时缺货，请刷新"))}
    if rid.is_none() && rain::after::is(&o) && v["version"]!=o["version"]{
        return Err(fail(409,"STALE","套餐库存或配置已更新，请刷新后重新选择"));
    }
    if rid.is_none() && !commerce_ops::visible(&o, true) { return Err(missing()); }
    let count = num(v, "quantity");
    if !(1..=10).contains(&count) || rid.is_some() && count != 1 {
        return Err(bad("数量不正确"));
    }
    let mut a = json!({"name":field(v,"name",64)?,"offerId":oid,"version":o["version"],"period":field(v,"period",22)?,"options":v["options"],"quantity":count,"type":"rcs","offerName":o["name"],"region":o["region"],"spec":o["spec"]});
    let mut rain_renewal = None;
    if let Some(i) = rid {
        let old = views::instance(&s.db, customer.ok_or_else(missing)?, i).await?;
        if old["policy"]["renew"]==false || !vals(&old["capabilities"])?.iter().any(|x| x == "renew")
            || old["offerId"] != oid
            || old["options"] != v["options"]
            || old["merchant"] != o["merchant"]
            || (old["merchant"] != s.merchant && old["merchant"] != rain::MERCHANT && !connections::dynamic(st(&old,"merchant")))
        {
            return Err(conflict());
        }
        a["instanceId"] = json!(i);
        a["externalId"] = old["externalId"].clone();
        a["before"] = old["expires"].clone();
        a["name"] = old["name"].clone();
        if old["_alias"].is_string() { a["_alias"] = old["_alias"].clone(); }
        if connections::dynamic(st(&old,"merchant")){
            a["_merchant"]=o["merchant"].clone();
            a["_pid"]=o["pid"].clone();
            if !connections::renewable(&old,&a){return Err(conflict())}
        }
        if old["merchant"] == rain::MERCHANT {
            a["_pid"] = o["pid"].clone();
            let mut price=rain::renewal_price(s, &o, &old, v, &mut a).await?;
            if rain::after::restricted(&old){return Err(bad("暂不可续费"))}
            if old["rainTrial"]["enabled"]==true {price=rain::trial::quote(&o,&mut a,Some(&old)).await?;}else if gate::rain_quote(customer.ok_or_else(missing)?,oid)
                && rain::provision::eligible(&a) {
                // A named buyer may obtain a read-only quote before the order ID exists.
                // Keep the manual tariff if pricing is unavailable. Such a quote cannot auto-renew.
                if let Ok(cost)=rain::provision::price(&a).await {
                    price.cost=cost;
                    a["_rainRenewFen"]=json!(cost);
                }
            }
            rain_renewal=Some(price);
        }
    }
    // Keep the private label outside the supplier request. Lab fault injection
    // uses a synthetic name to choose a simulated supplier response.
    let alias = if rid.is_some() {
        None
    } else {
        if st(&a,"name").chars().any(char::is_control) { return Err(bad("请填写有效的资源名称")); }
        let label = a["name"].take();
        a["name"] = if cfg!(feature="lab") { label.clone() }
            else { json!(format!("by-{:08x}",rand::random::<u32>())) };
        Some(label)
    };
    let plugins::UnitPrice {cost, setup, recurring: list_recurring} =
        match rain_renewal {
            Some(price) => price,
            None => plugins::price(s, &mut o, v, &mut a).await?,
        };
    if a["family"].is_string() { a["type"] = a["family"].clone(); }
    if let Some(label) = alias { a["_alias"] = label; }
    if !(0..=1_000_000_000).contains(&setup) {
        return Err(bad("初装费超出允许范围"));
    }
    let rates = match customer {
        Some(uid) => pricing::customer_pricing(&s.db,uid).await?,
        None => json!({"payRateBps":10000,"discountSource":"none"}),
    };
    let pay_rate_bps = if rain::trial::is(&a){10000}else{num(&rates,"payRateBps")};
    // Data disks and one-off fees are pass-through amounts. Jobs settle per machine.
    let disk = num(&a,"dataDiskAmount") / count;
    let mut unit = pricing::apply_rate_bps(list_recurring - disk,pay_rate_bps) + disk;
    if !rain::trial::is(&a) && unit < cost && !pricing::verify_runtime_loss_consent(&s.db,pricing::supplier(&o),Some(oid),cost,unit).await? {
        unit = cost;
    }
    a["listPrice"] = json!(list_recurring + setup);
    a["listAmount"] = json!((list_recurring + setup) * count);
    a["payRateBps"] = json!(pay_rate_bps);
    a["agentTier"] = rates["tierCode"].clone();
    a["discountSource"] = rates["discountSource"].clone();
    let mut names = vec![];
    for op in vals(&o["options"])? {
        let k = st(op, "key");
        let val = st(&v["options"], k);
        // A cloud disk is shown as total capacity, never as a zero-GB add-on.
        if o["family"] == "rcs" && o["merchant"] == rain::MERCHANT {
            if k == "add_disk_size" {
                continue;
            }
            if k == "disk_type" {
                let media = vals(&op["values"])?.iter().find(|d| d["id"] == val).ok_or_else(conflict)?;
                let gb = num(media, "base") + st(&v["options"], "add_disk_size").parse::<i64>()?;
                names.push(format!("系统盘 {gb} GB {}", st(media, "name")));
                continue;
            }
        }
        let title = vals(&op["values"])?
            .iter()
            .find(|x| x["id"] == val)
            .map(|x| st(x, "label"))
            .unwrap_or(val);
        if k=="ip" && num(&a,"ipCount")>0 {
            names.push(format!("{} × {}",title,num(&a,"ipCount")));
            continue;
        }
        names.push(format!("{} {}{}", st(op, "label"), title, st(op, "unit")));
        if st(op, "label").contains("系统") && !st(op, "label").contains("盘")
            || st(op, "label") == "镜像"
        {
            a["image"] = json!(title)
        }
    }
    if connections::dynamic(st(&o,"merchant")){
        a["_fulfilment"]=json!({"connection":o["merchant"],"site":o["_site"],"pid":o["remotePid"],
            "period":a["period"],"options":a["options"],"summary":names.join(" · ")});
        if rid.is_some(){
            a["_fulfilment"]["note"]=json!("以上游实际续费价为准");
            a["_fulfilment"]["host"]=a["externalId"].clone();
            a["_fulfilment"]["before"]=a["before"].clone();
        }
    }
    let qid = id("Q");
    let expires = now() + 300000;
    a.as_object_mut().unwrap().extend(json!({"summary":names.join(" · "),"quoteId":qid,"unitRecurring":unit,"unitSetup":setup,"currency":"CNY","amount":(unit+setup)*count,"expiresAt":expires,"_cost":cost+setup,"_pid":o["pid"],"_merchant":o["merchant"]}).as_object().unwrap().clone());
    if rain::after::is(&a)&&a["afterSale"]["receipt"]==true{
        rain::after::receipt::terms(&mut a,&setting(&s.db,rain::after::TIERS).await?);
    }
    let Some(uid) = customer else {
        return Ok(public_line(a));
    };
    q("INSERT INTO quotes VALUES (?,?,?,?,NULL)")
        .bind(&qid)
        .bind(uid)
        .bind(a.to_string())
        .bind(expires)
        .execute(&s.db)
        .await?;
    Ok(public_line(a))
}
pub fn public_line(mut a: V) -> V {
    if a["_alias"].is_string() { a["name"] = a["_alias"].take(); }
    customer_copy(&mut a);
    if rain::after::only(){customer_view::line(&mut a);return a}
    a.as_object_mut()
        .unwrap()
        .retain(|k, _| !k.starts_with('_') && k != "externalId" && k != "supplier");
    a
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_product_fields() {
        let row = json!({"description":"2 核 · 魔方财务内部测试套餐","spec":"自动路由到上游新模型 X",
            "supplier":"rainyun","_cost":900,"ipCount":2,"name":"我的上游"});
        let public = public_line(row.clone());
        assert_eq!(public, json!({"description":"2 核 · 内部测试套餐","spec":"自动路由到新模型 X",
            "ipCount":2,"name":"我的上游"}));
        assert_eq!(display(row, true).unwrap()["description"], "2 核 · 魔方财务内部测试套餐");
    }
    #[test]
    fn drift() {
        let base = json!({"name":"经营标题","mode":"add","value":12,"merchant":"a","active":true,"options":[1,2],"periods":[990],"stock":3,"spec":"a","_private":null,"unavailable":false});
        let mut o = base.clone();
        assert!(!apply_remote(&mut o, Some(base.clone()), "a"));
        assert_eq!(o, base);
        let mut changed = base.clone();
        changed["stock"] = json!(0);
        assert!(!apply_remote(&mut o, Some(changed.clone()), "a"));
        assert_eq!(o["stock"], 0);
        for key in ["options", "periods"] {
            let mut copy = base.clone();
            changed = base.clone();
            changed[key] = if key == "options" {
                json!([1])
            } else {
                json!([1050])
            };
            changed["name"] = json!("上游名");
            assert!(apply_remote(&mut copy, Some(changed.clone()), "a"));
            assert_eq!(copy["active"], false);
            assert_eq!(copy["stale"], true);
            assert_eq!(copy["name"], base["name"]);
            assert_eq!(copy["value"], base["value"]);
        }
        assert!(apply_remote(&mut o, None, "a"));
        assert_eq!(o["unavailable"], true);
        assert_eq!(o["options"], base["options"]);
    }
    #[test]
    fn rules() {
        assert_eq!(raw_price(990, "markup", 3000).unwrap(), 1287);
        assert_eq!(raw_price(990, "add", 300).unwrap(), 1290);
        assert_eq!(raw_price(1990, "fixed", 1590).unwrap(),1590);
        assert!(raw_price(100, "add", -100).is_err());
        assert!(raw_price(100, "markup", -10000).is_err());
        assert!(raw_price(-1, "fixed", 1500).is_err())
    }
}
