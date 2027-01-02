<script setup>
import TransferPlugin from '../admin/TransferPlugin.vue'
import {api} from '../api'
import {onMounted} from 'vue'
import Pager from '../Pager.vue'
import SectionTabs from '../SectionTabs.vue'
import { useView } from '../viewMode'
import { computed, inject, ref, watch } from 'vue'
import { extensions } from './desk'
const {props,desk,busy,write,go}=inject('services')
const editing=ref(false),transfer=ref(null),loadError=ref('')
onMounted(async()=>{
  if(props.preview)return
  try{transfer.value={enabled:(await api('/admin/recharge-channels')).offline}}
  catch(e){loadError.value=e.message}
})
const cfg=computed(()=>({...desk.value.plugins,transfer:transfer.value}))
const available=computed(()=>transfer.value?[{id:'transfer',icon:'Wallet',area:'支付方式',name:'人工转账',description:'上传收款二维码，自定义付款说明和联系链接。'},...extensions]:extensions)
const selected=ref(null),form=ref(null),list=ref(''),q=ref(''),area=ref(props.preview?'全部插件':'对接插件')
const page=ref(1),size=ref(10)
const view=useView()
const status=ref(''), changing=ref(false)
const categories=[...(props.preview?[]:['对接插件']),'全部插件',...new Set(extensions.map(a=>a.area)), ...(!props.preview?['支付方式']:[])]
// Integrations are grouped by what they do, so a new site can be set up from one page.
const groups=computed(()=>{
  const db=props.db,profiles=db.supplierProfiles||{},offers=db.offers||[]
  const sold=key=>offers.filter(o=>(o.supplier||'primary')===key).length
  const sites=Object.entries(profiles).filter(([k,v])=>k.startsWith('mf_')&&v.connection)
  const supplier=(name,note,on,count)=>({name,note,on,state:on?(count?'已导入 '+count+' 款':'已接入'):'未配置',to:'catalog'})
  const rain=sold('rainyun')
  return [
    ['上游供应商','接入后可读取全部商品，筛选后一键导入','Internet',[
      supplier(profiles.rainyun?.name||'雨云','云服务器、游戏云、裸金属、对象存储、域名、证书',rain>0,rain),
      ...sites.map(([k,v])=>supplier(v.name||v.connection.name||'魔方财务','魔方财务站点',!!v.connection.configured,sold(k))),
      {name:'魔方财务',note:'填写站点地址、账号和接口密钥即可新增',state:'可添加多个',to:'catalog'},
    ]],
    ['支付收款','客户充值和付款的方式','Wallet',[
      {name:'易支付',note:'在线支付，自动到账',on:!!db.channels?.epay,state:db.channels?.epay?'已启用':'未配置',to:'settings'},
      {name:'人工转账',note:'展示收款码，人工核款',on:!!transfer.value?.enabled,state:transfer.value?.enabled?'已启用':'已停用',edit:true},
    ]],
    ['实名认证','按商品地区要求客户实名','Certificate',[
      {name:'个人实名',note:'支付宝人脸核验',on:!!db.channels?.identity,state:db.channels?.identity?'已启用':'未配置',to:'settings'},
      {name:'企业实名',note:'客户提交资料，人工审核',on:true,state:'内置',to:'kyc'},
    ]],
    ['通知与安全','邮件提醒和人机验证','Notification',[
      {name:'邮件服务',note:'验证码、开通、到期提醒',state:'查看设置',to:'mail'},
      {name:'人机验证',note:'注册和登录防刷',state:'查看设置',to:'verification'},
    ]],
  ]
})
const apps=computed(()=>available.value.filter(a=>
  (area.value==='全部插件'||area.value===a.area)
  && (!status.value || status.value===(cfg.value[a.id].enabled?'已启用':'已停用'))
  && (a.name+a.description+a.id+a.area).toLowerCase().includes(q.value.toLowerCase().trim())))
