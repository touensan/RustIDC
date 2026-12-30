<script setup>
import {siteName as defaultSiteName} from './brand.js'
import { ref, onMounted } from 'vue'
import QqMark from './QqMark.vue'
import { api } from './api'
import { toast } from './cloud'
const props = defineProps({ result: String })
const qq=ref(null), password=ref(''), busy=ref(false), error=ref(''), open=ref(false)
async function load(){
  try {
    qq.value=(await api('/auth/state')).qq
    if (props.result==='linked' && qq.value?.linked) toast('QQ 已绑定，下次可以快捷登录')
    if (props.result==='conflict') error.value='该 QQ 或 ' + defaultSiteName + ' 账户已有绑定，请先解除原绑定。'
    if (props.result==='failed') error.value='未完成 QQ 授权，账户绑定未更改。'
    if (props.result && location.hash.startsWith('#/account/settings/')) history.replaceState(history.state,'','#/account/settings')
  }catch(e){error.value=e.message}
}
onMounted(load)
async function change(){
  if((qq.value.linked&&!password.value)||busy.value)return
  busy.value=true
  error.value=''
  try{
    const linked=qq.value.linked
    const result=await api('/auth/qq/'+(linked?'unbind':'bind'),linked?{password:password.value}:{})
    if(!linked) { location.assign(result.url); return }
    qq.value.linked=false
    open.value=false
    toast('已解除 QQ 绑定，其他设备已退出登录')
  }catch(e){error.value=e.message}
  finally{password.value='';busy.value=false}
}
</script>
<template>
  <article v-if="qq?.enabled || qq?.linked || error" class="panel qq-settings">
    <h2>登录方式</h2>
    <div class="row"><span class="qqBadge"><QqMark/></span><b>QQ 快捷登录</b>
      <span class="quiet">{{qq?.linked?'已绑定':'未绑定'}}</span>
      <t-button v-if="qq && !open" theme="default" variant="outline" :loading="busy" @click="qq.linked?open=true:change()">{{qq.linked?'解除绑定':'绑定 QQ'}}</t-button>
    </div>
    <p v-if="error" class="soon" role="alert">{{error}}</p>
    <form v-if="open" @submit.prevent="change">
      <p>解绑后请使用邮箱和密码登录，其他设备将退出。</p>
      <t-input v-model="password" type="password" autocomplete="current-password" :aria-label="defaultSiteName + ' 账户密码'" :placeholder="'请输入 ' + defaultSiteName + ' 账户密码'"/>
      <div class="row">
        <t-button type="submit" :disabled="!password" :loading="busy">确认解绑</t-button>
        <t-button theme="default" variant="outline" :disabled="busy" @click="password='';open=false;error=''">取消</t-button>
      </div>
    </form>
  </article>
</template>
<style scoped>
.qq-settings{align-self:start;display:grid;gap:14px}
.qq-settings .row{flex-wrap:wrap;gap:12px;font-size:16px}
.qq-settings .quiet{margin-right:auto;font-size:14px}
.qq-settings form{display:grid;gap:12px;color:var(--sub)}
.qqBadge{display:grid;place-items:center;width:44px;height:44px;background:#1582ff10;border-radius:13px}
.qq-settings .t-button{min-height:40px}
</style>
