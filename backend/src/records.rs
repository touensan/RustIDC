use crate::*;
use sqlx::{MySql, QueryBuilder};
use std::collections::{BTreeSet, HashMap};

type Sql = QueryBuilder<'static, MySql>;

// All identifiers, expressions and sort keys come from this closed list.
struct Source {
    overdue_before: i64,
    table: &'static str,
    columns: &'static str,
    key: &'static str,
    uid: &'static str,
    time: &'static str,
    state: &'static str,
    amount: Option<&'static str>,
    search: &'static [&'static str],
    csv: &'static str,
}

fn source(kind: &str) -> Result<Source> {
    let overdue_before = now() - 900_000;
    Ok(match kind {
        "orders" => Source {
            overdue_before,
            table:"orders o", key:"o.id", uid:"o.uid", time:"o.created", state:"o.state",
            columns:"o.*,o.label AS name,o.state AS status,o.total AS amount,o.instance_id AS resource,
                (SELECT GROUP_CONCAT(j.instance_id ORDER BY j.unit_no) FROM jobs j WHERE j.order_id=o.id AND j.state='done') AS delivered",
            amount:Some("o.total"), search:&["o.label","o.kind","o.instance_id"],
            csv:"id created name kind amount held captured released cost status paid expires resource",
        },
        "invoices" => Source {
            overdue_before,
            table:"invoices i JOIN orders o ON o.id=i.order_id",key:"i.order_id",uid:"o.uid",time:"o.created",state:"o.state",
            columns:"i.order_id AS orderId,o.uid AS userId,o.label AS name,o.state AS status,i.total,i.applied,i.cancelled,o.created",
            amount:Some("i.total"),search:&["o.label","o.kind"],
            csv:"orderId created name total applied cancelled status",
        },
        "jobs" => Source {
            overdue_before,
            table:"jobs j JOIN orders o ON o.id=j.order_id",key:"j.id",uid:"j.uid",time:"j.updated",state:"j.state",
            columns:"j.id,j.unit_no AS unitNo,j.uid AS userId,j.order_id AS orderId,j.state AS status,j.step,j.remote_invoice AS externalId,j.err AS error,j.updated,j.cost,j.instance_id AS instanceId,j.receipt,j.payload,o.created,j.generation,j.attempts,(SELECT COUNT(*) FROM procurement_reserves pr WHERE pr.job_id=j.id) AS reserved",
            amount:Some("j.cost"),search:&["j.order_id","j.step","j.remote_invoice","j.err","j.instance_id","o.label"],
            csv:"id orderId unitNo externalId instanceId cost supplierPaid overdue status step updated error",
        },
        "instances" => Source {
            overdue_before,
            table:"instances i",key:"i.id",uid:"i.uid",time:"i.updated",state:"JSON_UNQUOTE(JSON_EXTRACT(i.body,'$.status'))",
            columns:"i.uid,i.body,i.updated",amount:None,
            search:&["JSON_UNQUOTE(JSON_EXTRACT(i.body,'$.name'))","JSON_UNQUOTE(JSON_EXTRACT(i.body,'$.ip'))",
                "JSON_UNQUOTE(JSON_EXTRACT(i.body,'$.region'))","JSON_UNQUOTE(JSON_EXTRACT(i.body,'$.spec'))"],
            csv:"id name region ip spec status expires syncedAt updated",
        },
        "ledger" => Source {
            overdue_before,
            table:"ledger l",key:"l.id",uid:"l.uid",time:"l.created",state:"l.kind",
            columns:"l.id,l.order_id AS orderId,l.uid AS userId,l.kind,l.label AS name,l.amount,l.delta_frozen AS deltaFrozen,l.balance,l.frozen,l.created AS time",
            amount:Some("l.amount"),search:&["l.order_id","l.label","l.event_key"],
            csv:"id time orderId kind name amount deltaFrozen balance frozen",
        },
        "credits" => Source {
            overdue_before,
            table:"credits c",key:"c.id",uid:"c.uid",time:"c.created",state:"c.kind",
            columns:"c.id,c.original_id AS originalId,c.uid AS userId,c.amount,c.kind,c.ref_no AS reference,c.reason,c.created AS time",
            amount:Some("c.amount"),search:&["c.original_id","c.ref_no","c.reason"],
            csv:"id time originalId kind amount reference reason",
        },
        "audit" => Source {
            overdue_before,
            table:"audit_events a",key:"a.id",uid:"a.actor",time:"a.created",state:"a.action_name",
            columns:"a.id,a.actor,a.actor AS userId,a.action_name AS action,a.target,a.detail,a.created AS time",
            amount:None,search:&["a.target","a.detail"],csv:"id time actor action target detail",
        },
        _ => return Err(bad("记录类型无效")),
    })
}

