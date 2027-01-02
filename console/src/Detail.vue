<script setup>
import {siteName as defaultSiteName} from './brand.js'
import { computeSize, coreUnit } from './productInfo'
import TrialNotice from "./TrialNotice.vue"
import ChoiceMenu from './ChoiceMenu.vue'
import SectionTabs from './SectionTabs.vue'
import InstanceStatus from './InstanceStatus.vue'
import ActionIcon from './ActionIcon.vue'
import HostSummary from './HostSummary.vue'
import Pager from './Pager.vue'
import TrafficPacks from './TrafficPacks.vue'
import ProductMark from './ProductMark.vue'
import { computed, ref, watch, onBeforeUnmount } from 'vue'

import { api, uuid } from './api'
import { useCloud, copy, toast } from './cloud'
import { time, money } from './model'
import { commands } from './gateway'
const c = useCloud()
const page=ref(1),size=ref(10)
const r = computed(() => c.item)
const confirmArrival=ref(false),clock=ref(Date.now())
const transferGB=n=>n==null?'待更新':Number((n/1073741824).toFixed(2))+' GB'
const remaining=computed(()=>transferGB(r.value?.trafficBytes))
const eligible=computed(()=>r.value?.afterSale?.stage==='window'&&!r.value.afterSale.confirmedAt&&r.value.afterSale.deadline>clock.value)
let tick
async function refreshTraffic(){
  const item=r.value
  if(!item?.afterSale||item.afterSale.stage==='refunded')return
  try{
    const data=await api('/instances/'+encodeURIComponent(item.id))
    if(r.value!==item||data.id!==item.id||data.afterSale?.orderId!==item.afterSale.orderId)return
    if(item.afterSale.confirmedAt&&!data.afterSale.confirmedAt)return
    if(['converted','refunded'].includes(item.afterSale.stage)&&data.afterSale.stage!==item.afterSale.stage)return
    if(item.afterSale.stage===data.afterSale.stage&&item.trafficUpdated>(data.trafficUpdated||0))return
    if(data.afterSale.stage==='converted'&&item.afterSale.stage!=='converted'){
      for(const field of ['trafficBytes','trafficUpdated','trafficToday','trafficReset'])delete item[field]
    }
    Object.assign(item,data)
  }catch{/* Preserve the last confirmed sample and its timestamp. */}
}
watch(()=>r.value?.id,()=>{
  clearInterval(tick)
  confirmArrival.value=false
  if(!r.value?.afterSale)return
  clock.value=Date.now()
  refreshTraffic()
  tick=setInterval(()=>{
    clock.value=Date.now()
    if(!document.hidden&&(!eligible.value||Date.now()-(r.value.trafficUpdated||0)>=300000))refreshTraffic()
  },30000)
},{immediate:true})
onBeforeUnmount(()=>clearInterval(tick))
async function receive(){
  if(returnBusy.value||!eligible.value)return
  const item=r.value
  returnBusy.value=true
  try{
    const res=await api('/orders/'+encodeURIComponent(item.afterSale.orderId)+'/confirm-receipt',{confirm:true},'POST',uuid())
    if(item===r.value)item.afterSale.confirmedAt=res.confirmedAt
    confirmArrival.value=false
    await c.refresh(false)
  }catch(e){returnError.value=e.message}finally{returnBusy.value=false}
}
const confirmRefund=ref(false),returnBusy=ref(false),returnError=ref('')
async function requestReturn(){
  if(returnBusy.value)return
  const a=r.value.afterSale
  returnBusy.value=true
  try{
    await api('/orders/'+encodeURIComponent(a.orderId)+'/refund-request',{acceptFee:a.fee,reason:'售后期退款'},'POST',uuid())
    confirmRefund.value=false
    await c.refresh(false)
  }catch(e){returnError.value=e.message}finally{returnBusy.value=false}
}
const renaming=ref(false), alias=ref('')
watch(()=>r.value?.id,()=>{renaming.value=false;alias.value=''})
async function saveName(){
  if(!alias.value.trim()||c.busy)return
  if(alias.value.trim()===r.value.name||await c.send('修改资源名称',{id:r.value.id,name:alias.value.trim()}))renaming.value=false
}
const addDisk=computed(()=>c.db.desk?.plugins.support.enabled &&
  ['已激活','运行中'].includes(r.value?.status) && r.value.expires>Date.now() &&
  c.db.offers?.some(o=>o.id===r.value.offerId && o.family==='rcs' && o.hardware?.dataDiskRates?.length))
