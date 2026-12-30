<script setup>
import { computed, onUnmounted, ref, watch } from 'vue'
import { resolveAvatar } from './avatars'

const props=defineProps({
  avatar:[Object,Number,String], seed:String, email:String,
  size:{type:[String,Number],default:'32px'},
  alt:{type:String,default:'用户头像'},
})
const resolved=computed(()=>resolveAvatar(props.avatar,props.seed,props.email))
const diameter=computed(()=>/^\d+$/.test(props.size)?props.size+'px':props.size)
const offline=ref(!navigator.onLine)
function syncNetwork(){offline.value=!navigator.onLine}
window.addEventListener('online',syncNetwork)
window.addEventListener('offline',syncNetwork)
onUnmounted(()=>{
  window.removeEventListener('online',syncNetwork)
  window.removeEventListener('offline',syncNetwork)
})
const imageUrl=computed(()=>!offline.value && ['custom','qq'].includes(resolved.value.kind) ? resolved.value.url : '')
const imgOk=ref(false), imgErr=ref(false)
watch(imageUrl,()=>{imgOk.value=imgErr.value=false})
</script>
<template>
  <span class="userAvatar" translate="no" role="img" :aria-label="alt" :data-preset="resolved.presetId"
        :style="{width:diameter,height:diameter}">
    <img class="uaBase" :src="resolved.presetSrc" :alt="alt" draggable="false" />
    <img v-if="imageUrl && !imgErr" :key="imageUrl" class="uaPhoto" :src="imageUrl" :alt="alt"
         referrerpolicy="no-referrer" loading="lazy" draggable="false"
         :class="{ready:imgOk && !imgErr}" @load="imgOk=true" @error="imgErr=true" />
  </span>
</template>
<style scoped>
.userAvatar{position:relative;display:inline-flex;vertical-align:middle;flex:none;border-radius:50%;overflow:hidden}
.userAvatar::after{content:'';position:absolute;inset:0;border-radius:inherit;pointer-events:none;box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--ink) 8%,transparent)}
.uaBase,.uaPhoto{display:block;width:100%;height:100%;object-fit:cover}
.uaPhoto{position:absolute;inset:0;opacity:0}
.uaPhoto.ready{opacity:1;background:var(--surface)}
</style>
