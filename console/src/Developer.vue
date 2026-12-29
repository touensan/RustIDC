<script setup>
import {watch,ref,onMounted,onUnmounted} from 'vue'
import {apiReference} from './apiReference'
import {bindReference} from './apiControls'
import './apiReference.css'
import {api} from './api'
import {time} from './model'
import SectionTabs from './SectionTabs.vue'
const tab=ref(location.hash.endsWith('/docs')?1:0),info=ref({}),error=ref(''),modal=ref(''),password=ref(''),token=ref(''),power=ref(false),spend=ref(false),pending=ref(false)
const docs=ref(null)
const reference=apiReference(location.origin)
watch(docs,(el,_,cleanup)=>{
  if(el)cleanup(bindReference(el))
},{flush:'post'})
async function load(){
 try{info.value=await api('/developer')}catch(e){error.value=e.message}
}
function open(action){
 token.value=password.value=error.value=''
 power.value=spend.value=false
 modal.value=action
}
function hide(){token.value=password.value=''}
onMounted(()=>{load();window.addEventListener('pagehide',hide)})
onUnmounted(()=>{hide();window.removeEventListener('pagehide',hide)})
async function submit(){
 if(!password.value||pending.value)return
 pending.value=true;error.value=''
 try{
  const result=await api('/developer',{action:modal.value,password:password.value,power:power.value,spend:spend.value})
  token.value=result.token||''
  modal.value=token.value?'created':''
  await load()
 }catch(e){error.value=e.message}
 finally{password.value='';pending.value=false}
}
</script>
<template>
 <article class="panel dev">
  <h2>API 管理</h2>
  <SectionTabs v-model="tab" :items="['访问密钥','对接文档']"/>
  <p v-if="error&&!modal" class="ops-warn">{{error}}</p>
  <template v-if="tab===0">
    <div class="keyHead"><Glyph n="Secured"/><b>{{info.suffix?'已开通 · ••••••'+info.suffix:'尚未开通 API'}}</b>
     <t-button @click="open('issue')">{{info.suffix?'轮换密钥':'开通 API'}}</t-button>
     <t-button v-if="info.suffix" theme="danger" variant="outline" @click="open('revoke')">撤销</t-button>
    </div>
    <p>每个账户可使用一枚密钥。仅在服务端保存，切勿写入浏览器代码或公开仓库。</p>
    <div v-if="info.suffix" class="keyHead"><span>权限　只读{{info.power?' · 电源':''}}{{info.spend?' · 消费':''}}</span><span>签发　{{time(info.created)}}</span><span>最近调用　{{info.lastUsed?time(info.lastUsed):'暂无'}}</span></div>
    <button class="link" @click="tab=1">查看接口和调用示例 <Glyph n="ChevronRight"/></button>
  </template>
  <div v-else ref="docs" class="docs" v-html="reference"></div>
 </article>
 <t-dialog v-if="modal" visible :header="modal==='created'?'请立即保存密钥':modal==='revoke'?'撤销密钥':'签发访问密钥'" :footer="false" width="min(470px,94vw)" placement="center" :close-on-overlay-click="false" @close="!pending&&open('')">
  <div v-if="token" class="keyForm"><p>密钥仅显示一次，关闭后无法再次查看。</p><code translate="no">{{token}}</code><t-button @click="open('')">已保存，关闭</t-button></div>
  <form v-else class="keyForm" @submit.prevent="submit">
   <template v-if="modal==='issue'">
    <p>默认可读取余额、订单、商品和实例。可按需增加权限。</p>
    <label><input type="checkbox" v-model="power"/> 电源控制（含关机和重启）</label>
    <label><input type="checkbox" v-model="spend"/> 余额消费（购买二手实例、续费）</label>
   </template>
   <p v-if="info.suffix">确认后当前密钥立即失效。</p>
   <t-input type="password" v-model="password" placeholder="输入账户登录密码" autocomplete="current-password"/>
   <p v-if="error" class="ops-warn">{{error}}</p>
   <t-button type="submit" :disabled="!password" :loading="pending">{{modal==='issue'?'确认签发':'确认撤销'}}</t-button>
  </form>
 </t-dialog>
</template>
<style scoped>
.dev,.keyForm{display:grid;grid-template-columns:minmax(0,1fr);gap:16px;line-height:1.75;overflow-wrap:anywhere;justify-items:start}
.dev>:deep(.sectionTabs){width:100%;margin-bottom:0}
.keyHead{display:flex;align-items:center;gap:14px;flex-wrap:wrap}
.keyHead svg{font-size:23px;color:var(--td-brand-color)}
.keyForm{justify-items:stretch}
.docs{width:100%;min-width:0}
.keyForm code{box-sizing:border-box;max-width:100%;padding:12px 16px;border-radius:9px;user-select:all;white-space:pre-wrap;overflow-wrap:anywhere;background:var(--soft)}
</style>
