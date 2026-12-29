CREATE TABLE IF NOT EXISTS developer_keys (
 uid VARCHAR(40) PRIMARY KEY, digest CHAR(64) UNIQUE, suffix VARCHAR(8) NOT NULL,
 power BIGINT NOT NULL, spend BIGINT NOT NULL, created BIGINT NOT NULL, last_used BIGINT
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS exchange_items (
 id VARCHAR(40) PRIMARY KEY, rid VARCHAR(40) NOT NULL, seller VARCHAR(40) NOT NULL,
 buyer VARCHAR(40), order_id VARCHAR(40), state VARCHAR(16) NOT NULL, terms TEXT NOT NULL,
 created BIGINT NOT NULL, deadline BIGINT NOT NULL, updated BIGINT NOT NULL,
 KEY(state,deadline), KEY(seller,created), KEY(buyer,created), KEY(rid)
) ENGINE=InnoDB;
