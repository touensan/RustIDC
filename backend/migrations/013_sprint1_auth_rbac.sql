CREATE TABLE IF NOT EXISTS admin_roles (
 id VARCHAR(40) PRIMARY KEY, code VARCHAR(32) NOT NULL, name VARCHAR(64) NOT NULL,
 description VARCHAR(200) NOT NULL DEFAULT '', is_system TINYINT NOT NULL DEFAULT 0,
 permissions_json TEXT NOT NULL, updated BIGINT NOT NULL, UNIQUE KEY uniq_role_code(code)
) ENGINE=InnoDB;

INSERT IGNORE INTO admin_roles (id,code,name,is_system,permissions_json,updated) VALUES
 ('role_super_admin','super_admin','超级管理员',1,'["*"]',UNIX_TIMESTAMP()*1000),
 ('role_finance','finance','财务专员',1,'["overview.read","customers.read","orders.read","finance.read","finance.credit","finance.recharge","finance.payout","promotion.read","finance.settings","audit.read"]',UNIX_TIMESTAMP()*1000),
 ('role_support','support','客服专员',1,'["overview.read","customers.read","customers.write","orders.read","instances.read","tickets.read","tickets.manage","content.manage"]',UNIX_TIMESTAMP()*1000),
 ('role_ops','ops','技术运维',1,'["overview.read","customers.read","orders.read","orders.review","instances.read","instances.manage","suppliers.read","suppliers.write"]',UNIX_TIMESTAMP()*1000),
 ('role_product','product','商品运营',1,'["overview.read","products.read","products.write","suppliers.read","suppliers.write"]',UNIX_TIMESTAMP()*1000),
 ('role_channel','channel','渠道运营',1,'["overview.read","customers.read","promotion.read","promotion.manage","exchange.read","exchange.manage"]',UNIX_TIMESTAMP()*1000),
 ('role_auditor','auditor','审计只读',1,'["overview.read","customers.read","products.read","suppliers.read","instances.read","orders.read","finance.read","promotion.read","exchange.read","tickets.read","audit.read"]',UNIX_TIMESTAMP()*1000);

CREATE TABLE IF NOT EXISTS admin_role_members (
 uid VARCHAR(40) PRIMARY KEY, role_id VARCHAR(40) NOT NULL, assigned_by VARCHAR(40) NOT NULL DEFAULT '',
 created BIGINT NOT NULL, updated BIGINT NOT NULL, INDEX idx_arm_role(role_id)
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS admin_mfa (
 uid VARCHAR(40) PRIMARY KEY, secret_b32 VARCHAR(64) NOT NULL, enabled TINYINT NOT NULL DEFAULT 0,
 last_totp_step BIGINT NULL, recovery_hashes TEXT NOT NULL, enrolled_at BIGINT, updated BIGINT NOT NULL
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS password_resets (
 id VARCHAR(40) PRIMARY KEY, uid VARCHAR(40) NOT NULL, email VARCHAR(120) NOT NULL,
 purpose VARCHAR(24) NOT NULL, code_hash CHAR(64) NOT NULL, attempts INT NOT NULL DEFAULT 0,
 expires_at BIGINT NOT NULL, used_at BIGINT, created BIGINT NOT NULL,
 INDEX idx_pr_uid(uid,purpose,created), INDEX idx_pr_email(email,purpose,created)
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS user_security (
 uid VARCHAR(40) PRIMARY KEY, email_verified_at BIGINT, password_changed_at BIGINT, updated BIGINT NOT NULL
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS session_meta (
 session_id VARCHAR(64) PRIMARY KEY, uid VARCHAR(40) NOT NULL, ip VARCHAR(64) NOT NULL DEFAULT '',
 user_agent VARCHAR(240) NOT NULL DEFAULT '', last_seen BIGINT NOT NULL, created BIGINT NOT NULL,
 INDEX idx_sm_uid(uid,last_seen)
) ENGINE=InnoDB;
