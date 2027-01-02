<script setup>
import {OperatorFields,useVerification} from './StaffDesk.vue'
const verification=useVerification()
import {computed,onMounted,ref} from 'vue'
import {useView} from '../viewMode'
import {onPageRefresh} from '../pageRefresh'
import {api} from '../api'
import {money,time} from './model'
import TransferPlugin from './TransferPlugin.vue'
const editing=ref(false),review=ref()
function saved(result){
  cfg.value.offline=result.enabled
  cfg.value.transferVersion=result.version
  message.value='已保存插件设置'
}
const props=defineProps({online:Boolean,reviewAllowed:Boolean,settingsAllowed:Boolean})
const reviewVisible=ref(false)
const cfg=ref(null),rows=ref([]),active=ref(''),image=ref(''),receipt=ref(''),busy=ref(false),message=ref('')
const mode=useView(),current=computed(()=>rows.value.find(r=>r.id===active.value))
const ways=[['alipay','支付宝','在线付款，自动到账'],['wechat','微信支付','在线付款，自动到账'],['offline','人工转账','上传凭证，人工核款']]
async function run(action){
  if(busy.value)return
  busy.value=true
  message.value=''
  try{await action()}catch(e){message.value=e.message}finally{busy.value=false}
}
async function refresh(){
  active.value=image.value=receipt.value=''
  try{
    rows.value=await api('/admin/recharges')
    reviewVisible.value=true
  }catch(e){
    if(e.status!==403)throw e
    reviewVisible.value=false
    rows.value=[]
  }
}
onMounted(()=>run(async()=>{
  const results=await Promise.allSettled([
    props.reviewAllowed && refresh(),
    props.settingsAllowed && api('/admin/recharge-channels').then(v=>cfg.value=v)
  ])
  message.value=results.filter(r=>r.status==='rejected'&&r.reason.status!==403).map(r=>r.reason.message).join(' ')
}))
onPageRefresh(()=>{if(reviewVisible.value)run(refresh)})
function save(){
  run(async()=>{cfg.value=await api('/admin/recharge-channels',cfg.value,'PATCH');message.value='已保存'})
}
function view(id){
  run(async()=>{
    active.value=image.value=receipt.value=''
    image.value=(await api('/admin/recharges/'+id)).proof
    active.value=id
  })
}
function decide(row,approve){
  verification.reset()
  review.value={row,approve,receipt:receipt.value}
}
function cancel(){
  review.value=null
  verification.reset()
}
async function submitReview(){
  if(busy.value||!review.value)return
  const {row,approve,receipt}=review.value
  busy.value=true
  try{
    await api('/admin/recharges/'+row.id,{approve,receipt,...verification.payload()})
    cancel()
    rows.value=rows.value.filter(r=>r.id!==row.id)
    message.value='已处理'
    await refresh()
  }catch(e){
    if(review.value)verification.failed(e)
    else message.value='已处理，列表刷新失败。'+e.message
  }finally{busy.value=false}
}
</script>
<template>
  <section class="channels">
    <TransferPlugin v-if="editing" @saved="saved" @close="editing=false"/>
    <p v-if="message" role="status" class="ops-box">{{message}}</p>
    <template v-if="cfg">
      <div class="head"><div><h2>付款方式</h2><p class="quiet">支付宝和微信共用易支付，请先确认商户已开通对应通道。</p></div>
        <t-button :loading="busy" @click="save">保存付款方式</t-button></div>
      <div class="ways">
        <div v-for="[key,label,hint] in ways" :key="key">
          <div><b>{{label}}</b><small>{{key==='offline'||online?hint:'未配置易支付'}}</small></div>
          <button v-if="key==='offline'" type="button" class="link" @click="editing=true">设置</button>
          <t-switch v-model="cfg[key]" :aria-label="label" :disabled="busy||key!=='offline'&&!online"/>
        </div>
      </div>
    </template>
    <template v-if="reviewVisible">
      <div class="head"><h2>待核款 <small>共 {{rows.length}} 笔</small></h2><ViewSwitch v-if="rows.length" v-model="mode"/></div>
      <p v-if="!rows.length" class="none">没有等待核款的充值</p>
      <div v-else class="tableWrap" :data-view="mode"><table class="rows">
        <thead><tr><th>客户</th><th>金额</th><th>提交时间</th><th>充值单号</th><th>操作</th></tr></thead>
        <tbody><tr v-for="row in rows" :key="row.id">
          <td class="cellTitle">客户 {{row.accountNo}}</td>
          <td data-label="金额"><b>{{money(row.amount)}}</b></td>
          <td data-label="提交时间">{{time(row.submitted)}}</td>
          <td data-label="充值单号">{{row.id}}</td>
          <td class="cellActs"><button class="link" :disabled="busy" @click="view(row.id)">查看凭证并核款</button></td>
        </tr></tbody>
      </table></div>
    </template>
    <t-dialog v-if="current&&!review" visible header="核对付款凭证" width="min(520px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="active=''">
      <div class="reviewForm">
        <b>客户 {{current.accountNo}} · {{money(current.amount)}}</b>
        <img :src="'data:image/jpeg;base64,'+image" alt="付款截图"/>
        <label>实际收款流水号<input v-model.trim="receipt" type="text" placeholder="至少 6 位" maxlength="64"/></label>
        <div><t-button theme="default" variant="outline" :disabled="busy" @click="decide(current,false)">驳回</t-button>
          <t-button :disabled="busy||receipt.length<6" @click="decide(current,true)">确认到账</t-button></div>
      </div>
    </t-dialog>
    <t-dialog v-if="review" visible :header="review.approve?'确认充值入账':'驳回充值'" width="min(440px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="!busy&&cancel()">
      <form class="reviewForm" @submit.prevent="submitReview">
        <b>客户 {{review.row.accountNo}} · {{money(review.row.amount)}}</b>
        <span v-if="review.approve">请核实实际到账，收款流水号为 {{review.receipt}}</span>
        <span v-else>驳回后本次申请不会入账。</span>
        <OperatorFields :verification="verification"/>
        <div><t-button type="button" theme="default" :disabled="busy" @click="cancel">取消</t-button>
          <t-button type="submit" :theme="review.approve?'primary':'danger'" :loading="busy">{{review.approve?'确认入账':'确认驳回'}}</t-button></div>
      </form>
    </t-dialog>
  </section>
