<script setup>
import { computed, ref, watch, onBeforeUnmount } from 'vue'
import ChoiceMenu from './ChoiceMenu.vue'
const props=defineProps({total:{type:Number,required:true},disabled:Boolean,compact:Boolean,sizes:{type:Array,default:()=>[10,20,50,100]}})
const page=defineModel('page',{type:Number,required:true})
const size=defineModel('size',{type:Number,required:true})
const sizeOptions=computed(()=>props.sizes.map(id=>({id,label:id+' 条 / 页'})))
const emit=defineEmits(['turn'])
const last=computed(()=>Math.max(1,Math.ceil(props.total/size.value)))
const draft=ref('')
const numbers=computed(()=>{
  const max=last.value, start=Math.max(2,Math.min(max-3,page.value-1))
  const list=[1]
  if(start>2) list.push('before')
  for(let n=start;n<=Math.min(max-1,start+2);n++)list.push(n)
  if(start+3<max)list.push('after')
  if(max>1)list.push(max)
  return list
})
// Reserve the outgoing rows before Vue swaps them. A short last page must
// not clamp the viewport (including a scrollable drawer) to a new bottom.
const rows=ref(null), space=ref(null)
let observer
function release(){
  observer?.disconnect()
  space.value=null
}
function reserve(){
  if(!rows.value)return
  const {height,top,width}=rows.value.getBoundingClientRect()
  if(!height)return
  // When the list starts off screen, keep the remaining items by the pager.
  space.value={minHeight:height+'px',alignContent:top<0?'end':'start'}
  observer?.disconnect()
  observer=new ResizeObserver(([entry])=>{
    if(Math.abs(entry.contentRect.width-width)>1)release()
  })
  observer.observe(rows.value)
}
watch(()=>props.total, release)
onBeforeUnmount(release)
function move(value) {
  if(props.disabled) return
  const to=Math.min(last.value,Math.max(1,Math.trunc(Number(value))||page.value))
  draft.value=''
  if(to===page.value)return
  reserve()
  page.value=to
  emit('turn',to)
}
function resize(value) {
  if(props.disabled || size.value===value)return
  // A new page size establishes its own grid height. Only page turns
  // within the same size need to reserve space for a short last page.
  release()
  size.value=value
  page.value=1
  emit('turn',1)
}
watch([last,page,()=>props.disabled],()=>{
  draft.value=''
  if(!props.disabled && page.value>last.value){
    page.value=last.value
    emit('turn',last.value)
  }
})
</script>
<template>
  <div ref="rows" class="pageRows" :style="space"><slot/></div>
  <nav v-if="total>0 && (!compact || total>Math.min(...sizes))" aria-label="分页" class="paging">
    <div class="pageBar">
      <span class="pageCount" aria-live="polite">{{(page-1)*size+1}}–{{Math.min(page*size,total)}} <span>共 {{total}} 条</span></span>
      <ChoiceMenu kind="pageSize" label="每页条数" :choices="sizeOptions" :model-value="size" :disabled="disabled"
        @update:model-value="resize" v-slot="{item}"><span>{{item.label}}</span></ChoiceMenu>
      <div v-if="last>1" class="pageSteps">
        <button type="button" aria-label="上一页" :disabled="disabled||page<=1" @click="move(page-1)"><Glyph n="ChevronLeft"/></button>
        <template v-for="n in numbers" :key="n">
          <button type="button" v-if="typeof n==='number'" :disabled="disabled" :aria-label="'第 '+n+' 页'" :aria-current="page===n?'page':undefined" @click="move(n)">{{n}}</button>
          <button type="button" v-else :aria-label="n==='before'?'向前五页':'向后五页'" :disabled="disabled" @click="move(page+(n==='before'?-5:5))">…</button>
        </template>
        <button type="button" aria-label="下一页" :disabled="disabled||page>=last" @click="move(page+1)"><Glyph n="ChevronRight"/></button>
      </div>
      <div v-if="last>1" class="pageJump">
        <label>前往 <input v-model="draft" inputmode="numeric" :placeholder="String(page)" aria-label="跳转页码" maxlength="7" :disabled="disabled" @keydown.enter.prevent="move(draft)" @keydown.esc="draft=''"> 页</label>
        <button type="button" aria-label="确认跳页" :disabled="disabled||!/^\d+$/.test(draft)" @click="move(draft)">跳转</button>
      </div>
    </div>
  </nav>
</template>
<style scoped>
.pageRows,.paging{overflow-anchor:none}
.pageRows{display:flow-root;min-width:0}
.paging{--rail:var(--choice-accent);container-type:inline-size;width:100%;margin-top:16px;min-width:0;color:var(--ink);font-variant-numeric:tabular-nums}
.paging:has(.pageSize.open){position:relative;z-index:16}
.pageBar,.pageSteps,.pageJump,.pageJump label{display:flex;align-items:center}
.pageBar{border-top:1px solid var(--edge);padding-top:14px;justify-content:flex-end;gap:10px 14px;flex-wrap:wrap;font:500 13px/20px var(--label-font)}
.pageCount{margin-right:auto;white-space:nowrap}
.pageCount span{color:var(--sub);margin-left:4px}
.pageSteps{gap:3px}
.pageJump,.pageJump label{gap:6px;white-space:nowrap}
.pageBar button,.pageBar input{font:inherit;color:inherit;height:34px;background:var(--surface);border:1px solid var(--stroke);border-radius:6px;text-align:center}
.pageBar button{display:inline-grid;place-items:center;min-width:32px;padding:0 6px;touch-action:manipulation}
.pageSteps button:not(:first-child,:last-child){border-color:transparent}
.pageSteps button[aria-current]{background:var(--ink);color:var(--surface)}
.pageBar button:disabled{color:var(--mute);background:var(--soft);cursor:default}
.pageBar button:enabled:not([aria-current]):hover{background:var(--soft);color:var(--rail)}
.pageBar button:enabled:active{transform:translateY(1px)}
.pageBar input{width:46px;padding:0 3px}
@container(max-width:680px){
  .pageSteps{order:4;justify-content:center;flex-basis:100%}
  .pageBar{gap:10px}
  .pageSteps button{min-width:36px;height:36px}
}
@container(max-width:420px){
  .pageBar{justify-content:space-between}
  .pageSteps{order:2;gap:2px}
  .pageSteps button{min-width:min(10.3cqw,38px);padding:0 4px}
  .pageJump{order:3;justify-content:flex-end;width:100%}
  .pageJump button{padding:0 12px}
}
</style>
