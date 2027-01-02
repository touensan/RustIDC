(()=>{
// 演示站的虚构数据。IP 用文档保留段，邮箱与域名用 example，不要放真实客户资料。
const DAY = 86400000
const HOUR = 3600000
const START = Date.now()
const IMAGES = [['debian12', 'Debian 12'], ['debian13', 'Debian 13'], ['ubuntu24', 'Ubuntu 24.04 LTS'], ['rocky9', 'Rocky Linux 9'], ['win2022', 'Windows Server 2022'], ['win2025', 'Windows Server 2025']]
  .map(([id, label]) => ({ id, label, osType: id.startsWith('win') ? 'windows' : 'linux' }))

function seed() {
  const now = START
  const hex = n => 'P' + n.toString(16).padStart(32, '0')
  const image = {
    key: '81020', kind: 'select', label: '系统镜像', default: 'debian12',
    values: IMAGES,
  }
  const periods = price => [['monthly', '1 个月', 1, 1], ['quarterly', '3 个月', 3, .97], ['halfyear', '6 个月', 6, .94], ['annually', '1 年', 12, .85]]
    .map(([code, label, months, rate]) => ({ code, label, months, price: Math.round(price * months * rate / 100) * 100 }))
  // 前 9 款按固定规格出售，后面的云服务器和物理机可以切换处理器、线路、IP 和硬盘
  const offers = [
    ['rcs', '云服务器', '通用型 S2', '通用型', '上海', 'cn-sh1', '三线 BGP', '2 核 · 2 GB 内存 · 40 GB 硬盘 · 5 Mbps', 2900, 36],
    ['rcs', '云服务器', '通用型 S4', '通用型', '上海', 'cn-sh1', '三线 BGP', '2 核 · 4 GB 内存 · 60 GB 硬盘 · 10 Mbps', 5900, 22],
    ['rcs', '云服务器', '计算型 C8', '计算型', '上海', 'cn-sh1', '三线 BGP', '4 核 · 8 GB 内存 · 100 GB 硬盘 · 20 Mbps', 12900, 14],
    ['rcs', '云服务器', '计算型 C16', '计算型', '北京', 'cn-bj1', '三线 BGP', '8 核 · 16 GB 内存 · 200 GB 硬盘 · 30 Mbps', 25900, 6],
    ['rgs', '游戏云', '游戏云 G8', '高主频', '广东深圳', 'cn-sz2', '三线 BGP', '容器 · 固定计费 · 8 GB · 30 Mbps', 8800, 12],
    ['rgs', '游戏云', '游戏云 G16', '高主频', '上海', 'cn-sh2', '三线 BGP', '容器 · 固定计费 · 16 GB · 50 Mbps', 16800, 9],
    ['ros', '对象存储', '标准存储 20G', '标准存储', '上海', 'cn-sh1', '默认线路', '20 GB 存储 · 20 Mbps · 标准存储', 990, 99],
    ['ros', '对象存储', '标准存储 200G', '标准存储', '广东深圳', 'cn-sz1', '默认线路', '200 GB 存储 · 50 Mbps · 标准存储', 4900, 66],
    ['ros', '对象存储', '标准存储 1T', '标准存储', '广东深圳', 'cn-sz1', '默认线路', '1000 GB 存储 · 100 Mbps · 标准存储', 18900, 21],
  ].map(([family, category, name, group, region, zone, line, spec, price, stock], i) => ({
    id: hex(0xa100 + i), pid: String(1001 + i), supplier: 'primary', version: 1, family, category, name, group, region, zone, line, spec, stock,
    description: category + '，' + region + '机房，' + line, charge: 'package', active: true, visibility: 'public',
    cost: Math.round(price * .7), mode: 'fixed', value: price, renewMode: 'fixed', renewValue: price,
    options: family === 'rcs' ? [image] : [], periods: periods(price),
  }))
  const AMD = 'AMD EPYC 7K62 / 7702 系列', MILAN = 'AMD EPYC 7A23 系列', GOLD = 'Intel Xeon Gold 第二代', PLAT = 'Intel Xeon Platinum 第四代'
  const v4 = ['ipv4', '独立 IPv4', 1000], native = ['native', '原生 IPv4', 2500]
  const sizes = [['入门版', 1, 1, 20, 2600], ['标准版', 2, 2, 30, 4300], ['进阶版', 2, 4, 40, 6200], ['高配版', 4, 8, 60, 11900], ['旗舰版', 8, 16, 100, 22900]]
  const terms = (fee, hours = 24) => ({
    enabled: true, channel: 'wallet', receipt: true, minutes: hours * 60, fee, version: 'demo-' + fee,
    text: '开通后 ' + hours + ' 小时内可退订，扣除折旧费 ' + (fee / 100).toFixed(2) + ' 元，其余款项退至余额。\n超过 ' + hours + ' 小时未申请退订，系统自动确认收货，也可以提前在实例页确认。\n确认收货后，不再接受个人原因退款。\n退订后立即停机，数据不保留，请先备份。',
  })
  const places = [
    ['中国香港', 'cn-hk1', '香港一区', '优化三网', [AMD, GOLD], [10, 20, 30, 50, 80], 1.1, [v4, native], false],
    ['中国香港', 'cn-hk2', '香港二区', '国际大带宽', [AMD, PLAT], [100, 200, 200, 300, 500], 1, [v4], false],
    ['日本东京', 'jp-tk1', '日本东京 · 极速三网', '极速三网', [AMD], [20, 30, 50, 80, 100], 1.2, [v4], false],
    ['韩国', 'kr-se1', '韩国 · 国际大带宽', '国际大带宽', [MILAN, PLAT], [50, 100, 100, 200, 300], 1.15, [native], false],
    ['美国洛杉矶', 'us-la1', '美国洛杉矶 · 极速双线', '极速双线', [AMD, GOLD], [30, 50, 100, 200, 300], .9, [v4, ['home_ip', '住宅 IP', 6800]], false],
    ['德国法兰克福', 'de-fra1', '德国法兰克福 · 精品 9929', '精品 9929', [AMD], [30, 50, 80, 100, 200], .95, [v4], false],
    ['广东深圳', 'cn-sz1', '广东深圳 · 三线 BGP', '三线 BGP', [GOLD, MILAN], [5, 8, 10, 20, 30], 1.3, [v4, ['nat', '共享 IP', 0]], true],
  ]
  let n = 0
  for (const [region, zone, group, line, cpus, rates, factor, ips, domestic] of places) for (const [c, cpuLabel] of cpus.entries()) for (const charge of ['package_traffic', 'package']) for (const [k, [name, cores, memoryGB, disk, base]] of sizes.entries()) {
    const metered = charge === 'package_traffic', price = Math.round(base * factor * (1 + c * .18) * (metered ? 1 : 1.25) / 100) * 100, out = rates[k], traffic = metered ? [300, 500, 1024, 2048, 4096][k] : 0
    offers.push({
      id: hex(0xb000 + n), pid: 'ry.rcs.' + (201 + n), supplier: 'rainyun', configurable: true, version: 1, family: 'rcs', category: '云服务器', name: 'KVM ' + name, group, region, zone, line, charge, cpuLabel,
      spec: [cores + ' 核', memoryGB + ' GB 内存', disk + ' GB 硬盘', out + ' Mbps', ...(metered ? [traffic + ' GB 流量'] : [])].join(' · '),
      stock: [n * 7 % 23 + 2, 128, n * 5 % 31, 46, n * 3 % 9][n++ % 5], description: '', purchaseNote: zone === 'us-la1' ? '住宅 IP 不支持邮件发送端口。' : '', requireKyc: domestic, recommended: false, metered: null, ipLimit: domestic ? 1 : 3,
      hardware: {
        cores, memoryGB, in: out, out, traffic, backup: true, dedicated: false, media: ['cloud-ssd', 'ssd'], disks: { 'cloud-ssd': disk, ssd: disk },
        packs: metered ? [{ gb: 200, fen: 900 }, { gb: 1024, fen: 3900 }, { gb: 4096, fen: 13900 }] : [], ipRates: ips.map(([id, label, fen]) => ({ id, label, fen })),
        diskRates: [['cloud-ssd', '云 SSD', 40, 500], ['ssd', '本地 SSD', 55, 400]].map(([id, label, fen, max]) => ({ id, name: label, label: disk + ' GB ' + label, base: disk, max, fen, backupFen: 10 })),
        dataDiskRates: [['cloud-ssd', '云 SSD', 40], ['cloud-hdd', '大容量硬盘', 12]].map(([id, label, fen]) => ({ id, name: label, label, fen, min: 10, max: 2000, step: 10 })),
      },
      afterSale: domestic ? undefined : terms(Math.round(price * .12)), trialSupport: domestic ? 'no' : 'yes',
      active: true, visibility: 'public', cost: Math.round(price * .68), mode: 'retail', value: 2000, renewMode: 'retail', renewValue: 2000, options: [], periods: [{ code: 'monthly', label: '月付', months: 1, price }],
    })
  }
  for (const [region, zone, group, line, model, threads, memoryGB, storage, out, price, stock] of [
    ['中国香港', 'cn-hk2', '香港二区', '国际大带宽', '双路 Intel Xeon E5-2680 v4', 56, 64, 960, 1000, 96500, 3],
    ['中国香港', 'cn-hk2', '香港二区', '国际大带宽', '双路 Intel Xeon E5-2650 v4', 48, 64, 960, 1000, 82000, 5],
    ['韩国', 'kr-se1', '韩国 · 国际大带宽', '国际大带宽', '双路 Intel Xeon E5-2680 v4', 56, 128, 1920, 300, 128000, 2],
    ['美国洛杉矶', 'us-la1', '美国洛杉矶 · 极速双线', '极速双线', '双路 Intel Xeon E5-2650 v4', 48, 64, 960, 500, 75500, 4],
    ['广东深圳', 'cn-sz1', '广东深圳 · 三线 BGP', '三线 BGP', '双路 Intel Xeon Gold 6252', 96, 256, 3840, 50, 219000, 0],
  ]) offers.push({
    id: hex(0xc000 + n), pid: 'ry.rbm.' + (17 + n), supplier: 'rainyun', configurable: true, version: 1, family: 'rbm', category: '物理机', name: '专业型 E' + threads, group, region, zone, line, charge: 'package_traffic', cpuLabel: model,
    spec: threads + ' 线程 · ' + memoryGB + ' GB 内存 · ' + storage + ' GB 硬盘 · ' + out + ' Mbps · 1024 GB 流量', stock, description: '', purchaseNote: '', requireKyc: zone === 'cn-sz1', recommended: false, metered: null, ipLimit: 1,
    hardware: { in: out, out, traffic: 1024, storage, dataDiskRates: null, packs: [{ gb: 1024, fen: 2000 }, { gb: 4096, fen: 8000 }], ipRates: [{ id: 'ipv4', label: '独立 IPv4', fen: 500 }] },
    afterSale: zone === 'cn-sz1' ? undefined : terms(6000), trialSupport: zone === 'cn-sz1' ? 'no' : 'yes', active: true, visibility: 'public', cost: Math.round(price * .7), mode: 'retail', value: 2000, renewMode: 'retail', renewValue: 2000,
    options: [], periods: [{ code: 'monthly', label: '月付', months: 1, price }]
  }) && n++
  const find = (zone, size, charge = 'package_traffic') => offers.find(o => o.zone === zone && o.name.endsWith(size) && o.charge === charge)
  const picks = [offers[1], find('cn-hk1', '标准版'), offers[2], offers[5], find('us-la1', '高配版', 'package'), offers[6], find('jp-tk1', '进阶版'), offers[3]]

  const resources = [
    ['web-gateway', 1, 30, '运行中'], ['api-server', 2, 42, '运行中'], ['db-primary', 4, 19, '运行中'], ['mc-survival', 3, 6, '运行中'],
    ['staging', 0, 22, '已关机'], ['tokyo-relay', 6, 3, '运行中'], ['assets-bucket', 5, 88, '运行中'], ['build-runner', 7, 61, '运行中'],
  ].map(([name, k, left, status], i) => {
    const o = picks[k], flexible = o.configurable, fresh = !i
    return {
      id: 'I' + (30001 + i), userId: 'U10001', name, type: o.family, family: o.family, offerId: o.id, category: o.category, productCategory: o.category, quantity: 1,
      region: o.region, line: o.line, spec: o.spec, ip: '192.0.2.' + (11 + i), created: fresh ? now - 5 * HOUR : now - (150 - i * 13) * DAY, expires: now + left * DAY - HOUR,
      rate: o.periods[0].price, status, powerStatus: status === '已关机' ? 'off' : 'on', active: true, lifecycle: 'active', period: 'monthly',
      image: ['Debian 12', 'Ubuntu 24.04 LTS'][i % 2], capabilities: ['renew', 'start', 'stop', 'reboot', 'sync', 'access', ...(flexible ? ['reset', 'reinstall'] : [])], syncedAt: now - 180000,
      options: flexible ? { os: 'debian12', disk_type: 'cloud-ssd', add_disk_size: '0', ip: 'ipv4' } : {}, hostUser: 'root', suspendExempt: false, policy: {}, supplier: o.supplier,
      ...(flexible && o.afterSale ? {
        afterSale: { ...o.afterSale, orderId: 'ORD2027' + (10239 - i), stage: fresh ? 'window' : 'converted', deadline: now + (fresh ? 19 * HOUR : -90 * DAY), monthlyGB: o.hardware.traffic || undefined, confirmedAt: fresh ? null : now - 90 * DAY },
        ...(o.hardware.traffic ? { trafficBytes: Math.round(o.hardware.traffic * .63) * 1073741824, trafficToday: 4.6 * 1073741824, trafficUpdated: now - 240000, trafficReset: now + 12 * DAY } : {}),
      } : {}),
    }
  })

  const people = [
    ['演示客户', 'demo', 'demo@example.com', 368200], ['林舟', 'linzhou', 'linzhou@example.com', 12800], ['小屿工作室', 'island', 'island@example.com', 86050],
    ['陈墨', 'mochen', 'mochen@example.com', 2405], ['北辰网络', 'north', 'north@example.com', 260600], ['周宁', 'zhoun', 'zhoun@example.com', 0],
    ['阿夏', 'axia', 'axia@example.com', 7460], ['青禾科技', 'qinghe', 'qinghe@example.com', 51800], ['木白', 'mubai', 'mubai@example.com', 3700],
    ['江河', 'river', 'river@example.com', 32000], ['蓝杉', 'cedar', 'cedar@example.com', 5300], ['南风游戏', 'nanfeng', 'nanfeng@example.com', 148800],
  ]
  const users = people.map(([name, username, email, balance], i) => ({
    id: 'U' + (10001 + i), accountNo: 10001 + i, name, username, email, phone: i ? '1000000' + (1000 + i) : '13800138000', role: 'user', admin: false,
    origin: 'current', balance, frozen: i === 4 ? 12900 : 0, points: [128, 360, 90, 0, 805, 0, 74, 180, 0, 32, 53, 410][i], emailVerified: true,
    created: now - (200 - i * 14) * DAY, disabled: i === 8, status: i === 8 ? '已停用' : '正常', revision: 1,
    avatar: { kind: 'svg', presetId: i % 10 + 1, url: '', hasCustom: false },
  }))
  const others = Array.from({ length: 18 }, (_, i) => {
    const o = picks[[1, 2, 3, 0, 4, 5, 6][i % 7]], u = users[1 + i % 11]
    return {
      id: 'I' + (30101 + i), userId: u.id, email: u.email, name: ['shop-web', 'cms', 'rust-server', 'blog', 'mirror', 'backup', 'ci-node'][i % 7] + '-' + (i + 1),
      type: o.family, family: o.family, offerId: o.id, category: o.category, region: o.region, spec: o.spec, ip: '198.51.100.' + (20 + i), image: 'Debian 12',
      created: now - (90 - i) * DAY, expires: now + (i * 5 + 2) * DAY, rate: o.periods[0].price, status: i % 8 === 5 ? '已暂停' : '运行中',
      lifecycle: i % 8 === 5 ? 'suspended' : 'active', active: true, capabilities: [], suspendExempt: false, syncedAt: now - 240000,
    }
  })
  resources.forEach(r => { r.email = users[0].email })

  const order = (i, u, name, kind, amount, status, age, res) => {
    const paid = ['已完成', 'partial_refund', 'refunded'].includes(status), o = offers.find(x => x.id === res?.offerId) || offers[i % offers.length]
    return {
      id: 'ORD2027' + String(10240 - i), userId: u.id, email: u.email, name, type: o.family, kind, status, amount, listTotal: amount, held: 0,
      captured: paid ? amount : 0, released: 0, cost: Math.round(amount * .7), created: now - age * HOUR, paid: paid ? now - age * HOUR + 60000 : null,
      expires: now - age * HOUR + 7 * DAY, payAllowed: status === '待支付', resource: res?.id, resourceIds: res ? [res.id] : [], region: res?.region || o.region,
      items: [{ name, offerName: o.name, type: o.family, quantity: 1, amount, listTotal: amount, period: 'monthly', summary: o.spec, region: res?.region || o.region }],
    }
  }
  const orders = [
    order(0, users[0], 'staging-02', '新购', 2900, '待支付', 2),
    ...resources.map((r, i) => order(i + 1, users[0], r.name, i % 3 ? '新购' : '续费', r.rate, '已完成', 30 + i * 71, r)),
  ]
  const otherOrders = others.map((r, i) => order(i + 20, users[1 + i % 11], r.name, i % 4 ? '新购' : '续费', r.rate, ['已完成', '已完成', '待支付', '已完成', '已取消'][i % 5], 3 + i * 9, r))

  let balance = users[0].balance
  const flows = [
    ...orders.slice(1).map(o => ({ amount: -o.amount, kind: '核销', name: o.name + ' · ' + o.kind, orderId: o.id, time: o.paid })),
    { amount: 300000, kind: '充值', name: '在线充值', time: now - 12 * DAY }, { amount: 5000, kind: '赠送', name: '新用户赠送', time: now - 60 * DAY },
  ].sort((a, b) => b.time - a.time).map((f, i) => {
    const row = { ...f, id: 'L' + (88100 - i), created: f.time, userId: 'U10001', email: users[0].email, deltaFrozen: 0, frozen: 0, balance, status: '已完成' }
    balance -= f.amount
    return row
  })

  const news = [
    ['news', '深圳机房例行维护说明', '运维通知', '本周日 02:00 至 04:00 升级网络设备，期间可能出现短时网络抖动，已运行的实例不受影响。'],
    ['news', '香港一区新增原生 IP', '产品动态', '下单时可选独立 IPv4 或原生 IPv4，价格在配置页实时显示。'],
    ['news', '对象存储支持按月订购', '产品动态', '标准存储新增 20 GB 与 200 GB 两档容量，可在产品目录查看。'],
    ['knowledge', '如何查看云服务器的到期时间？', '云服务器', '进入「我的产品 → 全部资源」，打开实例详情即可核实到期时间，并按需续费。'],
    ['knowledge', '如何核对订单和余额变动？', '订单与财务', '在「我的订单」查看冻结、释放和核销金额，在「我的钱包」按月份核对收支明细。'],
    ['knowledge', '如何提交技术工单？', '服务支持', '关联发生故障的实例，说明开始时间、现象与影响范围。请勿在工单中提供密码或密钥。'],
    ['quick', '收集网络故障信息', '技术支持', '您好，请补充故障出现的时间、访问地区、网络运营商和影响范围，以便技术人员核查。'],
    ['quick', '订单核对中', '订单与财务', '您好，我们正在核对这笔订单的处理进度，请先保留原订单，避免重复提交。'],
  ].map(([kind, title, category, content], i) => ({ id: 'K' + (100 + i), kind, title, category, content, status: '发布', updated: now - (i + 1) * DAY, version: 1 }))
  const threads = {}
  const tickets = [
    ['晚间访问有间歇性延迟', '技术支持', '待客户回复', '普通', 0, '近两天晚间访问有间歇性延迟，请协助检查线路。', '已检查节点状态，未发现异常。麻烦提供大致发生时间和访问地区，我们会继续核对线路。'],
    ['月付实例能否改为年付？', '售前咨询', '待处理', '普通', 0, '月付实例到期前能否改为年付，差价怎么算？'],
    ['核对上月订单明细', '订单与财务', '已关闭', '普通', 0, '账单中的订单明细在哪里查看？', '可以在「我的钱包」选择月度账单，按月份核对收支明细。'],
    ['服务器镜像选择', '技术支持', '待处理', '紧急', 3, '需要使用 Debian 系统，如何选择版本？'],
    ['变更带宽咨询', '售前咨询', '处理中', '普通', 4, '希望确认配置变更的计费周期。', '升配按剩余天数补差价，提交后由人工确认。'],
  ].map(([subject, department, status, urgency, who, text, reply], i) => {
    const id = 'T' + (26081 - i), created = now - (i * 7 + 3) * HOUR
    threads[id] = [{ source: 'user', created, message: text }]
    if (reply) threads[id].push({ source: 'staff', created: created + 15 * 60000, message: reply })
    return {
      id, userId: users[who].id, email: users[who].email, subject, department, status, urgency, related: i ? '' : resources[0].id, created,
      updated: created + (reply ? 15 * 60000 : 0), version: 1, assignee: status === '待处理' ? '' : 'demo', answered: reply ? created : 0,
    }
  })
  const plugins = {
    support: { enabled: true, version: 1, departments: ['技术支持', '订单与财务', '售前咨询'] }, quick: { enabled: true, version: 1 },
    knowledge: { enabled: true, version: 1 }, news: { enabled: true, version: 1 }, expiry: { enabled: true, version: 1, days: 7 },
  }

  const tiers = ['promoter', 'junior', 'middle', 'senior'].map((code, i) => ({
    code, name: ['推广员', '初级代理', '中级代理', '高级代理'][i], memberLevel: 'V' + i, payRateBps: [10000, 9000, 8500, 8000][i], secondaryBps: i * 100,
    directTargetFen: [0, 100000, 500000, 2000000][i], secondTargetFen: [0, 0, 100000, 500000][i],
  }))
  const promotion = {
    template: {
      id: 'tpl_default', version: 1, name: '默认代理模板', minPayBps: 8000, baseCommissionBps: 500, registerRewardFen: 0, consumeRewardFen: 0,
      validConsumeMinFen: 1000, leaderboardEnabled: true, announcement: '分享专属链接，邀请好友注册。',
      tips: ['可用 s 参数区分推广渠道。', '通过专属链接或邀请码注册的新客户自动归入您的名下。', '订单退款后，相应佣金将从收益中扣回。', '已结算收益可转入余额续费、购机，也可申请提现。'],
      rules: ['订单完成对账后结算佣金。'], cases: ['普通推广员按 5% 获得提成。'], methods: ['分享邀请链接'], tiers,
      memberLevels: tiers.map(t => ({ code: t.memberLevel, name: t.memberLevel + ' 会员' })),
    },
    profile: {
      uid: 'U10001', username: '演示客户', avatar: users[0].avatar, accountNo: 10001, tierCode: 'junior', tierName: '初级代理', memberLevel: 'V1', memberLabel: 'V1 会员',
      status: 'active', payRateBps: 10000, secondaryBps: 100, promoCode: 'demo', customCode: null, customLogo: '', promoUrl: 'https://idc.example.com/?ref=demo#/register',
      cert: { certNo: 'DEMO-0001', holderName: '演示客户', tierName: '初级代理', issuedAt: now - 40 * DAY, active: true },
    },
    clients: users.slice(1, 9).map((u, i) => ({ uid: u.id, username: u.name, s: ['bilibili', 'blog', ''][i % 3], valid: i % 4 !== 3, totalSpendFen: 12800 * (i + 1), lastOrderAt: now - i * 3 * DAY, created: u.created })),
    applications: [{ id: 'A1', rejectReason: '', reviewer: null, reviewed: null, uid: 'U10005', created: now - 5 * HOUR, status: 'pending', currentTier: 'junior', targetTier: 'middle', contact: 'north@example.com', note: '季度推广额已达标，申请升级' }],
    payouts: [{ id: 'W1', note: '', reviewer: null, uid: 'U10003', created: now - 9 * HOUR, updated: now - 9 * HOUR, amountFen: 12600, status: 'pending', channel: 'withdraw', accountInfo: '示例账户' }],
    coupons: [{ id: 'C1', title: '新人优惠', issuerUid: 'U10001', kind: 'fixed', code: 'SAVE10', active: true, minOrderFen: 5000, valueNum: 1000, maxUses: 200, usedCount: 36, scope: 'admin', targetUid: null, created: now - 20 * DAY, expiresAt: now + 60 * DAY }],
    messages: [],
  }
  promotion.agents = [0, 2, 4, 7].map((n, i) => ({
    uid: users[n].id, username: users[n].name, tierCode: tiers[i].code, memberLevel: 'V' + i, promoCode: users[n].username, customCode: null, status: 'active',
    certNo: 'DEMO-000' + (i + 1), certIssued: now - 40 * DAY, certRevoked: null, updated: now - i * DAY,
  }))

  const exchange = [
    ['深圳 2 核 4 GB', '广东深圳', 3600, 47, 2, 4, 60, 10, 5900, false], ['香港轻量机', '中国香港', 2100, 30, 2, 2, 40, 30, 3900, false], ['上海计算型', '上海', 15800, 76, 4, 8, 100, 20, 12900, false],
    ['洛杉矶大带宽', '美国洛杉矶', 4200, 25, 4, 4, 80, 100, 6900, false], ['staging', '广东深圳', 1900, 22, 2, 2, 40, 5, 2900, true],
  ].map(([name, region, ask, left, cpu, memoryGb, diskGb, bandwidthMbps, renewFen, mine], i) => {
    const expires = now + left * DAY, fee = Math.max(30, Math.round(ask * .01))
    const specs = { name, provider: 'mofang', region, zone: { 中国香港: 'cn-hk1', 美国洛杉矶: 'us-la1' }[region] || 'cn-sz1', image: 'Debian 12', line: 'BGP', cpu, memoryGb, diskGb, bandwidthMbps, trafficGb: 1000, renewFen, renewable: true, expiresAt: expires }
    return {
      id: 'X' + (501 + i), instanceId: mine ? 'I30005' : 'I30' + (201 + i), name, provider: 'mofang', region, image: 'Debian 12', expires, rate: renewFen, renew: true, specs, mode: 'public', state: 'listed',
      deadline: now + (i + 1) * 10 * HOUR, created: now - (i + 1) * 5 * HOUR, updated: now - i * HOUR, mine, ask, remainingDays: left, dailyCostFen: Math.round(ask / left), monthlyEqFen: Math.round(ask / left * 30),
      renewDiffFen: Math.round(ask / left * 30) - renewFen, feeBps: 100, feeFen: fee, sellerNetFen: ask - fee, sellerLabel: mine ? '演示客户' : '卖家 ' + (1002 + i), targetLabel: '', isTarget: false,
      remark: '可立即过户', rejectReason: '', seller: 'U1000' + (i + 1), buyer: null, buyerLabel: null, orderId: null,
    }
  })

  otherOrders[3].status = 'partial_refund'; orders.at(-1).status = 'partial_refund'; orders.at(-2).status = 'refunded'
  const jobs = otherOrders.slice(0, 9).map((o, i) => ({
    id: 'J' + (7301 + i), orderId: o.id, unitNo: 1, status: ['done', 'done', 'review', 'done', 'manual', 'done', 'working', 'done', 'done'][i], supplierPaid: ![4].includes(i), userId: o.userId, email: o.email,
    created: o.created, updated: o.created + 90000, cost: o.cost, step: i === 2 ? '等待核对上游单号' : '', externalId: 'UP' + (55201 + i), instanceId: others[i].id, error: i === 2 ? '上游响应超时' : '', overdue: false,
  }))
  const refunds = [otherOrders[1], otherOrders[3], orders[2]].map((o, i) => ({
    id: 'R' + (901 + i), orderId: o.id, invoiceId: o.id, uid: o.userId, email: o.email, username: users.find(u => u.id === o.userId).name, accountNo: +o.userId.slice(1), orderLabel: o.name, orderState: o.status,
    orderTotalFen: o.amount, paidFen: o.amount, maxRefundableFen: o.amount, amountFen: Math.round(o.amount / 2), channel: 'wallet', instanceAction: 'none', status: i === 1 ? 'completed' : 'pending',
    reason: ['重复购买', '项目结束', '配置选错'][i], externalRefundNo: '', reviewer: '', adminNote: '', created: now - (i + 2) * 6 * HOUR, updated: now - (i + 1) * 5 * HOUR, reviewed: i === 1 ? now - DAY : null,
  }))

  const tasks = [['expiry_reminders', '实例到期多阶段提醒', 1800], ['expiry_lifecycle', '实例到期自动暂停与宽限回收', 600], ['cancellations', '到期退订执行', 600], ['notification_outbox', '邮件通知队列投递与重试', 60], ['rainyun_sync', '雨云实例状态同步', 900], ['session_maintenance', '会话与过期数据清理', 300]]
    .map(([code, name, intervalSecs], i) => ({ code, name, intervalSecs, enabled: true, runCount: 420 - i * 37, failCount: i === 4 ? 2 : 0, lastStatus: 'ok', lastDurationMs: 18 + i * 23, lastRunAt: now - i * 60000, nextRunAt: now + intervalSecs * 1000 }))
  const templates = [
    ['order_delivered', '订单开通交付通知', '订单已开通', '您的订单 {{orderId}} 已交付，请登录控制台查看实例 {{instanceId}}。'], ['order_renewed', '实例续费成功通知', '实例续费成功', '实例 {{instanceId}} 已续费，新到期时间为 {{expiresAt}}。'],
    ['expiry_reminder', '实例到期提醒通知', '实例即将到期', '实例 {{instanceId}} 将于 {{expiresAt}} 到期，剩余 {{daysLeft}} 天，请及时续费。'], ['instance_suspended', '实例欠费暂停通知', '实例已暂停', '实例 {{instanceId}} 已到期暂停，请尽快登录控制台续费。'],
    ['refund_completed', '退款完成通知', '退款已完成', '订单 {{orderId}} 的退款已完成，退款金额为 {{amount}} 元。'], ['ticket_replied', '工单客服回复通知', '工单有新回复', '客服已回复工单 {{ticketId}}，请登录控制台查看详情。'],
  ].map(([eventCode, name, subject, body]) => ({ eventCode, name, subject, body, variables: [...body.matchAll(/{{(\w+)}}/g)].map(m => m[1]), enabled: true, channelEmail: true, channelSite: true }))

  // 网站主机：套餐、节点、客户主机和域名绑定
  const GB = 1073741824, plan = (cpu, memory, disk, traffic, mbps, domains) => ({ cpu_millis: cpu, memory_mib: memory, disk_bytes: disk * 1e6, traffic_bytes: traffic * GB, mbps, concurrency: 16, domain_limit: domains, inode: 8192 })
  const expiry = { window: 7, remind: 7, suspend: 0, isolate: 7, purge: 30 }
  const hosting = {
    offers: [['静态主机 · 免费版', plan(300, 256, 200, 10, 5, 1), { 30: 0 }, 40], ['静态主机 · 个人版', plan(500, 512, 1000, 50, 10, 3), { 30: 600, 90: 1700, 365: 5900 }, 60], ['静态主机 · 企业版', plan(1000, 1024, 5000, 200, 30, 10), { 30: 1900, 365: 18900 }, 20]]
      .map(([name, spec, prices, stock], i) => ({ id: 'H' + (501 + i), name, kind: 'static', supplier: 'native', spec, prices, stock, available: stock - 6 * (i + 1), target: 'hk-web', active: true, visibility: 'public', version: 1, renew: i ? 'auto' : 'freeManual', freeDays: 30, refund: i > 0, requireKyc: false, maxPerUser: i ? 0 : 1, expiry })),
    hosts: [], nodes: [['hk-web-1', '香港网站节点 1', '192.0.2.201', 8420, 212, true], ['hk-web-2', '香港网站节点 2', '192.0.2.202', 3180, 96, true], ['la-web-1', '洛杉矶网站节点', '192.0.2.203', null, null, false]]
      .map(([id, name, ip, mib, gib, online]) => ({ id, name, group: 'hk-web', region: 'overseas', source: ip, public: ip, httpPort: 80, port: 443, water: 20, enabled: online, enrolled: true, online, limits: { ram_floor: 512, disk_floor: 20, psi: 50, swap_pages: 256 }, rates: { cpu_millis: 800, memory_mib: 150, disk_bytes: 200, mbps: 100 },
        capacity: online ? { available_mib: mib, free_gib: gib, accepting: true, certificates: 0, address: { blocked: false, baseline: { source: ip, public: ip, global: [ip] }, current: { source: ip, usable: true, global: [ip] } } } : {} })),
    sites: [], reports: [{ id: 'RP1', host: 'NH7002', domain: 'promo.example.net', reason: '页面疑似仿冒登录，请核对', decision: '' }], failures: [],
    network: { provider: 'direct', dns: 'shared', shared_target: '', audit_minutes: 1440, warn_days: 30, urgent_days: 7, reserved: 'example.com', alias_root: '', zone_name: '', zone: 0, cdn_url: '', account: 0, package: 0, cname_suffix: '', dns_url: '', dns_uid: '', line: '', ttl: 600, verify_tls: true, write_enabled: false, partial_minutes: 45, review_minutes: 1440, domain_limit: 10, txt_minutes: 1440, poll_seconds: 60, sync_attempts: 40, certificates: {}, version: 1, verify_status: 'unknown' },
  }
  hosting.hosts = [['NH7001', 'U10001', 1, 23, 'running', 'www.example.org'], ['NH7002', 'U10003', 2, 120, 'running', 'promo.example.net'], ['NH7003', 'U10007', 0, 4, 'suspended', '']].map(([id, userId, k, left, state, domain], i) => {
    const o = hosting.offers[k], days = Object.keys(o.prices)[0]
    hosting.sites.push({ id, userId, region: 'overseas', direct: true, alias: '192.0.2.20' + (1 + i % 2), entry: '', target: '', limit: o.spec.domain_limit, state: state === 'running' ? 'active' : 'paused', reason: state === 'running' ? '' : '到期暂停', audit: '正常', verify_status: 'unknown', domains: domain ? [{ domain, state: 'active', expires: 0 }] : [] })
    return { id, userId, name: o.name, state, period: days, price: o.prices[days], expires: now + left * DAY, expiry, renew: o.renew, freeDays: 30, refund: o.refund, offerId: o.id, pending: null, task: 'publish/done', reason: state === 'running' ? '' : '到期未续', node: 'hk-web-' + (1 + i % 2), hold: '',
      meter: { disk_bytes: o.spec.disk_bytes * .34, bytes: o.spec.traffic_bytes * .21, gap: false }, limits: { diskBytes: o.spec.disk_bytes, trafficBytes: o.spec.traffic_bytes, domains: o.spec.domain_limit, mbps: o.spec.mbps, concurrency: 16 } }
  })

  // 上游：雨云导入与售后规则、魔方站点连接
  const shelf = offers.filter(o => o.supplier === 'rainyun')
  const item = o => ({ pid: o.pid, name: o.name, family: o.family, category: o.category, region: o.region, zone: o.zone, group: o.group, line: o.line, spec: o.spec, charge: o.charge, cpuLabel: o.cpuLabel, stock: o.stock, cost: o.cost, trial: o.trialSupport === 'yes' })
  const rain = {
    configured: true, afterOnly: true, name: '雨云', lastSync: now - 8 * 60000, history: 12, failed: [], upstreamMinRateBps: 10000,
    items: [...shelf.map(item), ...Array.from({ length: 24 }, (_, i) => ({ ...item(shelf[i * 3]), pid: 'ry.rcs.' + (901 + i), name: 'KVM 新款 ' + (i + 1) }))],
  }
  rain.total = rain.items.length
  const trial = {
    enabled: true, acceptOrders: true, siteAllowed: true, mysqlSupported: true, renewBlocked: false, keyError: false, pending: null, alerts: [], earlyReceipts: [], funding: 'rolling', gapFen: 200000, gapCount: 20,
    renewEnabled: true, renewFen: 300000, renewCount: 30, observeMinutes: 180, dailyFen: 50000, dailyCount: 30,
    rules: { ratioBps: 20000, minimumFen: 0, reserveBps: 1000, toleranceFen: 0, syncEnabled: true, stockMinutes: 10, quoteMinutes: 360, quoteGapMs: 600, gatewayLimit: 5, firstDayGB: 30, soldPercent: 75, dropPercent: 30, markupBps: 2000, unverifiedLimit: 3, identityNote: '本站未强制实名认证', blockedWords: ['上游', '供应商'], source: '上游接口', date: new Date(now).toISOString().slice(0, 10),
      regions: places.map(([, zone, , , , , , ips, domestic]) => ({ zone, enabled: !domestic, ip: ips[0][0], requireKyc: domestic, note: '' })) },
    plan: { count: 2, gap: 6800, balance: 41200, deadline: now + 19 * HOUR, unpaid: 0, received: 9200, other: 0, checked: now - 60000, orders: [['ORD202710239', 19, 4700, 0], ['ORD202710216', 21, 6900, 6800]].map(([oid, h, due, gap]) => ({ oid, deadline: now + h * HOUR, due, gap, stage: 'window', amount: due, cash: due, estimate: false })) },
    shelf: { running: false, checked: now - 8 * 60000, rpm: 100, keyType: 'bearer', recent444: 0, auth: {}, warning: null, responses: [], progress: { total: 0, done: 0 }, result: { listed: shelf.filter(o => o.stock).length, empty: shelf.filter(o => !o.stock).length, skipped: { 地区未支持: 10 }, pending: [] } },
  }
  const mofang = { driver: 'mofang', platform: '魔方财务', origin: 'https://idc.example.net', owner: '1024', configured: true, verified: true, checked: now - 20 * 60000, balance: 128800, total: 3, lastSync: now - 2 * HOUR, items: offers.slice(0, 3).map(o => ({ ...item(o), pid: 'mf' + o.pid, name: o.name + '（外部站点）' })) }

  const permissionCatalog = [
    ['概览与客户', ['overview.read', '查看概览'], ['customers.read', '查看客户'], ['customers.write', '编辑客户'], ['customers.security', '客户安全与会话']],
    ['商品与供应商', ['products.read', '查看商品'], ['products.write', '管理商品和定价'], ['suppliers.read', '查看供应商'], ['suppliers.write', '管理供应商']],
    ['实例与订单', ['instances.read', '查看实例'], ['instances.manage', '管理实例'], ['orders.read', '查看订单与任务'], ['orders.review', '审核订单与任务']],
    ['财务', ['finance.read', '查看财务记录'], ['finance.credit', '余额调整'], ['finance.recharge', '充值审核'], ['finance.payout', '提现审核'], ['finance.settings', '支付设置']],
    ['推广与交易', ['promotion.read', '查看推广'], ['promotion.manage', '管理推广'], ['exchange.read', '查看交易'], ['exchange.manage', '管理交易']],
    ['工单与内容', ['tickets.read', '查看工单'], ['tickets.manage', '处理工单'], ['content.manage', '管理内容']],
    ['审计与安全', ['audit.read', '查看审计日志'], ['security.manage', '管理安全、员工与角色']],
  ].map(([group, ...items]) => ({ group, items: items.map(([code, label]) => ({ code, label })) }))

  return {
    admin: { id: 'U10000', accountNo: 10000, name: '演示站长', username: 'admin', email: 'admin@example.com', emailVerified: true, avatar: { kind: 'svg', presetId: 3, url: '', hasCustom: false }, admin: true, role: 'admin', roleCode: 'super_admin', roleName: '超级管理员', permissions: ['*'], mfaEnabled: false },
    hosting, rain, trial, mofang, offers, resources, others, users, orders, otherOrders, flows, jobs, refunds, rainRefunds: [{ oid: otherOrders[1].id, ticket: 'DEMO-7781', state: 'submitted', amount: 0, customer: otherOrders[1].amount, note: '示例工单，等待上游处理' }], trialCosts: [{ oid: orders[1].id, settlement: 'estimated', cost: 320, beforeFen: 41520, afterFen: 41200, note: '' }], promotion, exchange, tasks, templates, permissionCatalog, threads,
    desk: { plugins, items: news, tickets, read: [] }, cart: [], quotes: {}, operations: [], cancellations: [], recharges: [], next: 1,
    messages: [{ id: 'M1', kind: 'system', recipientUid: 'U10001', senderName: '系统通知', title: 'tokyo-relay 即将到期', body: '实例将在 3 天内到期，请及时续费。', created: now - 4 * HOUR, readAt: null }],
    sessions: ['Chrome · Windows', 'Safari · iPhone'].map((userAgent, i) => ({ sessionId: 'S' + i, current: !i, ip: '192.0.2.' + (210 + i), userAgent, created: now - (i + 1) * DAY, lastSeen: now - i * 7 * HOUR, expires: now + 7 * DAY })),
    site: { siteName: 'RustIDC', icpNumber: '', registrationOpen: true, requireEmailVerifyOnRegister: false, emailCodeLoginEnabled: false, maintenanceMode: false, maintenanceMessage: '', upstreamBalanceAlertFen: 5000 },
    agreements: [['tos', '服务条款'], ['privacy', '隐私政策'], ['refund', '退款规则']].map(([kind, title], i) => ({ id: 'G' + i, kind, title, body: title + '示例正文，安装后可在运营后台修改。', versionTag: 'v1', active: true, created: now - 30 * DAY })),
    groups: [{ id: 'grp_default', name: '默认客户', discountBps: 10000 }, { id: 'grp_vip', name: '高级客户', discountBps: 10000 }],
    kyc: ['青禾科技', '北辰网络', '南风游戏'].map((name, i) => ({ id: 'E' + i, uid: ['U10008', 'U10005', 'U10012'][i], email: ['qinghe', 'north', 'nanfeng'][i] + '@example.com', name, kind: 'enterprise', companyName: name + '（示例）有限公司', creditCode: '91000000DEMO00000' + i, legalPerson: '示例法人', contactPhone: '13800138000', licenseNote: '', status: i ? 'approved' : 'pending', created: now - (i + 1) * 20 * HOUR, rejectReason: '' })),
    merchants: [{ id: 'D1', uid: 'U10005', email: 'ops@example.net', name: '北辰网络', status: 'active', allowedOfferIds: [], dailyLimitFen: 500000, discountBps: 9500, keySuffix: '7f3a' }],
    credits: [['人工充值', 50000, 'U10003', '线下转账'], ['赠送', 5000, 'U10002', '新用户活动'], ['人工充值', 120000, 'U10012', '对公汇款']].map(([kind, amount, userId, reason], i) => ({ id: 'CR' + (41 + i), kind, amount, userId, email: users.find(u => u.id === userId).email, reference: 'DEMO-' + (i + 1), reason, time: now - (i + 1) * 2 * DAY, created: now - (i + 1) * 2 * DAY })),
    audit: [['修改商品', offers[1].name, '调整续费价格'], ['人工入账', 'U10003', '线下转账 500.00 元'], ['创建角色', '客服专员', '授予工单权限'], ['工单回复', 'T26081', '技术支持'], ['审核实名', '北辰网络', '通过']].map(([action, target, detail], i) => ({ id: 'AU' + (600 - i), action, target, detail, actor: '演示站长', time: now - (i + 1) * 5 * HOUR, created: now - (i + 1) * 5 * HOUR })),
    exceptions: [1, 2].map(n => ({ id: 'EX' + n, channel: 'alipay', outTradeNo: 'PAY20270' + n, tradeNo: 'TX20270' + n, orderId: otherOrders[n].id, uid: otherOrders[n].userId, reason: '回调金额不匹配', status: 'open', payload: {}, resolutionNote: '', resolver: '', amountFen: 2000 * n, created: now - n * 11 * HOUR, resolved: null })),
    deliveries: Array.from({ length: 24 }, (_, i) => ({ id: 'N' + i, eventCode: templates[i % 6].eventCode, subject: templates[i % 6].subject, recipientEmail: users[i % 12].email, created: now - i * 2 * HOUR, sentAt: i % 9 === 4 ? null : now - i * 2 * HOUR + 3000, attempts: i % 9 === 4 ? 3 : 1, maxAttempts: 3, status: i % 9 === 4 ? 'failed' : 'sent', lastError: i % 9 === 4 ? 'SMTP timeout' : '' })),
    staff: [['演示站长', 'admin', 'super_admin', '超级管理员'], ['客服小林', 'support', 'support', '客服专员'], ['财务小周', 'finance', 'finance', '财务专员']].map(([name, username, roleCode, roleName], i) => ({ uid: 'A' + i, id: 'A' + i, name, username, accountNo: 100 + i, email: username + '@example.com', roleCode, roleName, roleId: 'role_' + roleCode, active: true, activeSessions: i ? 1 : 2, mfaEnabled: i < 2, created: now - (90 - i * 20) * DAY })),
    roles: [['super_admin', '超级管理员', ['*']], ['support', '客服专员', ['overview.read', 'customers.read', 'orders.read', 'instances.read', 'tickets.read', 'tickets.manage', 'content.manage']], ['finance', '财务专员', ['overview.read', 'orders.read', 'finance.read', 'finance.credit', 'finance.recharge', 'finance.payout']]].map(([code, name, permissions]) => ({ id: 'role_' + code, code, name, description: '', isSystem: true, permissions })),
    settings: {
      'admin/challenge': { kind: 'digits', length: 4, mailDigits: 6 }, 'admin/mail': { enabled: false, retryAfter: 0, method: 'SMTP', sender: 'noreply@example.com', recipient: 'demo@example.com', lastAt: now - DAY, status: '发送成功' }, 'admin/branding': { revision: 1, name: 'RustIDC' },
      'admin/epay-fees': { feeRatePercent: '0.6', recent: [] }, 'admin/recharge-channels': { offline: true, wechat: false, alipay: false, transferVersion: 1 },
      'admin/transfer-plugin': { enabled: true, contact: '', qr: '', image: '', html: '<p>演示站不收款，这里显示收款说明。</p>', version: 1 }, 'admin/security': { ipAllowlist: [], currentIp: '192.0.2.210', requireMfaForAdmins: false },
      'admin/exchange/settings': { enabled: true, pushEnabled: true, allowFreePush: true, requireReview: true, feeBps: 100, minFeeFen: 30, listingHours: 48, minRemainHours: 24, minAskFen: 1, maxAskFen: 100000000, allowedProviders: ['mofang'] },
    },
    policy: { reminderDays: [7, 3, 1], graceDays: 3, reclaimAfterDays: 10, autoSuspendEnabled: true, autoReclaimEnabled: false },
    archive: [['林舟', 2, 'Active', 12900], ['陈墨', 4, 'Active', 5900], ['北辰网络', 5, 'Cancelled', 29900], ['小屿工作室', 3, 'Active', 8800], ['周宁', 6, 'Suspended', 4500], ['阿夏', 7, 'Cancelled', 1900], ['青禾科技', 8, 'Active', 16800], ['木白', 9, 'Cancelled', 3600]].map(([name, n, status, amount], i) => { const created = now - (410 + i * 23) * DAY; return { source: '旧站', id: String(1208 - i * 7), orderNo: new Date(created).toISOString().slice(0, 10).replaceAll('-', '') + (3107 + i * 13), clientId: '1000' + n, name, amount, status, created } }),
    recharged: [['U10003', 20000, 2], ['U10005', 50000, 7]].map(([id, amount, h], i) => ({ id: 'RC' + (3302 - i), accountNo: users.find(u => u.id === id).accountNo, amount, submitted: now - h * HOUR })),
    runs: [[0, 12, 0, '提醒 12 台实例'], [3, 21, 2, '投递 21 封，2 封等待重试'], [4, 26, 0, '同步 26 台实例'], [1, 1, 0, '暂停 1 台到期实例'], [5, 9, 0, '清理 9 条过期会话']].map(([i, processed, failed, summary], n) => ({ id: 'RUN' + (910 - n), taskCode: tasks[i].code, startedAt: now - (n + 1) * 7 * 60000, triggerBy: n === 2 ? 'admin' : 'cron', durationMs: 40 + n * 23, status: 'ok', processed, failed, summary })), events: [], restrictions: {},
  }
}

// 示例付款凭证图片
const proof = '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'

// 假接口。键是「方法 路径」，* 匹配一段。新接口在这里加一条即可，check.mjs 会列出漏掉的。
// 数据只放在当前标签页里：客户下的单，切到运营后台也能看到。关掉标签页或点「重置」就还原。
const STORE = 'rustidc-demo-1e56c34c85f5'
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
const workspacePage = location.pathname.startsWith('/RustIDC/workspace')
// 从后台退出，或从「运营后台」入口进来，登录页填站长账号
let asking = !workspacePage && (new URLSearchParams(location.search).get('as') === 'admin' || db.pick)
const WORKSPACE = '/RustIDC/workspace/#/admin'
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

// 拦住本站接口请求，由 api.js 在浏览器里回答，任何数据都不会发往服务器。
const ROOT = '/RustIDC/'
const ENTRY = { user: ROOT + 'console/#/login', admin: ROOT + 'console/?as=admin#/login' }
// 直接打开运营后台时，先去登录页，站长账号已经填好；登录过就不用再登
const leaving = workspacePage ? !db.signed.admin : asking && db.signed.admin
if (leaving) location.replace(workspacePage ? ENTRY.admin : WORKSPACE)
// 回到后台就当作已经退出代客登录
if (workspacePage) db.imp = db.back = null

const nativeFetch = window.fetch.bind(window)
window.fetch = async (input, init = {}) => {
  const url = new URL(input instanceof Request ? input.url : input, location.href)
  if (url.origin !== location.origin || !url.pathname.startsWith('/api/v1/')) return nativeFetch(input, init)
  if (leaving) return new Promise(() => {})
  const method = (init.method || 'GET').toUpperCase()
  await new Promise(done => setTimeout(done, 60))
  const reply = (status, body) => new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })
  try {
    return reply(200, dispatch(method, url.pathname.slice(8), typeof init.body === 'string' ? JSON.parse(init.body) : undefined))
  } catch (e) {
    if (!e.status) console.error('[demo]', method, url.pathname, e)
    return reply(e.status || 422, { code: e.code || 'DEMO', message: e.status ? e.message : '演示站未开放此功能，安装后可正常使用', details: e.details, requestId: 'demo' })
  }
}
window.addEventListener('pageshow', e => { if (e.persisted) db = restore() || db })

