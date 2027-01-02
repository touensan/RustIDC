<script setup>
import TrialNotice from "./TrialNotice.vue"
import { computed, reactive, ref, watch, nextTick } from 'vue'
import { useCloud } from './cloud'
import { money, time } from './model'
import { ipPrice, perGB, packRule, diskRule } from './productInfo'
import PriceHint from './PriceHint.vue'
import DiskSize from './DiskSize.vue'
import BillPreview from './BillPreview.vue'
import DataDisks from './DataDisks.vue'
import PlanPicker from './PlanPicker.vue'
import { availableVariant } from './planChoices'
import { api } from './api'
import { isRain, isLive, soldOut, hasRoom } from './selection'
import ShopHead from './ShopHead.vue'
import CouponPicker from './CouponPicker.vue'
import { useSalesPrice, listAmount } from './salesPrice'
import { continueAfterLogin } from './purchaseIntent'
import SystemPicker from './SystemPicker.vue'
import NumberField from './NumberField.vue'
import Quantity from './Quantity.vue'
import ReturnRules from './ReturnRules.vue'

const c = useCloud()
const plans = computed(() => c.db.catalog.rcs.plans)
const editing = c.tab === 'edit' && c.db.cart.find(line => line.cartId === c.route[3])
const existing = !['edit','buy'].includes(c.tab) && c.db.resources.find(r => r.id === c.tab)
const source = editing || existing
const valid = existing ? c.canRenew(existing) : !c.tab || !!editing || c.tab === 'buy'
const nameDefault = 'by-' + crypto.getRandomValues(new Uint32Array(1))[0].toString(36).padStart(6,'0')
const form = reactive({ name: source?.name || nameDefault, quantity: source?.quantity || 1,options:{},dataDisks:[] })
const mediaNotice = ref('')
const config = ref(null), loading = ref(false), configError=ref('')
const selecting=ref(''), failedSelection=ref(null)
// Region, route and charge stay browsable even if no package can be selected.
const browsing = ref('')
const plan = computed(() => plans.value.find(o => o.id === (form.offerId || browsing.value)))
const sameList=(a,b)=>a && b && ['category','family','region','group','charge'].every(k=>a[k]===b[k])
const unavailable = computed(()=>!existing && (!form.offerId || soldOut(plan.value)))
const heading = computed(()=> existing ? '续费'+(existing.productCategory||'云服务器') : (editing ? '编辑配置 · ' : '新购') + (plan.value?.category||'商品'))
const trial=ref(false)
const trying=computed(()=>!!(trial.value&&plan.value?.rainTrial?.enabled&&!existing))
const after=computed(()=>!trying.value&&!existing&&plan.value?.afterSale?.enabled?plan.value.afterSale:null)
const accepted=ref(false)

watch(()=>plan.value?.id,()=>trial.value=false)
watch(trial,on=>{if(on){form.quantity=1;form.period='monthly';form.dataDisks=[];form.trafficPackGB=undefined;ipCount.value='1';coupon.value=null}})
const periods=computed(()=>{
  const rows=config.value?.periods||plan.value?.periods||[]
  if(trying.value||existing?.rainTrial)return rows.filter(p=>p.code==='monthly')
  return existing?.renewPeriod?rows.filter(p=>p.code===existing.renewPeriod):rows
})
const period = computed(() => periods.value.find(p => p.code === form.period))
const restricted = computed(()=>isRain(plan.value))
const renewPending = computed(() => existing && c.pending.find(o => o.resource === existing.id))
const displayLabel = v => String(v).replace(/^(\S+)\s+\1[- ]/i, '$1 ').replace(/[_-]x64$/i,' x64')
const visibleOptions = computed(() => (config.value?.options || []).filter(o =>
  !(o.kind==='range' && o.min===0 && o.max===0) &&
  !(['区域','地域'].includes(o.label) && o.values?.length === 1 && o.values[0].label === plan.value.region)))
const hw = computed(()=>plan.value?.hardware || {})
const disk = computed(()=>visibleOptions.value.find(o=>o.key==='disk_type')?.values.find(d=>d.id===form.options.disk_type))
const priced = o => restricted.value && (o.key==='ip' || o.key==='disk_type')
const ip = id => hw.value.ipRates?.find(i=>i.id===id)
function changeMedia(value) {
  if(form.options.disk_type===value.id)return
  form.options.disk_type=value.id
  form.options.add_disk_size='0'
}
const ipLimit=computed(()=>config.value?.ipLimit || plan.value?.ipLimit || 1)
const ipCount=ref('1')
const dedicated=computed(()=>!!form.options.ip && form.options.ip!=='nat')
const canBuy=computed(()=>restricted.value?isLive(plan.value):!!existing || plan.value?.manualFulfilment || c.db.visitor || c.db.purchaseEnabled)
function changeIp(id){
  if(form.options.ip===id)return
  form.options.ip=id
  ipCount.value='1'
}
const hasDiskSlider = o => restricted.value && o.kind==='range' && (
  o.key==='add_disk_size' ? disk.value?.base>0 : ['base_disk','data_disk'].includes(o.key) && o.max>0)
const storage = o => /盘|带宽|IP|网络|快照|备份|流量|防护/i.test(o.label)
const groupOptions = computed(() => [
  visibleOptions.value.filter(o => !storage(o)),
  visibleOptions.value.filter(o => storage(o) && !(o.key==='disk_type' && disk.value?.base &&
    o.values.length===1 && visibleOptions.value.some(k=>k.key==='add_disk_size' && hasDiskSlider(k)))),
])
const dataRates = computed(()=>config.value?.dataDiskRates || [])
const packTiers=computed(()=>!existing && !trying.value && restricted.value && ['rcs','rbm'].includes(plan.value?.family)
  && plan.value.charge==='package_traffic' && hw.value.traffic>0 ? hw.value.packs||[] : [])
