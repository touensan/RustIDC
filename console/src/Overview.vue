<script setup>
import ProductMark from './ProductMark.vue'
import RegionFlag from './RegionFlag.vue'
import { computed, ref } from 'vue'
import { useCloud } from './cloud'
import { icons, titles, time, money, orderStatus, days, live } from './model'
import AccountSummary from './AccountSummary.vue'
import ResourceTable from './ResourceTable.vue'

const c = useCloud()
const resourceFilter = ref('all')
const todo = computed(() => [
  ['待支付订单', c.pending.length, 'finance/pending'],
  ['7 天内到期', c.due.length, 'all/due'],
  ['处理中订单', c.db.orders.filter(o => ['已冻结','开通中','核对中','待开通','待核款'].includes(o.status)).length, 'finance'],
  ['购物车', c.cartCount, 'cart'],
])
const units = { rcs: '台', gpu: '台', rvh: '台', rgs: '台', rbm: '台', ssl: '张' }
const products = computed(() => {
  const counts = new Map()
  for (const r of c.db.resources) counts.set(r.type, (counts.get(r.type) || 0) + 1)
  return Object.values(c.db.catalog)
    .filter((product) => counts.has(product.id))
    .map(({ id, title }) => ({ id, title, count: counts.get(id) }))
})
const locations = computed(() => {
  if (products.value.length !== 1 || products.value[0].id !== 'rcs') return []
  const counts = new Map()
  for (const { region } of c.db.resources) if (region) counts.set(region, (counts.get(region) || 0) + 1)
  return [...counts].sort((a,b) => b[1] - a[1]).slice(0,3)
})
const due = computed(() => [...c.due].sort((a, b) => a.expires - b.expires))
const lists = computed(() => ({
  all: { name: '全部', rows: c.db.resources },
  live: { name: '正常服务', rows: c.db.resources.filter(live) },
  stopped: { name: '已关机', rows: c.db.resources.filter((r) => r.status === '已关机') },
  due: { name: '即将到期', rows: due.value },
}))
const shortcuts = [
  ['Cart','订购云服务器','create/rcs'], ['Server','管理实例','rcs'],
  ['Wallet','我的钱包','finance/flows'], ['File','月度账单','finance/flows/month'],
  ['Service','工单中心','tickets'], ['Notification','消息中心','messages'],
]
</script>
<template>
  <main class="overview" aria-label="控制台概览">
    <AccountSummary />
    <article class="panel todos">
      <div class="sectionHead">
        <h2>待办事项</h2>
        <button class="updated" aria-label="刷新数据" @click="c.refresh()">
          更新于 {{ time(c.updated).slice(11) }} <Glyph n="Refresh" />
        </button>
      </div>
      <div class="todoList">
        <button v-for="([title, count, path], i) in todo" :key="path" @click="c.go(path)">
          <strong :class="{ urgent: i === 1 && count }">{{ count }}</strong>
          <span>{{ title }}</span>
        </button>
      </div>
    </article>
    <article class="panel myProducts">
      <div class="sectionHead">
        <h2>我的云产品</h2>
        <button class="allResources" @click="c.go('all')">共 {{ c.db.resources.length }} 个资源 <Glyph n="ChevronRight" /></button>
        <div class="grow" />
        <t-button @click="c.go('catalog')"><template #icon><Glyph n="Add" /></template>订购产品</t-button>
      </div>
      <div class="productGrid" :class="{ triples: products.length === 9 }" v-if="products.length">
        <button v-for="product in products" :key="product.id" @click="c.go(product.id)">
          <ProductMark :type="product.id" />
          <span class="productCaption">{{ product.id === 'cdn' ? '内容分发' : product.title }}</span>
          <span class="productCount"><b>{{ product.count }}</b>{{ units[product.id] || '个' }}</span>
        </button>
        <button v-for="[name,count] in locations" :key="name" class="locationCount"
          @click="c.go('rcs/region/' + encodeURIComponent(name))">
          <span class="productMark"><RegionFlag :region="name" /></span>
          <span class="productCaption">{{ name }}</span>
          <span class="productCount"><b>{{ count }}</b>台</span>
        </button>
      </div>
      <div v-else class="empty"><Glyph n="Layers" />暂无云产品，创建资源后可在这里管理</div>
    </article>
    <article class="panel news">
      <div class="sectionHead"><h2>最近订单</h2><button class="link" @click="c.go('finance')">更多 <Glyph n="ChevronRight" /></button></div>
      <div class="newsItems">
        <button v-for="o in c.orderHistory.slice(0,5)" :key="o.id" @click="c.viewOrder(o)">
          <span class="truncate">{{ o.name }}</span><time>{{ orderStatus(o.status) }}</time>
        </button>
        <p v-if="!c.orderHistory.length" class="empty">暂无订单</p>
      </div>
    </article>
    <article class="panel monitor">
      <div class="sectionHead"><h2>最近收支</h2><button class="link" @click="c.go('finance/flows')">收支明细</button></div>
      <div class="newsItems">
        <button v-for="f in c.db.flows.slice(0,5)" :key="f.id" @click="c.go(f.orderId ? 'order/' + f.orderId : 'finance/flows')">
          <span class="truncate">{{ f.kind }} · {{ f.name }}</span><time>{{ time(f.time) }}　¥{{ money(f.amount) }}</time>
        </button>
        <p v-if="!c.db.flows.length" class="empty">暂无收支记录</p>
      </div>
    </article>
    <article class="panel renewals">
      <div class="sectionHead">
        <h2>即将到期</h2>
        <span class="quiet">7 天内</span>
        <div class="grow" />
        <button class="link" @click="c.go('all/due')">查看全部 <Glyph n="ChevronRight" /></button>
      </div>
      <div class="renewalList">
        <div v-for="r in due.slice(0, 3)" :key="r.id">
          <button :title="r.name" class="dueName" @click="c.detail(r)">
            <Glyph :n="icons[r.type]" />
            <span class="truncate" translate="no">{{ r.name }}</span>
            <small>{{ titles[r.type] }}<span>{{ days(r) <= 0 ? '已到期' : days(r) + ' 天后到期' }}</span></small>
          </button>
          <t-button v-if="c.canRenew(r)" variant="outline" size="small" theme="default" @click="c.renew(r)">续费</t-button>
        </div>
        <div v-if="!due.length" class="empty"><Glyph n="CheckCircle" />7 天内无到期资源</div>
      </div>
    </article>
    <article class="panel overviewTable">
      <div class="sectionHead">
        <h2>我的资源</h2>
        <button class="link" @click="c.go('all')">全部资源 <Glyph n="ChevronRight" /></button>
      </div>
      <div class="tabsRow">
        <button v-for="(group, key) in lists" :key="key" :class="{ active: resourceFilter === key }"
          @click="resourceFilter = key">{{ group.name }} ({{ group.rows.length }})</button>
      </div>
      <ResourceTable compact :rows="lists[resourceFilter].rows.slice(0, 8)" />
    </article>
    <article class="panel quick">
      <h2>快捷入口</h2>
      <button v-for="[icon, label, path] in shortcuts" :key="icon" @click="c.go(path)">
        <Glyph :n="icon" />{{ label }}<span v-if="path==='tickets'&&c.activeTickets.length" class="quiet">{{c.activeTickets.length}} 进行中</span><span v-if="path==='messages'&&c.unread" class="quiet">{{c.unread}} 未读</span><Glyph n="ChevronRight" />
      </button>
    </article>
  </main>
</template>
