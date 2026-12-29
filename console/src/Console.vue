<script setup>
import {siteName, siteLogo} from './brand.js'

import { ref } from 'vue'
import StartupError from './StartupError.vue'
import PageMotion from './PageMotion.vue'
import { install, toast } from './cloud'
import ServiceHub from './service/ServiceHub.vue'
import Sidebar from './Sidebar.vue'
import Overview from './Overview.vue'
import Inventory from './Inventory.vue'
import Detail from './Detail.vue'
import Exchange from './Exchange.vue'
import Developer from './Developer.vue'
import Checkout from './Checkout.vue'
import Cart from './Cart.vue'
import Order from './Order.vue'
import Account from './Account.vue'
import { api } from './api'
import PaymentDialog from './PaymentDialog.vue'
import Modal from './Modal.vue'
const props = defineProps({ gateway: { type: Object, required: true } })
const c = install(props.gateway)
const checkout = ref(null)
async function logout() {
  try {
    await api('/auth/logout', {})
    location.replace('#/login')
    window.dispatchEvent(new Event('session-ended'))
  } catch (e) { toast(e.message, 'error') }
}
</script>
<template>
  <StartupError v-if="c.error" @retry="c.refresh(false)" />
  <t-layout v-else-if="c.db" class="shell" :class="{ mini: c.mini, opened: c.mobile, shopping: c.shop }">
    <t-header class="top">
      <button class="menuToggle compact" aria-label="打开菜单" :aria-expanded="c.mobile" @click="c.mobile = !c.mobile">
        <Glyph n="ViewList" />
      </button>
      <button class="brand" @click="c.go()">
        <img :src="siteLogo" width="32" height="32" alt="" />
        <b>{{ siteName }}</b><span>控制台</span>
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
        <t-avatar size="28px">{{ c.db.user[0] }}</t-avatar
        ><span translate="no">{{ c.db.user }}</span>
      </button>
      <button v-if="c.db.admin" class="support" @click="c.go('admin')" aria-label="管理后台"><Glyph n="Setting" class="compactAction"/><span>管理后台</span></button>
      <button class="support" @click="logout" :disabled="c.busy" aria-label="退出"><Glyph n="LockOn" class="compactAction"/><span>退出</span></button>
    </t-header>
    <Transition name="veil"><div v-if="c.mobile" class="overlay" @click="c.mobile = false"></div></Transition>
    <Sidebar :category="checkout?.category" @select-category="checkout?.selectCategory($event)" />
    <t-content class="workspace">
      <PageMotion :path="c.route.join('/')">
      <div class="canvas" :key="c.route.join('/')">
        <div v-if="c.recovering" class="panel empty" role="status">已提交，正在重新读取 <button class="link" @click="c.refresh()">刷新</button></div>
        <ServiceHub v-else-if="['tickets','messages','help'].includes(c.page)" :key="c.route.join('/')"
          :page="c.page" :db="c.db" :preview="c.db.visitor" :initial="c.param" :related="c.tab" :traffic-request="c.route[3]==='traffic'?(c.route[4]||'any'):''" :disk-request="c.route[3]==='disk'" :refresh="() => c.refresh(false)" />
        <Exchange v-else-if="c.page==='exchange'" :cloud="c"/>
        <Developer v-else-if="c.page==='developer'"/>
        <Overview v-else-if="c.page === 'home'" />
        <Detail v-else-if="c.item" :key="c.param" />
        <Inventory
          v-else-if="c.product || ['all', 'catalog'].includes(c.page)"
          :key="c.route.join('/')"
        />
        <Checkout ref="checkout" v-else-if="c.page === 'create' && Object.hasOwn(c.db.catalog,c.param)" :key="c.route.join('/')" />
        <Cart v-else-if="c.page === 'cart'" />
        <Order v-else-if="c.page === 'order'" :key="c.param" />
        <Account @logout="logout" v-else-if="['account', 'finance'].includes(c.page)" :key="c.route.join('/')" />
        <div v-else class="empty">页面不存在 <button class="link" @click="c.go()">返回首页</button></div>
      </div>
      </PageMotion>
    </t-content>
    <PaymentDialog v-if="c.payment" :key="c.payment.id"/>
    <Modal v-if="c.modal" :key="c.modal.kind" />
  </t-layout>
</template>
