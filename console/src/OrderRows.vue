<script setup>
import { ref } from 'vue'
import { copy, useCloud } from './cloud'
import { time,money,orderStatus } from './model'
import PayMark from './PayMark.vue'
defineProps({rows:Array})
const c=useCloud(), expanded=ref('')
function remaining(row){
  const seconds=Math.max(0,Math.ceil((row.expiresAt-c.db.serverTime-Math.max(0,c.clock-c.updated))/1000))
  return Math.floor(seconds/60)+':'+String(seconds%60).padStart(2,'0')
}
function accent(row){
  if(row.payAllowed)return 'pending'
  if(row.status==='已支付')return 'paid'
  if(['已取消','已过期','已失效','已关闭'].includes(row.status))return 'closed'
  return 'active'
}
</script>
<template>
  <article v-for="o in rows" :key="o.id" class="orderTile" :data-state="accent(o)">
    <div class="orderName">
      <span v-if="o.recharge" class="orderSymbol"><Glyph n="Wallet"/></span>
      <span class="orderSymbol" v-else><Glyph :n="o.kind==='续费'?'History':'Server'"/></span>
      <div><h3>{{o.name}}</h3><time>{{time(o.created)}}</time></div>
    </div>
    <div class="orderAmount"><b>¥{{money(o.amount)}}</b>
    </div>
    <span class="orderState"><Glyph :n="o.payAllowed?'Time':o.status==='已支付'?'CheckCircle':'InfoCircle'"/>{{orderStatus(o.status)}}</span>
    <div class="orderSecondary">
      <span v-if="o.recharge&&o.payAllowed" class="remaining"><Glyph n="Time"/>剩余 <b>{{remaining(o)}}</b></span>
      <button class="shortNumber" :title="o.id" aria-label="复制完整订单号" @click="copy(o.id)">{{o.id.length>16?o.id.slice(0,5)+'…'+o.id.slice(-6):o.id}}<Glyph n="Copy"/></button>
    </div>
    <div class="orderActions">
      <template v-if="o.recharge">
        <button class="more" :aria-expanded="expanded===o.id" @click="expanded=expanded===o.id?'':o.id">{{expanded===o.id?'收起':'详情'}}<Glyph n="ChevronDown"/></button>
        <button v-if="o.payAllowed" class="primaryAction" @click="c.viewOrder(o)">继续支付 <Glyph n="ChevronRight"/></button>
        <button v-else-if="o.status!=='待核款'" class="repeatAction" @click="c.go('finance/flows/recharge')"><Glyph n="Refresh"/>{{o.paidAt?'再次充值':'新建充值单'}}</button>
      </template>
      <template v-else>
        <button v-if="o.payAllowed" class="more" @click="c.open('取消订单',{order:o})">取消订单</button>
        <button v-else-if="o.resourceIds?.length||o.resource" class="more" @click="c.go('all')">全部资源</button>
        <button v-else-if="c.db.desk?.plugins.support.enabled" class="more" @click="c.go('tickets/new/'+o.id)">提交工单</button>
        <button :class="o.payAllowed?'primaryAction':'repeatAction'" @click="c.viewOrder(o)">{{o.payAllowed?'去支付':'订单详情'}} <Glyph n="ChevronRight"/></button>
      </template>
    </div>
    <dl v-if="o.recharge&&expanded===o.id" class="orderSlip">
      <div><dt>订单编号</dt><dd><button aria-label="复制完整订单号" @click="copy(o.id)"><span translate="no">{{o.id}}</span><Glyph n="Copy"/></button></dd></div>
      <div><dt>支付方式</dt><dd>{{o.channel==='offline'?'人工转账':o.channel==='wechat'?'微信支付':'支付宝'}}</dd></div>
      <div><dt>创建时间</dt><dd>{{time(o.created)}}</dd></div>
      <div><dt>{{o.paidAt?'到账时间':'支付截止'}}</dt><dd>{{time(o.paidAt||o.expiresAt)}}</dd></div>
      <div v-if="o.paidAt"><dt>到账金额</dt><dd>¥{{money(o.amount)}}</dd>
        <dd><button class="link" @click="c.go('finance/flows/receipt/'+o.id)">收支明细 <Glyph n="ChevronRight"/></button></dd>
      </div>
    </dl>
  </article>
