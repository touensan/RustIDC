// Only walk supplier display metadata, never requests, form data, account
// records, support messages or arbitrary DOM nodes. Keep raw API objects intact.
const fields = new Set('name title category group spec description region line machine label unit cpuLabel networkTags'.split(' '))
const children = new Set('hardware dataDiskRates diskRates ipRates packs options periods values'.split(' '))
const pools = {public:new Set(), admin:new Set()}
const words = /[㐀-䶿一-鿿]{1,120}/g
const isTerm = /^[㐀-䶿一-鿿]{1,120}$/
const storage = lang => 'rustidc:catalog:v1:'+lang
const valid = t => typeof t==='string' && t.trim() && t.length<=2048 && !/[<>\u0000-\u001f]/.test(t)
function collect(data, pool) {
  if(Array.isArray(data)) {
    for(const entry of data) collect(entry,pool)
  } else if(data && typeof data==='object') {
    for(const [key,value] of Object.entries(data)) {
      if(children.has(key)) collect(value,pool)
      else if(fields.has(key)) {
        for(const label of Array.isArray(value)?value:[value])
          if(typeof label==='string') for(const word of label.match(words)||[]) pool.add(word)
      }
    }
  }
}

let active, timer
export function registerProducts(path,data) {
  let records
  if(['/console','/public/offers','/admin/overview'].includes(path)) records=data.offers
  else if(['/admin/catalog','/admin/rain'].includes(path)) records=data.items
  else if(path.startsWith('/public/selection/') || path==='/offers') records=data
  if(!records) return
  const pool = path.startsWith('/admin/')?pools.admin:pools.public
  const before = pool.size
  collect(records,pool)
  if(pool.size>before) schedule()
}

export function startCatalog(lang,seed,repaint) {
  clearTimeout(timer)
  const cached = new Map()
  try {
    const data = JSON.parse(localStorage.getItem(storage(lang)))
    if(data && !Array.isArray(data)) for(const [key,text] of Object.entries(data))
      if(isTerm.test(key) && valid(text)) cached.set(key,text)
  } catch { /* Storage restrictions should not block the order form. */ }
  active = lang==='zh'?null:{lang,seed,cached,pending:false,repaint,staff:new Map(),attempts:new Map()}
  schedule()
}
export function catalogText(key) {
  if(!active) return
  return active.seed[key] ?? active.cached.get(key) ?? active.staff.get(key)
}
export function isProductTerm(key) {
  return pools.public.has(key) || pools.admin.has(key)
}
function schedule(delay=40) {
  if(!active || active.pending) return
  clearTimeout(timer)
  timer=setTimeout(()=>fill(active),delay)
}
async function fill(state) {
  if(!state || state!==active || state.pending || !navigator.onLine) return
  state.pending=true
  let again=false
  try {
    for(const [scope,pool] of Object.entries(pools)) {
      if(scope==='admin' && !location.hash.startsWith('#/admin')) continue
      const missing=[...pool].filter(t=>catalogText(t)==null && (state.attempts.get(t)||0)<3)
      if(!missing.length) continue
      const batch=missing.slice(0,64)
      const controller=new AbortController()
      const timeout=setTimeout(()=>controller.abort(),10500)
      for(const key of batch) state.attempts.set(key,(state.attempts.get(key)||0)+1)
      try {
        const response=await fetch('/api/v1/'+scope+'/i18n/'+state.lang,{
          method:'POST',credentials:'same-origin',mode:'same-origin',redirect:'error',
          headers:{'Content-Type':'application/json','X-RustIDC':'1','Idempotency-Key':crypto.randomUUID()},
          signal:controller.signal,body:JSON.stringify({terms:batch}),
        })
        if(!response.ok) break
        const dict=await response.json()
        if(state!==active) return
        const target=scope==='public'?state.cached:state.staff
        for(const key of batch) if(valid(dict?.[key])) target.set(key,dict[key])
        if(scope==='public') {
          try { localStorage.setItem(storage(state.lang), JSON.stringify(Object.fromEntries(state.cached))) } catch {}
        }
        state.repaint()
        again=batch.every(t=>catalogText(t)!=null)
      } finally { clearTimeout(timeout) }
      break
    }
  } catch { /* Preserve existing labels on network errors. Never cache misses. */ }
  finally {
    state.pending=false
    if(state===active && Object.entries(pools).some(([scope,pool])=>
      (scope==='public'||location.hash.startsWith('#/admin')) &&
      [...pool].some(k=>catalogText(k)==null&&(state.attempts.get(k)||0)<3))) schedule(again?60:3000)
  }
}
if(typeof window!=='undefined') window.addEventListener('online',()=>{active?.attempts.clear();schedule()})
