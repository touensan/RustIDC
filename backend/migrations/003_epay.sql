CREATE TABLE IF NOT EXISTS epay_orders (
 id VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
 uid VARCHAR(40) NOT NULL,
 request_key VARCHAR(96) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 pid VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 amount BIGINT NOT NULL,
 gateway_amount BIGINT NOT NULL,
 created BIGINT NOT NULL,
 trade_no VARCHAR(96) CHARACTER SET ascii COLLATE ascii_bin NULL,
 paid_at BIGINT NULL,
 UNIQUE KEY epay_request (uid, request_key),
 UNIQUE KEY epay_trade (trade_no),
 KEY epay_frequency (uid, created),
 CHECK (amount > 0 AND gateway_amount > 0 AND gateway_amount <= amount),
 CHECK ((trade_no IS NULL) = (paid_at IS NULL))
) ENGINE=InnoDB;
