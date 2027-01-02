use crate::*;
mod kit;
mod node;
mod service;
pub use node::{enroll, poll, rotate, save};
pub use service::paid;
pub use service::{action, tick};
const DAY: i64 = 86_400_000;
pub fn is(a: &V) -> bool {
    a["_merchant"] == "native"
}
fn int(v: &V, k: &str, min: i64, max: i64) -> Result<i64> {
    v[k].as_i64()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| bad("请核对整数范围和必填项"))
}
fn policy(v: &V) -> Result<V> {
    let suspend = int(v, "suspend", 0, 3650)?;
    let isolate = int(v, "isolate", suspend, 3650)?;
    let purge = int(v, "purge", isolate + 1, 3651)?;
    Ok(
        json!({"window":int(v,"window",0,3650)?,"remind":int(v,"remind",1,3650)?,"suspend":suspend,"isolate":isolate,"purge":purge}),
    )
}
fn product(v: &V) -> Result<V> {
    let mut prices = json!({});
    let mut free = false;
    let periods = v["prices"]
        .as_object()
        .ok_or_else(|| bad("请填写周期价格"))?;
    if periods.len() > 100 {
        return Err(bad("单商品最多 100 个周期"));
    }
    for key in periods.keys().map(String::as_str) {
        let days = key.parse::<u32>().map_err(|_| bad("周期须为整数天"))?;
        if !(1..=3650).contains(&days) || days.to_string() != key {
            return Err(bad("周期范围为 1 至 3650 天"));
        }
        if !v["prices"][key].is_null() {
            let price = int(&v["prices"], key, 0, 100_000_000)?;
            free |= price == 0;
            prices[key] = json!(price);
        }
    }
    if prices == json!({}) {
        return Err(bad("请填写至少一个周期的售价"));
    }
    if free && v["confirmFree"] != true {
        return Err(bad("客户可免费领取，请再次确认"));
    }
    if !matches!(st(v, "renew"), "manual" | "auto" | "freeManual")
        || !matches!(st(v, "kind"), "static" | "box")
        || (v["active"] == true && (v["kind"] != "static" || num(v, "stock") == 0))
    {
        return Err(bad("仅可上架有库存的静态网站"));
    }
    let mut o = json!({"name":field(v,"name",64)?,"merchant":"native","supplier":"native","family":"static","active":v["active"]==true,"stale":false,
        "stock":int(v,"stock",0,100000000)?,"kind":v["kind"],"prices":prices,"renew":v["renew"],"freeDays":int(v,"freeDays",1,3650)?,
        "refund":v["refund"]==true,"target":field(v,"target",64)?,"expiry":policy(&v["expiry"])?,
        "spec":{"cpu_millis":int(v,"cpu",10,64000)?,"memory_mib":int(v,"memory",16,1048576)?,"disk_bytes":int(v,"disk",1,1099511)?*1000000,
        "inode":int(v,"inode",2,100000)?,"traffic_bytes":int(v,"traffic",1,10000000)?*1073741824,"mbps":int(v,"mbps",1,100000)?,
        "concurrency":int(v,"concurrency",1,10000)?,"domain_limit":int(v,"domains",1,1000)?}});
    commerce_ops::apply_offer_metadata(&mut o, v)?;
    Ok(o)
}
pub async fn edit(t: &mut Tx<'_>, uid: &str, key: &str, v: &V) -> Result<V> {
    let mut o = product(v)?;
    let (oid, rev) = if key == "new" {
        (id("H"), 1)
    } else {
        let old = parse(
            scalar("SELECT body FROM offers WHERE id=? FOR UPDATE")
                .bind(key)
                .fetch_optional(&mut **t)
                .await?
                .ok_or_else(missing)?,
        )?;
        if old["merchant"] != "native" || old["version"] != v["version"] || old["id"] != key {
            return Err(conflict());
        }
        (key.to_owned(), num(&old, "version") + 1)
    };
    if o["active"] == true && node::select(t, &o).await?.is_none() {
        return Err(bad("上架需要匹配且有余量的在线节点"));
    }
    o["id"] = json!(oid);
    o["version"] = json!(rev);
    o["pid"] = json!(&oid[..32]);
    if rev == 1 {
        q("INSERT INTO offers VALUES(?,?,?,?,?)")
            .bind(&oid)
            .bind(st(&o, "pid"))
            .bind(o.to_string())
            .bind(rev)
            .bind(now())
            .execute(&mut **t)
            .await?;
    } else {
        q("UPDATE offers SET body=?,revision=?,updated=? WHERE id=?")
            .bind(o.to_string())
            .bind(rev)
            .bind(now())
            .bind(&oid)
            .execute(&mut **t)
            .await?;
    }
    q("INSERT INTO offer_versions VALUES(?,?,?)")
        .bind(&oid)
        .bind(rev)
        .bind(o.to_string())
        .execute(&mut **t)
        .await?;
    if let Some(n) = v["applyCount"].as_u64() {
        let rows=q("SELECT id,snapshot FROM host_allocations WHERE offer_id=? AND state IN ('running','suspended','isolated') FOR UPDATE").bind(&oid).fetch_all(&mut **t).await?;
        if rows.len() as u64 != n {
            return Err(bad("受影响数量已改变，请刷新确认"));
        }
        for r in rows {
            let mut s = parse(r.get(1))?;
            s["expiry"] = o["expiry"].clone();
            q("UPDATE host_allocations SET snapshot=?,warned=0,reminded=0,due=0 WHERE id=?")
                .bind(s.to_string())
                .bind(r.get::<&str, _>(0))
                .execute(&mut **t)
                .await?;
        }
        audit(t, uid, "存量主机到期规则", &oid, &n.to_string()).await?;
    }
    audit(t, uid, "自营主机商品", &oid, &format!("版本 {rev}")).await?;
    Ok(json!({"id":oid,"version":rev}))
}
pub async fn quote(t: &mut Tx<'_>, uid: &str, v: &V) -> Result<V> {
    let (o, before, rid, period) = if let Some(rid) = v["instanceId"].as_str() {
        if q("SELECT id FROM host_allocations WHERE id=? AND uid=? AND state IN ('retiring','attention','purging','purged','deleting') FOR UPDATE").bind(rid).bind(uid).fetch_optional(&mut **t).await?.is_some(){return Err(bad("主机已进入清理流程，不能续期"))}
        let r=q("SELECT a.snapshot,i.body FROM host_allocations a JOIN instances i ON i.id=a.id WHERE a.id=? AND a.uid=? AND i.uid=? AND i.pending IS NULL AND a.state IN ('running','suspended','isolated') FOR UPDATE").bind(rid).bind(uid).bind(uid).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
        let o = parse(r.get(0))?;
        let i = parse(r.get(1))?;
        let e = num(&i, "expires");
        if i["policy"]["renew"] == false || now() < e - num(&o["expiry"], "window") * DAY {
            return Err(bad("尚未进入可续期窗口"));
        }
        (o, e, Some(rid), st(&i, "period").to_owned())
    } else {
        let o = parse(
            scalar("SELECT body FROM offers WHERE id=? FOR UPDATE")
                .bind(field(v, "offerId", 40)?)
                .fetch_optional(&mut **t)
                .await?
                .ok_or_else(missing)?,
        )?;
        if o["merchant"] != "native" || !commerce_ops::visible(&o, true) {
            return Err(missing());
        }
        if !node::address_available(t, &o).await? {
            return Err(fail(409, "CAPACITY", "暂无可用节点，请稍后再试"));
        }
        (o, 0, None, field(v, "period", 4)?.to_owned())
    };
    let price = int(&o["prices"], &period, 0, 100000000)?;
    let qid = id("Q");
    let line = json!({"quoteId":qid,"offerId":o["id"],"name":o["name"],"version":o["version"],"period":period,"quantity":1,"amount":price,"unitRecurring":price,"unitSetup":0,"family":"static","summary":"自营静态网站","currency":"CNY","expiresAt":now()+900000,"_pid":o["pid"],"_merchant":"native","_cost":0,"_native":o,"instanceId":rid,"before":before,"externalId":rid.map(|id|format!("native-{id}"))});
    q("INSERT INTO quotes VALUES(?,?,?,?,NULL)")
        .bind(&qid)
        .bind(uid)
        .bind(line.to_string())
        .bind(num(&line, "expiresAt"))
        .execute(&mut **t)
        .await?;
    Ok(market::public_line(line))
}
pub async fn reserve(t: &mut Tx<'_>, uid: &str, a: &V, jid: &str) -> Result<()> {
    if let Some(rid) = a["instanceId"].as_str() {
        let raw:String=scalar("SELECT snapshot FROM host_allocations WHERE id=? AND uid=? AND state IN ('running','suspended','isolated') FOR UPDATE").bind(rid).bind(uid).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
        if parse(raw)? != a["_native"] {
            return Err(conflict());
        }
        return Ok(());
    }
    let o = &a["_native"];
    if !node::address_available(t, o).await? {
        return Err(fail(409, "CAPACITY", "暂无可用节点，请稍后再试"));
    }
    let rows=q("SELECT uid FROM host_allocations WHERE offer_id=? AND state NOT IN ('released','purged') FOR UPDATE").bind(st(o,"id")).fetch_all(&mut **t).await?;
    if rows.len() as i64 >= num(o, "stock") {
        return Err(fail(409, "SOLD_OUT", "库存不足"));
    }
    let limit = num(o, "maxPerUser");
    if limit > 0 && rows.iter().filter(|r| r.get::<&str, _>(0) == uid).count() as i64 >= limit {
        return Err(fail(409, "PER_USER_LIMIT", "已达限购数量"));
    }
    q("INSERT INTO host_allocations(id,uid,offer_id,job_id,state,snapshot,meter) VALUES(?,?,?,?,'unpaid',?,'{}')").bind(id("I")).bind(uid).bind(st(o,"id")).bind(jid).bind(o.to_string()).execute(&mut **t).await?;
    Ok(())
}
pub async fn list(db: &Pool, uid: Option<&str>) -> Result<V> {
    let site = if uid.is_some() {
        site_ops::admin_get_site(db).await?
    } else {
        V::Null
    };
    let mut direct = V::Null;
    let mut nodes = vec![];
    let mut offers = vec![];
    let mut hosts = vec![];
    if uid.is_none() {
        let mut t = db.begin().await?;
        direct = json!(hosting::direct_mode(&mut t).await?);
        t.commit().await?;
        for r in q("SELECT settings,capacity,seen,CAST(enabled AS SIGNED),high_vm FROM host_nodes ORDER BY id").fetch_all(db).await?{
            let mut n=parse(r.get(0))?;
            n["capacity"]=parse(r.get(1))?;n["online"]=json!(r.get::<i64,_>(2)>now()-15000);n["enabled"]=json!(r.get::<i64,_>(3)==1);n["sequence"]=json!(r.get::<i64,_>(4));nodes.push(n)
        }
    }
    for raw in
        scalar::<_, String>("SELECT body FROM offers WHERE id LIKE 'H%' ORDER BY updated DESC")
            .fetch_all(db)
            .await?
    {
        let mut o = parse(raw)?;
        if o["merchant"] != "native" || (uid.is_some() && !commerce_ops::visible(&o, false)) {
            continue;
        }
        let n:i64=scalar("SELECT COUNT(*) FROM host_allocations WHERE offer_id=? AND state NOT IN ('released','purged')").bind(st(&o,"id")).fetch_one(db).await?;
        o["available"] = json!((num(&o, "stock") - n).max(0));
        if uid.is_some() {
            o["requireKyc"] = json!(enterprise_kyc::identity_required(
                &site,
                o["requireKyc"] == true
            ));
            o["target"] = V::Null;
            for k in ["cpu_millis", "memory_mib"] {
                o["spec"].as_object_mut().unwrap().remove(k);
            }
        }
        offers.push(o);
    }
    for r in q("SELECT a.id,a.state,a.meter,a.snapshot,i.body,a.admin_hold,a.node_id,a.offer_id,i.pending,(SELECT CONCAT(op,'/',state,'/',reason) FROM host_tasks b WHERE b.host_id=a.id ORDER BY created DESC,generation DESC,attempts DESC,id DESC LIMIT 1) FROM host_allocations a LEFT JOIN instances i ON i.id=a.id WHERE (? IS NULL OR a.uid=?) AND a.state NOT IN ('released','unpaid','purged') ORDER BY a.id").bind(uid).bind(uid).fetch_all(db).await?{
        let i=r.get::<Option<String>,_>(4).map(parse).transpose()?.unwrap_or(V::Null);
        let s=parse(r.get(3))?;
        let mut h=json!({"id":r.get::<&str,_>(0),"state":r.get::<&str,_>(1),"meter":parse(r.get(2))?,"name":s["name"],"period":i["period"],"expires":i["expires"],"reason":i["suspendReason"],"expiry":s["expiry"],"renew":s["renew"],"freeDays":s["freeDays"],"refund":s["refund"],"price":s["prices"][st(&i,"period")],"offerId":r.get::<&str,_>(7),"pending":r.get::<Option<String>,_>(8),"task":r.try_get::<Option<String>,_>(9).ok().flatten()});
        if let Some((task,reason))=h["task"].as_str().and_then(|v|v.rsplit_once('/')) {
            let (_,client,admin)=node::failure(reason);
            let error=!reason.is_empty();
            h["task"]=json!(task);
            if error { h["taskReason"]=json!(if uid.is_some(){client}else{admin}); }
        }
        if uid.is_some(){
            h["limits"]=json!({"diskBytes":s["spec"]["disk_bytes"],"trafficBytes":s["spec"]["traffic_bytes"],"domains":s["spec"]["domain_limit"],"mbps":s["spec"]["mbps"],"concurrency":s["spec"]["concurrency"]});
        }
        if uid.is_none(){h["node"]=json!(r.get::<Option<String>,_>(6));h["hold"]=json!(r.get::<&str,_>(5));}
        hosts.push(h);
    }
    let source = if uid.is_none() {
        setting(db, kit::KEY).await?
    } else {
        V::Null
    };
    Ok(json!({"source":source,"direct":direct,"nodes":nodes,"offers":offers,"hosts":hosts}))
}

#[cfg(test)]
mod tests;
