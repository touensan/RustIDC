<script setup>
import {siteName as defaultSiteName} from './brand.js'
import PageMotion from './PageMotion.vue'
import QqMark from './QqMark.vue'
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import Challenge from './Challenge.vue'
import { api, clearImpersonationState, shareSite } from './api'
import { newPasswordError, passwordHint } from './password'
import { createGateway } from './gateway'
import Console from './Console.vue'
import StartupError from './StartupError.vue'
import Admin from './admin/Admin.vue'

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
  document.title = (register.value ? '注册' : admin.value ? '管理员登录' : '登录') + ' - ' + brand.value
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
const submitPath = computed(() => 'auth/' + (linking.value ? 'qq/' : '') + (register.value ? 'register' : 'login'))
const loginTab = ref(0), emailCode = ref(''), sending = ref(false), countdown = ref(0), sent = ref(false)
const canChooseLogin = computed(() => !register.value && !admin.value && !linking.value && !resetStep.value && site.value.emailCodeLoginEnabled === true)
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
  admin.value = view==='admin'
  if (!session.value) updateTitle()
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
    <div class="auth-tools">
      <LanguageMenu />
      <button type="button" class="auth-theme-btn" :aria-label="dark?'切换到日间模式':'切换到夜间模式'" @click="toggleTheme">
        <Glyph :n="dark ? 'Sunny' : 'Moon'"/>
      </button>
    </div>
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
          <header>
            <h1>{{ linking ? (register?'注册并绑定 QQ':'绑定已有账户') : register ? '注册 ' + brand + ' 账户' : admin ? '运营后台' : '登录 ' + brand }}</h1>
            <p v-if="linking">QQ 已授权，请在 5 分钟内{{ register?'创建账户并完成绑定':'用已有账户确认绑定' }}。</p>
            <p v-else>{{ register ? '创建个人账户，开始使用 ' + brand + ' 服务' : admin ? '请使用管理员账户登录运营后台' : '使用 ' + brand + ' 账户登录控制台' }}</p>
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
            <label><input v-model="remember" type="checkbox" @change="!remember && forgetEmail()">记住账号</label>
            <a href="/docs/account/">帮助中心</a>
          </div>
          <p v-if="error" class="auth-error" role="alert">{{error}}</p>
          <button v-if="register && agreementFailed" type="button" class="link" :disabled="agreementsLoading" @click="loadAgreements">协议信息加载失败，点击重试</button>
          <label v-else-if="register && agreements.length" class="auth-consent"><input type="checkbox" required v-model="accepted">我已阅读并同意以下注册协议</label>
          <t-button class="submit" type="submit" :loading="busy" :disabled="sending || redirecting || (register && (consentPending || registrationClosed || site.maintenanceMode))">{{ linking ? (register?'注册并绑定':'确认绑定并登录') : register ? '注册并登录' : '登录' }}</t-button>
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
          <button v-if="!register && !admin && !linking" type="button" class="link forgot" :disabled="busy || redirecting" @click="showStep(1)">忘记密码？</button>
        </form>
        <nav v-if="register && agreements.length" class="auth-links" aria-label="注册协议">
          <button type="button" v-for="a in agreements" :key="a.id" @click="agreement=a">{{titles[a.kind]||a.title}}</button>
        </nav>
        <div class="auth-links"><a href="/">{{brand}}</a><i></i><a href="/docs/">帮助中心</a><i></i><a href="/docs/api/">API 文档</a></div>
        <footer v-if="site.icpNumber">{{site.icpNumber}}</footer>
      </section>
    </PageMotion>
    <t-dialog v-if="agreement" visible header="协议详情" width="min(620px,94vw)" placement="center" :footer="false" @close="agreement=null">
      <article class="agreement" translate="no"><strong>{{agreement.title}} · {{agreement.versionTag}}</strong><p>{{agreement.body}}</p></article>
    </t-dialog>
  </main>
  <Admin v-else-if="admin && session.admin" :key="session.id" />
  <Console v-else :key="session.id" :gateway="gateway" :session="session" />
  </template>
