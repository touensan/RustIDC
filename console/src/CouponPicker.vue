<script setup>
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { api } from './api'
import { useCloud } from './cloud'
import { money } from './model'

const props=defineProps({modelValue:Object,subtotalFen:Number,listSubtotalFen:Number,disabled:Boolean})
const emit=defineEmits(['update:modelValue','checking'])
const c=useCloud()
const owner=computed(()=>c.db.visitor||c.sandbox?null:c.db.account)
const items=ref([]),code=ref(''),error=ref(''),busy=ref(false)
const blocked=computed(()=>!owner.value || props.disabled || !props.subtotalFen || busy.value)
let version=0
function reset(){
  version++
  error.value=''
  busy.value=false
  emit('checking',false)
  emit('update:modelValue',null)
}
function clear(){
  code.value=''
  reset()
}
watch(owner,async (id,_,cleanup)=>{
  let stale=false
  cleanup(()=>{stale=true})
  items.value=[]
  clear()
  if(!id)return
  try {
    const data=await api('/coupons')
    if(!stale)items.value=data.items||[]
  }catch(e){if(!stale)error.value=e.message}
},{immediate:true})
watch([()=>props.subtotalFen,()=>props.listSubtotalFen],()=>{
  const applied=props.modelValue || busy.value
  reset()
  if(applied)error.value='金额已变化，请重新核验优惠码'
},{flush:'sync'})
onBeforeUnmount(()=>{version++;emit('checking',false)})
async function apply(value){
  if(blocked.value || !value.trim())return
  reset()
  const token=version
  code.value=value.trim()
  busy.value=true
  emit('checking',true)
  try {
    const {code:accepted,title,discountFen,payableFen}=await api('/coupons/preview',{
      code:code.value,subtotalFen:props.subtotalFen,listSubtotalFen:props.listSubtotalFen,
    })
    if(token!==version)return
    if(!accepted || !Number.isSafeInteger(discountFen) || discountFen<=0 || payableFen!==props.subtotalFen-discountFen || payableFen<1)
      throw Error('优惠金额已变化，请重新核验')
    code.value=accepted
    emit('update:modelValue',{code:accepted,title,discountFen,payableFen})
  }catch(e){if(token===version)error.value=e.message}
  finally{if(token===version){busy.value=false;emit('checking',false)}}
}
</script>
<template>
  <section v-if="owner" class="couponPicker" aria-label="优惠券">
    <div v-if="items.length" class="chips">
      <button v-for="item in items" :key="item.id" type="button" :disabled="blocked"
        :aria-pressed="modelValue?.code===item.code" @click="apply(item.code)">
        {{item.title}} · 满 ¥{{money(item.minOrderFen)}}
      </button>
    </div>
    <div class="couponLine">
      <t-input :model-value="code" :disabled="disabled || busy" :maxlength="32" aria-label="优惠码"
        placeholder="输入优惠码" @update:model-value="v=>{code=v;reset()}" @keydown.enter.prevent="apply(code)"/>
      <t-button type="button" variant="outline" :loading="busy" :disabled="blocked || !code.trim()" @click="apply(code)">核验使用</t-button>
      <button v-if="code" type="button" class="link" :disabled="disabled" @click="clear">清除</button>
    </div>
    <div v-if="error" role="alert">{{error}}</div>
    <div v-else-if="modelValue" role="status">{{modelValue.title}} · 已优惠 -¥{{money(modelValue.discountFen)}}，实付 ¥{{money(modelValue.payableFen)}}</div>
  </section>
</template>
<style scoped>
.couponPicker{display:grid;grid-template-columns:minmax(0,1fr);gap:8px;min-width:0;margin:12px 0;font-size:13px;overflow-wrap:anywhere}
.couponLine,.chips{display:flex;align-items:center;gap:7px;min-width:0}
.couponLine>:first-child{min-width:0;flex:1}
.couponLine button{flex:none}
.chips{overflow-x:auto;scrollbar-width:thin}
.chips button{flex:none;white-space:nowrap;padding:5px 9px;border-radius:7px;background:var(--soft);border:1px solid var(--edge);color:var(--choice-accent)}
.chips button[aria-pressed=true],.chips button:hover{border-color:var(--mint)}
[role=status]{color:var(--choice-accent)}
[role=alert]{color:var(--td-error-color)}
</style>
