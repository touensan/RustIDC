<script setup>
import { computed } from 'vue'
import { money } from './model'
import PriceHint from './PriceHint.vue'
import { diskRule } from './productInfo'
const props=defineProps({opt:Object,disk:Object,value:String,index:Number,multiple:Boolean})
const emit=defineEmits(['change'])
// Users work in total GB. RCS accepts extra GB; game plans use absolute sizes.
const delta=computed(()=>props.opt.key==='add_disk_size')
const data=computed(()=>props.opt.key==='data_disk')
const label=computed(()=>props.index?'数据盘 '+props.index:data.value?'数据盘':'系统盘')
const min=computed(()=>delta.value?props.disk.base:props.opt.min)
const max=computed(()=>delta.value?props.disk.max:props.opt.max)
const step=computed(()=>props.opt.step||1)
const size=computed(()=>Number(props.value)+(delta.value?min.value:0))
const extra=computed(()=>size.value-min.value)
const percent=computed(()=>100*extra.value/Math.max(1,max.value-min.value)+'%')
const rule=computed(()=>delta.value?diskRule:(min.value?'此套餐至少保留 '+min.value+' GB '+label.value+'。':'未下单时可以移除选配的数据盘。'))
function update(n) {
  const offset=Math.round((Number(n)-min.value)/step.value)*step.value
  const adjusted=Math.max(min.value,Math.min(max.value,min.value+offset))
  emit('change',String(delta.value?adjusted-min.value:adjusted))
}
</script>
<template>
  <div class="diskSize">
    <div v-if="!index" class="sizeLabel">{{multiple?'容量':label}}<PriceHint :label="label+'容量'">{{rule}}<template v-if="disk?.backupFen"> 每 GB 每月含 ¥{{money(disk.backupFen)}} 备份费。</template></PriceHint></div>
    <div class="sizeBody">
      <div class="sizeTop">
        <b v-if="multiple">{{extra?'已扩容 '+extra+' GB':'基础容量 '+min+' GB'}}</b>
        <b v-else-if="delta"><Glyph n="HardDiskStorage"/>{{disk.name}}</b>
        <span v-if="!multiple && disk?.fen" class="unit">{{index?'单价':'扩容'}} ¥{{money(disk.fen)}}/GB/月</span>
        <strong v-if="index || (extra>0 && disk?.fen)">¥{{money((index?size:extra)*disk.fen)}} / 月</strong>
        <span v-else-if="delta">套餐已含</span>
      </div>
      <div class="sliderRow">
        <div v-if="max>min">
      <!-- Recreate only the native slider on a bounds change. Otherwise the
           browser can clamp the new value against the previous disk's min. -->
      <input type="range" :key="[min,max,step].join(':')" :aria-label="label+'容量'" :aria-valuetext="size+' GB'" :min="min" :max="max" :step="step" :value="size"
        :style="{'--progress':percent}" @input="update($event.target.value)">
          <div class="scale"><span>{{index?min+' GB':min?'含 '+min+' GB':'不添加'}}</span><span v-if="step>1">每档 {{step}} GB</span><span>{{max}} GB</span></div>
        </div>
      <span v-if="max>min" class="sizeStepper">
        <button type="button" :disabled="size<=min" :aria-label="'减少'+label+'容量'" @click="update(size-step)">−</button>
        <span>{{size?size+' GB':'未添加'}}</span>
        <button type="button" :disabled="size>=max" :aria-label="'增加'+label+'容量'" @click="update(size+step)">+</button>
      </span>
      <b v-else>{{size}} GB</b>
      </div>
      <p v-if="delta">开通后只能扩容，不能缩小。</p>
      <button v-else-if="data && !min && size" class="link" @click="update(0)">移除数据盘</button>
    </div>
  </div>
