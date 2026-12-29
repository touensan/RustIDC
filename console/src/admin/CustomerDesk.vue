<script setup>
import {siteName} from '../brand.js'

import InstanceStatus from '../InstanceStatus.vue'
import InstanceDesk from './InstanceDesk.vue'
import ActionIcon from '../ActionIcon.vue'
import {copy} from '../cloud'
import Pager from '../Pager.vue'
import { ref, computed, reactive, onMounted } from 'vue'

import { api } from '../api'
import { newPasswordError, passwordHint } from '../password'
import { money,time,historicStatus } from './model'
const props=defineProps({users:Map,instances:Array,row:Object,initial:String,sample:Object})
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
const tabs=['资料','积分',...(!legacy?['订单','商品','账单','流水']:[]),...(legacy||r.legacyId!=null?['原站订单']:[]),'操作记录']
const tab=ref('资料'), action=ref(props.initial), busy=ref(false), error=ref(''), detail=ref(null)
const labels={profile:'编辑资料',disable:'停用账户',enable:'启用账户',activate:'开通本地账户',reverify:'要求重新认证',points:'调整积分'}
const status=computed(()=>({passed:'已认证',pending:'待认证',starting:'申请中',failed:'申请失败',expired:'已过期',rejected:'未通过',revoked:'待重新认证'})[detail.value?.identity?.status]||'未认证')
const form=reactive({name:r.name,email:r.email||'',phone:r.phone||'',memo:'',password:'',initialPassword:'',reason:'',quantity:1,direction:1})
const history=ref(null),page=ref(1),size=ref(10),recordPage=ref(1),recordSize=ref(10)
const historyPager=reactive({page,size}), localPager=reactive({page:recordPage,size:recordSize})
const pager=computed(()=>tab.value==='原站订单'?historyPager:localPager)
const total=computed(()=>Number(r.points||0)+Number(form.quantity)*form.direction)
const collections=computed(()=>{
  const d=detail.value
  return {
    '订单':d.orders?.map(x=>[x.name,x.status+' · '+money(x.amount),time(x.created),x.id]),
    '商品':props.instances,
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
  Object.assign(form,{name:r.name,email:r.email||'',phone:r.phone||'',memo:detail.value.memo,reason:'',password:'',initialPassword:'',quantity:1,direction:1})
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
    const result=await api('/admin/customers/change',{...address,action:op,revision:r.revision,reason:form.reason.trim(),password:form.password,...extra})
    emit('saved',result.message)
  }catch(e){error.value=e.message}finally{form.password='';form.initialPassword='';busy.value=false}
}
</script>
<template>
  <InstanceDesk v-if="machine" :row="machine" :initial="task" :users="users" :preview="!!sample" @close="machine=null" @saved="done"/>
  <t-dialog v-else visible :close-btn="!busy" header="客户管理" width="min(1080px,96vw)" placement="center" dialog-class-name="managementDialog" :footer="false" :close-on-overlay-click="!action && !busy" @close="!busy && emit('close')">
    <article class="customerDesk">
      <header class="clientHero">
        <t-avatar size="52px">{{r.name?.[0]||'客'}}</t-avatar>
        <div class="clientTitle">
          <div><h2 translate="no">{{r.name||'未命名客户'}}</h2>
            <span :class="{unavailable:r.disabled||legacy}">{{r.disabled?'已停用':legacy?'待开通':r.role==='admin'?'管理员':'已启用'}}</span>
          </div>
          <button class="link" @click="copy(String(r.accountNo??r.id))">{{legacy?'原站客户':'客户 ID'}} · {{r.accountNo??r.id}} <Glyph n="Copy"/></button>
        </div>
        <button v-if="!legacy&&!action" class="link productsLink" @click="emit('go',r.id)">管理名下产品 <Glyph n="ChevronRight"/></button>
      </header>
      <p v-if="sample" class="sampleHint"><Glyph n="InfoCircle"/> 体验账户 · 修改仅在当前列表生效，请勿填写真实个人信息。</p>
      <section v-if="!action&&detail" class="clientMetrics">
        <button v-if="!legacy" @click="switchTo('流水')"><span><Glyph n="Wallet"/>可用余额</span><strong>{{money(r.balance)}}</strong></button>
        <div v-if="!legacy"><span><Glyph n="LockOn"/>冻结金额</span><strong>{{money(r.frozen)}}</strong></div>
        <button @click="switchTo('积分')"><span><Glyph n="Certificate"/>可用积分</span><strong>{{r.points||0}}</strong></button>
        <button v-if="!legacy" @click="switchTo('商品')"><span><Glyph n="Server"/>名下产品</span><strong>{{instances.length}}</strong></button>
        <button @click="switchTo(legacy?'原站订单':'订单')"><span><Glyph n="FilePaste"/>订单</span><strong>{{r.orders??detail.orders?.length??0}}</strong></button>
      </section>
      <p v-if="!detail && !error">正在读取客户资料…</p>
      <template v-if="detail">
        <nav v-if="!action" class="tabsRow"><button v-for="name in tabs" :key="name" :class="{active:tab===name}" :disabled="busy" @click="switchTo(name)">{{name}}</button></nav>
        <form v-if="action" @submit.prevent="submit" autocomplete="off">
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
          <label v-if="!sample">管理员密码<input type="password" v-model="form.password" required autocomplete="current-password" placeholder="确认本次变更"></label>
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
            <t-button v-if="legacy" theme="default" variant="outline" @click="switchTo(tab,'activate')">开通账户</t-button>
            <t-button v-if="!legacy||!r.disabled" class="clientToggle" :theme="r.disabled?'default':'danger'" variant="outline" @click="switchTo(tab,r.disabled?'enable':'disable')">{{r.disabled?'启用':'停用'}}</t-button>
            <t-button v-if="['passed','pending','starting'].includes(detail.identity?.status)" theme="default" variant="outline" @click="switchTo(tab,'reverify')">要求重新认证</t-button>
          </div>
          <p v-if="legacy" class="quiet">在 {{ siteName }} 维护客户资料。开通本地账户后可登录并使用钱包，原站订单保留在「原站订单」。</p>
          <p v-if="!editable" class="quiet">管理账户受保护，请通过账户中心维护资料。</p>
        </template>
        <template v-else>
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
      <p role="alert" v-if="error" class="ops-warn">{{error}} <button class="link" v-if="!action || !detail" @click="load(page)">重试</button></p>
    </article>
  </t-dialog>
</template>
<style scoped>
.customerDesk{color:var(--ink);font-size:14px;line-height:1.55;overflow-wrap:anywhere;padding-bottom:max(18px,env(safe-area-inset-bottom))}
header,.deskTools{display:flex;align-items:center;gap:10px;justify-content:space-between;flex-wrap:wrap}
.deskTools{justify-content:flex-start;gap:9px;margin:18px 0}
small{display:block;color:var(--sub);margin-top:4px}
.tabsRow{display:flex;flex-wrap:nowrap;overflow-x:auto;scrollbar-width:thin;height:auto;gap:0 16px;margin:14px 0}
.tabsRow button{white-space:nowrap;flex:none;height:36px;font-size:14px}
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
.clientHero :deep(.t-avatar){background:color-mix(in srgb,var(--choice-accent) 12%,var(--surface));color:var(--choice-accent);font-weight:600}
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
.customerDesk form .deskTools{justify-content:flex-end;position:sticky;bottom:0;background:var(--surface);padding:10px 0;margin:0}
.customerDesk .tabsRow button:focus{outline:none}
.customerDesk .tabsRow button:focus-visible{background:var(--soft);color:var(--choice-accent)}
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
@media(max-width:680px){input,textarea{font-size:16px}.tabsRow{gap:0 14px}}
</style>
