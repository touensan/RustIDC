use crate::*;
mod driver;
mod network;
use driver::{Adapter, Cdn, Coverage, Dns};
#[cfg(test)]
mod tests;

fn mode() -> &'static str {
    if cfg!(any(test, feature = "lab")) && env::var("RUSTIDC_HOSTING").as_deref() == Ok("mock") {
        "mock"
    } else {
        "live"
    }
}
fn valid(raw: &str) -> Result<String> {
    let name = raw
        .trim()
        .strip_suffix('.')
        .unwrap_or(raw.trim())
        .to_ascii_lowercase();
    if name.len() > 240
        || !name.contains('.')
        || !name
            .rsplit('.')
            .next()
            .is_some_and(|x| x.len() >= 2 && x.bytes().any(|b| b.is_ascii_alphabetic()))
        || name.split('.').any(|x| {
            x.is_empty()
                || x.len() > 63
                || x.starts_with('-')
                || x.ends_with('-')
                || !x.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(bad("请输入自己的完整域名，不支持平台域名、IP 或通配符"));
    }
    Ok(name)
}
fn challenge() -> String {
    format!("rustidc-v1={}{}", id(""), id(""))
}
fn reason(v: &V) -> Result<&str> {
    let r = st(v, "reason").trim();
    if !(2..=300).contains(&r.chars().count()) || r.chars().any(char::is_control) {
        return Err(bad("请填写 2 至 300 字的说明"));
    }
    Ok(r)
}
fn field<'a>(r: &'a MySqlRow, k: &str) -> &'a str {
    r.get(k)
}

