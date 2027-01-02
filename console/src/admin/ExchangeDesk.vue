<script setup>
import {OperatorFields,useVerification} from './StaffDesk.vue'
const verification=useVerification()
import {computed,ref,watch,onMounted} from 'vue'
import {onPageRefresh} from '../pageRefresh'
import {api} from '../api'
import {money,time,day} from '../model'
import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import Pager from '../Pager.vue'
import {useView} from '../viewMode'
import RegionFlag from '../RegionFlag.vue'
import SpecArt from '../SpecArt.vue'
import '../exchange.css'

const props=defineProps({preview:Boolean})
const base='/admin/exchange'
const view=useView()
const tab=ref(0),state=ref('review'),mode=ref(''),q=ref(''),keyword=ref('')
const page=ref(1),size=ref(10),data=ref({}),rules=ref(null)
const busy=ref(false),loading=ref(false),notice=ref(''),error=ref('')
const labels={review:'待审核',listed:'在售中',sold:'已成交',withdrawn:'已撤回',rejected:'已驳回',expired:'已过期'}
const modes=[{id:'',label:'全部类型'},{id:'public',label:'公开挂牌'},{id:'push',label:'定向 Push'}]
const states=computed(()=>Object.entries(tab.value?{'':'全部状态',...labels}:{review:labels.review,listed:labels.listed}).map(([id,label])=>({id,label})))
const metrics={reviewCount:'待审核',listedCount:'当前在售',soldCount:'已成交笔数',totalVolumeFen:'累计成交额',totalFeeFen:'累计手续费',staleLockCount:'异常锁定'}
const switches={enabled:'市场总开关',requireReview:'公开挂牌需要人工审核（含定向 Push 和改价）',pushEnabled:'开启定向 Push',allowFreePush:'允许 0 元免费 Push'}
const fields={feeBps:'手续费率（%，0–30）',minFeeFen:'最低手续费（元）',minAskFen:'最低挂牌价（元）',maxAskFen:'最高挂牌价（元）',listingHours:'挂牌有效期（6–720 小时）',minRemainHours:'最低剩余租期（0–87600 小时）'}
const events={created:'发布',approve:'审核通过',reject:'驳回或下架',withdraw:'撤回',expire:'到期',push_declined:'接收方拒绝',reprice:'改价',sold:'成交'}
const yen=n=>'¥'+money(n)
const days=x=>(Math.max(0,x.expires-Date.now())/day).toFixed(1)
function specs(x){
 const s=x.specs
 return [s.cpu&&s.cpu+' 核',s.memoryGb&&s.memoryGb+' GB 内存',s.diskGb&&s.diskGb+' GB 硬盘',s.bandwidthMbps&&s.bandwidthMbps+' Mbps',s.trafficGb&&s.trafficGb+' GB 流量',s.image].filter(Boolean).join(' · ')||'暂无配置'
}
function setRules(v){
 rules.value={...v,feeBps:String(v.feeBps/100),minFeeFen:String(v.minFeeFen/100),minAskFen:String(v.minAskFen/100),maxAskFen:String(v.maxAskFen/100),listingHours:String(v.listingHours),minRemainHours:String(v.minRemainHours)}
}
let seq=0
async function refresh(){
 if(props.preview)return
 const token=++seq
 loading.value=true;error.value=''
 try{
  if(tab.value===2){
   const v=await api(base+'/settings')
   if(token===seq)setRules(v)
  }else{
   const v=await api(base+'/query',{state:state.value,mode:mode.value,q:keyword.value,page:page.value,size:size.value})
   if(token===seq)data.value=v
  }
 }catch(e){if(token===seq)error.value=e.message}
 finally{if(token===seq)loading.value=false}
}
function search(){page.value=1;keyword.value=q.value.trim();notice.value='';refresh()}
watch(tab,()=>{state.value=tab.value?'':'review';q.value=mode.value='';rules.value=null;search()})
onMounted(refresh)
const shared=onPageRefresh(()=>tab.value!==2&&refresh())
async function save(){
 if(busy.value||loading.value||props.preview)return
 const v={...rules.value}
 notice.value=error.value=''
 for(const k of Object.keys(fields)){
  const decimal=k==='feeBps'||k.endsWith('Fen')
  if(!(decimal?/^\d+(\.\d{1,2})?$/:/^\d+$/).test(v[k])){error.value='请检查'+fields[k];return}
  v[k]=Math.round(Number(v[k])*(decimal?100:1))
 }
 if(v.minAskFen<1||v.maxAskFen>100000000||v.minAskFen>v.maxAskFen){error.value='挂牌价需在 0.01 至 100 万元之间，最低价不能高于最高价';return}
 if(v.feeBps>3000||v.minFeeFen>100000000||v.listingHours<6||v.listingHours>720||v.minRemainHours>87600){error.value='数值超出规则范围，最低手续费上限为 100 万元';return}
 busy.value=true
 try{
  const saved=await api(base+'/settings',v)
  if(tab.value===2)setRules(saved)
  notice.value='规则已保存'
 }catch(e){error.value=e.message}
 finally{busy.value=false}
}
const modal=ref(''),item=ref({}),reason=ref(''),checked=ref(false),failure=ref('')
const title=computed(()=>modal.value==='detail'?'交易详情':modal.value==='approve'?'审核上架':item.value.state==='listed'?'强制下架':'驳回挂牌')
const ready=computed(()=>!busy.value&&!props.preview&&checked.value&&verification.state.password&&(modal.value==='approve'||modal.value==='reject'&&reason.value.trim()))
async function open(action,x){
 if(props.preview||busy.value)return
 checked.value=false;verification.reset();reason.value=failure.value=notice.value=''
 item.value=x;modal.value=action
 if(action==='detail'){
  try{
   const v=await api('/exchange/'+encodeURIComponent(x.id))
   if(modal.value==='detail'&&item.value.id===x.id)item.value=v
  }catch(e){if(item.value.id===x.id)failure.value=e.message}
 }
}
function close(){if(!busy.value){modal.value='';verification.reset()}}
async function confirm(){
 if(!ready.value)return
 busy.value=true;failure.value=''
 try{
  const target=item.value,body={confirmed:true,...verification.payload(),reason:reason.value.trim()}
  if(modal.value==='approve'){
   body.expectedAsk=target.ask
   if(target.updated!=null)body.expectedUpdated=target.updated
  }
  await api(base+'/'+encodeURIComponent(target.id)+'/'+modal.value,body)
  modal.value='';notice.value='操作成功'
  await refresh()
 }catch(e){
  if(e.status===409&&modal.value==='approve'){
   modal.value='';data.value={}
   await refresh()
   error.value=error.value?'挂牌信息已变动，列表刷新失败，请手动刷新重试':'挂牌信息在审核期间已变动，已自动刷新列表，请重新核对'
  }else verification.failed(e)
 }
 finally{if(!modal.value)verification.reset();busy.value=false}
}
</script>
<template>
<article class="ex panel">
 <header v-if="!shared" class="ex-bar"><h2>交易市场管理</h2><t-button v-if="!preview&&tab!==2" theme="default" variant="outline" :loading="loading" @click="refresh"><template #icon><Glyph n="Refresh"/></template>刷新</t-button></header>
 <p v-if="preview" class="ex-empty">体验模式不展示真实交易或开放审核。</p>
 <template v-else>
  <div class="ex-kpi ex-admin"><div v-for="(label,k) in metrics" :key="k">{{label}}<strong :class="{'ex-warn':k==='staleLockCount'&&data.stats?.[k]}">{{data.stats?(k.endsWith('Fen')?yen(data.stats[k]):data.stats[k]):'—'}}</strong></div></div>
  <SectionTabs v-model="tab" :items="['待审核与在售','全部记录与成交','市场规则设置']"/>
  <p v-if="error||notice" role="status" :class="error?'ex-warn':'ex-good'">{{error||notice}}</p>
  <template v-if="tab!==2">
   <form class="ex-filter" @submit.prevent="search">
    <t-input class="ex-search" v-model="q" clearable placeholder="挂牌号 / 实例 / 账号 / 订单号"/>
    <ChoiceMenu v-model="state" :choices="states" label="状态" @update:model-value="search" v-slot="{item:o}"><span>{{o.label}}</span></ChoiceMenu>
    <ChoiceMenu v-model="mode" :choices="modes" label="类型" @update:model-value="search" v-slot="{item:o}"><span>{{o.label}}</span></ChoiceMenu>
    <t-button type="submit" :loading="loading">查询</t-button>
    <ViewSwitch v-model="view"/>
   </form>
   <Pager v-model:page="page" v-model:size="size" :total="data.total||0" :sizes="[10,20,50]" :disabled="loading" @turn="refresh">
    <div v-if="data.items?.length" class="tableWrap" :data-view="view"><table class="rows">
     <thead><tr><th>实例与配置</th><th>挂牌号</th><th>卖家 / 接收方</th><th>售价</th><th>手续费 / 实收</th><th>租期</th><th>状态</th><th>操作</th></tr></thead>
     <tbody><tr v-for="x in data.items" :key="x.id">
      <td class="cellTitle">{{x.name}}<small><RegionFlag :zone="x.specs.zone" :region="x.region"/> {{x.region}} · {{specs(x)}}</small></td>
      <td data-label="挂牌号"><div>{{x.id}}<small>{{x.mode==='push'?'定向 Push':'公开挂牌'}} · {{x.instanceId}}</small></div></td>
      <td data-label="卖家 / 接收方"><div>{{x.sellerLabel}}<small>{{x.buyerLabel||x.targetLabel||'暂无买家'}}</small></div></td>
      <td data-label="售价"><b>{{yen(x.ask)}}</b></td>
      <td data-label="手续费 / 实收">{{yen(x.feeFen)}} / {{yen(x.sellerNetFen)}}</td>
      <td data-label="租期"><div>剩余 {{days(x)}} 天<small>锁定截止 {{time(x.deadline)}}</small></div></td>
      <td class="cellState"><span class="mark" :class="{good:['listed','sold'].includes(x.state),bad:x.state==='rejected'}" :title="x.rejectReason">{{labels[x.state]}}</span></td>
      <td class="cellActs">
       <button class="link" @click="open('detail',x)">查看详情</button>
       <button v-if="x.state==='review'" class="link" @click="open('approve',x)">审核通过</button>
       <button v-if="['review','listed'].includes(x.state)" class="link danger" @click="open('reject',x)">{{x.state==='listed'?'强制下架':'驳回'}}</button>
      </td>
     </tr></tbody></table></div>
    <div v-else class="ex-empty"><SpecArt/><p>{{loading?'正在读取…':'暂无符合条件的挂牌'}}</p></div>
   </Pager>
  </template>
  <form v-else-if="rules" class="ex-rules" @submit.prevent="save">
   <div class="ex-bar" v-for="(label,k) in switches" :key="k"><b>{{label}}</b><t-switch v-model="rules[k]" :aria-label="label" :disabled="busy||k==='allowFreePush'&&!rules.pushEnabled"/></div>
   <div class="ex-fields"><label v-for="(label,k) in fields" :key="k">{{label}}<t-input v-model="rules[k]" :disabled="busy" inputmode="decimal"/></label></div>
   <b>允许交易的供应商</b>
   <div class="ex-actions"><label v-for="id in ['ownedMofang','mofang','rainyun']" :key="id"><input type="checkbox" v-model="rules.allowedProviders" :value="id" :disabled="busy"/> {{id}}</label></div>
   <p class="ex-box">开放 mofang 或 rainyun 前，请核实上游允许转让、原账号权限可撤销且凭据可重置。站内过户不会额外延长上游租期。</p>
   <div><t-button type="submit" :loading="busy" :disabled="loading">保存规则</t-button></div>
  </form>
  <p v-else-if="loading">正在读取规则…</p>
  <t-button v-else @click="refresh">重新读取</t-button>
 </template>
