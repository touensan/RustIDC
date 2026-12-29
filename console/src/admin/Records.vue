<script setup>
import {siteName} from '../brand.js'

import InstanceStatus from '../InstanceStatus.vue'
import HostSummary from '../HostSummary.vue'
const cards=ref(false)
import Pager from '../Pager.vue'
import { computed, ref, watch } from 'vue'
import { cells, columns, offerState, jobState, options } from './model'

const props = defineProps({
  section: String, rows: Array, users: Map, imported: Set, initial: String, busy: Boolean, preview: Boolean,
})
const selected = defineModel({ type: Array, default: () => [] })
const query = ref(props.initial || '')
const filter = ref('')
const type = ref(''), source = ref('')
const classes = computed(()=> options([...new Set(props.rows.map(o=>o.category).filter(Boolean))]))
const group = ref('')
const catalog = computed(() => props.section === 'catalog')
const groups = computed(() => options([...new Set(props.rows.map(r => r.group).filter(Boolean))]))
const page = ref(1)
const size = ref(10)
const sort = ref(-1), descending = ref(false)
const display = row => cells(props.section, row, props.users.get(row.userId)?.email, props.imported)
const collator = new Intl.Collator('zh-CN', { numeric: true })
const selectable = computed(() => (catalog.value || props.section==='offers') && !props.preview)
function changeSort(index) {
  if (sort.value === index && descending.value) { sort.value = -1; descending.value = false; return }
  descending.value = sort.value === index
  sort.value = index
}
function reset() {
  type.value = source.value = group.value = filter.value = query.value = ''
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
      <t-select v-if="section==='offers'" v-model="source" clearable :options="[{label:'雨云',value:'rainyun'},{label:'魔方财务',value:'primary'}]" placeholder="全部供应商" aria-label="供应商"/>
      <t-select v-if="classes.length" v-model="type" filterable clearable :options="classes" placeholder="商品分类" aria-label="商品分类"/>
      <t-select v-if="catalog||section==='offers'" v-model="group" filterable clearable :options="groups" placeholder="全部分组" aria-label="商品分组" />
      <t-select v-model="filter" clearable :filterable="!catalog" :options="choices" :placeholder="catalog?'对接状态':section==='offers'?'上架状态':'全部分类'" aria-label="分类筛选" :style="catalog ? {} : {width:'136px'}" />
      <button v-if="filter || type || source || group || query || sort >= 0" class="link" @click="reset">重置</button>
      <span v-if="!catalog" class="quiet">共 {{ results.length }} 条</span>
      <div class="grow"></div>
      <div v-if="section==='instances'" class="hostView" role="group" aria-label="实例视图">
        <button type="button" :aria-pressed="!cards" @click="cards=false">表格</button>
        <button type="button" :aria-pressed="cards" @click="cards=true">卡片</button>
      </div>
      <slot name="tools" />
      <t-button v-if="!catalog" theme="default" variant="outline" :disabled="!results.length" @click="exportCsv">
        <template #icon><Glyph n="Download" /></template>导出 CSV
      </t-button>
    </div>
    <Pager v-model:page="page" v-model:size="size" :total="results.length">
      <div v-if="section==='instances'&&cards&&visible.length" class="hostCards">
        <section v-for="r in visible" :key="r.id">
          <header><strong>{{r.name}}</strong><InstanceStatus :row="r"/></header>
          <div class="quiet">{{r.id}} · {{r.region}}</div>
          <HostSummary :host="r" :owner="users.get(r.userId)?.email||r.userId"/>
          <div>{{r.spec}}</div>
          <div class="ops-actions"><slot name="action" :row="r"/></div>
        </section>
      </div>
      <div v-else-if="visible.length" class="tableWrap">
        <table class="ops-table">
          <thead><tr>
            <th v-if="selectable">
              <t-checkbox :checked="!!count && count === available.length" :indeterminate="!!count && count < available.length"
                :disabled="busy || !available.length" @change="toggle(available, $event)">本页</t-checkbox>
            </th>
            <th v-for="(title,i) in columns[section]" :key="title" :aria-sort="sort !== i ? 'none' : descending ? 'descending' : 'ascending'">
              <button class="ops-sort" @click="changeSort(i)">{{ title }}<i aria-hidden="true">{{ sort !== i ? '↕' : descending ? '↓' : '↑' }}</i></button>
            </th>
            <th v-if="$slots.action">操作</th>
          </tr></thead>
          <tbody>
            <tr v-for="r in visible" :key="r.id ?? r.pid ?? r.orderId">
              <td v-if="selectable" data-label="选择">
                <t-checkbox :checked="selected.includes(r.pid)" :disabled="busy"
                  :aria-label="'选择 ' + r.name" @change="toggle([r.pid], $event)" />
              </td>
              <td v-for="(v, i) in display(r)" :key="i" :data-label="columns[section][i]">
                <InstanceStatus v-if="section==='instances'&&i===4" :row="r"/>
                <div v-else-if="Array.isArray(v)">{{ v[0] || '—' }}<small>{{ v[1] || '—' }}</small></div>
                <span v-else :class="{ 'ops-warn': ['需同步', '待核对', '核对中', '部分交付'].includes(v), 'ops-good': ['已上架', '已支付', '已对接','运行中','已激活'].includes(v) }">{{ v ?? '—' }}</span>
              </td>
              <td v-if="$slots.action" data-label="操作"><div class="ops-actions"><slot name="action" :row="r" /></div></td>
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
</template>

<style scoped>
.hostView{display:inline-flex;background:var(--soft);border:1px solid var(--stroke);border-radius:8px;padding:3px}
.hostView button{padding:4px 14px;border-radius:5px;color:var(--sub)}
.hostView button[aria-pressed=true]{background:var(--surface);color:var(--ink);box-shadow:0 1px 3px #0002;font-weight:600}
.hostCards{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,320px),1fr));gap:16px}
.hostCards section{border:1px solid var(--stroke);border-radius:10px;display:flex;flex-direction:column;gap:10px;padding:16px;min-width:0;overflow-wrap:anywhere}
.hostCards header{display:flex;justify-content:space-between;gap:10px;flex-wrap:wrap}
.hostCards strong{font-size:16px}
.hostCards .ops-actions{margin-top:auto;border-top:1px solid var(--stroke);padding-top:12px;gap:20px;justify-content:flex-start}
</style>
