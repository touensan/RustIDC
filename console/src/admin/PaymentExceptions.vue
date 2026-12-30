<script setup>
import {computed,onMounted,ref,watch} from 'vue'
import {api,uuid} from '../api'
import {money,time} from './model'
import {OperatorFields,useVerification} from './StaffDesk.vue'
import SectionTabs from '../SectionTabs.vue'
import Pager from '../Pager.vue'

const base='/admin/payments'
const bar=ref(),number=ref(''),comparison=ref(null),queryError=ref(''),querying=ref(false)
async function query(id){
  if(querying.value||!id.trim())return
  number.value=id.trim()
  comparison.value=null
  queryError.value=''
  querying.value=true
  bar.value?.scrollIntoView({block:'start'})
  try{comparison.value=await api(base+'/query/'+encodeURIComponent(number.value),{})}
  catch(e){queryError.value=e.message}
  finally{querying.value=false}
}
const tab=ref(0),search=ref(''),keyword=ref(''),page=ref(1),size=ref(10)
const result=ref({}),error=ref(''),loading=ref(false),notice=ref('')
let seq=0
async function refresh(){
  const token=++seq
  loading.value=true
  error.value=''
  try{
    const rows=await api(base+'/exceptions',{status:tab.value?'':'open',q:keyword.value,page:page.value,size:size.value})
    if(token!==seq)return
    if(!rows.items.length&&page.value>1){
      page.value=Math.max(1,Math.ceil(rows.total/size.value))
      return refresh()
    }
    result.value=rows
  }catch(e){if(token===seq){error.value=e.message;result.value={}}}
  finally{if(token===seq)loading.value=false}
}
function filter(){
  page.value=1
  keyword.value=search.value.trim()
  notice.value=''
  refresh()
}
watch(tab,filter)
onMounted(refresh)

const verification=useVerification()
const selected=ref(null),action=ref(''),note=ref(''),busy=ref(false)
const title=computed(()=>action.value==='compensate'?'补单入账':'核实关闭')
let intent
function open(row,decision){
  if(busy.value||row.status!=='open')return
  selected.value=row
  action.value=decision
  note.value=''
  verification.reset()
  intent=null
}
function close(){
  if(busy.value)return
  selected.value=null
  verification.reset()
}
async function resolve(){
  if(busy.value||!selected.value)return
  const resolutionNote=note.value.trim()
  if(!resolutionNote)return verification.state.error='请填写核实依据及处理说明'
  if(intent?.resolutionNote!==resolutionNote)intent={resolutionNote,key:uuid()}
  busy.value=true
  verification.state.error=''
  try{
    const row=selected.value
    await api(base+'/exceptions/'+encodeURIComponent(row.id)+'/resolve',
      {action:action.value,resolutionNote,...verification.payload()},'POST',intent.key)
    notice.value='异常 '+row.id+' 已完成'+title.value
    if(action.value==='compensate'&&comparison.value?.local.outTradeNo===row.outTradeNo)comparison.value=null
    busy.value=false
    close()
    await refresh()
  }catch(e){
    if(e.status&&e.status<500)intent=null
    verification.failed(e)
  }finally{busy.value=false}
}
</script>
<template>
  <article ref="bar" class="panel payDesk">
    <h2>主动查单对账</h2>
    <form class="filters" @submit.prevent="query(number)">
      <t-input v-model="number" placeholder="商户单号 (outTradeNo)" aria-label="商户单号" :disabled="querying" clearable/>
      <t-button type="submit" :disabled="!number.trim()" :loading="querying">向网关查单</t-button>
    </form>
    <p v-if="queryError" role="alert">{{queryError}}</p>
    <section v-if="comparison" aria-live="polite">
      <div class="line"><strong>{{comparison.local.outTradeNo}}</strong>
        <span class="badge" :class="comparison.remoteError?'':comparison.discrepancy?'red':'good'">
          {{comparison.remoteError?'暂无法比对':comparison.discrepancy?'存在差异':'账实一致'}}
        </span>
      </div>
      <div class="compare">
        <div><b>本地单据 · {{comparison.local.paid?'已支付':'未支付'}}</b>
          <p>单据金额 {{money(comparison.local.amount)}}　应收 {{money(comparison.local.gatewayAmount)}}</p>
          流水号 {{comparison.local.tradeNo||'—'}}
        </div>
        <div><b>远端网关</b>
          <p v-if="comparison.remoteError" class="red">{{comparison.remoteError}}，请稍后重新查单。</p>
          <template v-else-if="comparison.remote">
            · {{comparison.remote.paid?'已支付':comparison.remote.code===1&&comparison.remote.status===0?'未支付':'状态未知'}}
            <p>网关金额 {{comparison.remote.money==null?'—':'¥'+comparison.remote.money}}</p>
            流水号 {{comparison.remote.tradeNo||'—'}}
          </template>
        </div>
      </div>
    </section>
  </article>
  <article class="panel payDesk">
    <div class="line"><h2>支付回调异常队列</h2><span v-if="result.openCount!=null" class="badge">待处理 {{result.openCount}}</span></div>
    <SectionTabs v-model="tab" :items="['待处理异常','全部异常记录']"/>
    <form class="filters" @submit.prevent="filter">
      <t-input v-model="search" :maxlength="300" placeholder="搜索单号、渠道或失败原因" aria-label="搜索异常" clearable/>
      <t-button type="submit" theme="default" :loading="loading">搜索</t-button>
    </form>
    <p v-if="notice" role="status" class="good">{{notice}}</p>
    <p v-if="error" role="alert">{{error}}</p>
    <Pager v-model:page="page" v-model:size="size" :total="result.total||0" :disabled="loading" @turn="refresh">
      <div v-for="row in result.items" :key="row.id" class="entry">
        <div><span class="badge" :class="row.status==='open'?'red':'good'">{{row.status==='open'?'待处理':'已处理'}}</span>
          <p>异常 {{row.id}}</p>{{time(row.created)}}
        </div>
        <div><b>{{row.channel||'未知渠道'}} · {{money(row.amountFen)}}</b>
          <p>商户单号 {{row.outTradeNo||'—'}}</p>流水号 {{row.tradeNo||'—'}}<p>订单 {{row.orderId||'—'}}</p>
        </div>
        <div><b class="red">{{row.reason||'未知原因'}}</b><p v-if="row.resolutionNote">处理说明 {{row.resolutionNote}}</p></div>
        <div class="buttons">
          <t-button theme="default" size="small" :disabled="!row.outTradeNo||querying||loading" @click="query(row.outTradeNo)">查单核验</t-button>
          <template v-if="row.status==='open'">
            <t-button size="small" :disabled="!row.outTradeNo||loading||querying" @click="open(row,'compensate')">补单入账</t-button>
            <t-button size="small" theme="default" :disabled="loading||querying" @click="open(row,'dismiss')">核实关闭</t-button>
          </template>
        </div>
      </div>
      <p v-if="!error&&!result.items?.length" class="empty">{{loading?'正在读取…':'暂无符合条件的异常'}}</p>
    </Pager>
  </article>
  <t-dialog v-if="selected" visible :header="title" width="min(500px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="close">
    <form class="payDesk resolve" @submit.prevent="resolve">
      <div>异常 {{selected.id}}<p>商户单号 {{selected.outTradeNo||'—'}} · {{money(selected.amountFen)}}</p></div>
      <p class="red">{{action==='compensate'?'网关复核通过后将入账，请确认交易和金额。':'关闭后不执行入账，请确认无需补单。'}}</p>
      <label>处理说明<t-textarea v-model="note" :disabled="busy" :maxlength="300" placeholder="填写核实依据和处理结果"/></label>
      <OperatorFields :verification="verification"/>
      <div class="buttons"><t-button type="button" theme="default" :disabled="busy" @click="close">取消</t-button>
        <t-button type="submit" :loading="busy">确认{{title}}</t-button></div>
    </form>
  </t-dialog>
