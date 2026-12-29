CREATE TABLE IF NOT EXISTS recharge_details (
 payment_id VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
 channel VARCHAR(12) NOT NULL,
 review_state VARCHAR(12) NOT NULL DEFAULT 'open',
 submitted BIGINT NULL,
 proof MEDIUMBLOB NULL,
 receipt VARCHAR(64) CHARACTER SET ascii NULL UNIQUE,
 KEY queue (review_state, submitted),
 FOREIGN KEY (payment_id) REFERENCES epay_orders(id)
) ENGINE=InnoDB;
