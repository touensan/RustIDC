use super::*;

const KEYS: [&str; 3] = ["api_key", "api_secret", "dns_secret"];
fn defaults() -> V {
    json!({"provider":"direct","dns":"shared","shared_target":"","audit_minutes":1440,"warn_days":30,"urgent_days":7,"reserved":"","alias_root":"","zone_name":"","zone":0,
 "cdn_url":"","account":0,"package":0,"cname_suffix":"","dns_url":"","dns_uid":"","line":"","ttl":600,
 "verify_tls":true,"write_enabled":false,"partial_minutes":45,"review_minutes":1440,"domain_limit":10,
 "txt_minutes":1440,"poll_seconds":60,"sync_attempts":40,"certificates":{}})
}
pub(super) fn direct(cfg: &V) -> bool {
    cfg["provider"] == "direct"
}
pub(super) fn alias(cfg: &V, entry: &str) -> String {
    format!("{entry}.{}", st(cfg, "alias_root"))
}
pub(super) fn reserved(cfg: &V, name: &str) -> bool {
    st(cfg, "reserved")
        .split_whitespace()
        .chain([st(cfg, "alias_root")])
        .any(|d| !d.is_empty() && (name == d || name.ends_with(&format!(".{d}"))))
}
fn number(v: &V, k: &str, min: i64, max: i64) -> Result<i64> {
    v[k].as_i64()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| bad("请检查网络设置中的数字范围"))
}
fn public(cfg: &V, version: i64) -> V {
    let mut value = defaults();
    for (k, v) in value.as_object_mut().unwrap() {
        if let Some(raw) = cfg.get(k) {
            *v = raw.clone()
        }
    }
    value["version"] = json!(version);
    for k in KEYS {
        value[format!("{k}_saved")] = json!(!st(cfg, k).is_empty());
    }
    value
}
fn aad(cfg: &V) -> String {
    format!(
        "hosting/v1|{}|{}|{}|{}",
        st(cfg, "cdn_url"),
        cfg["account"],
        st(cfg, "dns_url"),
        st(cfg, "dns_uid")
    )
}
fn unpack(r: &MySqlRow) -> Result<V> {
    let mut cfg = public(
        &serde_json::from_str::<V>(field(r, "options"))?,
        r.get("version"),
    );
    if let Some(bytes) = r.get::<Option<Vec<u8>>, _>("sealed") {
        let data = connections::vault(&aad(&cfg), &bytes, false)
            .map_err(|_| bad("无法解密网络凭据，请检查连接主密钥"))?;
        let keys: V = serde_json::from_slice(&data)?;
        for k in KEYS {
            cfg[k] = keys[k].clone();
        }
    }
    Ok(cfg)
}
pub(super) async fn load(t: &mut Tx<'_>) -> Result<V> {
    let r = q("SELECT * FROM hosting_network WHERE singleton=1 LOCK IN SHARE MODE")
        .fetch_one(&mut **t)
        .await?;
    let mut cfg = unpack(&r)?;
    if mode() == "mock" {
        cfg["provider"] = json!("mock");
        cfg["alias_root"] = json!("host.example.com");
        cfg["reserved"] = json!("example.com");
        cfg["dns"] = json!("mock");
    }
    Ok(cfg)
}
fn endpoint(raw: &str) -> Result<String> {
    let u = reqwest::Url::parse(raw).map_err(|_| bad("请填写服务商 HTTPS 地址"))?;
    if u.scheme() != "https"
        || u.domain().is_none()
        || u.port().is_some()
        || u.origin().ascii_serialization() != raw.trim_end_matches('/').to_ascii_lowercase()
    {
        return Err(bad("接口仅接受 HTTPS 域名，不含路径、凭据或非标准端口"));
    }
    Ok(u.origin().ascii_serialization())
}
fn make(old: &V, v: &V) -> Result<V> {
    let mut cfg = defaults();
    for (k, value) in cfg.as_object_mut().unwrap() {
        if let Some(input) = v.get(k) {
            if std::mem::discriminant(input) != std::mem::discriminant(value) {
                return Err(bad("请检查网络字段类型"));
            }
            *value = input.clone();
        }
    }
    for (k, min, max) in [
        ("ttl", 60, 86400),
        ("audit_minutes", 5, 525600),
        ("warn_days", 2, 365),
        ("urgent_days", 1, 364),
        ("partial_minutes", 1, 1440),
        ("review_minutes", 1, 525600),
        ("domain_limit", 1, i32::MAX as i64),
        ("txt_minutes", 1, 10080),
        ("poll_seconds", 15, 600),
        ("sync_attempts", 1, 500),
    ] {
        number(&cfg, k, min, max)?;
    }
    if num(&cfg, "warn_days") <= num(&cfg, "urgent_days") {
        return Err(bad("到期提醒天数须大于紧急提醒天数"));
    }
    if !cfg["write_enabled"].is_boolean() || !cfg["verify_tls"].is_boolean() {
        return Err(bad("请选择写入与回源验签方式"));
    }
    let reserved = st(&cfg, "reserved")
        .split_whitespace()
        .map(valid)
        .collect::<Result<Vec<_>>>()?;
    cfg["reserved"] = json!(reserved.join(" "));
    if direct(&cfg) {
        cfg["certificates"] = json!({});
        cfg["dns"] = json!("shared");
        cfg["alias_root"] = json!("");
        cfg["write_enabled"] = json!(false);
        return Ok(cfg);
    }
    if cfg["provider"] != "cdnfly" || !matches!(st(&cfg, "dns"), "manual" | "rainbow" | "shared") {
        return Err(bad("不支持此网络驱动"));
    }
    for k in ["alias_root", "cname_suffix"] {
        cfg[k] = json!(valid(st(&cfg, k))?);
    }
    if st(&cfg, "alias_root").len() > 226 {
        return Err(bad("别名根域过长"));
    }
    for k in ["account", "package"] {
        number(&cfg, k, 1, i64::MAX)?;
    }
    cfg["cdn_url"] = json!(endpoint(st(&cfg, "cdn_url"))?);
    if cfg["dns"] == "shared" {
        let target = valid(st(&cfg, "shared_target"))?;
        if self::reserved(&cfg, &target) {
            return Err(bad("固定入口不得指向平台保留域或别名自身"));
        }
        cfg["shared_target"] = json!(target);
    } else {
        cfg["shared_target"] = json!("")
    }
    if cfg["dns"] == "rainbow" {
        cfg["dns_url"] = json!(endpoint(st(&cfg, "dns_url"))?);
        cfg["zone_name"] = json!(valid(st(&cfg, "zone_name"))?);
        let zone = st(&cfg, "zone_name");
        if st(&cfg, "alias_root") != zone && !st(&cfg, "alias_root").ends_with(&format!(".{zone}"))
        {
            return Err(bad("别名根域必须位于所选 DNS 区内"));
        }
        number(&cfg, "zone", 1, i64::MAX)?;
        if st(&cfg, "dns_uid").is_empty() || st(&cfg, "line").is_empty() {
            return Err(bad("请填写 DNS 用户及线路"));
        }
    }
    let certs = cfg["certificates"]
        .as_object()
        .ok_or_else(|| bad("证书引用应为对象"))?;
    for (entry, c) in certs {
        if entry.len() != 12
            || !entry
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            || st(c, "name").is_empty()
            || st(c, "domains").is_empty()
            || c.as_object().is_none_or(|x| {
                x.keys()
                    .any(|k| !["id", "name", "domains", "fingerprint"].contains(&k.as_str()))
            })
        {
            return Err(bad("按主机标识填写证书 id、name 与 domains，不接收私钥"));
        }
        number(c, "id", 1, i64::MAX)?;
        if c.get("fingerprint").is_some()
            && (st(c, "fingerprint").len() != 64
                || !st(c, "fingerprint").bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(bad("证书指纹无效"));
        }
        if old["certificates"][entry].get("fingerprint").is_some()
            && old["certificates"][entry]["id"] == c["id"]
            && old["certificates"][entry] != *c
        {
            return Err(bad("已上传证书引用不可修改"));
        }
        for d in st(c, "domains").split_whitespace() {
            valid(d)?;
        }
    }
    for k in KEYS {
        let dns = k == "dns_secret";
        if dns && cfg["dns"] != "rainbow" {
            continue;
        }
        let same = if dns {
            old["dns_url"] == cfg["dns_url"] && old["dns_uid"] == cfg["dns_uid"]
        } else {
            old["cdn_url"] == cfg["cdn_url"] && old["account"] == cfg["account"]
        };
        let mut secret = st(v, k);
        if secret.is_empty() && same {
            secret = st(old, k);
        }
        if secret.is_empty() || secret.len() > 1024 || secret.chars().any(char::is_control) {
            return Err(bad("请补全凭据，更换接口或账号后须重新填写"));
        }
        cfg[k] = json!(secret);
    }
    Ok(cfg)
}
pub(super) async fn admin(db: &Pool, uid: &str, action: &str, v: &V) -> Result<V> {
    let mut t = db.begin().await?;
    let row = q("SELECT * FROM hosting_network WHERE singleton=1")
        .fetch_one(&mut *t)
        .await?;
    let old = unpack(&row)?;
    let version = row.get::<i64, _>("version");
    if action == "settings" {
        return Ok(public(&old, version));
    }
    if !matches!(action, "test" | "save" | "upload") {
        return Err(missing());
    }
    if v["version"].as_i64() != Some(version) {
        return Err(bad("网络设置已更新，请刷新"));
    }
    if action == "upload" {
        t.rollback().await?;
        return upload(db, uid, v, old, version).await;
    }
    let cfg = make(&old, v)?;
    if action == "test" {
        t.rollback().await?;
        if direct(&cfg) {
            return Ok(json!({"message":"直连模式无需连接上游，已检查配置"}));
        }
        if cfg!(any(test, feature = "lab")) {
            return Err(bad("隔离环境不连接真实服务商"));
        }
        Adapter::network(cfg)
            .await
            .map_err(|_| bad("请检查服务商接口与公网解析"))?
            .test_connection()
            .await
            .map_err(|_| bad("请检查账号套餐、固定入口与泛解析，或 DNS 区与线路"))?;
        return Ok(json!({"message":"已只读核对连接及所选资源"}));
    }
    let mut options = cfg.clone();
    let mut keys = json!({});
    for k in KEYS {
        keys[k] = options
            .as_object_mut()
            .unwrap()
            .remove(k)
            .unwrap_or(V::Null);
    }
    let sealed = if direct(&cfg) {
        None
    } else {
        Some(
            connections::vault(&aad(&cfg), keys.to_string().as_bytes(), true)
                .map_err(|_| bad("缺少可用的连接主密钥 connections.key"))?,
        )
    };
    if q("UPDATE hosting_network SET options=?,sealed=?,updated=?,version=version+1 WHERE singleton=1 AND version=?")
  .bind(options.to_string()).bind(sealed).bind(now()).bind(version).execute(&mut *t).await?.rows_affected()!=1{return Err(conflict())}
    let fallback=old["dns"]=="shared" && cfg["dns"]=="manual" && ["provider","account","alias_root","package","cdn_url","cname_suffix"].iter().all(|k|cfg[*k]==old[*k]) && q("SELECT id FROM hosting_sites WHERE (site_id IS NOT NULL OR current_task<>'') AND (state<>'alias_mismatch' OR dns_id IS NOT NULL) LIMIT 1 FOR UPDATE").fetch_optional(&mut *t).await?.is_none();
    if !fallback && ["provider","dns","shared_target","alias_root","zone","zone_name","account","package","cdn_url","dns_url","dns_uid","cname_suffix"].iter().any(|k|cfg[*k]!=old[*k])
  && q("SELECT id FROM hosting_sites WHERE site_id IS NOT NULL OR current_task<>'' OR EXISTS(SELECT 1 FROM hosting_domains WHERE host_id=hosting_sites.id) LIMIT 1 FOR UPDATE").fetch_optional(&mut *t).await?.is_some(){return Err(bad("已有域名或在途任务，请先完成迁移再更换网络归属"))}
    audit(&mut t, uid, "hosting.network", "network", "save").await?;
    t.commit().await?;
    Ok(public(&cfg, version + 1))
}

