<script setup>
import {computed} from 'vue'
const props=defineProps({row:Object,task:String,preview:Boolean})
const service={Pending:'待开通',Active:'已激活',Cancelled:'已取消',Fraud:'风控异常',Deleted:'已删除',Suspended:'已暂停',Completed:'已完成',Terminated:'已终止'}
const power={on:'运行中',off:'已关机',waiting:'等待开机',wait_reboot:'等待重启',wait:'等待中',suspend:'已暂停',cold_migrate:'冷迁移中',hot_migrate:'热迁移中',process:'处理中',unknown:'电源未知'}
const actions={start:'开机',stop:'关机',reboot:'重启',reset:'重置密码',ssh:'更换密钥'}
const labels=computed(()=>{
  const r=props.row
  const base=service[r.status]||power[r.status]||r.status||'未知'
  const result=[base]
  if(props.task)result.push(props.preview?actions[props.task]+'中':'正在提交'+actions[props.task])
  else if(r.awaiting)result.push((actions[r.awaiting]||'操作')+'待核对')
  else if(base==='已激活'&&r.powerStatus)result.push(power[r.powerStatus]||power.unknown)
  return result
})
function tone(label){
  if(['已激活','运行中','已完成'].includes(label))return 'healthy'
  if(/暂停|待核对|待审核|待开通/.test(label))return 'pending'
  if(/异常|失败|故障/.test(label))return 'fault'
  return /中$|^正在|^等待/.test(label)?'working':'idle'
}
</script>
<template>
  <span class="instanceStatus" role="status" aria-live="polite">
    <span v-for="label in labels" :key="label" :class="tone(label)"><i aria-hidden="true"/>{{label}}</span>
  </span>
</template>
<style scoped>
.instanceStatus{display:inline-flex;flex-wrap:wrap;align-items:center;gap:4px 6px;vertical-align:middle}
.instanceStatus>span{display:inline-flex;align-items:center;gap:6px;white-space:nowrap;font-size:12px;line-height:20px;padding:2px 9px;border-radius:20px;background:color-mix(in srgb,currentColor 9%,var(--surface));color:var(--sub);animation:state-in .32s ease-out}
.instanceStatus .healthy{color:var(--td-success-color)}
.instanceStatus .pending{color:var(--td-warning-color-7)}
.instanceStatus .fault{color:var(--td-error-color)}
.instanceStatus .working{color:var(--choice-accent)}
i{display:block;width:7px;height:7px;border-radius:50%;background:currentColor}
.working i{width:12px;height:12px;background:none;border:2px solid currentColor;border-right-color:transparent;animation:rotate-status .75s linear infinite}
.healthy i{animation:confirm-status .65s ease-out}
@keyframes rotate-status{to{transform:rotate(360deg)}}
@keyframes confirm-status{from{box-shadow:0 0 0 0 currentColor}to{box-shadow:0 0 0 6px transparent}}
@keyframes state-in{from{opacity:.5;transform:translateY(3px)}}
@media(prefers-reduced-motion:reduce){.instanceStatus>span,.instanceStatus i{animation:none}}
</style>
