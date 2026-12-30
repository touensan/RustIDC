<script setup>
import {computed,ref,watch} from 'vue'
import {api} from '../api'
import {time} from './model'
import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import {OperatorFields,useVerification} from './StaffDesk.vue'

const tabs=['站点与维护模式','协议版本管理','客户分组']
const paths=['/admin/site','/admin/agreements','/admin/customer-groups']
const fields=[
  ['siteName','站点名称',24],['subtitle','副标题'],['logoUrl','Logo URL',2048],['faviconUrl','Favicon URL',2048],
  ['seoTitle','SEO 标题'],['seoDescription','SEO 描述',500],['icpNumber','ICP 备案号'],['supportContact','客服联系方式']
]
const kinds=[{id:'tos',label:'服务条款'},{id:'privacy',label:'隐私政策'},{id:'refund',label:'退款规则'}]
const props=defineProps({permissions:{type:Array,required:true}})
const visible=tabs.map((_,i)=>i).filter(i=>props.permissions[i])
const tab=ref(visible[0]), busy=ref(false), ready=ref(false), error=ref(''), notice=ref('')
const site=ref({}), originalMode=ref(false), yuan=ref(0), verification=useVerification()
const changingMode=computed(()=>site.value.maintenanceMode!==originalMode.value)
const agreements=ref([]), groups=ref([])
const newAgreement=kind=>({kind,versionTag:'',title:'',body:''})
const agreement=ref(newAgreement('tos'))
const newGroup=()=>({code:'',name:'',note:''})
const group=ref(newGroup())
function editGroup({id,code,name,note}){
  group.value={id,code,name,note}
  error.value=notice.value=''
}
function applySite(data){
  site.value=data
  originalMode.value=data.maintenanceMode
  yuan.value=data.upstreamBalanceAlertFen/100
  verification.reset()
}
async function load(){
  ready.value=false
  busy.value=true
  error.value=''
  try{
    const data=await api(paths[tab.value])
    if(tab.value===0)applySite(data)
    else if(tab.value===1)agreements.value=data
    else groups.value=data
    ready.value=true
  }catch(e){error.value=e.message}
  finally{busy.value=false}
}
watch(tab,()=>{verification.reset();notice.value='';load()},{immediate:true})
async function save(){
  if(busy.value||!ready.value)return
  error.value=notice.value=''
  if(tab.value===1&&!window.confirm('发布后立即生效，正文不可修改。确认发布此版本？'))return
  busy.value=true
  try{
    if(tab.value===0){
      const upstreamBalanceAlertFen=Math.round(yuan.value*100)
      if(!Number.isSafeInteger(upstreamBalanceAlertFen))throw Error('请核对余额告警阈值')
      const body={...site.value,upstreamBalanceAlertFen}
      if(changingMode.value)Object.assign(body,verification.payload())
      else delete body.maintenanceMode
      applySite(await api(paths[0],body))
      notice.value='站点设置已保存'
    }else if(tab.value===1){
      await api(paths[1],agreement.value)
      agreement.value=newAgreement(agreement.value.kind)
      notice.value='新版本已发布'
      await load()
    }else{
      const saved=await api(paths[2],{...group.value,discountBps:10000})
      const i=groups.value.findIndex(g=>g.id===saved.id)
      if(i<0)groups.value.push(saved)
      else groups.value[i]=saved
      group.value=newGroup()
      notice.value='客户分组已保存'
    }
  }catch(e){
    if(tab.value===0&&changingMode.value)verification.failed(e)
    else error.value=e.message
  }finally{busy.value=false}
}
</script>
<template>
  <article class="panel siteDesk">
    <SectionTabs :items="visible.map(i=>tabs[i])" :model-value="visible.indexOf(tab)" @update:model-value="!busy && (tab=visible[$event])"/>
    <p v-if="notice" role="status">{{notice}}</p>
    <p v-if="error" role="alert">{{error}} <button v-if="!ready" class="link" @click="load">重试</button></p>
    <p v-if="busy&&!ready">正在读取…</p>
    <form v-if="ready" @submit.prevent="save">
      <fieldset :disabled="busy">
        <template v-if="tab===0">
          <h2>品牌与搜索展示</h2>
          <div class="grid">
            <label v-for="[key,label,max] in fields" :key="key">{{label}}
              <input v-model.trim="site[key]" :required="key==='siteName'" :maxlength="max||160" :placeholder="max===2048?'站内路径或 HTTPS 地址':''">
            </label>
          </div>
          <h2>注册与交易</h2>
          <div class="grid">
            <label class="row">开放注册<t-switch v-model="site.registrationOpen" :disabled="busy"/></label>
            <label class="row">注册强制邮箱验证<t-switch v-model="site.requireEmailVerifyOnRegister" :disabled="busy"/></label>
            <label class="row">允许邮箱验证码登录<t-switch v-model="site.emailCodeLoginEnabled" :disabled="busy"/></label>
            <label class="row">下单前强制实名认证<t-switch v-model="site.requireIdentityBeforeOrder" :disabled="busy"/></label>
          </div>
          <label>上游低余额告警阈值（¥）<input v-model.number="yuan" required type="number" min="0" step="0.01"></label>
          <section class="maintenance">
            <label class="row">全站维护模式<t-switch v-model="site.maintenanceMode" :disabled="busy" @change="verification.reset()"/></label>
            <p class="danger">开启后暂停新客户注册和下单，管理后台与支付回调保持在线。</p>
            <label>维护提示<input v-model.trim="site.maintenanceMessage" required maxlength="500"></label>
            <OperatorFields v-if="changingMode" :verification="verification"/>
          </section>
        </template>
        <template v-else-if="tab===1">
          <h2>发布新版本</h2>
          <div class="grid">
            <div>协议类型<ChoiceMenu v-model="agreement.kind" label="协议类型" :choices="kinds" :disabled="busy" v-slot="{item}">{{item.label}}</ChoiceMenu></div>
            <label>版本号<input v-model.trim="agreement.versionTag" placeholder="如 v1.1" required maxlength="32"></label>
          </div>
          <label>标题<input v-model.trim="agreement.title" required maxlength="120"></label>
          <label>正文<textarea v-model.trim="agreement.body" required maxlength="100000" rows="7"></textarea></label>
          <p>新版本发布后立即取代当前版本，历史版本永久只读。</p>
        </template>
        <template v-else>
          <p>客户分组仅用于后台分类与风控治理，不参与普通商品打折。</p>
          <div class="row"><h2>{{group.id?'编辑':'新增'}}客户分组</h2><button v-if="group.id" type="button" class="link" @click="group=newGroup()">取消编辑</button></div>
          <div class="grid">
            <label>分组编码<input v-model.trim="group.code" required pattern="[A-Za-z0-9_\-]+" maxlength="32" :readonly="['grp_default','grp_vip'].includes(group.id)"></label>
            <label>分组名称<input v-model.trim="group.name" required maxlength="64"></label>
            <label>备注<input v-model.trim="group.note" maxlength="200"></label>
          </div>
        </template>
        <t-button type="submit" :loading="busy">{{['保存站点设置','发布新版本','保存分组'][tab]}}</t-button>
      </fieldset>
    </form>
    <template v-if="ready&&tab===1">
      <section v-for="k in kinds" :key="k.id">
        <h2>{{k.label}}</h2>
        <details v-for="a in agreements.filter(a=>a.kind===k.id)" :key="a.id">
          <summary><b :class="{active:a.active}">{{a.active?'生效中':'历史'}} · {{a.versionTag}}</b>　{{a.title}}　{{time(a.created)}}</summary>
          <p class="body">{{a.body}}</p>
        </details>
      </section>
    </template>
    <section v-if="ready&&tab===2">
      <h2>现有分组</h2>
      <div v-for="g in groups" :key="g.id" class="row entry">
        <div><b>{{g.name}}</b><p>{{g.code}}　{{g.note}}</p></div>
        <button class="link" :disabled="busy" @click="editGroup(g)">编辑</button>
      </div>
    </section>
  </article>
