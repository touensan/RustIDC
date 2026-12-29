<script setup>
import {computed,ref,onMounted} from 'vue'
import {api} from './api'
import {money,time} from './model'
import SectionTabs from './SectionTabs.vue'
const props=defineProps({cloud:Object,staff:Boolean,preview:Boolean})
const c=props.cloud
const tab=ref(c?.param==='mine'?1:0),rows=ref([]),busy=ref(false),error=ref(''),notice=ref(''),query=ref(''),region=ref(''),sort=ref('new')
const modal=ref(''),item=ref({}),rid=ref(''),price=ref(''),password=ref(''),checked=ref(false)
const states={review:'待审核',listed:'出售中',withdrawn:'已下架',sold:'已成交',rejected:'未通过',expired:'已到期'}
const labels={buy:'确认购买',sell:'出售实例',withdraw:'撤回挂牌',approve:'审核上架',reject:'下架商品'}
const choices=computed(()=>c?.db.resources.filter(r=>r.stockRate&&!r.listing&&r.expires>Date.now()+86400000&&r.policy?.power!==false&&r.status==='已激活').map(r=>({value:r.id,label:r.name+' · '+r.id}))||[])
const shown=computed(()=>{
 const list=rows.value.filter(x=>props.staff?[x.state==='review',x.state==='listed',!['listed','review'].includes(x.state)][tab.value]:[x.state==='listed',x.mine,!!x.orderId][tab.value])
 return list.filter(x=>(!region.value||x.region===region.value)&&[x.name,x.region,x.image,x.id].join(' ').toLowerCase().includes(query.value.toLowerCase().trim())).sort((a,b)=>sort.value==='price'?a.ask-b.ask:sort.value==='term'?b.expires-a.expires:b.created-a.created)
})
const regions=computed(()=>[{label:'全部地区',value:''},...Array.from(new Set(rows.value.map(x=>x.region)),value=>({value,label:value}))])
async function refresh(){
 if(props.preview||c?.db.visitor)return
 busy.value=true;error.value=''
 try{rows.value=await api(props.staff?'/admin/exchange':'/exchange')}
 catch(e){error.value=e.message}
 finally{busy.value=false}
}
function open(action,x={}){
 item.value=x;checked.value=false;price.value=password.value=error.value=notice.value=''
 rid.value=c?.param==='sell'?c.tab:'';modal.value=action
}
function close(){if(!busy.value){modal.value=password.value=error.value=''}}
onMounted(async()=>{await refresh();if(c?.param==='sell'&&!c.db.visitor)open('sell')})
async function submit(){
 if(busy.value||!checked.value)return
 const action=modal.value,x=item.value
 const ask=Math.round(Number(price.value)*100)
 if(action==='sell'&&(!choices.value.some(o=>o.value===rid.value)||!/^\d+(\.\d{1,2})?$/.test(price.value)||ask<1||ask>100000000)){error.value='请选择实例并输入 0.01 至 100 万元的价格';return}
 busy.value=true;error.value=''
 try{
  const path=action==='sell'?'/exchange':(props.staff?'/admin':'')+'/exchange/'+x.id+'/'+action
  const result=await api(path,{confirmed:true,...(props.staff?{password:password.value}:action==='sell'?{instanceId:rid.value,ask}:action==='buy'?{ask:x.ask}:{})})
  modal.value=''
  if(c)await c.refresh(false)
  if(action==='buy'){c.go('order/'+result.orderId);return}
  notice.value=action==='sell'?'已提交审核，审核通过后买家即可购买。':'操作成功'
  if(action==='sell')tab.value=1
  await refresh()
 }catch(e){error.value=e.message}
 finally{busy.value=false;password.value=''}
}
</script>
<template>
<article class="panel exchange">
 <div class="topline">
  <h2 v-if="!staff">交易市场</h2><span class="quiet">{{staff?'核对实例归属与数据清理情况后再上架':'一口价转让 · 保留原到期时间 · 免手续费'}}</span>
  <div class="buttons" v-if="!preview&&!c?.db.visitor"><t-button variant="outline" theme="default" :disabled="busy" @click="refresh"><Glyph n="Refresh"/>刷新</t-button>
   <t-button v-if="!staff" :disabled="busy" @click="open('sell')"><Glyph n="Cart"/>出售实例</t-button></div>
 </div>
 <SectionTabs v-model="tab" :items="staff?['待审核','出售中','历史记录']:['在售实例','我的上架','我买到的']"/>
 <p v-if="preview">体验模式不展示真实交易。</p>
 <t-button v-else-if="c?.db.visitor" @click="c.go('login')">登录查看交易市场</t-button>
 <template v-else>
 <div class="filters"><t-input v-model="query" placeholder="搜索配置、系统或编号" clearable/><t-select v-model="region" :options="regions"/><t-select v-model="sort" :options="[{value:'new',label:'最新上架'},{value:'price',label:'价格从低到高'},{value:'term',label:'剩余时间最长'}]"/></div>
 <p v-if="!modal&&(error||notice)" role="status" :class="error?'ops-warn':'ops-good'">{{error||notice}}</p>
 <p v-if="!shown.length" class="empty">{{busy?'正在读取…':'暂无符合条件的交易'}}</p>
 <div class="shelf">
  <section v-for="x in shown" :key="x.id">
   <div class="topline"><Glyph n="Server"/><b>{{x.name}}</b><span class="tag">{{states[x.state]}}</span></div>
   <p>{{x.region}} · {{x.image||'镜像待核对'}}</p>
   <p>到期　{{time(x.expires)}}</p>
   <p>续费　{{x.renew?'¥'+money(x.rate)+' / 30 天':'不开放'}}</p>
   <p v-if="staff">实例 {{x.instanceId}} · 卖家 {{x.seller}}</p>
   <p v-if="staff||x.mine" class="quiet">{{x.id}}</p>
   <div class="topline bottom"><strong>¥{{money(x.ask)}}</strong>
    <div class="buttons" v-if="staff">
     <t-button v-if="['review','listed'].includes(x.state)" theme="default" variant="outline" @click="open('reject',x)">下架</t-button>
     <t-button v-if="x.state==='review'" @click="open('approve',x)">审核</t-button>
    </div>
    <div v-else class="buttons">
     <t-button v-if="x.mine&&['review','listed'].includes(x.state)" theme="default" variant="outline" @click="open('withdraw',x)">撤回</t-button>
     <t-button v-else-if="x.orderId" @click="c.go('order/'+x.orderId)">查看订单</t-button>
     <t-button v-else-if="x.state==='listed'" @click="open('buy',x)"><Glyph n="Cart"/>立即购买</t-button>
    </div>
   </div>
  </section>
 </div></template>
 <t-dialog v-if="modal" visible :header="labels[modal]" :footer="false" placement="center" width="min(480px,94vw)" :close-on-overlay-click="false" @close="close">
  <form class="tradeForm" @submit.prevent="submit">
   <template v-if="modal==='sell'">
    <label>可转让的自有实例<t-select v-model="rid" :options="choices" filterable placeholder="请选择实例"/></label>
    <p>仅支持剩余超过 24 小时的自有实例。提交后锁定电源操作、续费和过户，24 小时未成交自动撤回。</p>
    <label>出售价格（元）<t-input v-model="price" placeholder="输入一口价"/></label>
   </template>
   <template v-else>
    <b>{{item.name}} · ¥{{money(item.ask)}}</b>
    <p>到期时间　{{time(item.expires)}}</p>
    <template v-if="modal==='buy'">
     <p>余额 ¥{{money(c.db.balance)}}　扣款 ¥{{money(item.ask)}}</p>
     <p>成交后转入“我的产品”，仅转移剩余租期和控制台权限。系统登录凭据需向管理员另行确认。</p>
    </template>
    <p v-if="staff">实例 {{item.instanceId}} · {{item.seller}}</p>
   </template>
   <t-input v-if="staff" v-model="password" type="password" placeholder="管理员登录密码" autocomplete="current-password"/>
   <label><input v-model="checked" type="checkbox"/> {{modal==='sell'?'已清除个人数据并撤销原登录凭据，同意成交后失去控制权':modal==='approve'?'已核对实例归属、数据清理和旧凭据撤销情况':modal==='buy'?'已核对到期时间，同意从余额支付':'确认撤下该商品'}}</label>
   <p v-if="error" role="alert" class="ops-warn">{{error}}</p>
   <div class="buttons"><t-button variant="outline" theme="default" :disabled="busy" @click="close">取消</t-button><t-button type="submit" :disabled="!checked||staff&&!password" :loading="busy">{{modal==='sell'?'提交审核':labels[modal]}}</t-button></div>
  </form>
 </t-dialog>
