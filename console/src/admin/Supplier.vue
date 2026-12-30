<script setup>
import { computed, ref } from 'vue'
import { time, payRate } from './model'
import { live } from '../model'

const props = defineProps({ db: Object, preview: Boolean, busy: Boolean, compact: Boolean })
const emit = defineEmits(['go', 'test', 'sync'])
const details = ref(false)
const confirmSync = ref(false)
const source = computed(() => ({...props.db.provider,...props.db.supplierProfiles?.primary}))
const instances = computed(() => {
  const ids = new Set(props.db.offers.map(o => o.id))
  return props.db.instances.filter(r => ids.has(r.offerId))
})
const review = computed(() => props.db.offers.filter(o => o.stale || o.unavailable).length)
const counts = computed(() => [
  ['上游可售', source.value.reported ?? source.value.total ?? '—'],
  ['已对接商品', props.db.offers.length],
  ['已上架', props.db.offers.filter(o => o.active).length],
  ['正常实例 / 总数', instances.value.filter(live).length + ' / ' + instances.value.length],
])
</script>
<template>
  <article class="panel supplier" :class="{ 'supplier-compact':compact }">
    <header>
      <h2>{{ source.name || '上游供应商' }}</h2>
      <span class="status" :class="source.configured?'supplierGood':'supplierIdle'">{{ source.configured ? '已配置' : '待配置' }}</span>
      <div class="grow" />
      <button class="link" v-if="compact" @click="emit('go','catalog')">上游管理 <Glyph n="ChevronRight" /></button>
      <button class="link" v-else @click="details=true">接口详情 <Glyph n="ChevronRight" /></button>
    </header>
    <div class="supplier-meta">
      <span :class="source.enabled ? 'supplierGood' : 'supplierIdle'">{{ source.trial ? '仅指定验收订单可支付' : source.enabled ? '真实采购已开启' : '真实采购关闭' }}</span>
      <span>{{ preview ? '体验目录' : source.lastSync ? '最近同步 ' + time(source.lastSync) : '尚未同步' }}</span>
    </div>
    <div v-if="!preview && source.upstreamMinRateBps" class="supplier-meta">
      <span>最低进货价比例 {{payRate(source.upstreamMinRateBps)}}</span>
      <span v-if="source.lossConsent?.active" class="supplierRisk">已确认风险 · {{source.lossConsent.adminUid}} · {{time(source.lossConsent.created)}}</span>
      <button v-if="!compact" class="link" @click="emit('go','catalog')">供应商设置与风险检测 <Glyph n="ChevronRight"/></button>
    </div>
    <dl v-if="!compact" class="supplier-counts">
      <div v-for="[label,value] in counts" :key="label"><dt>{{ label }}</dt><dd>{{ value }}</dd></div>
    </dl>
    <div v-if="!compact" class="supplier-tools">
      <button class="link" @click="emit('go','offers')">商品与定价 <span v-if="review" class="supplierIdle">{{review}} 项待复核</span><Glyph n="ChevronRight" /></button>
      <div class="grow"/>
      <template v-if="!preview">
        <t-button theme="default" variant="outline" :disabled="busy || !source.configured" @click="emit('test')">测试连接</t-button>
        <t-button :disabled="busy || !source.configured" @click="confirmSync=true"><template #icon><Glyph n="Refresh"/></template>同步商品</t-button>
      </template>
      <span v-else class="quiet">体验模式仅可查看</span>
    </div>
    <p v-if="!source.configured" class="supplierIdle">请先在服务器配置上游接口，后台不接收凭据。</p>
    <p v-if="source.error" class="supplierIdle">{{ source.error }}</p>
    <t-dialog v-if="details" visible header="供应商接口详情" width="min(440px,94vw)" placement="center" :footer="false" @close="details=false">
      <dl class="supplier-fields">
        <div><dt>供应商名称</dt><dd>{{source.name}}</dd></div>
        <div><dt>接口类型</dt><dd>魔方财务</dd></div>
        <div><dt>对接环境</dt><dd>{{preview?'免登录体验':source.internal?'内部联调':'正式接口'}}</dd></div>
        <div><dt>已同步商品</dt><dd>{{source.total ?? '—'}}</dd></div>
        <div><dt>待复核商品</dt><dd>{{review}}</dd></div>
        <div><dt>接口凭据</dt><dd>{{preview?'体验模式不读取凭据':'由服务器管理'}}</dd></div>
      </dl>
      <p v-if="!preview">测试连接可查询商户余额和上游购物车状态。新商品导入后需单独定价、上架。</p>
    </t-dialog>
    <t-dialog v-if="confirmSync && !preview" visible header="同步上游商品" width="min(420px,94vw)" placement="center"
      confirm-btn="确认同步" @close="confirmSync=false" @confirm="confirmSync=false; emit('sync')">
      将从{{ source.name }}更新商品目录和库存，配置变化的商品可能需要复核后重新上架。此操作不会采购或扣款。
    </t-dialog>
  </article>
</template>
<style scoped>
.supplierIdle{color:var(--sub)}
.status.supplierIdle{background:var(--soft);border-radius:6px;padding:2px 7px}
.supplierRisk{background:var(--surface);border:1px solid var(--edge);border-radius:6px;padding:3px 7px}
.supplierRisk{color:#d54941}
.supplierGood{color:var(--mint-solid)}
:root[theme-mode="dark"] .supplierRisk{color:#f87171}
:root[theme-mode="dark"] .supplierGood{color:var(--mint-link)}

.supplier header,.supplier .supplier-tools,.supplier-meta { display:flex; flex-wrap:wrap; gap:8px; align-items:center }
.supplier .supplier-tools { justify-content:space-between }
.supplier-meta { color:var(--mute); margin-top:7px; column-gap:18px; font-size:12px }
.supplier-counts { margin:16px 0; display:grid; grid-template-columns:repeat(4,minmax(0,1fr)); gap:12px; }
.supplier-counts dt,.supplier-fields dt { color:var(--sub); font-size:13px }
.supplier-counts dd { margin:3px 0 0; font-size:20px; font-weight:600; line-height:1.35 }
.supplier-fields { display:grid; gap:12px; color:var(--ink); margin:0 0 17px }
.supplier-fields div { display:flex; justify-content:space-between; gap:12px }
.supplier-fields dd { overflow-wrap:anywhere; text-align:right; margin:0 }
.supplier-fields dt { flex:none }
@media(max-width:600px){
  .supplier-counts { grid-template-columns:repeat(2,minmax(0,1fr)); gap:12px 20px; margin:14px 0 }
  .supplier-counts dd { font-size:18px }
  .supplier header { gap:5px }
  .supplier header h2 { font-size:14px }
  .supplier-meta { gap:4px 12px }
  .supplier .supplier-tools .t-button { min-height:36px; padding-inline:10px }
  .supplier .supplier-tools .link { min-height:36px }
}
@media(max-width:389px){
  .supplier .supplier-tools:has(.t-button) .link { width:100%; justify-content:flex-start }
  .supplier .supplier-tools .t-button { flex:1 }
  .supplier .supplier-tools .grow { display:none }
}
</style>
