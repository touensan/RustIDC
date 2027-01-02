<script setup>
import RainReturns from "./RainReturns.vue"
import {computed,ref,watch,onMounted} from 'vue'
import {api,uuid} from '../api'
import {money,time,units} from './model'
import {OperatorFields,useVerification} from './StaffDesk.vue'
import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import Pager from '../Pager.vue'

const props=defineProps({preview:Boolean,canRead:Boolean,canCredit:Boolean})
const base='/admin/refunds'
const labels={pending:'待审核',approved:'已通过',completed:'已退款',rejected:'已驳回'}
const channels={wallet:'退回钱包余额',original:'原渠道退款'}
const actions={none:'保持运行',suspend:'暂停实例',terminate:'终止实例'}
const choices=obj=>Object.entries(obj).map(([id,label])=>({id,label}))
const statuses=choices({'':'全部状态',...labels})
const operations=choices({none:'不操作',suspend:'暂停关联实例',terminate:'终止关联实例'})
const tab=ref(0),status=ref(''),q=ref(''),keyword=ref(''),page=ref(1),size=ref(10)
const result=ref({}),summary=ref({}),loading=ref(false),error=ref(''),notice=ref('')
let seq=0
async function refresh(){
  const token=++seq
  if(props.preview||!props.canRead)return
  loading.value=true
  error.value=''
  const filter={status:tab.value?status.value:'pending',q:keyword.value,page:page.value,size:size.value}
  try{
    // The API aggregates after filtering. Keep the two desk totals global.
    const [rows,all]=await Promise.all([api(base+'/query',filter),
      filter.status||filter.q?api(base+'/query',{page:1,size:1}):null])
    if(token!==seq)return
    summary.value=(all||rows).summary
    if(!rows.items.length && page.value>1){
      page.value=Math.max(1,Math.ceil(rows.total/size.value))
      return refresh()
    }
    result.value=rows
  }catch(e){if(token===seq){error.value=e.message;result.value={};summary.value={}}}
  finally{if(token===seq)loading.value=false}
}
function search(){
  page.value=1
  keyword.value=q.value.trim()
  notice.value=''
  refresh()
}
watch(tab,()=>{status.value='';q.value='';search()})
onMounted(refresh)
const verification=useVerification()
const mode=ref(''),form=ref({}),busy=ref(false)
const direct=computed(()=>mode.value==='create')
const rejecting=computed(()=>mode.value==='reject')
const title=computed(()=>direct.value?'发起直接退款':rejecting.value?'驳回退款':'通过退款')
function open(action,row={}){
  if(props.preview||busy.value||!props.canCredit)return
  verification.reset()
  mode.value=action
  form.value={orderId:'',amount:'',channel:'wallet',instanceAction:'none',externalRefundNo:'',
    adminNote:'',reason:'',approveNow:false,...row,key:uuid()}
}
function close(){
  if(busy.value)return
  verification.reset()
  mode.value=''
  form.value={}
}
watch(()=>props.preview,()=>{close();result.value={};summary.value={};refresh()})
async function submit(){
  if(busy.value||props.preview||!props.canCredit||!mode.value)return
  const f=form.value, v=verification.state
  v.error=''
  if(!v.password)return v.error='请输入管理员密码'
  const body={adminNote:f.adminNote.trim(),...verification.payload()}
  if(direct.value){
    const amountFen=units(f.amount)
    if(!f.orderId.trim()||!amountFen||[...f.reason.trim()].length<2)
      return v.error='请核对订单号、退款金额（最多两位小数）和原因（至少两个字）'
    Object.assign(body,{orderId:f.orderId.trim(),amountFen,reason:f.reason.trim(),channel:f.channel,approveNow:f.approveNow})
  }else body.action=mode.value
  if(rejecting.value){
    if(!body.adminNote)return v.error='请填写驳回原因'
  }else{
    body.instanceAction=f.instanceAction
    if(f.channel==='original'){
      body.externalRefundNo=f.externalRefundNo.trim()
      if((!direct.value||f.approveNow)&&!body.externalRefundNo&&!body.adminNote)
        return v.error='请填写原渠道退款流水号或在审批备注中说明人工退款情况'
    }
  }
  busy.value=true
  try{
    const response=await api(direct.value?base:base+'/'+encodeURIComponent(f.id)+'/review',body,'POST',f.key)
    notice.value='退款单 '+response.id+' · '+labels[response.status]
    busy.value=false
    close()
    await refresh()
  }catch(e){
    if(e.status && e.status<500)f.key=uuid()
    verification.failed(e)
  }finally{busy.value=false}
}
</script>
<template>
<article class="panel refundDesk">
  <header class="rdFlex"><h2>退款管理</h2><t-button v-if="!preview && canCredit" @click="open('create')">发起直接退款</t-button></header>
  <p v-if="preview">体验模式不展示真实退款或开放审批。</p>
  <p v-else-if="!canRead" role="status">{{notice}}</p>
  <template v-else>
    <div v-if="tab<2" class="rdKpi">
      <div>待审核退款<strong>{{summary.pendingCount??'—'}}</strong></div>
      <div>累计已退款金额<strong class="rdRed">{{money(summary.approvedTotalFen)}}</strong></div>
      <div>筛选结果数<strong>{{result.total??'—'}}</strong></div>
    </div>
    <SectionTabs v-model="tab" :items="['待审核退款','全部退款记录','雨云工单','试用成本']"/>
    <RainReturns v-if="tab>=2" :key="tab" :costs="tab===3" :write="canCredit"/>
    <template v-else>
    <form class="rdFilter" @submit.prevent="search">
      <t-input v-model="q" clearable :maxlength="190" placeholder="退款单号 / 订单号 / 客户 / 原因"/>
      <ChoiceMenu v-if="tab" v-model="status" label="退款状态" :choices="statuses" @update:model-value="search" v-slot="{item}">{{item.label}}</ChoiceMenu>
      <t-button type="submit" :loading="loading">查询</t-button>
    </form>
    <p v-if="notice" class="rdGood" role="status">{{notice}}</p>
    <p v-if="error" class="rdRed" role="alert">{{error}} <button class="link" @click="refresh">重试</button></p>
    <Pager v-model:page="page" v-model:size="size" :total="result.total||0" :disabled="loading" @turn="refresh">
      <div v-if="result.items?.length" role="table" class="rdTable" :aria-busy="loading">
        <div class="rdRow rdHead" role="row"><b v-for="name in ['退款单号 / 订单号','客户信息','申请退款 / 可退上限','渠道 / 实例动作','原因 / 审批备注','状态 / 申请时间','操作']" :key="name" role="columnheader">{{name}}</b></div>
        <div v-for="r in result.items" :key="r.id" class="rdRow" role="row">
          <div role="cell" data-label="退款单号 / 订单号"><b>{{r.id}}</b><p>{{r.orderId}}</p>{{r.orderLabel}}</div>
          <div role="cell" data-label="客户信息">{{r.username}} · {{r.accountNo||r.uid}}<p>{{r.email}}</p></div>
          <div role="cell" data-label="申请退款 / 可退上限"><b class="rdRed">{{money(r.amountFen)}}</b><p>上限 {{money(r.maxRefundableFen)}}</p></div>
          <div role="cell" data-label="渠道 / 实例动作">{{channels[r.channel]}}<p>{{actions[r.instanceAction]}}</p>{{r.externalRefundNo}}</div>
          <div role="cell" data-label="原因 / 审批备注">{{r.reason}}<p>备注 {{r.adminNote||'—'}}</p></div>
          <div role="cell" data-label="状态 / 申请时间"><span class="rdBadge" :class="{rdGood:['approved','completed'].includes(r.status),rdRed:r.status==='rejected'}">{{labels[r.status]||r.status}}</span><p>{{time(r.created)}}</p><p v-if="r.reviewed">审核 {{time(r.reviewed)}}</p></div>
          <div role="cell" class="rdOps">
            <template v-if="canCredit && r.status==='pending'">
              <t-button size="small" :disabled="loading" @click="open('approve',r)">通过退款</t-button>
              <button class="rdRed" :disabled="loading" @click="open('reject',r)">驳回</button>
            </template>
            <span v-else>—</span>
          </div>
        </div>
      </div>
      <p v-else-if="!error" class="rdEmpty">{{loading?'正在读取…':'暂无符合条件的退款'}}</p>
    </Pager>
    </template>
  </template>
