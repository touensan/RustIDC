<script setup>
import { computed, watch, onMounted, onUnmounted, provide, ref } from 'vue'
import { MessagePlugin } from 'tdesign-vue-next'
import { api, uuid } from '../api'
import { toast } from '../cloud'
import { titles } from '../model'
import { simulate, privateInbox } from './desk'
import TicketDesk from './TicketDesk.vue'
import HelpArticles from './HelpArticles.vue'
import Library from './Library.vue'
import Extensions from './Extensions.vue'
import './service.css'

const props=defineProps({ page:String, db:Object, staff:Boolean, preview:Boolean, refresh:Function, initial:String, related:String, diskRequest:Boolean, trafficRequest:String })
const emit=defineEmits(['customer','trace'])
const busy=ref(false)
const desk=computed(()=>props.db.desk)
const retries=new Map()
let confirmation
function dismiss(){
  if(confirmation) MessagePlugin.close(confirmation)
  confirmation=undefined
}
function go(path){ location.hash='#/'+(__STAFF__&&props.staff?'admin/':'')+path }
async function write(path,body,label){
  if(busy.value)return
  busy.value=true
  const hash=JSON.stringify([path,body])
  const key=retries.get(hash)||uuid()
  try {
    const result=props.preview ? simulate(props.staff,path,body)
      : await api((__STAFF__&&props.staff?'/admin/':'/')+path,body,'POST',key)
    retries.delete(hash)
    await props.refresh()
    dismiss()
    if(label)confirmation=MessagePlugin.success({content:label,placement:'top',duration:1500})
    return result
  }catch(e){
    if(!e.status||e.status>=500)retries.set(hash,key)
    else retries.delete(hash)
    toast(e.message,'error')
    if(e.status===409)await props.refresh()
  }finally{busy.value=false}
}
const privateRows=ref([]),privateError=ref(''),loadingInbox=ref(false)
const canRead=computed(()=>props.page==='messages' && !props.staff && !props.preview && !props.db.visitor && !!props.db.account)
watch([canRead,desk,()=>props.db.account],async ([allowed,current,account],old,cleanup)=>{
  if(account!==old?.[2])privateRows.value=[]
  let stale=false
  cleanup(()=>{stale=true})
  privateError.value=''
  if(!allowed || !current){privateRows.value=[];return}
  loadingInbox.value=true
  try {
    const result=await privateInbox()
    if(stale)return
    privateRows.value=result.items
    current.unreadMessages=result.unread
  }catch(e){if(!stale)privateError.value=e.message}
  finally{if(!stale)loadingInbox.value=false}
},{immediate:true})
provide('services',{props,desk,busy,write,go,canRead,privateRows,privateError,loadingInbox})
let timer
onMounted(()=>{
  if(!props.staff && !props.preview) {
    props.refresh()
    timer=setInterval(()=>{if(!document.hidden&&!busy.value)props.refresh()},30000)
  }
})
onUnmounted(()=>{clearInterval(timer);dismiss()})
</script>
<template>
  <div class="services">
    <div v-if="!staff" class="pageHead">
      <h1>{{ titles[page] }}</h1><div class="grow"/>
      <t-button theme="default" variant="outline" :disabled="busy" @click="refresh()"><template #icon><Glyph n="Refresh"/></template>刷新</t-button>
      <t-button v-if="desk?.plugins.support.enabled && !(page==='tickets'&&initial==='new')" @click="go('tickets/new')"><template #icon><Glyph n="Add"/></template>提交工单</t-button>
    </div>
    <div v-if="!desk" class="panel empty">服务数据尚未加载，请刷新。</div>
    <TicketDesk v-else-if="page==='tickets'" @customer="emit('customer',$event)" @trace="emit('trace',$event)"/>
    <Extensions v-else-if="page==='plugins'"/>
    <HelpArticles v-else-if="!staff&&page==='help'"/>
    <Library v-else/>
  </div>
</template>
