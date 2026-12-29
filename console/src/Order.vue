<script setup>
import Cashier from './Cashier.vue'
import Pager from './Pager.vue'
import { computed,ref } from 'vue'
import { useCloud, copy } from './cloud'
import { money, time } from './model'
import ShopHead from './ShopHead.vue'
import ProductMark from './ProductMark.vue'
const c = useCloud()
const page=ref(1),size=ref(10),resourcePage=ref(1),resourceSize=ref(10)
const order = computed(() => c.db.orders.find(x => x.id === c.param))
const paid = computed(() => order.value.status === '已支付')
const pending = computed(() => ['待支付','支付宝待付','待核款'].includes(order.value.status))
const linked = computed(() => (order.value.resourceIds?.length ? order.value.resourceIds : [order.value.resource]).map(id =>
  c.db.resources.find(r => r.id === id)).filter(Boolean))
const amounts=computed(()=>{
  const byType=new Map()
  function add(name,n){if(n>0)byType.set(name,(byType.get(name)||0)+n)}
  for(const item of order.value.items){
    const c=item.charges, q=item.quantity||1
    const base=item.amount-(item.dataDiskAmount||0)-(item.trafficPackAmount||0)
    if(c && (c.package+(c.ip||0)+(c.expansion||0))*q===base){
      add('基础套餐',c.package*q)
      add('公网 IP',c.ip*q)
      add('系统盘扩容',c.expansion*q)
    }else add(order.value.kind==='二手交易'?'实例转让价':'套餐及配置',base)
    add('数据盘',item.dataDiskAmount)
    add('加购流量包',item.trafficPackAmount)
  }
  return [...byType]
})
const shortage = computed(() => order.value.amount - c.db.balance)
</script>
<template>
  <main v-if="order" class="shop">
    <ShopHead :title="pending ? '确认订单' : '订单详情'" back="finance" :step="paid ? 3 : pending ? 2 : 0" />
    <div class="shopColumns">
      <div class="shopBody">
        <article class="panel">
          <div class="shopSection"><h2>{{ order.kind }}订单</h2>
            <span class="status" :class="{ success: paid, warning: pending }">{{ order.status }}</span>
            <button class="link" @click="c.refresh()"><Glyph n="Refresh" />刷新状态</button>
          </div>
          <div class="orderMeta">
            <span>订单编号 <b>{{ order.id }}</b><button aria-label="复制订单编号" @click="copy(order.id)"><Glyph n="Copy" /></button></span>
            <span>创建时间 <b>{{ time(order.created) }}</b></span>
            <span v-if="order.paid">支付时间 <b>{{ time(order.paid) }}</b></span>
          </div>
          <Pager compact v-model:page="page" v-model:size="size" :total="order.items.length" :sizes="[10,20]">
            <section class="orderLine" v-for="(item,i) in order.items.slice((page-1)*size,page*size)" :key="i">
              <div class="productHeading">
                <ProductMark :type="item.type||order.type" /><b><template v-if="item.offerName">{{ item.offerName }} · </template><span translate="no">{{ item.name }}</span></b>
                <span>× {{ item.quantity || 1 }}</span><strong>¥{{ money(item.amount) }}</strong>
              </div>
              <dl class="orderSpecs">
                <div v-if="order.kind==='二手交易'"><dt>原租期至</dt><dd>{{time(item.expires)}}</dd></div>
                <div v-else><dt>时长</dt><dd>{{({monthly:'1 个月',quarterly:'3 个月',halfyear:'6 个月',annually:'1 年'})[item.period]||item.period}}</dd></div>
                <div v-if="item.trafficPackGB"><dt>加购流量</dt><dd>{{item.trafficPackGB}} GB / 台 · 一次性 ¥{{money(item.trafficPackAmount)}}</dd></div>
                <div v-if="item.dataDiskSummary"><dt>数据盘</dt><dd>{{item.dataDiskSummary}}{{item.quantity>1?' / 台':''}} · {{item.dataDiskAmount?'已计入 ¥'+money(item.dataDiskAmount):'未计入原订单'}}</dd></div>
                <div><dt>配置</dt><dd>{{ item.summary }}</dd></div>
              </dl>
            </section>
          </Pager>
        </article>
        <article v-if="linked.length" class="panel delivered">
          <div class="shopSection"><h2>关联资源</h2></div>
          <Pager compact v-model:page="resourcePage" v-model:size="resourceSize" :total="linked.length" :sizes="[10,20]">
            <div v-for="r in linked.slice((resourcePage-1)*resourceSize,resourcePage*resourceSize)" :key="r.id" class="settingLine">
              <div><b translate="no">{{ r.name }}</b><p class="quiet">{{ r.id }} · {{ r.region }}</p></div>
              <span class="status">{{ r.status }}</span><div class="grow" />
              <t-button variant="outline" theme="primary" @click="c.detail(r)">管理资源</t-button>
            </div>
          </Pager>
        </article>
      </div>
      <aside class="panel shopSummary">
        <div class="shopSection"><h2>{{ pending ? '订单结算' : '费用明细' }}</h2></div>
        <dl>
          <div><dt>资源数量</dt><dd>{{ order.items.reduce((n,i) => n + i.quantity, 0) }} 项</dd></div>
          <div v-for="([name,fen]) in amounts" :key="name"><dt>{{name}}</dt><dd>¥{{money(fen)}}</dd></div>
          <div v-if="pending"><dt>付款截止</dt><dd>{{time(order.expires)}}</dd></div>
          <template v-if="!pending">
            <div><dt>冻结金额</dt><dd>¥{{ money(order.held) }}</dd></div>
            <div><dt>已核销</dt><dd>¥{{ money(order.captured) }}</dd></div>
            <div><dt>已释放</dt><dd>¥{{ money(order.released) }}</dd></div>
          </template>
          <div v-if="pending && order.payAllowed"><dt>可用余额</dt><dd>¥{{ money(c.db.balance) }} <button class="link" @click="c.open('账户充值')">充值</button></dd></div>
          <div v-if="pending && order.payAllowed && shortage <= 0"><dt>冻结后可用</dt><dd>¥{{ money(-shortage) }}</dd></div>
        </dl>
        <button v-if="c.db.desk?.plugins.support.enabled" class="link" @click="c.go('tickets/new/'+order.id)"><Glyph n="Service"/>对此订单提交工单</button>
        <div class="finalPrice">{{ paid ? '实付金额' : pending ? '应付金额' : '订单金额' }}<strong>¥{{ money(order.amount) }}</strong></div>
        <template v-if="order.manual && !c.db.visitor && pending">
          <Cashier :order="order"/>
          <div class="lineOps" v-if="order.status!=='待核款'"><button class="link" @click="c.go('finance/pending')">稍后支付</button>
            <button @click="c.open('取消订单',{order})">取消订单</button>
          </div>
        </template>
        <template v-else-if="pending">
          <p v-if="!order.payAllowed" class="quiet">支付暂未开放。订单到期后自动关闭，无需充值。</p>
          <template v-else-if="shortage > 0">
            <p class="soon">余额不足，还差 ¥{{ money(shortage) }}</p>
            <t-button block @click="c.open('账户充值')">去充值</t-button>
          </template>
          <t-button v-else block @click="c.open('支付订单',{ order })">确认支付</t-button>
          <div class="lineOps"><button class="link" @click="c.go('finance/pending')">稍后支付</button>
            <button @click="c.open('取消订单',{ order })">取消订单</button>
          </div>

        </template>
        <template v-else>
          <p v-if="order.status==='待开通'" class="quiet">款项已冻结，正在安排人工开通。开通后可在这里查看关联资源。</p>
          <p v-if="order.manual && ['已过期','已取消'].includes(order.status)" class="quiet">订单失效后收到的支付宝款项将转入账户余额。</p>
          <t-button block @click="c.go('finance/flows')">查看收支明细</t-button>
          <button class="link orderBack" @click="c.go('finance')">返回订单列表</button>
        </template>
      </aside>
    </div>
  </main>
  <div v-else class="empty">未找到订单<button class="link" @click="c.go('finance')">返回费用中心</button></div>
</template>
