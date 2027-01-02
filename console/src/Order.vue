<script setup>
import Cashier from './Cashier.vue'
import Pager from './Pager.vue'
import { computed,ref,watch } from 'vue'
import { useCloud, copy, toast } from './cloud'
import { api, uuid } from './api'
import { units } from './admin/model'
import ChoiceMenu from './ChoiceMenu.vue'
import { money, time } from './model'
import ShopHead from './ShopHead.vue'
import ProductMark from './ProductMark.vue'
const c = useCloud()
const page=ref(1),size=ref(10),resourcePage=ref(1),resourceSize=ref(10)
const order = computed(() => c.db.orders.find(x => x.id === c.param))
const paid = computed(() => order.value.status === '已支付')
const pending = computed(() => ['待支付','支付宝待付','待核款'].includes(order.value.status))
const linked = computed(() => (order.value.resourceIds?.length ? order.value.resourceIds : [order.value.resource]).map(id =>
  c.db.resources.find(r => r.id === id)).filter(Boolean))
const savings=computed(()=>{
  const o=order.value, invoice=o.invoice || c.db.invoices?.find(i=>i.orderId===o.id)
  const discount=o.discountFen ?? invoice?.discountFen ?? o.items.reduce((sum,i)=>sum+(i.discountFen||0),0)
  const list=o.listTotal ?? invoice?.listTotal ?? o.items.reduce((sum,i)=>sum+(i.listTotal??i.amount),0)
  return {list,discount,agent:Math.max(0,list-o.amount-discount),
    code:o.couponCode || invoice?.couponCode || o.items.find(i=>i.couponCode)?.couponCode}
})
const amounts=computed(()=>{
  const byType=new Map()
  function add(name,n){if(n>0)byType.set(name,(byType.get(name)||0)+n)}
  for(const item of order.value.items){
    const c=item.charges, q=item.quantity||1
    const base=(item.listTotal??(item.amount+(item.discountFen||0)))-(item.dataDiskAmount||0)-(item.trafficPackAmount||0)
    if(c && (c.package+(c.ip||0)+(c.expansion||0))*q===base){
      add('基础套餐',c.package*q)
      add('公网 IP',c.ip*q)
      add('系统盘扩容',c.expansion*q)
    }else add(order.value.kind==='二手交易'?'实例转让价':'套餐及配置',base)
    add('数据盘',item.dataDiskAmount)
    add('加购流量包',item.trafficPackAmount)
  }
  return [...byType]
})
const shortage = computed(() => order.value.amount - c.db.balance)
const customer=computed(()=>!c.sandbox && !c.db.visitor && !!c.db.account &&
  ['新购','续费','手工开单'].includes(order.value?.kind) &&
  !order.value.items.some(line=>line.exchange_fee_fen!=null || line.seller_net_fen!=null || line.summary==='二手实例 · 剩余租期'))
const channels=[{id:'wallet',label:'退回站内余额'},{id:'original',label:'申请原渠道退款'}]
const refunds=ref([]), loaded=ref(false), loadError=ref(''), draft=ref(), sending=ref(false), failure=ref('')
const awaiting=computed(()=>refunds.value.find(r=>r.status==='pending'))
const rejected=computed(()=>refunds.value[0]?.status==='rejected' && refunds.value[0])
// The customer list is capped at 100. The first order line carries the cumulative total.
const refunded=computed(()=>Math.max(order.value.items[0]?.refundedFen||0,
  refunds.value.reduce((sum,r)=>sum+(['completed','approved'].includes(r.status)?r.amountFen:0),0)))
const remaining=computed(()=>Math.max(0,order.value.captured-refunded.value))
const eligible=computed(()=>customer.value && order.value.refundAllowed!==false && loaded.value && !awaiting.value && remaining.value>0 &&
  order.value.held===0 && ['已支付','部分交付','已完成','已交付','paid','completed','partial','delivered','partial_refund','done'].includes(order.value.status))
