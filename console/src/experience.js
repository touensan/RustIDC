import {siteName as defaultSiteName} from './brand.js'
// The visitor never acquires an account or a session on the server. Only public
// offers and transient prices leave this tab. Operations are local to the tab.
import { sampleDesk, sampleEvents } from './service/desk'
import { api, uuid } from './api'
import { day } from './model'
import { commands, normalize } from './gateway'

const key = 'rustidc-guest-1'
const ident = prefix => prefix + uuid().replaceAll('-', '').slice(0, 10).toUpperCase()
const copy = value => JSON.parse(JSON.stringify(value))
const names = '林知夏 陈屿 沈清禾 陆川 程子墨 方嘉宇 苏言 顾远 宋知行 韩悦 许青 彭文涛 温小满 江晨 林予安 唐月 叶清 汪洋 方如一 楚宁 梁景 宋时 陈新 冯晓 周帆 陶然'.split(' ')
const number = i => 'U' + (10001 + i)
let tab, plans = [], sample = []
async function load() {
  const data = await api('/public/offers')
  plans = data.offers.slice().sort((a,b) => a.periods[0].price - b.periods[0].price)
  sample = plans.filter(p=>!p.configurable && p.supplier!=='rainyun')
  const version = JSON.stringify(sample.map(o => [o.id,o.version]))
  if (!tab) {
    try { tab = JSON.parse(sessionStorage.getItem(key)) } catch {}
  }
  if (tab?.version !== version || !tab?.orders || !tab?.resources) tab = seed(version)
  expire(tab)
  persist()
  return snapshot()
}
function persist() {
  try { sessionStorage.setItem(key,JSON.stringify(tab)) } catch {}
}
function snapshot() {
  return normalize(copy({ ...tab, desk: sampleDesk(tab), version: 1, offers: plans, admin:false, visitor:true,
    purchaseEnabled:true, role:'体验用户', funding:'仅用于体验，余额和订单不会计入正式账户。' }))
}
function line(plan, name) {
  const p = plan.periods[0]
  return { offerId:plan.id, offerName:plan.name, type:'rcs', name, period:p.code,
    quantity:1, unitRecurring:p.price, unitSetup:0, amount:p.price, summary:plan.spec,
    quoteId:ident('Q'), region:plan.region, image:'Debian 12', version:plan.version,
    options:Object.fromEntries(plan.options.map(o => [o.key,o.default])) }
}
function order(items, created, userId) {
  return { id:ident('B'), type:'rcs', kind:items[0].instanceId?'续费':'新购', userId, items, created,
    expires:created+86400000, amount:items.reduce((n,x)=>n+x.amount,0), name:items[0].name,
    held:0,captured:0,released:0,resource:items[0].instanceId,resourceIds:[],status:'待支付',payAllowed:true }
}
function machine(item, created, expires, n) {
  return { ...item, id:ident('I'), quantity:1, ip:'192.0.2.'+(10+n%230), created, expires,
    status:'运行中', spec:item.summary, syncedAt:Date.now(), capabilities:['sync','renew','start','stop','reboot'] }
}
function paid(o, ids, time) {
  Object.assign(o,{ paid:time, captured:o.amount, status:'已支付', payAllowed:false, resourceIds:ids, resource:ids[0] })
}
function seed(version) {
  const now=Date.now(), account=number(0)
  const db={ version,account,accountNo:10001,user:names[0],email:'guest@example.test',created:now-120*day,
    frozen:0,balance:120000,orders:[],resources:[],cart:[],flows:[],operations:[],seed:now }
  db.flows.push({id:ident('L'),kind:'人工充值',name:'体验余额',amount:db.balance,balance:db.balance,
    time:now-31*day,deltaFrozen:0,frozen:0})
  if (!sample.length) return db
  for (const [i,name] of ['gateway-sz','data-01','worker-02','web-sh','backup-01'].entries()) {
    const item=line(sample[i%sample.length],name)
    const created=now-[27,18,11,4,1][i]*day, o=order([item],created,account)
    const r=machine(item,created,created+30*day,i)
    if(i===2)r.status='已关机'
    paid(o,[r.id],created+30000)
    db.resources.unshift(r)
    db.orders.unshift(o)
    debit(db,o)
  }
  db.orders.unshift(order([line(sample[0],'dev-sz')],now-220000,account))
  return db
}
function debit(db,o) {
  db.balance-=o.amount
  db.flows.unshift({id:ident('L'),kind:o.kind,name:o.name,amount:-o.amount,balance:db.balance,orderId:o.id,time:o.paid,deltaFrozen:0,frozen:0})
}
function expire(db) {
  for(const o of db.orders) if(o.status==='待支付' && o.expires<=Date.now()) {
    o.status='已过期'
    o.payAllowed=false
  }
}
function pay(db,o) {
  if (!o?.payAllowed || db.balance<o.amount) throw Error('订单已失效或体验余额不足')
  const ids=[], now=Date.now()
  for (const item of o.items) {
    const plan=plans.find(p=>p.id===item.offerId)
    const period=plan?.periods.find(p=>p.code===item.period)
    if (!period) throw Error('配置已过期，请重新选购')
    const extend=from=>{const d=new Date(Math.max(now,from));d.setMonth(d.getMonth()+period.months);return +d}
    if(item.instanceId){
      const r=db.resources.find(r=>r.id===item.instanceId)
      if(!r)throw Error('实例已失效')
      r.expires=extend(r.expires)
      r.period=item.period
      ids.push(r.id)
    } else for(let j=0;j<item.quantity;j++) {
      const r=machine(item,now,extend(now),db.resources.length)
      if(item.quantity>1)r.name+='-'+(j+1)
      db.resources.unshift(r)
      ids.push(r.id)
    }
  }
  paid(o,ids,now)
  debit(db,o)
}

