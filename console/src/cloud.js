import {siteName as defaultSiteName} from './brand.js'
import { inject, reactive, provide, watch, onMounted, onUnmounted } from 'vue'
import { MessagePlugin } from 'tdesign-vue-next'
import { expiring, titles, icons } from './model'
export const useCloud = () => inject('cloud')
export const toast = (content, theme = 'success') =>
  MessagePlugin[theme]({ content, placement: 'bottom', duration: 2200 })
export async function copy(value, sensitive = false) {
  try {
    await navigator.clipboard.writeText(value)
    toast('已复制')
    return true
  } catch {
    if (sensitive) toast('复制失败，请手动选择', 'error')
    else window.prompt('请复制以下内容', value)
    return false
  }
}
export function install(gateway, session=()=>null) {
  function syncAvatar(db) {
    db.avatar ||= db.user?.avatar || c.db?.avatar || session()?.avatar
    return db
  }
  watch(()=>session()?.avatar, avatar=>{
    if(c.db && avatar)c.db.avatar=avatar
  })
  let revision = 0, polls = 0, timer, disposed = false
  let savedTheme
  try { savedTheme = localStorage.getItem('rustidc-appearance') } catch {}
  const dark = savedTheme === 'dark'
  function reflectTheme(value) {
    document.documentElement.setAttribute('theme-mode', value ? 'dark' : 'light')
  }
  reflectTheme(dark)
  const c = reactive({
    dark,
    toggleTheme() {
      c.dark = !c.dark
      reflectTheme(c.dark)
      try { localStorage.setItem('rustidc-appearance', c.dark ? 'dark' : 'light') } catch {}
    },
    get shop() {
      return ['cart', 'order'].includes(this.page)
    },
    get cartCount() {
      return this.db.cart.reduce((n, item) => n + item.quantity, 0)
    },
    db: null,
    get avatarSeed(){
      return String(this.db.uid || this.db.user?.id || this.db.account || this.db.accountNo || this.db.user)
    },
    route: [],
    sandbox: gateway.sandbox,
    modal: null,
    busy: false,
    error: '',
    updated: 0,
    mobile: false,
    mini: false,
    get page() {
      return this.route[0] || 'home'
    },
    get param() {
      return this.route[1] || ''
    },
    get tab() {
      return this.route[2] || ''
    },
    get product() {
      return this.db && Object.hasOwn(this.db.catalog, this.page) ? this.db.catalog[this.page] : null
    },
    get item() {
      return this.db?.resources.find((x) => x.id === this.param && (x.type === this.page || this.page === 'rcs'))
    },
    get due() {
      return this.db.resources.filter(expiring)
    },
    payment:null,
    clock:Date.now(),
    get recharges(){
      const now=(this.db.serverTime||this.updated)+Math.max(0,this.clock-this.updated)
      return (this.db.recharges||[]).map(r=>{
        const channel=r.channel||'alipay'
        const status=r.paidAt?'已支付':r.review==='pending'?'待核款':r.review==='rejected'?'已驳回':r.expiresAt<=now?'已关闭':'待支付'
        const payAllowed=status==='待支付'&&(channel==='offline'||this.db.rechargeChannels?.[channel]===true)
        return {...r,channel,recharge:true,name:'账户充值',kind:'充值',payAllowed,status}

      })
    },
    get orderHistory(){
      return [...this.recharges,...this.db.orders].sort((a,b)=>b.created-a.created)
    },
    viewOrder(order){
      if(order.recharge)this.payment=order
      else this.go('order/'+order.id)
    },
    get pending() {
      return this.orderHistory.filter((x) => ['待支付','支付宝待付'].includes(x.status))
    },
    get unread() {
      return this.db.notices.filter((x) => !x.read).length + (this.db.desk?.unreadMessages || 0)
    },
    get activeTickets() {
      return this.db.tickets.filter((x) => x.status !== '已关闭')
    },
    get active() {
      if (this.page === 'create') {
        return this.tab && !['edit','buy'].includes(this.tab) ? this.param : 'create/' + this.param
      }
      if (this.page === 'finance' && this.param === 'flows') return 'finance/flows'
      if (this.page === 'account' && this.param === 'identity') return 'account/identity'
      if (this.page === 'order') return 'finance'
      return this.page
    },
    get pages() {
      return Object.keys(titles).filter((x) => !['create', 'order'].includes(x))
    },
    icons,
    titles,
    pricing: gateway.pricing,
    quote: data => gateway.quote(data),
    recovering: false,
    canRenew: r => gateway.sandbox || r.capabilities?.includes('renew') && (r.stockRate ? r.expires>Date.now() : c.db.offers.some(o => o.id === r.offerId && o.periods.length)),
    metrics: (query) => gateway.metrics(query),
    readNotice(notice) {
      c.open('公告详情', { notice })
      if (!notice.read) c.send('已读', { id: notice.id }, '')
    },
    go(path = 'home') {
      c.mobile = false
      c.modal = null
      if (location.hash !== '#/' + path) location.hash = '/' + path
    },
    open(kind, values = {}) {
      if(kind==='账户充值'&&!c.db.visitor){
        c.go('finance/flows/recharge')
        requestAnimationFrame(()=>document.getElementById('recharge')?.scrollIntoView({block:'center'}))
        return
      }
      c.modal = { kind, ...values }
      c.mobile = false
    },
    detail(r, tab = '') {
      c.go(r.type + '/' + r.id + (tab ? '/' + tab : ''))
    },
    renew(r) {
      if(r.stockRate)return c.open('自有实例续费',{r})
      // The live catalog keeps every product under one key.
      c.go('create/' + (Object.hasOwn(c.db.catalog, r.type) ? r.type : 'rcs') + '/' + r.id)
    },
    async refresh(show = true) {
      if (c.busy) return
      const token = ++revision
      if (show) polls = 0
      if (!c.db) c.error = ''
      try {
        const db = await gateway.load()
        if (disposed || token !== revision) return
        c.db = syncAvatar(db)
        c.updated = Date.now()
        c.error = ''
        c.recovering = false
        if (show) toast('数据已刷新')
      } catch {
        if (token !== revision || disposed) return
        if (!c.db) c.error = '读取控制台数据失败，请重试'
        else if (show) toast('刷新失败，请重试', 'error')
      } finally {
        if (token === revision) schedule()
      }
    },
    async send(action, data = {}, message = action + '成功') {
      if (c.busy || c.recovering) return null
      revision++
      polls = 0
      c.busy = true
      try {
        const { snapshot, result } = await gateway.execute(action, data, c.db.version)
        if (disposed) return null
        if (!snapshot) {
          c.recovering = true
          return result
        }
        c.db = syncAvatar(snapshot)
        c.updated = Date.now()
        if (message) toast(message)
        return result ?? true
      } catch (e) {
        toast(e.message, 'error')
        return null
      } finally {
        c.busy = false
        schedule()
      }
    },
  })
  function schedule() {
    clearTimeout(timer)
    if (disposed || gateway.sandbox || !c.db || polls >= 30) return
    const active = c.recovering || c.item || ['finance','order'].includes(c.page) ||
      c.db.orders.some(o => ['已冻结','开通中','核对中','部分交付'].includes(o.status))
    if (active) timer = setTimeout(() => {
      polls++
      c.refresh(false)
    }, polls < 6 ? 3000 : 10000)
  }
  function route() {
    // Older bookmarks used the mixed More catalog for several resource types.
    if (location.hash === '#/more') history.replaceState(null, '', '#/all')
    c.route = location.hash.split('?')[0].replace(/^#\/?/, '').split('/').map((part) => {
      try {
        return decodeURIComponent(part)
      } catch {
        return part
      }
    })
    c.mobile = false
    c.payment=null
    c.modal = null
    document.title = (titles[c.page] || '控制台') + ' - ' + defaultSiteName
    polls = 0
    schedule()
    if (!c.db) window.scrollTo(0, 0)
  }
  function shortcut(e) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault()
      c.open('搜索')
    }
    if (e.key === 'Escape') c.mobile = false
  }
  let tick
  function restore(e){if(e.persisted){c.payment=null;c.refresh(false)}}
  onMounted(() => {
    window.addEventListener('pageshow',restore)
    tick=setInterval(()=>{if(c.db?.recharges?.length)c.clock=Date.now()},1000)
    route()
    c.refresh(false)
    window.addEventListener('hashchange', route)
    window.addEventListener('keydown', shortcut)
  })
  onUnmounted(() => {
    clearInterval(tick)
    window.removeEventListener("pageshow",restore)
    disposed = true
    clearTimeout(timer)
    window.removeEventListener('hashchange', route)
    window.removeEventListener('keydown', shortcut)
  })
  provide('cloud', c)
  return c
}
