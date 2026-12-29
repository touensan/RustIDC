<script setup>
import { computed,ref,onMounted } from 'vue'
import { api } from '../api'
import { money,time } from './model'
import { copy } from '../cloud'
const rate=ref(''),saved=ref(''),rows=ref([]),busy=ref(false),error=ref(''),notice=ref('')
const parts=computed(()=>{
  if(!/^\d{1,2}(\.\d{1,4})?$/.test(rate.value))return null
  const [whole,fraction='']=rate.value.split('.')
  // Same integer half-up calculation as the Rust backend, for a 100 yuan example.
  const divisor=1_000_000n+BigInt(whole+fraction.padEnd(4,'0'))
  const micros=(10_000n*1_000_000_000_000n+divisor/2n)/divisor
  return Number((micros+500_000n)/1_000_000n)
})
async function load(save){
  if(busy.value)return
  busy.value=true
  error.value=notice.value=''
  try{
    const data=await api('/admin/epay-fees',save?{feeRatePercent:rate.value}:undefined,save?'PATCH':'GET')
    saved.value=rate.value=data.feeRatePercent
    if(save)notice.value='已保存，仅影响新支付单'
    else rows.value=data.recent
  }catch(e){error.value=e.message}
  finally{busy.value=false}
}
onMounted(()=>load(false))
</script>
<template>
  <section class="epayFees">
    <h2>易支付通道手续费</h2>
    <p class="quiet">由平台承担。用户按原价支付，余额充值按原额到账。请与支付通道的实际费率保持一致。</p>
    <form @submit.prevent="load(true)">
      <label>通道费率 <input v-model.trim="rate" inputmode="decimal" maxlength="7" :disabled="busy||!saved" required/> %</label>
      <t-button type="submit" :disabled="busy||parts===null||rate===saved">保存费率</t-button>
      <span v-if="notice&&rate===saved" role="status">{{notice}}</span>
    </form>
    <div v-if="parts!==null" class="feeExample">
      <span>用户支付 <b>¥100.00</b></span>
      <span>通道提交金额 <b>{{money(parts)}}</b></span>
      <span>平台承担 <b>{{money(10000-parts)}}</b></span>
    </div>
    <p v-else-if="saved" role="alert">费率须小于 100%，最多四位小数</p>
    <p v-if="error" role="alert">{{error}} <button class="link" v-if="!saved" @click="load(false)">重试</button></p>
    <details v-if="rows.length">
      <summary>最近到账明细</summary>
      <div v-for="row in rows" :key="row.id" class="paidRow">
        <button :title="row.id" @click="copy(row.id)">{{time(row.paidAt)}} · {{row.id.slice(-8)}} <Glyph n="Copy"/></button>
        <span>用户支付 {{money(row.amount)}}</span><span>通道提交金额 {{money(row.gatewayAmount)}}</span>
        <b>平台承担 {{money(row.fee)}}</b>
      </div>
    </details>
  </section>
</template>
<style scoped>
.epayFees{display:grid;gap:12px;padding:20px 0;border-block:1px solid var(--edge);margin:18px 0;font-size:14px;line-height:1.6}
.epayFees form,.epayFees label,.feeExample,.paidRow{display:flex;align-items:center;gap:10px 24px;flex-wrap:wrap}
.epayFees label{gap:8px}
.epayFees input{border:1px solid var(--stroke);border-radius:8px;color:inherit;background:var(--surface);font-size:16px;width:110px;padding:8px 10px}
.epayFees p{margin:0}
.epayFees .t-button{min-height:38px}
.feeExample{background:var(--soft);padding:14px;border-radius:9px}
.feeExample b{margin-left:7px}
.paidRow{border-top:1px solid var(--edge);padding:12px 0;justify-content:space-between}
details summary{cursor:pointer;padding:7px 0}
[role=alert]{color:var(--td-error-color)}
[role=status]{color:var(--good)}
</style>
