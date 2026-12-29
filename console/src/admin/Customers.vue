<script setup>
import {siteName} from '../brand.js'

import {uuid} from '../api.js'
import Pager from '../Pager.vue'
import { computed, onUnmounted, reactive, ref, shallowRef, watch } from 'vue'
import CustomerDesk from './CustomerDesk.vue'
import { api } from '../api.js'
import { newPasswordError, passwordHint } from '../password'
import { money, sum, time, historicStatus } from './model'

const props = defineProps({ users:Map, instances:Array, initial: String, preview: Boolean, samples: Array, previewDb:Object, busy: Boolean, updated: Number })
const emit = defineEmits(['managed','details','credit','go','denied','changed'])
const origins = [{value:'current',label:'现站账户'}, {value:'legacy',label:props.preview?'原站':'魔方原站'}]
const filters = [
  {value:'disabled',label:'已停用'}, {value:'enabled',label:'已启用'}, {value:'points',label:'有积分'}, {value:'passed',label:'已实名'},
  {value:'user',label:'普通用户'}, {value:'admin',label:'管理员'}, {value:'frozen',label:'有冻结'},
  {value:'instances',label:'有实例'}, {value:'empty',label:'无订单'},
]
const columns = [['number','用户编号'],['name','用户名称'],['email','邮箱'],['phone','手机号'],['role','身份'],['status','账户状态'],['instances','实例'],['orders','订单'],['balance','可用余额'],['points','积分'],['frozen','冻结'],['created','注册时间']]
const sortable=['name','email','instances','orders','balance','points','frozen','created']
const hiddenDefaults=['phone','points','frozen','created']
const prefs='customer-table-v1'
const hidden=ref(hiddenDefaults.slice()),compact=ref(false),settingsOpen=ref(false),adding=ref(false),extra=shallowRef(null)
const creating=ref(false),createError=ref(''),added=ref([])
const blank=()=>({name:'',email:'',phone:'',memo:'',initialPassword:'',password:''})
const entry=reactive(blank())
function closeNew(){
  if(creating.value)return
  Object.assign(entry,blank())
  createError.value=''
  adding.value=false
}
async function createUser(){
  if(creating.value)return
  createError.value=newPasswordError(entry.initialPassword)
  if(createError.value)return
  creating.value=true
  try{
    if(props.preview){
      if([...added.value,...props.samples].some(u=>u.email?.toLowerCase()===entry.email.toLowerCase()))throw Error('邮箱已有账户')
      const {name,email,phone,memo}=entry
      added.value.unshift({id:'U'+uuid().slice(0,8),name,email,phone,memo,created:Date.now(),role:'user',balance:0,frozen:0,instances:0,orders:0})
    }else{
      await api('/admin/customers/create',{...entry})
    }
    const query=entry.email
    Object.assign(criteria,defaults,{query})
    page.value=1
    creating.value=false
    closeNew()
    after(props.preview?'已添加示例用户，仅在本页有效':'用户已创建，可使用邮箱登录')
  }catch(e){
    createError.value=e.message
  }finally{
    entry.password=entry.initialPassword=''
    creating.value=false
  }
}
try{
  const saved=JSON.parse(localStorage.getItem(prefs))
  if(Array.isArray(saved?.hidden))hidden.value=saved.hidden.filter(k=>k!=='name')
  compact.value=saved?.compact===true
}catch{}
watch([hidden,compact],()=>{try{localStorage.setItem(prefs,JSON.stringify({hidden:hidden.value,compact:compact.value}))}catch{}},{deep:true})
const visible=computed(()=>columns.filter(([key])=>!hidden.value.includes(key)))
function showColumn(key,show){
  hidden.value=show?hidden.value.filter(k=>k!==key):[...hidden.value,key]
  if(!show&&key===criteria.sort)criteria.sort=''
}
function avatarColor(r){
  return ['blue','teal','purple','amber','rose'][Array.from(String(r.id)).reduce((a,c)=>a+c.codePointAt(0),0)%5]
}
const selected=ref([])
const picked=computed(()=>rows.value.filter(r=>selected.value.includes(keyOf(r))))
function bulk(checked){selected.value=checked?rows.value.map(keyOf):[]}
const defaults = { query:'', origin:'', filter:'', sort:'', desc:false }
const criteria = reactive({ ...defaults, query:props.initial || '' })
const page = ref(1), size = ref(10)
const rows = shallowRef([]), total = ref(0), stats = shallowRef(null)
const loading = ref(false), exporting = ref(false), error = ref(''), exportError = ref('')
const metrics = computed(() => {
  const s = stats.value
  return s ? [['现站账户 / 有实例',s.current + ' / ' + s.holders],['原站待开通',s.legacy],
    ['现站可用余额',money(s.balance)],['现站冻结合计',money(s.frozen)]] : []
})
const role = r => r.origin === 'legacy' ? '原站 · ' + historicStatus(r.status) : r.role === 'admin' ? '管理员' : '普通用户'
const keyOf = r => JSON.stringify([r.origin,r.source,r.id])
function sortBy(key) {
  if (criteria.sort !== key) { criteria.sort = key; criteria.desc = false }
  else if (!criteria.desc) criteria.desc = true
  else { criteria.sort = ''; criteria.desc = false }
}

