CREATE TABLE IF NOT EXISTS identity_preview (
  attempt_id CHAR(33) PRIMARY KEY,
  provider VARCHAR(32) NOT NULL,
  masked_name VARCHAR(64) NOT NULL,
  masked_id_card CHAR(18) NOT NULL
) ENGINE=InnoDB;