// Provisioning seam. Never accept these attributes from customer input.
#[allow(dead_code)]
pub(crate) async fn register(
    t: &mut Tx<'_>,
    host: &str,
    uid: &str,
    ip: std::net::IpAddr,
    port: u16,
    region: &str,
    limit: i32,
) -> Result<String> {
    use rand::Rng;
    let cfg = network::load(t).await?;
    let limit = if limit == 0 {
        num(&cfg, "domain_limit") as i32
    } else {
        limit
    };
    if port == 0 || limit < 1 || !matches!(region, "mainland" | "overseas") {
        return Err(conflict());
    }
    let alphabet = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let entry: String = (0..12)
        .map(|_| alphabet[rand::rngs::OsRng.gen_range(0..36)] as char)
        .collect();
    q("INSERT INTO hosting_sites(id,uid,entry,origin_ip,origin_port,origin_region,domain_limit,driver,applied) VALUES(?,?,?,?,?,?,?,?,'')")
 .bind(host).bind(uid).bind(&entry).bind(ip.to_string()).bind(port as i32).bind(region).bind(limit).bind(mode()).execute(&mut **t).await?;
    if !network::direct(&cfg) && mode() != "mock" {
        origin_key(t, host).await?;
    }
    Ok(entry)
}
pub(crate) async fn origin_key(t: &mut Tx<'_>, host: &str) -> Result<Option<String>> {
    if network::direct(&network::load(t).await?) {
        return Ok(None);
    }
    let r = q("SELECT entry,origin_sealed FROM hosting_sites WHERE id=? FOR UPDATE")
        .bind(host)
        .fetch_one(&mut **t)
        .await?;
    let aad = format!("hosting-origin/v1|{host}|{}", field(&r, "entry"));
    if let Some(cipher) = r.get::<Option<Vec<u8>>, _>("origin_sealed") {
        return Ok(Some(String::from_utf8(connections::vault(
            &aad, &cipher, false,
        )?)?));
    }
    let raw = format!("{}{}", id(""), id(""));
    let sealed = connections::vault(&aad, raw.as_bytes(), true)
        .map_err(|_| bad("请配置连接主密钥 connections.key"))?;
    q("UPDATE hosting_sites SET origin_sealed=? WHERE id=?")
        .bind(sealed)
        .bind(host)
        .execute(&mut **t)
        .await?;
    Ok(Some(raw))
}
pub(crate) async fn direct_mode(t: &mut Tx<'_>) -> Result<bool> {
    Ok(network::direct(&network::load(t).await?))
}
pub(crate) async fn pending_batch(db: &Pool) -> Result<Vec<String>> {
    Ok(scalar("SELECT id FROM hosting_sites WHERE generation>acknowledged AND driver=? ORDER BY generation,id").bind(mode()).fetch_all(db).await?)
}
pub(crate) async fn pending(db: &Pool) -> Result<Option<String>> {
    Ok(scalar("SELECT id FROM hosting_sites WHERE generation>acknowledged AND driver=? ORDER BY generation,id LIMIT 1").bind(mode()).fetch_optional(db).await?)
}
pub(crate) async fn desired(t: &mut Tx<'_>, host: &str) -> Result<V> {
    let cfg = network::load(t).await?;
    let r = q("SELECT * FROM hosting_sites WHERE id=? FOR UPDATE")
        .bind(host)
        .fetch_one(&mut **t)
        .await?;
    let names=scalar::<_,String>("SELECT domain FROM hosting_domains WHERE host_id=? AND state IN ('syncing','active') ORDER BY BINARY domain").bind(host).fetch_all(&mut **t).await?;
    let domains = names
        .iter()
        .map(|name| json!({"host":name,"txt":true,"enabled":true}))
        .collect::<Vec<_>>();
    Ok(
        json!({"entry":field(&r,"entry"),"domain_limit":r.get::<i32,_>("domain_limit"),"domains":domains,
    "paused":!field(&r,"pause_reason").is_empty(),"revision":r.get::<i64,_>("generation"),"direct":network::direct(&cfg)}),
    )
}
pub(crate) async fn node_applied(t: &mut Tx<'_>, host: &str, revision: i64) -> Result<()> {
    let r = q("SELECT generation,acknowledged FROM hosting_sites WHERE id=? FOR UPDATE")
        .bind(host)
        .fetch_one(&mut **t)
        .await?;
    if revision < 0 || revision > r.get::<i64, _>("generation") {
        return Err(conflict());
    }
    if revision > r.get::<i64, _>("acknowledged") {
        q("UPDATE hosting_sites SET acknowledged=? WHERE id=?")
            .bind(revision)
            .bind(host)
            .execute(&mut **t)
            .await?;
    }
    Ok(())
}
// Only trust observations for the currently registered upstream site.
fn observed(r: &MySqlRow) -> &'static str {
    let Some(site) = r.get::<Option<String>, _>("site_id") else {
        return "unknown";
    };
    let body = r.get::<Option<String>, _>("observation");
    let v = body.and_then(|raw| parse(raw).ok()).unwrap_or(V::Null);
    if v["site"] != site {
        return "unknown";
    }
    match v["status"].as_str() {
        Some("enabled") => "enabled",
        Some("disabled") => "disabled",
        _ => "unknown",
    }
}
async fn verify_summary(db: &Pool) -> Result<&'static str> {
    let rows = q("SELECT s.site_id,c.body AS observation FROM hosting_sites s LEFT JOIN config_store c ON c.item=CONCAT('hosting.verify.',s.entry) WHERE s.driver=? AND s.retiring<>2 AND s.site_id IS NOT NULL")
        .bind(mode())
        .fetch_all(db)
        .await?;
    let mut confirmed = !rows.is_empty();
    for row in rows {
        match observed(&row) {
            "disabled" => return Ok("disabled"),
            "enabled" => (),
            _ => confirmed = false,
        }
    }
    Ok(if confirmed { "enabled" } else { "unknown" })
}
pub async fn list(db: &Pool, uid: Option<&str>) -> Result<V> {
    let mut t = db.begin().await?;
    let cfg = network::load(&mut t).await?;
    t.commit().await?;
    let direct = network::direct(&cfg);
    let mut out = json!({"enabled":true,"direct":direct,"sites":[],"reports":[],"failures":[]});
    let rows = q("SELECT s.*,c.body AS observation FROM hosting_sites s LEFT JOIN config_store c ON c.item=CONCAT('hosting.verify.',s.entry) WHERE s.driver=? AND s.retiring<>2 AND (? IS NULL OR s.uid=?) ORDER BY s.id")
        .bind(mode())
        .bind(uid)
        .bind(uid)
        .fetch_all(db)
        .await?;
    for r in rows {
        let host = field(&r, "id");
        let mut domains = vec![];
        for d in q("SELECT * FROM hosting_domains WHERE host_id=? ORDER BY domain")
            .bind(host)
            .fetch_all(db)
            .await?
        {
            let mut item = json!({"domain":field(&d,"domain"),"state":field(&d,"state"),"expires":d.get::<i64,_>("expires")});
            if uid.is_some() && field(&d, "state") == "pending" {
                item["txt"] = json!(field(&d, "challenge"))
            }
            domains.push(item);
        }
        out["sites"].as_array_mut().unwrap().push(json!({"id":host,"verify_status":if direct{"unknown"}else{observed(&r)},"alias":if direct{field(&r,"origin_ip").to_string()}else{network::alias(&cfg,field(&r,"entry"))},"direct":direct,"target":if uid.is_none()&&cfg["dns"]=="manual"{field(&r,"target")}else{""},"entry":if uid.is_none(){field(&r,"entry")}else{""},"region":field(&r,"origin_region"),"limit":r.get::<i32,_>("domain_limit"),"state":field(&r,"state"),"reason":field(&r,"pause_reason"),"audit":if uid.is_none(){field(&r,"audit_state")}else{""},"domains":domains}));
    }
    if uid.is_none() {
        for r in q("SELECT r.* FROM hosting_reports r JOIN hosting_sites s ON r.host_id=s.id WHERE s.driver=? ORDER BY r.resolved,r.created DESC LIMIT 200").bind(mode()).fetch_all(db).await?{
 out["reports"].as_array_mut().unwrap().push(json!({"id":field(&r,"id"),"host":field(&r,"host_id"),"domain":field(&r,"domain"),"reason":field(&r,"reason"),"decision":field(&r,"decision")}));
 }
        for r in q("SELECT t.* FROM hosting_tasks t JOIN hosting_sites s ON s.current_task=t.id WHERE s.driver=? AND t.state IN ('failed','unknown')").bind(mode()).fetch_all(db).await?{
 out["failures"].as_array_mut().unwrap().push(json!({"id":field(&r,"id"),"host":field(&r,"host_id"),"phase":field(&r,"phase"),"state":field(&r,"state")}));
 }
    }
    Ok(out)
}

