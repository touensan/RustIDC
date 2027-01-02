<script setup>
import Challenge from '../Challenge.vue'
const proof=ref(),captcha=ref()
import { computed, onUnmounted, ref, watch } from 'vue'
import { api } from '../api.js'
import { time } from './model'

const props = defineProps({ preview: Boolean })
const info = ref(null), password = ref(''), busy = ref(false)
const notice = ref(''), error = ref(''), remaining = ref(0)
const ready = computed(() => !props.preview && !busy.value && info.value?.enabled && !remaining.value)
let timer, disposed = false

async function load() {
  const data = await api('/admin/mail')
  if (disposed || props.preview) return
  info.value = data
  clearInterval(timer)
  remaining.value = data.retryAfter
  const until = Date.now() + remaining.value * 1000
  if (remaining.value) timer = setInterval(() => {
    remaining.value = Math.max(0, Math.ceil((until - Date.now()) / 1000))
    if (!remaining.value) clearInterval(timer)
  }, 1000)
}

async function refresh() {
  if (busy.value || props.preview) return
  busy.value = true
  notice.value = error.value = password.value = ''
  try { await load() }
  catch (e) { info.value = null; error.value = e.message }
  finally { busy.value = false }
}

async function send() {
  if (!ready.value || !password.value || !proof.value) return
  busy.value = true
  notice.value = error.value = ''
  try {
    const request = api('/admin/mail/test', { password: password.value, challenge: proof.value })
    password.value = ''
    notice.value = (await request).message
  } catch (e) { error.value = e.message }
  captcha.value?.refresh()
  if (disposed || props.preview) { busy.value = false; return }
  try { await load() }
  catch { info.value = null; error.value ||= '无法读取最新状态，请刷新核对。' }
  finally { busy.value = false }
}

watch(() => props.preview, () => {
  clearInterval(timer)
  info.value = null
  password.value = ''
  refresh()
}, { immediate: true })
onUnmounted(() => {
  disposed = true
  clearInterval(timer)
})
</script>

<template>
  <article class="panel mail-channel" :aria-busy="busy">
    <div class="sectionHead">
      <h2>邮件通道</h2>
      <button v-if="!preview" class="link" :disabled="busy" @click="refresh">刷新状态</button>
    </div>
    <p v-if="preview" class="quiet">预览模式下无法查看或测试邮件通道。</p>
    <template v-else>
      <div v-if="error" class="ops-message ops-warn" role="alert">{{ error }}</div>
      <div v-if="notice" class="ops-message" role="status">{{ notice }}</div>
      <t-loading v-if="busy && !info" text="正在读取邮件通道" />
      <template v-if="info">
        <dl>
          <div><dt>通道状态</dt><dd :class="{ active: info.enabled }">{{ info.enabled ? '已启用' : '未启用或配置无效' }}</dd></div>
          <div><dt>发送方式</dt><dd>{{ info.method }}</dd></div>
          <div><dt>发件邮箱</dt><dd>{{ info.sender || '—' }}</dd></div>
          <div><dt>固定测试邮箱</dt><dd>{{ info.recipient || '—' }}</dd></div>
          <div><dt>上次测试</dt><dd>{{ time(info.lastAt) }}</dd></div>
          <div><dt>测试结果</dt><dd>{{ info.status || '—' }}</dd></div>
        </dl>
        <form v-if="info.enabled" @submit.prevent="send">
          <p class="quiet">测试邮件仅发送至固定测试邮箱，每分钟限发一封。</p>
          <Challenge ref="captcha" purpose="test" v-model="proof"/>
          <div class="ops-actions">
            <label>管理员密码
              <input v-model="password" type="password" autocomplete="current-password" :disabled="!ready" required />
            </label>
            <t-button type="submit" :disabled="!ready || !password || !proof">{{ remaining ? remaining + ' 秒后可重试' : '发送测试邮件' }}</t-button>
          </div>
        </form>
      </template>
    </template>
  </article>
</template>

<style scoped>
dl { display:grid; grid-template-columns:repeat(auto-fit,minmax(min(100%,210px),1fr)); gap:18px; margin:18px 0; }
dt { color:var(--mute); }
dd { margin:4px 0 0; font-weight:500; }
.active { color:var(--td-success-color); }
form { border-top:1px solid var(--edge); padding-top:12px; }
p { margin:0 0 12px; }
label { display:flex; flex-wrap:wrap; align-items:center; gap:8px; max-width:100%; }
input { width:210px; max-width:100%; box-sizing:border-box; padding:5px 9px; border:1px solid var(--stroke); border-radius:7px; color:inherit; background:var(--soft); }
</style>
