<script setup>
import Presentation from './Presentation.vue'
import Pager from './Pager.vue'
import ChoiceMenu from './ChoiceMenu.vue'
import { lineChoice, planCards } from './planChoices'
import { billing, machineLabel, title } from './productInfo'
import ConfigSheet from './ConfigSheet.vue'
import BandwidthPicker from './BandwidthPicker.vue'
import StockBadge from './StockBadge.vue'
import { ref, computed, watch, onBeforeUnmount } from 'vue'
import { byEntry, families, unique, matches, soldOut, stockLabel } from './selection'
import { money } from './model'
import OfferSpecs from './OfferSpecs.vue'
import RegionFlag from './RegionFlag.vue'
const props = defineProps({ plans:Array, plan:Object, selected:String, storagePrice:Number })
const emit = defineEmits(['choose','browse','switchModel'])
const showRegions=ref(false)
const query=ref(''), page=ref(1), stock=ref(false)
const categories=computed(()=>families(props.plans))
const byCat=computed(()=>props.plans.filter(o=>o.category===props.plan.category))
const regions=computed(()=>unique(byCat.value.map(o=>o.region)).sort((a,b)=>{
  const area = r=>r==='中国香港'?0:/江苏|重庆|广东|浙江|湖北/.test(r)?1:/华南|华东|华北/.test(r)?2:3
  return area(a)-area(b)||a.localeCompare(b,'zh-CN')
}))
const narrow=window.matchMedia('(max-width:680px)')
const compact=ref(narrow.matches), sheet=ref(null), pinned=ref('')
const resize=()=>{compact.value=narrow.matches}
narrow.addEventListener('change',resize)
onBeforeUnmount(()=>narrow.removeEventListener('change',resize))
watch([()=>props.plan.region,showRegions],()=>{
  if (!showRegions.value) pinned.value=props.plan.region
},{immediate:true})
const ordered=computed(()=>{
  const list=[...regions.value],i=list.indexOf(pinned.value)
  if(compact.value && i>=6) [list[5],list[i]]=[list[i],list[5]]
  return list
})
const limit=computed(()=>compact.value?6:regions.value.length)
const byRegion=computed(()=>byCat.value.filter(o=>o.region===props.plan.region))
const groups=computed(()=>unique(byRegion.value.map(o=>o.group)).sort((a,b)=>{
  const index=g=>['香港二区','香港三区','香港四区','香港五区'].indexOf(g)
  return index(a)-index(b)
}))
const byGroup=computed(()=>byRegion.value.filter(o=>o.group===props.plan.group))
const charges=computed(()=>unique(byGroup.value.map(o=>o.charge)))
const compareBandwidth=computed(()=>['rcs','rbm'].includes(props.plan.family) &&
  charges.value.length && charges.value.every(k=>k==='package'||k==='package_traffic'))
const lines=computed(()=>groups.value.map(group=>lineChoice(byRegion.value.filter(o=>o.group===group))))
const candidates=computed(()=>byGroup.value.filter(o=>o.charge===props.plan.charge))
const preferences=ref({})
const results=computed(()=>planCards(candidates.value.filter(o=>(!stock.value||!soldOut(o))&&
  (matches(o,query.value)||machineLabel(o).toLowerCase().includes(query.value.trim().toLowerCase()))),
  props.selected,preferences.value))
