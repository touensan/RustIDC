<script setup>
import SectionTabs from '../SectionTabs.vue'
import ManualPayment from './ManualPayment.vue'
import { api } from '../api'
import { computed,ref,watch } from 'vue'

import { money, time, pending, jobState, settlement } from './model'
import { orderStatus } from '../model'

const props = defineProps({ orderId:String, focus:String, busy:Boolean, canReview:Boolean })
const emit=defineEmits(['close','review','saved'])
const area=ref(props.focus?1:0)
const trace=ref(null), failure=ref(''), revision=ref(0)
const order=computed(()=>trace.value?.order)
watch([()=>props.orderId,revision],async ([id],prev,onCleanup)=>{
  let current=true
  onCleanup(()=>{current=false})
  trace.value=null
  failure.value=''
  if(id!==prev?.[0])area.value=props.focus?1:0
  try {
    const data=await api('/admin/orders/'+encodeURIComponent(id)+'/trace')
    if(current)trace.value=data
  } catch(e){if(current)failure.value=e.message}
},{immediate:true})
function saved(){
  revision.value++
  emit('saved')
}
</script>
<template>
  <t-dialog visible header="订单追溯" width="min(1080px,96vw)" placement="center" dialog-class-name="wideDetail" :footer="false" @close="$emit('close')">
    <div v-if="failure" role="alert" class="ops-warn">{{failure}} <button class="link" @click="revision++">重试</button></div>
    <div v-else-if="!trace" role="status">正在读取订单…</div>
    <div v-else class="ops-trace">
      <h2>{{ order.name }} · {{ orderStatus(order.status) }}</h2>
      <p>{{ order.id }}　{{ order.kind }}　客户 {{ order.userId }}</p>
      <p class="quiet">创建 {{ time(order.created) }}　支付 {{ time(order.paid) }}</p>
      <div class="ops-metrics">
        <div v-for="[label, value] in [['订单总额', order.amount], ['冻结', order.held], ['核销', order.captured], ['释放', order.released], ['采购成本', order.cost], ['核销减成本', Number.isSafeInteger(order.cost) ? order.captured - order.cost : null]]" :key="label">
          <span>{{ label }}</span><strong>{{ money(value) }}</strong>
        </div>
      </div>
      <ManualPayment v-if="canReview && order.status==='待核款'" :order="order" @saved="saved"/>
      <SectionTabs v-model="area" :items="['订购明细', '逐台采购', '关联实例', '关联操作','账单','资金流水']"/>
      <template v-if="area===0">
      <h3>订购明细 · {{ order.items.length }}</h3>
      <div class="ops-box" v-for="(item,i) in order.items" :key="i">
        <b>{{ item.offerName }} × {{ item.quantity }}</b>　{{ money(item.amount) }}
        <p>{{ item.name }} · {{ item.period }}　{{ item.summary }}</p>
        <span class="quiet">{{item.region}} · {{item.quoteId}}</span><p v-if="item.trafficPackGB">加购流量包 · 每台 {{item.trafficPackGB}} GB</p><p v-if="item.dataDiskSummary">{{item.dataDiskAmount?'随单数据盘':'原订单未计费'}} · {{item.dataDiskSummary}}</p>
      </div>
      </template>
      <template v-if="area===1">
      <h3>逐台采购 · {{ trace.jobs.length }}</h3>
      <div v-for="job in trace.jobs" :key="job.id" class="ops-box" :class="{ 'ops-focus': job.id === focus }">
        <div class="ops-actions"><b>{{ jobState(job) }} · {{ job.step }}</b><span>{{ settlement(job) }}　{{ money(job.cost) }}</span>
          <div class="grow"></div><t-button v-if="canReview && pending(job)" :disabled="busy" @click="$emit('review', job, order)">查证采购</t-button></div>
        <p>第 {{job.unitNo}} 项 · 任务 {{ job.id }}　上游单号 {{ job.externalId || '—' }}</p>
        <p>实例 {{ job.instanceId || '未关联' }}　更新 {{ time(job.updated) }}</p>
        <ManualPayment v-if="canReview && job.status==='manual'" :order="order" :job="job" @saved="saved"/>
        <span class="ops-warn" v-if="job.error">{{ job.error }}</span>
      </div>
      </template>
      <template v-if="area===2">
      <h3>关联实例 · {{ trace.instances.length }}</h3>
      <div class="ops-box" v-for="r in trace.instances" :key="r.id">
        <b>{{ r.name }} · {{ r.status }}</b>　{{ r.id }}
        <p>原订单 {{order.id}} · 下单客户 {{order.userId}}</p>
        <p><b v-if="r.userId && r.userId!==order.userId" class="transfer">已转移</b> 当前所有者 {{r.email || r.username}} {{r.userId}}</p>
        <p>{{ r.region }}　{{ r.ip }}　{{ r.spec }}</p>
        到期 {{ time(r.expires) }}　同步 {{ time(r.syncedAt) }}
      </div>
      </template>
      <template v-if="area===3">
      <h3>关联操作 · {{ trace.audits.length }}</h3>
      <div class="ops-box" v-for="e in trace.audits" :key="e.id">
        <b>{{ e.action }}</b>　{{ e.actor }}　{{ time(e.time) }}
        <p>{{ e.target }} · {{ e.detail }}</p><small>{{ e.id }}</small>
      </div>
</template>
      <template v-if="area===4">
        <h3>关联账单 · {{trace.invoices.length}}</h3>
        <div v-for="bill in trace.invoices" :key="bill.orderId" class="ops-box">
          <b>{{bill.name}} · {{orderStatus(bill.status)}}</b>　{{bill.orderId}}
          <p>账单 {{money(bill.total)}}　已核销 {{money(bill.applied)}}　已取消 {{money(bill.cancelled)}}</p>
        </div>
      </template>
      <template v-if="area===5">
        <h3>资金流水 · {{trace.ledger.length}}</h3>
        <div v-for="flow in trace.ledger" :key="flow.id" class="ops-box">
          <b>{{flow.kind}} · {{flow.name}}</b>　{{time(flow.time)}}
          <p>{{flow.id}} · {{flow.userId}}　关联 {{flow.orderId}}</p>
          <p>变动 {{money(flow.amount)}}　冻结变动 {{money(flow.deltaFrozen)}}　余额 {{money(flow.balance)}}　冻结 {{money(flow.frozen)}}</p>
        </div>
      </template>
    </div>
  </t-dialog>
</template>

<style scoped>
.ops-trace{min-width:0;overflow-wrap:anywhere}
.transfer{display:inline-block;padding:2px 8px;border-radius:20px;background:var(--soft);color:var(--mint-solid)}
:root[theme-mode="dark"] .transfer{color:var(--mint)}
.ops-warn{color:#d54941}
:root[theme-mode="dark"] .ops-warn{color:#f87171}
</style>
