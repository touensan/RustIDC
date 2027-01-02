<script setup>
import {OperatorFields,useVerification} from './StaffDesk.vue'
const verification=useVerification()
import {ref,computed,onUnmounted} from 'vue'
import {MessagePlugin} from 'tdesign-vue-next'
function showResult(r){if(r?.state==='pendingReview')MessagePlugin.info('请另一位管理员复核，单管理员站点需先增设管理员')
else if(r?.state==='review')MessagePlugin.info('凭据待核对')}
import {money,units} from './model'
import {api,uuid} from '../api'
const props=defineProps({order:Object,job:Object,recoveryOnly:Boolean})
const emit=defineEmits(['saved'])
const mode=ref(''),reference=ref(''),address=ref(''),expires=ref(''),externalId=ref(''),reason=ref(''),received=ref('')
const disksDelivered=ref(false),trafficDelivered=ref(false)
const busy=ref(false),error=ref('')
const actions=computed(()=>props.job?{deliver:'登记交付'}:{received:'确认收款',reject:'驳回申请'})
const target=computed(()=>props.job?'/admin/jobs/'+props.job.id+'/manual':'/admin/orders/'+props.order.id+'/offline')
const bindable=computed(()=>['review','manual','failed','frozen'].includes(props.job?.status))
const dual=computed(()=>props.job?.requiresSecondReview===true)
const releasable=computed(()=>!props.job?.rainReceipt&&!props.job?.paymentReference?.expense&&!(props.job?.requiresSecondReview===false&&props.job?.paymentReference?.invoice)&&!props.job?.supplierPaid&&['review','manual','failed'].includes(props.job?.status)&&props.job?.reviewPending?.decision!=='deliver')
const recovery=ref(''),form=ref({})
const releaseAt=computed(()=>props.job?.rainReleaseAt||0)
const waitForCheck=ref(false)
let wake
onUnmounted(()=>clearTimeout(wake))
const localTime=ms=>new Date(ms).toLocaleString()