</article>
</template>
<style scoped>
.topline,.buttons{display:flex;gap:9px;align-items:center;flex-wrap:wrap}
.buttons,.tag{margin-left:auto}.topline svg{margin-right:4px}
.exchange>.topline{margin-bottom:16px}
.filters{display:grid;grid-template-columns:2fr 1fr 1fr;gap:10px;margin-bottom:16px;max-width:780px}
.shelf{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(345px,100%),1fr));gap:16px}
.shelf section{padding:18px;border:1px solid var(--stroke);border-radius:12px;overflow-wrap:anywhere;line-height:1.75}
.shelf p{margin:8px 0;color:var(--sub)}
.shelf svg{color:var(--td-brand-color);font-size:18px}
.shelf button svg{color:inherit}
.tag{color:var(--td-brand-color);background:var(--soft);border-radius:14px;padding:2px 10px;font-size:12px}
.bottom{border-top:1px solid var(--stroke);margin-top:16px;padding-top:14px}
.bottom strong{font-size:21px}
.empty{text-align:center;padding:56px 10px;color:var(--sub)}
.tradeForm{display:grid;grid-template-columns:minmax(0,1fr);gap:15px;line-height:1.7;overflow-wrap:anywhere}
@media(max-width:650px){.filters{grid-template-columns:repeat(2,minmax(0,1fr))}.filters>:first-child{grid-column:1/-1}}
</style>