async fn upload(db: &Pool, uid: &str, v: &V, mut cfg: V, version: i64) -> Result<V> {
    if cfg["provider"] != "cdnfly" || cfg["write_enabled"] != true {
        return Err(bad("请先保存 CDN 设置并启用写入"));
    }
    let entry = st(v, "entry");
    let pem = st(v, "cert");
    let key = st(v, "key");
    let host: String =
        scalar("SELECT id FROM hosting_sites WHERE entry=? AND driver='live' AND retiring=0")
            .bind(entry)
            .fetch_optional(db)
            .await?
            .ok_or_else(missing)?;
    let mut t = db.begin().await?;
    let settings = q("SELECT version FROM hosting_network WHERE singleton=1 FOR UPDATE")
        .fetch_one(&mut *t)
        .await?;
    if settings.get::<i64, _>("version") != version {
        return Err(conflict());
    }
    let snapshot = desired(&mut t, &host).await?;
    if st(&snapshot, "entry") != entry {
        return Err(conflict());
    }
    let domains = snapshot["domains"]
        .as_array()
        .ok_or_else(conflict)?
        .iter()
        .map(|d| st(d, "host"))
        .collect::<Vec<_>>()
        .join(" ");
    if domains.is_empty() {
        return Err(bad("请先完成域名 TXT 验证"));
    }
    let fp = driver::validate_upload(pem, key, &domains)
        .await
        .map_err(|_| bad("请核对完整公信证书链、私钥和全部已验证域名"))?;
    let name = format!("rustidc-{entry}-{}", &fp[..16]);
    let a = Adapter::network(cfg.clone())
        .await
        .map_err(|_| bad("无法连接 CDN"))?;
    q("INSERT INTO hosting_uploads(entry,fingerprint,name,domains,state,created) VALUES(?,?,?,?,'sent',?)").bind(entry).bind(&fp).bind(&name).bind(&domains).bind(now()).execute(&mut *t).await.map_err(|_|bad("此证书已登记或正在对账，请勿重复提交"))?;
    audit(&mut t, uid, "hosting.certificate", &host, "sent").await?;
    t.commit().await?;
    let cid = a
        .upload(&name, pem, key, &domains, &fp)
        .await
        .map_err(|_| bad("上传回执或指纹未确认，请按登记名称人工核对，勿重发"))?;
    let mut t = db.begin().await?;
    let locked = q("SELECT version FROM hosting_network WHERE singleton=1 FOR UPDATE")
        .fetch_one(&mut *t)
        .await?;
    q("UPDATE hosting_uploads SET state='registered',cert_id=? WHERE entry=? AND fingerprint=? AND state='sent'").bind(cid.to_string()).bind(entry).bind(&fp).execute(&mut *t).await?;
    let row=q("SELECT generation,retiring,site_id,current_task,state FROM hosting_sites WHERE id=? FOR UPDATE").bind(&host).fetch_one(&mut *t).await?;
    if locked.get::<i64, _>("version") != version
        || row.get::<i32, _>("retiring") != 0
        || row.get::<i64, _>("generation") != num(&snapshot, "revision")
    {
        t.commit().await?;
        return Err(bad("上传已登记，配置已变化，请人工核对后绑定"));
    }
    let prev = cfg["certificates"][entry]["id"].clone();
    cfg["certificates"][entry] = json!({"id":cid,"name":name,"domains":domains,"fingerprint":fp});
    let mut options = cfg.clone();
    for k in KEYS {
        options.as_object_mut().unwrap().remove(k);
    }
    q("UPDATE hosting_network SET options=?,version=version+1,updated=? WHERE singleton=1")
        .bind(options.to_string())
        .bind(now())
        .execute(&mut *t)
        .await?;
    let current = field(&row, "current_task");
    if current.is_empty()
        && row.get::<Option<String>, _>("site_id").is_some()
        && prev.as_u64().is_some()
    {
        let jid = id("H");
        q("INSERT INTO hosting_tasks(id,host_id,actor,idem,digest,action,state,phase,due,created) VALUES(?,?,?,?,?,'certificate','ready','cert',?,?)").bind(&jid).bind(&host).bind(uid).bind(hash(&jid)).bind(prev.to_string()).bind(now()).bind(now()).execute(&mut *t).await?;
        q("UPDATE hosting_sites SET current_task=?,state='syncing' WHERE id=?")
            .bind(&jid)
            .bind(&host)
            .execute(&mut *t)
            .await?;
    }
    audit(&mut t, uid, "hosting.certificate", &host, "registered").await?;
    t.commit().await?;
    Ok(public(&cfg, version + 1))
}
