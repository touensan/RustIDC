use crate::*;

const GROUPS: &[(&str, &[(&str, &str)])] = &[
    ("概览与客户", &[
        ("overview.read","查看概览"), ("customers.read","查看客户"),
        ("customers.write","编辑客户"), ("customers.security","客户安全与会话"),
    ]),
    ("商品与供应商", &[
        ("products.read","查看商品"), ("products.write","管理商品和定价"),
        ("suppliers.read","查看供应商"), ("suppliers.write","管理供应商"),
    ]),
    ("实例与订单", &[
        ("instances.read","查看实例"), ("instances.manage","管理实例"),
        ("orders.read","查看订单与任务"), ("orders.review","审核订单与任务"),
    ]),
    ("财务", &[
        ("finance.read","查看财务记录"), ("finance.credit","余额调整"),
        ("finance.recharge","充值审核"), ("finance.payout","提现审核"),
        ("finance.settings","支付设置"),
    ]),
    ("推广与交易", &[
        ("promotion.read","查看推广"), ("promotion.manage","管理推广"),
        ("exchange.read","查看交易"), ("exchange.manage","管理交易"),
    ]),
    ("工单与内容", &[
        ("tickets.read","查看工单"), ("tickets.manage","处理工单"), ("content.manage","管理内容"),
    ]),
    ("审计与安全", &[("site.manage","管理站点与品牌"), ("audit.read","查看审计日志"), ("security.manage","管理安全、员工与角色")]),
];

pub fn allows(perms: &[String], required: &str) -> bool {
    perms.iter().any(|p| p == "*" || p == required || matches!((p.as_str(),required),
        ("instance.manage","instances.manage") | ("instances.manage","instance.manage")
        | ("ticket.manage","tickets.manage") | ("tickets.manage","ticket.manage")))
}

pub fn allows_route(perms: &[String], method: &str, path: &[&str]) -> bool {
    allows(perms, required_permission(method, path))
        || (method == "GET" && path == ["admin","tickets","sla"] && allows(perms,"tickets.manage"))
        || (method == "POST" && path == ["admin","kyc","query"] && allows(perms,"customers.write"))
        || (method == "GET" && matches!(path, ["admin","downstream",..]) && allows(perms,"suppliers.write"))
        || (matches!((method, path),
            ("GET", ["admin", "automation", "tasks"] | ["admin", "instances", _, "lifecycle"])
            | ("POST", ["admin", "cancellations", "query"])) && allows(perms, "instances.manage"))
        || (method == "POST" && path == ["admin","refunds","query"] && allows(perms,"finance.credit"))
        || (method == "POST" && path == ["admin","payments","exceptions"] && allows(perms,"finance.read"))
        || (method == "GET" && path == ["admin", "promotion"] && allows(perms, "finance.payout"))
}

