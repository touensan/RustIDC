import { computed,ref,watch,onBeforeUnmount } from 'vue'
import {api} from './api'

// The gateway (and its cache) belongs to one login. Never share an in-flight
// profile request or a preview with a subsequent session.
export function createPricing(){
  let entry
  return (uid,refresh=false)=>{
    if(!uid){entry=null;return Promise.resolve({payRateBps:10000})}
    if(!refresh && entry?.uid===uid && entry.expires>Date.now())return entry.promise
    const next={uid,expires:Date.now()+240000}
    next.promise=api('/pricing/me').catch(e=>{if(entry===next)entry=null;throw e})
    entry=next
    return next.promise
  }
}
export const listAmount=line=>Math.max(line?.amount||0,line?.listAmount||0,(line?.listPrice||0)*(line?.quantity||1))

// Unit totals for each term come from the price service. Name, quantity and
// independently billed volumes do not change a machine's unit price.
export function useSalesPrice(options,periods,term,quantity,retry,c) {
  const uid=computed(()=>c.db.visitor||c.sandbox?null:c.db.account)
  const profile=ref(null),profileError=ref('')
  watch([uid,retry],async ([id],old,cleanup)=>{
    let stale=false
    cleanup(()=>{stale=true})
    profileError.value=''
    profile.value=null
    try {
      const result=id?await c.pricing(id,old?.[0]===id):{payRateBps:10000}
      if(!stale)profile.value=result
    }catch(e){if(!stale)profileError.value=e.message}
  },{immediate:true,flush:'sync'})
  const payRateBps=computed(()=>profile.value?.payRateBps??10000)
  const lists=ref({})
  const cache=new Map(),prices=ref({}),failed=ref({}),error=ref('')
  const details=ref({})
  const termRow=ref(),showTerms=ref(false)
  const observer=new IntersectionObserver(([entry])=>{if(entry.isIntersecting)showTerms.value=true},{rootMargin:'350px'})
  watch(termRow,(el)=>{observer.disconnect();if(el)observer.observe(el)})
  onBeforeUnmount(()=>observer.disconnect())
  const key=computed(()=>options.value && profile.value && JSON.stringify([uid.value,payRateBps.value,options.value]))
  const current=computed(()=>prices.value[term.value])
  const total=computed(()=>current.value==null ? null : current.value*quantity.value)
  watch([key,term,showTerms,retry],([signature,selected,visible],old,cleanup)=>{
    error.value=''
    failed.value={}
    const fresh=signature && cache.get(signature)
    if(retry.value!==old?.[3])cache.clear()
    if(!fresh || fresh.expires<=Date.now())cache.delete(signature)
    const row=cache.get(signature)||{prices:{},lists:{},details:{},expires:Date.now()+240000}
    prices.value={...row.prices}
    lists.value={...row.lists}
    details.value={...row.details}
    if(!signature || !selected)return
    if(cache.size>40)cache.delete(cache.keys().next().value)
    cache.set(signature,row)
    const [,rate,data]=JSON.parse(signature)
    let stale=false
    const refresh=setTimeout(()=>{if(!stale)retry.value++},Math.max(1,row.expires-Date.now()))
    const timer=setTimeout(async()=>{
      const codes=[selected,...(visible?periods.value.map(p=>p.code).filter(k=>k!==selected):[])]
      for(const period of codes){
        if(stale)return
        if(row.prices[period]!=null)continue
        try{
          // The public endpoint cannot apply the private cost floor.
          const result=await api(rate<10000?'/quotes':'/public/quote',{...data,period,name:'preview',quantity:1})
          // A rapid A → B → A can reuse this cache entry before A's first
          // response arrives. Never let a superseded request populate it.
          if(stale)return
          if(!Number.isSafeInteger(result.amount)||result.amount<=0)throw Error('暂时无法获取价格')
          row.prices[period]=result.amount
          row.lists[period]=listAmount(result)
          lists.value={...row.lists}
          row.details[period]=result.charges
          prices.value={...row.prices}
          details.value={...row.details}
        }catch(e){
          if(!stale)failed.value[period]=true
          if(!stale && period===selected)error.value=e.message
          if(period===selected)return
        }
      }
    },220)
    cleanup(()=>{stale=true; clearTimeout(timer);clearTimeout(refresh)})
  },{immediate:true,flush:'sync'})
  return {prices,lists,payRateBps,details,failed,termRow,current,total,error:computed(()=>error.value||(options.value&&profileError.value))}
}
