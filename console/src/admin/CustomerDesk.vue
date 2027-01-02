<script setup>
import {siteName as defaultSiteName} from '../brand.js'
import UserAvatar from '../UserAvatar.vue'
import {OperatorFields,useVerification} from './StaffDesk.vue'
const verification=useVerification()
import InstanceStatus from '../InstanceStatus.vue'
import InstanceDesk from './InstanceDesk.vue'
import ActionIcon from '../ActionIcon.vue'
import {copy} from '../cloud'
import Pager from '../Pager.vue'
import { ref, computed, reactive, onMounted } from 'vue'

import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import { api, uuid, setImpersonationState } from '../api'
import { newPasswordError, passwordHint } from '../password'
import { money,time,historicStatus } from './model'
import { orderStatus } from '../model'
const props=defineProps({canCredit:Boolean,users:Map,instances:Array,row:Object,initial:String,sample:Object})
const emit=defineEmits(['managed','close','saved','credit','go'])
const r=props.row, legacy=r.origin==='legacy', editable=r.role!=='admin'
const machine=ref(null), task=ref(''), resultMessage=ref('')
const power={start:'开机',stop:'关机',reboot:'重启'}
function openMachine(row,key='edit'){
  task.value=key
  resultMessage.value=''
  machine.value=row
}
function done(result){
  const id=machine.value.id
  machine.value=null
  resultMessage.value=result.message
  emit('managed',result,id)
}
const address={origin:r.origin,source:r.source,id:r.id}
const riskTab='分组与风控'
const securityTab='安全与会话治理'
const tabs=['资料',...(!legacy && editable && !props.sample?[securityTab,riskTab]:[]),'积分',...(!legacy?['订单','商品','账单','流水']:[]),...(legacy||r.legacyId!=null?['原站订单']:[]),'操作记录']
const tab=ref('资料'), action=ref(props.initial), busy=ref(false), error=ref(''), detail=ref(null)
const labels={profile:'编辑资料',disable:'停用账户',enable:'启用账户',activate:'开通本地账户',reverify:'要求重新认证',points:'调整积分'}
const status=computed(()=>({passed:'已认证',pending:'待认证',starting:'申请中',failed:'申请失败',expired:'已过期',rejected:'未通过',revoked:'待重新认证'})[detail.value?.identity?.status]||'未认证')
const form=reactive({name:r.name,email:r.email||'',phone:r.phone||'',memo:'',initialPassword:'',reason:'',quantity:1,direction:1})
const history=ref(null),page=ref(1),size=ref(10),recordPage=ref(1),recordSize=ref(10)
const historyPager=reactive({page,size}), localPager=reactive({page:recordPage,size:recordSize})
const pager=computed(()=>tab.value==='原站订单'?historyPager:localPager)
const total=computed(()=>Number(r.points||0)+Number(form.quantity)*form.direction)
const collections=computed(()=>{
  const d=detail.value
  return {
    '订单':d.orders?.map(x=>[x.name,orderStatus(x.status)+' · '+money(x.amount),time(x.created),x.id]),
    '商品':d.instances??props.instances??[],
    '账单':d.bills?.map(x=>['订单 '+x.orderId,money(x.total),'已付 '+money(x.applied)+'　已取消 '+money(x.cancelled)]),
    '流水':d.ledger?.map(x=>[x.kind,money(x.amount),x.name,'可用余额 '+money(x.balance)+'　'+time(x.time)]),
    '积分':d.entries?.map(x=>[x.reason,(x.delta>0?'+':'')+x.delta,'结余 '+x.remaining+'　'+time(x.created),'经办 '+x.actor]),
    '原站订单':history.value?.rows.map(x=>[x.orderNo||x.id,money(x.amount),historicStatus(x.status)+'　'+time(x.created)]),
    '操作记录':d.events?.map(x=>[x.action,time(x.created),x.detail,'经办 '+x.actor])
  }
})
async function load(n=1) {
  error.value='';busy.value=true
  try{
    if(!detail.value){
      detail.value=props.sample||await api('/admin/customers/detail',address)
      form.memo=detail.value.memo
    }
    if(tab.value==='原站订单'){
      history.value=await api('/admin/customers/history',{source:r.source,clientId:String(r.legacyId??r.id),page:n,size:size.value})
      page.value=n
    }
  }catch(e){error.value=e.message}finally{busy.value=false}
}
onMounted(()=>load())
function switchTo(next,op=''){
  if(busy.value)return
  recordPage.value=1;tab.value=next;action.value=op;error.value=''
  verification.reset()
  Object.assign(form,{name:r.name,email:r.email||'',phone:r.phone||'',memo:detail.value.memo,reason:'',initialPassword:'',quantity:1,direction:1})
  if(next===securityTab)loadSecurity()
  if(next===riskTab)loadRestrictions()
  if(next==='原站订单'&&!history.value)load()
}
async function submit(){
  if(!editable||busy.value)return
  const op=action.value
  if(op==='activate'){
    error.value=newPasswordError(form.initialPassword)
    if(error.value)return
  }
  const extra={
    profile:{name:form.name,phone:form.phone,email:form.email,memo:form.memo},
    activate:{name:form.name,email:form.email,initialPassword:form.initialPassword},
    points:{delta:form.quantity*form.direction},
    reverify:{attempt:detail.value.identity?.id}
  }[op]
  busy.value=true;error.value=''
  try{
    if(props.sample){
      if(op==='points'&&(!Number.isSafeInteger(extra.delta)||total.value<0))throw Error('积分调整量无效')
      const at=Date.now(), actor='体验管理员', row={...r}
      if(op==='profile')Object.assign(row,extra)
      if(op==='enable'||op==='disable')row.disabled=Number(op==='disable')
      if(op==='points'){
        row.points=total.value
        row.entries=[{created:at,remaining:total.value,delta:extra.delta,reason:form.reason,actor},...props.sample.entries]
      }
      row.events=[{created:at,action:labels[op],detail:form.reason,actor},...props.sample.events]
      emit('saved','体验修改已保存在当前列表',row)
      return
    }
    const result=await api('/admin/customers/change',{...address,action:op,revision:r.revision,reason:form.reason.trim(),...verification.payload(),...extra})
    emit('saved',result.message)
  }catch(e){verification.failed(e)}finally{busy.value=false}
}
const canDebit=computed(()=>props.canCredit && editable && !legacy && !props.sample && !r.disabled && Number.isSafeInteger(r.balance))
const legacyAmount=ref(0),confirmLegacy=ref(false)
onMounted(async()=>{
  if(!canDebit.value||!r.legacyId)return
  try{legacyAmount.value=(await api('/admin/credits/legacy',{uid:r.id}))?.amountFen||0}catch(e){error.value=e.message}
})
async function carry(){
  if(!legacyAmount.value||busy.value)return
  busy.value=true
  try{
    const saved=await api('/admin/credits/legacy',{uid:r.id,claim:true,...verification.payload()},'POST',uuid())
    if(!saved?.claimed)throw Error('已承接或清单有变，请刷新后查看')
    legacyAmount.value=0;confirmLegacy.value=false
    emit('saved','已承接旧站余额 '+money(saved.amountFen))
  }catch(e){verification.failed(e)}finally{busy.value=false}
}
const debit=ref(null)
const debitCategories=[
  {id:'correction',label:'账务纠错'},{id:'fee',label:'费用补扣'},
  {id:'clawback',label:'佣金追回'},{id:'other',label:'其他原因'}
]
const debitFen=computed(()=>Math.round(Number(debit.value?.amount)*100))
function toggleDebit(open){
  if(busy.value)return
  verification.reset()
  debit.value=open?{key:uuid(),category:'correction',amount:'',reason:'',uncertain:false}:null
}
async function submitDebit(){
  const d=debit.value, amountFen=debitFen.value
  if(!canDebit.value || busy.value || !d || !Number.isSafeInteger(amountFen) ||
    amountFen<1 || amountFen>Math.min(r.balance,100000000) || [...d.reason].length<2)return
  busy.value=true
  verification.state.error=''
  try{
    const result=await api('/admin/wallets/debit',{
      uid:r.id,category:d.category,reason:d.reason,amountFen,...verification.payload()
    },'POST',d.key)
    verification.reset()
    debit.value=null
    emit('saved','已扣减 '+money(result.amountFen)+'，可用余额 '+money(result.balanceFen))
  }catch(e){
    verification.failed(e)
    if(!e.status || e.status>=500){
      d.uncertain=true
      verification.state.error='未确认扣款结果。可用原请求重试，或关闭后先核对流水。'
    }
  }finally{busy.value=false}
}
const securityPath='/admin/customers/'+encodeURIComponent(r.id)
const flags={blockLogin:'禁止登录',blockOrder:'禁止下单',blockWithdraw:'禁止提现',blockExchange:'禁止交易市场',blockApi:'禁止开放 API'}
const restrictions=ref(null),groupChoices=ref([]),impersonation=ref(null),riskNotice=ref('')
async function loadRestrictions(){
  busy.value=true
  restrictions.value=null
  riskNotice.value=error.value=''
  try{
    const [data,groups]=await Promise.all([api(securityPath+'/restrictions'),api('/admin/customer-groups')])
    groupChoices.value=groups.map(g=>({id:g.id,label:g.name}))
    restrictions.value=data
  }catch(e){error.value=e.message}
  finally{busy.value=false}
}
async function saveRestrictions(){
  if(!restrictions.value||busy.value)return
  const {groupId,note}=restrictions.value
  const body={groupId,note}
  for(const key of Object.keys(flags))body[key]=restrictions.value[key]
  if(body.blockLogin&&!window.confirm('禁止登录会立即撤销客户所有会话，确认保存？'))return
  busy.value=true
  riskNotice.value=error.value=''
  try{
    restrictions.value=await api(securityPath+'/restrictions',body)
    riskNotice.value='分组和风控限制已保存'
  }catch(e){error.value=e.message}
  finally{busy.value=false}
}
function toggleImpersonation(open){
  if(busy.value)return
  verification.reset()
  impersonation.value=open?{reason:''}:null
}
async function startImpersonation(){
  const reason=impersonation.value?.reason.trim()
  if(busy.value||!reason||[...reason].length<4)return
  busy.value=true
  try{
    const data=await api(securityPath+'/impersonate',{reason,...verification.payload()})
    verification.reset()
    try{
      setImpersonationState(data)
    }catch{} // The server also sets an HttpOnly cookie.
    window.history.replaceState(null,'','/console/#/overview')
    location.reload()
  }catch(e){verification.failed(e)}
  finally{busy.value=false}
}
const devices=ref(null), denied=ref(false), needsCode=ref(false), securityMessage=ref('')
const reset=reactive({password:'',totpCode:'',newPassword:''})
const temporaryPassword=ref('')
function securityError(e){
  if(e.code==='MFA_REQUIRED'||e.code==='MFA_INVALID'||e.details?.mfaRequired){
    needsCode.value=true
    reset.totpCode=''
  }else if(e.status===403 && e.code!=='LOGIN_INVALID'){
    denied.value=true
    devices.value=null
    closeReset()
  }
  error.value=e.message
}
async function loadSecurity(){
  busy.value=true
  devices.value=null
  denied.value=false
  securityMessage.value=error.value=''
  try{
    const [data,state]=await Promise.all([api(securityPath+'/sessions'),api('/auth/state')])
    needsCode.value=!!state.user?.mfaEnabled
    devices.value=data.sessions
  }catch(e){securityError(e)}finally{busy.value=false}
}
async function revoke(item){
  if(busy.value||!devices.value)return
  if(!item&&!window.confirm('确认强制退出该客户的全部登录设备？'))return
  busy.value=true
  securityMessage.value=error.value=''
  try{
    await api(securityPath+'/sessions/revoke',item?{sessionId:item.sessionId}:{all:true})
    devices.value=item?devices.value.filter(d=>d.sessionId!==item.sessionId):[]
    securityMessage.value=item?'已撤销此会话。':'已撤销全部会话。'
  }catch(e){securityError(e)}finally{busy.value=false}
}
function closeReset(){
  reset.password=reset.totpCode=reset.newPassword=temporaryPassword.value=''
  action.value=error.value=securityMessage.value=''
}
// This endpoint uses 401 for a second factor. The shared client ends the session on any non-auth 401.
async function resetCustomer(){
  if(busy.value||denied.value||!devices.value)return
  error.value=reset.newPassword?newPasswordError(reset.newPassword):''
  if(error.value)return
  busy.value=true
  try{
    const data=await api(securityPath+'/reset-password',reset)
    if(!data.temporaryPassword)throw Error()
    closeReset()
    devices.value=[]
    temporaryPassword.value=data.temporaryPassword
    action.value='temporary'
  }catch(e){
    if(e.status)securityError(e)
    else error.value='未收到重置结果，请先核对客户状态。'
  }finally{busy.value=false}
}
</script>
<template>
  <InstanceDesk v-if="machine" :row="machine" :initial="task" :users="users" :preview="!!sample" @close="machine=null" @saved="done"/>
  <t-dialog v-else-if="impersonation" key="impersonate" visible header="受控以客户身份登录（只读排查）" width="min(460px,94vw)" placement="center"
    :footer="false" :close-btn="!busy" :close-on-overlay-click="false" @close="toggleImpersonation(false)">
    <form class="customerDesk debitForm" @submit.prevent="startImpersonation">
      <p class="securityWarning">{{r.name}} · {{r.id}}　只读会话有效期 15 分钟，操作将记入审计日志。</p>
      <label>排查原因<input v-model.trim="impersonation.reason" required minlength="4" maxlength="240" placeholder="请填写至少 4 个字"></label>
      <OperatorFields :verification="verification"/>
      <div class="deskTools">
        <t-button type="button" theme="default" variant="outline" :disabled="busy" @click="toggleImpersonation(false)">取消</t-button>
        <t-button type="submit" :loading="busy" :disabled="[...impersonation.reason].length<4">以客户身份登录</t-button>
      </div>
    </form>
  </t-dialog>
  <t-dialog v-else-if="debit" key="debit" visible header="人工余额扣减" width="min(460px,94vw)" placement="center"
    :footer="false" :close-btn="!busy" :close-on-overlay-click="false" @close="toggleDebit(false)">
    <form class="customerDesk debitForm" autocomplete="off" @submit.prevent="submitDebit">
      <b>{{r.name}} · {{r.accountNo??r.id}}</b>
      <p>当前可用余额 {{money(r.balance)}}</p>
      <p class="securityWarning">扣减立即生效，可用余额不能为负，冻结金额不参与扣减。</p>
      <label>扣减金额（元）<input type="number" step="0.01" min="0.01" :max="Math.min(r.balance,100000000)/100" required
        v-model="debit.amount" :readonly="busy || debit.uncertain"></label>
      <p v-if="debitFen>0" aria-live="polite">{{debitFen>r.balance?'可用余额不足':'扣减后余额 '+money(r.balance-debitFen)}}</p>
      <ChoiceMenu v-model="debit.category" :choices="debitCategories" label="扣减类别" :disabled="busy || debit.uncertain" v-slot="{item}">{{item.label}}</ChoiceMenu>
      <label>扣减原因<textarea rows="2" required minlength="2" maxlength="300" placeholder="至少填写两个字，记录在操作日志中"
        :readonly="busy || debit.uncertain" v-model.trim="debit.reason"></textarea></label>
      <OperatorFields :verification="verification"/>
      <div class="deskTools">
        <t-button type="button" theme="default" variant="outline" :disabled="busy" @click="toggleDebit(false)">取消</t-button>
        <t-button type="submit" theme="danger" :loading="busy" :disabled="!(debitFen>0 && debitFen<=r.balance) || [...debit.reason].length<2">
          {{debit.uncertain?'重试原扣减请求':'确认扣减'}}
        </t-button>
      </div>
    </form>
  </t-dialog>
  <t-dialog v-else visible :close-btn="!busy" header="客户管理" width="min(1080px,96vw)" placement="center" dialog-class-name="managementDialog" :footer="false" :close-on-overlay-click="!action && !busy" @close="!busy && emit('close')">
    <article class="customerDesk">
      <header class="clientHero">
        <UserAvatar :avatar="r.avatar" :seed="String(r.uid||r.id)" :email="r.email" size="52px"/>
        <div class="clientTitle">
          <div><h2 translate="no">{{r.name||'未命名客户'}}</h2>
            <span :class="{unavailable:r.disabled||legacy}">{{r.disabled?'已停用':legacy?'待开通':r.role==='admin'?'管理员':'已启用'}}</span>
          </div>
          <button class="link" @click="copy(String(r.accountNo??r.id))">{{legacy?'原站客户':'客户 ID'}} · {{r.accountNo??r.id}} <Glyph n="Copy"/></button>
        </div>
        <button v-if="!legacy&&!action" class="link productsLink" @click="emit('go',r.id)">管理名下产品 <Glyph n="ChevronRight"/></button>
      </header>
      <p v-if="sample" class="sampleHint"><Glyph n="InfoCircle"/> 体验账户 · 修改仅在当前列表生效，请勿填写真实个人信息。</p>
      <section v-if="!action&&detail&&legacyAmount">
        旧站余额待承接 {{money(legacyAmount)}} <t-button variant="outline" @click="verification.reset();confirmLegacy=true">承接余额</t-button>
        <t-dialog v-model:visible="confirmLegacy" header="承接旧站余额" :confirm-btn="{loading:busy}" @confirm="carry">
          <p>将以赠送方式记入 {{money(legacyAmount)}}，不计入实收。每位客户限一次。</p>
          <OperatorFields :verification="verification"/>
        </t-dialog>
      </section>
      <section v-if="!action&&detail" class="clientMetrics">
        <button v-if="!legacy" @click="switchTo('流水')"><span><Glyph n="Wallet"/>可用余额</span><strong>{{money(r.balance)}}</strong></button>
        <div v-if="!legacy"><span><Glyph n="LockOn"/>冻结金额</span><strong>{{money(r.frozen)}}</strong></div>
        <button @click="switchTo('积分')"><span><Glyph n="Certificate"/>可用积分</span><strong>{{r.points||0}}</strong></button>
        <button v-if="!legacy" @click="switchTo('商品')"><span><Glyph n="Server"/>名下产品</span><strong>{{collections['商品'].length}}</strong></button>
        <button @click="switchTo(legacy?'原站订单':'订单')"><span><Glyph n="FilePaste"/>订单</span><strong>{{r.orders??detail.orders?.length??0}}</strong></button>
      </section>
      <p v-if="!detail && !error">正在读取客户资料…</p>
      <template v-if="detail">
        <SectionTabs v-if="!action" :items="tabs" :model-value="tabs.indexOf(tab)" @update:model-value="switchTo(tabs[$event])"/>
        <section v-if="tab===riskTab" class="governance">
          <section class="riskBox">
            <h3>受控以客户身份登录（只读排查）</h3>
            <p class="securityWarning">只读访问客户控制台，有效期 15 分钟。排查原因将记入审计日志。</p>
            <t-button variant="outline" theme="danger" :disabled="busy" @click="toggleImpersonation(true)">以客户身份登录</t-button>
          </section>
          <section class="riskBox">
            <h3>客户分组与细粒度风控限制</h3>
            <form v-if="restrictions" @submit.prevent="saveRestrictions">
              <ChoiceMenu v-model="restrictions.groupId" label="客户分组" :choices="groupChoices" :disabled="busy" v-slot="{item}">{{item.label}}</ChoiceMenu>
              <div class="riskFlags">
                <label v-for="(label,key) in flags" :key="key" :class="{securityWarning:restrictions[key]}">
                  {{label}}<t-switch v-model="restrictions[key]" :disabled="busy"/>
                </label>
              </div>
              <label>风控备注<textarea v-model.trim="restrictions.note" maxlength="300" rows="2" :readonly="busy"></textarea></label>
              <div class="deskTools"><t-button type="submit" :loading="busy">保存分组与限制</t-button><span role="status">{{riskNotice}}</span></div>
            </form>
            <p v-else-if="busy">正在读取分组与限制…</p>
            <p v-if="error" role="alert" class="securityWarning">{{error}} <button class="link" :disabled="busy" @click="loadRestrictions">重新读取</button></p>
          </section>
        </section>
        <section v-else-if="tab===securityTab" class="governance">
          <form v-if="action==='reset'" autocomplete="off" @submit.prevent="resetCustomer">
            <h3>重置客户密码</h3>
            <p class="securityWarning">重置后，客户的全部设备会立即退出登录。</p>
            <section class="customerFields">
              <label>管理员密码<input v-model="reset.password" type="password" autocomplete="current-password" required></label>
              <label v-if="needsCode">管理员二次动态码 / 恢复码<input v-model.trim="reset.totpCode" name="totpCode" autocomplete="one-time-code" required></label>
              <label>客户新密码（选填）<input v-model="reset.newPassword" type="password" autocomplete="new-password" placeholder="留空自动生成 14 位密码"><small>自定义密码至少 8 个字符</small></label>
            </section>
            <div class="deskTools">
              <t-button type="button" theme="default" variant="outline" :disabled="busy" @click="closeReset">取消</t-button>
              <t-button type="submit" :loading="busy">确认重置</t-button>
            </div>
          </form>
          <template v-else-if="action==='temporary'">
            <h3>客户密码已重置</h3>
            <p class="securityWarning">请妥善转交客户，此密码关闭后不再显示，客户原有会话已全部注销</p>
            <code translate="no">{{temporaryPassword}}</code>
            <div class="deskTools"><t-button @click="copy(temporaryPassword)">复制密码</t-button>
              <t-button theme="default" variant="outline" @click="closeReset">关闭</t-button></div>
          </template>
          <p v-else-if="denied" class="quiet">当前账号无权管理此客户的安全设置，请联系管理员核对 customers.security 权限。</p>
          <template v-else-if="devices">
            <div class="deskTools">
              <t-button :disabled="busy" @click="action='reset';error=securityMessage=''">重置客户密码</t-button>
              <t-button theme="default" variant="outline" :disabled="busy||!devices.length" @click="revoke()">强制全部踢下线</t-button>
            </div>
            <header><h3>客户在线会话 · {{devices.length}}</h3><button class="link" :disabled="busy" @click="loadSecurity">刷新</button></header>
            <p v-if="securityMessage" role="status">{{securityMessage}}</p>
            <p v-if="!devices.length" class="quiet">暂无在线会话</p>
            <div v-for="item in devices" :key="item.sessionId" class="deskEntry">
              <header><b translate="no">{{item.ip||'未知 IP'}}</b><button class="link" :disabled="busy" @click="revoke(item)">踢下线</button></header>
              <small translate="no">{{item.userAgent||'未知设备'}}</small>
              <small>登录时间 {{time(item.created)}}　最近活跃 {{time(item.lastSeen)}}</small>
            </div>
          </template>
          <p v-else-if="busy" class="quiet">正在读取会话…</p>
          <p v-if="error" role="alert" class="securityWarning">{{error}} <button v-if="!action&&!denied" class="link" :disabled="busy" @click="loadSecurity">重试</button></p>
        </section>
        <form v-else-if="action" @submit.prevent="submit" autocomplete="off">
          <h3><Glyph n="Edit"/> {{labels[action]}}</h3>
          <p v-if="action==='activate'" class="ops-box">核实客户归属后再开通。保留积分和原站订单，新钱包从零开始。不会合并已有账号。</p>
          <p v-if="action==='disable'" class="ops-box">{{legacy?'将此客户标记为停用，不改动原站记录。':'立即撤销登录会话，阻止密码和 QQ 登录。现有资源和账单保留。'}}</p>
          <p v-if="action==='enable'" class="ops-box">恢复此客户的密码和 QQ 登录权限。</p>
          <p v-if="action==='reverify'" class="ops-box">当前认证将失效，客户需重新通过支付宝完成实名认证。</p>
          <section class="customerFields" v-if="['profile','activate'].includes(action)">
            <h4><Glyph n="UserCircle"/> 基本信息</h4>
            <label>客户名称<input required v-model.trim="form.name" :maxlength="legacy && action==='profile'?128:32"></label>
            <label>{{legacy && action==='profile'?'联系邮箱':'登录邮箱'}}<input type="email" v-model.trim="form.email" :required="!legacy||action==='activate'" maxlength="190"></label>
            <small v-if="!legacy && r.email!==form.email">修改登录邮箱会退出此客户的全部会话。</small>
            <label v-if="action==='activate'">客户初始密码<input type="password" v-model="form.initialPassword" required autocomplete="new-password" :placeholder="passwordHint"></label>
            <template v-else>
              <label>联系手机<input type="tel" v-model.trim="form.phone" maxlength="21" placeholder="含区号请使用 + 开头"></label>
              <label>内部备注<textarea rows="2" maxlength="400" v-model.trim="form.memo" placeholder="仅管理员可见"></textarea></label>
            </template>
          </section>
          <template v-if="action==='points'">
            <div class="pointMode"><button type="button" v-for="v in [1,-1]" :key="v" :aria-pressed="form.direction===v" @click="form.direction=v">{{v===1?'增加':'扣减'}}</button></div>
            <label>积分数量<input type="number" step="1" min="1" max="1000000" required v-model.number="form.quantity"></label>
            <p class="ops-box">当前 {{r.points}}　→　{{total<0?'积分不足':'调整后 '+total}}　·　不影响钱包</p>
          </template>
          <section class="customerFields auditFields">
          <h4><Glyph n="Secured"/> 操作确认</h4>
          <label>操作原因<input v-model="form.reason" maxlength="160" required placeholder="记录在操作日志中"></label>
          <OperatorFields v-if="!sample" :verification="verification"/>
          </section>
          <div class="deskTools"><t-button type="button" :disabled="busy" theme="default" variant="outline" @click="switchTo(tab)">返回</t-button>
            <t-button type="submit" :loading="busy" :disabled="!form.reason.trim() || action==='points' && total<0">{{action==='profile'?'保存资料':'确认'+labels[action]}}</t-button></div>
        </form>
        <template v-else-if="tab==='资料'">
          <div class="clientInfo">
            <section><h3><Glyph n="UserCircle"/>联系信息</h3>
              <dl><div><dt>邮箱</dt><dd translate="no">{{r.email||'未填写'}}</dd></div>
              <div><dt>手机</dt><dd>{{r.phone||'未填写'}}</dd></div>
              <div><dt>注册时间</dt><dd>{{time(r.created)}}</dd></div></dl>
            </section>
            <section><h3><Glyph n="Secured"/>账户与认证</h3>
              <dl><div><dt>账户类型</dt><dd>{{legacy?'原站客户':r.role==='admin'?'管理员':'普通用户'}}</dd></div>
              <div v-if="!legacy"><dt>实名认证</dt><dd>{{status}} {{detail.identity?.status==='passed'?time(detail.identity.verifiedAt):''}}</dd></div>
              <div v-if="!legacy"><dt>QQ 登录</dt><dd>{{detail.qq?'已绑定':'未绑定'}}</dd></div>
              <div v-if="legacy"><dt>原站状态</dt><dd>{{historicStatus(r.status)}}</dd></div></dl>
            </section>
            <section class="memo"><h3><Glyph n="File"/>内部备注</h3><p>{{detail.memo||'暂无备注'}}</p></section>
          </div>
          <div class="deskTools" v-if="editable">
            <t-button @click="switchTo(tab,'profile')"><Glyph n="Edit"/> 编辑资料</t-button>
            <t-button theme="default" variant="outline" @click="switchTo('积分','points')"><Glyph n="Certificate"/> 调整积分</t-button>
            <t-button v-if="!legacy && !sample" theme="default" variant="outline" @click="emit('credit',r)"><Glyph n="Wallet"/> 核款入账</t-button>
            <t-button v-if="canDebit" theme="danger" variant="outline" :disabled="busy" @click="toggleDebit(true)">人工余额扣减</t-button>
            <t-button v-if="legacy" theme="default" variant="outline" @click="switchTo(tab,'activate')">开通账户</t-button>
            <t-button v-if="!legacy||!r.disabled" class="clientToggle" :theme="r.disabled?'default':'danger'" variant="outline" @click="switchTo(tab,r.disabled?'enable':'disable')">{{r.disabled?'启用':'停用'}}</t-button>
            <t-button v-if="['passed','pending','starting'].includes(detail.identity?.status)" theme="default" variant="outline" @click="switchTo(tab,'reverify')">要求重新认证</t-button>
          </div>
          <p v-if="legacy" class="quiet">在 {{ defaultSiteName }} 维护客户资料。开通本地账户后可登录并使用钱包，原站订单保留在「原站订单」。</p>
          <p v-if="!editable" class="quiet">管理账户受保护，请通过账户中心维护资料。</p>
        </template>
        <template v-else>
          <header v-if="tab==='流水' && canDebit"><span>可用余额 {{money(r.balance)}}</span>
            <t-button theme="danger" variant="outline" :disabled="busy" @click="toggleDebit(true)">人工余额扣减</t-button>
          </header>
          <header v-if="tab==='积分'"><h3>可用积分 {{r.points}} · 最近 50 笔</h3><t-button v-if="editable" @click="switchTo(tab,'points')">调整积分</t-button></header>
          <header v-if="tab==='操作记录'">最近 30 条操作</header>
          <p v-if="tab==='商品'&&resultMessage" role="status" class="ops-good">{{resultMessage}}</p>
          <Pager :key="tab"  v-model:page="pager.page" v-model:size="pager.size" :total="(tab==='原站订单'?history?.total:collections[tab]?.length)||0" :disabled="busy" @turn="tab==='原站订单' && load($event)">
            <template v-for="(parts,i) in (tab==='原站订单'?collections[tab]:collections[tab]?.slice((recordPage-1)*recordSize,recordPage*recordSize))" :key="i">
              <section v-if="tab==='商品'" class="clientMachine">
                <header><b><Glyph n="Server"/> {{parts.name}}</b><InstanceStatus :row="parts"/></header>
                <small>{{parts.id}}　·　{{parts.region}}　·　{{parts.ip||'未分配 IP'}}</small>
                <p>{{parts.spec}}</p>
                <small>到期时间　{{time(parts.expires)}}</small>
                <div class="machineActions">
                  <button v-for="(label,key) in power" :key="key" class="instanceAction" :class="key" :disabled="!!parts.awaiting" @click="openMachine(parts,key)"><ActionIcon :name="key"/>{{label}}</button>
                  <button class="manage" @click="openMachine(parts)"><Glyph n="Setting"/> 管理实例</button>
                </div>
              </section>
              <div v-else class="deskEntry">
              <header><b>{{parts[0]}}</b><span>{{parts[1]}}</span></header>
              <small v-for="(v,j) in parts.slice(2)" :key="j">{{v}}</small>
              </div>
            </template>
            <div v-if="!busy && !error && !collections[tab]?.length" class="noEntries"><Glyph n="File"/>{{tab==='操作记录'?'暂无操作记录':'暂无'+tab+'记录'}}</div>
          </Pager>
        </template>
      </template>
      <p role="alert" v-if="error && tab!==securityTab && tab!==riskTab" class="ops-warn">{{error}} <button class="link" v-if="!action || !detail" @click="load(page)">重试</button></p>
    </article>
  </t-dialog>
