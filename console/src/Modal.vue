<script setup>
import PayMark from './PayMark.vue'
import { localizedMatch } from './i18n'
import { computed, ref } from 'vue'
import { useCloud, copy } from './cloud'
import { icons, titles, money, time } from './model'
import { commands } from './gateway'
import { byEntry } from './selection'
const c = useCloud()
const { kind: k, r, action, order, id, name } = c.modal
const query = ref('')
const keyword = computed(() => query.value.trim().toLowerCase())
const results = computed(() => c.db.resources.filter(x => keyword.value &&
  [x.name,x.id,x.ip].join(' ').toLowerCase().includes(keyword.value)).slice(0,6))
const pages = computed(() => [
  ...['home','catalog','rcs','all','finance','cart','account','tickets','messages','help'].map(path => ({ path, icon: icons[path], title: titles[path] })),
  ...[...c.db.offers].sort(byEntry).map(o => ({ path: 'create/rcs/buy/' + o.id, title: [o.category,o.region,o.name].filter(Boolean).join(' · '), icon: 'Cart' })),
  ...c.db.orders.map(o => ({ path: 'order/' + o.id, title: o.name + ' · ' + o.id, icon: 'File' })),
].filter(x => localizedMatch(x.title, keyword.value)).slice(0,12))
async function commit() {
  if(k==='自有实例续费'){
    const orderId=await c.send(k,{id:r.id,before:r.expires,rate:r.stockRate},'续费成功，租期已延长 30 天')
    if(orderId){c.modal=null;c.go('order/'+orderId)}
    return
  }
  const result = await c.send(k, { id: order?.id || r?.id || id, action },
    r?.afterSale&&action==='reboot'?'重启指令已提交，请稍后连接确认':c.db.visitor && k === '支付订单' ? '体验支付成功' : k === '支付订单' || r ? '已提交，请查看处理状态' : '已更新')
  if (!result) return
  c.modal = null
  if (r) c.detail(r, '操作记录')
}
</script>
<template>
  <t-dialog
    visible
    :header="k === '账户充值' ? '账户充值' : k"
    :footer="false"
    placement="center"
    width="min(480px,94vw)"
    :close-on-overlay-click="!c.busy"
    @close="!c.busy && (c.modal = null)"
  >
    <div class="formBody">
      <template v-if="k === '搜索'">
        <t-input autofocus clearable v-model="query" placeholder="搜索产品、资源名称、ID 或公网 IP"
          ><template #prefix-icon><Glyph n="Search" /></template
        ></t-input>
        <div class="searchResults">
          <button v-for="x in results" :key="x.id" @click="c.detail(x)">
            <Glyph :n="icons[x.type]" /><span translate="no">{{ x.name }}</span> <small>{{ x.id }}</small>
          </button>
          <button v-for="x in pages" :key="x.path" @click="c.go(x.path)">
            <Glyph :n="x.icon || 'GridView'" />{{ x.title }}
          </button>
          <div class="empty" v-if="!results.length && !pages.length">没有匹配项</div>
        </div>
      </template>
      <template v-else-if="k === '账户充值' && c.db.visitor">
        <p>体验余额仅用于模拟订购，不会发生真实交易。</p>
        <t-button @click="c.go('login')">登录正式账户</t-button>
      </template>
      <template v-else>
        <p v-if="order">{{ order.name }} · {{ order.id }}</p>
        <p v-if="k === '支付订单' && c.db.visitor">使用体验余额支付 ¥{{ money(order.amount) }}？仅模拟交付，不扣真钱。</p>
        <p v-else-if="k === '支付订单'">确认使用账户余额支付 ¥{{ money(order.amount) }}？提交后先冻结金额，按实际交付核销。</p>
        <p v-else-if="k === '取消订单'">确定取消这笔待支付订单？</p>
        <template v-else-if="k==='自有实例续费'">
          <strong>{{r.name}} · 30 天</strong>
          <p>当前到期　{{time(r.expires)}}</p>
          <p>续费后到期　{{time(r.expires+30*86400000)}}</p>
          <p>从可用余额 ¥{{money(c.db.balance)}} 扣除 <b>¥{{money(r.stockRate)}}</b></p>
        </template>
        <p v-else-if="r">确认对 <span translate="no">{{ r.name }}</span>（{{ r.id }}）执行{{ commands[action] }}？</p>
        <p v-else>确定移除 {{ name }}？</p>
        <p v-if="r?.afterSale&&action==='stop'">关机期间仍计入使用时长，不退费。</p>
        <div class="dialogActions">
          <t-button variant="outline" theme="default" @click="c.modal = null" :disabled="c.busy">取消</t-button>
          <t-button :loading="c.busy" @click="commit">{{ k === '支付订单'||k==='自有实例续费' ? '确认支付' : '确定' }}</t-button>
        </div>
      </template>
    </div>
  </t-dialog>
</template>
