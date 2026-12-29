<script setup>
import {siteName} from './brand.js'

import PageMotion from './PageMotion.vue'
import QqMark from './QqMark.vue'
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import Challenge from './Challenge.vue'
import { api } from './api'
import { newPasswordError, passwordHint } from './password'
import { createGateway } from './gateway'
import Console from './Console.vue'
import StartupError from './StartupError.vue'
import Admin from './admin/Admin.vue'

try {
  document.documentElement.setAttribute('theme-mode', localStorage.getItem('rustidc-appearance') === 'dark' ? 'dark' : 'light')
} catch {}
const session = shallowRef(null)
const gateway = shallowRef(null)
const startupFailed = ref(false)
const loading = ref(true), busy = ref(false), register = ref(false)
const email = ref(''), password = ref(''), name = ref(''), error = ref('')
const confirmation = ref(''), remember = ref(false)
const rememberedEmail = 'rustidc-login-email'
function readEmail() {
  try {
    email.value = localStorage.getItem(rememberedEmail) || ''
    remember.value = !!email.value
  } catch {}
}
function forgetEmail() {
  try { localStorage.removeItem(rememberedEmail) } catch {}
}
readEmail()
const admin = ref(false), login = ref(false)
// Keep a local destination while the user switches between sign-in and registration.
let destination = ''
const qqOrder = 'rustidc.qq-offer'
const productRoute = /^#\/create\/rcs\/buy\/P[a-f0-9]{32}$/i
try {
  sessionStorage.removeItem('rustidc-service-v1')
  sessionStorage.removeItem('rustidc.checkout')
} catch {}
// The provider returns to a fixed URL. Restore only a recent product selection in this tab.
function resumeProduct(user) {
  try {
    const saved = sessionStorage.getItem(qqOrder)
    if (!saved) return
    sessionStorage.removeItem(qqOrder)
    const { path, expires } = JSON.parse(saved)
    if (Date.now() >= expires || !productRoute.test(path)) return
    if (user && ['#/home','#/admin'].includes(location.hash)) history.replaceState(null,'',path)
    else if (!user && location.hash==='#/login/qq' && qq.value.pending) destination=path
  } catch {}
}
const qq = ref({}), linking = ref(false), redirecting = ref(false)
const captcha = ref(null), proof = ref(null)
const purpose = computed(() => 'auth/' + (linking.value ? 'qq/' : '') + (register.value ? 'register' : 'login'))
watch(purpose, () => { proof.value = null }, { flush: 'sync' })
async function qqLogin() {
  if(busy.value || redirecting.value) return
  redirecting.value = true
  error.value = ''
  try {
    const {url} = await api('/auth/qq/start', {})
    if (productRoute.test(destination)) {
      try { sessionStorage.setItem(qqOrder, JSON.stringify({path:destination,expires:Date.now()+300000})) } catch {}
    }
    location.assign(url)
  } catch(e) { error.value=e.message; redirecting.value=false }
}
function resetRedirect(){redirecting.value=false}
function route() {
  // Retire the guest snapshot even when only the hash changed.
  try { sessionStorage.removeItem('rustidc-guest-1') } catch {}
  redirecting.value = false
  error.value = ''
  password.value = confirmation.value = ''
  const view=location.hash.split('/')[1]
  login.value = view==='login' || view==='register'
  register.value=view==='register'
  if(!session.value) {
    if(!login.value) destination = location.hash.startsWith('#/') ? location.hash : ''
    document.title=(register.value?'注册':view==='admin'?'管理员登录':'登录')+' - ' + siteName
  }
  const result=location.hash.split('/')[2]
  linking.value=login.value && result==='qq' && !!qq.value.pending
  if(login.value && result==='failed')error.value='QQ 授权未完成或已过期，请重新授权或使用邮箱登录。'
  if(login.value && result==='qq' && !linking.value)error.value='QQ 授权已过期，请重新授权。'
  admin.value = view==='admin'
  if (login.value && session.value) {
    const next = destination || (session.value.admin ? '#/admin' : '#/home')
    destination = ''
    location.replace(next)
  }
  if (admin.value && session.value && !session.value.admin) location.replace('#/home')
}
function enter(user) {
  session.value = user
  gateway.value = user ? createGateway() : null
  password.value = ''
  error.value = ''
  route()
}
let requestVersion = 0
async function check() {
  const request = ++requestVersion
  loading.value = true
  startupFailed.value = false
  try {
    const state=await api('/auth/state')
    if (request !== requestVersion) return
    qq.value=state.qq||{}
    resumeProduct(state.user)
    enter(state.user)
  }
  catch (e) { if (request !== requestVersion) return; if (e.status === 401) enter(null); else startupFailed.value = true }
  finally { if (request === requestVersion) loading.value = false }
}
async function submit() {
  if (busy.value || redirecting.value) return
  if (!email.value.trim() || !password.value) { error.value='请输入账号和密码'; return }
  if (register.value) {
    error.value = newPasswordError(password.value)
    if (error.value) return
  }
  if (register.value && confirmation.value !== password.value) { error.value='两次输入的密码不一致，请重新确认'; return }
  if (!proof.value) { error.value='请先完成人机验证'; return }
  busy.value = true
  error.value = ''
  const submitted = captcha.value
  try {
    const body = { email: email.value.trim(), password: password.value, challenge: proof.value }
    if (register.value && name.value.trim()) body.name = name.value.trim()
    const saveEmail = !register.value && remember.value
    const user = await api('/' + purpose.value, body)
    if (saveEmail) {
      try { localStorage.setItem(rememberedEmail, body.email) } catch {}
    }
    qq.value.pending=false
    enter(user)
  } catch (e) {
    if (submitted === captcha.value) {
      error.value = e.message
      submitted?.refresh()
    }
  }
  finally { busy.value = false }
}
function locationHash(signup) { location.hash = (signup ? '#/register' : '#/login') + (linking.value?'/qq':'') }
function ended() {
  ++requestVersion
  loading.value = startupFailed.value = false
  destination = ''
  location.replace('#/login')
  register.value = false
  name.value = email.value = confirmation.value = ''
  qq.value = {}
  readEmail()
  enter(null)
}
// A history restore can bring back the previous user's DOM without re-running setup.
// Keep the mounted editor intact on a normal tab switch if the identity still matches.
async function revalidate() {
  if (document.hidden || loading.value || startupFailed.value || !session.value) return
  const request = ++requestVersion
  const user = session.value
  try {
    const state = await api('/auth/state')
    if (request !== requestVersion || user !== session.value) return
    if (!state.user) ended()
    else if (state.user.id !== user.id || state.user.admin !== user.admin) location.reload()
  } catch {
    if (request === requestVersion && user === session.value) startupFailed.value = true
  }
}
function restored(event) {
  resetRedirect()
  if (event.persisted) check()
}
function signedOut(event) {
  if (event.key === 'rustidc-signout' && event.newValue && (session.value || loading.value)) ended()
}
onMounted(() => {
  window.addEventListener('pageshow', restored)
  window.addEventListener('storage', signedOut)
  document.addEventListener('visibilitychange', revalidate)
  window.addEventListener('hashchange', route)
  window.addEventListener('session-ended', ended)
  check()
})
onUnmounted(() => {
  window.removeEventListener('pageshow', restored)
  window.removeEventListener('storage', signedOut)
  document.removeEventListener('visibilitychange', revalidate)
  window.removeEventListener('hashchange', route)
  window.removeEventListener('session-ended', ended)
})
</script>
<template>
  <template v-if="!loading">
  <StartupError v-if="startupFailed" @retry="check" />
  <main v-else-if="!session" class="auth">
    <LanguageMenu floating />
    <PageMotion :path="register?'register':'login'" panel>
      <section :key="register" class="auth-content">
        <form class="auth-card" @submit.prevent="submit">
          <header>
            <h1>{{ linking ? (register?'注册并绑定 QQ':'绑定已有账户') : register ? '注册 ' + siteName + ' 账户' : admin ? '运营后台' : '登录 ' + siteName }}</h1>
            <p v-if="linking">QQ 已授权，请在 5 分钟内{{ register?'创建账户并完成绑定':'用已有账户确认绑定' }}。</p>
            <p v-else>{{ register ? '创建个人账户，开始使用 ' + siteName + ' 服务' : admin ? '请使用管理员账户登录运营后台' : '使用 ' + siteName + ' 账户登录控制台' }}</p>
          </header>
          <div class="fields">
            <label v-if="register"><span>昵称 <small>选填</small></span>
              <t-input v-model="name" name="nickname" autocomplete="nickname" aria-label="昵称" placeholder="请输入昵称" :maxlength="32"/>
            </label>
            <label><span class="required">{{register?'邮箱':'用户名或邮箱'}}</span>
              <t-input v-model="email" name="account" :type="register?'email':'text'" autocomplete="username" :aria-label="register?'邮箱':'用户名或邮箱'" :placeholder="register?'请输入邮箱地址':'用户名或邮箱'"/>
            </label>
            <label><span class="required">密码</span>
              <t-input v-model="password" name="password" type="password" :autocomplete="register?'new-password':'current-password'" aria-label="密码" :placeholder="register?passwordHint:'请输入密码'"/>
            </label>
            <label v-if="register"><span class="required">确认密码</span>
              <t-input v-model="confirmation" name="confirmation" type="password" autocomplete="new-password" aria-label="确认密码" placeholder="请再次输入密码"/>
            </label>
            <Challenge :key="purpose" ref="captcha" v-model="proof" :purpose="purpose"
              @update:model-value="value => { if (value) error = '' }"/>
          </div>
          <div v-if="!register" class="auth-options">
            <label><input v-model="remember" type="checkbox" @change="!remember && forgetEmail()">记住账号</label>
            <a href="/docs/account/">帮助中心</a>
          </div>
          <p v-if="error" class="auth-error" role="alert">{{error}}</p>
          <t-button class="submit" type="submit" :loading="busy" :disabled="redirecting">{{ linking ? (register?'注册并绑定':'确认绑定并登录') : register ? '注册并登录' : '登录' }}</t-button>
          <template v-if="qq.enabled && !linking">
            <div class="alternative">其他登录方式</div>
            <t-button class="qq-login" type="button" theme="default" variant="outline" :disabled="busy" :loading="redirecting" @click="qqLogin">
              <template #icon><QqMark /></template>QQ 快捷登录
            </t-button>
          </template>
          <div class="auth-switch">
            <button type="button" class="link" :disabled="busy || redirecting" @click="locationHash(!register)">{{register?'已有账户，去登录':linking?'没有账户，注册并绑定':'注册新账户'}}</button>
            <a v-if="linking" href="#/login">取消绑定</a>
            <a v-else href="/">返回首页</a>
          </div>
        </form>
        <div class="auth-links"><a href="/">{{ siteName }}</a><i></i><a href="/docs/">帮助中心</a><i></i><a href="/docs/api/">API 文档</a></div>
      </section>
    </PageMotion>
  </main>
  <Admin v-else-if="admin && session.admin" :key="session.id" />
  <Console v-else :key="session.id" :gateway="gateway" />
  </template>