</template>
<style scoped>
.siteDesk{--red:#d54941;--green:var(--mint-solid,#007c70);min-width:0;overflow-wrap:anywhere;line-height:1.6}
:global(:root[theme-mode="dark"] .siteDesk){--red:#f87171;--green:var(--mint,#39C5BB)}
fieldset,section,label,.grid{display:grid;min-width:0;gap:12px;grid-template-columns:minmax(0,1fr)}
fieldset{padding:0;border:0;margin:0}
.grid{grid-template-columns:repeat(auto-fit,minmax(min(100%,360px),1fr))}
label{gap:5px}
.row{display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap}
h2{font-size:16px;margin:6px 0}
p,summary{color:var(--sub);margin:0}
section{margin-top:16px;padding:14px;border:1px solid var(--edge);border-radius:12px}
.maintenance{margin-top:0;border:1px solid var(--edge)}
.danger,[role=alert]{color:var(--red)}
.active,[role=status]{color:var(--green)}
input,textarea{width:100%;min-width:0;box-sizing:border-box;font:inherit;color:inherit;background:var(--surface);border:1px solid var(--stroke);border-radius:8px;padding:9px}
summary{cursor:pointer}
.body{padding:12px;background:var(--soft);white-space:pre-wrap}
.entry+.entry{padding-top:10px;border-top:1px solid var(--edge)}
.siteDesk :deep(.t-button--theme-primary){justify-self:start;background:var(--green);border-color:var(--green);color:var(--surface)}
.siteDesk :deep(.t-switch.t-is-checked){background:var(--green)}
.maintenance :deep(.t-switch.t-is-checked){background:var(--red)}
@media(max-width:600px){.siteDesk :deep(.sectionTabs button){flex:1 1 0;white-space:normal;font-size:12px;padding-inline:2px}}
</style>
