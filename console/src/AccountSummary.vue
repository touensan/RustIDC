<script setup>
import { computed, ref } from 'vue'
import { useCloud } from './cloud'
import { money, monthlyExpenses, expenseGroups } from './model'
import DataChart from './DataChart.vue'

const c = useCloud()
const hidden = ref(false)
const expenses = computed(() => monthlyExpenses(c.db.flows, c.updated))
const month = computed(() => expenses.value.reduce((sum, f) => sum - f.amount, 0))
const breakdown = computed(() => expenseGroups(expenses.value, c.db.orders))
const description = computed(() => breakdown.value.map((x) => x.name + ' ' + money(x.value) + ' 元').join('，'))
const ring = computed(() => ({
  animation: false,
  color: c.dark
    ? ['#dadde2', '#a8afb9', '#5be3cf', '#797f88', '#bfcee2', '#879ab5', '#696d74', '#86bdb7', '#5c6169']
    : ['#303740', '#757d87', '#007c70', '#aeb4bc', '#dbdfe4', '#587ab0', '#8e9299', '#7abdb5', '#535b65'],
  tooltip: {
    trigger: 'item', appendTo: 'body', borderWidth: 0,
    backgroundColor: '#23262bf5', textStyle: { fontSize: 13, color: '#fff' },
    valueFormatter: (v) => '¥' + money(v),
  },
  series: [{
    type: 'pie', radius: ['74%', '93%'], padAngle: breakdown.value.length > 1 ? 2 : 0,
    label: { show: false }, itemStyle: { borderRadius: 1 },
    emphasis: { scaleSize: 2 }, data: breakdown.value,
  }],
}))
</script>
<template>
  <div class="accountSummary">
    <article class="panel wallet">
      <h2>可用余额（元）<button class="eye" aria-label="切换余额可见性" :aria-pressed="hidden" @click="hidden = !hidden">
        <Glyph :n="hidden ? 'BrowseOff' : 'Browse'" />
      </button></h2>
      <strong class="amountValue">{{ hidden ? '••••••' : money(c.db.balance) }}</strong>
      <div class="walletActions">
        <t-button theme="primary" variant="outline" @click="c.db.visitor?c.open('账户充值'):c.go('finance/flows')">充值</t-button>
        <button class="ledger" @click="c.go('finance/flows')">收支明细 <Glyph n="ChevronRight" /></button>
      </div>
    </article>
    <article class="panel spending">
      <h2>本月消费（元）</h2>
      <strong class="amountValue">{{ money(month) }}</strong>
      <button class="link" @click="c.go('finance/flows/month')">查看账单 <Glyph n="ChevronRight" /></button>
      <div v-if="month" class="costRing">
        <DataChart class="ringChart" :option="ring" :label="'本月消费分布，' + description" />
        <span>{{ expenses.length }} 笔</span>
      </div>
    </article>
  </div>
</template>
