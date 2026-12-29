CREATE TABLE IF NOT EXISTS customer_profiles (
 customer_key VARCHAR(80) PRIMARY KEY,
 uid VARCHAR(40) UNIQUE,
 legacy_source VARCHAR(48), legacy_id BIGINT,
 display_name VARCHAR(128), contact_email VARCHAR(254), phone VARCHAR(24) NOT NULL DEFAULT '',
 memo VARCHAR(400) NOT NULL DEFAULT '', disabled BIGINT NOT NULL DEFAULT 0,
 points BIGINT NOT NULL DEFAULT 0, revision BIGINT NOT NULL DEFAULT 0,
 UNIQUE KEY legacy_ref(legacy_source,legacy_id)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS point_entries (
 id VARCHAR(40) PRIMARY KEY, customer_key VARCHAR(80) NOT NULL, actor VARCHAR(40) NOT NULL,
 delta BIGINT NOT NULL, remaining BIGINT NOT NULL, reason VARCHAR(160) NOT NULL, created BIGINT NOT NULL,
 KEY by_customer(customer_key,created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS traffic_orders (
 id VARCHAR(40) PRIMARY KEY, uid VARCHAR(40) NOT NULL, instance_id VARCHAR(40) NOT NULL,
 request_hash CHAR(64) NOT NULL UNIQUE, pack_gb BIGINT NOT NULL, amount BIGINT NOT NULL,
 state VARCHAR(20) NOT NULL, created BIGINT NOT NULL, updated BIGINT NOT NULL,
 KEY by_instance(instance_id,created), KEY by_state(state,created)
) ENGINE=InnoDB;
