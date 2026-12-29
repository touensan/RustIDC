import { domainLike, money, validDomain } from './model.js'

// All prices are integer fen. Bounds, rates and selectable options come from the catalog.
export const securityOptions = [
  { id: 'private', title: '仅管理端口', hint: '仅允许示例管理网段访问' },
  { id: 'web', title: 'Web 服务', hint: '额外开放 HTTP 与 HTTPS' },
  { id: 'closed', title: '暂不放行', hint: '开通后可在安全组中添加规则' },
]
export const terms = (p) => [1, 3, 6, 12].filter((n) => n % p.period === 0)
export const termLabel = (n) => n === 12 ? '1 年' : n + ' 个月'
export const periodName = (n) => n === 12 ? '年' : n === 3 ? '季' : '月'
export const bandwidths = (plan) => [0, 5, 10, 20].map((n) => parseInt(plan.band) + n)
export function billedSpec(p, item) {
  const plan = p.plans[item.plan]
  if (!p.customization) return plan
  const { bandwidthUnit, volumeUnit } = p.customization
  const bandwidth = item.bandwidth ?? parseInt(plan.band)
  const networkCost = (bandwidth - parseInt(plan.band)) * bandwidthUnit
  const volumeCost = (item.volume ?? 0) * volumeUnit
  return { ...plan, band: bandwidth + ' Mbps', networkCost, volumeCost, price: plan.price + networkCost + volumeCost }
}
export function quote(p, item) {
  const spec = billedSpec(p, item)
  const factor = item.months / p.period * (item.quantity || 1)
  const original = spec.price * factor
  const rate = !item.id && p.customization?.discounts[item.months] || 100
  const amount = Math.round(original * rate / 100)
  return {
    original, amount, discount: original - amount,
    base: p.plans[item.plan].price * factor,
    volumeFee: (spec.volumeCost || 0) * factor,
    networkFee: (spec.networkCost || 0) * factor,
  }
}
export function summary(p, item) {
  const spec = billedSpec(p, item)
  const fields = [['产品规格', spec.name + ' · ' + spec.cpu]]
  if (!domainLike(item.type)) {
    fields.push(['地域', [item.region, item.zone].filter(Boolean).join(' / ')])
    if (item.image) fields.push([p.id === 'rvh' ? '运行环境' : '系统镜像', item.image])
  }
  if (p.customization) {
    fields.push(['系统盘', spec.disk], ['数据盘', item.volume ? item.volume + ' GB SSD' : '未添加'],
      ['公网带宽', spec.band], ['安全组', securityOptions.find((o) => o.id === item.security)?.title || '默认安全组'])
  } else fields.push(['配置', spec.disk + ' · ' + spec.band])
  fields.push(['购买时长', termLabel(item.months)], ['续费方式', item.auto ? '自动续费' : '手动续费'])
  return fields
}
export function validateItem(p, item) {
  if (!p || !Number.isInteger(item.plan) || !p.plans[item.plan]) return '请选择可用的产品规格'
  if (!terms(p).includes(item.months)) return '请选择有效的计费周期'
  if (domainLike(p.id) && !item.name) return '请输入有效域名'
  if (!item.name || item.name.length > 64) return '请填写资源名称，最多 64 个字符'
  if (!Number.isInteger(item.quantity) || item.quantity < 1 || item.quantity > (p.id === 'rcs' && !item.id ? 10 : 1))
    return '购买数量不正确'
  if (item.id) return ''
  if (domainLike(p.id)) {
    const wildcard = p.id === 'ssl' && item.plan === 1
    const ok = wildcard ? item.name.startsWith('*.') && validDomain(item.name.slice(2)) : validDomain(item.name)
    if (!ok) return wildcard ? '请填写泛域名，如 *.example.com' : '请输入有效域名，如 www.example.com'
  } else if (!p.regions.includes(item.region) || !p.images.includes(item.image)) return '请选择有效的地域和镜像'
  if (p.customization) {
    if (!p.customization.zones.includes(item.zone)) return '请选择可用区'
    if (!p.customization.volumes.includes(item.volume)) return '请选择数据盘容量'
    if (!bandwidths(p.plans[item.plan]).includes(item.bandwidth)) return '带宽超出当前规格范围'
    if (!securityOptions.some((o) => o.id === item.security)) return '请选择安全组'
  }
  return ''
}
export function totals(lines) {
  const sum = (k) => lines.reduce((acc, item) => acc + item[k], 0)
  return { amount: sum('amount'), original: sum('original'), discount: sum('discount'), quantity: sum('quantity') }
}
export function lineTitle(p, item) {
  const spec = billedSpec(p, item)
  return [spec.name, spec.cpu, spec.disk, spec.band, item.volume ? '数据盘 ' + item.volume + ' GB' : ''].filter(Boolean).join(' · ')
}
export function chargeBreakdown(bill) {
  return [
    ['基础配置', bill.base], ['附加数据盘', bill.volumeFee], ['额外带宽', bill.networkFee], ['时长优惠', -bill.discount],
  ].filter(([, value]) => value).map(([text, value]) => [text, (value < 0 ? '−' : '') + '¥' + money(Math.abs(value))])
}
