<script setup>
import { computed,ref } from 'vue'
import { money } from './model'
import { title, machineLabel, computeSize, selectedOptions } from './productInfo'
import { unique } from './selection'
import RegionFlag from './RegionFlag.vue'
import SystemMark from './SystemMark.vue'

const detailed=ref(false)
const props=defineProps({
  plan:Object, config:Object, form:Object, period:Object, unit:Number,
  charges:Object, count:Number, media:Object, volumes:Array, setup:Number, pack:Object,
})
const months=computed(()=>props.period?.months||({monthly:1,quarterly:3,halfyear:6,annually:12})[props.period?.code])
const term=computed(()=>months.value?months.value+' 个月':props.period?.label)
const measure=computed(()=>computeSize(props.plan).length||['rcs','rbm','rgs'].includes(props.plan.family)?'台':'份')
const qty=computed(()=>props.form.quantity)
const options=computed(()=>props.form.options)
const choice=key=>props.config?.options?.find(o=>o.key===key)?.values?.find(v=>v.id===options.value[key])?.label
const selected=computed(()=>Object.fromEntries(selectedOptions(props.config,options.value)))
const image=computed(()=>choice('os')||selected.value['系统镜像']||selected.value['操作系统'])
const subtitle=computed(()=>{
  const p=props.plan, o=options.value
  return unique([p.category,p.line!=='默认线路'&&p.line,
    o.net_out?o.net_out+' Mbps':p.hardware?.out>0?p.hardware.out+' Mbps':selected.value['带宽']]).join(' · ')
})
const items=computed(()=>{
  const {plan,unit,charges:c,media,form}=props
  const lines=[]
  function add(name,note,fen,once=false){
    const single=once || !(months.value>1)
    const math=single?'':fen%months.value===0?'¥'+money(fen/months.value)+' × '+term.value:'¥'+money(fen)+' / '+term.value
    const calc=qty.value>1?(math||'¥'+money(fen))+' × '+qty.value+' '+measure.value:math
    lines.push({name,note,calc,fen:fen*qty.value})
  }
  if(unit==null)return lines
  const split=c && c.package>0 && c.package+(c.ip||0)+(c.expansion||0)===unit
  const o=options.value
  const ip=choice('ip')||selected.value['公网 IP']
  const base=media?media.base+' GB '+media.name:o.base_disk>0?o.base_disk+' GB 系统盘':
    selected.value['系统盘'] && selected.value['系统盘']+' 系统盘'
  const extra=Number(o.add_disk_size)||0
  const address=ip && ip+(props.count?' × '+props.count:'')
  const game=o.cpu?[o.cpu+' 核',o.memory+' GB 内存',o.data_disk>0&&o.data_disk+' GB 数据盘']:[]
  const included=unique([...game,base,extra&&!c?.expansion&&'扩容 '+extra+' GB',address&&!c?.ip&&address])
  add(plan.category?plan.category+'套餐':'基础套餐',included.join(' · '),split?c.package:unit)
  if(split && c.expansion)add('系统盘扩容',(media?.name||'系统盘')+' · 增加 '+extra+' GB',c.expansion)
  if(split && c.ip)add('公网 IP',address,c.ip)
  if(props.setup)add('初装费','一次性',props.setup,true)
  form.dataDisks.forEach((disk,i)=>{
    const rate=props.volumes.find(r=>r.id===disk.kind)
    if(rate)add('数据盘 '+(i+1),rate.name+' · '+disk.gb+' GB',rate.fen*disk.gb*months.value)
  })
  if(props.pack)add('加购流量包',props.pack.gb+' GB / 台 · 一次性',props.pack.fen,true)
  return lines
})
</script>
<template>
  <section class="billPreview" :class="{detailed, many:items.length>3}" id="billDetails" aria-label="账单预览">
    <header>
      <h2>账单预览</h2><span>{{term}} × {{qty}} {{measure}}</span>
      <button v-if="items.length" type="button" class="expandCost" :aria-expanded="detailed" @click="detailed=!detailed">{{detailed?'收起':'展开计算'}}<Glyph n="ChevronDown"/></button>
    </header>
    <div class="billItem">
      <strong><RegionFlag v-if="plan.region && plan.zone" :zone="plan.zone" :region="plan.region"/>{{title(plan)}}</strong>
      <span>{{subtitle}}</span>
      <span v-if="machineLabel(plan)">{{machineLabel(plan)}}</span>
      <span v-if="image"><SystemMark :name="image"/>{{image}}</span>
    </div>
    <div v-if="items.length" class="entries">
      <div v-for="line in items" :key="line.name" class="entry">
        <span>{{line.name}}</span><b>¥{{money(line.fen)}}</b>
        <div v-if="line.note">{{line.note}}</div>
        <div v-if="line.calc">{{line.calc}}</div>
      </div>
    </div>
    <div v-else class="billPending" aria-label="费用明细加载中"><i/><i/></div>
  </section>
</template>
<style scoped>
.billPreview{min-width:0;font-size:13px;font-variant-numeric:tabular-nums;line-height:1.55;overflow-wrap:anywhere}
header,.billItem strong,.billItem span{display:flex;align-items:center;gap:8px}
header{justify-content:space-between}
header h2{font-size:16px;letter-spacing:.02em}
header span,.billItem span,.entry div{font-size:12px;color:var(--sub)}
.billItem{display:grid;gap:5px;padding:17px 0 15px;border-bottom:1px dashed var(--stroke)}
.billItem strong{font-size:15px;font-weight:600;line-height:1.5}
.billItem span:deep(:is(img,svg)){width:15px;height:15px;flex-shrink:0}
.entries{display:grid;gap:13px;padding:15px 0 2px}
.entry{display:grid;grid-template-columns:1fr auto;gap:2px 6px}
.entry>span{font-weight:550}
.entry b{font:700 14px/1.5 var(--td-font-family);font-variant-numeric:tabular-nums}
.entry div{grid-column:1/-1}
.billPending{display:grid;gap:10px;padding-top:16px}
.billPending i{background:var(--edge);height:12px;width:80%}
.billPending i+i{width:45%}
.expandCost{display:none;align-items:center;font-size:12px;gap:3px;color:var(--rail);margin-left:auto}
.expandCost[aria-expanded=true] svg{transform:rotate(180deg)}
@media(min-width:901px) and (max-height:1050px){
  header{position:sticky;top:0;background:var(--surface);z-index:2;flex-wrap:wrap}
  .billItem{gap:3px;padding:10px 0}
  .entries{gap:8px;padding:10px 0 0}
  .many header{justify-content:start}
  .many .expandCost{display:flex}
  .many:not(.detailed) .entry div{display:none}
}
@media(min-width:901px) and (max-height:835px){
  header{justify-content:start}
  .expandCost{display:flex}
  .billPreview:not(.detailed) :is(.entry div,.billItem span:nth-of-type(n+2)){display:none}
  .entries{gap:5px}
  .billItem{padding:7px 0}
}
@media(min-width:901px){
  .billPreview{min-height:0;overflow:auto;overscroll-behavior:contain}
}
@media(max-width:900px){
  .billPreview header{padding-top:7px}
  .billPreview{display:none;order:-1;flex:0 0 100%;max-height:55dvh;overflow:auto;overscroll-behavior:contain;padding:0 0 14px;border-bottom:1px solid var(--edge);margin-bottom:5px}
  .billPreview.expanded{display:block}
}
</style>