pub fn required_permission(method: &str, p: &[&str]) -> &'static str {
    let read = method == "GET";
    match p {
        ["admin","native","action"] => "instances.manage",
        ["admin","native",..] => "suppliers.write",
        ["admin","hosting","network",..] => "suppliers.write",
        ["admin","hosting",..] => "instances.manage",
        ["admin","upgrades"] | ["admin","upgrades",_,"resolve"] => "instance.manage",
        ["admin","tickets","assignees"] => "ticket.manage",
        ["admin", "site" | "branding"] => "site.manage",
        ["admin", "agreements"] => "content.manage",
        ["admin", "customer-groups"] => if read { "customers.read" } else { "customers.write" },
        ["admin", "customers", _, "restrictions" | "impersonate"] => "customers.security",
        ["admin", "kyc", "query"] => "customers.read",
        ["admin", "kyc", _, "review"] => "customers.write",
        ["admin", "suppliers", "alerts", ..] | ["admin", "downstream", ..] =>
            if read { "suppliers.read" } else { "suppliers.write" },
        ["admin", "staff" | "roles" | "security" | "challenge" | "mail" | "plugins", ..] => "security.manage",
        ["admin", "mfa", ..] | ["admin", "overview"] => "overview.read",
        ["admin", "refunds", "query"] | ["admin", "reports", "finance"]
        | ["admin", "reports", "finance", "export"] if method == "POST" => "finance.read",
        ["admin", "refunds"] | ["admin","refunds","rain"|"trial-cost"] | ["admin", "refunds", _, "review"]
        | ["admin", "orders", "manual-create"] | ["admin", "orders", _, "adjust-price" | "void"]
        | ["admin", "wallets", "debit"] if method == "POST" => "finance.credit",
        ["admin", "payments", "query", _] | ["admin", "payments", "exceptions"]
        | ["admin", "payments", "exceptions", _, "resolve"] if method == "POST" => "finance.recharge",
        ["admin", "recharges", ..] => "finance.recharge",
        ["admin", "credits", ..] => "finance.credit",
        ["admin", "settings" | "epay-fees" | "transfer-plugin" | "recharge-channels", ..] => "finance.settings",
        ["admin", "promotion", "payouts", ..] => "finance.payout",
        ["admin", "promotion", ..] => if read { "promotion.read" } else { "promotion.manage" },
        ["admin", "exchange", "query"] if method == "POST" => "exchange.read",
        ["admin", "exchange", ..] => if read { "exchange.read" } else { "exchange.manage" },
        ["admin", "customers", _, "reset-password" | "sessions", ..]
        | ["admin", "customers", "sessions" | "reset-password", ..] => "customers.security",
        ["admin", "customers"] | ["admin", "customers", "detail" | "history"] if method == "POST" => "customers.read",
        ["admin", "customers", ..] => if read { "customers.read" } else { "customers.write" },
        ["admin", "providers" | "rain" | "ownedMofang", ..] => if read { "suppliers.read" } else { "suppliers.write" },
        ["admin", "pricing", "check"] if method == "POST" => "products.read",
        ["admin", "catalog" | "offers" | "pricing", ..] => if read { "products.read" } else { "products.write" },
        ["admin", "automation", "tasks"] | ["admin", "instances", _, "lifecycle"] if read => "instances.read",
        ["admin", "cancellations", "query"] if method == "POST" => "instances.read",
        ["admin", "automation", "tasks", _, "toggle" | "run"] | ["admin", "automation", "policy"]
        | ["admin", "cancellations", _, "review"] if method == "POST" => "instances.manage",
        ["admin", "instances" | "traffic", ..] => "instances.manage",
        ["admin", "jobs" | "orders", ..] => if read { "orders.read" } else { "orders.review" },
        ["admin", "records", "audit", ..] => "audit.read",
        ["admin", "records", "ledger" | "invoices" | "credits", ..] => "finance.read",
        ["admin", "records", "orders" | "jobs", ..] | ["admin", "legacy", "orders"] => "orders.read",
        ["admin", "records", "instances", ..] => "instances.read",
        ["admin", "tickets", ..] => if read { "tickets.read" } else { "tickets.manage" },
        ["admin", "content" | "i18n" | "notify", ..] => "content.manage",
        _ => "security.manage",
    }
}

