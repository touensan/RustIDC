<script setup>
import {siteName as defaultSiteName, siteLogo} from './brand.js'
import { localizedEntry } from './i18n/languages'
import NativeHosts from './NativeHosts.vue'
import { LogoutIcon } from 'tdesign-icons-vue-next'
import UserAvatar from './UserAvatar.vue'
import { computed,ref,onUnmounted,watch } from 'vue'
import StartupError from './StartupError.vue'
import PageMotion, { reserveViewport } from './PageMotion.vue'
import { install, toast } from './cloud'
import ServiceHub from './service/ServiceHub.vue'
import Sidebar from './Sidebar.vue'
import Overview from './Overview.vue'
import Inventory from './Inventory.vue'
import Detail from './Detail.vue'
import Promotion from './Promotion.vue'
import Exchange from './Exchange.vue'
import Developer from './Developer.vue'
import Checkout from './Checkout.vue'
import Cart from './Cart.vue'
import Order from './Order.vue'
import Account from './Account.vue'
import { api, getImpersonationState, clearImpersonationState } from './api'
import PaymentDialog from './PaymentDialog.vue'
import Modal from './Modal.vue'
import BrandLogo from './BrandLogo.vue'
const props = defineProps({ session:Object, gateway: { type: Object, required: true } })
const c = install(props.gateway,()=>props.session)
const checkout = ref(null)
const siteName=ref(defaultSiteName), ending=ref(false)
async function loadBrand(){
  try{
    const site=await api('/site').catch(e=>{
      if(e.status===404)return api('/public/site')
      throw e
    })
    if(site.siteName)siteName.value=site.siteName
  }catch{} // Keep the built-in brand when public settings are unavailable.
}
if(!c.sandbox)loadBrand()
let expiryTimer
const {token:localToken,expiresAt:localExpiry}=getImpersonationState()
const impersonating=computed(()=>!!(props.session?.impersonating||c.db?.user?.impersonating||c.db?.impersonating||localToken))
const customer=computed(()=>c.db?.user?.name||c.db?.user?.email||(typeof c.db?.user==='string'?c.db.user:c.db?.email)||'客户')
const expiry=computed(()=>c.db?.user?.impersonationExpiresAt||c.db?.impersonationExpiresAt||localExpiry)
watch([impersonating,expiry],([active,at])=>{
  clearTimeout(expiryTimer)
  if(active&&at)expiryTimer=setTimeout(endImpersonation,Math.max(0,at-Date.now()))
},{immediate:true})
onUnmounted(()=>clearTimeout(expiryTimer))
function openWorkspace(){location.assign(localizedEntry(props.session.workspace))}
async function endImpersonation(){
  if(ending.value)return
  ending.value=true
  try{
    await api('/auth/impersonation/end',{})
  }catch(e){
    if(e.status!==404){
      ending.value=false
      toast(e.message,'error')
      return
    }
  }
  clearImpersonationState(localToken)
  const target=localizedEntry((await api('/auth/state')).user?.workspace)
  location.replace(target?target+'/users':'/console/#/login')
}
async function logout() {
  if(impersonating.value)return endImpersonation()
  try {
    await api('/auth/logout', {})
    location.replace('#/login')
    window.dispatchEvent(new Event('session-ended'))
  } catch (e) { toast(e.message, 'error') }
}
</script>
<template>
  <template v-if="c.error">
    <button v-if="impersonating" class="exitFallback" :disabled="ending" @click="endImpersonation">退出代登录</button>
    <StartupError @retry="c.refresh(false)" />
  </template>
  <t-layout v-else-if="c.db" class="shell" :class="{ mini: c.mini, opened: c.mobile, shopping: c.shop }">
    <t-header class="top">
      <button class="menuToggle compact" aria-label="打开菜单" :aria-expanded="c.mobile" @click="c.mobile = !c.mobile">
        <Glyph n="ViewList" />
      </button>
      <button class="brand" @click="c.go()">
        <BrandLogo><img :src="siteLogo" width="32" height="32" alt="" />
          <b :title="siteName">{{siteName}}</b></BrandLogo><span>控制台</span>
      </button>
      <button v-if="!c.shop" class="ico wide" :aria-label="c.mini ? '展开侧栏' : '收起侧栏'" @click="c.mini = !c.mini">
        <Glyph :n="c.mini ? 'MenuUnfold' : 'MenuFold'" />
      </button>
      <button class="productNav wide" @click="c.go('catalog')"><Glyph n="GridView" />全部产品</button>
      <div class="grow"></div>
      <button class="globalSearch" aria-label="搜索产品与资源" @click="c.open('搜索')">
        <Glyph n="Search" /><span>搜索产品、资源名称或 IP</span><kbd>Ctrl K</kbd>
      </button>
      <button class="cartEntry" :class="{ here: c.page === 'cart' }" aria-label="购物车" @click="c.go('cart')">
        <Glyph n="Cart" /><span class="wide">购物车</span><i v-if="c.cartCount">{{ c.cartCount }}</i>
      </button>
      <button class="ico wide desk-bell" aria-label="查看站内消息" @click="c.go('messages')"><Glyph n="Notification"/><i v-if="c.unread"/></button>
      <button class="wide support" @click="c.go('finance')"><Glyph n="Wallet" />费用</button>
      <LanguageMenu />
      <button class="ico themeToggle" :title="c.dark ? '切换到日间模式' : '切换到夜间模式'"
        :aria-label="c.dark ? '切换到日间模式' : '切换到夜间模式'" @click="c.toggleTheme()">
        <Glyph :n="c.dark ? 'Sunny' : 'Moon'" />
      </button>
      <button class="user" aria-label="我的主页" title="我的主页" @click="c.go('account')">
        <UserAvatar :avatar="c.db.avatar" :seed="c.avatarSeed" :email="c.db.email" size="28px"/><span translate="no">{{ customer }}</span>
      </button>
      <button v-if="session?.workspace&&!impersonating" class="support" @click="openWorkspace" :aria-label="session.workspaceLabel"><Glyph n="Setting" class="compactAction"/><span>{{session.workspaceLabel}}</span></button>
      <button v-if="!impersonating" class="logoutBtn" :disabled="c.busy" @click="logout" aria-label="退出" title="退出">
        <LogoutIcon aria-hidden="true"/><span>退出</span>
      </button>
    </t-header>
    <Transition name="veil"><div v-if="c.mobile" class="overlay" @click="c.mobile = false"></div></Transition>
    <Sidebar :category="checkout?.category" @select-category="checkout?.selectCategory($event)" />
    <t-content class="workspace">
      <aside v-if="impersonating" role="status" class="impersonationBanner">
        <strong>只读代登排查中</strong>
        <span>{{customer}}<template v-if="expiry"> · {{new Date(expiry).toLocaleString('zh-CN')}} 到期</template></span>
        <button :disabled="ending" @click="endImpersonation">{{ending?'正在退出…':'退出代登录'}}</button>
      </aside>
      <PageMotion :path="c.route.join('/')">
      <div class="canvas" @click.capture="reserveViewport" @keydown.capture="reserveViewport" :key="c.route.join('/')">
        <div v-if="c.recovering" class="panel empty" role="status">已提交，正在重新读取 <button class="link" @click="c.refresh()">刷新</button></div>
        <ServiceHub v-else-if="['tickets','messages','help'].includes(c.page)" :key="c.route.join('/')"
          :page="c.page" :db="c.db" :preview="c.db.visitor" :initial="c.param" :related="c.tab" :traffic-request="c.route[3]==='traffic'?(c.route[4]||'any'):''" :disk-request="c.route[3]==='disk'" :refresh="() => c.refresh(false)" />
        <Promotion :avatar="c.db.avatar" v-else-if="c.page==='promotion'" :user="c.db.visitor ? null : c.db.user" @refresh="c.refresh(false)" />
        <Exchange v-else-if="c.page==='exchange'" :cloud="c"/>
        <NativeHosts v-else-if="c.page==='hosting' && !c.db.visitor && !c.sandbox"/>
        <Developer v-else-if="c.page==='developer'"/>
        <Overview v-else-if="c.page === 'home' || c.page === 'overview'" />
        <Detail v-else-if="c.item" :key="c.param" />
        <Inventory
          v-else-if="c.product || ['all', 'catalog'].includes(c.page)"
          :key="c.route.join('/')"
        />
        <Checkout ref="checkout" v-else-if="c.page === 'create' && Object.hasOwn(c.db.catalog,c.param)" :key="c.route.join('/')" />
        <Cart v-else-if="c.page === 'cart'" />
        <Order v-else-if="c.page === 'order'" :key="c.param" />
        <Account :read-only="impersonating" @logout="logout" v-else-if="['account', 'finance'].includes(c.page)" :key="c.route.join('/')" />
        <div v-else class="empty">页面不存在 <button class="link" @click="c.go()">返回首页</button></div>
      </div>
      </PageMotion>
    </t-content>
    <PaymentDialog v-if="c.payment" :key="c.payment.id"/>
    <Modal v-if="c.modal" :key="c.modal.kind" />
  </t-layout>