// After-sale orders open with the package quota only. Packs follow once the machine is kept.
const trafficOptions=computed(()=>after.value?[]:packTiers.value)
const pack=computed(()=>trafficOptions.value.find(p=>p.gb===form.trafficPackGB))
const packCost=computed(()=>(pack.value?.fen||0)*form.quantity)
const extras=p=>diskCost(p)+packCost.value
const expanded=ref(false)
const monthlyDisks = computed(()=>form.quantity * form.dataDisks.reduce((sum,d)=>
  sum+d.gb*(dataRates.value.find(r=>r.id===d.kind)?.fen||0),0))
const diskCost = p => monthlyDisks.value*(p?.months||({monthly:1,quarterly:3,halfyear:6,annually:12})[p?.code]||0)
const presets = computed(()=>visibleOptions.value.find(v=>v.key==='cpu')?.presets||[])
function applyPreset(preset) {
  for(const [key,value] of Object.entries(preset))form.options[key]=String(value)
}
const selectedPreset = preset => Object.entries(preset).every(([key,v])=>form.options[key]===String(v))
const retry=ref(0), placing=ref(false), actionError=ref(''), renewal=ref(null)
let pending=0
let anchor
function anchorSelection(event){
  const row=event.target.closest('.buyRow,.paging,.familyTabs')
  anchor=row && {row,top:row.getBoundingClientRect().top}
}
function restoreSelection(){
  if(!anchor)return
  const {row,top}=anchor
  anchor=null
  nextTick(()=>{
    if(!row.isConnected)return
    const delta=row.getBoundingClientRect().top-top
    if(Math.abs(delta)>1)window.scrollBy({top:delta,behavior:'instant'})
  })
}
function browse(o) {
  ++pending
  mediaNotice.value=''
  selecting.value=''
  failedSelection.value=null
  browsing.value=o.id
  config.value=null
  form.offerId=''
  form.options={}
  form.dataDisks=[]
  form.trafficPackGB=undefined
  form.period=''
  ipCount.value="1"
  configError.value=''
  loading.value=false
}
defineExpose({
  category:computed(()=>plan.value?.category),
  selectCategory(o){return soldOut(o)?browse(o):choose(o)}
})
function switchModel(o){
  if(!config.value)return choose(o)
  const options={...form.options}
  const defaultIp=config.value.options.find(v=>v.key==='ip')?.default
  // Follow the new model's entry price unless the customer chose an upgrade.
  if(!editing && options.ip===defaultIp && +ipCount.value===1)delete options.ip
  return choose(o,{options,period:form.period,ipCount:ipCount.value,dataDisks:form.dataDisks,trafficPackGB:form.trafficPackGB,changingModel:true})
}
async function choose(o, initial) {
  if (!o || (!existing && soldOut(o))) return
  mediaNotice.value=''
  const serial=++pending
  const inPlace=config.value && sameList(plan.value,o) && !existing
  const preferred=initial?.period ?? (inPlace ? form.period : undefined)
  loading.value=true
  configError.value=''
  failedSelection.value=null
  // Highlight the target immediately. Keep the current form mounted until
  // the replacement options, disk limits and available periods are known.
  selecting.value=inPlace ? o.id : ''
  if(!inPlace){
    config.value=null
    form.offerId=o.id
    browsing.value=''
    form.options={}
    form.dataDisks=[]
    form.trafficPackGB=undefined
    form.period=o.periods[0].code
  }
  try {
    const data=isRain(o) ? await api('/public/selection/'+encodeURIComponent(o.id)) : o
    if(serial!==pending)return
    if(o.version!==data.version)throw Error('商品有更新，请刷新页面')
    form.offerId=o.id
    ipCount.value=String(initial?.ipCount||1)
    form.dataDisks=[]
    form.trafficPackGB=undefined
    config.value=data
    form.period=existing?.renewPeriod || (data.periods.some(p=>p.code===preferred)?preferred:data.periods[0].code)
    form.options=existing ? { ...existing.options } : Object.fromEntries((data.options || []).map(opt =>
      [opt.key, String(initial?.options?.[opt.key] ?? opt.default ?? opt.values?.[0]?.id ?? opt.min ?? '')]))
    // A deliberate model change silently carries over compatible options.
    // Keep recovery notices for configurations restored from the cart.
    const changingModel=initial?.changingModel
    if(changingModel){
      for(const field of data.options){
        const value=form.options[field.key]
        const valid=field.kind==='select'?field.values.some(v=>v.id===value):
          field.kind!=='range' || (+value>=field.min && +value<=field.max && (+value-field.min)%field.step===0)
        if(!valid){
          form.options[field.key]=String(field.default ?? field.values?.[0]?.id ?? field.min ?? '')
          if(field.key==='ip')ipCount.value='1'
        }
      }
      if(+ipCount.value>ipLimit.value)ipCount.value='1'
      if(disk.value && (form.options.disk_type!==initial.options.disk_type || +form.options.add_disk_size>disk.value.max-disk.value.base)){
        form.options.add_disk_size='0'
      }
    }
    if (o.family==='rcs' && !existing && form.options.disk_type && !disk.value) {
      // A saved cart may refer to a medium that is no longer available.
      const option=data.options.find(x=>x.key==='disk_type')
      if (option) {
        form.options.disk_type=option.default
        form.options.add_disk_size='0'
        if(!changingModel)mediaNotice.value='原盘型已不可选，已恢复默认盘型和基础容量，请重新核对。'
      }
    }
    if (!existing && initial?.trafficPackGB) {
      if(trafficOptions.value.some(p=>p.gb===initial.trafficPackGB))form.trafficPackGB=initial.trafficPackGB
      else if(!changingModel)mediaNotice.value+='原流量包不可用，已恢复套餐流量。'
    }
    if (!existing && initial?.dataDisks?.length) {
      form.dataDisks=initial.dataDisks.filter(d=>{
        const r=dataRates.value.find(r=>r.id===d.kind)
        return r && d.gb>=r.min && d.gb<=r.max && (d.gb-r.min)%r.step===0
      }).map(({kind,gb})=>({kind,gb}))
      if (!changingModel && (form.dataDisks.length!==initial.dataDisks.length || form.dataDisks.length>3))
        mediaNotice.value+='部分数据盘已不可用，请重新核对。'
      form.dataDisks=form.dataDisks.slice(0,3)
    }
  }catch(e){
    if(serial===pending){
      failedSelection.value={offer:o,initial}
      configError.value=e.message
    }
  }finally{
    if(serial===pending){loading.value=false;selecting.value=''}
  }
}
const first = source ? plans.value.find(o=>o.id===source.offerId) : c.tab==='buy'
  ? plans.value.find(o=>o.id===c.route[3]) : plans.value.find(o=>!soldOut(o)) || plans.value[0]
