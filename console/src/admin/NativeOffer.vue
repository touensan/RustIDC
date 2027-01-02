<script setup>
import {reactive,ref,computed} from 'vue'
import {api} from '../api'
const props=defineProps({row:Object})
const emit=defineEmits(['close','saved'])
const r=props.row,s=r.spec,days=reactive([...new Set([30,90,180,365,...Object.keys(r.prices||{}).map(Number)])].sort((a,b)=>a-b))
const extra=ref('')
function addPeriod(){
 const d=Number(extra.value)
 if(!Number.isInteger(d)||d<1||d>3650||days.includes(d))return
 days.push(d);days.sort((a,b)=>a-b);prices[d]='';extra.value=''
}
const f=reactive({name:r.name||'',supplier:'native',version:r.version,active:!!r.active,visibility:r.visibility||'public',
 kind:r.kind||'static',target:r.target||'',stock:r.stock??0,requireKyc:!!r.requireKyc,maxPerUser:r.maxPerUser??0,
 cpu:s?.cpu_millis??500,memory:s?.memory_mib??512,disk:s?s.disk_bytes/1e6:200,inode:s?.inode??4096,
 traffic:s?s.traffic_bytes/1073741824:10,mbps:s?.mbps??5,concurrency:s?.concurrency??8,domains:s?.domain_limit??5,
 renew:r.renew||'manual',freeDays:r.freeDays??30,refund:!!r.refund,
 expiry:{window:7,remind:7,suspend:0,isolate:7,purge:30,...r.expiry}})
const prices=reactive(Object.fromEntries(days.map(d=>[d,r.prices?.[d]!=null?r.prices[d]/100:''])))
const free=computed(()=>Object.values(prices).some(x=>x===0))
const groups=[...new Set(r.nodes.map(n=>n.group))]
const error=ref(''),busy=ref(false),apply=ref(false)
async function save(){
 if(busy.value)return
 if(!f.target){error.value='请选择节点或组';return}
 const rates=Object.fromEntries(days.filter(d=>prices[d]!=='').map(d=>[d,Math.round(prices[d]*100)]))
 if(!Object.keys(rates).length){error.value='请填写至少一个周期的售价';return}
 if(free.value&&!window.confirm('客户可免费领取。确认保存零元售价？'))return
 if(apply.value&&!window.confirm('将到期规则同步到 '+r.count+' 台已购主机，可能提前暂停或清理。确认继续？'))return
 busy.value=true
 try{
  await api('/admin/offers/'+(r.id||'new'),{...f,prices:rates,confirmFree:free.value,applyCount:apply.value?r.count:undefined})
  emit('saved')
 }catch(e){error.value=e.message}finally{busy.value=false}
}
</script>
<template>
 <t-dialog placement="center" visible header="商品编辑 · 自营主机" width="min(900px,96vw)" :footer="false" :close-on-overlay-click="false" @close="emit('close')">
  <form class="native-form" @submit.prevent="save">
   <div class="native-scroll">
    <h3>商品信息</h3>
    <div class="native-grid">
     <label>名称<input v-model.trim="f.name" required maxlength="64"></label>
     <label>类型<t-select v-model="f.kind" @change="f.active=false" :options="[{value:'static',label:'静态网站'},{value:'box',label:'root 小主机（内测，未开放）'}]"/></label>
     <label>调度范围<t-select v-model="f.target" placeholder="选择节点或组" :options="[...r.nodes.map(n=>({value:'node:'+n.id,label:n.name+' · '+(n.online&&n.enabled?'在线':'未就绪')})),...groups.map(g=>({value:'group:'+g,label:'组 · '+g}))]"/></label>
     <label>可见性<t-select v-model="f.visibility" :options="[{value:'public',label:'公开展示'},{value:'unlisted',label:'仅直链'},{value:'hidden',label:'隐藏'}]"/></label>
     <label>库存总量<input type="number" v-model.number="f.stock" min="0" required></label>
     <label>每人限购（0 不限）<input type="number" v-model.number="f.maxPerUser" min="0" required></label>
    </div>
    <h3>共享资源上限</h3><p>最高可达，不保证跑满。静态站 CPU 和内存仅用于调度，不向客户展示。</p>
    <div class="native-grid"><label v-for="(label,k) in {cpu:'调度 CPU（毫核）',memory:'调度内存（MiB）',disk:'磁盘（MB）',inode:'文件数',traffic:'月流量（GiB）',mbps:'带宽（Mbps）',concurrency:'并发连接',domains:'域名数'}" :key="k">{{label}}<input type="number" v-model.number="f[k]" min="1" required></label></div>
    <h3>各周期售价（元）</h3><p>留空停用该周期，续期沿用下单时的价格。</p>
    <div class="native-grid"><label v-for="d in days" :key="d">{{d}} 天<input type="number" v-model.number="prices[d]" min="0" step="0.01" placeholder="未定价"></label></div>
    <div class="native-tools native-period"><input aria-label="其他周期天数" v-model.number="extra" type="number" min="1" max="3650" placeholder="其他周期天数"><t-button theme="default" @click="addPeriod">添加周期</t-button></div>
    <p v-if="free" class="native-tip">客户可免费领取。{{!f.maxPerUser&&!f.requireKyc?'未限购且未要求实名，存在被批量领取的风险。':''}}</p>
    <h3>续期与到期处理</h3><p>到期后依次暂停、隔离、清理。清理比隔离至少晚一天，清理前再次通知。</p>
    <div class="native-grid">
     <label>续期方式<t-select v-model="f.renew" :options="[{value:'manual',label:'手动续期'},{value:'auto',label:'自动续期'},{value:'freeManual',label:'付费自动，免费手动'}]"/></label>
     <label>零元每次续期天数<input type="number" min="1" required v-model.number="f.freeDays"></label>
     <label v-for="(label,k) in {window:'提前可续（天）',remind:'提前提醒（天）',suspend:'逾期暂停（天）',isolate:'逾期隔离（天）',purge:'逾期清理（天）'}" :key="k">{{label}}<input type="number" v-model.number="f.expiry[k]" min="0" required></label>
    </div>
    <t-checkbox v-if="r.count" v-model="apply">同步到期规则至 {{r.count}} 台已购主机（保留原价格和规格）</t-checkbox>
    <div class="native-tools"><t-checkbox v-model="f.requireKyc">要求实名</t-checkbox><t-checkbox v-model="f.refund">允许退款</t-checkbox><t-checkbox v-model="f.active" :disabled="f.kind!=='static'">上架销售</t-checkbox></div>
    <p>上架前请核对在线节点、余量、规格、库存和价格。</p>
   </div>
   <div class="native-tools"><span class="native-warn" role="alert">{{error}}</span><t-button theme="default" @click="emit('close')">取消</t-button><t-button type="submit" :loading="busy">保存商品</t-button></div>
  </form>
 </t-dialog>
</template>
