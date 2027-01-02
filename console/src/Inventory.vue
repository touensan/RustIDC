<script setup>
import Pager from './Pager.vue'
import { collections } from './productInfo'
import ProductMark from './ProductMark.vue'
import RegionFlag from './RegionFlag.vue'
import { byEntry, families, matches, soldOut, unique } from './selection'
import { ref, computed, watch, onBeforeUnmount } from 'vue'
import { useCloud } from './cloud'
import { actions, expiring, money, titles, domainLike } from './model'
import ResourceTable from './ResourceTable.vue'
import { useView } from './viewMode'
const c = useCloud()
const view = useView()
const narrow = window.matchMedia('(max-width:650px)')
const shortSearch = ref(narrow.matches)
const updateSearchWidth = () => { shortSearch.value = narrow.matches }
narrow.addEventListener('change', updateSearchWidth)
onBeforeUnmount(() => narrow.removeEventListener('change', updateSearchWidth))
const searchLabel = computed(() => domainLike(c.page) ? '搜索域名或 ID' : '搜索资源名称、IP 或 ID')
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
// Region menus can render outside the canvas, and typing need not trigger a click.
const inventory = ref(null)
watch([region, query, filter], () => {
  const panel = inventory.value
  if (panel) panel.style.minHeight = window.scrollY
    ? Math.max(0, Math.ceil(window.innerHeight - panel.getBoundingClientRect().top)) + 'px'
    : ''
})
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
  <template v-if="c.page === 'catalog'">
    <div class="pageHead">
      <h1>{{ titles[c.page] }}</h1>
      <div class="grow" />
      <t-input class="catalogSearch" v-model="query" clearable placeholder="搜索产品或功能">
        <template #prefix-icon><Glyph n="Search" /></template>
      </t-input>
    </div>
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
  <article v-else ref="inventory" class="panel inventory">
    <div class="pageHead inventoryHead">
      <h1>{{ ownedCategory || titles[c.page] }}</h1>
      <t-button v-if="list.length" theme="primary" @click="c.go(purchase)">
        <template #icon><Glyph n="Add" /></template>{{ orderLabel }}
      </t-button>
    </div>
    <div v-if="!list.length" class="emptyInventory">
      <ProductMark v-if="c.product" :type="c.page" />
      <Glyph v-else n="Layers" />
      <h2>暂无{{ ownedCategory || c.product?.title || '资源' }}</h2>
      <p>订购并开通后，可在这里查看配置、管理服务和办理续费。</p>
      <t-button @click="c.go(purchase)"><template #icon><Glyph n="Add" /></template>{{ orderLabel }}</t-button>
    </div>
    <template v-else>
      <div class="inventoryControls">
        <div class="tabsRow">
          <button
            v-for="f in filters"
            :key="f"
            :class="{ active: filter === f }"
            :aria-pressed="filter === f"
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
            :aria-label="searchLabel"
            :placeholder="shortSearch ? '搜索' : searchLabel"
            @change="page = 1"
            ><template #prefix-icon><Glyph n="Search" /></template
          ></t-input>
          <button v-if="query || region !== '全部地域' || filter !== '全部'" class="link" @click="clearFilters">清空筛选</button>
          <t-button theme="default" variant="outline" shape="square" aria-label="刷新" @click="c.refresh()"
            ><Glyph n="Refresh"
          /></t-button>
          <ViewSwitch v-model="view"/>
        </div>
      </div>
      <Pager v-model:page="page" v-model:size="size" :total="rows.length">
        <div v-if="!rows.length" class="empty filteredEmpty">
          <Glyph n="Search" />没有匹配的资源
          <t-button theme="default" variant="outline" @click="clearFilters">查看全部{{ ownedCategory || c.product?.title || '资源' }}</t-button>
        </div>
        <ResourceTable v-else :view="view" :rows="rows.slice(size * (page - 1), size * page)" :type="ownedCategory || c.product?.id" />
      </Pager>
    </template>
  </article>
</template>

<style scoped>
.catalog.serverPlans { grid-template-columns: repeat(auto-fill,minmax(min(270px,100%),1fr)); }
.serverPlans .panel { display: flex; flex-direction: column; }
.plan-spec { display:grid; grid-template-columns: repeat(2, minmax(0,1fr)); margin-top: 9px; gap: 7px 10px; font-size: 13px; color: var(--sub); flex: 1; }
.plan-spec span { overflow-wrap: anywhere; }
.serverPlans .sectionHead { justify-content: space-between; }
.inventory { container-type:inline-size; }
.inventoryHead { justify-content:space-between; flex-wrap:wrap; margin-bottom:18px; }
.inventoryHead h1 { font-size:clamp(18px, 2cqi, 21px); }
.inventoryHead :deep(.t-button) { min-height:34px; padding-inline:18px; font-weight:600; }
.inventoryControls {
  display:flex;
  align-items:center;
  justify-content:space-between;
  flex-wrap:wrap;
  gap:12px 16px;
  margin-bottom:16px;
}
.inventoryControls .tabsRow { margin:0; gap:2px; padding:3px; border-radius:7px; }
.inventoryControls .tabsRow > button {
  min-height:32px;
  padding:5px 12px;
  border-radius:5px;
  font-size:13px;
  font-variant-numeric:tabular-nums;
  white-space:nowrap;
}
.inventoryControls .tabsRow > button.active { color:var(--accent); }
.inventoryControls .toolbar { flex:1 1 420px; min-width:0; justify-content:flex-end; margin:0; gap:8px; }
.inventoryControls :deep(.toolbar > .t-select__wrap) { flex:0 1 140px; min-width:0; }
.inventoryControls :deep(.toolbar > .t-input__wrap) { flex:1 1 180px; max-width:280px; min-width:0; }
.inventoryControls .toolbar :deep(.t-input) { min-height:32px; }
.inventoryControls .toolbar :deep(.t-button) { width:32px; height:32px; flex:none; }
.inventoryControls .toolbar .link { font-size:13px; }
@container (max-width:740px) {
  .inventoryControls .toolbar { flex-basis:100%; justify-content:flex-start; }
  .inventoryControls :deep(.toolbar > .t-input__wrap) { max-width:none; }
}
@container (max-width:520px) {
  .inventoryHead { margin-bottom:14px; }
  .inventoryControls .tabsRow { width:100%; flex-wrap:wrap; }
  .inventoryControls .tabsRow > button {
    flex:1 1 auto;
    max-width:100%;
    padding-inline:5px;
    white-space:normal;
    overflow-wrap:anywhere;
  }
  .inventoryControls :deep(.toolbar > .t-select__wrap) { flex-basis:36%; }
  .inventoryControls :deep(.toolbar > .t-input__wrap) { flex-basis:calc(64% - 8px); }
  .inventoryControls .toolbar > .viewSwitch { margin-left:auto; }
  .inventoryControls .toolbar .link { order:1; flex-basis:100%; justify-content:flex-start; }
  .inventoryControls .toolbar :deep(.t-input), .inventoryControls .tabsRow > button { min-height:36px; }
  .inventoryControls .toolbar :deep(.t-button) { width:36px; height:36px; }
}
</style>
