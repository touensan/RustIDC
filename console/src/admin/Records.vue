<script setup>
import {siteName as defaultSiteName} from '../brand.js'
import InstanceStatus from '../InstanceStatus.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import { copy } from '../cloud'
import { useView } from '../viewMode'
import { api } from '../api'
import Pager from '../Pager.vue'
import { computed, ref, watch } from 'vue'
import { OperatorFields, useVerification } from './StaffDesk.vue'
import { money, cells, columns, offerState, jobState, options } from './model'
import { orderStatus } from '../model'

const props = defineProps({
  canCredit: Boolean, section: String, updated: Number, initialState: String, rows: {type:Array, default:()=>[]}, users: Map, imported: Set, initial: String, busy: Boolean, preview: Boolean,
})
const selected = defineModel({ type: Array, default: () => [] })
const view = useView()
const kind = computed(() => props.section === 'bills' ? 'invoices' : props.section)
const remote = computed(() => !props.preview && ['orders','invoices','ledger','credits','jobs','instances','audit'].includes(kind.value))
const uid = ref(remote.value ? props.initial || '' : '')
const query = ref(remote.value ? '' : props.initial || '')
const filter = ref(props.initialState || '')
const type = ref(''), source = ref('')
const classes = computed(()=> options([...new Set(props.rows.map(o=>o.category).filter(Boolean))]))
const group = ref('')
const catalog = computed(() => props.section === 'catalog')
const groups = computed(() => options([...new Set(props.rows.map(r => r.group).filter(Boolean))]))
const page = ref(1)
const size = ref(10)
const sort = ref(-1), descending = ref(false)
const display = row => cells(props.section, row, row.email || props.users.get(row.userId)?.email, props.imported)
const collator = new Intl.Collator('zh-CN', { numeric: true })
const selectable = computed(() => (catalog.value || props.section==='offers') && !props.preview)
function changeSort(index) {
  if (sort.value === index && descending.value) { sort.value = -1; descending.value = false; return }
  descending.value = sort.value === index
  sort.value = index
}
function reset() {
  type.value = source.value = group.value = filter.value = query.value = ''
  uid.value = from.value = to.value = ''
  ordering.value = 'newest'
  sort.value = -1
  descending.value = false
}
function field(row) {
  const title = columns[props.section][sort.value]
  if (title === '注册时间') return row.created
  if (title === '更新时间') return row.updated
  const cell = display(row)[sort.value]
  const value = Array.isArray(cell) ? cell[0] : cell
  return typeof value === 'string' && value.startsWith('¥') ? Number(value.slice(1)) : value
}
const state = r => {
  switch (props.section) {
    case 'catalog': return props.imported.has(r.pid) ? '已对接' : '未对接'
    case 'offers': return offerState(r)
    case 'ledger':
    case 'credits': return r.kind
    case 'audit': return r.action
    case 'users': return r.role === 'admin' ? '管理员' : '普通用户'
    case 'jobs': return jobState(r)
    default: return r.status
  }
}
const choices = computed(() => options([
  ...new Set(catalog.value ? ['已对接','未对接'] : props.rows.map(state).filter(Boolean)),
  ...(props.section === 'users' ? ['有冻结', '有实例', '无订单'] : []),
  ...(props.section === 'jobs' ? ['已付待交付', '冻结超时'] : []),
]))
const results = computed(() => {
  const keyword = query.value.trim().toLowerCase()
  const rows = props.rows.filter(r => {
    if (source.value && (r.supplier||'primary')!==source.value) return false
    if (type.value && r.category!==type.value) return false
    if (group.value && r.group !== group.value) return false
    if (props.section === 'users' && filter.value === '有冻结') {
      if (!r.frozen) return false
    } else if (props.section === 'users' && filter.value === '有实例') {
      if (!r.instances) return false
    } else if (props.section === 'users' && filter.value === '无订单') {
      if (r.orders) return false
    } else if (props.section === 'jobs' && filter.value === '已付待交付') {
      if (!r.supplierPaid || r.status === 'done') return false
    } else if (props.section === 'jobs' && filter.value === '冻结超时') {
      if (!r.overdue) return false
    } else if (filter.value && filter.value !== state(r)) return false
    if (props.initial && query.value === props.initial) {
      if (props.section === 'offers') return r.pid === props.initial
      if (props.section === 'users') return r.id === props.initial
      if (['orders','credits','jobs','instances','bills','ledger'].includes(props.section)) return r.userId === props.initial
    }
    const user = props.users.get(r.userId)
    return !keyword || [...Object.values(r), user?.email, user?.name, ...(catalog.value ? display(r).flat() : [])].some(value =>
      ['string', 'number'].includes(typeof value) && String(value).toLowerCase().includes(keyword))
  })
  if (sort.value < 0) return rows
  const dir = descending.value ? -1 : 1
  return rows.map(row => ({row, value: field(row)})).sort((a,b) => dir * (
    typeof a.value === 'number' && typeof b.value === 'number' ? a.value - b.value :
    collator.compare(String(a.value ?? ''), String(b.value ?? ''))
  )).map(item => item.row)
})
const from = ref(''), to = ref(''), ordering = ref('newest')
const items = ref([]), matches = ref(0), loading = ref(false), exporting = ref(false)
const failure = ref(''), report = ref(''), truncated = ref(false)
const orderStates = ['待支付','支付宝待付','待核款','待开通','已支付','处理中','部分交付','已交付','已完成','已取消','已关闭','待核对','partial_refund','refunded']
const presets = {
  orders:orderStates, invoices:orderStates,
  jobs:['review','manual','ready','working','done','unpaid','cancelled','released','冻结超时','已付待交付'],
  instances:['运行中','已激活','已关机','已暂停','已到期','已删除'],
  ledger:['冻结','核销','释放','充值','赠送','冲正'], credits:['人工充值','赠送','冲正'],
  audit:['创建管理员','修改管理员','创建角色','修改角色','删除角色']
}
const observed = ref(new Set())
const states = computed(() => [{id:'',label:'全部状态 / 类型'},
  ...[...new Set([...presets[kind.value], ...observed.value, filter.value])].filter(Boolean)
    .map(id => ({id,label:kind.value==='jobs' ? jobState({status:id}) : orderStatus(id)}))])
