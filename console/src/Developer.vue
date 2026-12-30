<script setup>
import {computed,ref,onMounted,onBeforeUnmount} from 'vue'
import {api} from './api'
import {time} from './model'

const info=ref(null),loadError=ref(''),notice=ref(''),dialog=ref(''),pending=ref('')
const password=ref(''),code=ref(''),mfa=ref(false),totp=ref(''),token=ref('')
const power=ref(false),spend=ref(false),error=ref(''),copyStatus=ref('')
const retry=ref(0),remaining=ref(0),sent=ref(false)
let deadline=0,resendAt=0,timer,session=0,request=0,disposed=false
const active=computed(()=>!!info.value?.suffix)
const scopes=[
  {id:'read',name:'只读',icon:'ViewList',text:'查询余额、订单、商品和实例'},
  {id:'power',name:'电源控制',icon:'Server',text:'对实例执行开机、关机和重启'},
  {id:'spend',name:'余额消费',icon:'Wallet',text:'购买二手实例或续费自有实例'},
]
const title=computed(()=>({
  issue:active.value?'轮换密钥':'签发访问密钥',revoke:'撤销密钥',
  reveal:'查看密钥',created:'新密钥已签发',revealed:'当前访问密钥',
})[dialog.value])
const ready=computed(()=>dialog.value==='reveal'?/^\d{6}$/.test(code.value):password.value&&(!mfa.value||totp.value.trim()))
async function load(){
  const id=++request
  info.value=null
  loadError.value=''
  try{
    const data=await api('/developer')
    if(id===request)info.value=data
  }catch(e){if(id===request)loadError.value=e.message}
}
function clearFields(){
  token.value=password.value=code.value=totp.value=error.value=copyStatus.value=''
  power.value=spend.value=mfa.value=false
}
function close(){
  session++
  clearFields()
  dialog.value=''
  deadline=0
}
function tick(){
  const now=Date.now()
  retry.value=Math.max(0,Math.ceil((resendAt-now)/1000))
  remaining.value=Math.max(0,Math.ceil((deadline-now)/1000))
  if(deadline && !remaining.value){
    close()
    notice.value='操作超时，敏感信息已清除。'
  }
}
function open(action){
  if(pending.value||!info.value)return
  close()
  notice.value=''
  dialog.value=action
  deadline=Date.now()+300000
  tick()
}
async function submit(action){
  tick()
  if(pending.value||!dialog.value||token.value)return
  const send=action==='sendCode',mutation=action==='issue'||action==='revoke'
  if(send ? retry.value||dialog.value!=='reveal' : action!==dialog.value||!ready.value)return
  const id=session
  pending.value=action
  error.value=''
  const body={action}
  if(action==='reveal')body.code=code.value
  if(mutation){
    body.password=password.value
    if(mfa.value)body.totpCode=totp.value.trim()
    if(action==='issue')Object.assign(body,{power:power.value,spend:spend.value})
  }
  try{
    const result=await api('/developer',body)
    if(disposed)return
    if(mutation){
      sent.value=false
      load()
    }
    if(send)resendAt=Date.now()+(Number(result.retryAfter)||60)*1000
    tick()
    if(id!==session)return
    clearFields()
    if(send){sent.value=true;return}
    if(action==='revoke'){
      close()
      notice.value='密钥已撤销，原密钥已失效。'
      return
    }
    if(!result.token){
      close()
      notice.value='未收到密钥，请核对状态后重新查看。'
      return
    }
    dialog.value=mutation?'created':'revealed'
    token.value=result.token
    deadline=Date.now()+60000
    tick()
  }catch(e){
    if(disposed)return
    if(mutation&&(!e.status||e.status>=500)){
      close()
      notice.value='未能确认操作结果，请核对密钥状态后再操作。'
      load()
      return
    }
    if(id!==session)return
    if(mutation&&(e.code==='MFA_REQUIRED'||e.code==='MFA_INVALID'||e.details?.mfaRequired))mfa.value=true
    else password.value=''
    totp.value=code.value=''
    error.value=e.message
  }finally{pending.value=''}
}
async function copyToken(){
  tick()
  if(!token.value)return
  const id=session
  try{
    await navigator.clipboard.writeText(token.value)
    if(id===session)copyStatus.value='已复制'
  }catch{if(id===session)copyStatus.value='复制失败，请选中密钥手动复制。'}
}
function restore(event){if(event.persisted)load()}
onMounted(()=>{
  load()
  timer=setInterval(tick,1000)
  window.addEventListener('pagehide',close)
  window.addEventListener('pageshow',restore)
  window.addEventListener('hashchange',close)
  document.addEventListener('visibilitychange',tick)
})
onBeforeUnmount(()=>{
  disposed=true
  request++
  close()
  clearInterval(timer)
  window.removeEventListener('pagehide',close)
  window.removeEventListener('pageshow',restore)
  window.removeEventListener('hashchange',close)
  document.removeEventListener('visibilitychange',tick)
})
</script>
<template>
 <section class="dev">
  <header class="pageHead">
   <h1>API 管理</h1>
   <a href="/docs/api/"><Glyph n="File"/>对接文档<Glyph n="ChevronRight"/></a>
  </header>
  <p v-if="notice" role="status" class="keyNotice">{{notice}}</p>
  <article v-if="!info" class="panel head">
   <template v-if="loadError"><span role="alert">{{loadError}}</span><t-button variant="outline" @click="load">重试</t-button></template>
   <span v-else role="status">正在读取密钥状态…</span>
  </article>
  <template v-else>
   <article class="panel">
    <div class="keyHead">
     <div class="keyIdentity">
      <span class="symbol"><Glyph n="Secured"/></span>
      <div>
       <div class="keyName"><h2>访问密钥</h2><span class="keyStatus" :class="{enabled:active}">{{active?'已开通':'未开通'}}</span></div>
       <div v-if="active" class="suffix">尾号 <strong translate="no">•••••• {{info.suffix}}</strong></div>
       <p v-else>签发密钥后，即可从服务端调用 API。</p>
      </div>
     </div>
     <div class="keyActions">
      <t-button v-if="!active" :disabled="!!pending" @click="open('issue')"><template #icon><Glyph n="Add"/></template>开通 API</t-button>
      <template v-else>
       <t-button v-if="info.recoverable" :disabled="!!pending" @click="open('reveal')"><template #icon><Glyph n="Browse"/></template>查看密钥</t-button>
       <t-button :variant="info.recoverable?'outline':'base'" :disabled="!!pending" @click="open('issue')">轮换密钥</t-button>
       <t-button theme="danger" variant="text" :disabled="!!pending" @click="open('revoke')">撤销密钥</t-button>
      </template>
     </div>
    </div>
    <p class="keyNotice" v-if="active&&!info.recoverable">旧密钥仅保存了摘要，无法查看原文。现有调用不受影响。如需重新查看，请先轮换一次，并更新服务端配置。</p>
    <dl class="dates">
     <div><dt><Glyph n="Time"/>签发时间</dt><dd>{{info.created?time(info.created):'尚未签发'}}</dd></div>
     <div><dt><Glyph n="History"/>上次调用</dt><dd>{{info.lastUsed?time(info.lastUsed):'暂无调用'}}</dd></div>
    </dl>
   </article>
   <article class="panel">
    <div class="keyHead"><h2>访问权限</h2><p>{{active?'轮换密钥时可重新选择权限':'默认只读，签发时可按需授权'}}</p></div>
    <div class="scopes">
     <section v-for="s in scopes" :key="s.id">
      <div class="keyName"><Glyph :n="s.icon"/><h3>{{s.name}}</h3>
       <span v-if="!active" class="keyStatus">{{s.id==='read'?'默认':'可选'}}</span>
       <span v-else class="keyStatus" :class="{enabled:s.id==='read'||info[s.id]}">{{s.id==='read'||info[s.id]?'已授权':'未授权'}}</span>
      </div>
      <p>{{s.text}}</p>
     </section>
    </div>
   </article>
   <article class="panel safety">
    <div><h2><Glyph n="LockOn"/>安全存放</h2><p>仅在服务端保存密钥，避免写入前端代码、日志或公开仓库。</p></div>
    <div><h2><Glyph n="Refresh"/>泄露处理</h2><p>立即撤销或轮换密钥。每个账户仅一枚密钥有效，轮换后请及时更新所有调用方。</p></div>
   </article>
  </template>
 </section>
 <t-dialog v-if="dialog" visible :header="title" :footer="false" width="min(492px,94vw)" placement="center" :close-on-overlay-click="false" @close="close">
  <div v-if="token" class="keyForm">
   <p>请保存到服务端。关闭后可通过邮箱验证再次查看。</p>
   <code translate="no">{{token}}</code>
   <small>{{remaining}} 秒后自动关闭</small>
   <span role="status" v-if="copyStatus">{{copyStatus}}</span>
   <div class="keyActions"><t-button @click="copyToken"><template #icon><Glyph n="Copy"/></template>复制密钥</t-button><t-button variant="outline" @click="close">已保存，关闭</t-button></div>
  </div>
  <form v-else class="keyForm" @submit.prevent="submit(dialog)">
   <template v-if="dialog==='reveal'">
    <p>请验证账户邮箱 <strong translate="no">{{info?.emailHint}}</strong>。查看不会更换当前密钥。</p>
    <div>
     <label for="keyCode">邮箱验证码</label>
     <div class="codeRow">
      <input id="keyCode" inputmode="numeric" autocomplete="one-time-code" placeholder="6 位验证码" maxlength="6" v-model.trim="code" :disabled="!!pending">
      <t-button theme="default" variant="outline" type="button" :loading="pending==='sendCode'" :disabled="!!pending||retry>0" @click="submit('sendCode')">{{retry?retry+' 秒后重发':'发送验证码'}}</t-button>
     </div>
    </div>
    <p v-if="sent&&retry&&!error" role="status">验证码已发送，请查看收件箱。</p>
   </template>
   <template v-else>
    <p v-if="active" class="keyWarning">确认后，尾号 {{info.suffix}} 的密钥将立即失效。{{dialog==='issue'?'请同步更新所有调用方。':'使用该密钥的服务将无法继续调用 API。'}}</p>
    <template v-if="dialog==='issue'">
     <p>新密钥默认只读，可查询余额、订单、商品和实例。</p>
     <div class="options">
      <label v-for="s in scopes.slice(1)" :key="s.id">
       <input v-if="s.id==='power'" type="checkbox" v-model="power" :disabled="!!pending">
       <input v-else type="checkbox" v-model="spend" :disabled="!!pending">
       <span>{{s.name}}<small>{{s.text}}</small></span>
      </label>
     </div>
    </template>
    <label>账户登录密码<input type="password" placeholder="输入账户登录密码" v-model="password" autocomplete="current-password" :disabled="!!pending"></label>
    <label v-if="mfa">动态码或恢复码<input name="totpCode" placeholder="输入动态码或恢复码" autocomplete="one-time-code" v-model.trim="totp" :disabled="!!pending"></label>
   </template>
   <p v-if="error" role="alert" class="keyWarning">{{error}}</p>
   <div class="keyActions">
    <t-button type="button" theme="default" variant="outline" @click="close">{{pending?'关闭':'取消'}}</t-button>
    <t-button type="submit" :theme="dialog==='revoke'?'danger':'primary'" :disabled="!ready||!!pending" :loading="pending===dialog">{{dialog==='reveal'?'验证并查看':dialog==='revoke'?'确认撤销':active?'确认轮换':'确认签发'}}</t-button>
   </div>
  </form>
 </t-dialog>
