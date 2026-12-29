CREATE TABLE IF NOT EXISTS legacy_customers (
 source VARCHAR(48) NOT NULL, client_id BIGINT NOT NULL,
 display_name VARCHAR(128) NOT NULL, email VARCHAR(254) NOT NULL,
 status VARCHAR(32) NOT NULL, created_at DATETIME NULL,
 PRIMARY KEY (source,client_id), KEY legacy_created(created_at)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS legacy_orders (
 source VARCHAR(48) NOT NULL, order_id BIGINT NOT NULL, client_id BIGINT NOT NULL,
 order_no VARCHAR(80) NOT NULL, amount_fen BIGINT NOT NULL, status VARCHAR(32) NOT NULL,
 created_at DATETIME NULL,
 PRIMARY KEY (source,order_id), KEY legacy_client(source,client_id,created_at),
 KEY legacy_number(order_no), KEY legacy_created(created_at)
) ENGINE=InnoDB;
