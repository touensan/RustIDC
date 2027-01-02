import { localizedMatch } from './i18n'
export const categories = ['云服务器','显卡云电脑','游戏云','物理机','对象存储','云应用','域名注册','SSL 证书','雨点','AI 模型']
export const unique = values => [...new Set(values.filter(Boolean))]
export function families(plans) {
  const values = unique(plans.map(o => o.category))
  return [...categories.filter(c => values.includes(c)), ...values.filter(c => !categories.includes(c))]
}
export const soldOut = item => item?.soldOut === true || item?.stock != null && item.stock <= 0
export const hasRoom = (item, quantity=1) => !!item && !soldOut(item) && (item.stock == null || item.stock >= quantity)
// Shared by the catalog, search, route selector and model cards. A sold-out
// offer or a metered item must not set the advertised starting price.
export const entryPrice=o=>!soldOut(o) && !o.metered && o.periods?.[0]?.price>0 ? o.periods[0].price : Infinity
// Cheapest first, then the smaller machine. A recommendation never moves a card.
const size=o=>{
  const m=o.spec?.match(/([.\d]+)\s*核\s*·\s*(?:内存\s*)?([.\d]+)\s*GB/i)
  return m?[+m[1],+m[2]]:[0,0]
}
export const bySize=(a,b)=>{
  const [x,y]=[size(a),size(b)]
  return x[0]-y[0]||x[1]-y[1]
}
export const byEntry=(a,b)=>{
  const [x,y]=[entryPrice(a),entryPrice(b)]
  return Number(soldOut(a))-Number(soldOut(b)) || (x===y?0:x-y) || bySize(a,b)
}
export const stockLabel=o=>soldOut(o)?'暂时缺货':!(o?.stock>0)?'有货':o.stock<=20?'仅剩 '+o.stock:'库存 '+o.stock
export function rank(a,b) {
  const order = o => (soldOut(o) ? 100 : 0) + (o.metered ? 50 : 0) +
    (o.family === 'rcs' ? o.zone==='cn-hk1' ? (o.group==='香港二区' ? -1 : 0) : o.zone==='cn-sq1' ? 1 : 2 : o.family ? 5 : 3)
  return (a.afterSale||b.afterSale?byEntry(a,b):0) || order(a)-order(b) || byEntry(a,b) || a.name.localeCompare(b.name,'zh-CN')
}
export const matches = (o,q) => localizedMatch([o.name,o.spec,o.group,o.category,o.region,o.line,o.machine,o.description].join(' '),q)
export const chargeName = key => ({package:'不限流量',package_traffic:'流量叠加',elastic:'固定计费',elastic_dynamic:'动态计费'})[key] || ''
export const isLive = o => ['rcs','rgs','rbm','ros'].includes(o?.family)
export const isRain = o => o?.configurable || __STAFF__ && o?.supplier === 'rainyun'