const drafts=new Map()
function sampleDetail(row){
  const read=k=>props.previewDb[k].filter(o=>o.userId===row.id)
  return {memo:row.memo||'',orders:read('orders'),bills:read('bills'),instances:read('instances'),ledger:read('ledger'),entries:row.entries||[],events:row.events||[]}
}
function samples(p) {
  const all = [...added.value,...props.samples].map(r => ({ points:0,...r,...drafts.get(r.id),origin:'current' }))
  const match = r => ({
    enabled:!r.disabled, disabled:!!r.disabled, passed:false, points:!!r.points, admin:r.role === 'admin', user:r.role !== 'admin', frozen:r.frozen > 0,
    instances:r.instances > 0, empty:!r.orders,
  })[p.filter] ?? true
  const found = all.filter(r => p.origin !== 'legacy' && match(r) &&
    [r.id,r.name,r.email,r.phone].join(' ').toLowerCase().includes(p.query.trim().toLowerCase()))
  if (p.sort) found.sort((a,b) => (p.desc ? -1 : 1) * String(a[p.sort]).localeCompare(String(b[p.sort]),'zh-CN',{numeric:true}))
  return { rows:found.slice((p.page-1)*p.size,p.page*p.size), total:found.length,
    stats:{current:all.length,legacy:0,holders:all.filter(r=>r.instances).length,balance:sum(all,'balance'),frozen:sum(all,'frozen')} }
}
const read = p => props.preview ? samples(p) : api('/admin/customers',p)
function failure(e) {
  if ([401,403].includes(e.status)) emit('denied',e)
  return e.status ? e.message : '读取失败，请检查网络后重试'
}
let sequence = 0, timer, disposed = false
function reload(delay = 0) {
  selected.value=[]
  clearTimeout(timer)
  const request = ++sequence
  loading.value = true
  error.value = ''
  timer = setTimeout(async () => {
    try {
      const result = await read({ ...criteria, page:page.value, size:size.value })
      if (request !== sequence) return
      total.value = result.total
      stats.value = result.stats
      const last = Math.ceil(result.total / size.value) || 1
      if (page.value > last) { page.value = last; return }
      rows.value = result.rows
    } catch (e) {
      if (request === sequence) { rows.value = []; total.value = 0; error.value = failure(e) }
    } finally { if (request === sequence) loading.value = false }
  },delay)
}
watch(() => criteria.origin, origin => {
  if (origin === 'legacy' && !['empty','disabled','points'].includes(criteria.filter)) criteria.filter = ''
})
watch([criteria,size], () => { page.value = 1; exportError.value = '' })
watch([() => criteria.query,criteria,size,page,() => props.updated], ([query], previous) => {
  reload(previous?.length && previous[0] !== query ? 220 : 0)
}, { immediate:true })

