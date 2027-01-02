<script setup>
import {computed,ref,watch} from 'vue'
import {onPageRefresh} from '../pageRefresh'
import {api} from '../api'
import {copy} from '../cloud'
import {money,time,orderStatus} from '../model'
import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import Pager from '../Pager.vue'
import {useView} from '../viewMode'
import LossWarning from './LossWarning.vue'
import {OperatorFields,useVerification} from './StaffDesk.vue'

const view=useView()
const tab=ref(0), merchants=ref([]), orders=ref([]), error=ref(''), loading=ref(false)
const page=ref(1), size=ref(20), total=ref(0), merchantId=ref('')
const search=ref('')
const matches=computed(()=>orders.value.filter(o=>[o.externalOrderId||o.externalOrderNo,o.localOrderId,o.instanceId].some(id=>String(id||'').toLowerCase().includes(search.value.trim().toLowerCase()))))
const filters=computed(()=>[{id:'',label:'全部商户'},...merchants.value.map(m=>({id:m.id,label:m.name+' · '+m.id}))])
const statuses=[{id:'active',label:'启用'},{id:'suspended',label:'暂停'},{id:'disabled',label:'停用'}]
const routes=['GET /api/v1/supply/catalog','GET /api/v1/supply/balance','POST /api/v1/supply/quote','POST /api/v1/supply/orders','GET /api/v1/supply/orders/{externalOrderId}']
let sequence=0
async function load(){
  const request=++sequence
  error.value=''
  loading.value=true
  try{
    if(!tab.value){
      const data=await api('/admin/downstream/merchants')
      if(request===sequence)merchants.value=data.merchants
    }else{
      const data=await api('/admin/downstream/orders',{merchantId:merchantId.value,page:page.value,pageSize:size.value})
      if(request!==sequence)return
      orders.value=data.orders
      total.value=data.total
      page.value=Math.min(page.value,Math.ceil(data.total/size.value)||1)
    }
  }catch(e){if(request===sequence)error.value=e.message}
  finally{if(request===sequence)loading.value=false}
}
watch([merchantId,size],()=>page.value=1)
watch([tab,page,size,merchantId],load,{immediate:true})
onPageRefresh(load)
const draft=ref(), offers=ref([]), saving=ref(false), key=ref(''), warning=ref(), verification=useVerification()
const belowFloor=computed(()=>draft.value?.percent!==''&&Number(draft.value?.percent)<75)
const available=computed(()=>offers.value.filter(o=>!draft.value.allowedOfferIds.includes(o.id))
  .map(o=>({id:o.id,label:o.name+' · '+o.id})))
const offerName=id=>offers.value.find(o=>o.id===id)?.name
const manual=ref('')
function add(id){
  if(draft.value.allowedOfferIds.length>=500)return
  if(id&&!draft.value.allowedOfferIds.includes(id))draft.value.allowedOfferIds.push(id)
  manual.value=''
}
async function edit(m,rotate=false){
  verification.reset()
  manual.value=''
  draft.value={id:m?.id,name:m?.name||'',uid:m?.uid||'',email:m?.email,status:m?.status||'active',
    percent:(m?.discountBps??8500)/100,limit:(m?.dailyLimitFen??500000)/100,
    allowedOfferIds:[...(m?.allowedOfferIds||[])],rotateKey:!m||rotate}
  if(!offers.value.length){
    try{offers.value=(await api('/admin/overview')).offers||[]}
    catch{try{offers.value=(await api('/public/offers')).offers||[]}catch{}}
  }
}
function close(){
  if(saving.value)return
  verification.reset()
  draft.value=warning.value=null
  key.value=''
}
async function save(lossConsent){
  if(saving.value||belowFloor.value)return
  const {id,name,uid,status,allowedOfferIds,rotateKey,percent,limit}=draft.value
  const body={id,name,uid,status,allowedOfferIds:[...allowedOfferIds],rotateKey,discountBps:Math.round(percent*100),
    dailyLimitFen:Math.round(limit*100),...verification.payload(),lossConsent}
  saving.value=true
  verification.state.error=''
  try{
    if(!id&&uid.includes('@')){
      const data=await api('/admin/customers',{query:uid,origin:'current',filter:'user',sort:'',desc:false,page:1,size:20})
      const customer=data.rows.find(u=>u.email?.toLowerCase()===uid.toLowerCase()&&u.role!=='admin')
      if(!customer)throw Error('未找到匹配的现站客户，请核对邮箱或填写 UID')
      body.uid=customer.id
    }
    const result=await api('/admin/downstream/merchants',body)
    verification.reset()
    draft.value=warning.value=null
    key.value=result.apiKey||''
    load()
  }catch(e){
    warning.value=null
    if(e.code==='LOSS_RISK_CONFIRM_REQUIRED'&&e.details?.snapshotHash)warning.value=e.details
    else verification.failed(e)
  }finally{saving.value=false}
}
</script>

