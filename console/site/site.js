const get=selector=>document.querySelector(selector)
const all=selector=>Array.from(document.querySelectorAll(selector))
const nav=get('#navBtn'), menu=get('.drop')
const mobile=matchMedia('(max-width:1020px)')
const drawer=get('#mainNav')
function navigation(open){
  drawer.classList.toggle('show',open)
  nav.setAttribute('aria-expanded',String(open))
  nav.setAttribute('aria-label',open?'收起导航':'展开导航')
  for(const el of all('main,footer,.bar>.brand,.tools'))el.inert=open
  if(!open)menu.open=false
}
mobile.addEventListener('change',()=>navigation(false))
nav.addEventListener('click',()=>navigation(!drawer.classList.contains('show')))
document.addEventListener('click',e=>{
  if(!menu.contains(e.target))menu.open=false
  if(e.target.closest('.veil')||e.target.closest('a')||!e.target.closest('.mast')){
    if(drawer.classList.contains('show'))nav.focus({preventScroll:true})
    navigation(false)
  }
})
document.addEventListener('keydown',e=>{
  if(e.key!=='Escape')return
  if(menu.open){menu.open=false;menu.querySelector('summary').focus()}
  else if(drawer.classList.contains('show')){navigation(false);nav.focus()}
})
document.addEventListener('focusin',e=>{if(!menu.contains(e.target))menu.open=false})

const search=get('#query')
if(search){
  const filter=()=>{
    const terms=search.value.trim().toLowerCase().split(/\s+/)
    for(const group of all('.topic')){
      const title=group.querySelector('h3').textContent
      for(const row of group.querySelectorAll('a')){
        const content=(title+row.textContent).toLowerCase()
        row.hidden=terms.some(t=>!content.includes(t))
      }
      group.hidden=!group.querySelector('a:not([hidden])')
    }
    get('#noResult').hidden=!!get('.topic:not([hidden])')
  }
  search.addEventListener('input',filter)
  filter()
}

async function request(path){
  const ctl=new AbortController()
  const timer=setTimeout(()=>ctl.abort(),12000)
  try {
    const res=await fetch('/api/v1/'+path,{mode:'same-origin',cache:'no-store',signal:ctl.signal})
    if(!res.ok)throw Error('Request failed')
    return await res.json()
  } finally {clearTimeout(timer)}
}
const appearance='rustidc-appearance'
const theme=get('#theme')
function applyTheme(mode){
  const dark=mode==='dark'
  document.documentElement.setAttribute('theme-mode',dark?'dark':'light')
  theme.title=dark?'切换到日间模式':'切换到夜间模式'
  theme.setAttribute('aria-label',theme.title)
  get('meta[name="theme-color"]').content=dark?'#080a0e':'#ffffff'
}
function restoreTheme(){
  try {applyTheme(localStorage.getItem(appearance))}
  catch {applyTheme(document.documentElement.getAttribute('theme-mode'))}
}
restoreTheme()
theme.onclick=()=>{
  const mode=document.documentElement.getAttribute('theme-mode')==='dark'?'light':'dark'
  applyTheme(mode)
  try {localStorage.setItem(appearance,mode)} catch {}
}

const account=get('.identity')
const signout=get('#signout')
let authVersion=0
function reflect(user){
  account.hidden=!user
  if(!user)account.open=false
  get('[data-operator]').hidden=!user?.admin
  get('#role').textContent=user?.admin?'管理员':'我的账户'
  for(const a of all('[data-anon]'))a.hidden=!!user
}
async function auth(){
  if(location.hash.startsWith('#/'))return
  const version=++authVersion
  const state=await request('auth/state').catch(()=>null)
  if(version===authVersion)reflect(state?.user)
}
document.addEventListener('click',e=>{if(!account.contains(e.target))account.open=false})
document.addEventListener('keydown',e=>{
  if(e.key==='Escape'&&account.open){account.open=false;account.querySelector('summary').focus()}
})
signout.onclick=async()=>{
  if(signout.disabled)return
  signout.disabled=true
  try {
    const res=await fetch('/api/v1/auth/logout',{
      method:'POST',mode:'same-origin',credentials:'same-origin',redirect:'error',cache:'no-store',
      headers:{'X-RustIDC':'1','Content-Type':'application/json','Idempotency-Key':crypto.randomUUID()},body:'{}',
      signal:AbortSignal.timeout(15000)
    })
    if(!res.ok||!(await res.json()).ok)throw Error('logout failed')
    ++authVersion
    reflect(null)
    try {localStorage.setItem('rustidc-signout',String(Date.now()))} catch {}
    get('[data-anon]').focus()
  } catch {
    signout.textContent='退出失败，重试'
  } finally {signout.disabled=false}
}
window.addEventListener('storage',e=>{
  if(e.key===appearance)restoreTheme()
  if(e.key==='rustidc-signout'){++authVersion;reflect(null)}
})
window.addEventListener('pagehide',()=>{++authVersion;reflect(null)})
window.addEventListener('pageshow',e=>{if(e.persisted){restoreTheme();auth()}})
document.addEventListener('visibilitychange',()=>{if(!document.hidden){restoreTheme();auth()}})
auth()