watch([q,area,status],()=>page.value=1)
function reset(){ q.value=''; status.value='' }
const enabled=computed(()=>available.value.filter(a=>cfg.value[a.id].enabled).length)
const count=id=>id==='support'?desk.value.tickets.length:desk.value.items.filter(i=>i.kind===id&&i.status==='发布').length
function configure(item,toggle=false){
  changing.value=toggle
  selected.value=item
  form.value={...cfg.value[item.id]}
  if(toggle)form.value.enabled=!form.value.enabled
  list.value=form.value.departments?.join('\n')||''
}
const departments=computed(()=>list.value.split('\n').map(s=>s.trim()).filter(Boolean))
const invalid=computed(()=>{
  if(selected.value?.id!=='support')return false
  const d=departments.value
  return !d.length||d.length>10||d.some(s=>s.length>24)||d.length!==new Set(d).size
})
async function save(){
  if(invalid.value)return
  const k=selected.value.id
  const body={...form.value}
  if(k==='support')body.departments=departments.value
  if(k==='expiry')body.days=Number(body.days)
  if(await write('plugins/'+k,body,props.preview?'已更新体验设置':'已保存插件设置'))selected.value=null
}
</script>
<template>
  <article class="panel plugin-panel">
    <TransferPlugin v-if="editing" @saved="transfer=$event" @close="editing=false"/>
    <p v-if="loadError" role="alert">{{loadError}}</p>
    <SectionTabs :items="categories" :model-value="categories.indexOf(area)" @update:model-value="area=categories[$event]"/>
    <div v-if="area==='对接插件'" class="plugin-groups">
      <section v-for="[title,hint,icon,rows] in groups" :key="title">
        <h3><Glyph :n="icon"/>{{title}}<small>{{hint}}</small></h3>
        <button v-for="p in rows" :key="p.name+p.note" @click="p.edit?editing=true:go(p.to)">
          <span><b>{{p.name}}</b><small>{{p.note}}</small></span><em :class="{on:p.on}">{{p.state}}</em><Glyph n="ChevronRight"/>
        </button>
      </section>
    </div>
    <template v-else>
      <div class="desk-bar plugin-filter">
        <t-input class="desk-search" v-model="q" clearable placeholder="搜索插件名称、标识或功能" aria-label="搜索插件"><template #prefix-icon><Glyph n="Search"/></template></t-input>
        <t-select v-model="status" clearable :options="['已启用','已停用'].map(value=>({value,label:value}))" aria-label="插件状态" placeholder="全部状态" style="width:118px"/>
        <button class="link" v-if="q||status" @click="q='';status=''">重置</button>
        <div class="grow"/><span class="quiet">已启用 {{enabled}} / {{available.length}}</span>
        <ViewSwitch v-model="view"/>
      </div>
      <Pager v-model:page="page" v-model:size="size" :total="apps.length">
        <div v-if="apps.length" class="tableWrap" :data-view="view">
          <table class="rows extension-list">
            <thead><tr><th>插件名称 / 标识</th><th>分类</th><th>功能说明</th><th>状态</th><th>操作</th></tr></thead>
            <tbody>
              <tr v-for="a in apps.slice((page-1)*size,page*size)" :key="a.id" class="plugin-item">
                <td class="cellTitle"><div class="pluginName"><Glyph :n="a.icon"/><div><b>{{a.name}}</b><small>{{a.id}}</small></div></div></td>
                <td data-label="分类">{{a.area}}</td>
                <td class="pluginInfo"><p>{{a.description}}</p>
                  <small v-if="a.id!=='transfer'">{{a.id==='expiry'?'提前 '+cfg.expiry.days+' 天提醒':a.id==='support'?cfg.support.departments.length+' 个部门 · '+count(a.id)+' 条工单':'已发布 '+count(a.id)+' 条'}}</small>
                </td>
                <td class="cellState"><span class="mark" :class="{good:cfg[a.id].enabled}">{{cfg[a.id].enabled?'已启用':'已停用'}}</span></td>
                <td v-if="a.id==='transfer'" class="cellActs">
                  <button class="link" @click="editing=true">设置</button>
                  <button class="link" @click="go('settings')">核款</button>
                </td>
                <td v-else class="cellActs">
                  <button v-if="a.id!=='expiry'" class="link" @click="go(a.id==='support'?'tickets':'content?q='+a.id)">管理</button>
                  <button class="link" :disabled="busy" @click="configure(a)">设置</button>
                  <button class="link" :disabled="busy" @click="configure(a,true)">{{cfg[a.id].enabled?'禁用':'启用'}}</button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else class="empty">未找到匹配的插件 <button class="link" @click="reset">重置筛选</button></div>
      </Pager>
    </template>
  </article>
  <t-dialog v-if="selected" visible :header="changing?(form.enabled?'启用':'禁用')+'「'+selected.name+'」':selected.name+'设置'" :footer="false" placement="center" width="min(480px,94vw)" :close-on-overlay-click="false" @close="selected=null">
    <form class="desk-form" @submit.prevent="save">
      <div v-if="!changing" class="desk-bar"><b>启用插件</b><div class="grow"/><t-switch v-model="form.enabled" :label="['开','关']"/></div>
      <label v-if="!changing && selected.id==='support'">受理部门（每行一个）<t-textarea v-model="list" :autosize="{minRows:3,maxRows:10}"/></label>
      <span v-if="invalid" class="ops-warn">请填写 1 至 10 个不重复的部门名称，每个最多 24 字。</span>
      <label v-if="!changing && selected.id==='expiry'">到期前提醒
        <t-select v-model="form.days" :options="Array.from({length:30},(_,i)=>({label:(i+1)+' 天',value:i+1}))"/></label>
      <p class="desk-hint">{{form.enabled?selected.description:selected.off}}</p>
      <div class="desk-bar"><span class="quiet">{{props.preview?'仅影响本标签页':'保存后对所有用户生效'}}</span><div class="grow"/><t-button variant="outline" theme="default" @click="selected=null">取消</t-button>
        <t-button type="submit" :disabled="invalid" :loading="busy">{{changing?(form.enabled?'确认启用':'确认禁用'):'保存设置'}}</t-button></div>
    </form>
  </t-dialog>
</template>
<style scoped>
.plugin-groups{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px;margin-top:14px}
.plugin-groups section{border:1px solid var(--stroke);border-radius:12px;padding:16px;min-width:0}
.plugin-groups h3{display:flex;align-items:center;flex-wrap:wrap;gap:8px;margin:0 0 8px;font-size:15px}
.plugin-groups h3 small{font-weight:400;font-size:12px;color:var(--sub)}
.plugin-groups button{display:flex;align-items:center;gap:10px;width:100%;min-height:52px;padding:8px 10px;border:0;border-radius:8px;background:none;color:var(--ink);text-align:left}
.plugin-groups button:hover{background:var(--soft)}
.plugin-groups button>span{flex:1;min-width:0;display:grid;gap:2px;white-space:normal}
.plugin-groups button small{color:var(--sub);font-size:12px;line-height:1.5}
.plugin-groups b{font-weight:600}
.plugin-groups em{font-style:normal;font-size:12px;color:var(--sub);white-space:nowrap}
.plugin-groups em.on{color:var(--mint-solid)}
:root[theme-mode="dark"] .plugin-groups em.on{color:var(--mint-link)}
@media(max-width:760px){.plugin-groups{grid-template-columns:minmax(0,1fr)}.plugin-groups section{padding:12px}}
</style>
