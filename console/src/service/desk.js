import { api, uuid } from '../api'
import { day } from '../model'

export const extensions = [
  { id:'support', name:'工单服务', icon:'Service', area:'客户服务', description:'按部门受理咨询、故障和账务问题，支持关联实例或订单。', off:'停止接收新工单，存量工单仍可处理。' },
  { id:'quick', name:'快捷回复', icon:'Edit', area:'客户服务', description:'在客服回复框中插入已发布的常用答复，发送前可编辑。', off:'回复框将隐藏快捷回复，保留已有模板。' },
  { id:'knowledge', name:'帮助中心', icon:'Folder', area:'客户服务', description:'按分类发布使用说明与常见问题，提交工单前可自助检索。', off:'客户将无法查看文章，已保存内容不会丢失。' },
  { id:'news', name:'站内公告', icon:'Notification', area:'消息通知', description:'向用户的消息中心发布维护通知、产品更新和服务公告。', off:'隐藏已发布公告，保留草稿和阅读状态。' },
  { id:'expiry', name:'到期提醒', icon:'Time', area:'消息通知', description:'按提前天数在消息中心提示即将到期的云服务器，可跳转续费。', off:'停止显示到期消息，不改变资源到期时间。' },
]
export const types = { news:'站内公告', knowledge:'帮助文章', quick:'快捷回复' }
export const options = values => values.map(value=>({value,label:value}))
export const keyFor = row => row.id + '-' + row.version
export async function privateInbox(){
  const {items,unread}=await api('/messages')
  return {unread,items:items.map(m=>({
    id:m.id,type:'私信',category:m.senderName||'系统通知',subject:m.title,
    body:m.body,time:m.created,read:!!m.readAt,
  }))}
}
export function messages(db) {
  const d=db.desk
  if(!d) return []
  const rows=d.items.filter(i=>i.kind==='news').map(i=>({id:keyFor(i),type:'公告',subject:i.title,body:i.content,time:i.updated,category:i.category}))
  for(const t of d.tickets) if(t.status==='待客户回复' || t.status==='处理中' || t.status==='已关闭'){
    rows.push({id:keyFor(t),type:'工单',subject:t.subject,body:'工单状态已更新为「'+t.status+'」，可进入工单查看完整沟通记录。',time:t.updated,category:t.status,path:'tickets/'+t.id,action:'查看工单'})
  }
  if(d.plugins.expiry.enabled)for(const r of db.resources){
    const from=r.expires-d.plugins.expiry.days*day
    if(from<=Date.now() && r.expires>Date.now()){
      rows.push({id:r.id+'-'+r.expires,type:'到期',subject:r.name+' 即将到期',body:'云服务器将于 '+new Date(r.expires).toLocaleString('zh-CN')+' 到期。请核对服务周期和续费金额。',time:Math.max(r.created||0,from),category:r.region,path:'rcs/'+r.id,action:'管理实例'})
    }
  }
  return rows.sort((a,b)=>b.time-a.time).slice(0,500).map(r=>({...r,read:!!d.read?.includes(r.id)}))
}

