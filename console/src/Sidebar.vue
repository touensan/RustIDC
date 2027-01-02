<script setup>
import { computed, nextTick, ref, watch } from 'vue'
import { useCloud } from './cloud'
import { actions, icons, titles } from './model'
import { byEntry, families } from './selection'

const c = useCloud()
const props=defineProps({category:String})
const emit=defineEmits(['selectCategory'])
const compute = c.sandbox ? ['rcs', 'rbm', 'gpu', 'rvh', 'rgs', 'app'] : ['rcs']
const network = c.sandbox ? ['domain', 'ssl', 'cdn'] : []
const leaf = (path, title = titles[path], icon = icons[path]) => ({ path, title, icon })
const purchases = computed(() => {
  if(c.sandbox) return [...compute, ...network].map(id => ({
    path: 'create/' + id, title: id === 'domain' ? '域名注册' : titles[id], label: actions[id],
  }))
  const plans = c.db.catalog.rcs.plans
  const entries = new Map()
  for(const plan of plans){
    const current=entries.get(plan.category)
    if(!current || byEntry(plan,current)<0) entries.set(plan.category,plan)
  }
  return families(plans).map(title=>{
    const offer=entries.get(title)
    return {path:'create/rcs/buy/'+encodeURIComponent(offer.id),title,label:'订购'+title,offer}
  })
})
const ownedPath=title=>'all/category/'+encodeURIComponent(title)
const owned=computed(()=>{
  if(c.sandbox)return [...compute,...network].map(id=>leaf(id))
  // Keep customers' existing resources reachable even after a category retires.
  const names=new Set(purchases.value.map(item=>item.title))
  for(const resource of c.db.resources)if(resource.productCategory)names.add(resource.productCategory)
  return [...names].map(title=>leaf(ownedPath(title),title))
})
const branches = computed(() => [
  {
    path: 'purchase', title: '订购产品', icon: 'Cart',
    children: [...purchases.value,leaf('catalog')],
  },
  { path: 'owned', title: '我的产品', icon: 'Layers', children: [leaf('all'),...owned.value] },
].filter(branch => branch.children.length))
const sections = computed(() => [
  { title: '', entries: c.sandbox ? [leaf('home'), leaf('tickets')] : [leaf('home'),leaf('tickets'),leaf('messages'),leaf('help')] },
  { title: '产品与服务', entries: [...branches.value,...(!c.db.visitor&&!c.sandbox?[leaf('hosting','网站主机','Internet')]:[]),...(c.sandbox?[]:[leaf('exchange','交易市场','Cart')])] },
  { title: '账户', entries: [
    leaf('account'), ...(!c.sandbox?[leaf('promotion'),leaf('developer','API 管理','Secured')]:[]), ...(!c.db.visitor && !c.sandbox ? [leaf('account/identity','实名认证','Certificate')] : []), leaf('finance/flows','我的钱包','Wallet'), leaf('finance','我的订单','FilePaste'), ...(!c.sandbox?[leaf('account/settings','账户设置','Setting')]:[]), ...(c.sandbox ? [leaf('logs')] : []),
  ] },
])
const compact = computed(() => c.mini && !c.mobile)
const active = computed(() => {
  if(!c.sandbox){
    if(c.page==='account'&&c.param==='settings')return 'account/settings'
    if(c.page==='all'&&c.param==='category')return ownedPath(c.tab)
    if(c.item?.productCategory)return ownedPath(c.item.productCategory)
    if(c.page==='rcs')return 'all'
    if(c.active==='create/rcs')return purchases.value.find(item=>item.title===props.category)?.path || 'purchase'
  }
  return c.active
})
const owner = computed(() => branches.value.find(branch => branch.path===active.value || branch.children.some(item => item.path === active.value))?.path)
const expanded = ref([owner.value || 'owned'])
const nav = ref(null)

function navigate(item){
  if(item.offer && props.category && c.page==='create' && (!c.tab || c.tab==='buy')){
    c.mobile=false
    if(item.title!==props.category)emit('selectCategory',item.offer)
    return
  }
  c.go(item.path)
}
function onExpand(values) {
  // Hovering a collapsed rail opens a temporary TDesign popup.
  if (!compact.value) expanded.value = values
}
function revealActive(event) {
  if (event && !event.target.matches('.currentBranch > .t-menu__sub.t-is-opened')) return
  const active = nav.value?.querySelector('[aria-current="page"]')
  const menu=active?.closest('.t-menu')
  if(!menu || !active.offsetHeight)return
  const item=active.getBoundingClientRect(), box=menu.getBoundingClientRect()
  menu.scrollTop+=Math.min(0,item.top-box.top)+Math.max(0,item.bottom-box.bottom)
}
watch([() => c.route.join('/'), active, () => c.mobile, compact], () => {
  if (owner.value && !expanded.value.includes(owner.value)) expanded.value = [...expanded.value, owner.value]
  nextTick(revealActive)
}, { immediate: true })
function openBranch(path) {
  if (!compact.value) return
  c.mini = false
  nextTick(() => { expanded.value = [path] })
}
</script>
<template>
  <t-aside class="sidebar">
    <nav ref="nav" aria-label="控制台导航" @transitionend="revealActive">
      <t-menu width="100%" :collapsed="compact" :value="active" :expanded="expanded" :expand-mutex="false" @expand="onExpand">
        <template v-for="group in sections" :key="group.title">
          <li v-if="group.title" class="navLabel">{{ group.title }}</li>
          <template v-for="entry in group.entries" :key="entry.path">
            <t-submenu v-if="entry.children" :value="entry.path" :data-group="entry.path"
              :class="{ currentBranch: owner === entry.path }">
              <template #icon>
                <Glyph :n="entry.icon" :aria-label="compact ? entry.title : undefined" @click="openBranch(entry.path)" />
              </template>
              <template #title>
                <span class="branchLabel" role="button" tabindex="0" :aria-expanded="expanded.includes(entry.path)"
                  @keydown.enter.prevent="$event.target.click()" @keydown.space.prevent="$event.target.click()">{{ entry.title }}</span>
              </template>
              <t-menu-item v-for="item in entry.children" :key="item.path" :value="item.path"
                :aria-label="item.label || (['catalog','all'].includes(item.path) ? item.title : '管理' + item.title)"
                :aria-current="active === item.path ? 'page' : null"
                role="link" tabindex="0" @click="navigate(item)" @keydown.enter.prevent="navigate(item)">
                {{ item.title }}
              </t-menu-item>
            </t-submenu>
            <t-menu-item v-else :value="entry.path" :aria-label="entry.title" role="link" tabindex="0"
              :aria-current="active === entry.path ? 'page' : null"
              @click="c.go(entry.path)" @keydown.enter.prevent="c.go(entry.path)">
              <template #icon><Glyph :n="entry.icon" :aria-label="compact ? entry.title : undefined" /></template>
              {{ entry.title }}<span v-if="!c.sandbox && !compact && entry.path==='messages' && c.unread" class="desk-count">{{ c.unread }}</span>
            </t-menu-item>
          </template>
        </template>
      </t-menu>
    </nav>
  </t-aside>
</template>