</template>
<style scoped>
.auth{
  --paper:#f6faf9;--card:rgb(255 255 255 / 90%);--field:#fff;--stroke:#d5e5e3;--rim:#ffffffcf;
  --auth-ink:#172033;--auth-muted:#596b82;--auth-link:var(--mint-link);--label:#34465d;
  display:grid;place-items:center;min-height:100dvh;padding:54px 16px 42px;
  background:radial-gradient(ellipse at 15% 15%,#39c5bb33,transparent 50%),
    radial-gradient(ellipse at 85% 85%,#25c99c24,transparent 50%),var(--paper);
  font-family:-apple-system,BlinkMacSystemFont,"Helvetica Neue","PingFang SC","Microsoft YaHei",sans-serif;
}
:global([theme-mode="dark"] .auth){
  --paper:#090e10;--card:rgb(19 29 30 / 94%);--field:#1b292b;--stroke:#394b4b;--rim:#2a4141;
  --auth-ink:#f1f5ff;--auth-muted:#bfcee2;--label:#dfe9ff;
}
.auth :deep(.languageTrigger.floating){background:var(--card);color:var(--auth-ink);border-color:var(--stroke);box-shadow:none}
.auth-content{width:min(420px,100%);min-width:0}
.auth-card{
  padding:30px;background:var(--card);color:var(--auth-ink);
  border:1px solid var(--rim);border-radius:16px;box-shadow:0 18px 56px #1438301a;
  backdrop-filter:blur(24px);-webkit-backdrop-filter:blur(24px);
}
header{text-align:center;margin-bottom:24px}
h1{font-size:25px;font-weight:700;line-height:30px}
header p,.auth-error{margin-top:8px;color:var(--auth-muted);font-size:14px;line-height:1.6}
.fields{display:grid;gap:19px;min-width:0;margin-bottom:20px}
.fields label{display:grid;gap:8px;min-width:0;color:var(--label);font-weight:600;font-size:14px;line-height:20px}
.required:before{content:"*";margin-right:4px;color:#ed5157;font-weight:400}
.fields small{color:var(--auth-muted);margin-left:5px;font-weight:400}
.fields :deep(.t-input),.auth-card :deep(.t-button){width:100%;height:40px;font-size:14px;border-radius:8px;font-weight:400}
.fields :deep(.t-input){padding-inline:11px;background:var(--field);color:var(--auth-ink)}
.fields :deep(.t-input:not(:hover,:focus-within)){border-color:var(--stroke)}
.fields :deep(input::placeholder){color:#9ba9bc}
.fields :deep(.t-input:focus-within){border-color:#70bfb1;box-shadow:0 0 0 2px #168a7d16}
.auth-switch,.auth-links,.auth-options,.alternative{display:flex;gap:10px;align-items:center;justify-content:space-between;font-size:13px;line-height:21px;color:var(--auth-muted)}
.auth-switch{flex-wrap:wrap;margin-top:18px}
.auth-options{margin:0 0 20px}
.auth-options label{display:flex;align-items:center;gap:7px;cursor:pointer;color:var(--label);font-size:14px}
.auth-options input{width:15px;height:15px;margin:0;accent-color:var(--auth-link)}
.auth-card a,.auth-switch .link{font-size:13px;color:var(--auth-link);text-decoration:none}
.auth-error{color:var(--td-error-color);margin:0 0 12px}
.auth-card .submit{
  --td-brand-color:var(--mint-solid);--td-brand-color-hover:var(--mint-hover);--td-brand-color-active:var(--mint-active);
  --action-text:#fff;
}
.auth-card .submit.t-button:not(.t-is-disabled){box-shadow:0 3px 8px #0675671a}
.alternative{margin:14px 0;color:var(--auth-ink)}
.alternative:before,.alternative:after{content:"";flex:1;height:1px;background:var(--stroke)}
.auth-card .qq-login{height:35px;border-color:var(--stroke);background:var(--field);color:var(--label);font-weight:550}
.auth-card .qq-login :deep(svg){font-size:20px!important}
.auth-card .qq-login:hover{border-color:#7abdb5;color:var(--auth-link)}
.auth-links{justify-content:center;margin-top:20px;gap:13px;font-size:12px}
.auth-links i{height:10px;width:1px;background:var(--auth-muted);opacity:.5}
.auth-links a{color:inherit;text-decoration:none}
.auth a:hover,.auth-switch .link:hover{text-decoration:underline;text-underline-offset:4px}
@media(max-width:480px){
  .auth{padding:68px 16px 24px}
  .auth-card{padding:23px 20px}
  h1{font-size:22px}
  .fields{gap:15px}
  .fields :deep(input.t-input__inner){font-size:16px}
}
</style>