<template>
  <section class="panel supplyDesk">
    <SectionTabs v-model="tab" :items="['下游供货商户','供货订单映射']"/>
    <div class="tools">
      <t-button v-if="!tab" @click="edit()">新增商户</t-button>
      <ChoiceMenu v-else label="按商户查询订单" search="搜索商户名称或 ID" :choices="filters" v-model="merchantId" v-slot="{item}">{{item.label}}</ChoiceMenu>
      <t-input v-if="tab" v-model="search" clearable placeholder="本页搜索外部订单、本地订单或实例 ID" style="width:min(310px,100%)"/>
      <ViewSwitch v-model="view"/>
    </div>
    <p v-if="error" role="alert">{{error}}</p>
    <template v-else-if="!tab">
      <details>
        <summary>魔方兼容供货 API · 接入说明</summary>
        <p>请求头使用 Authorization: Bearer &lt;密钥&gt; 或 X-Supply-Key，二选一。下单时请传唯一的 externalOrderId。</p>
        <code v-for="route in routes" :key="route">{{route}}</code>
      </details>
      <div v-if="merchants.length" class="tableWrap" :data-view="view"><table class="rows">
        <thead><tr><th>商户</th><th>客户</th><th>密钥尾号</th><th>供货折扣</th><th>日限额</th><th>白名单</th><th>状态</th><th>操作</th></tr></thead>
        <tbody><tr v-for="m in merchants" :key="m.id">
          <td class="cellTitle">{{m.name}}<small>{{m.id}}</small></td>
          <td data-label="客户"><div>{{m.email||m.uid}}<small v-if="m.email">{{m.uid}}</small></div></td>
          <td data-label="密钥尾号"><code>…{{m.keySuffix}}</code></td>
          <td data-label="供货折扣">{{m.discountBps/100}}%</td>
          <td data-label="日限额">¥{{money(m.dailyLimitFen)}}</td>
          <td data-label="白名单">{{m.allowedOfferIds.length}} 款商品</td>
          <td class="cellState"><span class="mark" :class="{good:m.status==='active'}">{{statuses.find(s=>s.id===m.status)?.label}}</span></td>
          <td class="cellActs"><button class="link" @click="edit(m)">编辑配置</button><button class="link" @click="edit(m,true)">轮换密钥</button></td>
        </tr></tbody>
      </table></div>
      <p v-if="!loading&&!merchants.length" class="quiet">暂无下游商户</p>
    </template>
    <Pager v-else :key="page" v-model:page="page" v-model:size="size" :total="total" :disabled="loading">
      <div v-if="matches.length" class="tableWrap" :data-view="view"><table class="rows">
        <thead><tr><th>外部订单 / 商户</th><th>本地订单</th><th>实例编号</th><th>金额</th><th>下单时间</th><th>状态</th></tr></thead>
        <tbody><tr v-for="o in matches" :key="o.id">
          <td class="cellTitle">{{o.externalOrderId||o.externalOrderNo}}<small>{{merchants.find(m=>m.id===o.merchantId)?.name||o.merchantId}}</small></td>
          <td data-label="本地订单">{{o.localOrderId}}</td>
          <td data-label="实例编号">{{o.instanceId||'待开通'}}</td>
          <td data-label="金额">¥{{money(o.amountFen)}}</td>
          <td data-label="下单时间">{{time(o.created)}}</td>
          <td class="cellState"><span class="mark">{{orderStatus(o.status)}}</span></td>
        </tr></tbody>
      </table></div>
      <p v-if="!matches.length&&!loading" class="quiet orderEmpty">{{search?'本页暂无匹配订单':'暂无供货订单映射记录'}}</p>
    </Pager>
    <t-dialog v-if="draft||key" visible :header="key?'保存供货密钥':draft.id?'编辑商户配置':'新增供货商户'" width="min(560px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" :close-on-esc-keydown="!key&&!saving" @close="close">
      <div class="editor" v-if="key">
        <strong>密钥仅显示一次，请立即复制并妥善保管。</strong>
        <code translate="no">{{key}}</code>
        <t-button @click="copy(key)">复制密钥</t-button><button class="link" @click="close">已保存，关闭</button>
      </div>
      <form class="editor" v-else @submit.prevent="save()">
        <label>商户名称<input required maxlength="80" v-model.trim="draft.name"></label>
        <label>绑定客户 UID 或邮箱<input required :disabled="!!draft.id" v-model.trim="draft.uid"><small>{{draft.email}}</small></label>
        <label>供货折扣（%） · 默认底线 75%<input required type="number" step="0.01" min="75" max="100" v-model.number="draft.percent"></label>
        <span v-if="belowFloor" role="alert">低于供货底线，可能亏损。请调整至 75% 或以上。</span>
        <label>每日限额（¥）<input required type="number" min="0" max="10000000000" step="0.01" v-model.number="draft.limit"></label>
        <span>商品白名单 · {{draft.allowedOfferIds.length}} / 500</span>
        <ChoiceMenu v-if="available.length" label="添加商品" search="搜索商品或 ID" :choices="available" :disabled="draft.allowedOfferIds.length>=500" @update:model-value="add" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <div class="tools"><input v-model.trim="manual" placeholder="输入商品 ID" maxlength="40" @keydown.enter.prevent="add(manual)"><button type="button" class="link" :disabled="!manual||draft.allowedOfferIds.length>=500" @click="add(manual)">添加</button></div>
        <div class="tools chosen" v-if="draft.allowedOfferIds.length"><button v-for="(id,i) in draft.allowedOfferIds" type="button" :key="id" @click="draft.allowedOfferIds.splice(i,1)">{{offerName(id)}} {{id}} ×</button></div>
        <span>商户状态</span>
        <ChoiceMenu label="商户状态" v-model="draft.status" :choices="statuses" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <t-checkbox v-if="draft.id" v-model="draft.rotateKey">轮换密钥，原密钥立即失效</t-checkbox>
        <OperatorFields :verification="verification"/>
        <t-button type="submit" :loading="saving" :disabled="saving||belowFloor||!!manual">{{draft.id&&draft.rotateKey?'保存并轮换密钥':'保存配置'}}</t-button>
      </form>
    </t-dialog>
    <LossWarning :visible="!!warning" :evaluation="warning" :loading="saving" @close="warning=null" @confirm="save"/>
  </section>