pub async fn write(
    db: &Pool,
    uid: &str,
    host: &str,
    action: &str,
    v: &V,
    key: &str,
    admin: bool,
) -> Result<V> {
    if admin && host == "network" {
        let mut reply = network::admin(db, uid, action, v).await?;
        reply["verify_status"] = json!(verify_summary(db).await?);
        return Ok(reply);
    }
    if !(if admin {
        matches!(action, "pause" | "resume" | "resolve" | "retry")
    } else {
        matches!(action, "add" | "verify" | "unbind") || action == "report" && host.is_empty()
    }) {
        return Err(missing());
    }
    let domain = if admin {
        String::new()
    } else {
        valid(st(v, "domain"))?
    };
    let idem = hash(format!("{uid}/{key}"));
    let digest = hash(format!("{admin}/{host}/{action}/{v}"));
    let mut t = db.begin().await?;
    let cfg = network::load(&mut t).await?;
    let direct = network::direct(&cfg);
    if matches!(action, "add" | "verify") && network::reserved(&cfg, &domain) {
        return Err(bad("平台保留域名不可绑定"));
    }
    if matches!(action, "add" | "verify")
        && !direct
        && mode() != "mock"
        && cfg["write_enabled"] != true
    {
        return Err(bad("管理员尚未启用 CDN 写入"));
    }
    let target = if action == "report" {
        reason(v)?;
        scalar::<_, String>("SELECT host_id FROM hosting_domains WHERE domain=? AND state='active'")
            .bind(&domain)
            .fetch_optional(&mut *t)
            .await?
            .ok_or_else(missing)?
    } else {
        host.to_string()
    };
    let r = q("SELECT * FROM hosting_sites WHERE id=? AND driver=? FOR UPDATE")
        .bind(&target)
        .bind(mode())
        .fetch_optional(&mut *t)
        .await?
        .ok_or_else(missing)?;
    if r.get::<i32, _>("retiring") != 0 && !matches!(action, "retry" | "resolve" | "report") {
        return Err(bad("主机正在清理或已撤销"));
    }
    if !admin && action != "report" && field(&r, "uid") != uid {
        return Err(missing());
    }
    if let Some(old) = q("SELECT id,digest FROM hosting_tasks WHERE idem=? FOR UPDATE")
        .bind(&idem)
        .fetch_optional(&mut *t)
        .await?
    {
        if field(&old, "digest") != digest {
            return Err(conflict());
        }
        return Ok(json!({"task":field(&old,"id")}));
    }
    let jid = id("H");
    let current = field(&r, "current_task");
    if !current.is_empty() && !matches!(action, "retry" | "report" | "resolve" | "pause") {
        return Err(bad("该主机正在同步或待人工核对"));
    }
    let mut enqueue = false;
    match action{
 "add"=>{
 q("DELETE FROM hosting_domains WHERE state='pending' AND expires<=? AND (host_id=? OR domain=?)").bind(now()).bind(host).bind(&domain).execute(&mut *t).await?;
 let count:i64=scalar("SELECT COUNT(*) FROM hosting_domains WHERE host_id=?").bind(host).fetch_one(&mut *t).await?;
 if count>=r.get::<i32,_>("domain_limit") as i64{return Err(bad("已达到套餐域名数量上限"))}
 q("INSERT INTO hosting_domains(domain,host_id,challenge,expires,state) VALUES(?,?,?,?,'pending')").bind(&domain).bind(host).bind(challenge()).bind(now()+num(&cfg,"txt_minutes")*60_000).execute(&mut *t).await.map_err(|e|if e.as_database_error().is_some_and(|x|x.is_unique_violation()){bad("此域名已被绑定或正在验证")}else{e.into()})?;
 }
 "verify"|"unbind"=>{
 let d=q("SELECT * FROM hosting_domains WHERE domain=? AND host_id=? FOR UPDATE").bind(&domain).bind(host).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
 if action=="unbind"{
 if field(&d,"state")=="pending"{q("DELETE FROM hosting_domains WHERE domain=? AND host_id=?").bind(&domain).bind(host).execute(&mut *t).await?;}
 else{q("UPDATE hosting_domains SET state='removing' WHERE domain=? AND host_id=?").bind(&domain).bind(host).execute(&mut *t).await?;enqueue=true}
 }else if field(&d,"state")!="pending"{return Err(conflict())}
 else if d.get::<i64,_>("expires")<=now(){
 q("UPDATE hosting_domains SET challenge=?,expires=? WHERE domain=?").bind(challenge()).bind(now()+num(&cfg,"txt_minutes")*60_000).bind(&domain).execute(&mut *t).await?;
 }else{
 auth::limit(uid)?;
 let expected=if direct{field(&r,"origin_ip").to_string()}else{network::alias(&cfg,field(&r,"entry"))};
 let adapter=Adapter::network(cfg.clone()).await.map_err(|_|bad("请检查主机网络配置"))?;
 adapter.verify(&domain,field(&d,"challenge"),&expected).await.map_err(|_|bad("未查到匹配的 TXT 和域名解析，请确认解析后重试"))?;
 if d.get::<i64,_>("expires")<=now(){return Err(conflict())}
 q("UPDATE hosting_domains SET state='syncing',challenge='',checked=? WHERE domain=?").bind(now()).bind(&domain).execute(&mut *t).await?;
 enqueue=true
 }
 }
 "pause"|"resume"=>{
 let why=reason(v)?;
 if action=="resume" && field(&r,"pause_reason").is_empty(){return Err(conflict())}
 q("UPDATE hosting_sites SET pause_reason=? WHERE id=?").bind(if action=="pause"{why}else{""}).bind(host).execute(&mut *t).await?;
 enqueue=current.is_empty();
 if !enqueue{q("UPDATE hosting_tasks SET state='ready',due=? WHERE id=? AND state='failed'").bind(now()).bind(current).execute(&mut *t).await?;}
 }
 "report"=>{
 auth::limit(uid)?;
 if q("INSERT INTO hosting_reports(id,host_id,domain,reporter,reason,created) SELECT ?,host_id,domain,?,?,? FROM hosting_domains WHERE host_id=? AND domain=? AND state='active'").bind(id("R")).bind(uid).bind(reason(v)?).bind(now()).bind(&target).bind(&domain).execute(&mut *t).await?.rows_affected()!=1{return Err(missing())}
 }
 "resolve"=>{
 if q("UPDATE hosting_reports SET decision=?,resolved=? WHERE id=? AND host_id=? AND resolved=0").bind(reason(v)?).bind(now()).bind(st(v,"report")).bind(host).execute(&mut *t).await?.rows_affected()!=1{return Err(conflict())}
 }
 "retry"=>{
 if q("UPDATE hosting_tasks SET state='ready',due=?,attempts=0,partial_since=0 WHERE id=? AND host_id=? AND state='failed'").bind(now()).bind(current).bind(host).execute(&mut *t).await?.rows_affected()!=1{return Err(conflict())}
 q("UPDATE hosting_sites SET state='syncing' WHERE id=?").bind(host).execute(&mut *t).await?;
 }
 _=>return Err(missing())
 }
    q("INSERT INTO hosting_tasks(id,host_id,actor,idem,digest,action,state,phase,due,created) VALUES(?,?,?,?,?,?,?,'plan',?,?)")
 .bind(&jid).bind(&target).bind(uid).bind(idem).bind(digest).bind(action).bind(if enqueue{"ready"}else{"done"}).bind(now()).bind(now()).execute(&mut *t).await?;
    if enqueue || action == "pause" {
        q("UPDATE hosting_sites SET generation=generation+1 WHERE id=?")
            .bind(&target)
            .execute(&mut *t)
            .await?;
    }
    if enqueue {
        q("UPDATE hosting_sites SET current_task=?,state='syncing' WHERE id=?")
            .bind(&jid)
            .bind(&target)
            .execute(&mut *t)
            .await?;
    }
    audit(
        &mut t,
        uid,
        &format!("hosting.{action}"),
        &target,
        if admin { st(v, "reason") } else { &domain },
    )
    .await?;
    t.commit().await?;
    Ok(json!({"task":jid}))
}