function csv(value) {
  let s = String(value ?? '')
  if (/^\s*[=+@-]|^[\t\r\n]/.test(s)) s = "'" + s
  return '"' + s.replaceAll('"','""') + '"'
}
async function exportCsv() {
  const params = { ...criteria, size:100, stats:false }
  const lines = [['来源','原站标识','用户','编号','邮箱','手机','身份 / 原站状态','账户状态','积分','实例','订单','可用余额','冻结','注册时间']]
  const subset=picked.value.slice()
  const seen = new Set(), count = subset.length||total.value
  exporting.value = true
  exportError.value = ''
  try {
    for (let n=1; seen.size<count; n++) {
      const result = subset.length?{rows:subset,total:count}:await read({ ...params, page:n })
      if (disposed) return
      if (result.total !== count || !result.rows.length) throw Error()
      for (const r of result.rows) {
        if (seen.has(keyOf(r))) throw Error()
        seen.add(keyOf(r))
        lines.push([r.origin === 'legacy' ? '魔方原站' : '现站',r.source,r.name,r.accountNo??r.id,r.email,r.phone,role(r),state(r),r.points,
          r.instances,r.orders,money(r.balance),money(r.frozen),time(r.created)])
      }
    }
    const url = URL.createObjectURL(new Blob(['\ufeff',lines.map(line=>line.map(csv).join(',')).join('\r\n')],{type:'text/csv;charset=utf-8'}))
    const a = document.createElement('a')
    a.href = url
    a.download = (props.preview ? '体验' : siteName) + '-用户-' + Date.now() + '.csv'
    a.click()
    setTimeout(() => URL.revokeObjectURL(url),10000)
  } catch (e) {
    if (!disposed) exportError.value = e.status ? failure(e) : '导出中断或名单有变化，请刷新后重试'
  } finally { exporting.value = false }
}

const focus=shallowRef(null), initial=ref(''), saved=ref('')
const state=r=>r.disabled?'已停用':r.origin==='legacy'?'待开通':r.role==='admin'?'管理员':'已启用'
function details(r,action=''){

  extra.value=null
  saved.value=''
  initial.value=action
  focus.value=r
}
function after(msg,row){
  if(props.preview&&row)drafts.set(row.id,row)
  focus.value=null
  saved.value=msg
  reload()
  if(!props.preview)emit('changed')
}
onUnmounted(() => { disposed = true; clearTimeout(timer); sequence++ })
</script>

