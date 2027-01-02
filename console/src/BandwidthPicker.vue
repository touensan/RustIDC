<script setup>
import { computed } from 'vue'
import PriceHint from './PriceHint.vue'

const props = defineProps({ items:Array, selected:String })
const emit = defineEmits(['change'])
const modes = computed(() => ['package','package_traffic'].flatMap(key=>{
  const plans = props.items.filter(o=>o.charge===key)
  if (!plans.length) return []
  const metered = key==='package_traffic'
  const packs = plans.some(o=>o.hardware?.packs?.length)
  const sizes = plans.map(o=>o.hardware?.traffic).filter(n=>n>0)
  const low = Math.min(...sizes), high = Math.max(...sizes)
  const quota = sizes.length ? '每台每月 '+(low===high?low:low+'–'+high)+' GB' : '每台每月含流量'
  const note = metered ? quota+(packs?'，用完可加购':'，用完限速') : '固定带宽，不限月流量'
  return [{ key, note, metered, name:!metered?'不限流量':packs?'流量叠加':'按月流量' }]
}))
</script>
<template>
  <div class="buyRow billingRow">
    <div class="billingLabel">计费方式<PriceHint label="流量计费">每款套餐的带宽和月流量不同，以套餐卡片标注为准。<template v-if="modes.some(m=>m.metered)">流量按单台计算，多台之间不合并，用完后限速。</template></PriceHint></div>
    <div class="chargePicks" role="group" aria-label="流量计费方式">
      <component :is="modes.length>1?'button':'div'" v-for="mode in modes" :key="mode.key"
        class="modeChoice" :aria-pressed="modes.length>1 ? selected===mode.key : undefined"
        @click="selected!==mode.key && emit('change',mode.key)">
        <span class="modeTitle">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7" aria-hidden="true">
            <g v-if="mode.metered">
              <path d="M3 16.5 12 21l9-4.5M3 12l9 4.5 9-4.5"/>
              <path class="detail" d="m3 7.5 9-4.5 9 4.5-9 4.5z"/>
            </g>
            <g v-else>
              <path d="M3.3 18a10 10 0 1 1 17.4 0M5 14h1.5M8 8l1 1M12 6v1.5M17.5 14H19"/>
              <path class="detail" d="m13.4 12.6 4-4"/><circle class="detail" cx="12" cy="14" r="2"/>
            </g>
          </svg>
          {{mode.name}}
        </span>
        <small>{{mode.note}}</small>
      </component>
    </div>
  </div>
</template>
<style scoped>
.billingLabel{display:flex;align-items:center;font-weight:500;align-self:start;color:var(--sub);white-space:nowrap}
.chargePicks{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px;max-width:550px}
.modeChoice{display:flex;flex-direction:column;align-items:stretch;justify-content:flex-start;gap:4px;padding:11px 14px;min-width:0;line-height:1.55;text-align:left;color:var(--ink);font-variant-numeric:tabular-nums}
button.modeChoice{border-radius:10px;border:1px solid var(--stroke);background:var(--surface);touch-action:manipulation}
button.modeChoice:hover{border-color:var(--sub)}
button.modeChoice[aria-pressed=true]{border-color:var(--rail);box-shadow:0 2px 6px #101a2d0c}
.modeTitle{font-size:14px;display:flex;align-items:center;gap:8px;font-weight:600;line-height:22px}
.modeTitle svg{width:21px;height:21px;color:var(--sub);flex:none}
.modeChoice[aria-pressed=true] .modeTitle, .modeTitle svg{color:var(--rail)}
.detail{stroke:var(--amount)}
button .modeTitle::after{content:'';margin-left:auto;border:1px solid var(--stroke);border-radius:50%;width:15px;height:15px;box-sizing:border-box;flex:none}
[aria-pressed=true] .modeTitle::after{border:5px solid var(--rail)}
button.modeChoice:focus-visible{outline:1px solid var(--focus-soft);outline-offset:2px}
small{color:var(--sub);font-size:12px}
@media(min-width:1100px){button small{padding-left:29px}}
.modeChoice:only-child{grid-column:1/-1;flex-direction:row;align-items:center;flex-wrap:wrap;gap:5px 16px;padding:4px 0}
@media(max-width:550px){
  .chargePicks{gap:8px}
  .modeChoice{padding:11px 10px;gap:3px}
  .modeTitle{gap:5px}
  .modeTitle svg{width:19px;height:19px}
  small{text-wrap:pretty}
}
@media(max-width:370px){
  .modeChoice{padding:10px 8px}
  .modeTitle{font-size:13px}
  small{font-size:11px}
}
@media(prefers-reduced-motion:no-preference){
  button.modeChoice{transition:border-color .15s,transform .12s,box-shadow .12s}
  button.modeChoice:active{transform:translateY(1px) scale(.989);box-shadow:inset 0 1px 3px #1622371a;transition-duration:.05s}
  .modeTitle::after{transition:border .16s ease-out}
}
</style>
