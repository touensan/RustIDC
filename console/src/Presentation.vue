<script setup>
import {computed} from 'vue'
import TransferGuide from './TransferGuide.vue'
const props=defineProps({offer:Object,config:Object})
const address=computed(()=>props.config?.ip||'')
const html=computed(()=>{
  const values={name:props.offer?.name,spec:props.offer?.spec,region:props.offer?.region,ip:address.value}
  return (props.config?.html||'').replace(/\{(name|spec|region|ip)\}/g,(_,key)=>String(values[key]||'').replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;').replaceAll("'",'&#39;'))
})
</script>
<template>
  <div class="presentation" @click="e=>{if(e.target.closest('a'))e.stopPropagation()}">
    <TransferGuide v-if="html" :config="{html}"/>
    <TransferGuide v-if="config?.note" :config="{html:config.note}"/>
    <a v-if="address&&/^[a-f0-9:.]+$/i.test(address)" :href="'https://www.boce.com/ping/'+encodeURIComponent(address)" target="_blank" rel="noopener noreferrer"><Glyph n="Internet"/> 拨测 IP · {{address}} ↗</a>
  </div>
</template>
<style scoped>
.presentation{font-size:14px;line-height:1.55;min-width:0;overflow-wrap:anywhere;white-space:normal;text-align:left}
.offerCard .presentation{margin:8px 13px 0}
.presentation :deep(a){position:relative;z-index:1}
a{color:var(--td-brand-color);display:inline-block;padding:6px 0}
</style>