</template>
<style scoped>
.channels{display:grid;grid-template-columns:minmax(0,1fr);min-width:0;gap:14px;overflow-wrap:anywhere}
.channels :is(h2,p){margin:0}
.channels h2{font-size:16px}
.channels h2 small{margin-left:4px;font-size:12px;font-weight:400;color:var(--mute)}
.head{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:10px 16px}
.head>div:first-child{flex:1 1 220px;min-width:0}
.head p{margin-top:4px;font-size:13px}
.ways{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(230px,100%),1fr));gap:12px;margin-bottom:10px}
.ways>div{display:flex;align-items:center;gap:12px;min-width:0;padding:14px 16px;border:1px solid var(--stroke);border-radius:14px}
.ways>div>div:first-child{flex:1;min-width:0}
.ways b{font-weight:600}
.ways small{display:block;margin-top:2px;font-size:12px;color:var(--sub)}
.none{padding:28px 16px;border-radius:10px;text-align:center;color:var(--sub);background:var(--soft)}
label{display:grid;gap:6px;min-width:0}
input[type=text]{box-sizing:border-box;width:100%;min-width:0;border:1px solid var(--stroke);border-radius:8px;padding:9px 11px;color:inherit;background:var(--surface);font-size:16px}
img{display:block;width:100%;max-height:46dvh;object-fit:contain;border-radius:10px;background:var(--soft)}
.reviewForm{display:grid;grid-template-columns:minmax(0,1fr);gap:14px;max-height:68dvh;overflow:auto;overflow-wrap:anywhere;padding:3px}
.reviewForm>div:last-child{display:flex;flex-wrap:wrap;justify-content:flex-end;gap:10px}
</style>