const afterRestricted=computed(()=>!!r.value?.afterSale&&r.value.afterSale.stage!=='converted')
const physical=computed(()=>c.db.offers?.find(o=>o.id===r.value?.offerId)?.family==='rbm')
const trafficOffer=computed(()=>(!r.value?.afterSale||['window','converted'].includes(r.value.afterSale.stage))&&r.value?.policy?.traffic!==false&&c.db.offers?.find(o=>o.id===r.value?.offerId&&(o.configurable||__STAFF__&&o.supplier==="rainyun")&&["rcs","rbm"].includes(o.family)&&o.charge==="package_traffic"))
const accessOpen = ref(false), accessing = ref(false), confirmation = ref('')
const login = ref(null), accessError = ref('')
const mayRead = computed(() => !r.value?.maintenance && r.value?.capabilities?.includes('access') &&
  ['已激活', '运行中'].includes(r.value?.status) && r.value.expires > Date.now())
let forget, sequence = 0, resetCopy
const copied = ref('')
async function copyAccess(key) {
  if (!accessOpen.value || !login.value) return
  const request = sequence
  const ip = r.value.ip || ''
  const {username,password} = login.value
  const value = {ip, username, password, all: `IP：${ip}\n用户名：${username}\n密码：${password}`}[key]
  copied.value = ''
  if (value && await copy(value, true) && request === sequence) {
    clearTimeout(resetCopy)
    copied.value = key
    resetCopy = setTimeout(() => { copied.value = '' }, 1500)
  }
}
function closeAccess() {
  ++sequence
  clearTimeout(forget)
  clearTimeout(resetCopy)
  copied.value = ''
  login.value = null
  showReset.value = false
  confirmation.value = accessError.value = ''
  accessing.value = accessOpen.value = false
}
function hideOnBackground() { if (document.hidden) closeAccess() }
document.addEventListener('visibilitychange', hideOnBackground)
window.addEventListener('pagehide', closeAccess)
watch(() => r.value?.id, closeAccess)
watch(mayRead, allowed => { if (!allowed) closeAccess() })
onBeforeUnmount(() => {
  closeAccess()
  document.removeEventListener('visibilitychange', hideOnBackground)
  window.removeEventListener('pagehide', closeAccess)
})
async function showAccess() {
  if (!mayRead.value || !confirmation.value || accessing.value || login.value) return
  const request = ++sequence
  accessing.value = true
  accessError.value = ''
  const result = api('/instances/' + encodeURIComponent(r.value.id) + '/access', { password: confirmation.value })
  confirmation.value = ''
  try {
    const data = await result
    if (request !== sequence || document.hidden) return
    login.value = data
    forget = setTimeout(closeAccess, 30000)
  } catch (e) {
    if (request === sequence) accessError.value = e.message
  } finally {
    if (request === sequence) accessing.value = false
  }
}
const actions = computed(() => Object.keys(commands).filter(k => r.value.capabilities?.includes(k)))
const operations = computed(() => c.db.operations?.filter(o => o.instanceId === r.value.id) || [])
function powerDisabled(action) {
  if (c.busy) return true
  const item = r.value
  const power = ['start','stop','reboot','reset','reinstall']
  if (!item.afterSale || !power.includes(action)) return false
  if (item.maintenance || item.active === false || item.suspendReason || item.expires <= clock.value ||
      !['window','converted'].includes(item.afterSale.stage) ||
      operations.value.some(o=>power.includes(o.action) && ['处理中','待核对','已下发'].includes(o.status) && clock.value-o.created<60000)) return true
  if(action==='reinstall')return !['运行中','已关机'].includes(item.status)
  return action==='start' ? item.status!=='已关机' : !['运行中','已激活'].includes(item.status)
}
const service=ref(''),checking=ref(false),serviceError=ref(''),accountPassword=ref('')
const images=ref([]),image=ref(''),erase=ref(false),showReset=ref(false)
let receiptTimer, serviceSequence=0
function cancelService(){
  serviceSequence++
  clearTimeout(receiptTimer)
  service.value=serviceError.value=accountPassword.value=image.value=''
  erase.value=checking.value=false
  images.value=[]
}
function background(){if(document.hidden)cancelService()}
watch(()=>r.value?.id,cancelService)
document.addEventListener('visibilitychange',background)
window.addEventListener('pagehide',cancelService)
onBeforeUnmount(()=>{
  cancelService()
  document.removeEventListener('visibilitychange',background)
  window.removeEventListener('pagehide',cancelService)
})
async function openService(action){
  cancelService()
  service.value=action
  if(action!=='reinstall')return
  const serial=serviceSequence
  try{
    const out=await api('/instances/'+encodeURIComponent(r.value.id)+'/images')
    if(serial!==serviceSequence)return
    images.value=out.images
    image.value=out.images[0]?.id||''
    if(!image.value)serviceError.value='暂无可用镜像'
  }catch(e){if(serial===serviceSequence)serviceError.value=e.message}
}
async function submitService(){
  const item=r.value,act=service.value,serial=serviceSequence
  if(!accountPassword.value||checking.value||powerDisabled(act)||act==='reinstall'&&(!image.value||!erase.value))return
  checking.value=true
  serviceError.value=''
  const base='/instances/'+encodeURIComponent(item.id)
  const promise=api(base+'/maintenance',{action:act,password:accountPassword.value,image:image.value,erase:erase.value})
  accountPassword.value=''
  try{
    const out=await promise
    if(serial!==serviceSequence)return
    service.value=''
    item.maintenance=act==='reset'?'正在重置密码':'正在重装'
    const until=Date.now()+(act==='reset'?90000:610000)
    async function check(){
      if(serial!==serviceSequence||document.hidden)return
      try{
        if(out.proof){
          const data=await api(base+'/maintenance-result',{proof:out.proof})
          if(serial!==serviceSequence||document.hidden)return
          if(!data.pending){
            item.maintenance=null
            item.hostUser=data.username
            showReset.value=true
            login.value=data
            accessOpen.value=true
            forget=setTimeout(closeAccess,30000)
            return
          }
        }else{
          await refreshTraffic()
          if(!r.value?.maintenance)return
        }
      }catch(e){
        if(e.status===404){await c.refresh(false);return}
      }
      if(serial!==serviceSequence)return
      if(Date.now()>until){toast('请在操作记录中核对结果','info');await c.refresh(false);return}
      receiptTimer=setTimeout(check,out.proof?3000:10000)
    }
    receiptTimer=setTimeout(check,2000)
  }catch(e){if(serial===serviceSequence)serviceError.value=e.message}
  finally{if(serial===serviceSequence)checking.value=false}
}
const tab = ref(0)
watch(() => c.tab, value => { tab.value = Number(value === '操作记录') }, {immediate:true})
const ownedId = computed(() => !c.db.visitor && !c.sandbox && c.db.account && (!r.value?.userId || r.value.userId===c.db.account) ? r.value?.id : null)
const cancellation = ref(null), cancelReady = ref(false), cancelOpen = ref(false)
const cancelBusy = ref(false), cancelError = ref(''), mode = ref(''), cancelReason = ref('')
const modes = computed(() => [
  ...(r.value.expires > Date.now() ? [{id:'end_of_period',label:'到期后自动退订'}] : []),
  ...(!r.value.afterSale?[{id:'immediate',label:'立即申请退订'}]:[])
])
const canCancel = computed(() => ownedId.value && modes.value.length>0 && cancelReady.value && !cancellation.value &&
  !r.value.listing && !r.value.suspendReason && r.value.active !== false &&
  ['已激活','运行中','已关机'].includes(r.value.status))
