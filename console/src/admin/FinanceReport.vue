<script setup>
import { computed, onMounted, onBeforeUnmount, ref, watch } from 'vue'
import { init, use } from 'echarts/core'
import { LineChart } from 'echarts/charts'
import { GridComponent, TooltipComponent } from 'echarts/components'
import { CanvasRenderer } from 'echarts/renderers'
import ChoiceMenu from '../ChoiceMenu.vue'
import SectionTabs from '../SectionTabs.vue'
import { api } from '../api'
import { money } from './model'

use([LineChart, GridComponent, TooltipComponent, CanvasRenderer])
const ranges = ['近7天','近30天','近90天','今年']
const units = [{id:'day',label:'按日'},{id:'month',label:'按月'}]
const start = ref(''), end = ref(''), range = ref(1), unit = ref('day')
const data = ref(null), pending = ref(''), error = ref(''), applied = ref('')
function preset(index) {
  range.value = index
  const today = Date.now() + 8 * 3600000
  const date = ms => new Date(ms).toISOString().slice(0,10)
  end.value = date(today)
  start.value = index === 3 ? end.value.slice(0,4)+'-01-01' : date(today - [6,29,89][index]*86400000)
}
preset(1)
async function request(download = false) {
  if (pending.value) return
  const from = Date.parse(start.value+'T00:00:00+08:00')
  const to = Date.parse(end.value+'T23:59:59.999+08:00')
  if (!(from >= 0 && to >= from)) {
    error.value = '请填写有效日期，结束日期不能早于开始日期'
    return
  }
  const label = start.value+' 至 '+end.value+' · '+(unit.value==='day'?'按日':'按月')
  pending.value = download ? 'export' : 'query'
  error.value = ''
  try {
    const result = await api('/admin/reports/finance'+(download?'/export':''), {from,to,granularity:unit.value})
    if (download) {
      const url = URL.createObjectURL(new Blob([result.csv],{type:'text/csv;charset=utf-8'}))
      const a = document.createElement('a')
      a.href = url
      a.download = result.filename
      a.click()
      setTimeout(()=>URL.revokeObjectURL(url),10000)
    } else {
      data.value = result
      applied.value = label
    }
  } catch(e) { error.value = e.message }
  finally { pending.value = '' }
}
const cards = computed(()=>{
  const s = data.value.summary
  return [
    ['总销售收入',s.totalSalesFen,'新购 '+money(s.newSalesFen)+' · 续费 '+money(s.renewSalesFen)],
    ['净毛利',s.netProfitFen,'含交易市场手续费',s.netProfitFen<0?'negative':'positive'],
    ['采购成本',s.procurementCostFen,'含试用报价暂估，详见退款管理'],
    ['累计退款',s.refundFen,s.refundCount+' 笔'],
    ['渠道充值',s.rechargeFen,'不含订单支付'],
    ['通道手续费',s.gatewayFeeFen,'支付渠道收取'],
    ['实结佣金',s.commissionFen-s.commissionReversedFen,'已扣除冲回佣金'],
    ['交易市场手续费',s.exchangeFeeFen,'不含交易本金']
  ]
})
const breakdowns = [
  ['按支付渠道统计','byChannel',{channel:'渠道',count:'笔数',amountFen:'支付金额',feeFen:'手续费'}],
  ['按供应商毛利统计','bySupplier',{supplier:'供应商',count:'件数',salesFen:'销售',costFen:'成本',marginFen:'毛利'}]
]
const dark = ref(false), host = ref(), fallback = ref(false)
const metrics = computed(()=>[
  ['销售收入','totalSalesFen','#39C5BB'],['采购成本','procurementCostFen',dark.value?'#64748b':'#475569'],
  ['退款','refundFen',dark.value?'#f87171':'#d54941'],['净毛利','netProfitFen','#007c70']
])
let observer
onMounted(()=>{
  const sync = ()=>dark.value = document.documentElement.getAttribute('theme-mode')==='dark'
  sync()
  observer = new MutationObserver(sync)
  observer.observe(document.documentElement,{attributes:true,attributeFilter:['theme-mode']})
  request()
})
onBeforeUnmount(()=>observer?.disconnect())
watch([host, dark, data], ([el],old,cleanup)=>{
  if (!el) return
  let chart, resize
  cleanup(()=>{resize?.disconnect(); chart?.dispose()})
  try {
    if (!document.createElement('canvas').getContext('2d')) throw Error()
    chart = init(el)
    const style = getComputedStyle(el)
    const color = style.color, line = style.getPropertyValue('--stroke').trim()
    const rows = data.value.series
    chart.setOption({
      animation:false,
      tooltip:{trigger:'axis',confine:true,renderMode:'richText',backgroundColor:style.backgroundColor,
        textStyle:{color},borderColor:line,valueFormatter:v=>money(v)},
      grid:{left:6,right:12,top:20,bottom:8,containLabel:true},
      xAxis:{type:'category',data:rows.map(r=>r.bucket),axisLabel:{color,hideOverlap:true},axisLine:{lineStyle:{color:line}}},
      yAxis:{type:'value',axisLabel:{color,formatter:v=>v/100},splitLine:{lineStyle:{color:line}}},
      series:metrics.value.map(([name,key,color],i)=>({
        type:'line',name,color,data:rows.map(r=>r[key]),showSymbol:rows.length===1,
        lineStyle:{width:i===3?3:2,type:i===1?'dashed':'solid'}
      }))
    })
    resize = new ResizeObserver(()=>{try { chart.resize() } catch { fallback.value=true }})
    resize.observe(el)
  } catch { fallback.value=true }
},{flush:'post'})
</script>

