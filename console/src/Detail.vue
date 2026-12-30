<script setup>
import {siteName as defaultSiteName} from './brand.js'
import ChoiceMenu from './ChoiceMenu.vue'
import SectionTabs from './SectionTabs.vue'
import InstanceStatus from './InstanceStatus.vue'
import ActionIcon from './ActionIcon.vue'
import HostSummary from './HostSummary.vue'
import Pager from './Pager.vue'
import TrafficPacks from './TrafficPacks.vue'
import ProductMark from './ProductMark.vue'
import { computed, ref, watch, onBeforeUnmount } from 'vue'

import { api, uuid } from './api'
import { useCloud, copy } from './cloud'
import { time, money } from './model'
import { commands } from './gateway'
const c = useCloud()
const page=ref(1),size=ref(10)
const r = computed(() => c.item)
const renaming=ref(false), alias=ref('')
watch(()=>r.value?.id,()=>{renaming.value=false;alias.value=''})
async function saveName(){
  if(!alias.value.trim()||c.busy)return
  if(alias.value.trim()===r.value.name||await c.send('修改资源名称',{id:r.value.id,name:alias.value.trim()}))renaming.value=false
}
const addDisk=computed(()=>c.db.desk?.plugins.support.enabled &&
  ['已激活','运行中'].includes(r.value?.status) && r.value.expires>Date.now() &&
  c.db.offers?.some(o=>o.id===r.value.offerId && o.family==='rcs' && o.hardware?.dataDiskRates?.length))
const trafficOffer=computed(()=>r.value?.policy?.traffic!==false&&c.db.offers?.find(o=>o.id===r.value?.offerId&&(o.configurable||o.supplier==="rainyun")&&["rcs","rbm"].includes(o.family)&&o.charge==="package_traffic"))
const accessOpen = ref(false), accessing = ref(false), confirmation = ref('')
const login = ref(null), accessError = ref('')
const mayRead = computed(() => r.value?.capabilities?.includes('access') &&
  ['已激活', '运行中'].includes(r.value?.status) && r.value.expires > Date.now())
let forget, sequence = 0
function closeAccess() {
  ++sequence
  clearTimeout(forget)
  login.value = null
  confirmation.value = accessError.value = ''
  accessing.value = accessOpen.value = false
}
function hideOnBackground() { if (document.hidden) closeAccess() }
document.addEventListener('visibilitychange', hideOnBackground)
window.addEventListener('pagehide', closeAccess)
watch([() => r.value?.id, mayRead], closeAccess)
onBeforeUnmount(() => {
  closeAccess()
  document.removeEventListener('visibilitychange', hideOnBackground)
  window.removeEventListener('pagehide', closeAccess)
})
async function showAccess() {
  if (!mayRead.value || !confirmation.value || accessing.value || login.value) return
  const request = ++sequence
  accessing.value = true
  accessError.value = ''
  const result = api('/instances/' + encodeURIComponent(r.value.id) + '/access', { password: confirmation.value })
  confirmation.value = ''
  try {
    const data = await result
    if (request !== sequence || document.hidden) return
    login.value = data
    forget = setTimeout(closeAccess, 30000)
  } catch (e) {
    if (request === sequence) accessError.value = e.message
  } finally {
    if (request === sequence) accessing.value = false
  }
}
const actions = computed(() => Object.keys(commands).filter(k => r.value.capabilities?.includes(k)))
const operations = computed(() => c.db.operations?.filter(o => o.instanceId === r.value.id) || [])
const tab = ref(0)
watch(() => c.tab, value => { tab.value = Number(value === '操作记录') }, {immediate:true})
const ownedId = computed(() => !c.db.visitor && !c.sandbox && c.db.account && (!r.value?.userId || r.value.userId===c.db.account) ? r.value?.id : null)
const cancellation = ref(null), cancelReady = ref(false), cancelOpen = ref(false)
const cancelBusy = ref(false), cancelError = ref(''), mode = ref(''), cancelReason = ref('')
const modes = computed(() => [
  ...(r.value.expires > Date.now() ? [{id:'end_of_period',label:'到期后自动退订'}] : []),
  {id:'immediate',label:'立即申请退订'}
])
const canCancel = computed(() => ownedId.value && cancelReady.value && !cancellation.value &&
  !r.value.listing && !r.value.suspendReason && r.value.active !== false &&
  ['已激活','运行中','已关机'].includes(r.value.status))