export function visitorGateway() {
  const quotes=new Map()
  async function quote({ offerId,version,period,quantity,options,ipCount,dataDisks,trafficPackGB,customerTrial,instanceId,name }) {
    const q=await api('/public/quote',{ offerId,version,period,quantity,options,ipCount,dataDisks,trafficPackGB,customerTrial,name:'preview' })
    q.name=name
    if(instanceId)q.instanceId=instanceId
    for(const [id,line] of quotes) if(line.expiresAt<=Date.now())quotes.delete(id)
    quotes.set(q.quoteId,q)
    return q
  }
  async function execute(action,d) {
    let result=true
    const db=copy(tab)
    expire(db)
    const target=db.orders.find(x=>x.id===d.id)
    if(action==='调整数量')d={...await quote(d),cartId:d.cartId}
    switch(action) {
      case '修改资源名称': db.resources.find(r=>r.id===d.id).name=d.name;break
      case '更新账户':
        db.user=d.user.trim()||db.user
        break
      case '调整数量':
      case '保存购物车': {
        const q=quotes.get(d.quoteId)
        if(!q||q.expiresAt<=Date.now())throw Error('请重新确认价格')
        db.cart=db.cart.filter(x=>x.cartId!==d.cartId)
        db.cart.unshift({...q,cartId:d.cartId||ident('C')})
        break
      }
      case '移出购物车': db.cart=db.cart.filter(x=>x.cartId!==d.id);break
      case '下单':
      case '购物车结算': {
        const items=d.cartIds?db.cart.filter(x=>d.cartIds.includes(x.cartId)):[quotes.get(d.quoteId)]
        if(!items.length||items.some(x=>!x||x.expiresAt<=Date.now()))throw Error('请重新核对商品金额')
        const o=order(items,Date.now(),db.account)
        db.orders.unshift(o)
        db.cart=db.cart.filter(x=>!items.includes(x))
        result=o.id
        break
      }
      case '支付订单': pay(db,target);break
      case '取消订单':
        if(!target?.payAllowed)throw Error('订单状态已更新')
        Object.assign(target,{status:'已取消',payAllowed:false})
        break
      case '实例操作': {
        const r=db.resources.find(x=>x.id===d.id)
        if(!r?.capabilities.includes(d.action))throw Error('暂不支持此操作')
        if(d.action!=='sync')r.status=d.action==='stop'?'已关机':'运行中'
        r.syncedAt=Date.now()
        db.operations.unshift({id:ident('A'),instanceId:r.id,action:commands[d.action],status:'已完成',message:'体验操作',created:r.syncedAt})
        break
      }
      default: throw Error('请登录后操作')
    }
    tab=db
    persist()
    return {snapshot:snapshot(),result}
  }
  return {load,execute,quote,metrics:async()=>[],visitor:true}
}

