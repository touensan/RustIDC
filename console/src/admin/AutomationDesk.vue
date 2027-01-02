<script setup>
import { computed, inject, ref, watch } from 'vue'
import { api } from '../api'
import { time } from './model'
import SectionTabs from '../SectionTabs.vue'
import ChoiceMenu from '../ChoiceMenu.vue'
import Pager from '../Pager.vue'
import {useView} from '../viewMode'
import { OperatorFields, useVerification } from './StaffDesk.vue'

const operatorMfaEnabled=inject('operatorMfaEnabled',ref(false))
const props = defineProps({manage:Boolean, read:Boolean, initial:String, updated:Number})
const tab = ref(props.initial === 'pending' ? 2 : 0)
const tasks = ref([]), runs = ref([]), pending = ref(0), policy = ref(null), days = ref('')
const every = s => s % 86400 ? s % 3600 ? s % 60 ? s + ' 秒' : s / 60 + ' 分钟' : s / 3600 + ' 小时' : s / 86400 + ' 天'
const error = ref(''), notice = ref(''), loading = ref(false), writing = ref(false)
const busy = computed(() => loading.value || writing.value)
const verification = useVerification()
const view = useView('card'), marks = {good:'good',danger:'bad'}
const labels = {ok:'成功',success:'成功',failed:'失败',idle:'未运行',running:'执行中',skipped:'已跳过',
  pending:'待审核',approved:'已批准',executed:'已执行',withdrawn:'已撤回',rejected:'已驳回'}
const tone = key => ['ok','success','approved','executed'].includes(key) ? 'good' :
  ['failed','rejected'].includes(key) ? 'danger' : ''
const total = field => tasks.value.reduce((sum,t) => sum + t[field],0)
const metrics = computed(() => [['启用任务数',tasks.value.filter(t=>t.enabled).length],
  ['总执行次数',total('runCount')],['累计失败次数',total('failCount')],['待复核回收实例',pending.value]])
const statuses = [{id:'',label:'全部状态'},...['pending','approved','rejected','withdrawn','executed'].map(id=>({id,label:labels[id]}))]
const status = ref('pending'), rows = ref([]), page = ref(1), size = ref(10)
const runPage = ref(1), runSize = ref(10)
const review = ref(null), note = ref('')
let version = 0
async function load() {
  const request = ++version
  loading.value = true
  error.value = ''
  try {
    if (tab.value === 2) {
      const result = await api('/admin/cancellations/query',{status:status.value})
      if (request !== version) return
      rows.value = result.items
      page.value = Math.min(page.value,Math.max(1,Math.ceil(rows.value.length/size.value)))
    } else {
      const result = await api('/admin/automation/tasks')
      if (request !== version) return
      tasks.value = result.tasks
      runs.value = result.runs
      pending.value = result.reclaimPendingCount
      policy.value = result.policy
      days.value = result.policy.reminderDays.join(', ')
      verification.reset(operatorMfaEnabled.value)
    }
  } catch(e) { if (request === version) error.value = e.message }
  finally { if (request === version) loading.value = false }
}
watch(status,()=>{ page.value=1;rows.value=[];review.value=null;load() })
watch(tab,()=>{
  review.value=null
  notice.value=error.value=''
  verification.reset(operatorMfaEnabled.value)
  if (tab.value===2 || !policy.value) load()
})
watch(()=>props.updated,()=>{ if (!writing.value) load() },{immediate:true})
async function submit(path,body) {
  if (!props.manage || busy.value) return
  writing.value=true
  error.value=notice.value=''
  try {
    const result = await api('/admin/'+path,body)
    review.value=null
    await load()
    if (result.status==='failed') error.value=result.errorDetail||result.message
    else notice.value=result.message||labels[result.status]
  } catch(e) {
    if(path==='automation/policy' && body.policy.autoReclaimEnabled) verification.failed(e)
    else error.value=e.message
  }
  finally { writing.value=false }
}
function taskAction(task,action,enabled) {
  submit('automation/tasks/'+encodeURIComponent(task.code)+'/'+action,action==='toggle'?{enabled}:{})
}
function savePolicy() {
  const reminderDays=days.value.trim()?days.value.split(/[,，]/).map(Number):[]
  if (reminderDays.length>8 || reminderDays.some(n=>!Number.isInteger(n)||n<1||n>90)) {
    error.value='请输入最多 8 个 1 至 90 的整数，使用逗号分隔。'
    return
  }
  const body={policy:{...policy.value,reminderDays}}
  if (policy.value.autoReclaimEnabled) Object.assign(body,verification.payload())
  verification.reset(operatorMfaEnabled.value)
  submit('automation/policy',body)
}
function startReview(row,action) {
  review.value={id:row.id,action}
  note.value=error.value=notice.value=''
}
function confirmReview() {
  const {id,action}=review.value
  submit('cancellations/'+encodeURIComponent(id)+'/review',{action,adminNote:note.value})
}
</script>