const binding=computed(()=>recovery.value==='bind-upstream')
const recoveryTitle=computed(()=>binding.value?'补录上游单号':'无扣款解冻退回')
function openRecovery(path){
  if(busy.value)return
  verification.reset()
  recovery.value=path
  clearTimeout(wake)
  const delay=releaseAt.value-Date.now()
  waitForCheck.value=delay>0
  if(delay>0)wake=setTimeout(()=>{waitForCheck.value=false},delay)
  const proof=props.job?.paymentReference||{}, h=props.job?.reviewPending?.details||{}
  const date=h.expires?new Date(h.expires):null
  form.value={upstreamInvoice:proof.invoice||'',expenseId:proof.expense||'',upstreamHost:proof.host||'',hostIp:h.ip||'',hostUser:h.hostUser||'',
    expiresAt:date?new Date(+date-date.getTimezoneOffset()*60000).toISOString().slice(0,23):'',completeDelivery:!!date,
    verificationId:h.verificationId||'',evidenceNote:'',confirmedNoUpstreamCharge:false,disksDelivered:false,trafficDelivered:false}
  intent=null
}
function closeRecovery(){
  if(busy.value)return
  verification.reset()
  recovery.value=''
  form.value={}
}
async function recover(){
  if(!recovery.value||busy.value)return
  const f=form.value,v=verification.state
  const body={evidenceNote:f.evidenceNote.trim()}
  if([...body.evidenceNote].length<(binding.value?2:dual.value?8:4))return v.error='核对凭证说明至少填写'+(binding.value?2:dual.value?8:4)+'个字'
  if(binding.value){
    const complete=f.completeDelivery
    if(!f.upstreamHost.trim()&&(complete||!f.upstreamInvoice.trim()&&!f.expenseId.trim()))return v.error='请填写上游主机编号'
    Object.assign(body,{expenseId:f.expenseId.trim(),upstreamInvoice:f.upstreamInvoice.trim(),upstreamHost:f.upstreamHost.trim(),completeDelivery:complete})
    if(complete){
      const expiresAt=f.expiresAt?new Date(f.expiresAt).getTime():null
      if(expiresAt!==null&&!(expiresAt>Date.now()))return v.error='请填写未来的到期时间'
      Object.assign(body,{hostIp:f.hostIp.trim(),hostUser:f.hostUser.trim(),expiresAt,
        disksDelivered:f.disksDelivered,trafficDelivered:f.trafficDelivered})
    }
  }else{
    if(!f.confirmedNoUpstreamCharge)return v.error='请先核实并确认上游未扣款'
    if(releaseAt.value){
      if(releaseAt.value>Date.now())return
      body.verificationId=f.verificationId.trim()
    }
    body.confirmedNoUpstreamCharge=true
  }
  const path='/admin/jobs/'+encodeURIComponent(props.job.id)+'/'+recovery.value
  const signature=JSON.stringify([path,body])
  if(intent?.signature!==signature)intent={signature,key:uuid()}
  busy.value=true
  v.error=''
  try{
    showResult(await api(path,{...body,...verification.payload()},'POST',intent.key))
    busy.value=false
    closeRecovery()
    emit('saved')
  }catch(e){
    if(e.status&&e.status<500)intent=null
    verification.failed(e)
  }finally{busy.value=false}
}
let intent
async function submit(){
  if(busy.value||!mode.value)return
  const decision=mode.value
  const body={decision,reason:reason.value}
  if(decision==='received'||decision==='deliver')body.reference=reference.value.trim()
  if(decision==='received'){
    body.receivedFen=units(received.value)
    if(body.receivedFen!==props.order.amount){error.value='到账金额与订单不符，请核对';return}
  }
  if(decision==='deliver')Object.assign(body,{disksDelivered:disksDelivered.value,trafficDelivered:trafficDelivered.value,address:address.value.trim(),externalId:externalId.value.trim(),expires:new Date(expires.value).getTime()})
  const signature=JSON.stringify(body)
  if(intent?.signature!==signature)intent={signature,key:uuid()}
  busy.value=true
  error.value=''
  try{
    showResult(await api(target.value,{...body,...verification.payload()},'POST',intent.key))
    verification.reset()
    mode.value=''
    emit('saved')
  }catch(e){verification.failed(e)}
  finally{busy.value=false}
}
</script>
<template>
  <section v-if="!recoveryOnly||bindable||releasable" class="manualPay" :class="{recoveryOnly}">
    <div v-if="job?.autoRenewAlert||job?.deliveryAlert||job?.rainCandidates?.length||job?.verifiedDue" class="rainInfo">
      <span v-if="job.autoRenewAlert" role="alert">自动续费已开启或状态未知</span>
      <span v-if="job.deliveryAlert" role="alert">交付核对未通过</span>
      <span v-if="job.rainCandidates?.length"><b>候选实例编号</b> {{job.rainCandidates.join(', ')}}</span>
      <span v-if="job.verifiedDue"><b>核实到期时间</b> {{localTime(job.verifiedDue)}}</span>
    </div>
    <p v-if="dual&&job?.reviewPending">请另一位管理员复核，单管理员站点需先增设管理员 · {{job.reviewPending.actor}}</p>
    <div v-if="!mode" class="ops-actions">
      <t-button v-for="(label,key) in (recoveryOnly?{}:actions)" :key="key" :theme="['reject','release'].includes(key)?'default':'primary'" @click="mode=key;error='';disksDelivered=false;trafficDelivered=false">{{label}}</t-button>
      <button v-if="bindable" type="button" class="link" @click="openRecovery('bind-upstream')">补录上游单号</button>
      <button v-if="releasable" type="button" class="link danger" @click="openRecovery('resolve-release')">{{job.verifyAndStop?'查证退款并停售':'无扣款解冻退回'}}</button>
    </div>
    <form v-else @submit.prevent="submit">
      <strong>{{actions[mode]}} · {{job?'第 '+job.unitNo+' 项':money(order.amount)}}</strong>
      <template v-if="mode==='deliver'">
        <p v-if="dual">请另一位管理员复核，单管理员站点需先增设管理员</p>
        <details v-if="job.fulfilment"><summary>查看开通参数</summary><pre>{{JSON.stringify(job.fulfilment,null,2)}}</pre></details>
        <label v-if="job.trafficPackGB" class="diskCheck"><input type="checkbox" required v-model="trafficDelivered">已核实本台加购的 {{job.trafficPackGB}} GB 流量已到账</label>
        <label v-if="job.dataDiskSummary" class="diskCheck"><input type="checkbox" required v-model="disksDelivered">已核实本台数据盘全部挂载 · {{job.dataDiskSummary}}</label>
        <label>服务实例编号<input required inputmode="numeric" pattern="[1-9][0-9]*" v-model="externalId"></label>
        <label v-if="!(job.fulfilment && job.step==='待人工续费')">IP<input required maxlength="160" placeholder="请勿填写密码或密钥" v-model="address"></label>
        <label>到期时间（本地时间）<input type="datetime-local" required v-model="expires"></label>
      </template>
      <p v-if="mode==='release'">仅限确认未交付的服务，资金将退回客户余额。</p>
      <label v-if="mode==='received'">实际到账（元）<input required inputmode="decimal" v-model="received"></label>
      <label v-if="mode==='deliver'||mode==='received'">{{mode==='deliver'?'消费记录号':'转账流水号'}}<input required maxlength="80" v-model="reference"></label>
      <label v-if="mode!=='received'">处理说明<input required maxlength="200" v-model="reason"></label>
      <OperatorFields :verification="verification"/>
      <div v-if="error" role="alert">{{error}}</div>
      <div class="ops-actions"><t-button type="button" :disabled="busy" theme="default" @click="mode='';verification.reset()">取消</t-button>
        <t-button type="submit" :loading="busy">{{actions[mode]}}</t-button></div>
    </form>
  </section>
  <t-dialog v-if="recovery" visible :header="recoveryTitle" width="min(520px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="closeRecovery">
    <form class="recovery" @submit.prevent="recover">
      <div>订单 {{job.orderId||order?.id}}<br>任务 {{job.id}} · 第 {{job.unitNo}} 项</div>
      <p v-if="dual&&binding">请另一位管理员复核，单管理员站点需先增设管理员</p>
      <template v-if="binding">
        <label v-if="!releaseAt">上游单号<input v-model.trim="form.upstreamInvoice" maxlength="80" placeholder="单号和主机编号至少填写一项"></label>
        <label v-if="job.rainyun">消费记录号<input v-model.trim="form.expenseId" maxlength="80"></label>
        <label>上游主机编号<input v-model.trim="form.upstreamHost" maxlength="80" :required="form.completeDelivery||(!form.upstreamInvoice&&!form.expenseId)"></label>
        <label class="check"><input type="checkbox" v-model="form.completeDelivery">提交交付核验</label>
        <template v-if="form.completeDelivery">
          <label>主机 IP<input v-model.trim="form.hostIp" maxlength="45"></label>
          <label>主机用户名（选填）<input v-model.trim="form.hostUser" maxlength="64" placeholder="请勿填写密码或密钥"></label>
          <label>到期时间（本地时间）<input type="datetime-local" step="any" v-model="form.expiresAt"></label>
          <label v-if="job.trafficPackGB||job.status!=='manual'" class="check"><input type="checkbox" v-model="form.trafficDelivered" :required="!!job.trafficPackGB">已核实加购流量包到账（如有）</label>
          <label v-if="job.dataDiskSummary||job.status!=='manual'" class="check"><input type="checkbox" v-model="form.disksDelivered" :required="!!job.dataDiskSummary">已核实加购数据盘全部挂载（如有）</label>
        </template>
        <p v-else>仅补录凭据，恢复只读核对，不重复发起采购。</p>
      </template>
      <template v-else>
        <template v-if="releaseAt">
          <p v-if="waitForCheck" role="alert"><span>满 72 小时后可申请解冻</span> · {{localTime(releaseAt)}}</p>
          <label><span>雨云客服或官方核实编号</span><input v-model.trim="form.verificationId" required maxlength="64" pattern="[A-Za-z0-9._\/\-]+" :readonly="!!job.reviewPending?.details?.verificationId" autocomplete="off"></label>
        </template>
        <label class="check danger"><input type="checkbox" required v-model="form.confirmedNoUpstreamCharge">{{dual?'确认上游未扣款，提交双人复核':'确认上游未扣款，解冻退回客户余额'}}</label>
      </template>
      <label>核对凭证说明<textarea v-model="form.evidenceNote" required maxlength="300" rows="3" :placeholder="binding?'至少 2 个字，注明核验依据':dual?'至少 8 个字，说明未扣款的核验依据':'至少 4 个字，说明未扣款的核验依据'"></textarea></label>
      <OperatorFields :verification="verification"/>
      <div class="ops-actions"><t-button type="button" theme="default" :disabled="busy" @click="closeRecovery">取消</t-button>
        <t-button type="submit" :disabled="!binding&&waitForCheck" :theme="binding?'primary':'danger'" :loading="busy">{{binding&&form.completeDelivery?'提交交付核验':recoveryTitle}}</t-button></div>
    </form>
  </t-dialog>