const sorts = computed(() => [
  {id:'newest',label:'时间从新到旧'}, {id:'oldest',label:'时间从旧到新'},
  ...(['instances','audit'].includes(kind.value) ? [] : [{id:'amount_desc',label:'金额从高到低'},{id:'amount_asc',label:'金额从低到高'}])
])
const params = computed(() => ({
  q:query.value.trim(), state:filter.value, uid:uid.value.trim(),
  from:from.value ? new Date(from.value+'T00:00:00').getTime() : null,
  to:to.value ? new Date(to.value+'T23:59:59.999').getTime() : null,
  page:page.value, size:size.value, sort:ordering.value
}))
const endpoint = computed(() => '/admin/records/'+kind.value)
watch([uid,from,to,ordering],()=>page.value=1)
const revision = ref(0), draft = ref(null), saving = ref(false), notice = ref('')
const verification = useVerification()
const orderTools = computed(()=>props.canCredit && remote.value && kind.value==='orders')
const paymentModes = [{id:'unpaid',label:'生成待支付订单'},{id:'wallet',label:'立即扣客户余额'},{id:'offline',label:'线下已收款'}]
const titles = {'manual-create':'手工代客建单','adjust-price':'改价',void:'作废'}
const unpaid = row => ['unpaid','待支付'].includes(row.state || row.status)
function editOrder(op,row) {
  if (saving.value) return
  verification.reset()
  notice.value = ''
  draft.value = op ? {op,row,target:uid.value.trim(),title:'',quantity:1,periodDays:30,
    pricing:'unit',amount:'',cost:'0',paymentMode:'unpaid',reason:'',uncertain:false} : null
}
const amountFen = computed(()=>{
  const d=draft.value
  return Math.round(Number(d.amount)*100)*(d.op==='manual-create' && d.pricing==='unit'?d.quantity:1)
})
async function submitOrder(){
  const d=draft.value
  if (!orderTools.value || saving.value || d.uncertain || !d.reason.trim()) return
  const body={reason:d.reason.trim(),...verification.payload()}
  const manual=d.op==='manual-create'
  if (manual) {
    const target=d.target.trim()
    if (!target || !d.title.trim()) return
    body[target.includes('@')?'email':/^\d+$/.test(target)?'accountNo':'uid']=target
    if (amountFen.value<d.quantity || amountFen.value>100000000) {
      verification.state.error='订单总额须保证每件至少 0.01 元，且合计不超过 100 万元'
      return
    }
    Object.assign(body,{title:d.title.trim(),quantity:d.quantity,periodDays:d.periodDays,
      amountFen:amountFen.value,costFen:Math.round(Number(d.cost)*100),
      paymentMode:d.paymentMode,markPaid:d.paymentMode!=='unpaid'})
  } else if (d.op==='adjust-price') body.newTotalFen=amountFen.value
  saving.value=true
  verification.state.error=''
  try {
    const result=await api('/admin/orders/'+(manual?'':encodeURIComponent(d.row.id)+'/')+d.op,body)
    notice.value=titles[d.op]+'成功 · '+(result.orderId || d.row?.id || result.id)
    verification.reset()
    draft.value=null
    if (manual) page.value=1
    revision.value++
  } catch(e) {
    verification.failed(e)
    if (!e.status || e.status>=500) {
      d.uncertain=true
      verification.state.error='提交结果未确认，请关闭弹窗并核对订单后再操作。'
      revision.value++
    }
  } finally { saving.value=false }
}
watch([params,()=>props.updated,revision], ([body],previous,onCleanup) => {
  if (!remote.value) return
  report.value = failure.value = ''
  items.value = []
  if (from.value && to.value && from.value>to.value) {
    failure.value='结束日期不能早于开始日期'
    loading.value=false
    matches.value=0
    return
  }
  loading.value=true
  let active=true
  const delay=previous?.[0] && (previous[0].q!==body.q || previous[0].uid!==body.uid) ? 300 : 0
  const timer=setTimeout(async()=>{
    try {
      const result=await api(endpoint.value,body)
      if(!active)return
      matches.value=result.total
      const last=Math.max(1,Math.ceil(result.total/body.size))
      if(body.page>last){page.value=last;return}
      items.value=result.items
      for(const row of result.items) observed.value.add(row.status || row.kind || row.action)
    } catch(e) {
      if(active){failure.value=e.message; matches.value=0}
    } finally {if(active)loading.value=false}
  },delay)
  onCleanup(()=>{active=false;clearTimeout(timer)})
},{immediate:true})
async function exportCsv() {
  if(remote.value){
    const body=params.value
    exporting.value=true
    report.value=''
    try {
      const result=await api(endpoint.value+'/export',body)
      download(result.csv,result.filename)
      truncated.value=result.truncated
      report.value='已导出 '+result.count+' / '+result.total+' 条'+(result.truncated?'，已达导出上限，请缩小日期范围分批导出。':'')
    } catch(e) {truncated.value=true;report.value=e.message}
    finally {exporting.value=false}
    return
  }
  const csvField = value => {
    let v = String(value ?? '')
    if (/^\s*[=+@-]|^[\t\r\n]/.test(v)) v = "'" + v
    return '"' + v.replaceAll('"', '""') + '"'
  }
  const lines = [columns[props.section], ...results.value.map(display)]
    .map(row => row.map(v => csvField(Array.isArray(v) ? v.join(' / ') : v)).join(','))
  download('\ufeff'+lines.join('\r\n'),(props.preview ? '体验-' : defaultSiteName + '-') + props.section + '-' + Date.now() + '.csv')
}
function download(csv,filename) {
  const url = URL.createObjectURL(new Blob([csv], {type:'text/csv;charset=utf-8'}))
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 10000)
}
const total = computed(()=>remote.value ? matches.value : results.value.length)
const visible = computed(() => remote.value ? items.value : results.value.slice((page.value - 1) * size.value, page.value * size.value))
const stateAt = computed(() => ({ catalog:3, offers:4, bills:6, orders:5, instances:4 })[props.section])
const tone = v => ['已上架','已支付','已对接','已完成','已核销'].includes(v) ? 'good' : ['需同步','需复核','待核对','核对中','部分交付','待核款'].includes(v) ? 'bad' : ''
const available = computed(() => visible.value.map(row => row.pid))
const count = computed(() => available.value.filter(pid => selected.value.includes(pid)).length)
function toggle(ids, value) {
  selected.value = value ? [...new Set([...selected.value, ...ids])] : selected.value.filter(pid => !ids.includes(pid))
}
watch([query, type, source, filter, group, size, sort, descending], () => page.value = 1)
if (!remote.value) watch(results, rows => page.value = Math.min(page.value, Math.ceil(rows.length / size.value) || 1))
</script>