let cancelVersion = 0
async function loadCancellation() {
  const id = ownedId.value, version = ++cancelVersion
  cancelReady.value = false
  cancelError.value = ''
  if (!id) return
  try {
    const {items} = await api('/cancellations')
    if (version !== cancelVersion) return
    cancellation.value = items.find(row => row.instanceId === id && ['pending','approved'].includes(row.status))
    cancelReady.value = true
  } catch(e) { if (version === cancelVersion) cancelError.value = e.message }
}
watch(ownedId, () => {
  cancellation.value = null
  cancelOpen.value = cancelBusy.value = false
  loadCancellation()
}, {immediate:true})
watch(() => c.updated, () => { if (!cancelBusy.value) loadCancellation() })
function openCancel() {
  mode.value = modes.value[0].id
  cancelError.value = cancelReason.value = ''
  cancelOpen.value = true
}
async function changeCancellation(withdraw) {
  if (cancelBusy.value || !cancelReady.value || (withdraw ? cancellation.value?.status !== 'pending' : !canCancel.value || !cancelReason.value)) return
  const id = ownedId.value, version = ++cancelVersion
  cancelBusy.value = true
  cancelError.value = ''
  try {
    const result = await api('/instances/'+encodeURIComponent(id)+'/cancel-'+(withdraw?'withdraw':'request'),
      withdraw ? {} : {mode:mode.value,reason:cancelReason.value})
    if (version !== cancelVersion) return
    cancellation.value = withdraw ? null : {...result,mode:mode.value}
    cancelOpen.value = false
  } catch(e) {
    if (version !== cancelVersion) return
    cancelError.value = e.message
    if (e.status === 409 || !e.status) cancelReady.value = cancelOpen.value = false
  } finally { if (version === cancelVersion) cancelBusy.value = false }
}
const upgradeOpen=ref(false), target=ref(''), quote=ref(null), upgradeBusy=ref(false)
const upgradeError=ref(''), submitted=ref(''), intent=ref('')
const canUpgrade=computed(()=>ownedId.value && !submitted.value && !cancellation.value &&
  !r.value.listing && !r.value.pending && !r.value._awaiting && !r.value.suspendReason &&
  r.value.active!==false && r.value.policy?.upgrade!==false && r.value.expires>Date.now() &&
  !['terminated','cancelled'].includes(r.value._lifecycle) && r.value.state!=='terminated' &&
  ['已激活','运行中','已关机'].includes(r.value.status))
