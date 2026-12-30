<script setup>
import {computed,ref,watch,onMounted,onUnmounted} from 'vue'
import {api,uuid} from './api'
import {money,time,date,day} from './model'
import SectionTabs from './SectionTabs.vue'
import ChoiceMenu from './ChoiceMenu.vue'
import Pager from './Pager.vue'
import RegionFlag from './RegionFlag.vue'
import SpecArt from './SpecArt.vue'
import ExchangeDesk from './admin/ExchangeDesk.vue'
import './exchange.css'

const props=defineProps({cloud:Object,staff:Boolean,preview:Boolean})
const c=props.cloud
const guest=computed(()=>props.preview||c?.sandbox||!c?.db||c.db.visitor)
const tab=ref(({mine:1,push:2,history:3})[c?.param]||0)
const states={review:'待审核',listed:'在售中',sold:'已成交',withdrawn:'已撤回',rejected:'已驳回',expired:'已过期'}
const actions={created:'发布',approve:'审核通过',reject:'驳回',reprice:'改价',sold:'成交',push_declined:'拒绝接收',withdraw:'撤回',expire:'到期'}
const options=(map)=>Object.entries(map).map(([id,label])=>({id,label}))
const sorts=options({new:'最新上架',price_asc:'价格从低到高',price_desc:'价格从高到低',daily_asc:'日均性价比最高',expiry_desc:'剩余租期最长'})
const defaults={q:'',region:'',provider:'',min:'',max:'',renewableOnly:false,sort:'new'}
const filters=ref({...defaults}),cards=ref(false),page=ref(1),size=ref(10)
const filterOpen=ref(false)
const filterCount=computed(()=>['region','provider','min','max','renewableOnly'].filter(k=>filters.value[k]!==defaults[k]).length)
function resetFilters(){
 filters.value={...defaults,q:filters.value.q,sort:filters.value.sort}
}
const market=ref({}),privateRows=ref([]),instances=ref([]),eligibleOpen=ref(false)
const settings=computed(()=>market.value.settings||{}),summary=computed(()=>market.value.summary||{})
const facets=(k,label)=>[{id:'',label},...(market.value[k]||[]).map(id=>({id,label:id}))]
const mine=computed(()=>privateRows.value.filter(x=>x.mine))
const history=computed(()=>privateRows.value.filter(x=>x.state==='sold'&&(x.mine||x.orderId)))
const incoming=ref(0)
const personal=computed(()=>[[],mine.value,privateRows.value.filter(x=>x.mode==='push'&&(incoming.value?x.mine:x.isTarget)),history.value][tab.value])
const total=computed(()=>tab.value?personal.value.length:market.value.total||0)
const rows=computed(()=>tab.value?personal.value.slice((page.value-1)*size.value,page.value*size.value):(market.value.items||[]).filter(x=>x.mode==='public'&&x.state==='listed'&&live(x)))
const loading=ref(false),busy=ref(false),error=ref(''),notice=ref(''),now=ref(Date.now())
const active=x=>['review','listed'].includes(x.state)
const live=x=>x.deadline>now.value&&x.expires>now.value
const days=x=>(Math.max(0,x.expires-now.value)/day).toFixed(1)
function countdown(x){
 const minutes=Math.ceil((x.deadline-now.value)/60000)
 return minutes>0?'锁定剩余 '+Math.floor(minutes/60)+' 时 '+minutes%60+' 分':'锁定已到期'
}
function chips(x){
 const s=x.specs||{}
 return [['CPU',s.cpu,' 核'],['内存',s.memoryGb,' GB'],['硬盘',s.diskGb,' GB'],['带宽',s.bandwidthMbps,' Mbps'],['流量',s.trafficGb,' GB'],['镜像',x.image,'']].map(([k,v,u])=>[k,v?v+u:'—'])
}
const yen=n=>n==null?'—':'¥'+money(n)
const fen=v=>/^\d+(\.\d{1,2})?$/.test(v)?Math.round(Number(v)*100):null
const detailPath=x=>'/exchange/'+encodeURIComponent(x.id)
let seq=0,timer,tick
async function refresh(){
 if(props.staff||guest.value)return
 const token=++seq,f=filters.value
 loading.value=true;error.value=''
 try{
  const args=tab.value?{size:1}:{page:page.value,size:size.value,q:f.q,region:f.region,provider:f.provider,sort:f.sort,renewableOnly:f.renewableOnly}
  if(!tab.value){
   if(f.min!=='')args.minAskFen=fen(f.min)
   if(f.max!=='')args.maxAskFen=fen(f.max)
   if(args.minAskFen===null||args.maxAskFen===null||args.minAskFen>args.maxAskFen)throw Error('请检查价格范围，金额最多两位小数')
  }
  const [data,all]=await Promise.all([api('/exchange/market',args),tab.value?api('/exchange'):[]])
  if(token!==seq)return
  market.value=data
  privateRows.value=all
  if(tab.value===1&&eligibleOpen.value)await loadInstances()
 }catch(e){if(token===seq)error.value=e.message}
 finally{if(token===seq)loading.value=false}
}
watch(filters,()=>{page.value=1;clearTimeout(timer);if(!tab.value)timer=setTimeout(refresh,280)},{deep:true})
watch([tab,incoming],()=>{clearTimeout(timer);page.value=1;privateRows.value=[];refresh()})
const checking=ref(false),eligibilityError=ref('')
async function loadInstances(){
 if(guest.value||checking.value)return
 checking.value=true;eligibilityError.value='';instances.value=[]
 try{instances.value=await api('/exchange/eligible')}
 catch(e){eligibilityError.value=e.message}
 finally{checking.value=false}
}
const choices=computed(()=>instances.value.filter(x=>x.eligible).map(x=>({id:x.instanceId,label:[x.name,x.instanceId,...chips(x).slice(0,2).map(([k,v])=>k+v),days(x)+' 天','估值 '+yen(x.estimatedValueFen)].join(' · ')})))
const modal=ref(''),item=ref({}),mode=ref(0),rid=ref(''),target=ref(''),price=ref(''),remark=ref(''),checked=ref(false),failure=ref('')
const titles={sell:'发布挂牌',reprice:'修改价格',detail:'交易详情',buy:'购买确认',accept:'接收定向 Push',decline:'拒绝接收',withdraw:'撤回挂牌'}
const editing=computed(()=>['sell','reprice'].includes(modal.value))
const paying=computed(()=>['buy','accept'].includes(modal.value))
const ask=computed(()=>fen(price.value))
const free=computed(()=>mode.value===1&&settings.value.allowFreePush)
const valid=computed(()=>ask.value!==null&&ask.value<=(settings.value.maxAskFen||100000000)&&(ask.value>=(settings.value.minAskFen||1)||free.value&&ask.value===0))
const fee=computed(()=>!ask.value?0:Math.min(ask.value-1,Math.max(settings.value.minFeeFen,Math.round(ask.value*settings.value.feeBps/10000))))
const canBuy=x=>settings.value.enabled&&!x.mine&&x.state==='listed'&&live(x)&&(x.mode==='public'||x.isTarget&&settings.value.pushEnabled)
const ready=computed(()=>checked.value&&!busy.value&&!guest.value&&(
 editing.value?!loading.value&&!error.value&&settings.value.enabled&&valid.value&&(!mode.value||settings.value.pushEnabled)&&(modal.value==='reprice'||choices.value.some(o=>o.id===rid.value)&&(!mode.value||!!target.value.trim())):
 paying.value?canBuy(item.value)&&c.db.balance>=item.value.ask:true))
