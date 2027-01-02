// The public file tree is never a fallback for authenticated resources.
use super::*;
pub const ENTRY:&str="/workspace/#/admin";
pub fn root()->Result<PathBuf>{
    let bin=env::current_exe()?;
    Ok(bin.parent().context("missing program directory")?.join("management"))
}
pub fn validate(web:&str)->Result<()>{
    let dir=root()?;
    anyhow::ensure!(!dir.is_symlink()&&dir.join("index.html").is_file(),"管理端资源缺失，请将管理包解压至程序同级 management 目录");
    let public=std::fs::canonicalize(web)?;
    let dir=dir.canonicalize()?;
    anyhow::ensure!(!dir.starts_with(&public)&&!public.starts_with(&dir),"管理端目录必须与公开目录分离");
    Ok(())
}
async fn load(s:&App,h:&HeaderMap,path:&str)->Result<Response>{
    let u=auth::effective_user(s,h,"GET","workspace").await?;
    if u["admin"]!=true||u["impersonating"]==true{return Err(missing())}
    mfa::check_admin_ip(&s.db,h).await?;
    let file=match path.strip_prefix("/workspace/"){
        Some("")=> "index.html",
        Some(x) if x=="licenses.txt"||x.starts_with("assets/")=>x,
        _=>return Err(missing()),
    };
    let mut p=root()?;
    for name in file.split('/'){
        if name.is_empty()||name.starts_with('.')||!name.bytes().all(|c|c.is_ascii_alphanumeric()||b"._-".contains(&c)){return Err(missing())}
        p.push(name);
        if p.is_symlink(){return Err(missing())}
    }
    let mime=match p.extension().and_then(|v|v.to_str()){
        Some("html")=>"text/html; charset=utf-8",Some("js")=>"text/javascript; charset=utf-8",
        Some("css")=>"text/css; charset=utf-8",Some("txt")=>"text/plain; charset=utf-8",
        Some("woff2")=>"font/woff2",Some("woff")=>"font/woff",Some("png")=>"image/png",Some("svg")=>"image/svg+xml",
        _=>return Err(missing())
    };
    Ok(match tokio::fs::read(p).await{
        Ok(b)=>([(header::CONTENT_TYPE,mime)],b).into_response(),
        Err(_)=>(StatusCode::SERVICE_UNAVAILABLE,"管理端资源不完整，请检查程序同级 management 目录").into_response(),
    })
}
pub async fn handle(State(s):State<App>,h:HeaderMap,uri:Uri)->Response{
    let mut r=load(&s,&h,uri.path()).await.unwrap_or_else(|_|StatusCode::NOT_FOUND.into_response());
    r.headers_mut().insert(header::CACHE_CONTROL,"private, no-store".parse().unwrap());
    r.headers_mut().insert(header::VARY,"Cookie".parse().unwrap());
    r
}
