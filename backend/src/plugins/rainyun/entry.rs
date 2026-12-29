// Public one-month entry prices. Only refreshed at catalog sync time, never
// during browsing. Checkout still prices the exact options via the plugin.
use super::*;

pub(super) const KEY: &str = "rain.entry";

#[derive(Default)]
pub(super) struct Snapshot {
    items: serde_json::Map<String,V>,
    queries: Vec<(String, &'static str, V)>,
}

impl Snapshot {
    pub fn add(&mut self, pid:&str, k:&'static str, p:&V, facts:&V) -> Result<()> {
        let mut row=json!({});
        if k!="ros" {
            row["ipRates"]=facts["ipRates"].clone();
        }
        let ip=&facts["ipRates"][0];
        if matches!(k,"rcs"|"rbm") {
            if p["price"].is_number() && ip["fen"].is_i64() {
                let fen=cents(&p["price"])+num(ip,"fen");
                if (1..=1_000_000_000).contains(&fen) { row["price"]=json!(fen); }
            }
            if !st(p,"dgpu_dev_type").is_empty() { row["gpu"]=p["dgpu_dev_type"].clone(); }
        } else {
            // Game server resource presets and storage discounts are not
            // represented by the raw plan's base_price or price alone.
            let mut opts=vec![];
            let mut selected=json!({});
            if k=="rgs" {
                game(p,&mut opts);
                for opt in &opts { selected[st(opt,"key")]=opt["default"].clone(); }
                selected["ip"]=ip["id"].clone();
                row["cores"]=selected["cpu"].clone();
                row["memoryGB"]=selected["memory"].clone();
            }
            let plan=json!({"family":k,"remote":p["id"],"options":opts,"zone":p["region"]});
            let mut query=purchase::parameters(&plan,&json!({"options":selected}),1)?;
            if k=="rgs" { query["config"]=json!(query["config"].to_string()); }
            query["ignore_agent"]=json!(true);
            query["scene"]=json!("create");
            self.queries.push((pid.to_owned(),k,query));
        }
        self.items.insert(pid.to_owned(),row);
        Ok(())
    }

    pub async fn finish(mut self)->Result<V> {
        let mut jobs=tokio::task::JoinSet::new();
        let mut pending=self.queries.into_iter();
        loop {
            while jobs.len()<4 {
                let Some((id,k,q))=pending.next() else { break };
                jobs.spawn(async move {
                    let result=fetch(&format!("{k}/price"),&q,None).await;
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    (id,result)
                });
            }
            let Some(job)=jobs.join_next().await else { break };
            let (id,price)=job?;
            // Missing prices are not free and must never win the comparison.
            if let Ok(v)=price {
                let fen=cents(&v["price"]);
                if (1..=1_000_000_000).contains(&fen) {
                    self.items.get_mut(&id).ok_or_else(unavailable)?["price"]=json!(fen);
                }
            }
        }
        Ok(V::Object(self.items))
    }
}

// This sync only publishes address choices and display prices. It never
// overwrites saved cart options, custom tariffs, stock or invoice amounts.
pub async fn refresh_entries(s:&App)->Result<()> {
    let (_,items)=load_facts().await?;
    let rows=items.as_object().ok_or_else(unavailable)?;
    let total=rows.len();
    let priced=rows.values().filter(|v| num(v,"price")>0).count();
    println!("{priced}/{total} monthly entry prices");
    anyhow::ensure!(total>0 && priced==total,"incomplete price snapshot");
    let mut tx=s.db.begin().await?;
    save(&mut tx,KEY,&items).await?;
    tx.commit().await?;
    Ok(())
}

pub(super) fn apply_ip(opts:&mut V, entry:&V)->Result<()> {
    let rates=list(&entry["ipRates"]);
    if rates.is_empty() { return Ok(()) }
    let Some(ip)=opts.as_array_mut().and_then(|v|v.iter_mut().find(|r| r["key"]=="ip")) else { return Ok(()) };
    // Older catalogues omitted the unflagged IPv4 on premium lines.
    // Restore it only if the synchronized tariff explicitly lists it.
    let values:Vec<_>=rates.iter()
        .filter(|r| (r["id"]=="ipv4" && r["fen"].is_i64()) || list(&ip["values"]).iter().any(|v|v["id"]==r["id"]))
        .map(|r|choice(st(r,"id"),st(r,"label"))).collect();
    if values.is_empty() || values[0]["id"]!=rates[0]["id"] { return Err(unavailable()); }
    *ip=select("ip","公网 IP",values);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn address_prices_drive_catalog_and_selector() {
        let mut p=json!({"region":"cn-sz1","line":"bgp","price":20,
            "ip_selling":["sz_ddosip","ipv6",""],"ip_prices":{"sz_txip":150,"sz_ddosip":50,"ipv6":0,"":30}});
        let rates=ip_rates("rcs",&p);
        assert_eq!(rates.iter().map(|r|num(r,"fen")).collect::<Vec<_>>(),[3000,5000,15000]);
        assert_eq!(plans("rcs",&p,&V::Null).unwrap()["guide"],5000);
        let mut opts=json!([select("ip","公网 IP",vec![choice("sz_txip","腾讯 BGP"),choice("sz_ddosip","高防 IP")])]);
        apply_ip(&mut opts,&json!({"ipRates":rates})).unwrap();
        assert_eq!(opts[0]["default"],"ipv4");
        for id in ["ipv4","sz_ddosip","sz_txip"] { assert!(validate(&opts,&json!({"ip":id})).is_ok()); }
        assert!(validate(&opts,&json!({"ip":"ipv6"})).is_err());
        p["ip_selling"]=json!(["sz_ddosip"]);
        assert_eq!(plans("rcs",&p,&V::Null).unwrap()["guide"],7000);
        p["region"]=json!("cn-cq1");
        assert_eq!(plans("rcs",&p,&V::Null).unwrap()["guide"],2000);
    }
}
