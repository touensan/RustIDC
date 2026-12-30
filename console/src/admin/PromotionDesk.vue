<script setup>
import {OperatorFields,useVerification} from './StaffDesk.vue'
const verification=useVerification()
import { ref, computed, onMounted } from 'vue'
import { MessagePlugin } from 'tdesign-vue-next'
import { api } from '../api'
import { money, time, units } from './model'
import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import LossWarning from './LossWarning.vue'
import Promotion from '../Promotion.vue'
import '../promotion.css'

const tabs=['代理模板与规则','代理申请审核','代理与证书管理','提现审批','优惠券监管']
const props=defineProps({payoutOnly:Boolean})
const tab=ref(props.payoutOnly?3:0), data=ref(), draft=ref(), busy=ref(false), failure=ref(''), warning=ref(), check=ref()
const dialog=ref(), note=ref(''), chosen=ref(''), search=ref('')
const fields={minPayBps:'最低实付比例 %',baseCommissionBps:'推广员一级提成 %',registerRewardFen:'邀请注册奖励（元）',consumeRewardFen:'有效消费奖励（元）',validConsumeMinFen:'有效消费门槛（元）'}
const tierFields={payRateBps:'进货价比例 %',secondaryBps:'二级提成 %',directTargetFen:'季度直推门槛（元）',secondTargetFen:'季度二级门槛（元）'}
const state={approved:'已通过',rejected:'已驳回',pending:'待审核',paid:'已打款',active:'生效中',suspended:'已暂停'}
const choices=list=>list.map(x=>({id:x.code,label:x.name}))
const tier=code=>data.value.template.tiers.find(t=>t.code===code)?.name||code
const name=uid=>data.value.agents?.find(a=>a.uid===uid)?.username||uid
const agents=computed(()=>data.value.agents.filter(a=>[a.username,a.uid,a.promoCode,a.customCode,a.certNo].some(x=>x?.toLowerCase().includes(search.value.trim().toLowerCase()))))
function mapFields(obj,labels,decode){
  const copy={...obj}
  for(const key of Object.keys(labels)){
    const n=decode?String(obj[key]/100):units(obj[key])
    if(n===null)throw Error(labels[key]+'请填写非负数，最多两位小数')
    copy[key]=n
  }
  return copy
}
function convert(t,decode){
  const copy=mapFields(t,fields,decode)
  copy.tiers=t.tiers.map(row=>mapFields(row,tierFields,decode))
  for(const key of ['cases','methods'])copy[key]=decode?t[key].join('\n'):t[key].split('\n').map(s=>s.trim()).filter(Boolean)
  return copy
}
async function load(reset=false){
  failure.value=''
  try{
    data.value=await api('/admin/promotion')
    if(!props.payoutOnly && (reset||!draft.value))draft.value=convert(data.value.template,true)
  }catch(e){failure.value=e.message}
}
onMounted(()=>load(true))
async function save(preview=false,lossConsent){
  if(busy.value)return
  busy.value=true
  try{
    const template=convert(draft.value,false)
    if(preview){
      check.value=await api('/admin/pricing/check',{kind:'template',minPayBps:template.minPayBps})
      return
    }
    const saved=await api('/admin/promotion/template',{template,lossConsent})
    warning.value=check.value=null
    data.value.template=saved.template
    draft.value=convert(saved.template,true)
    MessagePlugin.success('代理模板已保存')
  }catch(e){
    if(!preview && e.status===409 && e.code==='LOSS_RISK_CONFIRM_REQUIRED' && e.details)warning.value=e.details
    else MessagePlugin.error(e.message)
  }finally{busy.value=false}
}
function close(){
  dialog.value=null
  verification.reset()
}
function open(row,action,label){
  verification.reset()
  note.value=''; chosen.value=row.tierCode
  dialog.value={row,action,label,group:tab.value}
}
async function confirm(){
  if(!dialog.value||busy.value)return
  const {row,action,group}=dialog.value
  if(action==='reject' && !note.value.trim())return MessagePlugin.error('请输入驳回原因')
  busy.value=true
  try{
    const base='/admin/promotion/'
    if(group===1)await api(base+'applications/'+row.id,{decision:action,rejectReason:note.value.trim()})
    if(group===2)await api(base+'agents/'+row.uid,action==='tier'?{tierCode:chosen.value}:{action})
    if(group===3)await api(base+'payouts/'+row.id,{decision:action,note:note.value.trim(),...verification.payload()})
    close()
    MessagePlugin.success('处理成功')
    await load()
  }catch(e){if(group===3)verification.failed(e);else MessagePlugin.error(e.message)}
  finally{busy.value=false}
}
</script>

