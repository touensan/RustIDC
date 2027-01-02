<script setup>
import TrialSwitch from "./TrialSwitch.vue"
import NativeDesk from './NativeDesk.vue'
import { nextTick, ref, shallowRef, computed, watch } from 'vue'
import { api } from '../api'
import {OperatorFields,useVerification} from './StaffDesk.vue'
const stopAuth=useVerification(), stopping=ref(''), savingStop=ref(false)
const gate=computed(()=>props.db.provider?.gates?.[current.value])
const reviewBlocked=computed(()=>current.value==='primary'&&props.db.provider?.gates?.reviewersReady===false)
async function stopWrites(){
  if(savingStop.value||!stopping.value)return
  savingStop.value=true
  try{
    await api('/admin/providers/stop',{supplier:stopping.value,confirmStop:true,...stopAuth.payload()})
    stopping.value=''
    stopAuth.reset()
    await props.refresh()
  }catch(e){stopAuth.failed(e)}finally{savingStop.value=false}
}
import { money, time, units, payRate } from './model'
import LossWarning from './LossWarning.vue'
import { unique, rank } from '../selection'
import OwnedProvider from './OwnedProvider.vue'
import ProductCards from './ProductCards.vue'
import ImportGuide from './ImportGuide.vue'
const props=defineProps({ db:Object, canPrice:Boolean, canResolve:Boolean, preview:Boolean, busy:Boolean, users:Map, initial:String, local:Boolean, post:Function, refresh:Function })
const emit=defineEmits(['edit','go'])
const selected=ref([]), current=ref('rainyun'), rain=shallowRef({}), primary=shallowRef([])
const loading=ref(false), writing=ref(false), info=ref(''), error=ref(''), dialog=ref(''), form=ref({})
const details=ref(false), guide=ref(null)
const guided=computed(()=>!props.preview&&!props.local&&props.canResolve&&current.value==='rainyun')
const shelfOnly=computed(()=>current.value==='rainyun'&&rain.value.afterOnly===true)
function importSelected(ids){
  if(shelfOnly.value&&guided.value){selected.value=ids;nextTick(()=>guide.value?.choose())}
  else prepare(ids)
}
const review=computed(()=>props.db.offers.filter(o=>(o.supplier||'primary')===current.value&&(o.stale||o.unavailable)).length)
const pending=computed(()=>props.busy||writing.value||loading.value)
const offers=computed(()=>new Map(props.db.offers.map(o=>[o.pid,o])))
const imported=computed(()=>new Set(offers.value.keys()))
const connections=computed(()=>Object.entries(props.db.supplierProfiles||{}).filter(([k,v])=>k.startsWith('mf_')&&v.connection).map(([k])=>k))
const dynamic=computed(()=>connections.value.includes(current.value))
const verification=useVerification(), operation=ref(''), draft=ref({})
const actions={create:'新增魔方站点',rotate:'更换密钥',enable:'启用站点',disable:'停用站点'}
function openSite(action){
  warning.value=null
  verification.reset()
  draft.value={}
  operation.value=action
}
async function saveSite(lossConsent){
  if(writing.value)return
  writing.value=true
  try{
    const {rate,...data}=draft.value
    const result=await api('/admin/providers/connections/'+operation.value,{...data,lossConsent,driver:'mofang',connection:current.value,
      upstreamMinRateBps:rate?units(rate):undefined,...verification.payload()})
    openSite('')
    await props.refresh()
    if(connections.value.includes(result.key))current.value=result.key
  }catch(e){
    if(e.code==='LOSS_RISK_CONFIRM_REQUIRED'&&e.details?.snapshotHash)warning.value=e.details
    else {warning.value=null;verification.failed(e)}
  }finally{writing.value=false}
}
const sources=computed(()=>(!props.preview&&props.db.ownedMofang?['rainyun','primary','ownedMofang']:['rainyun','primary']).concat(connections.value).map(key=>{
  if(key==='ownedMofang')return {key,name:'魔方自有实例',configured:true,platform:'魔方财务'}
  const data=key==='rainyun'?rain.value:(props.db.provider||{name:'魔方财务'})
  const profile=props.db.supplierProfiles?.[key]||{}
  const local=props.db.offers.filter(o=>(o.supplier||'primary')===key)
  return {...data,...profile,...profile.connection,key,name:profile.name||(key==='rainyun'?'雨云':data.name),
    platform:profile.connection?'魔方财务':props.preview?'示例接口':key==='rainyun'?'雨云开放平台':data.name,count:local.length,active:local.filter(o=>o.active).length}
}))
const source=computed(()=>sources.value.find(s=>s.key===current.value))
const facts=computed(()=>{
  const s=source.value,g=gate.value,rows=[]
  if(dynamic.value){
    rows.push(['站点地址',s.origin],['商户编号',s.owner],['连接状态',s.verified?'连接正常':s.checked?'检测失败':'待检测',s.checked&&!s.verified?'vendorRisk':''])
    if(s.checked)rows.push(['最近检测',time(s.checked)])
    if(s.verified)rows.push(['上游余额',money(s.balance)])
  }else if(g){
    rows.push(['上游余额',g.balanceFen==null?'不可用':money(g.balanceFen)],['在途预留',money(g.pendingFen)])
    if(g.dailyFen)rows.push(['今日已用 / 限额',money(g.dailyUsedFen)+' / '+money(g.dailyFen)])
    if(g.checked)rows.push(['余额更新',time(g.checked)])
  }
  rows.push(['最近同步',props.preview?'体验环境':s.lastSync?time(s.lastSync):'尚未同步'])
  if(s.history)rows.push(['跳过停售',s.history+' 项'])
  if(!props.preview)rows.push(['最低进货价比例',payRate(s.upstreamMinRateBps)])
  return rows
})
const vendorNotes=computed(()=>{
  const g=gate.value,consent=source.value.lossConsent,rows=[]
  if(reviewBlocked.value)rows.push(['采购须有两名可复核管理员',true])
  if(g&&props.db.provider.gates.latePaid)rows.push(['释放后对账异常　'+props.db.provider.gates.latePaid,true])
  if(g?.dailyFen)rows.push(['最近采购　'+[g.offerId,g.action,g.channel,g.uid,g.orderId].filter(Boolean).join(' · ')])
  if(consent?.active)rows.push(['风险确认　'+consent.adminUid+' · '+time(consent.created)+(currentRisk.value&&currentRisk.value.snapshotHash!==consent.snapshotHash?'（定价已变化）':'')])
  return rows
})
const records=computed(()=>{
  if(props.local)return props.db.offers.slice().sort((a,b)=>Number(b.family==='rcs')-Number(a.family==='rcs'))
  if(dynamic.value)return source.value.items||[]
  if(current.value!=='rainyun')return primary.value
  const rows=rain.value.items||[]
  return props.preview?rows.slice().sort(rank):rows
})
const alerts=ref([]), alertError=ref(''), resolving=ref('')
const supplierName=key=>sources.value.find(s=>s.key===key)?.name || props.db.supplierProfiles?.[key]?.name || key
let alertRound=0
async function loadAlerts(){
  if(props.preview||props.local)return
  const n=++alertRound
  try{
    const result=await api('/admin/suppliers/alerts')
    if(n!==alertRound)return
    alerts.value=result.alerts.filter(a=>a.status==='open')
    alertError.value=''
  }catch(e){
    if(n!==alertRound)return
    if(e.status===403)alerts.value=[]
    alertError.value=e.status===403?'':'余额告警读取失败，请刷新重试。'
  }
}
watch(()=>props.db,loadAlerts,{immediate:true})
async function resolveAlert(id){
  if(!props.canResolve||props.preview||pending.value||resolving.value)return
  resolving.value=id
  alertError.value=''
  try{
    await props.post('/admin/suppliers/alerts/'+encodeURIComponent(id)+'/resolve',{})
    alertRound++
    alerts.value=alerts.value.filter(a=>a.id!==id)
    await props.refresh()
  }catch(e){alertError.value=e.message}
  finally{resolving.value=''}
}
let round=0
async function read() {
  if(props.local)return
  const n=++round
  loading.value=true
  try {
    const [supplier,catalog]=await Promise.allSettled(props.preview?[props.db.rain,{items:props.db.catalog}]:
      [api('/admin/rain'),props.db.provider?.configured?api('/admin/catalog'):{items:[]}])
    if(n!==round)return
    const r=supplier.value
    rain.value=r||{};primary.value=catalog.value?.items||[]
    const failed=[supplier,catalog].find(x=>x.status==='rejected'&&x.reason.status!==403)
    if(current.value==='rainyun'&&!r?.configured&&!r?.items?.length&&!props.canResolve)current.value='primary'
    error.value=failed?failed.reason.message:''
  }catch(e){if(n===round)error.value='读取供应商失败，请刷新。'+e.message}
  finally{if(n===round)loading.value=false}
}
watch(()=>props.db,read,{immediate:true})
watch(current,()=>{selected.value=[];info.value=error.value=''}, {flush:'sync'})
const names=computed(()=>unique(props.db.offers.map(o=>o.category)))
const groups=computed(()=>unique(props.db.offers.filter(o=>!form.value.category||o.category===form.value.category).map(o=>o.group)))
const rateInput=ref(''), evaluation=shallowRef(null), warning=shallowRef(null), checking=ref(false)
const upstreamMinRateBps=computed(()=>units(rateInput.value))
const validRate=computed(()=>upstreamMinRateBps.value>=1000 && upstreamMinRateBps.value<=10000)
const currentRisk=shallowRef(null)
watch([current,()=>props.db],async ([key],_,onCleanup)=>{
  currentRisk.value=null
  if(props.preview||props.local||key==='ownedMofang')return
  let stale=false
  onCleanup(()=>{stale=true})
  try{
    const result=await props.post('/admin/pricing/check',{kind:'supplier',supplierKey:key})
    if(!stale)currentRisk.value=result
  }catch{ /* The manual check reports failures without blocking catalog access. */ }
},{immediate:true})
async function checkRisk(){
  if(!validRate.value||checking.value||writing.value||props.preview)return
  checking.value=true
  error.value=''
  evaluation.value=null
  try{
    evaluation.value=await props.post('/admin/pricing/check',{kind:'supplier',supplierKey:form.value.key,upstreamMinRateBps:upstreamMinRateBps.value})
  }catch(e){error.value=e.message}
  finally{checking.value=false}
}
function manage(){
  const s=source.value
  form.value={key:s.key,name:s.name,note:s.note||'',paused:!!s.paused,version:s.version||0}
  rateInput.value=String((s.upstreamMinRateBps??10000)/100)
  evaluation.value=currentRisk.value
  error.value=''
  dialog.value='供应商设置'
}
function prepare(ids) {
  const local=props.local?ids.map(id=>props.db.offers.find(o=>o.id===id)):ids.map(pid=>offers.value.get(pid))
  if(props.local){
    if(local.some(o=>!o)){error.value='商品已变化，请重新选择';selected.value=[];return}
    ids=local.map(o=>o.pid)
  }
  const item=ids.length===1 ? local[0]||records.value.find(o=>o.pid===ids[0]) : null
  form.value={items:ids.map((pid,i)=>({pid,version:local[i]?.version})),category:item?.category||'',group:item?.group||'',fresh:local.filter(i=>!i).length}
  dialog.value=props.local?'批量调整分类':'选品导入'
}
async function run(kind,lossConsent){
  if(pending.value||props.preview||checking.value)return
  if(kind==='供应商设置'&&!validRate.value)return
  writing.value=true
  info.value=error.value=''
  const key=current.value
  try{
    if(kind==='供应商设置'){
      const result=await props.post('/admin/providers/profile',{...form.value,upstreamMinRateBps:upstreamMinRateBps.value,lossConsent})
      currentRisk.value=result.lossEvaluation
      warning.value=null
      info.value='已更新供应商资料'
    }else if(kind==='选品导入'||kind==='批量调整分类'){
      const {items,category,group,fresh}=form.value
      if(!props.local&&(dynamic.value||key==='primary')){
        for(const row of items.filter(i=>!i.version)){
          const linked=await props.post('/admin/offers/import',{pid:row.pid,connection:dynamic.value?key:undefined})
          row.version=linked.version
        }
      }
      for(let i=0;i<items.length;i+=200)
        await props.post('/admin/offers/assign',{items:items.slice(i,i+200),category:category?.trim()||undefined,group:group?.trim()||undefined})
      info.value='已处理 '+items.length+' 项，新增草稿 '+fresh+' 项。已有商品保留定价和上架状态。'
      selected.value=[]
    }else{
      const data=await props.post((dynamic.value?'/admin/providers/connections/':key==='rainyun'?'/admin/rain/':'/admin/providers/')+(kind==='测试连接'?'test':'sync'),dynamic.value?{connection:key}:{})
      info.value=data.message||('目录已同步'+(data.total?'，共 '+data.total+' 项':''))
      if(kind==='同步目录')selected.value=[]
    }
    dialog.value=''
    if(dynamic.value||kind!=='测试连接')await props.refresh()
  }catch(e){
    if(dynamic.value&&['同步目录','测试连接'].includes(kind))await props.refresh()
    if(kind==='供应商设置'){
      if(e.code==='LOSS_RISK_CONFIRM_REQUIRED'&&e.details?.snapshotHash){
        warning.value=evaluation.value=e.details
        return
      }
      warning.value=null
      if(e.status===400||e.status===422){error.value=e.message;return}
    }
    error.value=e.message+(kind==='选品导入'?'。部分商品可能已导入，请刷新核对后继续。':'')
    dialog.value=''
    await props.refresh()
  }finally{writing.value=false}
}
</script>
<template>
  <NativeDesk v-if="!preview && canResolve" :local="local" :can-price="canPrice"/>
  <p v-else-if="!preview">自营主机设置需要供应商管理权限，请联系管理员。</p>
  <section v-if="!local && (alerts.length || alertError)" class="panel balanceAlerts" aria-label="上游余额告警">
    <div v-for="a in alerts" :key="a.id" class="balanceRow">
      <div>
        <b>{{supplierName(a.supplierKey)}}</b> · <strong class="vendorRisk">余额 {{Number.isSafeInteger(a.balanceFen)?money(a.balanceFen):'不可用'}}</strong> / 预警阈值 {{money(a.thresholdFen)}}
        <div>{{a.message}}</div>
      </div>
      <t-button v-if="canResolve" theme="default" variant="outline" :loading="resolving===a.id" :disabled="pending||!!resolving" @click="resolveAlert(a.id)">标记已处理</t-button>
    </div>
    <div v-if="alertError" role="alert" class="vendorRisk">{{alertError}}</div>
  </section>
  <t-dialog v-if="stopping" visible header="停止写入" :footer="false" width="min(460px,94vw)" :close-on-overlay-click="false" @close="stopping='';stopAuth.reset()">
    <form @submit.prevent="stopWrites">
      <p>{{supplierName(stopping)}} · 停止新写入，保留原单查证</p>
      <OperatorFields :verification="stopAuth"/>
      <t-button type="submit" theme="danger" :loading="savingStop">确认停写</t-button>
    </form>
  </t-dialog>
  <t-dialog v-if="operation&&!warning" visible :header="actions[operation]" width="min(470px,94vw)" :footer="false" :close-on-overlay-click="false" @close="openSite('')">
    <form class="siteForm" @submit.prevent="saveSite()">
      <b v-if="operation!=='create'">{{source.name}} · {{source.origin}}</b>
      <template v-if="operation==='create'">
        <label>站点名称<t-input v-model="draft.name" maxlength="40"/></label>
        <label>站点地址<t-input v-model="draft.origin" placeholder="https://example.com"/></label>
        <label>商户编号<t-input v-model="draft.owner" placeholder="留空自动识别" inputmode="numeric"/></label>
        <label>最低进货价比例<t-input v-model="draft.rate" inputmode="decimal" placeholder="10–100" suffix="%"/></label>
      </template>
      <template v-if="operation==='create'||operation==='rotate'">
        <label>上游账号<t-input v-model="draft.login" autocomplete="off"/></label>
        <label>接口密钥<t-input v-model="draft.apiKey" type="password" autocomplete="new-password"/></label>
      </template>
      <p class="quiet">{{operation==='disable'?'停用后已付订单仍可处理':'人工开通与续费，测试通过后可同步选品'}}</p>
      <OperatorFields :verification="verification"/>
      <t-button type="submit" :theme="operation==='disable'?'danger':'primary'" :loading="writing" :disabled="operation==='create'&&!(units(draft.rate||'')>=1000&&units(draft.rate||'')<=10000)">{{actions[operation]}}</t-button>
    </form>
  </t-dialog>
  <article v-if="!local" class="panel vendors">
    <div class="sectionHead vendorHead">
      <h2>上游供应商</h2>
      <div class="vendorActions">
        <span class="quiet">{{sources.filter(s=>s.configured).length}} 家已配置</span>
        <t-button v-if="canResolve&&!preview" :disabled="pending" @click="openSite('create')">新增魔方站点</t-button>
      </div>
    </div>
    <div class="vendorGrid">
      <button v-for="s in sources" :key="s.key" :aria-pressed="current===s.key" :disabled="writing" @click="current=s.key">
        <span><Glyph :n="s.key==='rainyun'?'Internet':'Server'"/><b>{{s.name}}</b><small :class="s.configured&&!s.paused?'vendorGood':'vendorIdle'">{{s.driver&&!s.configured?'已停用':s.paused?'已暂停':s.configured?'已配置':'待配置'}}</small></span>
        <span v-if="s.key==='ownedMofang'">魔方财务　自有实例与商品目录</span><span v-else>目录 {{s.total??0}} 项　已对接 {{s.count}}　已上架 {{s.active}}</span>
      </button>
    </div>
    <div v-if="current==='ownedMofang'&&gate&&canResolve&&!preview" class="ops-actions">
      <t-button theme="danger" variant="outline" :disabled="gate.stopped||pending" @click="stopAuth.reset();stopping=current">{{gate.stopped?'已停写':'停止写入'}}</t-button>
    </div>
    <div v-if="current!=='ownedMofang'" class="vendorSheet">
      <div class="vendorTitle"><b>{{source.platform}}</b>
        <span v-if="dynamic" class="mark">人工开通</span>
        <span v-else class="mark" :class="{good:source.enabled&&!gate?.stopped&&!reviewBlocked}">{{gate?.stopped?'已停写':source.enabled&&!reviewBlocked?'已开放采购':current==='rainyun'?'普通采购关闭':'真实采购关闭'}}</span>
        <template v-if="!preview&&currentRisk"><span v-if="currentRisk.hasLossRisk" class="mark bad">可能亏本 · {{currentRisk.affectedCount}} 款</span><span v-else class="mark good">未检测到亏本风险</span></template>
        <span v-if="source.lossConsent?.active" class="mark bad">已确认风险</span>
      </div>
      <dl class="vendorFacts"><div v-for="[label,value,tone] in facts" :key="label"><dt>{{label}}</dt><dd :class="tone">{{value}}</dd></div></dl>
      <div v-if="vendorNotes.length||source.note" class="vendorNotes">
        <p v-for="[text,risk] in vendorNotes" :key="text" :class="{vendorRisk:risk}" :role="risk?'alert':null">{{text}}</p>
        <p v-if="source.note">{{source.note}}</p>
      </div>
      <div class="vendorButtons">
        <t-button v-if="gate&&canResolve&&!preview&&!gate.stopped" theme="danger" variant="outline" :disabled="pending||!source.configured" @click="stopAuth.reset();stopping=current">停止写入</t-button>
        <template v-if="dynamic&&canResolve">
          <t-button variant="outline" theme="default" :disabled="pending" @click="openSite('rotate')">更换密钥</t-button>
          <t-button variant="outline" :theme="source.configured?'danger':'primary'" :disabled="pending" @click="openSite(source.configured?'disable':'enable')">{{source.configured?'停用站点':'启用站点'}}</t-button>
        </template>
        <t-button v-if="!dynamic" theme="default" variant="outline" @click="details=true">接口详情</t-button>
        <template v-if="!preview">
        <t-button theme="default" variant="outline" :disabled="pending" @click="manage"><template #icon><Glyph n="Setting"/></template>设置</t-button>
        <t-button theme="default" variant="outline" :disabled="pending||!source.configured" @click="run('测试连接')">测试连接</t-button>
        <t-button :disabled="pending||!source.configured||source.paused||(dynamic&&!source.verified)" @click="dialog='同步目录'"><template #icon><Glyph n="Refresh"/></template>同步目录</t-button>
        </template>
      </div>
    </div>
  </article>
  <ImportGuide v-if="guided" ref="guide" :supplier="source" :rows="records" :total="records.length" :picked="selected" :busy="pending" @changed="refresh" @done="selected=[];refresh()">
    <template #default="{ready}"><t-button :disabled="!ready||pending||source.paused" @click="importSelected(selected)">导入所选{{selected.length?'（'+selected.length+'）':''}}</t-button></template>
  </ImportGuide>
  <TrialSwitch v-if="guided&&source.configured"/>
  <div v-if="error||info" class="ops-message" :class="error?'vendorRisk':'vendorGood'" role="status">{{error||info}}</div>
  <OwnedProvider :users="users" :refresh-list="refresh" v-if="!local&&current==='ownedMofang'" @busy="writing=$event"/>
  <ProductCards v-else :key="local?'offers':current" :rows="records" :section="local?'offers':'catalog'" :initial="initial"
    :post="post" :can-price="canPrice" @priced="info='批量调价已应用';error='';refresh()"
    :vendor="source.name" :preview="preview" :busy="pending" :imported="imported" v-model="selected">
    <template #tools>
      <button v-if="selected.length" class="link" @click="selected=[]">清除所选</button>
      <t-button v-if="!preview&&(!local||selected.length)" :disabled="pending||!selected.length||(!local&&(source.paused||(dynamic&&!source.verified)))" @click="local?prepare(selected):importSelected(selected)">
        {{local?'调整分类':'导入商品'}}（{{selected.length}}）
      </t-button>
      <t-button v-if="local" @click="emit('go','catalog')">{{preview?'查看供应商':'从供应商添加'}}</t-button>
      <t-button theme="default" variant="outline" v-else @click="emit('go','offers')">本地商品 <Glyph n="ChevronRight"/></t-button>
    </template>
    <template #action="{row}">
      <t-button v-if="local" :disabled="pending" @click="emit('edit','offer',row)">
        <template #icon><Glyph n="Edit"/></template>编辑与定价
      </t-button>
      <t-button v-else-if="!local&&imported.has(row.pid)" theme="default" variant="outline" @click="emit('go','offers',row.pid)">
        查看商品 <Glyph n="ChevronRight"/>
      </t-button>
      <t-button v-else-if="!local&&!preview" :disabled="pending||source.paused||(shelfOnly&&!row.trial)" @click="importSelected([row.pid])">
        <template #icon><Glyph n="Add"/></template>{{shelfOnly&&!row.trial?'不支持试用':'导入商品'}}
      </t-button>
      <span class="quiet" v-else>只读</span>
    </template>
  </ProductCards>
  <t-dialog v-if="details" visible header="供应商接口详情" width="min(440px,94vw)" placement="center" :footer="false" @close="details=false">
    <dl class="vendorInfo">
      <dt>供应商名称</dt><dd>{{source.name}}</dd>
      <dt>接口类型</dt><dd>{{source.platform}}</dd>
      <dt>对接环境</dt><dd>{{preview?'免登录体验':source.internal?'内部联调':'正式接口'}}</dd>
      <dt>同步和导入</dt><dd :class="source.configured&&!source.paused?'vendorGood':'vendorIdle'">{{source.paused?'已暂停':source.configured?'可用':'待配置'}}</dd>
      <dt>已同步商品</dt><dd>{{source.total??0}} 项</dd>
      <dt>待复核商品</dt><dd>{{review}} 项</dd>
      <dt>接口凭据</dt><dd>{{preview?'体验模式不读取凭据':'由服务器管理'}}</dd>
    </dl>
    <p class="quiet">{{current==='rainyun'?'云服务器、游戏云、裸金属及对象存储按所选配置询价。试用及售后期自动开通以本页独立开关为准。':'可测试商户余额与购物车状态。新商品导入后，需在商品与定价中确认上架。'}}</p>
  </t-dialog>
  <t-dialog v-if="dialog && !warning" visible :header="dialog" placement="center" :footer="false" width="min(480px,94vw)" :close-on-overlay-click="false" :close-btn="!writing&&!checking" @close="!writing&&!checking&&(dialog='')">
    <div class="formBody ops-form">
      <template v-if="dialog==='供应商设置'">
        <label>供应商名称<t-input v-model="form.name" :maxlength="40"/></label>
        <label>运营备注<t-input v-model="form.note" :maxlength="120" placeholder="如负责人或适用的商品线"/></label>
        <label>我们在上游供应商的最大折扣比例 / 最低进货价比例 (%)
          <t-input v-model="rateInput" :disabled="checking||writing" placeholder="10–100，最多两位小数" @change="evaluation=null"/>
        </label>
        <p class="quiet">填写您在上游拿到的最低进货价折率（如 75% 表示七五折进货，优惠 25%；未享折扣填 100%）。系统将结合本站代理最低折扣底线自动识别是否存在亏本定价。</p>
        <span v-if="!validRate" class="vendorRisk">请输入 10 至 100 的比例，最多两位小数。</span>
        <div><t-button variant="outline" :loading="checking" :disabled="!validRate||writing" @click="checkRisk">检测亏本风险</t-button></div>
        <div v-if="evaluation" role="status" :class="evaluation.hasLossRisk?'vendorRisk':'vendorGood'">
          代理最低折扣 {{payRate(evaluation.agentMinPayBps)}} · {{evaluation.summary}}
          <template v-if="evaluation.hasLossRisk">。保存时需核对明细并手动确认。</template>
        </div>
        <p v-if="error" role="alert" class="vendorRisk">{{error}}</p>
        <label><t-switch v-model="form.paused"/> 暂停同步及导入</label>
        <p class="quiet">暂停同步不影响已上架商品。接口凭据仅保存在服务端。</p>
      </template>
      <p v-else-if="dialog==='同步目录'">从{{source.name}}更新已导入商品的规格、价格和库存，停售商品将停止展示。此操作不会采购。</p>
      <template v-else>
        <p>已选 {{form.items.length}} 项，其中 {{form.fresh}} 项将导入为草稿。已有商品仅调整分类和分组。</p>
        <label>商品分类<t-select v-model="form.category" @create="v=>form.category=v" filterable creatable clearable :options="names.map(value=>({value,label:value}))" placeholder="输入新分类或选择已有分类"/></label>
        <label>商品分组<t-select v-model="form.group" @create="v=>form.group=v" filterable creatable clearable :options="groups.map(value=>({value,label:value}))" placeholder="如香港一区、香港二区"/></label>
        <p class="quiet">输入新名称后按回车创建。留空时沿用原分类或供应商分组。</p>
      </template>
      <div class="ops-actions"><t-button variant="outline" theme="default" :disabled="writing||checking" @click="dialog=''">取消</t-button>
        <t-button :loading="writing" :disabled="checking||(dialog==='供应商设置'&&!validRate)" @click="run(dialog)">确认{{dialog==='供应商设置'?'保存':dialog==='同步目录'?'同步':'应用'}}</t-button></div>
    </div>
  </t-dialog>
  <LossWarning :visible="!!warning" :evaluation="warning" :loading="writing" @close="warning=null" @confirm="operation?saveSite($event):run('供应商设置',$event)"/>
