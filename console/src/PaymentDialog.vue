<script setup>
import { ref,computed,onMounted,onUnmounted } from 'vue'
import { QRCode } from 'tdesign-vue-next'
import { api, isCashierLink } from './api'
import { useCloud,copy } from './cloud'
import { money,time } from './model'
import Transfer from "./Transfer.vue"
import PayMark from './PayMark.vue'
const c=useCloud(), box=ref(), qr=ref(false), busy=ref(false), error=ref('')
const order=c.payment
const manual=order.channel==='offline', wechat=order.channel==='wechat'
const pending=ref(order.review==='pending')
const link=ref(order.payUrl?order:null)
const paid=ref(!!order.paidAt)
const now=ref(Date.now())
const left=computed(()=>Math.max(0,Math.ceil(((link.value?.expiresAt||order.expiresAt)-now.value)/1000)))
const countdown=computed(()=>Math.floor(left.value/60)+':'+String(left.value%60).padStart(2,'0'))
let timer,poll,disposed=false,offset=0
function close(){c.payment=null}
function apply(data){
  if(data.id!==order.id||data.amount!==order.amount||!isCashierLink(data.payUrl)
    || !Number.isSafeInteger(data.expiresAt)||!Number.isSafeInteger(data.serverTime))throw Error('支付信息异常，请核对后重试')
  offset=data.serverTime-Date.now()
  now.value=data.serverTime
  link.value=data
}
async function check(){
  try{
    const result=await api('/epay/orders/'+order.id)
    if(disposed)return
    if(result.paid){
      paid.value=true
      await c.refresh(false)
      return
    }
  }catch{ /* Keep the same link on a temporary polling error. */ }
  if(!disposed&&left.value)poll=setTimeout(check,3000)
}
onMounted(async()=>{
  box.value.showModal()
  if(paid.value||pending.value||['已关闭','已驳回'].includes(order.status))return
  if(manual){
    offset=order.serverTime?order.serverTime-Date.now():(c.db.serverTime-c.updated)
    now.value=Date.now()+offset
    timer=setInterval(()=>now.value=Date.now()+offset,500)
    return
  }
  busy.value=true
  try{
    apply(order.payUrl?order:await api('/epay/orders/'+order.id+'/resume',{}))
    if(disposed)return
    timer=setInterval(()=>now.value=Date.now()+offset,500)
    poll=setTimeout(check,2500)
  }catch(e){link.value=null;error.value=e.message;await c.refresh(false)}
  finally{busy.value=false}
})
onUnmounted(()=>{disposed=true;clearInterval(timer);clearTimeout(poll)})
</script>
<template>
  <dialog ref="box" class="payBox" aria-labelledby="payTitle" @cancel.prevent="close">
    <div class="sectionHead"><h2 id="payTitle"><PayMark :type="order.channel||'alipay'"/>{{order.orderId?'支付宝付款':manual?'人工转账':'账户充值'}}</h2><button aria-label="关闭" @click="close">×</button></div>
    <strong>¥{{money(order.amount)}}</strong>
    <p v-if="busy">正在读取支付信息</p>
    <p v-else-if="paid" class="positive">已支付</p>
    <p v-else-if="pending">待核款，预计提交后 24 小时内到账，请勿重复转账。</p>
    <p v-else-if="order.status==='已驳回'">已驳回，请联系平台核实转账。</p>
    <template v-else-if="manual&&left">
      <p class="quiet">提交剩余时间 <b>{{countdown}}</b></p>
      <Transfer :id="order.id" @sent="pending=true"/>
    </template>
    <p v-else-if="error" role="alert">{{error}}</p>
    <template v-else-if="link && left">
      <p class="quiet">支付剩余时间 <b>{{countdown}}</b></p>
      <div v-if="qr" class="scan"><QRCode :value="link.payUrl" color="#111827" bg-color="#ffffff" :size="200" borderless/><p>{{wechat?'使用微信扫码':'使用支付宝扫码'}}</p></div>
      <div class="actions">
        <t-button theme="default" variant="outline" @click="qr=!qr">{{qr?'收起二维码':'显示二维码'}}</t-button>
        <a :href="link.payUrl" rel="noreferrer">{{wechat?'前往微信支付':'前往支付宝'}}</a>
      </div>
    </template>
    <p v-else>订单已关闭，如已付款请联系平台核实</p>
    <footer><span v-if="order.created">{{time(order.created)}}</span><button aria-label="复制编号" @click="copy(order.id)">{{order.id}} <Glyph n="Copy"/></button></footer>
  </dialog>
</template>
<style scoped>
.payBox{width:min(410px,92vw);margin:auto;padding:22px;border:1px solid var(--edge);background:var(--td-bg-color-container);color:inherit;border-radius:17px;text-align:center;box-shadow:0 12px 48px #0e1c3633;overflow-wrap:anywhere}
.payBox::backdrop{background:#121c3366}
.payBox h2,.payBox .actions{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
.payBox .sectionHead button{margin-left:auto;font-size:24px;width:32px}
.payBox strong{display:block;font-size:31px;margin:20px auto 6px}
.payBox .actions{margin-top:20px}
.actions>*{flex:1 1 135px;min-height:44px;display:grid;place-items:center}
.actions a{background:#1368ce;color:white;border-radius:8px;font-weight:600;padding:8px}
.scan{margin:14px auto;display:grid;justify-items:center;gap:6px;padding:12px;width:fit-content;background:white;border-radius:12px;color:#213650}
footer{display:grid;gap:5px;border-top:1px solid var(--edge);padding-top:13px;margin-top:18px;color:var(--sub);font-size:13px}
</style>
