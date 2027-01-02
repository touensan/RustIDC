<script setup>
import CouponPicker from './CouponPicker.vue'
import { listAmount } from './salesPrice'
import Presentation from './Presentation.vue'
import Pager from './Pager.vue'
import { title, machineLabel, computeSize, selectedOptions } from './productInfo'
import { ref, computed, onMounted, onUnmounted } from 'vue'
import { useCloud } from './cloud'
import { money } from './model'
import ShopHead from './ShopHead.vue'
import SpecArt from './SpecArt.vue'
import RegionFlag from './RegionFlag.vue'
import SystemMark from './SystemMark.vue'
import { clearIntent, continueAfterLogin, readIntent, saveIntent } from './purchaseIntent'
import { unique, chargeName, soldOut, hasRoom, isRain, isLive } from './selection'
import Quantity from './Quantity.vue'

const c = useCloud()
const page = ref(1), size = ref(10)
let disposed=false
onUnmounted(()=>{disposed=true})
const periods = {monthly:'1 个月', quarterly:'3 个月', halfyear:'6 个月', annually:'1 年', once:'一次性'}
// The saved configuration takes precedence over the catalog's base disk size.
function facts(item, offer) {
  const summary = item.summary || ''
  const spec = offer?.spec || ''
  if (offer?.family !== 'rcs') {
    if(offer && computeSize(offer).length && offer.options?.length){
      const selected=selectedOptions(offer,item.options)
      const rows=selected.filter(([label,value])=>!(['地域','区域'].includes(label)&&value===offer.region))
        .map(([label,value])=>[/^(系统镜像|操作系统)$/.test(label)?'镜像':label,value])
      if(rows.length && selected.length===Object.keys(item.options||{}).length)return rows
    }
    return [
      ['规格', !['rgs','ros'].includes(offer?.family) && spec!==summary && spec],
      ['配置', summary || spec],
    ].filter(([,value]) => value)
  }
  const hw = offer.hardware || {}
  const network = unique([
    offer.line !== '默认线路' && offer.line,
    hw.out ? hw.out+' Mbps' : spec.match(/[.\d]+ Mbps/)?.[0],
    hw.traffic ? hw.traffic+' GB / 月' : chargeName(offer.charge)
  ]).join(' · ')
  const result = [['网络', network]]
  // Older carts store a single display string. Preserve unknown options verbatim.
  const parts = summary.split(/ · (?=系统盘 |公网 IP |[^·]+ × \d+$)/)
  for(const part of parts) {
    if(!part)continue
    const match = part.match(/^(系统镜像|系统盘|公网 IP) (.+)$/)
    if(match)result.push([match[1]==='系统镜像'?'镜像':match[1],match[2]])
    else result.push([part.match(/IP.* × \d+$/i)?'公网 IP':'配置',part])
  }
  if(!summary && spec)result.push(['规格',spec])
  return result.filter(([,value]) => value)
}
const rows = computed(() => c.db.cart.map(row => {
  const offer = c.db.offers.find(o => o.id === row.offerId)
  const previewOnly = isRain(offer) ? !isLive(offer) : !offer?.manualFulfilment && !c.db.visitor && !c.db.purchaseEnabled
  const invalid = previewOnly || !hasRoom(offer,row.quantity)
  const description = !offer ? '商品已下架' : soldOut(offer) ? '暂时缺货，请更换套餐' :
    !hasRoom(offer,row.quantity) ? '库存不足，请减少数量' : previewOnly ? '仅保存配置，暂不支持直接购买' : ''
  return { ...row, offer, invalid, description, details:facts(row,offer),
    duration:periods[row.period] || offer?.periods?.find(p=>p.code===row.period)?.label,
    subtitle:unique([offer?.category,machineLabel(offer)]).join(' · ') }
}))
const eligible = computed(()=>rows.value.filter(row=>!row.invalid))
const pending = ref(c.db.visitor ? [] : readIntent())
const restoring = ref(false), notice=ref('')
const chosen = ref(pending.value.length ? [] : eligible.value.map(row => row.cartId))
function dismiss() {
  pending.value=[]
  notice.value=''
  clearIntent()
}
async function restore() {
  if(restoring.value || c.busy)return
  restoring.value=true
  notice.value=''
  try{
    while(pending.value.length) {
      const item=pending.value[0]
      const result=await c.quote({...item,version:c.db.offers.find(o=>o.id===item.offerId)?.version})
      if(!result.quoteId || result.expiresAt<=Date.now())throw Error('请重新核对商品配置')
      const id=await c.send('保存购物车',{quoteId:result.quoteId},'')
      if(!id)break
      pending.value.shift()
      if(pending.value.length)saveIntent(pending.value)
      else clearIntent()
      chosen.value.push(id)
      page.value=1
    }
  }catch(e){notice.value=e.message}
  finally{restoring.value=false}
}
const selected = computed(() => eligible.value.filter(row => chosen.value.includes(row.cartId)))
const policy=computed(()=>selected.value.length===1?selected.value[0].afterSale:null)
const accept=ref(false)
const coupon=ref(null),checking=ref(false)
const bill = computed(() => ({
  original:selected.value.reduce((sum,row)=>sum+listAmount(row),0),
  rates:[...new Set(selected.value.map(row=>row.payRateBps||10000))],
  amount: selected.value.reduce((sum,row) => sum + row.amount, 0),
  quantity: selected.value.reduce((sum,row) => sum + row.quantity, 0),
  login: c.db.visitor && selected.value.some(row => isRain(row.offer)||row.offer?.manualFulfilment),
  mixed: selected.value.some(row=>isRain(row.offer)) && selected.value.some(row=>!isRain(row.offer)),
}))
function toggle(row, value) {
  if (row.invalid) return
  chosen.value = value ? [...chosen.value, row.cartId] : chosen.value.filter(id => id !== row.cartId)
}
function update(row, quantity) {
  if (!hasRoom(row.offer,quantity)) return
  const item = c.db.cart.find(i => i.cartId === row.cartId)
  c.send('调整数量', { ...item, version:row.offer.version, quantity }, '')
}
const outdated = row => row.version!==row.offer.version || !row.quoteId ||
  !(row.expiresAt>Date.now()+15000) || (row.dataDisks?.length && !row.dataDiskAmount)