// A stale product link can still open the same specification with stock.
// Never replace saved cart lines, renewals, another region or another spec.
if (!existing && soldOut(first)) {
  const replacement=!source && availableVariant(plans.value,first)
  if(replacement){
    choose(replacement)
    mediaNotice.value='原机型暂时缺货，已选同规格的有货机型，请核对配置和价格。'
  }else browse(first)
} else choose(first,source)
const request = computed(() => ({
  ...form, customerTrial:trying.value||undefined,dataDisks:form.dataDisks.length?form.dataDisks:undefined, version:plan.value?.version,
  name:form.name.trim()||nameDefault,instanceId:existing?.id || undefined,
  ipCount:dedicated.value?Number(ipCount.value):undefined,
}))
const problem=computed(()=>{
  if(!valid || !plan.value || unavailable.value || loading.value || configError.value || !config.value || renewPending.value || plan.value.metered)return null
  if(plan.value.family==='domain' && !form.options.domain)return '请填写要注册的域名前缀'
  if(!period.value)return '请选择有效周期'
  if(!existing && !hasRoom(plan.value,form.quantity))return '库存不足，请调整数量或更换规格'
  return ''
})
const pricing=computed(()=>{
  if(problem.value!==''||existing||trying.value||after.value||!restricted.value)return null
  const {offerId,version,options,ipCount}=request.value
  return {offerId,version,options,ipCount}
})
const {prices,lists,payRateBps,details,termRow,current,total,failed,error:priceError}=useSalesPrice(pricing,periods,computed(()=>form.period),computed(()=>form.quantity),retry,c)
const direct=computed(()=>trying.value || after.value || existing || !restricted.value)
const err=computed(()=>problem.value||actionError.value||priceError.value)
// Every term of an after-sale product is priced in one display-only read, so the
// row never blanks while the signed quote for the chosen term is on its way.
const termPrices=ref({})
const termKey=computed(()=>problem.value===''&&after.value?JSON.stringify({offerId:form.offerId,version:plan.value.version,options:form.options}):'')
watch([termKey,retry],([key],_,cleanup)=>{
  if(!key)return
  let stale=false
  const timer=setTimeout(async()=>{
    try{const row=await api('/public/terms',JSON.parse(key));if(!stale)termPrices.value={key,terms:row.terms}}
    catch{ /* The signed quote still prices the chosen term. */ }
  },180)
  cleanup(()=>{stale=true;clearTimeout(timer)})
},{immediate:true})
const freshTerms=computed(()=>termKey.value&&termPrices.value.key===termKey.value?termPrices.value.terms:{})
// Amounts already quoted for this exact configuration survive a term switch.
const quoted=ref({})
const quotedKey=computed(()=>JSON.stringify([form.offerId,form.options,ipCount.value,form.quantity,trying.value]))
watch(quotedKey,()=>quoted.value={})
const policy=ref(null)
const amount=computed(()=>direct.value?renewal.value?.amount:total.value==null?null:total.value+extras(period.value))
const coupon=ref(null),checking=ref(false)
const rate=computed(()=>direct.value?renewal.value?.payRateBps:payRateBps.value)
const original=computed(()=>direct.value?listAmount(renewal.value):(lists.value[form.period]||0)*form.quantity+extras(period.value))
watch([amount,original],()=>{coupon.value=null},{flush:'sync'})
// Keep a coherent display-only snapshot while recalculating. Never attach a
// previous price to new options or use this preview to authorize checkout.
const preview=computed(previous=>{
  if(amount.value==null && !(direct.value&&(quoted.value[form.period]??freshTerms.value[form.period])!=null) && !err.value && !configError.value && (selecting.value || problem.value==='')
    && previous?.amount!=null && sameList(previous.bill.plan,plan.value))return previous
  const bill={
    plan:plan.value,config:config.value,period:period.value,
    form:{quantity:form.quantity,options:{...form.options},dataDisks:form.dataDisks.map(d=>({...d}))},
    unit:direct.value?renewal.value?.unitRecurring:current.value,setup:renewal.value?.unitSetup,
    charges:direct.value?renewal.value?.charges:details.value[form.period],count:dedicated.value?Number(ipCount.value):0,
    media:disk.value,volumes:dataRates.value,pack:pack.value,
  }
  const terms={}
  for(const p of periods.value){
    const known=direct.value?quoted.value[p.code]??freshTerms.value[p.code]:prices.value[p.code]==null?null:prices.value[p.code]*form.quantity+extras(p)
    if(known!=null)terms[p.code]=known
  }
  if(!direct.value)return {bill,amount:amount.value,terms}
  // Keep the last figures until the new ones arrive. Ordering stays locked meanwhile.
  const steady={...(previous?.bill.plan.id===plan.value?.id?previous?.terms:{}),...terms}
  const expected=terms[form.period]
  if(amount.value==null&&expected!=null&&bill.unit==null){bill.unit=expected;bill.charges=null}
  return {bill,amount:amount.value??expected??null,terms:steady}
})
// The terms stay on screen while a new quote loads. Agreement is only reset when
// their wording changes, not on every recalculation.
watch(()=>renewal.value?.afterSale,value=>{if(value)policy.value=value})
watch(()=>plan.value?.id,()=>{policy.value=null})
watch(()=>policy.value?.version,()=>accepted.value=false)
const ready=computed(()=>(!after.value||accepted.value)&&problem.value==='' && !err.value && !placing.value && !checking.value && !c.busy &&
  (direct.value?!!renewal.value:current.value!=null))