fn decode(kind: &str, rows: Vec<MySqlRow>) -> Result<Vec<V>> {
    match kind {
        "orders" => rows
            .iter()
            .map(|r| views::order_data(r, true, false))
            .collect(),
        "jobs" => rows.iter().map(views::job_data).collect(),
        "instances" => rows
            .iter()
            .map(|r| {
                let mut item = views::instance_data(r, true, false)?;
                item["updated"] = json!(r.try_get::<i64, _>("updated")?);
                Ok(item)
            })
            .collect(),
        "ledger" => views::many(
            rows,
            "id orderId userId kind name",
            "amount deltaFrozen balance frozen time",
        ),
        "invoices" => views::many(
            rows,
            "orderId userId name status",
            "total applied cancelled created",
        ),
        "credits" => views::many(
            rows,
            "id originalId userId kind reference reason",
            "amount time",
        ),
        "audit" => views::many(rows, "id actor userId action target detail", "time"),
        _ => Err(bad("记录类型无效")),
    }
}

fn paging(v: &V) -> (i64, i64) {
    let size = v["size"].as_i64().unwrap_or(20).clamp(1, 100);
    (num(v, "page").clamp(1, i64::MAX / size), size)
}

fn filtered(kind: &str, src: &Source, v: &V, count: bool) -> Result<Sql> {
    if !matches!(st(v, "sort"), "" | "newest" | "oldest" | "amount_asc" | "amount_desc") {
        return Err(bad("排序方式无效"));
    }
    let mut sql = Sql::new("SELECT ");
    if count {
        sql.push("COUNT(*)");
        if let Some(amount) = src.amount {
            sql.push(",CAST(COALESCE(SUM(")
                .push(amount)
                .push("),0) AS SIGNED)");
        }
    } else {
        sql.push(src.columns);
    }
    sql.push(" FROM ").push(src.table).push(" WHERE 1=1");
    let keyword = st(v, "q").trim();
    if keyword.chars().count() > 80 {
        return Err(bad("关键词不能超过 80 个字符"));
    }
    if !keyword.is_empty() {
        let pattern = format!(
            "%{}%",
            keyword
                .replace('!', "!!")
                .replace('%', "!%")
                .replace('_', "!_")
        );
        sql.push(" AND (");
        for col in [src.key, src.uid, src.state]
            .into_iter()
            .chain(src.search.iter().copied())
        {
            sql.push(col)
                .push(" LIKE ")
                .push_bind(pattern.clone())
                .push(" ESCAPE '!' OR ");
        }
        sql.push(src.uid)
            .push(" IN (SELECT u.id FROM users u LEFT JOIN account_numbers n ON u.id=n.uid WHERE ");
        for col in [
            "u.email",
            "u.name",
            "n.username",
            "CAST(n.account_no AS CHAR)",
        ] {
            if col != "u.email" {
                sql.push(" OR ");
            }
            sql.push(col)
                .push(" LIKE ")
                .push_bind(pattern.clone())
                .push(" ESCAPE '!'");
        }
        sql.push("))");
    }
    let uid = match &v["uid"] {
        V::Null => String::new(),
        V::String(x) => x.trim().to_owned(),
        x if x.is_u64() => x.to_string(),
        _ => return Err(bad("客户编号无效")),
    };
    if !uid.is_empty() {
        sql.push(" AND ").push(src.uid).push("=");
        if let Ok(no) = uid.parse::<i64>() {
            sql.push("(SELECT uid FROM account_numbers WHERE account_no=")
                .push_bind(no)
                .push(")");
        } else {
            sql.push_bind(uid);
        }
    }
    for key in ["state", "action"] {
        let value = st(v, key).trim();
        if value.is_empty() || (key == "action" && !matches!(kind, "audit" | "ledger" | "credits"))
        {
            continue;
        }
        match (kind, value) {
            ("jobs", "冻结超时") => {
                sql.push(" AND j.state IN ('working','ready','review','manual') AND o.created<")
                    .push_bind(src.overdue_before);
            }
            ("jobs", "已付待交付") => {
                sql.push(" AND j.state<>'done' AND JSON_UNQUOTE(JSON_EXTRACT(j.receipt,'$.paid'))='true'");
            }
            _ => {
                sql.push(" AND ")
                    .push(src.state)
                    .push("=")
                    .push_bind(value.to_owned());
            }
        }
    }
    for (key, op) in [("from", ">="), ("to", "<=")] {
        if !v[key].is_null() && v[key] != "" {
            let ts = v[key].as_i64().ok_or_else(|| bad("时间参数无效"))?;
            sql.push(" AND ").push(src.time).push(op).push_bind(ts);
        }
    }
    Ok(sql)
}