struct Site {
    verify_status: Option<&'static str>,
    host: String,
    entry: String,
    ip: String,
    port: u16,
    site: String,
    dns: String,
    target: String,
    applied: String,
    wanted: String,
    paused: bool,
}
impl Site {
    async fn record_verification(&self, t: &mut Tx<'_>) -> Result<()> {
        let Some(status) = self.verify_status else {
            return Ok(());
        };
        let key = format!("hosting.verify.{}", self.entry);
        if self.site.is_empty() {
            q("DELETE FROM config_store WHERE item=?")
                .bind(key)
                .execute(&mut **t)
                .await?;
        } else {
            let value = json!({"site":self.site,"status":status});
            save(t, &key, &value).await?;
        }
        Ok(())
    }

    fn path(&self) -> Result<String> {
        let id = self.site.parse::<u64>()?;
        anyhow::ensure!(id > 0 && self.site == id.to_string());
        Ok(format!("/{id}"))
    }
}
#[cfg(test)]
async fn step(db: &Pool) -> Result<bool> {
    advance_one(db, None).await
}
async fn advance_one(db: &Pool, app: Option<&App>) -> Result<bool> {
    let mut t = db.begin().await?;
    let mut cfg = network::load(&mut t).await?;
    let direct = network::direct(&cfg);
    let Some(task)=q("SELECT t.id,t.host_id FROM hosting_tasks t JOIN hosting_sites s ON t.id=s.current_task WHERE t.state='ready' AND t.due<=? AND s.driver=? AND (s.generation=s.acknowledged OR s.driver='mock') ORDER BY t.due LIMIT 1").bind(now()).bind(mode()).fetch_optional(&mut *t).await? else{return Ok(false)};
    let jid = field(&task, "id");
    let r = q("SELECT * FROM hosting_sites WHERE id=? AND current_task=? AND driver=? FOR UPDATE")
        .bind(field(&task, "host_id"))
        .bind(jid)
        .bind(mode())
        .fetch_optional(&mut *t)
        .await?
        .ok_or_else(conflict)?;
    let Some(job) =
        q("SELECT * FROM hosting_tasks WHERE id=? AND state='ready' AND due<=? FOR UPDATE")
            .bind(jid)
            .bind(now())
            .fetch_optional(&mut *t)
            .await?
    else {
        return Ok(false);
    };
    let phase = field(&job, "phase");
    let host = field(&r, "id");
    let wanted=scalar::<_,String>("SELECT domain FROM hosting_domains WHERE host_id=? AND state IN ('syncing','active') ORDER BY BINARY domain").bind(host).fetch_all(&mut *t).await?.join(" ");
    let retiring = field(&job, "action") == "retire";
    let mut s = Site {
        verify_status: None,
        host: host.to_owned(),
        entry: field(&r, "entry").into(),
        ip: field(&r, "origin_ip").into(),
        port: u16::try_from(r.get::<i32, _>("origin_port"))?,
        site: r.get::<Option<String>, _>("site_id").unwrap_or_default(),
        dns: r.get::<Option<String>, _>("dns_id").unwrap_or_default(),
        target: field(&r, "target").into(),
        applied: field(&r, "applied").into(),
        wanted: if retiring { String::new() } else { wanted },
        paused: !field(&r, "pause_reason").is_empty(),
    };
    if !direct && mode() != "mock" {
        if cfg["write_enabled"] != true {
            return Ok(false);
        }
        cfg["origins"] = json!({s.entry.clone():origin_key(&mut t,host).await?});
    }
    if phase == "cert" && field(&job, "action") == "certificate" {
        cfg["previous_cert"] = json!(field(&job, "digest"))
    }
    let adapter = Adapter::network(cfg.clone()).await;
    // Commit a durable intent before the only non-idempotent site creation.
    if !direct
        && s.site.is_empty()
        && !s.wanted.is_empty()
        && phase == "plan"
        && match &adapter {
            Ok(a) => a.prepare(&s).is_ok() && a.confirmed(&s).await.unwrap_or(false),
            Err(_) => false,
        }
    {
        q("UPDATE hosting_tasks SET phase='sent',due=? WHERE id=?")
            .bind(now() + 30000)
            .bind(jid)
            .execute(&mut *t)
            .await?;
        t.commit().await?;
        let receipt = adapter?.create(&s).await;
        let mut next = db.begin().await?;
        q("SELECT id FROM hosting_sites WHERE id=? AND current_task=? FOR UPDATE")
            .bind(host)
            .bind(jid)
            .fetch_one(&mut *next)
            .await?;
        if let Ok(site) = receipt {
            q("UPDATE hosting_sites SET site_id=?,applied=? WHERE id=? AND site_id IS NULL")
                .bind(site)
                .bind(&s.wanted)
                .bind(host)
                .execute(&mut *next)
                .await?;
            q("UPDATE hosting_tasks SET phase='sync',due=? WHERE id=?")
                .bind(now())
                .bind(jid)
                .execute(&mut *next)
                .await?;
        } else {
            q("UPDATE hosting_tasks SET due=? WHERE id=?")
                .bind(now())
                .bind(jid)
                .execute(&mut *next)
                .await?;
        }
        next.commit().await?;
        return Ok(true);
    }
    let first = job.get::<i64, _>("partial_since");
    let outcome = if first > 0 && !s.paused && !retiring {
        match &adapter {
            Ok(a) => recheck_partial(a, &mut s).await,
            Err(_) => Ok("partial"),
        }
    } else if direct {
        anyhow::ensure!(s.site.is_empty() && s.dns.is_empty());
        s.applied = s.wanted.clone();
        s.target = s.ip.clone();
        Ok("done")
    } else {
        match &adapter {
            Ok(a) => advance(a, &mut s, phase).await,
            Err(_) => Err(conflict()),
        }
    };
    let outcome = if retiring && matches!(outcome, Ok("done")) {
        match &adapter {
            Ok(a) => a.cleanup(&mut t, &s).await,
            Err(_) => Err(conflict()),
        }
    } else {
        outcome
    };
    let attempts = job.get::<i32, _>("attempts") + 1;
    let partial = matches!(outcome, Ok("partial"));

    let since = if partial && first == 0 { now() } else { first };
    let overdue = partial && now() - since >= num(&cfg, "partial_minutes") * 60_000;
    let mismatch = outcome
        .as_ref()
        .is_err_and(|e| e.to_string() == "alias_mismatch");
    let (state, next) = match outcome {
        Ok("done") => ("done", "done"),
        Ok("unknown") => ("unknown", "sent"),

        Ok("partial") => ("ready", phase),
        Ok(n) if attempts < num(&cfg, "sync_attempts") as i32 => ("ready", n),
        _ if phase == "sent" => ("unknown", "sent"),
        _ => ("failed", phase),
    };
    if state == "done" && retiring {
        q("DELETE FROM hosting_domains WHERE host_id=?")
            .bind(host)
            .execute(&mut *t)
            .await?;
        q("UPDATE hosting_sites SET retiring=2 WHERE id=?")
            .bind(host)
            .execute(&mut *t)
            .await?;
    } else if state == "done" {
        q("DELETE FROM hosting_domains WHERE host_id=? AND state='removing'")
            .bind(host)
            .execute(&mut *t)
            .await?;
        q("UPDATE hosting_domains SET state='active' WHERE host_id=? AND state='syncing'")
            .bind(host)
            .execute(&mut *t)
            .await?;
    }
    let status = match state {
        "done" if retiring => "retired",
        "done" if s.paused => "paused",
        "done" if s.wanted.is_empty() => "idle",
        "done" => "active",
        "failed" if mismatch => "alias_mismatch",
        "ready" if overdue => "partial_error",
        "ready" if partial => "partial",
        "ready" => "syncing",
        x => x,
    };
    s.record_verification(&mut t).await?;
    q("UPDATE hosting_sites SET site_id=NULLIF(?,''),dns_id=NULLIF(?,''),target=?,applied=?,state=?,current_task=? WHERE id=?")
 .bind(&s.site).bind(&s.dns).bind(&s.target).bind(&s.applied).bind(status).bind(if state=="done"{""}else{jid}).bind(&s.host).execute(&mut *t).await?;
    q("UPDATE hosting_tasks SET phase=?,state=?,attempts=?,partial_since=?,due=? WHERE id=?")
        .bind(next)
        .bind(state)
        .bind(attempts)
        .bind(since)
        .bind(
            now()
                + if mode() == "mock" {
                    0
                } else if partial {
                    num(&cfg, "poll_seconds") * 1000
                } else if next == "sync" {
                    15_000
                } else {
                    3000
                },
        )
        .bind(jid)
        .execute(&mut *t)
        .await?;
    let recovered =
        state == "done" && status == "active" && field(&r, "audit_state") == "部分节点异常";
    if state == "failed" || state == "unknown" || overdue || recovered {
        let email = match app {
            Some(a) => mailer::summary(a).await.is_ok_and(|v| v["enabled"] == true),
            None => false,
        };
        alert(
            &mut t,
            host,
            if recovered {
                "正常"
            } else if retiring {
                "主机撤销未确认，需人工核对"
            } else if mismatch {
                "共用入口不一致，请改用逐条别名"
            } else if overdue {
                "部分节点异常"
            } else {
                "网络任务失败或回执未知"
            },
            email,
        )
        .await?;
    }
    if state != "ready" {
        audit(&mut t, "system", "hosting.sync", host, status).await?;
    }
    t.commit().await?;
    Ok(true)
}
async fn recheck_partial(a: &(impl Cdn + Dns), s: &mut Site) -> Result<&'static str> {
    let Ok(remote) = a.read(s).await else {
        return Ok("partial");
    };
    s.verify_status = Some(remote.verify_status);
    anyhow::ensure!(
        remote.domains == s.applied && remote.domains == s.wanted && remote.target == s.target
    );
    if !remote.synced || !remote.enabled || !a.routed(s).await {
        return Ok("partial");
    }
    if a.lookup(s).await.ok().flatten().as_deref() != Some(s.dns.as_str()) {
        return Ok("partial");
    }
    Ok(if a.edges(s).await == Coverage::Full {
        "done"
    } else {
        "partial"
    })
}
async fn advance<'a>(a: &(impl Cdn + Dns), s: &mut Site, phase: &'a str) -> Result<&'a str> {
    if phase == "sent" {
        a.reconcile(s).await?;
        return Ok("unknown");
    }
    if s.site.is_empty() {
        anyhow::ensure!(s.wanted.is_empty() && s.dns.is_empty());
        return Ok("done");
    }
    let remote = a.read(s).await?;
    s.verify_status = Some(remote.verify_status);
    anyhow::ensure!(remote.domains == s.applied || phase == "change" && remote.domains == s.wanted);
    anyhow::ensure!(s.target.is_empty() || remote.target == s.target);
    if !remote.synced {
        if remote.failed
            && remote.enabled
            && !s.paused
            && !s.wanted.is_empty()
            && remote.domains == s.wanted
            && !s.target.is_empty()
            && !s.dns.is_empty()
            && a.routed(s).await
            && a.edges(s).await != Coverage::Missing
        {
            return Ok("partial");
        }
        return Ok(phase);
    }
    s.target = remote.target;
    if remote.enabled && (s.paused || s.wanted.is_empty()) {
        a.update(s, false, false).await?;
        return Ok("sync");
    }
    if s.wanted.is_empty() {
        if a.shared() {
            s.dns.clear();
        }
        if !s.dns.is_empty() {
            let found = a.lookup(s).await?;
            if a.manual() && found.is_some() {
                return Ok("sync");
            }
            if found.as_deref() == Some(s.dns.as_str()) {
                a.remove(s).await?;
                return Ok("removed");
            }
            anyhow::ensure!(found.is_none() && (phase == "removed" || a.manual()));
            s.dns.clear();
            return Ok("delete");
        }
        anyhow::ensure!(!remote.enabled && (a.shared() || a.lookup(s).await?.is_none()));
        a.delete(s).await?;
        s.site.clear();
        s.applied.clear();
        s.target.clear();
        return Ok("done");
    }
    if phase == "cert" {
        a.update(s, !s.paused, true).await?;
        return Ok("sync");
    }
    if remote.domains != s.wanted {
        if phase != "change" {
            return Ok("change");
        }
        a.update(s, !s.paused, true).await?;
        return Ok("change");
    }
    s.applied = s.wanted.clone();
    let record = a.lookup(s).await?;
    if (a.manual() || a.shared()) && s.dns.is_empty() {
        if let Some(id) = record.as_ref() {
            s.dns = id.clone()
        } else {
            return Ok("sync");
        }
    }
    if s.dns.is_empty() {
        match record {
            None if phase != "dns_sent" => return Ok("dns_sent"),
            None => {
                a.add(s).await?;
                return Ok("dns_check");
            }
            Some(k) if phase == "dns_check" => s.dns = k,
            _ => return Err(conflict()),
        }
    } else {
        anyhow::ensure!(record.as_deref() == Some(s.dns.as_str()))
    }
    if remote.enabled == s.paused {
        a.update(s, !s.paused, false).await?;
        return Ok("sync");
    }
    // Activation may replace the provider DNS record after a successful PUT.
    // Retry only reads. Never recreate the site or repoint the platform alias.
    if remote.enabled {
        if !a.routed(s).await {
            return Ok("sync");
        }
        return Ok(match a.edges(s).await {
            Coverage::Full => "done",
            Coverage::Partial => "partial",
            Coverage::Missing => "sync",
        });
    }
    Ok("done")
}
pub async fn run(app: &App, stop: tokio::sync::watch::Receiver<bool>) {
    tokio::join!(audit_loop(app, stop.clone()), sync_loop(app, stop));
}
async fn sync_loop(app: &App, mut stop: tokio::sync::watch::Receiver<bool>) {
    let db = &app.db;
    let mut review = tokio::time::interval(Duration::from_secs(60));
    while !*stop.borrow() {
        tokio::select! {_=stop.changed()=>break,_=review.tick(),if mode()=="live"=>{let _=tokio::time::timeout(Duration::from_secs(8),observe(db)).await;},_=tokio::time::sleep(Duration::from_secs(1))=>{let _=advance_one(db,Some(app)).await;}}
    }
}