<template>
  <article class="panel automation">
    <SectionTabs v-model="tab" :items="['定时任务中心','到期与回收策略','退订申请审核']"/>
    <div v-if="error" class="danger" role="alert">{{error}} <button class="link" :disabled="busy" @click="load">刷新核对</button></div>
    <p v-if="notice" role="status" class="good">{{notice}}</p>
    <p v-if="!manage">当前账号仅可查看。</p>
    <p v-if="loading" role="status">正在读取…</p>
    <template v-if="tab===0 && policy">
      <div class="metrics">
        <div v-for="([label,value],i) in metrics" :key="label">{{label}}<strong :class="i>=2&&value?'danger':i===0?'good':''">{{value}}</strong>
          <a v-if="i===3&&value&&read" class="link" href="#/admin/instances?state=已暂停">查看已暂停实例</a>
        </div>
      </div>
      <div class="line"><h2>定时任务</h2><ViewSwitch v-model="view"/></div>
      <div class="tableWrap taskRows" :data-view="view"><table class="rows">
        <thead><tr><th>任务</th><th>执行周期</th><th>上次运行</th><th>上次耗时</th><th>下次计划</th><th>上次结果</th><th>启用</th><th v-if="manage">操作</th></tr></thead>
        <tbody><tr v-for="t in tasks" :key="t.code">
          <td class="cellTitle">{{t.name}}<small>{{t.description}}</small><small v-if="t.lastError" class="danger">{{t.lastError}}</small></td>
          <td data-label="执行周期">{{every(t.intervalSecs)}}</td>
          <td data-label="上次运行">{{time(t.lastRunAt)}}</td>
          <td data-label="上次耗时">{{t.lastRunAt?t.lastDurationMs+' ms':'—'}}</td>
          <td data-label="下次计划">{{t.enabled?time(t.nextRunAt):'已停用'}}</td>
          <td class="cellState"><span class="mark" :class="marks[tone(t.lastStatus)]">{{labels[t.lastStatus]||'未运行'}}</span></td>
          <td data-label="启用"><t-switch :value="t.enabled" :aria-label="t.name" :disabled="busy||!manage" @change="taskAction(t,'toggle',$event)"/></td>
          <td v-if="manage" class="cellActs"><button class="link" :disabled="busy||t.lastStatus==='running'" @click="taskAction(t,'run')">立即执行</button></td>
        </tr></tbody></table></div>
      <h2>最近执行记录</h2>
      <Pager v-model:page="runPage" v-model:size="runSize" :total="runs.length" compact>
        <p v-if="!runs.length">暂无执行记录</p>
        <div v-else class="tableWrap" :data-view="view"><table class="rows">
          <thead><tr><th>任务 / 开始时间</th><th>触发方式</th><th>耗时</th><th>处理 / 失败</th><th>执行摘要</th><th>状态</th></tr></thead>
          <tbody><tr v-for="run in runs.slice((runPage-1)*runSize,runPage*runSize)" :key="run.id">
            <td class="cellTitle">{{tasks.find(t=>t.code===run.taskCode)?.name||run.taskCode}}<small>{{time(run.startedAt)}}</small></td>
            <td data-label="触发方式">{{run.triggerBy==='cron'?'定时':'手动'}}</td>
            <td data-label="耗时">{{run.durationMs}} ms</td>
            <td data-label="处理 / 失败">{{run.processed}} / {{run.failed}}</td>
            <td data-label="执行摘要"><div>{{run.summary||'—'}}<small v-if="run.errorDetail" class="danger">{{run.errorDetail}}</small></div></td>
            <td class="cellState"><span class="mark" :class="marks[tone(run.status)]">{{labels[run.status]||run.status}}</span></td>
          </tr></tbody>
        </table></div>
      </Pager>
    </template>
    <form v-else-if="tab===1 && policy" @submit.prevent="savePolicy">
      <fieldset :disabled="busy||!manage">
        <h2>到期提醒与宽限期</h2>
        <label>多阶段到期提醒天数<input v-model="days" placeholder="15, 7, 3, 1"/></label>
        <p>提前 1 至 90 天提醒，最多 8 个阶段。留空关闭提醒。</p>
        <label>宽限天数（0 至 30）<input type="number" v-model.number="policy.graceDays" required min="0" max="30"/></label>
        <label>暂停后回收观察天数（1 至 90）<input type="number" v-model.number="policy.reclaimAfterDays" required min="1" max="90"/></label>
        <label class="line">到期自动暂停<t-switch v-model="policy.autoSuspendEnabled" :disabled="busy||!manage"/></label>
        <label class="line">自动回收终止<t-switch v-model="policy.autoReclaimEnabled" :disabled="busy||!manage" @change="verification.reset(operatorMfaEnabled)"/></label>
        <p class="danger">开启自动回收后无法撤销回收操作。请验证密码。关闭时超期实例仅转入人工待回收队列！</p>
        <OperatorFields v-if="manage&&policy.autoReclaimEnabled" :verification="verification"/>
        <t-button v-if="manage" type="submit" :loading="writing">保存策略</t-button>
      </fieldset>
    </form>
    <template v-else-if="tab===2">
      <div class="line"><h2>退订申请</h2>
        <ChoiceMenu v-model="status" label="审核状态" :choices="statuses" :disabled="busy" v-slot="{item}">{{item.label}}</ChoiceMenu>
      </div>
      <Pager v-model:page="page" v-model:size="size" :total="rows.length" :disabled="busy" compact @turn="review=null">
        <p v-if="!rows.length&&!loading&&!error">暂无符合条件的退订申请</p>
        <section v-for="row in rows.slice((page-1)*size,page*size)" :key="row.id">
          <div class="line"><h3>{{row.mode==='immediate'?'立即退订':'到期退订'}} · {{row.id}}</h3>
            <span class="pill" :class="tone(row.status)">{{labels[row.status]||row.status}}</span>
          </div>
          <p>实例 {{row.instanceId}}　客户 {{row.uid}}　生效时间 {{time(row.effectiveAt)}}</p>
          <div>退订原因　{{row.reason}}</div>
          <p v-if="row.adminNote">审核备注　{{row.adminNote}}</p>
          <template v-if="manage&&row.status==='pending'">
            <form v-if="review?.id===row.id" @submit.prevent="confirmReview">
              <p v-if="review.action==='approve'" class="danger">{{row.mode==='immediate'?'批准后立即终止实例，操作不可逆。':'批准后将在生效时间终止实例。'}}</p>
              <input v-model.trim="note" maxlength="300" aria-label="审核备注" placeholder="审核备注（选填）"/>
              <div class="line"><button type="button" :disabled="busy" @click="review=null">取消</button>
                <t-button type="submit" :loading="writing" :disabled="busy">确认{{review.action==='approve'?'批准':'驳回'}}</t-button>
              </div>
            </form>
            <div v-else class="buttons">
              <t-button :disabled="busy" @click="startReview(row,'approve')">批准</t-button>
              <t-button variant="outline" theme="danger" :disabled="busy" @click="startReview(row,'reject')">驳回</t-button>
            </div>
          </template>
        </section>
      </Pager>
    </template>
  </article>