async function reconcile(lines,submit=false) {
  if(!lines.length || c.busy || restoring.value)return
  restoring.value=true
  notice.value=''
  const applied=coupon.value
  const ids=[],confirmed=[]
  let changed=false
  try{
    for(const row of lines){
      if(disposed)return
      const result=await c.quote({...row,customerTrial:row.rainTrial?.enabled||undefined,version:row.offer.version})
      if(disposed)return
      if(!result.quoteId || result.quantity!==row.quantity || !(result.expiresAt>Date.now()))
        throw Error('请重新核对所选配置')
      const different=result.afterSale?.version!==row.afterSale?.version||result.amount!==row.amount || listAmount(result)!==listAmount(row) || (result.payRateBps||10000)!==(row.payRateBps||10000) || result.trafficPackGB!==row.trafficPackGB || (result.trafficPackAmount||0)!==(row.trafficPackAmount||0) || (result.dataDiskAmount||0)!==(row.dataDiskAmount||0)
      const save=outdated(row)||different
      if(save){
        const id=await c.send('保存购物车',{quoteId:result.quoteId,cartId:row.cartId},'')
        if(!id || c.recovering)return
      }
      changed ||= different
      ids.push(row.cartId)
      confirmed.push(save?result.quoteId:row.quoteId)
    }
    if(changed || (submit && applied!==coupon.value))notice.value='商品金额已更新，请核对后再结算。'
    else if(submit && !disposed){
      const id=await c.send('购物车结算',{afterAck:accept.value?policy.value?.version:undefined,cartIds:ids,cartQuoteIds:confirmed,couponCode:coupon.value?.code},'')
      if(id)c.go('order/'+id)
    }
  }catch(e){
    notice.value=e.message
    if(!disposed)await c.refresh(false)
  }finally{restoring.value=false}
}
onMounted(async ()=>{
  const account=c.db.account
  let rate
  if(account && !c.db.visitor && !c.sandbox){
    try { rate=(await c.pricing(account)).payRateBps } catch { /* Recheck every line at checkout. */ }
  }
  if(disposed || account!==c.db.account)return
  await reconcile(eligible.value.filter(row=>outdated(row) || (rate!=null && (row.payRateBps||10000)!==rate)).slice(0,20))
})
async function checkout() {
  if(checking.value || !selected.value.length || bill.value.mixed || bill.value.quantity>20 || c.busy || restoring.value)return
  if(bill.value.login){
    try{continueAfterLogin(c,selected.value)}catch(e){notice.value=e.message}
    return
  }
  await reconcile(selected.value,true)
}
</script>
<template>
  <main class="shop basket">
    <ShopHead title="购物车" back="catalog" />
    <section v-if="pending.length" class="loginCart">
      <div><h3>登录前选了 {{pending.length}} 组配置</h3><p>加入购物车后，请核对配置和价格。</p></div>
      <t-button :loading="restoring" :disabled="c.busy" @click="restore">加入购物车</t-button>
      <button class="link" :disabled="restoring" @click="dismiss">放弃</button>
    </section>
    <p v-if="notice && !rows.length" role="alert">{{notice}}</p>
    <div v-if="!rows.length && !pending.length" class="panel emptyCart">
      <SpecArt /><h2>购物车还没有配置</h2>
      <p>选择地域、实例规格和镜像，加入购物车后可以一起结算。</p>
      <div class="row"><t-button @click="c.go('create/rcs')">选购云服务器</t-button>
      <t-button theme="default" variant="outline" @click="c.go('catalog')">查看全部产品</t-button></div>
    </div>
    <div class="shopColumns" v-else-if="rows.length">
      <article class="cartRows basketRows" aria-label="购物车商品">
        <div v-if="rows.length>1" class="shopSection">
          <t-checkbox :disabled="restoring || !eligible.length" :checked="eligible.length>0 && selected.length === eligible.length" :indeterminate="selected.length > 0 && selected.length < eligible.length"
            @change="v => chosen = v ? eligible.map(i => i.cartId) : []">全选</t-checkbox>
          <span>已选 {{selected.length}} / {{rows.length}} 组</span>
        </div>
        <Pager v-model:page="page" v-model:size="size" :total="rows.length" :compact="true">
          <section class="cartLine" v-for="item in rows.slice((page-1)*size,page*size)" :key="item.cartId">
            <t-checkbox :aria-label="'选择' + item.name" :disabled="restoring || item.invalid" :checked="!item.invalid && chosen.includes(item.cartId)" @change="v => toggle(item,v)" />
            <div class="lineDescription">
              <h3><RegionFlag v-if="item.region" :zone="item.offer?.zone" :region="item.region"/>{{ item.offer ? title(item.offer) : item.offerName }}</h3>
              <Presentation v-if="item.offer?.presentation" :config="item.offer.presentation" :offer="item.offer"/>
              <p>{{item.subtitle}}<template v-if="item.name"> · <span translate="no">{{item.name}}</span></template></p>
            </div>
            <div class="linePrice">¥{{ money(item.amount) }}
              <small>{{item.duration}}<template v-if="item.quantity>1"> · 每台 ¥{{money(item.amount/item.quantity)}}</template></small>
            </div>
            <dl class="lineFacts">
              <div v-for="([label,value],i) of item.details" :key="i">
                <dt>{{label}}</dt>
                <dd><SystemMark v-if="label==='镜像'" :name="value"/>{{value}}</dd>
              </div>
              <div v-if="item.trafficPackGB"><dt>加购流量</dt><dd>{{item.trafficPackGB}} GB / 台<span>一次性 ¥{{money(item.trafficPackAmount)}}</span></dd></div>
              <div v-if="item.dataDiskSummary">
                <dt>数据盘</dt>
                <dd>{{item.dataDiskSummary}}{{item.quantity>1?' / 台':''}}<span><template v-if="item.dataDiskAmount">已计入 ¥{{money(item.dataDiskAmount)}}</template><template v-else>请核对盘型与容量</template></span></dd>
              </div>
            </dl>
            <p v-if="item.description" class="quoteTime soon">{{item.description}}</p>
            <div class="lineOps">
              <button :disabled="c.busy || restoring" class="line-edit" @click="c.go('create/' + item.type + '/edit/' + item.cartId)"><Glyph n="Edit" />修改配置</button>
              <button :disabled="c.busy || restoring" @click="c.open('移出购物车', { id: item.cartId, name: item.name })">移除</button>
            </div>
            <Quantity v-if="item.type === 'rcs'" :value="item.quantity" :stock="item.offer?.stock" :disabled="c.busy || restoring || !item.offer || soldOut(item.offer)" @change="n => update(item, n)" />
            <span v-else class="lineCount">× {{ item.quantity }}</span>
          </section>
        </Pager>
      </article>
      <aside class="panel shopSummary dockSummary">
        <div v-if="bill.rates.some(rate=>rate<10000)" class="agentPrice">会员价 {{bill.rates.length===1?bill.rates[0]/100+'%':'按商品计价'}} · 原价 ¥{{money(bill.original)}}</div>
        <template v-if="policy"><p>{{policy.text}}</p><t-checkbox :key="policy.version" :model-value="accept===policy.version" @update:model-value="v=>accept=v?policy.version:false">我已阅读并同意售后条款</t-checkbox></template>
        <CouponPicker v-if="!policy&&!c.db.visitor && !c.sandbox" v-model="coupon" :subtotal-fen="bill.amount"
          :list-subtotal-fen="bill.original" :disabled="restoring || c.busy || bill.mixed" @checking="checking=$event"/>
        <div class="configActions">
          <div class="finalPrice" aria-live="polite">应付金额 <strong>¥{{ money(coupon?.payableFen ?? bill.amount) }}</strong></div>
          <p v-if="notice" role="alert">{{notice}}</p>
          <div class="buyActions">
            <t-button block :disabled="(policy&&accept!==policy.version)||checking || restoring || !bill.quantity || bill.mixed || bill.quantity>20 || c.busy" :loading="restoring || c.busy" @click="checkout">{{bill.login?"登录后结算":"去结算"}} ({{ bill.quantity }})</t-button>
          </div>
          <small v-if="bill.mixed" role="status">请将体验套餐与其他商品分开结算</small>
          <small v-else-if="bill.quantity>20" role="status">每单最多 20 项，请分开结算</small>
          <small v-else-if="eligible.length < rows.length" role="status">不可购买的配置未计入合计</small>
          <small v-else-if="c.db.visitor && !bill.login && bill.quantity">体验结算仅使用当前标签页内的模拟余额</small>
        </div>
      </aside>
    </div>
  </main>
</template>

<style scoped>
.agentPrice{font-size:13px;color:var(--choice-accent);font-weight:600}
</style>