</template>
<style scoped>
.diskSize{min-width:0;line-height:1.55;font-variant-numeric:tabular-nums}
.diskSize:has(.sizeLabel){display:grid;grid-template-columns:subgrid}
.sizeBody{min-width:0;max-width:680px}
.sizeTop,.sizeTop b,.sizeLabel,.sizeStepper,.scale{display:flex;align-items:center}
.sizeLabel{align-self:start;color:var(--sub);font-weight:500;white-space:nowrap}
.sizeTop{flex-wrap:wrap;gap:4px 12px;min-height:30px;color:var(--sub);font-size:13px}
.sizeTop b{gap:6px;color:var(--ink);font-weight:600;font-size:14px}
.sizeTop svg{color:var(--rail);font-size:16px}
.sizeTop strong,.sizeTop>span:last-child:not(.unit){margin-left:auto}
.sizeTop strong{color:var(--amount);font-weight:600}
.sliderRow{display:grid;grid-template-columns:minmax(0,1fr) auto;gap:20px;align-items:start;margin-top:3px}
.scale{justify-content:space-between;font-size:12px;color:var(--sub)}
.diskSize p{color:var(--sub);font-size:12px;margin:6px 0 0}
.sizeStepper{border:1px solid var(--stroke);border-radius:8px;background:var(--surface);font-weight:550}
.sizeStepper button{width:33px;height:33px;font:18px/1 var(--td-font-family);color:var(--ink);touch-action:manipulation}
.sizeStepper button:active:enabled{color:var(--rail);transform:scale(.88)}
.sizeStepper button:disabled{color:var(--stroke)}
.sizeStepper span{min-width:56px;text-align:center}
.diskSize input[type=range]{appearance:none;display:block;margin:0;padding:0;width:100%;height:36px;border:0;background:transparent;cursor:pointer;touch-action:pan-y;--track:linear-gradient(to right,var(--rail) var(--progress),var(--stroke) var(--progress))}
input::-webkit-slider-runnable-track{height:4px;border-radius:4px;background:var(--track)}
input::-webkit-slider-thumb{appearance:none;box-sizing:border-box;width:18px;height:18px;border:1px solid var(--stroke);border-radius:50%;background:radial-gradient(circle,var(--rail) 2px,var(--surface) 3px);margin-top:-7px;box-shadow:0 1px 4px #0e1e3530,0 0 0 .5px #14243624}
input::-moz-range-track{height:4px;border-radius:4px;background:var(--track)}
input::-moz-range-thumb{box-sizing:border-box;width:18px;height:18px;background:radial-gradient(circle,var(--rail) 2px,var(--surface) 3px);border:1px solid var(--stroke);border-radius:50%;box-shadow:0 1px 4px #0e1e3530}
@media(forced-colors:none){
  input[type=range]:focus-visible{outline:none}
  input:focus-visible::-webkit-slider-thumb{border-color:var(--rail);box-shadow:0 0 0 4px color-mix(in srgb,var(--rail) 18%,transparent)}
  input:focus-visible::-moz-range-thumb{border-color:var(--rail);box-shadow:0 0 0 4px color-mix(in srgb,var(--rail) 18%,transparent)}
}
@media(prefers-reduced-motion:no-preference){
 input::-webkit-slider-thumb{transition:transform .14s,box-shadow .14s}
 input::-moz-range-thumb{transition:transform .14s}
 input:active::-webkit-slider-thumb{transform:scale(1.16);box-shadow:0 0 0 6px color-mix(in srgb,var(--pick) 14%,transparent)}
 input:active::-moz-range-thumb{transform:scale(1.16)}
}
@media(max-width:680px){
  .diskSize:has(.sizeLabel){display:block}
  .sliderRow{gap:12px}
  .sizeStepper span{min-width:49px}
  .sizeStepper button{width:30px}
  .sizeTop{gap:3px 8px;font-size:12px}
  .sizeTop b{font-size:13px}
  .scale span:nth-child(2):not(:last-child){display:none}
}
@media(min-width:901px) and (max-width:1130px){.scale span:nth-child(2):not(:last-child){display:none}}
</style>