</template>
<style scoped>
.orderTile{
  display:grid;grid-template-columns:var(--order-columns);
  grid-template-areas:"name number amount state actions" "slip slip slip slip slip";gap:0 16px;align-items:center;
  --tone:var(--choice-accent);padding:15px 14px;font-size:14px;min-width:0;font-variant-numeric:tabular-nums
}
.orderTile+.orderTile{border-top:1px solid var(--edge)}
.orderTile[data-state=pending]{--tone:var(--sub)}
.orderTile[data-state=paid]{--tone:#08795f}
:global([theme-mode=dark] .orderTile[data-state=paid]){--tone:#6bdbc0}
.orderTile[data-state=closed]{--tone:var(--sub)}
.orderName,.orderActions,.remaining,.orderState,.orderSlip>div{display:flex;align-items:center;gap:8px;min-width:0}
.orderName{grid-area:name;gap:12px}
.orderName :is(svg,.orderSymbol){width:34px;height:34px;flex:none}
.orderSymbol{display:grid;place-items:center;background:var(--soft);border-radius:9px;color:var(--choice-accent)}
.orderSymbol .t-icon{width:21px;height:21px}
.orderName h3{margin:0 0 3px;font-size:16px;line-height:1.45;font-weight:600}
.orderName time{font-size:13px;color:var(--sub)}
.orderAmount{grid-area:amount;display:grid;justify-items:start;gap:5px;text-align:left}
.orderAmount b{font-size:16px;line-height:1.22;font-weight:650;letter-spacing:-.3px}
.orderState{grid-area:state;justify-self:start;font-weight:550;font-size:12px;line-height:1.35;gap:4px;padding:3px 8px;color:var(--tone);background:color-mix(in srgb,var(--tone) 9%,transparent);border-radius:6px}
.orderState .t-icon{font-size:14px}
.orderSecondary{grid-area:number;min-width:0;overflow-wrap:anywhere;color:var(--sub);font-size:13px}
.remaining{color:var(--tone);font-size:14px;gap:5px;flex-wrap:wrap}
.remaining b{font-weight:600}
.orderActions{grid-area:actions;justify-content:flex-end;flex-wrap:wrap}
.orderTile button{white-space:normal;overflow-wrap:anywhere;line-height:1.4;min-width:0}
.orderActions button{gap:4px;min-height:36px;border-radius:8px;padding:7px 12px;font-weight:550;border:1px solid var(--stroke);box-shadow:0 1px 2px #12182209}
.orderActions .primaryAction{background:var(--td-brand-color);border-color:var(--td-brand-color);color:var(--action-text)}
.orderActions .primaryAction:hover{background:var(--td-brand-color-hover)}
.orderActions .more{color:var(--sub);box-shadow:none;border-color:transparent;padding-inline:6px}
.orderActions .more[aria-expanded=true] .t-icon{transform:rotate(180deg)}
.orderActions :is(.more,.repeatAction):hover{background:var(--soft);color:var(--ink)}
.orderSlip{grid-area:slip;margin:14px 0 0;background:var(--soft);border-radius:10px;padding:14px;display:grid;gap:10px;justify-items:end}
.orderSlip>div{align-items:flex-start;justify-content:space-between;width:100%;flex-wrap:wrap}
.orderSlip dt{color:var(--sub)}
.orderSlip dd{min-width:0;margin:0;text-align:right}
.orderSlip dd button{text-align:left;font-size:13px;max-width:100%}
.orderSlip dd span{min-width:0}
@media(max-width:1130px){
  .orderTile{grid-template-columns:minmax(0,1fr) minmax(0,1fr);grid-template-areas:"name amount" "name state" "number actions" "slip slip";gap:0 10px}
  .orderAmount,.orderState{justify-self:end}
  .orderState{margin-top:4px}
  .orderSecondary,.orderActions{margin-top:10px}
  .orderTile{padding-inline:0}
}
@media(max-width:600px){
  .orderTile{padding:16px 0;grid-template-columns:minmax(0,1fr) auto;grid-template-areas:"name amount" "name state" "number actions" "slip slip";gap:0 4px}
  .orderName{gap:8px;grid-column:1/-1;width:60%}
  .orderAmount{grid-column:1/-1;justify-self:end;max-width:40%}
  .orderActions{max-width:56vw}
  .orderName h3{font-size:15px}
  .orderName time{font-size:12px}
  .orderSecondary{font-size:12px}
  .orderSecondary button{gap:3px}
  .orderActions button{padding-inline:10px;font-size:14px}
  .orderSlip{font-size:13px}
  .orderSlip>div:first-child{display:grid}
  .orderSlip dd button{font-size:12px}
}
@media(max-width:360px){
  .orderTile{grid-template-areas:"name amount" "name state" "number number" "actions actions" "slip slip"}
  .orderActions{max-width:none;justify-content:flex-end}
}
</style>