let cancelVersion = 0
async function loadCancellation() {
  const id = ownedId.value, version = ++cancelVersion
  cancelReady.value = false
  cancelError.value = ''
  if (!id) return
  try {
    const {items} = await api('/cancellations')
    if (version !== cancelVersion) return
    cancellation.value = items.find(row => row.instanceId === id && ['pending','approved'].includes(row.status))
    cancelReady.value = true
  } catch(e) { if (version === cancelVersion) cancelError.value = e.message }
}
watch(ownedId, () => {
  cancellation.value = null
  cancelOpen.value = cancelBusy.value = false
  loadCancellation()
}, {immediate:true})
watch(() => c.updated, () => { if (!cancelBusy.value) loadCancellation() })
function openCancel() {
  mode.value = modes.value[0].id
  cancelError.value = cancelReason.value = ''
  cancelOpen.value = true
}
async function changeCancellation(withdraw) {
  if (cancelBusy.value || !cancelReady.value || (withdraw ? cancellation.value?.status !== 'pending' : !canCancel.value || !cancelReason.value)) return
  const id = ownedId.value, version = ++cancelVersion
  cancelBusy.value = true
  cancelError.value = ''
  try {
    const result = await api('/instances/'+encodeURIComponent(id)+'/cancel-'+(withdraw?'withdraw':'request'),
      withdraw ? {} : {mode:mode.value,reason:cancelReason.value})
    if (version !== cancelVersion) return
    cancellation.value = withdraw ? null : {...result,mode:mode.value}
    cancelOpen.value = false
  } catch(e) {
    if (version !== cancelVersion) return
    cancelError.value = e.message
    if (e.status === 409 || !e.status) cancelReady.value = cancelOpen.value = false
  } finally { if (version === cancelVersion) cancelBusy.value = false }
}
const upgradeOpen=ref(false), target=ref(''), quote=ref(null), upgradeBusy=ref(false)
const upgradeError=ref(''), submitted=ref(''), intent=ref('')
const canUpgrade=computed(()=>ownedId.value && !r.value.afterSale && !submitted.value && !cancellation.value &&
  !r.value.listing && !r.value.pending && !r.value._awaiting && !r.value.suspendReason &&
  r.value.active!==false && r.value.policy?.upgrade!==false && r.value.expires>Date.now() &&
  !['terminated','cancelled'].includes(r.value._lifecycle) && r.value.state!=='terminated' &&
  ['已激活','运行中','已关机'].includes(r.value.status))