// Admin preview builds a separate view model. Never fetch privileged data here.
export async function visitorAdmin() {
  const guest=await load()
  const t=tab.seed
  const offers=sample.map((p,i)=>({...p,pid:String(8101+i),cost:Math.round(p.periods[0].price/1.3),
    mode:'markup',renewMode:'markup',value:3000,renewValue:3000,active:true}))
  const users=[],orders=[],instances=[],jobs=[],credits=[],audit=[],ledger=[],bills=[]
  const record=(action,target,detail,time)=>audit.push({action,target,detail,time,actor:'体验管理员',id:'E'+(audit.length+101)})
  for (let i=0;i<names.length;i++) {
    const id=number(i)
    const created=i?t-(2+i*3)*day:guest.created
    const name=i?names[i]:guest.user
    const amount=i?10000+(i%6)*5000:120000
    const user={id,name,created,balance:amount,frozen:0,role:'user',email:i?'cloud'+(100+i)+'@example.test':guest.email}
    const credit={id:'C'+(30001+i),userId:id,amount,kind:i%4===2?'赠送':'人工充值',time:i?created+30000:guest.flows.at(-1).time,reference:'BY-'+(67001+i),reason:'体验账户入账'}
    credits.push(credit)
    if(i===0) {
      orders.push(...guest.orders)
      user.balance=guest.balance
      instances.push(...guest.resources.map(r=>({...r,userId:id})))
      ledger.push(...guest.flows.map(f=>({...f,userId:id})))
    } else {
      ledger.push({...credit,id:'L'+credit.id,name:credit.reason,balance:amount,deltaFrozen:0,frozen:0})
      if(sample.length && i%5!==0) {
        const item=line(sample[i%sample.length],['web','mysql','cache','worker'][i%4]+'-'+(100+i))
        const at=t-i*0.8*day
        item.quoteId='Q'+(50001+i)
        const o=order([item],at,id)
        o.id='B'+(20261001+i)
        if(i%7===0)Object.assign(o,{status:'已取消',payAllowed:false})
        else if(i%6===0)Object.assign(o,{status:'核对中',held:o.amount,payAllowed:false})
        else if(i%4===0)Object.assign(o,{status:'已过期',payAllowed:false})
        else {
          const r=machine(item,at,at+30*day,80+i)
          r.id='I'+(60001+i)
          r.userId=id
          if(i%9===0)r.status='已暂停'
          instances.push(r)
          paid(o,[r.id],at+15000)
        }
        user.frozen=o.held
        user.balance-=o.captured+o.held
        if(o.held||o.captured) ledger.push({id:'L'+o.id,time:at+15000,userId:id,orderId:o.id,kind:o.held?'冻结':'新购',
          name:item.name,amount:-o.captured,balance:user.balance,deltaFrozen:o.held,frozen:o.held})
        orders.push(o)
      }
    }
    users.push(user)
    record('登记入账',credit.id,name+' · '+credit.kind,credit.time)
  }
  for(const o of orders) {
    const done=o.status==='已支付'
    o.cost=done?Math.round(o.amount/1.3):0
    bills.push({...o,orderId:o.id,total:o.amount,applied:o.captured,cancelled:['已取消','已过期'].includes(o.status)?o.amount:0})
    record('创建订单',o.id,o.name,o.created)
    const count=o.items.reduce((s,x)=>s+x.quantity,0)
    for(let i=0;i<count;i++) {
      const status=done?'done':o.held?'review':o.status==='待支付'?'unpaid':'cancelled'
      jobs.push({id:'J'+o.id.slice(1)+'-'+(i+1),userId:o.userId,orderId:o.id,updated:o.paid||o.created,
        externalId:done?'MF'+o.id.slice(1)+'-'+(i+1):'',instanceId:o.resourceIds[i],cost:Math.round(o.amount/1.3/count),
        step:done?o.kind:o.held?'付款待确认':o.status,status,supplierPaid:done,overdue:!!o.held,error:o.held?'等待上游确认付款结果':''})
    }
  }
  const total=(key)=>orders.reduce((s,r)=>s+r[key],0)
  for(const rows of [orders,credits,audit,ledger,instances,jobs,bills]) rows.sort((a,b)=>(b.time||b.updated||b.created)-(a.time||a.updated||a.created))
  const catalog=offers.map(o=>({name:o.name,pid:o.pid,type:'dcimcloud',group:defaultSiteName + ' · 内测云服务器'}))
  const rain=plans.filter(p=>p.configurable || p.supplier==='rainyun').map((p,i)=>({...p,supplier:'rainyun',pid:'预览-'+(i+1),cost:p.periods[0].price,mode:'retail',renewMode:'retail',value:0,renewValue:0,active:true}))
  offers.push(...rain)
  return {rain:{items:rain,configured:rain.length>0,total:rain.length},desk:sampleDesk(tab,true),users,orders,instances,jobs,offers,credits,audit:[...sampleEvents(),...audit],ledger,bills,catalog,discrepancies:[],
    stats:{sales:total('captured'),cost:total('cost'),held:total('held'),pendingPaid:0,orders:orders.length,users:users.length,offers:offers.length},
    supplierProfiles:{rainyun:{name:'示例服务商 A'},primary:{name:'示例服务商 B'}},
    provider:{name:'示例服务商 B',configured:!!sample.length,internal:true,total:catalog.length,reported:catalog.length},
    funding:'体验数据仅保存在当前标签页，未接入实际收款。'}
}
