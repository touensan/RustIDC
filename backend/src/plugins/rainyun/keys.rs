use super::*;

fn matches(row:&V,kind:&str,key:&V,remote:i64,empty:bool)->bool{
    let Some(binds)=row["binds"].as_array() else{return false};
    num(key,"id")>0&&row["id"]==key["id"]&&row["alias"]==key["alias"]&&row["product_type"]==kind
        && key["digest"]==hash(st(row,"public_key").split_whitespace().take(2).collect::<Vec<_>>().join(" "))
        && if empty{binds.is_empty()}else{matches!(binds.as_slice(),[one] if one["product_type"]==kind&&one["product_id"]==remote)}
}
async fn answer(req:reqwest::RequestBuilder)->Result<V>{
    let reply:V=wire::send(req,true).await?.error_for_status().map_err(|_|upstream())?.json().await.map_err(|_|upstream())?;
    if reply["code"]!=200{return Err(bad("公钥操作未获确认，请核对供应商记录"))}
    Ok(reply)
}
async fn records(client:&reqwest::Client,base:&str,kind:&str)->Result<Vec<V>>{
    let mut result=Vec::new();
    for page in 1..=100{
        let options=json!({"page":page,"perPage":100}).to_string();
        let data=answer(client.get(base).query(&[("product_type",kind),("options",options.as_str())])).await?;
        let rows=vals(&data["data"]["records"])?;
        let total=data["data"]["totalRecords"].as_u64().ok_or_else(upstream)?;
        if rows.is_empty()&&total>result.len() as u64{return Err(conflict())}
        result.extend_from_slice(rows);
        if result.len() as u64>=total{return Ok(result)}
    }
    Err(upstream())
}
pub(super) async fn bind(s:&App,kind:&str,remote:i64,public:&str)->Result<()>{
    ensure_writes()?;
    let alias=id("by-");
    let headers=wire::headers(&secret("rainyun.key").ok_or_else(upstream)?)?;
    let client=wire::builder().default_headers(headers).build()?;
    let base=&format!("{}/user/key_pairs",api_base(None)?);
    let base=base.as_str();
    let slot=format!("rain.key.{kind}.{remote}");
    let old=setting(&s.db,&slot).await?;
    gate::check_stop(s,MERCHANT).await?;
    let reply=answer(client.post(base).json(&json!({"alias":alias,"product_type":kind,"public_key":public.trim()}))).await?;
    let key_id=reply["data"]["id"].as_u64().filter(|x|*x>0).ok_or_else(upstream)?;
    let key=json!({"id":key_id,"alias":alias,"digest":hash(public.split_whitespace().take(2).collect::<Vec<_>>().join(" "))});
    if !matches(&reply["data"],kind,&key,remote,true){return Err(bad("新增公钥并非空绑定，请核对"))}
    gate::check_stop(s,MERCHANT).await?;
    answer(client.put(format!("{base}/{key_id}/bind")).json(&json!({"products":[{"type":kind,"id":remote}]}))).await?;
    let rows=records(&client,base,kind).await?;
    if !rows.iter().any(|r|matches(r,kind,&key,remote,false)){return Err(bad("绑定尚未确认，请核对后再操作"))}
    let mut t=s.db.begin().await?;
    save(&mut t,&slot,&key).await?;
    t.commit().await?;
    // Never delete by alias alone or operate on a customer's shared key.
    let previous=num(&old,"id");
    if previous>0&&previous!=key_id as i64{
        if let Some(row)=rows.iter().find(|r|r["id"]==previous){
            if !(matches(row,kind,&old,remote,true)||matches(row,kind,&old,remote,false)){return Err(bad("原公钥可能有其他绑定，请人工核对"))}
            gate::check_stop(s,MERCHANT).await?;
            answer(client.delete(format!("{base}/{previous}")).query(&[("product_type",kind)])).await?;
        }
    }
    Ok(())
}
#[test]
fn lower_case_key_response(){
    let mut reply=json!({"code":200,"data":{"totalRecords":1,"records":[{"id":7,"product_type":"rcs","public_key":"fixture public comment","alias":"by-test","binds":[]}]}});
    let key=json!({"id":7,"alias":"by-test","digest":hash("fixture public")});
    let row=&mut reply["data"]["records"][0];
    assert!(matches(row,"rcs",&key,8,true));
    row["binds"]=json!([{"product_type":"rcs","product_id":8}]);
    assert!(matches(row,"rcs",&key,8,false));
    assert!(!matches(row,"rcs",&key,9,false));
    row["binds"].as_array_mut().unwrap().push(json!({"product_type":"rcs","product_id":9}));
    assert!(!matches(row,"rcs",&key,8,false));
}
