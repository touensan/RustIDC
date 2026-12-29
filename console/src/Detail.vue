<script setup>
import {siteName} from './brand.js'

import InstanceStatus from './InstanceStatus.vue'
import ActionIcon from './ActionIcon.vue'
import HostSummary from './HostSummary.vue'
import Pager from './Pager.vue'
import TrafficPacks from './TrafficPacks.vue'
import ProductMark from './ProductMark.vue'
import { computed, ref, watch, onBeforeUnmount } from 'vue'

import { api } from './api'
import { useCloud, copy } from './cloud'
import { time } from './model'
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
const tab = ref(c.tab === '操作记录' ? '操作记录' : '实例概览')
watch(() => c.tab, value => { tab.value = value === '操作记录' ? value : '实例概览' })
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
    <div class="resourceHead">
      <div class="row actions">
        <t-button v-if="c.db.desk?.plugins.support.enabled" variant="outline" theme="default" @click="c.go('tickets/new/'+r.id)"><ActionIcon name="ticket"/>提交工单</t-button>
        <t-button class="diskAction" v-if="addDisk" variant="outline" theme="default" @click="c.go('tickets/new/'+r.id+'/disk')"><ActionIcon name="disk"/>申请加购数据盘</t-button>
        <t-button v-if="mayRead" theme="default" variant="outline" @click="accessOpen = true"><ActionIcon name="access"/>连接信息</t-button>
        <t-button v-for="action in actions" :key="action" :class="['start','stop','reboot'].includes(action)?['instanceAction',action]:[]" variant="outline" theme="default"
          :disabled="c.busy" @click="c.open('实例操作',{ r, action })"><ActionIcon :name="action"/>{{ commands[action] }}</t-button>
        <t-button v-if="r.stockRate" variant="outline" theme="default" @click="c.go(r.listing?'exchange/mine':'exchange/sell/'+r.id)"><Glyph n="Cart"/>{{r.listing?'查看挂牌':'上架交易市场'}}</t-button>
        <TrafficPacks v-if="trafficOffer" :instance="r" :offer="trafficOffer" :key="r.id"/>
        <t-button v-if="c.canRenew(r)" @click="c.renew(r)"><ActionIcon name="renew"/>续费</t-button>
      </div>
    </div>

  </article>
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
        <div class="quiet">请验证 {{ siteName }} 账户密码，仅本人可查看此实例的登录信息。</div>
        <t-input type="password" v-model="confirmation" autocomplete="current-password" :placeholder="siteName + ' 账户密码'"  />
        <div role="alert" v-if="accessError">{{ accessError }}</div>
        <t-button type="submit" :loading="accessing" :disabled="!confirmation || accessing">验证并查看</t-button>
      </form>
    </div>
  </t-dialog>
  <article class="panel detailBody">
    <div class="tabsRow">
      <button v-for="name in ['实例概览','操作记录']" :key="name" :class="{ active: tab === name }" @click="tab = name">{{ name }}</button>
    </div>
    <div class="facts" v-if="tab === '实例概览'">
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
.detailHero{display:grid;gap:16px;border-inline-start:3px solid var(--td-brand-color)}
@media(max-width:600px){
  .resourceHead .row.actions{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,98px),1fr));gap:8px}
  .actions :deep(.t-button){padding:0 3px;height:38px;font-size:13px;width:100%}
  .actions .diskAction{grid-column:span 2}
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