watch([mode,price,remark,rid,target,fee],()=>{checked.value=false;key=uuid()})
let key,detailSeq=0
function open(action,x={}){
 if(guest.value||busy.value)return
 const token=++detailSeq
 key=uuid();checked.value=false;failure.value=notice.value=target.value=''
 item.value=x;mode.value=Number(x.mode==='push');price.value=x.ask==null?'':(x.ask/100).toFixed(2)
 remark.value=x.remark||'';rid.value=x.instanceId||'';modal.value=action
 if(action==='sell')loadInstances()
 if(action==='detail'||(['buy','accept'].includes(action)&&x.isTarget)){
  api(detailPath(x)).then(data=>{
   if(token!==detailSeq||busy.value)return
   if(data.ask!==x.ask||data.state!==x.state){
    checked.value=false;failure.value='交易信息已变化，请重新核对'
   }
   item.value=data
  }).catch(e=>{if(token===detailSeq)failure.value=e.message})
 }
}
function close(){if(!busy.value){detailSeq++;modal.value=''}}
async function submit(){
 if(!ready.value||!modal.value||modal.value==='detail')return
 const action=modal.value,x=item.value
 const body={confirmed:true}
 if(editing.value)Object.assign(body,{ask:ask.value,expectedFeeFen:fee.value,remark:remark.value.trim()})
 if(action==='sell')Object.assign(body,{instanceId:rid.value,mode:mode.value?'push':'public',...(mode.value?{targetAccount:target.value.trim()}:{})})
 if(paying.value)body.ask=x.ask
 busy.value=true;failure.value=''
 try{
  const path=action==='sell'?'/exchange':detailPath(x)+'/'+({accept:'push/accept',decline:'push/decline'}[action]||action)
  const result=await api(path,body,'POST',key)
  detailSeq++;modal.value=''
  notice.value=result.state==='review'?'已提交审核':'操作成功'
  const switched=action==='sell'&&(tab.value!==(mode.value?2:1)||mode.value&&!incoming.value)
  if(action==='sell'){page.value=1;tab.value=mode.value?2:1;if(mode.value)incoming.value=1}
  await c.refresh(false)
  if(result.orderId){c.go('order/'+result.orderId);return}
  if(!switched)await refresh()
 }catch(e){
  if(editing.value&&e.status===409){
   key=uuid();checked.value=false
   await refresh()
   checked.value=false
   failure.value=error.value?'市场规则刷新失败，请关闭弹窗并刷新重试':e.message+'。已刷新市场规则，请重新核对手续费和预计到账。'
  }else if(modal.value){failure.value=e.message;if(e.status)key=uuid()}
  else error.value='操作已成功，请刷新页面同步数据'
 }finally{busy.value=false}
}
onMounted(async()=>{
 if(props.staff||guest.value)return
 tick=setInterval(()=>now.value=Date.now(),15000)
 await refresh()
 if(c.param==='sell'&&settings.value.enabled)open('sell',{instanceId:c.tab})
})
onUnmounted(()=>{seq++;detailSeq++;clearTimeout(timer);clearInterval(tick)})
</script>
<template>
<ExchangeDesk v-if="staff" :preview="preview||!!c?.sandbox||!!c?.db?.visitor"/>
<article v-else class="ex panel">
 <header class="ex-bar">
  <div><h1>交易市场</h1><p>站内余额担保交易，成交后自动过户</p></div>
  <div v-if="!guest" class="ex-actions ex-primary">
   <t-button v-if="settings.pushEnabled" theme="default" variant="outline" :disabled="!settings.enabled" @click="open('sell',{mode:'push'})">发起定向 Push</t-button>
   <t-button :disabled="!settings.enabled" @click="open('sell')">发布挂牌</t-button>
   <t-button theme="default" variant="outline" aria-label="刷新" :loading="loading" @click="refresh"><Glyph n="Refresh"/></t-button>
  </div>
 </header>
 <div v-if="guest" class="ex-empty"><SpecArt/><p>登录后可查看在售实例、发布挂牌和处理过户。</p><t-button v-if="!preview&&c&&!c.sandbox" @click="c.go('login')">登录查看交易市场</t-button></div>
 <template v-else>
 <div class="ex-kpi">
  <div>当前在售<strong>{{summary.listedCount??'—'}} <small>台</small></strong></div>
  <div>今日成交<strong>{{summary.todaySoldCount??'—'}} <small>笔</small></strong></div>
  <div>最低入手价<strong>{{yen(summary.lowestAskFen)}}</strong><small v-if="summary.lowestDailyFen!=null">日均 {{yen(summary.lowestDailyFen)}} 起</small></div>
  <div>平台手续费<strong>{{settings.feeBps==null?'—':settings.feeBps||settings.minFeeFen?settings.feeBps/100+'%':'限时免手续费'}}</strong><small>{{settings.minFeeFen?'最低 '+yen(settings.minFeeFen)+' · ':''}}余额担保结算</small></div>
 </div>
 <SectionTabs v-model="tab" :class="{'ex-dot':summary.myPendingPushCount}" :items="['交易大厅','我的出售','定向 Push','我的成交']"/>
 <p v-if="settings.enabled===false" class="ex-warn">市场暂停交易，仍可查看历史记录或撤回挂牌。</p>
 <p v-if="error||notice" role="status" :class="error?'ex-warn':'ex-good'">{{error||notice}}</p>
 <div :key="tab" class="ex-content">
 <template v-if="!tab">
  <div class="ex-tools ex-toolbar">
   <t-input class="ex-search" v-model="filters.q" placeholder="搜索机型 / 地区 / 编号 / 备注" clearable/>
   <button class="ex-secondary" :aria-expanded="filterOpen" aria-controls="marketFilters" @click="filterOpen=!filterOpen">
    <svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M3 6h18M6 12h12M10 18h4"/></svg>
    筛选<span v-if="filterCount"> · {{filterCount}}</span>
   </button>
   <ChoiceMenu v-model="filters.sort" label="排序" :choices="sorts" v-slot="{item}"><span>{{item.label}}</span></ChoiceMenu>
   <div class="ex-switch ex-view"><button :aria-pressed="!cards" @click="cards=false">紧凑列表</button><button :aria-pressed="cards" @click="cards=true">卡片视图</button></div>
  </div>
  <Transition name="fold">
   <div v-show="filterOpen" id="marketFilters" class="foldPanel" :inert="!filterOpen"><div>
    <div class="ex-drawer">
     <div>地区<ChoiceMenu v-model="filters.region" label="地区" :choices="facets('regions','全部地区')" v-slot="{item}"><span>{{item.label}}</span></ChoiceMenu></div>
     <div v-if="market.providers?.length>1||filters.provider">供应商<ChoiceMenu v-model="filters.provider" label="供应商" :choices="facets('providers','全部供应商')" v-slot="{item}"><span>{{item.label}}</span></ChoiceMenu></div>
     <label>最低价<t-input v-model="filters.min" placeholder="¥ 最低价" inputmode="decimal"/></label>
     <label>最高价<t-input v-model="filters.max" placeholder="¥ 最高价" inputmode="decimal"/></label>
     <label class="ex-renew"><input type="checkbox" v-model="filters.renewableOnly">仅看可续费</label>
     <div class="ex-actions"><button class="ex-secondary" @click="resetFilters">重置筛选</button><button class="ex-secondary" @click="filterOpen=false">收起筛选</button></div>
    </div>
   </div></div>
  </Transition>
 </template>
 <template v-if="tab===1">
  <div class="ex-bar ex-selling">
   <div class="ex-stats"><span>在售中 {{mine.filter(x=>x.state==='listed').length}}</span><span>待审核 {{mine.filter(x=>x.state==='review').length}}</span><span>累计实收 {{yen(summary.myTotalEarnedFen)}}</span></div>
   <button class="ex-secondary" :aria-expanded="eligibleOpen" aria-controls="eligibility" @click="eligibleOpen=!eligibleOpen;if(eligibleOpen)loadInstances()">可售资格检测</button>
  </div>
  <Transition name="fold">
   <div v-show="eligibleOpen" id="eligibility" class="foldPanel" :inert="!eligibleOpen"><div>
   <div class="ex-elig">
   <p v-if="eligibilityError||!instances.length">{{eligibilityError||(checking?'正在检测…':'暂无实例')}}</p>
   <div v-for="r in instances" :key="r.instanceId" class="ex-bar">
    <div><b>{{r.name}}</b> · {{r.region}}<p>{{r.instanceId}}</p>剩余 {{days(r)}} 天 · 参考估值 {{yen(r.estimatedValueFen)}}</div>
    <div v-if="r.eligible" class="ex-actions"><t-button @click="open('sell',r)">去挂牌</t-button><t-button v-if="settings.pushEnabled" theme="default" variant="outline" @click="open('sell',{...r,mode:'push'})">定向 Push</t-button></div>
    <span v-else class="ex-warn">{{r.reason}}</span>
   </div>
   </div>
   </div></div>
  </Transition>
 </template>
 <div v-if="tab===2" class="ex-switch ex-push">
  <button :aria-pressed="!incoming" @click="incoming=0">收到的 Push <span v-if="summary.myPendingPushCount">· {{summary.myPendingPushCount}}</span></button>
  <button :aria-pressed="!!incoming" @click="incoming=1">发出的 Push</button>
 </div>
 <Pager v-model:page="page" v-model:size="size" :sizes="[10,20,50]" :total="total" :disabled="loading" compact @turn="refresh">
  <div class="shelf ex-shelf" :class="{'ex-cards':!tab&&cards}">
   <section v-for="x in rows" :key="x.id" class="ex-row">
    <div>
     <div class="ex-title"><b><RegionFlag :region="x.region" :zone="x.specs.zone"/>{{x.region}} {{x.name}}</b>
      <span class="tag" :data-state="x.state" v-if="tab||x.mine">{{tab?states[x.state]:'我的挂牌'}}</span>
      <span v-if="tab===3" class="tag">{{x.mine?'卖方':'买方'}}</span>
     </div>
     <p>{{x.provider}} {{x.specs.line}} <span v-if="x.renew" class="tag">可续费</span> · {{x.sellerLabel}} <template v-if="tab">· {{x.mode==='push'?'定向 Push':'公开市场'}} {{x.targetLabel}}</template></p>
     <div class="ex-chips"><span v-for="[k,v] in chips(x)" :key="k">{{k}} {{v}}</span></div>
     <small v-if="tab">{{x.id}}</small>
     <p class="ex-note" v-if="x.remark">{{x.remark}}</p>
     <p v-if="x.rejectReason" class="ex-warn">{{x.rejectReason}}</p>
    </div>
    <div>
     <b>剩余 {{days(x)}} 天</b><p>{{date(x.expires)}} 到期</p>
     <span :class="{'ex-good':x.renew}">{{x.renew?(x.rate?'续费 '+yen(x.rate)+'/30天':'可续费'):'不可站内续费'}}</span>
     <p v-if="tab&&active(x)">{{countdown(x)}}</p>
     <p v-if="x.state==='sold'">成交 {{time(x.soldAt??x.updated)}}</p>
    </div>
    <div>
     <strong class="ex-price">{{x.ask?'':'免费赠送 '}}{{yen(x.ask)}}</strong>
     <template v-if="!tab||tab===2&&!incoming&&active(x)">
      <p>日均 {{yen(x.dailyCostFen)}} · 折合30天 {{yen(x.monthlyEqFen)}}</p>
      <span v-if="x.renewDiffFen!=null" class="tag" :class="{'ex-premium':x.renewDiffFen>0}">{{x.renewDiffFen>0?'溢价':x.renewDiffFen<0?'低于续费':'与续费持平'}} {{x.renewDiffFen?yen(Math.abs(x.renewDiffFen)):''}} · 参考</span>
     </template>
     <template v-else><p>手续费 {{yen(x.feeFen)}}</p>卖家实收 {{yen(x.sellerNetFen)}}</template>
    </div>
    <div class="ex-actions">
     <t-button variant="text" theme="default" @click="open('detail',x)">{{tab===3&&x.mine?'成交详情':'查看详情'}}</t-button>
     <template v-if="x.mine&&active(x)">
      <t-button theme="default" variant="outline" @click="open('withdraw',x)">撤回</t-button>
      <t-button :disabled="!live(x)||!settings.enabled||x.mode==='push'&&!settings.pushEnabled" @click="open('reprice',x)">修改价格</t-button>
     </template>
     <t-button v-else-if="x.mine&&x.state!=='sold'" :disabled="!settings.enabled||x.mode==='push'&&!settings.pushEnabled" @click="open('sell',x)">重新发布</t-button>
     <template v-if="x.isTarget&&active(x)"><t-button theme="danger" variant="text" @click="open('decline',x)">拒绝</t-button></template>
     <t-button v-if="canBuy(x)" @click="open(x.isTarget?'accept':'buy',x)">{{x.isTarget?'确认接收并过户':'立即购买'}}</t-button>
     <a v-if="tab===3&&x.mine" href="#/finance" @click.prevent="c.go('finance')">资金流水</a>
     <template v-else-if="tab===3">
      <a :href="x.orderId?'#/order/'+x.orderId:'#/orders'" @click.prevent="c.go(x.orderId?'order/'+x.orderId:'finance')">查看订单</a>
      <a :href="x.instanceId?'#/rcs/'+x.instanceId:'#/instances'" @click.prevent="c.go(x.instanceId?'rcs/'+x.instanceId:'all')">管理实例</a>
     </template>
    </div>
   </section>
  </div>
  <div class="ex-empty" v-if="!rows.length&&!error"><SpecArt compact/><strong>{{loading?'正在读取…':['暂无符合条件的挂牌','还没有出售记录','暂无定向 Push','还没有成交记录'][tab]}}</strong>
   <p v-if="!loading">{{['试试其他关键词或放宽筛选条件。','发布挂牌后，可在这里跟踪出售进度。',incoming?'发出的过户邀请会显示在这里。':'收到过户邀请后，可在这里确认接收。','交易完成后，可在这里查看订单与结算明细。'][tab]}}</p>
  </div>
 </Pager>
 </div>
 </template>
