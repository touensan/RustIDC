<script setup>
import {siteName as defaultSiteName} from './brand.js'
import { StarFilledIcon } from 'tdesign-icons-vue-next'
import UserAvatar from './UserAvatar.vue'
import { computed, ref, watch, nextTick } from 'vue'
import { MessagePlugin } from 'tdesign-vue-next'
import { api, uuid } from './api'
import { time, units } from './admin/model'
import SectionTabs from './SectionTabs.vue'
import ChoiceMenu from './ChoiceMenu.vue'
import Pager from './Pager.vue'
import ViewSwitch from './ViewSwitch.vue'
import {useView} from './viewMode'
import './promotion.css'

const props = defineProps({ avatar:[Object,Number,String], user:[Object,String], platformTemplate:Object })
const emit = defineEmits(['refresh'])
const platform = computed(()=>!!props.platformTemplate)
const tabs = ['推广信息','优惠券','发送站内信','收益明细','客户消费','我的客户']
const view=useView()
const heads=computed(()=>tab.value===3?['类型','时间','说明 / 来源订单','计入采购量','收益金额','状态']:tab.value===4?['客户','时间','订单号','消费金额','采购量','来源渠道','产生收益','状态']:['客户名称 / 账号','注册时间','来源渠道','有效状态','累计消费','快捷操作'])
const tab=ref(platform.value?1:0), data=ref(), ranks=ref([]), expanded=ref(false)
const tpl=computed(()=>props.platformTemplate || data.value?.template)
const defaultTips=[
  '客户通过专属链接或邀请码注册后，自动归入您的名下。',
  '可用 s 参数区分推广渠道。',
  '合作伙伴发券时，优惠后的实付金额不得低于采购价。',
  '本人采购与名下客户消费均计入会员采购量。',
  '订单退款后，相应佣金将从收益中扣回。',
  '已结算收益可转入余额续费、购机，也可申请提现。',
]
const tips=computed(()=>{
  const list=Array.isArray(tpl.value.tips) ? tpl.value.tips.filter(t=>t?.trim()) : []
  return list.length ? list : defaultTips
})
const profile=computed(()=>data.value?.profile), metrics=computed(()=>data.value.metrics)
const quarter=computed(()=>data.value.quarter), cert=computed(()=>profile.value?.cert)
const active=computed(()=>profile.value?.status==='active')
const agent=computed(()=>active.value && profile.value.tierCode!=='promoter')
const tiers=computed(()=>tpl.value.tiers.filter(t=>t.code!=='promoter'))
const tier=code=>tpl.value.tiers.find(t=>t.code===code)?.name || code
const money=n=>Number.isSafeInteger(n)?'¥'+(n/100).toLocaleString('zh-CN',{minimumFractionDigits:2,maximumFractionDigits:2}):'—'
const pct=n=>n/100+'%'
const options=obj=>Object.entries(obj).map(([id,label])=>({id,label}))
const status={pending:'待审核',settled:'已结算',approved:'已通过',rejected:'已驳回',paid:'已打款',done:'已完成',working:'处理中',cancelled:'已取消',refunded:'已退款'}
const kinds={all:'全部收益',primary:'一级提成',spread:'合作伙伴差价',secondary:'二级提成',register:'邀请奖励',consume:'有效消费奖励',self_volume:'自行采购',clawback:'退款佣金冲正',payout:'提现与转余额'}
const cards=[['本月收益(元)','monthEarningsFen','ChartLine'],['总收益(元)','totalEarningsFen','Wallet'],['今日采购','todayVolumeFen','Cart'],['本月采购','monthVolumeFen','CartAdd'],['本月新客户','monthNewClients','UserCircle'],['总客户数','totalClients','Share']]
const custom=ref(''), logo=ref(''), modal=ref(''), busy=ref(false), failure=ref(''), loading=ref(false)
const contact=ref(''), note=ref(''), channel=ref('wallet'), amount=ref(''), method=ref(''), account=ref('')
const page=ref(1), size=ref(10), result=ref({}), filter=ref('all'), search=ref(''), query=ref('')
const clients=ref([]), target=ref(''), broadcast=ref(false), title=ref(''), body=ref('')
const choices=computed(()=>clients.value.filter(c=>c.valid).map(c=>({id:c.uid,label:c.username+' · '+c.uid})))
const clientName=id=>clients.value.find(c=>c.uid===id)?.username || id
const couponPath=computed(()=>__STAFF__&&platform.value?'/admin/promotion/coupons':'/promotion/coupons')
const payout=computed(()=>tab.value===3 && filter.value==='payout')
const rows=computed(()=>payout.value?result.value.payouts||[]:result.value.items||[])
const total=computed(()=>Number((payout.value?result.value.payoutTotal:result.value.total) || 0))
const endpoint='/promotion/'
let epoch=0, sequence=0, directory, payoutKey, ledger
const refreshing=ref(false)
async function refreshPromotion(){
  const token=epoch
  refreshing.value=true
  try{
    await overview(false,true)
    if(token!==epoch)return
    directory=null; ledger=null
    await load()
  }catch(e){if(token===epoch)MessagePlugin.error(e.message)}
  finally{if(token===epoch)refreshing.value=false}
}
async function overview(reset=false,refreshRanks=reset){
  const token=epoch
  const info=await api('/promotion')
  if(token!==epoch)return
  data.value=info
  if(reset){ custom.value=info.profile.customCode||''; logo.value=info.profile.customLogo||'' }
  if(refreshRanks && info.template.leaderboardEnabled){
    const board=await api(endpoint+'leaderboard')
    if(token===epoch)ranks.value=board.items.slice(0, 20)
  }
}
async function directoryRows(token){
  const list=[]
  for(let n=1;token===epoch;n++){
    const batch=await api(endpoint+'clients',{page:n,pageSize:100})
    list.push(...batch.items)
    if(!batch.items.length || list.length>=batch.total)break
  }
  if(token===epoch)clients.value=list
}
// Older order responses omit the settled totals. Sum each job and first-purchase bonus once.
async function orderLedger(token){
  const sums=new Map(), seen=new Set()
  for(let n=1;token===epoch;n++){
    const batch=await api(endpoint+'earnings',{type:'all',page:n,pageSize:100})
    for(const entry of batch.items){
      if(!entry.orderId || entry.status!=='settled' || entry.levelNo!==1 || seen.has(entry.id))continue
      seen.add(entry.id)
      const sum=sums.get(entry.orderId)||{volume:0,earnings:0}
      sum.volume+=entry.volumeFen
      sum.earnings+=entry.amountFen
      sums.set(entry.orderId,sum)
    }
    if(!batch.items.length || n*100>=batch.total)break
  }
  return sums
}
async function load(){
  const id=++sequence, current=tab.value
  if(!current || (!platform.value && !props.user)){loading.value=false;return}
  loading.value=true
  failure.value=''
  const params={page:page.value,pageSize:size.value}
  try{
    if(!platform.value && [1,2,4,5].includes(current)){
      directory ||= directoryRows(epoch).catch(e=>{directory=null;throw e})
      await directory
      if(id!==sequence)return
    }
    let response
    if(current===5){
      const term=query.value.toLowerCase()
      const list=clients.value.filter(c=>[c.username,c.uid,c.s].some(v=>v?.toLowerCase().includes(term)))
      response={items:list.slice((params.page-1)*params.pageSize,params.page*params.pageSize),total:list.length}
    }else if(current===1)response=await api(couponPath.value)
    else if(current===2)response=await api(endpoint+'messages')
    else if(current===3)response=await api(endpoint+'earnings',{...params,type:payout.value?'all':filter.value})
    else {
      response=await api(endpoint+'client-orders',params)
      if(id!==sequence)return
      if(response.items.some(r=>r.volumeFen==null || (r.earningsFen??r.commissionFen)==null)){
        result.value=response
        ledger ||= orderLedger(epoch).catch(e=>{ledger=null;throw e})
        const totals=await ledger
        response={...response,items:response.items.map(r=>{
          const sum=totals.get(r.orderId)
          return {...r,volumeFen:r.volumeFen??sum?.volume,earningsFen:r.earningsFen??r.commissionFen??sum?.earnings}
        })}
      }
    }
    if(id===sequence)result.value=response
  }catch(e){if(id===sequence)failure.value=e.message}
  finally{if(id===sequence)loading.value=false}
}
function changeTab(){
  if(tab.value===4)ledger=null
  page.value=1; result.value={}; failure.value=''
  load()
}
watch([tab,filter,query],changeTab)
async function init(){
  refreshing.value=false
  epoch++; sequence++; directory=null; ledger=null; clients.value=[]; data.value=null; ranks.value=[]
  failure.value=''; modal.value=''; result.value={}; target.value=''; broadcast.value=false
  title.value=body.value=contact.value=note.value=account.value=method.value=search.value=query.value=''
  tab.value=platform.value?1:0
  if(platform.value)return load()
  if(!props.user||props.user.visitor)return
  try{await overview(true)}catch(e){failure.value=e.message}
}
watch(()=>typeof props.user==='object'?props.user?.uid||props.user?.user||props.user:props.user,init,{immediate:true})
async function submit(path,payload,message,after){
  if(busy.value || (!props.user && !platform.value))return
  const token=epoch
  busy.value=true
  try{
    const response=await api(path,payload,'POST',payload.requestKey)
    if(token!==epoch)return
    modal.value=''
    MessagePlugin.success(typeof message==='function'?message(response):message)
    after?.()
    if(!platform.value)await overview()
    await load()
  }catch(e){MessagePlugin.error(e.message)}
  finally{busy.value=false}
}
async function copy(value){
  try{await navigator.clipboard.writeText(value);MessagePlugin.success('已复制')}
  catch{MessagePlugin.error('复制失败，请手动复制')}
}
function jump(id){document.getElementById(id)?.scrollIntoView({behavior:'smooth'})}
function promote(){copy(profile.value.promoUrl);tab.value=0;nextTick(()=>jump('promo-work'))}
function settle(type){
  channel.value=type; amount.value=''; method.value=account.value=''; payoutKey=uuid(); modal.value='结算收益'
}
function transfer(){
  const amountFen=units(amount.value)
  if(!amountFen || amountFen>metrics.value.availableFen)return MessagePlugin.error('请输入可用范围内的金额，最多两位小数')
  if(channel.value==='withdraw' && (!method.value.trim() || !account.value.trim()))return MessagePlugin.error('请填写收款方式与账号')
  submit(endpoint+'payout',{amountFen,channel:channel.value,accountInfo:channel.value==='withdraw'?method.value.trim()+' · '+account.value.trim():'',requestKey:payoutKey},
    channel.value==='wallet'?'收益已转入余额':'提现申请已提交',()=>emit('refresh'))
}
function send(){
  submit(endpoint+'messages',{allClients:broadcast.value,recipientUid:broadcast.value?'':target.value,title:title.value.trim(),body:body.value.trim()},
    r=>'已发送给 '+r.sent+' 位客户',()=>{title.value=body.value='';broadcast.value=false})
}
const floor=computed(()=>Math.max(tpl.value.minPayBps,platform.value?0:profile.value.payRateBps))
const coupon=ref({})
function newCoupon(uid=''){
  tab.value=1
  coupon.value={targetUid:uid,title:'',kind:'percent',code:'',value:String(Math.max(85,floor.value/100)),min:'0',days:'30',uses:'1'}
  modal.value=platform.value?'新建平台优惠券':'新建下级优惠券'
}
const preview=computed(()=>{
  const c=coupon.value, min=units(c.min), value=units(c.value), base=Math.max(10000,min||0)
  const cost=n=>Math.ceil(n*floor.value/10000)
  const percent=c.kind==='percent'
  const valid=min!==null && value>0 && (percent?value>=floor.value && value<10000:min>value && min-value>=cost(min))
  return {valid,base,min,value,cost:cost(base),buyer:percent?Math.ceil(base*value/10000):base-value}
})
function issue(){
  const c=coupon.value, p=preview.value
  if(!p.valid || !c.title.trim() || !/^\d+$/.test(c.days) || +c.days<1 || +c.days>3650 || !/^\d+$/.test(c.uses) || +c.uses<1 || +c.uses>1000000)
    return MessagePlugin.error('请核对名称、优惠规则、次数及有效期（1 至 3650 天）')
  submit(couponPath.value,{title:c.title.trim(),kind:c.kind,targetUid:c.targetUid,code:c.code.trim(),valueNum:p.value,minOrderFen:p.min,maxUses:+c.uses,expiresAt:Date.now()+86400000*c.days},r=>'已创建优惠券 '+r.code)
}
function action(t,i){
  const index=tiers.value.findIndex(v=>v.code===profile.value.tierCode)
  if(index===i)return '当前等级'
  if(index>i)return '已达成'
  if(data.value.applications.some(a=>a.status==='pending' && a.targetTier===t.code))return '审核中'
  if(i!==index+1)return '请逐级申请'
  return index<0?'前往申请':'申请升级'
}
function verify(){copy(location.origin+'/api/v1/public/certificates/'+encodeURIComponent(cert.value.certNo))}
function printCert(){window.print()}
</script>
<template>
<div class="byPromo">
  <template v-if="!platform">
    <div class="prPageHead">
      <h1>推广中心</h1>
      <div v-if="user && !user.visitor && data && !loading" class="prHeadActions">
        <t-button theme="default" variant="outline" :disabled="!active || !profile.promoUrl" @click="copy(profile.promoUrl)">
          <template #icon><Glyph n="Copy"/></template>复制推广链接
        </t-button>
        <t-button theme="default" variant="outline" :loading="refreshing" :disabled="busy" @click="refreshPromotion">
          <template #icon><Glyph n="Refresh"/></template>刷新
        </t-button>
      </div>
    </div>
    <div v-if="!user||user.visitor" class="prCard">登录后即可查看推广链接、客户和收益。 <a href="#/login">立即登录</a></div>
    <div v-else-if="!data" class="prCard">{{failure||'正在加载推广信息…'}} <button v-if="failure" @click="init">重新加载</button></div>
    <template v-else>
      <div v-if="tpl.announcement" class="prNotice prAnnouncement"><span class="prPill">推广计划</span> {{tpl.announcement}}</div>
      <div class="prSplit" :class="{prSingle:!tpl.leaderboardEnabled}">
        <section class="prCard prTips" :class="{prBrief:tips.length<=2}">
          <div class="prLine"><h2 class="prTitle"><Glyph n="InfoCircle"/>温馨提示</h2><small>推广规则与政策</small></div>
          <div class="prFacts">
            <div><small>考核周期</small><strong>近 90 天</strong></div>
            <div><small>最低折扣底线</small><strong>{{pct(tpl.minPayBps)}}</strong></div>
            <div><small>基础推广提成</small><strong>{{pct(tpl.baseCommissionBps)}}</strong></div>
          </div>
          <ul><li v-for="(tip,i) in tips" :key="i">{{tip}}</li></ul>
          <nav class="prShortcuts">
            <a href="#agent-tiers" @click.prevent="jump('agent-tiers')">合作伙伴权益<span aria-hidden="true">↓</span></a>
            <a href="#promo-work" @click.prevent="jump('promo-work')">推广工具<span aria-hidden="true">↓</span></a>
          </nav>
        </section>
        <section v-if="tpl.leaderboardEnabled" class="prCard">
          <div class="prLine"><h2 class="prTitle"><StarFilledIcon/>推广神人榜</h2><button v-if="ranks.length>5" aria-controls="promo-ranks" :aria-expanded="expanded" @click="expanded=!expanded">{{expanded?'收起滚动':'展开全部'}}</button></div>
          <small>按季度收益动态排名<span v-if="ranks.length>5"> · 滚动浏览前 {{ranks.length}} 名</span></small>
          <div id="promo-ranks" class="prScroll prRanks" :class="{prExpanded:expanded}"><table><thead><tr><th>排名</th><th>推广达人</th><th>总收益(元)</th></tr></thead>
          <tbody><tr v-for="r in ranks" :key="r.rank"><td><b :class="'prRank'+r.rank">{{r.rank}}</b></td><td><span class="prPerson" :title="r.tierName"><UserAvatar :avatar="{kind:'custom',url:r.customAvatarUrl,presetId:r.avatarPreset}" :seed="r.username" size="22px"/>{{r.username}}</span></td><td :class="'prRank'+r.rank">{{money(r.totalEarningsFen)}}</td></tr></tbody></table>
          <p v-if="!ranks.length">本季度暂无上榜记录</p></div>
        </section>
      </div>
      <div class="prSplit">
        <section class="prCard prIdentity">
          <div class="prLine">
            <span class="prPortrait">
              <UserAvatar :avatar="avatar || profile.avatar" :seed="String(profile.uid)" size="var(--portrait)"/>
              <StarFilledIcon v-if="active" aria-hidden="true"/>
            </span>
            <div class="prName">
              <div class="prLine"><h2>{{profile.username}}</h2><span class="prPill"><Glyph n="Certificate"/>{{profile.tierCode==='promoter'?'普通推广员':profile.tierName}}{{active?'':' · 已暂停'}}</span></div>
              <small>账号 {{profile.accountNo}} · <template v-if="profile.tierCode==='promoter'">推广提成 {{pct(tpl.baseCommissionBps)}}</template><template v-else>采购折率 {{pct(profile.payRateBps)}}</template></small>
            </div>
            <button v-if="cert?.certNo" class="prCredential" @click="modal='合作伙伴证书'"><Glyph n="Certificate"/> 合作伙伴证书</button>
          </div>
          <div class="prVolumes">
            <div><small>季度采购</small><strong>{{money(quarter.directVolumeFen)}}</strong>
              <small v-if="quarter.nextDirectTargetFen">升级目标 {{money(quarter.nextDirectTargetFen)}}</small></div>
            <div><small>季度二级采购</small><strong>{{money(quarter.secondVolumeFen)}}</strong>
              <small v-if="quarter.nextSecondTargetFen">升级目标 {{money(quarter.nextSecondTargetFen)}}</small></div>
          </div>
          <div class="prTrack" role="progressbar" aria-label="季度采购进度" :aria-valuenow="quarter.progressPct" :style="{'--progress':quarter.progressPct+'%'}">
            <span>{{money(quarter.directVolumeFen)}} 采购 · {{quarter.progressPct}}%</span>
            <span aria-hidden="true">{{money(quarter.directVolumeFen)}} 采购 · {{quarter.progressPct}}%</span>
          </div>
          <small>{{quarter.nextTierName?'下一等级 · '+quarter.nextTierName:'已达到最高合作伙伴等级'}}</small>
          <ol v-if="Array.isArray(tpl.rules)&&tpl.rules.length"><li v-for="(rule,i) in tpl.rules" :key="i">{{rule}}</li></ol>
          <ol v-else><li>每邀请一位客户注册奖励 {{money(tpl.registerRewardFen)}}。</li><li>首次有效消费奖励 {{money(tpl.consumeRewardFen)}}，推广员一级提成 {{pct(tpl.baseCommissionBps)}}。</li><li>合作伙伴发券后按客户实付与采购价的差额结算。</li><li>已结算收益支持转余额或申请提现。</li><li>单笔有效消费门槛为 {{money(tpl.validConsumeMinFen)}}。</li></ol>
          <t-button :disabled="!active" @click="promote"><Glyph n="Share"/>　开始推广 · 复制专属链接</t-button>
        </section>
        <section class="prCard prStats">
          <div class="prGrid"><div v-for="[label,key,icon] in cards" :key="key"><small><Glyph :n="icon"/>{{label}}</small><strong>{{key.endsWith('Fen')?money(metrics[key]):metrics[key]}}</strong></div></div>
          <div class="prNotice"><small>可提现 / 可转余额</small><strong>{{money(metrics.availableFen)}}</strong>
            <small v-if="metrics.pendingPayoutFen">审核中 {{money(metrics.pendingPayoutFen)}}</small>
            <p v-if="metrics.clawbackDebtFen>0" class="prDebt">含退款佣金待抵扣 {{money(metrics.clawbackDebtFen)}}（将由后续结算佣金自动抵扣）</p>
            <div class="prLine"><t-button :disabled="!metrics.availableFen" @click="settle('wallet')">转入站内余额</t-button><t-button variant="outline" :disabled="!metrics.availableFen" @click="settle('withdraw')">申请提现</t-button></div>
          </div>
        </section>
      </div>
    </template>
  </template>
  <section v-if="platform||data" id="promo-work" class="prCard">
    <SectionTabs v-if="!platform" v-model="tab" :items="tabs"/>
    <p v-if="failure" role="alert">{{failure}} <button @click="tab?load():init()">重试</button></p>
    <template v-if="tab===0">
      <h3>推广链接</h3>
      <div class="prLine"><t-input readonly :model-value="profile.promoUrl"/><t-button @click="copy(profile.promoUrl)">一键复制</t-button></div>
      <small>在链接的 # 前加入 &amp;s=xxx 可以统计用户来源。</small>
      <h3>专属邀请码 / 优惠码</h3>
      <div class="prLine"><t-input readonly :model-value="profile.customCode||profile.promoCode"/><t-button @click="copy(profile.customCode||profile.promoCode)">复制优惠码</t-button></div>
      <div class="prLine"><t-input v-model="custom" placeholder="2–8 位字母、数字或下划线" :maxlength="8"/><t-button variant="outline" :disabled="busy||!active||!/^[a-zA-Z0-9_]{2,8}$/.test(custom)" @click="submit('/promotion/code',{customCode:custom},'优惠码已保存')">保存自定义码</t-button></div>
      <small>自定义后，原初始优惠码 {{profile.promoCode}} 和链接依旧永久可用。</small>
      <div v-if="agent" class="prLine"><t-input v-model="logo" placeholder="自定义面板 Logo URL（HTTPS）"/><t-button variant="outline" :disabled="busy" @click="submit('/promotion/code',{customLogo:logo.trim()},'面板 Logo 已更新')">保存 Logo</t-button></div>
      <div class="prGrid"><div v-for="(label,key) in {cases:'优秀推广案例',methods:'常用推广方式'}" :key="key" class="prInset"><h3>{{label}}</h3><ul><li v-for="(v,i) in tpl[key]" :key="i">{{v}}</li></ul></div></div>
    </template>
    <template v-else-if="tab===1">
      <div class="prLine"><h2>优惠券</h2><t-button :disabled="!platform&&!agent" @click="newCoupon()">{{platform?'新建平台优惠券':'新建下级优惠券'}}</t-button><ViewSwitch v-if="rows.length" v-model="view"/></div>
      <p>最低折扣底线 {{pct(tpl.minPayBps)}}。{{platform?'平台券同样受模板底线限制。':'仅生效合作伙伴可发券，发券不可低于您的采购折率或系统模板底线。'}}</p>
      <div v-if="rows.length" class="tableWrap" :data-view="view"><table class="rows"><thead><tr><th>优惠码 / 名称</th><th v-if="platform">发行方</th><th>规则</th><th>已用 / 上限</th><th>对象</th><th>过期时间</th><th>状态</th><th>操作</th></tr></thead>
        <tbody><tr v-for="r in rows" :key="r.id">
          <td class="cellTitle">{{r.code}}<small>{{r.title}}</small></td>
          <td v-if="platform" data-label="发行方">{{r.scope==='admin'?'平台':r.issuerUid}}</td>
          <td data-label="规则">满 {{money(r.minOrderFen)}} {{r.kind==='percent'?'付 '+pct(r.valueNum):'减 '+money(r.valueNum)}}</td>
          <td data-label="已用 / 上限">{{r.usedCount}} / {{r.maxUses}}</td>
          <td data-label="对象">{{clientName(r.targetUid)||'公开领用'}}</td>
          <td data-label="过期时间">{{time(r.expiresAt)}}</td>
          <td class="cellState"><span class="mark" :class="{good:r.active&&r.expiresAt>Date.now()&&r.usedCount<r.maxUses}">{{!r.active?'已停用':r.expiresAt<=Date.now()?'已过期':r.usedCount>=r.maxUses?'已用完':'已启用'}}</span></td>
          <td class="cellActs"><button type="button" class="link" @click="copy(r.code)">复制码</button><button type="button" class="link" :disabled="busy" @click="submit(couponPath+'/'+r.id+'/toggle',{active:!r.active},'状态已更新')">{{r.active?'停用':'启用'}}</button></td>
        </tr></tbody></table></div>
    </template>
    <template v-else-if="tab===2">
      <div class="prLine"><ChoiceMenu v-if="!broadcast" v-model="target" label="接收客户" search="查找客户" :choices="choices" v-slot="{item}">{{item.label}}</ChoiceMenu><t-checkbox v-model="broadcast">群发给全部名下客户</t-checkbox></div>
      <t-input v-model="title" placeholder="站内信标题" :maxlength="120"/><t-textarea v-model="body" placeholder="正文" :maxlength="2000"/>
      <t-button :loading="busy" :disabled="!active||!title.trim()||!body.trim()||(!broadcast&&!target)" @click="broadcast?modal='确认群发':send()">发送站内信</t-button>
      <h3>发送记录</h3><div v-for="r in rows" :key="r.id" class="prInset"><small>{{time(r.created)}}　发给 {{clientName(r.recipientUid)}}</small><h3>{{r.title}}</h3>{{r.body.slice(0,120)}}</div>
    </template>
    <template v-else>
      <div class="prLine" v-if="tab===3"><ChoiceMenu v-model="filter" label="收益类型" :choices="options(kinds)" v-slot="{item}">{{item.label}}</ChoiceMenu><ViewSwitch v-if="rows.length" v-model="view"/></div>
      <div class="prLine prEnd" v-if="tab===4&&rows.length"><ViewSwitch v-model="view"/></div>
      <div class="prLine" v-if="tab===5"><t-input v-model="search" placeholder="搜索客户名称、账号或来源" @enter="query=search.trim()"/><t-button @click="query=search.trim()">搜索</t-button><ViewSwitch v-if="rows.length" v-model="view"/></div>
      <Pager v-model:page="page" v-model:size="size" :total="total" :disabled="loading" @turn="load">
        <div v-if="rows.length" class="tableWrap" :data-view="view"><table class="rows">
          <thead><tr><th v-for="h in heads" :key="h">{{h}}</th></tr></thead>
          <tbody><tr v-for="r in rows" :key="r.id||r.uid">
            <template v-if="tab===3">
              <td class="cellTitle">{{payout?(r.channel==='wallet'?'转余额':'提现'):kinds[r.kind]||r.kind}}</td>
              <td :data-label="heads[1]">{{time(r.created)}}</td>
              <td :data-label="heads[2]">{{r.orderId||r.detail||r.note||r.id}}</td>
              <td :data-label="heads[3]">{{money(r.volumeFen)}}</td>
              <td :data-label="heads[4]" :class="{prReversal:r.kind==='clawback'}">{{payout?'−':''}}{{money(r.amountFen)}}</td>
              <td class="cellState"><span class="mark">{{r.channel==='wallet'&&r.status==='paid'?'已转入':status[r.status]||r.status}}</span></td>
            </template>
            <template v-else-if="tab===4">
              <td class="cellTitle">{{clientName(r.clientUid)}}</td>
              <td :data-label="heads[1]">{{time(r.created)}}</td>
              <td :data-label="heads[2]">{{r.orderId}}</td>
              <td :data-label="heads[3]">{{money(r.paidFen)}}</td>
              <td :data-label="heads[4]">{{money(r.volumeFen)}}</td>
              <td :data-label="heads[5]">{{r.s||'—'}}</td>
              <td :data-label="heads[6]">{{money(r.earningsFen??r.commissionFen)}}</td>
              <td class="cellState"><span class="mark">{{status[r.status]||r.status}}</span></td>
            </template>
            <template v-else>
              <td class="cellTitle">{{r.username}}<small>{{r.uid}}</small></td>
              <td :data-label="heads[1]">{{time(r.created)}}</td>
              <td :data-label="heads[2]">{{r.s||'—'}}</td>
              <td class="cellState"><span class="mark" :class="{good:r.valid}">{{r.valid?'有效':'无效'}}</span></td>
              <td :data-label="heads[4]">{{money(r.totalSpendFen)}}</td>
              <td class="cellActs"><button type="button" class="link" :disabled="!r.valid||!agent" @click="newCoupon(r.uid)">发券</button><button type="button" class="link" :disabled="!r.valid||!active" @click="target=r.uid;broadcast=false;tab=2">发站内信</button></td>
            </template>
          </tr></tbody>
        </table></div>
      </Pager>
    </template>
    <p v-if="tab&&!failure&&!rows.length">{{loading?'加载中…':'暂无记录'}}</p>
  </section>
  <template v-if="data&&!platform">
    <h2 id="agent-tiers">各级合作伙伴权益</h2>
    <div v-for="r in data.applications.slice(0,3)" :key="r.id" class="prNotice" :data-state="r.status">{{time(r.created)}}　{{tier(r.targetTier)}} · {{status[r.status]}} {{r.rejectReason}}</div>
    <div class="prTiers"><section v-for="(t,i) in tiers" :key="t.code" class="prCard" :data-level="t.code" :class="{prCurrent:t.code===profile.tierCode}">
      <div class="prLine">
        <h2 class="prTitle"><span class="prMedal"><Glyph n="Certificate"/></span>{{t.name}}</h2>
        <span class="prBadge">{{t.code===profile.tierCode?'当前等级':['一档合作伙伴','二档合作伙伴','最高合作伙伴'][i]}}</span>
      </div>
      <div class="prRate"><strong>{{pct(t.payRateBps)}}</strong><small>会员采购折率</small></div>
      <ul class="prPerks"><li>二级提成 {{pct(t.secondaryBps)}}</li><li>支持对接与会员采购</li><li>下级优惠券与自定义面板 Logo</li></ul>
      <div class="prThreshold" role="group" aria-label="申请条件">
        <div><small>季度采购</small><b>{{money(t.directTargetFen)}}</b></div>
        <div><small>季度二级采购</small><b>{{money(t.secondTargetFen)}}</b></div>
      </div>
      <t-button :disabled="!active||quarter.nextTierCode!==t.code||data.applications.some(a=>a.status==='pending')" @click="modal='申请'+t.name">{{action(t,i)}}</t-button>
    </section></div>
  </template>
  <t-dialog v-if="modal" visible placement="center" width="min(560px,94vw)" :header="modal" :footer="false" :close-on-overlay-click="false" @close="!busy&&(modal='')">
    <div class="byPromo prDialog">
      <template v-if="modal==='合作伙伴证书'">
        <article class="prCert"><Glyph n="Certificate"/><h1>{{ defaultSiteName }} 电子合作伙伴证书</h1><p>兹证明</p><h2>{{cert.holderName}}</h2><p>合作伙伴等级为 {{cert.tierName}}</p><span class="prPill">{{cert.active?'验证有效':'已失效'}}</span><p>证书编号　{{cert.certNo}}</p><small>签发时间　{{time(cert.issuedAt)}}</small></article>
        <div class="prLine"><t-button @click="verify">复制公开验证链接</t-button><t-button variant="outline" @click="printCert">打印证书</t-button></div>
      </template>
      <template v-else-if="modal==='结算收益'">
        <ChoiceMenu v-model="channel" label="结算方式" :choices="options({wallet:'等价转入站内余额（实时到账）',withdraw:'申请提现（后台审核）'})" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <label>金额（元） · 可用 {{money(metrics.availableFen)}}<t-input v-model="amount" placeholder="请输入金额"/></label>
        <template v-if="channel==='withdraw'"><t-input v-model="method" placeholder="收款方式" :maxlength="36"/><t-input v-model="account" placeholder="收款账号与姓名" :maxlength="200"/></template>
        <t-button :loading="busy" @click="transfer">{{channel==='wallet'?'确认转入站内余额':'提交提现申请'}}</t-button>
      </template>
      <template v-else-if="modal.includes('优惠券')">
        <t-input v-model="coupon.title" placeholder="优惠券名称" :maxlength="80"/>
        <t-input v-model="coupon.code" placeholder="自定义优惠码，留空自动生成" :maxlength="32"/>
        <ChoiceMenu v-model="coupon.kind" label="优惠类型" :choices="options({percent:'折扣券',fixed:'满减券'})" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <div class="prGrid"><label>{{coupon.kind==='percent'?'实付比例 %（85 即八五折）':'减免金额（元）'}}<t-input v-model="coupon.value"/></label>
        <label>最低消费（元）<t-input v-model="coupon.min"/></label><label>可用次数<t-input v-model="coupon.uses"/></label><label>有效期（天）<t-input v-model="coupon.days"/></label></div>
        <ChoiceMenu v-if="!platform" v-model="coupon.targetUid" label="发放对象" search="查找客户" :choices="[{id:'',label:'公开领用（名下客户）'},...choices]" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <t-input v-else v-model="coupon.targetUid" placeholder="指定客户 UID，留空公开领用"/>
        <div class="prNotice" v-if="preview.valid">原价 {{money(preview.base)}} · 客户实付 {{money(preview.buyer)}} · {{platform?'最低售价':'会员价'}} {{money(preview.cost)}}</div>
        <p v-else>请调整折扣或满减门槛，实付比例需达到 {{pct(floor)}} 且低于 100%。</p>
        <t-button :loading="busy" :disabled="!preview.valid" @click="issue">确认创建</t-button>
      </template>
      <template v-else-if="modal==='确认群发'"><p>向全部有效客户发送「{{title}}」？发送后无法撤回。</p><t-button :loading="busy" @click="send">确认群发</t-button></template>
      <template v-else><t-input v-model="contact" placeholder="联系方式" :maxlength="120"/><t-textarea v-model="note" placeholder="申请说明" :maxlength="500"/>
        <t-button :loading="busy" :disabled="!contact.trim()||!note.trim()" @click="submit('/promotion/apply',{targetTier:quarter.nextTierCode,contact,note},'申请已提交')">提交申请</t-button></template>
    </div>
  </t-dialog>
</div>
</template>
<style scoped>
.byPromo .prDebt,.byPromo td.prReversal{color:var(--pr-red)}
.byPromo .prDebt{margin-top:10px;padding:8px 10px;background:var(--soft);border-radius:8px;overflow-wrap:anywhere;line-height:1.6}
</style>