</template>
<style scoped>
.payDesk{--danger:#d54941;--ok:var(--mint-solid,#007c70);min-width:0;overflow-wrap:anywhere;scroll-margin-top:80px}
:root[theme-mode="dark"] .payDesk{--danger:#f87171;--ok:var(--mint,#39C5BB)}
.filters,.line,.buttons{display:flex;flex-wrap:wrap;align-items:center;gap:10px}
.line{justify-content:space-between;margin-bottom:12px}
.filters{margin:14px 0}
.filters>:first-child{min-width:0;flex:1 1 155px}
.compare,.entry,.resolve{display:grid;gap:14px;line-height:1.65}
.compare{grid-template-columns:repeat(2,minmax(0,1fr))}
.compare>div,.badge{background:var(--soft);border-radius:10px;padding:14px;color:var(--sub)}
.badge{display:inline-block;border-radius:20px;padding:2px 10px;font-size:12px}
.entry{grid-template-columns:1fr 1.4fr 1fr 88px;padding:16px 0;border-top:1px solid var(--stroke);color:var(--sub);font-size:13px}
.entry>*,.resolve>*{min-width:0}
.buttons{justify-content:flex-end;align-content:start}
.empty{padding:30px 0;color:var(--sub);text-align:center}
.payDesk b,.resolve{color:var(--ink)}
.payDesk .red,.payDesk [role=alert]{color:var(--danger)}
.payDesk .good{color:var(--ok)}
.resolve{grid-template-columns:minmax(0,1fr);max-height:70dvh;overflow:auto;padding:2px}
@media(max-width:900px){.entry{grid-template-columns:repeat(2,minmax(0,1fr))}.entry>:nth-child(n+3){grid-column:1/-1}}
@media(max-width:560px){.compare,.entry{grid-template-columns:minmax(0,1fr);gap:10px}.buttons{gap:6px}}
.payDesk{--td-brand-color:var(--mint-solid,#007c70);--td-brand-color-hover:var(--mint-solid,#007c70);--action-text:white}
:root[theme-mode="dark"] .payDesk{--td-brand-color:var(--mint,#39C5BB);--td-brand-color-hover:var(--mint,#39C5BB);--action-text:var(--surface)}
</style>
