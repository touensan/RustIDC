<script setup>
import {computed,ref,onMounted} from 'vue'
import {api} from '../api'
import {units,money,time} from './model'
import {useVerification,OperatorFields} from './StaffDesk.vue'
const imported=ref(),config=ref(),draft=ref(),busy=ref(false),error=ref('')
const verify=useVerification()
const url='/admin/rain/trial'
onMounted(async()=>{try{config.value=await api(url)}catch(e){error.value=e.message}})
// A limit of this size was entered to mean unlimited.
const limit=(n,show)=>n>=1e9?'不限':show(n||0)
const warnings=computed(()=>{
  const c=config.value||{},f=c.shelf||{}
  return [
    !c.siteAllowed&&'本机尚未授权采购，可先配置规则。',
    c.renewBlocked&&'售后异常，已暂停新接单。请核对上游状态后再重新开启。',
    c.keyError&&'实名密钥异常，请恢复原密钥后再试。',
    c.pending&&'订单 '+c.pending+' 未完成，暂不发送其他开通请求。',
    c.mysqlSupported===false&&'自动开通要求 MySQL 5.7 或更高版本，请升级数据库。',
    f.auth?.blocked&&f.auth.message+'。修复后请测试连接。',
    f.warning?.message, f.result?.soldAlert&&'缺货占比偏高，请检查库存。',
    ...(c.alerts||[]).map(a=>a.oid+' · '+a.notice),
  ].filter(Boolean)
})
async function refresh(){
  try{
    config.value=await api(url)
    if(!config.value.shelf?.running)imported.value=config.value.shelf?.result
  }catch(e){error.value=e.message}
}
function editRules(){
  verify.reset()
  const c=config.value.rules

  draft.value={editTiers:true,syncEnabled:c?.syncEnabled===true,stockMinutes:String(c?.stockMinutes??10),quoteMinutes:String(c?.quoteMinutes??360),quoteGapMs:String(c?.quoteGapMs??600),gatewayLimit:String(c?.gatewayLimit??5),firstDayGB:String(c?.firstDayGB??30),soldPercent:String(c?.soldPercent??75),dropPercent:String(c?.dropPercent??30),markup:String((c?.markupBps??0)/100),unverifiedLimit:String(c?.unverifiedLimit??3),identityNote:c?.identityNote||'本站未强制实名认证',blockedWords:(c?.blockedWords||[]).join('、'),source:c?.source||"",date:c?.date||new Date().toISOString().slice(0,10),regions:(c?.regions||[]).map(r=>({...r,requireKyc:r.requireKyc!==false})),enabled:false,margin:String((c?.reserveBps??0)/100),ratio:String((c?.ratioBps??20000)/10000),minimum:String((c?.minimumFen??0)/100),tolerance:String((c?.toleranceFen??0)/100)}
}
function edit(enabled){
  verify.reset()
  const c=config.value
  draft.value={enabled,funding:c.funding||"prepaid",gapFen:String((c.gapFen||0)/100),gapCount:String(c.gapCount||""),renewEnabled:!!c.renewEnabled,renewFen:String((c.renewFen||0)/100),renewCount:String(c.renewCount||''),observeMinutes:String(c.observeMinutes||180),daily:String((c.dailyFen||0)/100),count:String(c.dailyCount||'')}
}
async function submit(){
  if(busy.value)return
  const d=draft.value
  busy.value=true
  try{
    if(d.action){
      imported.value=await api(url,{action:d.action,confirmDrop:d.confirmDrop,...verify.payload()})
    }else if(d.editTiers){
      await api(url,{enabled:false,editTiers:true,syncEnabled:d.syncEnabled,stockMinutes:Number(d.stockMinutes),quoteMinutes:Number(d.quoteMinutes),quoteGapMs:Number(d.quoteGapMs),gatewayLimit:Number(d.gatewayLimit),firstDayGB:Number(d.firstDayGB),soldPercent:Number(d.soldPercent),dropPercent:Number(d.dropPercent),markupBps:units(d.markup),unverifiedLimit:Number(d.unverifiedLimit),identityNote:d.identityNote,blockedWords:d.blockedWords.split(/[、,，\s]+/).filter(Boolean),source:d.source,date:d.date,regions:d.regions,ratioBps:Math.round(Number(d.ratio)*10000),minimumFen:units(d.minimum),toleranceFen:units(d.tolerance),reserveBps:units(d.margin),...verify.payload()})
    }else await api(url,{enabled:d.enabled,funding:d.funding,gapFen:d.funding==="rolling"?units(d.gapFen):0,gapCount:Number(d.gapCount),renewEnabled:d.renewEnabled,renewFen:d.renewEnabled?units(d.renewFen):0,renewCount:Number(d.renewCount),observeMinutes:Number(d.observeMinutes),dailyFen:units(d.daily),dailyCount:Number(d.count),...verify.payload()})
    config.value=await api(url)
    draft.value=null
  }catch(e){verify.failed(e)}finally{busy.value=false}
}
</script>
<template>
<section v-if="config||error" class="panel autoOpen">
<header><div><h2>自动开通与同步</h2><p v-if="config">{{config.pending?'有订单待查证，已暂停':config.enabled?(config.acceptOrders?'已开启，客户付款后自动开通':'已开启，暂停接新单'):'已关闭'}}<template v-if="config.shelf?.checked"> · 最近同步 {{time(config.shelf.checked)}}，在架 {{config.shelf.result.listed}} 款，缺货 {{config.shelf.result.empty}} 款</template></p></div>
<div v-if="config" class="ops-actions">
<t-button theme="default" variant="outline" @click="verify.reset();draft={action:'full',confirmDrop:false}">立即同步</t-button>
<t-button theme="default" variant="outline" @click="editRules">售后规则</t-button>
<t-button :theme="config.enabled?'danger':'primary'" :variant="config.enabled?'outline':'base'" :disabled="!config.enabled&&config.mysqlSupported===false" @click="edit(!config.enabled)">{{config.enabled?'停止自动开通':'设置并开启'}}</t-button>
</div></header>
<template v-if="config">
<div v-if="warnings.length" class="notes" role="alert"><p v-for="w in warnings" :key="w">{{w}}</p></div>
<div v-if="config.shelf?.running||imported?.queued" class="notes calm">正在后台同步。<button class="link" @click="refresh">刷新进度</button></div>
<section v-if="config.plan?.count" class="fund">
<dl><div><dt>待充值</dt><dd>{{config.plan.gap?money(config.plan.gap):'无缺口'}}</dd></div><div><dt>涉及订单</dt><dd>{{config.plan.count}} 台</dd></div><div><dt>上游余额</dt><dd>{{money(config.plan.balance)}}</dd></div><div><dt>最晚充值时间</dt><dd>{{config.plan.deadline?time(config.plan.deadline):'暂无'}}</dd></div></dl>
<details><summary>查看订单</summary>
<p>未扣开通款 {{money(config.plan.unpaid)}}，已到账待充值 {{money(config.plan.received)}}，赠送或未核实 {{money(config.plan.other)}}。核对时间 {{time(config.plan.checked)}}。</p>
<p v-for="x in config.plan.orders" :key="x.oid">{{x.deadline?time(x.deadline):'待交付'}} · {{x.oid}} · {{x.confirmedEarly?'客户已提前确认，待续费 · ':''}}{{x.estimate?'预估':'续费报价'}} {{money(x.due)}} · 缺 {{money(x.gap)}} · {{x.stage==='held'?'待扣款':x.cash===x.amount?'资金已到账':x.cash?'部分赠送或未核实':'赠送或未核实'}}</p>
<p>逾期未充值可能停机，且不保证能恢复。因本站延误停机，请全额退款或补偿。</p></details>
</section>
<details><summary>运行详情</summary>
<p>仅处理支持试用的售后期订单。同一雨云账号只应在一个站点开通采购。</p>
<p v-if="config.renewEnabled&&config.enabled">原机转正每天最多 {{limit(config.renewCount,n=>n+' 台')}}，合计 {{limit(config.renewFen,money)}}。</p>
<p v-if="config.shelf?.rpm">接口每分钟最多 {{config.shelf.rpm}} 次，目录报价最多使用一半额度。近一小时 HTTP 444 共 {{config.shelf.recent444||0}} 次。</p>
<p v-for="(n,reason) in config.shelf?.result?.skipped" :key="reason">{{reason}}，跳过 {{n}} 款。</p>
<p v-if="config.shelf?.result?.pending?.length">等待刷新 {{config.shelf.result.pending.length}} 款，新商品暂不上架，已售商品保留之前的价格。</p>
<p v-for="r in config.earlyReceipts" :key="r.oid">{{r.oid}} · 客户已提前确认，待续费 · 最晚 {{time(r.deadline)}}</p>
<p v-for="(r,i) in config.shelf?.responses" :key="i">{{time(r.at)}} · {{r.plan||''}} {{r.scene}} · HTTP {{r.http||'无响应'}} · 业务码 {{r.code??'无'}}</p>
<p v-for="d in imported?.deviations" :key="d.pid">{{d.pid}} 实时报价或库存与导入记录不一致。当前库存 {{d.current.stock}}，开通成本 {{money(d.current.trial)}}，月成本 {{money(d.current.regular)}}，月售价 {{money(d.current.public)}}。</p>
</details>
</template>
<p v-if="error">{{error}}</p>
<t-dialog v-if="draft" visible placement="center" width="min(480px,94vw)" :footer="false" :header="draft.action?'同步报价和库存':draft.editTiers?'售后折旧规则':draft.enabled?'开启试用自动开通':'停止试用自动开通'" @close="!busy&&(draft=null)">
<form class="siteForm" @submit.prevent="submit">
<template v-if="draft.editTiers">
<label>地区规则来源<t-input v-model="draft.source" placeholder="如供应商购买页"/></label>
<label>核对日期<t-input v-model="draft.date"/></label>
</template>
<template v-if="draft.action"><p>按现有地区规则同步。不会启用采购，手动下架的商品保持下架。</p><t-checkbox v-if="config.shelf?.warning" v-model="draft.confirmDrop">已核实数量骤减，同意应用本次结果</t-checkbox></template>
<template v-else-if="draft.editTiers">
<t-checkbox v-model="draft.syncEnabled">自动同步目录与库存</t-checkbox>
<p>符合规则的新款可自动上架。手动停售不受影响，库存刷新最短 5 分钟。</p>
<label v-for="[key,title] in [['stockMinutes','库存刷新（分钟）'],['quoteMinutes','完整报价（分钟）'],['quoteGapMs','逐次报价间隔（毫秒）'],['gatewayLimit','每小时 HTTP 444 告警次数'],['firstDayGB','首日流量估值（GB，无限流量套餐不展示）'],['soldPercent','缺货占比告警（%）'],['dropPercent','数量骤减保护（%）'],['markup','官网价加价（%）'],['unverifiedLimit','未实名同时售后上限（台）'],['identityNote','客户实名提示'],['blockedWords','客户展示禁用词（顿号分隔）']]" :key="key">{{title}}<t-input v-model="draft[key]"/></label>
<p>地区规则缺失时默认要求实名，未确认支持的地区无法上架。</p>
<div v-for="(row,index) in draft.regions" :key="index" class="tierLine">
<t-checkbox v-model="row.enabled">支持</t-checkbox><t-checkbox v-model="row.requireKyc">实名</t-checkbox><label>地区<t-input v-model="row.zone"/></label><label>公网类型<t-input v-model="row.ip"/></label><label>购买提示<t-input v-model="row.note"/></label><t-button variant="text" @click="draft.regions.splice(index,1)">移除</t-button>
</div>
<t-button variant="outline" @click="draft.regions.push({zone:'',ip:'ipv4',enabled:false,requireKyc:true,note:''})">新增地区</t-button>
<p>退款时按开通实时报价乘倍率，向上取整到分，不超过实付金额。调整倍率后，请重新核对并保存未单独定价的商品。</p>
<label>默认折旧倍率<t-input v-model="draft.ratio" inputmode="decimal"/></label>
<small v-if="Number(draft.ratio)<1">倍率低于 1，可能亏损。</small>
<label>最低折旧费（元）<t-input v-model="draft.minimum" inputmode="decimal"/></label>
<label>开通成本可上涨（元）<t-input v-model="draft.tolerance" inputmode="decimal"/></label>
<label>预留余量（%）<t-input v-model="draft.margin" inputmode="decimal"/></label>
<p>开通前按同配置含 IP、同月数的报价预留，交付时再按实例校准。</p>
</template>
<template v-else-if="draft.enabled">
<label>每日采购上限（元）<t-input v-model="draft.daily" inputmode="decimal"/></label>
<label>每日台数上限<t-input v-model="draft.count" inputmode="numeric"/></label>

