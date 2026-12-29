<script setup>
import SectionTabs from '../SectionTabs.vue'
import OfferDisplay from './OfferDisplay.vue'
import { computed, reactive, ref } from 'vue'
import { modes, money, offerState, options, price, rule, units } from './model'

const props = defineProps({ kind: String, row: Object, busy: Boolean, error: String, order: Object })
const emit = defineEmits(['save', 'close'])
const r = props.row
const confirm = ref(false), section=ref(0)
const password = ref('')
const sensitive = ['credit', 'review', 'reverse'].includes(props.kind)
const presentation=reactive({template:'default',html:'',note:'',ip:'',...r.presentation})
const form = reactive({
  cpuLabel:r.cpuLabel||'', networkTags:r.networkTags||'',
  category:r.category||'云服务器', group:r.group||'默认分组',
  name: r.name || '', region: r.region || '', description: r.description || '',
  active: !!r.active, mode: r.mode, value: String(r.value / 100),
  renewMode: r.renewMode, renewValue: String(r.renewValue / 100),
  amount: '', kind: '人工充值', reference: '', reason: '', funding: r.funding || '',
  externalId: r.externalId || '', decision: 'check',
})
const titles = { offer: '商品定价与发布', credit: '钱包入账', reverse: '冲正原入账', review: '采购查证', settings: '修改收款指引' }
const decisions = { check: '向上游查询结果', delivered: '向上游核实交付' }
const choices = obj => Object.entries(obj).map(([value, label]) => ({ value, label }))
const rates = computed(() => [
  { title: '新购', mode: 'mode', value: 'value' },
  { title: '续费', mode: 'renewMode', value: 'renewValue' },
].map(item => ({ ...item, sale: price(r.cost, form[item.mode], units(form[item.value])) })))
const offer = props.kind === 'offer'
const rain = r.supplier === 'rainyun'
const visibleRates = computed(() => r.metered ? [] : rain ? rates.value.slice(0,1) : rates.value)
const pricing = choices(rain ? {retail:'跟随目录与报价',...modes} : modes)
const amount = computed(() => units(form.amount))
const invalid = computed(() => {
  if (props.kind === 'offer') {
    if (!form.category.trim()||!form.group.trim())return '请填写商品分类与分组'
    if (!form.name.trim() || !form.region.trim()) return '请填写商品名称和区域'
    if ([...form.name.trim()].length>64 || [...form.region.trim()].length>60) return '商品名称最多 64 个字符，区域最多 60 个字符'
    if (new TextEncoder().encode(form.description.trim()).length > 8000) return '商品介绍过长，请缩短至 8000 字节以内'
    if (rates.value.some(x => units(form[x.value]) === null)) return '加价或售价须为非负数，最多两位小数'
    if (form.active && r.unavailable) return '商品信息已过期，请先同步上游'
    if (!r.metered && form.active && rates.value.some(x => !Number.isSafeInteger(x.sale) || x.sale <= 0 || x.sale < r.cost))
      return '上架前请检查售价，须大于零且不低于参考成本'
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
  if (confirm.value && sensitive && !password.value) return '请使用管理员密码复核'
  return ''
})
function submit() {
  if (props.busy || invalid.value) return
  if (!confirm.value) { confirm.value = true; return }
  const id = encodeURIComponent(r.id)
  const { mode, renewMode, active, kind, decision } = form
  const reason = form.reason.trim()
  if (props.kind === 'offer') emit('save', '/admin/offers/' + id, {
    ...(rain?{cpuLabel:form.cpuLabel.trim(), networkTags:form.networkTags.trim()}:{}),
    presentation:{...presentation},category:form.category, group:form.group,
    name: form.name.trim(), region: form.region.trim(), description: form.description.trim(),
    mode, value: units(form.value), renewMode, renewValue: units(form.renewValue), active, version: r.version,
  })
  if (props.kind === 'reverse') emit('save', '/admin/credits/' + id + '/reverse', { reference: form.reference.trim(), reason, password: password.value })
  if (props.kind === 'settings') emit('save', '/admin/settings', { funding: form.funding.trim() })
  if (props.kind === 'credit') emit('save', '/admin/credits', {
    userId: r.id, amount: amount.value, kind, reference: form.reference.trim(), reason, password: password.value,
  })
  if (props.kind === 'review') emit('save', '/admin/jobs/' + id + '/review', {
    decision, externalId: form.externalId.trim(), reason, password: password.value,
  })
  password.value = ''
}
</script>

<template>
  <t-dialog visible :header="(confirm ? '确认 · ' : '') + titles[kind]" placement="center" :footer="false"
    :width="offer?'min(1060px,96vw)':'min(620px,94vw)'" :close-on-overlay-click="false" :close-btn="!busy" @close="!busy && emit('close')">
    <SectionTabs v-if="offer" v-model="section" :items="['商品信息','前台展示','定价规则','上架状态']"/>
    <div class="formBody ops-form"  :class="{'offer-scroll':offer}" :key="offer && confirm">
      <template v-if="offer">
        <div v-show="section===0" class="offer-summary">
          <div class="offer-title">
            <b>{{rain?'雨云':'魔方财务'}} · {{r.pid}} · v{{r.version}}</b>
            <span :class="r.active&&!r.stale&&!r.unavailable?'ops-good':'ops-warn'">{{offerState(r)}}</span>
          </div>
          <div class="offer-metrics">
            <div><small>{{rain?'目录参考价':'首周期参考成本'}}</small><strong>{{r.metered?'仅展示':money(r.cost)}}</strong></div>
            <div><small>库存</small><strong>{{r.stock??'未知'}}</strong></div>
            <div><small>计费周期</small><b>{{r.periods?.map(p=>p.label).join(' / ')||'以上游为准'}}</b></div>
          </div>
          <div v-if="r.spec">{{r.spec}}</div>
          <p v-if="r.stale||r.unavailable" class="ops-warn">{{r.unavailable?'上游信息暂不可用，请先同步':'上游配置已变化，请核对后重新上架'}}</p>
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
              <label>{{rate.title}}定价<t-select v-model="form[rate.mode]" :options="pricing" @change="form[rate.value]=$event==='retail'?'0':''"/></label>
              <label v-if="form[rate.mode]!=='retail'">{{form[rate.mode]==='markup'?'加价比例（%）':form[rate.mode]==='fixed'?'售价（元）':'加价（元）'}}
                <t-input v-model="form[rate.value]" placeholder="最多两位小数"/>
              </label>
            </div>
            <b v-else>{{rate.title}} · {{rule(form[rate.mode],units(form[rate.value]))}}</b>
            <div v-if="!rain" class="offer-estimate">
              <span>预估售价 <b>{{money(rate.sale)}}</b></span>
              <span>预估毛利 <b :class="rate.sale<r.cost?'ops-warn':'ops-good'">{{money(rate.sale==null?null:rate.sale-r.cost)}}</b></span>
            </div>
          </div>
          <div class="quiet">{{rain?'目录价不代表采购成本。云资源跟随上游标准报价，加价基于实际代理询价。目录商品按目录价计算，暂不开放采购和续费。':'新购和续费均按首周期基础成本估算，不含附加配置和开通费。实际成本以采购记录为准。'}}</div>
        </div>
        <div v-show="section===3" class="offer-section offer-publish">
          <div>
            <h3><Glyph n="Browse"/>上架状态</h3>
            <b :class="form.active?'ops-good':''">{{form.active?'保存并上架，客户可见':r.active?'保存并下架':'保存为未上架商品'}}</b>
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
          <p class="ops-warn">{{ form.kind === '赠送' ? '赠送不计入现金收入。' : '请核实款项已到账，且该凭证未重复入账。' }}</p>
        </div>
      </template>
      <template v-if="kind === 'review'">
        <div class="ops-box">任务 {{ r.id }} · {{ r.status }} / {{ r.step }}
          <p>订单 {{ r.orderId }}　客户 {{ order?.userId }}</p>
          单项成本 {{ money(r.cost) }}　整单冻结 {{ money(order?.held) }}
          <p v-if="r.error" class="ops-warn">{{ r.error }}</p>
        </div>
        <template v-if="!confirm">
          <label>核对方式<t-select v-model="form.decision" :options="choices(decisions)" /></label>
          <label>上游单号<t-input v-model="form.externalId" placeholder="填写有证据关联的单号" /></label>
        </template>
        <b v-else>{{ decisions[form.decision] }} · 上游单号 {{ form.externalId || '未提供' }}</b>
        <span class="ops-warn">{{ form.decision === 'release' ? '仅在已证实没有交付且可退回冻结款时提交，结果不明请先查询。' : '只查证原采购，不重新下单。交付必须经上游核实。' }}</span>
      </template>
      <template v-if="kind === 'reverse'">
        <div class="ops-box"><b>收回 {{ money(r.amount) }}</b><p>客户编号 {{ r.userId }}</p><p>原凭证 {{ r.reference }}</p></div>
        <label v-if="!confirm">冲正凭证编号<t-input v-model="form.reference" placeholder="请填写新的审批编号" /></label>
        <p v-else>冲正凭证 {{ form.reference }} · 将从客户可用余额扣回全额。余额不足时整笔拒绝。</p>
      </template>
      <template v-if="sensitive">
        <label v-if="!confirm">原因与依据<t-textarea v-model="form.reason" placeholder="记录核实过程及凭证来源，请勿填写密钥或密码" /></label>
        <template v-else><p>依据　{{ form.reason }}</p>
          <label>管理员密码复核<t-input v-model="password" type="password" autocomplete="current-password" /></label>
        </template>
      </template>
      <template v-if="kind === 'settings'">
        <label v-if="!confirm">客户可见的收款指引<t-textarea v-model="form.funding" :autosize="{ minRows: 5, maxRows: 10 }" /></label>
        <div v-else class="ops-box ops-text">{{ form.funding.trim() || '将清空收款指引' }}</div>
      </template>
      <span class="ops-warn" role="alert" v-if="!offer && (error || invalid)">{{ error || invalid }}</span>
    </div>
    <div v-if="offer && confirm" class="offerReview">{{form.name}} · {{rule(form.mode,units(form.value))}} · {{form.active?'保存并上架':'保存为未上架'}}</div>
    <div class="dialogActions"  :class="{'offer-actions':offer}">
      <span class="ops-warn" role="alert" v-if="offer && (invalid || error)">{{invalid || error}}</span>
      <t-button theme="default" variant="outline" :disabled="busy" @click="confirm ? (confirm = false, password = '') : emit('close')">{{ confirm ? '返回修改' : '取消' }}</t-button>
      <t-button :loading="busy" :disabled="!!invalid" :theme="confirm && kind === 'review' && form.decision === 'release' ? 'danger' : 'primary'" @click="submit">
        {{ !confirm ? '下一步，核对信息' : kind === 'credit' ? '确认入账' : kind === 'review' ? decisions[form.decision] : '确认保存' }}
      </t-button>
    </div>
  </t-dialog>
</template>

<style>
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
.offer-actions .ops-warn{flex:1 1 260px;overflow-wrap:anywhere;max-height:12vh;overflow:auto}
.offer-actions .t-button{min-height:38px}
@media(max-width:680px){
  .t-dialog.t-dialog--default:has(.offer-scroll){max-height:calc(100vh - 68px);max-height:calc(100dvh - 68px);padding:14px 12px max(12px,env(safe-area-inset-bottom))}
  .offer-scroll.formBody{padding-right:6px;gap:10px}
  .offer-scroll .offer-summary,.offer-scroll .offer-section{padding:12px;gap:10px}
  .offer-scroll .offer-metrics{grid-template-columns:1.35fr .8fr 1fr}
  .offer-scroll .formPair{grid-template-columns:minmax(0,1fr);gap:10px}
  .dialogActions.offer-actions{padding-top:10px;gap:8px}
  .offer-actions .ops-warn{flex-basis:100%}
  .offer-actions .t-button{flex:1;min-height:42px;padding-inline:6px}
  .offer-actions .t-button:last-child{flex:1.7}
}
</style>
