<script setup>
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { QRCode } from 'tdesign-vue-next'
import { api } from './api'

const record = ref(null)
const busy = ref(false)
const error = ref('')
const name = ref('')
const card = ref('')
const consent = ref(false)
const restart = ref(false)

const status = computed(() => record.value?.status)
const link = computed(() => record.value?.authUrl
  ? 'alipays://platformapi/startapp?appId=20000067&url=' + encodeURIComponent(record.value.authUrl)
  : '')
let timer
let polls = 0
let disposed = false

function clearFields() {
  name.value = card.value = ''
  consent.value = false
}

async function run(action = '') {
  if (busy.value || disposed) return
  clearTimeout(timer)
  busy.value = true
  error.value = ''
  const previous = record.value
  try {
    let next
    if (action === 'start') {
      polls = 0
      const request = api('/identity/start', {
        realName: name.value.trim(), idCard: card.value.trim(), consent: consent.value,
      })
      clearFields()
      next = await request
    } else if (action === 'query') {
      next = await api('/identity/query', { id: previous.id })
    } else {
      next = await api('/identity')
    }
    if (disposed) return
    if (next.status === 'pending' && next.enabled && previous?.id === next.id)
      next.authUrl ||= previous.authUrl
    record.value = next
    restart.value = false
  } catch (e) {
    error.value = e.message
    if (action === 'start' && e.status !== 422) {
      record.value = await api('/identity').catch(() => null)
      restart.value = false
    }
  } finally {
    busy.value = false
    if (!disposed && !restart.value && record.value?.enabled) {
      if (status.value === 'starting') timer = setTimeout(() => run(), 5000)
      if (status.value === 'pending' && !document.hidden && polls++ < 8)
        timer = setTimeout(() => run('query'), error.value ? 30000 : 15000)
    }
  }
}

function visibility() {
  if (document.hidden) clearTimeout(timer)
  else if (!restart.value && record.value?.enabled && status.value === 'pending') run('query')
}
function replace() {
  clearTimeout(timer)
  restart.value = true
  error.value = ''
}
onMounted(() => {
  document.addEventListener('visibilitychange', visibility)
  run()
})
onUnmounted(() => {
  disposed = true
  clearTimeout(timer)
  clearFields()
  record.value = null
  document.removeEventListener('visibilitychange', visibility)
})
</script>

<template>
  <article class="panel alipay-id" :aria-busy="busy">
    <div class="sectionHead"><h2>个人实名认证</h2><span class="quiet">支付宝认证</span></div>
    <p v-if="error" role="alert">{{ error }}</p>
    <template v-if="!record">
      <p v-if="busy">正在读取认证状态…</p>
      <t-button v-else variant="outline" @click="run()">重新加载</t-button>
    </template>
    <template v-else-if="status === 'passed'">
      <t-tag theme="success" variant="light">实名认证已通过</t-tag>
      <p>认证时间 {{ new Date(record.verifiedAt).toLocaleString('zh-CN') }}</p>
    </template>
    <template v-else-if="!record.enabled">
      <p>实名认证暂未开放，请稍后再试。</p>
      <t-button variant="outline" :loading="busy" @click="run()">刷新状态</t-button>
    </template>
    <p v-else-if="status === 'starting'">正在生成认证链接，请稍候…</p>
    <section v-else-if="status === 'pending' && !restart" class="pending">
      <div>
        <h3>等待支付宝认证</h3>
        <p v-if="link">请本人使用支付宝扫码，或在手机上点击下方按钮。请勿转发链接或二维码。</p>
        <p v-else>本页不保存认证链接。已在支付宝完成操作的用户可直接查询结果，尚未操作可重新发起。</p>
        <p>请在 {{ new Date(record.expiresAt).toLocaleTimeString('zh-CN') }} 前完成，返回本页后将自动查询。</p>
        <div class="actions">
          <a v-if="link" :href="link" referrerpolicy="no-referrer">打开支付宝</a>
          <t-button variant="outline" :loading="busy" @click="run('query')">查询结果</t-button>
          <t-button variant="text" :disabled="busy" @click="replace">重新发起</t-button>
        </div>
        <p v-if="link"><a :href="record.authUrl" target="_blank" rel="noopener noreferrer">无法打开支付宝？使用网页认证</a></p>
      </div>
      <QRCode v-if="link" :value="link" :size="200" class="auth-qr" aria-label="使用支付宝扫一扫完成认证" />
    </section>
    <form v-else autocomplete="off" @submit.prevent="run('start')">
      <p v-if="restart">重新提交将使上一笔申请失效。每分钟可发起一次，24 小时最多 5 次。</p>
      <p v-else-if="status === 'revoked'">本次认证已失效，请重新完成身份认证。</p>
      <p v-else-if="status === 'rejected'">认证未通过，请核对本人证件资料后重试。</p>
      <p v-else-if="status === 'expired'">申请已过期，请重新发起。</p>
      <p v-else-if="status === 'failed'">上次未能生成认证链接，请稍后重试。</p>
      <p v-else>填写本人居民身份证信息，然后在支付宝完成身份核验。</p>
      <label>真实姓名<input v-model="name" required maxlength="64" autocomplete="off" placeholder="与身份证上的姓名一致"></label>
      <label>居民身份证号码<input v-model="card" required minlength="18" maxlength="18" pattern="[0-9]{17}[0-9Xx]"
        autocomplete="off" autocapitalize="characters" spellcheck="false" placeholder="18 位身份证号码"></label>
      <label class="agree"><input v-model="consent" type="checkbox" required>
        <span>我确认使用本人资料，并同意本站将姓名和身份证号码提交给幻影实名认证服务及支付宝，仅用于本次身份核验。本站不保存姓名和身份证号码原文。</span>
      </label>
      <div class="actions">
        <t-button type="submit" theme="primary" :loading="busy" :disabled="!consent || !name.trim() || card.length !== 18">发起支付宝认证</t-button>
        <t-button v-if="restart" type="button" variant="text" :disabled="busy" @click="clearFields(); run()">返回查询</t-button>
      </div>
    </form>
  </article>
</template>

<style scoped>
.alipay-id { min-width: 0; overflow-wrap: anywhere; }
p, .agree { color: var(--sub); line-height: 1.7; margin: 10px 0; }
[role=alert] { color: var(--td-error-color); }
form { max-width: 480px; }
label { display: grid; gap: 7px; margin: 16px 0; }
input:not([type=checkbox]) {
  box-sizing: border-box; width: 100%; min-width: 0; padding: 9px 12px; font-size: 16px;
  color: inherit; background: transparent; border: 1px solid var(--td-border-level-2-color); border-radius: 5px;
}
.agree { grid-template-columns: auto 1fr; align-items: start; font-size: 13px; }
.agree input { margin: 5px 0 0; }
.actions, .pending { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
.pending > div { flex: 1 1 290px; min-width: 0; }
.auth-qr { max-width: 100%; background: white; }
a { color: var(--td-brand-color); }
.actions a { padding: 8px 16px; background: var(--td-brand-color); color: white; border-radius: 5px; }
@media (max-width: 560px) { .auth-qr { margin: auto; } }
</style>
