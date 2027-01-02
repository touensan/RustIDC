use super::*;
const KEYS: [&str; 4] = ["cpu_millis", "memory_mib", "disk_bytes", "mbps"];
pub(super) fn valid_port(port: i64, direct: bool) -> bool {
    (direct && port == 443) || ((1024..=65535).contains(&port) && !matches!(port, 8080 | 19092))
}
pub async fn save(t: &mut Tx<'_>, actor: &str, v: &V) -> Result<V> {
    let key = field(v, "id", 32)?;
    if key.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(bad("节点标识请使用小写字母或数字"));
    }
    if !key
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        || !matches!(st(v, "region"), "mainland" | "overseas")
    {
        return Err(bad("节点标识或区域无效"));
    }
    for k in ["source", "public"] {
        let ip = field(v, k, 45)?
            .parse::<std::net::Ipv4Addr>()
            .map_err(|_| bad("请填写有效 IP 地址"))?;
        if ip.is_unspecified() {
            return Err(bad("请填写节点的具体地址"));
        }
    }
    let port = int(v, "port", 1, 65535)?;
    if !valid_port(port, hosting::direct_mode(t).await?) {
        return Err(bad(
            "请使用直连端口 443 或 1024 以上的可用端口，避开 8080 和 19092",
        ));
    }
    let http = if v.get("httpPort").is_some() {
        int(v, "httpPort", 1, 65535)?
    } else {
        80
    };
    if http == port || !(http == 80 || valid_port(http, false)) {
        return Err(bad(
            "HTTP 请选择 80 或独立的 1024 以上端口，避开 8080 和 19092",
        ));
    }
    let mut cfg = json!({"httpPort":http,"id":key,"name":field(v,"name",64)?,"region":v["region"],"source":v["source"],"public":v["public"],"group":field(v,"group",32)?,"port":port,"water":int(v,"water",0,99)?});
    for (k, max) in [
        ("ram_floor", 1048576),
        ("disk_floor", 1000000),
        ("psi", 100),
        ("swap_pages", 10000000),
    ] {
        cfg["limits"][k] = json!(int(
            &v["limits"],
            k,
            if matches!(k, "psi" | "swap_pages") {
                1
            } else {
                0
            },
            max
        )?);
    }
    for k in KEYS {
        cfg["rates"][k] = json!(int(&v["rates"], k, 1, 10000)?)
    }
    if let Some(raw) = scalar::<_, String>("SELECT settings FROM host_nodes WHERE id=? FOR UPDATE")
        .bind(key)
        .fetch_optional(&mut **t)
        .await?
    {
        let mut old = parse(raw)?;
        cfg["enrolled"] = json!(old["enrolled"] == true);
        if old.get("httpPort").is_none() {
            old["httpPort"] = json!(80)
        }
        let changed = ["source", "public"].iter().any(|k| old[*k] != cfg[*k]);
        let confirm = v["confirmAddress"] == true;
        let raw: String = scalar("SELECT capacity FROM host_nodes WHERE id=? FOR UPDATE")
            .bind(key)
            .fetch_one(&mut **t)
            .await?;
        let mut cap = parse(raw)?;
        if confirm {
            let state = &mut cap["address"];
            let cur = state["current"].clone();
            if cur.is_null()
                || cur != v["capacity"]["address"]["current"]
                || state["pending"] != v["capacity"]["address"]["pending"]
            {
                return Err(bad("地址上报已更新，请刷新后重新确认"));
            }
            let revision = num(&cur, "revision")
                .max(num(&state["pending"], "revision"))
                .checked_add(1)
                .ok_or_else(conflict)?;
            state["pending"] = json!({"source":cfg["source"],"public":cfg["public"],"global":cur["global"],"usable":true,"revision":revision});
            state["blocked"] = json!(true);
            q("UPDATE host_nodes SET capacity=? WHERE id=?")
                .bind(cap.to_string())
                .bind(key)
                .execute(&mut **t)
                .await?;
            let addr = if hosting::direct_mode(t).await? {
                "public"
            } else {
                "source"
            };
            q("UPDATE hosting_sites s JOIN host_allocations a ON a.id=s.id SET s.origin_ip=? WHERE a.node_id=? AND a.state NOT IN ('released','purged')").bind(st(&cfg,addr)).bind(key).execute(&mut **t).await?;
            audit(t, actor, "确认节点地址", key, "待节点心跳确认，暂停新分配").await?;
        } else if changed && !cap["address"].is_null() {
            return Err(bad("请核实地址并勾选确认后下发"));
        }
        if ((changed && !confirm) || ["port","httpPort","region"].iter().any(|k|old[*k]!=cfg[*k])) && q("SELECT id FROM host_allocations WHERE node_id=? AND state<>'purged' LIMIT 1 FOR UPDATE").bind(key).fetch_optional(&mut **t).await?.is_some(){return Err(bad("请先迁移现有主机再修改回源位置"))}
    }
    q("INSERT INTO host_nodes(id,settings,capacity,enabled) VALUES(?,?,'{}',?) ON DUPLICATE KEY UPDATE settings=VALUES(settings),enabled=VALUES(enabled)").bind(key).bind(cfg.to_string()).bind(v["enabled"]==true).execute(&mut **t).await?;
    audit(
        t,
        actor,
        "保存主机节点",
        key,
        if v["enabled"] == true {
            "启用调度"
        } else {
            "停止调度"
        },
    )
    .await?;
    Ok(json!({"id":key}))
}
pub async fn rotate(s: &App, actor: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, actor, v).await?;
    let key = field(v, "id", 32)?;
    if key.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(bad("节点标识请使用小写字母或数字"));
    }
    let revoke = v["revoke"] == true;
    let ticket = if revoke {
        String::new()
    } else {
        format!("{}{}", id(""), id(""))
    };
    let mut t = s.db.begin().await?;
    let command = if revoke {
        String::new()
    } else {
        let cfg = parse(
            scalar::<_, String>("SELECT settings FROM host_nodes WHERE id=? FOR UPDATE")
                .bind(key)
                .fetch_optional(&mut *t)
                .await?
                .ok_or_else(missing)?,
        )?;
        if cfg["enrolled"] == true {
            "sudo /opt/rustidc-node/install rotate".to_string()
        } else {
            let saved =
                scalar::<_, String>("SELECT body FROM config_store WHERE item=? FOR UPDATE")
                    .bind(kit::KEY)
                    .fetch_optional(&mut *t)
                    .await?
                    .map(parse)
                    .transpose()?
                    .unwrap_or(V::Null);
            let source = if let Some(source) = v.get("source") {
                kit::source(source)?
            } else {
                saved.clone()
            };
            let root =
                PathBuf::from(env::var("RUSTIDC_PUBLIC").unwrap_or("public".into())).join("node");
            let site = s.origin.clone();
            let data = json!({"ca":v["ca"],"directory":v["directory"]});
            let chosen = source.clone();
            let command = tokio::task::spawn_blocking(move || {
                kit::command(&site, &root, &chosen, &cfg, &data)
            })
            .await??;
            if saved != source {
                crate::save(&mut t, kit::KEY, &source).await?;
                audit(&mut t, actor, "修改节点发布源", key, "全局安装来源已更新").await?;
            }
            command
        }
    };
    if revoke {
        q("SELECT id FROM host_nodes WHERE id=? FOR UPDATE")
            .bind(key)
            .fetch_optional(&mut *t)
            .await?
            .ok_or_else(missing)?;
        q("UPDATE host_nodes SET enroll_hash='',deadline=0,token_hash='',seen=0,stamp=0 WHERE id=?")
            .bind(key).execute(&mut *t).await?;
        audit(
            &mut t,
            actor,
            "吊销节点凭据",
            key,
            "令牌与未使用的一次码已失效",
        )
        .await?;
    } else {
        q("UPDATE host_nodes SET enroll_hash=?,deadline=? WHERE id=?")
            .bind(hash(&ticket))
            .bind(now() + 600000)
            .bind(key)
            .execute(&mut *t)
            .await?;
        audit(&mut t, actor, "生成节点接入码", key, "兑换前保留已有令牌").await?;
    }
    t.commit().await?;
    Ok(json!({"ticket":ticket,"node_id":key,"command":command}))
}
pub async fn enroll(State(s): State<App>, Json(v): Json<V>) -> Response {
    match exchange(&s.db, st(&v, "ticket")).await {
        Ok(data) => ([(header::CACHE_CONTROL, "no-store")], Json(data)).into_response(),
        Err(_) => StatusCode::UNAUTHORIZED.into_response(),
    }
}
pub(super) async fn exchange(db: &Pool, ticket: &str) -> Result<V> {
    if ticket.len() != 64 {
        return Err(conflict());
    }
    let mut t = db.begin().await?;
    let raw: String =
        scalar("SELECT settings FROM host_nodes WHERE enroll_hash=? AND deadline>? FOR UPDATE")
            .bind(hash(ticket))
            .bind(now())
            .fetch_optional(&mut *t)
            .await?
            .ok_or_else(conflict)?;
    let mut c = parse(raw)?;
    c["enrolled"] = json!(true);
    let token = format!("{}{}", id(""), id(""));
    q("UPDATE host_nodes SET settings=?,seen=0,stamp=0,token_hash=?,enroll_hash='',deadline=0 WHERE id=?")
        .bind(c.to_string())
        .bind(hash(&token))
        .bind(st(&c, "id"))
        .execute(&mut *t)
        .await?;
    audit(&mut t, "node", "节点凭据兑换", st(&c, "id"), "新令牌已生效").await?;
    let ratio = |k: &str| num(&c["rates"], k) as f64 / 100.0;
    let config = json!({"node_id":c["id"],"source_ip":c["source"],"public":c["public"],"https_port":c["port"],"http_port":c["httpPort"].as_i64().unwrap_or(80),"static_only":true,
        "ratios":{"cpu_ratio":ratio("cpu_millis"),"memory_ratio":ratio("memory_mib"),"disk_ratio":ratio("disk_bytes"),"bandwidth_ratio":ratio("mbps")},"water":c["limits"]});
    t.commit().await?;
    Ok(json!({"token":token,"config":config}))
}
pub(super) fn fits(cfg: &V, c: &V, used: &V, want: &V) -> bool {
    let keep = 100 - num(cfg, "water") as i128;
    if KEYS.iter().any(|k| {
        c["remaining"][*k]
            .as_i64()
            .is_some_and(|n| n < num(want, k))
    }) {
        return false;
    }
    if c["address"]["blocked"] == true
        || c["accepting"] != true
        || num(c, "available_mib") as i128 * 100
            < num(&c["total"], "memory_mib") as i128 * (100 - keep)
                + num(want, "memory_mib") as i128 * 100
        || num(c, "free_gib") as i128 * 1073741824 * 100
            < num(&c["total"], "disk_bytes") as i128 * (100 - keep)
                + num(want, "disk_bytes") as i128 * 100
    {
        return false;
    }
    KEYS.iter().all(|&k| {
        let total = num(&c["total"], k) as i128;
        let sold = num(used, k).max(num(&c["allocated"], k)) as i128;
        total > 0
            && (sold + num(want, k) as i128) * 10000 <= total * num(&cfg["rates"], k) as i128 * keep
    })
}
// Quotes and unpaid reservations do not allocate capacity. Payment still uses select.
pub(super) async fn address_available(t: &mut Tx<'_>, o: &V) -> Result<bool> {
    for r in q("SELECT id,settings,capacity,seen FROM host_nodes WHERE enabled=1 ORDER BY high_vm,id FOR UPDATE")
        .fetch_all(&mut **t).await? {
        let cfg = parse(r.get(1))?;
        let key = r.get::<&str,_>(0);
        if o["target"] != format!("node:{key}") && o["target"] != format!("group:{}", st(&cfg,"group")) {
            continue;
        }
        if parse(r.get(2))?["address"]["blocked"] != true && r.get::<i64,_>(3) > now()-15000 {
            return Ok(true);
        }
    }
    Ok(false)
}
pub(super) async fn select(t: &mut Tx<'_>, o: &V) -> Result<Option<(V, i64)>> {
    for r in q("SELECT id,settings,capacity,high_vm FROM host_nodes WHERE enabled=1 AND seen>? AND high_vm<16000 ORDER BY high_vm,id FOR UPDATE").bind(now()-15000).fetch_all(&mut **t).await?{
        let cfg=parse(r.get(1))?;
        let key=r.get::<&str,_>(0);
        if o["target"]!=format!("node:{key}")&&o["target"]!=format!("group:{}",st(&cfg,"group")){continue}
        let mut used=json!({});
        for raw in scalar::<_,String>("SELECT snapshot FROM host_allocations WHERE node_id=? AND state NOT IN ('released','purged') FOR UPDATE").bind(key).fetch_all(&mut **t).await?{
            let sold=parse(raw)?;
            for k in KEYS{used[k]=json!(num(&used,k)+num(&sold["spec"],k))}
        }
        if fits(&cfg,&parse(r.get(2))?,&used,&o["spec"]){return Ok(Some((cfg,r.get::<i64,_>(3)+1)))}
    }
    Ok(None)
}
pub(super) async fn queue(
    t: &mut Tx<'_>,
    rid: &str,
    op: &str,
    mut body: V,
    revision: i64,
) -> Result<()> {
    let r = q("SELECT node_id,vm,generation FROM host_allocations WHERE id=? FOR UPDATE")
        .bind(rid)
        .fetch_one(&mut **t)
        .await?;
    if busy(t, rid).await? {
        return Err(bad("主机有未完成的节点任务"));
    }
    let key = r.get::<&str, _>(0);
    let task = id("T");
    let generation = r.get::<i64, _>(2) + 1;
    body["node_id"] = json!(key);
    body["id"] = json!(task);
    body["vm"] = json!(r.get::<i64, _>(1));
    body["generation"] = json!(generation);
    body["op"] = json!(op);
    q("INSERT INTO host_tasks(id,host_id,node_id,generation,op,state,body,due,revision,created) VALUES(?,?,?,?,?,'ready',?,?,?,?)").bind(task).bind(rid).bind(key).bind(generation).bind(op).bind(body.to_string()).bind(now()).bind(revision).bind(now()).execute(&mut **t).await?;
    Ok(())
}
pub(super) async fn busy(t: &mut Tx<'_>, rid: &str) -> Result<bool> {
    Ok(q("SELECT id FROM host_tasks WHERE host_id=? AND state IN ('ready','sent','unknown','verify') LIMIT 1 FOR UPDATE").bind(rid).fetch_optional(&mut **t).await?.is_some())
}
pub(super) async fn spec(t: &mut Tx<'_>, rid: &str) -> Result<V> {
    let r = q("SELECT uid,entry,snapshot FROM host_allocations WHERE id=?")
        .bind(rid)
        .fetch_one(&mut **t)
        .await?;
    let d = hosting::desired(t, rid).await?;
    let mut spec = parse(r.get(2))?["spec"].take();
    if d["direct"] == true {
        spec["direct"] = json!(true);
        spec["https_redirect"] = json!(d["https_redirect"] == true);
    }
    spec["kind"] = json!("static");
    spec["owner"] = json!(r.get::<&str, _>(0));
    spec["entry"] = json!(r.get::<&str, _>(1));
    spec["domains"] = d["domains"].clone();
    spec["ports"] = json!([]);
    spec["origins"] = json!([]);
    Ok(json!({"spec":spec}))
}
// Never persist arbitrary driver messages. Only these categories cross the trust boundary.
pub(super) fn failure(reason: &str) -> (&'static str, &'static str, &'static str) {
    match reason {
        "certificate"
        | "certificate_missing"
        | "certificate_invalid"
        | "certificate_mismatch"
        | "certificate_unreadable" => (
            "certificate",
            "网站证书暂不可用，请稍后再试。",
            "证书异常，请检查域名、证书与私钥匹配及读取权限。",
        ),
        "capacity" | "memory" | "disk" | "cpu" | "swap" | "memory_psi" => (
            "capacity",
            "暂时没有足够的资源，请稍后再试。",
            "容量不足，请检查节点资源余量和压力水位。",
        ),
        "quota" | "limits" | "resources" | "quota_in_use" => (
            "quota",
            "已超出主机配额，请检查用量。",
            "配额不足，请核对文件数、磁盘和商品规格。",
        ),
        "entry" | "domain" | "origin_key" | "key_conflict" | "entry_invalid" => (
            "entry",
            "网站入口暂不可用，请联系支持。",
            "入口配置异常，请核对域名和回源设置。",
        ),
        "state" | "stale" | "id_conflict" | "occupied" | "missing" | "inactive" | "review"
        | "isolate_first" | "immutable" | "ownership" => (
            "state",
            "主机状态需要核对，请联系支持。",
            "状态冲突，请核对实例归属、代次和隔离状态。",
        ),
        "invalid_input" => (
            "invalid_input",
            "请检查提交的内容。",
            "输入异常，请检查任务参数或上传文件。",
        ),
        "driver_failed" => (
            "driver_failed",
            "节点暂时无法处理，请稍后再试。",
            "执行异常，请检查节点运行服务。",
        ),
        _ => (
            "unknown",
            "操作结果需要核对，请联系支持。",
            "原因未知，请核对节点任务回执及实际状态。",
        ),
    }
}