watch([()=>JSON.stringify(request.value),problem,retry],([body],_,cleanup)=>{
  actionError.value=''
  renewal.value=null
  if(!direct.value || problem.value!=='')return
  let stale=false
  const timer=setTimeout(async()=>{
    try{const row=await c.quote(JSON.parse(body));if(!stale){renewal.value=row;quoted.value={...quoted.value,[row.period]:row.amount}}}
    catch(e){if(!stale)actionError.value=e.message}
  },250)
  cleanup(()=>{stale=true;clearTimeout(timer)})
},{immediate:true,flush:'sync'})
async function place(cart) {
  if(!ready.value)return
  const applied=coupon.value
  const serial=pending, body=JSON.stringify(request.value), snapshot=JSON.parse(body)
  placing.value=true
  try{
    if(!cart && c.db.visitor && (restricted.value || plan.value?.manualFulfilment)){continueAfterLogin(c,[snapshot]);return}
    const result=direct.value?renewal.value:await c.quote(snapshot)
    if(serial!==pending || JSON.stringify(request.value)!==body || (!cart && applied!==coupon.value))return
    if(result.expiresAt<=Date.now() || !result.quoteId || result.quantity!==form.quantity ||
        result.amount!==amount.value || listAmount(result)!==original.value || (result.trafficPackAmount||0)!==packCost.value ||
        result.trafficPackGB!==form.trafficPackGB || (result.dataDiskAmount||0)!==diskCost(period.value)) {
      actionError.value='价格已更新，请刷新后核对'
      return
    }
    const id=await c.send(cart?'保存购物车':'下单',{quoteId:result.quoteId,afterAck:accepted.value?result.afterSale?.version:undefined,cartId:editing?.cartId,couponCode:cart?undefined:coupon.value?.code},'')
    if(id)c.go(cart?'cart':'order/'+id)
  }catch(e){if(serial===pending)actionError.value=e.message}
  finally{placing.value=false}
}
</script>
<template>
  <div v-if="!valid || !plan" class="panel empty">
    {{ source || !valid ? '配置已失效或资源不可用' : '暂无可售云服务器' }}
    <button class="link" @click="c.go(editing ? 'cart' : 'catalog')">返回</button>
  </div>
  <main v-else class="shop configuring">
    <ShopHead :title="heading" :back="editing ? 'cart' : existing ? existing.type + '/' + existing.id : 'rcs'" :step="1" />
    <div class="shopColumns">
      <div class="shopBody">
        <template v-if="!existing">
          <article v-for="group in (groupOptions[1].length ? [0,1] : [0])" :key="group" class="panel choosePlan" @click.capture="anchorSelection" @click="restoreSelection">
          <div class="shopSection"><h2>{{ group ? '存储与网络' : '区域与套餐' }}</h2><span v-if="!group && !plan.line">{{ plan.group }}</span></div>
          <PlanPicker v-if="!group" :plan="plan" :plans="plans" :selected="selecting || form.offerId"
            :storage-price="plan.family==='ros' && form.period==='monthly' ? current : undefined" @choose="choose" @switch-model="switchModel" @browse="browse" />
          <p v-if="!group && mediaNotice" class="selectionNote" role="status"><Glyph n="InfoCircle"/>{{mediaNotice}}</p>
          <div class="optionLine" v-if="!group && groupOptions[0].length"><h3>配置选项</h3></div>
          <div v-if="!group && presets.length" class="buyRow">
            <label>推荐配置</label>
            <div class="picks presetPicks"><button v-for="(preset,n) in presets" :key="n" :aria-pressed="selectedPreset(preset)" @click="applyPreset(preset)">
              {{preset.cpu}} 核 {{preset.memory}} GB <small>{{preset.net_out}} Mbps</small>
            </button></div>
          </div>
          <div class="buyRow" v-for="opt in groupOptions[group]" :key="opt.key" :class="{sizeRow:hasDiskSlider(opt)}" :inert="!!selecting">
            <DiskSize v-if="hasDiskSlider(opt)" :opt="opt" :disk="opt.key==='add_disk_size'?disk:hw[opt.key]"
              :multiple="opt.key==='add_disk_size' && groupOptions[group].some(v=>v.key==='disk_type')"
              :value="form.options[opt.key]" @change="v=>form.options[opt.key]=v"/>
            <template v-else>
            <div v-if="priced(opt)" class="optionName">{{opt.key==='ip'?'公网 IP':'系统盘'}}
              <PriceHint v-if="opt.key==='ip'" label="IP 单价">单价按一个独立地址每月计算。起价包含默认选项，切换类型后按所选地址计费。{{ hw.ipRates?.some(v=>v.id==='nat')?'共享 NAT 不独占公网 IPv4。':'' }}</PriceHint>
              <PriceHint v-else label="硬盘类型">切换盘型会恢复该盘的基础容量。{{diskRule}}</PriceHint>
            </div>
            <label data-product-label v-else>{{ opt.label }}</label>
            <div v-if="priced(opt)" class="rateChoices" :class="{addressRates:opt.key==='ip'}">
              <button v-for="v in opt.values" :key="v.id" :aria-pressed="form.options[opt.key]===v.id"
                @click="opt.key==='disk_type'?changeMedia(v):changeIp(v.id)">
                <template v-if="opt.key==='ip'">
                  <b>{{ ip(v.id)?.label || v.label }}</b>
                  <small>{{v.id==='nat'?'共享出口，无独立地址':v.id===opt.default?'起价含 1 个':ipLimit>1?'可选 1–'+ipLimit+' 个':'每台限 1 个'}}</small>
                  <span v-if="v.id==='nat'" class="included">起价已含</span>
                  <span v-else-if="Number.isFinite(ip(v.id)?.fen)" class="ipUnit"><small>每个地址</small><strong>¥{{money(ip(v.id).fen)}}</strong> / 月</span>
                  <span v-else>{{ipPrice(ip(v.id))}}</span>
                </template>
                <template v-else>
                  <b>{{v.label}}</b>
                  <span v-if="v.fen">扩容 ¥{{money(v.fen)}}/GB/月</span>
                </template>
              </button>
              <div v-if="opt.key==='ip' && dedicated" class="ipCount">
                <div><b>每台独立 IP 数量</b><small>{{ipLimit>1?'同台仅支持一种类型':'此套餐限 1 个'}}</small></div>
                <div class="ipStepper" v-if="ipLimit>1" role="group" aria-label="每台独立 IP 数量">
                  <button type="button" aria-label="减少独立 IP" :disabled="+ipCount<=1" @click="ipCount=String(+ipCount-1)">−</button>
                  <b>{{ipCount}} 个</b>
                  <button type="button" aria-label="增加独立 IP" :disabled="+ipCount>=ipLimit" @click="ipCount=String(+ipCount+1)">＋</button>
                </div>
              </div>
            </div>
            <div class="inlineInfo" v-else-if="opt.kind==='domain'">
              <t-input v-model="form.options[opt.key]" :maxlength="63" placeholder="输入域名前缀" :suffix="opt.unit"/>
              <small>仅估算首年费用，未查询域名可注册状态</small>
            </div>
            <SystemPicker v-else-if="opt.kind==='select' && (opt.key==='os'||/系统镜像|操作系统/.test(opt.label))" v-model="form.options[opt.key]" :choices="opt.values.map(v=>({...v,label:displayLabel(v.label)}))"/>
            <div class="inlineInfo" v-else-if="opt.kind==='select' && opt.values.length===1 && String(opt.values[0].id)===form.options[opt.key]">
              {{displayLabel(opt.values[0].label)}} <small class="quiet">固定配置</small>
            </div>
            <t-select v-else-if="opt.kind === 'select' && opt.values.length > 7" v-model="form.options[opt.key]"
              style="width:min(330px,100%)" :aria-label="opt.label" filterable
              :options="opt.values.map(v => ({ label:displayLabel(v.label), value:v.id }))" />
            <div class="picks" v-else-if="opt.kind === 'select'">
              <button v-for="v in opt.values" :key="v.id" :aria-pressed="form.options[opt.key] === v.id"
                @click="form.options[opt.key] = v.id">{{ displayLabel(v.label) }}</button>
            </div>
            <div v-else-if="opt.min===opt.max && opt.min!=null" class="inlineInfo">{{opt.min}} {{opt.unit}} <small class="quiet">固定配置</small></div>
            <NumberField v-else :opt="opt" v-model="form.options[opt.key]"/>
            </template>
            <DataDisks v-if="(opt.key==='add_disk_size' || opt.key==='disk_type' && !visibleOptions.some(o=>o.key==='add_disk_size')) && restricted && plan.family==='rcs'" v-model="form.dataDisks" :rates="dataRates"/>
          </div>
          <div class="buyRow tariff" :inert="!!selecting" v-if="group && plan.charge==='package_traffic' && hw.traffic>0">
            <div class="optionName">流量包<PriceHint label="流量包计费">{{packRule}}</PriceHint></div>
            <div class="trafficOptions">
              <div class="baseTraffic"><Glyph n="CheckCircle"/>每月 {{hw.traffic}} GB <span>套餐已含</span></div>
              <template v-if="trafficOptions.length">
                <div class="boosts" role="group" aria-label="加购流量包">
                  <button v-for="p in trafficOptions" type="button" :key="p.gb" :aria-pressed="pack===p"
                    @click="form.trafficPackGB=pack===p?undefined:p.gb">
                    <span><Glyph :n="pack===p?'CheckCircle':'Add'"/>{{p.gb}} GB</span>
                    <b>¥{{money(p.fen)}} / 包</b><small>{{perGB(p)}}</small>
                  </button>
                </div>
                <p>{{pack?'每台加购 '+pack.gb+' GB，随主机一次付清。再次点击可取消。':'每台可选一包，一次性计费。也可在开通后加购。'}}</p>
              </template>
              <template v-else-if="packTiers.length">
                <div class="boosts fixed" role="list" aria-label="流量包价格">
                  <div v-for="p in packTiers" :key="p.gb" role="listitem"><span>{{p.gb}} GB</span><b>¥{{money(p.fen)}} / 包</b><small>{{perGB(p)}}</small></div>
                </div>
                <p>确认收货后，可在实例页加购。</p>
              </template>
            </div>
          </div>
        </article>
        </template>
        <article class="panel" v-else>
          <div class="shopSection"><h2>续费信息</h2></div>
          <div class="facts">
            <div v-for="[key,value] in [['资源名称',existing.name],['资源 ID',existing.id],['当前到期时间',time(existing.expires)],['实例规格',existing.spec]]" :key="key">
              <label>{{ key }}</label><span>{{ value }}</span>
            </div>
          </div>
        </article>
      </div>
      <aside class="panel shopSummary dockSummary">
        <article class="purchaseSettings" v-if="!plan.metered && !unavailable">
          <div class="shopSection"><h2>{{ existing ? '续费周期' : '购买设置' }}</h2><button class="link" v-if="editing" @click="c.go('cart')">取消编辑</button></div>
          <div class="buyRow" v-if="!existing">
            <div class="resourceTitle"><label for="resourceLabel">资源名称</label><PriceHint label="个人备注">仅自己可见，开通后可在实例详情中修改。批量购买会自动添加编号。</PriceHint></div>
            <div class="buyName"><t-input id="resourceLabel" v-model="form.name" :maxlength="64" clearable :placeholder="nameDefault" /></div>
          </div>
          <t-checkbox v-if="plan.rainTrial?.enabled && !existing && !editing" v-model="trial">短期体验 · ¥{{money(plan.rainTrial.price)}}</t-checkbox>
          <p v-if="plan.requireKyc&&!existing" class="inlineInfo">购买此商品需完成实名认证。<a class="link" href="#/account/identity">前往实名</a></p>
          <TrialNotice :base="plan.spec" :rule="trying?plan.rainTrial:existing?.rainTrial"/>
          <div v-if="!trying" class="buyRow duration">
            <label>{{ existing ? '续费时长' : '购买时长' }}</label>
            <div ref="termRow" class="termRow" :inert="!!selecting">
              <button v-for="p in periods" :key="p.code" :aria-pressed="form.period===p.code" @click="form.period=p.code">
                <span>{{p.label}}<svg v-if="form.period===p.code" viewBox="0 0 16 16" aria-hidden="true"><path d="m3 8 3.2 3.2L13 4.7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></span>
                <small v-if="failed[p.code]">暂不可用</small>
                <b v-else-if="preview.terms[p.code]!=null">¥{{money(preview.terms[p.code])}}</b>
                <b v-else-if="direct && p.price && !existing">¥{{money(p.price*form.quantity)}} 起</b>
                <b v-else-if="!direct || after || p.code===form.period">…</b>
                <small v-else>选择后显示</small>
              </button>
            </div>
          </div>
          <div class="buyRow" v-if="!after && !existing && !trying"><label>购买数量</label>
            <div class="inlineInfo"><Quantity :value="form.quantity" :stock="plan.stock" @change="v => form.quantity = v" /></div>
          </div>
          <section class="afterTerms" v-if="after && policy">
            <p v-if="plan.purchaseNote">{{plan.purchaseNote}}</p>
            <h3>退订与售后</h3>
            <ReturnRules :policy="policy" :paid="preview.amount??undefined" folded/>
          </section>
          <div v-if="amount!=null && rate<10000" class="agentPrice">会员价 {{rate/100}}% · 原价 ¥{{money(original)}}</div>
          <CouponPicker v-if="!after && !trying && !existing?.rainTrial && !c.db.visitor && !c.sandbox && canBuy && !editing && !renewPending"
            v-model="coupon" :subtotal-fen="amount" :list-subtotal-fen="original" :disabled="placing || c.busy" @checking="checking=$event"/>
          <div class="numbering" v-if="!existing && form.quantity>1">名称后自动添加编号，分别为 -1 至 -{{form.quantity}}</div>
        </article>
        <div v-if="unavailable" class="configActions noSelection" role="status"><b>尚未选择套餐</b><p>请选择有货的套餐</p></div>
        <template v-else>
        <div v-if="plan.metered" class="configActions"><b>{{plan.family==='ssl'?'免费证书':'按用量计费'}}</b><p>仅展示产品信息，暂未开放订购</p></div>
        <div v-else class="configActions" :aria-busy="!ready && !err && !renewPending">
          <BillPreview v-if="!configError && !err" :class="{expanded}" v-bind="preview.bill"/>
          <div class="finalPrice" aria-live="polite">
            <button type="button" class="billToggle" v-if="!err && !configError" :aria-expanded="expanded" aria-controls="billDetails" @click="expanded=!expanded">
              {{expanded?'收起明细':'账单明细'}}<Glyph n="ChevronDown"/>
            </button>
            <span class="payLabel">{{canBuy?'应付金额':'参考价格'}}</span>
            <strong v-if="preview.amount!=null && !err && !configError">¥{{money(coupon?.payableFen ?? preview.amount)}}</strong>
            <i v-else-if="!err && !configError" class="termLoading"></i>
          </div>
          <p v-if="configError" role="alert">{{configError}} <button class="link" @click="choose(failedSelection.offer,failedSelection.initial)">重试</button></p>
          <p v-else-if="err" role="alert">{{err}} <button class="link" @click="retry++">刷新价格</button></p>
          <p v-else-if="!canBuy" class="quiet">可保存配置，暂不支持直接购买</p>
          <t-checkbox v-if="after && policy && canBuy && !renewPending" v-model="accepted" class="agreeTerms">我已阅读并同意售后规则</t-checkbox>
          <div class="buyActions" :class="{recalculating:amount==null && preview.amount!=null && !err && !configError}">
            <t-button v-if="renewPending" @click="c.go('order/' + renewPending.id)">查看待支付续费订单</t-button>
            <template v-else>
              <t-button v-if="!after && !existing && !editing && !trying" :variant="!canBuy?'base':'outline'" theme="primary"  :disabled="!ready" @click="place(true)">
                <template #icon><Glyph n="CartAdd" /></template>加入购物车
              </t-button>
              <t-button v-if="canBuy || editing" :loading="placing" :disabled="!ready" @click="place(!!editing)">{{ editing ? '保存配置' : trying?'提交短期体验订单':existing?.rainTrial?'提交续期订单':existing ? '提交续费订单' : restricted || plan.manualFulfilment || c.db.purchaseEnabled ? '立即购买' : '确认配置' }}</t-button>
            </template>
          </div>
        </div>
        </template>
      </aside>
    </div>
  </main>
