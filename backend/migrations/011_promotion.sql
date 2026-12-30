CREATE TABLE IF NOT EXISTS agency_templates (
 id VARCHAR(40) PRIMARY KEY,
 name VARCHAR(80) NOT NULL,
 is_default TINYINT NOT NULL DEFAULT 0,
 min_pay_bps INT NOT NULL DEFAULT 7500,
 body MEDIUMTEXT NOT NULL,
 version BIGINT NOT NULL DEFAULT 1,
 updated BIGINT NOT NULL
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS agency_profiles (
 uid VARCHAR(40) PRIMARY KEY,
 template_id VARCHAR(40) NOT NULL,
 tier_code VARCHAR(32) NOT NULL,
 member_level VARCHAR(16) NOT NULL,
 promo_code VARCHAR(24) NOT NULL,
 custom_code VARCHAR(24),
 custom_logo VARCHAR(255) NOT NULL DEFAULT '',
 status VARCHAR(20) NOT NULL DEFAULT 'active',
 cert_no VARCHAR(40),
 cert_issued BIGINT,
 cert_revoked BIGINT,
 approved_by VARCHAR(40),
 updated BIGINT NOT NULL,
 UNIQUE KEY uniq_promo_code(promo_code),
 UNIQUE KEY uniq_custom_code(custom_code),
 UNIQUE KEY uniq_cert_no(cert_no),
 INDEX idx_agency_tier(tier_code)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS agency_applications (
 id VARCHAR(40) PRIMARY KEY,
 uid VARCHAR(40) NOT NULL,
 target_tier VARCHAR(32) NOT NULL,
 current_tier VARCHAR(32) NOT NULL,
 status VARCHAR(20) NOT NULL,
 contact VARCHAR(120) NOT NULL DEFAULT '',
 note VARCHAR(500) NOT NULL DEFAULT '',
 reject_reason VARCHAR(300) NOT NULL DEFAULT '',
 reviewer VARCHAR(40),
 created BIGINT NOT NULL,
 reviewed BIGINT,
 INDEX idx_app_uid(uid, created),
 INDEX idx_app_status(status, created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS referrals (
 invitee_uid VARCHAR(40) PRIMARY KEY,
 inviter_uid VARCHAR(40) NOT NULL,
 code_used VARCHAR(24) NOT NULL,
 source_tag VARCHAR(64) NOT NULL DEFAULT '',
 valid_flag TINYINT NOT NULL DEFAULT 1,
 first_order_rewarded TINYINT NOT NULL DEFAULT 0,
 created BIGINT NOT NULL,
 INDEX idx_ref_inviter(inviter_uid, created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS promo_coupons (
 id VARCHAR(40) PRIMARY KEY,
 code VARCHAR(32) NOT NULL,
 issuer_uid VARCHAR(40) NOT NULL,
 scope VARCHAR(20) NOT NULL,
 title VARCHAR(80) NOT NULL,
 kind VARCHAR(20) NOT NULL,
 value_num BIGINT NOT NULL,
 min_order_fen BIGINT NOT NULL DEFAULT 0,
 max_uses INT NOT NULL DEFAULT 1,
 used_count INT NOT NULL DEFAULT 0,
 target_uid VARCHAR(40),
 active TINYINT NOT NULL DEFAULT 1,
 expires_at BIGINT NOT NULL,
 created BIGINT NOT NULL,
 UNIQUE KEY uniq_coupon_code(code),
 INDEX idx_coupon_issuer(issuer_uid, created),
 INDEX idx_coupon_target(target_uid, active)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS coupon_redemptions (
 id VARCHAR(40) PRIMARY KEY,
 coupon_id VARCHAR(40) NOT NULL,
 uid VARCHAR(40) NOT NULL,
 order_id VARCHAR(40) NOT NULL,
 discount_fen BIGINT NOT NULL,
 status VARCHAR(20) NOT NULL,
 created BIGINT NOT NULL,
 updated BIGINT NOT NULL,
 UNIQUE KEY uniq_red_order(order_id),
 INDEX idx_red_coupon(coupon_id, status),
 INDEX idx_red_uid(uid, created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS commission_entries (
 id VARCHAR(40) PRIMARY KEY,
 event_key VARCHAR(96) NOT NULL,
 beneficiary_uid VARCHAR(40) NOT NULL,
 buyer_uid VARCHAR(40) NOT NULL,
 order_id VARCHAR(40) NOT NULL DEFAULT '',
 job_id VARCHAR(40) NOT NULL DEFAULT '',
 kind VARCHAR(24) NOT NULL,
 amount_fen BIGINT NOT NULL,
 volume_fen BIGINT NOT NULL DEFAULT 0,
 level_no TINYINT NOT NULL DEFAULT 1,
 status VARCHAR(20) NOT NULL,
 source_tag VARCHAR(64) NOT NULL DEFAULT '',
 detail VARCHAR(300) NOT NULL DEFAULT '',
 created BIGINT NOT NULL,
 settled BIGINT,
 UNIQUE KEY uniq_comm_event(event_key),
 INDEX idx_comm_ben(beneficiary_uid, created),
 INDEX idx_comm_buyer(buyer_uid, created),
 INDEX idx_comm_order(order_id)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS commission_payouts (
 id VARCHAR(40) PRIMARY KEY,
 uid VARCHAR(40) NOT NULL,
 channel VARCHAR(24) NOT NULL,
 amount_fen BIGINT NOT NULL,
 account_info VARCHAR(240) NOT NULL DEFAULT '',
 status VARCHAR(20) NOT NULL,
 note VARCHAR(300) NOT NULL DEFAULT '',
 reviewer VARCHAR(40),
 created BIGINT NOT NULL,
 updated BIGINT NOT NULL,
 INDEX idx_payout_uid(uid, created),
 INDEX idx_payout_status(status, created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS site_messages (
 id VARCHAR(40) PRIMARY KEY,
 recipient_uid VARCHAR(40) NOT NULL,
 sender_uid VARCHAR(40) NOT NULL DEFAULT '',
 sender_name VARCHAR(80) NOT NULL DEFAULT '',
 kind VARCHAR(24) NOT NULL,
 title VARCHAR(120) NOT NULL,
 body TEXT NOT NULL,
 ref_id VARCHAR(64) NOT NULL DEFAULT '',
 read_at BIGINT,
 created BIGINT NOT NULL,
 INDEX idx_msg_rec(recipient_uid, created),
 INDEX idx_msg_unread(recipient_uid, read_at),
 INDEX idx_msg_sender(sender_uid, created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS loss_consents (
 id VARCHAR(40) PRIMARY KEY,
 scope VARCHAR(24) NOT NULL,
 target_key VARCHAR(64) NOT NULL,
 merchant VARCHAR(64) NOT NULL DEFAULT '',
 snapshot_hash CHAR(64) NOT NULL,
 upstream_min_rate_bps INT NOT NULL,
 agent_min_pay_bps INT NOT NULL,
 worst_margin_fen BIGINT NOT NULL,
 affected_count INT NOT NULL,
 reason VARCHAR(300) NOT NULL DEFAULT '',
 admin_uid VARCHAR(40) NOT NULL,
 active TINYINT NOT NULL DEFAULT 1,
 created BIGINT NOT NULL,
 INDEX idx_loss_target(scope, target_key, active),
 INDEX idx_loss_hash(snapshot_hash)
) ENGINE=InnoDB;
INSERT IGNORE INTO agency_templates(id,name,is_default,min_pay_bps,body,version,updated) VALUES ('tpl_default','默认代理模板',1,7500,'{
  "baseCommissionBps": 500,
  "registerRewardFen": 0,
  "consumeRewardFen": 0,
  "validConsumeMinFen": 1000,
  "announcement": "分享专属链接，邀请好友注册。",
  "tips": [
    "可用 s 参数区分推广渠道。"
  ],
  "rules": [
    "订单完成对账后结算佣金。",
    "业绩按最近 90 天滚动统计。"
  ],
  "cases": [
    "客户实付 100 元，普通推广员按 5% 获得 5 元。"
  ],
  "methods": [
    "分享邀请链接",
    "发送专属优惠券"
  ],
  "leaderboardEnabled": true,
  "tiers": [
    {
      "code": "promoter",
      "name": "推广员",
      "payRateBps": 10000,
      "secondaryBps": 0,
      "directTargetFen": 0,
      "secondTargetFen": 0,
      "memberLevel": "V0"
    },
    {
      "code": "junior",
      "name": "初级代理",
      "payRateBps": 8500,
      "secondaryBps": 100,
      "directTargetFen": 100000,
      "secondTargetFen": 0,
      "memberLevel": "V1"
    },
    {
      "code": "middle",
      "name": "中级代理",
      "payRateBps": 8000,
      "secondaryBps": 200,
      "directTargetFen": 500000,
      "secondTargetFen": 100000,
      "memberLevel": "V2"
    },
    {
      "code": "senior",
      "name": "高级代理",
      "payRateBps": 7500,
      "secondaryBps": 300,
      "directTargetFen": 2000000,
      "secondTargetFen": 500000,
      "memberLevel": "V3"
    }
  ],
  "memberLevels": [
    {
      "code": "V0",
      "name": "V0 会员"
    },
    {
      "code": "V1",
      "name": "V1 会员"
    },
    {
      "code": "V2",
      "name": "V2 会员"
    },
    {
      "code": "V3",
      "name": "V3 会员"
    }
  ]
}',1,UNIX_TIMESTAMP()*1000);
