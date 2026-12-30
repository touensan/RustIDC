<script setup>
import { ref, watch, onMounted } from 'vue'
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
function reveal(i){
  const bar=nav.value, tab=bar?.children[i]
  if(!tab)return
  const offset=tab.getBoundingClientRect().left-bar.getBoundingClientRect().left
  bar.scrollLeft+=Math.min(0,offset-5)+Math.max(0,offset+tab.offsetWidth+5-bar.offsetWidth)
}
onMounted(()=>reveal(selected.value))
watch(selected,reveal,{flush:'post'})
</script>
<template>
  <div ref="nav" role="tablist" aria-label="切换分区" class="sectionTabs" @keydown="move">
    <button v-for="(label,i) in items" :key="label" type="button" role="tab" :aria-selected="selected===i" :tabindex="selected===i?0:-1" @click="selected=i">{{label}}</button>
  </div>
</template>
<style scoped>
.sectionTabs {
  display:flex;
  position:sticky;
  top:0;
  z-index:3;
  flex:none;
  margin-bottom:14px;
  scrollbar-width:none;
}
.sectionTabs button { flex:1 0 auto; min-height:36px; font-size:14px }
@media(prefers-reduced-motion:no-preference){.sectionTabs{scroll-behavior:smooth}
.sectionTabs button{transition-property:background-color,box-shadow,color;transition-duration:200ms;transition-timing-function:cubic-bezier(.22,1,.36,1)}}
@media(max-width:540px){.sectionTabs button{padding-inline:9px;font-size:13px}}
</style>
