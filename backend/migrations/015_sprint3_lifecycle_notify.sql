CREATE TABLE IF NOT EXISTS scheduled_tasks (
 id VARCHAR(40) PRIMARY KEY,
 code VARCHAR(48) NOT NULL,
 name VARCHAR(80) NOT NULL,
 description VARCHAR(240) NOT NULL DEFAULT '',
 interval_secs INT NOT NULL DEFAULT 300,
 enabled TINYINT NOT NULL DEFAULT 1,
 last_run_at BIGINT,
 last_success_at BIGINT,
 last_duration_ms BIGINT NOT NULL DEFAULT 0,
 last_status VARCHAR(24) NOT NULL DEFAULT 'idle',
 last_error VARCHAR(400) NOT NULL DEFAULT '',
 next_run_at BIGINT,
 run_count BIGINT NOT NULL DEFAULT 0,
 fail_count BIGINT NOT NULL DEFAULT 0,
 updated BIGINT NOT NULL,
 UNIQUE KEY uniq_st_code(code)
) ENGINE=InnoDB;
INSERT IGNORE INTO scheduled_tasks(id,code,name,interval_secs,updated) VALUES
 ('task_expiry_rem','expiry_reminders','实例到期多阶段提醒',1800,UNIX_TIMESTAMP()*1000),
 ('task_expiry_life','expiry_lifecycle','实例到期自动暂停与宽限回收',600,UNIX_TIMESTAMP()*1000),
 ('task_cancellations','cancellations','到期退订执行',600,UNIX_TIMESTAMP()*1000),
 ('task_notify_outbox','notification_outbox','邮件通知队列投递与重试',60,UNIX_TIMESTAMP()*1000),
 ('task_rain_sync','rainyun_sync','雨云实例状态同步',900,UNIX_TIMESTAMP()*1000),
 ('task_session_maint','session_maintenance','会话与过期数据清理',300,UNIX_TIMESTAMP()*1000);