</template>
<style scoped>
.dev,.keyForm{line-height:1.6;overflow-wrap:anywhere;min-width:0;color:var(--ink)}
.dev p,.keyForm p,.keyForm small,.dates dt,.suffix{color:var(--sub);font-size:13px;margin:0}
.dev .pageHead,.keyHead,.keyActions,.keyName,.keyIdentity,.dev a,.dates dt,.safety h2,.codeRow{display:flex;align-items:center;gap:9px}
.dev .pageHead,.keyHead{justify-content:space-between;flex-wrap:wrap;gap:18px}
.dev .pageHead{margin-bottom:18px}
.dev a{color:var(--ink);text-decoration:none;padding:6px 11px;background:var(--surface);border:1px solid var(--stroke);border-radius:8px;font-weight:550;gap:6px}
.dev a:hover{background:var(--soft);border-color:var(--mute)}
.dev svg{font-size:17px;flex-shrink:0}
.dev .panel{padding:clamp(18px,2.1vw,30px)}
.keyIdentity{gap:15px}
.keyIdentity p,.suffix{margin-top:5px}
.symbol{display:grid;place-items:center;flex:none;width:52px;height:52px;border-radius:14px;color:var(--mint-link);background:color-mix(in srgb,currentColor 9%,var(--surface))}
.symbol svg{font-size:28px}
.suffix strong{font:600 15px ui-monospace,monospace;color:var(--ink);letter-spacing:1px;margin-left:6px}
.keyName,.keyActions{flex-wrap:wrap}
.keyActions :deep(.t-button){min-height:36px;border-radius:8px;padding:0 14px}
.keyStatus{font-size:12px;line-height:21px;padding:0 8px;border-radius:6px;background:var(--soft);color:var(--sub);font-weight:550}
.enabled{color:var(--mint-link);background:color-mix(in srgb,currentColor 9%,var(--surface))}
.dates,.safety,.scopes{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:22px}
.dates{margin:24px 0 0;padding-top:20px;border-top:1px solid var(--edge)}
.dates dd{margin:6px 0 0;font-size:16px;font-weight:570;font-variant-numeric:tabular-nums}
.scopes{grid-template-columns:repeat(3,minmax(0,1fr));gap:14px;margin-top:18px}
.scopes section,.keyForm code,.options label,.dev .keyNotice,.keyForm .keyWarning{border:1px solid var(--edge);border-radius:10px;padding:17px}
.scopes h3,.safety h2{font-size:15px;font-weight:600;margin:0}
.scopes .keyStatus{margin-left:auto}
.scopes p,.safety p{margin-top:9px}
.scopes svg,.safety svg{color:var(--sub)}
.dev .keyNotice,.keyForm .keyWarning{padding:12px 15px;background:var(--soft)}
.dev .keyNotice{margin:0 0 16px}
.panel .keyNotice{margin:18px 0 0}
.keyForm{display:grid;grid-template-columns:minmax(0,1fr);gap:18px;padding:6px 1px 1px}
.keyForm .keyWarning{color:var(--td-error-color);border-color:color-mix(in srgb,currentColor 20%,var(--edge))}
.keyForm code{font:500 15px/1.7 ui-monospace,monospace;white-space:pre-wrap;overflow-wrap:anywhere;background:var(--soft);user-select:all;min-width:0}
.keyForm label{display:block;font-weight:550}
.keyForm input:not([type=checkbox]){background:var(--surface);color:var(--ink);border:1px solid var(--stroke);border-radius:8px;font:inherit;font-weight:450;padding:0 12px;width:100%;height:40px;min-width:0;box-sizing:border-box}
.keyForm label>input:not([type=checkbox]),.codeRow{margin-top:7px}
.codeRow :deep(.t-button){height:40px;flex:none}
.options{display:grid;gap:10px}
.options label{display:flex;align-items:center;gap:12px;padding:12px 14px;cursor:pointer}
.options label:has(:checked){background:var(--soft);border-color:var(--mint-link)}
.options input{width:16px;height:16px;flex:none;accent-color:var(--mint-link)}
.options small{display:block;font-weight:450}
.keyForm .keyActions{justify-content:flex-end}
@media(max-width:1050px){
 .scopes{grid-template-columns:1fr;gap:10px}
 .scopes section{padding:14px}
 .scopes p{margin-top:4px}
}
@media(max-width:650px){
 .safety{grid-template-columns:1fr;gap:18px}
 .keyHead{gap:12px}
 .keyActions{gap:6px;width:100%}
 .keyActions :deep(.t-button){padding:0 8px;flex:1 1 auto}
 .dates{margin-top:17px;padding-top:15px;gap:12px}
 .dates dd{font-size:14px}
 .symbol{width:44px;height:44px}
 .scopes{margin-top:12px}
 .keyForm input:not([type=checkbox]){font-size:16px}
}
</style>
