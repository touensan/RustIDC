<script setup>
import baota from './baota.ico?inline'
import { computed } from 'vue'
const props=defineProps({name:String})
const system=computed(()=>props.name?.toLowerCase().match(/宝塔|debian|ubuntu|centos|windows|rocky|alpine|fedora|alma|arch|docker|openwrt/)?.[0])
</script>
<template>
  <img v-if="system==='宝塔'" :src="baota" alt="" width="20" height="20" style="flex:none">
  <svg v-else width="20" height="20" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" style="flex:none">
    <path v-if="system==='windows'" fill="#1682e1" d="M1 4l9-1.3v8.4H1zm10.5-1.5L23 1v10.1H11.5zM1 12.6h9V21l-9-1.5zm10.5 0H23V23l-11.5-1.7z"/>
    <path v-else-if="system==='debian'" fill="#ce164e" d="M13 23C4 21-1 8 7 3c6-4 14-.7 14 6 0 8-10 11-12 4-1-3.4 2-5.7 4.7-4.3-3.4-.5-4 3.4-2 4.7 3.6 2.5 8.6-3 5.3-7.5C14 2 7 3 5.6 9 4.4 14 7 20 13 23Z"/>
    <g v-else-if="system==='ubuntu'"><circle cx="12" cy="12" r="11.5" fill="#f05420"/><circle cx="12" cy="12" r="5.6" fill="none" stroke="white" stroke-width="2.1"/><g v-for="a in [0,120,240]" :key="a" :transform="'rotate('+a+' 12 12)'"><circle cx="4.4" cy="12" r="2.3" fill="white" stroke="#f05420"/><path stroke="#f05420" d="M16 12h4"/></g></g>
    <g v-else-if="system==='rocky'" fill="#14966e"><path d="M3 19A11 11 0 1 1 23 12L15 7Z"/><path d="M4.6 20.2 15 10l7.5 5A11 11 0 0 1 4.6 20.2Z"/></g>
    <g v-else-if="system==='centos'||system==='alma'"><path v-for="(c,i) in ['#92478d','#278ebc','#39c5bb','#79a235']" :key="i" :fill="c" :transform="'rotate('+90*i+' 12 12)'" d="M7 1h10v5l-5 5-5-5zm11 1h4v4l-4 2z"/></g>
    <g v-else-if="system==='alpine'||system==='arch'"><path fill="#19668b" d="M1 12 6.5 2h11L23 12l-5.5 10h-11Z"/><path fill="white" d="m2 15 7-8 3 4 3-3 7 8-7-5-3 3-3-4z"/></g>
    <g v-else fill="none" stroke="#587ab0" stroke-width="2"><rect x="2" y="4" width="20" height="16" rx="3"/><path d="m6 8 4 4-4 4m6-1h5"/></g>
  </svg>
</template>
