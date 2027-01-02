<script setup>
import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import Pager from '../Pager.vue'
import { useView } from '../viewMode'
import { computed, inject, ref, reactive, watch, onMounted } from 'vue'

import { api, downloadAttachment } from '../api'
import { time } from '../model'
import { toast,copy } from '../cloud'
import { options,sampleThread } from './desk'
const {props,desk,busy,write,go}=inject('services')
const emit=defineEmits(['customer','trace'])
const staff=__STAFF__&&props.staff
const view=useView()
const states=['待处理','处理中','待客户回复','已关闭']
const cfg=computed(()=>desk.value.plugins.support)
const tickets=computed(()=>desk.value.tickets)
const customers=computed(()=>new Map((props.db.users||[]).map(u=>[u.id,u])))
const resources=computed(()=>[...(props.db.resources||props.db.instances),...props.db.orders])
const byId=id=>resources.value.find(r=>r.id===id)
const relatedOptions=computed(()=>[{label:'不关联',value:''},...resources.value.map(x=>({value:x.id,label:(x.id.startsWith('I')?'实例':'订单')+' · '+x.name+' · '+x.id}))])
const fromStats=staff&&states.includes(props.initial)
const q=ref(staff&&!fromStats?props.initial:''),state=ref(fromStats?props.initial:''),dep=ref(''),urgency=ref(''),page=ref(1),size=ref(10)
const total=key=>tickets.value.filter(t=>t.status===key).length
const results=computed(()=>tickets.value.filter(t=>
  (!state.value||state.value===t.status) && (!dep.value||dep.value===t.department) && (!urgency.value||urgency.value===t.urgency) &&
  [t.id,t.subject,t.userId,t.related,byId(t.related)?.name,customers.value.get(t.userId)?.email,customers.value.get(t.userId)?.name].join(' ').toLowerCase().includes(q.value.trim().toLowerCase())))
const visible=computed(()=>results.value.slice(size.value*(page.value-1),page.value*size.value))
watch([q,dep,state,urgency],()=>page.value=1)
watch(results,rows=>page.value=Math.min(page.value,Math.ceil(rows.length/size.value)||1))
function reset(){q.value=state.value=dep.value=urgency.value=''}
const draft=reactive({subject:'',department:cfg.value.departments[0],urgency:'普通',related:byId(props.related)?.id||'',message:''})
const diskRequest=!staff && props.diskRequest && draft.related.startsWith('I')
if(diskRequest)draft.subject='申请加购数据盘'
if(!staff && props.trafficRequest && draft.related.startsWith('I')){
  const gb=Number(props.trafficRequest)
  draft.subject='申请加购流量包'
  draft.message='希望为关联实例加购'+(Number.isSafeInteger(gb)&&gb>0?' '+gb+' GB ':'')+'流量包。请确认费用、有效期和到账时间。'
}
if(draft.related.startsWith('B')&&cfg.value.departments.includes('订单与财务'))draft.department='订单与财务'
const creating=computed(()=>!staff&&props.initial==='new')
const canOpen=computed(()=>draft.subject.trim()&&draft.message.trim()&&cfg.value.enabled)
const suggestions=computed(()=>desk.value.items.filter(r=>r.kind==='knowledge'&&r.status==='发布'&&
  (!draft.subject.trim()||[r.title,r.content].join('').includes(draft.subject.trim().slice(0,3)))).slice(0,3))
