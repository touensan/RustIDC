<script setup>
import { computed } from 'vue'
import { money } from './model'
import { dataDiskRule } from './productInfo'
import PriceHint from './PriceHint.vue'
import DiskSize from './DiskSize.vue'

const disks = defineModel({ type:Array, required:true })
const props = defineProps({ rates:{type:Array, required:true} })
const rateFor = kind => props.rates.find(r=>r.id===kind)
const cheapest = computed(()=>Math.min(...props.rates.map(r=>r.fen)))
function snap(rate,value) {
  const step=rate.step||1
  const stop=Math.floor((rate.max-rate.min)/step)
  return rate.min+Math.max(0,Math.min(stop,Math.round((value-rate.min)/step)))*step
}
function add() {
  if (disks.value.length>=3 || !props.rates.length) return
  const rate=props.rates[0]
  disks.value=[...disks.value,{kind:rate.id,gb:snap(rate,50)}]
}
function change(i,kind,gb) {
  const rate=rateFor(kind)
  if (!rate) return
  disks.value=disks.value.map((d,n)=>i===n?{kind,gb:snap(rate,gb)}:d)
}
</script>
<template>
  <section class="dataDisks" aria-label="独立数据盘">
    <h3>数据盘<PriceHint label="数据盘计费">{{dataDiskRule}}</PriceHint></h3>
    <div class="dataBody">
    <div class="dataHead">
      <p v-if="!rates.length">暂无可添加的数据盘</p>
      <p v-else-if="!disks.length">¥{{money(cheapest)}}/GB/月{{rates.length>1?'起':''}} · 可随主机购买或开通后添加</p>
      <p v-else>与主机同周期，开通后可扩容或删除。</p>
      <button v-if="rates.length" type="button" class="addDisk" :disabled="disks.length>=3" @click="add">
        <template v-if="disks.length<3"><span aria-hidden="true">＋</span>添加数据盘</template>
        <template v-else>已达 3 块上限</template>
      </button>
    </div>
      <div v-for="(d,i) in disks" :key="i" class="volume">
        <div class="dataHead">
          <b class="diskName"><span aria-hidden="true"><Glyph n="HardDiskStorage"/></span> 数据盘 {{i+1}}</b>
          <button type="button" class="removeDisk" :aria-label="'移除数据盘 '+(i+1)" @click="disks=disks.filter((_,n)=>n!==i)">移除</button>
        </div>
        <div class="volumeType" v-if="rates.length>1" role="group" :aria-label="'数据盘 '+(i+1)+' 类型'">
          <button v-for="r in rates" :key="r.id" type="button" :aria-pressed="r.id===d.kind" @click="change(i,r.id,d.gb)">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <g v-if="r.id.includes('ssd')"><rect x="4" y="2.5" width="16" height="19" rx="3"/><rect x="8" y="6" width="8" height="7" rx="1"/><path d="M8 17h1m3 0h4"/></g>
              <g v-else><rect x="4" y="2.5" width="16" height="19" rx="3"/><circle cx="12" cy="10" r="4.5"/><path d="m16 17-4-7m-4 8h1"/></g>
            </svg>
            {{r.name}}
          </button>
        </div>
        <span v-else class="onlyType">{{rateFor(d.kind).name}}</span>
        <DiskSize :opt="rateFor(d.kind)" :disk="rateFor(d.kind)" :index="i+1" :value="String(d.gb)" @change="gb=>change(i,d.kind,Number(gb))"/>
      </div>
    </div>
  </section>
</template>
<style scoped>
.dataBody{min-width:0;max-width:680px}
.dataDisks{grid-column:1/-1;display:grid;grid-template-columns:subgrid;border-block:1px solid var(--edge);padding-block:14px 18px;font-size:13px;font-variant-numeric:tabular-nums}
.dataHead,.dataDisks h3,.addDisk,.volumeType{display:flex;align-items:center}
.dataHead{justify-content:space-between;gap:6px;flex-wrap:wrap}
.dataDisks h3{color:var(--sub);font-weight:500;font-size:14px;align-self:start;white-space:nowrap;min-height:36px}
h3 svg{margin-right:7px;color:var(--rail);font-size:16px}
.dataDisks p{color:var(--sub);font-size:13px;line-height:1.6;margin:0}
.addDisk{height:35px;gap:4px;padding:0 12px 0 9px;border-radius:7px;background:var(--surface);color:var(--rail);border:1px solid var(--stroke);font-weight:550;box-shadow:0 1px 2px #10192d1f;touch-action:manipulation}
.addDisk span{font-size:17px}
.addDisk:enabled:active{transform:translateY(1px);opacity:.85}
.addDisk:disabled{background:var(--soft);color:var(--mute)}
.volume{margin-top:12px;padding:10px 14px 14px;border:1px solid var(--edge);border-radius:10px;background:var(--surface)}
.diskName{display:flex;align-items:center;gap:8px;font-size:14px}
.diskName span{display:inline-grid;place-items:center;width:25px;height:25px;color:var(--rail);background:var(--soft);border-radius:6px;font-size:12px;font-weight:650}
.volumeType{gap:4px;padding:4px;border-radius:8px;background:var(--soft);margin:7px 0 10px;width:fit-content;max-width:100%;flex-wrap:wrap}
.volumeType button{display:inline-flex;align-items:center;gap:6px;padding:7px 12px;color:var(--sub);font-weight:550;min-height:34px;border-radius:5px}
.volumeType button[aria-pressed=true]{color:var(--rail);background:var(--surface);box-shadow:0 1px 5px #17243b1a}
.volumeType svg{width:18px;height:18px}
.onlyType{display:block;color:var(--sub);font-weight:550}
@media(min-width:681px){
  .volume{display:grid;grid-template-columns:auto 1fr auto;align-items:center;gap:5px 16px}
  .volume>.dataHead{display:contents}
  .removeDisk{grid-column:3;grid-row:1;justify-self:end}
  .volumeType,.onlyType{grid-column:2;grid-row:1;margin:0}
  .volume .diskSize{grid-column:1/-1}
}
@media(max-width:680px){
  .dataDisks{display:block;position:relative}
  .addDisk{position:absolute;right:0;top:14px}
  .dataBody>.dataHead{margin-top:7px}
}
@media(max-width:480px){.volume{padding:7px 11px 12px}.volumeType button{padding:7px 9px}.volumeType{width:100%}.volumeType button{flex:1 1 auto;justify-content:center}}
.removeDisk{color:var(--sub);padding:8px 0 8px 8px;min-height:36px}
.removeDisk:is(:hover,:focus-visible){color:var(--amount)}
@media(prefers-reduced-motion:no-preference){.volume{animation:appear .16s ease-out}@keyframes appear{from{opacity:.3;transform:translateY(-3px)}}}
</style>