</article>
<t-dialog v-if="mode && !preview" visible :header="title" :footer="false" placement="center" width="min(540px,94vw)" :close-on-overlay-click="false" @close="close">
  <form class="rdForm" @submit.prevent="submit">
    <template v-if="direct">
      <label>订单号<t-input v-model="form.orderId" :maxlength="40" :disabled="busy"/></label>
      <label>退款金额（¥）<t-input v-model="form.amount" inputmode="decimal" placeholder="0.00" :disabled="busy"/></label>
      <div>退款渠道<ChoiceMenu v-model="form.channel" label="退款渠道" :choices="choices(channels)" :disabled="busy" v-slot="{item}">{{item.label}}</ChoiceMenu></div>
      <label>退款原因<t-textarea v-model="form.reason" :maxlength="300" :disabled="busy"/></label>
    </template>
    <div v-else class="rdBox">
      <b>{{form.username}} · {{channels[form.channel]}} · <span class="rdRed">{{money(form.amountFen)}}</span></b>
      <p>订单 {{form.orderId}}　退款单 {{form.id}}</p>{{form.reason}}
    </div>
    <template v-if="!rejecting">
      <div>关联实例动作<ChoiceMenu v-model="form.instanceAction" label="关联实例动作" :choices="operations" :disabled="busy" v-slot="{item}">{{item.label}}</ChoiceMenu></div>
      <p v-if="form.instanceAction!=='none'" class="rdRed">通过后将{{form.instanceAction==='terminate'?'终止':'暂停'}}该订单的所有关联实例。</p>
      <label v-if="form.channel==='original'">原渠道退款流水号<t-input v-model="form.externalRefundNo" :maxlength="120" :disabled="busy"/><small>请在支付渠道完成退款后再通过。无流水号时请在审批备注中填写人工退款说明。</small></label>
    </template>
    <label>{{rejecting?'驳回原因（客户可见）':'审批备注（客户可见）'}}<t-textarea v-model="form.adminNote" :maxlength="400" :disabled="busy"/></label>
    <label v-if="direct" class="rdCheck"><input type="checkbox" v-model="form.approveNow" :disabled="busy"/>立即通过并执行退款（不勾选则提交待审核）</label>
    <p v-if="!rejecting" class="rdBox rdRed">退款通过后，系统将按退款比例自动扣回已结算的代理佣金。</p>
    <OperatorFields :verification="verification"/>
    <div class="rdFlex"><t-button theme="default" :disabled="busy" @click="close">取消</t-button>
      <t-button type="submit" :theme="rejecting?'danger':'primary'" :loading="busy">{{direct?(form.approveNow?'确认立即退款':'提交待审核'):title}}</t-button>
    </div>
  </form>