</template>
<style scoped>
.auth{
  --paper:#f6faf9;--card:rgb(255 255 255 / 90%);--field:#fff;--stroke:#d5e5e3;--rim:#ffffffcf;
  --auth-ink:#172033;--auth-muted:#596b82;--auth-link:var(--mint-link);--label:#34465d;
  display:grid;place-items:center;min-height:100dvh;padding:54px 16px 42px;
  background:radial-gradient(ellipse at 15% 15%,#39c5bb33,transparent 50%),
    radial-gradient(ellipse at 85% 85%,#25c99c24,transparent 50%),var(--paper);
  font-family:var(--td-font-family);
}
:global([theme-mode="dark"] .auth){
  --paper:#090e10;--card:rgb(19 29 30 / 94%);--field:#1b292b;--stroke:#394b4b;--rim:#2a4141;
  --auth-ink:#f1f5ff;--auth-muted:#bfcee2;--label:#dfe9ff;
}
.auth-tools{position:absolute;top:15px;right:18px;display:flex;align-items:center;gap:8px;z-index:4}
.auth-tools :deep(.languageTrigger),.auth-theme-btn{height:34px;border-radius:8px;background:var(--surface);border:1px solid var(--edge);color:var(--auth-ink)}
.auth-tools :deep(.languageTrigger){padding:0 10px}
.auth-theme-btn{display:grid;place-items:center;width:34px;font-size:18px}
.auth-theme-btn:hover,.email-code button:enabled:hover{border-color:var(--auth-link);color:var(--auth-link)}
.auth-card .sectionTabs{position:static}
.email-code>div{display:grid;grid-template-columns:minmax(0,1fr) minmax(104px,42%);gap:10px;margin-top:8px}
.email-code input{min-width:0;height:40px;padding:0 11px;background:var(--field);color:var(--auth-ink);border:1px solid var(--stroke);border-radius:8px;font-size:14px}
.email-code input:focus{outline:2px solid var(--mint-focus);outline-offset:1px}
.email-code button,.sent{padding:6px 8px;border:1px solid var(--stroke);border-radius:8px;background:var(--field);color:var(--auth-link);font-size:13px;overflow-wrap:anywhere}
.email-code button:disabled{color:var(--auth-muted);cursor:default}
.sent{padding:10px 12px}
.fields:has(.email-code){gap:13px}
.maintenance{display:grid;gap:4px;padding:12px;border:1px solid var(--stroke);border-radius:10px;background:var(--field);margin-bottom:16px;font-size:14px}
.maintenance strong{color:#bd2346}
:global(:root[theme-mode="dark"] .auth .maintenance strong){color:#ff849a}
.auth-consent{display:flex;align-items:center;gap:8px;margin:12px 0;font-size:14px}
.agreement{overflow-wrap:anywhere;max-height:65dvh;overflow:auto;color:var(--ink);line-height:1.8}
.agreement p{white-space:pre-wrap;margin-top:12px}
footer{text-align:center;margin-top:10px;color:var(--auth-muted);font-size:12px}
.auth-links{flex-wrap:wrap}
.auth-links button{color:var(--auth-link)}
.auth-content{overflow-wrap:anywhere;width:min(420px,100%);min-width:0}
.auth-card{
  padding:30px;background:var(--card);color:var(--auth-ink);
  border:1px solid var(--rim);border-radius:16px;box-shadow:0 18px 56px #1438301a;
  backdrop-filter:blur(24px);-webkit-backdrop-filter:blur(24px);
}
header{text-align:center;margin-bottom:24px}
h1{font-size:25px;font-weight:700;line-height:30px}
header p,.auth-error{margin-top:8px;color:var(--auth-muted);font-size:14px;line-height:1.6}
.fields{display:grid;grid-template-columns:minmax(0,1fr);gap:19px;min-width:0;margin-bottom:20px}
.fields label{display:grid;gap:8px;min-width:0;color:var(--label);font-weight:550;font-size:14px;line-height:20px}
.required:before{content:"*";margin-right:4px;color:#ed5157;font-weight:400}
.fields small{color:var(--auth-muted);margin-left:5px;font-weight:400}
.fields :deep(.t-input),.auth-card :deep(.t-button){width:100%;height:40px;font-size:14px;border-radius:8px;font-weight:500}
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
.auth-error{color:#d54941;margin:0 0 12px}
:global(:root[theme-mode="dark"] .auth .auth-error){color:#f87171}
.forgot,.loginNotice{color:var(--auth-link);font-size:13px}
.forgot{display:block;margin:10px auto 0}
.loginNotice{margin-bottom:16px;text-align:center}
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
