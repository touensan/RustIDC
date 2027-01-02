// Shared display rules. Money is in CNY minor units and timestamps in milliseconds.
export const day = 86400000
export const money = (n) =>
  (n / 100).toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
export const date = (n) => new Date(n).toLocaleDateString('sv-SE')
export const time = (n) => date(n) + ' ' + new Date(n).toTimeString().slice(0, 5)
export function monthlyExpenses(flows, now) {
  const month = date(now).slice(0, 7)
  return flows.filter((flow) => flow.amount < 0 && flow.kind !== '冲正' && date(flow.time).startsWith(month))
}
export function expenseGroups(rows, orders) {
  const index = new Map(orders.map((order) => [order.id, order]))
  const groups = new Map()
  for (const flow of rows) {
    if (flow.amount >= 0 || flow.kind === '冲正') continue
    const order = index.get(flow.orderId)
    const name = titles[order?.type] || flow.kind || '其他消费'
    groups.set(name, (groups.get(name) || 0) - flow.amount)
  }
  return Array.from(groups, ([name,value]) => ({ name,value })).sort((a,b) => b.value - a.value)
}
export const days = (r) => Math.ceil((r.expires - Date.now()) / day)
export const expiring = (r) => !!r.expires && days(r) <= 7
export const live = (r) => ['已激活', '运行中', '已连接', '已签发', '已部署', '正常', '已开启'].includes(r.status)
export const color = (r) => (live(r) ? 'success' : r.status === '待验证' ? 'warning' : 'default')
// 退款后后端保存的是英文状态，显示时统一换成中文。
export const orderStatus = (value) => ({ partial_refund: '部分退款', refunded: '已退款' }[value] || value)
export const field = (label, value) => ({ label, value })
export const titles = {
  hosting:'网站主机',promotion:'推广中心',exchange:'交易市场',developer:'API 管理',
  home: '控制台概览',
  all: '全部资源',
  rcs: '云服务器',
  gpu: '显卡云电脑',
  rvh: '虚拟主机',
  domain: '域名管理',
  ssl: 'SSL 证书',
  cdn: '内容分发 CDN',
  rgs: '游戏云',
  rbm: '物理机',
  app: '云应用',
  finance: '费用中心',
  help: '帮助中心',
  tickets: '工单中心',
  logs: '操作日志',
  catalog: '全部产品',
  create: '订购产品',
  order: '确认订单',
  messages: '消息中心',
  account: '我的主页',
  cart: '购物车',
}
export const icons = {
  hosting:'Internet',promotion:'Share',exchange:'Cart',developer:'Secured',
  home: 'Dashboard',
  all: 'Layers',
  rcs: 'Server',
  gpu: 'Desktop',
  rvh: 'Internet',
  domain: 'Earth',
  ssl: 'Certificate',
  cdn: 'Share',
  rgs: 'Gamepad',
  rbm: 'HardDiskStorage',
  app: 'App',
  finance: 'Wallet',
  help: 'Folder',
  tickets: 'Service',
  logs: 'History',
  messages: 'Notification',
  account: 'UserCircle',
  cart: 'Cart',
}
export const regions = ['华南 · 广州', '华东 · 上海', '华北 · 北京', '中国香港']
export const actions = {
  domain: '注册域名',
  ssl: '申请证书',
  rvh: '购买主机',
  gpu: '订购显卡云电脑',
  rcs: '订购云服务器',
  rbm: '订购物理机',
  rgs: '订购游戏云',
  app: '订购云应用',
  cdn: '添加加速域名',
}
export const domainLike = (t) => ['domain', 'ssl', 'cdn'].includes(t)
export const validDomain = (s) =>
  /^(?=.{3,253}$)(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63}$/i.test(s)
export const validIp = (s) =>
  s.split('.').length === 4 && s.split('.').every((x) => /^(0|[1-9]\d{0,2})$/.test(x) && +x <= 255)
export const device = (r) => ['rcs', 'gpu', 'rbm', 'rgs', 'app'].includes(r.type)
export const tabsFor = (r) => {
  const tabs = {
    domain: ['DNS 解析', '域名信息', '安全设置'],
    ssl: ['证书信息', '域名验证', '部署管理'],
    rvh: ['站点概览', '域名绑定', '数据库', '备份管理'],
    gpu: ['设备概览', '性能监控', '连接管理', '快照管理'],
    cdn: ['加速配置', '缓存规则'],
    rcs: ['实例概览', '性能监控', '安全组', '磁盘与快照'],
  }
  return [...(tabs[r.type] || ['实例概览', '性能监控', '快照管理']), '操作记录']
}
export function matches(pattern, domain) {
  return pattern === domain || (pattern.startsWith('*.') && domain.replace(/^[^.]+/, '*') === pattern)
}
