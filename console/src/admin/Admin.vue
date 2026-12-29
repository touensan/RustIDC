<script setup>
import {siteName, siteLogo} from '../brand.js'

import SectionTabs from '../SectionTabs.vue'
import InstanceDesk from './InstanceDesk.vue'
import PageMotion from '../PageMotion.vue'
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import { api, uuid } from '../api.js'

import ServiceHub from '../service/ServiceHub.vue'
import Records from './Records.vue'
import ArchivedOrders from './ArchivedOrders.vue'
import Branding from './Branding.vue'
import Verification from './Verification.vue'
import Recharges from './Recharges.vue'
import EpayFees from './EpayFees.vue'
import MailChannel from './MailChannel.vue'
import Customers from './Customers.vue'
import SupplyDesk from './SupplyDesk.vue'
import Exchange from '../Exchange.vue'
import TrafficReview from './TrafficReview.vue'
import Editor from './Editor.vue'
import Trace from './Trace.vue'
import { money, time, pending, sum } from './model'
import './admin.css'

const pages = [
  ['overview', '运营概览', 'Dashboard'],
  ['catalog', '供应商管理', 'Internet', '产品与服务'],
  ['offers', '商品与定价', 'Layers'],
  ['users', '用户列表', 'UserCircle', '客户与交易'],
  ['instances', '实例列表', 'Server'],
  ['exchange','交易市场','Cart'],
  ['orders', '订单管理', 'FilePaste'],
  ['legacy', '历史订单', 'History'],
  ['jobs', '采购核对', 'Secured'],
  ['bills', '账单列表', 'ViewList', '财务管理'],
  ['ledger', '资金流水', 'ChartLine'],
  ['credits', '人工入账', 'Wallet'],
  ['tickets', '工单管理', 'Service', '服务支持'],
  ['content', '内容管理', 'File'],
  ['branding', '站点设置', 'Setting', '系统'],
  ['plugins', '插件中心', 'GridView'],
  ['audit', '操作审计', 'History'],
  ['settings', '收款与认证', 'Setting'],
  ['verification', '验证码设置', 'Secured'],
  ['mail', '邮件服务', 'Notification'],
]
const route = ref(location.hash)
const section = computed(() => pages.find(p => p[0] === route.value.split('?')[0].split('/')[2]) || pages[0])
const page = computed(() => section.value[0])
watch(section, ([,label])=>{document.title=label+' - ' + siteName + ' 运营后台'}, {immediate:true})
const keyword = computed(() => new URLSearchParams(route.value.split('?')[1]).get('q') || '')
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
const error = ref(''), notice = ref('')
const editor = shallowRef(null), editError = ref(''), traceId = ref(''), focus = ref('')
const activity=ref(0), settingTab=ref(0)
const settingItems=computed(()=>['充值与核款','在线服务',...(db.value?.channels?.epay?['手续费']:[]),'收款指引'])
watch(page,()=>{settingTab.value=0})
const customerId = ref('')
const instance=ref(null)
async function managed(result){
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
const queue = computed(() => db.value.jobs.filter(j=>pending(j)||j.status==='manual'))
const order = computed(() => db.value?.orders.find(o => o.id === traceId.value))
const totals = computed(() => {
  const { stats, credits, offers } = db.value
  const reversed = new Set(credits.map(c => c.originalId).filter(Boolean))
  return [
    ['核销销售', money(stats.sales)], ['采购成本', money(stats.cost)], ['冻结金额', money(stats.held)],
    ['客户数', stats.users], ['已上架 / 商品', offers.filter(o => o.active).length + ' / ' + stats.offers], ['订单数', stats.orders],
    ...['人工充值', '赠送'].map(kind => [kind, money(sum(credits.filter(c => c.kind === kind && !reversed.has(c.id)), 'amount'))]),
  ]
})
function home() { location.hash = '#/home' }
function go(key, q = '') {
  mobile.value = false
  location.hash = '#/admin/' + key + (q ? '?q=' + encodeURIComponent(q) : '')
}
function navigate() {
  instance.value=null
  customerId.value = ''
  route.value = location.hash
  mobile.value = false
  traceId.value = ''
  if (!writing.value) { editor.value = null; notice.value = '' }
  if (page.value === 'catalog' && !writing.value) refresh(true)
}
function inspect(id, jobId = '') {
  if (!db.value.orders.some(o => o.id === id)) { error.value = '未找到关联订单，请刷新后核对'; return }
  customerId.value = ''
  traceId.value = id
  focus.value = jobId
}
function edit(kind, row) {
  if (kind === 'credit' && row.origin !== 'current') return
  editError.value = ''
  editor.value = { kind, row }
}
let timer, disposed = false, reloadCatalog = false
function denied(e) {
  if ([401, 403].includes(e.status)) {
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
    const data = await api('/admin/overview')
    if (disposed) return
    db.value = data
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
  const signature = JSON.stringify([path, { ...body, password: undefined }])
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
    if (e.status === 401) { denied(e); return }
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
onMounted(() => {
  window.addEventListener('hashchange', navigate)
  window.addEventListener('keydown', escape)
  refresh()
  timer = setInterval(() => {
    if (!document.hidden && db.value && !busy.value && !editor.value) refresh(false)
  }, 30000)
})
onUnmounted(() => {
  disposed = true
  clearInterval(timer)
  window.removeEventListener('hashchange', navigate)
  window.removeEventListener('keydown', escape)
})
</script>

<template>
  <t-layout v-if="db || error" class="shell ops" :class="{ mini, opened: mobile }">
    <t-header class="top">
      <button class="menuToggle compact" aria-label="切换导航" :aria-expanded="mobile" @click="mobile = !mobile"><Glyph n="ViewList" /></button>
      <button class="brand" @click="go('overview')"><img :src="siteLogo" width="32" height="32" alt="" /><b>{{ siteName }}</b><span>运营后台</span></button>
      <button class="ico wide" aria-label="切换侧栏" @click="mini = !mini"><Glyph :n="mini ? 'MenuUnfold' : 'MenuFold'" /></button>
      <div class="grow"></div>
      <button :disabled="writing" @click="home"><Glyph n="UserCircle" />用户中心</button>
      <LanguageMenu />
      <button class="ico themeToggle" aria-label="切换日夜模式" @click="dark = !dark"><Glyph :n="dark ? 'Sunny' : 'Moon'" /></button>
      <button :disabled="busy" @click="logout">退出</button>
    </t-header>
    <Transition name="veil"><div v-if="mobile" class="overlay" @click="mobile = false"></div></Transition>
    <t-aside class="sidebar">
      <nav aria-label="运营后台导航">
        <t-menu width="100%" :collapsed="mini && !mobile" :value="page">
          <template v-for="[key, title, icon, group] in pages" :key="key">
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
      <main class="canvas" :key="page">
        <div v-if="page!=='users'||!db" class="pageHead">
          <h1>{{ section[1] }}</h1><div class="grow"></div>
          <span v-if="updated" class="quiet wide">更新于 {{ time(updated) }}</span>
          <t-button :loading="reading" :disabled="writing" variant="outline" theme="default" @click="refresh()">
            <template #icon><Glyph n="Refresh" /></template>刷新
          </t-button>
        </div>
        <div v-if="notice" class="ops-message" role="status">{{ notice }}</div>
        <div v-if="error" class="ops-message ops-warn" role="alert">{{ error }} <button class="link" :disabled="busy" @click="refresh()">重试读取</button></div>
        <template v-if="db">
          <article v-if="page === 'overview'" class="panel">
            <div class="sectionHead"><h2>经营数据</h2><button class="link" @click="go('orders')">全部订单 <Glyph n="ChevronRight" /></button></div>
            <div class="ops-metrics">
              <div v-for="[label, value] in totals" :key="label"><span>{{ label }}</span><strong>{{ value }}</strong></div>
            </div>
          </article>
          <TrafficReview v-if="page==='jobs' && db.traffic?.length" :rows="db.traffic" @refresh="refresh()"/>
          <article class="panel" v-if="['overview','jobs'].includes(page) && (page === 'jobs' || db.stats.pendingPaid || db.discrepancies?.length || db.jobs.some(j => j.overdue))">
            <div class="ops-bar">
              <h2>采购对账</h2>
              <span :class="db.stats.pendingPaid ? 'ops-warn' : 'quiet'">已付待交付　{{ money(db.stats.pendingPaid) }}</span>
              <span>冻结超时　{{ db.jobs.filter(j => j.overdue).length }} 笔</span>
              <span :class="db.discrepancies?.length ? 'ops-warn' : 'quiet'">本地账目差异　{{ db.discrepancies?.length ?? '—' }} 笔</span>
            </div>
            <p class="quiet">已付待交付成本单列，交付后计入采购成本。冻结超过 15 分钟请核对上游回执。</p>
            <button v-for="id in db.discrepancies" :key="id" class="ops-line" @click="inspect(id)">
              <span class="ops-warn">核对订单、账单与流水</span><span>{{ id }}</span><Glyph n="ChevronRight" />
            </button>
          </article>
          <template v-if="page === 'overview'">
            <article v-if="db.desk" class="panel">
              <div class="sectionHead"><h2>服务工单</h2><button class="link" @click="go('tickets')">工单管理 <Glyph n="ChevronRight"/></button></div>
              <div class="ops-metrics">
                <div v-for="state in ['待处理','处理中','待客户回复','已关闭']" :key="state">
                  <button class="link desk-jump" @click="go('tickets',state)">{{ state }} <Glyph n="ChevronRight"/></button><strong>{{ db.desk.tickets.filter(t=>t.status===state).length }}</strong>
                </div>
              </div>
            </article>
            <article class="panel" v-if="queue.length">
              <div class="sectionHead"><h2>待核对采购 · {{ queue.length }}</h2><button class="link" @click="go('jobs')">全部采购 <Glyph n="ChevronRight" /></button></div>
              <button class="ops-line" v-for="j in queue.slice(0, 6)" :key="j.id" @click="inspect(j.orderId, j.id)">
                <Glyph n="Time" /><span>{{ j.orderId }} · {{ j.step }}</span><span class="ops-tail">{{ time(j.updated) }}</span><Glyph n="ChevronRight" />
              </button>

            </article>
            <article class="panel">
              <div class="sectionHead"><h2>最近订单</h2><button class="link" @click="go('orders')">查看全部 <Glyph n="ChevronRight" /></button></div>
              <button class="ops-line" v-for="o in [...db.orders].sort((a,b) => b.created - a.created).slice(0, 6)" :key="o.id" @click="inspect(o.id)">
                <Glyph n="FilePaste" /><span>{{ o.name }} · {{ o.id }}</span><span class="ops-tail">{{ money(o.amount) }}　{{ o.status }}</span><Glyph n="ChevronRight" />
              </button>
              <div v-if="!db.orders.length" class="ops-box quiet">暂无订单</div>
            </article>
          </template>
          <ServiceHub v-else-if="['plugins','content','tickets'].includes(page)" :key="route" staff
            :page="page" :db="db" :initial="keyword" :refresh="() => refresh(false)"
            @trace="inspect" @customer="customerId = $event"/>
          <article v-else-if="page === 'settings'" class="panel">
            <SectionTabs v-model="settingTab" :items="settingItems"/>
            <template v-if="db.channels && settingTab===1">
              <div class="sectionHead"><h2>在线服务</h2></div>
              <div class="ops-line"><Glyph n="Wallet"/><span>易支付 · 在线收款</span><strong class="ops-tail" :class="db.channels.epay?'ops-good':'quiet'">{{ db.channels.epay?'已启用':'未配置' }}</strong></div>
              <div class="ops-line"><Glyph n="Certificate"/><span>幻影 · 支付宝个人实名认证</span><strong class="ops-tail" :class="db.channels.identity?'ops-good':'quiet'">{{ db.channels.identity?'已启用':'未配置' }}</strong></div>
              <p class="quiet">充值成功后由支付平台异步通知入账。实名认证由用户在账户中心自行发起。</p>
            </template>
            <Recharges v-show="settingTab===0" :online="db.channels?.epay"/>
            <div v-if="db.channels?.epay" v-show="settingItems[settingTab]==='手续费'"><EpayFees/></div>
            <template v-if="settingItems[settingTab]==='收款指引'">
            <div class="sectionHead"><h2>收款指引</h2><t-button :disabled="busy" @click="edit('settings', { funding: db.funding })">修改指引</t-button></div>
            <div class="ops-box ops-text">{{ db.funding || '尚未配置收款指引' }}</div>
            <p class="quiet">此内容显示在客户钱包和线下付款订单中。订单转账请在订单管理核款，充值凭证请在“充值与核款”中处理，请勿重复登记。</p>
            </template>
          </article>
          <Exchange v-else-if="page==='exchange'" staff/>
          <SupplyDesk v-else-if="page==='catalog'||page==='offers'" :key="route" :local="page==='offers'"
            :db="db" :users="users" :initial="keyword" :busy="busy" :post="post" :refresh="()=>refresh(false,true)" @edit="edit" @go="go"/>
          <ArchivedOrders v-else-if="page === 'legacy'" :key="updated" @open="id => go('users',id)"/>
          <Branding v-else-if="page==='branding'"/>
          <Verification v-else-if="page==='verification'"/>
          <MailChannel v-else-if="page === 'mail'" :key="updated"/>
          <Customers v-else-if="page === 'users'" :key="route" :initial="keyword" :busy="busy"
            :users="users" :instances="db.instances" @managed="managed" :updated="updated"
            @changed="refresh()" @details="showCustomer" @credit="edit('credit', $event)" @go="go" @denied="e => { denied(e); error = e.message }" />
          <template v-else>
            <Records :key="route" :section="page" :rows="db[page]" :initial="keyword"
              :users="users" :imported="imported" :busy="busy">
              <template #tools>
                <span v-if="page === 'ledger'" class="quiet">最近 1,000 条</span>
                <span v-if="page === 'audit'" class="quiet">最近 250 条</span>
                <span v-if="page === 'jobs'" class="ops-warn">待核对 {{ queue.length }} 项</span>
                <span v-if="page === 'credits'" class="quiet">人工充值与赠送分别记账</span>
              </template>
              <template v-if="page !== 'audit'" #action="{ row }">
                <button v-if="page === 'credits' && row.amount > 0 && !db.credits.some(x => x.originalId === row.id)" class="link" :disabled="busy" @click="edit('reverse', row)">冲正</button>
                <button v-if="page==='instances'" class="link manageHost" @click="instance=row">管理实例</button>
                <button v-if="['ledger','bills','instances','credits','orders'].includes(page) && users.has(row.userId)" class="link" @click="customerId = row.userId">用户详情</button>
                <button v-if="['bills','ledger'].includes(page) && row.orderId" class="link" @click="inspect(row.orderId)">订单追溯</button>
                <button v-if="page === 'orders'" class="link" @click="inspect(row.id)">{{row.status==='待核款'?'人工核款':row.status==='待开通'?'登记开通':'订单追溯'}}</button>
                <template v-if="page === 'jobs'">
                  <button class="link" @click="inspect(row.orderId, row.id)">追溯</button>
                  <button v-if="pending(row)" :disabled="busy" class="link" @click="edit('review', row)">查证</button>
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
                  class="link" @click="go(key,customer.id); customerId=''">{{ title }} <Glyph n="ChevronRight" /></button>
              </div>
              <SectionTabs v-model="activity" :items="['最近订单', '名下实例', '最近资金变动']"/>
      <template v-if="activity===0">
      <h3>最近订单 · {{ customer.orders }}</h3>
              <button v-for="o in related('orders').slice(0,4)" :key="o.id" class="ops-line" @click="inspect(o.id)">
                <span>{{ o.name }}<small>{{ time(o.created) }}</small></span><span class="ops-tail">{{ money(o.amount) }}　{{ o.status }}</span><Glyph n="ChevronRight" />
              </button>
              <p v-if="!customer.orders" class="quiet">暂无订单</p>
              </template>
      <template v-if="activity===1">
      <h3>名下实例 · {{ customer.instances }}</h3>
              <div v-for="r in related('instances').slice(0,4)" :key="r.id" class="ops-box">
                <button class="link" @click="customerId='';instance=r">{{ r.name }} · 管理实例</button>　{{ r.status }}<small>{{ r.region }}　{{ r.ip }}　{{ time(r.expires) }} 到期</small>
              </div>
              <p v-if="!customer.instances" class="quiet">暂无实例</p>
              </template>
      <template v-if="activity===2">
      <h3>最近资金变动</h3>
              <div v-for="r in related('ledger').slice(0,4)" :key="r.id" class="ops-box">
                <b>{{ r.kind }}　{{ money(r.amount) }}</b>　余额 {{ money(r.balance) }}<small>{{ r.name }}　{{ time(r.time) }}</small>
              </div>
              <p v-if="!related('ledger').length" class="quiet">最近 1,000 条流水中没有相关记录</p>
</template>
            </section>
          </t-dialog>
          <Trace @saved="refresh(false,true)" v-if="order && !editor" :db="db" :order="order" :focus="focus" :busy="busy" @close="traceId = ''" @review="edit('review', $event)" />
          <InstanceDesk v-if="instance" :row="instance" :users="users" @saved="managed" @close="instance=null"/>
          <Editor v-if="editor" v-bind="editor" :order="db.orders.find(o => o.id === editor.row.orderId)" :busy="busy" :error="editError" @save="save" @close="editor = null" />
        </template>
      </main>
      </PageMotion>
    </t-content>
  </t-layout>
</template>
