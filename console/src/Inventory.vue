<script setup>
import Pager from './Pager.vue'
import { collections } from './productInfo'
import ProductMark from './ProductMark.vue'
import RegionFlag from './RegionFlag.vue'
import { byEntry, families, matches, soldOut, unique } from './selection'
import { ref, computed, watch } from 'vue'
import { useCloud } from './cloud'
import { actions, expiring, money, titles, domainLike } from './model'
import ResourceTable from './ResourceTable.vue'
const c = useCloud()
const size=ref(10), catalogSize=ref(12)
const page = ref(1),
  query = ref(''),
  filter = ref(c.param === 'due' ? '即将到期' : c.param === 'verify' ? '待验证' : '全部'),
  region = ref(c.param === 'region' && c.tab ? c.tab : '全部地域')
const products = computed(() => Object.values(c.db.catalog).filter(p => p.plans.length &&
  (p.title + p.description + actions[p.id] + p.plans.map(o => o.name).join(' ')).toLowerCase().includes(query.value.toLowerCase().trim()),
))
const category = ref(''), group = ref('')
const classes = computed(()=>families(c.db.offers))
const visible = computed(()=>c.db.offers.filter(o=>o.periods.length && (!category.value||category.value===o.category) && matches(o,query.value)))
const groups = computed(()=>unique(visible.value.map(o=>o.group)))
const offers = computed(()=>collections(visible.value.filter(o=>!group.value||o.group===group.value).sort(byEntry)))
watch([category,query],()=>group.value='')
watch([category,query,group],()=>page.value=1)
const orderLabel = computed(() => actions[c.page] || '订购产品')
const ownedCategory=c.page==='all'&&c.param==='category'?c.tab:''
const entry=computed(()=>ownedCategory?c.db.catalog.rcs.plans.filter(o=>o.category===ownedCategory).sort(byEntry)[0]:null)
const purchase=computed(()=>entry.value?'create/rcs/buy/'+encodeURIComponent(entry.value.id):c.product?'create/'+c.page:'catalog')
const list = computed(() => c.db.resources.filter(r=>ownedCategory?r.productCategory===ownedCategory:!c.product||r.type===c.page))
const filters = computed(() => [
  '全部',
  ...new Set([...list.value.map((r) => r.status), ...(c.page === 'ssl' ? ['待验证'] : [])]),
  '即将到期',
])
const count = (r, s) => s === '全部' || (s === '即将到期' ? expiring(r) : r.status === s)
const rows = computed(() =>
  list.value.filter(
    (r) =>
      count(r, filter.value) &&
      (region.value === '全部地域' || region.value === r.region) &&
      [r.name, r.id, titles[r.type], r.ip].join(' ').toLowerCase().includes(query.value.toLowerCase().trim()),
  ),
)
function selectFilter(value) {
  filter.value = value
  page.value = 1
}
function clearFilters() {
  query.value = ''
  region.value = '全部地域'
  selectFilter('全部')
}
</script>
<template>
  <div class="pageHead">
    <h1>{{ ownedCategory || titles[c.page] }}</h1>
    <div class="grow" />
    <t-input v-if="c.page === 'catalog'" class="catalogSearch" v-model="query" clearable placeholder="搜索产品或功能">
      <template #prefix-icon><Glyph n="Search" /></template>
    </t-input>
    <t-button v-else-if="list.length" @click="c.go(purchase)"><template #icon><Glyph n="Add" /></template>{{ orderLabel }}</t-button>
  </div>
  <template v-if="c.page === 'catalog'">
    <template v-if="!c.sandbox">
    <article class="panel browseFilters">
      <div class="picks familyTabs"><button :data-product-label="name||null" v-for="name in ['',...classes]" :key="name" :aria-pressed="name===category" @click="category=name">{{name||'全部分类'}}</button></div>
      <div class="specTools"><t-select style="width:min(235px,100%)" v-model="group" filterable :options="[{label:'全部分组',value:''},...groups.map(g=>({label:g,value:g}))]"/>
        <small>{{offers.length}} 组 · 按地域和线路归类</small></div>
    </article>
    <Pager v-model:page="page" v-model:size="catalogSize" :total="offers.length" :sizes="[6,12,24,48]">
      <div class="catalog serverPlans" style="margin-top:var(--g)">
        <article class="panel" v-for="o in offers.slice((page-1)*catalogSize,page*catalogSize)" :key="o.id">
          <div class="row"><RegionFlag :zone="o.zone" :region="o.region"/><h2>{{o.heading}}</h2></div>
          <p>{{o.sub}} <small>{{o.count}} 种规格</small></p>
          <div class="lineSummary">{{o.models}}</div>
          <div class="sectionHead">
            <span v-if="o.min"><b>¥{{ money(o.min.price) }}</b> / {{ o.min.label }}起</span>
            <span v-else>{{soldOut(o)?'暂时缺货':o.category}}</span>
            <t-button theme="default" variant="outline" @click="c.go('create/rcs/buy/' + o.id)">查看配置 <Glyph n="ChevronRight"/></t-button>
          </div>
        </article>
      </div>
    </Pager>
    </template>
    <div class="catalog" v-else>
      <article class="panel" v-for="p in products" :key="p.id">
        <div class="row"><ProductMark :type="p.id" /><h2>{{ p.title }}</h2></div>
        <p>{{ p.description }}</p>
        <div class="quiet">{{ p.plans[0].name }}　·　{{ p.plans[0].spec || p.plans[0].cpu }}</div>
        <div class="sectionHead">
          <span v-if="c.sandbox"><b>¥{{ money(p.plans[0].price) }}</b> / {{ p.period === 12 ? '年' : p.period === 3 ? '季' : '月' }}起</span>
          <span v-else><b>¥{{ money(p.plans[0].periods[0].price) }}</b> / {{ p.plans[0].periods[0].label }}</span>
          <t-button variant="outline" theme="primary"  @click="c.go('create/' + p.id)">{{ actions[p.id] }}</t-button>
        </div>
      </article>
    </div>
    <div v-if="c.sandbox ? !products.length : !offers.length" class="empty">未找到相关产品</div>
  </template>
  <article v-else-if="!list.length" class="panel inventory emptyInventory">
    <ProductMark v-if="c.product" :type="c.page" />
    <Glyph v-else n="Layers" />
    <h2>暂无{{ ownedCategory || c.product?.title || '资源' }}</h2>
    <p>订购并开通后，可在这里查看配置、管理服务和办理续费。</p>
    <t-button @click="c.go(purchase)"><template #icon><Glyph n="Add" /></template>{{ orderLabel }}</t-button>
  </article>
  <article v-else class="panel inventory">
    <div class="tabsRow">
      <button
        v-for="f in filters"
        :key="f"
        :class="{ active: filter === f }"
        @click="selectFilter(f)"
      >
        {{ f }} ({{ list.filter((r) => count(r, f)).length }})
      </button>
    </div>
    <div class="toolbar">
      <t-select
        v-if="!domainLike(c.page)"
        v-model="region"
        :options="
          ['全部地域', ...new Set(list.map((r) => r.region))].map((value) => ({ value, label: value }))
        "
        @change="page = 1"
      />
      <t-input
        v-model="query"
        clearable
        :placeholder="domainLike(c.page) ? '搜索域名或 ID' : '搜索资源名称、IP 或 ID'"
        @change="page = 1"
        ><template #prefix-icon><Glyph n="Search" /></template
      ></t-input>
      <button v-if="query || region !== '全部地域' || filter !== '全部'" class="link" @click="clearFilters">清空筛选</button>
      <div class="grow" />
      <t-button theme="default" variant="outline" shape="square" aria-label="刷新" @click="c.refresh()"
        ><Glyph n="Refresh"
      /></t-button>
    </div>
    <Pager v-model:page="page" v-model:size="size" :total="rows.length">
      <div v-if="!rows.length" class="empty filteredEmpty">
        <Glyph n="Search" />没有匹配的资源
        <t-button theme="default" variant="outline" @click="clearFilters">查看全部{{ ownedCategory || c.product?.title || '资源' }}</t-button>
      </div>
      <ResourceTable v-else :rows="rows.slice(size * (page - 1), size * page)" :type="ownedCategory || c.product?.id" />
    </Pager>
  </article>
</template>

<style scoped>
.catalog.serverPlans { grid-template-columns: repeat(auto-fill,minmax(min(270px,100%),1fr)); }
.serverPlans .panel { display: flex; flex-direction: column; }
.plan-spec { display:grid; grid-template-columns: repeat(2, minmax(0,1fr)); margin-top: 9px; gap: 7px 10px; font-size: 13px; color: var(--sub); flex: 1; }
.plan-spec span { overflow-wrap: anywhere; }
.serverPlans .sectionHead { justify-content: space-between; }
</style>