<template>
  <div class="finance">
    <article class="panel">
      <SectionTabs :items="ranges" :model-value="range" @update:model-value="preset"/>
      <form @submit.prevent="request()">
        <label>开始日期<input type="date" required v-model="start" @input="range=-1"></label>
        <label>结束日期<input type="date" required v-model="end" @input="range=-1"></label>
        <ChoiceMenu v-model="unit" label="统计粒度" :choices="units" v-slot="{item}">{{item.label}}</ChoiceMenu>
        <t-button type="submit" :loading="pending==='query'" :disabled="!!pending">查询</t-button>
        <t-button type="button" theme="default" variant="outline" :loading="pending==='export'" :disabled="!!pending" @click="request(true)">导出报表 CSV</t-button>
      </form>
      <p v-if="error" role="alert" class="negative">{{error}}</p>
      <small role="status">{{pending==='query'?'正在查询…':applied}} · 北京时间 · 页面金额单位为元，CSV 为分</small>
    </article>
    <template v-if="data">
      <div class="kpis">
        <section v-for="[title,value,hint,tone] in cards" :key="title" class="panel">
          {{title}}<strong :class="tone">{{money(value)}}</strong><small>{{hint}}</small>
        </section>
      </div>
      <article class="panel">
        <h3>收支与净毛利趋势</h3>
        <p v-if="!data.series.length">所选时段暂无交易</p>
        <table v-else-if="fallback">
          <thead><tr><th>日期</th><th v-for="[name] in metrics" :key="name">{{name}}</th></tr></thead>
          <tbody><tr v-for="row in data.series" :key="row.bucket"><td data-label="日期">{{row.bucket}}</td>
            <td v-for="[name,key] in metrics" :key="key" :data-label="name">{{money(row[key])}}</td>
          </tr></tbody>
        </table>
        <template v-else>
          <div class="legend"><span v-for="[name,key,color] in metrics" :key="key"><i :style="{background:color}"/>{{name}}</span></div>
          <div class="chart" ref="host" role="img" aria-label="销售收入、采购成本、退款与净毛利趋势"/>
        </template>
      </article>
      <div class="breakdowns">
        <article class="panel" v-for="[title,key,fields] in breakdowns" :key="key">
          <h3>{{title}}</h3>
          <p v-if="!data[key].length">所选时段暂无记录</p>
          <table v-else>
            <thead><tr><th v-for="label in fields" :key="label">{{label}}</th></tr></thead>
            <tbody><tr v-for="row in data[key]" :key="row.channel??row.supplier">
              <td v-for="(label,field) in fields" :key="field" :data-label="label">{{field.endsWith('Fen')?money(row[field]):row[field]}}</td>
            </tr></tbody>
          </table>
        </article>
      </div>
    </template>
  </div>
</template>

<style scoped>
.finance,.kpis,.breakdowns{display:grid;grid-template-columns:minmax(0,1fr);gap:14px;min-width:0;color:var(--ink);overflow-wrap:anywhere;font-variant-numeric:tabular-nums}
.finance .panel{min-width:0;margin:0;padding:18px;border:1px solid var(--stroke);border-radius:14px;background:var(--surface);overflow:visible}
.kpis{grid-template-columns:repeat(4,minmax(0,1fr))}
.breakdowns{grid-template-columns:repeat(2,minmax(0,1fr))}
strong,small{display:block;margin-top:8px}
strong{font-size:clamp(18px,2vw,26px)}
small,label,.legend,p{font-size:13px;color:var(--sub)}
.positive{color:#007c70}.negative{color:#d54941}
:root[theme-mode="dark"] .positive{color:#39C5BB}
:root[theme-mode="dark"] .negative{color:#f87171}
:root[theme-mode="dark"] input{color-scheme:dark}
form,.legend{display:flex;align-items:end;gap:12px;flex-wrap:wrap}
label{display:grid;gap:4px;min-width:0;flex:1 1 150px}
input{box-sizing:border-box;width:100%;min-width:0;background:var(--surface);color:var(--ink);border:1px solid var(--stroke);border-radius:8px;padding:8px;height:42px}
form :deep(.t-button){height:42px}
h3{font-size:16px;margin:0 0 14px}
i{display:inline-block;width:10px;height:10px;border-radius:50%;margin-right:5px}
.chart{width:100%;height:310px;color:var(--sub);background:var(--surface)}
table{width:100%;table-layout:fixed;border-collapse:collapse;font-size:13px}
td,th{text-align:right;padding:10px 3px;white-space:normal}
th{color:var(--sub)}td{border-top:1px solid var(--stroke)}
td:first-child,th:first-child{text-align:left}
@media(max-width:980px){
  .breakdowns{grid-template-columns:minmax(0,1fr)}
  .kpis{grid-template-columns:repeat(2,minmax(0,1fr));gap:8px}
}
@media(max-width:600px){
  .finance .panel{padding:12px}
  form{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px}
  form>:last-child{grid-column:1/-1}
  .chart{height:250px}
  thead{display:none}
  tr{display:block;border-top:1px solid var(--stroke);padding:6px 0}
  td,td:first-child{display:flex;justify-content:space-between;text-align:right;gap:12px;border:0;padding:4px 0}
  td:before{content:attr(data-label);flex:none;color:var(--sub)}
}
</style>