fn ordered(sql: &mut Sql, src: &Source, sort: &str) -> Result<()> {
    let dir = match sort {
        "" | "newest" | "amount_desc" => " DESC",
        "oldest" | "amount_asc" => " ASC",
        _ => return Err(bad("排序方式无效")),
    };
    sql.push(" ORDER BY ");
    if sort.starts_with("amount_") {
        if let Some(amount) = src.amount {
            sql.push(amount).push(dir).push(",");
        }
    }
    sql.push(src.time)
        .push(dir)
        .push(",")
        .push(src.key)
        .push(dir);
    Ok(())
}

fn bind_ids(sql: &mut Sql, ids: impl IntoIterator<Item = String>) {
    let mut list = sql.separated(",");
    for id in ids {
        list.push_bind(id);
    }
}

async fn enrich(t: &mut Tx<'_>, items: &mut [V]) -> Result<()> {
    for batch in items.chunks_mut(100) {
        let ids = batch
            .iter()
            .map(|v| st(v, "userId").to_owned())
            .collect::<BTreeSet<_>>();
        let mut sql=Sql::new("SELECT u.id,u.email,n.username,n.account_no AS accountNo FROM users u LEFT JOIN account_numbers n ON n.uid=u.id WHERE u.id IN (");
        bind_ids(&mut sql, ids);
        let rows = sql.push(")").build().fetch_all(&mut **t).await?;
        let mut users = HashMap::new();
        for r in views::many(rows, "id email username", "accountNo")? {
            users.insert(st(&r, "id").to_owned(), r);
        }
        for item in batch {
            if let Some(u) = users.get(st(item, "userId")) {
                for key in ["email", "username", "accountNo"] {
                    item[key] = u[key].clone();
                }
            }
        }
    }
    Ok(())
}

