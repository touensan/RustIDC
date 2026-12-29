<script setup>
import {ref,computed} from 'vue'
import {money,units} from './model'
import {api,uuid} from '../api'
const props=defineProps({order:Object,job:Object})
const emit=defineEmits(['saved'])
const mode=ref(''),password=ref(''),reference=ref(''),address=ref(''),expires=ref(''),externalId=ref(''),reason=ref(''),received=ref('')
const disksDelivered=ref(false),trafficDelivered=ref(false)
const busy=ref(false),error=ref('')
const actions=computed(()=>props.job?{deliver:'登记交付',release:'释放款项'}:{received:'确认收款',reject:'驳回申请'})
const target=computed(()=>props.job?'/admin/jobs/'+props.job.id+'/manual':'/admin/orders/'+props.order.id+'/offline')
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
    await api(target.value,{...body,password:password.value},'POST',intent.key)
    mode.value=''
    emit('saved')
  }catch(e){error.value=e.message}
  finally{password.value='';busy.value=false}
}
</script>
<template>
  <section class="manualPay">
    <div v-if="!mode" class="ops-actions">
      <t-button v-for="(label,key) in actions" :key="key" :theme="['reject','release'].includes(key)?'default':'primary'" @click="mode=key;error='';disksDelivered=false;trafficDelivered=false">{{label}}</t-button>
    </div>
    <form v-else @submit.prevent="submit">
      <strong>{{actions[mode]}} · {{job?'第 '+job.unitNo+' 项':money(order.amount)}}</strong>
      <template v-if="mode==='deliver'">
        <p>确认服务已开通后登记，提交将核销此项冻结金额。</p>
        <details v-if="job.fulfilment"><summary>查看开通参数</summary><pre>{{JSON.stringify(job.fulfilment,null,2)}}</pre></details>
        <label v-if="job.trafficPackGB" class="diskCheck"><input type="checkbox" required v-model="trafficDelivered">已核实本台加购的 {{job.trafficPackGB}} GB 流量已到账</label>
        <label v-if="job.dataDiskSummary" class="diskCheck"><input type="checkbox" required v-model="disksDelivered">已核实本台数据盘全部挂载 · {{job.dataDiskSummary}}</label>
        <label>服务实例编号<input required inputmode="numeric" pattern="[1-9][0-9]*" v-model="externalId"></label>
        <label>IP 或访问地址<input required maxlength="160" placeholder="请勿填写密码或密钥" v-model="address"></label>
        <label>到期时间（本地时间）<input type="datetime-local" required v-model="expires"></label>
      </template>
      <p v-if="mode==='release'">仅限确认未交付的服务，资金将退回客户余额。</p>
      <label v-if="mode==='received'">实际到账（元）<input required inputmode="decimal" v-model="received"></label>
      <label v-if="mode==='deliver'||mode==='received'">{{mode==='deliver'?'采购凭证编号（每项唯一）':'转账流水号'}}<input required maxlength="80" v-model="reference"></label>
      <label v-if="mode!=='received'">处理说明<input required maxlength="200" v-model="reason"></label>
      <label>管理员密码<input type="password" required autocomplete="current-password" v-model="password"></label>
      <div v-if="error" role="alert">{{error}}</div>
      <div class="ops-actions"><t-button type="button" :disabled="busy" theme="default" @click="mode='';password=''">取消</t-button>
        <t-button type="submit" :loading="busy">{{actions[mode]}}</t-button></div>
    </form>
  </section>
</template>
<style scoped>
.manualPay form,.manualPay label{display:grid;gap:7px;min-width:0}
.manualPay{margin:12px 0}
.manualPay form{padding:14px;background:var(--soft);border-radius:9px}
.manualPay input{width:100%;min-width:0;padding:8px 10px;color:var(--ink);background:var(--surface);border:1px solid var(--stroke);border-radius:6px}
.manualPay [role=alert]{color:var(--td-error-color)}
.manualPay .diskCheck{display:flex;align-items:center}
.manualPay .diskCheck input{width:auto}
.manualPay pre{max-height:230px;overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere}
</style>