// Advisory only. Inspect the public homepage through the registered CDN address;
// never follow customer redirects, log bodies, or touch the filesystem of a guest.
fn finding(body: &[u8]) -> Option<&'static str> {
    let text = String::from_utf8_lossy(body).to_ascii_lowercase();
    if text.contains("type=\"password\"")
        && (text.contains("助记词") || text.contains("银行卡密码"))
    {
        Some("公开页面同时出现密码框和敏感凭据请求，请人工核对")
    } else if text.contains("stratum+tcp://") && text.contains("webassembly") {
        Some("公开页面出现挖矿协议和计算代码，请人工核对")
    } else {
        None
    }
}
async fn observe(db: &Pool) -> Result<()> {
    let mut t = db.begin().await?;
    let cfg = network::load(&mut t).await?;
    t.commit().await?;
    let Some(row)=q("SELECT d.host_id,d.domain,d.checked,s.target FROM hosting_domains d JOIN hosting_sites s ON d.host_id=s.id WHERE d.state='active' AND d.review_due<=? AND s.state='active' AND s.driver='live' ORDER BY d.review_due LIMIT 1").bind(now()).fetch_optional(db).await? else{return Ok(())};
    let name = valid(field(&row, "domain"))?;
    let host = field(&row, "host_id");
    let checked = row.get::<i64, _>("checked");
    if q("UPDATE hosting_domains SET review_due=? WHERE domain=? AND host_id=? AND checked=? AND review_due<=? AND state='active'").bind(now()+num(&cfg,"review_minutes")*60_000).bind(&name).bind(host).bind(checked).bind(now()).execute(db).await?.rows_affected()!=1{return Ok(())}
    let target = if network::direct(&cfg) {
        field(&row, "target")
            .parse::<std::net::IpAddr>()?
            .to_string()
    } else {
        valid(if cfg["dns"] == "shared" {
            st(&cfg, "shared_target")
        } else {
            field(&row, "target")
        })?
    };
    let addresses = tokio::net::lookup_host((target.as_str(), 443))
        .await?
        .collect();
    let addr = connections::pin(addresses)?;
    let client = reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve(&name, addr)
        .timeout(Duration::from_secs(5))
        .build()?;
    let mut response = client.get(format!("https://{name}/")).send().await?;
    if !response.status().is_success() {
        return Ok(());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        bytes.extend_from_slice(&chunk[..chunk.len().min(131072 - bytes.len())]);
        if bytes.len() == 131072 {
            break;
        }
    }
    if let Some(reason) = finding(&bytes) {
        q("INSERT INTO hosting_reports(id,host_id,domain,reporter,reason,created) SELECT ?,host_id,domain,'system',?,? FROM hosting_domains WHERE host_id=? AND domain=? AND checked=? AND state='active' AND NOT EXISTS(SELECT 1 FROM hosting_reports WHERE host_id=? AND domain=? AND reporter='system' AND resolved=0)").bind(id("R")).bind(reason).bind(now()).bind(host).bind(&name).bind(checked).bind(host).bind(&name).execute(db).await?;
    }
    Ok(())
}

