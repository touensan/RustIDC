<script setup>
import { computed, ref, watch } from 'vue'
import { useCloud } from './cloud'
import { time } from './model'
import DataChart from './DataChart.vue'

const props = defineProps({ item: Object })
const c = useCloud()
const range = ref(1)
const mode = ref(props.item ? 'util' : 'network')
const points = ref([])
const state = ref('loading')
const network = computed(() => mode.value === 'network')
const unit = computed(() => (network.value ? 'Mbps' : '%'))
const labels = computed(() => network.value
  ? ['入带宽', '出带宽']
  : [props.item?.type === 'gpu' ? 'GPU 利用率' : 'CPU 利用率', '内存利用率'])
const periods = [
  { label: '6 小时', value: 6 },
  { label: '24 小时', value: 1 },
  { label: '7 天', value: 7 },
]
const colors = computed(() => c.dark ? ['#d3d5da', '#e7aa65'] : ['#393f48', '#b57934'])
const last = computed(() => points.value.at(-1))
const summary = computed(() => labels.value.map((title, i) =>
  title + ' ' + last.value?.[i ? 'b' : 'a'] + ' ' + unit.value).join('，'))
watch(
  () => [c.updated, range.value, mode.value, props.item?.id],
  async (_, __, onCleanup) => {
    let current = true
    onCleanup(() => { current = false })
    state.value = 'loading'
    try {
      const rows = await c.metrics({ id: props.item?.id, range: range.value, mode: mode.value })
      if (!current) return
      points.value = rows
      state.value = rows.length ? 'ready' : 'empty'
    } catch {
      if (current) state.value = 'error'
    }
  },
  { immediate: true },
)
function tickGap(segments) {
  return Math.max(0, Math.round((points.value.length - 1) / segments) - 1)
}
const option = computed(() => ({
  baseOption: {
    animation: false,
    color: colors.value,
    grid: { top: 14, left: 36, right: 20, bottom: 26 },
    tooltip: {
      trigger: 'axis', confine: true, renderMode: 'richText',
      backgroundColor: '#23262bf5', borderWidth: 0, padding: [10, 14],
      textStyle: { fontSize: 12, color: '#fff' },
      axisPointer: { lineStyle: { color: '#969ca5', type: 'dashed' } },
      valueFormatter: (v) => v + ' ' + unit.value,
    },
    xAxis: {
      type: 'category', boundaryGap: false,
      data: points.value.map((p) => time(p.time)),
      axisLine: { lineStyle: { color: c.dark ? '#474a50' : '#dfe1e5' } },
      axisTick: { show: false },
      axisLabel: {
        interval: tickGap(range.value === 7 ? 7 : 6),
        color: c.dark ? '#a5abb4' : '#727985', hideOverlap: true, showMaxLabel: true, margin: 11,
        formatter: (label) => range.value === 7 ? label.slice(5, 10) : label.slice(11),
      },
    },
    yAxis: {
      type: 'value', min: 0,
      ...(network.value ? { splitNumber: 4, minInterval: 1 } : { max: 100, interval: 25 }),
      axisLabel: { color: c.dark ? '#a5abb4' : '#727985', margin: 10 },
      splitLine: { lineStyle: { color: c.dark ? '#37393d' : '#e1e4e8', type: 'dashed' } },
    },
    series: ['a', 'b'].map((key, index) => ({
      name: labels.value[index], type: 'line', showSymbol: false, symbol: 'circle', symbolSize: 7,
      smooth: 0.18, smoothMonotone: 'x', lineStyle: { width: 2.2 },
      areaStyle: {
        color: { type: 'linear', x: 0, y: 0, x2: 0, y2: 1, colorStops: [
          { offset: 0, color: colors.value[index] + (index ? '2e' : '53') },
          { offset: 1, color: colors.value[index] + '02' },
        ] },
      },
      data: points.value.map((point) => point[key]),
    })),
  },
  media: [
    { query: { maxWidth: 450 }, option: { xAxis: { axisLabel: { interval: tickGap(3) } } } },
    { option: { xAxis: { axisLabel: { interval: tickGap(range.value === 7 ? 7 : 6) } } } },
  ],
}))
</script>
<template>
  <article class="panel monitor">
    <div class="sectionHead">
      <h2>{{ item ? '性能监控' : '资源监控' }}</h2>
      <t-select v-model="mode" size="small" :options="[
        { value: 'network', label: '公网带宽' },
        { value: 'util', label: item?.type === 'gpu' ? 'GPU / 内存' : 'CPU / 内存' },
      ]" />
      <t-radio-group v-model="range" class="periods" theme="button" variant="default-filled" size="small" :options="periods" />
    </div>
    <div v-if="state !== 'ready'" class="empty">
      {{ state === 'loading' ? '加载中…' : state === 'error' ? '监控数据加载失败' : '暂无监控数据' }}
      <button class="link" v-if="state === 'error'" @click="c.refresh(false)">重新加载</button>
    </div>
    <template v-else>
      <div class="legend">
        <span v-for="(key, i) in ['a', 'b']" :key="key">
          <i :style="{ background: colors[i] }" />{{ labels[i] }} <b>{{ last[key] }}</b> {{ unit }}
        </span>
      </div>
      <DataChart class="plot" :label="'资源监控趋势，' + summary" :option="option" />
    </template>
  </article>
</template>