async fn page_rows(
    t: &mut Tx<'_>,
    kind: &str,
    src: &Source,
    v: &V,
    limit: i64,
    offset: i64,
) -> Result<Vec<V>> {
    let mut sql = filtered(kind, src, v, false)?;
    ordered(&mut sql, src, st(v, "sort"))?;
    sql.push(" LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);
    let mut items = decode(kind, sql.build().fetch_all(&mut **t).await?)?;
    enrich(t, &mut items).await?;
    Ok(items)
}

pub(super) async fn recent(db: &Pool, kind: &str, state: &str) -> Result<Vec<V>> {
    let mut t = db.begin().await?;
    let items = page_rows(&mut t, kind, &source(kind)?, &json!({"state":state}), 15, 0).await?;
    t.commit().await?;
    Ok(items)
}

pub async fn query(s: &App, kind: &str, v: &V) -> Result<V> {
    let src = source(kind)?;
    let (page, size) = paging(v);
    let mut t = s.db.begin().await?;
    let row = filtered(kind, &src, v, true)?
        .build()
        .fetch_one(&mut *t)
        .await?;
    let total: i64 = row.try_get(0)?;
    let summary = if src.amount.is_some() {
        json!({"totalAmountFen":row.try_get::<i64,_>(1)?})
    } else {
        json!({})
    };
    let items = page_rows(&mut t, kind, &src, v, size, (page - 1) * size).await?;
    t.commit().await?;
    Ok(json!({"items":items,"total":total,"page":page,"size":size,"summary":summary}))
}

fn csv_cell(value: &str) -> String {
    let unsafe_start = value.starts_with(['\t', '\r', '\n'])
        || value.trim_start().starts_with(['=', '+', '-', '@']);
    format!(
        "\"{}{}\"",
        if unsafe_start { "'" } else { "" },
        value.replace('"', "\"\"")
    )
}

fn csv_value(value: &V) -> String {
    match value {
        V::Null => String::from("\"\""),
        V::Number(number) => number.to_string(),
        V::String(text) => csv_cell(text),
        other => csv_cell(&other.to_string()),
    }
}

pub async fn export_csv(s: &App, kind: &str, v: &V) -> Result<V> {
    const CAP: i64 = 10_000;
    let src = source(kind)?;
    let fields = src
        .csv
        .split_whitespace()
        .chain(["userId", "email", "username", "accountNo"])
        .collect::<Vec<_>>();
    let mut csv = format!("\u{feff}{}\r\n", fields.join(","));
    let mut t = s.db.begin().await?;
    let total: i64 = filtered(kind, &src, v, true)?
        .build()
        .fetch_one(&mut *t)
        .await?
        .try_get(0)?;
    let mut count = 0;
    // Keep a single consistent read across batches, without retaining every JSON body.
    while count < total.min(CAP) {
        let items = page_rows(
            &mut t,
            kind,
            &src,
            v,
            500.min(total.min(CAP) - count),
            count,
        )
        .await?;
        if items.is_empty() {
            break;
        }
        for item in items {
            for (index, key) in fields.iter().enumerate() {
                if index > 0 {
                    csv.push(',');
                }
                csv.push_str(&csv_value(&item[*key]));
            }
            csv.push_str("\r\n");
            count += 1;
        }
    }
    t.commit().await?;
    Ok(
        json!({"filename":format!("{}-{kind}-{}.csv",branding::current().name,now()),"count":count,"total":total,"truncated":total>CAP,"csv":csv}),
    )
}

fn select(kind: &str) -> Result<Sql> {
    let src = source(kind)?;
    Ok(Sql::new(format!(
        "SELECT {} FROM {} WHERE ",
        src.columns, src.table
    )))
}

pub async fn order_trace(s: &App, oid: &str, perms: &[String]) -> Result<V> {
    let mut t = s.db.begin().await?;
    let mut orders = decode(
        "orders",
        select("orders")?
            .push("o.id=")
            .push_bind(oid.to_owned())
            .build()
            .fetch_all(&mut *t)
            .await?,
    )?;
    let mut order = orders.pop().ok_or_else(missing)?;
    enrich(&mut t, std::slice::from_mut(&mut order)).await?;
    let jobs = decode(
        "jobs",
        select("jobs")?
            .push("j.order_id=")
            .push_bind(oid.to_owned())
            .push(" ORDER BY j.unit_no")
            .build()
            .fetch_all(&mut *t)
            .await?,
    )?;
    let finance = rbac::allows(perms, "finance.read");
    let invoices = if finance {
        decode(
            "invoices",
            select("invoices")?
                .push("i.order_id=")
                .push_bind(oid.to_owned())
                .build()
                .fetch_all(&mut *t)
                .await?,
        )?
    } else { Vec::new() };

    let instances = if rbac::allows(perms, "instances.read") || rbac::allows(perms, "orders.read") {
        // Renewals refer to an existing instance. Its source_job is the original sale.
        let mut related = select("instances")?;
        related
            .push("i.source_job IN (SELECT id FROM jobs WHERE order_id=")
            .push_bind(oid.to_owned())
            .push(") OR i.id IN (SELECT instance_id FROM jobs WHERE order_id=")
            .push_bind(oid.to_owned())
            .push(") OR i.id=")
            .push_bind(order["resource"].as_str().map(str::to_owned))
            .push(" ORDER BY i.id");
        let mut instances = decode("instances", related.build().fetch_all(&mut *t).await?)?;
        enrich(&mut t, &mut instances).await?;
        instances
    } else { Vec::new() };

    let mut targets = BTreeSet::from([oid.to_owned()]);
    let mut refs = vec![oid.to_owned()];
    let mut keys = vec![];
    for job in &jobs {
        let jid = st(job, "id");
        targets.insert(jid.to_owned());
        refs.push(jid.to_owned());
        keys.extend([
            jid.to_owned(),
            format!("hold-{jid}"),
            format!("settle-{jid}"),
        ]);
        if let Some(rid) = job["instanceId"].as_str() {
            targets.insert(rid.to_owned());
        }
    }
    targets.extend(instances.iter().map(|i| st(i, "id").to_owned()));
    if let Some(rid) = order["resource"].as_str() {
        targets.insert(rid.to_owned());
    }
    let ledger = if finance {
        let mut flows = select("ledger")?;
        flows.push("l.order_id IN (");
        bind_ids(&mut flows, refs);
        if !keys.is_empty() {
            flows.push(") OR l.event_key IN (");
            bind_ids(&mut flows, keys);
        }
        flows.push(") ORDER BY l.created DESC,l.id DESC");
        decode("ledger", flows.build().fetch_all(&mut *t).await?)?
    } else { Vec::new() };
    targets.remove("");
    let audits = if rbac::allows(perms, "audit.read") {
        let mut events = select("audit")?;
        events.push("a.target IN (");
        bind_ids(&mut events, targets);
        events.push(") ORDER BY a.created DESC,a.id DESC");
        decode("audit", events.build().fetch_all(&mut *t).await?)?
    } else { Vec::new() };
    t.commit().await?;
    Ok(
        json!({"order":order,"jobs":jobs,"instances":instances,"invoices":invoices,"ledger":ledger,"audits":audits}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_escaping() {
        assert_eq!(csv_cell("中,\"文\"\r\n"), "\"中,\"\"文\"\"\r\n\"");
        assert_eq!(csv_cell(""), "\"\"");
    }
    #[test]
    fn csv_numeric_and_text() {
        assert_eq!(csv_value(&json!(-500)), "-500");
        assert_eq!(csv_value(&json!(-5.25)), "-5.25");
        assert_eq!(csv_value(&json!("-5.00")), "\"'-5.00\"");
    }
    #[test]
    fn csv_formulas() {
        for value in ["=1", "+23", "-42", "@SUM(A1)", "\tX", "\rX", "\nX", "  =1"] {
            assert_eq!(csv_cell(value), format!("\"'{value}\""));
        }
    }
    #[test]
    fn page_bounds() {
        assert_eq!(paging(&json!({})), (1, 20));
        assert_eq!(paging(&json!({"page":-2,"size":0})), (1, 1));
        assert_eq!(paging(&json!({"page":3,"size":101})), (3, 100));
        let (page, size) = paging(&json!({"page":i64::MAX,"size":100}));
        assert!((page - 1).checked_mul(size).is_some());
    }
    #[test]
    fn identifiers_and_filters() {
        assert!(source("orders; DELETE").is_err());
        let src = source("orders").unwrap();
        let mut sql = filtered(
            "orders",
            &src,
            &json!({"q":"x' OR 1=1","state":"xx","uid":"U1"}),
            false,
        )
        .unwrap();
        assert!(!sql.sql().contains("x' OR"));
        assert!(ordered(&mut sql, &src, "newest; DROP").is_err());
    }
}
