// 假接口。键是「方法 路径」，* 匹配一段。新接口在这里加一条即可，check.mjs 会列出漏掉的。
// 数据只放在当前标签页里：客户下的单，切到运营后台也能看到。关掉标签页或点「重置」就还原。
const STORE = 'rustidc-demo-__DEMO_REVISION__'
const fresh = () => Object.assign(seed(), { signed: {}, imp: null })
function restore() {
  try {
    const saved = JSON.parse(sessionStorage.getItem(STORE))
    if (saved && Date.now() - saved.at < 6 * HOUR) return saved.db
  } catch {}
}
let db = restore() || fresh()
function save() { try { sessionStorage.setItem(STORE, JSON.stringify({ at: Date.now(), db })) } catch {} }
const reset = () => { db = fresh(); save() }
// 运营后台和用户中心是两个页面，各自记住登录状态。
const workspacePage = location.pathname.startsWith('__DEMO_BASE__workspace')
// 从后台退出，或从「运营后台」入口进来，登录页填站长账号
let asking = !workspacePage && (new URLSearchParams(location.search).get('as') === 'admin' || db.pick)
const WORKSPACE = '__DEMO_BASE__workspace/#/admin'
const account = () => db.users.find(u => u.id === db.imp) || db.users[0]
const mine = rows => rows.filter(r => (r.userId || r.uid) === account().id)
const adminUser = () => ({ ...db.admin, workspace: WORKSPACE, workspaceLabel: '运营后台' })
function current() {
  if (workspacePage) return db.signed.admin ? adminUser() : null
  if (db.imp) return { ...account(), admin: false, impersonating: true, impersonationExpiresAt: db.impUntil }
  if (db.back && db.signed.admin) return adminUser()
  if (asking) return null
  return db.signed.user ? { ...account(), admin: false } : null
}
function login(v) {
  asking = db.pick = false
  if (location.search.includes('as=')) history.replaceState(null, '', location.pathname + location.hash)
  const name = String(v?.email || '').trim().toLowerCase()
  if ([db.admin.email, db.admin.username].includes(name)) { db.signed.admin = true; return adminUser() }
  db.signed.user = true
  return { ...db.users[0], admin: false }
}
const serial = prefix => prefix + String(Date.now()).slice(-7) + db.next++
const clone = value => JSON.parse(JSON.stringify(value))
const need = (row, text = '记录不存在') => { if (!row) fail(404, text); return row }
function fail(status, message, code = 'DEMO', details) { throw Object.assign(Error(message), { status, code, details }) }
const byId = (rows, id) => need(rows.find(x => String(x.id) === id))
const real = text => () => fail(422, '演示站不' + text + '，安装后可正常使用')
function paged(rows, v = {}) {
  const page = Number(v.page) || 1, size = Number(v.size || v.pageSize) || 10
  return { items: rows.slice((page - 1) * size, page * size), total: rows.length, page, size, pageSize: size }
}
const svgImage = text => 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="152" height="54"><rect width="152" height="54" fill="#eef4f3"/><text x="34" y="37" font-size="28" letter-spacing="6" fill="#143830" font-family="monospace">' + text + '</text></svg>')
const allOrders = () => [...db.orders, ...db.otherOrders].sort((a, b) => b.created - a.created)
const allInstances = () => [...db.resources, ...db.others]
const money = fen => '¥' + (fen / 100).toFixed(2)
function audit(action, target, detail = '') { db.audit.unshift({ id: serial('AU'), action, target, detail, actor: '演示站长', time: Date.now(), created: Date.now() }) }
function spend(amount, kind, name, orderId) {
  const me = account()
  if (me.balance - amount < 0) fail(422, '余额不足')
  me.balance -= amount
  const time = Date.now()
  db.flows.unshift({ id: serial('L'), amount: -amount, kind, name, orderId, time, created: time, userId: me.id, email: me.email, deltaFrozen: 0, frozen: 0, balance: me.balance, status: '已完成' })
}
// 客户只看得到这些字段，和正式站一致
const keep = (row, names) => Object.fromEntries(names.split(' ').filter(k => k in row).map(k => [k, row[k]]))
const shown = o => ({ ...keep(o, 'id name description region version stock periods options spec category group family line charge cpuLabel metered recommended requireKyc afterSale hardware configurable ipLimit purchaseNote'), soldOut: o.stock === 0 })
const owned = r => keep(r, 'id name offerId type family ipCount region line spec image created options quantity trafficBytes trafficUpdated trafficToday trafficReset status powerStatus capabilities period expires ip hostUser maintenance policy suspendReason afterSale dataDisks dataDiskSummary rate syncedAt active category productCategory lifecycle')
const shop = () => db.offers.filter(o => o.active)
const TERMS = [['monthly', '1 个月', 1, 1], ['quarterly', '3 个月', 3, .97], ['halfyear', '6 个月', 6, .94], ['annually', '1 年', 12, .85]]
const gigs = list => list.map(({ kind, gb }) => gb + ' GB ' + (kind === 'cloud-hdd' ? '大容量硬盘' : '云 SSD')).join('，')
function selection(o) {
  const h = o.hardware, system = { key: 'os', kind: 'select', label: '系统镜像', default: 'debian12', values: IMAGES }
  const address = { key: 'ip', kind: 'select', label: '公网 IP', default: h.ipRates[0].id, values: h.ipRates.map(({ id, label }) => ({ id, label })) }
  const disks = h.diskRates ? [
    { key: 'disk_type', kind: 'select', label: '系统盘类型', default: h.diskRates[0].id, values: h.diskRates },
    { key: 'add_disk_size', kind: 'range', label: '系统盘容量', default: '0', min: 0, max: h.diskRates[0].max - h.diskRates[0].base, step: 10, unit: 'GB', values: [] },
  ] : []
  return { version: o.version, ipLimit: o.ipLimit, dataDiskRates: h.dataDiskRates || [], periods: TERMS.map(([code, label, months]) => ({ code, label, months })), options: [system, ...disks, address] }
}
// 起价含默认 IP。换 IP、加 IP、扩容按月计入，再按周期打折。
function unitPrice(o, code, options = {}, ipCount = 1) {
  const [, , months, rate] = TERMS.find(t => t[0] === code) || TERMS[0], h = o.hardware, first = h.ipRates[0]
  const address = h.ipRates.find(x => x.id === options.ip) || first, disk = h.diskRates?.find(x => x.id === options.disk_type) || h.diskRates?.[0]
  const part = fen => Math.round(fen * months * rate), extra = Number(options.add_disk_size) || 0
  const charges = { package: part(o.periods[0].price), ip: part(address.fen * (address.id === 'nat' ? 1 : ipCount) - first.fen), expansion: disk ? part(disk.fen * extra) : 0 }
  if (charges.ip < 0) { charges.package += charges.ip; charges.ip = 0 }
  return { months, charges, amount: charges.package + charges.ip + charges.expansion }
}
function quote(v) {
  const o = need(db.offers.find(x => x.id === v.offerId && x.active), '商品已下架'), quantity = Number(v.quantity) || 1, packed = o.configurable
  if (!v.instanceId && o.stock < quantity) fail(422, '库存不足，请调整数量或更换规格', 'OUT_OF_STOCK')
  const fixed = o.periods.find(p => p.code === v.period) || o.periods[0]
  const unit = packed ? unitPrice(o, v.period, v.options, v.ipCount) : { months: fixed.months, charges: { package: fixed.price }, amount: fixed.price }
  const pack = packed && o.hardware.packs?.find(p => p.gb === v.trafficPackGB)
  const disks = packed && v.dataDisks?.length ? v.dataDisks : undefined
  const dataDiskAmount = disks ? disks.reduce((n, d) => n + d.gb * (o.hardware.dataDiskRates?.find(x => x.id === d.kind)?.fen || 0), 0) * unit.months * quantity : 0
  const amount = unit.amount * quantity + dataDiskAmount + (pack ? pack.fen * quantity : 0)
  const q = {
    quoteId: serial('Q'), offerId: o.id, offerName: o.name, version: o.version, name: v.name, instanceId: v.instanceId, period: packed ? (TERMS.find(t => t[0] === v.period) || TERMS[0])[0] : fixed.code, months: unit.months, quantity,
    options: v.options || {}, ipCount: v.ipCount, dataDisks: disks, dataDiskSummary: disks && gigs(disks), dataDiskAmount: dataDiskAmount || undefined, trafficPackGB: pack?.gb, trafficPackAmount: pack ? pack.fen * quantity : undefined,
    amount, listAmount: amount, unitRecurring: unit.amount, unitSetup: 0, payRateBps: 10000, charges: unit.charges, spec: o.spec, region: o.region, type: o.family, currency: 'CNY',
    afterSale: !v.instanceId && o.afterSale?.enabled ? { ...o.afterSale, monthlyGB: o.hardware.traffic || undefined } : undefined, expiresAt: Date.now() + 600000,
  }
  db.quotes[q.quoteId] = q
  return q
}
const line = q => {
  const o = db.offers.find(x => x.id === q.offerId)
  return { ...keep(q, 'offerId version period months options ipCount dataDisks dataDiskSummary dataDiskAmount trafficPackGB trafficPackAmount charges payRateBps afterSale instanceId quantity amount unitRecurring unitSetup'), name: q.name || o.name, offerName: o.name, type: o.family, listTotal: q.listAmount || q.amount, summary: o.spec, region: o.region, image: IMAGES.find(x => x.id === q.options?.os)?.label }
}
function createOrder(quotes, couponCode) {
  const now = Date.now(), items = quotes.map(line)
  for (const x of items) if (!x.instanceId) { const o = db.offers.find(o => o.id === x.offerId); if (o.stock < x.quantity) fail(422, '库存不足，请调整数量或更换规格'); o.stock -= x.quantity }
  let amount = items.reduce((n, x) => n + x.amount, 0), discountFen = 0
  const coupon = couponCode && db.promotion.coupons.find(c => c.code === couponCode && c.active && amount >= c.minOrderFen)
  if (coupon) { discountFen = coupon.valueNum; amount -= discountFen }
  const order = { id: serial('ORD'), userId: account().id, email: account().email, name: items[0].name + (items.length > 1 ? ' 等 ' + items.length + ' 项' : ''), type: items[0].type, kind: items[0].instanceId ? '续费' : '新购', status: '待支付', amount, discountFen, couponCode, listTotal: amount + discountFen, held: 0, captured: 0, released: 0, cost: Math.round(amount * .7), created: now, paid: null, expires: now + 7 * DAY, payAllowed: true, resourceIds: [], region: items[0].region, items }
  db.orders.unshift(order)
  return order
}
function pay(order) {
  if (order.status !== '待支付') fail(409, '订单状态已更新，请刷新')
  spend(order.amount, '核销', order.name + ' · ' + order.kind, order.id)
  if (order.host) { openHost(order); return { id: order.id, orderId: order.id, status: order.status } }
  Object.assign(order, { status: '已完成', captured: order.amount, paid: Date.now(), payAllowed: false })
  for (const item of order.items) {
    if (item.instanceId) {
      const r = byId(db.resources, item.instanceId)
      r.expires = Math.max(r.expires, Date.now()) + (item.months || 1) * 30 * DAY
      order.resourceIds.push(r.id)
      continue
    }
    const o = db.offers.find(x => x.id === item.offerId)
    if (!o) continue
    for (let n = 0; n < item.quantity; n++) {
      const now = Date.now(), policy = item.afterSale?.enabled, me = account()
      const r = {
        id: 'I' + (30900 + db.next++), userId: me.id, email: me.email, name: item.name + (item.quantity > 1 ? '-' + (n + 1) : ''), type: o.family, family: o.family, offerId: o.id, category: o.category, productCategory: o.category, quantity: 1,
        region: o.region, line: o.line, spec: o.spec, ip: '203.0.113.' + (10 + db.next % 200), created: now, expires: now + (item.months || 1) * 30 * DAY, rate: item.unitRecurring, status: '运行中', powerStatus: 'on', active: true, lifecycle: 'active',
        period: item.period, image: item.image || 'Debian 12', options: item.options, ipCount: item.ipCount, dataDisks: item.dataDisks, dataDiskSummary: item.dataDiskSummary, hostUser: /windows/i.test(item.image) ? 'Administrator' : 'root', supplier: o.supplier, policy: {}, suspendExempt: false, syncedAt: now,
        capabilities: ['renew', 'start', 'stop', 'reboot', 'sync', 'access', ...(o.configurable ? ['reset', 'reinstall'] : [])],
        ...(policy ? { afterSale: { ...item.afterSale, orderId: order.id, stage: 'window', deadline: now + item.afterSale.minutes * 60000, acceptedAt: now, confirmedAt: null } } : {}),
        ...(o.hardware?.traffic ? { trafficBytes: (policy ? 30 : o.hardware.traffic + (item.trafficPackGB || 0)) * 1073741824, trafficToday: 0, trafficUpdated: now, trafficReset: now + 30 * DAY } : {}),
      }
      db.resources.unshift(r)
      order.resourceIds.push(r.id)
    }
  }
  order.resource = order.resourceIds[0]
  const me = account()
  db.jobs.unshift({ id: serial('J'), orderId: order.id, unitNo: 1, status: 'done', supplierPaid: true, userId: me.id, email: me.email, created: Date.now(), updated: Date.now(), cost: order.cost, step: '', externalId: serial('UP'), instanceId: order.resource, error: '', overdue: false })
  return { id: order.id, orderId: order.id, status: order.status }
}
// 网站主机没有购物车，免费套餐下单即开通
function hostOrder(q) {
  const now = Date.now(), me = account(), o = db.hosting.offers.find(x => x.id === q.offerId)
  const order = { id: serial('ORD'), userId: me.id, email: me.email, name: q.name, type: 'native', kind: q.instanceId ? '续费' : '新购', status: '待支付', amount: q.amount, listTotal: q.amount, held: 0, captured: 0, released: 0, cost: 0, created: now, paid: null, expires: now + DAY, payAllowed: true, resourceIds: [], region: '海外', host: q, items: [{ name: q.name, offerName: q.name, type: 'native', quantity: 1, amount: q.amount, listTotal: q.amount, period: q.period + ' 天', summary: o.name, region: '海外' }] }
  db.orders.unshift(order)
  if (!q.amount) openHost(order)
  return { id: order.id, total: q.amount }
}
function openHost(order) {
  const q = order.host, o = db.hosting.offers.find(x => x.id === q.offerId), now = Date.now(), old = q.instanceId && host(q.instanceId), days = q.days || o.freeDays
  Object.assign(order, { status: '已完成', captured: order.amount, paid: now, payAllowed: false })
  if (old) return Object.assign(old, { expires: Math.max(old.expires, now) + days * DAY, state: 'running', reason: '' })
  const id = serial('NH'), { spec } = o
  o.available--
  db.hosting.hosts.unshift({ id, userId: order.userId, name: o.name, state: 'running', period: q.period, price: q.amount, expires: now + days * DAY, expiry: o.expiry, renew: o.renew, freeDays: o.freeDays, refund: o.refund, offerId: o.id, pending: null, task: 'create/done', reason: '', node: 'hk-web-1', hold: '', meter: { disk_bytes: 0, bytes: 0, gap: false }, limits: { diskBytes: spec.disk_bytes, trafficBytes: spec.traffic_bytes, domains: spec.domain_limit, mbps: spec.mbps, concurrency: 16 } })
  db.hosting.sites.unshift({ id, userId: order.userId, region: 'overseas', direct: true, alias: '192.0.2.201', entry: '', target: '', limit: spec.domain_limit, state: 'active', reason: '', audit: '正常', verify_status: 'unknown', domains: [] })
  order.resourceIds.push(id)
}
function deskFor(staff) {
  const d = clone(db.desk)
  if (!staff) {
    d.tickets = mine(d.tickets)
    d.items = d.items.filter(i => i.kind !== 'quick' && i.status === '发布' && d.plugins[i.kind].enabled)
  }
  return d
}
function ticket(staff, id, v) {
  const t = byId(db.desk.tickets, id), now = Date.now(), thread = db.threads[id]
  if (v.action === 'note') thread.push({ source: 'note', message: v.message, created: now })
  else {
    t.status = { reply: staff ? '待客户回复' : '待处理', claim: '处理中', close: '已关闭', reopen: '待处理' }[v.action] || t.status
    if (staff && v.action !== 'reopen') t.assignee = 'demo'
    t.updated = now
    t.version++
    thread.push(v.action === 'reply' ? { source: staff ? 'staff' : 'user', message: v.message, created: now }
      : { source: 'event', message: (staff ? '客服' : '用户') + ' · ' + ({ close: '关闭工单', claim: '接单', reopen: '重新打开工单' }[v.action] || '更新工单'), created: now })
  }
  return { id }
}
function series(base = .2) {
  return Array.from({ length: 73 }, (_, i) => {
    const wave = Math.sin(i / 7) * .12 + Math.sin(i / 2.3) * .05 + Math.exp(-((i - 48) ** 2) / 40) * .4
    return { time: Date.now() - (72 - i) * 1200000, a: Math.round(Math.max(.03, base + wave) * 85), b: Math.round(46 + wave * 30) }
  })
}
const summary = (scale = 1) => {
  const n = x => Math.round(x * scale)
  return { newSalesFen: n(386000), renewSalesFen: n(524000), totalSalesFen: n(910000), exchangeFeeFen: n(4200), rechargeFen: n(860000), refundFen: n(23600), procurementCostFen: n(602000), gatewayFeeFen: n(5100), commissionFen: n(18800), commissionReversedFen: n(900), netProfitFen: n(265600), orderCount: n(128), refundCount: Math.max(0, n(4)) }
}
const adminOverview = () => {
  const d = db.desk.tickets, instances = allInstances(), orders = allOrders()
  return {
    admin: true, serverTime: Date.now(), provider: { configured: true, name: '魔方财务（示例）', total: db.offers.filter(o => o.supplier === 'primary').length, lastSync: Date.now() - 5 * 60000, gates: { reviewersReady: true, primary: { stopped: !!db.stopped?.primary, balanceFen: 260000, checked: Date.now() - 90000, pendingFen: 0, dailyUsedFen: 5900 }, rainyun: { stopped: !!db.stopped?.rainyun, balanceFen: 41200, checked: Date.now() - 60000, pendingFen: 0, dailyUsedFen: 6900 } } },
    supplierProfiles: { primary: { name: '魔方财务（示例）', upstreamMinRateBps: 10000, version: 1 }, rainyun: { name: '雨云', upstreamMinRateBps: 10000, version: 1 }, ...(db.mofang ? { [MOFANG]: { name: db.mofang.name || '合作站点（示例）', upstreamMinRateBps: 10000, version: 1, connection: db.mofang } } : {}) },
    offers: db.offers, users: db.users, instances, credits: db.credits, ledger: db.flows, bills: [], jobs: db.jobs, audit: db.audit, recentOrders: orders.slice(0, 8), recentJobs: db.jobs, desk: deskFor(true), rain: { configured: true },
    channels: { epay: false, identity: false }, funding: '演示站不收款。安装后在这里填写对公账户或收款说明。',
    stats: { sales: 9104200, todaySales: 38600, monthSales: 910000, cost: 6020000, held: 12900, activeCustomers: db.users.length, activeInstances: instances.filter(r => r.active).length, anomalyCount: 0 },
    todos: { pendingRecharges: db.recharged.length, pendingRefunds: db.refunds.filter(r => r.status === 'pending').length, openPaymentExceptions: db.exceptions.filter(r => r.status === 'open').length, openTickets: d.filter(t => t.status === '待处理').length, breachedTickets: 0, pendingEnterpriseKyc: db.kyc.filter(k => k.status === 'pending').length, openSupplierAlerts: 0, pendingApplications: db.promotion.applications.length, pendingPayouts: db.promotion.payouts.length, pendingExchange: 0, pendingUpgrades: 0, pendingCancellations: db.cancellations.filter(c => c.status === 'pending').length, reclaimPending: 0, failedNotifications: db.deliveries.filter(x => x.status === 'failed').length, reviewJobs: db.jobs.filter(j => j.status === 'review').length, manualJobs: db.jobs.filter(j => j.status === 'manual').length, expiring7dInstances: instances.filter(r => r.expires - Date.now() < 7 * DAY).length },
    worker: { lastTickAt: Date.now() - 4000, ticksTotal: 86420, jobsProcessed: 1284, jobsFailed: 0, inFlightJobs: 1, lastSyncAt: Date.now() - 180000, lastSyncError: null },
  }
}
const records = {
  orders: allOrders, instances: allInstances, credits: () => db.credits, jobs: () => db.jobs, audit: () => db.audit, ledger: () => db.flows,
  invoices: () => allOrders().map(o => ({ id: 'B' + o.id, orderId: o.id, userId: o.userId, email: o.email, name: o.name, created: o.created, total: o.amount, applied: o.captured, cancelled: o.status === '已取消' ? o.amount : 0, status: o.status })),
}
function recordRows(kind, v) {
  const q = (v.q || '').toLowerCase(), stamp = r => r.created || r.time || r.updated, amount = r => r.amount ?? r.total ?? r.cost ?? 0
  const rows = need(records[kind])().filter(r => (!v.uid || r.userId === v.uid) && (!v.state || [r.status, r.kind, r.action].includes(v.state)) && (!v.from || stamp(r) >= v.from) && (!v.to || stamp(r) <= v.to) &&
    (!q || Object.values(r).some(x => ['string', 'number'].includes(typeof x) && String(x).toLowerCase().includes(q))))
  return rows.sort((a, b) => ({ oldest: stamp(a) - stamp(b), amount_desc: amount(b) - amount(a), amount_asc: amount(a) - amount(b) })[v.sort] ?? stamp(b) - stamp(a))
}
const customerRows = v => {
  const stat = u => ({ ...u, instances: allInstances().filter(r => r.userId === u.id).length, orders: allOrders().filter(o => o.userId === u.id).length })
  const all = db.users.map(stat), q = (v.query || '').toLowerCase()
  const test = { enabled: r => !r.disabled, disabled: r => r.disabled, points: r => r.points, admin: r => r.role === 'admin', user: r => r.role !== 'admin', frozen: r => r.frozen, instances: r => r.instances, empty: r => !r.orders, passed: r => r.id === 'U10005' }[v.filter]
  const rows = all.filter(r => v.origin !== 'legacy' && (!test || test(r)) && [r.id, r.name, r.email, r.phone].join(' ').toLowerCase().includes(q))
  if (v.sort) rows.sort((a, b) => (v.desc ? -1 : 1) * String(a[v.sort]).localeCompare(String(b[v.sort]), 'zh-CN', { numeric: true }))
  const { items, total } = paged(rows, v)
  return { rows: items, total, stats: { current: all.length, legacy: 0, holders: all.filter(r => r.instances).length, balance: all.reduce((n, r) => n + r.balance, 0), frozen: all.reduce((n, r) => n + r.frozen, 0) } }
}
const setting = key => v => { if (v) { Object.assign(db.settings[key], v); if ('version' in db.settings[key]) db.settings[key].version++ } return db.settings[key] }
const noRisk = { hasLossRisk: false, affectedCount: 0, samples: [], summary: '' }
const MOFANG = 'mf_' + 'd0'.repeat(12)
const host = id => byId(db.hosting.hosts, id)
const siteOf = id => byId(db.hosting.sites, id)
const ok = () => ({ ok: true })

