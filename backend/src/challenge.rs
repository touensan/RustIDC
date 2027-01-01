// Short-lived, single-use challenges. Only raster pixels reach the browser.
use super::*;
use base64::{engine::general_purpose::STANDARD,Engine};
use rand::Rng;
use serde::{Serialize,Deserialize};

#[derive(Serialize,Deserialize)]
struct Puzzle {session:String, purpose:String, expires:i64, policy:V, answer:Answer}
#[derive(Clone,Serialize,Deserialize)]
enum Answer {Text(String),Position(i32),Solved}
#[derive(Serialize,Deserialize)]
struct Code {from:String,to:String,digest:String,expires:i64,left:u8}
mod art;
const SLOT:&str="auth.challenge";
fn settings(value:&V)->Result<V>{
    let kind=st(value,"kind");
    let length=num(value,"length");
    let mail=num(value,"mailDigits");
    if !matches!(kind,"digits"|"letters"|"mixed"|"slider")||!(4..=8).contains(&length)||!(6..=8).contains(&mail){
        return Err(bad("验证码设置无效"));
    }
    Ok(json!({"kind":kind,"length":length,"mailDigits":mail}))
}
pub async fn policy(db:&Pool)->Result<V>{
    let value=setting(db,SLOT).await?;
    if value.is_null(){Ok(json!({"kind":"digits","length":4,"mailDigits":6}))}else{settings(&value)}
}
pub async fn configure(db:&Pool,uid:&str,v:&V)->Result<V>{
    let p=settings(v)?;
    let mut t=db.begin().await?;
    save(&mut t,SLOT,&p).await?;
    audit(&mut t,uid,"修改验证码设置",SLOT,&p.to_string()).await?;
    t.commit().await?;
    Ok(p)
}
fn invalid()->anyhow::Error {bad("验证失败或已过期，请重新验证")}