async fn result(t: &mut Tx<'_>, key: &str, v: &V) -> Result<()> {
    let task = field(v, "id", 40)?;
    let r=q("SELECT a.id,a.vm,b.generation,b.state,b.op,b.attempts,b.revision,b.body FROM host_tasks b JOIN host_allocations a ON a.id=b.host_id WHERE b.id=? AND b.node_id=? FOR UPDATE").bind(task).bind(key).fetch_optional(&mut **t).await?.ok_or_else(missing)?;
    let rid = r.get::<&str, _>(0);
    let generation = r.get::<i64, _>(2);
    if num(v, "vm") != r.get::<i64, _>(1) || num(v, "generation") != generation {
        return Err(conflict());
    }
    match r.get::<&str, _>(3) {
        "sent" => {}
        "ready" => return Err(conflict()),
        _ => return Ok(()),
    }
    let op = r.get::<&str, _>(4);
    let attempts = r.get::<i64, _>(5);
    let code = failure(v["reason"].as_str().filter(|s| s.len() <= 32).unwrap_or("")).0;
    let state = match st(v, "status") {
        "success" => {
            if q("UPDATE host_allocations SET generation=? WHERE id=? AND generation=?")
                .bind(generation)
                .bind(rid)
                .bind(generation - 1)
                .execute(&mut **t)
                .await?
                .rows_affected()
                != 1
            {
                return Err(conflict());
            }
            if op == "create" {
                "verify"
            } else {
                service::applied(t, rid, op, r.get(6)).await?;
                "done"
            }
        }
        "failed" if v["retryable"] == true && attempts < 3 => {
            let mut body = parse(r.get(7))?;
            let next = id("T");
            body["id"] = json!(next);
            q("INSERT INTO host_tasks(id,host_id,node_id,generation,op,state,body,attempts,due,revision,created,reason) VALUES(?,?,?,?,?,'ready',?,?,?,?,?,?)").bind(next).bind(rid).bind(key).bind(generation).bind(op).bind(body.to_string()).bind(attempts+1).bind(now()+5000*(1<<attempts)).bind(r.get::<i64,_>(6)).bind(now()).bind(code).execute(&mut **t).await?;
            "retried"
        }
        "failed" => {
            if op == "create" {
                service::release(t, rid).await?;
            }
            "failed"
        }
        "unknown" | "mismatch_suspended" => {
            q("UPDATE jobs j JOIN host_allocations a ON a.job_id=j.id JOIN orders o ON o.id=j.order_id SET j.step='节点待核对',o.state='核对中' WHERE a.id=? AND j.state='native'").bind(rid).execute(&mut **t).await?;
            service::alert(t, rid, "主机任务结果不明，已冻结，请核对节点代次与站点状态").await?;
            "unknown"
        }
        _ => return Err(conflict()),
    };
    let reason = if matches!(state, "failed" | "unknown" | "retried") {
        code
    } else {
        ""
    };
    q("UPDATE host_tasks SET reason=?,state=?,body='{}' WHERE id=?")
        .bind(reason)
        .bind(state)
        .bind(task)
        .execute(&mut **t)
        .await?;
    audit(t, "node", "节点任务回执", task, state).await
}
// Keep the baseline and pending confirmation in the same row as the heartbeat.
pub(super) fn observe(previous: &V, report: &V, cfg: &V, degraded: bool) -> Result<V> {
    let mut state = previous["address"].clone();
    if report.is_null() {
        if !state.is_null() {
            state["current"] = V::Null;
        }
        return Ok(state);
    }
    let ips = report["global"].as_array().ok_or_else(conflict)?;
    if ips.len() > 256 || !report["usable"].is_boolean() || report["revision"].as_u64().is_none() {
        return Err(conflict());
    }
    let mut global = std::collections::BTreeSet::new();
    for ip in ips {
        global.insert(
            ip.as_str()
                .ok_or_else(conflict)?
                .parse::<std::net::Ipv4Addr>()
                .map_err(|_| conflict())?,
        );
    }
    let source = st(report, "source")
        .parse::<std::net::Ipv4Addr>()
        .map_err(|_| conflict())?;
    let public = st(report, "public")
        .parse::<std::net::Ipv4Addr>()
        .map_err(|_| conflict())?;
    let current = json!({"source":source,"public":public,"usable":report["usable"],"global":global,"revision":report["revision"]});
    if state.is_null() {
        state = json!({"baseline":current,"blocked":false})
    }
    if !degraded && state["pending"] == current && current["usable"] == true {
        state["baseline"] = current.clone();
        state["pending"] = V::Null;
        state["blocked"] = json!(false);
    }
    if current != state["baseline"]
        || current["source"] != cfg["source"]
        || current["public"] != cfg["public"]
        || current["usable"] != true
    {
        state["blocked"] = json!(true);
    }
    state["current"] = current;
    Ok(state)
}
pub(super) async fn heartbeat(db: &Pool, token: &str, v: &V) -> Result<V> {
    let key = field(v, "node_id", 32)?;
    let stamp = num(v, "at");
    if token.len() != 64 {
        return Err(fail(401, "TOKEN", "节点认证失败"));
    }
    if stamp.abs_diff(now() / 1000) > 15 {
        return Err(conflict());
    }
    let mut t = db.begin().await?;
    let info=q("SELECT stamp,capacity,settings FROM host_nodes WHERE id=? AND BINARY id=BINARY ? AND token_hash=? FOR UPDATE").bind(key).bind(key).bind(hash(token)).fetch_optional(&mut *t).await?.ok_or_else(||fail(401,"TOKEN","节点认证失败"))?;
    let prior = info.get::<i64, _>(0);
    let previous = parse(info.get(1))?;
    let cfg = parse(info.get(2))?;
    let degraded = v["address_only"] == true;
    let mut address = previous["address"].clone();
    let mut out = json!({"ack":null,"task":null});
    if !v["result"].is_null() {
        result(&mut t, key, &v["result"]).await?;
        out["ack"] = v["result"]["id"].clone();
    }
    if stamp > prior {
        let c = &v["capacity"];
        address = observe(&previous, &c["address"], &cfg, degraded)?;
        if address["blocked"] == true && previous["address"]["blocked"] != true {
            service::alert(&mut t, key, "节点地址异常，暂停新站和新售卖，请核实地址").await?;
        }
        let soon = c["cert_expiring"].as_array().map_or(0, Vec::len);
        if soon > 0 && num(&previous, "certificates") == 0 {
            service::alert(&mut t, key, "节点证书即将到期").await?
        }
        if c["accepting"] != true && previous["accepting"] != false {
            service::alert(&mut t, key, "节点容量或压力告警，暂停分配").await?
        }
        let cap = json!({"address":address,"certificates":soon,"remaining":c["remaining"],"free_bytes":c["free_bytes"],"total":c["total"],"allocated":c["allocated"],"available_mib":c["available_mib"],"free_gib":c["free_gib"],"accepting":c["accepting"]==true});
        q("UPDATE host_nodes SET stamp=?,seen=?,capacity=?,alerted=0 WHERE id=?")
            .bind(stamp)
            .bind(now())
            .bind(cap.to_string())
            .bind(key)
            .execute(&mut *t)
            .await?;
        for (vm, m) in v["machines"].as_object().ok_or_else(conflict)? {
            let Ok(vm) = vm.parse::<i64>() else { continue };
            let Some(r)=q("SELECT id,state,meter FROM host_allocations WHERE node_id=? AND vm=? AND generation=? AND generation>0 FOR UPDATE").bind(key).bind(vm).bind(num(m,"generation")).fetch_optional(&mut *t).await? else{continue};
            let rid = r.get::<&str, _>(0);
            let old = parse(r.get(2))?;
            let period = st(m, "period");
            if period.len() == 6
                && period.bytes().all(|b| b.is_ascii_digit())
                && period >= st(&old, "period")
                && num(m, "bytes") >= 0
            {
                let gap = m["gap"] == true
                    || (period == st(&old, "period")
                        && (old["gap"] == true || num(m, "bytes") < num(&old, "bytes")));
                let meter = json!({"disk_bytes":m["disk_bytes"].as_u64(),"connections":m["connections"].as_u64(),"period":period,"bytes":num(m,"bytes"),"gap":gap,"at":stamp,"actual":m["actual"]});
                q("UPDATE host_allocations SET meter=? WHERE id=?")
                    .bind(meter.to_string())
                    .bind(rid)
                    .execute(&mut *t)
                    .await?;
            }
            if r.get::<&str, _>(1) == "creating"
                && m["actual"] == "running"
                && m["desired"] == "running"
            {
                service::deliver(&mut t, rid).await?;
                q("UPDATE host_tasks SET state='done' WHERE host_id=? AND state='verify'")
                    .bind(rid)
                    .execute(&mut *t)
                    .await?;
            }
        }
    }
    if !v["capacity"]["address"].is_null() && !address["pending"].is_null() {
        let p = &address["pending"];
        if num(p, "revision") > num(&v["capacity"]["address"], "revision") {
            out["address"] =
                json!({"source":p["source"],"public":p["public"],"revision":p["revision"]});
        }
    }
    // A retry reuses the leased task ID. Other jobs wait for its transaction ACK.
    if !degraded && out["address"].is_null() && out["ack"].is_null() && stamp >= prior
        && q("SELECT id FROM host_tasks WHERE node_id=? AND state='sent' AND due>? LIMIT 1 FOR UPDATE")
            .bind(key).bind(now()).fetch_optional(&mut *t).await?.is_none() {
        if let Some(r)=q("SELECT id,host_id,body,op FROM host_tasks WHERE node_id=? AND state IN ('ready','sent') AND (op<>'create' OR ?=0) AND due<=? ORDER BY (state='sent') DESC,due,id LIMIT 1 FOR UPDATE").bind(key).bind(address["blocked"]==true).bind(now()).fetch_optional(&mut *t).await?{
            let mut task=parse(r.get(2))?;
            if r.get::<&str,_>(3)=="create"{
                if let Some(secret)=hosting::origin_key(&mut t,r.get(1)).await?{task["origin_key"]=json!(secret)}
            }
            out["task"]=task;
            q("UPDATE host_tasks SET state='sent',reason='',due=? WHERE id=?").bind(now()+30000).bind(r.get::<&str,_>(0)).execute(&mut *t).await?;
        }
    }
    t.commit().await?;
    Ok(out)
}
pub async fn poll(State(s): State<App>, h: HeaderMap, Json(v): Json<V>) -> Response {
    let Some(token) = header_value(&h, "authorization").strip_prefix("Bearer ") else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    match heartbeat(&s.db, token, &v).await {
        Ok(out) => ([(header::CACHE_CONTROL, "no-store")], Json(out)).into_response(),
        Err(e) => {
            if let Some(f) = e.downcast_ref::<Fault>() {
                if f.0 == 401 {
                    StatusCode::UNAUTHORIZED.into_response()
                } else {
                    StatusCode::BAD_REQUEST.into_response()
                }
            } else {
                StatusCode::SERVICE_UNAVAILABLE.into_response()
            }
        }
    }
}
