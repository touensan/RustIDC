<script setup>
import SectionTabs from '../SectionTabs.vue'
import ManualPayment from './ManualPayment.vue'
import { computed,ref } from 'vue'

import { money, time, pending, jobState, settlement } from './model'

const props = defineProps({ db: Object, order: Object, focus: String, busy: Boolean, preview: Boolean })
defineEmits(['close', 'review','saved'])
const area=ref(props.focus?1:0)
const jobs = computed(() => props.db.jobs.filter(j => j.orderId === props.order.id))
const resources = computed(() => {
  const ids = new Set([props.order.resource, ...props.order.resourceIds, ...jobs.value.map(j => j.instanceId)].filter(Boolean))
  return props.db.instances.filter(r => r.userId === props.order.userId && ids.has(r.id))
})
const events = computed(() => {
  const ids = new Set([props.order.id, ...jobs.value.map(j => j.id), ...resources.value.map(r => r.id)])
  return props.db.audit.filter(e => ids.has(e.target))
})
</script>
<template>
  <t-dialog visible header="订单追溯" width="min(1080px,96vw)" placement="center" dialog-class-name="wideDetail" :footer="false" @close="$emit('close')">
    <div class="ops-trace">
      <h2>{{ order.name }} · {{ order.status }}</h2>
      <p>{{ order.id }}　{{ order.kind }}　客户 {{ order.userId }}</p>
      <p class="quiet">创建 {{ time(order.created) }}　支付 {{ time(order.paid) }}</p>
      <div class="ops-metrics">
        <div v-for="[label, value] in [['订单总额', order.amount], ['冻结', order.held], ['核销', order.captured], ['释放', order.released], ['采购成本', order.cost], ['核销减成本', Number.isSafeInteger(order.cost) ? order.captured - order.cost : null]]" :key="label">
          <span>{{ label }}</span><strong>{{ money(value) }}</strong>
        </div>
      </div>
      <ManualPayment v-if="!preview && order.status==='待核款'" :order="order" @saved="$emit('saved')"/>
      <SectionTabs v-model="area" :items="['订购明细', '逐台采购', '关联实例', '关联操作']"/>
      <template v-if="area===0">
      <h3>订购明细 · {{ order.items.length }}</h3>
      <div class="ops-box" v-for="(item,i) in order.items" :key="i">
        <b>{{ item.offerName }} × {{ item.quantity }}</b>　{{ money(item.amount) }}
        <p>{{ item.name }} · {{ item.period }}　{{ item.summary }}</p>
        <span class="quiet">{{item.region}} · {{item.quoteId}}</span><p v-if="item.trafficPackGB">加购流量包 · 每台 {{item.trafficPackGB}} GB</p><p v-if="item.dataDiskSummary">{{item.dataDiskAmount?'随单数据盘':'原订单未计费'}} · {{item.dataDiskSummary}}</p>
      </div>
      </template>
      <template v-if="area===1">
      <h3>逐台采购 · {{ jobs.length }}</h3>
      <div v-for="job in jobs" :key="job.id" class="ops-box" :class="{ 'ops-focus': job.id === focus }">
        <div class="ops-actions"><b>{{ jobState(job) }} · {{ job.step }}</b><span>{{ settlement(job) }}　{{ money(job.cost) }}</span>
          <div class="grow"></div><t-button v-if="!preview && pending(job)" :disabled="busy" @click="$emit('review', job)">查证采购</t-button></div>
        <p>第 {{job.unitNo}} 项 · 任务 {{ job.id }}　上游单号 {{ job.externalId || '—' }}</p>
        <p>实例 {{ job.instanceId || '未关联' }}　更新 {{ time(job.updated) }}</p>
        <ManualPayment v-if="!preview && job.status==='manual'" :order="order" :job="job" @saved="$emit('saved')"/>
        <span class="ops-warn" v-if="job.error">{{ job.error }}</span>
      </div>
      </template>
      <template v-if="area===2">
      <h3>关联实例 · {{ resources.length }}</h3>
      <div class="ops-box" v-for="r in resources" :key="r.id">
        <b>{{ r.name }} · {{ r.status }}</b>　{{ r.id }}
        <p>{{ r.region }}　{{ r.ip }}　{{ r.spec }}</p>
        到期 {{ time(r.expires) }}　同步 {{ time(r.syncedAt) }}
      </div>
      </template>
      <template v-if="area===3">
      <h3>关联操作 · {{ events.length }}</h3>
      <div class="ops-box" v-for="e in events" :key="e.id">
        <b>{{ e.action }}</b>　{{ e.actor }}　{{ time(e.time) }}
        <p>{{ e.target }} · {{ e.detail }}</p><small>{{ e.id }}</small>
      </div>
</template>
    </div>
  </t-dialog>
</template>
