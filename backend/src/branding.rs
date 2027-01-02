use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::sync::{OnceLock, RwLock};

const KEY: &str = "site.brand";
static BRAND: OnceLock<RwLock<Arc<Brand>>> = OnceLock::new();
pub(super) static WRITE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub struct Brand { pub name: String, logo: Bytes, revision: String }

fn parse_brand(v: &V) -> Result<Brand> {
    let name = if v.is_null() { "RustIDC" } else { st(v,"name").trim() };
    if name.is_empty() || name.chars().count()>24 || !name.starts_with(char::is_alphanumeric)
        || !name.chars().all(|c| c.is_alphanumeric() || " .-_".contains(c)) {
        return Err(bad("名称限 1 至 24 个字，首字用文字或数字，可含空格、点、横线和下划线"));
    }
    let mut logo=Bytes::new();
    if let Some(data)=v.get("logo").and_then(V::as_str).filter(|s| !s.is_empty()) {
        let invalid=||bad("请重新选择有效的站点图标");
        let p=STANDARD.decode(data).map_err(|_|invalid())?;
        if p.len()>350_000 || p.len()<57 || !p.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0\0\0\x01\0")
            || !p.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82") || !p.windows(4).any(|s|s==b"IDAT") {return Err(invalid());}
        logo=Bytes::from(p);
    }
    Ok(Brand{name:name.into(),logo,revision:st(v,"revision").to_owned()})
}
pub fn current()->Arc<Brand>{
    BRAND.get_or_init(||RwLock::new(Arc::new(parse_brand(&V::Null).unwrap()))).read().unwrap().clone()
}
pub(super) fn set(b:Brand){
    BRAND.get_or_init(||RwLock::new(current_default())).write().unwrap().clone_from(&Arc::new(b));
}
fn current_default()->Arc<Brand>{Arc::new(parse_brand(&V::Null).unwrap())}
pub async fn init(db:&Pool)->Result<()> {
    set(parse_brand(&setting(db,KEY).await?)?);
    Ok(())
}
pub fn info()->V {
    let b=current();
    json!({"name":b.name,"revision":b.revision,"custom":!b.logo.is_empty()})
}
pub async fn update(db:&Pool,uid:&str,v:&V)->Result<V>{
    let _guard=WRITE.lock().await;
    let mut tx=db.begin().await?;
    let b=stage(&mut tx,v).await?;
    audit(&mut tx,uid,"修改站点品牌",KEY,&b.name).await?;
    tx.commit().await?;
    set(b);
    Ok(info())
}
// The site editor and the logo editor share a single versioned brand record.
// Hold WRITE through commit and only then publish the new in-memory value.
pub(super) async fn stage(tx:&mut Tx<'_>,v:&V)->Result<Brand>{
    let mut next=desk::locked(tx,KEY).await?;
    if v["revision"].as_str()!=Some(st(&next,"revision")) {return Err(conflict());}
    next["name"]=v["name"].clone();
    if let Some(logo)=v.get("logo") {
        if !logo.is_string(){return Err(bad("图标格式错误"));}
        next["logo"]=logo.clone();
    }
    next["revision"]=json!(id("V"));
    let b=parse_brand(&next)?;
    next["name"]=json!(b.name);
    save(tx,KEY,&next).await?;
    Ok(b)
}
pub async fn logo()->Response{
    let b=current();
    let (mime,bytes)=if b.logo.is_empty(){
        ("image/svg+xml",Bytes::from_static(include_bytes!("../../console/src/branding/logo.svg")))
    }else{("image/png",b.logo.clone())};
    ([(header::CONTENT_TYPE,mime),(header::CACHE_CONTROL,"no-store")],bytes).into_response()
}

// Only rewrite server-owned HTML and search engine metadata, never API data.
pub async fn render(mut req:axum::extract::Request,next:axum::middleware::Next)->Response{
    let path=req.uri().path();
    if path.starts_with("/api/") || path.starts_with("/assets/") {return next.run(req).await;}
    let meta=matches!(path,"/sitemap.xml"|"/robots.txt"|"/llms.txt");
    for key in [header::IF_MODIFIED_SINCE,header::IF_NONE_MATCH,header::RANGE] { req.headers_mut().remove(key); }
    let head=req.method()==Method::HEAD;
    if head {*req.method_mut()=Method::GET;}
    let res=next.run(req).await;
    if res.status()!=StatusCode::OK || !(meta || header_value(res.headers(),"content-type").starts_with("text/html")){
        return if head {res.map(|_|axum::body::Body::empty())}else{res};
    }
    let (mut parts,body)=res.into_parts();
    let Ok(data)=axum::body::to_bytes(body,4_194_304).await else{return StatusCode::INTERNAL_SERVER_ERROR.into_response()};
    let b=current();
    let site=endpoints::site().unwrap_or("https://idc.example.invalid");
    let text=customize(&data,site,&b);
    parts.headers.remove(header::LAST_MODIFIED);
    // The workspace already answers with its own private rule.
    let private=parts.headers.get(header::CACHE_CONTROL).and_then(|v|v.to_str().ok()).is_some_and(|v|v.contains("no-store"));
    if !private{parts.headers.insert(header::CACHE_CONTROL,"no-store".parse().unwrap());}
    parts.headers.insert(header::CONTENT_LENGTH,text.len().into());
    Response::from_parts(parts,if head{axum::body::Body::empty()}else{text.into()})
}

fn customize(data:&[u8],site:&str,b:&Brand)->String {
    String::from_utf8_lossy(data).replace("https://idc.example.invalid",site)
        .replace("idc.example.invalid",site.trim_start_matches("https://"))
        .replace("__SITE_LOGO__",&format!("/site-logo?v={}",b.revision))
        .replace("__SITE_NAME__",&b.name)
}

#[test]
fn metadata_uses_operator_origin_and_brand() {
    let b=parse_brand(&json!({"name":"Example Shop","revision":"V1"})).unwrap();
    let text=customize(b"# __SITE_NAME__\nhttps://idc.example.invalid/help/ idc.example.invalid __SITE_LOGO__",
        "https://shop.example:8443",&b);
    assert_eq!(text,"# Example Shop\nhttps://shop.example:8443/help/ shop.example:8443 /site-logo?v=V1");
    assert!(parse_brand(&json!({"name":"Shop<script>"})).is_err());
}