function switchModel(card,id){
  const next=card.variants.find(v=>v.id===id&&!v.disabled)?.offer
  if(!next||next.id===props.selected)return
  preferences.value[card.key]=next.id
  emit(card.item.id===props.selected?'switchModel':'choose',next)
}
const count=ref(6)
const choices=computed(()=>results.value.slice((page.value-1)*count.value,page.value*count.value))
function pick(o) {
  if(!o||soldOut(o))return
  if(o.id===props.selected) sheet.value=o
  else emit('choose',o)
}
function monthly(o) {
  return o.family==='ros' && o.id===props.selected && props.storagePrice>0 ? props.storagePrice : null
}
const categoryOptions=computed(()=>categories.value.map(value=>({value,label:value})))
function jump(set,key,value) {
  const matches=set.filter(o=>o[key]===value)
  if(!matches.length) return
  if(props.plan[key]===value)return
  if(key==='category')showRegions.value=false
  preferences.value={}
  query.value=''
  stock.value=false
  page.value=1
  const next=matches.sort(byEntry).find(o=>!soldOut(o))
  if (next) emit('choose',next)
  else emit('browse',matches[0])
}
watch([query,stock],()=>page.value=1)
// The sidebar can also change the category while this picker stays mounted.
watch(()=>props.plan.category,()=>{
  showRegions.value=false
  preferences.value={}
  query.value=''
  stock.value=false
})
// A selection inside this list must not undo a page turn during a slow request.
watch([()=>props.plan.category,()=>props.plan.region,()=>props.plan.group,()=>props.plan.charge],()=>{
  const index=results.value.findIndex(c=>c.item.id===props.selected)
  page.value=Math.max(1,1+Math.floor(index/count.value))
},{immediate:true})
const chargeHints = {
  package_traffic:'每月发放套餐流量，用完后限速。流量包单价见「配置与价格」。',
  package:'不限流量，出口速率以套餐带宽为准。',
  elastic:'选择所需配置后，查看各时长的价格。',
  elastic_dynamic:'费用随配置变化，可在购买时长中比较总价。'
}
const hint = computed(()=>props.plan.family==='ros'?'存储空间与带宽按套餐提供，超额单价见「配置与价格」。':billing(props.plan)==='套餐计费'?'':chargeHints[props.plan.charge])
</script>
<template>
  <div class="buyRow">
    <label>产品分类</label>
    <div class="mobileFamily"><t-select :model-value="plan.category" aria-label="切换产品分类" :options="categoryOptions" @change="v=>jump(plans,'category',v)"/></div>
    <div class="familyTabs" role="group" aria-label="产品分类">
      <button data-product-label v-for="option in categoryOptions" :key="option.value" :aria-pressed="plan.category===option.value" @click="jump(plans,'category',option.value)">{{ option.label }}</button>
    </div>
  </div>
  <div v-if="regions.length>1 || plan.region!=='全球'" class="buyRow"><label>地域</label>
    <div class="regionList">
      <div class="picks regionPicks">
        <button v-for="r in ordered.slice(0,limit)" :key="r" :aria-pressed="plan.region===r" @click="jump(byCat,'region',r)">
          <RegionFlag :zone="byCat.find(o=>o.region===r).zone" :region="r"/><span data-product-label>{{r}}</span>
        </button>
      </div>
      <template v-if="ordered.length>limit">
        <div id="otherAreas" class="regionFold" :class="{expanded:showRegions}" :inert="!showRegions">
          <div><div class="picks regionPicks">
            <button v-for="r in ordered.slice(limit)" :key="r" :aria-pressed="plan.region===r" @click="jump(byCat,'region',r)">
              <RegionFlag :zone="byCat.find(o=>o.region===r).zone" :region="r"/><span data-product-label>{{r}}</span>
            </button>
          </div></div>
        </div>
        <button class="moreAreas" aria-controls="otherAreas" :aria-expanded="showRegions" @click="showRegions=!showRegions">{{showRegions?'收起地域':'展开其余 '+(regions.length-limit)+' 个地域'}} <Glyph n="ChevronDown"/></button>
      </template>
    </div>
  </div>
  <div v-if="groups.length>1 || plan.line" class="buyRow lineRow">
    <label>{{ plan.line?'机房线路':'商品分组' }}</label>
    <ChoiceMenu kind="routes" :label="plan.line?'机房线路':'商品分组'" :choices="lines" :model-value="plan.group"
      @update:model-value="v=>jump(byRegion,'group',v)" v-slot="{item:l}">
      <Glyph n="Internet" class="lineIcon"/>
      <span class="routeLabel">
        <span class="routeName"><b data-product-label>{{l.label}}</b></span>
        <span v-if="l.tags.length" class="networkTags"><span v-for="tag in l.tags" :key="tag" data-product-label class="routeTag">{{tag}}</span></span>
      </span>
      <span class="routePrice">{{l.price}}</span>
    </ChoiceMenu>
  </div>
  <BandwidthPicker v-if="compareBandwidth" :items="byGroup" :selected="plan.charge" @change="key=>jump(byGroup,'charge',key)"/>
  <div v-else-if="charges.length>1 || billing(plan)" class="buyRow"><label>计费方式</label>
    <div><div class="picks chargePicks"><button v-for="key in charges" :key="key" :aria-pressed="plan.charge===key" @click="plan.charge!==key && jump(byGroup,'charge',key)">{{billing(plan,key) || key}}</button></div>
      <p class="chargeHint" v-if="hint"><Glyph n="InfoCircle"/>{{hint}}</p>
    </div>
  </div>
  <div class="specTools">
    <h3>{{plan.family==='domain'?'域名后缀':'套餐选择'}} <small>{{ results.length }} 项</small></h3>
    <label v-if="candidates.some(o=>o.stock!=null||o.soldOut!=null)"><input type="checkbox" v-model="stock"> 仅看有货</label>
    <input v-if="candidates.length>6" v-model="query" type="search" aria-label="搜索当前套餐" :placeholder="plan.family==='domain'?'搜索后缀':'名称、规格或机型'">
  </div>
  <div v-if="!choices.length" class="pickPages">当前筛选没有匹配项 <button class="link" @click="query='';stock=false">清除筛选</button></div>
  <Pager v-model:page="page" v-model:size="count" :total="results.length" :sizes="[6,12,24,48]">
    <div class="offerGrid" :key="JSON.stringify([plan.category,plan.region,plan.group,plan.charge,page])">
      <article v-for="card in choices" :key="card.key" class="offerCard"
        :class="{active:card.item.id===selected && !soldOut(card.item),sold:soldOut(card.item)}">
        <div class="planHeader">
          <button type="button" class="chooseOffer planName" :disabled="soldOut(card.item)"
            :aria-pressed="!soldOut(card.item) && card.item.id===selected" @click="pick(card.item)">
            <span>{{title(card.item)}}</span><Glyph n="CheckCircle" aria-hidden="true" />
          </button>
          <StockBadge :item="card.item"/>
        </div>
        <ChoiceMenu v-if="card.variants.length" kind="models" :label="title(card.item)+' 机型'" :model-value="card.item.id"
          :choices="card.variants" @update:model-value="id=>switchModel(card,id)" v-slot="{item:v,trigger}">
          <Glyph v-if="trigger" n="GridView" class="cpuMark"/>
          <span class="modelName">
            <span class="modelTitle"><span :title="trigger?v.label:undefined">{{v.label}}</span><b v-if="!trigger">{{v.price}}</b></span>
            <span v-if="!trigger" class="modelInfo">
              <span>{{v.description}}</span><span v-if="!v.disabled && (v.offer.stock!=null||v.offer.soldOut!=null)" class="modelStock">{{stockLabel(v.offer)}}</span>
            </span>
          </span>
          <span v-if="trigger" class="modelSwitch">切换</span>
        </ChoiceMenu>
        <span v-else-if="machineLabel(card.item)" class="offerRoute"><Glyph n="GridView"/>{{machineLabel(card.item)}}</span>
        <span v-else-if="card.item.name && !title(card.item).includes(card.item.name)" class="offerRoute"><Glyph n="Server"/>{{card.item.name}}</span>
        <OfferSpecs v-if="!card.item.presentation?.html" :spec="card.item.spec"/>
        <Presentation v-if="card.item.presentation" :config="card.item.presentation" :offer="card.item"/>
        <span v-if="card.item.description && card.item.description!==card.item.spec" class="planNote">{{card.item.description}}</span>
        <div class="pickMeta">
          <small v-if="soldOut(card.item)" class="unavailableText">补货后可选</small>
          <span class="cardPrice" v-else-if="!card.item.metered && card.item.periods[0].price>0">
            <strong>¥{{money(monthly(card.item) ?? card.item.periods[0].price)}}<small> / {{monthly(card.item)?'月':card.item.periods[0].months===1?'月起':card.item.periods[0].label+'起'}}</small></strong>
            <small v-if="card.item.hardware?.ipRates?.length && !soldOut(card.item)">含{{card.item.hardware.ipRates[0].id==='nat'?'共享 NAT':card.item.hardware.ipRates[0].label}}</small>
          </span>
          <small v-else>{{card.item.metered?'仅展示':'查看价格'}}</small>
          <button v-if="!soldOut(card.item)" type="button" class="previewOffer" aria-haspopup="dialog"
            :aria-label="title(card.item)+' 配置与价格'" @click="sheet=card.item">配置与价格 <Glyph n="ChevronRight"/></button>
        </div>
      </article>
    </div>
  </Pager>
  <ConfigSheet v-if="sheet" :item="sheet" :storage-price="monthly(sheet)" @close="sheet=null"/>
</template>
