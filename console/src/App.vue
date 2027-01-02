<script setup>
import {siteName as defaultSiteName} from './brand.js'
import { localizedEntry } from './i18n/languages'
import PageMotion from './PageMotion.vue'
import QqMark from './QqMark.vue'
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import Challenge from './Challenge.vue'
import { api, clearImpersonationState, shareSite } from './api'
import { newPasswordError, passwordHint } from './password'
import { createGateway } from './gateway'
import Console from './Console.vue'
import StartupError from './StartupError.vue'
import BrandLogo from './BrandLogo.vue'


import SectionTabs from './SectionTabs.vue'

const dark = ref(false)
function applyTheme() {
  document.documentElement.setAttribute('theme-mode', dark.value ? 'dark' : 'light')
}
try { dark.value = localStorage.getItem('rustidc-appearance') === 'dark' } catch {}
applyTheme()
function toggleTheme() {
  dark.value = !dark.value
  applyTheme()
  try { localStorage.setItem('rustidc-appearance', dark.value ? 'dark' : 'light') } catch {}
}
const site = shallowRef({}), agreements = shallowRef([]), agreement = shallowRef(null)
const accepted = shallowRef(false), agreementsLoading = shallowRef(false)
const agreementFailed=shallowRef(false)
const consentPending = computed(() => agreementFailed.value || agreementsLoading.value || (agreements.value.length && !accepted.value))
const titles = {tos:'服务条款',privacy:'隐私政策',refund:'退款规则'}
const highlights = [
  ['Server','管理实例','开关机、重装系统和重置密码'],
  ['Wallet','账单与流水','余额、续费和每笔收支'],
  ['Service','工单中心','提交问题，随时查看进度'],
]
const brand = computed(() => site.value.siteName || defaultSiteName)
const registrationClosed = computed(() => site.value.registrationOpen === false)
async function loadSite() {
  try {
    site.value = await api('/public/site')
    if (!session.value) updateTitle()
  } catch { agreementFailed.value=true }
  return site.value
}
async function loadAgreements() {
  agreementFailed.value=false
  const settings=loadSite()
  shareSite(settings)
  agreementsLoading.value = true
  accepted.value = false
  agreements.value = []
  try {
    const rows = await api('/public/agreements')
    if (!Array.isArray(rows)) throw Error()
    const active = rows.filter(a => a?.active !== false)
    if (active.some(a=>!a?.id || !a.body)) throw Error()
    agreements.value = active
  } catch { agreementFailed.value=true } finally { await settings; agreementsLoading.value = false }
}
function updateTitle() {
  document.title = (register.value ? '注册' : '登录') + ' - ' + brand.value
}
const session = shallowRef(null)
const gateway = shallowRef(null)
const startupFailed = ref(false)
const loading = ref(true), busy = ref(false), register = ref(false)
const email = ref(''), password = ref(''), name = ref(''), error = ref('')
const confirmation = ref(''), remember = ref(false)
const mfaRequired = ref(false), totpCode = ref('')
const resetStep = ref(0), resetEmail = ref(''), resetCode = ref(''), notice = ref('')
let authView = 0
function showStep(step) {
  clearCode()
  authView++
  if (step === 1 && !resetStep.value) resetEmail.value = email.value.includes('@') ? email.value.trim() : ''
  resetStep.value = step
  mfaRequired.value = false
  totpCode.value = resetCode.value = password.value = confirmation.value = ''
  error.value = notice.value = ''
  proof.value = null
}
async function recover() {
  if (busy.value) return
  const sending = resetStep.value === 1
  const address = resetEmail.value.trim()
  if (sending && !address) { error.value='请输入邮箱地址'; return }
  if (sending && !proof.value) { error.value='请先完成人机验证'; return }
  if (!sending) {
    if (!/^[0-9]{6}$/.test(resetCode.value)) { error.value='请输入 6 位邮箱验证码'; return }
    error.value = newPasswordError(password.value)
    if (error.value) return
    if (confirmation.value !== password.value) { error.value='两次输入的密码不一致，请重新确认'; return }
  }
  busy.value = true
  error.value = ''
  const view = authView
  try {
    if (sending) {
      const result = await api('/auth/password/reset-code', {email:address, challenge:proof.value})
      if (view !== authView) return
      showStep(2)
      notice.value = result.message || '若邮箱已注册且状态正常，验证码已发送，请在 10 分钟内查收。'
    } else {
      await api('/auth/password/reset', {email:address, code:resetCode.value, newPassword:password.value})
      if (view !== authView) return
      showStep(0)
      email.value = address
      notice.value = '密码已重置，请使用新密码登录。'
    }
  } catch (e) {
    if (view !== authView) return
    error.value = e.message
    if (sending) captcha.value?.refresh()
  } finally { busy.value = false }
}
const referralKey='rustidc.referral'
const refCode=ref('')
let source='', captured=''
try {
  const saved=JSON.parse(sessionStorage.getItem(referralKey)||'{}')
  refCode.value=saved.refCode||''
  source=saved.source||''
} catch {}
function captureReferral(){
  const hash=new URLSearchParams(location.hash.split('?')[1]||'')
  const query=new URLSearchParams(location.search)
  if(captured && !hash.has('ref') && !hash.has('s'))return
  const code=(hash.get('ref')??query.get('ref')??'').trim()
  const tag=(hash.get('s')??query.get('s')??'').trim()
  const signature=JSON.stringify([code,tag])
  if((!code&&!tag)||signature===captured)return
  captured=signature
  if(code)refCode.value=code
  source=tag
  try { sessionStorage.setItem(referralKey,JSON.stringify({refCode:refCode.value,source})) } catch {}
}
captureReferral()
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
const login = ref(false)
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
    if (user && location.hash==='#/home') history.replaceState(null,'',path)
    else if (!user && location.hash==='#/login/qq' && qq.value.pending) destination=path
  } catch {}
}
const qq = ref({}), linking = ref(false), redirecting = ref(false)
const captcha = ref(null), proof = ref(null)
const submitPath = computed(() => 'auth/' + (linking.value ? 'qq/' : '') + (register.value ? 'register' : 'login'))
const loginTab = ref(0), emailCode = ref(''), sending = ref(false), countdown = ref(0), sent = ref(false)
const canChooseLogin = computed(() => !register.value && !linking.value && !resetStep.value && site.value.emailCodeLoginEnabled === true)
const codeLogin = computed(() => canChooseLogin.value && loginTab.value === 1)
const codeRegister = computed(() => register.value && site.value.requireEmailVerifyOnRegister === true)
const useCode = computed(() => codeLogin.value || codeRegister.value)
const purpose = computed(() => codeRegister.value ? 'auth/register-code' : codeLogin.value ? 'auth/login-code' : submitPath.value)
let timer, sendVersion = 0
function clearCode() {
  sendVersion++
  clearInterval(timer)
  countdown.value = 0
  sending.value = sent.value = false
  emailCode.value = ''
}
watch(loginTab, () => showStep(0), {flush:'sync'})
watch(email, () => {
  if (useCode.value) {
    emailCode.value = notice.value = ''
    sent.value = false
  }
})
async function requestCode() {
  if (sending.value || countdown.value || busy.value || !useCode.value) return
  const address = email.value.trim()
  if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(address)) { error.value='请输入有效邮箱'; return }
  if (!proof.value) { error.value='请先完成人机验证再获取邮箱验证码'; return }
  const version = ++sendVersion
  sending.value = true
  error.value = notice.value = ''
  try {
    await api(codeLogin.value ? '/auth/login/email-code' : '/auth/register/email-code', {email:address, challenge:proof.value})
    if (version !== sendVersion) return
    sent.value = true
    proof.value = null
    emailCode.value = ''
    countdown.value = 60
    const end = Date.now()+60000
    timer = setInterval(() => {
      countdown.value = Math.max(0, Math.ceil((end-Date.now())/1000))
      if (!countdown.value) clearInterval(timer)
    }, 1000)
  } catch (e) {
    if (version !== sendVersion) return
    error.value = e.message
    captcha.value?.refresh()
  } finally {
    if (version === sendVersion) sending.value = false
  }
}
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
function redirectLegacyDocs() {
  if (!/^#\/developer\/docs\/?(?:\?|$)/.test(location.hash)) return false
  location.replace('/docs/api/')
  return true
}
function route() {
  if (redirectLegacyDocs()) return
  // Retire the guest snapshot even when only the hash changed.
  try { sessionStorage.removeItem('rustidc-guest-1') } catch {}
  loginTab.value = 0
  clearCode()
  dark.value = document.documentElement.getAttribute('theme-mode') === 'dark'
  redirecting.value = false
  error.value = ''
  if (resetStep.value) showStep(0)
  else {
    authView++
    mfaRequired.value = false
    notice.value = totpCode.value = password.value = confirmation.value = ''
  }
  if(!session.value)captureReferral()
  const [,view,result]=location.hash.split('?')[0].split('/')
  login.value = view==='login' || view==='register'
  accepted.value=false
  register.value=view==='register'
  if(!session.value) {
    if(!login.value) destination = location.hash.startsWith('#/') ? location.hash : ''
    agreement.value = null
  }
  linking.value=login.value && result==='qq' && !!qq.value.pending
  if(login.value && result==='failed')error.value='QQ 授权未完成或已过期，请重新授权或使用邮箱登录。'
  if(login.value && result==='qq' && !linking.value)error.value='QQ 授权已过期，请重新授权。'

  if (!session.value) updateTitle()
  if (login.value && session.value) {
    const next = destination || localizedEntry(session.value.workspace) || '#/home'
    destination = ''
    location.replace(next)
  }
  const target=localizedEntry(session.value?.workspace)
  if(target&&view===target.split('#/')[1]) location.replace(target+location.hash.slice(location.hash.indexOf(view)+view.length))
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
    const state=await api('/auth/state').catch(e => e.status === 401 ? Promise.reject(e)
      : new Promise(done => setTimeout(done, 1500)).then(() => api('/auth/state')))
    if (request !== requestVersion) return
    qq.value=state.qq||{}
    // A partial pending OAuth snapshot only supports the auth flow.
    const authOnly = state.qq?.pending && typeof state.qq.linked !== 'boolean' && !state.user
    if (authOnly) shareSite(Promise.resolve({}))
    else loadAgreements()
    resumeProduct(state.user)
    enter(state.user)
  }
  catch (e) { if (request !== requestVersion) return; if (e.status === 401) enter(null); else startupFailed.value = true }
  finally { if (request === requestVersion) loading.value = false }
}
async function submit() {
  if (busy.value || redirecting.value || (register.value && (consentPending.value || registrationClosed.value || site.value.maintenanceMode))) return
  if (sending.value) return
  if (useCode.value && !email.value.trim()) { error.value='请输入有效邮箱'; return }
  if (useCode.value && !/^\d{6}$/.test(emailCode.value)) { error.value='请输入 6 位邮箱验证码'; return }
  if (!email.value.trim() || (!codeLogin.value && !password.value)) { error.value='请输入账号和密码'; return }
  notice.value = ''
  if (mfaRequired.value && !totpCode.value.trim()) { error.value='请输入管理员二次动态码或恢复码'; return }
  if (register.value) {
    error.value = newPasswordError(password.value)
    if (error.value) return
  }
  if (register.value && confirmation.value !== password.value) { error.value='两次输入的密码不一致，请重新确认'; return }
  if (!useCode.value && !proof.value) { error.value='请先完成人机验证'; return }
  busy.value = true
  error.value = ''
  const submitted = captcha.value, view = authView
  try {
    const body = { email: email.value.trim() }
    if (codeLogin.value) body.code = emailCode.value
    else body.password = password.value
    if (codeRegister.value) body.emailCode = emailCode.value
    if (!useCode.value) body.challenge = proof.value
    if (mfaRequired.value) body.totpCode = totpCode.value.trim()
    if (register.value && name.value.trim()) body.name = name.value.trim()
    if(register.value){
      if(agreements.value.length)body.acceptedAgreementIds=agreements.value.map(a=>a.id)
      if(refCode.value.trim())body.refCode=refCode.value.trim()
      if(source)body.source=source
    }
    const saveEmail = !register.value && remember.value
    const user = await api(codeLogin.value ? '/auth/login/email' : '/' + submitPath.value, body)
    if(register.value){
      refCode.value=source=''
      try { sessionStorage.removeItem(referralKey) } catch {}
    }
    if (saveEmail) {
      try { localStorage.setItem(rememberedEmail, body.email) } catch {}
      // Only offer verified passwords to the browser's own credential store.
      if (body.password && window.PasswordCredential && navigator.credentials?.store) {
        try {
          const credential = new PasswordCredential({ id: body.email, password: body.password })
          navigator.credentials.store(credential).catch(() => {})
        } catch { /* Password saving may be disabled by browser policy. */ }
      }
    }
    qq.value.pending=false
    enter(user)
  } catch (e) {
    if ((useCode.value || submitted === captcha.value) && view === authView) {
      if (!register.value && (e.code === 'MFA_REQUIRED' || e.details?.mfaRequired)) mfaRequired.value = true
      if (register.value && e.code === 'AGREEMENT_REQUIRED') loadAgreements()
      if (e.code === 'MFA_INVALID') totpCode.value = ''
      error.value = e.message
      if (!useCode.value) submitted?.refresh()
    }
  }
  finally { busy.value = false }
}
function locationHash(signup) { location.hash = (signup ? '#/register' : '#/login') + (linking.value?'/qq':'') }
function ended() {
  clearImpersonationState()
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
    else session.value=state.user
  } catch (e) {
    // A network blip must not replace the page (and anything typed in it); the next return retries.
    if (e.status === 401 && request === requestVersion && user === session.value) ended()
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
  if (redirectLegacyDocs()) return
  window.addEventListener('pageshow', restored)
  window.addEventListener('storage', signedOut)
  document.addEventListener('visibilitychange', revalidate)
  window.addEventListener('hashchange', route)
  window.addEventListener('session-ended', ended)
  check()
})
onUnmounted(() => {
  clearCode()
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
    <div class="auth-top">
      <a class="auth-logo" href="/"><BrandLogo full>{{brand}}</BrandLogo></a>
      <div class="auth-tools">
        <LanguageMenu />
        <button type="button" class="auth-theme-btn" :aria-label="dark?'切换到日间模式':'切换到夜间模式'" @click="toggleTheme">
          <Glyph :n="dark ? 'Sunny' : 'Moon'"/>
        </button>
      </div>
    </div>
    <div class="auth-frame">
    <aside class="auth-side">
      <h2>一个控制台，管理全部云资源</h2>
      <div class="auth-mock" aria-hidden="true">
        <div><i></i><b></b><i></i></div><div><i></i><b></b><i></i><svg viewBox="0 0 36 36"><circle cx="18" cy="18" r="14"/><circle cx="18" cy="18" r="14" pathLength="100" stroke-dasharray="68 100"/></svg></div>
        <section><p v-for="n in 3" :key="n"><Glyph n="Server"/><i></i><em></em></p></section>
      </div>
      <ul><li v-for="[icon,title,text] in highlights" :key="icon"><Glyph :n="icon"/><span><strong>{{title}}</strong>{{text}}</span></li></ul>
    </aside>
    <PageMotion :path="register?'register':'login'" panel>
      <section :key="register" class="auth-content">
        <form v-if="resetStep" class="auth-card" @submit.prevent="recover">
          <header><h1>{{resetStep===1?'找回密码':'设置新密码'}}</h1>
            <p role="status">{{notice || '请输入注册时使用的邮箱地址'}}</p>
          </header>
          <div class="fields">
            <template v-if="resetStep===1">
              <label>邮箱<t-input v-model="resetEmail" type="email" autocomplete="email" placeholder="请输入邮箱地址" :disabled="busy"/></label>
              <Challenge ref="captcha" v-model="proof" purpose="reset" class="guest"/>
            </template>
            <template v-else>
              <label>邮箱验证码<t-input v-model="resetCode" name="code" inputmode="numeric" autocomplete="one-time-code" :maxlength="6" placeholder="请输入 6 位验证码"/></label>
              <label>新密码<t-input v-model="password" name="newPassword" type="password" autocomplete="new-password" :placeholder="passwordHint"/></label>
              <label>确认新密码<t-input v-model="confirmation" type="password" autocomplete="new-password" placeholder="请再次输入新密码"/></label>
            </template>
          </div>
          <p v-if="error" class="auth-error" role="alert">{{error}}</p>
          <t-button class="submit" type="submit" :loading="busy">{{resetStep===1?'发送验证码':'重置密码'}}</t-button>
          <div class="auth-switch">
            <button type="button" class="link" :disabled="busy" @click="showStep(0)">返回登录</button>
            <button v-if="resetStep===2" type="button" class="link" :disabled="busy" @click="showStep(1)">重新获取验证码</button>
          </div>
        </form>
        <form v-else class="auth-card" @submit.prevent="submit">
          <nav class="sectionTabs auth-mode" :aria-label="linking?'绑定 QQ':'登录或注册'">
            <button v-for="(label,i) in linking?['绑定已有账户','注册并绑定']:['登录','注册']" :key="label" type="button" :class="{active:register===!!i}" :aria-current="register===!!i||undefined" :disabled="busy || redirecting" @click="locationHash(!!i)">{{label}}</button>
          </nav>
          <header>
            <h1>{{ linking ? (register?'注册并绑定 QQ':'绑定已有账户') : register ? '注册'+brand : '登录 ' + brand }}</h1>
            <p v-if="linking">QQ 已授权，请在 5 分钟内{{ register?'创建账户并完成绑定':'用已有账户确认绑定' }}。</p>
            <p v-else>{{ register ? '注册后即可订购和管理云产品' : '登录后可管理实例、账单和工单' }}</p>
          </header>
          <SectionTabs v-if="canChooseLogin" :model-value="loginTab" :items="['密码登录','邮箱验证码登录']" @update:model-value="value => { if (!busy) loginTab = value }"/>
          <aside v-if="site.maintenanceMode" class="maintenance" role="status"><strong>系统维护中</strong>{{site.maintenanceMessage || '请稍后再试'}}</aside>
          <p v-if="register && registrationClosed" class="auth-error" role="status">当前暂未开放自助注册</p>
          <p v-if="notice" role="status" class="loginNotice">{{notice}}</p>
          <div class="fields">
            <label v-if="register"><span>昵称 <small>选填</small></span>
              <t-input v-model="name" name="nickname" autocomplete="nickname" aria-label="昵称" placeholder="请输入昵称" :maxlength="32"/>
            </label>
            <label><span class="required">{{(register || codeLogin)?'邮箱':'用户名或邮箱'}}</span>
              <t-input v-model="email" name="account" :disabled="sending" :type="(register || codeLogin)?'email':'text'" autocomplete="username" :aria-label="(register || codeLogin)?'邮箱':'用户名或邮箱'" :placeholder="(register || codeLogin)?'请输入邮箱地址':'用户名或邮箱'"/>
            </label>
            <template v-if="useCode">
              <Challenge v-if="!countdown" :key="purpose" ref="captcha" v-model="proof" :purpose="purpose"/>
              <p v-else-if="sent" class="sent" role="status">请查收邮箱验证码</p>
              <div class="email-code">
                <label for="authEmailCode"><span class="required">邮箱验证码</span></label>
                <div>
                  <input id="authEmailCode" :value="emailCode" @input="event => { emailCode = event.target.value = event.target.value.replace(/\D/g,'') }" name="emailCode" inputmode="numeric" autocomplete="one-time-code" :maxlength="6" aria-label="邮箱验证码" placeholder="6 位邮箱验证码"/>
                  <button type="button" :disabled="sending || busy || countdown > 0 || (register && (registrationClosed || site.maintenanceMode))" @click="requestCode">
                    <template v-if="countdown">{{countdown}}s <span>后重发</span></template>
                    <template v-else>{{sent?'重新发送':'获取验证码'}}</template>
                  </button>
                </div>
              </div>
            </template>
            <label v-if="!codeLogin"><span class="required">密码</span>
              <t-input v-model="password" name="password" type="password" :autocomplete="register?'new-password':'current-password'" aria-label="密码" :placeholder="register?passwordHint:'请输入密码'"/>
            </label>
            <label v-if="register"><span class="required">确认密码</span>
              <t-input v-model="confirmation" name="confirmation" type="password" autocomplete="new-password" aria-label="确认密码" placeholder="请再次输入密码"/>
            </label>
            <t-input v-if="register" v-model="refCode" name="refCode" autocomplete="off" :maxlength="24"
              aria-label="邀请码 / 优惠码（选填）" placeholder="邀请码 / 优惠码（选填）"/>
            <label v-if="mfaRequired"><span class="required">管理员二次动态码 / 恢复码</span>
              <t-input v-model="totpCode" name="totpCode" autocomplete="one-time-code" placeholder="请输入动态码或恢复码"/>
            </label>
            <Challenge v-if="!useCode" :key="purpose" ref="captcha" v-model="proof" :purpose="purpose"
              @update:model-value="value => { if (value) error = '' }"/>
          </div>
          <div v-if="!register" class="auth-options">
            <label><input v-model="remember" type="checkbox" @change="!remember && forgetEmail()">{{codeLogin?'记住账号':'记住密码'}}</label>
            <button v-if="!linking" type="button" class="link" :disabled="busy || redirecting" @click="showStep(1)">忘记密码？</button>
          </div>
          <p v-if="error" class="auth-error" role="alert">{{error}}</p>
          <button v-if="register && agreementFailed" type="button" class="link" :disabled="agreementsLoading" @click="loadAgreements">协议信息加载失败，点击重试</button>
          <label v-else-if="register && agreements.length" class="auth-consent"><input type="checkbox" required v-model="accepted">我已阅读并同意以下注册协议</label>
          <nav v-if="register && agreements.length" class="auth-terms" aria-label="注册协议">
            <button type="button" v-for="a in agreements" :key="a.id" class="link" @click="agreement=a">{{titles[a.kind]||a.title}}</button>
          </nav>
          <t-button class="submit" type="submit" :loading="busy" :disabled="sending || redirecting || (register && (consentPending || registrationClosed || site.maintenanceMode))">{{ linking ? (register?'注册并绑定':'确认绑定并登录') : register ? '注册并登录' : '登录' }}</t-button>
          <template v-if="qq.enabled && !linking">
            <div class="alternative">其他登录方式</div>
            <t-button class="qq-login" type="button" theme="default" variant="outline" :disabled="busy" :loading="redirecting" @click="qqLogin">
              <template #icon><QqMark /></template>QQ 快捷登录
            </t-button>
          </template>
          <div v-if="linking" class="auth-switch"><a href="#/login">取消绑定</a></div>
        </form>
      </section>
    </PageMotion>
    </div>
    <div class="auth-links"><a href="/">返回首页</a><i></i><a href="/docs/">帮助中心</a><i></i><a href="/docs/api/">API 文档</a><template v-if="site.icpNumber"><i></i><span>{{site.icpNumber}}</span></template></div>
    <t-dialog v-if="agreement" visible header="协议详情" width="min(620px,94vw)" placement="center" :footer="false" @close="agreement=null">
      <article class="agreement" translate="no"><strong>{{agreement.title}} · {{agreement.versionTag}}</strong><p>{{agreement.body}}</p></article>
    </t-dialog>
  </main>

  <Console v-else :key="session.id" :gateway="gateway" :session="session" />
  </template>
</template>
<style scoped>
.auth{
  --page:#f3f4f6;--tile:#f3f5f7;--sheet-shadow:0 1px 2px rgb(22 29 38 / 4%),0 12px 36px -16px rgb(22 29 38 / 14%);
  display:flex;flex-direction:column;align-items:center;min-height:100dvh;padding:0 20px 22px;
  background:var(--page);color:var(--ink);font-family:var(--td-font-family);
}
:global([theme-mode="dark"] .auth){--page:#121316;--tile:#292b30;--sheet-shadow:0 1px 2px #0005}
.auth-top{display:flex;align-items:center;justify-content:space-between;gap:12px;width:min(1080px,100%);min-height:84px}
.auth-logo{display:block;width:max-content;font-size:22px;font-weight:700;color:var(--ink);text-decoration:none}
.auth-logo :deep(.logoArt.full svg){height:56px}
.auth-tools{display:flex;align-items:center;gap:8px}
.auth-tools :deep(.languageTrigger),.auth-theme-btn{height:36px;border-radius:10px;background:var(--surface);border:1px solid var(--edge);color:var(--ink)}
.auth-tools :deep(.languageTrigger){padding:0 11px}
.auth-theme-btn{display:grid;place-items:center;width:36px;font-size:17px}
.auth-theme-btn:hover{background:var(--tile)}
.auth-frame{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,440px);width:min(1080px,100%);margin:auto 0;padding:14px;border-radius:26px;background:var(--surface);box-shadow:var(--sheet-shadow)}
:global([theme-mode="dark"] .auth-frame){border:1px solid var(--edge)}
.auth-side{display:flex;flex-direction:column;justify-content:center;gap:26px;padding:34px 38px;border-radius:18px;
  background:radial-gradient(ellipse at 90% 0,var(--mint-wash),transparent 55%),var(--tile)}
.auth-side h2{font-size:25px;line-height:1.4;font-weight:700;letter-spacing:-.01em;text-wrap:balance}
.auth-side ul{list-style:none;margin:0;padding:0;display:grid;gap:14px}
.auth-side li{display:flex;align-items:center;gap:14px;font-size:13px;line-height:20px;color:var(--mute)}
.auth-side li>svg{box-sizing:content-box;flex:none;font-size:18px;padding:11px;border-radius:50%;background:var(--surface);color:var(--ink);box-shadow:0 1px 2px rgb(22 29 38 / 6%)}
.auth-side strong{display:block;font-size:15px;font-weight:620;color:var(--ink);line-height:22px}
/* A miniature of the console overview, drawn with placeholders only. */
.auth-mock{display:grid;grid-template-columns:1fr 1.25fr;gap:10px;--bar:var(--edge)}
.auth-mock>*{position:relative;padding:14px 16px;border-radius:14px;background:var(--surface);box-shadow:0 1px 2px rgb(22 29 38 / 5%)}
.auth-mock i,.auth-mock b,.auth-mock em{display:block;height:7px;border-radius:4px;background:var(--bar)}
.auth-mock>div i:first-child{width:36%}
.auth-mock>div b{width:58%;height:15px;border-radius:6px;margin:11px 0;background:var(--ink);opacity:.88}
.auth-mock>div i:last-of-type{width:46%}
.auth-mock>div:nth-child(2) b{width:38%}
.auth-mock>div:nth-child(2) i:last-of-type{width:28%}
.auth-mock div svg{position:absolute;right:16px;top:50%;width:52px;height:52px;margin-top:-26px;fill:none;stroke:var(--edge);stroke-width:5;transform:rotate(-90deg)}
.auth-mock circle+circle{stroke:var(--mint-line);stroke-linecap:round}
.auth-mock section{grid-column:1/-1;padding-block:5px}
.auth-mock p{display:flex;align-items:center;gap:12px;height:36px}
.auth-mock p+p{border-top:1px solid var(--edge)}
.auth-mock p>svg{font-size:16px;color:var(--sub)}
.auth-mock p i{width:34%}
.auth-mock p:nth-child(2) i{width:26%}
.auth-mock p:nth-child(3) i{width:41%}
.auth-mock em{margin-left:auto;width:42px;height:16px;border-radius:8px;background:color-mix(in srgb,var(--mint-line) 20%,var(--surface))}
.auth-content{overflow-wrap:anywhere;min-width:0;display:flex;flex-direction:column;justify-content:center;min-height:100%}
.auth-card{padding:26px 34px 22px 42px;color:var(--ink)}
.auth-card .sectionTabs{display:flex;position:static;margin-bottom:22px;border-radius:12px}
.auth-card .sectionTabs :deep(button),.auth-mode button{flex:1;min-height:36px;border-radius:9px;font-size:14px}
.auth-card header+.sectionTabs{margin-bottom:16px;padding:0;gap:6px;border:0;background:none}
.auth-card header+.sectionTabs :deep(button){flex:none;min-height:32px;padding:0 14px}
.auth-card header+.sectionTabs :deep(button[aria-selected=true]){background:var(--tile);box-shadow:none}
header{margin-bottom:20px}
h1{font-size:24px;font-weight:700;line-height:32px}
header p,.auth-error{margin-top:4px;color:var(--mute);font-size:14px;line-height:1.6}
.fields{display:grid;grid-template-columns:minmax(0,1fr);gap:16px;min-width:0;margin-bottom:16px}
.fields label{display:grid;gap:7px;min-width:0;color:var(--ink);font-weight:550;font-size:14px;line-height:20px}
.required:before{content:"*";margin-right:4px;color:#ed5157;font-weight:400}
.fields small{color:var(--mute);margin-left:5px;font-weight:400}
.fields :deep(.t-input),.auth-card :deep(.t-button){width:100%;height:42px;font-size:14px;border-radius:11px;font-weight:500}
.fields :deep(.t-input){padding-inline:13px;background:var(--surface);color:var(--ink)}
.fields :deep(.t-input:not(:hover,:focus-within)){border-color:var(--stroke)}
.fields :deep(input::placeholder),.email-code input::placeholder{color:#9aa1ac}
.fields :deep(.t-input:focus-within),.email-code input:focus{border-color:var(--mint-line);box-shadow:0 0 0 3px color-mix(in srgb,var(--mint-line) 14%,transparent);outline:none}
.email-code>div{display:grid;grid-template-columns:minmax(0,1fr) minmax(108px,38%);gap:10px;margin-top:7px}
.email-code input{min-width:0;height:42px;padding:0 13px;background:var(--surface);color:var(--ink);border:1px solid var(--stroke);border-radius:11px;font-size:14px}
.email-code button,.sent{padding:6px 10px;border:1px solid var(--stroke);border-radius:11px;background:var(--surface);color:var(--ink);font-size:13px;font-weight:550;overflow-wrap:anywhere}
.email-code button:enabled:hover{background:var(--tile)}
.email-code button:disabled{color:var(--mute);cursor:default}
.sent{padding:11px 13px;color:var(--mint-link);background:var(--mint-wash);border-color:transparent}
.maintenance{display:grid;gap:4px;padding:13px 15px;border-radius:12px;background:var(--tile);margin-bottom:16px;font-size:14px}
.maintenance strong,.auth-error{color:#d54941}
:global(:root[theme-mode="dark"] .auth :is(.maintenance strong,.auth-error)){color:#f87171}
.auth-error{margin:0 0 12px}
.auth-options{display:flex;align-items:center;justify-content:space-between;gap:10px;margin:0 0 18px;font-size:14px}
.auth-options label,.auth-consent{display:flex;align-items:center;gap:8px;cursor:pointer;color:var(--sub);font-size:14px}
.auth-options input,.auth-consent input{width:16px;height:16px;margin:0;accent-color:var(--mint-solid)}
.auth-card .link,.auth-switch a{font-size:13px;color:var(--mint-link);text-decoration:none}
.auth-card .link:hover,.auth-switch a:hover,.auth-links a:hover{text-decoration:underline;text-underline-offset:4px}
.auth-terms{display:flex;flex-wrap:wrap;gap:6px 14px;margin:7px 0 16px 24px}
.auth-switch{display:flex;flex-wrap:wrap;gap:10px;justify-content:space-between;margin-top:16px}
.loginNotice{color:var(--mint-link);font-size:13px;margin-bottom:14px}
.alternative{display:flex;align-items:center;gap:12px;margin:16px 0 14px;font-size:13px;color:var(--mute)}
.alternative:before,.alternative:after{content:"";flex:1;height:1px;background:var(--edge)}
.auth-card .qq-login :deep(svg){font-size:20px!important}
.agreement{overflow-wrap:anywhere;max-height:65dvh;overflow:auto;color:var(--ink);line-height:1.8}
.agreement p{white-space:pre-wrap;margin-top:12px}
.auth-links{display:flex;flex-wrap:wrap;align-items:center;justify-content:center;gap:8px 14px;margin-top:22px;font-size:13px;color:var(--mute)}
.auth-links i{height:10px;width:1px;background:var(--stroke)}
.auth-links a{color:inherit;text-decoration:none}
@media(max-width:920px){
  .auth-frame{grid-template-columns:minmax(0,1fr);width:min(460px,100%);padding:0;border-radius:22px}
  .auth-top{width:min(460px,100%)}
  .auth-side{display:none}
  .auth-card{padding:26px 28px}
}
@media(max-width:480px){
  .auth{padding:0 12px 20px}
  .auth-top{min-height:72px;padding-inline:4px}
  .auth-logo :deep(.logoArt.full svg){height:46px}
  .auth-frame{margin:0}
  .auth-card{padding:18px}
  .auth-card .sectionTabs{margin-bottom:18px}
  h1{font-size:21px;line-height:28px}
  .fields :deep(input.t-input__inner),.email-code input{font-size:16px}
  .auth-links{gap:6px 18px}
  .auth-links i{display:none}
}
</style>