CREATE TABLE IF NOT EXISTS task_runs (
 id VARCHAR(40) PRIMARY KEY,
 task_code VARCHAR(48) NOT NULL,
 trigger_by VARCHAR(40) NOT NULL DEFAULT 'cron',
 status VARCHAR(24) NOT NULL,
 started_at BIGINT NOT NULL,
 finished_at BIGINT,
 duration_ms BIGINT NOT NULL DEFAULT 0,
 processed INT NOT NULL DEFAULT 0,
 failed INT NOT NULL DEFAULT 0,
 summary VARCHAR(400) NOT NULL DEFAULT '',
 error_detail VARCHAR(400) NOT NULL DEFAULT '',
 INDEX idx_tr_code(task_code, started_at)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS instance_lifecycle_events (
 id VARCHAR(40) PRIMARY KEY,
 instance_id VARCHAR(40) NOT NULL,
 uid VARCHAR(40) NOT NULL,
 event_key VARCHAR(96) NOT NULL,
 kind VARCHAR(32) NOT NULL,
 from_state VARCHAR(32) NOT NULL DEFAULT '',
 to_state VARCHAR(32) NOT NULL DEFAULT '',
 reason VARCHAR(300) NOT NULL DEFAULT '',
 actor_uid VARCHAR(40) NOT NULL DEFAULT 'system',
 created BIGINT NOT NULL,
 UNIQUE KEY uniq_ile_key(event_key),
 INDEX idx_ile_inst(instance_id, created),
 INDEX idx_ile_uid(uid, created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS service_cancellations (
 id VARCHAR(40) PRIMARY KEY,
 instance_id VARCHAR(40) NOT NULL,
 uid VARCHAR(40) NOT NULL,
 mode VARCHAR(24) NOT NULL,
 status VARCHAR(24) NOT NULL,
 reason VARCHAR(400) NOT NULL DEFAULT '',
 effective_at BIGINT NOT NULL,
 admin_note VARCHAR(300) NOT NULL DEFAULT '',
 reviewer VARCHAR(40) NOT NULL DEFAULT '',
 created BIGINT NOT NULL,
 executed_at BIGINT,
 updated BIGINT NOT NULL,
 INDEX idx_sc_inst(instance_id, status),
 INDEX idx_sc_uid(uid, created)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS notification_templates (
 id VARCHAR(40) PRIMARY KEY,
 event_code VARCHAR(48) NOT NULL,
 name VARCHAR(80) NOT NULL,
 channel_email TINYINT NOT NULL DEFAULT 1,
 channel_site TINYINT NOT NULL DEFAULT 1,
 enabled TINYINT NOT NULL DEFAULT 1,
 subject VARCHAR(160) NOT NULL,
 body TEXT NOT NULL,
 variables_json TEXT NOT NULL,
 updated BIGINT NOT NULL,
 UNIQUE KEY uniq_nt_code(event_code)
) ENGINE=InnoDB;
INSERT IGNORE INTO notification_templates(id,event_code,name,subject,body,variables_json,updated) VALUES
 ('nt_delivered','order_delivered','订单开通交付通知','订单已开通','您的订单 {{orderId}} 已交付，请登录控制台查看实例 {{instanceId}}。','["orderId","instanceId"]',UNIX_TIMESTAMP()*1000),
 ('nt_renewed','order_renewed','实例续费成功通知','实例续费成功','实例 {{instanceId}} 已续费，新到期时间为 {{expiresAt}}。','["instanceId","expiresAt"]',UNIX_TIMESTAMP()*1000),
 ('nt_expiry','expiry_reminder','实例到期提醒通知','实例即将到期','实例 {{instanceId}} 将于 {{expiresAt}} 到期，剩余 {{daysLeft}} 天，请及时续费。','["instanceId","expiresAt","daysLeft"]',UNIX_TIMESTAMP()*1000),
 ('nt_suspended','instance_suspended','实例欠费暂停通知','实例已暂停','实例 {{instanceId}} 已到期暂停，请尽快登录控制台续费。','["instanceId"]',UNIX_TIMESTAMP()*1000),
 ('nt_resumed','instance_resumed','实例续费恢复通知','实例已恢复','实例 {{instanceId}} 已恢复服务，请登录控制台查看。','["instanceId"]',UNIX_TIMESTAMP()*1000),
 ('nt_refund','refund_completed','退款完成通知','退款已完成','订单 {{orderId}} 的退款已完成，退款金额为 {{amount}} 元。','["orderId","amount"]',UNIX_TIMESTAMP()*1000),
 ('nt_ticket','ticket_replied','工单客服回复通知','工单有新回复','客服已回复工单 {{ticketId}}，请登录控制台查看详情。','["ticketId"]',UNIX_TIMESTAMP()*1000),
 ('nt_cancel','cancellation_updated','退订申请状态通知','退订申请状态已更新','实例 {{instanceId}} 的退订申请状态已更新为 {{status}}。','["instanceId","status"]',UNIX_TIMESTAMP()*1000);
CREATE TABLE IF NOT EXISTS notification_deliveries (
 id VARCHAR(40) PRIMARY KEY,
 event_key VARCHAR(96) NOT NULL,
 event_code VARCHAR(48) NOT NULL,
 recipient_uid VARCHAR(40) NOT NULL,
 recipient_email VARCHAR(190) NOT NULL DEFAULT '',
 channel VARCHAR(16) NOT NULL,
 subject VARCHAR(160) NOT NULL,
 body TEXT NOT NULL,
 status VARCHAR(24) NOT NULL,
 attempts INT NOT NULL DEFAULT 0,
 max_attempts INT NOT NULL DEFAULT 5,
 next_retry_at BIGINT,
 last_error VARCHAR(300) NOT NULL DEFAULT '',
 created BIGINT NOT NULL,
 sent_at BIGINT,
 updated BIGINT NOT NULL,
 UNIQUE KEY uniq_nd_key(event_key),
 INDEX idx_nd_status(status, next_retry_at),
 INDEX idx_nd_rec(recipient_uid, created)
) ENGINE=InnoDB;
