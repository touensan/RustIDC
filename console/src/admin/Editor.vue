<script setup>
import NativeOffer from './NativeOffer.vue'
import {OperatorFields,useVerification} from './StaffDesk.vue'
const verification=useVerification()
import ChoiceMenu from '../ChoiceMenu.vue'
import { api, onRequestError } from '../api'
import LossWarning from './LossWarning.vue'
import SectionTabs from '../SectionTabs.vue'
import OfferDisplay from './OfferDisplay.vue'
import { computed, reactive, ref } from 'vue'
import { modes, money, offerState, options, price, rule, units, pricingUnits, applyRate, payRate } from './model'

const props = defineProps({ kind: String, row: Object, busy: Boolean, error: String, order: Object })
const emit = defineEmits(['save', 'close'])
const r = props.row
const confirm = ref(false), section=ref(0)
function verified(body){
  return onRequestError({...body,...verification.payload()},verification.failed)
}
const sensitive = ['credit', 'review', 'reverse'].includes(props.kind)
const presentation=reactive({template:'default',html:'',note:'',ip:'',...r.presentation})
const visibilityChoices = [
  {id:'public',label:'公开展示'}, {id:'unlisted',label:'隐藏仅直链'}, {id:'hidden',label:'完全隐藏'},
]
const form = reactive({
  visibility:r.visibility ?? 'public', maxPerUser:String(r.maxPerUser ?? 0), requireKyc:!!r.requireKyc, overrideKyc:typeof r._kycOverride==='boolean',
  cpuLabel:r.cpuLabel||'', networkTags:r.networkTags||'',
  category:r.category||'云服务器', group:r.group||'默认分组',
  name: r.name || '', region: r.region || '', description: r.description || '',
  active: !!r.active, mode: r.mode, value: String(r.value / 100),
  renewMode: r.renewMode, renewValue: String(r.renewValue / 100),
  amount: '', kind: '人工充值', reference: '', reason: '', funding: r.funding || '',
  externalId: r.externalId || '', decision: 'check',
})
const aft=r.afterSale||{}
const after=reactive({override:!!aft.override,enabled:!!aft.enabled,hours:String(aft.hours??24),lead:String(aft.lead??60),ratio:String((aft.ratioBps??20000)/10000),minimum:String((aft.minimumFen??0)/100),days:String(aft.days??30),count:String(aft.count??1),strict:!!aft.strict,channel:aft.channel||'wallet'})
const saved=r.rainTrial||{}
const trial=reactive({enabled:!!saved.enabled,requireKyc:saved.requireKyc??true,strict:!!saved.strict,convert:!!saved.convert,
  price:saved.price==null?'':String(saved.price/100),convertPrice:saved.convertPrice==null?'':String(saved.convertPrice/100),
  limit:String(saved.limit??1),daily:String(saved.daily||''),active:String(saved.active||''),hours:String(saved.hours||24),retentionHours:String(saved.retentionHours||12),monthRetentionDays:String(saved.monthRetentionDays||14),ipRetentionDays:String(saved.ipRetentionDays||3),refundNote:saved.refundNote||"退款须人工审核"})
