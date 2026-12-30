<script setup>
import { computed, onMounted, ref, watch } from 'vue'
import { api } from '../api'
import { time } from './model'
import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import Pager from '../Pager.vue'

const base = '/admin/notify'
const tab = ref(0), templates = ref([]), selected = ref('')
const draft = computed(() => templates.value.find(t => t.eventCode === selected.value))
const events = computed(() => [{ id:'', label:'全部事件' },
  ...templates.value.map(t => ({ id:t.eventCode, label:t.name }))])
const bodyInput = ref(), email = ref(''), preview = ref(null)
const action = ref(''), error = ref(''), notice = ref('')
const vars = { orderId:'O10086', instanceId:'I10001', ticketId:'T10023',
  expiresAt:Date.now()+3*86400000, daysLeft:3, amount:'128.00', status:'已通过' }

async function loadTemplates() {
  action.value = 'load'
  error.value = ''
  try {
    const { items } = await api(base+'/templates')
    templates.value = items
    selected.value = items[0]?.eventCode || ''
  } catch (e) { error.value = e.message }
  finally { action.value = '' }
}
onMounted(loadTemplates)
watch([selected, () => draft.value?.body, () => draft.value?.subject], () => {
  preview.value = null
})
watch(draft, () => { error.value = notice.value = '' }, { deep:true })

function insertVariable(key) {
  const field = bodyInput.value
  field.setRangeText('{{'+key+'}}', field.selectionStart, field.selectionEnd, 'end')
  draft.value.body = field.value
  field.focus()
}

async function submit(kind) {
  if (action.value || !draft.value) return
  const { eventCode, enabled, channelEmail, channelSite, subject, body } = draft.value
  action.value = kind
  error.value = notice.value = ''
  try {
    if (!subject.trim() || !body.trim()) throw Error('请填写标题和正文')
    if (kind === 'save') {
      await api(base+'/templates/'+encodeURIComponent(eventCode), { enabled, channelEmail, channelSite, subject, body })
      notice.value = '模板已保存'
    } else if (kind === 'preview') {
      preview.value = await api(base+'/preview', { eventCode, subject, body, vars })
    } else {
      await api(base+'/test', { eventCode, subject, body, vars, email:email.value.trim() })
      notice.value = '测试邮件已发送至 '+email.value.trim()
    }
  } catch (e) { error.value = e.message }
  finally { action.value = '' }
}

const labels = { pending:'待投递', retrying:'重试中', sent:'已发送', failed:'已失败' }
const statuses = Object.entries({ '':'全部', ...labels }).map(([id,label]) => ({ id,label }))
const status = ref(''), eventCode = ref(''), q = ref(''), keyword = ref('')
const page = ref(1), size = ref(20), result = ref(null)
const loading = ref(false), retrying = ref(''), logError = ref(''), logNotice = ref('')
const summary = computed(() => result.value?.summary)
let request = 0
async function refresh() {
  const token = ++request
  loading.value = true
  logError.value = ''
  try {
    const data = await api(base+'/deliveries', { channel:'email', status:status.value,
      eventCode:eventCode.value, keyword:keyword.value, page:page.value, size:size.value })
    if (token !== request) return
    const last = Math.max(1, Math.ceil(data.total/size.value))
    if (page.value > last) {
      page.value = last
      return refresh()
    }
    result.value = data
  } catch (e) {
    if (token === request) { logError.value = e.message; result.value = null }
  } finally { if (token === request) loading.value = false }
}
function search() {
  keyword.value = q.value.trim()
  page.value = 1
  logNotice.value = ''
  refresh()
}
watch([status,eventCode], search)
watch(tab, value => { if (value) refresh() })
async function retry(id) {
  if (retrying.value || loading.value) return
  retrying.value = id
  logError.value = logNotice.value = ''
  try {
    await api(base+'/deliveries/'+encodeURIComponent(id)+'/retry', {})
    logNotice.value = '邮件已重新加入投递队列'
    await refresh()
  } catch (e) { logError.value = e.message }
  finally { retrying.value = '' }
}
</script>