const targets=computed(()=>{
  const offers=c.db.offers||[], old=offers.find(o=>o.id===r.value.offerId)
  const family=old?.family||r.value.family, merchant=old?.merchant||r.value.merchant
  return offers.filter(o=>o.id!==r.value.offerId&&o.active!==false&&!o.stale&&!o.unavailable&&
    o.visibility!=='hidden'&&!o.soldOut&&!o.afterSale?.enabled&&(!family||o.family===family)&&(!merchant||!o.merchant||o.merchant===merchant))
    .map(o=>({id:o.id,label:o.name+' · '+(o.spec||o.id)}))
})
watch(ownedId,()=>{upgradeOpen.value=false;submitted.value='';upgradeBusy.value=false})
watch(target,()=>{quote.value=null;upgradeError.value=''})
function openUpgrade(){
  target.value=upgradeError.value=''
  quote.value=null
  upgradeOpen.value=true
}
async function changeOffer(confirm){
  if(upgradeBusy.value||!canUpgrade.value||!targets.value.some(o=>o.id===target.value))return
  const id=ownedId.value, body={targetOfferId:target.value}
  if(confirm){
    if(quote.value?.targetOfferId!==target.value||!Number.isSafeInteger(quote.value.payableFen))return
    body.payableFen=quote.value.payableFen
  }else quote.value=null
  upgradeBusy.value=true
  upgradeError.value=''
  try{
    const result=await api('/instances/'+encodeURIComponent(id)+(confirm?'/upgrade':'/upgrade-quote'),body,'POST',confirm?intent.value:undefined)
    if(ownedId.value!==id)return
    if(confirm){
      submitted.value=result.orderId
      upgradeOpen.value=false
      c.refresh()
    }else{
      intent.value=uuid()
      quote.value=result
    }
  }catch(e){
    if(ownedId.value!==id)return
    if(e.status===409)quote.value=null
    upgradeError.value=e.message
  }finally{if(ownedId.value===id)upgradeBusy.value=false}
}
// The stored summary lists the chosen options and the original image. Show the size
// first and leave the image to its own row, which follows reinstalls.
const specText=computed(()=>{
  const offer=c.db.offers?.find(o=>o.id===r.value.offerId)||{}
  const [cores,memory]=computeSize(offer)
  const rest=String(r.value.spec||'').split(' · ').filter(part=>!/^(系统镜像|操作系统)/.test(part)).join(' · ')
  return [cores&&cores+' '+coreUnit(offer)+' '+memory+' GB 内存',rest].filter(Boolean).join(' · ')
})
const details = computed(() => [
  ['实例规格', specText.value], ['地域', r.value.region], ['系统镜像', r.value.image],
  ...(r.value.initialTrafficGB ? [['开通时加购流量',r.value.initialTrafficGB+' GB']] : []),
  ['公网 IP', r.value.ip], ['创建时间', time(r.value.created)],
  ['最近同步', r.value.syncedAt ? time(r.value.syncedAt) : '暂无记录'],
])
</script>
<template>
  <div class="crumb"><button @click="c.go(r.productCategory?'all/category/'+encodeURIComponent(r.productCategory):'all')">{{r.productCategory||'全部资源'}}</button><Glyph n="ChevronRight" />资源详情</div>
  <article class="panel detailHero">
    <div class="resourceHead">
      <ProductMark :type="r.type" />
      <div>
        <form v-if="renaming" class="renameResource" @submit.prevent="saveName" @keydown.esc="renaming=false">
          <input autofocus aria-label="资源名称" maxlength="64" v-model="alias" placeholder="仅自己可见">
          <button type="submit" class="link" :disabled="c.busy||!alias.trim()">保存</button>
          <button type="button" :disabled="c.busy" @click="renaming=false">取消</button>
          <small>仅自己可见，不改变实例 ID 或主机名。</small>
        </form>
        <div v-else class="row"><h1 translate="no">{{ r.name }}</h1><button class="renameLink" aria-label="修改资源名称" @click="alias=r.name;renaming=true"><Glyph n="Edit"/></button><InstanceStatus :row="r"/></div>

        <div class="quiet">{{ r.id }} <button aria-label="复制 ID" @click="copy(r.id)"><Glyph n="Copy" /></button>　{{ r.region }}</div>
      </div>
      <button class="link syncHost" @click="c.refresh()"><Glyph n="Refresh"/> 刷新数据</button>
    </div>
    <HostSummary :host="r"/>
    <section v-if="r.afterSale" class="panel receiptStatus">
      <b v-if="r.afterSale.stage==='refunded'">已停用，退款进度请查看订单</b>
      <template v-else-if="r.afterSale.stage==='converted'">
        <b>{{r.afterSale.receipt?'已确认收货':'已续期'}}。</b>
        <p v-if="r.afterSale.monthlyGB">本月流量剩余 {{remaining}}<span v-if="r.trafficReset">，下次补充 {{time(r.trafficReset)}}</span>。</p>
      </template>
      <template v-else-if="eligible">
        <b>{{time(r.afterSale.deadline)}} 前可退订{{r.afterSale.receipt?'，超时自动确认收货。':''}}</b>
        <p v-if="r.afterSale.monthlyGB">当前流量剩余 {{remaining}}。确认收货后，每月流量为 {{r.afterSale.monthlyGB}} GB。</p>
        <div class="receiptActions">
          <t-button v-if="r.afterSale.receipt" @click="returnError='';confirmArrival=true">确认收货</t-button>
          <t-button variant="outline" theme="default" @click="returnError='';confirmRefund=true">申请退订</t-button>
        </div>
        <details><summary>查看下单时的售后条款</summary><p v-for="line in r.afterSale.text?.split('\n')" :key="line">{{line}}</p></details>
        <t-dialog v-model:visible="confirmArrival" header="确认收货" :confirm-btn="{content:'确认收货',loading:returnBusy}" @confirm="receive">
          确认收货后，个人原因不能再退款。{{r.afterSale.monthlyGB?'完整流量通常很快到账，':''}}最晚 {{time(r.afterSale.deadline)}} 前处理。
          <p v-if="returnError" role="alert">{{returnError}}</p>
        </t-dialog>
        <t-dialog v-model:visible="confirmRefund" header="确认退订并停机" :confirm-btn="{loading:returnBusy}" @confirm="requestReturn">
          扣除折旧费 ¥{{money(r.afterSale.fee)}}，其余款项{{r.afterSale.channel==='wallet'?'退回余额':'登记人工原路退款'}}。实例将立即停用，数据不保留，请先备份。
          <p v-if="returnError" role="alert">{{returnError}}</p>
        </t-dialog>
      </template>
      <b v-else-if="r.afterSale.receipt">已确认收货，{{r.afterSale.monthlyGB?'完整流量':'续期'}}处理中，{{clock>r.afterSale.deadline?'已过约定时间，请联系支持。':'最晚 '+time(r.afterSale.deadline)+' 前处理。'}}</b>
      <b v-else>售后期已结束</b>
      <p v-if="r.afterSale.monthlyGB&&r.afterSale.stage!=='refunded'" class="quiet"><span v-if="r.trafficToday!=null">今日已用 {{transferGB(r.trafficToday)}}　</span><span v-if="r.trafficUpdated">更新于 {{time(r.trafficUpdated)}}</span></p>
    </section>
    <TrialNotice :rule="r.rainTrial" :traffic="r.trafficBytes"/>
    <div v-if="r.status==='已暂停'" class="cancelInfo" :class="{critical:r.suspendReason==='violation'}">
      {{r.suspendReason==='violation'?'违规暂停（请联系工单客服）':r.rainTrial?"短期体验结束，请及时备份并联系支持":r.suspendReason==='overdue'?'欠费暂停（续费后自动恢复）':'实例已暂停，请联系工单客服'}}
    </div>
    <p v-if="r.maintenance" role="status" class="quiet">{{r.maintenance}}，请稍后查看操作记录。</p>
    <div v-if="submitted" class="cancelInfo" role="status">配置变更已提交，等待人工处理 <button class="link" @click="c.go('order/'+submitted)">{{submitted}}</button></div>
    <div v-if="cancellation" class="cancelInfo">
      <strong>{{cancellation.status==='pending'?'退订待审核':'退订已批准'}}</strong>
      <span>{{cancellation.mode==='immediate'?'立即退订':'到期退订 · '+time(cancellation.effectiveAt)}}</span>
      <t-button theme="default" variant="outline" :disabled="!cancelReady||cancelBusy||cancellation.status!=='pending'" @click="changeCancellation(true)">撤回退订</t-button>
      <span v-if="cancellation.status==='approved'">已批准，无法自行撤回，请联系工单客服。</span>
    </div>
    <div v-if="cancelError&&!cancelOpen" role="alert" class="critical">{{cancelError}} <button class="link" @click="loadCancellation">刷新退订状态</button></div>
    <div class="resourceHead">
      <div class="row actions">
        <t-button v-if="c.db.desk?.plugins.support.enabled" variant="outline" theme="default" @click="c.go('tickets/new/'+r.id)"><ActionIcon name="ticket"/>提交工单</t-button>
        <t-button class="diskAction" v-if="addDisk&&!afterRestricted" variant="outline" theme="default" @click="c.go('tickets/new/'+r.id+'/disk')"><ActionIcon name="disk"/>申请加购数据盘</t-button>
        <t-button v-if="mayRead" theme="default" variant="outline" @click="accessOpen = true"><ActionIcon name="access"/>{{r.afterSale?'登录信息':'连接信息'}}</t-button>
        <t-button v-for="action in actions" :key="action" :class="['start','stop','reboot'].includes(action)?['instanceAction',action]:[]" variant="outline" theme="default"
          :disabled="powerDisabled(action)" @click="c.open('实例操作',{ r, action })"><ActionIcon :name="action"/>{{ commands[action] }}</t-button>
        <t-button v-if="r.afterSale&&r.capabilities?.includes('reset')" variant="outline" theme="default" :disabled="powerDisabled('reset')" @click="openService('reset')"><ActionIcon name="reset"/>重置密码</t-button>
        <t-button v-if="r.afterSale&&r.capabilities?.includes('reinstall')" variant="outline" theme="default" :disabled="powerDisabled('reinstall')" @click="openService('reinstall')"><ActionIcon name="sync"/>重装系统</t-button>
        <t-button v-if="!afterRestricted&&!c.db.visitor&&!c.sandbox" :aria-label="r.listing?'查看挂牌':'上架交易市场'" variant="outline" theme="default" @click="c.go(r.listing?'exchange/mine':'exchange/sell/'+r.id)"><Glyph n="Cart"/>{{r.listing?'查看挂牌':'挂牌出售 / 定向 Push'}}</t-button>
        <t-button v-if="canUpgrade&&!afterRestricted" class="diskAction" variant="outline" theme="default" @click="openUpgrade">升级 / 变更配置</t-button>
        <t-button v-if="canCancel&&!afterRestricted" variant="outline" theme="default" @click="openCancel">申请退订</t-button>
        <TrafficPacks v-if="trafficOffer" :instance="r" :offer="trafficOffer" :key="r.id"/>
        <t-button v-if="(!r.afterSale||r.afterSale.stage==='converted') && c.canRenew(r) && (!r.rainTrial || r.rainTrial.convert && r.expires>Date.now())" @click="c.renew(r)"><ActionIcon name="renew"/>{{r.rainTrial?"原机续费":"续费"}}</t-button>
      </div>
    </div>

  </article>
  <t-dialog v-if="upgradeOpen" visible header="升级 / 变更配置" width="min(480px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="!upgradeBusy&&(upgradeOpen=false)">
    <div class="serverAccess upgrade">
      <strong>{{r.name}} · {{r.id}}</strong>
      <span class="quiet" v-if="!targets.length">暂无同系列可变更的套餐</span>
      <template v-else>
        <span>目标套餐</span>
        <ChoiceMenu v-model="target" label="目标套餐" search="搜索套餐" :choices="targets" :disabled="upgradeBusy" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <t-button :disabled="!target||!canUpgrade||upgradeBusy" variant="outline" theme="default" @click="changeOffer(false)">计算折算差价</t-button>
        <div v-if="quote" class="estimate" aria-live="polite">
          <span v-if="quote.remainingCycles!=null && quote.cycleDays">
            <span>剩余</span> {{Number(quote.remainingCycles).toFixed(2)}} <span>周期</span>（{{quote.remainingDays}} <span>天</span>） · <span>每周期天数</span> {{quote.cycleDays}}
            <br><span>按完整剩余预付期折算</span> · <span>到期日不变</span>
          </span>
          <span v-else>剩余 {{Number(quote.remainingDays).toFixed(2)}} 天 · 到期日不变</span>
          <span>原周期价 ¥{{money(quote.oldPeriodFen)}} → 新周期价 ¥{{money(quote.newPeriodFen)}}</span>
          <strong v-if="quote.creditFen">预计退差 ¥{{money(quote.creditFen)}} · 需人工审核</strong>
          <strong v-else>余额补差 ¥{{money(quote.payableFen)}}</strong>
          <small>按提交时剩余时长折算，补差不超过本次报价。提交后由工作人员处理。</small>
          <t-button :disabled="!canUpgrade||upgradeBusy" :loading="upgradeBusy" @click="changeOffer(true)">确认提交变更</t-button>
        </div>
      </template>
      <span v-if="upgradeError" class="critical" role="alert">{{upgradeError}}</span>
    </div>
  </t-dialog>
  <t-dialog v-if="cancelOpen" visible header="申请退订" width="min(460px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="!cancelBusy&&(cancelOpen=false)">
    <form class="serverAccess" @submit.prevent="changeCancellation(false)">
      <strong>{{r.name}} · {{r.id}}</strong>
      <p v-if="r.afterSale">提交后等待审核，不会自动退款。确认收货后不支持个人原因退款，退订后到期停用。</p>
      <ChoiceMenu label="退订方式" v-model="mode" :choices="modes" :disabled="cancelBusy" v-slot="{item}">{{item.label}}</ChoiceMenu>
      <span class="critical"><span v-if="mode==='immediate'">审核批准后立即终止服务。</span><span v-else>审核通过后的服务终止时间：{{time(r.expires)}} · </span> <span>请提前备份数据。</span></span>
      <textarea v-model.trim="cancelReason" maxlength="400" rows="4" required placeholder="请填写退订原因" aria-label="退订原因"/>
      <span v-if="cancelError" role="alert" class="critical">{{cancelError}}</span>
      <t-button type="submit" :loading="cancelBusy" :disabled="!canCancel||!cancelReason||cancelBusy">提交退订申请</t-button>
    </form>
  </t-dialog>
  <t-dialog v-if="service" visible :header="service==='reset'?'重置密码':'重装系统'" width="min(480px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="!checking&&cancelService()">
    <form class="serverAccess" @submit.prevent="submitService">
      <strong translate="no">{{r.name}} · {{r.ip}}</strong>
      <template v-if="service==='reinstall'">
        <p class="critical">{{physical?'整机硬盘数据将全部清空且无法恢复。请提前备份。':'系统盘数据将全部清空且无法恢复。请提前备份。'}}</p>
        <ChoiceMenu v-if="images.length" v-model="image" label="系统镜像" :choices="images" search="搜索镜像" :disabled="checking" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <span class="quiet">{{physical?'物理机重装通常需要 10 至 30 分钟，完成后请查看新的登录信息。':'系统会先关机，重装完成后请查看新的登录信息。'}}</span>
        <label><input type="checkbox" v-model="erase" /> {{physical?'我已备份，同意清空硬盘':'我已备份，同意清空系统盘'}}</label>
      </template>
      <span class="quiet" v-else>系统将自动生成新密码，生效后原密码立即失效。</span>
      <t-input type="password" v-model="accountPassword" autocomplete="current-password" placeholder="请输入账户密码验证身份"/>
      <div role="alert" v-if="serviceError">{{serviceError}}</div>
      <div class="loginActions">
        <t-button theme="default" variant="outline" :disabled="checking" @click="cancelService">取消</t-button>
        <t-button type="submit" :loading="checking" :disabled="!accountPassword||checking||service==='reinstall'&&(!image||!erase)">{{service==='reset'?'确认重置':'确认重装'}}</t-button>
      </div>
    </form>
  </t-dialog>
  <t-dialog v-if="accessOpen" visible :header="showReset?'密码已重置':'连接信息'" width="min(660px,96vw)" placement="center" dialog-class-name="wideDetail" :footer="false" @close="closeAccess">
    <div class="serverAccess">
      <strong translate="no">{{ r.name }}</strong>
      <template v-if="login">
        <div class="quiet" v-if="r.afterSale&&['Administrator','root'].includes(login.username)">{{login.username==='Administrator'?'使用远程桌面连接':'使用 SSH 连接'}}</div>
        <div class="quiet">请妥善保管，30 秒后或离开页面时自动隐藏。</div>
        <div v-for="[key,label] in [['ip','IP'],['username','登录用户'],['password','实例密码']]" :key="key" class="loginRow">
          <span>{{label}}</span><code translate="no">{{key==='ip'?r.ip:login[key]}}</code>
          <button type="button" :aria-label="'复制'+label" @click="copyAccess(key)"><Glyph :n="copied===key?'Check':'Copy'"/></button>
        </div>
        <div class="loginActions">
          <t-button theme="default" variant="outline" @click="closeAccess">立即隐藏</t-button>
          <t-button theme="primary" @click="copyAccess('all')"><Glyph v-if="copied==='all'" n="Check"/>一键复制全部</t-button>
        </div>
      </template>
      <form class="serverAccess" v-else @submit.prevent="showAccess">
        <div class="quiet">请验证 {{ defaultSiteName }} 账户密码，仅本人可查看此实例的登录信息。</div>
        <t-input type="password" v-model="confirmation" autocomplete="current-password" :placeholder="defaultSiteName + ' 账户密码'" />
        <div role="alert" v-if="accessError">{{ accessError }}</div>
        <t-button type="submit" :loading="accessing" :disabled="!confirmation || accessing">验证并查看</t-button>
      </form>
    </div>
  </t-dialog>
  <article class="panel detailBody">
    <SectionTabs v-model="tab" :items="['实例概览','操作记录']"/>
    <div class="facts" v-if="tab === 0">
      <div v-for="[label,value] in details" :key="label"><label>{{ label }}</label><span>{{ value || '—' }}</span></div>
    </div>
    <Pager v-else v-model:page="page" v-model:size="size" :total="operations.length">
      <div class="empty" v-if="!operations.length">暂无操作记录</div>
      <div class="tableWrap" v-else>
        <table><thead><tr><th>操作号</th><th>时间</th><th>操作</th><th>状态</th><th>说明</th></tr></thead>
          <tbody><tr v-for="o in operations.slice((page-1)*size,page*size)" :key="o.id"><td>{{ o.id }}</td><td>{{ time(o.created) }}</td>
            <td>{{ commands[o.action] || ({reset:'重置密码',reinstall:'重装系统'})[o.action] || o.action }}</td><td>{{ o.status }}</td><td>{{ o.message }}</td></tr></tbody>
        </table>
      </div>
    </Pager>
  </article>
