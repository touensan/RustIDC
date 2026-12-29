CREATE TABLE IF NOT EXISTS account_numbers (
 account_no BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
 uid VARCHAR(40) NOT NULL UNIQUE,
 username VARCHAR(32) UNIQUE
) ENGINE=InnoDB AUTO_INCREMENT=10001;
INSERT INTO account_numbers(uid)
 SELECT u.id FROM users u LEFT JOIN account_numbers n ON u.id=n.uid
 WHERE n.uid IS NULL ORDER BY u.created,u.id;
CREATE TABLE IF NOT EXISTS payment_links (
 payment_id VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
 token CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL UNIQUE,
 expires BIGINT NOT NULL
) ENGINE=InnoDB;