// Purge is gated on an acknowledged retirement. Never infer absence from an API error.
pub(crate) async fn retire(t: &mut Tx<'_>, host: &str) -> Result<bool> {
    let r = q("SELECT * FROM hosting_sites WHERE id=? FOR UPDATE")
        .bind(host)
        .fetch_one(&mut **t)
        .await?;
    if r.get::<i32, _>("retiring") == 2 {
        return Ok(true);
    }
    if !field(&r, "current_task").is_empty() {
        return Ok(false);
    }
    if r.get::<Option<String>,_>("site_id").is_none() && r.get::<Option<String>,_>("dns_id").is_none()
 && scalar::<_,i64>("SELECT COUNT(*) FROM hosting_uploads WHERE entry=? AND state NOT IN ('shared','deleted')").bind(field(&r,"entry")).fetch_one(&mut **t).await?==0 {
  q("DELETE FROM hosting_domains WHERE host_id=?").bind(host).execute(&mut **t).await?;
  q("UPDATE hosting_sites SET retiring=2,state='retired',acknowledged=generation WHERE id=?").bind(host).execute(&mut **t).await?;
  return Ok(true)
 }
    let jid = id("H");
    q("INSERT INTO hosting_tasks(id,host_id,actor,idem,digest,action,state,phase,due,created) VALUES(?,?,'system',?,?,'retire','ready','plan',?,?)").bind(&jid).bind(host).bind(hash(&jid)).bind(hash(host)).bind(now()).bind(now()).execute(&mut **t).await?;
    q("UPDATE hosting_sites SET retiring=1,prior_state=state,state='retiring',current_task=? WHERE id=?").bind(jid).bind(host).execute(&mut **t).await?;
    audit(t, "system", "hosting.retire", host, "queued").await?;
    Ok(false)
}
pub(crate) async fn cancel_retire(t: &mut Tx<'_>, host: &str) -> Result<()> {
    let r = q("SELECT retiring,current_task FROM hosting_sites WHERE id=? FOR UPDATE")
        .bind(host)
        .fetch_one(&mut **t)
        .await?;
    match r.get::<i32, _>("retiring") {
        0 => return Ok(()),
        1 => {
            let n=q("UPDATE hosting_tasks SET state='cancelled' WHERE id=? AND host_id=? AND action='retire' AND phase='plan' AND attempts=0 AND state='ready'").bind(field(&r,"current_task")).bind(host).execute(&mut **t).await?;
            if n.rows_affected() != 1 {
                return Err(bad("正在撤销或等待人工核对，请完成后重新绑定"));
            }
            q("UPDATE hosting_sites SET retiring=0,state=prior_state,current_task='' WHERE id=?")
                .bind(host)
                .execute(&mut **t)
                .await?;
        }
        _ => {
            q("UPDATE hosting_sites SET retiring=0,state='rebind',generation=generation+1 WHERE id=?").bind(host).execute(&mut **t).await?;
        }
    }
    audit(t, "system", "hosting.retire", host, "cancelled").await?;
    Ok(())
}