const priceOf = (o, mode, value) => mode === 'fixed' ? value : mode === 'add' ? o.cost + value : mode === 'markup' ? Math.round(o.cost * (1 + value / 10000)) : o.periods[0].price
function saveHost(id, v) {
  const { offers } = db.hosting, old = offers.find(o => o.id === id), sold = old ? old.stock - old.available : 0
  const row = {
    id: old?.id || serial('H'), name: v.name, kind: v.kind, supplier: 'native', prices: v.prices, stock: v.stock, available: Math.max(0, v.stock - sold), target: v.target, active: v.active, visibility: v.visibility, version: (old?.version || 0) + 1, renew: v.renew, freeDays: v.freeDays, refund: v.refund, requireKyc: v.requireKyc, maxPerUser: v.maxPerUser, expiry: v.expiry,
    spec: { cpu_millis: v.cpu, memory_mib: v.memory, disk_bytes: v.disk * 1e6, traffic_bytes: v.traffic * 1073741824, mbps: v.mbps, concurrency: v.concurrency, domain_limit: v.domains, inode: v.inode },
  }
  if (old) Object.assign(old, row); else offers.push(row)
  audit('修改商品', v.name)
  return { id: row.id, message: '商品已更新' }
}
function finishImport() {
  const { fresh, publish, markupBps = 2000 } = db.importing
  for (const pid of fresh) {
    const x = db.rain.items.find(i => i.pid === pid), like = x && db.offers.find(o => o.supplier === 'rainyun' && o.zone === x.zone && o.spec === x.spec)
    if (!like) continue
    const price = Math.round(x.cost * (1 + markupBps / 10000) / 100) * 100
    db.offers.push({ ...clone(like), id: 'P' + serial('').padStart(32, '0'), pid, name: x.name, stock: x.stock || 5, active: !!publish, periods: [{ ...like.periods[0], price }], cost: x.cost })
  }
  Object.assign(db.trial.shelf, { running: false, checked: Date.now(), progress: { total: 0, done: 0 } })
  const shelf = db.offers.filter(o => o.supplier === 'rainyun')
  Object.assign(db.trial.shelf.result, { listed: shelf.filter(o => o.stock).length, empty: shelf.filter(o => !o.stock).length })
  db.importing = null
}

