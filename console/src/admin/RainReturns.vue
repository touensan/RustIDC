<script setup>
import {onMounted,ref} from 'vue'
import {onPageRefresh} from '../pageRefresh'
import {api} from '../api'
import {money,units} from './model'
import {OperatorFields,useVerification} from './StaffDesk.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import {useView} from '../viewMode'
const view=useView()
const props=defineProps({write:Boolean,costs:Boolean})
const states={estimated:"按报价暂估",exception:"余额差异常",reviewed:"已人工核销",submitted:'已向上游提交工单',refunded:'上游已退',rejected:'上游拒绝'}
const choices=Object.entries(states).slice(3).map(([id,label])=>({id,label}))
const data=ref({}),term=ref(''),page=ref(1),err=ref(''),form=ref(null),busy=ref(false)
const verification=useVerification()
async function load(p=1){
  busy.value=true
  try{data.value=await api('/admin/refunds/query',{trialCosts:props.costs,rain:!props.costs,q:term.value,page:p,size:10});page.value=p;err.value=''}
  catch(e){err.value=e.message}finally{busy.value=false}
}
function edit(row){
  verification.reset()
  form.value={cost:row?.cost,orderId:row?.oid||'',ticket:row?.ticket||'',note:row?.note||'',status:'submitted',amount:'',existing:!!row}
}
async function submit(){
  if(!props.write||busy.value)return
  const f=form.value,amountFen=f.status==='refunded'?units(f.amount):0
  if(!props.costs&&(!f.orderId.trim()||!f.ticket.trim()||amountFen==null||f.status==='refunded'&&!amountFen))return verification.state.error='请核对订单号、工单号和实退金额'
  busy.value=true
  try{await api(props.costs?'/admin/refunds/trial-cost':'/admin/refunds/rain',{...f,amountFen,...verification.payload()});form.value=null;await load()}
  catch(e){verification.failed(e)}finally{busy.value=false}
}
onMounted(()=>load())
onPageRefresh(()=>load(page.value))
</script>
<template>
<p v-if="costs">按报价暂估。余额变化仅供核对，实际支出与报价一致时才能核销。</p>
<p v-else>这里仅登记雨云工单。向客户退款需另行审批，登记不会退订或释放实例。</p>
<form class="rdFilter" @submit.prevent="load()"><t-input v-model="term" :placeholder="costs?'订单号':'订单号或工单号'"  clearable/><t-button type="submit" variant="outline" :disabled="busy">查询</t-button><t-button v-if="write&&!costs" @click="edit()">登记工单</t-button><ViewSwitch v-if="data.items?.length" v-model="view"/></form>
<p v-if="err" role="alert">{{err}}</p>
<div v-if="data.items&&!costs" class="rdKpi"><div>上游实退<strong>{{money(data.upstream)}}</strong></div><div>客户已批退款<strong>{{money(data.customer)}}</strong></div><div>差额（上游减客户）<strong>{{money(data.upstream-data.customer)}}</strong></div></div>
<p v-if="!data.total && !busy">暂无记录</p>
<div v-if="data.items?.length" class="tableWrap" :data-view="view"><table class="rows">
<thead v-if="costs"><tr><th>订单号</th><th>暂估成本</th><th>余额旁证</th><th>备注</th><th>状态</th><th v-if="write">操作</th></tr></thead>
<thead v-else><tr><th>订单 / 工单</th><th>上游实退</th><th>客户已退</th><th>差额</th><th>备注</th><th>状态</th><th v-if="write">操作</th></tr></thead>
<tbody><tr v-for="r in data.items" :key="r.oid">
<template v-if="costs"><td class="cellTitle">{{r.oid}}</td><td data-label="暂估成本">{{money(r.cost)}}</td><td data-label="余额旁证">{{money(r.beforeFen)}} → {{money(r.afterFen)}}</td></template>
<template v-else><td class="cellTitle">{{r.oid}}<small>工单 {{r.ticket}}</small></td><td data-label="上游实退">{{money(r.amount)}}</td><td data-label="客户已退">{{money(r.customer)}}</td><td data-label="差额">{{money(r.amount-r.customer)}}</td></template>
<td data-label="备注">{{r.note||'—'}}</td>
<td class="cellState"><span class="mark" :class="{good:['reviewed','refunded'].includes(costs?r.settlement:r.state),bad:['exception','rejected'].includes(costs?r.settlement:r.state)}">{{states[costs?r.settlement:r.state]}}</span></td>
<td v-if="write" class="cellActs"><button v-if="costs&&r.settlement!=='reviewed'" class="link" @click="edit(r)">核销</button><button v-else-if="!costs&&r.state==='submitted'" class="link" @click="edit(r)">更新结果</button></td>
</tr></tbody></table></div>
<div class="rdFlex" v-if="data.total>10"><t-button :disabled="page===1||busy" @click="load(page-1)">上一页</t-button>{{page}}<t-button :disabled="page*10>=data.total||busy" @click="load(page+1)">下一页</t-button></div>
<t-dialog v-if="form" visible :header="costs?'核销试用成本':'登记雨云工单'"  width="min(460px,94vw)" :footer="false" :close-on-overlay-click="false" @close="!busy&&(form=null)">
<form class="rdForm" @submit.prevent="submit">
<label>订单号<t-input v-model="form.orderId" :disabled="form.existing"/></label>
<p v-if="costs">确认实付为 {{money(form.cost)}}，并填写核对依据。</p><template v-else><label>工单号<t-input v-model="form.ticket" :disabled="form.existing" :maxlength="80"/></label>
<ChoiceMenu v-model="form.status" label="上游状态" :choices="choices" v-slot="{item}">{{item.label}}</ChoiceMenu>
<label v-if="form.status==='refunded'">上游实退（元）<t-input v-model="form.amount" inputmode="decimal"/></label>
</template><label>内部备注<t-textarea v-model="form.note" :maxlength="300"/></label>
<OperatorFields :verification="verification"/>
<t-button type="submit" :loading="busy">保存登记</t-button>
</form>
</t-dialog>
</template>
<style scoped>
.rdFlex,.rdFilter{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
.rdFlex{justify-content:space-between}
.rdFilter{margin:14px 0}.rdFilter>:first-child{flex:1 1 240px;min-width:0}
.rdKpi{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px;margin:18px 0;color:var(--sub)}
.rdKpi>div{background:var(--soft);border-radius:10px;padding:14px;overflow-wrap:anywhere}
.rdKpi strong{display:block;color:var(--ink);font-size:21px;margin-top:6px;font-variant-numeric:tabular-nums}
.rdForm,.rdForm>label{display:grid;grid-template-columns:minmax(0,1fr);gap:8px}
.rdForm{gap:14px;max-height:68dvh;overflow:auto;padding:2px;color:var(--ink)}
@media(max-width:520px){.rdKpi{grid-template-columns:repeat(2,minmax(0,1fr));gap:6px;font-size:12px}.rdKpi>div:last-child{grid-column:1/-1}.rdKpi strong{font-size:17px}.rdFilter>:first-child{flex-basis:100%}}
</style>
