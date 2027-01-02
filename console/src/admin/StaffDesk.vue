<script>
import { h, reactive } from 'vue'

// Keep operator credentials separate from editable records and plugin previews.
export function useVerification(){
  const state=reactive({password:'',code:'',required:false,error:''})
  function reset(required=false){
    Object.assign(state,{password:'',code:'',required,error:''})
  }
  function payload(){
    return {password:state.password,totpCode:state.required?state.code.trim():''}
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
      v.required&&h('label',['二次验证码',h('input',{required:true,name:'totpCode',autocomplete:'one-time-code',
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
import UserAvatar from '../UserAvatar.vue'
import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'

const props=defineProps({user:Object})
const fallback=ref(), actor=computed(()=>props.user||fallback.value)
const manage=computed(()=>actor.value?.permissions?.some(p=>p==='*'||p==='security.manage')
  ?? (actor.value?.roleCode==='super_admin'))
const tabs=['员工账号','角色与权限','访问限制']
const tab=ref(0), security=computed(()=>!manage.value||tab.value===2)
const staff=ref([]),roles=ref([]),catalog=ref([]),policy=ref(),addresses=ref('')
const choices=computed(()=>roles.value.map(r=>({id:r.id,label:r.name})))
const busy=ref(false),failure=ref(''),dialog=ref(),draft=ref()
const operator=useVerification(),policyAuth=useVerification()
const loading=ref(true)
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
async function load(){
  failure.value=''
  loading.value=true
  const results=await Promise.allSettled(manage.value?[loadStaff(),loadRoles(),api('/admin/security').then(setPolicy)]:[])
  loading.value=false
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
watch(tab,()=>policyAuth.reset())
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
  operator.reset()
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
async function savePolicy(){
  if(busy.value)return
  busy.value=true
  try{
    setPolicy(await api('/admin/security',{ipAllowlist:ips.value,...policyAuth.payload()}))
    policyAuth.reset()
    MessagePlugin.success('访问限制已保存')
  }catch(e){policyAuth.failed(e)}
  finally{busy.value=false}
}
</script>

<template>
<section class="staffDesk">
  <div v-if="!manage" class="panel blank"><b>{{user?.name||user?.email}}</b><p>{{user?.roleName||'员工账号'}}。员工和权限由超级管理员管理。</p></div>
  <template v-else>
  <SectionTabs v-model="tab" :items="tabs"/>
  <p v-if="failure" role="alert">{{failure}} <button class="link" @click="load">重新加载</button></p>
  <section v-if="tab===0" class="panel">
    <div class="line"><div><h2>员工账号</h2><small>共 {{staff.length}} 人，可分别设置角色和启停</small></div><t-button :disabled="!roles.length||busy" @click="edit('staff')"><template #icon><Glyph n="Add"/></template>新增员工</t-button></div>
    <p v-if="!staff.length" class="blank">{{loading?'正在读取员工…':'暂无员工账号'}}</p>
    <ul v-else class="people">
      <li v-for="s in staff" :key="s.uid" :class="{stopped:!s.active}">
        <UserAvatar :seed="s.username||s.name||s.uid" size="40px"/>
        <div class="who"><b>{{s.username||s.name}}<span v-if="s.uid===actor?.id" class="badge">当前账号</span></b><small>{{s.email}}</small></div>
        <dl>
          <div><dt>账号</dt><dd>{{s.accountNo??'—'}}</dd></div>
          <div><dt>角色</dt><dd><span class="badge" :class="{active:s.roleName}">{{s.roleName||'角色已失效'}}</span></dd></div>
          <div><dt>在线会话</dt><dd>{{s.activeSessions??s.sessionCount??'—'}}</dd></div>
          <div><dt>状态</dt><dd><span class="badge" :class="s.active?'active':'off'">{{s.active?'启用':'停用'}}</span></dd></div>
        </dl>
        <t-button v-if="s.uid!==actor?.id" theme="default" variant="outline" :disabled="busy||!roles.length" @click="edit('staff',s)">编辑</t-button>
      </li>
    </ul>
  </section>
  <template v-else-if="tab===1">
    <div class="line"><h2>角色与权限</h2><t-button :disabled="busy||!catalog.length" @click="edit('role')">新建角色</t-button></div>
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
    <form v-else-if="policy" class="panel narrow" @submit.prevent="savePolicy">
      <div><h2>后台访问限制</h2><small>只允许名单内的 IP 打开运营后台。留空不限制。</small></div>
      <div class="line"><span>当前 IP　<b>{{policy.currentIp}}</b></span><button type="button" class="link" :disabled="!policy.currentIp||ips.includes(policy.currentIp)" @click="addresses=[...ips,policy.currentIp].join('\n')">加入当前 IP</button></div>
      <label>允许访问的 IP 或 CIDR<textarea rows="5" v-model="addresses" spellcheck="false" placeholder="每行一条，留空不限制访问"/></label>
      <OperatorFields :verification="policyAuth"/>
      <t-button type="submit" :disabled="busy">保存</t-button>
    </form>
  </template>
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
</template>

<style>
.operatorVerification,.operatorVerification label{display:grid;grid-template-columns:minmax(0,1fr);gap:7px;min-width:0;overflow-wrap:anywhere}
.operatorVerification{gap:12px}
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
.narrow{max-width:640px}
.staffDesk>.panel{margin-top:14px;padding:20px}
.panel h2+small{display:block;margin-top:3px}
.blank{text-align:center;color:var(--sub);padding:30px 12px}
.people{display:grid;gap:10px;list-style:none;margin:0;padding:0}
.people li{display:grid;grid-template-columns:40px minmax(150px,1.1fr) minmax(0,2fr) auto;align-items:center;gap:14px;padding:14px 16px;border:1px solid var(--edge);border-radius:12px;min-width:0}
.people li.stopped{background:var(--soft)}
.who{display:grid;gap:2px;min-width:0}
.who b{display:flex;align-items:center;flex-wrap:wrap;gap:6px;font-weight:600}
.people dl{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:10px;margin:0}
.people dt{font-size:12px;color:var(--sub);margin-bottom:3px}
.people dd{margin:0;font-variant-numeric:tabular-nums}
.badge.off{color:var(--danger);background:color-mix(in srgb,var(--danger) 9%,var(--surface))}
.panel{padding:16px;border:1px solid var(--edge);background:var(--surface);border-radius:12px}
.soft{background:var(--soft);gap:9px}
.panel .link{justify-self:start}
.badge{display:inline-block;border-radius:20px;padding:4px 9px;background:var(--soft);color:var(--sub);font-size:13px}
.badge.active{color:var(--accent);background:var(--mint-wash)}
.modalBody{max-height:68dvh;overflow:auto;padding:3px 6px}
label:not(.check){gap:6px}
input[type=checkbox]{accent-color:var(--mint-solid)}
input:not([type=checkbox]),textarea{box-sizing:border-box;width:100%;min-width:0;border:1px solid var(--stroke);border-radius:8px;color:inherit;background:var(--surface);padding:9px 11px;font-size:16px}
textarea{resize:vertical}
@media(max-width:900px){
  .people li{grid-template-columns:40px minmax(0,1fr) auto}
  .people dl{grid-column:1/-1;grid-row:2;padding-top:12px;border-top:1px solid var(--edge)}
}
@media(max-width:540px){
  .people dl{grid-template-columns:repeat(2,minmax(0,1fr))}
  .staffDesk>.panel{padding:14px}
  .people li{padding:12px}
}
@media(max-width:540px){.panel{padding:12px}.staffDesk :deep(.sectionTabs button){flex:1 1 0;white-space:normal;padding-inline:4px;min-width:0}}
</style>
