<script setup>
import { localizedMatch } from "./i18n"
import { computed,ref,watch,nextTick,useId } from 'vue'
const props=defineProps({choices:Array,modelValue:[String,Number],label:String,search:String,kind:String,disabled:Boolean})
const emit=defineEmits(['update:modelValue'])
const open=ref(false),query=ref(''),toggle=ref(),listId=useId()
const current=computed(()=>props.choices.find(v=>v.id===props.modelValue))
const results=computed(()=>props.choices.filter(v=>localizedMatch(v.label,query.value)))
const root=ref(),menu=ref(),scroller=ref(),above=ref(false),room=ref(300)
function close(restore=true){
  open.value=false
  query.value=''
  if(restore)toggle.value?.focus({preventScroll:true})
}
function choose(v){
  close()
  emit('update:modelValue',v.id)
}
async function navigate(event){
  if(!['ArrowDown','ArrowUp'].includes(event.key))return
  event.preventDefault()
  open.value=true
  await nextTick()
  if(!menu.value)return
  const items=Array.from(menu.value.querySelectorAll('input,button:enabled'))
  if(!items.length)return
  const i=items.indexOf(event.target),delta=event.key==='ArrowDown'?1:-1
  const next=items[i<0?(delta===1?0:items.length-1):(i+delta+items.length)%items.length]
  next.focus({preventScroll:true})
  const box=scroller.value
  const bounds=box.getBoundingClientRect(), item=next.getBoundingClientRect()
  if(next.tagName==='INPUT')box.scrollTop=0
  else if(item.top<bounds.top)box.scrollTop+=item.top-bounds.top
  else if(item.bottom>bounds.bottom)box.scrollTop+=item.bottom-bounds.bottom
}
function position(){
  if(!toggle.value)return
  const rect=toggle.value.getBoundingClientRect()
  const viewport=window.visualViewport
  const top=viewport?.offsetTop||0
  const height=viewport?.height||innerHeight
  const dock=document.querySelector('.configuring .configActions')
  const footer=matchMedia('(max-width:900px)').matches ? dock?.offsetHeight||70 : 0
  let upper=top+60, lower=height+top-footer-12
  for(let parent=root.value.parentElement;parent&&parent!==document.body;parent=parent.parentElement){
    if(getComputedStyle(parent).overflowY==='visible')continue
    const box=parent.getBoundingClientRect()
    upper=Math.max(upper,box.top+9)
    lower=Math.min(lower,box.bottom-9)
  }
  const up=rect.top-upper, down=lower-rect.bottom
  above.value=down<260 && up>down
  room.value=Math.max(0,Math.min(300,Math.floor(above.value?up:down)))
}
function outside(event){if(!root.value?.contains(event.target))close(false)}
watch(()=>props.disabled,disabled=>{if(disabled)close(false)})
watch(open,(visible,_,cleanup)=>{
  if(!visible)return
  position()
  const listeners=[[window,'scroll',position],[window,'resize',position],[window.visualViewport,'resize',position],
    [document,'pointerdown',outside],[document,'focusin',outside]]
  listeners.forEach(([el,event,handler])=>el?.addEventListener(event,handler,true))
  cleanup(()=>listeners.forEach(([el,event,handler])=>el?.removeEventListener(event,handler,true)))
})
</script>
<template>
  <div ref="root" class="choiceMenu" :class="[kind,{open}]" @keydown.esc.prevent="close()" @keydown="navigate">
    <div v-if="kind==='routes' && choices.length===1" class="onlyRoute"><slot :item="choices[0]" :trigger="true"/></div>
    <button v-else ref="toggle" type="button" class="choiceTrigger" :class="{selectedSystem:kind==='systems'}"
      :aria-label="label+'，'+(current?.label||'请选择')" :aria-controls="open?listId:undefined"
      :disabled="disabled" :aria-expanded="open" @click="open?close():open=true">
      <slot v-if="current" :item="current" :trigger="true"/><span v-else>请选择</span>
      <Glyph n="ChevronDown" class="menuArrow"/>
    </button>
    <div v-if="open" :id="listId" ref="menu" class="choiceList" role="group" :aria-label="label"
      :class="{above,systemList:kind==='systems'}" :style="{maxHeight:room+'px'}">
      <input v-if="search && choices.length>7" type="search" :placeholder="search" :aria-label="search" v-model="query">
      <div ref="scroller" class="choiceOptions">
        <button v-for="v in results" :key="v.id" type="button" :disabled="v.disabled" :aria-pressed="modelValue===v.id" @click="choose(v)">
          <slot :item="v" :trigger="false"/><Glyph v-if="modelValue===v.id" :n="kind==='pageSize'?'Check':'CheckCircle'" class="menuTick"/>
        </button>
        <p v-if="!results.length">未找到匹配项</p>
      </div>
    </div>
  </div>
