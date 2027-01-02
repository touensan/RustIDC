<script setup>
import {siteName as defaultSiteName} from '../brand.js'
import { localizedMatch } from "../i18n"
import ChoiceMenu from '../ChoiceMenu.vue'
import LossWarning from './LossWarning.vue'
import { copy } from '../cloud'
import Pager from '../Pager.vue'
import { useView } from '../viewMode'
import { computed, ref, watch } from 'vue'
import { cells, columns, offerState, options, money, rule, pricingUnits } from './model'
import { unique } from '../selection'

const props = defineProps({
  post:Function, canPrice:Boolean, section:String, rows:Array, vendor:String, imported:Set, initial:String, busy:Boolean, preview:Boolean,
})
const selected = defineModel({ type:Array, default:()=>[] })
const catalog = computed(()=>props.section==='catalog')
const view = useView('card')
const query = ref(props.initial || '')
const source = ref(''), type = ref(''), group = ref(''), filter = ref(''), trial = ref(''), stocked = ref('')
const hasTrial=computed(()=>catalog.value&&props.rows.some(r=>typeof r.trial==='boolean'))
const classes = computed(()=>options(unique(props.rows.map(r=>r.category))))
const groups = computed(()=>options(unique(props.rows.map(r=>r.group))))
const state = r => catalog.value ? (props.imported.has(r.pid) ? '已对接' : '未对接') : offerState(r)
const choices = computed(()=>options(catalog.value ? ['已对接','未对接'] : unique(props.rows.map(state))))
const vendors=computed(()=>[
  {label:props.preview?'示例服务商 A':'雨云',value:'rainyun'},
  {label:props.preview?'示例服务商 B':'魔方财务',value:'primary'},
])
function display(r){
  const values=cells(props.section,r,null,props.imported)
  if(props.preview && !catalog.value)values[0][1]=r.pid+' · v'+r.version
  return values
}
const page = ref(1), size = ref(10), sort = ref(-1), descending = ref(false)
const filtered = computed(()=>!!(query.value || source.value || type.value || group.value || filter.value || trial.value || stocked.value || sort.value>=0))
const collator = new Intl.Collator('zh-CN', {numeric:true})
function reset(){
  query.value = source.value = type.value = group.value = filter.value = trial.value = stocked.value = ''
  sort.value = -1
  descending.value = false
}
function field(row){
  const cell=display(row)[sort.value]
  return Array.isArray(cell) ? cell[0] : typeof cell==='string' && cell.startsWith('¥') ? Number(cell.slice(1)) : cell
}
const results = computed(()=>{
  const keyword = query.value.trim().toLowerCase()
  const rows = props.rows.filter(r=>{
    if(source.value && (r.supplier||'primary')!==source.value) return false
    if(type.value && r.category!==type.value || group.value && r.group!==group.value) return false
    if(filter.value && state(r)!==filter.value) return false
    if(trial.value && !!r.trial!==(trial.value==='支持试用')) return false
    if(stocked.value && (r.stock!==0)!==(stocked.value==='有货')) return false
    if(!catalog.value && props.initial && query.value===props.initial) return r.pid===props.initial
    return !keyword || [...Object.values(r), ...display(r).flat()].some(v=>
      ['string','number'].includes(typeof v) && localizedMatch(String(v),keyword))
  })
  if (sort.value < 0) return rows
  const dir = descending.value ? -1 : 1
  return rows.map(row => ({row, value: field(row)})).sort((a,b) => dir * (
    typeof a.value === 'number' && typeof b.value === 'number' ? a.value - b.value :
    collator.compare(String(a.value ?? ''), String(b.value ?? ''))
  )).map(item => item.row)
})
function exportCsv() {
  const csvField = value => {
    let v = String(value ?? '')
    if (/^\s*[=+@-]|^[\t\r\n]/.test(v)) v = "'" + v
    return '"' + v.replaceAll('"', '""') + '"'
  }
  const lines = [columns[props.section], ...results.value.map(display)]
    .map(row => row.map(v => csvField(Array.isArray(v) ? v.join(' / ') : v)).join(','))
  const url = URL.createObjectURL(new Blob(['\ufeff', lines.join('\r\n')], {type:'text/csv;charset=utf-8'}))
  const a = document.createElement('a')
  a.href = url
  a.download = (props.preview ? '体验-' : defaultSiteName + '-') + props.section + '-' + Date.now() + '.csv'
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 10000)
}
const visible = computed(() => results.value.slice((page.value - 1) * size.value, page.value * size.value))
const rowKey = row => catalog.value ? row.pid : row.id
const available = computed(() => visible.value.map(rowKey))
const matched = computed(()=>results.value.map(rowKey))
const allPicked = computed(()=>{const s=new Set(selected.value);return !!matched.value.length&&matched.value.every(x=>s.has(x))})
const count = computed(() => available.value.filter(pid => selected.value.includes(pid)).length)
function toggle(ids, value) {
  const set = new Set(ids)
  selected.value = value ? [...new Set([...selected.value, ...ids])] : selected.value.filter(pid => !set.has(pid))
}
watch([query, type, source, filter, group, trial, stocked, size, sort, descending], () => page.value = 1)
watch(results, rows => page.value = Math.min(page.value, Math.ceil(rows.length / size.value) || 1))
const icon = r => ({rgs:'Gamepad',ros:'HardDiskStorage',ssl:'Certificate',domain:'Earth',ai:'App',rca:'Layers'})[r.family] || 'Server'
const emit=defineEmits(['priced'])
const copyLink = row => copy(location.origin+'/console/#/create/rcs/buy/'+encodeURIComponent(row.id))
const batch=ref(null), impact=ref(null), warning=ref(null), saving=ref(false), priceError=ref('')
const fields=[['新购','mode','value'],['续费','renewMode','renewValue']]
const priceModes=[
  {id:'markup',label:'比例加价'}, {id:'add',label:'固定加价'},
  {id:'fixed',label:'固定售价'}, {id:'retail',label:'跟随标准价'},
]
function openBatch(){
  batch.value={offerIds:[...selected.value],mode:'markup',value:'',renewMode:'markup',renewValue:''}
  impact.value=warning.value=null
  priceError.value=''
}
function changeMode(mode,value,id){
  if(batch.value[mode]===id)return
  batch.value[mode]=id
  batch.value[value]=id==='retail'?'0':''
}
async function priceBatch(dryRun,lossConsent){
  if(saving.value||props.busy||!props.canPrice||props.preview||!batch.value||(!dryRun&&!impact.value))return
  const body={...batch.value,dryRun,lossConsent}
  priceError.value=''
  for(const [label,key,field] of fields){
    const mode=body[key], units=pricingUnits(body[field],mode)
    if(units===null || Math.abs(units)>1000000000 || (mode==='fixed' && !units) ||
      (mode==='markup' && (units < -9999 || units > 1000000))){
      priceError.value=label+(mode==='markup'?'加价比例须在 -99.99% 至 10000% 之间':'金额无效，请填写有效金额，最多两位小数')
      return
    }
    body[field]=units
  }
  saving.value=true
  try{
    const result=await props.post('/admin/offers/batch-price',body)
    if(dryRun){
      if(result.preview?.length!==body.offerIds.length)throw Error('预演结果不完整，请刷新后重新选择商品')
      impact.value=result
      return
    }
    batch.value=impact.value=warning.value=null
    selected.value=[]
    emit('priced')
  }catch(e){
    if(!dryRun && e.status===409 && e.code==='LOSS_RISK_CONFIRM_REQUIRED' && e.details?.snapshotHash){
      warning.value=e.details
    }else{
      warning.value=impact.value=null
      priceError.value=e.message
    }
  }finally{saving.value=false}
}
</script>
<template>
  <div :class="catalog?'catalog-list':'offers-list'">
    <article class="panel product-tools">
      <div class="sectionHead">
        <h2>{{catalog?'上游商品':'本地商品'}} <small>共 {{results.length}} 项</small></h2>
        <div class="productHeadTools">
          <t-button theme="default" variant="outline" :disabled="!results.length" @click="exportCsv">
            <template #icon><Glyph n="Download"/></template>{{catalog?'导出表格':'导出 CSV'}}
          </t-button>
          <ViewSwitch v-model="view"/>
        </div>
      </div>
      <div class="product-filters">
        <t-input class="ops-search" v-model="query" clearable :placeholder="catalog?'搜索商品名称或编号':'搜索名称、编号或关键词'" aria-label="搜索记录">
          <template #prefix-icon><Glyph n="Search"/></template>
        </t-input>
        <t-select v-if="!catalog" v-model="source" clearable :options="vendors" placeholder="全部供应商" aria-label="供应商"/>
        <t-select v-if="classes.length" v-model="type" filterable clearable :options="classes" placeholder="商品分类" aria-label="商品分类"/>
        <t-select v-model="group" filterable clearable :options="groups" placeholder="全部分组" aria-label="商品分组"/>
        <t-select v-model="filter" clearable :options="choices" :placeholder="catalog?'对接状态':'上架状态'" aria-label="分类筛选"/>
        <t-select v-if="hasTrial" v-model="trial" clearable :options="options(['支持试用','不支持试用'])" placeholder="是否支持试用" aria-label="试用筛选"/>
        <t-select v-if="catalog" v-model="stocked" clearable :options="options(['有货','缺货'])" placeholder="库存" aria-label="库存筛选"/>
        <div class="product-sort">
          <t-select v-model="sort" :options="[{value:-1,label:'默认排序'},...columns[section].map((label,value)=>({label,value}))]" aria-label="排序字段"/>
          <t-button v-if="sort>=0" theme="default" variant="outline" :aria-label="descending?'降序':'升序'" @click="descending=!descending">{{descending?'↓':'↑'}}</t-button>
        </div>
      </div>
      <div class="ops-actions product-batch">
        <t-checkbox v-if="!preview" :checked="!!count && count===available.length" :indeterminate="!!count && count<available.length"
          :disabled="busy || !available.length" @change="toggle(available,$event)">全选本页</t-checkbox>
        <button v-if="!preview && results.length>available.length" class="link" :disabled="busy" @click="toggle(matched,!allPicked)">{{allPicked?'取消全选':'全选全部 '+results.length+' 项'}}</button>
        <button class="link" v-if="filtered" @click="reset">重置</button>
        <div class="grow"></div>
        <t-button v-if="!catalog && !preview && canPrice" :disabled="busy || !selected.length || selected.length>200" @click="openBatch">批量调价</t-button>
        <slot name="tools"/>
      </div>
      <p v-if="!catalog && canPrice && selected.length>200" class="ops-warn">批量调价每次最多 200 项。</p>
    </article>
    <Pager v-model:page="page" v-model:size="size" :total="results.length">
      <div v-if="visible.length&&view==='list'" class="panel tableWrap productRows" data-view="list">
        <table class="rows">
          <thead><tr><th v-if="!preview" class="cellPick"></th><th>商品</th><th>规格</th><th>库存</th><th>参考价</th><th v-if="!catalog">定价</th><th>状态</th><th>操作</th></tr></thead>
          <tbody><tr v-for="r in visible" :key="rowKey(r)" :data-pid="r.pid">
            <td v-if="!preview" class="cellPick"><t-checkbox :checked="selected.includes(rowKey(r))" :disabled="busy" :aria-label="'选择 '+r.name" @change="toggle([rowKey(r)],$event)"/></td>
            <td class="cellTitle">{{r.name}}<small>{{r.pid}}<template v-if="!catalog && r.version!=null"> · v{{r.version}}</template><template v-if="r.trial"> · 支持试用</template></small>
              <small v-if="!catalog && r.visibility==='unlisted'"><button class="link" @click="copyLink(r)">复制直购链接</button></small></td>
            <td>{{r.spec||r.category||'云服务器'}}<small v-if="r.group || r.region">{{unique([r.group,r.region]).join(' · ')}}</small></td>
            <td><span :class="{'ops-warn':r.stock===0}">{{r.stock==null?'以上游为准':r.stock}}</span></td>
            <td>{{r.metered?'仅展示':money(r.guide??r.cost)}}</td>
            <td v-if="!catalog"><template v-if="!r.metered">{{rule(r.mode,r.value)}}<small v-if="r.supplier!=='rainyun'">续费 {{rule(r.renewMode,r.renewValue)}}</small></template><span v-else>—</span></td>
            <td><span class="mark" :class="{good:['已上架','已对接'].includes(state(r)),bad:!catalog&&(r.stale||r.unavailable)}">{{state(r)}}</span></td>
            <td class="cellActs"><slot name="action" :row="r"/></td>
          </tr></tbody>
        </table>
      </div>
      <div v-else-if="visible.length" class="product-grid">
        <article v-for="r in visible" :key="rowKey(r)" class="panel product-card" :class="{chosen:selected.includes(rowKey(r))}" :data-pid="r.pid">
          <div class="product-head">
            <t-checkbox v-if="!preview" :checked="selected.includes(rowKey(r))" :disabled="busy" :aria-label="'选择 '+r.name" @change="toggle([rowKey(r)],$event)"/>
            <Glyph v-else :n="icon(r)"/>
            <h3>{{r.name}}</h3>
            <span class="product-state" :class="{'ops-good':['已上架','已对接'].includes(state(r)),'ops-warn':!catalog&&(r.stale||r.unavailable)}">{{state(r)}}</span>
          </div>
          <div class="product-id">{{catalog?vendor:vendors[r.supplier==='rainyun'?0:1].label}} · {{r.pid}}<template v-if="!catalog && r.version!=null"> · v{{r.version}}</template></div>
          <div v-if="!catalog && r.visibility==='unlisted'" class="product-meta directLink">
            <span>仅直链</span><button class="link" @click="copyLink(r)">复制直购链接</button>
          </div>
          <div class="product-spec">
            <b><Glyph :n="icon(r)"/> {{r.category||'云服务器'}}</b>
            <span v-if="r.trial" class="trialTag">支持试用</span>
            <span v-if="r.group || r.region">{{unique([r.group,r.region]).join(' · ')}}</span>
            <div v-if="r.spec">{{r.spec}}</div>
          </div>
          <div class="product-meta">
            <span :class="{'ops-warn':r.stock===0}">{{r.stock==null?'库存以上游为准':'库存 '+r.stock}}</span>
            <span v-if="r.metered">仅展示</span>
            <span v-else-if="Number.isSafeInteger(r.guide??r.cost)">{{!catalog&&r.supplier!=='rainyun'?'参考成本':'目录参考价'}} <strong>{{money(r.guide??r.cost)}}</strong></span>
          </div>
          <div class="product-foot">
            <div v-if="!catalog && !r.metered" class="product-rules">
              <div>新购　{{rule(r.mode,r.value)}}</div>
              <div v-if="r.supplier!=='rainyun'">续费　{{rule(r.renewMode,r.renewValue)}}</div>
            </div>
            <slot name="action" :row="r"/>
          </div>
        </article>
      </div>
      <div v-else class="empty"><Glyph n="Folder"/>{{filtered?'没有匹配的记录':'暂无记录'}}
        <button v-if="filtered" class="link" @click="reset">清除筛选</button>
      </div>
    </Pager>
    <t-dialog v-if="batch && !warning" visible header="批量调价" placement="center" width="min(720px,94vw)"
      :footer="false" :close-on-overlay-click="false" :close-btn="!saving" :close-on-esc-keydown="!saving" @close="!saving && (batch=null)">
      <div class="batchBody">
        <b>已选 {{batch.offerIds.length}} 款商品</b>
        <template v-if="!impact">
          <div v-for="[label,key,field] in fields" :key="key" class="batchRate">
            <div>{{label}}定价
              <ChoiceMenu :model-value="batch[key]" :label="label+'定价'" :choices="priceModes" :disabled="saving" @update:model-value="changeMode(key,field,$event)">
                <template #default="{item}">{{item.label}}</template>
              </ChoiceMenu>
            </div>
            <label v-if="batch[key]!=='retail'">{{batch[key]==='markup'?'加价比例（%）':batch[key]==='fixed'?'售价（元）':'加价（元）'}}
              <t-input v-model="batch[field]" :disabled="saving" placeholder="最多两位小数"/>
            </label>
            <span v-else>仅适用于雨云商品</span>
          </div>
        </template>
        <template v-else>
          <div>新购 {{rule(batch.mode,pricingUnits(batch.value,batch.mode))}} · 续费 {{rule(batch.renewMode,pricingUnits(batch.renewValue,batch.renewMode))}}</div>
          <div class="impactList" tabindex="0">
            <table aria-label="新购价格预演">
              <thead><tr><th>商品</th><th>原价</th><th>调后价</th><th>成本</th><th>毛利</th></tr></thead>
              <tbody><tr v-for="row in impact.preview" :key="row.offerId">
                <td>{{row.name || row.offerId}}</td><td>{{money(row.oldPriceFen)}}</td><td>{{money(row.newPriceFen)}}</td>
                <td>{{money(row.costFen)}}</td><td :class="{priceRisk:row.marginFen<0}">{{money(row.marginFen)}}</td>
              </tr></tbody>
            </table>
          </div>
          <div v-if="impact.lossEvaluation?.hasLossRisk" class="priceRisk">{{impact.lossEvaluation.summary}}，应用时需手动确认。</div>
        </template>
        <div v-if="priceError" role="alert" class="priceRisk">{{priceError}}</div>
        <div class="batchActions">
          <t-button theme="default" variant="outline" :disabled="saving" @click="impact ? impact=null : batch=null">{{impact?'返回修改':'取消'}}</t-button>
          <t-button :loading="saving" :disabled="busy" @click="priceBatch(!impact)">{{impact?'应用批量调价':'预演价格影响'}}</t-button>
        </div>
      </div>
    </t-dialog>
    <LossWarning :visible="!!warning" :evaluation="warning" :loading="saving" @close="warning=null" @confirm="priceBatch(false,$event)"/>
  </div>
