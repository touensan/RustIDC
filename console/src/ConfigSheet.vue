<script setup>
import { ref, computed, onMounted, onBeforeUnmount } from 'vue'
import { title, details, ipPrice, perGB, packRule, diskRule, dataDiskRule } from './productInfo'
import { money } from './model'
import RegionFlag from './RegionFlag.vue'
import PriceHint from './PriceHint.vue'
import ReturnRules from './ReturnRules.vue'

const props=defineProps({item:{type:Object,required:true},storagePrice:Number})
const emit=defineEmits(['close'])
const card=ref(null)
const h=computed(()=>props.item.hardware||{})
const price=computed(()=>props.item.periods?.[0])
const facts=computed(()=>details(props.item))
onMounted(()=>card.value.showModal())
onBeforeUnmount(()=>card.value?.close())
</script>
<template>
  <dialog ref="card" class="configSheet" aria-labelledby="previewName" @close="emit('close')" @click.self="card.close()">
    <article tabindex="-1" autofocus>
      <header>
        <h2 id="previewName"><RegionFlag :zone="item.zone" :region="item.region"/><span>{{title(item)}}</span></h2>
        <button type="button" aria-label="关闭套餐详情" @click="card.close()">×</button>
        <div class="basePrice" v-if="price?.price>0 && !item.metered">
          <span>{{title(item).includes(item.name)?'套餐价格':item.name}}</span>
          <strong>¥{{money(storagePrice ?? price.price)}} <small>/ {{storagePrice?'月':price.label+'起'}}</small></strong>
        </div>
      </header>
      <div class="sheetScroll">
        <dl v-if="facts.length">
          <div v-for="[key,value] in facts" :key="key"><dt>{{key}}</dt><dd>{{value}}</dd></div>
        </dl>
        <section v-if="item.afterSale?.enabled">
          <h3><Glyph n="Secured"/>退订与售后</h3>
          <ReturnRules :policy="item.afterSale" :paid="price?.price"/>
        </section>
        <section v-if="h.ipRates?.length">
          <h3><Glyph n="Internet"/>公网 IP <PriceHint label="公网 IP 计费">下列价格按一个地址每月计算。共享 NAT 不分配独立地址。</PriceHint><small v-if="h.ipRates.some(v=>v.id!=='nat')">每台最多 {{item.ipLimit||1}} 个独立地址</small></h3>
          <div v-for="(ip,i) in h.ipRates" :key="ip.id" class="rateRow">
            <span>{{ip.label}} <small v-if="!i" class="included">起价已含</small></span><b>{{ipPrice(ip)}}</b>
          </div>
        </section>
        <section v-if="h.diskRates?.length">
          <h3><Glyph n="HardDiskStorage"/>系统盘 <PriceHint label="系统盘扩容">{{diskRule}}</PriceHint></h3>
          <div v-for="d in h.diskRates" :key="d.id" class="rateRow">
            <span>{{d.name}} · 含 {{d.base}} GB</span><b>扩容 ¥{{money(d.fen)}}/GB/月</b>
          </div>
          <p v-if="h.diskRates[0].backupFen">单价含备份费 ¥{{money(h.diskRates[0].backupFen)}}/GB/月。</p>
        </section>
        <section v-if="h.dataDiskRates?.length">
          <h3><Glyph n="HardDiskStorage"/>数据盘 <PriceHint label="数据盘计费">{{dataDiskRule}}</PriceHint><small>随主机计费 · 可后续加购</small></h3>
          <div v-for="d in h.dataDiskRates" :key="d.id" class="rateRow">
            <span>{{d.name}}</span><b>¥{{money(d.fen)}}/GB/月</b>
          </div>
        </section>
        <section v-if="h.base_disk || h.data_disk">
          <h3><Glyph n="HardDiskStorage"/>磁盘扩容</h3>
          <div v-for="key in ['base_disk','data_disk'].filter(k=>h[k])" :key="key" class="rateRow">
            <span>{{key==='base_disk'?'系统盘':'数据盘'}}<template v-if="h[key].base"> · {{h[key].base}} GB 起</template></span>
            <b>¥{{money(h[key].fen)}}/GB/月</b>
          </div>
        </section>
        <section v-if="item.charge==='package_traffic'">
          <h3><Glyph n="ChartLine"/>加购流量 <PriceHint label="流量包">{{packRule}}</PriceHint></h3>
          <div v-for="pack in h.packs" :key="pack.gb" class="rateRow pack">
            <span>{{pack.gb}} GB <small>¥{{money(pack.fen)}}/包</small></span><b>{{perGB(pack)}}</b>
          </div>
          <p>{{!h.packs?.length?'此套餐没有流量包，用完后限速。':item.afterSale?.enabled?'确认收货后，可在实例页加购。':'可在开通后到实例页加购。'}}</p>
        </section>
        <section v-if="h.extraStorage>0 || h.extraTransfer>0">
          <h3><Glyph n="ChartLine"/>超额计费 <PriceHint label="超额计费">超出套餐额度后，存储空间与流量按各自单价分别计费。</PriceHint></h3>
          <div v-if="h.extraStorage>0" class="rateRow"><span>额外存储</span><b>¥{{money(h.extraStorage)}}/GB</b></div>
          <div v-if="h.extraTransfer>0" class="rateRow"><span>额外流量</span><b>¥{{money(h.extraTransfer)}}/GB</b></div>
        </section>

      </div>
    </article>
  </dialog>