<template>
  <article class="panel" :class="{ 'catalog-list':catalog, 'has-selection':selectable }">
    <div v-if="catalog" class="sectionHead"><h2>上游商品 <small>共 {{ results.length }} 项</small></h2>
      <button class="link" v-if="results.length" @click="exportCsv"><Glyph n="Download" />导出表格</button>
    </div>
    <div class="ops-bar">
      <t-input class="ops-search" v-model="query" clearable :placeholder="catalog?'搜索商品名称或编号':'搜索名称、编号或关键词'" aria-label="搜索记录">
        <template #prefix-icon><Glyph n="Search" /></template>
      </t-input>
      <div v-if="remote" class="recordFilters">
        <t-input v-model="uid" clearable placeholder="客户编号 / UID" aria-label="客户编号或 UID"/>
        <ChoiceMenu v-model="filter" :choices="states" label="状态或类型" search="查找状态" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <ChoiceMenu v-model="ordering" :choices="sorts" label="排序" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <label>开始日期<input type="date" v-model="from"></label>
        <label>结束日期<input type="date" v-model="to"></label>
      </div>
      <template v-else>
      <t-select v-if="section==='offers'" v-model="source" clearable :options="[{label:'雨云',value:'rainyun'},{label:'魔方财务',value:'primary'}]" placeholder="全部供应商" aria-label="供应商"/>
      <t-select v-if="classes.length" v-model="type" filterable clearable :options="classes" placeholder="商品分类" aria-label="商品分类"/>
      <t-select v-if="catalog||section==='offers'" v-model="group" filterable clearable :options="groups" placeholder="全部分组" aria-label="商品分组" />
      <t-select v-model="filter" clearable :filterable="!catalog" :options="choices" :placeholder="catalog?'对接状态':section==='offers'?'上架状态':'全部分类'" aria-label="分类筛选" :style="catalog ? {} : {width:'136px'}" />
      </template>
      <button v-if="uid || from || to || ordering!=='newest' || filter || type || source || group || query || sort >= 0" class="link" @click="reset">重置</button>
      <span v-if="!catalog" class="quiet">共 {{ total }} 条</span>
      <div class="grow"></div>
      <slot name="tools" />
      <t-button v-if="orderTools" :disabled="busy" @click="editOrder('manual-create')">手工代客建单</t-button>
      <t-button v-if="!catalog" theme="default" variant="outline" :loading="exporting" :disabled="!total || loading || exporting" @click="exportCsv">
        <template #icon><Glyph n="Download" /></template>导出 CSV
      </t-button>
      <ViewSwitch v-model="view"/>
    </div>
    <p v-if="notice && orderTools" class="ops-good" role="status">{{notice}}</p>
    <p v-if="report" role="status" :class="truncated?'ops-warn':'ops-good'">{{report}}</p>
    <p v-if="failure" class="ops-warn" role="alert">{{failure}}</p>
    <Pager v-else :disabled="loading" v-model:page="page" v-model:size="size" :total="total">
      <div v-if="loading" class="empty" role="status">正在读取记录…</div>
      <div v-else-if="visible.length" class="tableWrap" :data-view="view">
        <table class="rows">
          <thead><tr>
            <th v-if="selectable">
              <t-checkbox :checked="!!count && count === available.length" :indeterminate="!!count && count < available.length"
                :disabled="busy || !available.length" @change="toggle(available, $event)">本页</t-checkbox>
            </th>
            <th v-for="(title,i) in columns[section]" :key="title" :aria-sort="sort !== i ? 'none' : descending ? 'descending' : 'ascending'">
              <span v-if="remote">{{title}}</span><button v-else class="ops-sort" @click="changeSort(i)">{{ title }}<i aria-hidden="true">{{ sort !== i ? '↕' : descending ? '↓' : '↑' }}</i></button>
            </th>
            <th v-if="$slots.action || orderTools">操作</th>
          </tr></thead>
          <tbody>
            <tr v-for="r in visible" :key="r.id ?? r.pid ?? r.orderId">
              <td v-if="selectable" class="cellPick">
                <t-checkbox :checked="selected.includes(r.pid)" :disabled="busy"
                  :aria-label="'选择 ' + r.name" @change="toggle([r.pid], $event)" />
              </td>
              <td v-for="(v, i) in display(r)" :key="i" :data-label="columns[section][i]" :class="{ cellTitle: !i, cellState: stateAt === i }">
                <InstanceStatus v-if="section==='instances'&&i===4" :row="r"/>
                <div v-else-if="section==='instances'&&i===2">{{ v[0] || '—' }}<small v-if="v[1]"><button class="link" aria-label="复制公网 IP" @click="copy(v[1])">{{ v[1] }} <Glyph n="Copy"/></button></small><small v-else>—</small></div>
                <span v-else-if="stateAt===i" class="mark" :class="tone(v)">{{ v ?? '—' }}</span>
                <div v-else-if="Array.isArray(v)">{{ v[0] || '—' }}<small v-if="v[1]">{{ v[1] }}</small></div>
                <span v-else>{{ v || '—' }}</span>
              </td>
              <td v-if="$slots.action || orderTools" class="cellActs"><slot name="action" :row="r" />
                <template v-if="orderTools && unpaid(r)">
                  <button class="link" :disabled="busy" @click="editOrder('adjust-price',r)">改价</button>
                  <button class="link danger" :disabled="busy" @click="editOrder('void',r)">作废</button>
                </template>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <div v-else class="empty">
        <Glyph :n="query || filter ? 'Search' : 'Folder'" />
        {{ query || filter || group ? '没有匹配的记录' : '暂无记录' }}
        <button v-if="query || filter || group" class="link" @click="reset">清除筛选</button>
      </div>
    </Pager>
  </article>
  <t-dialog v-if="draft && orderTools" visible :header="titles[draft.op]" placement="center" width="min(540px,94vw)"
    :footer="false" :close-btn="!saving" :close-on-overlay-click="false" @close="editOrder()">
    <form class="orderForm" autocomplete="off" @submit.prevent="submitOrder">
      <fieldset :disabled="saving || draft.uncertain">
        <template v-if="draft.op==='manual-create'">
          <label class="orderSpan">客户 UID / 账号 / 邮箱<input required v-model.trim="draft.target" maxlength="190"></label>
          <label class="orderSpan">商品名称<input required v-model.trim="draft.title" maxlength="96"></label>
          <label>数量<input required type="number" min="1" max="20" v-model="draft.quantity"></label>
          <label>周期（天）<input required type="number" min="1" max="3650" v-model="draft.periodDays"></label>
          <div class="orderSpan"><ChoiceMenu label="计价方式" v-model="draft.pricing" :choices="[{id:'unit',label:'按单价录入'},{id:'total',label:'按总额录入'}]" v-slot="{item}">{{item.label}}</ChoiceMenu></div>
          <label>{{draft.pricing==='unit'?'单价':'订单总额'}}（元）<input required type="number" min="0.01" max="1000000" step="0.01" v-model="draft.amount"></label>
          <label>预估总成本（元）<input required type="number" min="0" max="1000000" step="0.01" v-model="draft.cost"></label>
          <ChoiceMenu class="orderSpan" label="支付方式" v-model="draft.paymentMode" :choices="paymentModes" v-slot="{item}">{{item.label}}</ChoiceMenu>
          <b class="orderSpan">订单总额 {{money(amountFen)}} {{draft.paymentMode==='wallet'?' · 将冻结客户余额':draft.paymentMode==='offline'?' · 请确认已收到款项':''}}</b>
        </template>
        <template v-else>
          <div class="orderSpan">订单 {{draft.row.id}} · {{draft.row.email || draft.row.userId}}<br>原总额 {{money(draft.row.amount)}}</div>
          <label class="orderSpan" v-if="draft.op==='adjust-price'">新总额（元）<input required type="number" min="0.01" max="1000000" step="0.01" v-model="draft.amount"></label>
          <b v-else class="orderSpan orderDanger">作废后该订单将无法继续支付。</b>
        </template>
        <label class="orderSpan">操作原因<input required maxlength="300" v-model.trim="draft.reason"></label>
        <OperatorFields class="orderSpan" :verification="verification"/>
      </fieldset>
      <footer>
        <t-button type="button" theme="default" variant="outline" :disabled="saving" @click="editOrder()">取消</t-button>
        <t-button type="submit" :theme="draft.op==='void'?'danger':'primary'" :loading="saving"
          :disabled="draft.uncertain || !draft.reason || draft.op==='manual-create' && (!draft.target || !draft.title)">
          确认{{draft.op==='manual-create'?'建单':titles[draft.op]}}
        </t-button>
      </footer>
    </form>
  </t-dialog>
