CREATE TABLE IF NOT EXISTS agreement_versions (
 id VARCHAR(40) PRIMARY KEY,
 kind VARCHAR(24) NOT NULL,
 version_tag VARCHAR(32) NOT NULL,
 title VARCHAR(120) NOT NULL,
 body MEDIUMTEXT NOT NULL,
 active TINYINT NOT NULL DEFAULT 1,
 published_by VARCHAR(40) NOT NULL DEFAULT '',
 created BIGINT NOT NULL,
 UNIQUE KEY uniq_agr_kv(kind, version_tag),
 INDEX idx_agr_kind(kind, active)
) ENGINE=InnoDB;
INSERT IGNORE INTO agreement_versions(id,kind,version_tag,title,body,created) VALUES
 ('agr_tos_v1','tos','v1.0','服务条款','请按商品说明使用云服务，妥善保管账户及访问凭据，遵守适用法律法规。如遇服务异常，请通过工单联系支持团队。',UNIX_TIMESTAMP()*1000),
 ('agr_privacy_v1','privacy','v1.0','隐私政策','我们为账户管理、订单交付及安全验证处理必要的账户、交易和认证信息。如需查询或更正资料，请联系支持团队。',UNIX_TIMESTAMP()*1000),
 ('agr_refund_v1','refund','v1.0','退款规则','请在订单详情提交退款申请并说明原因。可退范围及金额依据购买时的商品说明、实际使用情况和适用法律确定。',UNIX_TIMESTAMP()*1000);