<template>
  <article class="panel customerFilters">
    <div class="ops-bar">
      <t-input class="ops-search" v-model="criteria.query" clearable :maxlength="254" placeholder="搜索姓名、手机、邮箱或编号" aria-label="搜索用户">
        <template #prefix-icon><Glyph n="Search" /></template>
      </t-input>
      <t-select v-if="!preview" v-model="criteria.origin" clearable :options="origins" placeholder="全部来源" aria-label="用户来源"/>
      <t-select v-model="criteria.filter" clearable :options="criteria.origin === 'legacy' ? filters.filter(f=>['empty','disabled','points'].includes(f.value)) : filters" placeholder="全部分类" aria-label="分类筛选"/>
      <button class="link" @click="Object.assign(criteria, defaults);page=1"><Glyph n="Refresh"/>重置</button>
    </div>
    <div v-if="stats" class="customerStats"><span v-for="[label,value] in metrics" :key="label">{{label}} <b>{{value}}</b></span></div>
  </article>
  <article class="panel customers" :class="{dense:compact}">
    <header class="clientBar">
      <h1>{{preview?'用户列表 · 演示':'用户列表'}} <small aria-live="polite">{{loading?'读取中…':selected.length?'已选 '+selected.length+' 人':'共 '+total+' 人'}}</small></h1>
      <div class="tools">
        <t-button class="addUser" @click="adding=true"><template #icon><Glyph n="Add"/></template>新增用户</t-button>
        <t-button theme="default" variant="outline" :loading="exporting" :disabled="loading || !total" @click="exportCsv">
          <template #icon><Glyph n="Download"/></template>{{selected.length?'导出所选':'导出 CSV'}}
        </t-button>
        <t-button theme="default" variant="outline" :loading="loading" @click="reload()"><template #icon><Glyph n="Refresh"/></template>刷新</t-button>
        <t-button class="setColumns" theme="default" variant="outline" @click="settingsOpen=true"><template #icon><Glyph n="Setting"/></template>列设置</t-button>
      </div>
    </header>
    <t-dialog v-if="adding" visible header="新增用户" width="min(600px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="closeNew">
      <form class="newCustomer formBody" @submit.prevent="createUser">
        <p class="quiet">{{preview?'仅添加示例数据，请勿输入真实个人信息。':'创建普通用户，初始余额与积分均为零。'}}</p>
        <div class="formPair">
          <label>用户名称<input required v-model.trim="entry.name" maxlength="32" autocomplete="off"/></label>
          <label>登录邮箱<input type="email" required v-model.trim="entry.email" maxlength="190" autocomplete="off"/></label>
        </div>
        <label>手机号（选填）<input type="tel" v-model.trim="entry.phone" maxlength="21" autocomplete="off"/></label>
        <label>内部备注（选填）<textarea v-model.trim="entry.memo" rows="2" maxlength="400"/></label>
        <template v-if="!preview">
          <label>客户初始密码<input type="password" required v-model="entry.initialPassword" autocomplete="new-password" :placeholder="passwordHint"/></label>
          <label>管理员密码<input type="password" required v-model="entry.password" autocomplete="current-password" placeholder="验证本次新增操作"/></label>
        </template>
        <p role="alert" v-if="createError" class="ops-warn">{{createError}}</p>
        <div class="dialogActions"><t-button type="button" theme="default" variant="outline" :disabled="creating" @click="closeNew">取消</t-button>
          <t-button type="submit" :loading="creating">{{preview?'添加示例用户':'确认新增'}}</t-button></div>
      </form>
    </t-dialog>
    <t-dialog v-if="settingsOpen" visible header="列设置" width="min(440px,94vw)" placement="center" :footer="false" @close="settingsOpen=false">
      <div class="clientForm">
        <div class="columnOptions"><label v-for="[key,title] in columns" :key="key"><input type="checkbox" :checked="!hidden.includes(key)" :disabled="key==='name'" @change="showColumn(key,$event.target.checked)"/>{{title}}</label></div>
        <label><input type="checkbox" v-model="compact"/>紧凑行距</label>
        <small>列设置用于桌面表格，保存在当前浏览器。</small>
        <div class="row"><button class="link" @click="hidden=hiddenDefaults.slice();compact=false">恢复默认</button><t-button @click="settingsOpen=false">完成</t-button></div>
      </div>
    </t-dialog>
    <t-dialog v-if="extra" visible :header="extra.name+' · 更多操作'" placement="center" width="min(390px,94vw)" :footer="false" @close="extra=null">
      <div class="moreTools">
        <button v-if="extra.origin==='current'" @click="emit('go','instances',extra.id);extra=null"><Glyph n="Server"/>名下实例</button>
        <button v-if="extra.role!=='admin'" @click="details(extra,'points')"><Glyph n="Certificate"/>调整积分</button>
        <button v-if="!preview&&extra.origin==='current'&&extra.role!=='admin'" @click="emit('credit',extra);extra=null"><Glyph n="Wallet"/>核款入账</button>
        <button v-if="extra.role!=='admin'&&(extra.origin==='current'||!extra.disabled)" class="warn" @click="details(extra,extra.disabled?'enable':'disable')"><Glyph n="LockOn"/>{{extra.disabled?'恢复账户':'停用账户'}}</button>
      </div>
    </t-dialog>
    <p v-if="saved" role="status" class="ops-good">{{saved}}</p>
    <p v-if="exportError" role="alert" class="ops-warn">{{ exportError }}</p>
    <Pager v-model:page="page" v-model:size="size" :total="total" :disabled="loading">
      <div v-if="error" class="empty" role="alert">{{ error }} <button class="link" @click="reload()">重试</button></div>
      <div v-else-if="rows.length" class="tableWrap" :aria-busy="loading">
        <table class="customer-table">
          <thead><tr>
            <th class="select"><input type="checkbox" aria-label="全选本页" :disabled="loading" :checked="selected.length===rows.length" :indeterminate="selected.length>0&&selected.length<rows.length" @change="bulk($event.target.checked)"/></th>
            <th v-for="[key,title] in visible" :key="key" :class="key==='status'?'stateColumn':key"  :aria-sort="criteria.sort !== key ? 'none' : criteria.desc ? 'descending' : 'ascending'">
              <button v-if="sortable.includes(key)" class="ops-sort" @click="sortBy(key)">{{title}}<i aria-hidden="true">{{criteria.sort!==key?'↕':criteria.desc?'↓':'↑'}}</i></button>
              <span v-else>{{title}}</span>
            </th>
            <th class="actions">操作</th>
          </tr></thead>
          <tbody>
            <tr v-for="r in rows" :key="keyOf(r)" :class="{picked:selected.includes(keyOf(r))}">
              <td class="select"><input type="checkbox" v-model="selected" :value="keyOf(r)" :disabled="loading" :aria-label="'选择 '+r.name"/></td>
              <td v-for="[key] in visible" :key="key" :class="key==='status'?'stateColumn':key" >
                <button v-if="key==='name'" class="clientName" :disabled="loading" @click="details(r)">
                  <span class="initial" :class="avatarColor(r)" aria-hidden="true">{{Array.from(r.name||r.email||'客')[0].toUpperCase()}}</span>
                  <span><b translate="no">{{r.name||'未命名'}}</b><small>{{r.email||r.phone||r.id}}</small></span>
                </button>
                <span v-else-if="key==='number'" translate="no" :title="r.id">{{r.accountNo??r.id}}</span>
                <span v-else-if="key==='role'">{{role(r)}}</span>
                <span v-else-if="key==='status'" class="state" :class="{off:r.disabled,legacy:r.origin==='legacy'}">{{state(r)}}</span>
                <button v-else-if="key==='instances'&&r.origin==='current'" class="countLink" @click="emit('go','instances',r.id)">{{r.instances??0}}</button>
                <span v-else-if="key==='balance'||key==='frozen'">{{r[key]==null?'—':money(r[key])}}</span>
                <span v-else-if="key==='created'">{{time(r.created)}}</span>
                <span v-else :title="String(r[key]??'')" translate="no">{{r[key]!==''?(r[key]??'—'):'—'}}</span>
              </td>
              <td class="actions">
                <button class="manageClient" :disabled="loading" @click="details(r)"><Glyph n="UserCircle"/>管理</button>
                <button v-if="r.role!=='admin'" class="editClient" :disabled="loading" @click="details(r,'profile')"><Glyph n="Edit"/>编辑</button>
                <button class="moreClient" :disabled="loading" :aria-label="r.name+' 更多操作'" @click="extra=r"><svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor" aria-hidden="true"><circle v-for="x in [5,12,19]" :key="x" :cx="x" cy="12" r="2"/></svg></button>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <div v-else class="empty">{{ loading ? '正在读取用户' : '没有匹配的用户' }}</div>
    </Pager>
  </article>
  <CustomerDesk v-if="focus" :users="users" :instances="instances.filter(x=>x.userId===focus.id)" @managed="(result,id)=>{emit('managed',result,id);reload()}" :row="focus" :sample="preview?sampleDetail(focus):null" :initial="initial" @close="focus=null" @saved="after" @go="focus=null;emit('go','instances',$event)" @credit="focus=null;emit('credit',$event)"/>
