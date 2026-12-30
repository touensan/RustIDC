<script>
import { h, reactive } from 'vue'

// Keep operator credentials separate from editable records and plugin previews.
export function useVerification(){
  const state=reactive({password:'',code:'',required:false,show:false,error:''})
  function reset(required=false){
    Object.assign(state,{password:'',code:'',required,show:false,error:''})
  }
  function payload(){
    return {password:state.password,totpCode:state.required||state.show?state.code.trim():''}
  }
  function failed(e){
    if(e.code==='MFA_REQUIRED'||e.code==='MFA_INVALID'||e.details?.mfaRequired)state.required=true
    state.code=''
    state.error=e.message
  }
  return {state,reset,payload,failed}
}

export const OperatorFields={
  props:{verification:{type:Object,required:true}},
  setup(props){
    const v=props.verification.state
    return ()=>h('div',{class:'operatorVerification'},[
      h('label',['管理员密码',h('input',{type:'password',required:true,autocomplete:'current-password',
        value:v.password,onInput:e=>v.password=e.target.value})]),
      !v.required&&h('label',{class:'operatorToggle'},[h('input',{type:'checkbox',checked:v.show,
        onChange:e=>{v.show=e.target.checked;v.code=''}}),'使用二次验证码']),
      (v.required||v.show)&&h('label',['二次验证码',h('input',{required:true,name:'totpCode',autocomplete:'one-time-code',
        inputmode:'numeric',pattern:'[0-9]{6}',maxlength:6,placeholder:'6 位动态码',value:v.code,onInput:e=>v.code=e.target.value})]),
      v.error&&h('span',{role:'alert'},v.error)
    ])
  }
}
</script>

<script setup>
import {computed,ref,watch,onMounted} from 'vue'
import {MessagePlugin} from 'tdesign-vue-next'
import {api} from '../api'
import {time} from './model'
import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'

const props=defineProps({user:Object,enrollment:Boolean})
const emit=defineEmits(['enrolled'])
const fallback=ref(), actor=computed(()=>props.user||fallback.value)
const manage=computed(()=>!props.enrollment && (actor.value?.permissions?.some(p=>p==='*'||p==='security.manage')
  ?? (actor.value?.roleCode==='super_admin')))