</template>
<style scoped>
.afterTerms{display:grid;gap:6px;margin-top:14px;padding:12px 14px;border-radius:10px;background:var(--soft);font-size:13px;line-height:1.65;color:var(--sub)}
.afterTerms h3{margin:0;font-size:13px;font-weight:600;color:var(--ink)}
.afterTerms p{margin:0}
.agreeTerms{flex:none;margin:0 0 10px;font-size:13px}
.agentPrice{margin-top:10px;font-size:13px;color:var(--choice-accent);font-weight:600}
.inlineInfo > input { width:110px; color:inherit; background:transparent; border:1px solid var(--stroke); border-radius:6px; padding:6px }
.planGrid button, .shopSummary dd { overflow-wrap:anywhere; white-space:normal }
.optionName{display:flex;align-items:center;color:var(--sub);font-weight:500;line-height:1.4;align-self:start;white-space:nowrap}
.diskSize{grid-column:1/-1}
.rateChoices{display:grid;max-width:680px;gap:7px;min-width:0}
.rateChoices > button{display:grid;grid-template-columns:16px minmax(0,1fr) auto;align-items:center;text-align:left;gap:1px 10px;padding:10px 12px;line-height:1.55;border:1px solid var(--edge);border-radius:8px;min-height:46px;color:var(--ink);font-variant-numeric:tabular-nums;touch-action:manipulation}
.rateChoices > button::before{content:"";grid-row:1/3;box-sizing:border-box;width:16px;height:16px;border:1px solid var(--stroke);border-radius:50%}
.rateChoices > button[aria-pressed=true]{border-color:var(--rail)}
.rateChoices:not(.addressRates) > button:focus-visible{outline-offset:2px;outline:1px solid var(--focus-soft)}
.rateChoices > button[aria-pressed=true]::before{border:5px solid var(--rail)}
.rateChoices > button:active{background:var(--soft);transform:translateY(1px)}
.rateChoices > button b{font-size:13px;font-weight:600}
.rateChoices > button span{font-size:13px;color:var(--ink);grid-column:3;grid-row:1/3}
.rateChoices > button small{color:var(--sub);font-size:12px;grid-column:2}
.addressRates{border:1px solid var(--edge);border-radius:10px;gap:0;max-width:680px}
.addressRates > button{border:0;border-radius:0;padding:12px 15px;row-gap:2px}
.addressRates > button:first-child{border-radius:9px 9px 0 0}
.addressRates > button:last-child{border-radius:0 0 9px 9px}
.addressRates > button+button{box-shadow:inset 0 1px var(--edge)}
.addressRates > button:hover{background:var(--soft)}
.addressRates > button:focus-visible{outline-offset:-3px}
.addressRates > button b{font-size:14px}
.addressRates > button[aria-pressed=true] b{color:var(--rail)}
.addressRates > button span{align-self:center;min-width:110px;text-align:right;padding-left:14px;border-left:1px solid var(--edge);font-size:12px;color:var(--sub)}
.ipUnit small{display:block}
.ipUnit strong{font-size:15px;font-weight:600;color:var(--ink)}
.addressRates > button[aria-pressed=true] .ipUnit strong{color:var(--amount)}
.ipCount,.ipStepper{display:flex;align-items:center}
.ipCount{justify-content:space-between;gap:8px;flex-wrap:wrap;border-top:1px solid var(--edge);border-radius:0 0 9px 9px;background:var(--soft);padding:12px 15px;font-size:13px;line-height:1.65}
.ipCount small{display:block;font-size:12px;color:var(--sub)}
.ipStepper{background:var(--surface);border:1px solid var(--stroke);border-radius:7px;min-width:110px}
.ipStepper b{flex:1;text-align:center;min-width:40px;font-variant-numeric:tabular-nums}
.ipStepper button{width:35px;height:35px;font-size:17px;color:var(--rail)}
.ipStepper button:active:enabled{transform:scale(.88)}
.ipStepper button:disabled{color:var(--mute);cursor:default}
.termRow{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,108px),1fr));gap:10px;max-width:680px}
.termRow button{display:grid;align-content:center;justify-items:start;justify-content:stretch;gap:4px;padding:12px 14px;border:1px solid var(--stroke);border-radius:8px;background:var(--surface);text-align:left;color:var(--sub);transition:background .15s,transform .12s}
.termRow button:active{transform:translateY(1px)}
.termRow button:focus-visible{outline:1px solid var(--focus-soft);outline-offset:3px}
.termRow button span{display:flex;width:100%;align-items:center;justify-content:space-between;font-size:13px;font-weight:500;line-height:19px}
.termRow button svg{width:16px;height:16px}
.termRow button b{font:700 16px/1.4 var(--td-font-family);color:var(--ink);font-variant-numeric:tabular-nums;overflow-wrap:anywhere;max-width:100%}
.termRow button:hover{border-color:var(--sub)}
.termRow button[aria-pressed=true]{background:var(--ink);border-color:var(--ink);color:var(--surface)}
.termRow button[aria-pressed=true] b{color:inherit}
.billToggle{display:none}
@media(max-width:900px){
 .billToggle{display:inline-flex;color:var(--sub);font-weight:500;gap:3px;min-height:21px}
 .billToggle[aria-expanded=false] svg{transform:rotate(180deg)}
 .billToggle+.payLabel{display:none}
}
.termLoading{display:inline-block;width:4.5em;height:10px;border-radius:3px;margin:6px 0;background:var(--edge)}
.selectionNote{display:flex;gap:7px;align-items:baseline;color:var(--warning);margin:14px 0 0;font-size:13px;line-height:1.55}
.selectionNote svg{flex:none}
.buyActions.recalculating :deep(.t-button:disabled){opacity:.7;cursor:progress}
.buyActions.recalculating :deep(.t-button--variant-base:disabled){background:var(--td-brand-color);border-color:var(--td-brand-color);color:var(--action-text)}
.buyActions.recalculating :deep(.t-button--variant-outline:disabled){background:var(--surface);border-color:var(--sub);color:var(--ink)}
@media(max-width:550px){
 .termRow{grid-template-columns:repeat(2,minmax(0,1fr))}
 .termRow button:only-child{grid-column:1/-1}
 .addressRates > button span{min-width:96px;padding-left:9px}
 .ipCount{padding:10px}
 .ipCount small{max-width:145px}
}
 .trafficOptions{display:grid;gap:12px;max-width:680px;font-variant-numeric:tabular-nums}