</template>

<style scoped>
.newCustomer{max-height:70dvh;overflow:auto;padding:3px}
.newCustomer label{display:grid;min-width:0;gap:6px}
.newCustomer :is(input,textarea){min-width:0;width:100%;background:var(--surface);color:inherit;border:1px solid var(--stroke);border-radius:7px;padding:9px}
.customerFilters .ops-bar{margin:0}
.customerFilters :deep(.t-select__wrap){width:155px}
.customerStats,.clientBar,.tools,.clientForm label,.moreTools button,.clientName{display:flex;align-items:center}
.customerStats{flex-wrap:wrap;gap:8px 26px;color:var(--sub);font-size:13px;margin-top:16px}
.customerStats b{margin-left:5px;color:var(--ink);font-weight:600;font-variant-numeric:tabular-nums}
.clientBar{justify-content:space-between;flex-wrap:wrap;gap:14px;padding-bottom:16px;border-bottom:1px solid var(--edge);margin-bottom:16px}
.clientBar h1{font-size:18px;font-weight:650}.clientBar small{font-size:13px;font-weight:400;color:var(--sub);margin-left:8px}
.tools{flex-wrap:wrap;gap:9px}
.tools :deep(.t-button){min-height:34px;padding-inline:12px}
.tools .addUser{color:white;background:var(--mint-solid);border-color:var(--mint-solid)}
.tools .addUser:hover{background:var(--mint-hover)}
.clientForm,.moreTools{display:grid;gap:14px;color:var(--ink)}
.clientForm{max-height:68dvh;overflow:auto;padding:3px}
.clientForm label,.moreTools button{gap:9px;min-height:34px}
.clientForm input[readonly]{width:100%;border:1px solid var(--edge);background:var(--soft);color:var(--ink);padding:10px;border-radius:7px;min-width:0}
.clientForm .row{justify-content:space-between}.clientForm small{color:var(--sub)}
.columnOptions{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:4px 10px;padding-bottom:10px;border-bottom:1px solid var(--edge)}
.moreTools{gap:5px}.moreTools button{justify-content:flex-start;padding:11px 12px;border-radius:7px}.moreTools button:hover{background:var(--soft)}.warn{color:var(--td-error-color)}
.customers .tableWrap{isolation:isolate;border-radius:9px;max-height:68dvh;scrollbar-width:thin}
.customer-table{border-collapse:separate;border-spacing:0;font-size:14px;font-variant-numeric:tabular-nums}
.customer-table :is(td,th){padding:12px;text-align:center;max-width:230px}
.customer-table th{position:sticky;top:0;z-index:2;padding-block:13px;color:var(--ink);font-weight:600;font-size:14px}
.customer-table th+th:before{content:'';position:absolute;left:0;top:30%;height:40%;border-left:1px solid var(--edge)}
.customer-table td{background:var(--surface);height:56px}
.customer-table tr:hover td,.customer-table tr.picked td{background:color-mix(in srgb,var(--choice-accent) 6%,var(--surface))}
.customer-table .select{width:44px}
input[type=checkbox]{width:16px;height:16px;accent-color:var(--choice-accent);margin:0;vertical-align:middle;cursor:pointer}
.customer-table .actions{position:sticky;right:0;z-index:1;min-width:186px;box-shadow:-6px 0 12px -9px #132f5440}
.customer-table th.actions{z-index:3}
.actions button{display:inline-flex;align-items:center;justify-content:center;gap:4px;height:32px;padding:0 7px;border-radius:6px;color:var(--choice-accent);font-weight:500}
.actions button:hover,.countLink:hover{background:color-mix(in srgb,var(--choice-accent) 10%,transparent)}
.actions button :deep(svg){font-size:16px}
.customer-table .name,.customer-table .email{text-align:left}
.customer-table .number{max-width:148px;color:var(--sub)}
.customer-table th.number{color:var(--ink)}
.clientName{max-width:100%;gap:10px;text-align:left;justify-content:flex-start}
.clientName span:last-child{min-width:0}
.clientName b,.clientName small{display:block;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:160px;font-weight:550}
.clientName:hover b,.countLink{color:var(--choice-accent)}
.clientName small{display:none}
.initial{display:grid;place-items:center;flex:none;width:34px;height:34px;border-radius:50%;font-weight:600;font-size:15px}
.blue{color:#335fa6;background:#e4edff}.teal{color:#147663;background:#d9f4ed}.purple{color:#7558a8;background:#efe8ff}.amber{color:#946112;background:#fff0d6}.rose{color:#a44965;background:#fce5ed}
.state{display:inline-flex;align-items:center;border:1px solid color-mix(in srgb,currentColor 22%,transparent);background:color-mix(in srgb,currentColor 7%,transparent);font-size:12px;color:var(--td-success-color);line-height:20px;padding:1px 8px;border-radius:5px}
.state.legacy{color:var(--td-warning-color)}.state.off{color:var(--td-error-color)}
.dense td{height:46px;padding-block:6px}.dense .initial{width:28px;height:28px;font-size:13px}
.customers :deep(.paging .pageBar){justify-content:flex-end}
.customers :deep(.paging .pageCount){margin-right:8px}
.customers :deep(.pageSteps button[aria-current=page]){background:var(--mint-solid);color:white;border-color:var(--mint-solid)}
@media(max-width:760px){
.customerFilters .ops-bar{display:grid;grid-template-columns:1fr 1fr;gap:10px}
.customerFilters .ops-search{grid-column:1/-1}
.customerFilters :deep(.t-select__wrap){width:100%;min-width:0}
.customerStats{display:grid;grid-template-columns:1fr 1fr;gap:10px;font-size:12px}
.customerStats b{display:block;margin:3px 0 0;font-size:15px}
.clientBar{gap:12px;padding-bottom:12px;margin-bottom:4px}
.tools{display:grid;grid-template-columns:1fr 1fr;width:100%;gap:7px}
.tools :deep(.t-button){padding-inline:6px}
.customers .tableWrap{max-height:none}
.customer-table,.customer-table tbody{display:block}
.customer-table thead,.customer-table tr td:not(.select,.name,.actions),.customer-table .editClient{display:none}
.customer-table tr{display:grid;grid-template-columns:24px minmax(0,1fr) auto;align-items:center;border-bottom:1px solid var(--edge)}
.customer-table tr td{width:100%;min-width:0;max-width:none;padding:0;height:68px;display:flex;align-items:center;overflow:visible;border:none}
.customer-table .actions{position:static;min-width:0;box-shadow:none}
.actions button{padding:0 4px;min-height:38px;font-size:13px}
.clientName{gap:7px}.clientName small{display:block;font-size:12px;color:var(--sub);font-weight:400}
.clientName small,.clientName b{max-width:100%}
.initial{width:30px;height:30px;font-size:13px}
}
</style>
