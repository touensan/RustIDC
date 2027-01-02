CREATE TABLE IF NOT EXISTS procurement_gates (
 merchant VARCHAR(64) PRIMARY KEY, stopped TINYINT NOT NULL DEFAULT 0,
 balance BIGINT NULL, checked BIGINT NOT NULL DEFAULT 0
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS procurement_reserves (
 job_id VARCHAR(40) PRIMARY KEY, merchant VARCHAR(64) NOT NULL,
 channel VARCHAR(16) NOT NULL, cost BIGINT NOT NULL, settled BIGINT NOT NULL DEFAULT 0,
 KEY by_merchant(merchant,settled)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS procurement_hosts (
 merchant VARCHAR(64) NOT NULL, host_id VARCHAR(80) NOT NULL, job_id VARCHAR(40) NOT NULL UNIQUE,
 PRIMARY KEY(merchant,host_id)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS procurement_watch (
 job_id VARCHAR(40) PRIMARY KEY, first_actor VARCHAR(40) NOT NULL, second_actor VARCHAR(40) NOT NULL,
 released BIGINT NOT NULL, checked BIGINT NOT NULL DEFAULT 0, alerted BIGINT NOT NULL DEFAULT 0,
 KEY next_check(alerted,checked)
) ENGINE=InnoDB;
