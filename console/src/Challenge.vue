<script setup>
import { ref, computed, watch, onMounted, onBeforeUnmount, useId } from 'vue'
import { api } from './api'
const props=defineProps({purpose:String,draft:Object})
const result=defineModel()
const clip='puzzle'+useId().replace(/[^a-zA-Z0-9]/g,'')
const puzzle=ref(null),answer=ref(''),error=ref(''),loading=ref(false),checking=ref(false)
const track=ref(),handle=ref(),progress=ref(0),drag=ref(false),done=ref(false)
const sliding=computed(()=>puzzle.value?.kind==='slider')
let serial=0, pointer, offset, timer, expiry, expiresAt
const preview=props.purpose==='preview'
const guest=props.purpose==='reset'||props.purpose.startsWith('auth/')
const endpoint=guest?'/auth/challenge':'/me/challenge'
function reset(){
  clearTimeout(timer);timer=undefined
  clearTimeout(expiry)
  result.value=null
  answer.value=''
  progress.value=0
  pointer=undefined
  drag.value=done.value=checking.value=false
}
async function refresh(message=''){
  const request=++serial
  const replace=guest?(result.value?.id||puzzle.value?.id):undefined
  reset()
  expiresAt=Date.now()+119000
  loading.value=true
  error.value=message
  try{
    const next=await api(endpoint,{purpose:props.purpose,replace,...(preview?{draft:props.draft}:{})})
    if(request!==serial)return
    puzzle.value=next
    if(guest)expiry=setTimeout(()=>{
      if(request!==serial)return
      serial++
      reset()
      puzzle.value=null
      error.value='验证失败或已过期，请重新验证'
    },Math.max(0,expiresAt-Date.now()))
  }catch(e){if(request===serial){error.value=e.message;puzzle.value=null}}
  finally{if(request===serial)loading.value=false}
}
onMounted(()=>refresh())
onBeforeUnmount(()=>{serial++;clearTimeout(timer);clearTimeout(expiry)})
defineExpose({refresh})
watch(answer,value=>{
  if(preview||sliding.value)return
  result.value=puzzle.value&&value.length===puzzle.value.length?{id:puzzle.value.id,answer:value}:null
},{flush:'sync'})
async function verify(){
  if(!puzzle.value||loading.value||checking.value||done.value)return
  const request=serial
  checking.value=true
  error.value=''
  try{
    const proof=await api(endpoint+'/verify',{id:puzzle.value.id,answer:sliding.value?String(progress.value):answer.value})
    if(request!==serial)return
    result.value=proof
    done.value=true
    clearTimeout(expiry)
    expiry=setTimeout(()=>refresh(),Math.max(0,Math.min(89000,expiresAt-Date.now())))
  }catch(e){
    if(request!==serial)return
    error.value=e.message
    timer=setTimeout(()=>refresh(e.message),520)
  }finally{if(request===serial&&!timer)checking.value=false}
}
function start(event){
  if(pointer!==undefined||event.button!==0||!event.isPrimary||loading.value||checking.value||done.value)return
  pointer=event.pointerId
  drag.value=true
  offset=event.clientX-handle.value.getBoundingClientRect().left
  handle.value.setPointerCapture(pointer)
  error.value=''
}
function move(event){
  if(event.pointerId!==pointer)return
  const rect=track.value.getBoundingClientRect()
  const range=rect.width-handle.value.offsetWidth
  if(range>0)progress.value=Math.min(1000,Math.max(0,Math.round((event.clientX-rect.left-offset)*1000/range)))
}
function release(event,cancel=false){
  if(event.pointerId!==pointer)return
  if(!cancel)move(event)
  pointer=undefined
  drag.value=false
  if(cancel||progress.value<1){progress.value=0;return}
  verify()
}
function adjust(event){
  if(done.value||checking.value||loading.value)return
  if(event.key==='Enter'||event.key===' '){event.preventDefault();verify();return}
  const step=event.shiftKey?50:5
  const change={ArrowLeft:-step,ArrowRight:step,Home:-1000,End:1000}[event.key]
  if(change!==undefined){event.preventDefault();progress.value=Math.min(1000,Math.max(0,progress.value+change))}
}
</script>
<template>
  <div class="challenge" :class="{guest}" :aria-busy="loading||checking">
    <div v-if="puzzle&&sliding" class="puzzleBlock">
      <div class="puzzleScene" v-show="!done">
        <img :src="puzzle.image" alt="滑动拼图验证" draggable="false">
        <svg class="puzzlePiece" viewBox="0 0 56 56" :style="{left:progress*.08444444+'%',top:puzzle.top/1.76+'%'}" aria-hidden="true">
          <defs><clipPath :id="clip"><path d="M4 9H18a8 8 0 0 1 16 0H48V23a8 8 0 0 1 0 16V53H4V39a8 8 0 0 0 0-16Z"/></clipPath></defs>
          <image :href="puzzle.piece" width="56" height="56" :clip-path="'url(#'+clip+')'"/>
          <path d="M4 9H18a8 8 0 0 1 16 0H48V23a8 8 0 0 1 0 16V53H4V39a8 8 0 0 0 0-16Z" fill="none" stroke="white" stroke-width="1.5"/>
        </svg>
        <button type="button" class="changePuzzle" aria-label="换一张" :disabled="loading||checking" @click="refresh()"><Glyph n="Refresh"/></button>
      </div>
      <div class="puzzleRail" :class="{done,drag}" ref="track" :style="{'--progress':progress/1000}">
        <span v-if="done" role="status"><Glyph n="CheckCircle"/>验证通过</span>
        <template v-else>
          <span v-show="!drag&&!checking&&!progress">向右拖动滑块完成拼图</span>
          <span v-if="checking&&!error">验证中</span>
          <button type="button" class="puzzleHandle" ref="handle" role="slider" aria-label="向右拖动滑块完成拼图"
            :disabled="loading||checking" aria-valuemin="0" aria-valuemax="1000" :aria-valuenow="progress"
            @pointerdown="start" @pointermove="move" @pointerup="release($event)" @pointercancel="release($event,true)"
            @lostpointercapture="release($event,true)" @keydown="adjust"><Glyph n="ChevronRight"/><Glyph n="ChevronRight"/></button>
        </template>
      </div>
    </div>
    <div v-else-if="puzzle" class="codeGroup">
      <span>图形验证码</span>
      <div class="imageCode">
        <input v-model.trim="answer" :inputmode="puzzle.kind==='digits'?'numeric':'text'" autocomplete="off" autocapitalize="off" :spellcheck="false" :disabled="loading||done||checking"
          :maxlength="puzzle.length" placeholder="输入图中字符" aria-label="图形验证码" @keydown.enter="preview&&($event.preventDefault(),verify())"/>
        <button type="button" :disabled="loading" @click="refresh()" aria-label="换一张" title="换一张">
          <img :src="puzzle.image" alt="图形验证码"><Glyph n="Refresh"/>
        </button>
      </div>
      <button v-if="preview" type="button" class="link" @click="verify" :disabled="done||checking||answer.length!==puzzle.length">{{done?'验证通过':'测试验证'}}</button>
    </div>
    <span v-else-if="loading">正在加载验证码</span>
    <small v-if="purpose==='auth/register-code' || purpose==='auth/login-code'" class="sendHint">请先完成人机验证再获取邮箱验证码</small>
    <p v-if="error" role="alert">{{error}} <button v-if="!puzzle" class="link" type="button" @click="refresh()">重试</button></p>
  </div>