.baseTraffic,.boosts,.boosts button,.boosts>* span{display:flex;align-items:center;gap:7px;flex-wrap:wrap}
.baseTraffic{font-weight:600;min-height:26px}
.baseTraffic svg,.boosts svg{color:var(--rail);font-size:16px}
.baseTraffic span,.trafficOptions p{font-size:12px;color:var(--sub);font-weight:400}
.boosts{gap:9px}
.boosts>*{border:1px solid var(--stroke);border-radius:12px;padding:8px 15px 8px 13px;display:grid;grid-template-columns:auto auto;gap:2px 10px;background:var(--surface);box-shadow:var(--control-depth);font-size:13px}
.boosts.fixed>*{background:var(--soft);border-color:transparent;box-shadow:none}
.boosts>* span{grid-row:span 2;gap:4px;font-weight:600;border-right:1px solid var(--edge);padding-right:10px}
.boosts b,.boosts small{font-size:12px;text-align:left;line-height:1.35}
.boosts small{color:var(--sub)}
.boosts button:hover,.boosts [aria-pressed=true]{border-color:var(--rail)}
.boosts [aria-pressed=true]{box-shadow:var(--picked-depth);color:var(--rail)}
.purchaseSettings .resourceTitle{display:flex;align-items:center}
.purchaseSettings .numbering{font-size:12px;overflow-wrap:anywhere;color:var(--sub);margin-top:6px}
@media(min-width:901px){
  .configuring .shopSummary{display:flex;flex-direction:column;max-height:calc(100dvh - var(--top) - 2 * var(--g));padding:0}
  .purchaseSettings{padding:16px 18px;border-bottom:1px solid var(--edge);overflow:auto;flex-shrink:0;max-height:50dvh}
  .purchaseSettings h2{font-size:16px}
  .purchaseSettings .shopSection{margin-bottom:10px}
  .purchaseSettings .buyRow{grid-template-columns:auto minmax(0,1fr);align-items:center;gap:7px}
  .purchaseSettings .duration{grid-template-columns:minmax(0,1fr);gap:4px}
  .purchaseSettings .buyRow+.buyRow{margin-top:11px}
  .purchaseSettings label{font-size:13px;line-height:21px}
  .purchaseSettings .inlineInfo{justify-content:flex-end}
  .termRow{grid-template-columns:repeat(2,minmax(0,1fr));gap:7px}
  .termRow button{padding:7px 10px;gap:1px}
  .termRow button:only-child{grid-column:1/-1}
  .termRow button b{font-size:15px}
  .termRow button span{font-size:12px}
  .configActions{padding:16px 18px 18px;min-height:0;display:flex;flex-direction:column;overflow:auto}
  .configActions .billPreview{min-height:72px;margin-right:-10px;padding-right:10px}
  .configActions .buyActions,.configActions .finalPrice{flex:none}
}
@media(max-width:900px){
  .purchaseSettings{background:var(--surface);padding:16px;border:1px solid var(--edge);border-radius:11px;box-shadow:var(--sheet-depth)}
  .boosts button{flex:1 0 auto;justify-content:center}
}
@media(max-width:540px){
  .boosts{display:grid;grid-template-columns:1fr;gap:8px}
  .boosts button{min-height:44px;padding:8px 12px;grid-template-columns:1fr 1fr auto;gap:7px}
  .boosts.fixed>*{background:var(--soft);border-color:transparent;box-shadow:none}
  .boosts>* span{grid-row:auto;padding-right:4px;flex-wrap:nowrap}
  .boosts.fixed>*{grid-template-columns:1fr auto minmax(78px,auto);align-items:center;gap:8px;padding:10px 14px}
  .boosts.fixed span{border-right:0}
  .boosts.fixed b{font-size:13px}
  .boosts small{text-align:right}
}
@media(min-width:901px) and (max-height:835px){
  .purchaseSettings{padding:10px 15px}
  .purchaseSettings .shopSection{margin-bottom:5px}
  .purchaseSettings .buyRow+.buyRow{margin-top:7px}
  .termRow button{padding:5px 9px}
  .configActions{padding:10px 15px 12px}
  .configActions .finalPrice{margin-block:8px 11px;padding-top:8px}
}
@media(max-width:370px){.rateChoices > button{padding:9px 8px;column-gap:7px}.rateChoices > button span{font-size:12px}}
</style>
