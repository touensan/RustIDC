<script setup>
import {inject,ref,watch} from 'vue'
import {onPageRefresh} from '../pageRefresh'
import {api} from '../api'
import {money} from './model'
import SectionTabs from '../SectionTabs.vue'
import {useView} from '../viewMode'

const props=defineProps({instanceId:String})
const emit=defineEmits(['saved'])
const mfa=inject('operatorMfaEnabled')
const tab=ref(0), rows=ref([]), busy=ref(false), message=ref(''), error=ref('')
const form=ref(null), view=useView()
async function load(){
  busy.value=true
  error.value=''
  rows.value=[]
  try{
    const data=await api('/admin/upgrades?status='+(tab.value?'all':'pending'))
    rows.value=props.instanceId?data.items.filter(r=>r.instanceId===props.instanceId):data.items
  }catch(e){error.value=e.message}
  finally{busy.value=false}
}
watch(tab,()=>{message.value='';load()},{immediate:true})
onPageRefresh(load)
function open(row,decision){
  form.value={row,decision,password:'',reason:'',required:mfa.value,code:'',error:''}
}
async function resolve(){
  const f=form.value
  if(busy.value||!f)return
  busy.value=true
  message.value=''
  try{
    const body={decision:f.decision,reason:f.reason,password:f.password}
    if(f.required)body.totpCode=f.code
    await api('/admin/upgrades/'+encodeURIComponent(f.row.orderId)+'/resolve',body)
    message.value=f.decision==='complete'?'已完成变更':'已驳回变更'
  }catch(e){
    if(e.status!==409||e.code!=='UPGRADE_RESOLVED'){
      if(e.code==='MFA_REQUIRED')f.required=true
      f.code=''
      f.error=e.message
      busy.value=false
      return
    }
    message.value='该订单已由其他管理员处理，请核对最新状态。'
  }
  form.value=null
  emit('saved',{message:message.value})
  if(!props.instanceId)await load()
}
</script>
<template>
  <article class="panel upgrades">
    <header><h2>升降配处理</h2><ViewSwitch v-if="rows.length" v-model="view"/></header>
    <SectionTabs :items="['待处理','全部变更']" :model-value="tab" @update:model-value="!busy && (tab=$event)"/>
    <p v-if="message" role="status">{{message}}</p>
    <p v-if="error" role="alert">{{error}}</p>
    <p v-else-if="!rows.length" class="quiet">{{busy?'正在读取…':'暂无升降配记录'}}</p>
    <div v-else class="tableWrap" :data-view="view"><table class="rows">
      <thead><tr><th>订单 / 实例</th><th>客户</th><th>配置变更</th><th>差价</th><th>剩余</th><th>状态</th><th>操作</th></tr></thead>
      <tbody><tr v-for="r in rows" :key="r.orderId">
        <td class="cellTitle">{{r.orderId}}<small>{{r.instanceId}}</small></td>
        <td data-label="客户"><div>{{r.customerName}}<small>{{r.uid}}</small></div></td>
        <td data-label="配置变更">{{r.fromPlan||r.fromOfferId}} → {{r.toPlan||r.toOfferId}}</td>
        <td data-label="差价">{{r.deltaFen<0?'退差':'补差'}} {{money(Math.abs(r.deltaFen))}}</td>
        <td data-label="剩余"><div>{{r.remainingDays}} 天<small v-if="r.reason">{{r.reason}}</small></div></td>
        <td class="cellState"><span class="mark">{{r.status}}</span></td>
        <td class="cellActs"><template v-if="['待人工处理','pending'].includes(r.status)">
          <button class="link" :disabled="busy" @click="open(r,'complete')">完成变更</button>
          <button class="link danger" :disabled="busy" @click="open(r,'reject')">驳回退差</button>
        </template></td>
      </tr></tbody>
    </table></div>
    <t-dialog v-if="form" visible :header="form.decision==='complete'?'完成变更':'驳回退差'" placement="center" width="min(440px,94vw)" :footer="false" @close="!busy && (form=null)">
      <form class="upgradeForm" @submit.prevent="resolve">
        <b>{{form.row.orderId}} · {{form.row.instanceId}}</b>
        <label>原因（选填）<textarea v-model.trim="form.reason" maxlength="240" rows="2"/></label>
        <label>管理员密码<input type="password" autocomplete="current-password" v-model="form.password" required></label>
        <label v-if="form.required">二次验证码<input name="totpCode" autocomplete="one-time-code" inputmode="numeric" pattern="[0-9]{6}" maxlength="6" required v-model="form.code"></label>
        <p v-if="form.error" role="alert">{{form.error}}</p>
        <t-button type="submit" :loading="busy">{{form.decision==='complete'?'确认完成':'确认驳回'}}</t-button>
      </form>
    </t-dialog>
  </article>
</template>
<style scoped>
.upgrades header{display:flex;align-items:center;gap:10px;flex-wrap:wrap;min-height:34px;margin-bottom:12px}
.upgrades header h2{margin-right:auto}
.upgradeForm{display:grid;gap:12px;overflow-wrap:anywhere}
.upgradeForm :is(input,textarea){display:block;width:100%;box-sizing:border-box;padding:9px;border-radius:8px;border:1px solid var(--stroke);background:var(--surface);color:var(--ink);font-size:16px}
</style>
