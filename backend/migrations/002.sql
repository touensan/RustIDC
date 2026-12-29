CREATE TABLE IF NOT EXISTS service_cases (
 id VARCHAR(40) PRIMARY KEY, uid VARCHAR(40) NOT NULL, subject VARCHAR(100) NOT NULL,
 department VARCHAR(36) NOT NULL, urgency VARCHAR(12) NOT NULL, related_id VARCHAR(40) NOT NULL,
 assignee VARCHAR(40) NOT NULL DEFAULT '', state VARCHAR(20) NOT NULL, revision BIGINT NOT NULL,
 created BIGINT NOT NULL, updated BIGINT NOT NULL, answered BIGINT NOT NULL DEFAULT 0,
 KEY(uid,updated), KEY(state,updated), KEY(related_id)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS case_messages (
 seq BIGINT AUTO_INCREMENT PRIMARY KEY, case_id VARCHAR(40) NOT NULL, source VARCHAR(12) NOT NULL,
 message TEXT NOT NULL, created BIGINT NOT NULL, KEY(case_id,seq),
 FOREIGN KEY (case_id) REFERENCES service_cases(id)
) ENGINE=InnoDB;
CREATE TABLE IF NOT EXISTS service_content (
 id VARCHAR(40) PRIMARY KEY, kind VARCHAR(16) NOT NULL, title VARCHAR(100) NOT NULL, category VARCHAR(36) NOT NULL,
 content TEXT NOT NULL, state VARCHAR(16) NOT NULL, revision BIGINT NOT NULL, updated BIGINT NOT NULL,
 KEY(kind,state,updated)
) ENGINE=InnoDB;
INSERT IGNORE INTO service_content VALUES
 ('K1001','knowledge','如何查看云服务器的到期时间？','云服务器','进入「服务器 → 云服务器」，选择即将到期筛选项。点开实例即可查看到期日。支持续费的实例会显示续费入口，提交前请核对周期和金额。','发布',1,UNIX_TIMESTAMP()*1000),
 ('K1002','knowledge','如何核对订单和余额变动？','订单与财务','在「我的订单」打开订单详情，核对配置、冻结及已核销金额。进入「我的钱包」查看对应流水。若订单长时间处于核对中，请关联原订单提交工单，避免重复购买。','发布',1,UNIX_TIMESTAMP()*1000),
 ('K1003','knowledge','提交技术工单需要提供什么信息？','服务支持','请关联出现问题的实例，说明故障开始时间、影响范围、复现步骤和已尝试的处理方法。请勿发送密码、密钥、验证码或完整支付凭证。','发布',1,UNIX_TIMESTAMP()*1000),
 ('R1001','quick','收集网络故障信息','技术支持','您好，我们已收到反馈。请补充故障出现的时间、访问地区、网络运营商和影响范围，以便技术人员核查。请勿发送登录凭据。','发布',1,UNIX_TIMESTAMP()*1000),
 ('R1002','quick','订单核对中','订单与财务','您好，我们正在核对这笔订单的处理进度。请先保留原订单，避免重复提交。核对完成后会在这里回复您。','发布',1,UNIX_TIMESTAMP()*1000);