// 项目页带子目录，把站内的根路径链接补上前缀。
const fixLink = e => {
  const link = e.target.closest?.('a[href]')
  if (!link || link.origin !== location.origin || link.pathname.startsWith(ROOT)) return
  link.href = ROOT + link.pathname.slice(1) + link.search + link.hash
}
// pointerdown 让中键、右键新标签打开也走对地址
for (const type of ['pointerdown', 'click']) document.addEventListener(type, fixLink, true)

// 登录和注册页：账号、密码、验证码都先填好，点一下就能进去。改成别的内容也能登录。
const PASS = 'demo123456'
let who = asking ? 'admin' : 'user', filled = new WeakSet()
function put(input, value, again) {
  if (!input || input.disabled || !again && (filled.has(input) || input.value)) return
  filled.add(input)
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, value)
  input.dispatchEvent(new Event('input', { bubbles: true }))
}
function prefill(again) {
  const card = document.querySelector('form.auth-card'), find = name => card?.querySelector(`input[name="${name}"]`)
  for (const input of document.querySelectorAll('.challenge .imageCode input')) put(input, '2357')
  // 弹窗里要求输入当前密码的地方
  for (const input of document.querySelectorAll('input[type="password"][autocomplete="current-password"]')) if (!card?.contains(input)) put(input, PASS)
  if (!card || !find('account')) return
  const signup = !!find('nickname')
  put(find('nickname'), '演示客户')
  put(find('account'), signup ? 'demo@example.com' : who === 'admin' ? 'admin@example.com' : 'demo@example.com', again)
  put(find('password'), PASS, again)
  put(find('confirmation'), PASS)
  const consent = card.querySelector('.auth-consent input[type="checkbox"]')
  if (consent && !consent.checked && !filled.has(consent)) { filled.add(consent); consent.click() }
  if (card.querySelector('.demoEntry')) return
  const note = document.createElement('div')
  note.className = 'demoEntry'
  note.innerHTML = signup ? '<p>资料已填好，点「注册」即可进入。</p>' : '<p>账号已填好，点「登录」即可进入。</p><div role="group" aria-label="演示账号"><button type="button" data-who="user">客户账号</button><button type="button" data-who="admin">站长账号</button></div>'
  const mark = () => note.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.who === who))
  note.onclick = e => { const pick = e.target.dataset?.who; if (pick) { who = pick; mark(); prefill(true) } }
  mark()
  card.querySelector('header')?.after(note)
}

