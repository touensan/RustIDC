// Fail closed unless the local instance, owning customer, active plan and current
// provider record all agree. Never repeat a purchase after an unclear response.
use super::*;
fn enabled(s: &App) -> bool {
    !cfg!(feature = "lab")
        && s.procurement == Procurement::Public
        && secret("rain_traffic").as_deref() == Some("authorized")
}
async fn lookup(s: &App, uid: &str, rid: &str) -> Result<(V, V)> {
    let local = views::instance(&s.db, uid, rid).await?;
    if local["policy"]["traffic"]==false{return Err(bad("流量加购未开放"));}
    let mut data = rain::traffic::inspect(s, &local).await?;
    data["enabled"] = json!(enabled(s));
    Ok((local, data))
}
pub async fn options(s: &App, uid: &str, rid: &str) -> Result<V> {
    let (_, mut data) = lookup(s, uid, rid).await?;
    data["history"]=json!(views::many(q("SELECT id,pack_gb AS gb,amount,state,created FROM traffic_orders WHERE uid=? AND instance_id=? ORDER BY created DESC LIMIT 10")
        .bind(uid).bind(rid).fetch_all(&s.db).await?,"id state","gb amount created")?);
    Ok(data)
}
pub async fn charge(s: &App, uid: &str, rid: &str, key: &str, v: &V) -> Result<V> {
    site_ops::check_restriction(&s.db,uid,"order").await?;
    if !enabled(s) {
        return Err(fail(403, "OFF", "流量加购尚未开放"));
    }
    auth::confirm_owner(s, uid, v).await?;
    let digest = hash(format!("{uid}/{key}"));
    let gb = num(v, "gb");
    if let Some(r)=q("SELECT id,state,instance_id,pack_gb,amount FROM traffic_orders WHERE request_hash=? AND uid=?")
        .bind(&digest).bind(uid).fetch_optional(&s.db).await?{
        if r.get::<String,_>(2)!=rid||r.get::<i64,_>(3)!=gb||r.get::<i64,_>(4)!=num(v,"expected"){return Err(conflict())}
        return Ok(json!({"id":r.get::<String,_>(0),"state":r.get::<String,_>(1)}))
    }
    let (local, p) = lookup(s, uid, rid).await?;
    let fee = vals(&p["packs"])?
        .iter()
        .find(|x| num(x, "gb") == gb)
        .map(|x| num(x, "fen"))
        .ok_or_else(|| bad("流量档位有变化，请重新选择"))?;
    if fee != num(v, "expected") || fee > s.limit {
        return Err(bad("加购价格变化或超过采购限额"));
    }
    let request = rain::traffic::TrafficCharge::prepare(&local, gb)?;
    let mut t = s.db.begin().await?;
    site_ops::check_maintenance_in_tx(&mut t).await?;
    site_ops::restriction_in_tx(&mut t,uid,"order").await?;
    let body=scalar::<_,String>("SELECT body FROM instances WHERE id=? AND uid=? AND external_id=? AND pending IS NULL FOR UPDATE")
        .bind(rid).bind(uid).bind(st(&local,"externalId")).fetch_optional(&mut *t).await?.ok_or_else(conflict)?;
    if parse(body)? != local {
        return Err(conflict());
    }
    if q("SELECT id FROM traffic_orders WHERE instance_id=? AND (state='pending' OR created>?) LIMIT 1 FOR UPDATE")
        .bind(rid).bind(now()-60000).fetch_optional(&mut *t).await?.is_some(){return Err(bad("已有加购申请，请稍后核对记录"))}
    let id = id("T");
    q("INSERT INTO traffic_orders VALUES (?,?,?,?,?,?,'pending',?,?)")
        .bind(&id)
        .bind(uid)
        .bind(rid)
        .bind(&digest)
        .bind(gb)
        .bind(fee)
        .bind(now())
        .bind(now())
        .execute(&mut *t)
        .await?;
    sales::post(
        &mut t,
        uid,
        &id,
        None,
        "冻结",
        &format!("加购 {gb} GB · {rid}"),
        0,
        fee,
    )
    .await?;
    t.commit().await?;
    if request.submit().await.is_err() {
        return Ok(json!({"id":id,"state":"pending"}));
    }
    let mut t = s.db.begin().await?;
    let result = settle(&mut t, uid, &id, true, "上游确认").await?;
    t.commit().await?;
    Ok(result)
}
pub async fn resolve(t: &mut Tx<'_>, actor: &str, id: &str, v: &V) -> Result<V> {
    let confirmed = v["delivered"].as_bool().ok_or_else(conflict)?;
    let created = scalar::<_, i64>("SELECT created FROM traffic_orders WHERE id=?")
        .bind(id)
        .fetch_optional(&mut **t)
        .await?
        .ok_or_else(missing)?;
    if created > now() - 300000 {
        return Err(bad("请等待上游处理，五分钟后核实回执"));
    }
    settle(t, actor, id, confirmed, field(v, "reason", 160)?).await
}
async fn settle(t: &mut Tx<'_>, actor: &str, id: &str, ok: bool, reason: &str) -> Result<V> {
    let r=q("SELECT uid,amount,pack_gb,instance_id FROM traffic_orders WHERE id=? AND state='pending' FOR UPDATE")
        .bind(id).fetch_optional(&mut **t).await?.ok_or_else(conflict)?;
    let fee = r.get::<i64, _>(1);
    let state = if ok { "done" } else { "released" };
    let kind = if ok { "流量加购" } else { "流量解冻" };
    sales::post(
        t,
        &r.get::<String, _>(0),
        &format!("finish:{id}"),
        None,
        kind,
        &format!("{} GB · {}", r.get::<i64, _>(2), r.get::<String, _>(3)),
        if ok { -fee } else { 0 },
        -fee,
    )
    .await?;
    q("UPDATE traffic_orders SET state=?,updated=? WHERE id=?")
        .bind(state)
        .bind(now())
        .bind(id)
        .execute(&mut **t)
        .await?;
    audit(t, actor, kind, id, reason).await?;
    Ok(json!({"id":id,"state":state,"message":"已更新流量加购记录"}))
}