const targets=computed(()=>{
  const offers=c.db.offers||[], old=offers.find(o=>o.id===r.value.offerId)
  const family=old?.family||r.value.family, merchant=old?.merchant||r.value.merchant
  return offers.filter(o=>o.id!==r.value.offerId&&o.active!==false&&!o.stale&&!o.unavailable&&
    o.visibility!=='hidden'&&o.stock!==0&&(!family||o.family===family)&&(!merchant||!o.merchant||o.merchant===merchant))
    .map(o=>({id:o.id,label:o.name+' · '+(o.spec||o.id)}))
})
watch(ownedId,()=>{upgradeOpen.value=false;submitted.value='';upgradeBusy.value=false})
watch(target,()=>{quote.value=null;upgradeError.value=''})
function openUpgrade(){
  target.value=upgradeError.value=''
  quote.value=null
  upgradeOpen.value=true
}
async function changeOffer(confirm){
  if(upgradeBusy.value||!canUpgrade.value||!targets.value.some(o=>o.id===target.value))return
  const id=ownedId.value, body={targetOfferId:target.value}
  if(confirm){
    if(quote.value?.targetOfferId!==target.value||!Number.isSafeInteger(quote.value.payableFen))return
    body.payableFen=quote.value.payableFen
  }else quote.value=null
  upgradeBusy.value=true
  upgradeError.value=''
  try{
    const result=await api('/instances/'+encodeURIComponent(id)+(confirm?'/upgrade':'/upgrade-quote'),body,'POST',confirm?intent.value:undefined)
    if(ownedId.value!==id)return
    if(confirm){
      submitted.value=result.orderId
      upgradeOpen.value=false
      c.refresh()
    }else{
      intent.value=uuid()
      quote.value=result
    }
  }catch(e){
    if(ownedId.value!==id)return
    if(e.status===409)quote.value=null
    upgradeError.value=e.message
  }finally{if(ownedId.value===id)upgradeBusy.value=false}
}
const details = computed(() => [
  ['实例规格', r.value.spec], ['地域', r.value.region], ['系统镜像', r.value.image],
  ...(r.value.initialTrafficGB ? [['开通时加购流量',r.value.initialTrafficGB+' GB']] : []),
  ['公网 IP', r.value.ip], ['创建时间', time(r.value.created)],
  ['最近同步', r.value.syncedAt ? time(r.value.syncedAt) : '暂无记录'],
])
</script>
<template>
  <div class="crumb"><button @click="c.go(r.productCategory?'all/category/'+encodeURIComponent(r.productCategory):'all')">{{r.productCategory||'全部资源'}}</button><Glyph n="ChevronRight" />资源详情</div>
  <article class="panel detailHero">
    <div class="resourceHead">
      <ProductMark type="rcs" />
      <div>
        <form v-if="renaming" class="renameResource" @submit.prevent="saveName" @keydown.esc="renaming=false">
          <input autofocus aria-label="资源名称" maxlength="64" v-model="alias" placeholder="仅自己可见">
          <button type="submit" class="link" :disabled="c.busy||!alias.trim()">保存</button>
          <button type="button" :disabled="c.busy" @click="renaming=false">取消</button>
          <small>仅自己可见，不改变实例 ID 或主机名。</small>
        </form>
        <div v-else class="row"><h1 translate="no">{{ r.name }}</h1><button class="renameLink" aria-label="修改资源名称" @click="alias=r.name;renaming=true"><Glyph n="Edit"/></button><InstanceStatus :row="r"/></div>

        <div class="quiet">{{ r.id }} <button aria-label="复制 ID" @click="copy(r.id)"><Glyph n="Copy" /></button>　{{ r.region }}</div>
      </div>
      <button class="link syncHost" @click="c.refresh()"><Glyph n="Refresh"/> 刷新数据</button>
    </div>
    <HostSummary :host="r"/>
    <div v-if="r.status==='已暂停'" class="cancelInfo" :class="{critical:r.suspendReason==='violation'}">
      {{r.suspendReason==='violation'?'违规暂停（请联系工单客服）':r.suspendReason==='overdue'?'欠费暂停（续费后自动恢复）':'实例已暂停，请联系工单客服'}}
    </div>
    <div v-if="submitted" class="cancelInfo" role="status">配置变更已提交，等待人工处理 <button class="link" @click="c.go('order/'+submitted)">{{submitted}}</button></div>
    <div v-if="cancellation" class="cancelInfo">
      <strong>{{cancellation.status==='pending'?'退订待审核':'退订已批准'}}</strong>
      <span>{{cancellation.mode==='immediate'?'立即退订':'到期退订 · '+time(cancellation.effectiveAt)}}</span>
      <t-button theme="default" variant="outline" :disabled="!cancelReady||cancelBusy||cancellation.status!=='pending'" @click="changeCancellation(true)">撤回退订</t-button>
      <span v-if="cancellation.status==='approved'">已批准，无法自行撤回，请联系工单客服。</span>
    </div>
    <div v-if="cancelError&&!cancelOpen" role="alert" class="critical">{{cancelError}} <button class="link" @click="loadCancellation">刷新退订状态</button></div>
    <div class="resourceHead">
      <div class="row actions">
        <t-button v-if="c.db.desk?.plugins.support.enabled" variant="outline" theme="default" @click="c.go('tickets/new/'+r.id)"><ActionIcon name="ticket"/>提交工单</t-button>
        <t-button class="diskAction" v-if="addDisk" variant="outline" theme="default" @click="c.go('tickets/new/'+r.id+'/disk')"><ActionIcon name="disk"/>申请加购数据盘</t-button>
        <t-button v-if="mayRead" theme="default" variant="outline" @click="accessOpen = true"><ActionIcon name="access"/>连接信息</t-button>
        <t-button v-for="action in actions" :key="action" :class="['start','stop','reboot'].includes(action)?['instanceAction',action]:[]" variant="outline" theme="default"
          :disabled="c.busy" @click="c.open('实例操作',{ r, action })"><ActionIcon :name="action"/>{{ commands[action] }}</t-button>
        <t-button v-if="!c.db.visitor&&!c.sandbox" :aria-label="r.listing?'查看挂牌':'上架交易市场'" variant="outline" theme="default" @click="c.go(r.listing?'exchange/mine':'exchange/sell/'+r.id)"><Glyph n="Cart"/>{{r.listing?'查看挂牌':'挂牌出售 / 定向 Push'}}</t-button>
        <t-button v-if="canUpgrade" class="diskAction" variant="outline" theme="default" @click="openUpgrade">升级 / 变更配置</t-button>
        <t-button v-if="canCancel" variant="outline" theme="default" @click="openCancel">申请退订</t-button>
        <TrafficPacks v-if="trafficOffer" :instance="r" :offer="trafficOffer" :key="r.id"/>
        <t-button v-if="c.canRenew(r)" @click="c.renew(r)"><ActionIcon name="renew"/>续费</t-button>
      </div>
    </div>

  </article>
  <t-dialog v-if="upgradeOpen" visible header="升级 / 变更配置" width="min(480px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="!upgradeBusy&&(upgradeOpen=false)">
    <div class="serverAccess upgrade">
      <strong>{{r.name}} · {{r.id}}</strong>
      <span class="quiet" v-if="!targets.length">暂无同系列可变更的套餐</span>
      <template v-else>
        <span>目标套餐</span>
        <ChoiceMenu v-model="target" label="目标套餐" search="搜索套餐" :choices="targets" :disabled="upgradeBusy" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <t-button :disabled="!target||!canUpgrade||upgradeBusy" variant="outline" theme="default" @click="changeOffer(false)">计算折算差价</t-button>
        <div v-if="quote" class="estimate" aria-live="polite">
          <span v-if="quote.remainingCycles!=null && quote.cycleDays">
            <span>剩余</span> {{Number(quote.remainingCycles).toFixed(2)}} <span>周期</span>（{{quote.remainingDays}} <span>天</span>） · <span>每周期天数</span> {{quote.cycleDays}}
            <br><span>按完整剩余预付期折算</span> · <span>到期日不变</span>
          </span>
          <span v-else>剩余 {{Number(quote.remainingDays).toFixed(2)}} 天 · 到期日不变</span>
          <span>原周期价 ¥{{money(quote.oldPeriodFen)}} → 新周期价 ¥{{money(quote.newPeriodFen)}}</span>
          <strong v-if="quote.creditFen">预计退差 ¥{{money(quote.creditFen)}} · 需人工审核</strong>
          <strong v-else>余额补差 ¥{{money(quote.payableFen)}}</strong>
          <small>按提交时剩余时长折算，补差不超过本次报价。提交后由工作人员处理。</small>
          <t-button :disabled="!canUpgrade||upgradeBusy" :loading="upgradeBusy" @click="changeOffer(true)">确认提交变更</t-button>
        </div>
      </template>
      <span v-if="upgradeError" class="critical" role="alert">{{upgradeError}}</span>
    </div>
  </t-dialog>
  <t-dialog v-if="cancelOpen" visible header="申请退订" width="min(460px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="!cancelBusy&&(cancelOpen=false)">
    <form class="serverAccess" @submit.prevent="changeCancellation(false)">
      <strong>{{r.name}} · {{r.id}}</strong>
      <ChoiceMenu label="退订方式" v-model="mode" :choices="modes" :disabled="cancelBusy" v-slot="{item}">{{item.label}}</ChoiceMenu>
      <span class="critical"><span v-if="mode==='immediate'">审核批准后立即终止服务。</span><span v-else>审核通过后的服务终止时间：{{time(r.expires)}} · </span> <span>请提前备份数据。</span></span>
      <textarea v-model.trim="cancelReason" maxlength="400" rows="4" required placeholder="请填写退订原因" aria-label="退订原因"/>
      <span v-if="cancelError" role="alert" class="critical">{{cancelError}}</span>
      <t-button type="submit" :loading="cancelBusy" :disabled="!canCancel||!cancelReason||cancelBusy">提交退订申请</t-button>
    </form>
  </t-dialog>
  <t-dialog v-if="accessOpen" visible header="连接信息" width="min(660px,96vw)" placement="center" dialog-class-name="wideDetail" :footer="false" @close="closeAccess">
    <div class="serverAccess">
      <strong translate="no">{{ r.name }} · {{ r.ip }}</strong>
      <template v-if="login">
        <div class="quiet">请妥善保管，30 秒后或离开页面时自动隐藏。</div>
        <div>登录用户</div><code>{{ login.username }}</code>
        <div>实例密码</div><code>{{ login.password }}</code>
        <t-button theme="default" @click="closeAccess">立即隐藏</t-button>
      </template>
      <form class="serverAccess" v-else @submit.prevent="showAccess">
        <div class="quiet">请验证 {{ defaultSiteName }} 账户密码，仅本人可查看此实例的登录信息。</div>
        <t-input type="password" v-model="confirmation" autocomplete="current-password" :placeholder="defaultSiteName + ' 账户密码'" />
        <div role="alert" v-if="accessError">{{ accessError }}</div>
        <t-button type="submit" :loading="accessing" :disabled="!confirmation || accessing">验证并查看</t-button>
      </form>
    </div>
  </t-dialog>
  <article class="panel detailBody">
    <SectionTabs v-model="tab" :items="['实例概览','操作记录']"/>
    <div class="facts" v-if="tab === 0">
      <div v-for="[label,value] in details" :key="label"><label>{{ label }}</label><span>{{ value || '—' }}</span></div>
    </div>
    <Pager v-else v-model:page="page" v-model:size="size" :total="operations.length">
      <div class="empty" v-if="!operations.length">暂无操作记录</div>
      <div class="tableWrap" v-else>
        <table><thead><tr><th>操作号</th><th>时间</th><th>操作</th><th>状态</th><th>说明</th></tr></thead>
          <tbody><tr v-for="o in operations.slice((page-1)*size,page*size)" :key="o.id"><td>{{ o.id }}</td><td>{{ time(o.created) }}</td>
            <td>{{ commands[o.action] || o.action }}</td><td>{{ o.status }}</td><td>{{ o.message }}</td></tr></tbody>
        </table>
      </div>
    </Pager>
  </article>
