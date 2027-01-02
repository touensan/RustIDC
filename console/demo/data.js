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
