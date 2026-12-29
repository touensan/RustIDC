<script setup>
import { ref, watch, nextTick } from 'vue'
const props=defineProps({items:{type:Array,required:true}})
const selected=defineModel({type:Number,default:0})
const nav=ref()
function move(e){
  const n=props.items.length
  const to={ArrowLeft:(selected.value+n-1)%n,ArrowRight:(selected.value+1)%n,Home:0,End:n-1}[e.key]
  if(to===undefined)return
  e.preventDefault()
  selected.value=to
  nav.value.children[to].focus({preventScroll:true})
}
watch(selected,async i=>{
  await nextTick()
  const bar=nav.value, tab=bar?.children[i]
  if(!tab)return
  const offset=tab.getBoundingClientRect().left-bar.getBoundingClientRect().left
  bar.scrollLeft+=Math.min(0,offset)+Math.max(0,offset+tab.offsetWidth-bar.clientWidth)
})
</script>
<template>
  <div ref="nav" role="group" aria-label="切换分区" class="sectionTabs" @keydown="move">
    <button v-for="(label,i) in items" :key="label" type="button" :aria-pressed="selected===i" @click="selected=i">{{label}}</button>
  </div>
</template>
<style scoped>
.sectionTabs{display:flex;position:sticky;top:0;z-index:3;flex:none;min-width:0;max-width:100%;overflow-x:auto;scrollbar-width:thin;background:var(--surface);border-bottom:1px solid var(--edge);margin-bottom:14px}
.sectionTabs button{flex:1 0 auto;white-space:nowrap;min-height:42px;padding:8px 14px;color:var(--sub);border-bottom:2px solid transparent;font-size:14px}
.sectionTabs button:hover{background:var(--soft)}
.sectionTabs button[aria-pressed=true]{color:var(--ink);font-weight:600;background:var(--soft);border-color:var(--mint-line);border-radius:7px 7px 0 0}
@media(max-width:540px){.sectionTabs button{padding-inline:9px;font-size:13px}}
</style>
