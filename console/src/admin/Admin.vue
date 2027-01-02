<script setup>
import {siteName as defaultSiteName, siteLogo} from '../brand.js'
import Hosting from '../Hosting.vue'
import HostingNetwork from './HostingNetwork.vue'
import { LogoutIcon } from 'tdesign-icons-vue-next'
import SectionTabs from '../SectionTabs.vue'
import BrandLogo from '../BrandLogo.vue'
import AutomationDesk from './AutomationDesk.vue'
import NotifyDesk from './NotifyDesk.vue'
import UpgradeDesk from './UpgradeDesk.vue'
import InstanceDesk from './InstanceDesk.vue'
import PageMotion, { reserveViewport } from '../PageMotion.vue'
import { computed, provide, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import { api, uuid } from '../api.js'

import ServiceHub from '../service/ServiceHub.vue'
import Records from './Records.vue'
import ArchivedOrders from './ArchivedOrders.vue'
import Verification from './Verification.vue'
import Recharges from './Recharges.vue'
import EpayFees from './EpayFees.vue'
import MailChannel from './MailChannel.vue'
import Customers from './Customers.vue'
import Branding from './Branding.vue'
import SiteDesk from './SiteDesk.vue'
import VerificationDesk from './VerificationDesk.vue'
import DownstreamDesk from './DownstreamDesk.vue'
import SupplyDesk from './SupplyDesk.vue'
import ExchangeDesk from './ExchangeDesk.vue'
import PromotionDesk from './PromotionDesk.vue'
import TrafficReview from './TrafficReview.vue'
import Editor from './Editor.vue'
import StaffDesk from './StaffDesk.vue'
import RefundDesk from './RefundDesk.vue'
import FinanceReport from './FinanceReport.vue'
import PaymentExceptions from './PaymentExceptions.vue'
import ManualPayment from './ManualPayment.vue'
import Trace from './Trace.vue'
import { money, time, pending } from './model'
import { pageUpdated } from '../pageRefresh'
import './admin.css'

const props = defineProps({user:Object})
const session = shallowRef(null)
const user = computed(()=>props.user || session.value)
provide('operatorMfaEnabled',computed(()=>!!user.value?.mfaEnabled))
const permissions = computed(()=>user.value ? user.value.permissions || ['*'] : [])
const can = code => permissions.value.includes('*') || permissions.value.includes(code)
const access = {
  hosting:'instances.manage', 'hosting-network':'suppliers.write',
  overview:'overview.read', catalog:'suppliers.read', suppliers:'suppliers.read', offers:'products.read', users:'customers.read',
  instances:'instances.read', automation:'instances.read', notify:'content.manage', promotion:'promotion.read', exchange:'exchange.read',
  orders:'orders.read', legacy:'orders.read', jobs:'orders.read',
  refunds:'finance.read', reports:'finance.read', 'payment-exceptions':'finance.read',
  bills:'finance.read', ledger:'finance.read', credits:'finance.read', tickets:'tickets.read',
  branding:'site.manage', content:'content.manage', plugins:'security.manage', audit:'audit.read',
  settings:'finance.settings', verification:'security.manage', mail:'security.manage'
}
const sitePermissions=computed(()=>[can('site.manage'),can('content.manage'),can('customers.read') && can('customers.write')])
const allowed = key => key==='staff' || can(access[key]) ||
  (key==='site' && sitePermissions.value.some(Boolean)) ||
  (key==='kyc' && (can('customers.read') || can('customers.write'))) ||
  (key==='downstream' && (can('suppliers.read') || can('suppliers.write'))) ||
  (['automation','instances'].includes(key) && can('instances.manage')) ||
  (key==='tickets' && can('tickets.manage')) ||
  (key==='refunds' && can('finance.credit')) ||
  (key==='payment-exceptions' && can('finance.recharge')) ||
  (key==='promotion' && can('finance.payout')) || (key==='recharges' && (can('finance.recharge') || can('finance.settings')))
const navigation = [
  ['overview', '运营概览', 'Dashboard'],
  ['catalog', '供应商管理', 'Internet', '产品与服务'],
  ['offers', '商品与定价', 'Layers'],
  ['downstream', '下游供货', 'Share'],
  ['users', '用户列表', 'UserCircle', '客户与交易'],
  ['kyc', '企业实名审核', 'Certificate'],
  ['instances', '实例列表', 'Server'],
  ['hosting', '主机域名', 'Internet'],
  ['hosting-network','主机网络设置','Internet'],
  ['promotion','推广中心','Share'],
  ['exchange','交易市场','Cart'],
  ['orders', '订单管理', 'FilePaste'],
  ['legacy', '历史订单', 'History'],
  ['jobs', '采购核对', 'Secured'],
  ['bills', '账单列表', 'ViewList', '财务管理'],
  ['ledger', '资金流水', 'ChartLine'],
  ['credits', '人工入账', 'Wallet'],
  ['refunds', '退款管理', 'Wallet'],
  ['reports', '营收报表', 'ChartLine'],
  ['payment-exceptions', '支付异常', 'Secured'],
  ['tickets', '工单管理', 'Service', '服务支持'],
  ['content', '内容管理', 'File'],
  ['plugins', '插件中心', 'GridView', '系统'],
  ['branding', '站点标识', 'Setting'],
  ['site', '站点与协议', 'Setting'],
  ['automation', '自动化与任务', 'History'],
  ['notify', '通知模板与日志', 'Notification'],
  ['audit', '操作审计', 'History'],
  ['recharges', '充值与核款', 'Wallet'],
  ['settings', '收款与认证', 'Setting'],
  ['verification', '验证码设置', 'Secured'],
  ['mail', '邮件服务', 'Notification'],
  ['staff','安全与权限','Secured'],
]
const pages = computed(()=>{
  let group
  return navigation.flatMap(([key,title,icon,heading])=>{
    if(heading)group=heading
    if(!allowed(key))return []
    const row=[key,title,icon,group]
    group=undefined
    return [row]
  })
})
const menuPages = computed(() => pages.value.filter(([key]) => key !== 'staff' || can('security.manage')))
const route = ref(location.hash)
const section = computed(() => {
  const key = route.value.split('?')[0].split('/')[2]
  return pages.value.find(p => p[0] === (key === 'suppliers' ? 'catalog' : key)) || pages.value[0]
})
const page = computed(() => section.value[0])
watch(section, ([,label])=>{document.title=label+' - ' + defaultSiteName + ' 运营后台'}, {immediate:true})
const keyword = computed(() => new URLSearchParams(route.value.split('?')[1]).get('q') || '')
const initialState = computed(()=>new URLSearchParams(route.value.split('?')[1]).get('state') || '')
const mini = ref(false), mobile = ref(false), dark = ref(false)
try { dark.value = localStorage.getItem('rustidc-appearance') === 'dark' } catch {}
watch(dark, value => {
  const theme = value ? 'dark' : 'light'
  document.documentElement.setAttribute('theme-mode', theme)
  try { localStorage.setItem('rustidc-appearance', theme) } catch {}
}, { immediate: true })
const db = shallowRef(null)
const reading = ref(false), writing = ref(false), updated = ref(0)
const busy = computed(() => reading.value || writing.value)
provide(pageUpdated, updated)
const error = ref(''), notice = ref('')
const editor = shallowRef(null), editError = ref(''), traceId = ref(''), focus = ref('')
const activity=ref(0), settingTab=ref(0)
const settingItems=computed(()=>[
  '充值与核款',
  ...(can('finance.settings')?['在线服务',...(db.value?.channels?.epay?['手续费']:[]),'收款指引']:[])
])
watch(page,()=>{settingTab.value=0})
const customerId = ref('')
const instance=ref(null)
const upgradeRevision=ref(0)
async function managed(result){
  upgradeRevision.value++
  instance.value=null
  notice.value=result.message
  await refresh(false,true)
}
const users = computed(() => {
  const rows = new Map((db.value.users || []).map(u => [u.id, { ...u, instances: 0, orders: 0, spent: 0 }]))
  for (const o of db.value.orders) {
    const u = rows.get(o.userId)
    if (u) { u.orders++; u.spent += o.captured }
  }
  for (const r of db.value.instances) {
    const u = rows.get(r.userId)
    if (u) u.instances++
  }
  return rows
})
const selectedCustomer = shallowRef(null)
function showCustomer(row) {
  if (row.origin !== 'current') return
  selectedCustomer.value = row
  customerId.value = row.id
}
watch(customerId, id => { activity.value=0; if (!id) selectedCustomer.value = null })
const customer = computed(() => customerId.value && (users.value.get(customerId.value) ||
  (selectedCustomer.value?.id === customerId.value && selectedCustomer.value)))
const related = key => db.value[key].filter(r => r.userId === customerId.value)
const imported = computed(() => new Set(db.value.offers.map(o => o.pid)))
const orderState={partial_refund:'部分退款',refunded:'已退款'}
const queue = computed(() => db.value.recentReview || db.value.jobs.filter(pending))
const totals = computed(() => {
  const s = db.value.stats
  return [
    ['累计核销销售', money(s.sales)], ['今日销售',money(s.todaySales)], ['本月销售',money(s.monthSales)],
    ['采购成本',money(s.cost)], ['冻结资金',money(s.held)], ['客户数',s.activeCustomers ?? s.users],
    ['活跃实例',s.activeInstances], ['对账异常',s.anomalyCount ?? db.value.reconcile?.discrepancyCount],
  ]
})
const todos=computed(()=>[
  ['pendingRecharges','待审充值','recharges','','finance.recharge'],
  ['pendingRefunds','待审退款','refunds'],
  ['openPaymentExceptions','支付异常','payment-exceptions'],
  ['openTickets','待处理工单','tickets'],
  ['breachedTickets','工单SLA超时','tickets'],
  ['pendingEnterpriseKyc','待审企业实名','kyc'],
  ['openSupplierAlerts','上游余额告警','suppliers'],
  ['pendingApplications','待审代理','promotion'],
  ['pendingPayouts','待审提现','promotion','','finance.payout'],
  ['pendingExchange','待审交易','exchange'],
  ['pendingUpgrades','待办升降配','instances','','instances.manage'],
  ['pendingCancellations','待审退订','automation','pending'],
  ['reclaimPending','待回收实例','automation'],
  ['failedNotifications','失败通知','notify'],
  ['reviewJobs','采购核对','jobs','review'],
  ['manualJobs','人工交付','jobs','manual'],
  ['expiring7dInstances','7日内到期实例','instances']
].filter(([field,,key,,permission])=>db.value.todos?.[field]!=null && allowed(key) && (!permission || can(permission))))
const health=computed(()=>{
  const w=db.value.worker || {}
  return [['最近心跳',time(w.lastTickAt)],['累计轮询',w.ticksTotal],['已处理',w.jobsProcessed],
    ['失败',w.jobsFailed],['执行中',w.inFlightJobs],['最近同步',time(w.lastSyncAt)]]
})
function jump(key,state){
  if(state) location.hash='#/admin/'+key+'?state='+encodeURIComponent(state)
  else go(key)
}
function home() { location.hash = '#/home' }
function go(key, q = '') {
  if(!allowed(key))return
  mobile.value = false
  location.hash = '#/admin/' + key + (q ? '?q=' + encodeURIComponent(q) : '')
}
function navigate() {
  instance.value=null
  customerId.value = ''
  if(page.value==='staff' && !props.user) {
    api('/auth/state').then(({user:actor})=>{if(actor?.admin && !disposed)session.value=actor}).catch(()=>{})
  }
  route.value = location.hash
  mobile.value = false
  traceId.value = ''
  if (!writing.value) { editor.value = null; notice.value = '' }
  if ((['catalog','overview'].includes(page.value) || (page.value==='tickets'&&!db.value?.desk)) && !writing.value) refresh()
}
function inspect(id, jobId = '') {
  if (!can('orders.read') || !id) return
  customerId.value = ''
  traceId.value = id
  focus.value = jobId
}
async function review(row,order) {
  if(!can('orders.review') || busy.value)return
  const origin=route.value
  try {
    order ||= (await api('/admin/orders/'+encodeURIComponent(row.orderId)+'/trace')).order
    if(!disposed && origin===route.value)edit('review',row,order)
  } catch(e){error.value=e.message}
}
function edit(kind, row, order) {
  if (['credit','reverse'].includes(kind) && !can('finance.credit')) return
  if (kind === 'credit' && row.origin !== 'current') return
  editError.value = ''
  editor.value = { kind, row, order }
}
let timer, disposed = false, reloadCatalog = false
function denied(e) {
  if (e.status===401 && (!e.code || ['AUTH','UNAUTHORIZED'].includes(e.code))) {
    customerId.value = ''
    db.value = null
    editor.value = null
    notice.value = ''
    intents.clear()
    traceId.value = ''
    return true
  }
  return false
}
async function refresh(withCatalog = page.value === 'catalog', submitted = false) {
  if (reading.value || disposed) { reloadCatalog ||= withCatalog; return }
  reading.value = true
  try {
    if (!user.value || (!props.user && page.value==='staff')) {
      session.value=(await api('/auth/state')).user
      if(!user.value?.admin){window.dispatchEvent(new Event('session-ended'));return}
    }
    const data = can('overview.read') || (page.value==='tickets' && can('tickets.manage')) ? await api('/admin/overview') : {}
    if (disposed) return
    db.value = {
      users:[], instances:[], credits:[], offers:[], ledger:[], bills:[], ...data,
      stats:data.stats || data, todos:data.todos || data, jobs:data.recentJobs || data.jobs || [],
      orders:data.recentOrders || data.orders || [], discrepancies:data.reconcile?.discrepancies || data.discrepancies || []
    }
    error.value = ''
    updated.value = Date.now()

  } catch (e) {
    denied(e)
    error.value = (submitted ? '已提交，正在重新读取。请刷新核实，勿重复提交。' : '') + e.message
  } finally {
    reading.value = false
    if (reloadCatalog && !disposed) { reloadCatalog = false; refresh(true) }
  }
}
const intents = new Map()
async function post(path, body) {
  // Retain only the non-secret intent for retries after an ambiguous response.
  const signature = JSON.stringify([path, { ...body, password: undefined, totpCode: undefined }])
  const key = intents.get(signature) || uuid()
  intents.set(signature, key)
  try {
    const result = await api(path, body, 'POST', key)
    intents.delete(signature)
    return result
  } catch (e) {
    if (e.status && e.status < 500) intents.delete(signature)
    throw e
  }
}
async function save(path, body = {}) {
  if (busy.value) return
  writing.value = true
  editError.value = notice.value = ''
  const credit = editor.value?.kind === 'credit' ? editor.value.row : null
  try {
    const result = await post(path, body)
    editor.value = null
    notice.value = result.message || '操作已提交'
    await refresh(path.endsWith('/sync') || page.value === 'catalog', true)
    if (credit && !error.value && users.value.has(credit.id))
      notice.value += ' · ' + credit.email + ' 可用余额 ' + money(credit.balance) + ' → ' + money(users.value.get(credit.id).balance)
  } catch (e) {
    if (denied(e)) return
    if (editor.value) editError.value = e.message
    else notice.value = e.message
    if (!e.status || e.status >= 500 || e.status === 403) await refresh(false)
  } finally { writing.value = false }
}
async function logout() {
  if (busy.value) return
  writing.value = true
  try {
    await api('/auth/logout', {})
    window.dispatchEvent(new Event('session-ended'))
    location.hash = '#/login'
  } catch (e) { error.value = e.message }
  finally { writing.value = false }
}
function escape(e) { if (e.key === 'Escape') mobile.value = false }
function poll(){
  if(document.visibilityState!=='hidden' && page.value==='overview' && !busy.value && !editor.value && !traceId.value)refresh(false)
}
onMounted(() => {
  window.addEventListener('hashchange', navigate)
  window.addEventListener('keydown', escape)
  refresh()
  document.addEventListener('visibilitychange',poll)
  timer=setInterval(poll,30000)
})
onUnmounted(() => {
  disposed = true
  clearInterval(timer)
  document.removeEventListener('visibilitychange',poll)
  window.removeEventListener('hashchange', navigate)
  window.removeEventListener('keydown', escape)
})
</script>

<template>
  <t-layout v-if="db || error || (user && page==='staff')" class="shell ops" :class="{ mini, opened: mobile }">
    <t-header class="top">
      <button class="menuToggle compact" aria-label="切换导航" :aria-expanded="mobile" @click="mobile = !mobile"><Glyph n="ViewList" /></button>
      <button class="brand" @click="go('overview')"><BrandLogo><img :src="siteLogo" width="32" height="32" alt="" /><b>{{ defaultSiteName }}</b></BrandLogo><span>运营后台</span></button>
      <button class="ico wide" aria-label="切换侧栏" @click="mini = !mini"><Glyph :n="mini ? 'MenuUnfold' : 'MenuFold'" /></button>
      <div class="grow"></div>
      <button v-if="user" class="operator" @click="go('staff')">
        <span>{{user.roleName || '超级管理员'}}</span>
      </button>
      <button class="homeLink" aria-label="用户中心" :disabled="writing" @click="home"><Glyph n="UserCircle" /><span>用户中心</span></button>
      <LanguageMenu />
      <button class="ico themeToggle" aria-label="切换日夜模式" @click="dark = !dark"><Glyph :n="dark ? 'Sunny' : 'Moon'" /></button>
      <button class="logoutBtn" :disabled="busy" @click="logout" aria-label="退出" title="退出">
        <LogoutIcon aria-hidden="true"/><span>退出</span>
      </button>
    </t-header>
    <Transition name="veil"><div v-if="mobile" class="overlay" @click="mobile = false"></div></Transition>
    <t-aside class="sidebar">
      <nav aria-label="运营后台导航">
        <t-menu width="100%" :collapsed="mini && !mobile" :value="page">
          <template v-for="[key, title, icon, group] in menuPages" :key="key">
            <li v-if="group" class="navLabel">{{ group }}</li>
            <t-menu-item :value="key" role="link" tabindex="0" :aria-current="page === key ? 'page' : null"
              :aria-label="title" @click="go(key)" @keydown.enter.prevent="go(key)" @keydown.space.prevent="go(key)">
              <template #icon><Glyph :n="icon" /></template>{{ title }}
            </t-menu-item>
          </template>
        </t-menu>
      </nav>
    </t-aside>
    <t-content class="workspace">
      <PageMotion :path="'admin/'+page">
      <main class="canvas" :key="page" @click.capture="reserveViewport" @keydown.capture="reserveViewport">
        <div v-if="page!=='users'||!db" class="pageHead">
          <h1>{{ section[1] }}</h1><div class="grow"></div>
          <span v-if="updated" class="quiet wide">更新于 {{ time(updated) }}</span>
          <t-button :loading="reading" :disabled="writing" variant="outline" theme="default" @click="refresh()">
            <template #icon><Glyph n="Refresh" /></template>刷新
          </t-button>
        </div>
        <div v-if="notice" class="ops-message" role="status">{{ notice }}</div>
        <div v-if="error" class="ops-message ops-warn" role="alert">{{ error }} <button class="link" :disabled="busy" @click="refresh()">重试读取</button></div>
        <StaffDesk v-if="page==='staff' && user" :user="user"/>
        <template v-else-if="db">
          <article v-if="page === 'overview'" class="panel">
            <div class="sectionHead"><h2>经营数据</h2><button v-if="allowed('orders')" class="link" @click="go('orders')">全部订单 <Glyph n="ChevronRight" /></button></div>
            <div class="ops-metrics">
              <div v-for="[label, value] in totals" :key="label"><span>{{ label }}</span><strong :class="{'ops-warn':label==='对账异常' && value}">{{ value ?? '—' }}</strong></div>
            </div>
          </article>
          <template v-if="page==='overview'">
            <article v-if="todos.length" class="panel">
              <div class="sectionHead"><h2>今日待办工作台</h2></div>
              <div class="todoGrid">
                <button v-for="[key,label,target,state] in todos" :key="key" @click="jump(target,state)">
                  <span>{{label}}</span><strong :class="{'todoAlert':db.todos[key]>0 && ['breachedTickets','openSupplierAlerts'].includes(key)}">{{db.todos[key] ?? '—'}}</strong><Glyph n="ChevronRight"/>
                </button>
              </div>
            </article>
            <article class="panel">
              <div class="sectionHead"><h2>系统与 Worker 运行健康</h2></div>
              <div class="healthStrip">
                <span v-for="[label,value] in health" :key="label">{{label}} <b :class="{'ops-warn':label==='失败' && value}">{{value ?? '—'}}</b></span>
                <span v-if="db.worker?.lastSyncError" role="alert" class="ops-warn">同步异常 · {{db.worker.lastSyncError}}</span>
              </div>
            </article>
          </template>
          <TrafficReview v-if="can('instances.manage') && page==='jobs' && db.traffic?.length" :rows="db.traffic" @refresh="refresh()"/>
          <article class="panel" v-if="allowed('jobs') && ['overview','jobs'].includes(page) && (page === 'jobs' || db.stats.pendingPaid || db.discrepancies?.length || db.jobs.some(j => j.overdue))">
            <div class="sectionHead"><h2>采购对账</h2></div>
            <div class="ops-metrics purchaseCheck">
              <div><span>已付待交付</span><strong :class="{'ops-warn':db.stats.pendingPaid}">{{ money(db.stats.pendingPaid) }}</strong></div>
              <div><span>冻结超时</span><strong>{{ db.todos.frozenOverdue ?? db.jobs.filter(j => j.overdue).length }} 笔</strong></div>
              <div><span>账目差异</span><strong :class="{'ops-warn':db.discrepancies?.length}">{{ db.discrepancies?.length ?? '—' }} 笔</strong></div>
            </div>
            <p class="quiet purchaseHint">已付待交付成本单列，交付后计入采购成本。冻结超过 15 分钟请核对上游回执。</p>
            <button v-for="id in db.discrepancies" :key="id" class="ops-line" @click="inspect(id)">
              <span class="ops-warn">核对订单、账单与流水</span><span>{{ id }}</span><Glyph n="ChevronRight" />
            </button>
          </article>
          <template v-if="page === 'overview'">
            <article class="panel" v-if="allowed('jobs') && queue.length">
              <div class="sectionHead"><h2>最近待核对采购</h2><button class="link" @click="go('jobs')">全部采购 <Glyph n="ChevronRight" /></button></div>
              <button class="ops-line" v-for="j in queue.slice(0, 6)" :key="j.id" @click="inspect(j.orderId, j.id)">
                <Glyph n="Time" /><span>{{ j.orderId }} · {{ j.step }}</span><span class="ops-tail">{{ time(j.updated) }}</span><Glyph n="ChevronRight" />
              </button>

            </article>
            <article v-if="allowed('orders')" class="panel">
              <div class="sectionHead"><h2>最近订单</h2><button class="link" @click="go('orders')">查看全部 <Glyph n="ChevronRight" /></button></div>
              <button class="ops-line" v-for="o in [...db.orders].sort((a,b) => b.created - a.created).slice(0, 6)" :key="o.id" @click="inspect(o.id)">
                <Glyph n="FilePaste" /><span>{{ o.name }} · {{ o.id }}</span><span class="ops-tail">{{ money(o.amount) }}　{{ orderState[o.status]||o.status }}</span><Glyph n="ChevronRight" />
              </button>
              <div v-if="!db.orders.length" class="ops-box quiet">暂无订单</div>
            </article>
          </template>

          <ServiceHub v-else-if="['plugins','content','tickets'].includes(page)" :key="route" staff
            :page="page" :db="db" :initial="keyword" :refresh="() => refresh(false)"
            @trace="inspect" @customer="go('users',$event)" />
          <article v-else-if="page==='recharges'" class="panel">
            <Recharges :review-allowed="can('finance.recharge')" :settings-allowed="can('finance.settings')" :online="db.channels?.epay"/>
          </article>
          <article v-else-if="page === 'settings'" class="panel">
            <SectionTabs v-model="settingTab" :items="settingItems"/>
            <template v-if="db.channels && settingItems[settingTab]==='在线服务'">
              <div class="sectionHead"><h2>在线服务</h2></div>
              <div class="ops-line"><Glyph n="Wallet"/><span>易支付 · 在线收款</span><strong class="ops-tail" :class="db.channels.epay?'ops-good':'quiet'">{{ db.channels.epay?'已启用':'未配置' }}</strong></div>
              <div class="ops-line"><Glyph n="Certificate"/><span>幻影 · 支付宝个人实名认证</span><strong class="ops-tail" :class="db.channels.identity?'ops-good':'quiet'">{{ db.channels.identity?'已启用':'未配置' }}</strong></div>
              <p class="quiet">充值成功后由支付平台异步通知入账。实名认证由用户在账户中心自行发起。</p>
            </template>
            <Recharges :review-allowed="can('finance.recharge')" :settings-allowed="can('finance.settings')" v-show="settingItems[settingTab]==='充值与核款'"  :online="db.channels?.epay"/>
            <div v-if="can('finance.settings') && db.channels?.epay" v-show="settingItems[settingTab]==='手续费'"><EpayFees/></div>
            <template v-if="settingItems[settingTab]==='收款指引'">
            <div class="sectionHead"><h2>收款指引</h2><t-button :disabled="busy" @click="edit('settings', { funding: db.funding })">修改指引</t-button></div>
            <div class="ops-box ops-text">{{ db.funding || '尚未配置收款指引' }}</div>
            <p class="quiet">此内容显示在客户钱包和线下付款订单中。订单转账请在订单管理核款，充值凭证请在“充值与核款”中处理，请勿重复登记。</p>
            </template>
          </article>
          <template v-else-if="page==='refunds'">
            <p v-if="!can('finance.read')" class="ops-message">当前可发起直接退款，查询退款记录需要财务读取权限。</p>
            <p v-else-if="!can('finance.credit')" class="ops-message">当前仅可查阅退款记录，发起或审批退款需要财务入账权限。</p>
            <RefundDesk :can-read="can('finance.read')" :can-credit="can('finance.credit')"/>
          </template>
          <FinanceReport v-else-if="page==='reports'"/>
          <template v-else-if="page==='payment-exceptions'">
            <PaymentExceptions v-if="can('finance.recharge')"/>
            <article v-else class="panel">待处理异常 {{db.todos.openPaymentExceptions ?? '—'}} 笔。查单和处理异常需要充值核款权限。</article>
          </template>
          <HostingNetwork v-else-if="page==='hosting-network'"/>
          <Hosting v-else-if="page==='hosting'" admin/>
          <AutomationDesk v-else-if="page==='automation'" :read="can('instances.read')" :key="'automation:'+route" :initial="initialState" :manage="can('instances.manage')" :updated="updated"/>
          <NotifyDesk v-else-if="page==='notify'"/>
          <PromotionDesk v-else-if="page==='promotion'" :payout-only="!can('promotion.read')"/>
          <ExchangeDesk v-else-if="page==='exchange'"/>
          <Branding v-else-if="page==='branding'"/>
          <SiteDesk :permissions="sitePermissions" :key="sitePermissions.join()" v-else-if="page==='site'"/>
          <VerificationDesk v-else-if="page==='kyc'"/>
          <DownstreamDesk v-else-if="page==='downstream'"/>
          <SupplyDesk :can-price="can('products.write')" :can-resolve="can('suppliers.write')" v-else-if="page==='catalog'||page==='offers'" :key="'supply:'+route" :local="page==='offers'"
            :db="db" :users="users" :initial="keyword" :busy="busy" :post="post" :refresh="()=>refresh(false,true)" @edit="edit" @go="go"/>
          <ArchivedOrders v-else-if="page === 'legacy'" :key="updated" @open="id => go('users',id)"/>
          <Verification v-else-if="page==='verification'"/>
          <MailChannel v-else-if="page === 'mail'" :key="'mail:'+updated"/>
          <Customers :can-credit="can('finance.credit')" v-else-if="page === 'users'" :key="'users:'+route" :initial="keyword" :busy="busy"
            :users="users" :instances="db.instances" @managed="managed" :updated="updated"
            @changed="refresh()" @details="showCustomer" @credit="edit('credit', $event)" @go="go" @denied="e => { denied(e); error = e.message }" />
          <template v-else>
            <UpgradeDesk :key="upgradeRevision" v-if="page==='instances' && can('instances.manage')" @saved="refresh(false,true)"/>
            <Records v-if="page!=='instances'||can('instances.read')" :can-credit="can('finance.credit')" :key="route" :section="page" :updated="updated" :initial-state="initialState" :initial="keyword"
              :users="users" :imported="imported" :busy="busy">
              <template #tools>
                <span v-if="page === 'credits'" class="quiet toolNote">人工充值与赠送分别记账</span>
              </template>
              <template v-if="page !== 'audit'" #action="{ row }">
                <button v-if="page === 'credits' && can('finance.credit') && row.amount > 0 && !row.originalId" class="link" :disabled="busy" @click="edit('reverse', row)">冲正</button>
                <button v-if="page==='instances' && can('instances.manage')" class="link manageHost" @click="instance=row">管理实例</button>
                <button v-if="['ledger','bills','instances','credits','orders'].includes(page) && row.userId && allowed('users')" class="link" @click="go('users',row.userId)" >用户详情</button>
                <button v-if="['bills','ledger'].includes(page) && row.orderId && allowed('orders')" class="link" @click="inspect(row.orderId)">订单追溯</button>
                <button v-if="page === 'orders'" class="link" @click="inspect(row.id)">{{!can('orders.review')?'订单追溯':row.status==='待核款'?'人工核款':row.status==='待开通'?'登记开通':'订单追溯'}}</button>
                <template v-if="page === 'jobs'">
                  <button class="link" @click="inspect(row.orderId, row.id)">追溯</button>
                  <button v-if="pending(row) && can('orders.review')" :disabled="busy" class="link" @click="review(row)">查证</button>
                  <ManualPayment v-if="can('orders.review')" :key="row.id" :job="row" recovery-only @saved="refresh(false,true)"/>
                </template>
              </template>
            </Records>
          </template>
          <t-dialog v-if="customer" visible header="用户详情" width="min(1080px,96vw)" placement="center" dialog-class-name="wideDetail" :footer="false" @close="customerId = ''">
            <section class="ops-trace">
              <h2>{{ customer.name }}　<small>{{ customer.role === 'admin' ? '管理员' : '普通用户' }}</small></h2>
              <p>{{ customer.email }}　{{ customer.id }}</p>
              <button class="link" @click="go('users',customer.id);customerId=''">管理客户资料与权限</button>
              <p class="quiet">注册于 {{ time(customer.created) }}</p>
              <div class="ops-metrics">
                <div v-for="[label,n] in [['可用余额',customer.balance],['冻结金额',customer.frozen],['累计消费',customer.spent]]" :key="label">
                  <span>{{ label }}</span><strong>{{ money(n) }}</strong>
                </div>
              </div>
              <div class="ops-actions customer-links">
                <button v-for="[key,title] in [['orders','订单'],['instances','实例'],['bills','账单'],['ledger','资金流水'],['credits','人工入账'],['tickets','工单']]" :key="key"
                  v-show="allowed(key)" class="link" @click="go(key,customer.id); customerId=''">{{ title }} <Glyph n="ChevronRight" /></button>
              </div>
              <SectionTabs v-model="activity" :items="['最近订单', '名下实例', '最近资金变动']"/>
      <template v-if="activity===0">
      <h3>最近订单 · {{ customer.orders }}</h3>
              <button v-for="o in related('orders').slice(0,4)" :key="o.id" class="ops-line" @click="inspect(o.id)">
                <span>{{ o.name }}<small>{{ time(o.created) }}</small></span><span class="ops-tail">{{ money(o.amount) }}　{{ orderState[o.status]||o.status }}</span><Glyph n="ChevronRight" />
              </button>
              <p v-if="!customer.orders" class="quiet">暂无订单</p>
              </template>
      <template v-if="activity===1">
      <h3>名下实例 · {{ customer.instances }}</h3>
              <div v-for="r in related('instances').slice(0,4)" :key="r.id" class="ops-box">
                <button v-if="can('instances.manage')" class="link" @click="customerId='';instance=r" >{{ r.name }} · 管理实例</button>　{{ r.status }}<small>{{ r.region }}　{{ r.ip }}　{{ time(r.expires) }} 到期</small>
              </div>
              <p v-if="!customer.instances" class="quiet">暂无实例</p>
              </template>
      <template v-if="activity===2">
      <h3>最近资金变动</h3>
              <div v-for="r in related('ledger').slice(0,4)" :key="r.id" class="ops-box">
                <b>{{ r.kind }}　{{ money(r.amount) }}</b>　余额 {{ money(r.balance) }}<small>{{ r.name }}　{{ time(r.time) }}</small>
              </div>
              <p v-if="!related('ledger').length" class="quiet">暂无相关记录</p>
</template>
            </section>
          </t-dialog>
          <Trace @saved="refresh(false,true)" v-if="traceId && !editor" :order-id="traceId" :can-review="can('orders.review')"  :focus="focus" :busy="busy" @close="traceId = ''" @review="review" />
          <InstanceDesk v-if="instance" :row="instance" :users="users" @saved="managed" @close="instance=null"/>
          <Editor v-if="editor" v-bind="editor" :busy="busy" :error="editError" @save="save" @close="editor = null" />
        </template>
      </main>
      </PageMotion>
    </t-content>
  </t-layout>
</template>

<style scoped>
.ops{--warning:#d54941;--warning-edge:#d54941;--good:var(--mint-solid,#007c70)}
:root[theme-mode="dark"] .ops{--warning:#f87171;--warning-edge:#f87171;--good:var(--mint,#39C5BB)}
.operator,.healthStrip{display:flex;align-items:center;gap:8px;color:var(--sub)}
.operator span,.healthStrip span{padding:4px 9px;border-radius:12px;background:var(--soft);font-size:12px;overflow-wrap:anywhere}
.healthStrip{flex-wrap:wrap}
.healthStrip b:not(.ops-warn){color:var(--ink)}
.todoGrid{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:10px}
.todoGrid button{display:grid;grid-template-columns:1fr auto;align-items:center;gap:4px;padding:12px 14px;background:var(--soft);border-radius:10px;text-align:left;color:var(--sub)}
.todoGrid button:hover{outline:1px solid var(--mint)}
.todoGrid strong{grid-row:2;font-size:21px;color:var(--ink)}
.todoGrid strong.todoAlert{color:var(--warning)}
.todoGrid button>:last-child{grid-column:2;grid-row:1/3;color:var(--good)}
.ops-metrics,.ops-line{overflow-wrap:anywhere}
.ops-metrics.purchaseCheck{grid-template-columns:repeat(3,minmax(0,1fr))}
.purchaseCheck>div:nth-child(n+2){border-left:1px solid var(--edge);padding-left:12px}
.purchaseCheck strong{font-size:17px}
.panel>.purchaseHint{margin-top:12px;font-size:13px}
@media(max-width:900px){.todoGrid{grid-template-columns:repeat(2,minmax(0,1fr))}.todoGrid button:last-child:nth-child(odd){grid-column:1/-1}}
@media(max-width:640px){
  .ops .top .homeLink span,.ops .top .brand span{display:none}
  .ops .top .operator{display:grid;gap:1px;padding:0;min-width:0;height:auto}
  .operator span{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:90px;padding:1px 5px;line-height:16px}
  .todoGrid button{padding:10px;font-size:13px}
}
</style>
