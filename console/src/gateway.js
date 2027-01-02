import { createPricing } from './salesPrice'
import { titles } from './model'
import { rank } from './selection'
import { messages } from './service/desk'
import { api, uuid } from './api'

const id = encodeURIComponent
export const commands = { start: '开机', stop: '关机', reboot: '重启', sync: '同步状态' }
async function load() { return normalize(await api("/console")) }
export function normalize(db) {
  for (const key of ['offers','resources','orders','cart','flows','operations','tickets','notices','logs'])
    db[key] ??= []
  db.user ||= db.email
  if(db.desk){db.tickets=db.desk.tickets;db.notices=messages(db)}
  const byId=new Map(db.offers.map(o=>[o.id,o]))
  for(const r of db.resources){
    const offer=byId.get(r.offerId)
    r.productCategory=r.category || offer?.category || titles[r.family] || titles[offer?.family] || titles[r.type] || '其他产品'
  }
  const plans = db.offers.filter(o => o.periods.length).sort(rank)
  db.catalog = { rcs: {
    id: 'rcs', title: '云服务器', plans,
    description: plans[0]?.description || '按地域和规格选购云服务器',
  } }
  return db
}
async function quote({ offerId, version, period, options, ipCount, dataDisks, trafficPackGB, quantity, name, customerTrial, instanceId }) {
  const path = instanceId ? '/instances/' + id(instanceId) + '/renewal-quotes' : '/quotes'
  return api(path, { offerId, version, period, options, ipCount, dataDisks, trafficPackGB, quantity, name, customerTrial, instanceId })
}
function request(action, d) {
  const coupon=d.couponCode?.trim() ? {couponCode:d.couponCode.trim()} : {}
  switch (action) {
    case '修改资源名称': return ['/instances/' + id(d.id) + '/name', { name:d.name }, 'PATCH']
    case '更新账户': return ['/me', { name: d.user.trim(), username:d.username, phone:d.phone }, 'PATCH']
    case '保存购物车': return ['/cart/lines', { quoteId: d.quoteId, cartId: d.cartId }]
    case '移出购物车': return ['/cart/lines/' + id(d.id), {}, 'DELETE']
    case '下单': return ['/orders', { quoteId: d.quoteId, afterAck:d.afterAck, ...coupon }]
    case '购物车结算': return ['/orders', { afterAck:d.afterAck, cartIds: d.cartIds, cartQuoteIds: d.cartQuoteIds, ...coupon }]
    case '支付订单': return ['/orders/' + id(d.id) + '/pay', {}]
    case '取消订单': return ['/orders/' + id(d.id) + '/cancel', {}]
    case '自有实例续费': return ['/instances/'+id(d.id)+'/stock-renew',{before:d.before,rate:d.rate,confirmed:true}]
    case '实例操作':
      if (Object.hasOwn(commands, d.action)) return ['/instances/' + id(d.id) + '/actions', { action: d.action }]
  }
  throw Error('不支持此操作')
}
export function createGateway() {
  // Retain keys only for ambiguous outcomes, scoped to this login.
  const retries = new Map()
  async function execute(action, data) {
    if (action === '调整数量') {
      const q = await quote(data)
      if (!q.quoteId || !(q.expiresAt > Date.now()) || q.quantity !== data.quantity) throw Error('请重新确认数量')
      data = { quoteId: q.quoteId, cartId: data.cartId }
      action = '保存购物车'
    }
    const [path, body, method] = request(action, data)
    const intent = JSON.stringify([path, body, method])
    const key = retries.get(intent) || uuid()
    let response
    try {
      response = await api(path, body, method, key)
      retries.delete(intent)
    } catch (e) {
      if (!e.status || e.status >= 500) retries.set(intent, key)
      else retries.delete(intent)
      throw e
    }
    const snapshot = await load().catch(() => null)
    return { snapshot, result: response.id || true }
  }
  async function metrics(query) {
    // Monitor consumes an instance time series. The runtime endpoint returns a snapshot.
    try {
      const snapshot = await api('/metrics')
      return query?.id ? (Array.isArray(snapshot) ? snapshot : []) : snapshot
    } catch { return query?.id ? [] : {} }
  }
  return { load, execute, quote, pricing:createPricing(), metrics }
}
