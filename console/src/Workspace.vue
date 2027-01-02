<script setup>
import {onMounted, onUnmounted, ref} from 'vue'
import {api} from './api'
import Admin from './admin/Admin.vue'
import StartupError from './StartupError.vue'
const id=ref(''),failed=ref(false)
try{document.documentElement.setAttribute('theme-mode', localStorage.getItem('rustidc-appearance')==='dark'?'dark':'light')}catch{}
function leave(){id.value='';location.replace('/console/#/login')}
function route(){
  if(!location.hash.startsWith('#/admin'))location.replace('/console/'+(location.hash||'#/home'))
}
async function check(){
  if(document.hidden)return
  try{
    const {user}=await api('/auth/state')
    if(!user?.admin||id.value&&user.id!==id.value)return leave()
    id.value=user.id
    failed.value=false
  }catch{failed.value=true;id.value=''}
}
function storage(e){if(e.key==='rustidc-signout'&&e.newValue)leave()}
onMounted(()=>{
  if(!location.hash)history.replaceState(null,'','#/admin')
  route()
  check()
  addEventListener('hashchange',route)
  addEventListener('session-ended',leave)
  addEventListener('pageshow',check)
  addEventListener('storage',storage)
  document.addEventListener('visibilitychange',check)
})
onUnmounted(()=>{
  removeEventListener('hashchange',route)
  removeEventListener('session-ended',leave)
  removeEventListener('pageshow',check)
  removeEventListener('storage',storage)
  document.removeEventListener('visibilitychange',check)
})
</script>
<template>
  <StartupError v-if="failed" @retry="check"/>
  <Admin v-else-if="id" :key="id"/>
</template>
