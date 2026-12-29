<script setup>
import ChangeEmail from './ChangeEmail.vue'
import QqSettings from './QqSettings.vue'
import { computed, reactive, ref } from 'vue'
import { useCloud, copy } from './cloud'
import { date, time, money, monthlyExpenses, expenseGroups } from './model'
import AlipayIdentity from './AlipayIdentity.vue'
import Finance from './Finance.vue'

defineEmits(['logout'])
const c = useCloud()
const accountNo=computed(()=>String(c.db.accountNo??c.db.account).replace(/^U(?=\d+$)/,''))
const tabs = [
  ['account','我的主页','UserCircle'], ['finance/flows','我的钱包','Wallet'], ['finance/flows/month','月度账单','ChartLine'],
  ['finance','我的订单','FilePaste'], ...(!c.db.visitor ? [['account/identity','实名认证','Secured']] : []), ['account/settings','账户设置','Setting'],
]
const active = c.page === 'finance'
  ? c.param === 'flows' ? c.tab === 'month' ? 'finance/flows/month' : 'finance/flows' : 'finance'
  : c.param ? 'account/' + c.param : 'account'
const expenses = computed(() => monthlyExpenses(c.db.flows, c.updated))
const month = computed(() => expenses.value.reduce((sum,f) => sum - f.amount, 0))
const groups = computed(() => expenseGroups(expenses.value, c.db.orders))
const dueAmount = computed(() => c.pending.reduce((sum,o) => sum + o.amount,0))
const settings = reactive({ user:c.db.user, username:c.db.username||'', phone:c.db.phone||'' })
const hidden = ref(false)
async function save() {
  if (await c.send('更新账户',settings,'账户设置已更新')) Object.assign(settings,{user:c.db.user,username:c.db.username||'',phone:c.db.phone||''})
}
</script>
<template>
  <main class="personal">
    <article class="panel profileBar">
      <div v-if="active==='account'" class="profileTop">
        <t-avatar size="44px">{{ c.db.user[0] }}</t-avatar>
        <div class="profileUser">
          <h1><span translate="no">{{ c.db.user }}</span> <small>{{ c.db.role }}</small></h1>
          <div class="accountMeta">
            <button aria-label="复制账号 ID" @click="copy(accountNo)">ID <b translate="no">{{ accountNo }}</b> <Glyph n="Copy" /></button>
            <span v-if="c.db.points!=null">可用积分 <b>{{c.db.points}}</b></span>
          </div>
        </div>
        <button class="profileExit" :disabled="c.busy" @click="$emit('logout')">退出登录</button>
      </div>
      <nav class="accountNav" aria-label="账户导航">
        <button v-for="[page,title,icon] in tabs" :key="page" :class="{ active: active === page }"
          :aria-current="active === page ? 'page' : null" @click="c.go(page)"><Glyph :n="icon"/><span>{{ title }}</span></button>
      </nav>
    </article>
    <div v-if="active === 'account'" class="accountGrid">
      <div>
        <article class="panel">
          <div class="sectionHead">
            <h2>我的钱包</h2>
            <button class="link" @click="c.go('finance/flows')">收支明细 <Glyph n="ChevronRight" /></button>
          </div>
          <div class="accountFigures">
            <div>
              <span>可用余额（元）<button class="eye" aria-label="隐藏或显示余额" @click="hidden = !hidden"><Glyph :n="hidden?'BrowseOff':'Browse'" /></button></span>
              <strong>{{ hidden ? '••••••' : money(c.db.balance) }}</strong>
              <t-button @click="c.db.visitor?c.open('账户充值'):c.go('finance/flows')">账户充值</t-button>
            </div>
            <div>
              <span>本月消费（元）</span>
              <strong>{{ money(month) }}</strong>
              <button class="link" @click="c.go('finance/flows/month')">查看账单 <Glyph n="ChevronRight" /></button>
            </div>
            <div>
              <span>待付金额（元）</span>
              <strong>{{ money(dueAmount) }}</strong>
              <button class="link" @click="c.go('finance/pending')">待支付 ({{ c.pending.length }}) <Glyph n="ChevronRight" /></button>
            </div>
          </div>
        </article>
        <article class="panel">
          <div class="sectionHead"><h2>最近订单</h2><button class="link" @click="c.go('finance')">全部订单 <Glyph n="ChevronRight" /></button></div>
          <button class="recentLine" v-for="order in c.orderHistory.slice(0,5)" :key="order.id" @click="c.viewOrder(order)">
            <span class="truncate">{{ order.name }}<small>{{ order.kind }} · {{ order.id.slice(-8) }}</small></span>
            <time>{{ time(order.created) }}</time><b>¥{{ money(order.amount) }}</b>
            <span :class="['status',order.status === '已支付' ? 'success' : order.status === '待支付' ? 'warning' : '']">{{order.recharge&&order.payAllowed?'继续支付':order.status}}</span>
            <Glyph n="ChevronRight" />
          </button>
          <p v-if="!c.orderHistory.length" class="empty">还没有订单</p>
        </article>
      </div>
      <div>
        <article class="panel">
          <div class="sectionHead"><h2>账户资料</h2><button class="link" @click="c.go('account/settings')">编辑资料</button></div>
          <dl class="profileFacts">
            <div><dt>邮箱</dt><dd>{{ c.db.email }}</dd></div>
            <div><dt>账号类型</dt><dd>{{ c.db.role }}</dd></div>
            <div><dt>冻结金额</dt><dd>{{ hidden ? '••••••' : '¥' + money(c.db.frozen) }}</dd></div>
          </dl>
        </article>
        <article class="panel">
          <div class="sectionHead"><h2>本月消费分布</h2><span class="quiet">{{ date(c.updated).slice(0,7) }}</span></div>
          <div class="categoryList">
            <button v-for="group in groups" :key="group.name" @click="c.go('finance/flows/month')">
              <span>{{ group.name }}</span><b>¥{{ money(group.value) }}</b>
              <t-progress :percentage="group.value / month * 100" :label="false" :stroke-width="5" />
            </button>
            <p v-if="!groups.length">本月还没有消费</p>
          </div>
        </article>
      </div>
    </div>
    <AlipayIdentity v-else-if="active === 'account/identity' && !c.db.visitor"/>
    <Finance v-else-if="c.page === 'finance'" :orders="active === 'finance'" :billing="active === 'finance/flows/month'" />
    <div v-else class="settingsLayout">
      <aside class="panel profileCard">
        <header>
          <t-avatar size="64px">{{c.db.user[0]}}</t-avatar>
          <h2 translate="no">{{c.db.user}}</h2>
          <button class="link" aria-label="复制账号 ID" @click="copy(accountNo)">ID {{accountNo}} <Glyph n="Copy"/></button>
          <span>{{c.db.role}}</span>
        </header>
        <dl>
          <div><dt>邮箱</dt><dd translate="no">{{c.db.email||'未设置'}}</dd></div>
          <div v-if="!c.db.visitor"><dt>手机</dt><dd>{{c.db.phone||'未设置'}}</dd></div>
          <div v-if="c.db.points!=null"><dt>可用积分</dt><dd>{{c.db.points}}</dd></div>
        </dl>
        <button v-if="!c.db.visitor" class="verifyRow" @click="c.go('account/identity')"><Glyph n="Secured"/>实名认证 <Glyph n="ChevronRight"/></button>
      </aside>
      <section class="profileEditor">
        <form class="panel profileEdit" @submit.prevent="save">
          <div class="sectionHead"><Glyph n="UserCircle"/><h2>个人资料</h2></div>
          <label>用户昵称<t-input v-model="settings.user" :maxlength="32" placeholder="输入昵称" /><small>用于页面展示，可与登录名不同</small></label>
          <template v-if="!c.db.visitor">
            <label>用户名<t-input v-model="settings.username" :maxlength="32" autocomplete="username" placeholder="设置登录名" /><small>3 至 32 位，可使用字母、数字、点、横线和下划线</small></label>
            <label>手机号（选填）<t-input v-model="settings.phone" type="tel" autocomplete="tel" :maxlength="21" placeholder="仅用于联系"/></label>
          </template>
          <footer><t-button type="submit" :disabled="!settings.user.trim()||c.busy" :loading="c.busy"><template #icon><Glyph n="Check"/></template>保存修改</t-button>
          <small v-if="c.db.visitor">体验修改仅在当前标签页有效</small></footer>
        </form>
        <template v-if="!c.db.visitor"><ChangeEmail/><QqSettings :result="c.tab" /></template>
      </section>
    </div>
  </main>
</template>
