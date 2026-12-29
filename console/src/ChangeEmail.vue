<script setup>
import { ref,onUnmounted } from 'vue'
import { api } from './api'
import { useCloud,toast } from './cloud'
import Challenge from './Challenge.vue'
const c=useCloud(),open=ref(false),email=ref(''),password=ref(''),code=ref('')
const mailDigits=ref(6),proof=ref(),captcha=ref(),sent=ref(false),busy=ref(false),error=ref(''),seconds=ref(0)
let timer
function reset(){
  open.value=sent.value=false
  email.value=password.value=code.value=error.value=''
  proof.value=null
}
onUnmounted(()=>clearInterval(timer))
async function submit(){
  if(busy.value)return
  busy.value=true
  error.value=''
  try{
    if(sent.value){
      await api('/me/email',{email:email.value,code:code.value},'PATCH')
      reset()
      await c.refresh(false)
      toast('登录邮箱已更新，其他设备已退出登录')
    }else{
      const data=await api('/me/email-code',{email:email.value,password:password.value,challenge:proof.value})
      mailDigits.value=data.mailDigits||6
      sent.value=true
      seconds.value=60
      clearInterval(timer)
      timer=setInterval(()=>{if(--seconds.value<=0)clearInterval(timer)},1000)
    }
  }catch(e){error.value=e.message;if(!sent.value)captcha.value?.refresh()}
  finally{password.value='';busy.value=false}
}
</script>
<template>
  <article class="panel changeMail">
    <div class="sectionHead"><h2>登录邮箱</h2><button v-if="!open" class="link" @click="open=true">更换邮箱 <Glyph n="Edit"/></button></div>
    <span translate="no">{{c.db.email}}</span>
    <form v-if="open" @submit.prevent="submit">
      <template v-if="!sent">
        <label>新邮箱<input v-model.trim="email" type="email" required autocomplete="email" maxlength="190" :disabled="busy"/></label>
        <label>当前密码<input v-model="password" type="password" required autocomplete="current-password" :disabled="busy"/></label>
        <Challenge ref="captcha" purpose="email" v-model="proof"/>
      </template>
      <template v-else>
        <p>验证码已发送至 <b translate="no">{{email}}</b></p>
        <label>邮箱验证码<input v-model.trim="code" :maxlength="mailDigits" :pattern="'[0-9]{'+mailDigits+'}'" inputmode="numeric" autocomplete="one-time-code" placeholder="5 分钟内有效" required/></label>
        <button type="button" class="link" :disabled="busy||seconds>0" @click="sent=false;code=error=''">重新发送 {{seconds||''}}</button>
      </template>
      <p v-if="error" role="alert">{{error}}</p>
      <div class="row"><t-button type="submit" :disabled="sent?code.length!==mailDigits:!proof||!password||!email||seconds>0" :loading="busy">{{sent?'确认更换':'发送验证码'}}</t-button>
      <button class="link" :disabled="busy" type="button" @click="reset">取消</button></div>
    </form>
  </article>
</template>
<style scoped>
.changeMail,.changeMail form,.changeMail label{display:grid;gap:12px;min-width:0;overflow-wrap:anywhere}
.changeMail .sectionHead{margin-bottom:0}
.changeMail label input{width:100%;border:1px solid var(--stroke);border-radius:9px;padding:10px;background:transparent;color:inherit;min-width:0;font:inherit;font-size:16px}
[role=alert]{color:var(--td-error-color)}
</style>
