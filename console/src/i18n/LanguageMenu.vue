<script setup>
import { ref, nextTick } from 'vue'
import { locale,selectLanguage } from './index'
import { languages } from './languages'

defineProps({floating:Boolean})
const flags=import.meta.glob('./flags/*.svg',{import:'default',eager:true})
const trigger=ref(), panel=ref(), active=ref(false), busy=ref(false), failed=ref(false)
async function open() {
  failed.value=false
  const rect=trigger.value.getBoundingClientRect()
  panel.value.style.setProperty('--offset',Math.max(14,document.documentElement.clientWidth-rect.right)+'px')
  panel.value.showModal()
  active.value=true
  await nextTick()
  panel.value.querySelector('[aria-pressed=true]')?.focus({preventScroll:true})
}
async function choose(item) {
  if(busy.value) return
  failed.value=false
  busy.value=true
  try {
    if(item!==locale.value) await selectLanguage(item)
    panel.value.close()
  } catch { failed.value=true }
  finally { busy.value=false }
}
function outside(e) {
  if(e.target!==panel.value) return
  const {left,right,top,bottom}=panel.value.getBoundingClientRect()
  if(e.clientX<left||e.clientX>right||e.clientY<top||e.clientY>bottom) panel.value.close()
}
function move(e){
  const step={ArrowLeft:-1,ArrowRight:1,ArrowUp:-2,ArrowDown:2}[e.key]
  if(!step) return
  const items=Array.from(panel.value.querySelectorAll('[aria-pressed]'))
  e.preventDefault()
  items[(items.indexOf(e.target)+step+items.length)%items.length].focus()
}
</script>
<template>
  <button ref="trigger" type="button" class="languageTrigger" :class="{floating}" :title="locale.title" :aria-label="locale.title"
    aria-haspopup="dialog" :aria-expanded="active" translate="no" @click="open">
    <Glyph n="Internet"/><span>{{locale.label}}</span><Glyph n="ChevronDown"/>
  </button>
  <Teleport to="body">
    <dialog ref="panel" class="languagePanel" translate="no" :aria-label="locale.title" :aria-busy="busy"
      @click="outside" @keydown="move" @cancel="busy && $event.preventDefault()" @close="active=false">
      <header><Glyph n="Internet"/><strong>{{locale.title}}</strong>
        <button type="button" :disabled="busy" aria-label="Close" @click="panel.close()">
          <svg width="17" height="17" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1.8"><path d="M4 4L16 16M4 16L16 4"/></svg>
        </button>
      </header>
      <div class="languageGrid">
        <button v-for="l in languages" :key="l.key" type="button" :lang="l.tag" :aria-pressed="locale===l"
          :aria-disabled="busy" @click="choose(l)">
          <img :src="flags['./flags/'+l.flag+'.svg']" width="24" height="18" alt="">
          <span>{{l.label}}</span><Glyph v-if="locale===l" n="Check"/>
        </button>
      </div>
      <p v-if="failed" role="alert">无法加载语言包 · Could not load this language. Please try again.</p>
    </dialog>
  </Teleport>
</template>
<style scoped>
.languageTrigger,.languagePanel header,.languagePanel button{display:flex;align-items:center;gap:8px;color:var(--ink);white-space:nowrap}
.languageTrigger{justify-content:center;height:32px;gap:5px;font-size:13px}
.languageTrigger.floating{position:absolute;top:15px;right:18px;padding:0 10px;background:var(--surface);border:1px solid var(--edge);border-radius:8px;box-shadow:var(--panel-shadow)}
.languageTrigger svg.t-icon{font-size:18px}
.languageTrigger svg.t-icon:last-child{font-size:14px;color:var(--sub)}
.languageTrigger:hover,.languageTrigger[aria-expanded=true]{color:var(--choice-accent)}
.languagePanel{position:fixed;inset:56px var(--offset) auto auto;margin:0;width:min(380px,100vw - 24px);max-width:100%;
  max-height:calc(100dvh - 74px);padding:10px;border:1px solid var(--stroke);border-radius:18px;color:var(--ink);
  background:color-mix(in srgb,var(--surface) 92%,transparent);backdrop-filter:blur(22px) saturate(135%);
  box-shadow:0 18px 56px #091a3824,0 3px 12px #091a3814;overscroll-behavior:contain}
.languagePanel::backdrop{background:#0b152310}
.languagePanel header{padding:3px 5px 10px 10px;border-bottom:1px solid var(--edge);margin-bottom:7px;gap:10px;font-size:16px}
.languagePanel header>svg{color:var(--choice-accent);font-size:20px}
.languagePanel header button{margin-left:auto;justify-content:center;width:30px;height:30px;border-radius:8px;color:var(--sub)}
.languageGrid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:3px 6px}
.languageGrid button{justify-content:flex-start;min-height:44px;padding:8px 10px;gap:10px;border-radius:10px;font-size:15px;line-height:1.4;font-weight:500}
.languageGrid img{border-radius:4px;box-shadow:0 0 0 1px #28364b14,0 1px 3px #1624451c}
.languageGrid svg{margin-left:auto;font-size:17px}
.languagePanel button:hover{background:var(--soft)}
.languageGrid button[aria-pressed=true]{color:var(--choice-accent);background:color-mix(in srgb,currentColor 10%,transparent);font-weight:600}
.languagePanel p{color:var(--warning);margin:10px;font-size:13px}
@media(max-width:1370px){.top .languageTrigger span,.top .languageTrigger svg.t-icon:last-child{display:none}.top .languageTrigger{width:26px}}
@media(max-width:650px){
 .languagePanel{inset:auto 0 max(12px,env(safe-area-inset-bottom));margin-inline:auto;padding:8px}
 .languageGrid{gap:4px}.languageGrid button{font-size:14px;gap:7px;padding:8px;min-height:48px}
}
@media(max-width:355px){.languageGrid button{font-size:13px;gap:5px;padding:6px}.languageGrid img{width:20px;height:15px}}
</style>
