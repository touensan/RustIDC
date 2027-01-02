<script setup>
import Pager from '../Pager.vue'
import {useView} from '../viewMode'
import { ref, watch } from 'vue'
import { api } from '../api'
import { time, historicStatus } from './model'
const props = defineProps({ preview: Boolean })
defineEmits(['open'])
const view = useView()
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
    <div class="sectionHead"><h2>{{preview?'历史订单':'魔方财务'}} <small>原站存档 · 只读</small></h2><span class="grow"/><span class="quiet">共 {{ total }} 笔</span><ViewSwitch v-if="rows.length" v-model="view"/></div>
    <p class="quiet">原站订单不计入本站营收，不会再次扣款或开通。</p>
    <t-input v-model="query" clearable :maxlength="254" placeholder="查订单号、客户编号、昵称或邮箱" :disabled="preview">
      <template #prefix-icon><Glyph n="Search"/></template>
    </t-input>
    <Pager v-model:page="page" v-model:size="size" :total="total" :sizes="[10,25,50,100]" :disabled="loading">
      <div v-if="rows.length" class="tableWrap" :data-view="view" :aria-busy="loading"><table class="rows">
        <thead><tr><th>订单</th><th>客户</th><th>来源</th><th>金额</th><th>下单时间</th><th>状态</th></tr></thead>
        <tbody><tr v-for="r in rows" :key="r.source+'-'+r.id">
          <td class="cellTitle">{{ r.orderNo || '原订单 #' + r.id }}</td>
          <td data-label="客户"><button v-if="r.name != null" class="link" @click="$emit('open',r.clientId)">{{ r.name || '原用户' }} · #{{ r.clientId }}</button><span v-else>未关联 · #{{ r.clientId }}</span></td>
          <td data-label="来源">{{ r.source }}</td>
          <td data-label="金额">¥{{ (r.amount / 100).toFixed(2) }}</td>
          <td data-label="下单时间">{{ r.created ? time(r.created) : '未记录' }}</td>
          <td class="cellState"><span class="mark">{{ historicStatus(r.status) }}</span></td>
        </tr></tbody></table></div>
      <p v-if="!rows.length" class="quiet">{{ preview ? '历史资料仅对正式管理员开放' : loading ? '正在查询…' : error || '无匹配订单' }}</p>
    </Pager>
  </article>
</template>
<style scoped>
.archive p { margin: 8px 0 14px; }
.archive .pageRows > p { padding:28px 16px; border-radius:10px; text-align:center; background:var(--soft); }
.archive h2 small { color:var(--mute); font-size:12px; font-weight:400; }
.archive .sectionHead { flex-wrap:wrap; gap:10px; }
.archive > p.quiet { margin:8px 0 14px; }
.archive :deep(.pageRows) { margin-top:14px; }
.steps { display:flex; align-items:center; justify-content:center; gap:12px; padding-top:14px; }
</style>
