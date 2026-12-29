<script setup>
import {siteName} from '../brand.js'

import { localizedMatch } from "../i18n"
import Pager from '../Pager.vue'
import { computed, ref, watch } from 'vue'
import { cells, columns, offerState, options, money, rule } from './model'
import { unique } from '../selection'

const props = defineProps({
  section:String, rows:Array, vendor:String, imported:Set, initial:String, busy:Boolean, preview:Boolean,
})
const selected = defineModel({ type:Array, default:()=>[] })
const catalog = computed(()=>props.section==='catalog')
const query = ref(props.initial || '')
const source = ref(''), type = ref(''), group = ref(''), filter = ref('')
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
const filtered = computed(()=>!!(query.value || source.value || type.value || group.value || filter.value || sort.value>=0))
const collator = new Intl.Collator('zh-CN', {numeric:true})
function reset(){
  query.value = source.value = type.value = group.value = filter.value = ''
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
  a.download = (props.preview ? '体验-' : siteName + '-') + props.section + '-' + Date.now() + '.csv'
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 10000)
}
const visible = computed(() => results.value.slice((page.value - 1) * size.value, page.value * size.value))
const available = computed(() => visible.value.map(row => row.pid))
const count = computed(() => available.value.filter(pid => selected.value.includes(pid)).length)
function toggle(ids, value) {
  selected.value = value ? [...new Set([...selected.value, ...ids])] : selected.value.filter(pid => !ids.includes(pid))
}
watch([query, type, source, filter, group, size, sort, descending], () => page.value = 1)
watch(results, rows => page.value = Math.min(page.value, Math.ceil(rows.length / size.value) || 1))
const icon = r => ({rgs:'Gamepad',ros:'HardDiskStorage',ssl:'Certificate',domain:'Earth',ai:'App',rca:'Layers'})[r.family] || 'Server'
</script>
<template>
  <div :class="catalog?'catalog-list':'offers-list'">
    <article class="panel product-tools">
      <div class="sectionHead">
        <h2>{{catalog?'上游商品':'本地商品'}} <small>共 {{results.length}} 项</small></h2>
        <t-button theme="default" variant="outline" :disabled="!results.length" @click="exportCsv">
          <template #icon><Glyph n="Download"/></template>{{catalog?'导出表格':'导出 CSV'}}
        </t-button>
      </div>
      <div class="product-filters">
        <t-input class="ops-search" v-model="query" clearable :placeholder="catalog?'搜索商品名称或编号':'搜索名称、编号或关键词'" aria-label="搜索记录">
          <template #prefix-icon><Glyph n="Search"/></template>
        </t-input>
        <t-select v-if="!catalog" v-model="source" clearable :options="vendors" placeholder="全部供应商" aria-label="供应商"/>
        <t-select v-if="classes.length" v-model="type" filterable clearable :options="classes" placeholder="商品分类" aria-label="商品分类"/>
        <t-select v-model="group" filterable clearable :options="groups" placeholder="全部分组" aria-label="商品分组"/>
        <t-select v-model="filter" clearable :options="choices" :placeholder="catalog?'对接状态':'上架状态'" aria-label="分类筛选"/>
        <div class="product-sort">
          <t-select v-model="sort" :options="[{value:-1,label:'默认排序'},...columns[section].map((label,value)=>({label,value}))]" aria-label="排序字段"/>
          <t-button v-if="sort>=0" theme="default" variant="outline" :aria-label="descending?'降序':'升序'" @click="descending=!descending">{{descending?'↓':'↑'}}</t-button>
        </div>
      </div>
      <div class="ops-actions product-batch">
        <t-checkbox v-if="!preview" :checked="!!count && count===available.length" :indeterminate="!!count && count<available.length"
          :disabled="busy || !available.length" @change="toggle(available,$event)">全选本页</t-checkbox>
        <button class="link" v-if="filtered" @click="reset">重置</button>
        <div class="grow"></div>
        <slot name="tools"/>
      </div>
      <p v-if="selected.length>200" class="ops-warn">每次最多处理 200 项，请减少所选商品。</p>
    </article>
    <Pager v-model:page="page" v-model:size="size" :total="results.length">
      <div v-if="visible.length" class="product-grid">
        <article v-for="r in visible" :key="r.pid" class="panel product-card" :class="{chosen:selected.includes(r.pid)}" :data-pid="r.pid">
          <div class="product-head">
            <t-checkbox v-if="!preview" :checked="selected.includes(r.pid)" :disabled="busy" :aria-label="'选择 '+r.name" @change="toggle([r.pid],$event)"/>
            <Glyph v-else :n="icon(r)"/>
            <h3>{{r.name}}</h3>
            <span class="product-state" :class="{'ops-good':['已上架','已对接'].includes(state(r)),'ops-warn':!catalog&&(r.stale||r.unavailable)}">{{state(r)}}</span>
          </div>
          <div class="product-id">{{catalog?vendor:vendors[r.supplier==='rainyun'?0:1].label}} · {{r.pid}}<template v-if="!catalog && r.version!=null"> · v{{r.version}}</template></div>
          <div class="product-spec">
            <b><Glyph :n="icon(r)"/> {{r.category||'云服务器'}}</b>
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
  </div>
</template>
<style scoped>
.catalog-list,.offers-list{margin-top:var(--g);min-width:0}
.product-tools small,.product-id{font-size:12px;font-weight:400;color:var(--mute)}
.product-tools small{margin-left:5px;white-space:nowrap}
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
  .product-filters :deep(.t-input),.product-tools :deep(.t-button),.product-batch :deep(.link){min-height:36px}
  .product-batch{gap:8px}
  .product-batch :deep(.grow){display:none}
  .product-batch :deep(.t-button){flex:1;padding-inline:8px}
  .product-tools .sectionHead{flex-wrap:wrap;gap:6px}
  .product-foot :deep(.t-button){min-height:40px}
}
@media(max-width:360px){.product-foot :deep(.t-button){width:100%}}
</style>