</template>
<style scoped>
.upgrade,.estimate{grid-template-columns:minmax(0,1fr)}
.estimate{display:grid;gap:12px;padding:14px;border-radius:12px;background:var(--soft);color:var(--ink)}
.estimate small{color:var(--sub)}
.critical{color:#d54941}
:root[theme-mode="dark"] .critical{color:#f87171}
.cancelInfo{display:flex;align-items:center;gap:10px;flex-wrap:wrap;background:var(--soft);border-radius:12px;padding:12px;overflow-wrap:anywhere}
.cancelInfo:not(.critical){color:var(--sub)}
.cancelInfo strong{border-radius:99px;background:var(--surface);padding:4px 10px}
.serverAccess :deep(.t-button--theme-primary:not(.t-is-disabled)){background:var(--mint-solid,#007c70);border-color:var(--mint-solid,#007c70);color:white}
:root[theme-mode="dark"] .serverAccess :deep(.t-button--theme-primary:not(.t-is-disabled)){background:var(--mint,#39C5BB);border-color:var(--mint,#39C5BB);color:var(--surface)}
.serverAccess textarea{background:var(--surface);color:var(--ink);border:1px solid var(--stroke);border-radius:8px;padding:10px;min-width:0;width:100%;resize:vertical}
.detailHero{display:grid;grid-template-columns:minmax(0,1fr);gap:16px;border:1px solid var(--edge)}
@media(max-width:600px){
  .resourceHead .row.actions{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,98px),1fr));gap:8px}
  .actions :deep(.t-button){padding:0 3px;height:38px;font-size:13px;width:100%}
  .actions .diskAction,.actions :deep(.t-button[aria-label="上架交易市场"]){grid-column:1/-1}
}
.syncHost{margin-left:auto}
.resourceHead:has(.actions:empty){display:none}
.serverAccess { display: grid; gap: 12px; min-width: 0; overflow-wrap: anywhere }
.serverAccess code { font-size: 15px; white-space: pre-wrap; user-select: all }
</style>

<style scoped>
.renameResource{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin-bottom:8px}
.renameResource input{background:var(--surface);border:1px solid var(--stroke);border-radius:7px;padding:8px;max-width:100%;min-width:0;color:var(--ink)}
.renameResource small{flex:0 0 100%;color:var(--sub)}
.renameLink{color:var(--sub);width:30px;height:30px;display:grid;place-items:center}
.resourceHead h1{overflow-wrap:anywhere;min-width:0}
</style>
