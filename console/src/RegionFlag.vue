<script setup>
import { computed } from 'vue'
const props = defineProps({ zone: String, region: String })
const code = computed(() => {
  const region=props.region||''
  if(/日本|东京/.test(region))return 'jp'
  if(/韩国|首尔/.test(region))return 'kr'
  if(/美国|洛杉矶/.test(region))return 'us'
  if(/德国|法兰克福/.test(region))return 'de'
  if(/中国|北京|上海|浙江|江苏|湖北|重庆|广东|香港|广州|深圳|华东|华南/.test(region))return 'cn'
  const prefix=props.zone?.split('-')[0]
  return ['cn','us','de','jp','kr'].includes(prefix)?prefix:''
})
</script>
<template>
  <svg v-if="code" class="countryFlag" aria-hidden="true" viewBox="0 0 30 20">
    <g v-if="code==='cn'">
      <path fill="#de2910" d="M0 0h30v20H0z"/>
      <g fill="#ffde00">
        <path d="M5 2l1.76 5.43-4.61-3.36h5.7L3.24 7.43z"/>
        <path v-for="(at,i) in ['10 2','12 4','12 7','10 9']" :key="at" :transform="'translate('+at+') rotate('+[59,82,106,129][i]+')'" d="M0-1 .59.81-.95-.31H.95L-.59.81Z"/>
      </g>
    </g>
    <g v-else-if="code==='de'"><path fill="#171717" d="M0 0h30v7H0z"/><path fill="#d41d1d" d="M0 7h30v7H0z"/><path fill="#ffce00" d="M0 13.33h30V20H0z"/></g>
    <g v-else-if="code==='us'"><path fill="#fff" d="M0 0h30v20H0z"/><path v-for="n in 7" :key="n" fill="#b22234" :d="'M0 '+((n-1)*40/13)+'h30v1.54H0z'"/><path fill="#3c3b6e" d="M0 0h13v10.78H0z"/><path v-for="n in 5" :key="'s'+n" stroke="white" stroke-dasharray="1 1" :d="'M1 '+(n*2-1)+'h11'"/></g>
    <g v-else><path fill="#fff" d="M0 0h30v20H0z"/>
      <circle v-if="code==='jp'" fill="#bc002d" cx="15" cy="10" r="6"/>
      <g v-if="code==='kr'" transform="translate(15 10) rotate(34)">
        <circle fill="#cd2e3a" r="5"/><path fill="#0047a0" d="M-5 0A5 5 0 0 0 5 0a2.5 2.5 0 0 0-5 0 2.5 2.5 0 0 1-5 0"/>
        <g stroke="#191919" stroke-width=".76"><path d="M-10-2.5v5m1.3-5v5m1.3-5v5M10-2.5v5M8.7-2.5v5M7.4-2.5v5"/><path transform="rotate(-68)" d="M-10-2.5v5m1.3-5v5m1.3-5v5M10-2.5v5M8.7-2.5v5M7.4-2.5v5"/></g>
      </g>
    </g>
  </svg>
</template>
<style>
.countryFlag {display:inline-block;width:21px;height:14px;vertical-align:-2px;border-radius:2px;box-shadow:0 0 0 1px #8883;flex:none;margin-right:6px}
</style>
