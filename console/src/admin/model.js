import { orderStatus } from '../model'
export const historicStatus = value => ({ Active:'已生效', Pending:'待处理', Cancelled:'已取消', Suspended:'已暂停', '1':'已激活', '0':'未激活', '2':'已关闭' }[value] || value || '—')
export const money = n => Number.isSafeInteger(n) ? '¥' + (n / 100).toFixed(2) : '—'
export const time = ms => ms ? new Date(ms).toLocaleString('zh-CN', { hour12: false }) : '—'
export const options = list => list.map(value => ({ label: value, value }))
export const sum = (list, key) => list.reduce((total, item) => total + item[key], 0)
export const pending = job => ['待核对', '核对中', 'review', 'needs_review', 'manual_review'].includes(job.status)
export const jobState = job => pending(job) ? '待核对' : ({
  manual:'待人工开通', unpaid: '待支付', cancelled: '已取消', working: '处理中', ready: '等候处理', done: '已交付', released: '已释放',
})[job.status] || job.status
export const settlement = job => job.status==='manual'?'已冻结':job.supplierPaid ? (job.status === 'done' ? '已核销' : '已付待交付')
  : ['released', 'cancelled', 'unpaid'].includes(job.status) ? '未采购' : '待查证'
export const modes = { markup: '按比例加价', add: '固定加价', fixed: '固定售价' }
export function units(input) {
  const match = /^(\d+)(?:\.(\d{1,2}))?$/.exec(String(input).trim())
  if (!match) return null
  const n = Number(match[1] + (match[2] || '').padEnd(2, '0'))
  return Number.isSafeInteger(n) ? n : null
}
export function pricingUnits(input, mode) {
  const text = String(input).trim()
  if ((mode === 'markup' || mode === 'add') && /^-\d/.test(text)) {
    const n = units(text.slice(1))
    return n === null ? null : -n
  }
  return units(text)
}
export const payRate = bps => Number.isInteger(bps) ? bps / 100 + '%' + (bps === 7500 ? '（七五折）' : '') : '—'
export const applyRate = (fen, bps) => Math.ceil(fen * bps / 10000)
export function price(cost, mode, value) {
  if (![cost, value].every(Number.isSafeInteger)) return null
  if (mode === 'retail') return cost
  if (mode === 'markup') return Number((BigInt(cost) * (10000n + BigInt(value)) + 9999n) / 10000n)
  if (mode === 'add') return cost + value
  if (mode === 'fixed') return value
  return null
}
export const rule = (mode, value) => mode==='retail' ? '跟随目录与报价' : modes[mode] + ' ' + (mode === 'markup' ? value / 100 + '%' : money(value))
export const offerState = row => row.unavailable ? '需同步' : row.stale ? '需复核' : row.active ? '已上架' : '未上架'
export const columns = {
  catalog: ['上游商品', '分类 / 分组', '规格与库存', '对接状态'],
  offers: ['商品 / 版本', '分类 / 分组', '目录参考价', '新购 / 续费', '状态'],
  users: ['用户 / 编号', '邮箱 / 身份', '实例数', '订单数', '可用余额', '冻结金额', '注册时间'],
  bills: ['订单 / 创建时间', '客户', '项目', '账单金额', '已核销', '已取消', '订单状态'],
  ledger: ['流水 / 时间', '客户', '类型 / 项目', '资金变动', '冻结变动', '可用余额', '冻结余额'],
  orders: ['订单 / 创建时间', '客户 / 类型', '总额 / 冻结', '核销 / 释放', '采购成本', '状态'],
  jobs: ['采购任务 / 订单', '上游单号 / 实例', '成本 / 结算', '状态 / 步骤', '更新时间', '异常信息'],
  instances: ['实例 / 编号', '客户', '区域 / IP', '规格', '状态', '到期 / 同步'],
  credits: ['入账流水 / 时间', '客户', '类型', '金额', '凭证编号', '原因'],
  audit: ['审计编号 / 时间', '操作人', '操作', '对象', '详情'],
}
export function cells(key, r, customer, imported) {
  switch (key) {
    case 'catalog': return [[r.name, '编号 ' + r.pid], [r.category||'云服务器',r.group], [r.spec||'云服务器',r.stock==null?'以供应商为准':'库存 '+r.stock], imported.has(r.pid) ? '已对接' : '未对接']
    case 'offers': return [[r.name, (r.supplier==='rainyun'?'雨云':'魔方财务')+' · '+r.pid+' · v'+r.version], [r.category,r.group], r.metered?'仅展示':money(r.cost), [rule(r.mode, r.value), rule(r.renewMode, r.renewValue)], offerState(r)]
    case 'users': return [[r.name, r.id], [r.email, r.role === 'admin' ? '管理员' : '普通用户'], r.instances, r.orders, money(r.balance), money(r.frozen), time(r.created)]
    case 'bills': return [[r.orderId, time(r.created)], [customer, r.userId], r.name, money(r.total), money(r.applied), money(r.cancelled), orderStatus(r.status)]
    case 'ledger': return [[r.id, time(r.time)], [customer, r.userId], [r.kind, r.name], money(r.amount), money(r.deltaFrozen), money(r.balance), money(r.frozen)]
    case 'orders': return [[r.id, time(r.created)], [customer || r.userId, r.userId + ' · ' + r.kind], [money(r.amount), '冻结 ' + money(r.held)], [money(r.captured), '释放 ' + money(r.released)], money(r.cost), orderStatus(r.status)]
    case 'jobs': return [[r.id, r.orderId], [r.externalId, r.instanceId], [money(r.cost), settlement(r)], [jobState(r), r.step], [time(r.updated),r.overdue ? '冻结超时' : ''], r.error]
    case 'instances': return [[r.name, r.id], [customer, r.userId], [r.region, r.ip], r.spec, r.status, [time(r.expires), time(r.syncedAt)]]
    case 'credits': return [[r.id, time(r.time)], [customer, r.userId], r.kind, money(r.amount), r.reference, r.reason]
    case 'audit': return [[r.id, time(r.time)], r.actor, r.action, r.target, r.detail]
  }
}