</t-dialog>
</template>
<style scoped>
.refundDesk,.rdForm{min-width:0;overflow-wrap:anywhere;--rd-danger:#d54941;--rd-ok:var(--mint-solid,#007c70)}
:root[theme-mode="dark"] .refundDesk,:root[theme-mode="dark"] .rdForm{--rd-danger:#f87171;--rd-ok:var(--mint,#39C5BB)}
.rdFlex,.rdFilter,.rdOps{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
.rdFlex{justify-content:space-between}
.rdKpi{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px;margin:18px 0;color:var(--sub)}
.rdKpi>div,.rdBox,.rdBadge{background:var(--soft);border-radius:10px;padding:14px}
.rdKpi strong{display:block;color:var(--ink);font-size:21px;margin-top:6px;font-variant-numeric:tabular-nums}
.rdFilter{margin:14px 0}
.rdFilter>:first-child{flex:1 1 240px;min-width:0}
.rdFilter :deep(.choiceMenu){flex:0 1 150px}
.rdRow{display:grid;grid-template-columns:1.35fr 1.15fr 1fr 1fr 1.4fr 1.1fr 84px;gap:12px;padding:16px 10px;line-height:1.6;border-bottom:1px solid var(--edge);font-size:13px}
.rdRow>*{min-width:0}
.rdHead,.rdBadge{background:var(--soft);color:var(--sub)}
.rdHead{border:0;border-radius:8px;padding-block:10px}
.rdBadge{display:inline-block;padding:2px 9px;border-radius:30px}
.rdRow p,.rdEmpty,.rdForm small{color:var(--sub);margin-top:5px}
.rdOps{align-content:start;justify-content:center}
.rdOps button.rdRed{padding:4px 10px;background:none;border:0;cursor:pointer}
.rdEmpty{text-align:center;padding:36px 0}
.rdForm,.rdForm>label:not(.rdCheck){display:grid;grid-template-columns:minmax(0,1fr);gap:8px}
.rdForm{gap:14px;max-height:70dvh;overflow:auto;padding:2px;color:var(--ink)}
.rdForm .rdCheck{display:flex;align-items:center;gap:6px;accent-color:var(--mint-solid)}
.rdForm .rdFlex{justify-content:flex-end}
.refundDesk .rdRed,.rdForm .rdRed{color:var(--rd-danger)}
.refundDesk .rdGood{color:var(--rd-ok)}
@media(max-width:1150px){
  .rdHead{display:none}
  .rdRow:not(.rdHead){grid-template-columns:repeat(2,minmax(0,1fr));border:1px solid var(--edge);border-radius:10px;margin-top:12px;padding:14px}
  .rdRow [data-label]::before{content:attr(data-label);display:block;font-size:12px;color:var(--sub);margin-bottom:4px}
  .rdOps{grid-column:1/-1;justify-content:flex-end}
  .rdOps span{display:none}
}
@media(max-width:550px){
  .rdKpi{grid-template-columns:repeat(2,minmax(0,1fr));gap:6px;font-size:12px}
  .rdKpi>div{padding:10px}
  .rdKpi>div:nth-child(2){grid-column:1/-1;grid-row:1}
  .rdKpi strong{font-size:18px}
  .rdFilter>:first-child{flex-basis:100%}
  .rdFilter :deep(.choiceMenu){flex:1}
}
</style>
