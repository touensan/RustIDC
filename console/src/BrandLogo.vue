<script setup>
import { onMounted, onUnmounted, ref } from 'vue'
const props = defineProps({ full: Boolean })
const art = __LOGO__
const root = document.documentElement, key = 'rustidc-logo-intro', moving = ref(false)
let timer
// The opening animation plays once per browser session, shared with the public pages.
try {
  if (art && !sessionStorage.getItem(key)) {
    sessionStorage.setItem(key, '1')
    moving.value = true
    root.classList.add('logoIntro')
  }
} catch {}
const stop = () => { clearTimeout(timer); if (moving.value) root.classList.remove('logoIntro'); moving.value = false }
onMounted(() => { if (moving.value) timer = setTimeout(stop, 3200) })
onUnmounted(stop)
if (art && !document.getElementById('logo-css')) {
  const style = document.createElement('style')
  style.id = 'logo-css'
  style.textContent = art.css
  document.head.append(style)
}
</script>

<template>
  <em v-if="art" class="logoArt" :class="{ logoMove: moving, full: props.full }" v-html="props.full ? art.full : art.compact"></em>
  <slot v-else />
</template>

<style>
.logoArt { display: block; flex: none; font-style: normal; line-height: 0; }
.logoArt svg { display: block; width: auto; height: 32px; }
.logoArt.full svg { height: 74px; }
.top .brand:has(.logoArt) { width: auto; flex: none; }
@media (max-width: 650px) { .top .logoArt svg { height: 27px; } }
@media (max-width: 380px) { .top .logoArt svg { height: 23px; } }
</style>
