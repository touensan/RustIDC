// Supplier catalogue refresh never grants permission to purchase. Stage a complete
// result before changing any offers. Only resumable quotation data is checkpointed.
use super::*;
const STATE:&str="rain.shelf";
const SEED:&str="rain.shelf.seed";
const PRICES:&str="rain.shelf.progress";
const ALERT:&str="rain.shelf.warning";
const LOCK:&str="rustidc-rcs-catalog";

fn guarded(previous:i64,current:i64,drop:i64)->bool{
    current<=0||previous>0&&current*100<previous*(100-drop)
}
fn quoted_price(v:&V)->bool{["public","regular","trial"].iter().all(|k|(1..=1000000000).contains(&num(v,k)))}
pub fn available(o:&V)->bool{
    !after::is(o)||o["stock"].as_i64().is_some_and(|x|x>0)&&num(o,"_retryAfter")<=now()&&o["_trialSoldOut"]!=true
}
pub fn cooldown(o:&mut V,at:i64){
    let n=(num(o,"_failures")+1).clamp(1,4);
    o["_failures"]=json!(n);
    o["_retryAfter"]=json!(at+[30,120,360,1440][n as usize-1]*60000);
    o["stock"]=json!(0);
}
fn stock(o:&mut V,n:i64,at:i64){
    if n>0&&o["_realStock"]==0&&o["_early"]!=true&&num(o,"_retryAfter")>at{
        o["_early"]=json!(true);o["_retryAfter"]=json!(0);
    }
    o["_realStock"]=json!(n);
    o["stock"]=json!(if num(o,"_retryAfter")>at{0}else{n});
    o["_trialSoldOut"]=json!(false)
}
pub async fn delivered(t:&mut Tx<'_>,id:&str)->Result<()>{
    let Some(raw)=scalar::<_,String>("SELECT body FROM offers WHERE id=? FOR UPDATE").bind(id).fetch_optional(&mut **t).await? else{return Ok(())};
    let mut o=parse(raw)?;
    if num(&o,"_failures")>0{
        for k in ["_failures","_early","_retryAfter"]{o.as_object_mut().unwrap().remove(k);}
        o["stock"]=o["_realStock"].clone();
        market::store_offer(t,&mut o,false).await?;
    }
    Ok(())
}
pub fn retail(o:&V,public:i64,months:i64)->Result<i64>{
    if o["mode"]=="fixed"{return num(o,"value").checked_mul(months).filter(|n|(1..=1000000000).contains(n)).ok_or_else(conflict)}
    if o["mode"]=="retail"{return market::raw_price(public,"markup",num(o,"_markup"))}
    market::rate(o,public,false)
}
fn apply_policy(o:&mut V,table:&V,price:&V,new:bool,publish:bool)->Result<bool>{
    let cost=num(price,"trial");
    if new||!after::is(o){
        o["afterSale"]=json!({"enabled":true,"hours":24,"lead":60,"days":30,"count":1,"channel":"wallet","strict":false,"override":false,"productType":o["family"]});
    }
    after::apply_region(o,table);
    o["afterSale"]["minutes"]=json!(num(&o["afterSale"],"hours").max(1)*60);
    if o["afterSale"]["override"]!=true{
        o["afterSale"]["ratioBps"]=json!(table["ratioBps"].as_i64().unwrap_or(20000));
        o["afterSale"]["minimumFen"]=json!(num(table,"minimumFen"));
    }
    o["_markup"]=json!(num(table,"markupBps"));
    let public=num(price,"public");
    o["periods"][0]["price"]=json!(public);o["cost"]=json!(public);
    let sale=retail(o,public,1)?;
    let unknown=price["needsQuote"]==true&&price["stock"]==0&&cost==0;
    let fee=if unknown{
        for k in ["fee","text","version"]{o["afterSale"].as_object_mut().unwrap().remove(k);}
        0
    }else{after::disclose(&mut o["afterSale"],cost,sale)?};
    let safe=unknown||fee>=cost&&fee<sale&&sale>=cost+num(price,"regular");
    o["_minimumSale"]=json!(cost+num(price,"regular"));
    o["_marginBlocked"]=json!(!safe);
    o["_shelf"]=json!(true);
    if new{o["_manualOff"]=json!(!publish)}
    o["stale"]=json!(false);o["unavailable"]=json!(false);
    o["active"]=json!(safe&&o["_manualOff"]!=true&&o["trialSupport"]=="yes");
    stock(o,i64::from(num(price,"stock")>0),now());
    Ok(safe)
}
const DIAGNOSTIC:&str="rain.shelf.responses";
async fn snapshot(db:&Pool,key:&str,v:&V)->Result<()>{
    let mut t=db.begin().await?;
    save(&mut t,key,v).await?;
    t.commit().await?;Ok(())
}
struct Pace{base:u64,gap:u64,successes:u8,failures:Vec<V>}
impl Pace{
    fn new(base:u64)->Self{Self{base,gap:base,successes:0,failures:vec![]}}
    fn failed(&mut self,http:i64,code:i64){
        self.successes=0;
        if matches!(http,0|429|444|503)||matches!(code,429|444){self.gap=(self.gap*2).min(5000)}
    }
    fn success(&mut self,price:V)->Option<V>{
        self.successes+=1;
        if self.successes==10{
            self.gap=(self.gap/2).max(self.base);
            self.successes=0;
        }
        Some(price)
    }
    async fn read(&mut self,db:&Pool,kind:&str,id:i64,ip:&str,config:&V,trial:bool)->Result<Option<V>>{
        let mut query=if trial{json!({"scene":"try","plan_id":id})}else{json!({"scene":"create","plan_id":id,"duration":1,"with_eip_num":1})};
        if !trial&&ip!="ipv4"{query["with_eip_flags"]=json!(ip)}
        if config.is_object(){query["config"]=config.clone()}
        let query=game::quotable(query);
        for attempt in 0..4{
            if !cfg!(test){tokio::time::sleep(Duration::from_millis(self.gap*(1<<attempt))).await}
            let mut status=json!({});
            if let Ok(data)=provision::request_status(&format!("product/{kind}/price"),&query,None,&mut status,false).await{
                let price=provision::fen(&data["price"]).unwrap_or(0);
                let public=provision::fen(&data["detail"]["default_price"]).unwrap_or(0);
                if (1..=1000000000).contains(&price){
                    if trial&&data["detail"].get("coupon_value").is_none_or(|x|provision::fen(x).ok()==Some(0)){return Ok(self.success(json!({"trial":price})))}
                    if !trial&&(1..=1000000000).contains(&public){return Ok(self.success(json!({"public":public,"regular":price})))}
                }
            }
            status["plan"]=json!(id);status["family"]=json!(kind);status["scene"]=query["scene"].clone();
            status["attempt"]=json!(attempt+1);status["at"]=json!(now());
            self.failures.push(status.clone());
            if self.failures.len()>100{self.failures.remove(0);}
            snapshot(db,DIAGNOSTIC,&json!(self.failures)).await?;
            let http=num(&status,"http");let code=num(&status,"code");
            if matches!(http,401|403)||matches!(code,401|403|30093){return Err(bad("目录认证失败，请检查授权"))}
            self.failed(http,code);
        }
        Ok(None)
    }
}
#[test]
fn quote_pace_recovers_after_ten_successes(){
    let mut p=Pace::new(1210);
    p.failed(444,0);
    for _ in 0..9{let _=p.success(V::Null);}
    assert_eq!(p.gap,2420);
    let _=p.success(V::Null);assert_eq!(p.gap,1210);
    for http in [429,503,0,444]{p.failed(http,0)}
    assert_eq!(p.gap,5000);
    for _ in 0..9{let _=p.success(V::Null);}
    p.failed(400,1);
    for expected in [2500,1250,1210,1210]{
        for _ in 0..10{let _=p.success(V::Null);}
        assert_eq!(p.gap,expected);
    }
}
fn abort_batch(failed:usize,streak:usize,total:usize)->bool{
    streak>=10||failed*5>total
}
async fn stage(db:&Pool,v:&V,table:&V,previous:&V,seed:&V,full:bool)->Result<(V,V,V,V,V)>{
    let mut pace=Pace::new(table["quoteGapMs"].as_u64().unwrap_or(600).clamp(100,5000).max(120000/wire::rpm()+10));
    let mut load=vec![];
    for path in ["product/rcs/plans","product/rcs/os-templates","product/rbm/models","product/rbm/os-templates"].into_iter().chain(if game::OPEN{vec!["product/rgs/plans","product/rgs/os-templates"]}else{vec![]}){
        let mut status=json!({});
        match provision::request_status(path,&V::Null,None,&mut status,true).await{
            Ok(data)=>load.push(data),
            Err(e)=>{
                status["scene"]=json!(path);status["at"]=json!(now());
                snapshot(db,DIAGNOSTIC,&json!([status])).await?;return Err(e)
            }
        }
        if !cfg!(test){tokio::time::sleep(Duration::from_millis(pace.gap)).await}
    }
    if load.iter().any(|v|list(v).is_empty()){return Err(unavailable())}
    let [live,images,machines,systems,reserved@..]=&load[..] else{return Err(conflict())};
    let (games,templates)=if let [a,b]=reserved{(a,b)}else{(&V::Null,&V::Null)};
    let sizes:Vec<V>=list(games).iter().flat_map(game::tiers).collect();
    let mut items=vec![];let mut facts=json!({});let mut entries=json!({});
    let mut jobs=vec![];let mut prices=json!({});
    let mut ids=HashSet::new();
    let mut checkpoint=setting(db,PRICES).await?;
    let mut progress=if checkpoint["until"].as_i64().unwrap_or(0)>now() && checkpoint["full"]==full{checkpoint["rows"].take()}else{json!({})};
    let mut skipped=BTreeMap::<&str,usize>::new();
    // Null means every selling model in an enabled region. A list means the
    // administrator picked individual models and new ones wait for a choice.
    let picked=setting(db,discover::PICK).await?;
    let picks=picked["pids"].as_array().map(|a|a.iter().filter_map(V::as_str).collect::<HashSet<_>>());
    for (kind,images,p) in list(live).iter().map(|p|("rcs",images,p)).chain(list(machines).iter().map(|p|("rbm",systems,p))).chain(sizes.iter().map(|p|("rgs",templates,p))){
        if !list(&table["regions"]).iter().any(|r|r["enabled"]==true&&r["zone"]==p["region"]){*skipped.entry("地区未启用").or_default()+=1;continue}
        if p["is_selling"]!=true{*skipped.entry("停售").or_default()+=1;continue}
        let id=num(p,"id");
        let pid=game::pid(kind,p);
        if id<=0||!ids.insert(pid.clone()){return Err(conflict())}
        // Everything except a cloud server has fixed disks and its own price shape.
        let fixed=kind!="rcs";
        let physical=kind=="rbm";
        // The shop opens regions by name, so a family without a trial there stays out.
        if !discover::trialable(&json!({"family":kind,"zone":p["region"],"pid":pid})){*skipped.entry("地区不支持试用").or_default()+=1;continue}
        // The supplier withdraws these from its own page once they sell out.
        if physical&&p["hide_on_empty"]==true&&num(p,"available_stock")<=0{*skipped.entry("已下架").or_default()+=1;continue}
        if picks.as_ref().is_some_and(|set|!set.contains(pid.as_str())){*skipped.entry("未选择导入").or_default()+=1;continue}
        let rule=&seed["plans"][&pid];
        if rule.is_object()&&rule["region"]!=p["region"]{return Err(conflict())}
        // Every address type this model can open with, cheapest first. The first
        // one sets the entry price and is selected by default.
        let rates:Vec<V>=ip_rates(kind,p).into_iter().filter(|x|x["fen"].is_i64()&&after::address(st(x,"id"))).collect();
        let Some(rate)=rates.first()else{*skipped.entry("无可用公网价格").or_default()+=1;continue};
        let ip=st(rate,"id");
        let no_disk=!fixed&&list(&p["disk_selling"]).is_empty();
        let n=if no_disk{0}else{p["available_stock"].as_i64().ok_or_else(unavailable)?.max(0)};
        let display;
        let p=if no_disk{
            let mut clone=p.clone();
            clone["disk_selling"]=json!(p["disk_size"].as_object().into_iter().flatten().filter(|(_,v)|v.as_i64().unwrap_or(0)>0).map(|(k,_)|k).collect::<Vec<_>>());
            display=clone;&display
        }else{p};
        let disks=disk_choices(p);
        if disks.is_empty()&&!fixed{*skipped.entry("无基础盘规格").or_default()+=1;continue}
        let mut item=plans(kind,p,images)?;
        item["stock"]=json!(n);
        let base=cents(&p["price"]);if base<=0{return Err(unavailable())}
        if customer_view::restricted(st(&item,"name"),table){item["name"]=json!(format!("{} · {}",st(&item,"region"),st(&item,"spec")))}
        let Some(os)=item["options"].as_array_mut().and_then(|a|a.iter_mut().find(|r|r["key"]=="os"))else{*skipped.entry("无可用镜像").or_default()+=1;continue};
        let choices=os["values"].as_array_mut().ok_or_else(conflict)?;
        choices.retain_mut(|x|{
            let Some(template)=list(images).iter().find(|i|i["id"].to_string()==st(x,"id")) else{return false};
            if !matches!(st(template,"os_type"),"linux"|"windows"|"macos")||customer_view::restricted(st(x,"label"),table){return false}
            x["osType"]=template["os_type"].clone();
            true
        });
        let images=choices;
        if images.is_empty(){*skipped.entry("镜像名称不合规").or_default()+=1;continue}
        let default=images[0]["id"].clone();os["default"]=default;
        item["_planIp"]=json!(ip);item["recommended"]=json!(rule["recommended"]==true);
        let sig=hash(json!([id,base,ip,rate["fen"],p["region"],if p["_config"].is_object(){p["_config"].clone()}else if physical{p["storage"].clone()}else{json!(disks)},n>0]).to_string());
        let last=&previous["prices"][&pid];
        let cached=&progress[&pid];
        let price=if n==0&&quoted_price(last){last.clone()}else if cached["signature"]==sig&&quoted_price(cached){cached.clone()}
            else if !full&&last["pending"]!=true&&last["signature"]==sig&&quoted_price(last){last.clone()}
            else{jobs.push((last["signature"]==sig,kind,pid.clone(),id,ip.to_owned(),sig.clone(),p["_config"].clone()));json!({})};
        prices[&pid]=price;
        prices[&pid]["signature"]=json!(sig);prices[&pid]["stock"]=json!(n);
        if n==0{
            prices[&pid]["needsQuote"]=json!(true);
            if num(&prices[&pid],"public")==0{prices[&pid]["public"]=json!(base+num(rate,"fen"))}
        }
        facts[&pid]=json!({"in":p["net_in"],"out":p["net_out"],"traffic":p["traffic_base_gb"],"packs":packs(p),"ipRates":rates,"dedicated":p["is_vds"],"disks":p["disk_size"],"media":p["disk_selling"],"backup":p["no_backup"]==false,"diskRates":disk_choices(p),"dataDiskRates":[]});
        if physical{
            facts[&pid]=json!({"in":p["net_in"],"out":p["net_out"],"traffic":p["traffic_base_gb"],"packs":packs(p),"ipRates":rates,"model":p["plan_name"],"storage":p["storage"]});
        }
        if kind=="rgs"{
            facts[&pid]=json!({"in":p["net_in"],"out":p["net_out"],"packs":[],"ipRates":rates,"platform":"kvm","storage":p["storage"],"cores":p["cpu"],"memoryGB":p["memory"]});
        }
        entries[&pid]=json!({"ipRates":rates});
        items.push(item)
    }
    let old=num(previous,"count");let count=items.len() as i64;
    let drop=table["dropPercent"].as_i64().unwrap_or(30);
    if count==0||guarded(old,count,drop)&&v["confirmDrop"]!=true{return Err(bad("套餐数量骤减，已保留原货架，请核对后确认应用"))}
    jobs.sort_by_key(|x|(x.0,["rcs","rbm","rgs"].iter().position(|k|*k==x.1)));
    let mut pending=Vec::new();let mut streak=0;
    let total=jobs.len()+items.iter().filter(|i|quoted_price(&progress[st(i,"pid")])).count();
    let mut barred=HashSet::new();
    for (_,kind,pid,id,ip,sig,config) in &jobs{
        if progress[pid]["signature"]!=*sig{progress[pid]=json!({"signature":sig})}
        for (field,trial) in [("trial",true),("regular",false)]{
            if num(&progress[pid],field)>0{continue}
            if barred.contains(kind){break}
            let part=match pace.read(db,kind,*id,ip,config,trial).await{
                // A key without permission for one family still sells cloud servers.
                Err(e) if *kind!="rcs"&&e.downcast_ref::<Fault>().is_some_and(|f|f.1=="INVALID")=>{barred.insert(*kind);None}
                x=>x?
            };
            let Some(part)=part else{break};
            for (k,v) in part.as_object().unwrap(){progress[pid][k]=v.clone()}
            snapshot(db,PRICES,&json!({"full":full,"until":now()+3600000,"total":total,"rows":progress})).await?;
        }
        if quoted_price(&progress[pid]){
            for k in ["public","regular","trial"]{prices[pid][k]=progress[pid][k].clone()}
            streak=0;
        }else if prices[pid]["stock"]==0{
            streak=0;
        }else{
            pending.push(pid.clone());
            if !barred.contains(kind){streak+=1;}
            if !barred.contains(kind)&&abort_batch(pending.len(),streak,total){return Err(bad("多款报价异常，本轮未应用"))}
            let old=&previous["prices"][pid];
            if quoted_price(old){prices[pid]=old.clone()}
            prices[pid]["pending"]=json!(true);
        }
    }
    for i in &items{let pid=st(i,"pid");entries[pid]["price"]=prices[pid]["public"].clone()}
    Ok((json!(items),facts,entries,prices,json!({"count":jobs.len(),"pending":pending,"issues":pace.failures,"skipped":skipped})))
}
fn seed_input(v:&V,table:&mut V)->Result<V>{
    let rows=vals(&v["catalog"])?;
    if rows.is_empty()||rows.len()>1500{return Err(bad("请检查导入款数"))}
    if !table.is_object(){*table=json!({})}
    table["date"]=json!(field(v,"date",20)?);table["source"]=json!(field(v,"source",120)?);
    let mut regions=list(&table["regions"]).to_vec();
    let mut seed=json!({"plans":{}});
    for x in rows{
        let id=num(x,"plan_id");let pid=format!("ry.rcs.{id}");
        let zone=field(x,"region",32)?;
        let ip=match st(x,"with_eip_flags"){""=>"ipv4","native"=>"native","sx_bgpip"=>"sx_bgpip",_=>return Err(bad("公网类型无效"))};
        if id<=0||x["family"]!="rcs"||x["ui_trial"]!=true||x["with_eip_num"]!=1||!seed["plans"][&pid].is_null(){return Err(bad("请核对目录资格与重复项"))}
        if !regions.iter().any(|r|r["zone"]==zone){
            let required=list(&v["regions"]).iter().find(|r|r["zone"]==zone).is_none_or(|r|r["requireKyc"]!=false);
            regions.push(json!({"zone":zone,"enabled":true,"ip":ip,"requireKyc":required,"note":""}));
        }
        seed["plans"][pid]=json!({"region":zone,"ip":ip,"recommended":list(&v["recommended"]).contains(&json!(id))||x["recommended"]==true,
            "stock":x["available_stock_reference"],"public":cents(&x["official_month_yuan"]),"regular":cents(&x["agent_create_month_yuan"]),"trial":cents(&x["trial_yuan"])});
    }
    table["regions"]=json!(regions);
    Ok(seed)
}
async fn refresh(s:&App,v:&V,actor:&str)->Result<V>{
    let original=setting(&s.db,after::TIERS).await?;
    let mut table=original.clone();
    let importing=v["catalog"].is_array();
    let seed=if importing{seed_input(v,&mut table)?}else{setting(&s.db,SEED).await?};
    let old=setting(&s.db,STATE).await?;
    let at=now();
    if v["scheduled"]==true&&(table["syncEnabled"]!=true||num(&old,"checked")+table["stockMinutes"].as_i64().unwrap_or(10)*60000>at||num(&setting(&s.db,ALERT).await?,"retry")>at){return Ok(V::Null)}
    let full=importing||v["action"]=="full"||at-num(&old,"priced")>=table["quoteMinutes"].as_i64().unwrap_or(360)*60000;
    let (mut items,mut facts,mut entries,prices,checked)=stage(&s.db,v,&table,&old,&seed,full).await?;
    let cached=if !list(&checked["pending"]).is_empty(){Some((setting(&s.db,"rain.facts").await?,setting(&s.db,entry::KEY).await?))}else{None};
    let publish=v["publish"].as_bool().unwrap_or(!importing&&table["syncEnabled"]==true);
    let mut t=s.db.begin().await?;
    if after::rules(&mut t).await?!=original{return Err(conflict())}
    let mut previous=BTreeMap::new();
    for raw in scalar::<_,String>("SELECT body FROM offers WHERE pid LIKE 'ry.rcs.%' OR pid LIKE 'ry.rbm.%' OR pid LIKE 'ry.rgs.%' ORDER BY id FOR UPDATE").fetch_all(&mut *t).await?{
        let o=parse(raw)?;previous.insert(st(&o,"pid").to_owned(),o);
    }
    trial::key(&mut t,true).await?;
    let (mut listed,mut changed,mut empty)=(0,0,0);
    let mut deviations=vec![];let mut loss=vec![];
    for item in items.as_array_mut().ok_or_else(conflict)?{
        let pid=st(item,"pid").to_owned();
        let data=&prices[&pid];let expected=&seed["plans"][&pid];
        if expected.is_object()&&["regular","public","stock","trial"].iter().any(|k|data[*k]!=expected[*k]){deviations.push(json!({"pid":pid,"current":data}))}
        let old=previous.remove(&pid);
        if data["pending"]==true{
            if let Some(o)=old{
                if o["active"]==true{listed+=1;if o["stock"]==0{empty+=1}}
                if let Some((f,e))=&cached{facts[&pid]=f[&pid].clone();entries[&pid]=e[&pid].clone()}
            }else{
                facts.as_object_mut().unwrap().remove(&pid);
                entries.as_object_mut().unwrap().remove(&pid);
            }
            item.as_object_mut().unwrap().remove("options");
            continue
        }
        let options=item.as_object_mut().unwrap().remove("options").ok_or_else(conflict)?;
        item["selectionHash"]=json!(hash(options.to_string()));
        item["guide"]=data["public"].clone();
        if old.as_ref().is_none_or(|o|o["selectionHash"]!=item["selectionHash"]){save(&mut t,&pid,&options).await?}
        if old.as_ref().is_some_and(|o|o["_shelf"]!=true&&!after::is(o)){continue}
        let mut o=product(item,old.as_ref(),false);
        if let Some(prev)=&old{
            for k in ["_manualOff","_early","_failures","_retryAfter","_realStock","_kycOverride"]{if let Some(value)=prev.get(k){o[k]=value.clone()}}
            if prev["_shelf"]!=true&&prev["active"]!=true{o["_manualOff"]=json!(true)}
        }
        for key in ["presentation","cpuLabel","networkTags","_kycOverride"]{
            if o[key].is_null(){o.as_object_mut().unwrap().remove(key);}
        }
        o["group"]=item["group"].clone();o["_planIp"]=item["_planIp"].clone();o["recommended"]=item["recommended"].clone();
        if !apply_policy(&mut o,&table,data,old.is_none(),publish)?{loss.push(pid.clone())}
        if o["active"]==true{listed+=1;if o["stock"]==0{empty+=1}}
        if Some(&o)!=old.as_ref(){market::store_offer(&mut t,&mut o,old.is_none()).await?;changed+=1}
    }
    for (_,mut o) in previous{
        if o["_shelf"]==true&&o["unavailable"]!=true{
            o["active"]=json!(false);o["unavailable"]=json!(true);
            market::store_offer(&mut t,&mut o,false).await?;changed+=1;
        }
    }
    let count=list(&items).len();
    let at=now();
    let sold=prices.as_object().unwrap().values().filter(|v|v["stock"]==0).count();
    let alarm=sold>0&&sold*100>=count*table["soldPercent"].as_u64().unwrap_or(75) as usize;
    if alarm{funds::email(&mut t,&format!("sold-{}",at/3600000),"大量套餐缺货",&format!("{count} 款中 {sold} 款暂时缺货，已停止接收缺货商品的订单。")).await?}
    let result=json!({"count":count,"soldAlert":alarm,"skipped":checked["skipped"],"listed":listed,"empty":empty,"changed":changed,"priced":checked["count"],"pending":checked["pending"],"deviations":deviations,"loss":loss});
    if !loss.is_empty(){funds::email(&mut t,&hash(json!(loss).to_string()),"商品售价不足，已停售",&format!("请核对 {} 款的售价与开通成本。",loss.len())).await?}
    if importing{save(&mut t,SEED,&seed).await?;save(&mut t,after::TIERS,&table).await?;}
    save(&mut t,CATALOG,&json!({"items":items,"lastSync":at,"total":count,"history":0})).await?;
    save(&mut t,"rain.facts",&facts).await?;save(&mut t,entry::KEY,&entries).await?;
    save(&mut t,STATE,&json!({"checked":at,"priced":if full{at}else{num(&old,"priced")},"count":count,"prices":prices,"result":result})).await?;
    if !list(&checked["pending"]).is_empty(){
        funds::email(&mut t,&format!("pending-{}",at/3600000),"部分套餐报价待刷新","未获取报价的新款暂不上架，旧款保留上次有效售价。").await?;
    }
    save(&mut t,DIAGNOSTIC,&checked["issues"]).await?;
    save(&mut t,ALERT,&V::Null).await?;save(&mut t,PRICES,&V::Null).await?;
    if changed>0||actor!="system"{audit(&mut t,actor,"同步售后目录",STATE,&format!("核对 {count} 款，变更 {changed}，在架 {listed}，缺货 {empty}")).await?}
    t.commit().await?;Ok(result)
}
pub async fn queue(s:&App,v:&V,actor:&str)->Result<V>{
    let s=s.clone();let actor=actor.to_owned();
    let mut body=json!({});
    for k in ["catalog","recommended","regions","date","source","action","confirmDrop","publish"]{
        if let Some(value)=v.get(k){body[k]=value.clone()}
    }
    let (tx,rx)=tokio::sync::oneshot::channel();
    tokio::spawn(async move{let _=execute(&s,&body,&actor,Some(tx)).await;});
    rx.await.map_err(|_|bad("无法开始同步，请检查授权或正在运行的任务"))?;
    Ok(json!({"queued":true}))
}
pub async fn sync(s:&App,v:&V,actor:&str)->Result<V>{execute(s,v,actor,None).await}
async fn execute(s:&App,v:&V,actor:&str,started:Option<tokio::sync::oneshot::Sender<()>>)->Result<V>{
    allow(s,MERCHANT).await?;
    let _guard=SYNC.try_lock().map_err(|_|bad("正在同步"))?;
    let mut c=s.db.acquire().await?;c.close_on_drop();
    let got:i64=scalar("SELECT CAST(GET_LOCK(?,0) AS SIGNED)").bind(LOCK).fetch_one(&mut *c).await?;
    if got!=1{return Err(bad("已有同步任务在运行"))}
    if let Some(tx)=started{let _=tx.send(());}
    let result=refresh(s,v,actor).await;
    if let Err(e)=&result{
        let msg=e.downcast_ref::<Fault>().map(|x|x.2).unwrap_or("目录核对失败，已保留原货架");
        let mut t=s.db.begin().await?;
        let delay=if e.downcast_ref::<Fault>().is_some_and(|x|x.1=="RATE_LIMIT"){1800000}else{300000};
        save(&mut t,ALERT,&json!({"message":msg,"retry":now()+delay})).await?;
        funds::email(&mut t,&format!("sync-{}",now()/3600000),"目录异常",msg).await?;
        t.commit().await?;
    }
    result
}
pub async fn status(db:&Pool)->Result<V>{
    let mut result=setting(db,STATE).await?;
    if !result.is_object(){result=json!({})}
    result.as_object_mut().unwrap().remove("prices");
    result["auth"]=setting(db,"rain.auth.block").await?;
    result["rpm"]=json!(wire::rpm());result["keyType"]=json!(wire::kind());
    result["running"]=json!(scalar::<_,Option<i64>>("SELECT CAST(IS_USED_LOCK(?) AS SIGNED)").bind(LOCK).fetch_one(db).await?.is_some());
    result["recent444"]=json!(wire::recent());
    let work=setting(db,PRICES).await?;
    result["progress"]=json!({"total":num(&work,"total"),"done":work["rows"].as_object().map_or(0,|r|r.values().filter(|x|quoted_price(x)).count())});
    result["responses"]=setting(db,DIAGNOSTIC).await?;
    result["warning"]=setting(db,ALERT).await?;
    Ok(result)
}
pub async fn run(s:&App,mut stop:tokio::sync::watch::Receiver<bool>){
    loop{
        tokio::select!{_=stop.changed()=>break,_=tokio::time::sleep(Duration::from_secs(60))=>{}}
        let _=wire::alarm(&s.db).await;
        if after::only()&&setting(&s.db,"rain.auth.block").await.is_ok_and(|v|v["blocked"]!=true)&&setting(&s.db,after::TIERS).await.is_ok_and(|v|v["syncEnabled"]==true){
            let _=sync(s,&json!({"scheduled":true}),"system").await;
        }
    }
}
#[test]
fn protections(){
    assert!(abort_batch(10,10,100)&&abort_batch(3,1,10)&&!abort_batch(2,2,10));
    assert!(!guarded(100,70,30)&&guarded(100,69,30)&&guarded(10,0,100));
    let mut o=json!({"_realStock":0,"afterSale":{"enabled":true}});
    cooldown(&mut o,10);assert_eq!(o["_retryAfter"],1800010);
    stock(&mut o,3,11);assert_eq!(o["stock"],3);
    for m in [120,360,1440,1440]{cooldown(&mut o,10);assert_eq!(o["_retryAfter"],10+m*60000)}
    stock(&mut o,0,12);stock(&mut o,2,13);assert_eq!(o["stock"],0);
}
