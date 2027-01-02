<script setup>
import { computed, onMounted, onUnmounted, reactive, ref } from 'vue'
import { QRCode } from 'tdesign-vue-next'
import { api } from './api'
import { time } from './model'

const props = defineProps({ readOnly: Boolean, sandbox: Boolean })
const identityNote=ref('')
const record = ref(null), enterprise = ref(null), step = ref('loading')
const busy = ref(false), error = ref(''), selected = ref('')
const name = ref(''), card = ref(''), consent = ref(false)
const company = reactive({ companyName:'', creditCode:'', legalPerson:'', contactPhone:'', licenseNote:'' })
const legacy = {
  id:'alipay', name:'支付宝认证', description:'使用支付宝完成本人身份核验',
  consent:'我确认使用本人资料，并同意本站将姓名和身份证号码提交给幻影实名认证服务及支付宝，仅用于本次身份核验。本站不保存姓名和身份证号码原文。'
}
const messages = {
  expired:'申请已过期，请重新发起。', rejected:'认证未通过，请核对本人证件资料后重试。',
  failed:'上次未能生成认证链接，请稍后重试。', revoked:'认证已失效，请重新完成身份认证。',
  pending:'重新提交将使上一笔申请失效。'
}
const providers = computed(() => record.value?.providers ?? (record.value?.enabled ? [legacy] : []))
const attemptProvider = computed(() => record.value?.provider || 'alipay')
const channel = computed(() => providers.value.find(p => p.id === selected.value))
const status = computed(() => record.value?.status)
const approved = computed(() => enterprise.value?.status === 'approved')
const editable = computed(() => ['none','rejected'].includes(enterprise.value?.status))
const waiting = computed(() => ['starting','pending'].includes(status.value))
const web = computed(() => {
  try {
    const url = new URL(record.value.authUrl)
    if (attemptProvider.value === 'alipay' && (url.port || !/(^|\.)alipay\.com$/i.test(url.hostname))) return ''
    if (url.protocol === 'https:' && !url.username && !url.password) return url.href
  } catch {}
  return ''
})
// The encoded HTTPS URL is ASCII. Leave headroom below QR byte capacity.
const qrValue = computed(() => web.value.length <= 1200 ? web.value : '')
const link = computed(() => web.value && attemptProvider.value === 'alipay'
  ? 'alipays://platformapi/startapp?appId=20000067&url=' + encodeURIComponent(web.value)
  : web.value)
let timer, expiry, polls = 0, disposed = false

