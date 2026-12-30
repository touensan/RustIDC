<script setup>
import {OperatorFields,useVerification} from './StaffDesk.vue'
const verification=useVerification()
import {onMounted,ref} from 'vue'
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
    <h2>充值中心</h2>
    <fieldset v-if="cfg" :disabled="busy">
      <label><input v-model="cfg.alipay" type="checkbox" :disabled="!online"/>支付宝</label>
      <label><input v-model="cfg.wechat" type="checkbox" :disabled="!online"/>微信支付</label>
      <label><input v-model="cfg.offline" type="checkbox"/>人工转账</label>
      <button type="button" class="link" @click="editing=true">人工转账插件设置</button>
      <t-button @click="save">保存付款方式</t-button>
    </fieldset>
    <p v-if="cfg" class="quiet">在线充值共用易支付，请先核对商户已开通对应通道。人工转账可上传收款码并自定义 HTML，按实际到账流水核款。</p>
    <h3 v-if="reviewVisible">待核款 {{rows.length}} <button class="link" @click="run(refresh)">刷新</button></h3>
    <p v-if="message" role="status">{{message}}</p>
    <article v-for="row in rows" :key="row.id">
      <b>ID {{row.accountNo}} · ¥{{money(row.amount)}}</b> {{time(row.submitted)}} · {{row.id}}
      <button class="link" @click="view(row.id)">查看凭证</button>
      <template v-if="active===row.id">
        <img :src="'data:image/jpeg;base64,'+image" alt="付款截图"/>
        <input v-model.trim="receipt" type="text" placeholder="实际收款流水号" maxlength="64"/>
        <t-button :disabled="busy||receipt.length<6" @click="decide(row,true)">确认到账</t-button>
        <t-button theme="default" :disabled="busy" @click="decide(row,false)">驳回</t-button>
      </template>
    </article>
    <t-dialog v-if="review" visible :header="review.approve?'确认充值入账':'驳回充值'" width="min(440px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="!busy&&cancel()">
      <form class="reviewForm" @submit.prevent="submitReview">
        <b>ID {{review.row.accountNo}} · ¥{{money(review.row.amount)}}</b>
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
.channels{display:grid;min-width:0;gap:12px;padding:18px 0;border-top:1px solid var(--edge)}
fieldset,article,label{display:flex;align-items:center;gap:10px;flex-wrap:wrap;min-width:0;border:0;padding:0;overflow-wrap:anywhere}
article{border-top:1px solid var(--edge);padding:12px 0}
input[type=text]{min-width:0;max-width:100%;border:1px solid var(--stroke);border-radius:8px;padding:8px;color:inherit;background:var(--surface)}
img{display:block;width:min(100%,520px)}
.reviewForm{display:grid;grid-template-columns:minmax(0,1fr);gap:14px;max-height:68dvh;overflow:auto;overflow-wrap:anywhere;padding:3px}
.reviewForm>div:last-child{display:flex;flex-wrap:wrap;justify-content:flex-end;gap:10px}
</style>
