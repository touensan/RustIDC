// Read-only discovery of everything the supplier sells, and the guided import that
// turns a selection into local products. Discovery never buys or publishes anything.
use super::*;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
pub const FOUND:&str="rain.discover";
pub const PICK:&str="rain.shelf.pick";
const PARTS:[(&str,&str);5]=[("rcs","云服务器"),("rgs","游戏云"),("rbm","物理机"),("ros","对象存储"),("more","域名、证书与应用")];

fn mainland(zone:&str)->bool{zone.starts_with("cn-")&&!zone.starts_with("cn-hk")}
// The supplier offers a paid trial on cloud and dedicated servers outside mainland
// China, and in two mainland regions. The live trial quote is still checked before publishing.
pub fn trialable(o:&V)->bool{
    let zone=st(o,"zone");
    if o["family"]=="rgs"{return game::OPEN&&!zone.is_empty()&&trial::target(st(o,"pid")).is_ok()}
    trial::machine(st(o,"family"))&&!zone.is_empty()&&(!mainland(zone)||matches!(zone,"cn-wz1"|"cn-sx1"))
}
pub async fn run(s:&App,actor:&str)->Result<V>{
    allow(s,MERCHANT).await?;
    if secret("rainyun.key").is_none(){return Err(bad("请先填写接口密钥"))}
    let _guard=SYNC.try_lock().map_err(|_|bad("正在同步，请稍后再试"))?;
    let (mut items,mut history,mut failed)=(vec![],0,vec![]);
    let mut seen=HashSet::new();
    for (key,label) in PARTS{
        match load_family(key).await{
            Ok((rows,skipped))=>{
                history+=skipped;
                for mut o in rows{
                    if !seen.insert(st(&o,"pid").to_owned())||st(&o,"name").is_empty(){continue}
                    o.as_object_mut().ok_or_else(conflict)?.remove("options");
                    items.push(o);
                }
            }
            Err(_)=>failed.push(label),
        }
    }
    if items.is_empty(){return Err(bad("没有读取到商品，请检查接口密钥、来源 IP 和网络"))}
    let trial=items.iter().filter(|o|trialable(o)).count();
    let total=items.len();
    let mut t=s.db.begin().await?;
    save(&mut t,FOUND,&json!({"items":items,"lastSync":now(),"total":total,"history":history,"failed":failed})).await?;
    audit(&mut t,actor,"读取上游商品",FOUND,&format!("共 {total} 款，支持试用 {trial} 款")).await?;
    t.commit().await?;
    let note=if failed.is_empty(){String::new()}else{format!("，{}未读取成功",failed.join("、"))};
    Ok(json!({"total":total,"trial":trial,"failed":failed,"message":format!("已读取 {total} 款，其中 {trial} 款支持试用{note}")}))
}
fn rate(v:&V,key:&str,max:i64)->Result<Option<i64>>{
    match v.get(key){
        None|Some(V::Null)=>Ok(None),
        Some(n)=>n.as_i64().filter(|n|(0..=max).contains(n)).map(Some).ok_or_else(||bad("请检查加价和扣费比例")),
    }
}
fn regions(table:&mut V,chosen:&[&V],kyc:bool)->Result<()>{
    let mut rows=list(&table["regions"]).to_vec();
    for o in chosen{
        let zone=field(o,"zone",32)?;
        if let Some(r)=rows.iter_mut().find(|r|r["zone"]==zone){r["enabled"]=json!(true);continue}
        rows.push(json!({"zone":zone,"enabled":true,"ip":"ipv4","requireKyc":kyc||mainland(zone),"note":""}));
    }
    table["regions"]=json!(rows);Ok(())
}
pub async fn import(s:&App,uid:&str,v:&V)->Result<V>{
    auth::confirm_sensitive(s,uid,v).await?;
    let mut ids=HashSet::new();
    for id in vals(&v["pids"])?{
        let id=id.as_str().filter(|x|x.len()<=32).ok_or_else(conflict)?;
        ids.insert(id.to_owned());
    }
    if ids.is_empty()||ids.len()>3000{return Err(bad("请选择要导入的商品"))}
    let found=setting(&s.db,FOUND).await?;
    let chosen:Vec<&V>=list(&found["items"]).iter().filter(|o|ids.contains(st(o,"pid"))).collect();
    if chosen.len()!=ids.len(){return Err(bad("商品目录有变化，请重新读取后再选"))}
    if !after::only(){return Err(bad("本站未启用试用售后模式，请使用导入草稿"))}
    let usable:Vec<&V>=chosen.iter().copied().filter(|o|trialable(o)).collect();
    if usable.is_empty(){return Err(bad("所选商品均不支持试用，无法按售后期模式销售"))}
    let markup=rate(v,"markupBps",1000000)?;let ratio=rate(v,"ratioBps",1000000)?;
    let publish=v["publish"]==true;
    let mut t=s.db.begin().await?;
    let mut table=after::rules(&mut t).await?;
    let fresh=!table.is_object();
    if fresh{table=json!({"ratioBps":20000,"minimumFen":0,"reserveBps":1000,"toleranceFen":0,"syncEnabled":true,"identityNote":"本站未强制实名认证","blockedWords":["上游","供应商","雨云","rainyun"]})}
    if let Some(n)=markup{table["markupBps"]=json!(n)}
    if let Some(n)=ratio{table["ratioBps"]=json!(n)}
    table["date"]=json!(chrono::Utc::now().format("%Y-%m-%d").to_string());
    if st(&table,"source").is_empty(){table["source"]=json!("上游接口")}
    regions(&mut table,&usable,v["requireKyc"]==true)?;
    let old=setting(&s.db,PICK).await?;
    let existing:Vec<String>=scalar("SELECT pid FROM offers WHERE pid LIKE 'ry.rcs.%' OR pid LIKE 'ry.rbm.%' OR pid LIKE 'ry.rgs.%'").fetch_all(&mut *t).await?;
    // Following every new model is only meaningful while nothing is hand-picked.
    let pick=if v["follow"]==true{V::Null}else{
        let mut all:std::collections::BTreeSet<String>=existing.into_iter().collect();
        all.extend(list(&old["pids"]).iter().filter_map(V::as_str).map(str::to_owned));
        all.extend(usable.iter().map(|o|st(o,"pid").to_owned()));
        json!({"pids":all})
    };
    save(&mut t,PICK,&pick).await?;
    save(&mut t,after::TIERS,&table).await?;
    audit(&mut t,uid,"导入上游商品",PICK,&format!("选择 {} 款，可导入 {} 款，上架 {publish}",chosen.len(),usable.len())).await?;
    t.commit().await?;
    catalog::queue(s,&json!({"action":"stock","publish":publish}),uid).await?;
    Ok(json!({"queued":true,"count":usable.len(),"skipped":chosen.len()-usable.len()}))
}
fn write(name:&str,text:&str)->Result<()>{
    let path=config_root().join(name);
    let temp=config_root().join(format!(".{name}.{:08x}",rand::random::<u32>()));
    let result=(||->std::io::Result<()>{
        let mut f=std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp)?;
        f.write_all(text.as_bytes())?;f.sync_all()?;
        std::fs::rename(&temp,&path)
    })();
    if result.is_err(){let _=std::fs::remove_file(&temp);}
    result.map_err(|_|bad("配置目录不可写，请在服务器上填写密钥"))
}
// The key is checked against the supplier before it replaces the stored one. It is
// written to the private configuration directory and never returned or logged.
pub async fn key(s:&App,uid:&str,v:&V)->Result<V>{
    auth::confirm_sensitive(s,uid,v).await?;
    let key=st(v,"key").trim();
    if !(16..=300).contains(&key.len())||!key.bytes().all(|b|b.is_ascii_graphic()){return Err(bad("请粘贴完整的接口密钥"))}
    if env::var("RUSTIDC_RAINYUN_KEY").is_ok_and(|v|!v.is_empty()){
        return Err(bad("接口密钥由运行参数 RUSTIDC_RAINYUN_KEY 提供。请在 Rust 站点管理器里修改，或清空该参数并重启后再在这里填写"))
    }
    let kind=match st(v,"type"){"legacy"=>"legacy","bearer"=>"bearer",_=>return Err(bad("请选择密钥类型"))};
    wire::probe(kind,key).await?;
    write("rainyun.key.type",kind)?;write("rainyun.key",key)?;
    let mut t=s.db.begin().await?;
    wire::unblock(&mut t).await?;
    audit(&mut t,uid,"更新接口密钥",MERCHANT,kind).await?;
    t.commit().await?;
    Ok(json!({"message":"密钥有效，已保存"}))
}
#[test]
fn trial_regions(){
    for (family,zone,ok) in [("rcs","cn-hk1",true),("rcs","us-la2",true),("rcs","cn-wz1",true),("rcs","cn-sx1",true),("rcs","cn-sz1",false),("rbm","cn-hk1",true),("rbm","cn-wz1",true),("rbm","cn-sz1",false),("rgs","cn-hk1",false),("rcs","",false)]{
        assert_eq!(trialable(&json!({"family":family,"zone":zone})),ok);
    }
    for (pid,zone,ok) in [("ry.rgs.349-4","cn-nb1",game::OPEN),("ry.rgs.349","cn-nb1",false),("ry.rgs.349-4","",false)]{
        assert_eq!(trialable(&json!({"family":"rgs","pid":pid,"zone":zone})),ok);
    }
    let rows=[json!({"zone":"jp-tk1"}),json!({"zone":"cn-wz1"}),json!({"zone":"off"})];
    let mut table=json!({"regions":[{"zone":"off","enabled":false,"requireKyc":false}]});
    regions(&mut table,&rows.iter().collect::<Vec<_>>(),false).unwrap();
    assert_eq!(table["regions"].as_array().unwrap().iter().map(|r|(r["enabled"]==true,r["requireKyc"]==true)).collect::<Vec<_>>(),[(true,false),(true,false),(true,true)]);
}