function clearFields() {
  name.value = card.value = ''
  consent.value = false
}
function stop() {
  clearTimeout(timer)
  clearTimeout(expiry)
}
function navigate(next) {
  stop()
  clearFields()
  error.value = ''
  step.value = next
}
function showPersonal(data) {
  if(data.method||data.methods)data={...data,provider:data.method,providers:data.methods||record.value?.providers}
  const previous = record.value
  if (data.status === 'pending' && data.id && previous?.id === data.id && previous.status === 'pending'
      && (!data.provider || data.provider === previous.provider))
    data.authUrl ||= previous.authUrl
  record.value = { enabled:previous?.enabled, providers:previous?.providers, ...data,
    provider:data.provider || (previous?.id === data.id && data.id ? previous.provider : selected.value) || 'alipay' }
  selected.value = record.value.provider
  if (!waiting.value && !channel.value) selected.value = providers.value[0]?.id || ''
  if (status.value === 'passed') step.value = 'passed'
  else if (waiting.value) step.value = 'waiting'
  else if (status.value === 'none') step.value = 'choose'
  else step.value = 'personal'
}
function schedule() {
  stop()
  if (disposed || props.readOnly || step.value !== 'waiting') return
  const remaining = record.value.expiresAt - Date.now()
  if (status.value === 'pending' && Number.isFinite(remaining)) {
    expiry = setTimeout(() => {
      if (!busy.value) {
        record.value = { ...record.value, status:'expired', authUrl:null }
        navigate('personal')
      }
    }, Math.max(0, remaining))
  }
  if (document.hidden || record.value.enabled === false) return
  if (status.value === 'starting') timer = setTimeout(() => run('status'), 5000)
  else if (polls++ < 8) timer = setTimeout(() => run('query'), error.value ? 30000 : 15000)
}
async function load() {
  const business = props.sandbox ? {status:'none'} : await api('/identity/enterprise')
  const personal = ['none','rejected'].includes(business.status) ? await api('/identity') : null
  if (disposed) return
  enterprise.value = business
  for (const key of Object.keys(company)) company[key] = business[key] || ''
  if (!personal) {
    step.value = 'enterprise'
    record.value = null
    return
  }
  showPersonal(personal)
  if (business.status === 'rejected' && !waiting.value) step.value = 'enterprise'
}
function back() {
  navigate(status.value === 'passed' ? 'passed' : waiting.value ? 'waiting' : 'choose')
  schedule()
}
async function run(action = 'load') {
  if (busy.value || disposed || (props.readOnly && action !== 'load')) return
  stop()
  busy.value = true
  error.value = ''
  try {
    if (action === 'load') await load()
    else if (action === 'return') {
      clearFields()
      await load()
    }
    else if (action === 'enterprise') {
      if (!editable.value) return
      const data = { ...company, creditCode:company.creditCode.toUpperCase() }
      enterprise.value = { ...data, ...await api('/identity/enterprise', data) }
      company.creditCode = data.creditCode
      record.value = null
    } else if (action === 'start') {
      if (!channel.value?.consent || !consent.value) return
      polls = 0
      const request = api('/identity/start', {
        reverify:status.value==="passed",provider:selected.value, realName:name.value.trim(), idCard:card.value.trim(), consent:true
      })
      clearFields()
      showPersonal(await request)
    } else if (action === 'query' && record.value.id && record.value.enabled !== false) {
      showPersonal(await api('/identity/query', { id:record.value.id }))
    } else showPersonal(await api('/identity'))
  } catch (e) {
    error.value = e.message
    if ((action === 'start' && e.status !== 422) || e.status === 409) {
      try { await load() } catch { step.value = 'loading' }
    }
  } finally {
    busy.value = false
    schedule()
  }
}
function resume() {
  if (document.hidden) stop()
  else if (step.value === 'waiting') run(status.value === 'pending' ? 'query' : 'status')
  else if (step.value === 'enterprise' && enterprise.value?.status === 'pending') run()
}
onMounted(() => {
  if(!props.sandbox)api('/site').then(site=>{identityNote.value=site.identityNote||''}).catch(()=>{})
  document.addEventListener('visibilitychange', resume)
  window.addEventListener('pageshow', resume)
  run()
})
onUnmounted(() => {
  disposed = true
  stop()
  clearFields()
  document.removeEventListener('visibilitychange', resume)
  window.removeEventListener('pageshow', resume)
})
</script>

