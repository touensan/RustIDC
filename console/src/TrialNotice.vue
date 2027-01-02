<script setup>
import {money} from './model'
defineProps({rule:Object,traffic:Number,base:String})
</script>
<template>
<section v-if="rule?.enabled" class="trialCompare">
<strong>短期体验与包月对比</strong>
<table><thead><tr><th>项目</th><th>短期体验</th><th>包月</th></tr></thead>
<tbody>
<tr><th>有效期</th><td>约 {{rule.hours}} 小时</td><td>一个月</td></tr>
<tr><th>流量</th><td>{{traffic?Number((traffic/1073741824).toFixed(2))+' GiB':'以开通后为准'}}</td><td>{{base?.match(/[\d.]+\s*[GT]B\s*流量/)?.[0]||'以套餐为准'}}</td></tr>
<tr><th>过期</th><td>停机，数据约保留 {{rule.retentionHours}} 小时</td><td>数据保留 {{rule.monthRetentionDays}} 天，公网 IP 保留 {{rule.ipRetentionDays}} 天</td></tr>
<tr><th>退款</th><td colspan="2">{{rule.refundNote}}。请以订单约定为准。</td></tr>
<tr><th>续期</th><td colspan="2">{{rule.convert?'到期前在实例详情点「原机续费」，首月 ¥'+money(rule.convertPrice)+'，续期后流量以实际为准。':'暂不支持续期。'}}</td></tr>
</tbody></table>
<p class="quiet">{{rule.requireKyc?'领取前须实名。':''}}{{rule.limit?'每人限领 '+rule.limit+' 次。':''}}短期体验不自动续费。到期时间和公网地址以实例页为准，请提前备份。</p>
</section>
</template>
<style scoped>
.trialCompare{margin:12px 0;font-size:13px;line-height:1.55;overflow-wrap:anywhere}
table{width:100%;margin-top:8px;table-layout:fixed;border-collapse:collapse;text-align:left}
th,td{padding:7px 4px;vertical-align:top;border-bottom:1px solid var(--line)}
th:first-child{width:4em}
</style>
