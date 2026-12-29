<script setup>
import {ref,computed,onMounted} from 'vue'
import PayMark from './PayMark.vue'
import {api,uuid,isCashierLink} from './api'
import {useCloud} from './cloud'
import {money,time} from './model'
const c=useCloud(), preset=ref(100),custom=ref(''),busy=ref(false),error=ref('')
const customField=ref(null)
const labels={alipay:'支付宝',wechat:'微信支付',offline:'人工转账'}
const channels=computed(()=>Object.keys(labels).filter(k=>c.db.rechargeChannels?.[k]))
const selected=ref('')
const channel=computed(()=>channels.value.includes(selected.value)?selected.value:channels.value[0])
onMounted(()=>{if(c.tab==='recharge')requestAnimationFrame(()=>document.getElementById('recharge')?.scrollIntoView({block:'center'}))})
let intent
const amount=computed(()=>{
  if(preset.value)return preset.value*100
  if(!/^\d{1,4}(\.\d{1,2})?$/.test(custom.value))return 0
  const [whole,fraction='']=custom.value.split('.')
  const fen=Number(whole)*100+Number(fraction.padEnd(2,'0'))
  return fen>=100&&fen<=100000?fen:0
})
async function start(){
  if(!channel.value||!amount.value||busy.value||c.db.visitor)return
  busy.value=true
  error.value=''
  if(intent?.amount!==amount.value||intent.channel!==channel.value)intent={channel:channel.value,amount:amount.value,key:uuid()}
  try{
    const data=await api('/epay/orders',{amount:intent.amount,channel:intent.channel},'POST',intent.key)
    if(!/^RIDC[a-f0-9]{28}$/.test(data.id)||data.amount!==intent.amount)throw Error('支付信息异常，请核对后重试')
    if(data.channel!==intent.channel)throw Error('付款方式异常')
    intent=null
    if(data.channel!=='offline'){
      if(!isCashierLink(data.payUrl))throw Error('支付链接异常')
      location.assign(data.payUrl)
      return
    }
    c.payment=data
    await c.refresh(false)
  }catch(e){
    if(e.status)intent=null
    error.value=e.message
  }finally{busy.value=false}
}
</script>
<template>
  <article id="recharge" class="panel centerPanel">
    <h2>充值中心</h2>
    <div class="amounts" role="group" aria-label="充值金额">
      <button v-for="yuan in [10,50,100,200,500,null]" :key="yuan" :disabled="busy" :aria-pressed="preset===yuan" @click="preset=yuan;error=''">{{yuan?'¥'+yuan:'自定义'}}</button>
    </div>
    <label v-if="!preset" ref="customField" class="customAmount">充值金额（元）<input v-model.trim="custom" :disabled="busy" inputmode="decimal" maxlength="7" placeholder="1.00 – 1000.00"/></label>
    <p v-if="!preset&&custom&&!amount" role="alert">请输入 1 至 1000 元，最多两位小数</p>
    <section class="methods">
      <h3>付款方式</h3>
      <div role="group" aria-label="付款方式">
        <button v-for="k in channels" :key="k" :disabled="busy" :aria-pressed="channel===k" @click="selected=k;error=''"><PayMark :type="k"/>{{labels[k]}}</button>
        <span v-if="!channel" class="quiet">暂无可用付款方式</span>
      </div>
    </section>
    <div class="pay-confirm"><span>到账金额 <b>¥{{money(amount)}}</b></span>
      <t-button :loading="busy" :disabled="!amount||!channel" @click="start">去支付</t-button>
    </div>
    <div v-if="error" role="alert">{{error}}</div>
    <section class="rechargeList">
      <div class="sectionHead"><h3>最近充值</h3><button class="link" @click="c.go('finance')">全部订单 <Glyph n="ChevronRight"/></button></div>
      <button v-for="o in c.recharges.slice(0,3)" :key="o.id" class="recharge" @click="c.payment=o">
        <span><b>¥{{money(o.amount)}}</b><small>{{time(o.created)}}</small></span>
        <span :class="o.payAllowed?'link':'quiet'">{{o.payAllowed?'继续支付':o.status}}<Glyph n="ChevronRight"/></span>
      </button>
      <p v-if="!c.recharges.length" class="quiet">暂无充值记录</p>
    </section>
  </article>
</template>
<style scoped>
.centerPanel{display:grid;grid-template-columns:minmax(0,1fr);gap:16px;min-width:0}
.centerPanel h2,.pay-confirm,.customAmount,.recharge,.recharge>span{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
.pay-confirm,.recharge{justify-content:space-between}
.pay-confirm b{font-size:19px}
.pay-confirm .t-button{min-width:105px;min-height:40px}
.amounts{display:grid;gap:9px;grid-template-columns:repeat(6,minmax(0,1fr));max-width:740px}
.amounts button,.customAmount input{font-size:16px;min-width:0;min-height:43px;border:1px solid var(--stroke);border-radius:9px;padding:7px;background:var(--td-bg-color-container);box-shadow:0 1px 3px #1621390a;overflow-wrap:anywhere;color:inherit}
.centerPanel button{white-space:normal;overflow-wrap:anywhere;min-width:0;max-width:100%}.amounts button{font-weight:550}
.methods h3{margin-bottom:10px;font-size:14px}
.methods div{display:flex;flex-wrap:wrap;gap:8px}
.methods button{display:flex;align-items:center;justify-content:center;gap:5px;border:1px solid var(--stroke);border-radius:9px;min-height:42px;padding:7px 12px;font-size:14px}
.methods svg{width:20px;height:20px}
@media(max-width:520px){.methods button{flex:1;padding:6px 3px;font-size:13px;gap:3px}}
.centerPanel button[aria-pressed=true]{color:var(--accent);background:var(--soft);border-color:currentColor;box-shadow:inset 0 0 0 1px}
.customAmount input{flex:1;max-width:320px}
.centerPanel [role=alert]{color:var(--td-error-color)}
.rechargeList{padding-top:14px;border-top:1px solid var(--edge)}
.recharge{width:100%;padding-block:11px;text-align:left}
.recharge+.recharge{border-top:1px solid var(--edge)}
.recharge small{color:var(--sub);font-size:13px}
@media(max-width:820px){.amounts{grid-template-columns:repeat(3,minmax(0,1fr))}.recharge>span:first-child{display:grid;gap:2px}}
</style>