CREATE TABLE IF NOT EXISTS agreement_acceptances (
 id VARCHAR(40) PRIMARY KEY,
 uid VARCHAR(40) NOT NULL,
 agreement_id VARCHAR(40) NOT NULL,
 kind VARCHAR(24) NOT NULL,
 version_tag VARCHAR(32) NOT NULL,
 ip VARCHAR(64) NOT NULL DEFAULT '',
 accepted_at BIGINT NOT NULL,
 UNIQUE KEY uniq_agr_acc(uid, agreement_id),
 INDEX idx_agr_uid(uid, accepted_at)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS customer_groups (
 id VARCHAR(40) PRIMARY KEY,
 code VARCHAR(32) NOT NULL,
 name VARCHAR(64) NOT NULL,
 discount_bps INT NOT NULL DEFAULT 10000,
 note VARCHAR(200) NOT NULL DEFAULT '',
 created BIGINT NOT NULL,
 updated BIGINT NOT NULL,
 UNIQUE KEY uniq_cg_code(code)
) ENGINE=InnoDB;
INSERT IGNORE INTO customer_groups(id,code,name,discount_bps,created,updated) VALUES
 ('grp_default','default','默认客户组',10000,UNIX_TIMESTAMP()*1000,UNIX_TIMESTAMP()*1000),
 ('grp_vip','vip','大客户组',9500,UNIX_TIMESTAMP()*1000,UNIX_TIMESTAMP()*1000);
CREATE TABLE IF NOT EXISTS customer_restrictions (
 uid VARCHAR(40) PRIMARY KEY,
 group_id VARCHAR(40) NOT NULL DEFAULT 'grp_default',
 block_login TINYINT NOT NULL DEFAULT 0,
 block_order TINYINT NOT NULL DEFAULT 0,
 block_withdraw TINYINT NOT NULL DEFAULT 0,
 block_exchange TINYINT NOT NULL DEFAULT 0,
 block_api TINYINT NOT NULL DEFAULT 0,
 note VARCHAR(300) NOT NULL DEFAULT '',
 updated_by VARCHAR(40) NOT NULL DEFAULT '',
 updated BIGINT NOT NULL,
 INDEX idx_cr_group(group_id)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS impersonation_sessions (
 token_hash CHAR(64) PRIMARY KEY,
 admin_uid VARCHAR(40) NOT NULL,
 target_uid VARCHAR(40) NOT NULL,
 reason VARCHAR(300) NOT NULL,
 expires_at BIGINT NOT NULL,
 ended_at BIGINT,
 created BIGINT NOT NULL,
 INDEX idx_imp_admin(admin_uid, created),
 INDEX idx_imp_target(target_uid, created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS enterprise_kyc (
 id VARCHAR(40) PRIMARY KEY,
 uid VARCHAR(40) NOT NULL,
 company_name VARCHAR(120) NOT NULL,
 credit_code VARCHAR(40) NOT NULL,
 legal_person VARCHAR(64) NOT NULL,
 contact_phone VARCHAR(32) NOT NULL DEFAULT '',
 license_note VARCHAR(300) NOT NULL DEFAULT '',
 status VARCHAR(24) NOT NULL DEFAULT 'pending',
 reject_reason VARCHAR(300) NOT NULL DEFAULT '',
 reviewer VARCHAR(40) NOT NULL DEFAULT '',
 created BIGINT NOT NULL,
 reviewed BIGINT,
 updated BIGINT NOT NULL,
 INDEX idx_ekyc_uid(uid, created),
 INDEX idx_ekyc_status(status, created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS ticket_attachments (
 id VARCHAR(40) PRIMARY KEY,
 ticket_id VARCHAR(40) NOT NULL,
 message_id VARCHAR(40) NOT NULL DEFAULT '',
 uploader_uid VARCHAR(40) NOT NULL,
 internal_only TINYINT NOT NULL DEFAULT 0,
 filename VARCHAR(160) NOT NULL,
 mime_type VARCHAR(80) NOT NULL,
 size_bytes INT NOT NULL,
 content_b64 MEDIUMTEXT NOT NULL,
 created BIGINT NOT NULL,
 INDEX idx_tatt_ticket(ticket_id, created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS ticket_sla_meta (
 ticket_id VARCHAR(40) PRIMARY KEY,
 assigned_uid VARCHAR(40) NOT NULL DEFAULT '',
 assigned_name VARCHAR(80) NOT NULL DEFAULT '',
 priority VARCHAR(16) NOT NULL DEFAULT 'normal',
 first_response_due BIGINT NOT NULL,
 resolution_due BIGINT NOT NULL,
 first_responded_at BIGINT,
 breached TINYINT NOT NULL DEFAULT 0,
 updated BIGINT NOT NULL,
 INDEX idx_tsla_assigned(assigned_uid),
 INDEX idx_tsla_due(first_response_due)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS downstream_merchants (
 id VARCHAR(40) PRIMARY KEY,
 uid VARCHAR(40) NOT NULL,
 name VARCHAR(80) NOT NULL,
 api_key_hash CHAR(64) NOT NULL,
 key_suffix VARCHAR(12) NOT NULL DEFAULT '',
 status VARCHAR(20) NOT NULL DEFAULT 'active',
 discount_bps INT NOT NULL DEFAULT 8500,
 daily_limit_fen BIGINT NOT NULL DEFAULT 500000,
 allowed_offers_json TEXT NOT NULL,
 note VARCHAR(300) NOT NULL DEFAULT '',
 created BIGINT NOT NULL,
 updated BIGINT NOT NULL,
 UNIQUE KEY uniq_dm_key(api_key_hash),
 INDEX idx_dm_uid(uid)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS downstream_orders (
 id VARCHAR(40) PRIMARY KEY,
 merchant_id VARCHAR(40) NOT NULL,
 external_order_no VARCHAR(80) NOT NULL,
 local_order_id VARCHAR(40) NOT NULL DEFAULT '',
 instance_id VARCHAR(40) NOT NULL DEFAULT '',
 amount_fen BIGINT NOT NULL DEFAULT 0,
 status VARCHAR(24) NOT NULL DEFAULT 'pending',
 created BIGINT NOT NULL,
 updated BIGINT NOT NULL,
 UNIQUE KEY uniq_do_ext(merchant_id, external_order_no),
 INDEX idx_do_local(local_order_id)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS supplier_alerts (
 id VARCHAR(40) PRIMARY KEY,
 supplier_key VARCHAR(32) NOT NULL,
 merchant VARCHAR(64) NOT NULL DEFAULT '',
 balance_fen BIGINT NOT NULL,
 threshold_fen BIGINT NOT NULL,
 status VARCHAR(20) NOT NULL DEFAULT 'open',
 message VARCHAR(300) NOT NULL DEFAULT '',
 created BIGINT NOT NULL,
 resolved BIGINT,
 INDEX idx_salert_key(supplier_key, status)
) ENGINE=InnoDB;
