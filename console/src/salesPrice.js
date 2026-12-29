import { computed,ref,watch,onBeforeUnmount } from 'vue'
import {api} from './api'

// Unit totals for each term come from the price service. Name, quantity and
// independently billed volumes do not change a machine's unit price.
export function useSalesPrice(options,periods,term,quantity,retry) {
  const cache=new Map(),prices=ref({}),failed=ref({}),error=ref('')
  const details=ref({})
  const termRow=ref(),showTerms=ref(false)
  const observer=new IntersectionObserver(([entry])=>{if(entry.isIntersecting)showTerms.value=true},{rootMargin:'350px'})
  watch(termRow,(el)=>{observer.disconnect();if(el)observer.observe(el)})
  onBeforeUnmount(()=>observer.disconnect())
  const key=computed(()=>options.value && JSON.stringify(options.value))
  const current=computed(()=>prices.value[term.value])
  const total=computed(()=>current.value==null ? null : current.value*quantity.value)
  watch([key,term,showTerms,retry],([signature,selected,visible],old,cleanup)=>{
    error.value=''
    failed.value={}
    const fresh=signature && cache.get(signature)
    if(retry.value!==old?.[3] || !fresh || fresh.expires<=Date.now())cache.delete(signature)
    const row=cache.get(signature)||{prices:{},details:{},expires:Date.now()+240000}
    prices.value={...row.prices}
    details.value={...row.details}
    if(!signature || !selected)return
    if(cache.size>40)cache.delete(cache.keys().next().value)
    cache.set(signature,row)
    const data=JSON.parse(signature)
    let stale=false
    const refresh=setTimeout(()=>{if(!stale)retry.value++},Math.max(1,row.expires-Date.now()))
    const timer=setTimeout(async()=>{
      const codes=[selected,...(visible?periods.value.map(p=>p.code).filter(k=>k!==selected):[])]
      for(const period of codes){
        if(stale)return
        if(row.prices[period]!=null)continue
        try{
          const result=await api('/public/quote',{...data,period,name:'preview',quantity:1})
          // A rapid A → B → A can reuse this cache entry before A's first
          // response arrives. Never let a superseded request populate it.
          if(stale)return
          if(!Number.isSafeInteger(result.amount)||result.amount<=0)throw Error('暂时无法获取价格')
          row.prices[period]=result.amount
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
  return {prices,details,failed,termRow,current,total,error}
}
