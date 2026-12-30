<script setup>
import { ref, nextTick, onBeforeUnmount, useId } from 'vue'
defineProps({ label: String })
const id = useId()
const root = ref(null), bubble = ref(null), open = ref(false)
let pinned = false
function hide() {
  open.value = pinned = false
  document.removeEventListener('pointerdown', outside, true)
  window.removeEventListener('resize', position)
  document.removeEventListener('keydown', escape)
}
function outside(e) { if (!root.value?.contains(e.target)) hide() }
function escape(e) {
  if (e.key==='Escape') {
    e.preventDefault()
    hide()
  }
}
function position() {
  if (!open.value || !bubble.value) return
  const r = root.value.getBoundingClientRect()
  const b = bubble.value
  const pane = root.value.closest('.sheetScroll,.purchaseSettings')?.getBoundingClientRect()
  const left = (pane?.left ?? 0)+12
  const right = (pane?.right ?? innerWidth)-12
  b.style.maxWidth = (right-left)+'px'
  b.style.left = Math.round(Math.max(left-r.left, Math.min(0,right-r.left-b.offsetWidth)))+'px'
  const above = r.top-(pane?.top ?? 52)
  const below = (pane?.bottom ?? (innerHeight-100))-r.bottom
  b.classList.toggle('above', below<b.offsetHeight+10 && above>below)
}
function show() {
  if (open.value) return
  open.value = true
  nextTick(position)
  document.addEventListener('pointerdown', outside, true)
  document.addEventListener('keydown', escape)
  window.addEventListener('resize', position)
}
function toggle() {
  if (pinned) hide()
  else { pinned=true; show() }
}
onBeforeUnmount(hide)
</script>
<template>
  <span ref="root" class="priceHint" @pointerenter="$event.pointerType==='mouse' && show()" @pointerleave="!pinned && hide()">
    <button type="button" :aria-label="label+'说明'" :aria-expanded="open" :aria-describedby="open?id:undefined"
            @focus="show" @blur="hide" @click.stop="toggle"><span aria-hidden="true">!</span></button>
    <span v-if="open" ref="bubble" :id="id" class="explanation" role="tooltip"><slot/></span>
  </span>
</template>
<style scoped>
.priceHint{position:relative;display:inline-flex;vertical-align:middle;line-height:1;font-size:12px}
.priceHint button{display:grid;place-items:center;width:30px;height:30px;touch-action:manipulation;color:var(--mute)}
.priceHint button span{display:grid;place-items:center;width:15px;height:15px;border-radius:50%;border:1.4px solid currentColor;font:bold 11px/1 var(--td-font-family)}
.priceHint button:is(:hover,[aria-expanded=true]){color:var(--pick)}
.explanation{position:absolute;z-index:25;top:100%;left:0;display:block;width:min(278px,100vw - 24px);color:var(--surface);background:var(--ink);padding:11px 13px;border-radius:10px;box-shadow:0 6px 24px #121e312b;font-weight:400;line-height:1.7;text-align:left;white-space:normal;overflow-wrap:anywhere}
.explanation.above{top:auto;bottom:100%}
</style>