const tabs=['员工与角色分配','角色权限树','MFA 与安全策略']
const tab=ref(0), security=computed(()=>!manage.value||tab.value===2)
const staff=ref([]),roles=ref([]),catalog=ref([]),policy=ref(),addresses=ref('')
const choices=computed(()=>roles.value.map(r=>({id:r.id,label:r.name})))
const mfa=ref(),setup=ref(),codes=ref([]),password=ref(''),code=ref('')
const busy=ref(false),failure=ref(''),dialog=ref(),draft=ref()
const operator=useVerification(),policyAuth=useVerification()
const enabled=computed(()=>mfa.value?.enabled??!!actor.value?.mfaEnabled)
const ips=computed(()=>[...new Set(addresses.value.split(/\r?\n/).map(x=>x.trim()).filter(Boolean))])
function setPolicy(data){
  policy.value=data
  addresses.value=data.ipAllowlist.join('\n')
}
async function loadRoles(){
  const data=await api('/admin/roles')
  roles.value=data.roles
  catalog.value=data.permissionCatalog
}
async function loadStaff(){staff.value=(await api('/admin/staff')).staff}
async function loadMfa(){mfa.value=await api('/admin/mfa')}
async function load(){
  failure.value=''
  const tasks=[loadMfa()]
  if(manage.value)tasks.push(loadStaff(),loadRoles(),api('/admin/security').then(setPolicy))
  const results=await Promise.allSettled(tasks)
  failure.value=results.find(r=>r.status==='rejected')?.reason.message||''
}
onMounted(async()=>{
  if(!props.user){
    try{fallback.value=(await api('/auth/state')).user}
    catch(e){MessagePlugin.error(e.message)}
  }
  await load()
})
watch(()=>props.user?.id,()=>{tab.value=0;close();load()})
watch(()=>props.enrollment,required=>{
  tab.value=required||!manage.value?0:2
  close()
  load()
})
watch(enabled,value=>policyAuth.reset(value),{immediate:true})
function clearFactor(){setup.value=null;password.value=code.value=''}
watch(security,()=>{clearFactor();policyAuth.reset(enabled.value)})
function close(){
  dialog.value=draft.value=null
  operator.reset()
}
function edit(kind,row){
  const isStaff=kind==='staff'
  const title=isStaff?(row?'修改角色 / 启停':'新增员工'):kind==='delete'?'删除角色':row?'编辑权限':'新建角色'
  dialog.value={kind,title,row}
  draft.value=isStaff?(row?{roleId:row.roleId,active:row.active}:{username:'',email:'',initialPassword:'',roleId:''})
    :row?{id:row.id,name:row.name,description:row.description,code:row.code,permissions:[...row.permissions]}
    :{name:'',description:'',code:'',permissions:['overview.read']}
  operator.reset(enabled.value)
}
function toggleGroup(group,checked){
  const set=new Set(draft.value.permissions)
  for(const {code} of group.items){
    if(checked)set.add(code)
    else if(code!=='overview.read')set.delete(code)
  }
  draft.value.permissions=[...set]
}
async function save(){
  if(busy.value)return
  const {kind,row}=dialog.value
  const path=kind==='staff'?'staff'+(row?'/'+row.uid:''):kind==='delete'?'roles/'+row.id+'/delete':'roles'
  busy.value=true
  try{
    await api('/admin/'+path,{...(kind==='delete'?{}:draft.value),...operator.payload()})
    close()
    MessagePlugin.success(kind==='delete'?'角色已删除':'已保存')
    await Promise.all(kind==='staff'?[loadStaff()]:[loadStaff(),loadRoles()])
  }catch(e){
    if(dialog.value)operator.failed(e)
    else failure.value='操作成功，列表刷新失败。'+e.message
  }finally{busy.value=false}
}
async function factor(action){
  if(busy.value)return
  busy.value=true
  try{
    const result=await api('/admin/mfa/'+action,action==='setup'?{}:{password:password.value,totpCode:code.value})
    if(action==='setup'){setup.value=result;return}
    clearFactor()
    codes.value=result.recoveryCodes||[]
    mfa.value={enabled:result.enabled,recoveryRemaining:codes.value.length}
    if(result.enabled && props.enrollment){emit('enrolled');return}
    if(!result.enabled)MessagePlugin.success('MFA 已关闭')
    await Promise.all(manage.value?[loadMfa(),loadStaff()]:[loadMfa()])
  }catch(e){code.value='';MessagePlugin.error(e.message)}
  finally{busy.value=false}
}
async function copy(value){
  try{await navigator.clipboard.writeText(value);MessagePlugin.success('已复制')}
  catch{MessagePlugin.error('无法访问剪贴板，请手动复制')}
}
async function savePolicy(){
  if(busy.value)return
  busy.value=true
  try{
    setPolicy(await api('/admin/security',{ipAllowlist:ips.value,requireMfaForAdmins:policy.value.requireMfaForAdmins,...policyAuth.payload()}))
    policyAuth.reset(enabled.value)
    MessagePlugin.success('安全策略已保存')
  }catch(e){policyAuth.failed(e)}
  finally{busy.value=false}
}
</script>