async function submit(){
  if(!canOpen.value)return
  const result=await write('tickets',{...draft},'已提交工单')
  if(result)go('tickets/'+result.id)
}
const selected=ref(''),thread=ref([]),loading=ref(false),error=ref(''),drafts=reactive({reply:'',note:''}),note=ref(false)
const body=computed({get:()=>note.value?drafts.note:drafts.reply,set:value=>drafts[note.value?'note':'reply']=value})
const area=ref(0)
watch(selected,()=>{area.value=0})
const current=computed(()=>tickets.value.find(t=>t.id===selected.value))
const replies=computed(()=>desk.value.items.filter(r=>r.kind==='quick'&&r.status==='发布').map(r=>({label:r.title,value:r.id})))
const replyId=ref('')
function insert(id){
  const r=desk.value.items.find(i=>i.id===id)
  if(r){
    const value=body.value+(body.value?'\n':'')+r.content
    if(value.length>3000)toast('插入模板后超过 3000 字，请先精简回复','error')
    else body.value=value
  }
  replyId.value=''
}
const sla=ref({}), agents=ref([]), assigning=ref(false), assignedUid=ref(''), priority=ref('')
const priorities=['低','普通','高','紧急'].map((label,i)=>({label,id:['low','normal','high','urgent'][i]}))
const assignees=computed(()=>agents.value.filter(a=>!a.disabled).map(a=>({id:a.uid||a.id,label:a.name||a.username||a.email||a.uid})))
const meta=computed(()=>sla.value[selected.value])
const slaLabel=m=>m.breached?'已超时':m.dueSoon?'即将超时':'SLA 正常'
const owner=t=>sla.value[t.id]?.assignedName||customers.value.get(t.assignee)?.name||t.assignee||'未分配'
watch(tickets,async (_,old,cleanup)=>{
  if(!__STAFF__||!staff||props.preview)return
  let stale=false
  cleanup(()=>{stale=true})
  try{
    const data=await api('/admin/tickets/sla')
    if(!stale)sla.value=data.meta||{}
  }catch{if(!stale)sla.value={}}
},{immediate:true})
async function transfer(){
  if(!__STAFF__)return
  assigning.value=!assigning.value
  if(!assigning.value)return
  assignedUid.value=meta.value?.assignedUid||current.value.assignee||''
  priority.value=meta.value?.priority||priorities.find(p=>p.label===current.value.urgency)?.id||'normal'
  agents.value=[]
  try{
    const data=await api('/admin/tickets/assignees')
    if(Array.isArray(data.assignees))agents.value=data.assignees
  }catch(e){if(!agents.value.length)toast(e.message,'error')}
}
async function assign(){
  const t=current.value
  if(!assignees.value.some(a=>a.id===assignedUid.value)||busy.value)return
  const result=await write('tickets/'+encodeURIComponent(t.id)+'/assign',{assignedUid:assignedUid.value,priority:priority.value,version:t.version},'工单分配已更新')
  if(result&&selected.value===t.id)assigning.value=false
}
const files=ref([]), picker=ref(), internal=ref(false), uploading=ref(false)
const types=['image/png','image/jpeg','image/webp','application/pdf','text/plain']
let fileVersion=0
async function attachments(id){
  const version=++fileVersion
  if(!id||props.preview)return
  try{
    const data=await api('/tickets/'+encodeURIComponent(id)+'/attachments')
    if(version===fileVersion&&selected.value===id)files.value=data.attachments||[]
  }catch(e){if(version===fileVersion&&e.status&&e.status!==404)toast(e.message,'error')}
}
watch(selected,()=>{files.value=[];internal.value=assigning.value=false})
async function upload(event){
  const file=event.target.files[0], id=selected.value, internalOnly=staff&&internal.value
  event.target.value=''
  if(!file||uploading.value||!id||props.preview)return
  if(!types.includes(file.type)||!file.size||file.size>2*1024*1024)
    return toast('请选择非空 PNG、JPEG、WEBP、PDF 或 TXT 文件，最大 2 MiB','error')
  uploading.value=true
  try{
    const contentBase64=await new Promise((resolve,reject)=>{
      const reader=new FileReader()
      reader.onload=()=>resolve(reader.result.split(',')[1])
      reader.onerror=()=>reject(Error('文件读取失败'))
      reader.readAsDataURL(file)
    })
    if(id!==selected.value)return
    await api('/tickets/'+encodeURIComponent(id)+'/attachments',{filename:file.name,mimeType:file.type,contentBase64,internalOnly})
    if(id===selected.value)await attachments(id)
  }catch(e){toast(e.message,'error')}
  finally{uploading.value=false}
}
async function download(file){
  try{
    const path='/tickets/'+encodeURIComponent(selected.value)+'/attachments/'+encodeURIComponent(file.id)
    const data=await downloadAttachment(path)
    const blob=data instanceof Blob?data:new Blob([Uint8Array.from(atob(data.contentBase64),c=>c.charCodeAt(0))],{type:data.mimeType})
    const link=document.createElement('a')
    link.href=URL.createObjectURL(blob)
    link.download=file.filename
    link.click()
    setTimeout(()=>URL.revokeObjectURL(link.href),30000)
  }catch(e){toast(e.message,'error')}
}
let sequence=0
async function read(id){
  attachments(id)
  const seq=++sequence
  error.value=''
  loading.value=true
  try{
    const rows=props.preview?sampleThread(id,staff):(await api((__STAFF__&&staff?'/admin':'')+'/tickets/'+encodeURIComponent(id))).messages
    if(seq===sequence)thread.value=rows
  }catch(e){if(seq===sequence)error.value=e.message}
  finally{if(seq===sequence)loading.value=false}
}
function select(id){
  if(!tickets.value.some(x=>x.id===id))return toast('无法访问该工单','error')
  drafts.reply=drafts.note=''
  note.value=false
  selected.value=id
  thread.value=[]
  read(id)
}
function close(){
  ++sequence
  selected.value=''
  if(!staff&&props.initial)go('tickets')
}
watch(()=>current.value?.status,status=>{if(status==='已关闭')area.value=0})
watch(()=>current.value?.version,(v,old)=>{if(v&&old&&v!==old)read(selected.value)})
async function act(action){
  const t=current.value
  const text=['reply','note'].includes(action)
  if(!t||text&&!body.value.trim())return
  const saved=await write('tickets/'+t.id,{action,version:t.version,...(text?{message:body.value.trim()}:{})},action==='note'?'内部备注已保存':'工单已更新')
  if(!saved)return
  area.value=0
  if(text)body.value=''
  note.value=false
  if(action==='note')await read(t.id)
}
function related(t){
  if(!staff)return go((t.related.startsWith('B')?'order/':'rcs/')+t.related)
  close()
  if(t.related.startsWith('B'))emit('trace',t.related)
  else emit('customer',t.userId)
}
onMounted(()=>{if(!staff&&props.initial&&!creating.value)select(props.initial)})
</script>
<template>
  <div v-if="creating" class="desk-compose">
    <form class="panel desk-form" @submit.prevent="submit">
      <div class="sectionHead"><h2>新建工单</h2><button class="link" type="button" @click="go('tickets')">返回工单列表</button></div>
      <p v-if="!cfg.enabled" class="ops-warn">暂未开放新工单，可继续跟进已有工单。</p>
      <div class="desk-pair">
        <label>受理部门<t-select v-model="draft.department" :options="options(cfg.departments)" /></label>
        <label>优先级<t-radio-group v-model="draft.urgency" variant="default" :options="options(['低','普通','紧急'])"/></label>
      </div>
      <label>关联实例或订单<t-select v-model="draft.related" filterable :options="relatedOptions" placeholder="选择需要协助的资源或订单"/></label>
      <label>工单主题<t-input v-model="draft.subject" placeholder="用一句话概括需要解决的问题" :maxlength="80"/></label>
      <label>{{diskRequest?'数据盘需求':'问题描述'}}<t-textarea v-model="draft.message" :maxlength="3000" :autosize="{minRows:7,maxRows:12}" :placeholder="diskRequest?'请填写硬盘类型、单盘容量和数量。客服会先与您确认费用，提交申请不会扣款。':'请说明出现时间、问题现象、影响范围及已尝试的处理方法'"/></label>
      <div class="desk-bar"><span class="quiet">请勿提交密码、密钥或验证码。</span><div class="grow"/><t-button type="submit" :loading="busy" :disabled="!canOpen">{{ props.preview ? '提交体验工单' : '确认提交' }}</t-button></div>
    </form>
    <article v-if="desk.plugins.knowledge.enabled" class="panel">
      <div class="sectionHead"><h2>相关帮助</h2><button class="link" @click="go('help')">全部文章</button></div>
      <details class="desk-faq" v-for="i in suggestions" :key="i.id"><summary>{{i.title}}</summary><p>{{i.content}}</p></details>
      <p v-if="!suggestions.length" class="quiet">没有匹配的文章，提交后可在工单中继续沟通。</p>
    </article>
  </div>
  <template v-else>
    <article class="panel desk-stats">
      <button v-for="s in states" :key="s" :class="{chosen:state===s}" :aria-pressed="state===s" @click="state=state===s?'':s">
        <span>{{s}}</span><strong>{{total(s)}}</strong>
      </button>
    </article>
    <article class="panel">
      <div class="desk-bar">
        <t-input class="desk-search" v-model="q" clearable :placeholder="staff?'搜索主题、工单号或用户':'搜索主题、工单号或资源'"><template #prefix-icon><Glyph n="Search"/></template></t-input>
        <t-select style="width:145px" v-model="dep" clearable placeholder="全部部门" :options="options([...new Set([...cfg.departments,...tickets.map(t=>t.department)])])"/>
        <t-select style="width:130px" v-model="urgency" clearable placeholder="全部优先级" :options="options(['低','普通','高','紧急'])"/>
        <button v-if="q||dep||state||urgency" class="link" @click="reset">清除筛选</button>
        <div class="grow"/><span class="quiet">共 {{results.length}} 条</span>
        <ViewSwitch v-model="view"/>
      </div>
      <p v-if="!cfg.enabled" class="ops-warn">新工单受理已关闭，已有工单仍可处理。</p>
      <Pager v-model:page="page" v-model:size="size" :total="results.length">
        <div v-if="visible.length" class="tableWrap desk-rows" :data-view="view">
          <table class="rows desk-table">
            <thead><tr><th>工单主题 / 编号</th><th v-if="staff">客户</th><th>受理部门</th><th>优先级</th><th>状态</th><th v-if="staff">时限 / 受理人</th><th>最近更新</th><th>操作</th></tr></thead>
            <tbody><tr v-for="t in visible" :key="t.id">
              <td class="cellTitle"><button class="link desk-subject" translate="no" @click="select(t.id)">{{ t.subject }}</button><small :title="t.id">{{ t.id }}</small></td>
              <td v-if="staff" data-label="客户"><button class="link" @click="emit('customer',t.userId)">{{ customers.get(t.userId)?.name||t.userId }}</button></td>
              <td data-label="受理部门">{{ t.department }}</td>
              <td data-label="优先级"><span :class="{late:t.urgency==='紧急'}">{{t.urgency}}</span></td>
              <td class="cellState"><span class="mark" :class="{good:t.status==='待客户回复',bad:staff&&t.status==='待处理'}">{{t.status}}</span></td>
              <td v-if="staff" data-label="时限 / 受理人"><div v-if="sla[t.id]"><span class="sla" :class="{late:sla[t.id].breached,soon:sla[t.id].dueSoon}">{{slaLabel(sla[t.id])}}</span><small>{{owner(t)}}</small></div><span v-else>—</span></td>
              <td data-label="最近更新">{{ time(t.updated) }}</td>
              <td class="cellActs"><button class="link" @click="select(t.id)">{{ staff && t.status!=='已关闭'?'处理':'查看' }} <Glyph n="ChevronRight"/></button></td>
            </tr></tbody>
          </table>
        </div>
        <div class="empty" v-else><Glyph n="Service"/>暂无符合条件的工单</div>
      </Pager>
    </article>
    <t-dialog v-if="current" visible width="min(1080px,96vw)" placement="center" dialog-class-name="wideDetail" header="工单详情" :footer="false" :close-on-overlay-click="!busy" @close="close">
      <div class="service-pane">
        <div class="desk-bar"><h2 translate="no">{{current.subject}}</h2><span class="quiet">{{current.status}}</span></div>
        <button class="link" @click="copy(current.id)">{{current.id}} <Glyph n="Copy"/></button>
        <div v-if="staff&&!props.preview&&current.status!=='已关闭'" class="ticketTools">
          <span v-if="meta" class="sla" :class="{late:meta.breached,soon:meta.dueSoon}">{{slaLabel(meta)}}</span>
          <span>受理人 · {{owner(current)}}</span>
          <button class="link" @click="transfer">转派 / 调整优先级</button>
          <div v-if="assigning" class="assignment">
            <label>受理员工<ChoiceMenu label="受理员工" search="查找员工" v-model="assignedUid" :choices="assignees" v-slot="{item}">{{item.label}}</ChoiceMenu></label>
            <label>优先级<ChoiceMenu label="优先级" v-model="priority" :choices="priorities" v-slot="{item}">{{item.label}}</ChoiceMenu></label>
            <t-button :loading="busy" :disabled="!assignees.some(a=>a.id===assignedUid)" @click="assign">确认转派</t-button>
          </div>
        </div>
        <SectionTabs v-model="area" :items="current.status==='已关闭'?['沟通记录','工单信息']:['沟通记录','工单信息','补充回复']"/>
        <p v-if="error" role="alert">{{error}}</p>
        <template v-if="area===1">
        <div class="desk-facts">
          <span>部门<b>{{current.department}}</b></span><span>优先级<b>{{current.urgency}}</b></span>
          <span>提交时间<b>{{time(current.created)}}</b></span>
          <span>首次回复<b>{{current.answered?time(current.answered):'尚未回复'}}</b></span>
        </div>
        <div class="desk-bar" v-if="staff">
          <button class="link" @click="emit('customer', current.userId);close()">客户 · {{ customers.get(current.userId)?.email }}</button>
          <span class="quiet">受理人 · {{owner(current)}}</span>
        </div>
        <button v-if="current.related" class="link" @click="related(current)">关联{{current.related.startsWith('B')?'订单':'实例'}} · {{byId(current.related)?.name||current.related}} <Glyph n="ChevronRight"/></button>
        </template>
        <template v-if="area===0">
        <div class="desk-bar thread-head"><h3>沟通记录</h3><button class="link" @click="read(current.id)"><Glyph n="Refresh"/>刷新</button><div class="grow"/>
          <t-button v-if="staff&&!current.assignee&&current.status==='待处理'" :disabled="busy" @click="act('claim')">接单</t-button>
          <button v-if="current.status!=='已关闭'" class="link" :disabled="busy" @click="act('close')">关闭工单</button>
          <button v-else class="link" :disabled="busy" @click="act('reopen')">重新打开</button>
        </div>

        <t-loading v-if="loading && !thread.length" text="正在读取沟通记录"/>
        <div v-for="(m,i) in thread" :key="i" :class="['desk-post',m.source]">
          <b>{{({staff:'客服回复',user:'客户',note:'内部备注 · 客户不可见',event:'状态变更'})[m.source]}}</b><time>{{time(m.created)}}</time>
          <p :translate="m.source==='event'?'yes':'no'">{{m.message}}</p>
        </div>
        </template>
        <div v-if="!props.preview" class="ticketTools">
          <span v-for="file in files" :key="file.id" class="fileChip">
            <span translate="no">{{file.filename}}</span> · {{(file.sizeBytes/1024).toFixed(1)}} KiB {{file.internalOnly?'· 仅内部可见':''}}
            <button class="link" @click="download(file)">下载</button>
          </span>
          <template v-if="current.status!=='已关闭'">
            <input ref="picker" hidden type="file" :accept="types.join(',')" @change="upload">
            <t-button variant="outline" theme="default" :loading="uploading" @click="picker.click()">上传附件</t-button>
            <t-checkbox v-if="staff" v-model="internal" :disabled="uploading">仅内部可见</t-checkbox>
            <small class="quiet">PNG / JPEG / WEBP / PDF / TXT · 最大 2 MiB</small>
          </template>
        </div>
        <div v-show="area===2" v-if="current.status!=='已关闭'" class="desk-form thread-editor">
          <div class="desk-bar">
            <t-radio-group v-if="staff" :value="note?'note':'reply'" @change="note=$event==='note'" :options="[{label:'公开回复',value:'reply'},{label:'内部备注',value:'note'}]"/>
            <b v-else>补充回复</b>
            <t-select v-if="staff&&!note&&desk.plugins.quick.enabled&&replies.length" style="width:190px" v-model="replyId" :options="replies" placeholder="插入快捷回复" @change="insert"/>
          </div>
          <t-textarea v-model="body" :maxlength="3000" :autosize="{minRows:3,maxRows:10}" :placeholder="note?'仅管理员可见':'填写回复内容，请勿包含登录凭据'"/>
          <div class="desk-bar"><span class="quiet">{{ note?'此备注不会发送给客户。':'回复会同步到工单记录。' }}</span><div class="grow"/>
            <t-button :loading="busy" :disabled="!body.trim()||loading" @click="act(note?'note':'reply')">{{note?'保存备注':'发送回复'}}</t-button></div>
        </div>
      </div>
    </t-dialog>
  </template>
</template>

<style scoped>
.ticketTools,.fileChip{display:flex;align-items:center;gap:8px;flex-wrap:wrap;min-width:0;max-width:100%;overflow-wrap:anywhere}
.ticketTools:not(:empty){margin-block:12px}
.fileChip,.sla{background:var(--soft);border-radius:10px;padding:6px 10px;font-size:12px}
.sla{display:inline-block;color:var(--mint-link);font-weight:600;border-radius:20px;padding:3px 8px}
.soon{color:#465978}
.late{color:#bc2047}
:root[theme-mode="dark"] .soon{color:#b4c7e7}
:root[theme-mode="dark"] .late{color:#ff849a}
.assignment{display:grid;grid-template-columns:minmax(0,2fr) minmax(0,1fr) auto;align-items:end;gap:10px;width:100%}
.assignment label{min-width:0}
@media(max-width:600px){.assignment{grid-template-columns:minmax(0,1fr)}}
</style>
