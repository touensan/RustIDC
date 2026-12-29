<script setup>
import { ref,computed,onMounted } from 'vue'
import { api } from '../api'
import Challenge from '../Challenge.vue'
const props=defineProps({preview:Boolean})
const modes=[['digits','纯数字'],['letters','英文字母'],['mixed','数字与字母'],['slider','滑动拼图']]
const draft=ref({kind:'digits',length:4,mailDigits:6})
const saved=ref(null),busy=ref(false),error=ref(''),notice=ref('')
const changed=computed(()=>saved.value&&Object.keys(draft.value).some(key=>draft.value[key]!==saved.value[key]))
async function update(save){
  if(props.preview||busy.value)return
  busy.value=true
  error.value=notice.value=''
  try{
    const data=await api('/admin/challenge',save?draft.value:undefined,save?'PATCH':'GET')
    saved.value=data
    draft.value={...data}
    if(save)notice.value='验证码设置已保存'
  }catch(e){error.value=e.message}
  finally{busy.value=false}
}
onMounted(()=>update(false))
</script>
<template>
  <article class="panel verifySettings">
    <div>
      <h2>人机验证</h2>
      <p class="quiet">用于用户和管理员登录、注册、QQ 绑定时的密码验证、更换邮箱和发送测试邮件。</p>
      <fieldset :disabled="busy||!saved">
        <legend>验证方式</legend>
        <div class="picks">
          <button v-for="[key,name] in modes" :key="key" :aria-pressed="draft.kind===key" @click="draft.kind=key">{{name}}</button>
        </div>
      </fieldset>
      <fieldset v-if="draft.kind!=='slider'" :disabled="busy||!saved">
        <legend>图形验证码位数</legend>
        <div class="picks"><button v-for="n in [4,5,6,7,8]" :key="n" :aria-pressed="draft.length===n" @click="draft.length=n">{{n}}</button></div>
      </fieldset>
      <fieldset :disabled="busy||!saved">
        <legend>邮件验证码位数</legend>
        <div class="picks"><button v-for="n in [6,7,8]" :key="n" :aria-pressed="draft.mailDigits===n" @click="draft.mailDigits=n">{{n}}</button></div>
        <p class="quiet">发送至新邮箱的数字验证码，5 分钟内有效。</p>
      </fieldset>
      <div class="saveLine">
        <t-button :loading="busy" :disabled="!changed" @click="update(true)">保存设置</t-button>
        <button class="link" v-if="changed" :disabled="busy" @click="draft={...saved}">撤销修改</button>
        <span v-else-if="notice" role="status">{{notice}}</span>
      </div>
      <p v-if="error" role="alert">{{error}} <button class="link" v-if="!saved" @click="update(false)">重试</button></p>
    </div>
    <div class="previewPane">
      <h2>验证预览</h2>
      <p class="quiet" v-if="preview">登录管理后台可预览和保存验证码设置。</p>
      <template v-else-if="saved">
        <p class="quiet">可在此测试验证，不会发送邮件。</p>
        <Challenge :key="draft.kind+'-'+draft.length" purpose="preview" :draft="draft"/>
      </template>
    </div>
  </article>
</template>
<style scoped>
.verifySettings{display:grid;grid-template-columns:1.15fr 1fr;gap:clamp(20px,3vw,48px);font-size:14px;line-height:1.65}
.verifySettings>div{min-width:0}
fieldset{padding:0;border:0;margin:20px 0 0;min-width:0}
legend{font-weight:550;margin-bottom:8px;padding:0}
.picks,.saveLine{display:flex;flex-wrap:wrap;gap:9px;align-items:center}
.picks button{min-width:44px;min-height:40px;border-radius:8px;padding:6px 13px;border:1px solid var(--stroke);white-space:normal}
.picks button[aria-pressed=true]{color:var(--choice-accent);background:var(--soft);border-color:currentColor;font-weight:600}
.saveLine{border-top:1px solid var(--edge);padding-top:18px;margin-top:24px}
.saveLine span{color:var(--good)}
.saveLine .t-button{min-height:38px}
.previewPane{border-left:1px solid var(--edge);padding-left:clamp(20px,3vw,48px)}
[role=alert]{color:var(--td-error-color)}
@media(max-width:900px){.verifySettings{grid-template-columns:minmax(0,1fr)}.previewPane{border:0;border-top:1px solid var(--edge);padding:20px 0 0}}
</style>