<template>
<section class="staffDesk">
  <SectionTabs v-model="tab" :items="manage?tabs:[tabs[2]]"/>
  <p v-if="failure" role="alert">{{failure}} <button class="link" @click="load">重新加载</button></p>
  <template v-if="!security && tab===0">
    <div class="line"><h2>员工账号 · {{staff.length}}</h2><t-button :disabled="!roles.length||busy" @click="edit('staff')">新增员工</t-button></div>
    <table class="ops-table">
      <thead><tr><th>账号 / 用户名</th><th>邮箱</th><th>所属角色</th><th>MFA</th><th>在线会话</th><th>账户状态</th><th>操作</th></tr></thead>
      <tbody><tr v-for="s in staff" :key="s.uid">
        <td data-label="账号 / 用户名"><span>{{s.accountNo??s.uid}}<small>{{s.username||s.name}}</small></span></td>
        <td data-label="邮箱">{{s.email}}</td>
        <td data-label="所属角色"><span class="badge" :class="{active:s.roleName}">{{s.roleName||'角色已失效'}}</span></td>
        <td data-label="MFA"><span class="badge" :class="{active:s.mfaEnabled}">{{s.mfaEnabled?'已启用':'未开启'}}</span></td>
        <td data-label="在线会话">{{s.activeSessions??s.sessionCount??'—'}}</td>
        <td data-label="账户状态"><span class="badge" :class="{active:s.active}">{{s.active?'启用':'停用'}}</span></td>
        <td data-label="操作"><span v-if="s.uid===actor?.id">当前账号</span><button v-else class="link" :disabled="busy||!roles.length" @click="edit('staff',s)">修改角色 / 启停</button></td>
      </tr></tbody>
    </table>
  </template>
  <template v-else-if="!security">
    <div class="line"><h2>角色权限树</h2><t-button :disabled="busy||!catalog.length" @click="edit('role')">新建角色</t-button></div>
    <div class="cards">
      <article v-for="r in roles" :key="r.id" class="panel">
        <div class="line"><b>{{r.name}}</b><span class="badge">{{r.isSystem?'系统内置':'自定义'}}</span></div>
        <small>{{r.code}} · {{r.permissions.includes('*')?'全部权限':r.permissions.length+' 项权限'}}</small>
        <p v-if="r.description">{{r.description}}</p>
        <div class="actions"><button class="link" :disabled="busy" @click="edit('role',r)">编辑权限</button>
          <button v-if="!r.isSystem" class="danger" :disabled="busy" @click="edit('delete',r)">删除角色</button></div>
      </article>
    </div>
  </template>
  <div v-else class="cards security">
    <section v-if="mfa" class="panel">
      <div class="line"><h2>我的二次认证</h2><span class="badge" :class="{active:mfa.enabled}">{{mfa.enabled?'已开启':'未开启'}}</span></div>
      <small>绑定时间 {{time(mfa.enrolledAt)}} · 剩余恢复码 {{mfa.recoveryRemaining}} 组</small>
      <template v-if="!mfa.enabled&&!setup">
        <p>使用身份验证器生成每 30 秒更新的动态码，保护后台登录和敏感操作。</p>
        <t-button :disabled="busy" @click="factor('setup')">开始绑定 TOTP</t-button>
      </template>
      <form v-else class="stack" @submit.prevent="factor(mfa.enabled?'disable':'enable')">
        <div v-if="setup" class="panel soft">
          <b>在身份验证器中添加 {{setup.account}}</b>
          <small>手动输入 Base32 密钥，或导入以下链接。请勿分享这些信息。</small>
          <code>{{setup.secretBase32}}</code><button class="link" type="button" @click="copy(setup.secretBase32)">复制密钥</button>
          <code>{{setup.otpauthUri}}</code><button class="link" type="button" @click="copy(setup.otpauthUri)">复制绑定链接</button>
        </div>
        <label>当前密码<input v-model="password" type="password" required autocomplete="current-password"/></label>
        <label>{{mfa.enabled?'6 位动态码或恢复码':'6 位动态码'}}<input v-model.trim="code" required autocomplete="one-time-code" :inputmode="mfa.enabled?'text':'numeric'" :pattern="mfa.enabled?'[0-9]{6}|[A-Za-z2-7]{4}-[A-Za-z2-7]{4}':'[0-9]{6}'"/></label>
        <div class="actions"><t-button type="submit" :theme="mfa.enabled?'danger':'primary'" :disabled="busy">{{mfa.enabled?'关闭 MFA':'确认启用 MFA'}}</t-button>
          <button v-if="setup" type="button" :disabled="busy" @click="clearFactor">取消绑定</button></div>
      </form>
    </section>
    <form v-if="manage&&policy" class="panel" @submit.prevent="savePolicy">
      <h2>后台 IP 白名单与安全策略</h2>
      <div class="line"><span>您当前访问 IP：{{policy.currentIp}}</span><button type="button" class="link" :disabled="!policy.currentIp||ips.includes(policy.currentIp)" @click="addresses=[...ips,policy.currentIp].join('\n')">加入当前 IP</button></div>
      <label>允许访问的 IP 或 CIDR<textarea rows="5" v-model="addresses" spellcheck="false" placeholder="每行一条，留空不限制访问"/></label>
      <label class="check"><t-switch v-model="policy.requireMfaForAdmins"/>所有管理员必须开启 MFA</label>
      <OperatorFields :verification="policyAuth"/>
      <t-button type="submit" :disabled="busy">保存安全策略</t-button>
    </form>
  </div>
