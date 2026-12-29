<script setup>
import Pager from '../Pager.vue'
import { ref, watch } from 'vue'
import { api } from '../api'
import { time, historicStatus } from './model'
const props = defineProps({ preview: Boolean })
defineEmits(['open'])
const rows = ref([]), query = ref(''), error = ref(''), loading = ref(false)
const page = ref(1), total = ref(0), size = ref(25)
let version = 0
watch([query, page, size], ([value, p], prev, cancel) => {
  const turn = ++version
  if (props.preview) return
  if (prev?.length && prev[0] !== value && p !== 1) { page.value = 1; return }
  loading.value = true
  const timer = setTimeout(async () => {
    try {
      const result = await api('/admin/legacy/orders', { query: value.trim(), page: p, size:size.value })
      if (turn !== version) return
      total.value = result.total
      rows.value = result.rows
      error.value = ''
    } catch (e) {
      if (turn === version) { rows.value = []; total.value = 0; error.value = e.message }
    } finally { if (turn === version) loading.value = false }
  }, prev?.length && prev[0] !== value ? 240 : 0)
  cancel(() => clearTimeout(timer))
}, { immediate:true })
</script>
<template>
  <article class="panel archive">
    <div class="sectionHead"><h2>{{preview?'历史订单':'魔方财务'}} <small>原站存档 · 只读</small></h2><span>共 {{ total }} 笔</span></div>
    <p class="quiet">原站订单不计入本站营收，不会再次扣款或开通。</p>
    <t-input v-model="query" clearable :maxlength="254" placeholder="查订单号、客户编号、昵称或邮箱" :disabled="preview">
      <template #prefix-icon><Glyph n="Search"/></template>
    </t-input>
    <Pager v-model:page="page" v-model:size="size" :total="total" :sizes="[10,25,50,100]" :disabled="loading">
      <div role="list" :aria-busy="loading">
        <div v-for="r in rows" :key="r.source+'-'+r.id" class="entry" role="listitem">
          <div><b>{{ r.orderNo || '原订单 #' + r.id }}</b><small>{{ r.created ? time(r.created) : '时间未记录' }}</small></div>
          <div class="client"><button v-if="r.name != null" class="link" @click="$emit('open',r.clientId)">{{ r.name || '原用户' }} · #{{ r.clientId }}</button><span v-else>未关联 · #{{ r.clientId }}</span><small>{{ r.source }}</small></div>
          <div class="amount"><b>¥{{ (r.amount / 100).toFixed(2) }}</b><small>{{ historicStatus(r.status) }}</small></div>
        </div>
      </div>
      <p v-if="!rows.length" class="quiet">{{ preview ? '历史资料仅对正式管理员开放' : loading ? '正在查询…' : error || '无匹配订单' }}</p>
    </Pager>
  </article>
</template>
<style scoped>
.archive p { margin: 8px 0 14px; }
.entry { display:grid; grid-template-columns: minmax(0,1.3fr) minmax(0,1fr) 100px; gap:12px; align-items:center; padding:11px 0; border-bottom:1px solid var(--td-component-stroke); overflow-wrap:anywhere; }
.entry .link { text-align:left; max-width:100%; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; display:block; }
.entry small, .archive h2 small { color:var(--td-text-color-secondary); font-size:12px; font-weight:400; }
.entry small { display:block; margin-top:3px; }
.amount { text-align:right; font-variant-numeric:tabular-nums; }
.steps { display:flex; align-items:center; justify-content:center; gap:12px; padding-top:14px; }
@media(max-width:600px) {
  .entry { grid-template-columns:minmax(0,1fr) auto; gap:2px 6px; }
  .client { grid-column:1; }
  .client small { display:none; }
  .amount { grid-area:1/2/3/3; }
}
</style>
