<script setup>
import { nextTick } from 'vue'
const view = defineModel({ type: String, required: true })
const modes = [
  ['card', '卡片', 'M2 2h4.5v4.5H2zM9.5 2H14v4.5H9.5zM2 9.5h4.5V14H2zM9.5 9.5H14V14H9.5z'],
  ['list', '列表', 'M2 3h1m3 0h8M2 8h1m3 0h8M2 13h1m3 0h8'],
]
// 同页的几处列表一起切换，上方内容会变高或变矮。切换后把按钮留在原来的屏幕位置。
async function pick(mode, event) {
  const button = event.currentTarget, top = button.getBoundingClientRect().top
  let box = button.parentElement
  while (box && !(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
  box ||= document.scrollingElement
  const hold = () => { box.scrollTop += button.getBoundingClientRect().top - top }
  view.value = mode
  await nextTick()
  hold()
  requestAnimationFrame(hold)
}
</script>
<template>
  <div class="viewSwitch" role="group" aria-label="排列方式">
    <button v-for="[mode, label, path] in modes" :key="mode" type="button" :aria-pressed="view === mode" @click="pick(mode, $event)">
      <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path :d="path" /></svg><span>{{ label }}</span>
    </button>
  </div>
</template>
<style scoped>
.viewSwitch { display:inline-flex; flex:none; gap:2px; padding:3px; border-radius:9px; background:var(--soft); }
.viewSwitch button {
  display:inline-flex; flex:1; align-items:center; justify-content:center; gap:5px;
  height:28px; padding:0 10px; border:0; border-radius:7px; background:none;
  color:var(--sub); font:inherit; font-size:13px; line-height:1; white-space:nowrap; cursor:pointer;
}
.viewSwitch button:hover { color:var(--ink); }
.viewSwitch button[aria-pressed=true] { background:var(--surface); color:var(--ink); font-weight:600; box-shadow:0 1px 3px #0000001a; }
@media (pointer:coarse) { .viewSwitch button { height:32px; padding-inline:12px; } }
</style>