pub async fn user_permissions(db: &Pool, uid: &str, is_admin: bool) -> Result<(String, String, Vec<String>)> {
    if !is_admin { return Ok(("customer".into(), "普通用户".into(), vec![])); }
    let row = q("SELECT r.code,r.name,r.permissions_json FROM admin_role_members m
                 LEFT JOIN admin_roles r ON r.id=m.role_id WHERE m.uid=?")
        .bind(uid).fetch_optional(db).await?;
    // Only a genuinely unassigned legacy administrator gets the upgrade fallback.
    let Some(r) = row else { return Ok(("super_admin".into(), "超级管理员".into(), vec!["*".into()])); };
    let code = r.try_get::<Option<String>,_>(0)?
        .ok_or_else(|| fail(403,"ROLE_INVALID","管理员角色已失效"))?;
    Ok((code, r.try_get(1)?, serde_json::from_str(&r.try_get::<String,_>(2)?)?))
}

pub async fn list_staff(db: &Pool) -> Result<V> {
    let rows = q("SELECT u.id,u.email,u.name,u.created,n.username,n.account_no,COALESCE(p.disabled,0),
                  IF(m.uid IS NULL,'role_super_admin',m.role_id),IF(m.uid IS NULL,'super_admin',r.code),
                  IF(m.uid IS NULL,'超级管理员',r.name),CAST(COALESCE(f.enabled,0) AS SIGNED),
                  (SELECT COUNT(*) FROM sessions s WHERE s.uid=u.id AND s.expires>?)
                  FROM users u LEFT JOIN account_numbers n ON n.uid=u.id
                  LEFT JOIN customer_profiles p ON p.uid=u.id LEFT JOIN admin_role_members m ON m.uid=u.id
                  LEFT JOIN admin_roles r ON r.id=m.role_id LEFT JOIN admin_mfa f ON f.uid=u.id
                  WHERE u.role_code='admin' ORDER BY u.created,u.id").bind(now()).fetch_all(db).await?;
    let mut staff = Vec::new();
    for r in rows {
        let uid: String = r.try_get(0)?;
        staff.push(json!({"uid":uid,"id":uid,"email":r.try_get::<String,_>(1)?,
            "name":r.try_get::<String,_>(2)?,"created":r.try_get::<i64,_>(3)?,
            "username":r.try_get::<Option<String>,_>(4)?,"accountNo":r.try_get::<Option<i64>,_>(5)?,
            "active":r.try_get::<i64,_>(6)? == 0,"roleId":r.try_get::<String,_>(7)?,
            "roleCode":r.try_get::<Option<String>,_>(8)?,"roleName":r.try_get::<Option<String>,_>(9)?,
            "mfaEnabled":mfa::active() && r.try_get::<i64,_>(10)? == 1,"activeSessions":r.try_get::<i64,_>(11)?}));
    }
    Ok(json!({"staff":staff}))
}

async fn role_code(t: &mut Tx<'_>, role: &str) -> Result<String> {
    scalar("SELECT code FROM admin_roles WHERE id=? FOR UPDATE")
        .bind(role).fetch_optional(&mut **t).await?.ok_or_else(|| bad("角色不存在"))
}

async fn assign(t: &mut Tx<'_>, actor: &str, target: &str, role: &str) -> Result<()> {
    q("INSERT INTO admin_role_members(uid,role_id,assigned_by,created,updated) VALUES(?,?,?,?,?)
       ON DUPLICATE KEY UPDATE role_id=VALUES(role_id),assigned_by=VALUES(assigned_by),updated=VALUES(updated)")
        .bind(target).bind(role).bind(actor).bind(now()).bind(now()).execute(&mut **t).await?;
    Ok(())
}

pub async fn create_staff(s: &App, actor_uid: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, actor_uid, v).await?;
    let username = auth::username(st(v,"username"))?;
    let email = auth::email(v)?;
    let role = field(v,"roleId",40)?;
    let name = if st(v,"name").trim().is_empty() { username.as_str() } else { field(v,"name",64)? };
    let initial = v["initialPassword"].as_str().unwrap_or(st(v,"newPassword")).to_owned();
    if initial == st(v,"password") { return Err(bad("请设置独立的员工密码")); }
    let digest = {
        let _slot = s.hash_slots.acquire().await?;
        tokio::task::spawn_blocking(move || auth::pass(&initial)).await??
    };
    let mut t = s.db.begin().await?;
    role_code(&mut t, role).await?;
    let uid = auth::create(&mut t, &email, name, &digest, "admin").await?;
    q("UPDATE account_numbers SET username=? WHERE uid=?")
        .bind(username).bind(&uid).execute(&mut *t).await?;
    assign(&mut t, actor_uid, &uid, role).await?;
    audit(&mut t, actor_uid, "创建管理员", &uid, role).await?;
    t.commit().await?;
    Ok(json!({"uid":uid,"id":uid,"active":true,"roleId":role}))
}

pub async fn update_staff(s: &App, actor_uid: &str, target_uid: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, actor_uid, v).await?;
    let requested = v.get("roleId").map(|_| field(v,"roleId",40)).transpose()?;
    let active = v.get("active").map(|a| a.as_bool().ok_or_else(|| bad("状态无效"))).transpose()?;
    if requested.is_none() && active.is_none() { return Err(bad("请指定角色或状态")); }
    let mut t = s.db.begin().await?;
    // Serialize even two concurrent attempts to demote different super administrators.
    let super_id: String = scalar("SELECT id FROM admin_roles WHERE code='super_admin' FOR UPDATE")
        .fetch_one(&mut *t).await?;
    let rows = q("SELECT u.id,COALESCE(m.role_id,?),COALESCE(p.disabled,0)
                  FROM users u LEFT JOIN admin_role_members m ON m.uid=u.id
                  LEFT JOIN customer_profiles p ON p.uid=u.id WHERE u.role_code='admin' FOR UPDATE")
        .bind(&super_id).fetch_all(&mut *t).await?;
    let mut target = None;
    let mut others = 0;
    for r in rows {
        let uid: String = r.try_get(0)?;
        let role: String = r.try_get(1)?;
        let enabled = r.try_get::<i64,_>(2)? == 0;
        if uid == target_uid {
            target = Some((role, enabled));
        } else if enabled && role == super_id {
            others += 1;
        }
    }
    let (old, was_active) = target.ok_or_else(missing)?;
    let role = requested.unwrap_or(&old);
    let enabled = active.unwrap_or(was_active);
    if actor_uid == target_uid && (!enabled || role != old) {
        return Err(bad("不能停用自己或更改自己的角色"));
    }
    if was_active && old == super_id && (!enabled || role != super_id) && others == 0 {
        return Err(bad("必须保留至少一名启用的超级管理员"));
    }
    if requested.is_some() || enabled {
        role_code(&mut t, role).await?;
    }
    if requested.is_some() { assign(&mut t, actor_uid, target_uid, role).await?; }
    if active.is_some() {
        q("INSERT INTO customer_profiles(customer_key,uid,disabled) VALUES(?,?,?)
           ON DUPLICATE KEY UPDATE disabled=VALUES(disabled),revision=revision+1")
            .bind(target_uid).bind(target_uid).bind(i64::from(!enabled)).execute(&mut *t).await?;
    }
    if !enabled {
        q("DELETE FROM sessions WHERE uid=?").bind(target_uid).execute(&mut *t).await?;
        q("DELETE FROM session_meta WHERE uid=?").bind(target_uid).execute(&mut *t).await?;
    }
    let out = json!({"uid":target_uid,"active":enabled,"roleId":role});
    audit(&mut t, actor_uid, "更新管理员", target_uid, &out.to_string()).await?;
    t.commit().await?;
    Ok(out)
}

pub async fn list_roles(db: &Pool) -> Result<V> {
    let rows = q("SELECT id,code,name,description,is_system,permissions_json,updated
                  FROM admin_roles ORDER BY is_system DESC,code").fetch_all(db).await?;
    let mut roles = Vec::new();
    for r in rows {
        let permissions: Vec<String> = serde_json::from_str(&r.try_get::<String,_>(5)?)?;
        roles.push(json!({"id":r.try_get::<String,_>(0)?,"code":r.try_get::<String,_>(1)?,
            "name":r.try_get::<String,_>(2)?,"description":r.try_get::<String,_>(3)?,
            "isSystem":r.try_get::<i8,_>(4)? == 1,"permissions":permissions,"updated":r.try_get::<i64,_>(6)?}));
    }
    let catalog: Vec<_> = GROUPS.iter().map(|(group, entries)| {
        let items: Vec<_> = entries.iter().map(|(code, label)| json!({"code":code,"label":label})).collect();
        json!({"group":group,"items":items})
    }).collect();
    Ok(json!({"roles":roles,"permissionCatalog":catalog}))
}

fn validated_permissions(v: &V, super_admin: bool) -> Result<Vec<String>> {
    let mut perms = Vec::new();
    for value in vals(&v["permissions"])? {
        let code = value.as_str().ok_or_else(|| bad("权限编码无效"))?;
        let code = match code {
            "ticket.manage" => "tickets.manage",
            "instance.manage" => "instances.manage",
            other => other,
        };
        if !(super_admin && code == "*") && !GROUPS.iter().any(|(_, entries)| entries.iter().any(|e| e.0 == code)) {
            return Err(bad("权限编码无效"));
        }
        if !perms.iter().any(|p| p == code) { perms.push(code.to_owned()); }
    }
    if super_admin && !perms.iter().any(|p| p == "*") {
        return Err(bad("超级管理员必须保留全部权限"));
    }
    if !super_admin && !allows(&perms, "overview.read") {
        perms.push("overview.read".into());
    }
    Ok(perms)
}

pub async fn save_role(s: &App, actor_uid: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, actor_uid, v).await?;
    let name = field(v, "name", 64)?;
    let description = st(v, "description").trim();
    if description.chars().count() > 200 { return Err(bad("角色说明过长")); }
    let mut t = s.db.begin().await?;
    let existing = st(v,"id").trim();
    let (rid, code) = if existing.is_empty() {
        let code = field(v,"code",32)?;
        if code == "super_admin" || !code.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
            return Err(bad("角色编码仅支持小写字母、数字和下划线，不能使用保留编码"));
        }
        (id("R"), code.to_owned())
    } else {
        let code = role_code(&mut t, existing).await?;
        if v.get("code").is_some() && st(v,"code") != code {
            return Err(bad("角色编码不可修改"));
        }
        (existing.to_owned(), code)
    };
    let perms = validated_permissions(v, code == "super_admin")?;
    let raw = serde_json::to_string(&perms)?;
    if existing.is_empty() {
        q("INSERT INTO admin_roles(id,code,name,description,is_system,permissions_json,updated) VALUES(?,?,?,?,0,?,?)")
            .bind(&rid).bind(&code).bind(name).bind(description).bind(&raw).bind(now()).execute(&mut *t).await?;
    } else {
        q("UPDATE admin_roles SET name=?,description=?,permissions_json=?,updated=? WHERE id=?")
            .bind(name).bind(description).bind(&raw).bind(now()).bind(&rid).execute(&mut *t).await?;
    }
    audit(&mut t, actor_uid, "保存管理员角色", &rid, &raw).await?;
    t.commit().await?;
    Ok(json!({"id":rid,"code":code,"name":name,"permissions":perms}))
}

pub async fn delete_role(s: &App, actor_uid: &str, role_id: &str, v: &V) -> Result<V> {
    auth::confirm_sensitive(s, actor_uid, v).await?;
    let mut t = s.db.begin().await?;
    let system: i8 = scalar("SELECT is_system FROM admin_roles WHERE id=? FOR UPDATE")
        .bind(role_id).fetch_optional(&mut *t).await?.ok_or_else(missing)?;
    if system != 0 { return Err(bad("不可删除系统角色")); }
    if q("SELECT m.uid FROM admin_role_members m LEFT JOIN customer_profiles p ON p.uid=m.uid
          WHERE m.role_id=? AND COALESCE(p.disabled,0)=0 LIMIT 1 FOR UPDATE")
        .bind(role_id).fetch_optional(&mut *t).await?.is_some() {
        return Err(bad("该角色仍有启用的管理员，请先更换角色"));
    }
    // Preserve disabled memberships so reactivation requires a valid replacement role.
    q("DELETE FROM admin_roles WHERE id=?").bind(role_id).execute(&mut *t).await?;
    audit(&mut t, actor_uid, "删除管理员角色", role_id, "").await?;
    t.commit().await?;
    Ok(json!({"ok":true}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automation_read_routes_accept_managers() {
        for (method, path) in [("GET", "admin/automation/tasks"), ("POST", "admin/cancellations/query"), ("GET", "admin/instances/r/lifecycle")] {
            let path = path.split('/').collect::<Vec<_>>();
            for perm in ["instances.read", "instances.manage"] {
                assert!(allows_route(&[perm.into()], method, &path));
            }
            assert!(!allows_route(&[], method, &path));
        }
        assert!(!allows_route(&["instances.read".into()], "POST", &["admin","instances","r","lifecycle"]));
    }

    #[test]
    fn payout_role_can_read_but_not_manage_promotions() {
        let finance = vec!["finance.payout".into()];
        assert!(allows_route(&finance, "GET", &["admin","promotion"]));
        assert!(!allows_route(&finance, "POST", &["admin","promotion","template"]));
    }

    #[test]
    fn permission_boundaries() {
        let finance = vec!["finance.read".into(), "finance.credit".into()];
        let support = vec!["tickets.manage".into(), "customers.write".into()];
        let credit = required_permission("POST", &["admin","credits","id","reverse"]);
        assert!(allows(&finance, credit));
        assert!(!allows(&support, credit));
        assert!(!allows(&finance, required_permission("POST", &["admin","tickets","id"])));
        assert!(!allows(&support, required_permission("POST", &["admin","customers","id","reset-password"])));
        assert!(allows(&["*".into()], "security.manage"));
        for (method,route) in [("GET","branding"),("PATCH","branding"),("PUT","site")] {
            assert!(allows_route(&["*".into()],method,&["admin",route]));
            assert!(allows_route(&["site.manage".into()],method,&["admin",route]));
            assert!(!allows_route(&support,method,&["admin",route]));
        }
        assert!(!allows(&[], "overview.read"));
        assert!(!allows(&["finance.*".into()], "finance.read"));
    }

    #[test]
    fn route_permissions() {
        for (method, path, expected) in [
            ("GET","admin/mfa","overview.read"), ("POST","admin/mfa/disable","overview.read"),
            ("PATCH","admin/transfer-plugin","finance.settings"), ("GET","admin/recharges/1","finance.recharge"),
            ("POST","admin/promotion/payouts/2","finance.payout"), ("GET","admin/promotion","promotion.read"),
            ("POST","admin/customers/detail","customers.read"), ("POST","admin/customers/change","customers.write"),
            ("DELETE","admin/customers/id/sessions/1","customers.security"), ("POST","admin/records/audit","audit.read"),
            ("POST","admin/records/ledger/export","finance.read"), ("POST","admin/records/jobs","orders.read"),
            ("GET","admin/records/instances","instances.read"), ("PUT","admin/offers/1","products.write"),
            ("GET","admin/rain","suppliers.read"), ("POST","admin/jobs/id/review","orders.review"),
            ("POST","admin/orders/manual-create","finance.credit"), ("POST","admin/orders/id/void","finance.credit"),
            ("POST","admin/orders/id/adjust-price","finance.credit"), ("POST","admin/wallets/debit","finance.credit"),
            ("POST","admin/refunds/rain","finance.credit"), ("POST","admin/refunds/trial-cost","finance.credit"),
            ("POST","admin/refunds/query","finance.read"), ("POST","admin/refunds","finance.credit"),
            ("POST","admin/refunds/id/review","finance.credit"), ("POST","admin/reports/finance","finance.read"),
            ("POST","admin/reports/finance/export","finance.read"), ("POST","admin/payments/query/id","finance.recharge"),
            ("POST","admin/payments/exceptions","finance.recharge"), ("POST","admin/payments/exceptions/id/resolve","finance.recharge"),
            ("POST","admin/jobs/id/bind-upstream","orders.review"), ("POST","admin/jobs/id/resolve-release","orders.review"),
            ("GET","admin/automation/tasks","instances.read"),
            ("GET","admin/instances/rid/lifecycle","instances.read"),
            ("GET","admin/notify/templates","content.manage"),
            ("POST","admin/automation/tasks/code/toggle","instances.manage"),
            ("POST","admin/automation/tasks/code/run","instances.manage"),
            ("POST","admin/automation/policy","instances.manage"),
            ("POST","admin/cancellations/query","instances.read"),
            ("POST","admin/cancellations/cid/review","instances.manage"),
            ("POST","admin/instances/rid/lifecycle","instances.manage"),
            ("POST","admin/notify/templates/code","content.manage"),
            ("POST","admin/notify/preview","content.manage"),
            ("POST","admin/notify/test","content.manage"),
            ("POST","admin/notify/deliveries","content.manage"),
            ("POST","admin/notify/deliveries/did/retry","content.manage"),
            ("DELETE","admin/unknown","security.manage"), ("GET","admin/records/unknown","security.manage"),
        ] {
            assert_eq!(required_permission(method, &path.split('/').collect::<Vec<_>>()), expected, "{path}");
        }
    }

    #[test]
    fn catalog_and_wildcard() {
        let codes: std::collections::HashSet<_> = GROUPS.iter().flat_map(|(_, rows)| rows.iter().map(|r| r.0)).collect();
        assert_eq!((GROUPS.len(), codes.len()), (7, 27));
        assert!(codes.contains("site.manage"));
        assert_eq!(validated_permissions(&json!({"permissions":["site.manage"]}), false).unwrap(), vec!["site.manage".to_owned(), "overview.read".to_owned()]);
        assert!(validated_permissions(&json!({"permissions":["*"]}), false).is_err());
        assert!(validated_permissions(&json!({"permissions":["overview.read"]}), true).is_err());
        assert!(validated_permissions(&json!({"permissions":["*"]}), true).is_ok());
        assert!(validated_permissions(&json!({"permissions":["unknown"]}), false).is_err());
    }
}
