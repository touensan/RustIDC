<script setup>
import { onMounted, onUnmounted, ref } from 'vue'
import { onPageRefresh } from './pageRefresh'
import { api } from './api'
import { time } from './model'
const props=defineProps({admin:Boolean})
const base=__STAFF__&&props.admin?'/admin/hosting':'/hosting'
const data=ref(), error=ref(''), busy=ref(false), inputs=ref({}), dialog=ref(), reason=ref(''), report=ref('')
const status={retiring:'撤销中',rebind:'需重新绑定',alias_mismatch:'共用入口不一致',pending:'等待验证',active:'已生效',idle:'未绑定',syncing:'CDN 同步中',partial:'部分节点同步中',partial_error:'部分节点异常',paused:'已暂停',failed:'CDN 同步异常',unknown:'需人工核对',removing:'解绑中'}
function stateLabel(host,state) {
  if(host.direct && state==='syncing')return '节点同步中'
  if(host.direct && state==='failed')return '节点同步异常'
  return status[state]
}
let timer, disposed=false
async function refresh(){
  clearTimeout(timer)
  try {
    data.value=await api(base)
    if(!disposed && data.value.sites.some(h=>['syncing','partial','partial_error'].includes(h.state))) timer=setTimeout(refresh,4000)
  } catch(e){error.value=e.message}
}
onMounted(refresh)
onPageRefresh(refresh)
onUnmounted(()=>{disposed=true;clearTimeout(timer)})
function ask(title,host,action,params={}){
  reason.value='';error.value='';dialog.value={title,host,action,params}
}
async function submit(host,action,params){
  if(busy.value)return
  busy.value=true;error.value=''
  try{
    await api(base+(host?'/'+encodeURIComponent(host):'')+'/'+action,params)
    if(action==='add')inputs.value[host]=''
    if(action==='report')report.value=''
    dialog.value=null
    await refresh()
  }catch(e){error.value=e.message}
  finally{busy.value=false}
}
function confirm(){
  const {host,action,params}=dialog.value
  return submit(host,action,{...params,reason:reason.value})
}
</script>
<template>
 <section class="hosting">
  <header v-if="!admin" class="row"><div><h2>主机域名</h2>
   <p>在域名服务商处添加解析，完成验证后即可接入。</p></div>
   <t-button theme="default" variant="outline" :disabled="busy" @click="refresh">刷新</t-button>
  </header>
  <div v-if="error&&!dialog" role="alert" class="danger">{{error}}</div>
  <article v-if="!data" aria-live="polite">{{error?'暂时无法读取主机':'正在读取主机…'}}</article>
  <article v-else-if="!data.enabled">主机域名服务暂未开放</article>
  <template v-else>
   <article v-if="!data.sites.length">暂无虚拟主机</article>
   <article v-for="h in data.sites" :key="h.id">
    <div class="row"><div><h3>{{h.id}} <t-tag variant="light" :theme="h.state==='active'?'success':'default'">{{stateLabel(h,h.state)}}</t-tag></h3>
     <p>{{h.region==='mainland'?'国内':'海外'}}主机 · 已绑定 {{h.domains.length}} / {{h.limit}}</p></div>
     <t-button v-if="admin" variant="outline" :disabled="busy||!!h.reason&&h.state!=='paused'" @click="h.reason?ask('恢复公开',h.id,'resume'):ask('暂停公开',h.id,'pause')">{{h.reason?'恢复公开':'暂停公开'}}</t-button>
    </div>
    <p v-if="h.region==='mainland'">国内主机需域名已备案，否则无法访问</p>
    <p v-if="admin && h.audit && h.audit!=='正常' && h.state!=='partial_error'" role="alert" class="danger">{{h.audit}}</p>
    <p v-if="admin && h.state==='alias_mismatch'" class="danger">本站与固定 CDN 入口解析不一致，请改用逐条别名。</p>
    <p v-if="admin && h.state==='partial_error'" role="alert" class="danger">部分节点异常已超过设置时限。网站仍在运行，系统将继续自动复查。</p>
    <p v-if="h.reason" class="danger">暂停原因 · {{h.reason}}。文件已保留，可通过工单申诉。</p>
    <div class="record"><span>{{h.direct?(h.alias.includes(':')?'AAAA':'A'):'CNAME'}}</span><code>{{h.alias}}</code></div>
    <p v-if="!h.direct">回源证书 · {{h.verify_status==='enabled'?'CDN 已启用校验（回读确认，不等于实测）':h.verify_status==='disabled'?'未校验':'未能确认，按未校验处理'}}</p>
    <p v-if="admin && !h.direct">主机标识 {{h.entry}}</p>
    <div v-if="admin && h.target && !h.direct" class="record"><span>手动解析目标</span><code>{{h.target}}</code></div>
    <form v-if="!admin" class="row" @submit.prevent="submit(h.id,'add',{domain:inputs[h.id]})">
     <t-input v-model="inputs[h.id]" aria-label="客户域名" placeholder="输入自有域名，如 www.example.org" maxlength="240"/>
     <t-button type="submit" :disabled="busy||!inputs[h.id]?.trim()||h.domains.length>=h.limit">添加域名</t-button>
    </form>
    <section v-for="d in h.domains" :key="d.domain" class="binding">
     <div class="row"><strong>{{d.domain}}</strong><span>{{stateLabel(h,['active','syncing'].includes(d.state) && h.state!=='idle' ? h.state : d.state)}}</span>
      <div v-if="!admin" class="tools">
       <t-button v-if="d.txt" variant="text" :disabled="busy" @click="submit(h.id,'verify',{domain:d.domain})">{{d.expires>Date.now()?'验证解析':'重新获取 TXT'}}</t-button>
       <t-button theme="danger" variant="text" :disabled="busy||d.state==='removing'" @click="ask('解除绑定',h.id,'unbind',{domain:d.domain})">解绑</t-button>
      </div>
     </div>
     <template v-if="d.txt">
      <div class="record"><span>TXT 名称</span><code>_rustidc.{{d.domain}}</code><span>记录值</span><code>{{d.txt}}</code></div>
      <p>有效期至 {{time(d.expires)}} · 请将 {{d.domain}} 的{{h.direct?"地址记录指向上方节点。":" CNAME 指向上方地址，别名仅用于解析。"}}</p>
     </template>
    </section>
   </article>
   <template v-if="admin">
    <article><h3>失败任务</h3><p v-if="!data.failures.length">暂无失败任务</p>
     <div v-for="f in data.failures" :key="f.id" class="row"><span>{{f.host}} · {{f.phase}} · {{stateLabel(data,f.state)}}</span>
      <t-button v-if="f.state==='failed'" :disabled="busy" @click="submit(f.host,'retry',{})">重试</t-button>
      <small v-else>创建回执不明，请人工核对，勿重复创建。</small>
     </div>
    </article>
    <article><h3>举报处理</h3><p v-if="!data.reports.length">暂无举报</p>
     <section v-for="r in data.reports" :key="r.id" class="binding"><div class="row"><strong>{{r.domain}}</strong>
      <t-button v-if="!r.decision" variant="outline" @click="ask('处理举报',r.host,'resolve',{report:r.id})">处理举报</t-button></div>
      <p>{{r.reason}}</p><p v-if="r.decision">处理结论 · {{r.decision}}</p>
     </section>
    </article>
   </template>
   <article v-else><h3>举报违规网站</h3><form class="row" @submit.prevent="ask('提交举报','','report',{domain:report})">
    <t-input v-model="report" placeholder="填写需要举报的公开域名" maxlength="240"/><t-button variant="outline" type="submit" :disabled="!report.trim()">提交举报</t-button>
   </form></article>
  </template>
  <t-dialog v-if="dialog" visible :header="dialog.title" :footer="false" width="min(460px,94vw)" placement="center" :close-on-overlay-click="false" @close="!busy&&(dialog=null)">
   <form class="hosting" @submit.prevent="confirm">
    <p v-if="dialog.action==='unbind'">解除 {{dialog.params.domain}} 的公开访问？请同时移除该域名的 CNAME。主机文件会保留。</p>
    <template v-else>
     <p v-if="dialog.action==='resolve'">记录处理结论。确认需要暂停时，请在主机上单独操作。</p>
     <t-textarea v-model="reason" :maxlength="300" :placeholder="dialog.action==='report'?'填写公开网址和举报依据，请勿提交私人信息':'填写原因或人工复核结论'"/>
    </template>
    <div v-if="error" class="danger" role="alert">{{error}}</div>
    <div class="tools"><t-button variant="outline" theme="default" :disabled="busy" @click="dialog=null">取消</t-button>
     <t-button type="submit" :loading="busy" :disabled="dialog.action!=='unbind'&&reason.trim().length<2">确认</t-button></div>
   </form>
  </t-dialog>
 </section>
