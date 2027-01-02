<script setup>
import {siteName as defaultSiteName} from './brand.js'
import OrderRows from './OrderRows.vue'
import {localizedMatch} from './i18n'
import Pager from './Pager.vue'
import Recharge from './Recharge.vue'
import { ref, computed, watch, onMounted } from 'vue'
import { useCloud, copy } from './cloud'
import { date, time, money, orderStatus, expenseGroups } from './model'

const props = defineProps({ orders: Boolean, billing: Boolean })
const c = useCloud()
const reference = c.param==='flows' && c.tab==='receipt' && /^RIDC[a-f0-9]{28}$/.test(c.route[3]) ? c.route[3] : ''
const ledgerPanel = ref(null)
const query = ref(reference)
const category=ref('all')
const receipt = ref('')
const page = ref(1)
const size = ref(10)
const state = ref(c.param === 'pending' ? '待支付' : '全部')
const now = new Date(c.updated)
const monthKey = t => date(t).slice(0,7)
const months = computed(() => {
  const values = Array.from({length: 12}, (_,i) => monthKey(new Date(now.getFullYear(), now.getMonth() - i, 1)))
  const list = [...new Set([...values, ...c.db.flows.map(f => monthKey(f.time))])]
  return list.sort().reverse().map(v => ({label: v, value: v}))
})
const month = ref(monthKey(now))
const kindLabels={佣金:'佣金转入余额',二手出售:'交易出售净收入',二手购买:'交易购买支出',
  commission_transfer:'佣金转入余额',exchange_fee:'交易手续费',exchange_proceeds:'交易出售净收入'}