function banner() {
  const bar = document.createElement('aside')
  bar.id = 'demoBar'
  bar.setAttribute('translate', 'no')
  const here = () => workspacePage ? 2 : location.pathname.startsWith(ROOT + 'console') ? 1 : 0
  bar.innerHTML = '<b>演示站</b><span>数据虚构，操作只在本页生效</span><a href="' + ROOT + '">官网</a><a href="' + ENTRY.user + '" data-to="user">用户中心</a><a href="' + ENTRY.admin + '" data-to="admin">运营后台</a><a href="https://github.com/touensan/RustIDC">GitHub</a><button type="button" data-do="reset">重置</button><button type="button" data-do="close" aria-label="收起演示提示">×</button>'
  bar.querySelectorAll('a')[here()].setAttribute('aria-current', 'page')
  bar.onclick = e => {
    const to = e.target.dataset.to, act = e.target.dataset.do
    if (act === 'close') { bar.remove(); document.documentElement.classList.remove('demoBarred') }
    if (act === 'reset') { reset(); location.assign(ROOT) }
    // 已经登录过的身份直接进去，不用再点一次登录
    if (to && db.signed[to]) { e.preventDefault(); location.assign(ROOT + (to === 'admin' ? 'workspace/#/admin' : 'console/#/home')) }
  }
  const css = document.createElement('style')
  // 固定在最上面单独占一行，页头和侧栏整体下移，不压住任何内容
  css.textContent = ':root{--demo:0px}:root.demoBarred{--demo:34px}:root.demoBarred body{padding-top:34px}'
    + '#demoBar{position:fixed;inset:0 0 auto;z-index:900;box-sizing:border-box;height:34px;display:flex;align-items:center;justify-content:center;gap:16px;padding:0 10px;overflow-x:auto;scrollbar-width:none;background:#17211f;color:#e8efed;font:13px/20px system-ui,sans-serif;white-space:nowrap}#demoBar>*{flex:none}#demoBar a{color:#b9cfca;text-decoration:none}#demoBar a:hover,#demoBar a[aria-current]{color:#fff}#demoBar a[aria-current]{font-weight:600}#demoBar span{color:#93a8a3}#demoBar button{min-width:26px;height:26px;padding:0 6px;border:0;border-radius:6px;background:none;color:#b9cfca;font:inherit;cursor:pointer}#demoBar button:hover{background:#ffffff1f}#demoBar [data-do=close]{font-size:16px}'
    + '.demoBarred .top.t-layout__header{top:var(--demo)}.demoBarred .shell .sidebar.t-layout__sider{top:calc(var(--top) + var(--demo))}.demoBarred .shell .overlay{top:calc(var(--top) + var(--demo))}.demoBarred .mast{top:var(--demo)}.demoBarred .impersonationBanner{top:calc(var(--top) + var(--demo))}.demoBarred .languagePanel{top:calc(56px + var(--demo))}.demoBarred .reader nav{top:calc(var(--bar) + var(--gap) + var(--demo))}.demoBarred .veil{top:calc(var(--bar) + var(--demo))}.demoBarred :is(.shell,.workspace){min-height:calc(100vh - var(--demo))}.demoBarred .shopColumns .shopSummary{top:calc(var(--top) + var(--g) + var(--demo))}'
    + '@media(max-width:640px){#demoBar{gap:13px;justify-content:space-between;font-size:12px}#demoBar span{display:none}#demoBar button{padding:0 2px}.demoBarred .bar nav{top:calc(var(--bar) + 8px + var(--demo))}}@media print{#demoBar{display:none}:root.demoBarred body{padding-top:0}}'
    + '.demoEntry{display:grid;gap:10px;margin:0 0 16px;padding:12px;border:1px solid var(--stroke,#dfe6e4);border-radius:10px;font-size:13px;line-height:20px}.demoEntry p{margin:0;color:var(--auth-muted,#5c6b68)}.demoEntry div{display:grid;grid-template-columns:1fr 1fr;gap:8px}.demoEntry button{height:36px;border:1px solid var(--stroke,#dfe6e4);border-radius:8px;background:none;color:inherit;font:inherit;cursor:pointer}.demoEntry button[aria-pressed=true]{border-color:#168a7d;color:#168a7d;font-weight:600}'
  document.head.append(css)
  document.body.prepend(bar)
  document.documentElement.classList.add('demoBarred')
}
document.addEventListener('DOMContentLoaded', () => {
  banner()
  let queued = false
  const later = () => { if (!queued) { queued = true; requestAnimationFrame(() => { queued = false; prefill() }) } }
  new MutationObserver(later).observe(document.body, { childList: true, subtree: true })
  window.addEventListener('hashchange', () => { filled = new WeakSet(); setTimeout(later, 60) })
  later()
})
window.addEventListener('pagehide', save)

})()