</template>
<style scoped>
.hosting{display:grid;gap:16px;min-width:0;grid-template-columns:minmax(0,1fr);color:var(--ink);line-height:1.55;overflow-wrap:anywhere}
.hosting article{display:grid;grid-template-columns:minmax(0,1fr);gap:14px;padding:22px;border:1px solid var(--stroke);border-radius:14px;background:var(--surface)}
.hosting :is(h2,h3,p){margin:0}.hosting h2{font-size:21px}.hosting h3{font-size:16px}
.hosting p,.record span,.binding span{color:var(--sub);font-size:13px}.hosting .danger{color:var(--td-error-color)}
.row,.tools{display:flex;align-items:center;gap:10px;flex-wrap:wrap;justify-content:space-between}
.row>*{min-width:0}.row>:deep(.t-input__wrap){flex:1 1 190px}
.tools{justify-content:flex-end;gap:6px}.record{display:grid;grid-template-columns:74px minmax(0,1fr);gap:8px;background:var(--soft);border-radius:9px;padding:13px}
.record code{font-size:13px;user-select:all;white-space:normal}.binding{border-top:1px solid var(--stroke);padding-top:12px;display:grid;gap:10px;grid-template-columns:minmax(0,1fr)}
@media(max-width:600px){.hosting article{padding:14px}.record{grid-template-columns:minmax(0,1fr);gap:4px}.tools{margin-left:auto}.hosting header>div{flex:1}}
</style>