function node(tag,cls='',text=''){
  const el=document.createElement(tag)
  el.className=cls
  el.textContent=text
  return el
}
function control(text,click){
  const b=node('button','',text)
  b.type='button'
  b.addEventListener('click',click)
  return b
}
const region=o=>o.region||'其他'
const monthly=o=>!o.metered && o.periods.find(p=>p.code==='monthly' && Number.isSafeInteger(p.price) && p.price>0)?.price || Infinity
const cost=fen=>Number.isFinite(fen)?'¥'+Number((fen/100).toFixed(2)):''
function price(fen){
  const el=node('span','price')
  if(Number.isFinite(fen))el.append(node('b','',cost(fen)),' / 月起')
  else el.textContent='按配置报价'
  return el
}
function orderLink(o,label){
  const choose=node('a','btn',label)
  choose.href='/console/#/create/rcs/buy/'+encodeURIComponent(o.id)
  choose.setAttribute('aria-label',label+' '+o.name+' '+region(o))
  return choose
}
function plan(o){
  const item=node('article','plan')
  const header=node('div','planHead')
  const location=node('span','region',region(o))
  header.append(location,node('h3','',o.name))
  const line=node('p','spec',o.spec || o.category)
  const footer=node('div','planPrice')
  const choose=orderLink(o,'选择配置')
  footer.append(price(monthly(o)),choose)
  item.append(header,line)
  const details=[o.group!==o.region && o.group, o.family==='rcs' && o.machine, o.family==='rcs' && ({package:'不限流量',package_traffic:'流量叠加'})[o.charge]].filter(Boolean)
  if(details.length)item.append(node('p','line',details.join(' · ')))
  item.append(footer)
  return item
}
// Reserve only the visible extent when a shorter panel replaces a long one.
function keepPosition(anchor,update){
  const top=anchor.getBoundingClientRect().top
  document.body.style.minHeight=scrollY ? Math.ceil(scrollY+innerHeight)+'px' : ''
  update()
  const delta=anchor.getBoundingClientRect().top-top
  if(Math.abs(delta)>1)scrollBy({top:delta,behavior:'instant'})
}
const plans=get('#plans'),offers=get('#offerList'),regions=get('#regions'),pages=get('#pages')
function display(rows){
  if(!rows.length){
    offers.replaceChildren(node('p','notice','暂无可售配置，请稍后再来查看。'))
    return
  }
  let page=0, area=''
  const limit=6
  const areas=['',...new Set(rows.map(region))]
  const requested=new URLSearchParams(location.search).get('region')
  if(areas.includes(requested))area=requested
  const tabs=areas.map(key=>control(key||'全部地域',()=>keepPosition(regions,()=>{area=key;page=0;update()})))
  regions.replaceChildren(...tabs)
  if(area){
    const button=tabs[areas.indexOf(area)]
    regions.scrollLeft=button.offsetLeft-regions.offsetLeft-(regions.clientWidth-button.offsetWidth)/2
  }
  function change(n){
    page+=n
    keepPosition(regions,update)
  }
  function update(){
    tabs.forEach((tab,i)=>tab.setAttribute('aria-pressed',String(areas[i]===area)))
    const items=rows.filter(o=>!area||region(o)===area)
    const total=Math.ceil(items.length/limit)
    offers.replaceChildren(...items.slice(page*limit,(page+1)*limit).map(plan))
    const prev=control('上一页',()=>change(-1)), next=control('下一页',()=>change(1))
    prev.disabled=page===0
    next.disabled=page+1===total
    pages.replaceChildren(prev,node('span','',`${page+1} / ${total}`),next)
    pages.hidden=total<2
  }
  update()
}
const locationsView=get('#globe')?initHome():null
async function catalog(){
  const list=offers||get('#shortlist')||get('#previewOffers')
  list.replaceChildren(node('p','notice','正在读取在售配置…'))
  try{
    const {offers:data}=await request('public/offers')
    const rows=data.filter(o=>o.id && o.periods?.length && (o.stock==null||o.stock>0))
      .sort((a,b)=>monthly(a)-monthly(b))
    for(const mark of all('[data-price]')){
      const first=rows.find(o=>o.family===mark.dataset.price)
      if(first)mark.replaceChildren(price(monthly(first)))
    }
    if(plans)display(rows.filter(o=>o.family===plans.dataset.family))
    else {
      mountSelection(rows)
      if(locationsView)showLocations(rows,locationsView)
    }
  } catch {
    const err=node('p','notice','暂时无法读取配置。')
    err.append(control('重新加载',catalog))
    list.replaceChildren(err)
  }
}
if(!location.hash.startsWith('#/')&&(plans||get('#shortlist')||get('#previewOffers')))catalog()