<template>
  <article class="panel identityFlow" :aria-busy="busy">
    <p v-if="identityNote" class="quiet">{{identityNote}}</p><p v-if="error" role="alert">{{ error }}</p>
    <template v-if="step==='loading'">
      <p v-if="busy">正在读取认证状态…</p>
      <t-button v-else variant="outline" @click="run()">重新加载</t-button>
    </template>
    <template v-else-if="step==='choose'">
      <h2>选择认证类型</h2>
      <t-button v-if="record.reverify && !sandbox && !readOnly" variant="outline" @click="navigate('personal')">重新实名以领取限领商品</t-button>
      <p>个人认证通过后，仍可升级为企业认证。</p>
      <div class="identityChoices">
        <button aria-label="个人认证" :disabled="readOnly || !providers.length" @click="navigate('personal')">
          <Glyph n="UserCircle"/><span><b>个人认证</b><small>{{ providers.length ? '使用本人居民身份证，在线完成核验' : '个人认证暂未开放' }}</small></span><Glyph n="ChevronRight"/>
        </button>
        <button v-if="!sandbox" aria-label="企业认证" :disabled="readOnly" @click="navigate('enterprise')">
          <Glyph n="Building"/><span><b>企业认证</b><small>填写营业执照信息，提交人工审核</small></span><Glyph n="ChevronRight"/>
        </button>
      </div>
    </template>
    <template v-else-if="step==='passed'">
      <header><Glyph n="CheckCircle"/><h2>个人实名认证已通过</h2></header>
      <dl class="identityFacts">
        <div><dt>真实姓名</dt><dd translate="no">{{ record.maskedName || '历史记录无预览' }}</dd></div>
        <div><dt>居民身份证号码</dt><dd translate="no">{{ record.maskedIdCard || '历史记录无预览' }}</dd></div>
        <div><dt>认证时间</dt><dd>{{ record.verifiedAt ? time(record.verifiedAt) : '暂无记录' }}</dd></div>
      </dl>
      <t-button v-if="record.reverify && !sandbox && !readOnly" variant="outline" @click="navigate('personal')">重新实名以领取限领商品</t-button>
      <t-button v-if="!sandbox && !readOnly" variant="outline" @click="navigate('enterprise')">升级为企业认证</t-button>
    </template>
    <section v-else-if="step==='waiting'" class="waiting">
      <div v-if="status==='pending' && qrValue && !readOnly" class="qrFrame">
        <QRCode :value="qrValue" color="#101820" bg-color="#ffffff" level="M" :size="216" class="auth-qr" aria-label="扫码完成身份认证"/>
      </div>
      <div>
        <h2>{{ status==='starting' ? '正在生成认证链接…' : '等待' + (channel?.name || '身份认证') }}</h2>
        <template v-if="!readOnly && status==='pending'">
          <p v-if="qrValue">请本人使用{{ attemptProvider==='alipay' ? '支付宝' : '手机' }}扫码，或在手机上直接打开。请勿转发二维码或链接。</p>
          <p v-else-if="link">请本人打开认证页面完成核验，请勿转发链接。</p>
          <p v-else>本页不保存认证链接。已完成认证可直接查询结果，尚未操作可重新发起。</p>
          <p><template v-if="record.expiresAt">请在 {{ new Date(record.expiresAt).toLocaleTimeString('zh-CN') }} 前完成。</template>返回本页后将自动查询。</p>
          <div class="actions">
            <a v-if="link" :href="link" referrerpolicy="no-referrer">{{ attemptProvider==='alipay' ? '打开支付宝' : '打开认证页面' }}</a>
            <t-button variant="outline" :loading="busy" @click="run('query')">查询结果</t-button>
            <t-button variant="text" :disabled="busy" @click="navigate('personal')">重新发起</t-button>
          </div>
          <a v-if="link && attemptProvider==='alipay'" :href="web" target="_blank" rel="noopener noreferrer">无法打开支付宝？使用网页认证</a>
        </template>
        <t-button v-else-if="!readOnly" variant="outline" :loading="busy" @click="run('status')">刷新状态</t-button>
      </div>
    </section>
    <template v-else-if="step==='personal'">
      <header><Glyph n="UserCircle"/><h2>个人实名认证</h2>
        <button class="link" :disabled="busy" @click="waiting ? run('return') : navigate('choose')">{{ waiting ? '返回查询' : '返回选择' }}</button>
      </header>
      <p v-if="messages[status]" role="status">{{ messages[status] }}</p>
      <p v-if="!providers.length">个人认证暂未开放，请稍后再试。</p>
      <form v-else-if="!readOnly" autocomplete="off" @submit.prevent="run('start')">
        <fieldset :disabled="busy">
          <div class="identitySpan">
            <b>认证方式</b>
            <div class="channels">
              <label v-for="p in providers" :key="p.id">
                <input v-model="selected" type="radio" name="provider" :value="p.id" @change="consent=false">
                <span><b>{{ p.name }}</b><small>{{ p.description }}</small></span>
              </label>
            </div>
          </div>
          <label>真实姓名<input v-model="name" required maxlength="64" autocomplete="off" placeholder="与身份证上的姓名一致"></label>
          <label>居民身份证号码<input v-model="card" required minlength="18" maxlength="18" pattern="[0-9]{17}[0-9Xx]"
            autocomplete="off" autocapitalize="characters" spellcheck="false" placeholder="18 位身份证号码"></label>
          <label v-if="channel?.consent" class="agree identitySpan"><input v-model="consent" type="checkbox" required><span>{{ channel.consent }}</span></label>
        </fieldset>
        <t-button type="submit" :loading="busy" :disabled="!channel?.consent || !consent || !name.trim() || card.length!==18">发起{{ channel?.name || '认证' }}</t-button>
      </form>
    </template>
    <section v-else class="enterpriseKyc">
      <header><Glyph :n="approved?'CheckCircle':'Building'"/><h2>企业实名认证</h2>
        <t-tag v-if="enterprise.status!=='none'" :theme="approved?'success':editable?'danger':'primary'" variant="light" role="status">{{ approved?'已认证':editable?'已驳回':'审核中' }}</t-tag>
        <button v-if="enterprise.status==='pending'" class="link" :disabled="busy" @click="run()">刷新</button>
        <button v-if="editable && !readOnly" class="link" :disabled="busy" @click="back">{{ status==='passed'?'返回个人认证':'返回选择' }}</button>
      </header>
      <p v-if="enterprise.status==='rejected'" role="alert">驳回原因　{{ enterprise.rejectReason }}</p>
      <p v-else-if="editable">请按营业执照填写。企业认证通过后，无法切换为个人认证。</p>
      <p v-else-if="enterprise.created">提交时间　{{ time(enterprise.created) }}</p>
      <form @submit.prevent="run('enterprise')">
        <fieldset :disabled="readOnly || busy || !editable">
          <label>企业名称<input v-model.trim="company.companyName" required minlength="2" maxlength="120" placeholder="与营业执照一致"></label>
          <label>统一社会信用代码<input v-model.trim="company.creditCode" required minlength="18" maxlength="18" pattern="[a-zA-Z0-9]{18}" placeholder="18 位统一社会信用代码"></label>
          <label>法定代表人<input v-model.trim="company.legalPerson" required maxlength="64"></label>
          <label>联系电话<input type="tel" v-model.trim="company.contactPhone" required maxlength="32"></label>
          <label class="identitySpan" v-if="editable || company.licenseNote">营业执照说明（选填）<textarea v-model.trim="company.licenseNote" maxlength="300" rows="3"></textarea></label>
        </fieldset>
        <t-button v-if="editable && !readOnly" type="submit" :loading="busy">{{ enterprise.status==='rejected'?'重新提交':'提交企业认证' }}</t-button>
      </form>
    </section>
    <p v-if="readOnly">代登录期间认证信息只读</p>
  </article>
