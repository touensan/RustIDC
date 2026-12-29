<script setup>
defineProps({name:String})
const glyph={edit:'Edit',transfer:'Share',extend:'Time',reset:'LockOn',permissions:'Secured',resolve:'CheckCircle',sync:'Refresh',ticket:'Service',disk:'HardDiskStorage',access:'Terminal',traffic:'ChartLine',renew:'Time'}
const paths={
 start:'M7 4 20 12 7 20Z',
 stop:'M12 2v10 M6.4 5.7a9 9 0 1 0 11.2 0',
 reboot:'M4 10a8 8 0 1 1 1 7 M4 4v6h6',
 ssh:'M13 11a5 5 0 1 0-1-4L3 16v5h5v-3h3v-3l3-3 M17 7h.1'
}
</script>
<template>
  <span class="actionIcon" aria-hidden="true">
    <svg v-if="paths[name]" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path :d="paths[name]"/></svg>
    <Glyph v-else :n="glyph[name]"/>
  </span>
</template>
<style scoped>
.actionIcon{display:inline-flex;vertical-align:middle;align-items:center;justify-content:center;width:16px;height:16px;margin-right:6px;flex:none}
.actionIcon :deep(svg){height:16px;width:16px;font-size:16px}
</style>