const visibilityLabel = computed(()=>visibilityChoices.find(x=>x.id===form.visibility)?.label)
const titles = { offer: '商品定价与发布', credit: '钱包入账', reverse: '冲正原入账', review: '采购查证', settings: '修改收款指引' }
const decisions = { check: '向上游查询结果', delivered: '向上游核实交付' }
const choices = obj => Object.entries(obj).map(([value, label]) => ({ value, label }))
const warning = ref(null), riskMessage = ref(''), evaluation = ref(null)
const agentRate = computed(() => evaluation.value?.agentMinPayBps ?? 7500)
const offer = props.kind === 'offer'
const rain = r.supplier === 'rainyun'
if (offer && r.supplier!=="native" && !r.metered) {
  api('/admin/pricing/check', { kind:'offer', offerId:r.id, supplierKey:r.supplier||'primary' })
    .then(result => { if (!evaluation.value) evaluation.value = result })
    .catch(() => { /* Display the labelled default until the authoritative save check. */ })
}
const rates = computed(() => [
  { title: '新购', mode: 'mode', value: 'value' },
  { title: '续费', mode: 'renewMode', value: 'renewValue' },
].map(item => {
  const mode = form[item.mode]
  const value = pricingUnits(form[item.value],mode)
  const retail = mode === 'retail'
  const reference = r.retailFen || r.periods?.[0]?.price || r.cost
  const sale = price(retail ? reference : r.cost, mode, value)
  const cost = retail ? Math.max(r.cost,applyRate(reference,evaluation.value?.upstreamMinRateBps ?? 10000)) : r.cost
  const agentSale = sale > 0 ? applyRate(sale,agentRate.value) : null
  return { ...item, valueUnits:value, sale, agentSale, margin:sale>0?sale-cost:null,
    agentMargin:agentSale===null?null:agentSale-cost }
}))
const visibleRates = computed(() => r.metered ? [] : rain ? rates.value.slice(0,1) : rates.value)
const pricing = choices(rain ? {retail:'跟随目录与报价',...modes} : modes).map(({value:id,label})=>({id,label}))
function changeMode(rate,mode) {
  if(form[rate.mode]===mode)return
  form[rate.mode]=mode
  form[rate.value]=mode==='retail'?'0':''
}
const amount = computed(() => units(form.amount))
const invalid = computed(() => {
  if (props.kind === 'offer') {
    if (!/^\d+$/.test(form.maxPerUser) || !Number.isSafeInteger(Number(form.maxPerUser))) return '单客户限购数量须为非负整数，0 表示不限'
    if (!form.category.trim()||!form.group.trim())return '请填写商品分类与分组'
    if (!form.name.trim() || !form.region.trim()) return '请填写商品名称和区域'
    if ([...form.name.trim()].length>64 || [...form.region.trim()].length>60) return '商品名称最多 64 个字符，区域最多 60 个字符'
    if (new TextEncoder().encode(form.description.trim()).length > 8000) return '商品介绍过长，请缩短至 8000 字节以内'
    if (rates.value.some(x => x.valueUnits === null)) return '请填写有效加价或售价，最多两位小数'
    if (rates.value.some(x => form[x.mode]==='markup' && (x.valueUnits < -9999 || x.valueUnits > 1000000)))
      return '加价比例须在 -99.99% 至 10000% 之间'
    if (form.active && r.unavailable) return '商品信息已过期，请先同步上游'
    if (!r.metered && rates.value.some(x => form[x.mode]!=='retail' && (!Number.isSafeInteger(x.sale) || x.sale <= 0 || x.sale > 1000000000)))
      return '售价须大于零且不超过 1000 万元'
  }
  if (props.kind === 'credit') {
    if (!amount.value || !Number.isSafeInteger(r.balance + amount.value)) return '请输入有效的正数金额，最多两位小数'
    if (!form.reference.trim() || !form.reason.trim()) return '请填写唯一凭证编号和入账原因'
  }
  if (props.kind === 'reverse' && (!form.reason.trim() || !form.reference.trim())) return '请填写新凭证编号与冲正原因'
  if (props.kind === 'review') {
    if (form.decision === 'delivered' && !form.externalId.trim()) return '请提供待核实的上游单号'
    if (!form.reason.trim()) return '请填写查证依据及原因'
  }
  if (confirm.value && sensitive && verification.state.required && !/^\d{6}$/.test(verification.state.code.trim())) return '请填写 6 位动态码'
  if (confirm.value && sensitive && !verification.state.password) return '请使用管理员密码复核'
  return ''
})
function offerError(e) {
  if (e.code === 'LOSS_RISK_CONFIRM_REQUIRED' && e.details?.snapshotHash) {
    riskMessage.value = e.message
    warning.value = evaluation.value = e.details
  } else warning.value = null
}
function cancelRisk() {
  warning.value = null
  confirm.value = false
  section.value = 2
}
function submit(lossConsent) {
  if (props.busy || invalid.value) return
  if (!confirm.value) { confirm.value = true; return }
  const id = encodeURIComponent(r.id)
  const { mode, renewMode, active, kind, decision } = form
  const reason = form.reason.trim()
  if (props.kind === 'offer') emit('save', '/admin/offers/' + id, onRequestError({
    ...(rain?{cpuLabel:form.cpuLabel.trim(), networkTags:form.networkTags.trim()}:{}),
    visibility:form.visibility, maxPerUser:Number(form.maxPerUser), requireKyc:form.requireKyc,overrideKyc:form.overrideKyc,
    presentation:{...presentation},category:form.category, group:form.group,
    name: form.name.trim(), region: form.region.trim(), description: form.description.trim(),
    mode, value: rates.value[0].valueUnits, renewMode, renewValue: rates.value[1].valueUnits, active, version: r.version,
    afterSale:rain&&r.family==='rcs'?{...after,ratioBps:Math.round(Number(after.ratio)*10000),minimumFen:units(after.minimum),hours:Number(after.hours),lead:Number(after.lead),count:Number(after.count),days:Number(after.days)}:undefined,
    rainTrial:rain&&r.family==='rcs'?{...trial,price:units(trial.price),convertPrice:units(trial.convertPrice),limit:Number(trial.limit),daily:Number(trial.daily),active:Number(trial.active),hours:Number(trial.hours),retentionHours:Number(trial.retentionHours),monthRetentionDays:Number(trial.monthRetentionDays),ipRetentionDays:Number(trial.ipRetentionDays)}:undefined,
    lossConsent,
  }, offerError))
  if (props.kind === 'reverse') emit('save', '/admin/credits/' + id + '/reverse', verified({ reference: form.reference.trim(), reason }))
  if (props.kind === 'settings') emit('save', '/admin/settings', { funding: form.funding.trim() })
  if (props.kind === 'credit') emit('save', '/admin/credits', verified({
    userId: r.id, amount: amount.value, kind, reference: form.reference.trim(), reason,
  }))
  if (props.kind === 'review') emit('save', '/admin/jobs/' + id + '/review', verified({
    decision, externalId: form.externalId.trim(), reason,
  }))
}
</script>