</template>
<style scoped>
.receiptStatus{display:grid;gap:12px;line-height:1.6;overflow-wrap:anywhere}
.receiptStatus p{margin:0}
.receiptStatus summary{font-size:13px;cursor:pointer;color:var(--text-secondary)}
.receiptActions{display:flex;flex-wrap:wrap;gap:10px}

.upgrade,.estimate{grid-template-columns:minmax(0,1fr)}
.estimate{display:grid;gap:12px;padding:14px;border-radius:12px;background:var(--soft);color:var(--ink)}
.estimate small{color:var(--sub)}
.critical{color:#d54941}
:root[theme-mode="dark"] .critical{color:#f87171}
.cancelInfo{display:flex;align-items:center;gap:10px;flex-wrap:wrap;background:var(--soft);border-radius:12px;padding:12px;overflow-wrap:anywhere}
.cancelInfo:not(.critical){color:var(--sub)}
.cancelInfo strong{border-radius:99px;background:var(--surface);padding:4px 10px}
.serverAccess :deep(.t-button--theme-primary:not(.t-is-disabled)){background:var(--mint-solid,#007c70);border-color:var(--mint-solid,#007c70);color:white}
:root[theme-mode="dark"] .serverAccess :deep(.t-button--theme-primary:not(.t-is-disabled)){background:var(--mint,#39C5BB);border-color:var(--mint,#39C5BB);color:var(--surface)}
.serverAccess textarea{background:var(--surface);color:var(--ink);border:1px solid var(--stroke);border-radius:8px;padding:10px;min-width:0;width:100%;resize:vertical}
.detailHero{display:grid;grid-template-columns:minmax(0,1fr);gap:16px;border:1px solid var(--edge)}
@media(max-width:600px){
  .resourceHead .row.actions{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,98px),1fr));grid-auto-flow:dense;gap:8px}
  .actions :deep(.t-button){padding:4px 6px;height:auto;min-height:38px;font-size:13px;line-height:1.35;width:100%}
  .actions .diskAction,.actions :deep(.t-button[aria-label="上架交易市场"]){grid-column:1/-1}
}
.syncHost{margin-left:auto}
.resourceHead:has(.actions:empty){display:none}
.serverAccess { display: grid; gap: 12px; min-width: 0; overflow-wrap: anywhere }
.loginRow {display:grid;grid-template-columns:4.5em minmax(0,1fr) 42px;gap:8px;align-items:center}
.loginRow button {display:grid;place-items:center;min-height:42px;color:var(--mint-solid,#007c70)}
.loginRow code {min-width:0;overflow-wrap:anywhere;-webkit-user-select:text}
.loginActions {display:flex;justify-content:flex-end;gap:10px;flex-wrap:wrap}
.loginActions :deep(.t-button) {min-height:40px}
.serverAccess code { font-size: 15px; white-space: pre-wrap; user-select: all }
</style>

<style scoped>
.renameResource{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin-bottom:8px}
.renameResource input{background:var(--surface);border:1px solid var(--stroke);border-radius:7px;padding:8px;max-width:100%;min-width:0;color:var(--ink)}
.renameResource small{flex:0 0 100%;color:var(--sub)}
.renameLink{color:var(--sub);width:30px;height:30px;display:grid;place-items:center}
.resourceHead h1{overflow-wrap:anywhere;min-width:0}
</style>
