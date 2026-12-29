CREATE TABLE IF NOT EXISTS identity_attempts (
 id CHAR(33) PRIMARY KEY,
 uid VARCHAR(40) NOT NULL,
 request_hash CHAR(64) NOT NULL,
 provider_hash CHAR(64) NOT NULL,
 consent_at BIGINT NOT NULL,
 state VARCHAR(16) NOT NULL,
 verify_id VARBINARY(256) NULL,
 verify_hash CHAR(64) NULL,
 next_query BIGINT NOT NULL DEFAULT 0,
 verified_at BIGINT NULL,
 UNIQUE KEY identity_request (uid, request_hash),
 UNIQUE KEY identity_evidence (verify_hash),
 KEY identity_latest (uid, consent_at)
) ENGINE=InnoDB;