<template>
  <NativeOffer v-if="offer && r.supplier==='native'" :row="r" @close="emit('close')" @saved="emit('save')"/>
  <t-dialog v-else-if="!warning" visible :header="(confirm ? '确认 · ' : '') + titles[kind]" placement="center" :footer="false"
    :width="offer?'min(1060px,96vw)':'min(620px,94vw)'" :close-on-overlay-click="false" :close-btn="!busy" @close="!busy && emit('close')">
    <SectionTabs v-if="offer" v-model="section" :items="['商品信息','前台展示','定价规则','上架状态']"/>
    <div class="formBody ops-form"  :class="{'offer-scroll':offer}" :key="offer && confirm">
      <template v-if="offer">
        <div v-show="section===0" class="offer-summary">
          <div class="offer-title">
            <b>{{rain?'雨云':'魔方财务'}} · {{r.pid}} · v{{r.version}}</b>
            <span :class="r.active&&!r.stale&&!r.unavailable?'editorGood':'editorRisk'">{{offerState(r)}}</span>
          </div>
          <div class="offer-metrics">
            <div><small>{{rain?'目录参考价':'首周期参考成本'}}</small><strong>{{r.metered?'仅展示':money(r.cost)}}</strong></div>
            <div><small>库存</small><strong>{{r.stock??'未知'}}</strong></div>
            <div><small>计费周期</small><b>{{r.periods?.map(p=>p.label).join(' / ')||'以上游为准'}}</b></div>
          </div>
          <div v-if="r.spec">{{r.spec}}</div>
          <p v-if="r.stale||r.unavailable" class="editorRisk">{{r.unavailable?'上游信息暂不可用，请先同步':'上游配置已变化，请核对后重新上架'}}</p>
          <details v-if="!confirm && !rain"><summary>查看周期与配置（{{r.options?.length||0}} 项）</summary>
            <p v-for="o in r.options" :key="o.key">{{o.label}} · {{o.kind==='number' ? o.min+' – '+o.max+'，步长 '+o.step : o.values.map(v=>v.label).join('、')}}</p>
            <p v-if="!r.options?.length">此商品没有附加配置。</p>
          </details>
        </div>
        <div v-show="section===0" class="offer-section">
          <h3><Glyph n="Layers"/>商品信息</h3>
          <template v-if="!confirm">
            <div class="formPair">
              <label>商品名称<t-input v-model="form.name" placeholder="客户看到的套餐名称"/></label>
              <label>区域<t-input v-model="form.region" placeholder="如江苏宿迁"/></label>
            </div>
            <div class="formPair">
              <label>商品分类<t-input v-model="form.category" :maxlength="40"/></label>
              <label>商品分组<t-input v-model="form.group" :maxlength="40"/></label>
            </div>
            <div class="formPair" v-if="rain && ['rcs','rbm','rgs'].includes(r.family)">
              <label>处理器显示名<t-input v-model="form.cpuLabel" :maxlength="64" :placeholder="r.machine||'留空自动识别'"/></label>
              <label>线路标签<t-input v-model="form.networkTags" :maxlength="64" placeholder="用逗号分隔，留空自动识别"/></label>
            </div>
            <label>商品描述<t-textarea v-model="form.description" :autosize="{minRows:3,maxRows:7}" placeholder="可填写线路、适用场景和使用限制（选填）"/></label>
          </template>
          <template v-else>
            <b>{{form.name.trim()}} · {{form.region.trim()}}</b>
            <div>{{form.category}} / {{form.group}}</div>
            <div v-if="rain">处理器 {{form.cpuLabel||'自动识别'}} · 线路标签 {{form.networkTags||'自动识别'}}</div>
            <div class="ops-text quiet">{{form.description.trim()||'未填写商品描述'}}</div>
          </template>
        </div>
        <div v-show="section===1" class="offer-section">
          <OfferDisplay :config="presentation" :offer="{...r,name:form.name,region:form.region}" :readonly="confirm"/>
        </div>
        <div v-show="section===2" class="offer-section">
          <h3><Glyph n="Wallet"/>定价规则</h3>
          <b v-if="r.metered">仅展示商品，不设置售价</b>
          <div v-for="rate in visibleRates" :key="rate.mode" class="offer-rate">
            <div v-if="!confirm" class="formPair">
              <div>{{rate.title}}定价
                <ChoiceMenu :model-value="form[rate.mode]" :choices="pricing" :label="rate.title+'定价'" @update:model-value="changeMode(rate,$event)">
                  <template #default="{item}">{{item.label}}</template>
                </ChoiceMenu>
              </div>
              <label v-if="form[rate.mode]!=='retail'">{{form[rate.mode]==='markup'?'加价比例（%）':form[rate.mode]==='fixed'?'售价（元）':'加价（元）'}}
                <t-input v-model="form[rate.value]" placeholder="最多两位小数"/>
              </label>
            </div>
            <b v-else>{{rate.title}} · {{rule(form[rate.mode],rate.valueUnits)}}</b>
            <div class="offer-estimate">
              <span>对外售价 <b>{{money(rate.sale)}}</b></span>
              <span>预计直接毛利 <b :class="rate.margin<0?'editorRisk':'editorGood'">{{money(rate.margin)}}</b></span>
            </div>
            <div class="offer-estimate">
              <span>代理最低折扣 {{evaluation?'':'暂按默认'}}{{payRate(agentRate)}} · 折后价 <b>{{money(rate.agentSale)}}</b></span>
              <span>最低代理毛利 <b :class="rate.agentMargin<0?'editorRisk':'editorGood'">{{money(rate.agentMargin)}}</b></span>
            </div>
            <div v-if="rate.agentMargin<0" class="editorRisk editorLoss" role="status">
              <strong>可能亏本</strong> 折后价低于预计进货成本，保存时需核对风险。
            </div>
          </div>
          <div class="quiet">{{rain?'按目录参考价估算，实际成本与售价以询价为准。云资源跟随上游标准报价，加价基于实际代理询价。目录商品按目录价计算，暂不开放采购和续费。':'新购和续费均按首周期基础成本估算，不含附加配置和开通费。实际成本以采购记录为准。'}}</div>
        </div>
        <div v-show="section===3" class="offer-section">
          <h3>购买条件</h3>
          <template v-if="!confirm">
            <div class="formPair">
              <div>商品可见性
                <ChoiceMenu v-model="form.visibility" :choices="visibilityChoices" label="商品可见性">
                  <template #default="{item}">{{item.label}}</template>
                </ChoiceMenu>
              </div>
              <label>单客户限购数量（0 表示不限）<t-input v-model="form.maxPerUser" inputmode="numeric"/></label>
            </div>
            <t-checkbox v-if="r._shelf" v-model="form.overrideKyc">单独设置本款实名要求</t-checkbox>
            <t-checkbox v-model="form.requireKyc" :disabled="r._shelf&&!form.overrideKyc">购买前强制实名认证</t-checkbox>
            <template v-if="rain && r.family==='rcs'">
              <p>试用支持情况 · {{({yes:'支持',no:'不支持'})[r.trialSupport]||'未知，不能上架售后商品'}}</p>
              <t-checkbox v-model="after.enabled">正价订单提供售后期</t-checkbox>
              <template v-if="after.enabled">
                <p>实名客户按正常周期付款。先开通单台基础配置，到期前原机续费。续费资金在付款时预留。</p>
                <label>上游首段时长（小时）<t-input v-model="after.hours" inputmode="numeric"/></label>
                <label>提前续费（分钟）<t-input v-model="after.lead" inputmode="numeric"/></label>
                <p>客户在开通后 {{Number(after.hours)||0}} 小时内可退订。上游到期前 {{Number(after.lead)||0}} 分钟自动续费。续费后才退订的机器，请在 7 天内到雨云控制台退订。</p>
                <t-checkbox v-model="after.override">单独设置折旧规则</t-checkbox>
                <label v-if="after.override">折旧倍率<t-input v-model="after.ratio" inputmode="decimal"/></label>
                <small v-if="after.override&&Number(after.ratio)<1">倍率低于 1，可能亏损。</small>
                <label v-if="after.override">最低金额（元）<t-input v-model="after.minimum" inputmode="decimal"/></label>
                <label>统计天数<t-input v-model="after.days" inputmode="numeric"/></label>
                <label>每个实名主体可退次数<t-input v-model="after.count" inputmode="numeric"/></label>
                <t-checkbox v-model="after.strict">历史实名缺少凭据时要求重新认证</t-checkbox>
                <t-radio-group v-model="after.channel"><t-radio value="wallet">退至余额</t-radio><t-radio value="original">原路退，人工办理</t-radio></t-radio-group>
              </template>
              <t-checkbox v-model="trial.enabled">提供试用</t-checkbox>
              <template v-if="trial.enabled">
                <p>基础配置单台试用，按实时成本校验。限额填 0 或留空表示不限，每日按 UTC 结算。</p>
                <div class="formPair">
                  <label v-for="[key,title] in [['price','售价（元，可为 0）'],['hours','预计时长（小时）'],['limit','每人次数'],['daily','每日总量'],['active','同时在用台数'],['retentionHours','试用数据保留（小时）'],['monthRetentionDays','包月数据保留（天）'],['ipRetentionDays','包月 IP 保留（天）']]" :key="key">{{title}}<t-input v-model="trial[key]" inputmode="decimal"/></label>
                </div>
                <label>退款说明<t-input v-model="trial.refundNote" :maxlength="150"/></label>
                <p v-if="r._trialSoldOut">试用暂时缺货，确认补货后保存即可恢复。</p>
                <t-checkbox v-model="trial.requireKyc">领取前须实名</t-checkbox>
                <t-checkbox v-model="trial.strict">限领商品要求重新实名</t-checkbox>
                <t-checkbox v-model="trial.convert">允许原机转正</t-checkbox>
                <label v-if="trial.convert">转正首月售价（元）<t-input v-model="trial.convertPrice" inputmode="decimal"/></label>
              </template>
            </template>
          </template>
          <div v-else>{{visibilityLabel}} · {{Number(form.maxPerUser)?'每人限购 '+Number(form.maxPerUser)+' 件':'不限购'}} · {{form.requireKyc?'购买前强制实名认证':'沿用站点实名要求'}}</div>
        </div>
        <div v-show="section===3" class="offer-section offer-publish">
          <div>
            <h3><Glyph n="Browse"/>上架状态</h3>
            <b :class="form.active?'editorGood':''">{{form.active?'保存并上架 · '+visibilityLabel:r.active?'保存并下架':'保存为未上架商品'}}</b>
          </div>
          <t-switch v-if="!confirm" v-model="form.active" aria-label="上架商品"/>
        </div>
      </template>
      <template v-if="kind === 'credit'">
        <div class="ops-box"><b>{{ r.name }} · {{ r.email }}</b><p>客户编号 {{ r.id }}</p>
          可用 {{ money(r.balance) }}　冻结 {{ money(r.frozen) }}</div>
        <template v-if="!confirm">
          <label>入账类型<t-radio-group v-model="form.kind" :options="options(['人工充值', '赠送'])" /></label>
          <label>入账金额（元）<t-input v-model="form.amount" placeholder="0.00" /></label>
          <label>凭证编号<t-input v-model="form.reference" placeholder="银行流水号或赠送审批编号" /></label>
        </template>
        <div v-else class="ops-box">
          <h2>{{ form.kind }}　{{ money(amount) }}</h2><p>凭证 {{ form.reference }}</p>
          可用余额预计从 {{ money(r.balance) }} 变为 {{ money(r.balance + amount) }}
          <p class="editorRisk">{{ form.kind === '赠送' ? '赠送不计入现金收入。' : '请核实款项已到账，且该凭证未重复入账。' }}</p>
        </div>
      </template>
      <template v-if="kind === 'review'">
        <div class="ops-box">任务 {{ r.id }} · {{ r.status }} / {{ r.step }}
          <p>订单 {{ r.orderId }}　客户 {{ order?.userId }}</p>
          单项成本 {{ money(r.cost) }}　整单冻结 {{ money(order?.held) }}
          <p v-if="r.error" class="editorRisk">{{ r.error }}</p>
        </div>
        <template v-if="!confirm">
          <label>核对方式<t-select v-model="form.decision" :options="choices(decisions)" /></label>
          <label>上游单号<t-input v-model="form.externalId" placeholder="填写有证据关联的单号" /></label>
        </template>
        <b v-else>{{ decisions[form.decision] }} · 上游单号 {{ form.externalId || '未提供' }}</b>
        <span class="editorRisk">{{ form.decision === 'release' ? '仅在已证实没有交付且可退回冻结款时提交，结果不明请先查询。' : '只查证原采购，不重新下单。交付必须经上游核实。' }}</span>
      </template>
      <template v-if="kind === 'reverse'">
        <div class="ops-box"><b>收回 {{ money(r.amount) }}</b><p>客户编号 {{ r.userId }}</p><p>原凭证 {{ r.reference }}</p></div>
        <label v-if="!confirm">冲正凭证编号<t-input v-model="form.reference" placeholder="请填写新的审批编号" /></label>
        <p v-else>冲正凭证 {{ form.reference }} · 将从客户可用余额扣回全额。余额不足时整笔拒绝。</p>
      </template>
      <template v-if="sensitive">
        <label v-if="!confirm">原因与依据<t-textarea v-model="form.reason" placeholder="记录核实过程及凭证来源，请勿填写密钥或密码" /></label>
        <template v-else><p>依据　{{ form.reason }}</p>
          <OperatorFields :verification="verification"/>
        </template>
      </template>
      <template v-if="kind === 'settings'">
        <label v-if="!confirm">客户可见的收款指引<t-textarea v-model="form.funding" :autosize="{ minRows: 5, maxRows: 10 }" /></label>
        <div v-else class="ops-box ops-text">{{ form.funding.trim() || '将清空收款指引' }}</div>
      </template>
      <span class="editorRisk" role="alert" v-if="!offer && !verification.state.error && (error || invalid)">{{ error || invalid }}</span>
    </div>
    <div v-if="offer && confirm" class="offerReview">{{form.name}} · {{rule(form.mode,rates[0].valueUnits)}} · {{form.active?'保存并上架':'保存为未上架'}} · {{visibilityLabel}} · {{Number(form.maxPerUser)?'限购 '+Number(form.maxPerUser)+' 件':'不限购'}} · {{form.requireKyc?'强制实名':'沿用站点实名要求'}}</div>
    <div class="dialogActions"  :class="{'offer-actions':offer}">
      <span class="editorRisk" role="alert" v-if="offer && (invalid || (error && error!==riskMessage))">{{invalid || error}}</span>
      <t-button theme="default" variant="outline" :disabled="busy" @click="confirm ? (confirm = false, verification.reset()) : emit('close')">{{ confirm ? '返回修改' : '取消' }}</t-button>
      <t-button :loading="busy" :disabled="!!invalid" :theme="confirm && kind === 'review' && form.decision === 'release' ? 'danger' : 'primary'" @click="submit()">
        {{ !confirm ? '下一步，核对信息' : kind === 'credit' ? '确认入账' : kind === 'review' ? decisions[form.decision] : '确认保存' }}
      </t-button>
    </div>
  </t-dialog>
  <LossWarning :visible="!!warning" :evaluation="warning" :loading="busy" @close="cancelRisk" @confirm="submit"/>