</template>
<style scoped>
.siteForm{display:grid;gap:12px;max-height:70dvh;overflow:auto;overflow-wrap:anywhere;padding:2px}.siteForm label{display:grid;gap:5px;min-width:0}.vendorSheet>div{min-width:0}
.balanceAlerts{display:grid;gap:12px;grid-template-columns:minmax(0,1fr)}
.balanceRow{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:10px;color:var(--sub);overflow-wrap:anywhere;line-height:1.75}
.balanceRow b{color:var(--ink)}
.balanceRow+.balanceRow{border-top:1px solid var(--edge);padding-top:12px}
.vendorIdle{background:var(--soft);color:var(--sub);padding:2px 7px;border-radius:6px}
.vendorRisk.t-tag,.vendorGood.t-tag,.ops-form [role=status]{background:var(--surface);border:1px solid var(--edge)}
.ops-form [role=status]{padding:10px 12px;border-radius:8px}
.vendorRisk{color:#d54941}
.vendorGood{color:var(--mint-solid)}
:root[theme-mode="dark"] .vendorRisk{color:#f87171}
:root[theme-mode="dark"] .vendorGood{color:var(--mint-link)}

.vendorActions{display:flex;align-items:center;gap:12px;margin-left:auto;white-space:nowrap}
@media(max-width:680px){
  .vendorHead{gap:6px;flex-wrap:nowrap}
  .vendorHead h2{font-size:15px;white-space:nowrap}
  .vendorActions{gap:6px;font-size:12px}
  .vendorActions .t-button{font-size:13px;padding:0 9px}
}
.vendorGrid {display:grid;grid-template-columns:repeat(auto-fit,minmax(min(250px,100%),1fr));gap:12px;margin:12px 0 16px}
.vendorGrid button {display:block;border-radius:10px;border:1px solid var(--stroke);padding:13px 15px;text-align:left;background:var(--surface);min-width:0}
.vendorGrid button[aria-pressed=true]{border-color:var(--accent);box-shadow:inset 0 0 0 .45px var(--accent),0 2px 6px #161c2713;background:color-mix(in srgb,var(--accent) 3%,var(--surface))}
.vendorGrid span {display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.vendorGrid b{font-size:15px;overflow-wrap:anywhere}
.vendorGrid svg{font-size:19px}
.vendorGrid small{margin-left:auto;font-size:12px}
.vendorGrid span+span,.vendorSheet p{color:var(--sub);margin-top:7px;line-height:1.55;font-size:12px;overflow-wrap:anywhere}
.vendorSheet{display:grid;grid-template-columns:minmax(0,1fr);gap:14px;padding-top:16px;border-top:1px solid var(--edge)}
.vendorTitle{display:flex;align-items:center;flex-wrap:wrap;gap:8px}
.vendorTitle b{margin-right:2px;font-size:15px;font-weight:600}
.vendorFacts{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:14px 20px;margin:0;padding:14px 16px;border-radius:12px;background:var(--soft);font-variant-numeric:tabular-nums}
.vendorFacts dt{color:var(--sub);font-size:12px}
.vendorFacts dd{margin:3px 0 0;font-weight:500;overflow-wrap:anywhere}
.vendorNotes{display:grid;gap:4px}
.vendorSheet .vendorNotes p{margin:0;font-size:13px}
.vendorSheet .vendorRisk{color:#d54941}
:root[theme-mode="dark"] .vendorSheet .vendorRisk{color:#f87171}
.vendorButtons{display:flex;flex-wrap:wrap;justify-content:flex-end;gap:10px}
.vendorInfo{display:grid;grid-template-columns:auto minmax(0,1fr);gap:10px 12px;color:var(--sub);margin:0 0 15px}
.vendorInfo dd:not([class]){color:var(--ink)}
.vendorInfo dd{text-align:right;overflow-wrap:anywhere;margin:0}
@media(max-width:680px){.vendorGrid{grid-template-columns:1fr;gap:8px}.vendorGrid button{padding:10px 12px}.vendorFacts{grid-template-columns:repeat(2,minmax(0,1fr));gap:12px;padding:12px 14px}.vendorButtons{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px}.vendorButtons>.t-button{width:100%;height:38px;margin:0}.vendorButtons>:last-child:nth-child(odd){grid-column:1/-1}}
</style>
