CREATE TABLE IF NOT EXISTS hosting_sites (
 id VARCHAR(40) CHARACTER SET ascii PRIMARY KEY,
 uid VARCHAR(40) NOT NULL, entry CHAR(12) CHARACTER SET ascii NOT NULL UNIQUE,
 origin_ip VARCHAR(45) CHARACTER SET ascii NOT NULL, origin_port INT NOT NULL DEFAULT 443, origin_region VARCHAR(12) NOT NULL,
 domain_limit INT NOT NULL, driver VARCHAR(12) NOT NULL,
 site_id VARCHAR(32) CHARACTER SET ascii UNIQUE, dns_id VARCHAR(128) CHARACTER SET ascii UNIQUE,
 target VARCHAR(253) CHARACTER SET ascii NOT NULL DEFAULT '',
 applied TEXT NOT NULL, pause_reason VARCHAR(300) NOT NULL DEFAULT '',
 retiring INT NOT NULL DEFAULT 0, prior_state VARCHAR(24) NOT NULL DEFAULT '', audit_due BIGINT NOT NULL DEFAULT 0, audit_state VARCHAR(120) NOT NULL DEFAULT '', generation BIGINT NOT NULL DEFAULT 0, acknowledged BIGINT NOT NULL DEFAULT 0, origin_sealed BLOB, current_task VARCHAR(40) NOT NULL DEFAULT '', state VARCHAR(24) NOT NULL DEFAULT 'idle',
 INDEX by_owner(uid)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS hosting_domains (
 domain VARCHAR(253) CHARACTER SET ascii PRIMARY KEY, host_id VARCHAR(40) CHARACTER SET ascii NOT NULL,
 challenge VARCHAR(96) CHARACTER SET ascii NOT NULL, expires BIGINT NOT NULL,
 state VARCHAR(24) NOT NULL, checked BIGINT NOT NULL DEFAULT 0, review_due BIGINT NOT NULL DEFAULT 0, INDEX by_review(state,review_due),
 INDEX by_host(host_id,state), INDEX by_expiry(state,expires),
 FOREIGN KEY(host_id) REFERENCES hosting_sites(id)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS hosting_tasks (
 id VARCHAR(40) PRIMARY KEY, host_id VARCHAR(40) NOT NULL, actor VARCHAR(40) NOT NULL,
 idem CHAR(64) CHARACTER SET ascii NOT NULL UNIQUE, digest CHAR(64) CHARACTER SET ascii NOT NULL,
 action VARCHAR(24) NOT NULL, state VARCHAR(24) NOT NULL, phase VARCHAR(24) NOT NULL,
 partial_since BIGINT NOT NULL DEFAULT 0, due BIGINT NOT NULL, attempts INT NOT NULL DEFAULT 0, created BIGINT NOT NULL,
 INDEX by_due(state,due), INDEX by_host(host_id,created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS hosting_reports (
 id VARCHAR(40) PRIMARY KEY, host_id VARCHAR(40) NOT NULL, domain VARCHAR(253) CHARACTER SET ascii NOT NULL,
 reporter VARCHAR(40) NOT NULL, reason VARCHAR(300) NOT NULL, created BIGINT NOT NULL,
 decision VARCHAR(300) NOT NULL DEFAULT '', resolved BIGINT NOT NULL DEFAULT 0,
 INDEX by_host(host_id,resolved), INDEX by_time(resolved,created)
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS hosting_network (
 singleton TINYINT PRIMARY KEY, version BIGINT NOT NULL DEFAULT 0,
 options TEXT NOT NULL, sealed BLOB, updated BIGINT NOT NULL DEFAULT 0
) ENGINE=InnoDB;
INSERT IGNORE INTO hosting_network(singleton,options) VALUES(1,'{}');

CREATE TABLE IF NOT EXISTS hosting_uploads (
 entry CHAR(12) CHARACTER SET ascii NOT NULL, fingerprint CHAR(64) CHARACTER SET ascii NOT NULL,
 cert_id VARCHAR(32) CHARACTER SET ascii UNIQUE, name VARCHAR(96) CHARACTER SET ascii NOT NULL,
 domains TEXT NOT NULL, state VARCHAR(20) NOT NULL, created BIGINT NOT NULL,
 PRIMARY KEY(entry,fingerprint)
) ENGINE=InnoDB;
INSERT IGNORE INTO notification_templates(id,event_code,name,subject,body,variables_json,updated) VALUES
 ('nt_hosting_network','hosting_network','主机网络巡检','主机网络 · {{status}}','主机 {{instanceId}} 的网络状态变更为 {{status}}。请进入主机域名管理核对。','["instanceId","status"]',UNIX_TIMESTAMP()*1000);