</template>
<style scoped>
.riskBox{--risk:#d54941;border:1px solid var(--edge);padding:14px;border-radius:12px;margin:12px 0}
:global(:root[theme-mode="dark"] .customerDesk .riskBox){--risk:#f87171}
.riskBox h3{margin-top:0}
.riskFlags{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,210px),1fr));gap:10px;margin-top:14px}
.riskFlags label{display:flex;justify-content:space-between;align-items:center;margin:0;padding:10px;background:var(--soft);border-radius:8px}
.riskFlags :deep(.t-switch.t-is-checked){background:var(--risk)}
.riskBox :deep(.t-button--theme-danger){color:var(--risk);border-color:var(--risk)}
.debitForm{max-height:72dvh;overflow:auto;padding:2px}
.debitForm .deskTools{justify-content:flex-end;margin-bottom:0}
.customerDesk .ops-warn{color:#d54941}
:global(:root[theme-mode="dark"] .customerDesk .ops-warn){color:#f87171}

.customerDesk{color:var(--ink);font-size:14px;line-height:1.55;overflow-wrap:anywhere;padding-bottom:max(18px,env(safe-area-inset-bottom))}
header,.deskTools{display:flex;align-items:center;gap:10px;justify-content:space-between;flex-wrap:wrap}
.deskTools{justify-content:flex-start;gap:9px;margin:18px 0}
small{display:block;color:var(--sub);margin-top:4px}
.governance code{display:block;white-space:pre-wrap;overflow-wrap:anywhere;user-select:all;margin:16px 0;padding:14px;background:var(--soft);border-radius:10px;font-size:18px}
.governance [role=status]{color:var(--mint-link)}
.securityWarning{color:#d54941;margin:10px 0}
:global(:root[theme-mode="dark"] .customerDesk .securityWarning){color:#f87171}
.deskTools :deep(.t-button){min-height:36px}
.deskTools :deep(.t-button__text){display:flex;align-items:center;gap:4px}
dl>div,.deskEntry{padding:10px 0;border-bottom:1px solid var(--edge)}
dl>div{display:grid;grid-template-columns:6em minmax(0,1fr)}
dt{color:var(--sub)}
dd{margin:0;text-align:right;white-space:pre-wrap}
h3{margin:16px 0 10px}
label{display:grid;gap:5px;margin:13px 0;font-weight:500}
input,textarea,.pointMode button{box-sizing:border-box;font:inherit;width:100%;border:1px solid var(--edge);border-radius:8px;color:inherit;background:var(--surface);padding:9px 10px;min-width:0}
header.clientHero{justify-content:flex-start;gap:14px}
.clientTitle{min-width:0}.clientTitle>div{display:flex;flex-wrap:wrap;gap:10px;align-items:center}
.clientTitle h2{font-size:19px}
.clientTitle span{color:var(--td-success-color);background:var(--td-success-color-1);border-radius:16px;padding:2px 9px;font-size:12px}
.clientTitle span.unavailable{background:var(--soft);color:var(--sub)}
.clientTitle button,.sampleHint{font-size:13px;color:var(--sub)}
.sampleHint{margin-top:12px}
.productsLink,.deskTools .clientToggle{margin-left:auto}
.clientMetrics{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(145px,100%),1fr));gap:10px;margin:16px 0}
.clientMetrics>*{display:grid;gap:6px;justify-items:start;min-width:0;background:var(--soft);padding:13px 15px;border-radius:10px;text-align:left;white-space:normal}
.clientMetrics span,.clientInfo h3{display:flex;gap:7px;align-items:center}
.clientMetrics span{color:var(--sub);font-size:13px}
.clientMetrics button:hover{color:var(--choice-accent);background:color-mix(in srgb,var(--choice-accent) 9%,var(--surface))}
.clientMetrics strong{font-size:20px;line-height:1.3;font-variant-numeric:tabular-nums}
.clientInfo{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px}
.clientInfo section{padding:16px;border:1px solid var(--edge);border-radius:10px}
.clientInfo h3{margin:0;font-size:15px}.clientInfo h3 :deep(svg){color:var(--choice-accent)}
.clientInfo dl{margin:8px 0 0}.clientInfo dl>div{padding:6px 0;gap:10px;border:0}
.clientInfo dd{text-align:left}.clientInfo .memo{grid-column:1/-1}
.memo p{margin:7px 0 0;white-space:pre-wrap;color:var(--sub)}
.customerDesk form>h3,.customerFields h4,.clientMachine b,.machineActions,.machineActions button{display:flex;align-items:center;gap:7px}
.customerFields{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px 20px;border:1px solid var(--edge);padding:18px;border-radius:12px;margin:12px 0}
.customerFields h4,.customerFields small,.customerFields label:last-child:nth-child(even){grid-column:1/-1}
.customerFields h4{margin:0;font-size:15px}
.customerFields label{margin:0;align-content:start;min-width:0}
.customerFields :deep(svg),.clientMachine :deep(header svg){color:var(--choice-accent)}
.auditFields{background:var(--soft)}
.customerDesk form .deskTools{justify-content:flex-end;position:sticky;bottom:0;z-index:2;background:var(--surface);padding:10px 0;margin:0}
.noEntries{display:grid;justify-items:center;gap:12px;padding:48px 0;color:var(--sub)}
.noEntries :deep(svg){font-size:30px}
.clientMachine{border:1px solid var(--edge);border-radius:12px;padding:16px;margin:10px 0}
.clientMachine p{margin:10px 0}
.clientMachine b{font-size:16px}
.machineActions{flex-wrap:wrap;border-top:1px solid var(--edge);padding-top:12px;margin-top:12px;gap:9px}
.machineActions button{justify-content:center}

.machineActions .manage{min-height:32px;font-size:13px;padding:5px 12px;border-radius:11px;margin-left:auto;background:var(--ink);color:var(--surface);gap:6px}
@media(max-width:680px){
.customerFields{grid-template-columns:1fr;padding:12px}
.machineActions{gap:8px}
.machineActions .instanceAction{padding-inline:9px}
.machineActions .manage{margin:0}
}
@media(max-width:680px){
.clientInfo{grid-template-columns:minmax(0,1fr);gap:10px}.clientInfo section{padding:12px}
.clientMetrics{grid-template-columns:repeat(2,minmax(0,1fr));gap:6px}
.clientMetrics>*{padding:9px 10px}.clientMetrics strong{font-size:16px}
.clientMetrics>*:last-child:nth-child(odd){grid-column:1/-1;display:flex;justify-content:space-between}
.productsLink{margin-left:0}.clientTitle{flex:1}
}
.pointMode{display:flex;gap:8px}
.pointMode button[aria-pressed=true]{background:var(--soft);box-shadow:inset 0 0 0 1px var(--ink)}
@media(max-width:680px){input,textarea{font-size:16px}}
</style>
