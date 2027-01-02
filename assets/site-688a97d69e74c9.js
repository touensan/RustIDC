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
  get('meta[name="theme-color"]').content=dark?'#000000':'#ffffff'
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
  const link=get('[data-operator]')
  link.hidden=!user?.workspace
  if(user?.workspace){link.href=user.workspace;link.textContent=user.workspaceLabel}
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
  choose.href='/RustIDC/console/#/create/rcs/buy/'+encodeURIComponent(o.id)
  choose.setAttribute('aria-label',label+' '+o.name+' '+region(o))
  return choose
}
// The public catalog sends display specs in product-specific order. Preserve a new
// or custom spec verbatim when it doesn't match one of the known formats.
function describe(o){
  const words=(o.spec||'').split(/\s*·\s*/)
  let metrics=[],filter='',extra=''
  if(['rcs','rbm'].includes(o.family) && /^\d+ (核|线程)$/.test(words[0]) && words[1]?.endsWith(' 内存') && words[2]?.endsWith(' 硬盘') && words[3]?.endsWith(' Mbps')){
    const [cpu,mem,disk,bw,...rest]=words
    metrics=[['CPU',cpu],['内存',mem.slice(0,-3)],['硬盘',disk.slice(0,-3)],['带宽',bw]]
    filter=cpu
    extra=rest.join(' · ') || (o.charge==='package'?'不限流量':'')
  }else if(o.family==='rgs' && words.length===4){
    metrics=[['开服方式',words[0]],['计费',words[1].replace(/计费$/,'')],['内存',words[2]],['带宽',words[3]]]
    filter=words[0]
    extra=o.line!=='默认线路'?o.line:''
  }else if(o.family==='ros' && words.length===3 && words[0].endsWith(' 存储')){
    metrics=[['存储容量',words[0].slice(0,-3)],['带宽',words[1]],['存储类型',words[2]]]
    filter=words[2]
  }
  return {o,metrics,filter,extra}
}
function flag(o){
  const symbols=get('#symbols').content
  const code=({'中国香港':'hk','韩国':'kr','美国洛杉矶':'us','德国法兰克福':'de','日本东京':'jp'})[o.region] ||
    (/^cn-/.test(o.zone)||/中国|江苏|重庆|广东|浙江|湖北|华东|华南|华北|温州|绍兴/.test(o.region)?'cn':'')
  return (symbols.querySelector(`[data-flag="${code}"]`)||symbols.querySelector('svg')).cloneNode(true)
}
const arrow=()=>get('#symbols').content.querySelector('span svg').cloneNode(true)
const processor=o=>['rcs','rbm'].includes(o.family)?o.cpuLabel||o.hardware?.model||(o.machine!=='default'?o.machine:''):''
// One card layout for the home page, the finder and the product pages.
function offerCard({o,metrics,extra},tag='article',cls='offer',tool){
  const card=node(tag,cls)
  const top=node('div','offerTitle'),title=node('div')
  title.append(node('h3','',region(o)),node('span','model',[o.line!=='默认线路'&&o.line,o.name].filter(Boolean).join(' · ')))
  top.append(flag(o),title)
  const left=o.stock>0&&node('span','left','库存 '+o.stock+(o.family==='ros'?' 份':' 台'))
  if(tool||left)top.append(tool||left)
  card.append(top)
  if(metrics.length){
    const fields=node('dl','specs')
    const field=(name,value,wide)=>{
      const row=node('div',wide?'wide':'')
      row.append(node('dt','',name),node('dd','',value))
      row.title=value
      fields.append(row)
    }
    for(const [name,value] of metrics)field(name,value)
    if(metrics.length%2&&extra)field('说明',extra)
    else if(['rcs','rbm'].includes(o.family)&&extra)field('流量',extra.replace(/ 流量$/,' / 月'),true)
    if(processor(o))field('处理器',processor(o),true)
    card.append(fields)
  }else card.append(node('p','spec',o.spec||o.category))
  const foot=node('div','offerFoot')
  const buy=tag==='a'?node('span','btn','选购'):orderLink(o,cls==='plan'?'选择配置':'选购')
  buy.append(arrow())
  foot.append(price(monthly(o)),...(tool&&left?[left]:[]),buy)
  card.append(foot)
  return card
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
    offers.replaceChildren(...items.slice(page*limit,(page+1)*limit).map(o=>offerCard(describe(o),'article','plan')))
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
  if(list.id==='previewOffers')list.setAttribute('aria-busy','true')
  list.replaceChildren(node('p','notice','正在读取在售配置…'))
  try{
    const {offers:data}=await request('public/offers')
    const rows=data.filter(o=>o.id && o.periods?.length && !o.soldOut&&(o.stock==null||o.stock>0))
      .sort((a,b)=>monthly(a)-monthly(b))
    for(const mark of all('[data-price]')){
      const first=rows.find(o=>o.family===mark.dataset.price)
      if(first)mark.replaceChildren(price(monthly(first)))
      else if(rows.length)mark.textContent='暂无在售配置'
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
  } finally {
    if(list.id==='previewOffers')list.removeAttribute('aria-busy')
  }
}
if(!location.hash.startsWith('#/')&&(plans||get('#shortlist')||get('#previewOffers')))catalog()
