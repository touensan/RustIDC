CREATE TABLE IF NOT EXISTS rain_subjects (
 attempt VARCHAR(40) PRIMARY KEY,
 uid VARCHAR(40) NOT NULL,
 key_id CHAR(64) NOT NULL,
 subject CHAR(64) NOT NULL,
 KEY subject_users(subject,uid)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS rain_claims (
 oid VARCHAR(40) PRIMARY KEY,
 uid VARCHAR(40) NOT NULL,
 offer VARCHAR(40) NOT NULL,
 subject CHAR(64) NOT NULL,
 created BIGINT NOT NULL,
 until_ms BIGINT NOT NULL DEFAULT 0,
 cost BIGINT NOT NULL,
 reserved_at BIGINT NOT NULL DEFAULT 0,
 settlement VARCHAR(16) NOT NULL DEFAULT '',
 balance_before BIGINT NULL,
 balance_after BIGINT NULL,
 review_note VARCHAR(300) NOT NULL DEFAULT '',
 automatic TINYINT NOT NULL DEFAULT 0,
 KEY claim_lookup(offer,uid),
 KEY claim_daily(automatic,created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS rain_returns (
 oid VARCHAR(40) PRIMARY KEY,
 ticket VARCHAR(80) NOT NULL,
 KEY return_ticket(ticket),
 state VARCHAR(16) NOT NULL,
 amount BIGINT NOT NULL,
 note VARCHAR(300) NOT NULL,
 updated BIGINT NOT NULL
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS rain_after (
 oid VARCHAR(40) PRIMARY KEY,
 rid VARCHAR(40) NOT NULL DEFAULT '',
 stage VARCHAR(16) NOT NULL DEFAULT 'held',
 policy MEDIUMTEXT NOT NULL,
 reserve_fen BIGINT NOT NULL,
 spent BIGINT NOT NULL DEFAULT 0,
 sent_at BIGINT NOT NULL DEFAULT 0,
 refund_at BIGINT NOT NULL DEFAULT 0,
 deadline BIGINT NOT NULL DEFAULT 0,
 upstream_due BIGINT NOT NULL DEFAULT 0,
 customer_due BIGINT NOT NULL DEFAULT 0,
 next_at BIGINT NOT NULL DEFAULT 0,
 calibrated BIGINT NOT NULL DEFAULT 0,
 observe_at BIGINT NOT NULL DEFAULT 0,
 observation TINYINT NOT NULL DEFAULT 0,
 notice VARCHAR(400) NOT NULL DEFAULT '',
 KEY pending_after(stage,next_at),
 KEY refund_window(refund_at),
 KEY renewal_budget(sent_at)
) ENGINE=InnoDB;