let sequence=0
async function loadRefunds(){
  const token=++sequence, oid=order.value?.id
  loaded.value=false
  loadError.value=''
  if(!customer.value || !oid)return
  try{
    const result=await api('/refunds')
    if(token!==sequence)return
    refunds.value=result.items.filter(r=>r.orderId===oid)
    loaded.value=true
  }catch(e){if(token===sequence)loadError.value=e.message}
}
watch([customer,()=>order.value?.id],()=>{
  draft.value=null
  refunds.value=[]
  loadRefunds()
},{immediate:true})
watch(()=>order.value?.status,(_,old)=>{if(old && order.value)loadRefunds()})
function requestRefund(){
  failure.value=''
  draft.value={amount:(remaining.value/100).toFixed(2),channel:'wallet',reason:'',key:uuid()}
}
async function submitRefund(){
  const form=draft.value, oid=order.value.id
  if(sending.value || !form)return
  const amountFen=units(form.amount), reason=form.reason.trim()
  if(!eligible.value || !amountFen || amountFen>remaining.value){
    failure.value='请核对可退金额，最多填写两位小数'
    return
  }
  if([...reason].length<2){failure.value='请填写至少两个字的退款原因';return}
  sending.value=true
  failure.value=''
  try{
    const row=await api('/orders/'+encodeURIComponent(oid)+'/refund-request',{amountFen,reason,channel:form.channel},'POST',form.key)
    if(form!==draft.value)return
    ++sequence
    refunds.value.unshift(row)
    draft.value=null
    toast('退款申请已提交')
  }catch(e){
    if(form===draft.value){
      failure.value=e.message
      if(e.status && e.status<500)form.key=uuid()
    }
  }finally{sending.value=false}
}
</script>
<template>
  <main v-if="order" class="shop">
    <ShopHead :title="pending ? '确认订单' : '订单详情'" back="finance" :step="paid ? 3 : pending ? 2 : 0" />
    <div class="shopColumns">
      <div class="shopBody">
        <article class="panel">
          <div class="shopSection"><h2>{{ order.kind }}订单</h2>
            <span class="status" :class="{ success: paid }">{{ ({partial_refund:'部分退款',refunded:'已退款'})[order.status]||order.status }}</span>
            <button class="link" @click="c.refresh();loadRefunds()"><Glyph n="Refresh" />刷新状态</button>
          </div>
          <div class="orderMeta">
            <span>订单编号 <b>{{ order.id }}</b><button aria-label="复制订单编号" @click="copy(order.id)"><Glyph n="Copy" /></button></span>
            <span>创建时间 <b>{{ time(order.created) }}</b></span>
            <span v-if="order.paid">支付时间 <b>{{ time(order.paid) }}</b></span>
          </div>
          <Pager compact v-model:page="page" v-model:size="size" :total="order.items.length" :sizes="[10,20]">
            <section class="orderLine" v-for="(item,i) in order.items.slice((page-1)*size,page*size)" :key="i">
              <div class="productHeading">
                <ProductMark :type="item.type||order.type" /><b><template v-if="item.offerName">{{ item.offerName }} · </template><span translate="no">{{ item.name }}</span></b>
                <span>× {{ item.quantity || 1 }}</span><strong>¥{{ money(item.amount) }}</strong>
              </div>
              <dl class="orderSpecs">
                <div v-if="order.kind==='二手交易'"><dt>原租期至</dt><dd>{{time(item.expires)}}</dd></div>
                <div v-else-if="item.rainTrial?.enabled"><dt>时长</dt><dd>{{item.rainTrial.hours}} 小时</dd></div>
                <div v-else><dt>时长</dt><dd>{{({monthly:'1 个月',quarterly:'3 个月',halfyear:'6 个月',annually:'1 年'})[item.period]||item.period}}{{order.native?' 天':''}}</dd></div>
                <div v-if="item.afterSale?.enabled"><dt>售后条款</dt><dd>{{item.afterSale.text}} 开通后请在实例页查看退款截止时间和办理退款。</dd></div>
                <div v-if="item.trafficPackGB"><dt>加购流量</dt><dd>{{item.trafficPackGB}} GB / 台 · 一次性 ¥{{money(item.trafficPackAmount)}}</dd></div>
                <div v-if="item.dataDiskSummary"><dt>数据盘</dt><dd>{{item.dataDiskSummary}}{{item.quantity>1?' / 台':''}} · {{item.dataDiskAmount?'已计入 ¥'+money(item.dataDiskAmount):'未计入原订单'}}</dd></div>
                <div><dt>配置</dt><dd>{{ item.summary }}</dd></div>
              </dl>
            </section>
          </Pager>
        </article>
        <article v-if="linked.length" class="panel delivered">
          <div class="shopSection"><h2>关联资源</h2></div>
          <Pager compact v-model:page="resourcePage" v-model:size="resourceSize" :total="linked.length" :sizes="[10,20]">
            <div v-for="r in linked.slice((resourcePage-1)*resourceSize,resourcePage*resourceSize)" :key="r.id" class="settingLine">
              <div><b translate="no">{{ r.name }}</b><p class="quiet">{{ r.id }} · {{ r.region }}</p></div>
              <span class="status">{{ r.status }}</span><div class="grow" />
              <t-button variant="outline" theme="primary" @click="c.detail(r)">管理资源</t-button>
            </div>
          </Pager>
        </article>
      </div>
      <aside class="panel shopSummary">
        <div class="shopSection"><h2>{{ pending ? '订单结算' : '费用明细' }}</h2></div>
        <dl>
          <div><dt>资源数量</dt><dd>{{ order.items.reduce((n,i) => n + i.quantity, 0) }} 项</dd></div>
          <div v-for="([name,fen]) in amounts" :key="name"><dt>{{name}}</dt><dd>¥{{money(fen)}}</dd></div>
          <div v-if="savings.list>order.amount"><dt>商品原价</dt><dd>¥{{money(savings.list)}}</dd></div>
          <div v-if="savings.agent"><dt>会员优惠</dt><dd>−¥{{money(savings.agent)}}</dd></div>
          <div v-if="savings.code || savings.discount"><dt>优惠券 {{savings.code}}</dt><dd>−¥{{money(savings.discount)}}</dd></div>
          <div v-if="pending"><dt>付款截止</dt><dd>{{time(order.expires)}}</dd></div>
          <template v-if="!pending && [order.held,order.captured,order.released].every(Number.isSafeInteger)">
            <div><dt>冻结金额</dt><dd>¥{{ money(order.held) }}</dd></div>
            <div><dt>已核销</dt><dd>¥{{ money(order.captured) }}</dd></div>
            <div><dt>已释放</dt><dd>¥{{ money(order.released) }}</dd></div>
          </template>
          <div v-if="pending && order.payAllowed"><dt>可用余额</dt><dd>¥{{ money(c.db.balance) }} <button class="link" @click="c.open('账户充值')">充值</button></dd></div>
          <div v-if="pending && order.payAllowed && shortage <= 0"><dt>冻结后可用</dt><dd>¥{{ money(-shortage) }}</dd></div>
        </dl>
        <button v-if="c.db.desk?.plugins.support.enabled" class="link orderTicket" @click="c.go('tickets/new/'+order.id)"><Glyph n="Service"/>对此订单提交工单</button>
        <div class="finalPrice">{{ paid ? '实付金额' : pending ? '应付金额' : '订单金额' }}<strong>¥{{ money(order.amount) }}</strong></div>
        <template v-if="order.manual && !order.balanceOnly && !c.db.visitor && pending">
          <Cashier :order="order"/>
          <div class="lineOps" v-if="order.status!=='待核款'"><button class="link" @click="c.go('finance/pending')">稍后支付</button>
            <button @click="c.open('取消订单',{order})">取消订单</button>
          </div>
        </template>
        <template v-else-if="pending">
          <p v-if="!order.payAllowed" class="quiet">支付暂未开放。订单到期后自动关闭，无需充值。</p>
          <template v-else-if="shortage > 0">
            <p class="soon">余额不足，还差 ¥{{ money(shortage) }}。充值到账后，请返回本订单完成支付。</p>
            <t-button block @click="c.open('账户充值')">去充值</t-button>
          </template>
          <t-button v-else block @click="c.open('支付订单',{ order })">确认支付</t-button>
          <div class="lineOps"><button class="link" @click="c.go('finance/pending')">稍后支付</button>
            <button @click="c.open('取消订单',{ order })">取消订单</button>
          </div>

        </template>
        <template v-else>
          <div v-if="customer && (eligible || awaiting || refunded || rejected || loadError)" class="refundInfo">
            <span v-if="refunded" class="refundBadge red">已退款 ¥{{money(refunded)}}</span>
            <span v-if="awaiting" class="refundBadge">退款审核中 · ¥{{money(awaiting.amountFen)}}</span>
            <template v-else-if="rejected">
              <span class="refundBadge red">退款已驳回</span>
              <p v-if="rejected.adminNote">{{rejected.adminNote}}</p>
            </template>
            <p v-if="loadError" role="alert">{{loadError}} <button class="link" @click="loadRefunds">重新查询退款</button></p>
            <t-button v-if="eligible && !order.items[0]?.afterSale?.enabled" block variant="outline" @click="requestRefund">申请退款</t-button>
          </div>
          <p v-if="['待开通','开通中'].includes(order.status)" class="quiet">{{order.kind==='续费'?'续费款项已收到，正在处理，最晚 24 小时内完成。':'款项已收到，系统审核中，24 小时内自动开通。如未能开通，款项将全额退回账户余额。'}}</p>
          <p v-if="order.manual && !order.balanceOnly && ['已过期','已取消'].includes(order.status)" class="quiet">订单失效后收到的支付宝款项将转入账户余额。</p>
          <t-button block @click="c.go('finance/flows')">查看收支明细</t-button>
          <button class="link orderBack" @click="c.go('finance')">返回订单列表</button>
        </template>
      </aside>
    </div>
  </main>
  <div v-else class="empty">未找到订单<button class="link" @click="c.go('finance')">返回费用中心</button></div>
  <t-dialog v-if="draft && order && customer" visible header="申请退款" width="min(460px,94vw)" placement="center" :footer="false" :close-on-overlay-click="false" @close="!sending && (draft=null)">
    <form class="refundRequest" @submit.prevent="submitRefund">
      <div>订单 {{order.id}}<p>实付 ¥{{money(order.captured)}}　可退上限 <b class="red">¥{{money(remaining)}}</b></p></div>
      <label>退款金额（¥）<t-input v-model="draft.amount" inputmode="decimal" :disabled="sending"/></label>
      <div>退款渠道<ChoiceMenu v-model="draft.channel" label="退款渠道" :choices="channels" :disabled="sending" v-slot="{item}">{{item.label}}</ChoiceMenu></div>
      <label>退款原因<t-textarea v-model="draft.reason" :maxlength="300" :disabled="sending" placeholder="请说明申请退款的原因，至少两个字"/></label>
      <p v-if="failure" class="red" role="alert">{{failure}}</p>
      <div class="refundButtons"><t-button theme="default" :disabled="sending" @click="draft=null">取消</t-button><t-button type="submit" :disabled="!eligible" :loading="sending">提交申请</t-button></div>
    </form>
  </t-dialog>
</template>
<style scoped>
.refundInfo,.refundRequest,.refundRequest label,.refundRequest>div{display:grid;grid-template-columns:minmax(0,1fr);gap:8px;min-width:0;overflow-wrap:anywhere;color:var(--sub)}
.refundInfo{margin:12px 0}
.refundBadge{justify-self:start;padding:4px 10px;border-radius:20px;background:var(--soft);font-size:13px}
.refundRequest{gap:16px;max-height:70dvh;overflow:auto;padding:2px}
.refundRequest .refundButtons{display:flex;justify-content:flex-end}
.refundInfo .red,.refundRequest .red{color:#d54941}
:root[theme-mode="dark"] .refundInfo .red,:root[theme-mode="dark"] .refundRequest .red{color:#f87171}
.orderTicket{margin-top:12px}
</style>