</template>
<style scoped>
.choiceMenu{position:relative;min-width:0}
.choiceMenu.systems{width:min(420px,100%)}
.choiceMenu button{width:100%;text-align:left;display:flex;align-items:center;justify-content:flex-start;white-space:normal;gap:10px;min-height:42px;padding:8px 12px;line-height:1.55;overflow-wrap:anywhere}
.choiceMenu .choiceTrigger{border:1px solid var(--stroke);border-radius:7px;background:var(--surface);font-weight:550}
.choiceMenu .menuArrow,.choiceMenu .menuTick{margin-left:auto;flex:none;color:var(--rail);font-size:16px}
.choiceMenu .choiceTrigger:is(:focus-visible,[aria-expanded=true]){outline:none;border-color:var(--rail);box-shadow:0 0 0 2px color-mix(in srgb,var(--rail) 14%,transparent)}
.choiceTrigger[aria-expanded=true] .menuArrow{transform:rotate(180deg)}
.choiceList.above{top:auto;bottom:calc(100% + 5px)}
.choiceList{position:absolute;inset-inline:0;top:calc(100% + 5px);z-index:15;border:1px solid var(--stroke);border-radius:9px;display:flex;flex-direction:column;overflow:hidden;padding:0;background:var(--surface);box-shadow:0 6px 22px #13254b1e}
.choiceList input{flex:none;width:100%;height:42px;padding:0 12px;border:0;border-bottom:1px solid var(--edge);background:var(--surface);color:var(--ink);font:inherit}
.choiceList input:focus{outline:none;box-shadow:inset 0 -1px var(--focus-soft)}
.choiceOptions{flex:1 1 auto;min-height:0;overflow-y:auto;overscroll-behavior:contain;padding:5px;scrollbar-width:thin}
.choiceList button:focus-visible{outline-offset:-3px}
.choiceList button:enabled:is(:hover,[aria-pressed=true]){background:var(--soft);color:var(--rail)}
.choiceList p{padding:10px}
.choiceMenu:is(.routes,.models) .choiceList button+button{border-top:1px solid var(--edge)}
.choiceMenu:is(.routes,.models) .choiceList button:not([aria-pressed=true]){padding-right:38px}
.choiceMenu.pageSize{flex:0 0 106px}
.pageSize button{min-height:34px;padding:6px 9px;gap:4px;line-height:20px;white-space:nowrap;touch-action:manipulation}
.pageSize .choiceTrigger{font-weight:500;box-shadow:0 1px 2px #1424410a}
.pageSize .choiceTrigger:enabled:hover{border-color:var(--rail)}
.pageSize .choiceTrigger:disabled{color:var(--mute);cursor:default}
.pageSize .menuArrow{color:var(--sub)}
.pageSize.open .menuArrow{color:var(--rail)}
.pageSize .choiceList{inset-inline:auto 0;min-width:118px;border-color:var(--edge);box-shadow:var(--panel-shadow),0 8px 22px #13254b14}
.pageSize .choiceList button{border-radius:5px}
.pageSize .choiceList button[aria-pressed=true]{color:var(--rail);background:var(--soft)}
@media(pointer:coarse){.pageSize button{min-height:40px}}
.models .choiceTrigger{border:0;border-radius:4px;padding:3px 0;min-height:33px;font-size:13px;font-weight:500;gap:5px;color:var(--sub);background:none}
.models .choiceTrigger:is(:focus-visible,[aria-expanded=true]){box-shadow:none;color:var(--rail)}
.models .choiceTrigger:focus-visible{outline:1px solid var(--focus-soft);outline-offset:3px}
.models .choiceTrigger:hover{color:var(--rail)}
.models .menuArrow{margin-left:-3px;font-size:14px}
.models .choiceList{inset-inline:-8px}
.models .choiceList button{padding-block:10px;font-size:13px}
.models .choiceList button:disabled{color:var(--sub);opacity:1;cursor:not-allowed;background:var(--soft)}
</style>