</template>

<style scoped>
.identityFlow { min-width:0; overflow-wrap:anywhere; container-type:inline-size; }
.identityFlow header { display:flex; align-items:center; flex-wrap:wrap; gap:10px; }
header > .t-icon { font-size:23px; color:var(--mint-link); }
header .link { margin-left:auto; min-height:40px; }
p,small,.agree,dt { color:var(--sub); line-height:1.65; }
p { margin:8px 0; }
small { display:block; font-size:13px; margin-top:4px; font-weight:450; }
[role=alert] { color:var(--td-error-color); }
.identityChoices,.channels,fieldset,.identityFacts { display:grid; gap:14px; grid-template-columns:minmax(0,1fr); margin:20px 0 0; }
.identityChoices button,.channels label { display:flex; gap:14px; align-items:center; text-align:left; color:inherit; border:1px solid var(--stroke); border-radius:12px; padding:18px 14px; }
.identityChoices button:enabled:hover,.channels label:has(:checked) { border-color:var(--choice-accent); background:color-mix(in srgb,var(--choice-accent) 5%,var(--surface)); }
.identityChoices button:disabled { opacity:.62; cursor:default; }
.identityChoices b { font-size:16px; }
.identityChoices .t-icon:first-child { flex:none; font-size:25px; padding:10px; box-sizing:content-box; border-radius:12px; color:var(--choice-accent); background:color-mix(in srgb,var(--choice-accent) 9%,var(--surface)); }
.identityChoices .t-icon:last-child { flex:none; margin-left:auto; color:var(--sub); }
fieldset { padding:0; min-width:0; border:0; gap:18px; margin-bottom:20px; }
fieldset label { display:grid; gap:7px; min-width:0; }
.identitySpan { grid-column:1/-1; }
.channels { margin-top:8px; grid-template-columns:repeat(auto-fit,minmax(min(100%,260px),1fr)); }
.channels label { padding:12px 16px; gap:10px; cursor:pointer; }
input,textarea { font:inherit; background:var(--surface); color:inherit; box-sizing:border-box; }
input:not([type=checkbox],[type=radio]),textarea { width:100%; min-width:0; font-size:16px; border:1px solid var(--stroke); border-radius:8px; padding:10px 12px; }
input:disabled,textarea:disabled { background:var(--soft); opacity:1; }
input:focus-visible,textarea:focus-visible { outline:2px solid var(--choice-accent); outline-offset:1px; }
input:is([type=checkbox],[type=radio]) { flex:none; width:17px; height:17px; margin:0; accent-color:var(--choice-accent); }
.agree { grid-template-columns:auto 1fr; align-items:start; font-size:13px; cursor:pointer; }
.agree input { margin-top:3px; }
.identityFacts { padding:18px; background:var(--soft); border-radius:10px; margin-bottom:20px; }
dd { margin:4px 0 0; font-size:16px; font-weight:550; font-variant-numeric:tabular-nums; }
.waiting { display:grid; align-items:center; gap:20px; grid-template-columns:minmax(0,1fr); }
.qrFrame { box-sizing:border-box; width:min(100%,264px); aspect-ratio:1; padding:min(8%,23px); background:#fff; border:1px solid var(--edge); border-radius:14px; justify-self:center; }
.qrFrame .auth-qr,.auth-qr :deep(canvas),.auth-qr :deep(svg) { display:block; box-sizing:border-box; width:100%!important; height:auto!important; aspect-ratio:1; padding:0!important; border:0!important; border-radius:0!important; background:white!important; }
.actions { display:flex; flex-wrap:wrap; align-items:center; gap:8px; margin:18px 0 10px; }
a { color:var(--mint-link); }
.actions a,.identityFlow :deep(.t-button) { min-height:42px; border-radius:8px; }
.actions a { display:inline-flex; align-items:center; justify-content:center; padding:0 16px; background:var(--td-brand-color); color:var(--action-text); text-decoration:none; }
@container (min-width:640px) {
  .identityChoices,fieldset { grid-template-columns:repeat(2,minmax(0,1fr)); }
  .identityChoices button { padding:28px 20px; }
  .identityFacts { grid-template-columns:1fr 1.4fr 1fr; padding:24px; }
  .waiting:has(.qrFrame) { grid-template-columns:264px minmax(0,1fr); gap:36px; justify-content:center; max-width:790px; margin:12px auto; }
}
@container (max-width:639px) {
  form > .t-button,.actions a,.identityFlow > .t-button { width:100%; }
  .actions .t-button { flex:1; }
}
</style>