</template>

<style scoped>
.supplyDesk,.editor{display:grid;grid-template-columns:minmax(0,1fr);gap:14px;min-width:0;color:var(--ink);overflow-wrap:anywhere}
.tools{display:flex;align-items:center;gap:12px;flex-wrap:wrap;min-width:0}
.tools>:last-child{margin-left:auto}
.tools :deep(.choiceMenu){width:min(320px,100%)}
.orderEmpty{text-align:center;padding:32px 12px;background:var(--soft);border-radius:10px}
small,details code{display:block;color:var(--sub);margin-block:4px}
.chosen button,details,.editor code{background:var(--soft);border-radius:10px;padding:10px;color:var(--sub)}
summary{cursor:pointer;color:var(--ink)}
.editor{max-height:68dvh;overflow:auto;padding:3px}
.editor code{user-select:all;color:var(--ink)}
.editor input{display:block;border:1px solid var(--stroke);border-radius:8px;color:var(--ink);background:var(--surface);padding:9px;min-width:0;width:100%;box-sizing:border-box;font-size:16px}
.tools input{flex:1}
.chosen{max-height:140px;overflow:auto}
.chosen button{white-space:normal;text-align:start;overflow-wrap:anywhere;max-width:100%}
[role=alert]{color:#bf2348}
:root[theme-mode="dark"] [role=alert]{color:#ff849a}
</style>
