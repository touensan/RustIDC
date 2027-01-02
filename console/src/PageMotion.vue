<script>
// Keep the bottom of the viewport in range while short or async lists replace long ones.
export function reserveViewport(event){
  if(event.type==='keydown' && !['ArrowLeft','ArrowRight','Home','End'].includes(event.key))return
  if(!event.target.closest('button,input,[role="tab"]'))return
  const canvas=event.currentTarget
  canvas.style.minHeight=scrollY ? Math.ceil(innerHeight-canvas.getBoundingClientRect().top)+'px' : ''
}
</script>
<script setup>
import { onBeforeUnmount, watch } from 'vue'

// Keep the outgoing view in its last viewport position. It must not affect
// the incoming view's scroll height, trap focus or receive another click.
const props = defineProps({ path: String, panel: Boolean })
const reduce = matchMedia('(prefers-reduced-motion: reduce)')
const running = new Set()
let previous = '', backwards = false, depthChange = false
let entry = window.navigation?.currentEntry?.index
const moduleOf = path => {
  const [base,sub] = path.split('/')
  if (['account','finance'].includes(base)) return 'account'
  if (['tickets','messages','help'].includes(base)) return 'support'
  return __STAFF__ && base === 'admin' ? 'admin/'+sub : base
}
let sameModule = false, offset = 0
const level = path => {
  const [base, sub] = path.split('/')
  if (base === 'home' || !base || __STAFF__ && path === 'admin/overview') return 0
  if (base === 'order') return 4
  if (base === 'cart') return 3
  return base === 'create' || base === 'register' || (base !== 'admin' && sub) ? 2 : 1
}
watch(() => props.path, (to, from) => {
  for (const anim of running) anim.finish()
  sameModule = moduleOf(from) === moduleOf(to)
  offset = window.scrollY
  const index = window.navigation?.currentEntry?.index
  const delta = level(to) - level(from)
  backwards = index < entry || delta < 0 || (!delta && to === previous)
  depthChange = !!delta
  previous = from
  entry = index
})
onBeforeUnmount(() => { for (const anim of running) anim.cancel() })
function play(el, frames, options, done) {
  if (reduce.matches || !el.animate) return done()
  const anim = el.animate(frames, options)
  running.add(anim)
  const finish = () => { running.delete(anim); done() }
  anim.finished.then(finish, finish)
}
function leave(el, done) {
  if (!props.panel && sameModule) return done()
  const rect = el.getBoundingClientRect()
  el.inert = true
  el.setAttribute('aria-hidden', 'true')
  Object.assign(el.style, { position:'fixed', margin:'0', width:rect.width+'px',
    left:rect.left+'px', top:rect.top+'px', pointerEvents:'none', zIndex:'1' })
  const dx = (backwards ? 1 : -1) * (depthChange ? 18 : 8)
  play(el, [{opacity:1,transform:'none'},
    {opacity:0,transform:'translate3d('+dx+'px,0,0)'}],
    {duration:130,easing:'cubic-bezier(.36,0,.65,.82)',fill:'forwards'}, done)
}
function enter(el, done) {
  if (!props.panel && sameModule) {
    if (offset) el.style.minHeight = Math.ceil(offset + innerHeight - (el.getBoundingClientRect().top + scrollY))+'px'
    if (Math.abs(scrollY-offset)>1) window.scrollTo({top:offset,behavior:'instant'})
    return play(el,[{opacity:0},{opacity:1}],{duration:200,easing:'cubic-bezier(.22,1,.36,1)'},done)
  }
  if (!props.panel) window.scrollTo({top:0,behavior:'instant'})
  const dx = (backwards ? -1 : 1) * (depthChange ? 26 : 10)
  play(el, [
    {opacity:0,transform:'translate3d('+dx+'px,0,0)'},
    {opacity:1,offset:.74},
    {opacity:1,transform:'none'}
  ], {duration:depthChange?255:205,delay:36,easing:'cubic-bezier(.18,.8,.24,1)',fill:'backwards'}, done)
}
</script>
<template>
  <Transition :appear="!panel" :css="false" @enter="enter" @leave="leave"><slot /></Transition>
</template>