</article>
<t-dialog v-if="modal&&!guest" visible :header="titles[modal]" :footer="false" placement="center" width="min(590px,94vw)" :close-on-overlay-click="false" @close="close">
 <form class="tradeForm ex-form" @submit.prevent="submit">
  <template v-if="editing">
   <template v-if="modal==='sell'">
    <SectionTabs v-if="settings.pushEnabled" v-model="mode" :items="['公开挂牌','定向 Push 过户']"/>
    <div>选择可转让实例
     <ChoiceMenu v-model="rid" label="可转让实例" :choices="choices" search="搜索名称或编号" :disabled="!choices.length" v-slot="{item:o}"><span>{{o.label}}</span></ChoiceMenu>
     <p v-if="checking">正在检测可售资格…</p>
     <p v-else-if="eligibilityError||!choices.some(o=>o.id===rid)" class="ex-warn">{{eligibilityError||instances.find(r=>r.instanceId===rid)?.reason||(!choices.length?'暂无可售实例，请在「我的出售」查看资格检测':'请选择要转让的实例')}}</p>
    </div>
    <p>剩余租期须超过 {{settings.minRemainHours}} 小时。提交后锁定操作及续费，最长 {{settings.listingHours}} 小时，到期自动解锁。</p>
    <label v-if="mode">接收账号<t-input v-model="target" placeholder="对方用户名 / 数字账号 / 邮箱" :maxlength="190"/></label>
   </template>
   <b v-else>{{item.name}} · 当前 {{yen(item.ask)}} {{item.targetLabel}}</b>
   <label>出售价格（元）{{free?' · 填 0 免费赠送':''}}<t-input v-model="price" placeholder="输入一口价" inputmode="decimal"/></label>
   <p v-if="price&&!valid" class="ex-warn">请填写有效金额，最多两位小数</p>
   <div v-if="valid" class="ex-box">买家支付 {{yen(ask)}} · 平台手续费 {{yen(fee)}} · <b>预计到账 {{yen(ask-fee)}}</b></div>
   <label>转让备注（选填）<t-input v-model="remark" :maxlength="200" placeholder="禁止填写 IP、密码等敏感信息"/></label>
   <p>公开挂牌的备注对市场可见。修改价格或备注后可能需要重新审核。</p>
  </template>
  <template v-else>
   <div><b><RegionFlag :zone="item.specs.zone" :region="item.region"/>{{item.region}} {{item.name}} · {{yen(item.ask)}}</b>
    <p>{{item.id}} · {{states[item.state]}} · {{item.sellerLabel}} {{item.targetLabel}}</p></div>
   <template v-if="paying||modal==='detail'">
    <div class="ex-grid"><div v-for="[k,v] in [...chips(item),['供应商',item.provider],['线路',item.specs.line||'—'],['可用区',item.specs.zone||'—']]" :key="k"><small>{{k}}</small>{{v}}</div></div>
    <div>到期 {{time(item.expires)}} · 剩余 {{days(item)}} 天<p v-if="active(item)">{{countdown(item)}}</p></div>
    <div class="ex-box">日均 {{yen(item.dailyCostFen)}} · 折合30天 {{yen(item.monthlyEqFen)}}
     <p>{{item.renew?'原续费参考 '+(item.rate?yen(item.rate)+'/30天':'暂无报价'):'不可站内续费'}} · 折算仅供参考，不承诺上游额外续期。</p>
     <b>买家实付 {{yen(item.ask)}}</b> · 手续费 {{yen(item.feeFen)}} · 卖家实收 {{yen(item.sellerNetFen)}}
    </div>
    <div>卖家备注　{{item.remark||'无'}}<p v-if="item.rejectReason" class="ex-warn">{{item.rejectReason}}</p></div>
    <ol v-if="item.events?.length" class="ex-events"><li v-for="(e,i) in item.events" :key="i">{{time(e.created)}} · {{actions[e.action]||e.action}} {{e.detail}}</li></ol>
    <template v-if="paying">
     <b :class="c.db.balance<item.ask?'ex-warn':'ex-good'">可用余额 {{yen(c.db.balance)}} {{c.db.balance<item.ask?' · 余额不足，请先充值':''}}</b>
     <p>仅移交剩余租期和控制权。请确认卖家已清理数据并撤销凭据，接收后立即重装系统或重置密码、密钥。</p>
    </template>
   </template>
   <p v-else>{{modal==='decline'?'拒绝后将通知卖家并解除实例锁定。':'撤回后将结束本次交易并解除实例锁定。'}}</p>
  </template>
  <label v-if="modal!=='detail'"><input v-model="checked" type="checkbox"/> {{editing?'确认售价无误，并已自行备份及清理实例数据与登录凭据':paying?'已核对到期时间、交接要求和实付金额，同意过户并从余额支付':'确认'+titles[modal]}}</label>
  <p v-if="failure" role="alert" class="ex-warn">{{failure}}</p>
  <div class="ex-actions">
   <t-button theme="default" variant="outline" :disabled="busy" @click="close">{{modal==='detail'?'关闭':'取消'}}</t-button>
   <template v-if="modal==='detail'"><t-button v-if="canBuy(item)" @click="modal=item.isTarget?'accept':'buy'">{{item.isTarget?'确认接收并过户':'立即购买'}}</t-button></template>
   <t-button v-else type="submit" :aria-label="modal==='buy'?'确认购买':undefined" :disabled="!ready" :loading="busy">{{paying?(item.ask?'确认余额支付 '+yen(item.ask):'确认接收并过户'):modal==='sell'?(mode?'确认发起 Push':'提交审核'):'确认'+titles[modal]}}</t-button>
  </div>
 </form>
</t-dialog>
</template>