<template>
  <section class="notifyDesk">
    <SectionTabs v-model="tab" :items="['事件通知模板','邮件投递日志']"/>
    <template v-if="tab===0">
      <div v-if="!draft" class="box" role="status">
        {{ action ? '正在加载模板…' : error || '暂无事件模板' }}
        <button v-if="!action" class="btn" @click="loadTemplates">重新加载</button>
      </div>
      <div v-else class="workspace">
        <div class="catalog">
          <button v-for="t in templates" :key="t.eventCode" type="button" class="event"
            :disabled="!!action" :aria-pressed="selected===t.eventCode" @click="selected=t.eventCode">
            <span class="line"><strong>{{ t.name }}</strong><span class="badge" :class="{sent:t.enabled}">{{ t.enabled?'已启用':'已停用' }}</span></span>
            <span class="line"><span v-if="t.channelEmail" class="badge">邮件</span><span v-if="t.channelSite" class="badge">站内信</span>
              <span v-if="!t.channelEmail && !t.channelSite" class="badge">未选渠道</span></span>
          </button>
        </div>
        <fieldset class="box editor" :disabled="!!action">
          <div class="line"><h3>{{ draft.name }}</h3>
            <label class="toggle"><input v-model="draft.enabled" type="checkbox" role="switch">启用</label>
          </div>
          <div class="line channels">通知渠道
            <label><input v-model="draft.channelEmail" type="checkbox">邮件</label>
            <label><input v-model="draft.channelSite" type="checkbox">站内信</label>
          </div>
          <label>邮件 / 消息标题<input v-model="draft.subject" class="field" maxlength="160"></label>
          <label>正文模板<textarea :key="selected" ref="bodyInput" v-model="draft.body" class="field" rows="7" maxlength="65535"></textarea></label>
          <div class="line">插入变量
            <button v-for="key in draft.variables" :key="key" class="chip" type="button"
              @mousedown.prevent @click="insertVariable(key)">{{ key }}</button>
          </div>
          <div class="line">
            <button type="button" class="btn primary" @click="submit('save')">{{ action==='save'?'保存中…':'保存模板' }}</button>
            <button type="button" class="btn" @click="submit('preview')">{{ action==='preview'?'渲染中…':'实时渲染预览' }}</button>
          </div>
          <div v-if="preview" class="box rendered" aria-live="polite">
            <strong>{{ preview.subject }}</strong><p>{{ preview.body }}</p>
          </div>
          <small>预览和测试邮件使用当前编辑内容与示例数据。</small>
          <form class="line" @submit.prevent="submit('test')">
            <input v-model="email" type="email" class="field" aria-label="测试收件人邮箱" placeholder="测试收件人邮箱" required>
            <button class="btn" type="submit">{{ action==='test'?'发送中…':'发送测试邮件' }}</button>
          </form>
          <span v-if="error" class="failed" role="alert">{{ error }}</span>
          <span v-if="notice" class="sent" role="status">{{ notice }}</span>
        </fieldset>
      </div>
    </template>
    <div v-else class="box logs">
      <div class="metrics">
        <div>待投递<strong>{{ summary?.pending ?? '—' }}</strong><small>重试中 {{ summary?.retrying ?? '—' }}</small></div>
        <div>已发送<strong class="sent">{{ summary?.sent ?? '—' }}</strong></div>
        <div>投递失败<strong class="failed">{{ summary?.failed ?? '—' }}</strong></div>
      </div>
      <form class="filters" @submit.prevent="search">
        <ChoiceMenu v-model="status" label="投递状态" :choices="statuses" v-slot="{item}"><span>{{ item.label }}</span></ChoiceMenu>
        <ChoiceMenu v-model="eventCode" label="事件" :choices="events" v-slot="{item}"><span>{{ item.label }}</span></ChoiceMenu>
        <input v-model="q" type="search" class="field" aria-label="搜索邮件" placeholder="邮箱、标题或用户 ID">
        <button class="btn primary" :disabled="loading">查询</button>
      </form>
      <p v-if="logNotice" class="sent" role="status">{{ logNotice }}</p>
      <p v-if="logError" class="failed" role="alert">{{ logError }}</p>
      <p v-if="loading" role="status">正在加载投递日志…</p>
      <Pager v-model:page="page" v-model:size="size" :total="result?.total || 0" :disabled="loading || !!retrying" @turn="refresh">
        <table v-if="result?.items.length" aria-label="邮件投递日志">
          <thead><tr><th>事件 / 收件人邮箱</th><th>标题 / 失败原因</th><th>状态 / 尝试次数</th><th>创建时间 / 发送时间</th><th>操作</th></tr></thead>
          <tbody><tr v-for="row in result.items" :key="row.id">
            <td>{{ templates.find(t=>t.eventCode===row.eventCode)?.name || row.eventCode }}<small>{{ row.recipientEmail || '—' }}</small></td>
            <td>{{ row.subject }}<small v-if="row.lastError" class="failed">{{ row.lastError }}</small></td>
            <td><span class="badge" :class="row.status">{{ labels[row.status] || row.status }}</span><small>尝试 {{ row.attempts }}/{{ row.maxAttempts }}</small></td>
            <td><small>创建 {{ time(row.created) }}</small><small>发送 {{ time(row.sentAt) }}</small></td>
            <td><button v-if="row.status==='failed'" class="btn" type="button" :disabled="loading || !!retrying" @click="retry(row.id)">{{ retrying===row.id?'提交中…':'重新投递' }}</button></td>
          </tr></tbody>
        </table>
        <p v-else-if="!loading && !logError">暂无符合条件的邮件</p>
      </Pager>
    </div>
  </section>
