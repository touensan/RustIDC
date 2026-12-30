<script setup>
import { ref, watch } from 'vue'
import { money, payRate } from './model'

const props = defineProps({
  visible: Boolean, evaluation: Object, loading: Boolean,
  title: { type: String, default: '检测到定价可能亏本 — 风险确认' },
})
const emit = defineEmits(['close', 'confirm'])
const acknowledged = ref(false)
const reason = ref('')
watch([() => props.visible, () => props.evaluation?.snapshotHash], () => {
  acknowledged.value = false
  reason.value = ''
})
function confirm() {
  const snapshotHash = props.evaluation?.snapshotHash
  if (!acknowledged.value || props.loading || !snapshotHash) return
  emit('confirm', { acknowledged: true, snapshotHash, reason: reason.value.trim() })
}
</script>

<template>
  <t-dialog v-if="visible && evaluation" visible placement="center" width="min(790px,94vw)"
    :footer="false" :close-on-overlay-click="false" :close-btn="!loading" :close-on-esc-keydown="!loading"
    @close="!loading && emit('close')">
    <template #header><div class="riskTitle"><span class="riskBadge">亏本预警</span><strong>{{ title }}</strong></div></template>
    <div class="riskBody">
      <div role="alert" class="riskSummary">{{ evaluation.summary }}</div>
      <div class="metrics">
        <span>上游最低进货价比例<b>{{payRate(evaluation.upstreamMinRateBps)}}</b></span>
        <span>本站代理默认最低折扣<b>{{payRate(evaluation.agentMinPayBps)}}</b></span>
        <span>受影响商品数<b>{{evaluation.affectedCount}}</b></span>
        <span>预计最大单笔亏损<b class="loss">{{money(Math.max(0,-evaluation.worstMarginFen))}}</b></span>
      </div>
      <template v-if="evaluation.samples?.length">
        <small v-if="evaluation.affectedCount>evaluation.samples.length">按预计亏损从高到低列出前 {{evaluation.samples.length}} 款商品</small>
        <div class="samples" tabindex="0" aria-label="亏本风险商品明细">
          <section v-for="item in evaluation.samples" :key="item.offerId">
            <strong>{{item.offerName || item.offerId}}</strong>
            <div class="metrics">
              <span>对外售价<b>{{money(item.publicPriceFen)}}</b></span>
              <span>按最低代理折后价<b>{{money(item.minAgentPriceFen)}}</b></span>
              <span>上游估算进货价<b>{{money(item.estimatedCostFen)}}</b></span>
              <span>预计盈亏<b class="loss">{{money(item.worstMarginFen)}}</b></span>
            </div>
            <small class="loss">{{item.reason}}</small>
          </section>
        </div>
      </template>
      <small v-else>暂无商品明细，按每 ¥100 标准售价估算风险。</small>
      <t-input v-model="reason" :maxlength="300" :disabled="loading" placeholder="备注原因，选填，如：拉新引流促销补贴"/>
      <t-checkbox v-model="acknowledged" :disabled="loading">我已核对上述定价与上游进货成本差异，知晓可能产生亏损，自愿承担经营风险并同意保存</t-checkbox>
      <div class="riskActions">
        <t-button theme="default" variant="outline" :disabled="loading" @click="emit('close')">取消并返回调整</t-button>
        <t-button :loading="loading" :disabled="!acknowledged || loading || !evaluation.snapshotHash" @click="confirm">确认同意风险并继续保存</t-button>
      </div>
    </div>
  </t-dialog>
</template>

<style scoped>
.riskBadge,.metrics .loss,.loss{color:#d54941}
:root[theme-mode="dark"] .riskBadge,:root[theme-mode="dark"] .loss{color:#f87171}
.riskBadge{flex:none;padding:2px 8px;border:1px solid currentColor;border-radius:20px;font-size:12px;font-weight:600}
.riskTitle{display:flex;flex-wrap:wrap;align-items:center;gap:6px 10px;color:var(--ink);white-space:normal;line-height:1.45;font-size:16px}
.riskBody{display:grid;grid-template-columns:minmax(0,1fr);gap:12px;color:var(--ink);overflow-wrap:anywhere}
.riskSummary{display:flex;gap:9px;align-items:baseline;color:var(--ink);background:var(--surface);border:1px solid var(--edge);border-radius:8px;padding:10px 12px}
.riskSummary::before{content:'';flex:none;width:7px;height:7px;border-radius:50%;background:#d54941;align-self:flex-start;margin-top:.55em}
:root[theme-mode="dark"] .riskSummary::before{background:#f87171}
.metrics{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:8px;font-size:12px;color:var(--sub)}
.metrics b{display:block;color:var(--ink);font-size:14px;font-variant-numeric:tabular-nums}
.samples{max-height:30dvh;overflow:auto;border:1px solid var(--edge);border-radius:8px;background:var(--soft)}
.samples section{padding:10px 12px;display:grid;gap:5px}
.samples section+section{border-top:1px solid var(--edge)}
.riskBody :deep(.t-checkbox){white-space:normal;align-items:flex-start;height:auto}
.riskBody :deep(.t-checkbox__label){white-space:normal;line-height:1.55}
.riskActions{display:flex;justify-content:flex-end;gap:10px}
@media(max-width:640px){
  .metrics{grid-template-columns:repeat(2,minmax(0,1fr))}
  .riskActions{flex-direction:column;gap:8px}
  .riskActions .t-button{min-height:40px}
}
</style>