</template>
<style scoped>
.challenge,.codeGroup,.puzzleBlock{display:grid;grid-template-columns:minmax(0,1fr);gap:9px;min-width:0;width:100%;max-width:390px}
.challenge{font-size:14px;line-height:1.55}
.challenge p{color:var(--td-error-color);margin:0}
.imageCode{display:grid;grid-template-columns:minmax(95px,1fr) minmax(0,1.3fr);gap:10px;align-items:center}
.imageCode button{width:100%;min-width:0;gap:6px;min-height:44px}
.imageCode img{min-width:0;flex:1;max-width:calc(100% - 23px);height:44px;object-fit:contain;background:#edf3fa;border-radius:8px}
.challenge .imageCode input{width:100%;min-width:0;min-height:44px;border:1px solid var(--stroke);border-radius:8px;padding:8px;font-size:16px;background:var(--surface);color:var(--ink)}
.imageCode input::placeholder{font-size:13px}
.puzzleScene{position:relative;overflow:hidden;border-radius:11px;aspect-ratio:360/176;background:var(--soft);user-select:none}
.puzzleScene img{width:100%;display:block}
.puzzlePiece{position:absolute;width:15.55556%;filter:drop-shadow(0 1px 3px #10274699)}
.changePuzzle{position:absolute;top:7px;right:7px;width:34px;height:34px;color:#fff;background:#14263977;border-radius:50%}
.puzzleRail{position:relative;--thumb:48px;min-height:48px;display:grid;place-items:center;isolation:isolate;border-radius:10px;background:var(--soft);box-shadow:inset 0 0 0 1px var(--stroke);user-select:none;color:var(--sub)}
.puzzleRail span{display:flex;align-items:center;gap:6px;padding:9px 10px 9px 57px;text-align:center;line-height:1.4;font-size:14px}
.puzzleRail:before{content:'';position:absolute;inset:0 auto 0 0;width:calc(var(--progress) * (100% - var(--thumb)) + 24px);z-index:-1;background:color-mix(in srgb,var(--choice-accent) 15%,transparent);border-radius:10px 0 0 10px}
.puzzleHandle{position:absolute;top:0;bottom:0;left:calc(var(--progress) * (100% - var(--thumb)));width:var(--thumb);border-radius:10px;color:white;background:var(--mint-solid);gap:0;touch-action:none;cursor:grab;box-shadow:0 1px 4px #12385f33;user-select:none;-webkit-touch-callout:none}
.puzzleHandle:active{cursor:grabbing}
.puzzleHandle .t-icon{font-size:20px;pointer-events:none}
.puzzleHandle .t-icon+.t-icon{margin-left:-11px}
.puzzleRail.done{background:color-mix(in srgb,var(--good) 9%,var(--surface));color:var(--good);box-shadow:none}
.puzzleRail.done:before{display:none}.puzzleRail.done span{padding:10px}
.sendHint{color:var(--auth-muted);font-size:12px;line-height:1.5}
.guest{min-height:68px;align-content:center;color:var(--label);--surface:var(--field);--ink:var(--auth-ink);--sub:var(--auth-muted)}
.guest .codeGroup{gap:8px}
.guest .codeGroup>span{font-size:14px;line-height:20px;font-weight:600}
.guest .codeGroup>span:before{content:"*";margin-right:4px;color:#ed5157;font-weight:400}
.guest .imageCode{grid-template-columns:minmax(0,1fr) minmax(0,1.08fr)}
.guest .imageCode input{min-height:40px;height:40px;padding-inline:11px;letter-spacing:.13em}
.guest .imageCode input:focus{outline:none;border-color:var(--mint-focus);box-shadow:0 0 0 2px #168a7d16}
.guest .imageCode input::placeholder{letter-spacing:normal}
.guest .imageCode button{min-height:40px;height:40px;color:var(--auth-link);padding:0;display:flex;align-items:center}
.guest .imageCode img{height:40px}
.guest .imageCode button:hover img{box-shadow:0 0 0 1px var(--mint-focus)}
</style>