// Anonymous visitors have no session yet. Bind each puzzle to a separate
// short-lived browser cookie, never to the shared hash of an absent session.
const LOGIN_COOKIE: &str = if cfg!(feature="lab") {
    "rustidc_challenge"
} else {
    "__Host-rustidc_challenge"
};
fn browser(h: &HeaderMap) -> Option<&str> {
    auth::cookie(h, LOGIN_COOKIE)
        .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn binding(raw: &str) -> String {
    format!("guest:{}", hash(raw))
}
fn login_binding(h: &HeaderMap) -> Result<String> {
    browser(h).map(binding).ok_or_else(invalid)
}
pub async fn issue_login(db: &Pool, h: &HeaderMap, v: &V) -> Result<Response> {
    auth::throttle(format!("login-image:{}",header_value(h,"x-real-ip")),30)?;
    let purpose = st(v, "purpose");
    if !matches!(purpose, "reset" | "auth/login" | "auth/register" | "auth/register-code" | "auth/login-code" | "auth/qq/login" | "auth/qq/register") {
        return Err(bad("验证码用途无效"));
    }
    let raw = browser(h).map(str::to_owned).unwrap_or_else(|| id(""));
    let session = binding(&raw);
    let config = policy(db).await?;
    let previous = st(v, "replace");
    if !previous.is_empty() {
        let _ = take(&session, previous);
    }
    let mut res = Json(make(session, purpose, &config)?).into_response();
    let secure = if cfg!(feature="lab") { "" } else { "; Secure" };
    res.headers_mut().append(header::SET_COOKIE,
        format!("{LOGIN_COOKIE}={raw}; Max-Age=600; HttpOnly; SameSite=Strict; Path=/{secure}").parse()?);
    Ok(res)
}
pub fn verify_login(h: &HeaderMap, v: &V) -> Result<Response> {
    auth::throttle(format!("login-slide:{}",header_value(h,"x-real-ip")),30)?;
    Ok(Json(solve(&login_binding(h)?, v, true)?).into_response())
}
pub async fn check_login(db: &Pool, h: &HeaderMap, v: &V, path: &str) -> Result<()> {
    let session = login_binding(h)?;
    let proof = consume_proof(&session, v, path)?;
    if proof.policy != policy(db).await? { return Err(invalid()); }
    Ok(())
}

pub async fn issue(db:&Pool,uid:&str,h:&HeaderMap,v:&V,admin:bool)->Result<V>{
    auth::throttle(format!("challenge:{uid}"),20)?;
    let purpose=st(v,"purpose");
    let p=match purpose{
        "preview" if admin=>settings(&v["draft"])?,
        "test" if admin=>policy(db).await?,
        "email"=>policy(db).await?,
        _=>return Err(missing())
    };
    make(auth::token(h),purpose,&p)
}

fn make(session:String,purpose:&str,p:&V)->Result<V>{
    let kind=st(p,"kind");
    let length=num(p,"length") as usize;
    let (answer,mut out)=match kind{
        "slider"=>art::slider(),
        _=>art::letters(kind,length)
    };
    let token=id("");
    store(&token,Puzzle{session,purpose:purpose.into(),answer,policy:p.clone(),expires:now()+120_000})?;
    out["id"]=json!(token);
    out["kind"]=json!(kind);
    out["length"]=json!(length);
    Ok(out)
}

fn matches_answer(proof:&Puzzle,value:&str)->bool{
    match &proof.answer{
        Answer::Text(expected)=>expected.eq_ignore_ascii_case(value.trim()),
        Answer::Position(x)=>value.parse::<i32>().is_ok_and(|n|x.abs_diff(n)<=10),
        Answer::Solved=>value.is_empty()
    }
}
fn store(token:&str, proof:Puzzle)->Result<()> {
    transient::edit::<Puzzle,_>("puzzles",token,|map| {
        map.retain(|_,p|p.expires>now());
        if map.len()>=32{return Err(upstream());}
        map.insert(token.into(),proof);
        Ok(())
    })?
}
fn take(session:&str,id:&str)->Result<Puzzle>{
    if id.len()!=32 {return Err(invalid());}
    transient::edit::<Puzzle,_>("puzzles",id,|map| {
        let proof=map.get(id).ok_or_else(invalid)?;
        if proof.session!=session{return Err(invalid())}
        map.remove(id).filter(|p|p.expires>now()).ok_or_else(invalid)
    })?
}
pub fn verify(h:&HeaderMap,v:&V)->Result<V>{
    solve(&auth::token(h),v,false)
}
fn solve(session:&str,v:&V,slider_only:bool)->Result<V>{
    let mut proof=take(session,st(v,"id"))?;
    if slider_only && !matches!(proof.answer,Answer::Position(_)){return Err(invalid());}
    if matches!(proof.answer,Answer::Solved)||!matches_answer(&proof,st(v,"answer")){return Err(invalid());}
    let ticket=id("");
    proof.answer=Answer::Solved;
    proof.expires=proof.expires.min(now()+90_000);
    store(&ticket,proof)?;
    Ok(json!({"id":ticket}))
}
fn consume_proof(session:&str,v:&V,purpose:&str)->Result<Puzzle> {
    let c=&v["challenge"];
    let proof=take(session,st(c,"id"))?;
    if proof.purpose!=purpose || matches!(proof.answer,Answer::Position(_)) ||
        !matches_answer(&proof,st(c,"answer")){return Err(invalid());}
    Ok(proof)
}
fn validate(h:&HeaderMap,v:&V,purpose:&str,policy:&V)->Result<()> {
    let proof=consume_proof(&auth::token(h),v,purpose)?;
    if &proof.policy!=policy{return Err(invalid());}
    Ok(())
}
pub async fn check(db:&Pool,h:&HeaderMap,v:&V,purpose:&str)->Result<V>{
    let p=policy(db).await?;
    if purpose == "reset" {
        check_login(db, h, v, "reset").await?;
    } else {
        validate(h,v,purpose,&p)?;
    }
    Ok(p)
}

pub async fn send_code(s:&App,uid:&str,h:&HeaderMap,v:&V)->Result<V>{
    let config=check(&s.db,h,v,"email").await?;
    let to=auth::email(v)?;
    auth::confirm_owner(s,uid,v).await?;
    let from:String=scalar("SELECT email FROM users WHERE id=?").bind(uid).fetch_one(&s.db).await?;
    if from==to{return Err(bad("请输入新的邮箱地址"));}
    auth::throttle(format!("change:{uid}"),1)?;
    auth::throttle(format!("target:{}",hash(&to)),2)?;
    auth::throttle(format!("mail-ip:{}",header_value(h,"x-real-ip")),8)?;
    let digits=num(&config,"mailDigits") as usize;
    let pin=format!("{:0digits$}",rand::thread_rng().gen_range(0..10u32.pow(digits as u32)));
    let token=auth::token(h);
    mailer::account_mail(&to,Some(&pin)).await?;
    save_code(&token,Code{from,to,digest:hash(pin),left:5,expires:now()+300_000})?;
    Ok(json!({"ok":true,"mailDigits":digits}))
}

fn save_code(session:&str,code:Code)->Result<()> {
    transient::edit::<Code,_>("email",session,|map| {
        map.retain(|_,c|c.expires>now());
        map.insert(session.into(),code);
    })
}
fn consume(session:&str,to:&str,pin:&str)->Result<String>{
    transient::edit::<Code,_>("email",session,|map| {
        let code=map.get_mut(session).ok_or_else(invalid)?;
        code.left-=1;
        let valid=code.expires>now() && code.to==to && code.digest==hash(pin);
        if valid||code.left==0 {let c=map.remove(session).unwrap();if valid{return Ok(c.from);}}
        Err(invalid())
    })?
}

#[cfg(test)]
fn fixture_answer(key:&str)->Answer {
    transient::edit::<Puzzle,_>("puzzles",key,|m|m[key].answer.clone()).unwrap()
}

pub async fn change_email(s:&App,uid:&str,h:&HeaderMap,v:&V)->Result<V>{
    let to=auth::email(v)?;
    let session=auth::token(h);
    let from=consume(&session,&to,st(v,"code").trim())?;
    let mut t=s.db.begin().await?;
    let result=q("UPDATE users SET email=? WHERE id=? AND email=?")
        .bind(&to).bind(uid).bind(&from).execute(&mut *t).await?;
    if result.rows_affected()!=1{return Err(conflict());}
    avatars::sync_email_in_tx(&mut t, uid, &to).await?;
    let at = now();
    q("INSERT INTO user_security(uid,email_verified_at,password_changed_at,updated) VALUES(?,?,NULL,?)
       ON DUPLICATE KEY UPDATE email_verified_at=VALUES(email_verified_at),updated=VALUES(updated)")
        .bind(uid).bind(at).bind(at).execute(&mut *t).await?;
    auth::invalidate_codes(&mut t, uid).await?;
    q("UPDATE customer_profiles SET contact_email=?,revision=revision+1 WHERE uid=?").bind(&to).bind(uid).execute(&mut *t).await?;
    q("DELETE FROM sessions WHERE uid=? AND token<>?").bind(uid).bind(&session).execute(&mut *t).await?;
    audit(&mut t,uid,"更换登录邮箱",uid,"其他会话已注销").await?;
    t.commit().await?;
    spawn_mail(async move {let _=mailer::account_mail(&from,None).await;});
    Ok(json!({"ok":true}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn login_codes_are_bound_to_a_browser_and_one_operation() {
        let mut h = HeaderMap::new();
        assert!(login_binding(&h).is_err());
        h.append(header::COOKIE, "unrelated=1".parse().unwrap());
        h.append(header::COOKIE, format!("{LOGIN_COOKIE}={}", id("")).parse().unwrap());
        let session = login_binding(&h).unwrap();
        let issue = |purpose: &str, kind: &str| {
            let config = json!({"kind":kind,"length":4,"mailDigits":6});
            let image = make(session.clone(), purpose, &config).unwrap();
            assert!(image.get("answer").is_none());
            let key = st(&image, "id");
            let answer = match &fixture_answer(key) {
                Answer::Text(text) => text.clone(),
                Answer::Position(x) => x.to_string(),
                Answer::Solved => panic!(),
            };
            json!({"challenge":{"id":key,"answer":answer}})
        };
        let login = "auth/login";
        assert!(consume_proof(&session, &json!({}), login).is_err());
        for path in ["reset", login, "auth/register", "auth/register-code", "auth/login-code", "auth/qq/login", "auth/qq/register"] {
            let req = issue(path, "digits");
            assert!(consume_proof(&binding(&id("")), &req, path).is_err());
            assert!(consume_proof(&auth::token(&h), &req, path).is_err());
            consume_proof(&session, &req, path).unwrap();
            assert!(consume_proof(&session, &req, path).is_err());
        }
        let req = issue(login, "mixed");
        assert!(consume_proof(&session, &req, "auth/register").is_err());
        assert!(consume_proof(&session, &req, login).is_err());
        let req = issue(login, "digits");
        let mut wrong = req.clone();
        wrong["challenge"]["answer"] = json!("!");
        assert!(consume_proof(&session, &wrong, login).is_err());
        assert!(consume_proof(&session, &req, login).is_err());
        let req = issue(login, "letters");
        let key = st(&req["challenge"], "id");
        transient::edit::<Puzzle,_>("puzzles",key,|m|m.get_mut(key).unwrap().expires=now()-1).unwrap();
        assert!(consume_proof(&session, &req, login).is_err());
        // The intermediate endpoint may redeem sliders only.
        assert!(solve(&session, &issue(login, "digits")["challenge"], true).is_err());
        assert!(consume_proof(&session, &issue(login, "slider"), login).is_err());
        let req = issue(login, "slider");
        let ticket = solve(&session, &req["challenge"], true).unwrap();
        let submitted = json!({"challenge":ticket});
        consume_proof(&session, &submitted, login).unwrap();
        assert!(consume_proof(&session, &submitted, login).is_err());
    }

    #[test]
    fn proofs_expire_and_cannot_cross_sessions_or_replay(){
        let h=HeaderMap::new();
        for kind in ["slider","letters","digits","mixed"]{
            let cfg=settings(&json!({"kind":kind,"length":7,"mailDigits":6})).unwrap();
            let p=make(auth::token(&h),"email",&cfg).unwrap();
            let key=st(&p,"id");
            let answer=match &fixture_answer(key) {
                Answer::Text(s)=>{assert_eq!(s.len(),7);s.clone()},Answer::Position(x)=>x.to_string(),Answer::Solved=>panic!()
            };
            let req=json!({"id":key,"answer":answer});
            let token=verify(&h,&req).unwrap();
            assert!(verify(&h,&req).is_err());
            let v=json!({"challenge":token});
            validate(&h,&v,"email",&cfg).unwrap();
            assert!(validate(&h,&v,"email",&cfg).is_err());
        }
        let cfg=json!({"kind":"digits","length":4,"mailDigits":6});
        for (purpose,correct) in [("email",true),("preview",false)]{
            let p=make(auth::token(&h),purpose,&cfg).unwrap();
            let key=st(&p,"id");
            let answer=match &fixture_answer(key) {Answer::Text(a)=>a.clone(),_=>panic!()};
            assert_eq!(validate(&h,&json!({"challenge":{"id":key,"answer":answer}}),"email",&cfg).is_ok(),correct);
        }
        assert!(settings(&json!({"kind":"digits","length":3,"mailDigits":6})).is_err());
        for (key,expires) in [("active",now()+300000),("stale",now()-1)]{
            save_code(key,Code{to:"new".into(),from:"old".into(),left:5,digest:hash("123456"),expires}).unwrap();
        }
        assert!(consume("other","new","123456").is_err());
        assert!(consume("stale","new","123456").is_err());
        assert!(consume("active","other","123456").is_err());
        assert_eq!(consume("active","new","123456").unwrap(),"old");
        assert!(consume("active","new","123456").is_err());
    }
}

#[cfg(test)]
pub(crate) async fn fixture_proof(db: &Pool, purpose: &str) -> Result<(String,V)> {
    let raw = id("");
    let image = make(binding(&raw),purpose,&policy(db).await?)?;
    let key = st(&image,"id");
    let answer = match &fixture_answer(key) {
        Answer::Text(text) => text.clone(),
        Answer::Position(x) => x.to_string(),
        Answer::Solved => unreachable!(),
    };
    Ok((format!("{LOGIN_COOKIE}={raw}"),json!({"id":key,"answer":answer})))
}