// A visitor's service data never enters the authenticated API. Both previews
// use the same per-tab records, so test replies can be inspected on both sides.
let local
const clone=v=>JSON.parse(JSON.stringify(v))
const key='rustidc-service-v1'
const ident=k=>k+uuid().replaceAll('-','').slice(0,10)
function seed(db) {
  const now=Date.now()
  const plugins=Object.fromEntries(extensions.map(p=>[p.id,{enabled:true,version:0}]))
  plugins.support.departments=['技术支持','订单与财务','售前咨询']
  plugins.expiry.days=7
  const items=[
    ['news','机房例行维护说明','运维通知','这是体验公告。维护窗口内部分监控数据可能延迟，已运行的实例不受影响。如需协助，可在工单中关联受影响的实例。'],
    ['news','云服务器支持按地域筛选','产品动态','点击首页的地域统计可查看当地的全部实例，也可进入服务器列表按状态、地域和名称筛选。'],
    ['knowledge','如何查看云服务器的到期时间？','云服务器','进入「服务器 → 云服务器」，选择即将到期。打开实例详情，核实到期时间后可按需续费。'],
    ['knowledge','如何核对订单和余额变动？','订单与财务','在我的订单中查看已冻结、已释放和已核销的金额。遇到异常时请从原订单提交工单，避免重复下单。'],
    ['knowledge','如何提交技术工单？','服务支持','关联发生故障的实例，说明开始时间、现象与影响范围。请勿提供密码、密钥或验证码。'],
    ['quick','收集网络故障信息','技术支持','您好，请补充故障出现的时间、访问地区、网络运营商和影响范围，以便技术人员核查。'],
    ['quick','订单核对中','订单与财务','您好，我们正在核对这笔订单的处理进度。请先保留原订单，避免重复提交。核对完成后会在这里回复您。'],
  ].map(([kind,title,category,content],i)=>({id:'K'+(100+i),kind,title,category,content,status:'发布',updated:now-(i+1)*day,version:1}))
  const tickets=[], threads={}
  for(const [i,[subject,text,status,department,reply]] of [
    ['实例网络延迟排查','近两天晚间访问有间歇性延迟，请协助检查线路。','待客户回复','技术支持','已检查节点状态，未发现异常。麻烦提供大致发生时间和访问地区，我们会继续核对线路。'],
    ['购买周期与续费价格','月付实例到期前能否改为年付？','待处理','售前咨询'],
    ['核对上月订单明细','账单中的订单明细在哪里查看？','已关闭','订单与财务','可以在我的钱包中选择月度账单，按月份核对收支明细。'],
    ['变更带宽咨询','希望确认配置变更的计费周期。','处理中','售前咨询'],
    ['服务器镜像选择','需要使用 Debian 系统，如何选择版本？','待处理','技术支持'],
  ].entries()){
    const id='T'+(26081-i), created=now-(i+1)*3600000, updated=created+900000
    tickets.push({id,userId:i<3?db.account:'U1000'+(i+1),subject,department,urgency:i===4?'紧急':'普通',status,related:i===0?db.resources[0]?.id||'':'',created,updated,version:1,assignee:status==='待处理'?'':'admin',answered:reply?updated:0})
    threads[id]=[{source:'user',created,message:text}]
    if(reply)threads[id].push({source:'staff',message:reply,created:updated})
    if(status==='已关闭')threads[id].push({source:'event',message:'用户 · 关闭工单',created:updated})
  }
  return {seed:db.seed,plugins,items,tickets,threads,read:[],audit:[]}
}
function persist(){try{sessionStorage.setItem(key,JSON.stringify(local))}catch{}}
export function sampleDesk(db,staff=false){
  if(!local)try{local=JSON.parse(sessionStorage.getItem(key))}catch{}
  if(!local||local.seed!==db.seed){local=seed(db);persist()}
  const {plugins,items,tickets,read}=local
  return clone({plugins,read,tickets:tickets.filter(t=>staff||t.userId===db.account),
    items:items.filter(i=>staff||i.kind!=='quick'&&i.status==='发布'&&plugins[i.kind].enabled)})
}
export function sampleEvents(){return local?.audit||[]}
export function sampleThread(id,staff){
  const t=local.tickets.find(t=>t.id===id)
  if(!t||!staff&&t.userId!=='U10001')throw Error('工单不存在')
  return clone(local.threads[id].filter(m=>staff||m.source!=='note'))
}
export function simulate(staff,path,v){
  const now=Date.now(), k=path.split('/')[1]
  let id=k
  if(path==='messages/read'){
    local.read=[...new Set([...v.ids,...local.read])].slice(0,500)
  }else if(path==='tickets'){
    if(!local.plugins.support.enabled)throw Error('暂未开放新工单')
    id=ident('T')
    const {subject,department,urgency,related,message}=v
    local.tickets.unshift({id,userId:'U10001',subject,department,urgency,related,status:'待处理',version:1,created:now,updated:now,assignee:'',answered:0})
    local.threads[id]=[{created:now,source:'user',message}]
  }else if(path.startsWith('tickets/')){
    const t=local.tickets.find(x=>x.id===k&&(staff||x.userId==='U10001'))
    if(!t||t.version!==v.version)throw Error('工单状态已更新，请刷新')
    const {action}=v
    if(!staff&&['note','claim'].includes(action))throw Error('无操作权限')
    if(action==='note')local.threads[k].push({source:'note',message:v.message,created:now})
    else{
      if(staff&&['claim','reply'].includes(action))t.assignee='admin'
      if(action==='reopen')t.assignee=''
      if(action==='reply'&&staff&&!t.answered)t.answered=now
      t.status=({reply:staff?'待客户回复':'待处理',claim:'处理中',close:'已关闭',reopen:'待处理'})[action]
      t.updated=now
      t.version++
      local.threads[k].push({source:action==='reply'?(staff?'staff':'user'):'event',message:action==='reply'?v.message:(staff?'客服':'用户')+' · '+({close:'关闭工单',claim:'接单',reopen:'重新打开工单'})[action],created:now})
      local.tickets.sort((a,b)=>b.updated-a.updated)
    }
  }else if(staff&&path==='content'){
    id=v.id||ident('K')
    local.items=[{...clone(v),id,version:(v.version||0)+1,updated:now},...local.items.filter(i=>i.id!==id)]
  }else if(staff&&path.startsWith('plugins/')){
    local.plugins[k]={...clone(v),version:v.version+1}
  }else throw Error('不支持此操作')
  if(path!=='messages/read')local.audit.unshift({id:ident('E'),time:now,actor:staff?'体验管理员':'体验用户',target:id,action:path==='content'?'更新内容':path.startsWith('plugins/')?'插件配置':'工单操作',detail:v.status||v.action||''})
  persist()
  return {id}
}