</article>
<t-dialog v-if="modal" visible :header="title" :footer="false" placement="center" width="min(560px,94vw)" :close-on-overlay-click="false" @close="close">
 <form class="tradeForm ex-form" @submit.prevent="confirm">
  <div><b>{{item.name}} · {{yen(item.ask)}}</b><p>挂牌 {{item.id}} · 实例 {{item.instanceId}}</p>{{item.sellerLabel}} {{item.buyerLabel||item.targetLabel}}</div>
  <div class="ex-box">{{item.provider}} · {{item.region}} {{item.specs.zone}} {{item.specs.line}}<p>{{specs(item)}}</p>到期 {{time(item.expires)}} · 锁定截止 {{time(item.deadline)}}</div>
  <div>卖家备注　{{item.remark||'无'}}<p v-if="item.rejectReason" class="ex-warn">{{item.rejectReason}}</p></div>
  <template v-if="modal==='detail'">
   <b>交易事件</b>
   <ol class="ex-events"><li v-for="(e,i) in item.events" :key="i">{{time(e.created)}} · {{events[e.action]||e.action}} {{e.detail}}</li></ol>
   <p v-if="!item.events?.length">{{item.events?'暂无事件':'正在读取…'}}</p>
  </template>
  <template v-else>
   <label v-if="modal==='reject'">原因（将通过站内信通知卖家）<t-input v-model="reason" placeholder="请输入具体原因，不含敏感信息" :maxlength="240"/></label>
   <OperatorFields :verification="verification"/>
   <label><input v-model="checked" type="checkbox"/> {{modal==='approve'?'已核对实例归属、数据清理、旧凭据撤销及上游转让资格':'确认解除锁定并通知卖家'}}</label>
  </template>
  <p v-if="failure" class="ex-warn" role="alert">{{failure}}</p>
  <div class="ex-actions"><t-button variant="outline" theme="default" :disabled="busy" @click="close">关闭</t-button><t-button v-if="modal!=='detail'" :theme="modal==='reject'?'danger':'primary'" type="submit" :disabled="!ready" :loading="busy">{{title}}</t-button></div>
 </form>
</t-dialog>
</template>
