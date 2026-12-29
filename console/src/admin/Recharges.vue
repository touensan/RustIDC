<script setup>
import {onMounted,ref} from 'vue'
import {api} from '../api'
import {money,time} from './model'
import TransferPlugin from './TransferPlugin.vue'
const editing=ref(false)
function saved(result){
  cfg.value.offline=result.enabled
  cfg.value.transferVersion=result.version
  message.value='已保存插件设置'
}
defineProps({online:Boolean})
const cfg=ref(null),rows=ref([]),active=ref(''),image=ref(''),receipt=ref(''),busy=ref(false),message=ref('')
async function run(action){
  if(busy.value)return
  busy.value=true
  message.value=''
  try{await action()}catch(e){message.value=e.message}finally{busy.value=false}
}
async function refresh(){
  active.value=image.value=receipt.value=''
  rows.value=await api('/admin/recharges')
}
onMounted(()=>run(async()=>{cfg.value=await api('/admin/recharge-channels');await refresh()}))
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
  if(!confirm((approve?'已核实实际收款，确认入账':'确认驳回')+' ID '+row.accountNo+' ¥'+money(row.amount)+'？'))return
  run(async()=>{
    await api('/admin/recharges/'+row.id,{approve,receipt:receipt.value})
    await refresh()
    message.value='已处理'
  })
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
    <p class="quiet">在线充值共用易支付，请先核对商户已开通对应通道。人工转账可上传收款码并自定义 HTML，按实际到账流水核款。</p>
    <h3>待核款 {{rows.length}} <button class="link" @click="run(refresh)">刷新</button></h3>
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
  </section>
</template>
<style scoped>
.channels{display:grid;min-width:0;gap:12px;padding:18px 0;border-top:1px solid var(--edge)}
fieldset,article,label{display:flex;align-items:center;gap:10px;flex-wrap:wrap;min-width:0;border:0;padding:0;overflow-wrap:anywhere}
article{border-top:1px solid var(--edge);padding:12px 0}
input[type=text]{min-width:0;max-width:100%;border:1px solid var(--stroke);border-radius:8px;padding:8px;color:inherit;background:var(--surface)}
img{display:block;width:min(100%,520px)}
</style>
