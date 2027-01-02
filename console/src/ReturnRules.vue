<script setup>
// What a customer gets back, in numbers first. The full wording they agree to follows.
import { computed } from 'vue'
import { money } from './model'
const props=defineProps({policy:{type:Object,required:true},paid:Number,folded:Boolean})
const fee=computed(()=>props.policy.fee>0?props.policy.fee:null)
const span=computed(()=>{
  const n=props.policy.minutes||1440
  return n%60?`${Math.floor(n/60)} 小时 ${n%60} 分钟`:`${n/60} 小时`
})
const back=computed(()=>fee.value!=null&&props.paid>fee.value?props.paid-fee.value:null)
const lines=computed(()=>(props.policy.text||'').split('\n').filter(Boolean))
</script>
<template>
  <dl class="returnRules">
    <div><dt>退订期限</dt><dd>{{span}}内（自开通起）</dd></div>
    <div><dt>折旧费</dt><dd v-if="fee!=null"><b>¥{{money(fee)}}</b><small>退订时扣除</small></dd><dd v-else>下单时显示</dd></div>
    <div v-if="back!=null"><dt>可退回</dt><dd><b>¥{{money(back)}}</b><small>按实付 ¥{{money(paid)}}</small></dd></div>
    <div v-if="policy.channel"><dt>退款去向</dt><dd>{{policy.channel==='wallet'?'账户余额':'原支付渠道'}}</dd></div>
  </dl>
  <template v-if="lines.length>1">
    <details v-if="folded" class="returnMore"><summary>查看全部规则<Glyph n="ChevronDown"/></summary>
      <ul class="returnLines"><li v-for="line in lines" :key="line">{{line}}</li></ul></details>
    <ul v-else class="returnLines"><li v-for="line in lines.slice(1)" :key="line">{{line}}</li></ul>
  </template>
</template>
<style scoped>
.returnRules{margin:0;display:grid;gap:4px;font-size:13px;line-height:1.65}
.returnRules>div{display:flex;align-items:baseline;gap:12px;padding:0;border:0}
.returnRules dt{flex:none;width:5em;color:var(--sub);font-weight:400}
.returnRules dd{margin:0;min-width:0;display:flex;flex-wrap:wrap;align-items:baseline;gap:0 8px;color:var(--ink);overflow-wrap:anywhere}
.returnRules b{font-weight:600;font-variant-numeric:tabular-nums}
.returnRules small{display:inline;margin:0;font-size:12px;color:var(--sub)}
.returnLines{margin:8px 0 0;padding-left:17px;display:grid;gap:4px;font-size:12px;line-height:1.65;color:var(--sub)}
.returnMore{margin-top:4px}
.returnMore summary{display:inline-flex;align-items:center;gap:4px;min-height:28px;cursor:pointer;color:var(--choice-accent);list-style:none}
.returnMore summary::-webkit-details-marker{display:none}
.returnMore[open] summary svg{transform:rotate(180deg)}
</style>