<t-checkbox v-model="draft.renewEnabled">自动续费售后期订单</t-checkbox>
<p>上游余额不足时照常接单并邮件提醒充值，到账后自动开通。24 小时仍未开通则全额退款。</p>
<template v-if="draft.renewEnabled">
<t-radio-group v-model="draft.funding"><t-radio value="prepaid">预存</t-radio><t-radio value="rolling">滚动</t-radio></t-radio-group>
<template v-if="draft.funding==='rolling'">
<label>待充值金额上限（元）<t-input v-model="draft.gapFen" inputmode="decimal"/></label>
<label>待充值台数上限<t-input v-model="draft.gapCount" inputmode="numeric"/></label>
<p>接单只预留开通成本，需在转正前及时充值。请确保管理员能收到邮件。</p>
</template>
<label>每日转正上限（元）<t-input v-model="draft.renewFen" inputmode="decimal"/></label>
<label>每日转正台数<t-input v-model="draft.renewCount" inputmode="numeric"/></label>
<label>首单观察提前量（分钟）<t-input v-model="draft.observeMinutes" inputmode="numeric"/></label>
<p>系统在首日到期前续费，客户仍可退订到满 24 小时。续费后才退订的机器会邮件提醒你，请在 7 天内到雨云控制台退订。</p>
</template>
<p>按 UTC 日合计。开通结果不明或余额差异常会暂停采购。成本按报价暂估，需在退款管理中核销。</p>
</template><p v-else>停止新采购，继续核对已发出的订单。</p>
<OperatorFields :verification="verify"/><t-button type="submit" :loading="busy">{{draft.action?'确认同步':draft.editTiers?'保存规则':draft.enabled?'确认开启':'确认停止'}}</t-button>
</form>
</t-dialog>
</section>
</template>

