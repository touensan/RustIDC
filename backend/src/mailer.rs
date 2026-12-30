use super::*;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};
use tokio_rustls::{rustls::{self, pki_types::ServerName, ClientConfig, RootCertStore}, TlsConnector};

const SLOT: &str = "mail-test";
const INTERVAL: i64 = 60_000;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    enabled: bool,
    smtp_host: String,
    smtp_port: u16,
    #[serde(default)]
    use_relay: bool,
    username: String,
    password: String,
    sender_name: String,
    ssl_enabled: bool,
    tls_enabled: bool,
    test_recipient: String,
}

fn domain(s: &str) -> bool {
    s.len() <= 253 && s.contains('.') && s.split('.').all(|part| {
        (1..=63).contains(&part.len()) && !part.starts_with('-') && !part.ends_with('-')
            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

pub(super) fn address(s: &str) -> bool {
    s.len() <= 254 && s.split_once('@').is_some_and(|(local, host)| {
        (1..=64).contains(&local.len()) && !local.starts_with('.') && !local.ends_with('.')
            && !local.contains("..") && local.bytes().all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
            && domain(host)
    })
}

impl Config {
    fn valid(&self) -> bool {
        self.enabled && self.smtp_port == 465 && self.ssl_enabled && !self.tls_enabled
            && domain(&self.smtp_host) && address(&self.username) && address(&self.test_recipient)
            && !self.sender_name.trim().is_empty() && self.sender_name.len() <= 45
            && !self.sender_name.chars().any(char::is_control)
            && (1..=360).contains(&self.password.len()) && !self.password.chars().any(char::is_control)
    }
}

fn config() -> Option<Config> {
    serde_json::from_str::<Config>(&secret("smtp.json")?).ok().filter(Config::valid)
}

fn masked(s: &str) -> String {
    let (user, host) = s.split_once('@').unwrap_or_default();
    format!("{}***@{}***", user.chars().next().unwrap_or('*'), host.chars().next().unwrap_or('*'))
}

fn message(c: &Config) -> String {
    mime(c, "__SITE_NAME__ · 邮件通道测试",include_str!("mail.html").replace("__SITE_NAME__",&branding::current().name).as_bytes())
}
fn mime(c:&Config,title:&str,body:&[u8])->String {
    let subject = B64.encode(title.replace("__SITE_NAME__",&branding::current().name));
    let sender = B64.encode(&c.sender_name);
    let date = chrono::Utc::now().to_rfc2822();
    let from = &c.username;
    let to = &c.test_recipient;
    let mid = id("M");
    let host = from.split_once('@').unwrap().1;
    let mut out = format!(
        "Date: {date}\r\nMessage-ID: <{mid}@{host}>\r\nFrom: =?UTF-8?B?{sender}?= <{from}>\r\nTo: <{to}>\r\nSubject: =?UTF-8?B?{subject}?=\r\nMIME-Version: 1.0\r\nContent-Type: text/html; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n"
    );
    // Base64 never starts a line with the SMTP end-of-data marker.
    for line in B64.encode(body).as_bytes().chunks(76) {
        out.push_str(std::str::from_utf8(line).unwrap());
        out.push_str("\r\n");
    }
    out.push_str(".\r\n");
    out
}

fn smtp_error() -> anyhow::Error {
    fail(502, "MAIL_FAILED", "未确认邮件服务器接收，请核对收件箱和通道配置")
}

// Never include a server reply, AUTH payload, or transport error in diagnostics.
async fn reply<R: AsyncBufRead + Unpin>(reader: &mut R, expected: &[u16]) -> Result<()> {
    let mut code = None;
    let mut line = Vec::new();
    for _ in 0..32 {
        line.clear();
        (&mut *reader).take(512).read_until(b'\n', &mut line).await.map_err(|_| smtp_error())?;
        let body = line.strip_suffix(b"\r\n").ok_or_else(smtp_error)?;
        if body.len() < 3 || !body[..3].iter().all(u8::is_ascii_digit) || body.contains(&b'\r') {
            return Err(smtp_error());
        }
        let status = body[..3].iter().fold(0u16, |n, b| n * 10 + (b - b'0') as u16);
        if !expected.contains(&status) || *code.get_or_insert(status) != status {
            return Err(smtp_error());
        }
        match body.get(3) {
            Some(b'-') => continue,
            Some(b' ') | None => return Ok(()),
            _ => return Err(smtp_error()),
        }
    }
    Err(smtp_error())
}

async fn command<S: AsyncBufRead + AsyncWrite + Unpin>(io: &mut S, cmd: &str, codes: &[u16]) -> Result<()> {
    io.write_all(cmd.as_bytes()).await.map_err(|_| smtp_error())?;
    io.flush().await.map_err(|_| smtp_error())?;
    reply(io, codes).await
}

trait Transport: tokio::io::AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: tokio::io::AsyncRead + AsyncWrite + Unpin + Send> Transport for T {}
type SmtpStream = BufReader<tokio_rustls::client::TlsStream<Box<dyn Transport>>>;

async fn deliver(c: &Config, payload:&str) -> Result<SmtpStream> {
    let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    #[expect(deprecated, reason = "The locked SMTP stack enables only ring, which lacks post-quantum key exchange")]
    let provider = rustls::crypto::ring::default_provider();
    let tls = ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions().map_err(|_| smtp_error())?
        .with_root_certificates(roots).with_no_client_auth();
    let name = ServerName::try_from(c.smtp_host.clone()).map_err(|_| smtp_error())?;
    // A configured relay carries TLS bytes only. Do not retry on a different exit.
    let tcp: Box<dyn Transport> = if c.use_relay {
        Box::new(tokio::net::UnixStream::connect(config_root().join("smtp.sock"))
            .await.map_err(|_| smtp_error())?)
    } else {
        Box::new(TcpStream::connect((c.smtp_host.as_str(), c.smtp_port))
            .await.map_err(|_| smtp_error())?)
    };
    let stream = TlsConnector::from(Arc::new(tls)).connect(name, tcp).await.map_err(|_| smtp_error())?;
    let mut io = BufReader::new(stream);
    reply(&mut io, &[220]).await?;
    let site = reqwest::Url::parse(endpoints::site()?)?;
    let host = site.host_str().ok_or_else(smtp_error)?;
    command(&mut io, &format!("EHLO {host}\r\n"), &[250]).await?;
    command(&mut io, "AUTH LOGIN\r\n", &[334]).await?;
    command(&mut io, &format!("{}\r\n", B64.encode(&c.username)), &[334]).await?;
    command(&mut io, &format!("{}\r\n", B64.encode(&c.password)), &[235]).await?;
    command(&mut io, &format!("MAIL FROM:<{}>\r\n", c.username), &[250]).await?;
    command(&mut io, &format!("RCPT TO:<{}>\r\n", c.test_recipient), &[250, 251]).await?;
    command(&mut io, "DATA\r\n", &[354]).await?;
    command(&mut io, payload, &[250]).await?;
    Ok(io)
}

pub(super) async fn account_mail(to:&str,code:Option<&str>)->Result<()> {
    if !address(to) {return Err(bad("请输入有效邮箱"));}
    let mut c = config().ok_or_else(|| fail(503, "MAIL_DISABLED", "邮件通道未启用或配置无效"))?;
    c.test_recipient=to.to_owned();
    let (title,html)=match code {
        Some(pin)=>("__SITE_NAME__ · 验证新邮箱",format!("<h2>__SITE_NAME__ · 更换登录邮箱</h2><p>验证码 / Verification code</p><h1>{pin}</h1><p>5 分钟内有效，请勿告诉他人。如非本人操作，请忽略此邮件。</p><p>Expires in 5 minutes. Never share this code.</p>")),
        None=>("__SITE_NAME__ · 登录邮箱已更改",String::from("<h2>__SITE_NAME__ · 登录邮箱已更改</h2><p>如非本人操作，请立即联系__SITE_NAME__客服。</p><p>Your sign-in address has changed. If this was not you, contact support immediately.</p>"))
    };
    send_html(&c, title, &html.replace("__SITE_NAME__", &branding::current().name)).await
}

pub async fn send_notice_email(
    _s: &App, to_email: &str, subject: &str, heading: &str, lines: &[String],
) -> Result<bool> {
    let Some(mut c) = config() else { return Ok(false) };
    if !address(to_email) { return Err(bad("请输入有效邮箱")); }
    c.test_recipient = to_email.to_owned();
    fn escape(text: &str) -> String {
        text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    }
    let mut html = format!("<h2>{}</h2>", escape(heading));
    for line in lines {
        html.push_str(&format!("<p>{}</p>", escape(line)));
    }
    send_html(&c, subject, &html).await?;
    Ok(true)
}

async fn send_html(c: &Config, title: &str, html: &str) -> Result<()> {
    let mut io=timeout(Duration::from_secs(20),deliver(c,&mime(c,title,html.as_bytes()))).await.map_err(|_|smtp_error())??;
    let _=timeout(Duration::from_secs(1),command(&mut io,"QUIT\r\n",&[221])).await;
    Ok(())
}

pub async fn summary(s: &App) -> Result<V> {
    let c = config();
    let last = setting(&s.db, SLOT).await?;
    let at = num(&last, "at");
    let remaining = (at + INTERVAL - now()).clamp(0, INTERVAL);
    let status = match st(&last, "status") {
        "accepted" => "邮件服务器已接收",
        "pending" if remaining > 0 => "发送中",
        "pending" | "unknown" => "未确认接收",
        _ => "尚未测试",
    };
    Ok(json!({
        "enabled": c.is_some(), "method": "SMTP · 隐式 TLS / 465",
        "sender": c.as_ref().map(|x| masked(&x.username)),
        "recipient": c.as_ref().map(|x| masked(&x.test_recipient)),
        "lastAt": at, "status": status, "retryAfter": (remaining + 999) / 1000
    }))
}

async fn send(db: &Pool, actor: &str, key: &str) -> Result<V> {
    let c = config().ok_or_else(|| fail(503, "MAIL_DISABLED", "邮件通道未启用或配置无效"))?;
    let request = format!("M{}", &hash(format!("mail-test:{actor}:{key}"))[..32]);
    let mut t = db.begin().await?;
    // Serialize API and CLI callers, committing the reservation before any network I/O.
    q("INSERT INTO config_store(item,body,updated) VALUES(?,'{}',0) ON DUPLICATE KEY UPDATE item=item")
        .bind(SLOT).execute(&mut *t).await?;
    let prev: i64 = scalar("SELECT updated FROM config_store WHERE item=? FOR UPDATE")
        .bind(SLOT).fetch_one(&mut *t).await?;
    let at = now();
    if at - prev < INTERVAL {
        return Err(fail(429, "MAIL_RATE", "每分钟仅可测试一次，请稍后再试"));
    }
    let inserted = q("INSERT INTO audit_events VALUES(?,?,?,?,?,?)")
        .bind(&request).bind(actor).bind("邮件测试").bind(SLOT).bind("已提交测试").bind(at)
        .execute(&mut *t).await;
    if matches!(&inserted, Err(sqlx::Error::Database(e)) if e.is_unique_violation()) {
        return Err(fail(409, "MAIL_DUPLICATE", "该测试请求已提交，请刷新查看状态"));
    }
    inserted?;
    save(&mut t, SLOT, &json!({"at":at,"status":"pending","request":request})).await?;
    t.commit().await?;

    // Keep QUIT outside the delivery deadline. Acceptance is final after DATA's 250.
    let result = match timeout(Duration::from_secs(20), deliver(&c,&message(&c))).await {
        Ok(Ok(mut io)) => {
            let _ = timeout(Duration::from_secs(1), command(&mut io, "QUIT\r\n", &[221])).await;
            Ok(())
        }
        _ => Err(smtp_error()),
    };
    let (status, detail) = if result.is_ok() {
        ("accepted", "邮件服务器已接收")
    } else {
        ("unknown", "未确认接收")
    };
    let mut t = db.begin().await?;
    let raw: String = scalar("SELECT body FROM config_store WHERE item=? FOR UPDATE")
        .bind(SLOT).fetch_one(&mut *t).await?;
    if st(&parse(raw)?, "request") == request {
        q("UPDATE config_store SET body=? WHERE item=?")
            .bind(json!({"at":at,"status":status}).to_string()).bind(SLOT).execute(&mut *t).await?;
    }
    audit(&mut t, actor, "邮件测试结果", SLOT, detail).await?;
    t.commit().await?;
    result?;
    Ok(json!({"message":"邮件服务器已接收，请检查测试邮箱"}))
}

fn confirmation(v: &V) -> bool {
    v.as_object().is_some_and(|obj| obj.len() == 1) && !st(v, "password").is_empty()
}

// dispatch checks the admin role and validates the idempotency key before routing here.
pub async fn test(s: &App, uid: &str, v: &V, key: &str) -> Result<V> {
    if !confirmation(v) {
        return Err(bad("仅需提供管理员密码"));
    }
    auth::confirm_owner(s, uid, v).await?;
    send(&s.db, uid, key).await
}

pub async fn cli(db: &Pool) -> Result<()> {
    let output = send(db, "cli", &id("T")).await.map_err(|e| {
        if e.is::<Fault>() { e } else { anyhow::anyhow!("邮件测试结果无法确认，请检查审计记录") }
    })?;
    println!("{}", st(&output, "message"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Config {
        serde_json::from_value(json!({
            "enabled":true, "smtpHost":"smtp.example.org", "smtpPort":465,
            "username":"sender@example.org", "password":"fake-only", "senderName":"RustIDC",
            "sslEnabled":true, "tlsEnabled":false, "testRecipient":"test@example.org"
        })).unwrap()
    }

    #[test]
    fn fixed_envelope_and_tls() {
        let mut c = fixture();
        assert!(c.valid());
        assert_eq!(masked(&c.test_recipient), "t***@e***");
        for bad in ["a@b.org\r\nBcc:x@y.org", "a@b.org>,<c@d.org", "x..y@a.org", "a@b.org "] {
            assert!(!address(bad));
        }
        c.smtp_port = 587;
        assert!(!c.valid());
        c.smtp_port = 465;
        c.tls_enabled = true;
        assert!(!c.valid());
        c.tls_enabled = false;
        c.sender_name.push('\n');
        assert!(!c.valid());
        assert!(confirmation(&json!({"password":"x"})));
        assert!(!confirmation(&json!({"password":"x","to":"x@y.org"})));
        assert!(!confirmation(&json!({"password":"x","html":"hello"})));
    }

    #[test]
    fn mime_body_is_only_the_template() {
        let c = fixture();
        let data = message(&c);
        assert!(!data.contains(&c.password));
        let (_, body) = data.split_once("\r\n\r\n").unwrap();
        let body = body.strip_suffix("\r\n.\r\n").unwrap();
        assert!(body.lines().all(|l| l.len() <= 76 && !l.starts_with('.')));
        assert_eq!(B64.decode(body.replace("\r\n", "")).unwrap().as_slice(), include_str!("mail.html").replace("__SITE_NAME__",&branding::current().name).as_bytes());
    }

    #[tokio::test]
    async fn bounded_replies() {
        let mut reader = &b"250-example\r\n250 AUTH LOGIN\r\n334\r\n"[..];
        reply(&mut reader, &[250]).await.unwrap();
        reply(&mut reader, &[334]).await.unwrap();
        for input in ["250-a\r\n251 b\r\n", "250-a\r\n", "250 x\n", "250!bad\r\n", "535 sensitive\r\n"] {
            let err = reply(&mut input.as_bytes(), &[250, 251]).await.unwrap_err();
            assert_eq!(err.to_string(), "MAIL_FAILED");
        }
        for input in [format!("250 {}\r\n", "a".repeat(507)), "250-a\r\n".repeat(32) + "250 ok\r\n"] {
            assert!(reply(&mut input.as_bytes(), &[250]).await.is_err());
        }
    }
}

#[cfg(test)]
pub(super) static TEST_MAIL: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String,String>>> =
    std::sync::LazyLock::new(Default::default);

pub(super) async fn auth_code(s: &App, mail: &str, code: &str, register: bool) -> Result<()> {
    #[cfg(test)]
    if cfg!(test) {
        if mail == "fail@example.test" { return Err(smtp_error()); }
        TEST_MAIL.lock().unwrap().insert(mail.to_owned(), code.to_owned());
        return Ok(());
    }
    let title = if register { "注册邮箱验证码" } else { "登录邮箱验证码" };
    if !send_notice_email(s, mail, &format!("__SITE_NAME__ · {title}"), title, &[
        format!("您的 6 位数字验证码为 {code}"),
        "10 分钟内有效，请勿将验证码告诉任何人。如非本人操作，请忽略此邮件。".into(),
    ]).await? {
        return Err(fail(503,"MAIL_DISABLED","邮件通道未启用或配置无效"));
    }
    Ok(())
}

pub(super) async fn developer_code(s: &App, mail: &str, code: &str) -> Result<()> {
    #[cfg(test)]
    if cfg!(test) {
        if mail == "fail@example.test" { return Err(smtp_error()); }
        TEST_MAIL.lock().unwrap().insert(mail.to_owned(), code.to_owned());
        return Ok(());
    }
    if !send_notice_email(s, mail, "__SITE_NAME__ · 查看 API 密钥", "查看 API 密钥", &[
        format!("您的 6 位数字验证码为 {code}"),
        "仅用于本次查看 API 密钥，5 分钟内有效。请勿告诉他人。如非本人操作，请检查账户安全。".into(),
    ]).await? {
        return Err(fail(503,"MAIL_DISABLED","邮件通道未启用或配置无效"));
    }
    Ok(())
}