</section>
<t-dialog v-if="dialog" visible :header="dialog.title" :width="dialog.kind==='role'?'min(760px,94vw)':'min(460px,94vw)'" placement="center" :footer="false" :close-on-overlay-click="false" @close="!busy&&close()">
  <form class="staffDesk stack modalBody" @submit.prevent="save">
    <template v-if="dialog.kind==='staff'">
      <template v-if="!dialog.row">
        <label>用户名<input v-model.trim="draft.username" required autocomplete="off"/></label>
        <label>邮箱<input v-model.trim="draft.email" type="email" required/></label>
        <label>初始密码<input v-model="draft.initialPassword" type="password" minlength="8" required autocomplete="new-password" placeholder="至少 8 个字符，与管理员密码不同"/></label>
      </template>
      <b v-else>{{dialog.row.username||dialog.row.name}} · {{dialog.row.email}}</b>
      <div>分配角色<ChoiceMenu v-model="draft.roleId" :choices="choices" label="分配角色" search="查找角色" v-slot="{item}">{{item.label}}</ChoiceMenu></div>
      <label v-if="dialog.row" class="check"><t-switch v-model="draft.active"/>启用账号</label>
      <small v-if="dialog.row&&!draft.active" class="danger">停用后将结束该员工的所有会话。</small>
    </template>
    <template v-else-if="dialog.kind==='role'">
      <div class="cards">
        <label>角色名称<input required maxlength="64" v-model.trim="draft.name"/></label>
        <label>角色编码<input required maxlength="32" pattern="[a-z0-9_]+" placeholder="小写字母、数字和下划线" :disabled="!!dialog.row" v-model.trim="draft.code"/></label>
      </div>
      <label>角色说明<input maxlength="200" v-model.trim="draft.description"/></label>
      <small>{{draft.code==='super_admin'?'超级管理员始终拥有全部权限。':'所有角色均保留查看概览权限。'}}</small>
      <div class="cards">
        <div class="panel soft" v-for="group in catalog" :key="group.group">
          <div class="line"><b>{{group.group}}</b>
            <label class="check"><input type="checkbox" :disabled="draft.code==='super_admin'"
              :checked="draft.code==='super_admin'||group.items.every(i=>draft.permissions.includes(i.code))"
              @change="toggleGroup(group,$event.target.checked)"/>全选分组</label></div>
          <label class="check" v-for="i in group.items" :key="i.code">
            <input v-if="draft.code==='super_admin'" type="checkbox" disabled checked/>
            <input v-else type="checkbox" v-model="draft.permissions" :value="i.code" :disabled="i.code==='overview.read'"/>{{i.label}}
          </label>
        </div>
      </div>
    </template>
    <p v-else class="danger">确认删除「{{draft.name}}」？请先为使用此角色的员工分配其他角色。</p>
    <OperatorFields :verification="operator"/>
    <div class="actions"><t-button type="button" theme="default" :disabled="busy" @click="close">取消</t-button>
      <t-button type="submit" :theme="dialog.kind==='delete'?'danger':'primary'" :loading="busy" :disabled="busy||(dialog.kind==='staff'&&!choices.some(c=>c.id===draft.roleId))">{{dialog.kind==='delete'?'确认删除':'确认保存'}}</t-button></div>
  </form>