</template>

<style scoped>
.orderForm{max-height:72dvh;overflow:auto;overflow-wrap:anywhere;color:var(--ink)}
.orderForm fieldset{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:12px;border:0;padding:2px;margin:0;min-width:0}
.orderForm .orderSpan{grid-column:1/-1}
.orderForm label{display:grid;gap:5px;min-width:0}
.orderForm input{box-sizing:border-box;min-width:0;width:100%;border:1px solid var(--stroke);border-radius:8px;padding:9px;color:inherit;background:var(--surface)}
.orderForm footer{display:flex;flex-wrap:wrap;justify-content:flex-end;gap:10px;padding:14px 0 2px}
.orderDanger,.ops-warn{color:#d54941}
:root[theme-mode="dark"] :is(.orderDanger,.ops-warn){color:#f87171}

.recordFilters{--control:var(--td-comp-size-m);display:grid;grid-template-columns:repeat(auto-fit,minmax(min(150px,100%),1fr));align-items:end;gap:8px;flex:4 1 800px;min-width:0}
.recordFilters label{display:grid;gap:3px;color:var(--sub);font-size:12px;min-width:0}
.recordFilters label input{min-width:0;width:100%;height:var(--control);box-sizing:border-box;background:var(--surface);color:var(--ink);font-family:inherit;font-size:14px;border:1px solid var(--stroke);border-radius:8px;padding:0 9px}
.recordFilters :deep(.choiceTrigger){min-height:var(--control);padding:2px 9px;border-radius:8px;font-weight:450;line-height:20px}
@media(min-width:761px){
  .ops-bar:has(>.recordFilters)>:is(.ops-search,.quiet,.link){align-self:end}
  /* 筛选占一行，按钮和切换固定在下一行，任何宽度都不混排 */
  .ops-bar:has(>.recordFilters)>.ops-search{flex:1 1 280px}
  .ops-bar:has(>.recordFilters)>.grow{flex:0 0 100%;height:0;margin-top:-10px}
  .ops-bar:has(>.recordFilters)>:is(.quiet,.link){min-height:var(--td-comp-size-m);display:inline-flex;align-items:center}
}
:root[theme-mode="dark"] .recordFilters input{color-scheme:dark}
.ops-bar>.viewSwitch{margin-left:auto}
@media(max-width:760px){
  .recordFilters{--control:38px}
  .ops-bar>.t-button{flex:1 1 45%}
  .ops-bar>:is(.quiet,.link){order:1}
  .ops-bar>.quiet{flex:1 1 calc(100% - 160px)}
  .ops-bar>.grow~.quiet{order:0;flex-basis:100%}
  .ops-bar>.viewSwitch{order:2}
}
@media(max-width:600px){.recordFilters{grid-template-columns:repeat(2,minmax(0,1fr))}.recordFilters>:first-child{grid-column:1/-1}}
</style>