<style scoped>
.autoOpen{display:grid;grid-template-columns:minmax(0,1fr);gap:14px;overflow-wrap:anywhere}
.autoOpen header{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:12px}
.autoOpen h2{margin:0;font-size:16px}
.autoOpen p{margin:4px 0 0;font-size:13px;line-height:1.65;color:var(--sub)}
.notes{padding:10px 14px;border-radius:10px;background:color-mix(in srgb,#d54941 7%,var(--surface))}
.notes p{margin:3px 0;color:var(--ink)}
.notes.calm{background:var(--soft);font-size:13px}
.fund dl{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:10px;margin:0 0 8px}
.fund dl>div{padding:10px 14px;border:1px solid var(--edge);border-radius:10px}
.fund dt{font-size:12px;color:var(--sub)}.fund dd{margin:3px 0 0;font-size:16px;font-weight:600;font-variant-numeric:tabular-nums}
.autoOpen summary{cursor:pointer;font-size:13px;color:var(--ink);width:fit-content}
@media(max-width:760px){.fund dl{grid-template-columns:repeat(2,minmax(0,1fr))}.autoOpen header .ops-actions{width:100%}}
.siteForm{display:grid;grid-template-columns:minmax(0,1fr);gap:12px;max-height:68dvh;overflow:auto;overflow-wrap:anywhere;padding:2px}
.siteForm label:not(.t-checkbox){display:grid;gap:5px;min-width:0}
.siteForm p{color:var(--sub);line-height:1.65}
.siteForm label:not(.t-checkbox){grid-template-columns:minmax(0,1fr)}
.siteForm :deep(.t-input__wrap),.siteForm :deep(.t-input),.siteForm :deep(input){min-width:0;max-width:100%}
.siteForm :deep(.t-input__wrap){width:100%}

.tierLine{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:8px;align-items:end}
.tierLine>label{min-width:0}.tierLine small{grid-column:1/-1;color:var(--td-warning-color)}
@media(max-width:480px){.tierLine{grid-template-columns:repeat(2,minmax(0,1fr));align-items:end}}
</style>