</t-dialog>
<t-dialog v-if="codes.length" visible header="MFA 已启用" width="min(440px,94vw)" placement="center" :footer="false" :close-btn="false" :close-on-esc-keydown="false" :close-on-overlay-click="false">
  <div class="staffDesk stack modalBody">
    <b class="danger">恢复码仅展示一次，请离线妥善保存</b>
    <div class="recovery"><code v-for="item in codes" :key="item">{{item}}</code></div>
    <t-button variant="outline" @click="copy(codes.join('\n'))">复制全部恢复码</t-button>
    <t-button @click="codes=[]">我已保存</t-button>
  </div>
</t-dialog>
</template>

<style>
.operatorVerification,.operatorVerification label{display:grid;grid-template-columns:minmax(0,1fr);gap:7px;min-width:0;overflow-wrap:anywhere}
.operatorVerification{gap:12px}
.operatorVerification .operatorToggle{display:flex;align-items:center}
.operatorVerification input[type=checkbox]{accent-color:var(--mint-solid)}
.operatorVerification input:not([type=checkbox]){min-width:0;width:100%;box-sizing:border-box;border:1px solid var(--stroke);border-radius:8px;padding:9px 11px;background:var(--surface);color:var(--ink);font-size:16px}
.operatorVerification [role=alert]{color:#d54941}
:root[theme-mode="dark"] .operatorVerification [role=alert]{color:#f87171}
</style>
<style scoped>
.staffDesk{min-width:0;overflow-wrap:anywhere;color:var(--ink);--danger:#d54941;--accent:var(--mint-solid)}
:root[theme-mode="dark"] .staffDesk{--danger:#f87171;--accent:var(--mint)}
.staffDesk :is(h2,p){margin:0}
.staffDesk h2{font-size:17px}
.staffDesk small{color:var(--sub)}
.staffDesk .danger,.staffDesk [role=alert]{color:var(--danger)}
.line,.actions,.check{display:flex;align-items:center;gap:9px;flex-wrap:wrap}
.line{justify-content:space-between}
.staffDesk>.line{margin:16px 0}
.cards,.stack,.panel,label:not(.check){display:grid;grid-template-columns:minmax(0,1fr);gap:14px;min-width:0;align-content:start}
.cards{grid-template-columns:repeat(auto-fit,minmax(min(100%,260px),1fr))}
.security{grid-template-columns:repeat(auto-fit,minmax(min(100%,350px),1fr));align-items:start}
.panel{padding:16px;border:1px solid var(--edge);background:var(--surface);border-radius:12px}
.soft,.recovery{background:var(--soft);gap:9px}
.panel .link{justify-self:start}
.badge{display:inline-block;border-radius:20px;padding:4px 9px;background:var(--soft);color:var(--sub);font-size:13px}
.badge.active{color:var(--accent);background:var(--mint-wash)}
.modalBody{max-height:68dvh;overflow:auto;padding:3px 6px}
label:not(.check){gap:6px}
input[type=checkbox]{accent-color:var(--mint-solid)}
input:not([type=checkbox]),textarea{box-sizing:border-box;width:100%;min-width:0;border:1px solid var(--stroke);border-radius:8px;color:inherit;background:var(--surface);padding:9px 11px;font-size:16px}
textarea{resize:vertical}
code{white-space:normal;overflow-wrap:anywhere;user-select:all;min-width:0}
.recovery{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));text-align:center;padding:15px;border-radius:10px;font-size:16px}
@media(max-width:540px){.panel{padding:12px}.staffDesk :deep(.sectionTabs button){flex:1 1 0;white-space:normal;padding-inline:4px;min-width:0}}
</style>