const flows=computed(()=>c.db.flows.map(row=>({
  ...row,kind:kindLabels[row.kind]||row.kind,
  name:row.kind==='二手出售'?row.name.replace(/exchange_fee_fen=(\d+)$/,(_,fee)=>'已扣手续费 ¥'+money(Number(fee))):row.name,
})))
const entries = computed(() => flows.value.filter(f => monthKey(f.time) === month.value))
const groups = computed(() => expenseGroups(entries.value, c.db.orders))
const total = (list) => list.reduce((sum,o) => sum + o.amount,0)
const charges = computed(() => entries.value.filter(f => f.amount < 0 && f.kind !== '冲正'))
const cost = computed(() => Math.abs(total(charges.value)))
const deposits = computed(() => total(entries.value) + cost.value)
const data = computed(() => props.orders ? c.orderHistory.filter(o=>category.value==='all'||!!o.recharge===(category.value==='recharge')) : props.billing ? charges.value : flows.value)
const options = computed(() => {
  const labels = props.orders ? [...new Set(['全部','待支付', ...data.value.map(o => orderStatus(o.status))])]
    : props.billing ? [...new Set(['全部', ...data.value.map(o => o.kind)])] : ['全部','支出','入账','冻结','释放']
  return labels.map(value => ({ value, label: value + ' ' + data.value.filter(o => matches(o,value)).length }))
})
function matches(row, value) {
  if (value === '全部') return true
  if (props.orders) return orderStatus(row.status) === value || value==='待支付' && row.status==='支付宝待付'
  if (props.billing) return row.kind === value
  if (value === '冻结') return row.deltaFrozen > 0
  if (value === '释放') return row.deltaFrozen < 0 && !row.amount
  return value === '支出' ? row.amount < 0 : row.amount > 0
}
watch(options,items=>{if(!items.some(x=>x.value===state.value))state.value='全部'})
const filtered = computed(() => data.value.filter(o => matches(o,state.value) && [o.id,o.orderId,o.name,o.kind].some(x=>x&&localizedMatch(x,query.value))))
const visible = computed(() => filtered.value.slice((page.value - 1) * size.value,page.value * size.value))
onMounted(()=>{
  if(!reference)return
  receipt.value=visible.value[0]?.id || ''
  requestAnimationFrame(()=>ledgerPanel.value?.scrollIntoView({block:'center',behavior:'instant'}))
})
watch(category,()=>state.value='全部')
watch([query,state,month,category],() => { page.value = 1; receipt.value = '' })
const title = computed(() => props.orders ? '我的订单' : props.billing ? '月度账单' : '收支明细')
function exportRows() {
  const csv = [[props.orders ? '订单编号' : '流水编号','名称','时间','类型','金额（元）','状态', ...(props.orders ? [] : ['关联订单','冻结变动（元）','可用余额（元）'])],
    ...filtered.value.map(o => [o.id,o.name,time(o.created || o.time),o.kind,(o.amount / 100).toFixed(2),orderStatus(o.status) || '成功', ...(props.orders ? [] : [o.orderId || '',(o.deltaFrozen / 100).toFixed(2),(o.balance / 100).toFixed(2)])])]
    .map(row => row.map((field,i) => {
      const safe = [0,1,3,5,6].includes(i) && /^\s*[=+\-@]/.test(field) ? "'" + field : field
      return '"' + String(safe ?? '').replaceAll('"','""') + '"'
    }).join(',')).join('\r\n')
  const link = document.createElement('a')
  link.download = defaultSiteName + '-' + title.value + '-' + (props.billing ? month.value : date(c.updated)) + '.csv'
  link.href = URL.createObjectURL(new Blob(['\ufeff',csv],{type:'text/csv;charset=utf-8'}))
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 1000)
}
</script>
<template>
  <article class="panel financeTotals" v-if="!orders">
    <div v-if="billing" class="sectionHead">
      <h2>账单概览</h2>
      <t-select v-model="month" :options="months" style="width: 128px" aria-label="账单月份" />
    </div>
    <div class="accountFigures">
      <div v-if="!billing">
        <span>可用余额（元）</span><strong>{{ money(c.db.balance) }}</strong>
        <span class="quiet">冻结 ¥{{ money(c.db.frozen ?? 0) }}</span>
        <t-button @click="c.open('账户充值')">充值</t-button>
      </div>
      <div>
        <span>{{ billing ? '账期' : '本月' }}消费（元）</span><strong>{{ money(cost) }}</strong>
        <span v-if="billing" class="quiet">{{ charges.length }} 笔消费</span>
        <button class="link" v-else @click="c.go('finance/flows/month')">查看月度账单 <Glyph n="ChevronRight" /></button>
      </div>
      <div>
        <span>{{ billing ? '账期' : '本月' }}净入账（元）</span><strong>{{ money(deposits) }}</strong>
        <span class="quiet">{{ entries.filter(f => f.amount > 0).length }} 笔入账</span>
      </div>
      <div v-if="billing">
        <span>收支净额（元）</span><strong>{{ money(deposits - cost) }}</strong>
        <button class="link" @click="c.go('finance/flows')">收支明细 <Glyph n="ChevronRight" /></button>
      </div>
    </div>
    <div class="categoryList billSplit" v-if="billing && groups.length">
      <div v-for="group in groups" :key="group.name">
        <span>{{ group.name }}</span><b>¥{{ money(group.value) }}</b>
        <t-progress :percentage="group.value / cost * 100" :label="false" :stroke-width="5" />
      </div>
    </div>
  </article>
  <Recharge v-if="!orders && !billing && !c.db.visitor" />
  <article ref="ledgerPanel" class="panel ledgerPanel" :class="{ordersPanel:orders}">
    <div class="sectionHead">
      <h2>{{ title }}</h2><div class="grow"/><button class="link" @click="c.refresh()"><Glyph n="Refresh" />刷新</button>
      <t-button theme="default" variant="outline" @click="exportRows" :disabled="!filtered.length">
        <template #icon><Glyph n="Download" /></template>导出明细
      </t-button>
    </div>
    <div v-if="orders" class="orderFilters">
      <div class="orderCategories" role="group" aria-label="订单类型">
        <button v-for="[value,label] in [['all','全部'],['product','商品订单'],['recharge','充值订单']]" :key="value" :aria-pressed="category===value" @click="category=value">{{label}} <b>{{c.orderHistory.filter(o=>value==='all'||!!o.recharge===(value==='recharge')).length}}</b></button>
      </div>
      <div class="findOrders">
        <t-input class="ledgerSearch" v-model="query" clearable placeholder="搜索编号或名称"><template #prefix-icon><Glyph n="Search"/></template></t-input>
        <t-select v-model="state" :options="options.map(o=>o.value==='全部'?{...o,label:'全部状态'}:o)" aria-label="筛选状态"/>
      </div>
    </div>
    <div v-else class="ledgerFilters">
      <t-select v-if="options.length > 4" style="width:160px" v-model="state" :options="options" aria-label="筛选状态" />
      <t-radio-group v-else class="periods" theme="button" variant="default-filled" v-model="state" :options="options" />
      <t-input class="ledgerSearch" v-model="query" clearable placeholder="搜索编号或名称"><template #prefix-icon><Glyph n="Search" /></template></t-input>
    </div>
    <div v-if="orders&&visible.length" class="orderColumns"><span>订单信息</span><span>订单编号</span><span>金额</span><span>状态</span><span>操作</span></div>
    <Pager v-model:page="page" v-model:size="size" :total="filtered.length">
      <OrderRows v-if="orders" :rows="visible"/>
      <template v-else>
      <div class="ledgerRow ledgerTitle">
        <span>交易名称 / 编号</span><span>交易时间</span>
        <span>类型</span><span>金额（元）</span><span>状态</span><span>操作</span>
      </div>
      <template v-for="item in visible" :key="item.id">
        <div class="ledgerRow">
          <span class="truncate" :title="item.name">{{ item.name }}<small>{{ item.id }} <button aria-label="复制编号" @click="copy(item.id)"><Glyph n="Copy" /></button></small></span>
          <time>{{ time(item.created || item.time) }}</time><span>{{ item.kind }}</span>
          <b :class="{positive:!orders && item.amount > 0}">{{ !orders && item.amount > 0 ? '+' : '' }}{{ money(item.amount) }}</b>
          <span class="status" :class="{success: !orders || item.status === '已支付',warning:item.status === '待支付'}">{{ orderStatus(item.status) || '成功' }}</span>
          <button class="link" @click="receipt = receipt === item.id ? '' : item.id">{{ receipt === item.id ? '收起' : '流水详情' }}</button>
        </div>
        <div v-if="receipt === item.id" class="receipt">
          流水号 {{ item.id }}　冻结变动 ¥{{ money(item.deltaFrozen) }}　可用余额 ¥{{ money(item.balance) }}
          <button v-if="item.orderId" class="link" @click="c.go('order/' + item.orderId)">订单 {{ item.orderId }}</button>
        </div>
      </template>
      </template>
      <p v-if="!filtered.length" class="empty">没有符合条件的记录</p>
      <div class="ledgerFoot" style="flex-wrap:wrap" v-else-if="!orders">
        <span class="quiet">共 {{ filtered.length }} 笔{{ orders ? '' : '　合计 ¥' + money(total(filtered)) }}</span>
      </div>
    </Pager>
  </article>
</template>
