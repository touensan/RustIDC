<script setup>
import TransferPlugin from '../admin/TransferPlugin.vue'
import {api} from '../api'
import {onMounted} from 'vue'
import Pager from '../Pager.vue'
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
const selected=ref(null),form=ref(null),list=ref(''),q=ref(''),area=ref('全部插件')
const page=ref(1),size=ref(10)
const supplierNames=computed(()=>{
  const profiles=props.db.supplierProfiles||{}
  const names=[profiles.primary?.name||props.db.provider.name]
  if(props.db.offers.some(o=>o.supplier==='rainyun'))names.unshift(profiles.rainyun?.name||'雨云')
  return names.join('、')
})
const status=ref(''), changing=ref(false)
const categories=['全部插件',...new Set(extensions.map(a=>a.area)), ...(!props.preview?['支付方式']:[]), '业务接口']
const apps=computed(()=>available.value.filter(a=>
  (area.value==='全部插件'||area.value===a.area)
  && (!status.value || status.value===(cfg.value[a.id].enabled?'已启用':'已停用'))
  && (a.name+a.description+a.id+a.area).toLowerCase().includes(q.value.toLowerCase().trim())))
watch([q,area,status],()=>page.value=1)
function reset(){ q.value=''; area.value='全部插件'; status.value='' }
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
    <div class="desk-bar desk-tabs plugin-tabs" aria-label="插件分类">
      <button v-for="name in categories" :key="name" :class="{chosen:area===name}" :aria-pressed="area===name" @click="area=name">{{name}}</button>
    </div>
    <template v-if="area==='业务接口'">
      <button class="ops-line" @click="go('catalog')"><Glyph n="Internet"/><b>上游接口</b><span>{{supplierNames}}</span><span class="ops-tail">供应商管理</span><Glyph n="ChevronRight"/></button>
      <button class="ops-line" @click="go('settings')"><Glyph n="Wallet"/><b>支付接口</b><span>在线支付 · 人工转账</span><span class="ops-tail">充值中心</span><Glyph n="ChevronRight"/></button>
    </template>
    <template v-else>
      <div class="desk-bar plugin-filter">
        <t-input class="desk-search" v-model="q" clearable placeholder="搜索插件名称、标识或功能" aria-label="搜索插件"><template #prefix-icon><Glyph n="Search"/></template></t-input>
        <t-select v-model="status" clearable :options="['已启用','已停用'].map(value=>({value,label:value}))" aria-label="插件状态" placeholder="全部状态" style="width:118px"/>
        <button class="link" v-if="q||status" @click="q='';status=''">重置</button>
        <div class="grow"/><span class="quiet">已启用 {{enabled}} / {{available.length}}</span>
      </div>
      <Pager v-model:page="page" v-model:size="size" :total="apps.length">
        <div v-if="apps.length" class="tableWrap">
          <table class="extension-list">
            <thead><tr><th>插件名称 / 标识</th><th>分类</th><th>功能说明</th><th>状态</th><th>操作</th></tr></thead>
            <tbody>
              <tr v-for="a in apps.slice((page-1)*size,page*size)" :key="a.id" class="plugin-item">
                <td class="extension-title"><Glyph :n="a.icon"/><b>{{a.name}}</b><small>{{a.id}}</small></td>
                <td class="extension-kind">{{a.area}}<small>系统内置</small></td>
                <td class="extension-info">{{a.description}}
                  <small v-if="a.id!=='transfer'">{{a.id==='expiry'?'提前 '+cfg.expiry.days+' 天提醒':a.id==='support'?cfg.support.departments.length+' 个部门 · '+count(a.id)+' 条工单':'已发布 '+count(a.id)+' 条'}}</small>
                </td>
                <td class="extension-state"><span :class="['status',cfg[a.id].enabled?'success':'']">{{cfg[a.id].enabled?'已启用':'已停用'}}</span></td>
                <td v-if="a.id==='transfer'" class="extension-actions">
                  <button class="link" @click="editing=true">设置</button>
                  <button class="link" @click="go('settings')">核款</button>
                </td>
                <td v-else class="extension-actions">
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