</template>
<style scoped>
.rainInfo{display:grid;gap:4px;max-width:23em;white-space:normal;line-height:1.55;text-align:start;margin-bottom:6px;max-height:10em;overflow:auto}
.rainInfo b{font-weight:500;color:var(--sub)}
.manualPay form,.manualPay label{display:grid;gap:7px;min-width:0}
.manualPay{margin:12px 0}
.manualPay form{padding:14px;background:var(--soft);border-radius:9px}
.manualPay input{width:100%;min-width:0;padding:8px 10px;color:var(--ink);background:var(--surface);border:1px solid var(--stroke);border-radius:6px}
.manualPay button.link:not(.danger){color:var(--mint-solid,#007c70)}
:root[theme-mode="dark"] .manualPay button.link:not(.danger){color:var(--mint,#39C5BB)}
.manualPay.recoveryOnly{margin:0;min-width:0}
.manualPay,.recovery{--danger:#d54941;overflow-wrap:anywhere}
:root[theme-mode="dark"] .manualPay,:root[theme-mode="dark"] .recovery{--danger:#f87171}
.manualPay [role=alert],.manualPay .danger,.recovery .danger{color:var(--danger)}
.recovery,.recovery label{display:grid;grid-template-columns:minmax(0,1fr);gap:7px;min-width:0}
.recovery{max-height:70dvh;overflow:auto;gap:14px;padding:2px;color:var(--ink)}
.recovery input:not([type=checkbox]),.recovery textarea{width:100%;min-width:0;box-sizing:border-box;padding:9px;color:var(--ink);background:var(--surface);border:1px solid var(--stroke);border-radius:8px;resize:vertical}
.recovery .check{display:flex;align-items:flex-start;line-height:1.6}
.recovery .check input{flex:none;margin-top:4px;accent-color:var(--mint-solid)}
.recovery .ops-actions{justify-content:flex-end}
.recovery p{color:var(--sub)}
.manualPay .diskCheck{display:flex;align-items:center}
.manualPay .diskCheck input{width:auto}
.manualPay pre{max-height:230px;overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere}
.recovery{--td-brand-color:var(--mint-solid,#007c70);--td-brand-color-hover:var(--mint-solid,#007c70);--action-text:white}
:root[theme-mode="dark"] .recovery{--td-brand-color:var(--mint,#39C5BB);--td-brand-color-hover:var(--mint,#39C5BB);--action-text:var(--surface)}
</style>