const routes = {
  // 登录与公开信息
  'GET auth/state': () => ({ user: current(), qq: { enabled: false, linked: false } }),
  'POST auth/login': login, 'POST auth/login/email': login, 'POST auth/register': login, 'POST auth/qq/login': login, 'POST auth/qq/register': login,
  'POST auth/logout': () => { if (workspacePage) { db.signed.admin = false; db.pick = true } else db.signed.user = false; return { ok: true } },
  'POST auth/challenge': () => ({ id: serial('CH'), kind: 'digits', length: 4, image: svgImage('2357') }), 'POST auth/challenge/verify': v => ({ id: v.id, answer: v.answer }),
  'POST me/challenge': v => ({ id: serial('CH'), kind: v.draft?.kind === 'slider' ? 'digits' : 'digits', length: 4, image: svgImage('2357') }), 'POST me/challenge/verify': v => ({ id: v.id, answer: v.answer }),
  'POST auth/login/email-code': real('发送邮件'), 'POST auth/register/email-code': real('发送邮件'), 'POST auth/password/reset-code': real('发送邮件'), 'POST auth/password/reset': real('重置密码'),
  'POST auth/qq/start': real('接入 QQ 登录'), 'POST auth/qq/bind': real('接入 QQ 登录'), 'POST auth/qq/unbind': real('接入 QQ 登录'), 'POST auth/impersonation/end': () => { db.imp = null; db.back = true; return ok() },
  'GET public/site': () => db.site, 'GET site': () => db.site, 'GET public/agreements': () => db.agreements, 'GET public/offers': () => ({ offers: shop().map(shown) }),
  'GET public/selection/*': (v, id) => selection(byId(shop(), id)), 'POST public/terms': v => { const o = byId(shop(), v.offerId); return { terms: Object.fromEntries(TERMS.map(([code]) => [code, unitPrice(o, code, v.options).amount])) } }, 'POST public/quote': quote, 'POST quotes': quote, 'POST public/i18n/*': () => ({}), 'POST admin/i18n/*': () => ({}),

  // 用户控制台
  'GET console': () => {
    const me = account(), rows = mine(allOrders())
    return { account: me.id, accountNo: me.accountNo, user: me.name, username: me.username, phone: me.phone, email: me.email, emailVerified: true, avatar: me.avatar, role: '普通用户', admin: false, created: me.created, purchaseEnabled: true, impersonating: !!db.imp, impersonationExpiresAt: db.imp ? db.impUntil : undefined, balance: me.balance, frozen: me.frozen, points: me.points, offers: shop().map(shown), resources: mine(allInstances()).map(owned), orders: rows.map(({ cost, ...o }) => o), flows: mine(db.flows), cart: db.imp ? [] : db.cart, operations: db.imp ? [] : db.operations, recharges: db.recharges, rechargeChannels: { offline: false, wechat: false, alipay: true }, alipay: false, logs: [], desk: deskFor(false), serverTime: Date.now() }
  },
  'GET metrics': () => series(), 'GET pricing/me': () => ({ payRateBps: 10000, tierCode: 'promoter', groupId: 'grp_default', groupName: '默认客户', groupDiscountBps: 10000 }),
  'PATCH me': v => { const me = db.users[0]; Object.assign(me, { name: v.name, username: v.username || me.username, phone: v.phone ?? me.phone }); return ok() },
  'GET me/sessions': () => ({ sessions: db.sessions }), 'POST me/sessions/revoke': v => { db.sessions = db.sessions.filter(s => v.others ? s.current : s.sessionId !== v.sessionId); return { ok: true, revoked: 1 } },
  'POST me/password': real('修改密码'), 'POST me/email-code': real('发送邮件'), 'PATCH me/email': real('修改邮箱'), 'POST me/email-verify/send': real('发送邮件'), 'POST me/email-verify/confirm': ok,
  'POST me/avatar': v => { db.users[0].avatar = { ...db.users[0].avatar, kind: 'custom', url: 'data:' + v.mime + ';base64,' + v.dataBase64, hasCustom: true }; return { avatar: db.users[0].avatar } },
  'DELETE me/avatar': () => { db.users[0].avatar = { kind: 'svg', presetId: 1, url: '', hasCustom: false }; return { avatar: db.users[0].avatar } },
  'GET messages': () => ({ items: db.messages, unread: db.messages.filter(m => !m.readAt).length }),
  'POST messages/read': v => { for (const m of db.messages) if (!v.ids || v.ids.includes(m.id)) m.readAt = Date.now(); db.desk.read = [...new Set([...(v.ids || []), ...db.desk.read])]; return { ok: true, unread: 0 } },
  'POST cart/lines': v => {
    const q = need(db.quotes[v.quoteId], '报价已过期'), o = db.offers.find(x => x.id === q.offerId), old = db.cart.findIndex(x => x.cartId === v.cartId)
    const row = { cartId: v.cartId || serial('CA'), ...q, ...line(q), listAmount: q.listAmount, expiresAt: Date.now() + DAY, description: o.spec }
    if (old < 0) db.cart.unshift(row); else db.cart[old] = row
    return { id: row.cartId }
  },
  'DELETE cart/lines/*': (v, id) => { db.cart = db.cart.filter(x => x.cartId !== id); return ok() },
  'POST orders': v => {
    const quotes = v.quoteId ? [need(db.quotes[v.quoteId], '报价已过期')] : db.cart.filter(x => v.cartIds.includes(x.cartId))
    if (quotes[0].native) return hostOrder(quotes[0])
    const order = createOrder(quotes, v.couponCode)
    if (v.cartIds) db.cart = db.cart.filter(x => !v.cartIds.includes(x.cartId))
    return { id: order.id }
  },
  'POST orders/*/pay': (v, id) => pay(byId(db.orders, id)), 'POST orders/*/cancel': (v, id) => { const o = Object.assign(byId(db.orders, id), { status: '已取消', payAllowed: false }); for (const x of o.items) { const offer = !x.instanceId && db.offers.find(y => y.id === x.offerId); if (offer) offer.stock += x.quantity } return { id } },
  'POST orders/*/alipay': real('发起真实支付'), 'POST orders/*/offline': real('收款'), 'POST epay/orders': real('发起真实支付'), 'GET epay/orders/*': real('发起真实支付'), 'POST epay/orders/*/resume': real('发起真实支付'),
  'GET epay/orders/*/transfer': real('收款'), 'POST epay/orders/*/proof': real('收款'),
  'GET refunds': () => ({ items: mine(db.refunds) }),
  'POST orders/*/refund-request': (v, id) => {
    const o = byId(db.orders, id), now = Date.now(), me = account(), machine = db.resources.find(r => r.afterSale?.orderId === id), direct = v.acceptFee != null
    const row = { id: serial('R'), orderId: id, invoiceId: id, uid: me.id, email: o.email, username: me.name, accountNo: me.accountNo, orderLabel: o.name, orderState: o.status, orderTotalFen: o.amount, paidFen: o.amount, maxRefundableFen: o.captured, amountFen: direct ? Math.max(0, o.amount - v.acceptFee) : v.amountFen, channel: v.channel || 'wallet', instanceAction: direct ? 'terminate' : 'none', status: direct ? 'completed' : 'pending', reason: v.reason, externalRefundNo: '', reviewer: '', adminNote: '', created: now, updated: now, reviewed: direct ? now : null }
    db.refunds.unshift(row)
    if (direct && machine) {
      Object.assign(machine, { status: '已停用', powerStatus: 'off', capabilities: [], active: false }).afterSale.stage = 'refunded'
      Object.assign(o, { status: row.amountFen < o.amount ? 'partial_refund' : 'refunded', refunded: row.amountFen })
      me.balance += row.amountFen
      db.flows.unshift({ id: serial('L'), amount: row.amountFen, kind: '退款', name: o.name + ' · 售后期退订', orderId: id, time: now, created: now, userId: me.id, email: me.email, deltaFrozen: 0, frozen: 0, balance: me.balance, status: '已完成' })
    }
    return row
  },
  'POST orders/*/confirm-receipt': (v, id) => {
    const r = need(db.resources.find(x => x.afterSale?.orderId === id)), now = Date.now(), total = r.afterSale.monthlyGB
    Object.assign(r.afterSale, { confirmedAt: now, stage: 'converted' })
    if (total) Object.assign(r, { trafficBytes: total * 1073741824, trafficUpdated: now })
    return { confirmedAt: now }
  },
  'GET instances/*/images': () => ({ images: IMAGES }),
  'POST instances/*/maintenance': (v, id) => {
    const r = byId(db.resources, id), image = IMAGES.find(x => x.id === v.image)
    if (v.action === 'reinstall' && image) Object.assign(r, { image: image.label, hostUser: image.osType === 'windows' ? 'Administrator' : 'root' })
    db.operations.unshift({ id: serial('OP'), instanceId: id, action: v.action, status: '已完成', message: '', created: Date.now() })
    return { proof: 'demo-' + id }
  },
  'POST instances/*/maintenance-result': (v, id) => { const r = byId(db.resources, id); return { pending: false, username: r.hostUser, password: 'demo-new-password', port: r.hostUser === 'root' ? 22 : 3389, ip: r.ip, host: r.ip } },
  'PATCH instances/*/name': (v, id) => { byId(db.resources, id).name = v.name; return ok() },
  'POST instances/*/actions': (v, id) => {
    const r = byId(db.resources, id)
    if (v.action !== 'sync') { r.status = v.action === 'stop' ? '已关机' : '运行中'; r.powerStatus = v.action === 'stop' ? 'off' : 'on' }
    db.operations.unshift({ id: serial('OP'), instanceId: id, action: v.action, status: '已完成', message: '', created: Date.now() })
    return { id: db.operations[0].id }
  },
  'POST instances/*/access': (v, id) => { const r = byId(allInstances(), id); return { username: r.hostUser || 'root', password: 'demo-not-a-real-password', port: r.hostUser === 'Administrator' ? 3389 : 22, ip: r.ip, host: r.ip } },
  'GET instances/*': (v, id) => owned(byId(allInstances(), id)),
  'POST instances/*/renewal-quotes': (v, id) => { const r = byId(db.resources, id); return quote({ ...v, offerId: r.offerId, options: r.options, ipCount: r.ipCount, dataDisks: r.dataDisks, instanceId: id, name: r.name, quantity: 1 }) },
  'POST instances/*/stock-renew': (v, id) => { const r = byId(db.resources, id); spend(v.rate, '核销', r.name + ' · 续费'); r.expires += 30 * DAY; return ok() },
  'GET instances/*/traffic': (v, id) => { const r = byId(db.resources, id), packs = db.offers.find(o => o.id === r.offerId)?.hardware?.packs || [], held = r.afterSale?.stage === 'window'; return { enabled: !held && packs.length > 0, packs, remaining: r.trafficBytes ?? null, note: held ? '确认收货后可加购流量。' : '', history: db.packs?.[id] || [] } },
  'POST instances/*/traffic': (v, id) => {
    const r = byId(db.resources, id), pack = need(db.offers.find(o => o.id === r.offerId)?.hardware?.packs.find(p => p.gb === v.gb), '流量包已下架')
    spend(pack.fen, '核销', r.name + ' · 流量加购')
    r.trafficBytes += pack.gb * 1073741824
    r.trafficUpdated = Date.now();
    ((db.packs ??= {})[id] ??= []).unshift({ id: serial('TP'), gb: pack.gb, fen: pack.fen, state: 'done', created: Date.now() })
    return { state: 'done' }
  },
  'POST instances/*/upgrade-quote': v => ({ ...v, remainingDays: 20, cycleDays: 30, remainingCycles: .67, oldPeriodFen: 2900, newPeriodFen: 5900, payableFen: 2000 }), 'POST instances/*/upgrade': real('变更实例配置'),
  'GET cancellations': () => ({ items: db.cancellations }),
  'POST instances/*/cancel-request': (v, id) => { const row = { ...v, id: serial('CN'), instanceId: id, uid: account().id, status: 'pending', created: Date.now(), effectiveAt: byId(db.resources, id).expires }; db.cancellations.unshift(row); return row },
  'POST instances/*/cancel-withdraw': (v, id) => { for (const c of db.cancellations) if (c.instanceId === id) c.status = 'withdrawn'; return { status: 'withdrawn' } },
  'GET coupons': () => ({ items: db.promotion.coupons }),
  'POST coupons/preview': v => { const c = need(db.promotion.coupons.find(x => x.code === String(v.code || '').toUpperCase() && x.active), '优惠码无效'), total = v.amountFen || v.amount || db.quotes[v.quoteId]?.amount || 10000; return { valid: true, couponId: c.id, code: c.code, title: c.title, discountFen: c.valueNum, payableFen: Math.max(0, total - c.valueNum), issuerUid: c.issuerUid } },
  'GET developer': () => ({ emailHint: 'd***o@example.com', suffix: 'd28c41', recoverable: true, created: START - 14 * DAY, lastUsed: START - HOUR, power: true, spend: false }), 'POST developer': real('签发 API 密钥'),
  'GET identity': () => ({ enabled: true, status: 'none', provider: 'alipay', providers: [{ id: 'alipay', name: '支付宝认证', description: '使用支付宝完成核验', consent: '同意身份核验声明' }] }),
  'POST identity/start': real('收集身份信息'), 'POST identity/query': real('收集身份信息'), 'GET identity/enterprise': () => ({ status: 'none' }), 'POST identity/enterprise': real('收集企业资料'),

  // 工单与站内信
  'POST tickets': v => { const id = serial('T'), now = Date.now(); db.desk.tickets.unshift({ id, userId: account().id, email: account().email, subject: v.subject, department: v.department, urgency: v.urgency, related: v.related, status: '待处理', version: 1, created: now, updated: now, assignee: '', answered: 0 }); db.threads[id] = [{ source: 'user', message: v.message, created: now }]; return { id } },
  'GET tickets/*': (v, id) => ({ messages: need(db.threads[id]).filter(m => m.source !== 'note') }), 'POST tickets/*': (v, id) => ticket(false, id, v),
  'GET tickets/*/attachments': () => ({ attachments: [] }), 'POST tickets/*/attachments': real('保存附件'), 'GET tickets/*/attachments/*': real('保存附件'),
  'GET admin/tickets/sla': () => ({ meta: Object.fromEntries(db.desk.tickets.map(t => [t.id, { dueSoon: t.urgency === '紧急', priority: t.urgency === '紧急' ? 'high' : 'normal' }])) }),
  'GET admin/tickets/assignees': () => ({ assignees: db.staff.map(s => ({ id: s.id, name: s.name, roleName: s.roleName, roleCode: s.roleCode })) }),
  'POST admin/tickets/*/assign': (v, id) => { Object.assign(byId(db.desk.tickets, id), { assignee: v.assignee || 'demo', ...(v.priority === 'high' ? { urgency: '紧急' } : {}) }); return ok() },
  'GET admin/tickets/*': (v, id) => ({ messages: need(db.threads[id]) }), 'POST admin/tickets/*': (v, id) => ticket(true, id, v),
  'POST admin/content': v => { const id = v.id || serial('K'); db.desk.items = [{ ...v, id, version: (v.version || 0) + 1, updated: Date.now() }, ...db.desk.items.filter(i => i.id !== id)]; audit('更新内容', v.title); return { id } },
  'POST admin/plugins/*': (v, id) => { db.desk.plugins[id] = { ...v, version: (v.version || 0) + 1 }; audit('插件配置', id, v.enabled ? '启用' : '停用'); return ok() },

  // 推广与交易市场
  'GET promotion': () => ({ profile: db.promotion.profile, template: db.promotion.template, applications: [], quarter: { directVolumeFen: 300000, secondVolumeFen: 60000, nextTierCode: 'middle', nextDirectTargetFen: 500000, nextSecondTargetFen: 100000, nextTierName: '中级代理', progressPct: 60 }, metrics: { monthEarningsFen: 5200, totalEarningsFen: 16000, availableFen: 7200, pendingPayoutFen: 0, todayVolumeFen: 3600, monthVolumeFen: 80000, monthNewClients: 3, totalClients: db.promotion.clients.length } }),
  'GET promotion/leaderboard': () => ({ enabled: true, items: Array.from({ length: 20 }, (_, i) => ({ rank: i + 1, avatarPreset: i % 10 + 1, customAvatarUrl: null, username: '云***' + (i + 1), displayName: '云***' + (i + 1), tierCode: 'middle', tierName: '中级代理', memberLevel: 'V2', quarterEarningsFen: 80000 - i * 3000, totalEarningsFen: 92000 - i * 3000 })) }),
  'POST promotion/clients': v => paged(db.promotion.clients, v), 'POST promotion/client-orders': v => paged(db.otherOrders.slice(0, 8).map(o => ({ id: o.id, orderId: o.id, clientUid: o.userId, label: o.name, kind: o.kind, status: 'done', s: 'bilibili', paidFen: o.amount, created: o.created, paid: o.created })), v),
  'POST promotion/earnings': v => ({ ...paged(db.otherOrders.slice(0, 8).map((o, i) => ({ id: 'E' + i, buyerUid: o.userId, jobId: 'J' + i, s: 'bilibili', detail: '推广佣金', settled: o.created, kind: 'primary', levelNo: 1, orderId: o.id, amountFen: Math.round(o.amount * .05), volumeFen: o.amount, status: 'settled', created: o.created })), v), payouts: [], payoutTotal: 0 }),
  'POST promotion/code': v => { db.promotion.profile.customCode = v.customCode; return { customCode: v.customCode, customLogo: '' } },
  'GET promotion/coupons': () => ({ items: db.promotion.coupons.filter(c => c.scope === 'agent') }), 'POST promotion/coupons': v => { const c = { ...v, id: serial('C'), code: serial('VIP'), scope: 'agent', issuerUid: 'U10001', active: true, usedCount: 0, created: Date.now() }; db.promotion.coupons.unshift(c); return c },
  'POST promotion/coupons/*/toggle': (v, id) => { byId(db.promotion.coupons, id).active = v.active; return { id, active: v.active } },
  'GET promotion/messages': () => ({ items: db.promotion.messages }), 'POST promotion/messages': v => { db.promotion.messages.unshift({ id: serial('M'), senderUid: 'U10001', senderName: '演示客户', recipientUid: 'U10002', kind: 'agent', readAt: null, title: v.title, body: v.body, created: Date.now() }); return { sent: 1 } },
  'POST promotion/apply': real('提交代理申请'), 'POST promotion/payout': real('提现'), 'POST promotion/transfer': real('转入余额'),
  'GET admin/promotion': () => { const p = db.promotion; return { template: p.template, applications: p.applications, payouts: p.payouts, agents: p.agents, summary: { agents: p.agents.length, totalClients: p.clients.length, pendingApplications: p.applications.length, pendingPayouts: p.payouts.length, pendingPayoutFen: p.payouts.reduce((n, x) => n + x.amountFen, 0), totalVolumeFen: 1280000, totalEarningsFen: 64000 } } },
  'POST admin/promotion/template': v => ({ template: Object.assign(db.promotion.template, v.template, { version: db.promotion.template.version + 1 }) }),
  'POST admin/promotion/applications/*': (v, id) => { db.promotion.applications = db.promotion.applications.filter(a => a.id !== id); return { id, status: v.decision } }, 'POST admin/promotion/payouts/*': (v, id) => { db.promotion.payouts = db.promotion.payouts.filter(a => a.id !== id); return { id, status: v.decision } },
  'POST admin/promotion/agents/*': (v, id) => { const a = need(db.promotion.agents.find(x => x.uid === id)); if (v.tierCode) a.tierCode = v.tierCode; else a.status = v.action === 'suspend' ? 'suspended' : 'active'; return ok() },
  'GET admin/promotion/coupons': () => ({ items: db.promotion.coupons }), 'POST admin/promotion/coupons': v => { const c = { ...v, id: serial('C'), code: v.code || serial('SALE'), scope: 'admin', issuerUid: 'U10001', active: true, usedCount: 0, created: Date.now() }; db.promotion.coupons.unshift(c); return c }, 'POST admin/promotion/coupons/*/toggle': (v, id) => { byId(db.promotion.coupons, id).active = v.active; return ok() },
  'POST exchange/market': v => {
    const rows = db.exchange.filter(x => x.state === 'listed' && (!v.q || x.name.includes(v.q)) && (!v.region || x.region === v.region) && (v.minAskFen == null || x.ask >= v.minAskFen) && (v.maxAskFen == null || x.ask <= v.maxAskFen))
    if (v.sort === 'price_asc') rows.sort((a, b) => a.ask - b.ask)
    if (v.sort === 'price_desc') rows.sort((a, b) => b.ask - a.ask)
    return { settings: db.settings['admin/exchange/settings'], ...paged(rows, v), regions: [...new Set(db.exchange.map(x => x.region))], providers: ['mofang'], summary: { listedCount: db.exchange.length, todaySoldCount: 2, lowestAskFen: 1900, lowestDailyFen: 70, mySellingCount: db.exchange.filter(x => x.mine && x.state !== 'cancelled').length, myPendingPushCount: 0, myTotalEarnedFen: 0 } }
  },
  'GET exchange': () => db.exchange, 'GET exchange/eligible': () => db.resources.filter(r => r.family === 'rcs' && !r.afterSale).slice(0, 4).map(r => ({ instanceId: r.id, name: r.name, provider: 'mofang', region: r.region, zone: r.region, image: r.image, expires: r.expires, rate: r.rate, renew: true, eligible: true, reason: '', estimatedValueFen: r.rate, specs: { ...db.exchange[0].specs, name: r.name, region: r.region, renewFen: r.rate, expiresAt: r.expires } })),
  'POST exchange': real('上架实例'), 'GET exchange/*': (v, id) => ({ ...byId(db.exchange, id), events: [] }),
  'POST exchange/*/buy': real('过户实例'), 'POST exchange/*/cancel': (v, id) => { byId(db.exchange, id).state = 'cancelled'; return { id, state: 'cancelled' } }, 'POST exchange/*/reprice': real('修改挂牌'), 'POST exchange/*/push/*': real('过户实例'),
  'POST admin/exchange/query': v => ({ ...paged(db.exchange.filter(x => (!v.state || v.state === 'all' || x.state === v.state) && (!v.q || x.name.includes(v.q))), v), stats: { reviewCount: 0, listedCount: db.exchange.length, soldCount: 12, totalVolumeFen: 186000, totalFeeFen: 1860, staleLockCount: 0 } }),
  'GET admin/exchange/settings': setting('admin/exchange/settings'), 'POST admin/exchange/settings': setting('admin/exchange/settings'), 'POST admin/exchange/*/*': (v, id, action) => { const x = byId(db.exchange, id); x.state = { approve: 'listed', reject: 'rejected' }[action] || 'cancelled'; return { id, state: x.state } },

  // 运营后台
  'GET admin/overview': adminOverview, 'POST admin/records/*': (v, kind) => { const rows = recordRows(kind, v); return { ...paged(rows, v), summary: { totalAmountFen: rows.reduce((n, r) => n + (r.amount ?? r.total ?? 0), 0) } } },
  'POST admin/records/*/export': (v, kind) => { const rows = recordRows(kind, v); return { filename: kind + '-demo.csv', count: rows.length, total: rows.length, truncated: false, csv: '编号,名称\r\n' + rows.map(r => r.id + ',' + (r.name || '')).join('\r\n') } },
  'GET admin/orders/*/trace': (v, id) => { const order = byId(allOrders(), id); return { order, jobs: db.jobs.filter(j => j.orderId === id), instances: allInstances().filter(r => order.resourceIds.includes(r.id)), invoices: [], ledger: db.flows.filter(f => f.orderId === id), audits: [] } },
  'POST admin/orders/manual-create': v => { const u = need(db.users.find(x => x.id === v.uid || x.email === v.email || String(x.accountNo) === String(v.accountNo)), '客户不存在'); const o = { ...clone(db.otherOrders[0]), id: serial('ORD'), userId: u.id, email: u.email, name: v.title, kind: '手工开单', amount: v.amountFen, cost: v.costFen, captured: v.markPaid ? v.amountFen : 0, status: v.markPaid ? '已完成' : '待支付', created: Date.now(), resourceIds: [] }; o.items = [{ name: v.title, quantity: v.quantity, amount: v.amountFen, summary: v.title, period: v.periodDays + ' 天' }]; db.otherOrders.unshift(o); audit('手工开单', o.id, money(o.amount)); return { id: o.id, orderId: o.id, total: o.amount, state: o.status } },
  'POST admin/orders/*/adjust-price': (v, id) => { const o = byId(allOrders(), id), oldTotalFen = o.amount; o.amount = v.newTotalFen; audit('订单改价', id, v.reason); return { id, oldTotalFen, newTotalFen: o.amount, total: o.amount } }, 'POST admin/orders/*/void': (v, id) => { const o = byId(allOrders(), id); Object.assign(o, { status: '已取消', payAllowed: false }); audit('作废订单', id, v.reason); return { id, state: o.status, releasedFen: 0 } },
  'POST admin/jobs/*/*': (v, id, op) => { const j = byId(db.jobs, id); Object.assign(j, { status: op === 'resolve-release' ? 'released' : 'done', error: '', step: '' }); return { id, state: j.status, message: '任务已更新' } },
  'POST admin/customers': customerRows,
  'POST admin/customers/detail': v => { const id = v.id, of = rows => rows.filter(r => r.userId === id); return { memo: '', orders: of(allOrders()), bills: of(records.invoices()), instances: of(allInstances()), ledger: of(db.flows), entries: [], events: [] } }, 'POST admin/customers/history': () => ({ items: [], rows: [], total: 0 }),
  'POST admin/customers/create': v => { const { initialPassword, password, totpCode, ...rest } = v, n = 10001 + db.users.length; db.users.push({ ...rest, id: 'U' + n, accountNo: n, username: 'user' + n, role: 'user', origin: 'current', balance: 0, frozen: 0, points: 0, created: Date.now(), revision: 1, emailVerified: false }); return { id: 'U' + n } },
  'POST admin/customers/change': v => { const u = need(db.users.find(x => x.id === (v.id || v.uid || v.clientId))); u.revision++; if (v.action === 'disable') u.disabled = true; if (v.action === 'enable') u.disabled = false; for (const k of ['name', 'phone', 'memo']) if (k in v) u[k] = v[k]; if (v.delta) u.points += v.delta; audit('修改客户', u.id, v.reason); return { ...u, message: '客户资料已更新' } },
  'GET admin/customers/*/restrictions': (v, id) => db.restrictions[id] || { groupId: 'grp_default', blockLogin: false, blockOrder: false, blockWithdraw: false, blockExchange: false, blockApi: false }, 'POST admin/customers/*/restrictions': (v, id) => db.restrictions[id] = v,
  'GET admin/customers/*/sessions': () => ({ sessions: db.sessions }), 'POST admin/customers/*/sessions/revoke': () => ({ ok: true, revoked: 1 }), 'POST admin/customers/*/reset-password': real('重置密码'), 'POST admin/customers/*/impersonate': (v, id) => { byId(db.users, id); db.imp = id; db.impUntil = Date.now() + 1800000; audit('代客登录', id, v.reason); return { token: 'demo', expiresAt: db.impUntil } },
  'GET admin/credits/legacy': () => ({ amountFen: 0 }), 'POST admin/credits/legacy': real('承接旧站余额'), 'POST admin/credits/*/reverse': (v, id) => { const c = byId(db.credits, id), u = need(db.users.find(x => x.id === c.userId)); u.balance -= c.amount; c.reversed = true; audit('冲正入账', id, v.reason); return { message: '已冲正' } }, 'POST admin/credits': v => { const u = need(db.users.find(x => x.id === (v.userId || v.uid))); u.balance += v.amount; const row = { id: serial('CR'), kind: v.kind || '人工充值', amount: v.amount, userId: u.id, email: u.email, reference: v.reference, reason: v.reason, time: Date.now(), created: Date.now() }; db.credits.unshift(row); audit('人工入账', u.id, money(v.amount)); return { id: row.id, message: '入账成功' } },
  'POST admin/wallets/debit': v => { const u = need(db.users.find(x => x.id === v.uid)); if (u.balance < v.amountFen) fail(422, '余额不足'); u.balance -= v.amountFen; audit('扣减余额', u.id, money(v.amountFen)); return { id: serial('D'), uid: u.id, amountFen: v.amountFen, balanceFen: u.balance } },
  'GET admin/customer-groups': () => db.groups, 'POST admin/customer-groups': v => { const g = db.groups.find(x => x.id === v.id); if (g) return Object.assign(g, v); db.groups.push({ ...v, id: serial('grp_') }); return db.groups.at(-1) },
  'GET admin/refunds': () => ({ items: db.refunds }), 'POST admin/refunds/query': v => { if (v.rain || v.trialCosts) { const rows = (v.rain ? db.rainRefunds : db.trialCosts).filter(r => !v.q || r.oid.includes(v.q) || r.ticket?.includes(v.q)), sum = k => rows.reduce((n, r) => n + (r[k] || 0), 0); return { ...paged(rows, v), upstream: sum('amount'), customer: sum('customer') } } const rows = db.refunds.filter(r => (!v.status || r.status === v.status) && (!v.q || JSON.stringify(r).includes(v.q))); return { ...paged(rows, v), summary: { pendingCount: db.refunds.filter(r => r.status === 'pending').length, approvedTotalFen: db.refunds.filter(r => r.status === 'completed').reduce((n, r) => n + r.amountFen, 0) } } },
  'POST admin/refunds/*/review': (v, id) => { const r = Object.assign(byId(db.refunds, id), { status: v.action === 'approve' ? 'completed' : 'rejected', adminNote: v.adminNote, instanceAction: v.instanceAction || 'none', reviewed: Date.now() }); audit('审核退款', id, v.action === 'approve' ? '通过' : '驳回'); return { ...r, affectedInstances: 0, refundedFen: r.amountFen, orderState: 'partial_refund', commission: { reversedCount: 0, totalReversedFen: 0, totalDebtFen: 0 } } },
  'POST admin/refunds/rain': v => { const o = byId(allOrders(), v.orderId), row = { oid: o.id, ticket: v.ticket, state: v.status, amount: v.amountFen || 0, customer: o.amount, note: v.note }; db.rainRefunds = [row, ...db.rainRefunds.filter(r => r.oid !== o.id)]; return row },
  'POST admin/refunds/trial-cost': v => Object.assign(need(db.trialCosts.find(r => r.oid === v.orderId)), { settlement: 'reviewed', note: v.note }),
  'POST admin/refunds': v => { const o = byId(allOrders(), v.orderId); const r = { ...db.refunds[0], id: serial('R'), orderId: o.id, uid: o.userId, email: o.email, orderLabel: o.name, amountFen: v.amountFen, reason: v.reason, status: 'completed', created: Date.now(), updated: Date.now() }; db.refunds.unshift(r); return { ...r, affectedInstances: 0, refundedFen: r.amountFen, orderState: 'partial_refund', commission: { reversedCount: 0, totalReversedFen: 0, totalDebtFen: 0 } } },
  'POST admin/reports/finance': v => {
    const count = v.granularity === 'month' ? 6 : 14
    const series = Array.from({ length: count }, (_, i) => { const d = new Date(); v.granularity === 'month' ? d.setMonth(d.getMonth() - count + 1 + i, 1) : d.setDate(d.getDate() - count + 1 + i); return { ...summary((.7 + .3 * Math.sin(i * 1.3) + i * .03) / count), bucket: d.toLocaleDateString('sv-SE').slice(0, v.granularity === 'month' ? 7 : 10) } })
    return { summary: summary(), series, byChannel: [{ channel: 'alipay', count: 82, amountFen: 620000, feeFen: 3720 }, { channel: 'wallet', count: 46, amountFen: 290000, feeFen: 0 }], bySupplier: [{ supplier: '魔方财务', count: 74, salesFen: 560000, costFen: 372000, marginFen: 188000 }, { supplier: '雨云', count: 54, salesFen: 350000, costFen: 230000, marginFen: 120000 }] }
  },
  'POST admin/reports/finance/export': () => ({ filename: 'finance-demo.csv', count: 1, csv: 'bucket,totalSalesFen\r\n2027-01,910000\r\n' }),
  'POST admin/payments/exceptions': v => { const open = db.exceptions.filter(r => r.status === 'open'); return { ...paged(v.status ? open : db.exceptions, v), openCount: open.length } }, 'POST admin/payments/exceptions/*/resolve': (v, id) => { Object.assign(byId(db.exceptions, id), { status: 'resolved', resolutionNote: v.resolutionNote, resolved: Date.now() }); return { id, status: 'resolved', action: v.action } }, 'POST admin/payments/query/*': real('查询真实支付平台'),
  'GET admin/recharges': () => db.recharged, 'GET admin/recharges/*': () => ({ proof }), 'POST admin/recharges/*': (v, id) => { db.recharged = db.recharged.filter(r => r.id !== id); return { ok: true } },
  'POST admin/kyc/query': v => paged(db.kyc.filter(k => (!v.status || v.status === 'all' || k.status === v.status) && (!v.query || k.companyName.includes(v.query))), v), 'POST admin/kyc/*/review': (v, id) => Object.assign(byId(db.kyc, id), { status: v.action === 'approve' ? 'approved' : 'rejected', rejectReason: v.rejectReason }),
  'GET admin/downstream/merchants': () => ({ merchants: db.merchants }), 'POST admin/downstream/merchants': real('签发供货密钥'), 'POST admin/downstream/orders': v => { const rows = db.otherOrders.slice(0, 8).map((o, i) => ({ id: i, merchantId: 'D1', externalOrderNo: 'EXT-' + (i + 1), externalOrderId: 'EXT-' + (i + 1), localOrderId: o.id, instanceId: db.others[i].id, created: o.created, amountFen: o.amount, status: '已交付' })); return { total: rows.length, orders: paged(rows, v).items } },
  'GET admin/rain': () => db.rain, 'GET admin/rain/trial': () => { if (db.importing && Date.now() > db.importing.until) finishImport(); return db.trial },
  'POST admin/rain/trial': v => {
    const t = db.trial, { action, editTiers, password, totpCode, ...rest } = v
    audit('售后开通', action ? '立即同步' : editTiers ? '售后规则' : '自动开通', action || editTiers ? '' : v.enabled ? '开启' : '停止')
    if (action) return Object.assign(t.shelf, { checked: Date.now() }).result
    if (editTiers) Object.assign(t.rules, rest); else Object.assign(t, rest, { acceptOrders: v.enabled })
    return t
  },
  'POST admin/rain/key': () => ({ message: '密钥已验证并保存' }), 'POST admin/rain/test': () => ({ ok: true, message: '连接正常' }), 'POST admin/rain/sync': () => ({ message: '已同步（演示）', queued: false }),
  'POST admin/rain/discover': () => { db.rain.lastSync = Date.now(); return { message: '已读取 ' + db.rain.items.length + ' 款商品', total: db.rain.items.length } },
  'POST admin/rain/import': v => {
    const fresh = v.pids.filter(pid => !db.offers.some(o => o.pid === pid))
    db.importing = { ...v, fresh, until: Date.now() + 5000 }
    Object.assign(db.trial.shelf, { running: true, progress: { total: v.pids.length, done: Math.ceil(v.pids.length * .4) } })
    audit('导入商品', '雨云', fresh.length + ' 款')
    return { count: fresh.length, skipped: v.pids.length - fresh.length }
  },
  'POST admin/offers/import': real('导入魔方商品'), 'POST admin/offers/assign': real('手工交付实例'),
  'POST admin/providers/stop': v => { (db.stopped ??= {})[v.supplier] = true; audit('停止采购', v.supplier); return ok() },
  'POST admin/providers/connections/*': (v, op) => {
    if (op === 'create') db.mofang = { driver: 'mofang', platform: '魔方财务', origin: v.origin || 'https://idc.example.net', owner: v.owner || '1024', name: v.name, configured: true, verified: true, checked: Date.now(), balance: 128800, total: 0, lastSync: null, items: [] }
    else if (db.mofang) db.mofang.enabled = op !== 'disable'
    audit('魔方站点', { create: '新增', rotate: '更换密钥', enable: '启用', disable: '停用' }[op] || op)
    return { key: MOFANG, ok: true }
  },
  'GET admin/native': () => { const { offers, nodes, hosts } = db.hosting; return { direct: true, source: 'hk', offers, nodes, hosts: hosts.map(h => ({ ...h, email: db.users.find(u => u.id === h.userId)?.email })) } },
  'POST admin/native/node': v => { const { nodes } = db.hosting, old = nodes.find(n => n.id === v.id); if (old) Object.assign(old, v); else nodes.push({ ...v, id: v.id || serial('node'), enrolled: false, online: false, capacity: {} }); audit('主机节点', v.name); return ok() },
  'POST admin/native/rotate': v => { const n = byId(db.hosting.nodes, v.id); n.enrolled = !v.revoke; if (v.revoke) n.online = false; return v.revoke ? ok() : { id: n.id, ticket: 'demo-ticket-not-valid', expires: Date.now() + 900000 } },
  'POST admin/native/action': v => { const h = host(v.id), next = { suspend: 'suspended', resume: 'running', isolate: 'isolated', purge: 'purged' }[v.op || v.action]; if (next) Object.assign(h, { state: next, reason: next === 'running' ? '' : v.reason || '运营操作' }); audit('主机操作', v.id, v.op || v.action); return ok() },
  'GET admin/hosting': () => ({ enabled: true, ...clone(db.hosting), offers: undefined, hosts: undefined, nodes: undefined, network: undefined }),
  'POST admin/hosting/*/*': (v, id, op) => {
    if (op === 'pause') Object.assign(siteOf(id), { state: 'paused', reason: v.reason })
    if (op === 'resume') Object.assign(siteOf(id), { state: 'active', reason: '' })
    if (op === 'resolve') byId(db.hosting.reports, v.report).decision = v.reason
    return ok()
  },
  'POST admin/hosting/network/settings': () => db.hosting.network, 'POST admin/hosting/network/save': v => Object.assign(db.hosting.network, v, { version: db.hosting.network.version + 1, api_key: undefined, api_secret: undefined, dns_secret: undefined }), 'POST admin/hosting/network/test': () => ({ ok: true, message: '演示站不连接真实网络，配置格式正确' }), 'POST admin/hosting/network/upload': real('上传证书'), 'POST admin/hosting/network/*': real('修改主机网络'),
  'GET native': () => ({ offers: db.hosting.offers.filter(o => o.active).map(o => keep(o, 'id name kind spec prices available renew freeDays refund requireKyc maxPerUser expiry version')), hosts: mine(db.hosting.hosts).map(({ node, hold, ...h }) => h) }),
  'GET hosting': () => ({ enabled: true, sites: mine(db.hosting.sites) }),
  'POST native/quote': v => {
    const old = v.instanceId && host(v.instanceId), o = byId(db.hosting.offers, old ? old.offerId : v.offerId), period = String(v.period || old?.period || Object.keys(o.prices)[0]), amount = o.prices[period] ?? Object.values(o.prices)[0]
    const quoteId = serial('NQ')
    return db.quotes[quoteId] = { quoteId, native: true, offerId: o.id, instanceId: v.instanceId, name: o.name, period, days: Number(period), amount, total: amount, listAmount: amount, quantity: 1, refund: o.refund, expiry: o.expiry, expiresAt: Date.now() + 600000 }
  },
  'POST native/files': v => { const h = host(v.id); h.task = v.op + '/done'; if (v.fileSize || v.data) h.meter.disk_bytes += v.fileSize || Math.round(v.data.length * .75); return { ok: true } },
  'POST hosting/report': v => { db.hosting.reports.unshift({ id: serial('RP'), host: '', domain: v.domain, reason: v.reason, decision: '' }); return ok() },
  'POST hosting/*/add': (v, id) => { const s = siteOf(id); if (s.domains.length >= s.limit) fail(422, '域名数量已达上限'); s.domains.push({ domain: v.domain.trim().toLowerCase(), state: 'pending', txt: 'demo-verify-' + db.next++, expires: Date.now() + DAY }); return ok() },
  'POST hosting/*/verify': (v, id) => { const d = need(siteOf(id).domains.find(x => x.domain === v.domain)); Object.assign(d, { state: 'active', txt: '', expires: 0 }); return ok() },
  'POST hosting/*/unbind': (v, id) => { const s = siteOf(id); s.domains = s.domains.filter(x => x.domain !== v.domain); return ok() }, 'GET admin/catalog': () => ({ items: db.offers.filter(o => o.supplier === 'primary') }), 'GET admin/suppliers/alerts': () => ({ alerts: [] }), 'POST admin/suppliers/alerts/*/resolve': ok, 'POST admin/pricing/check': () => noRisk,
  'POST admin/offers': real('导入上游商品'), 'POST admin/offers/batch-price': v => {
    const rows = v.offerIds.map(id => byId(db.offers, id)), price = priceOf
    const preview = rows.map(o => { const before = o.periods[0].price, after = price(o, v.mode, v.value); return { offerId: o.id, name: o.name, oldPriceFen: before, newPriceFen: after, costFen: o.cost, marginFen: after - o.cost } })
    if (!v.dryRun) for (const [i, o] of rows.entries()) { const rate = preview[i].after / o.periods[0].price; o.periods = o.periods.map(p => ({ ...p, price: Math.round(p.price * rate) })); Object.assign(o, { mode: v.mode, value: v.value, renewMode: v.renewMode, renewValue: v.renewValue, version: o.version + 1 }) }
    if (!v.dryRun) audit('批量改价', rows.length + ' 款商品')
    return { preview, updated: v.dryRun ? 0 : rows.length, message: '已更新 ' + rows.length + ' 款商品', lossEvaluation: noRisk }
  }, 'POST admin/offers/*': (v, id) => { if (v.supplier === 'native') return saveHost(id, v); const o = byId(db.offers, id), before = o.periods[0].price, sale = v.afterSale
    Object.assign(o, keep(v, 'name region description category group visibility requireKyc active cpuLabel networkTags presentation mode value renewMode renewValue maxPerUser'), { version: o.version + 1 })
    if (sale && o.afterSale) { o.afterSale.enabled = !!sale.enabled; if (sale.hours) o.afterSale.minutes = sale.hours * 60 }
    const rate = priceOf(o, o.mode, o.value) / before
    if (rate > 0) o.periods = o.periods.map(x => ({ ...x, price: Math.round(x.price * rate) }))
    audit('修改商品', o.name); return { message: '商品已更新', lossEvaluation: noRisk } },
  'POST admin/sync': () => ({ message: '已同步（演示）' }), 'POST admin/providers/*': real('连接真实供应商'), 'POST admin/settings': real('修改收款设置'),
  'GET admin/instances/*/lifecycle': (v, id) => ({ events: db.events.filter(e => e.instanceId === id) }),
  'POST admin/instances/*/lifecycle': (v, id) => { const r = byId(allInstances(), id), fromState = r.lifecycle; if (v.action === 'set_exempt') r.suspendExempt = v.suspendExempt; else Object.assign(r, { lifecycle: { suspend: 'suspended', resume: 'active', reclaim: 'terminated' }[v.action], status: { suspend: '已暂停', resume: '运行中', reclaim: '已回收' }[v.action], suspendReason: v.suspendReason || '', active: v.action !== 'reclaim' }); db.events.unshift({ id: serial('EV'), instanceId: id, kind: { set_exempt: 'set_exempt', suspend: 'admin_suspended', resume: 'admin_resumed', reclaim: 'admin_reclaimed' }[v.action], fromState, toState: r.lifecycle, reason: v.reason, created: Date.now(), actorUid: 'U10001' }); return { message: '实例生命周期已更新', status: r.status, lifecycle: r.lifecycle } },
  'POST admin/instances/*/manage': real('操作真实实例'), 'GET admin/upgrades': () => ({ items: [] }), 'POST admin/upgrades/*/resolve': ok, 'POST admin/traffic/*': ok,
  'GET admin/automation/tasks': () => ({ tasks: db.tasks, runs: db.runs, policy: db.policy, reclaimPendingCount: 0 }), 'POST admin/automation/policy': v => ({ policy: db.policy = v.policy, message: '生命周期策略已保存' }), 'POST admin/automation/tasks/*/toggle': (v, code) => { need(db.tasks.find(t => t.code === code)).enabled = v.enabled; return { enabled: v.enabled } },
  'POST admin/automation/tasks/*/run': (v, code) => { const t = need(db.tasks.find(x => x.code === code)); t.runCount++; db.runs.unshift({ id: serial('RUN'), taskCode: code, startedAt: Date.now(), triggerBy: 'admin', durationMs: 32, status: 'ok', processed: 3, failed: 0, summary: '演示执行完成' }); return db.runs[0] },
  'POST admin/cancellations/query': v => ({ items: db.cancellations.filter(c => !v.status || c.status === v.status) }), 'POST admin/cancellations/*/review': (v, id) => Object.assign(byId(db.cancellations, id), { status: v.action === 'approve' ? 'approved' : 'rejected' }),
  'GET admin/notify/templates': () => ({ items: db.templates }), 'POST admin/notify/templates/*': (v, code) => Object.assign(need(db.templates.find(t => t.eventCode === code)), v), 'POST admin/notify/preview': v => ({ subject: v.subject, body: v.body.replace(/{{(\w+)}}/g, (_, k) => v.vars[k] || '') }), 'POST admin/notify/test': real('发送邮件'),
  'POST admin/notify/deliveries': v => ({ ...paged(db.deliveries.filter(x => !v.status || x.status === v.status), v), summary: Object.fromEntries(['sent', 'failed', 'pending', 'retrying'].map(s => [s, db.deliveries.filter(x => x.status === s).length])) }), 'POST admin/notify/deliveries/*/retry': (v, id) => { byId(db.deliveries, id).status = 'sent'; return { status: 'sent' } },
  'GET admin/site': () => db.site, 'POST admin/site': v => Object.assign(db.site, v), 'GET admin/agreements': () => db.agreements, 'POST admin/agreements': v => { db.agreements.push({ ...v, id: serial('G'), active: true, created: Date.now() }); return db.agreements },
  'GET admin/staff': () => ({ staff: db.staff }), 'POST admin/staff': real('创建员工账号'), 'POST admin/staff/*': real('修改员工账号'), 'POST admin/staff/*/*': real('修改员工账号'), 'GET admin/roles': () => ({ roles: db.roles, permissionCatalog: db.permissionCatalog }), 'POST admin/roles': real('修改角色'), 'POST admin/roles/*': real('修改角色'), 'POST admin/roles/*/*': real('修改角色'),
  'GET admin/mfa': () => ({ enabled: true, enrolledAt: START - 30 * DAY, recoveryRemaining: 8 }), 'POST admin/mfa/*': real('修改二次验证'), 'POST admin/security': real('修改安全策略'),
  'POST admin/mail/test': real('发送邮件'), 'PATCH admin/branding': real('保存站点标识'), 'POST admin/legacy/orders': v => { const q = (v.query || '').toLowerCase(), all = db.archive.filter(r => [r.id, r.orderNo, r.clientId, r.name].join(' ').toLowerCase().includes(q)), n = v.size || 25, at = ((v.page || 1) - 1) * n; return { rows: all.slice(at, at + n), total: all.length } },
  'GET admin/ownedMofang': real('连接自有魔方'), 'GET admin/ownedMofang/catalog': () => [], 'POST admin/ownedMofang/*': real('连接自有魔方'),
  'POST admin/challenge': setting('admin/challenge'),
}
for (const key of ['admin/challenge', 'admin/mail', 'admin/branding', 'admin/epay-fees', 'admin/recharge-channels', 'admin/transfer-plugin', 'admin/security'])
  routes['GET ' + key] ??= setting(key)
for (const key of ['admin/challenge', 'admin/epay-fees', 'admin/recharge-channels', 'admin/transfer-plugin']) routes['PATCH ' + key] = setting(key)

const compiled = Object.entries(routes).map(([key, handler]) => {
  const [method, path] = key.split(' ')
  return { method, handler, stars: path.split('*').length - 1, test: RegExp('^' + path.replaceAll('*', '([^/]+)') + '$') }
}).sort((a, b) => a.stars - b.stars)
function dispatch(method, path, body) {
  for (const route of compiled) {
    const found = route.method === method && route.test.exec(path)
    if (!found) continue
    const result = route.handler(body, ...found.slice(1).map(decodeURIComponent))
    if (method !== 'GET' && !/challenge|quote|query|records|terms|preview$/.test(path)) save()
    // 交给页面的是副本，页面改动不会影响这里的数据
    return clone(result ?? {})
  }
  console.warn('[demo] 缺少假接口', method, path)
  fail(422, '演示站未开放此功能，安装后可正常使用')
}
