<script setup>
import {computed} from 'vue'
const model=defineModel({type:String,required:true})
const props=defineProps({opt:Object})
const step=computed(()=>props.opt.step||1)
const progress=computed(()=>100*(Number(model.value)-props.opt.min)/(props.opt.max-props.opt.min)+'%')
function set(value){
  const n=Number(value)
  const {min,max}=props.opt
  if(Number.isFinite(n))model.value=String(Math.max(min,Math.min(max,min+Math.round((n-min)/step.value)*step.value)))
}
</script>
<template>
  <div class="rangeField">
    <input type="range" :aria-label="opt.label+'范围'" :min="opt.min" :max="opt.max" :step="step" :value="model" :style="{'--value':progress}" @input="set($event.target.value)">
    <div>
      <button type="button" :aria-label="'减少'+opt.label" :disabled="+model<=opt.min" @click="set(+model-step)">−</button>
      <input inputmode="numeric" :aria-label="opt.label" :value="model" @keydown.enter.prevent="$event.target.blur()" @change="set($event.target.value);$event.target.value=model">
      <span>{{opt.unit}}</span>
      <button type="button" :aria-label="'增加'+opt.label" :disabled="+model>=opt.max" @click="set(+model+step)">＋</button>
    </div>
    <small>{{opt.min}} – {{opt.max}} {{opt.unit}}<template v-if="step>1"> · 每次 {{step}} {{opt.unit}}</template></small>
  </div>
</template>
<style scoped>
.rangeField{display:grid;align-items:center;gap:0 16px;grid-template-columns:minmax(65px,1fr) max-content;max-width:620px}
.rangeField>div{display:flex;align-items:center;border:1px solid var(--stroke);border-radius:7px;background:var(--surface);font-variant-numeric:tabular-nums}
.rangeField button{width:33px;height:34px;color:var(--rail);font-size:16px}
.rangeField button:disabled{color:var(--mute)}
.rangeField input{font:inherit;text-align:center;padding:0;border:0;color:var(--ink);background:transparent;min-width:0;width:4ch;font-weight:600}
.rangeField input[type=range]{width:100%;height:32px;accent-color:var(--rail);cursor:pointer}
.rangeField span,.rangeField small{color:var(--sub);font-size:13px}
.rangeField small{grid-column:1/-1}
</style>