</template>

<style>
.editorRisk{color:#d54941}
.editorGood{color:var(--mint-solid)}
:root[theme-mode="dark"] .editorRisk{color:#f87171}
:root[theme-mode="dark"] .editorGood{color:var(--mint-link)}
.editorLoss{padding:10px 12px;border:1px solid var(--edge);border-radius:8px;background:var(--surface)}
/* Keep the actions outside the only scrollable region of the offer editor. */
.t-dialog.t-dialog--default:has(.offer-scroll){
  max-height:94vh;max-height:94dvh;display:flex;flex-direction:column;
  background:var(--surface);padding:20px;box-sizing:border-box
}
.t-dialog:has(.offer-scroll) .t-dialog__header{flex:none;padding-bottom:14px}
.t-dialog .t-dialog__body:has(>.offer-scroll){
  min-height:0;max-height:none;overflow:hidden;display:flex;flex-direction:column;padding:0
}
.offer-scroll.formBody{
  min-height:0;overflow:auto;overscroll-behavior:contain;scroll-padding-block:16px;
  padding:2px 10px 12px 2px;gap:14px;font-variant-numeric:tabular-nums
}
.offerReview{padding:10px;background:var(--soft);border-radius:8px;overflow-wrap:anywhere}
.offer-scroll>*{flex:none;min-width:0}
.offer-scroll .offer-summary,.offer-scroll .offer-section{
  display:grid;grid-template-columns:minmax(0,1fr);gap:12px;padding:16px;
  border:1px solid var(--edge);border-radius:var(--radius)
}
.offer-scroll .offer-summary{background:var(--soft);color:var(--sub);gap:10px}
.offer-scroll .offer-title,.offer-scroll .offer-publish,.offer-scroll .offer-estimate{
  display:flex;align-items:center;justify-content:space-between;gap:10px
}
.offer-title span{flex:none}
.offer-metrics{display:grid;grid-template-columns:1.2fr .8fr 1fr;gap:8px;color:var(--ink)}
.offer-metrics small{display:block;color:var(--mute);font-size:12px;margin-bottom:3px}
.offer-metrics strong{font-size:18px}
.offer-scroll h3{display:flex;gap:7px;align-items:center;margin:0;font-size:15px}
.offer-scroll .offer-rate{display:grid;gap:8px;grid-template-columns:minmax(0,1fr)}
.offer-scroll .offer-estimate{flex-wrap:wrap;background:var(--soft);padding:8px 12px;border-radius:6px}
.offer-scroll .quiet{line-height:1.65}
.offer-publish h3{margin-bottom:6px}
.offer-scroll .t-input{min-height:36px}
.dialogActions.offer-actions{
  flex:none;position:static;align-items:center;flex-wrap:wrap;border-top:1px solid var(--edge);
  background:var(--surface);margin:0;padding:14px 0 0;gap:10px
}
.offer-actions .editorRisk{flex:1 1 260px;overflow-wrap:anywhere;max-height:12vh;overflow:auto}
.offer-actions .t-button{min-height:38px}
@media(max-width:680px){
  .t-dialog.t-dialog--default:has(.offer-scroll){max-height:calc(100vh - 68px);max-height:calc(100dvh - 68px);padding:14px 12px max(12px,env(safe-area-inset-bottom))}
  .offer-scroll.formBody{padding-right:6px;gap:10px}
  .offer-scroll .offer-summary,.offer-scroll .offer-section{padding:12px;gap:10px}
  .offer-scroll .offer-metrics{grid-template-columns:1.35fr .8fr 1fr}
  .offer-scroll .formPair{grid-template-columns:minmax(0,1fr);gap:10px}
  .dialogActions.offer-actions{padding-top:10px;gap:8px}
  .offer-actions .editorRisk{flex-basis:100%}
  .offer-actions .t-button{flex:1;min-height:42px;padding-inline:6px}
  .offer-actions .t-button:last-child{flex:1.7}
}
</style>