<template>
<div class="byPromo">
  <SectionTabs v-if="!payoutOnly" v-model="tab" :items="tabs"/>
  <p v-if="failure" role="alert">{{failure}} <button @click="load()">重新加载</button></p>
  <div v-if="!data&&!failure">正在读取代理信息…</div>
  <template v-if="draft || (payoutOnly && data)">
    <section v-if="tab===0" class="prCard" @input="check=null">
      <h2>默认代理模板</h2>
      <div class="prNotice">系统默认最低比例 75%（七五折），调低至低于上游供应商进货比例时将自动弹出亏本预警。各级代理进货价比例不得低于模板底线。</div>
      <div class="prGrid">
        <label>模板名称<t-input v-model="draft.name" :maxlength="80"/></label>
        <label v-for="(label,key) in fields" :key="key">{{label}}<t-input v-model="draft[key]"/></label>
      </div>
      <div class="prLine"><t-switch v-model="draft.leaderboardEnabled"/> 展示推广神人榜</div>
      <label>推广中心公告<t-textarea v-model="draft.announcement"/></label>
      <h2>代理等级与季度门槛</h2>
      <div class="prTiers">
        <div class="prInset prEditor" v-for="t in draft.tiers.filter(x=>x.code!=='promoter')" :key="t.code">
          <label>等级名称<t-input v-model="t.name" :maxlength="80"/></label>
          <label v-for="(label,key) in tierFields" :key="key">{{label}}<t-input v-model="t[key]"/></label>
        </div>
      </div>
      <div class="prGrid"><label>优秀推广案例（每行一条）<t-textarea v-model="draft.cases"/></label><label>常用推广方式（每行一条）<t-textarea v-model="draft.methods"/></label></div>
      <div v-if="check" class="prNotice" :role="check.hasLossRisk?'alert':'status'">{{check.summary}}　受影响商品 {{check.affectedCount}} 款</div>
      <div class="prLine"><t-button variant="outline" :disabled="busy" @click="save(true)">预检亏本风险</t-button><t-button :loading="busy" @click="save()">保存代理模板</t-button></div>
    </section>
    <Promotion v-else-if="tab===4" :platform-template="data.template"/>
    <section v-else class="prCard">
      <div class="prLine"><h2>{{tabs[tab]}}</h2><t-button variant="outline" :disabled="busy" @click="load()">刷新</t-button></div>
      <t-input v-if="tab===2" v-model="search" placeholder="查找代理账号、推广码或证书编号"/>
      <div class="prScroll">
        <table v-if="tab===1"><thead><tr><th>申请时间</th><th>申请人</th><th>申请等级</th><th>联系方式 / 说明</th><th>审核状态</th><th>操作</th></tr></thead>
          <tbody><tr v-for="r in data.applications" :key="r.id"><td>{{time(r.created)}}</td><td>{{name(r.uid)}}</td><td>{{tier(r.currentTier)}} → {{tier(r.targetTier)}}</td><td class="prText">{{r.contact}}<br>{{r.note}}</td><td class="prText">{{state[r.status]}} {{r.rejectReason}}</td>
            <td><template v-if="r.status==='pending'"><button @click="open(r,'approve','通过申请并签发证书')">通过</button> <button @click="open(r,'reject','驳回申请')">驳回</button></template><template v-else>{{time(r.reviewed)}}</template></td></tr></tbody>
        </table>
        <table v-else-if="tab===2"><thead><tr><th>代理 / 账号</th><th>代理等级</th><th>推广码 / 自定义码</th><th>季度进货</th><th>状态</th><th>证书编号 / 状态</th><th>操作</th></tr></thead>
          <tbody><tr v-for="r in agents" :key="r.uid"><td>{{r.username}}<br>{{r.uid}}</td><td>{{tier(r.tierCode)}}</td><td>{{r.promoCode}} / {{r.customCode||'—'}}</td><td>{{money(r.quarterVolumeFen??r.directVolumeFen)}}</td><td>{{state[r.status]}}</td><td>{{r.certNo||'—'}}<br>{{!r.certNo?'未签发':r.certRevoked?'已吊销':r.status==='active'?'有效':'已暂停'}}</td>
          <td><button @click="open(r,'tier','调整代理等级')">调整等级</button> <button v-if="r.status==='active'" @click="open(r,'suspend','暂停代理')">暂停</button><button v-else @click="open(r,'activate','恢复代理')">恢复</button>
          <template v-if="r.tierCode!=='promoter'"> <button @click="open(r,'reissue','重新签发证书')">补发</button> <button v-if="r.certNo&&!r.certRevoked" @click="open(r,'revoke','吊销代理证书')">吊销</button></template></td></tr></tbody>
        </table>
        <table v-else><thead><tr><th>申请时间</th><th>账号</th><th>金额</th><th>收款信息</th><th>状态 / 备注</th><th>操作</th></tr></thead>
          <tbody><tr v-for="r in data.payouts" :key="r.id"><td>{{time(r.created)}}</td><td>{{name(r.uid)}}</td><td>{{money(r.amountFen)}}</td><td class="prText">{{r.accountInfo}}</td><td class="prText">{{state[r.status]}} {{r.note}}</td>
          <td><template v-if="r.status==='pending'&&r.channel==='withdraw'"><button @click="open(r,'paid','标记已打款')">标记已打款</button> <button @click="open(r,'reject','驳回提现')">驳回</button></template><template v-else>{{time(r.updated)}}</template></td></tr></tbody>
        </table>
      </div>
      <p v-if="!(tab===1?data.applications:tab===2?agents:data.payouts).length">暂无记录</p>
    </section>
  </template>
  <LossWarning :visible="!!warning" :evaluation="warning" :loading="busy" @close="warning=null" @confirm="save(false,$event)"/>
  <t-dialog v-if="dialog" visible :header="dialog.label" width="min(480px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="!busy&&close()">
    <form class="byPromo prDialog" @submit.prevent="confirm">
      <b>{{name(dialog.row.uid)}} · {{dialog.row.uid}}</b>
      <p v-if="dialog.group===1">申请等级 · {{tier(dialog.row.targetTier)}}</p>
      <template v-if="dialog.group===3"><p>{{money(dialog.row.amountFen)}} · {{dialog.row.accountInfo}}</p><p v-if="dialog.action==='paid'">请确认已完成实际打款。此操作仅更新审核状态并通知用户。</p></template>
      <ChoiceMenu v-if="dialog.action==='tier'" v-model="chosen" label="新代理等级" :choices="choices(data.template.tiers)" v-slot="{item}">{{item.label}}</ChoiceMenu>
      <t-textarea v-if="dialog.action==='reject'||dialog.group===3" v-model="note" :maxlength="300" :placeholder="dialog.action==='reject'?'请输入驳回原因（必填）':'打款备注'"/>
      <OperatorFields v-if="dialog.group===3" :verification="verification"/>
      <div class="prLine"><t-button type="button" variant="outline" :disabled="busy" @click="close">取消</t-button><t-button type="submit" :loading="busy">确认{{dialog.label}}</t-button></div>
    </form>
  </t-dialog>
</div>
</template>

<style scoped>
.prEditor{display:grid;grid-template-columns:minmax(0,1fr);gap:10px}
.prEditor label,.prGrid label{display:grid;gap:4px;grid-template-columns:minmax(0,1fr)}
</style>
