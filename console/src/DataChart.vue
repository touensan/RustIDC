<script setup>
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { init, use } from 'echarts/core'
import { LineChart, PieChart } from 'echarts/charts'
import { GridComponent, TooltipComponent } from 'echarts/components'
import { CanvasRenderer } from 'echarts/renderers'

use([LineChart, PieChart, GridComponent, TooltipComponent, CanvasRenderer])
const props = defineProps({ option: { type: Object, required: true }, label: String })
const host = ref(null)
let chart, observer
function render() {
  chart?.setOption(props.option, { notMerge: true })
}
watch(() => props.option, render)
onMounted(() => {
  observer = new ResizeObserver(() => {
    if (!host.value?.clientWidth || !host.value.clientHeight) return
    if (chart) return chart.resize()
    chart = init(host.value)
    render()
  })
  observer.observe(host.value)
})
onBeforeUnmount(() => {
  observer?.disconnect()
  chart?.dispose()
  chart = null
})
</script>
<template>
  <div ref="host" role="img" :aria-label="label" />
</template>