</template>

<style scoped>
.automation{--red:#d54941;--green:var(--mint-solid,#007c70);min-width:0;overflow-wrap:anywhere;line-height:1.55}
:global(:root[theme-mode="dark"] .automation){--red:#f87171;--green:var(--mint,#39C5BB)}
h2,h3,p{margin:0}
h2{font-size:17px}
h3{font-size:15px}
p,.metrics,.pill{color:var(--sub);font-size:13px}
.automation .danger{color:var(--red)}
.automation .good{color:var(--green)}
.metrics,form,fieldset,section{display:grid;gap:12px;min-width:0}
.metrics{grid-template-columns:repeat(4,minmax(0,1fr));margin:12px 0}
.metrics div,.pill{background:var(--soft);border-radius:12px;padding:12px}
.automation :deep(.t-switch.t-is-checked){background:var(--green)}
.automation :deep(.t-button--theme-primary:not(.t-is-disabled)){background:var(--green);border-color:var(--green);color:var(--surface)}
.automation :deep(.t-button--theme-danger:not(.t-is-disabled)){color:var(--red);border-color:var(--red)}
.metrics strong{display:block;color:var(--ink);font-size:24px}
.taskRows{margin:10px 0 22px}
section{grid-template-columns:minmax(0,1fr);padding:16px;border:1px solid var(--edge);border-radius:14px;gap:9px}
.automation :deep(.pageRows)>section+section{margin-top:10px}
.line,.buttons{display:flex;align-items:center;gap:10px;justify-content:space-between;flex-wrap:wrap}
.buttons{justify-content:flex-start}
.line>*{min-width:0}
.line :deep(.choiceMenu){width:146px}
.pill{padding:3px 10px;border-radius:20px}
fieldset{border:0;padding:0;margin:0;max-width:620px;grid-template-columns:minmax(0,1fr)}
input{width:100%;min-width:0;border:1px solid var(--stroke);border-radius:9px;padding:10px;background:var(--surface);color:var(--ink);margin-top:5px;font-size:16px}
@media(max-width:740px){
  .automation :deep(.sectionTabs button){flex:1 1 0;white-space:normal;font-size:12px;padding-inline:2px}
  .metrics{grid-template-columns:repeat(2,minmax(0,1fr));gap:8px}
  .metrics div,section{padding:10px}
}
</style>
