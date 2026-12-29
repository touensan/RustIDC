<script setup>
import {ref,computed,onMounted,onUnmounted} from 'vue'
import {api} from './api'
import {useCloud} from './cloud'
import {money,time} from './model'
import PayMark from './PayMark.vue'
const props=defineProps({order:Object})
const c=useCloud()
const locked=computed(()=>props.order.status==='支付宝待付')
const reviewing=computed(()=>props.order.status==='待核款')
const method=ref(reviewing.value||!c.db.alipay?'offline':'alipay')
const busy=ref(false),error=ref(''),now=ref(Date.now())
let timer
onMounted(()=>{timer=setInterval(()=>now.value=Date.now(),1000)})
onUnmounted(()=>clearInterval(timer))
const expired=computed(()=>props.order.expires<=now.value)
const channels=computed(()=>[
  {id:'alipay',title:'支付宝',hint:c.db.alipay?'在线支付':'暂不可用',disabled:!c.db.alipay},
  {id:'wechat',title:'微信支付',hint:'暂未开放',disabled:true},
  {id:'offline',title:'人工转账',hint:'线下核款',disabled:locked.value},
])
const canPay=computed(()=>!busy.value&&!c.busy&&!expired.value&&props.order.payAllowed&&!channels.value.find(i=>i.id===method.value)?.disabled)
async function submit(){
  if(!canPay.value||c.db.visitor)return
  const {id,amount}=props.order
  busy.value=true
  error.value=''
  try{
    if(method.value==='offline'){
      await api('/orders/'+encodeURIComponent(id)+'/offline',{})
      await c.refresh(false)
      return
    }
    const data=await api('/orders/'+encodeURIComponent(id)+'/alipay',{})
    const url=new URL(data.payUrl)
    if(data.orderId!==id||data.amount!==amount||!/^RIDC[a-f0-9]{28}$/.test(data.id)||url.protocol!=='https:')throw Error('支付信息不符，请刷新订单')
    c.payment=data
    await c.refresh(false)
  }catch(e){error.value=e.message; await c.refresh(false)}
  finally{busy.value=false}
}
</script>
<template>
  <section class="cashier">
    <p v-if="expired" role="status">支付时限已过，请刷新订单。若已转账，请联系工作人员核对。</p>
    <template v-else-if="reviewing">
      <h3><PayMark type="offline"/>等待人工核款</h3>
      <p>{{c.db.funding || '请提交工单联系财务获取收款信息，转账备注订单编号。'}} 请在 {{time(order.expires)}} 前联系财务核款。</p>
      <p>转账后请提交凭证，核款完成后安排开通。请勿重复付款。</p>
      <t-button v-if="c.db.desk?.plugins.support.enabled" block @click="c.go('tickets/new/'+order.id)">联系财务 · 提交凭证</t-button>
      <button class="link" @click="c.open('取消订单',{order})">尚未转账，取消申请</button>
    </template>
    <template v-else>
      <h3>支付方式</h3>
      <div class="channels" role="group" aria-label="支付方式">
        <button type="button" v-for="ch in channels" :key="ch.id" :disabled="ch.disabled||busy" :aria-pressed="method===ch.id" @click="method=ch.id;error=''">
          <PayMark :type="ch.id"/><b>{{ch.title}}</b><span>{{ch.hint}}</span>
          <Glyph v-if="method===ch.id" n="CheckCircle"/>
        </button>
      </div>
      <p v-if="method==='offline'">申请后请联系财务，凭订单号转账。核款后安排开通。</p>
      <p v-else-if="locked || c.tab==='return'">正在等待到账确认。已支付请勿重复付款。订单失效后到账的款项将转入账户余额。</p>
      <p v-else>请于 {{time(order.expires)}} 前付款。到账后安排人工开通，未能交付的款项退至账户余额。</p>
      <t-button block :disabled="!canPay" :loading="busy" @click="submit">{{method==='offline'?'申请线下付款':(locked?'继续支付':'支付宝付款')+' ¥'+money(order.amount)}}</t-button>
      <button v-if="!locked && c.db.balance>=order.amount" class="link" :disabled="busy" @click="c.open('支付订单',{order})">使用账户余额支付</button>
    </template>
    <p v-if="error" role="alert">{{error}}</p>
  </section>
</template>
<style scoped>
.cashier{display:grid;gap:12px;padding:12px 0}
.cashier h3,.channels button{display:flex;align-items:center;gap:10px}
.cashier h3{font-size:15px}
.channels{border:1px solid var(--stroke);border-radius:10px;overflow:hidden}
.channels button{width:100%;padding:12px;text-align:left;min-height:55px;box-shadow:inset 3px 0 transparent}
.channels button+button{border-top:1px solid var(--edge)}
.channels b{font-weight:550;font-size:14px}
.channels button[aria-pressed=true]{box-shadow:inset 3px 0 var(--rail);background:var(--soft)}
.channels button:disabled{color:var(--sub);cursor:not-allowed}
.channels button span{font-size:12px;color:var(--sub);margin-left:auto}
.channels button .t-icon{color:var(--rail)}
.cashier p{color:var(--sub);font-size:13px;line-height:1.75;white-space:pre-line;overflow-wrap:anywhere}
.cashier [role=alert]{color:var(--td-error-color)}
</style>