</template>

<style scoped>
.top .brand{min-width:0}
@media(min-width:1100px){.top .brand{width:auto;flex:none}}
.top .brand b{min-width:0;max-width:12em;text-overflow:ellipsis;white-space:nowrap;overflow:hidden;line-height:1.3}
.impersonationBanner,.exitFallback{--red:#d54941}
:global(:root[theme-mode="dark"] .impersonationBanner),:global(:root[theme-mode="dark"] .exitFallback){--red:#f87171}
.impersonationBanner{display:grid;grid-template-columns:auto minmax(0,1fr) auto;align-items:center;gap:6px 14px;position:sticky;top:var(--top);z-index:16;background:var(--surface);color:var(--sub);padding:10px 14px;border:1px solid var(--red);border-radius:12px;margin-bottom:var(--g);overflow-wrap:anywhere}
.impersonationBanner strong,.impersonationBanner button,.exitFallback{color:var(--red)}
.impersonationBanner strong:before{content:'';display:inline-block;background:currentColor;border-radius:50%;width:8px;height:8px;margin-right:7px}
.impersonationBanner button,.exitFallback{padding:6px 10px;border:1px solid currentColor;border-radius:8px;background:var(--surface)}
.exitFallback{position:fixed;top:12px;right:12px;z-index:30}
@media(max-width:650px){
  .top .brand b{max-width:18vw}
  .impersonationBanner{grid-template-columns:minmax(0,1fr) auto;gap:4px;padding:8px}
  .impersonationBanner span{grid-row:2;grid-column:1/-1}
}
</style>