</template>
<style scoped>
:global(html:has(dialog.configSheet[open])){overflow:hidden}
.configSheet{position:fixed;inset:0;width:min(480px,100vw - 32px);max-width:none;max-height:none;margin:auto;padding:0;border:none;border-radius:14px;box-shadow:0 20px 70px #081a2e3b;background:var(--surface);color:var(--ink);font:inherit;line-height:1.55;overflow:hidden}
.configSheet::backdrop{background:rgb(10 19 32 / 45%)}
article{outline:none;display:flex;flex-direction:column;max-height:min(82dvh,740px);font-size:13px;font-variant-numeric:tabular-nums}
header{display:grid;grid-template-columns: minmax(0,1fr) 32px;align-items:center;gap:4px;padding:12px 18px 10px;border-bottom:1px solid var(--edge)}
h2{display:flex;align-items:center;gap:9px;font-size:16px;line-height:1.55;overflow-wrap:anywhere}
h2 span{text-wrap:balance}
h2 :deep(svg){flex:none;width:22px;height:15px;margin:0}
header button{width:38px;height:38px;margin-right:-7px;justify-self:end;border-radius:7px;font:22px/1 var(--td-font-family);color:var(--sub)}
header button:is(:hover,:focus-visible){background:var(--soft)}
header button:active{transform:scale(.94)}
.sheetScroll{overflow:auto;overscroll-behavior:contain;padding:14px 20px 18px}
.basePrice,.rateRow{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:3px 8px;overflow-wrap:anywhere}
.basePrice{grid-column:1/-1;color:var(--sub);font-size:13px}
.basePrice strong{font-size:18px;color:var(--amount);white-space:nowrap;line-height:1.4}
small,p{font-size:12px;color:var(--sub);font-weight:400}
p{margin:4px 0 0}
.configSheet dl{margin:0;gap:5px}
.configSheet dl dt{color:var(--sub)}
.configSheet dl dd{overflow-wrap:anywhere;text-wrap:pretty}
.sheetScroll>:first-child{margin-top:0;padding-top:0;border-top:0}
.sheetScroll>*+*{margin-top:12px;padding-top:10px;border-top:1px solid var(--edge)}
h3{display:flex;align-items:center;min-height:30px;font-size:14px}
h3 small{margin-left:auto;text-align:right}
h3 svg{color:var(--rail);font-size:16px;margin-right:7px}
.rateRow{padding:3px 0;color:var(--sub)}
.rateRow b{font-weight:550;color:var(--ink)}
.pack small{margin-left:6px}
.included{font-size:12px;color:var(--rail);background:var(--soft);border-radius:5px;padding:2px 5px}
.footnote{color:var(--sub);margin:10px 0 0}
@media (max-width:370px){.sheetScroll{padding:12px 13px}.rateRow{font-size:12px}h2{font-size:15px}}
@media(prefers-reduced-motion:no-preference){
 .configSheet[open]{animation:showCard .2s cubic-bezier(.16,.78,.28,1)}
 .configSheet[open]::backdrop{animation:dim .16s ease-out}
 @keyframes showCard{from{transform:translateY(7px) scale(.972);opacity:0}}
 @keyframes dim{from{opacity:0}}
}
</style>
