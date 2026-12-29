<script setup>
import { computed } from 'vue'
import { soldOut } from './selection'
const props = defineProps({ item:{type:Object,required:true} })
const status = computed(()=>soldOut(props.item)?'empty':props.item.stock<=5?'low':'ready')
const unit = computed(()=>!props.item.family || ['rcs','rgs','rbm'].includes(props.item.family)?'台':'份')
</script>
<template>
  <span v-if="item.stock!=null" class="stockBadge" :class="'stock-'+status">
    <template v-if="status==='empty'"><Glyph n="Time"/>暂时缺货</template>
    <template v-else>{{status==='low'?'仅剩':'有货'}} {{item.stock}} {{unit}}</template>
  </span>
</template>
<style scoped>
.stockBadge {
  display:inline-flex; align-items:center; gap:3px; white-space:nowrap; padding:2px 8px; border-radius:6px;
  color:var(--ink); font:500 13px/20px var(--label-font); vertical-align:middle;
  background:var(--surface); font-variant-numeric:tabular-nums;
}
.stock-ready{padding:2px 0}
.stock-ready::before {content:'';border-radius:50%;width:5px;height:5px;background:var(--choice-accent);margin-right:2px}
.stock-low { color:var(--warning); box-shadow:inset 0 0 0 1px color-mix(in srgb,currentColor 14%,transparent) }
.stock-empty {color:var(--sub);background:var(--surface);box-shadow:inset 0 0 0 1px var(--stroke)}
.stock-empty svg.t-icon {font-size:14px}
</style>