</template>

<style scoped>
.notifyDesk{--accent:var(--mint-solid,#007c70);--danger:#d54941;container-type:inline-size;min-width:0;color:var(--ink);font-size:14px;line-height:1.55;overflow-wrap:anywhere}
:root[theme-mode="dark"] .notifyDesk{--accent:var(--mint,#39C5BB);--danger:#f87171}
.workspace,.catalog,.editor,.metrics,.filters{display:grid;gap:12px;align-content:start}
.workspace{grid-template-columns:minmax(232px,28%) minmax(0,1fr);align-items:start;gap:18px}
.catalog{gap:8px;grid-template-columns:minmax(0,1fr)}
.box,.event,.field,.btn{margin:0;min-width:0;color:var(--ink);background:var(--surface);border:1px solid var(--stroke);border-radius:9px;font:inherit}
.box{padding:18px}
.event{display:grid;gap:7px;padding:12px;text-align:left}
.event:hover,.event[aria-pressed=true],.btn:hover,.chip:hover{border-color:var(--accent)}
.event[aria-pressed=true]{box-shadow:inset 0 0 0 1px var(--accent)}
.line,.channels label,.toggle{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.line strong,.line h3{margin:0 auto 0 0}
.line h3{font-size:17px}
.badge,.chip{display:inline-flex;align-items:center;border-radius:20px;padding:2px 9px;background:var(--soft);color:var(--sub);font-size:12px}
.chip{color:var(--accent);border:1px solid var(--edge);padding:5px 10px}
.sent{color:var(--accent)}
.badge.sent{background:color-mix(in srgb,var(--mint) 12%,var(--surface))}
.failed{color:var(--danger)}
.editor{gap:16px;grid-template-columns:minmax(0,1fr)}
.editor input[type=checkbox]{width:16px;height:16px;margin:0;accent-color:var(--accent)}
.toggle input[type=checkbox]{appearance:none;width:34px;height:20px;border:0;border-radius:20px;background:var(--mute);padding:3px;cursor:pointer}
.toggle input:checked{background:var(--accent)}
.toggle input::before{content:'';display:block;width:14px;height:14px;background:var(--surface);border-radius:50%}
.toggle input:checked::before{transform:translateX(14px)}
.field{width:100%;padding:8px 11px;display:block;box-sizing:border-box}
label .field{margin-top:7px}
textarea.field{resize:vertical;line-height:1.7}
.line .field{flex:1 1 180px}
.btn{padding:8px 14px;cursor:pointer}
.btn.primary{background:var(--accent);border-color:var(--accent);color:var(--surface)}
.btn:disabled{opacity:.6;cursor:wait}
.rendered p{white-space:pre-wrap;margin:8px 0 0}
small{display:block;color:var(--sub);font-size:12px}
.metrics{grid-template-columns:repeat(3,minmax(0,1fr));color:var(--sub)}
.metrics div{background:var(--soft);padding:12px;border-radius:9px}
.metrics strong{display:block;font-size:24px;font-variant-numeric:tabular-nums}
.filters{grid-template-columns:120px minmax(180px,1fr) minmax(160px,2fr) auto;margin:16px 0;align-items:center}
.logs table{width:100%;table-layout:fixed;border-collapse:collapse;font-size:13px}
.logs th,.logs td{padding:12px 8px;text-align:left;border-bottom:1px solid var(--edge);white-space:normal;overflow-wrap:anywhere}
.logs th{background:var(--soft);color:var(--sub)}
.logs th:nth-child(3),.logs th:last-child{width:104px}
.logs td .btn{padding:6px 9px;color:var(--accent)}
@container(max-width:820px){
  .workspace{grid-template-columns:minmax(0,1fr)}
  .catalog{grid-template-columns:repeat(2,minmax(0,1fr));max-height:215px;overflow:auto}
  .filters{grid-template-columns:minmax(0,1fr) auto;gap:8px}
  .filters :deep(.choiceMenu){grid-column:1/-1}
  .logs thead{display:none}
  .logs table,.logs tbody,.logs td{display:block;width:100%;box-sizing:border-box}
  .logs tr{display:grid;grid-template-columns:minmax(0,1fr);gap:8px;border:1px solid var(--edge);border-radius:9px;margin-top:10px;padding:12px}
  .logs td{padding:0;border:0}
  .logs td:empty{display:none}
  .logs td:nth-child(3){display:flex;gap:10px;align-items:center}
}
@container(max-width:510px){
  .box{padding:12px}
  .catalog{grid-template-columns:minmax(0,1fr);max-height:182px}
  .metrics{gap:6px;font-size:13px}
  .metrics div{padding:8px}
  .btn{padding:8px 10px}
}
</style>
