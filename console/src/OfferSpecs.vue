<script setup>
import { computed } from 'vue'
import { specParts } from './productInfo'
const props = defineProps({ spec: String })
const icons = [
  [/(核|线程)$/, 'Server'], [/内存$/, 'Layers'], [/(硬盘|系统盘|数据盘)$/, 'HardDiskStorage'],
  [/Mbps$/i, 'Dashboard'], [/流量$/, 'ChartLine'], [/显存$/, 'Desktop']
]
const parts = computed(() => specParts(props.spec).map(text => ({
  text, icon: icons.find(([pattern]) => pattern.test(text))?.[1]
})))
</script>
<template>
  <span v-if="parts.length" class="planSpecs offerSpecs">
    <span v-for="(part,i) in parts" :key="i" :class="{longSpec:part.text.length>16}">
      <Glyph v-if="part.icon" :n="part.icon" aria-hidden="true"/>
      {{part.icon==='Server'?'CPU ':part.icon==='Dashboard'?'带宽 ':''}}{{part.text}}
    </span>
  </span>
</template>
