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
    let art = art();
    mime(c, "__SITE_NAME__ · 邮件通道测试", test_page(art.as_ref()).as_bytes(), art.as_ref())
}
fn test_page(art:Option<&Art>)->String {
    layout(&branding::current().name,"测试邮件已送达",&["这封邮件用于确认本站可以向此邮箱发送通知。收到即表示本次收件测试成功。".into(),"无需回复或进行任何操作。".into()],art)
}
fn encoded(out:&mut String,body:&[u8]) {
    // Base64 never starts a line with the SMTP end-of-data marker.
    for line in B64.encode(body).as_bytes().chunks(76) {
        out.push_str(std::str::from_utf8(line).unwrap());
        out.push_str("\r\n");
    }
}
fn mime(c:&Config,title:&str,body:&[u8],art:Option<&Art>)->String {
    let subject = B64.encode(title.replace("__SITE_NAME__",&branding::current().name));
    let sender = B64.encode(&c.sender_name);
    let date = chrono::Utc::now().to_rfc2822();
    let from = &c.username;
    let to = &c.test_recipient;
    let mid = id("M");
    let host = from.split_once('@').unwrap().1;
    let mut out = format!(
        "Date: {date}\r\nMessage-ID: <{mid}@{host}>\r\nFrom: =?UTF-8?B?{sender}?= <{from}>\r\nTo: <{to}>\r\nSubject: =?UTF-8?B?{subject}?=\r\nMIME-Version: 1.0\r\n"
    );
    const PAGE:&str="Content-Type: text/html; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n";
    if let Some(art)=art {
        let edge=format!("=_{mid}");
        out.push_str(&format!("Content-Type: multipart/related; type=\"text/html\"; boundary=\"{edge}\"\r\n\r\n--{edge}\r\n{PAGE}"));
        encoded(&mut out,body);
        out.push_str(&format!("--{edge}\r\nContent-Type: image/gif; name=\"logo.gif\"\r\nContent-Transfer-Encoding: base64\r\nContent-ID: <logo>\r\nContent-Disposition: inline; filename=\"logo.gif\"\r\n\r\n"));
        encoded(&mut out,&art.gif);
        out.push_str(&format!("--{edge}--\r\n"));
    } else {
        out.push_str(PAGE);
        encoded(&mut out,body);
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
    let (title,lines)=match code {
        Some(pin)=>("更换登录邮箱",vec![format!("验证码：{pin}"),"5 分钟内有效，请勿告诉他人。如非本人操作，请忽略此邮件。".into(),
            "Expires in 5 minutes. Never share this code.".into()]),
        None=>("登录邮箱已更改",vec!["如非本人操作，请立即联系在线客服。".into(),
            "Your sign-in address has changed. If this was not you, contact support immediately.".into()])
    };
    let art=art();
    let html=layout(&branding::current().name,title,&lines,art.as_ref());
    send_html(&c,&format!("__SITE_NAME__ · {title}"),&html,art.as_ref()).await
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
// A line holding one six-digit verification code is shown as a large, copyable code.
fn pin(line: &str) -> Option<&str> {
    if !line.contains("验证码") { return None; }
    let mut runs = line.split(|c: char| !c.is_ascii_digit()).filter(|r| r.len() == 6);
    runs.next().filter(|_| runs.next().is_none())
}
// Optional artwork produced by the site build: an animated GIF drawn at twice its
// display size and the solid colour behind it. Mail clients drop SVG, GIF plays everywhere.
struct Art { gif: Vec<u8>, width: u16, height: u16, color: String }
fn art_from(gif: Vec<u8>, color: &str) -> Option<Art> {
    let color = color.trim();
    if gif.len() > 400_000 || gif.len() < 13 || !gif.starts_with(b"GIF89a") { return None; }
    if color.len() != 7 || !color.starts_with('#') || !color[1..].bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let size = |i: usize| u16::from_le_bytes([gif[i], gif[i + 1]]) / 2;
    let (width, height) = (size(6), size(8));
    if !(40..=480).contains(&width) || !(16..=240).contains(&height) { return None; }
    Some(Art { width, height, color: color.to_owned(), gif })
}
fn art() -> Option<Art> {
    let dir = std::path::PathBuf::from(std::env::var("RUSTIDC_PUBLIC").unwrap_or("public".into())).join("brand");
    art_from(std::fs::read(dir.join("mail.gif")).ok()?, &std::fs::read_to_string(dir.join("mail.color")).ok()?)
}
// "名称：内容" lines read as a detail table.
fn detail(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.trim().split_once('：')?;
    let plain = |s: &str| !s.trim().is_empty() && !s.contains(['。', '，', '：']);
    (key.chars().count() <= 8 && value.chars().count() <= 60 && plain(key) && plain(value)).then_some((key.trim(), value.trim()))
}
// The reminder that somebody else may have acted is set apart from the message.
fn caution(line: &str) -> (&str, &str) {
    let at = line.find("如非本人操作").or_else(|| line.find("如果不是您本人")).unwrap_or(line.len());
    (line[..at].trim(), line[at..].trim())
}
// Tables and inline styles survive every major client. The style block only adds
// dark mode and small screens, so the message stays readable when it is stripped.
fn layout(brand: &str, heading: &str, lines: &[String], art: Option<&Art>) -> String {
    let brand = escape(brand);
    let site = escape(endpoints::site().unwrap_or_default());
    let host = site.split_once("://").map_or("", |x| x.1);
    let word = format!("<span style=\"font-size:26px;line-height:1.3;font-weight:800;letter-spacing:1px;color:#ffffff\">{brand}</span><br><span style=\"font-size:13px;line-height:1.7;color:#d5ebe5\">{host}</span>");
    let logo = match art {
        // Word on Windows would freeze the animation on its empty first frame.
        Some(a) => format!("<!--[if mso]>{word}<![endif]--><!--[if !mso]><!--><img src=\"cid:logo\" width=\"{}\" height=\"{}\" alt=\"{brand}\" style=\"display:block;margin:0 auto;border:0;color:#ffffff;font-size:24px;font-weight:700\"><!--<![endif]-->", a.width, a.height),
        None => word,
    };
    let (mut body, mut rows, mut notes) = (String::new(), String::new(), vec![]);
    let close = |body: &mut String, rows: &mut String| if !rows.is_empty() {
        *body += &format!("<table role=\"presentation\" class=\"soft\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" style=\"margin:4px 0 20px;padding:10px 18px;background:#f4f8f7;border-radius:12px;border-collapse:separate\">{}</table>", std::mem::take(rows));
    };
    let mut code = false;
    for line in lines.iter().filter(|l| !l.trim().is_empty()) {
        if let Some(pin) = pin(line) {
            close(&mut body, &mut rows);
            code = true;
            body += &format!("<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" style=\"margin:0 0 22px\"><tr><td class=\"code\" align=\"center\" style=\"padding:24px 10px 22px;background:#eaf6f2;border:1px solid #cfe8e0;border-radius:14px\"><div class=\"mute\" style=\"font-size:13px;line-height:1.6;color:#5c6d68\">您的验证码</div><div class=\"pin\" style=\"margin-top:4px;font:700 40px/1.3 Menlo,Consolas,'Courier New',monospace;letter-spacing:10px;padding-left:10px;color:#08765e\">{pin}</div></td></tr></table>");
        } else if let Some((key, value)) = detail(line) {
            rows += &format!("<tr><td class=\"mute\" valign=\"top\" style=\"padding:7px 16px 7px 0;font-size:14px;line-height:1.6;color:#71807c;white-space:nowrap\">{}</td><td class=\"ink\" align=\"right\" style=\"padding:7px 0;font-size:14px;line-height:1.6;font-weight:600;color:#17211f;word-break:break-word\">{}</td></tr>", escape(key), escape(value));
        } else {
            close(&mut body, &mut rows);
            let (text, note) = caution(line);
            if !text.is_empty() { body += &format!("<p class=\"text\" style=\"margin:0 0 14px;font-size:15px;line-height:1.85;color:#3b4946;word-break:break-word\">{}</p>", escape(text)); }
            if !note.is_empty() { notes.push(escape(note)); }
        }
    }
    close(&mut body, &mut rows);
    if !code && !site.is_empty() {
        body += &format!("<table role=\"presentation\" cellpadding=\"0\" cellspacing=\"0\" style=\"margin:26px 0 22px\"><tr><td bgcolor=\"#08765e\" style=\"background:#08765e;border-radius:10px\"><a href=\"{site}/console/\" style=\"display:inline-block;padding:13px 30px;font-size:15px;font-weight:600;line-height:1.4;color:#ffffff;text-decoration:none\">进入控制台</a></td></tr></table>");
    }
    for note in notes {
        body += &format!("<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" style=\"margin:0 0 10px\"><tr><td class=\"soft mute\" style=\"padding:13px 18px;background:#f4f8f7;border-radius:12px;font-size:13px;line-height:1.75;color:#5c6d68\">{note}</td></tr></table>");
    }
    let links = if site.is_empty() { String::new() } else {
        let link = |path: &str, name: &str| format!("<a class=\"link\" href=\"{site}{path}\" style=\"color:#08765e;text-decoration:none\">{name}</a>");
        format!("<p style=\"margin:0 0 8px;font-size:13px;line-height:1.8\">{}&nbsp;&nbsp;&nbsp;&nbsp;{}&nbsp;&nbsp;&nbsp;&nbsp;{}</p>", link("/", host), link("/console/#/tickets", "联系客服"), link("/console/#/help", "帮助中心"))
    };
    let preview = escape(&lines.iter().find(|l| !l.trim().is_empty()).map(|l| l.chars().take(90).collect::<String>()).unwrap_or_default());
    let color = art.map_or("#0b5f4e", |a| a.color.as_str());
    // One pass over the template, so text from a message is never expanded again.
    let mut parts = include_str!("mail.html").split("{{");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let Some((key, rest)) = part.split_once("}}") else { continue };
        out += match key { "heading" => "", "brand" => &brand, "color" => color, "logo" => &logo, "body" => &body, "links" => &links, "preview" => &preview, _ => "" };
        if key == "heading" { out += &escape(heading); }
        out += rest;
    }
    out
}

pub async fn send_notice_email(
    _s: &App, to_email: &str, subject: &str, heading: &str, lines: &[String],
) -> Result<bool> {
    let Some(mut c) = config() else { return Ok(false) };
    if !address(to_email) { return Err(bad("请输入有效邮箱")); }
    c.test_recipient = to_email.to_owned();
    let heading = heading.strip_prefix("__SITE_NAME__ · ").unwrap_or(heading);
    let art = art();
    send_html(&c, subject, &layout(&branding::current().name, heading, lines, art.as_ref()), art.as_ref()).await?;
    Ok(true)
}

async fn send_html(c: &Config, title: &str, html: &str, art: Option<&Art>) -> Result<()> {
    let mut io=timeout(Duration::from_secs(20),deliver(c,&mime(c,title,html.as_bytes(),art))).await.map_err(|_|smtp_error())??;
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
        assert_eq!(B64.decode(body.replace("\r\n", "")).unwrap(), test_page(None).into_bytes());
        let mut gif = b"GIF89a\xb8\x01\xa8\x00".to_vec(); gif.resize(300, 7);
        let art = art_from(gif.clone(), "#0b5f4e").unwrap();
        let mail = mime(&c, "t", b"<p>x</p>", Some(&art));
        let edge = mail.split("boundary=\"").nth(1).unwrap().split('"').next().unwrap();
        let parts: Vec<&str> = mail.split(&format!("--{edge}")).collect();
        assert!(parts.len() == 4 && parts[3] == "--\r\n.\r\n" && parts[2].contains("Content-ID: <logo>"));
        let data = |p: &str| B64.decode(p.split("\r\n\r\n").nth(1).unwrap().replace("\r\n", "")).unwrap();
        assert!(data(parts[1]) == b"<p>x</p>" && data(parts[2]) == gif);
    }

    #[test]
    fn notice_layout() {
        let html = layout("甲 & 乙", "重置<密码>{{body}}", &["验证码：913724".into(), "<script>10 分钟内有效。如非本人操作，请忽略。".into()], None);
        assert!(html.contains(">913724</div>") && !html.contains("进入控制台") && !html.contains("cid:logo"));
        assert!(html.contains("甲 &amp; 乙") && html.contains("重置&lt;密码&gt;{{body}}</h1>") && !html.contains("<script>"));
        assert!(html.contains("10 分钟内有效。</p>") && html.contains(">如非本人操作，请忽略。</td>"));
        let mut gif = b"GIF89a\xb8\x01\xa8\x00".to_vec(); gif.resize(64, 0);
        assert!(art_from(gif.clone(), "red").is_none() && art_from(b"<svg>".to_vec(), "#0b5f4e").is_none());
        let art = art_from(gif, "#0b5f4e\n").unwrap();
        let html = layout("甲", "订单已开通", &["订单：123456".into(), "已经开通。".into()], Some(&art));
        assert!(html.contains("进入控制台") && html.contains(">订单</td>") && html.contains("width=\"220\" height=\"84\"") && html.contains("已经开通。</p>"));
        // Writes sample messages for a visual check when a folder is given.
        if let Ok(dir) = std::env::var("MAIL_PREVIEW") {
            let art = std::fs::read(format!("{dir}/mail.gif")).ok().and_then(|gif| art_from(gif, "#0b5f4e"));
            for (name, title, lines) in [
                ("code", "重置登录密码", vec!["验证码：482913", "10 分钟内有效，请勿告诉他人。如非本人操作，请忽略此邮件。"]),
                ("notice", "云服务器已开通", vec!["您购买的云服务器已经开通，可以登录使用了。", "订单：R20270101A8", "配置：香港 2 核 4 GB", "到期时间：2027-02-01 22:10", "登录地址和密码请在控制台查看。如非本人操作，请立即联系在线客服。"]),
            ] {
                let lines: Vec<String> = lines.into_iter().map(String::from).collect();
                std::fs::write(format!("{dir}/{name}.html"), layout("RustIDC", title, &lines, art.as_ref())).unwrap();
            }
        }
        assert_eq!(detail("说明：请登录，查看详情。"), None);
        assert_eq!(pin("您的 6 位数字验证码为 012345"), Some("012345"));
        assert_eq!(pin("验证码 1234567"), None);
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