</template>
<style scoped>
.product-spec .trialTag{margin-right:8px;padding:1px 7px;border-radius:5px;font-size:12px;color:var(--mint-solid);background:color-mix(in srgb,var(--mint-solid) 11%,var(--surface))}
:root[theme-mode="dark"] .trialTag{color:var(--mint-link)}
.directLink.product-meta{margin-top:0}
.directLink span{background:var(--soft);color:var(--sub);padding:3px 8px;border-radius:6px}
.batchBody{display:grid;grid-template-columns:minmax(0,1fr);gap:14px;color:var(--ink);overflow-wrap:anywhere}
.batchRate{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));align-items:end;gap:12px;line-height:2}
.batchRate span{color:var(--sub)}
.batchBody,.product-batch{--td-brand-color:var(--mint-solid);--action-text:white;--td-brand-color-hover:var(--mint-hover);--td-brand-color-active:var(--mint-active)}
:root[theme-mode="dark"] :is(.batchBody,.product-batch){--td-brand-color:var(--mint);--action-text:var(--surface);--td-brand-color-hover:var(--mint-link);--td-brand-color-active:var(--mint)}
.batchActions{display:flex;flex-wrap:wrap;justify-content:flex-end;gap:8px}
.impactList{max-height:42dvh;overflow:auto;border:1px solid var(--edge);border-radius:8px}
.impactList table{width:100%;table-layout:fixed;border-collapse:collapse;font-variant-numeric:tabular-nums}
.impactList :is(th,td){padding:8px;text-align:right;white-space:normal;overflow-wrap:anywhere}
.impactList :is(th,td):first-child{width:30%;text-align:left}
.impactList th{position:sticky;top:0;z-index:2;background:var(--soft);color:var(--sub)}
.impactList tr+tr{border-top:1px solid var(--edge)}
.priceRisk{color:#d54941}
:root[theme-mode="dark"] .priceRisk{color:#f87171}
@media(max-width:540px){
  .batchRate{grid-template-columns:minmax(0,1fr);gap:4px}
  .impactList table{font-size:12px}
  .impactList :is(th,td){padding:6px 2px}
  .impactList :is(th,td):first-child{width:22%}
}
.catalog-list,.offers-list{margin-top:var(--g);min-width:0}
.product-tools small,.product-id{font-size:12px;font-weight:400;color:var(--mute)}
.product-tools small{margin-left:5px;white-space:nowrap}
.productHeadTools{display:flex;align-items:center;flex-wrap:wrap;gap:10px}
.productRows{margin-top:var(--g);padding:6px 10px}
.productRows :deep(.cellActs .t-button:not(.t-is-disabled)){min-height:32px;background:var(--surface);color:var(--ink);border:1px solid var(--stroke)}
.productRows :deep(.cellActs .t-button:not(.t-is-disabled):hover){border-color:currentColor}
.product-filters{display:grid;grid-template-columns:repeat(auto-fit,minmax(144px,1fr));gap:9px}
.product-filters .ops-search{grid-column:span 2}
.product-sort{display:flex;gap:4px}
.product-filters :deep(.t-select__wrap),.product-filters>*{min-width:0;width:100%}
.product-batch{margin-top:12px;gap:10px}
.product-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(345px,100%),1fr));gap:var(--g);margin-top:var(--g)}
.product-grid .product-card{margin:0;display:flex;flex-direction:column;overflow-wrap:anywhere;gap:10px;font-variant-numeric:tabular-nums}
.product-card.chosen{border-color:var(--accent);box-shadow:inset 0 0 0 .5px var(--accent)}
.product-head,.product-meta,.product-foot{display:flex;align-items:center;gap:8px}
.product-head h3{margin:0;font-size:16px;line-height:1.45;min-width:0}
.product-head :deep(.t-checkbox){flex:none;padding:0;min-height:26px}
.product-state{margin-left:auto;white-space:nowrap;font-size:12px;padding:2px 9px;border-radius:20px;background:color-mix(in srgb,currentColor 8%,var(--surface))}
.product-id{margin-top:-7px}
.product-spec{padding:10px 12px;border-radius:8px;background:var(--soft);color:var(--sub);line-height:1.7}
.product-spec b{display:inline-flex;align-items:center;gap:6px;color:var(--ink);margin-right:10px}
.product-spec div{margin-top:4px}
.product-meta,.product-foot{flex-wrap:wrap;justify-content:space-between;color:var(--sub);font-size:12px}
.product-meta{margin-top:auto}
.product-meta strong{font-size:17px;color:var(--ink);margin-left:4px}
.product-foot{padding-top:10px;border-top:1px solid var(--edge);justify-content:flex-end}
.product-rules{margin-right:auto;line-height:1.7}
.product-foot :deep(.t-button){min-height:36px;min-width:112px}
.catalog-list .product-foot{border:0;padding:0}
.catalog-list .product-foot :deep(.t-button){width:100%}
@media(max-width:680px){
  .product-filters{grid-template-columns:repeat(2,minmax(0,1fr));gap:8px}
  .product-sort:nth-child(even){grid-column:1/-1}
  .product-filters :deep(.t-input),.product-tools :deep(.t-button),.product-batch :deep(.link){min-height:36px}
  .product-batch{gap:8px}
  .product-batch :deep(.grow){display:none}
  .product-batch :deep(.t-button){flex:1 1 auto;margin:0;padding-inline:10px;white-space:nowrap}
  .product-tools .sectionHead{flex-wrap:wrap;gap:6px}
  .product-foot :deep(.t-button){min-height:40px}
}
@media(max-width:360px){.product-foot :deep(.t-button){width:100%}}
</style>