async fn alert(t: &mut Tx<'_>, host: &str, status: &str, email: bool) -> Result<()> {
    let old: String = scalar("SELECT audit_state FROM hosting_sites WHERE id=? FOR UPDATE")
        .bind(host)
        .fetch_one(&mut **t)
        .await?;
    if old == status {
        return Ok(());
    }
    q("UPDATE hosting_sites SET audit_state=? WHERE id=?")
        .bind(status)
        .bind(host)
        .execute(&mut **t)
        .await?;
    if old.is_empty() && status == "正常" {
        return Ok(());
    }
    audit(t, "system", "hosting.audit", host, status).await?;
    for r in q("SELECT id,email FROM users WHERE role_code='admin'")
        .fetch_all(&mut **t)
        .await?
    {
        let uid = field(&r, "id");
        notify::enqueue_event_in_tx(
            t,
            &id("hosting-"),
            "hosting_network",
            uid,
            if email { field(&r, "email") } else { "" },
            &json!({"instanceId":host,"status":status}),
        )
        .await?;
    }
    Ok(())
}

async fn inspect_one(app: &App) -> Result<bool> {
    let mut t = app.db.begin().await?;
    let cfg = network::load(&mut t).await?;
    if cfg["provider"] != "cdnfly" {
        return Ok(false);
    }
    let Some(r)=q("SELECT * FROM hosting_sites WHERE driver='live' AND site_id IS NOT NULL AND state='active' AND current_task='' AND audit_due<=? ORDER BY audit_due,id LIMIT 1 FOR UPDATE").bind(now()).fetch_optional(&mut *t).await? else{return Ok(false)};
    let host = field(&r, "id");
    let mut s = Site {
        verify_status: None,
        host: host.into(),
        entry: field(&r, "entry").into(),
        ip: field(&r, "origin_ip").into(),
        port: u16::try_from(r.get::<i32, _>("origin_port"))?,
        site: field(&r, "site_id").into(),
        dns: r.get::<Option<String>, _>("dns_id").unwrap_or_default(),
        target: field(&r, "target").into(),
        applied: field(&r, "applied").into(),
        wanted: field(&r, "applied").into(),
        paused: false,
    };
    let due = now() + num(&cfg, "audit_minutes") * 60_000;
    q("UPDATE hosting_sites SET audit_due=? WHERE id=?")
        .bind(due)
        .bind(host)
        .execute(&mut *t)
        .await?;
    t.commit().await?;
    let status = tokio::time::timeout(Duration::from_secs(90), async {
        Adapter::network(cfg.clone()).await?.inspect(&mut s).await
    })
    .await
    .ok()
    .and_then(Result::ok)
    .unwrap_or_else(|| "站点或证书核对失败".into());
    let smtp = mailer::summary(app)
        .await
        .is_ok_and(|v| v["enabled"] == true);
    let mut t = app.db.begin().await?;
    if network::load(&mut t).await?["version"]==cfg["version"] && q("SELECT id FROM hosting_sites WHERE id=? AND audit_due=? AND generation=? AND state='active' AND current_task='' FOR UPDATE").bind(host).bind(due).bind(r.get::<i64,_>("generation")).fetch_optional(&mut *t).await?.is_some(){
  s.record_verification(&mut t).await?;
  alert(&mut t,host,&status,smtp).await?;
 }
    t.commit().await?;
    Ok(true)
}
async fn audit_loop(app: &App, mut stop: tokio::sync::watch::Receiver<bool>) {
    while !*stop.borrow() {
        let pause = if matches!(inspect_one(app).await, Ok(true)) {
            2
        } else {
            60
        };
        tokio::select! {_=stop.changed()=>break,_=tokio::time::sleep(Duration::from_secs(pause))=>{}}
    }
}

#[cfg(test)]
pub(crate) async fn mock_bind(db: &Pool, uid: &str, host: &str, domain: &str) -> Result<()> {
    anyhow::ensure!(mode() == "mock");
    let name = valid(domain)?;
    let v = json!({"domain": name});
    write(db, uid, host, "add", &v, &id("K"), false).await?;
    let row = q("SELECT d.challenge,s.entry FROM hosting_domains d JOIN hosting_sites s ON s.id=d.host_id WHERE d.host_id=? AND d.domain=? AND s.uid=? AND s.driver='mock'")
        .bind(host)
        .bind(&name)
        .bind(uid)
        .fetch_one(db)
        .await?;
    let alias = format!("{}.host.example.com", field(&row, "entry"));
    driver::MOCK
        .lock()
        .unwrap()
        .answers
        .insert(name, (field(&row, "challenge").to_owned(), alias));
    write(db, uid, host, "verify", &v, &id("K"), false).await?;
    mock_drain(db).await
}

#[cfg(test)]
pub(crate) async fn mock_drain(db: &Pool) -> Result<()> {
    anyhow::ensure!(mode() == "mock");
    for _ in 0..64 {
        if !step(db).await? {
            return Ok(());
        }
    }
    Err(conflict())
}
