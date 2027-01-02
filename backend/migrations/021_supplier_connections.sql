CREATE TABLE IF NOT EXISTS supplier_connections (
 id VARCHAR(40) CHARACTER SET ascii PRIMARY KEY,
 driver VARCHAR(16) NOT NULL, origin VARCHAR(255) CHARACTER SET ascii NOT NULL,
 merchant_uid VARCHAR(20) CHARACTER SET ascii NOT NULL,
 vault BLOB NOT NULL, enabled TINYINT NOT NULL DEFAULT 1,
 verified TINYINT NOT NULL DEFAULT 0, checked BIGINT NOT NULL DEFAULT 0,
 generation BIGINT NOT NULL DEFAULT 1, balance BIGINT NULL,
 UNIQUE KEY site_account(origin,merchant_uid)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS supplier_refs (
 connection_id VARCHAR(64) NOT NULL, kind VARCHAR(12) NOT NULL,
 remote_id VARCHAR(80) NOT NULL, local_id VARCHAR(40) NOT NULL,
 PRIMARY KEY(connection_id,kind,remote_id), UNIQUE KEY local_ref(kind,local_id)
) ENGINE=InnoDB;
INSERT INTO supplier_refs SELECT 'legacy','pid',pid,id FROM offers o
 WHERE NOT EXISTS (SELECT 1 FROM supplier_refs r WHERE r.kind='pid' AND r.local_id=o.id);
INSERT INTO supplier_refs SELECT 'legacy','invoice',remote_invoice,id FROM jobs j
 WHERE remote_invoice IS NOT NULL AND NOT EXISTS (SELECT 1 FROM supplier_refs r WHERE r.kind='invoice' AND r.local_id=j.id);
INSERT INTO supplier_refs SELECT 'legacy','host',external_id,id FROM instances i
 WHERE NOT EXISTS (SELECT 1 FROM supplier_refs r WHERE r.kind='host' AND r.local_id=i.id);
