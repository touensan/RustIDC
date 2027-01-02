<script setup>
import {onMounted,ref,onUnmounted} from 'vue'
import {api} from './api'
import {time} from './model'
import {copy} from './cloud'
import Hosting from './Hosting.vue'
import SpecArt from './SpecArt.vue'
import './native.css'
const db=ref({offers:[],hosts:[]}),error=ref(''),note=ref(''),busy=ref(false),period=ref({}),progress=ref(),sites=ref({}),quote=ref(),order=ref(),domain=ref(false)
import {states,taskLabel} from './nativeStatus'
const money=n=>'¥'+(n/100).toFixed(2)
const loading=ref(true)
let timer,disposed=false
async function load(){
 clearTimeout(timer)
 loading.value=true;error.value=''
 try{
  const [native,network]=await Promise.all([api('/native'),api('/hosting')])
  sites.value=Object.fromEntries(network.sites.map(s=>[s.id,s]))
  db.value=native;note.value=native.hosts.length?note.value:''
  for(const o of db.value.offers)period.value[o.id]??=Object.keys(o.prices)[0]
  if(!disposed&&db.value.hosts.some(h=>/\/(ready|sent|verify)$/.test(h.task)))timer=setTimeout(load,5000)
 }catch(e){error.value=e.message}finally{loading.value=false}
}
const go=()=>{location.hash='#/create/rcs'}
onMounted(load);onUnmounted(()=>{disposed=true;clearTimeout(timer)})
async function run(fn){
 if(busy.value)return
 busy.value=true;error.value='';note.value=''
 try{await fn()}catch(e){error.value=e.message}finally{busy.value=false;progress.value=null}
}
function start(v){run(async()=>{order.value=null;quote.value=await api('/native/quote',v)})}
function checkout(){run(async()=>{
 if(!order.value)order.value=await api('/orders',{quoteId:quote.value.quoteId})
 if(order.value.total)await api('/orders/'+order.value.id+'/pay',{})
 note.value='订单已提交，可在我的主机查看实例状态。';quote.value=null;order.value=null;await load()
})}
function files(h,file){
 run(async()=>{
  let body={id:h.id,op:'rollback'}
  if(file){

   const zip=/\.zip$/i.test(file.name)
   if(zip&&!window.confirm('整站发布将替换当前版本，确认继续？'))return
   progress.value={id:h.id,value:0}
   const encode=blob=>new Promise((ok,no)=>{const reader=new FileReader();reader.onload=()=>ok(reader.result.split(',')[1]);reader.onerror=no;reader.readAsDataURL(blob)})
   const chunk=2*1024*1024
   if(file.size>chunk){
    const hex=bytes=>Array.from(bytes,b=>b.toString(16).padStart(2,'0')).join('')
    const upload=hex(crypto.getRandomValues(new Uint8Array(16)))
    const sha256=hex(new Uint8Array(await crypto.subtle.digest('SHA-256',await file.arrayBuffer())))
    for(let offset=0;offset<file.size;offset+=chunk){
     progress.value.value=Math.floor(100*offset/file.size)
     const data=await encode(file.slice(offset,offset+chunk))
     await api('/native/files',{id:h.id,op:'part',name:zip?null:file.name,upload,sha256,offset,fileSize:file.size,data})
     let done=false
     for(let i=0;i<60;i++){
      await new Promise(resolve=>setTimeout(resolve,2000))
      const task=(await api('/native')).hosts.find(x=>x.id===h.id)?.task
      if(task==='part/done'){done=true;break}
      if(!['part/ready','part/sent','part/retried'].includes(task))break
     }
     if(!done)throw Error('分片尚未确认，请核对任务状态后重试')
    }
    note.value='上传已确认';await load();return
   }
   body={id:h.id,op:zip?'publish':'upload',name:file.name,data:await encode(file)}
  }else if(!window.confirm('确认回退上一版？'))return
  if(file)progress.value.value=0
  await api('/native/files',body);note.value='任务已提交，请查看运行结果。';await load()
 })
}
function address(h){
 const s=sites.value[h.id]
 if(h.state!=='running'||!['active','partial_error','partial'].includes(s?.state))return
 return s.domains.find(d=>d.state==='active')?.domain
}
function volume(n){
 if(n==null)return '未记录'
 const [scale,unit]=n>=1073741824?[1073741824,'GiB']:n>=1000000?[1000000,'MB']:n>=1024?[1024,'KiB']:[1,'B']
 return Number((n/scale).toFixed(2))+' '+unit
}
const usage=h=>[['磁盘',h.meter.disk_bytes,h.limits?.diskBytes],['本月流量',h.meter.bytes,h.limits?.trafficBytes]]
const when=d=>d?'第 '+d+' 天':'立即'
const specs=s=>({'磁盘':volume(s.disk_bytes),'月流量':volume(s.traffic_bytes),'带宽':s.mbps+' Mbps','并发':s.concurrency,'域名':s.domain_limit,'文件':s.inode})
</script>
<template>
 <section class="native-area">
  <header class="native-card native-head"><div><h1>{{db.hosts.length?'我的主机':'网站主机'}}</h1><p>上传网页即可发布，绑定自己的域名后对外访问</p></div>
   <t-button theme="default" variant="outline" :loading="loading" @click="load"><template #icon><Glyph n="Refresh"/></template>刷新</t-button></header>
  <p v-if="error&&!quote" class="native-warn" role="alert">{{error}}</p><p v-if="note">{{note}}</p>
  <article v-for="h in db.hosts" :key="h.id" class="native-card native-pair">
   <div class="native-stack">
    <div class="native-tools"><strong>{{h.name}}</strong><t-tag :theme="h.state==='running'?'success':'default'" variant="light">{{states[h.state]}}</t-tag></div>
    <p v-if="h.reason" class="native-warn">暂停原因　{{h.reason}}</p>
    <p v-if="h.task&&!h.task.endsWith('/done')">{{taskLabel(h.task)}}<span v-if="h.taskReason"> · {{h.taskReason}}</span></p>
    <template v-if="h.state==='running'">
     <a v-if="address(h)" :href="'https://'+address(h)" target="_blank" rel="noopener noreferrer">打开网站　{{address(h)}} ↗</a>
     <p v-else>{{sites[h.id]?.domains.length?'等待域名生效':'先绑定域名'}}</p>
     <div class="native-drop" @dragover.prevent @drop.prevent="$event.dataTransfer.files.length===1 ? files(h,$event.dataTransfer.files[0]) : error='请拖放一个文件'">
      <input type="file" hidden :disabled="busy" @change="e=>{if(e.target.files[0])files(h,e.target.files[0]);e.target.value=''}">
      <t-button :disabled="busy" @click="$event.currentTarget.parentElement.querySelector('input').click()">上传网页</t-button>
      <p>拖放单个文件，或使用 ZIP 替换整站</p>
      <template v-if="progress?.id===h.id"><span>正在上传，请勿关闭页面</span><t-progress v-if="progress.value" :percentage="progress.value"/><progress v-else aria-label="正在上传"/></template>
     </div>
     <div><t-button variant="text" theme="primary" :disabled="busy" @click="files(h)">回退上一版</t-button></div>
    </template>
    <p>提前 {{h.expiry.window}} 天可续期。到期后{{when(h.expiry.suspend)}}停止访问，数据保留至到期后第 {{h.expiry.purge}} 天，届时删除。{{h.refund?'支持申请退款':'不支持退款'}}。</p>
   </div>
   <div class="native-stack">
    <div class="native-tools"><strong>域名解析</strong><t-button theme="default" @click="domain=true">绑定域名</t-button></div>
    <div class="native-tools" v-if="sites[h.id]?.alias"><span>{{sites[h.id].direct?(sites[h.id].alias.includes(':')?'AAAA':'A'):'CNAME'}}</span><code>{{sites[h.id].alias}}</code><t-button variant="text" theme="primary" @click="copy(sites[h.id].alias)">复制</t-button></div>
    <div v-for="[label,used,total] in usage(h)" :key="label">
     <div class="native-tools"><strong>{{label}}</strong><span>已用 {{volume(used)}} / {{volume(total)}}</span></div>
     <t-progress v-if="used!=null&&total" :label="false" :percentage="Math.min(100,used*100/total)"/>
    </div>
    <p v-if="h.meter.gap">本月部分流量尚未记录</p>
    <div class="native-tools" v-if="h.expires&&['running','suspended','isolated'].includes(h.state)">
     <strong>{{time(h.expires)}} 到期</strong>
     <t-button :disabled="busy||!!h.pending||Date.now()<h.expires-h.expiry.window*86400000" @click="start({instanceId:h.id})">{{h.pending?'待支付':'续期'}}</t-button>
    </div>
    <p v-if="h.expires">{{h.renew==='auto'||(h.renew==='freeManual'&&h.price)?'自动续期':'手动续期'}} · {{money(h.price)}} / {{h.price?h.period:h.freeDays}} 天</p>
   </div>
  </article>
  <t-dialog placement="center" v-if="domain" visible header="域名管理" width="min(900px,96vw)" :footer="false" @close="domain=false;load()"><div class="native-scroll"><Hosting/></div></t-dialog>
  <Hosting v-if="!db.hosts.length&&Object.keys(sites).length"/>
  <h2 v-if="db.offers.length">选购套餐</h2>
  <div v-else-if="!db.hosts.length&&!error" class="native-card native-empty">
   <template v-if="loading"><p>正在读取主机…</p></template>
   <template v-else><SpecArt/><strong>暂无可订购的网站主机</strong><p>套餐上架后会显示在这里。需要完整服务器环境，可以选购云服务器。</p>
    <t-button @click="go">选购云服务器</t-button></template>
  </div>
  <div class="native-plans">
   <article class="native-card" v-for="o in db.offers" :key="o.id">
    <h3>{{o.name}}</h3>
    <p>静态网站 · 共享资源，最高可达，不保证跑满</p>
    <dl class="native-spec"><div v-for="(value,label) in specs(o.spec)" :key="label"><dt>{{label}}</dt><dd>{{value}}</dd></div></dl>
    <p>{{o.requireKyc?'需要实名':'无需实名'}} · {{o.maxPerUser?'每人限购 '+o.maxPerUser+' 台':'不限购'}} · 剩余 {{o.available}} 台</p>
    <p>{{o.renew==='auto'||(o.renew==='freeManual'&&o.prices[period[o.id]])?'到期自动续期，付费周期从钱包扣款':'需要手动续期'}} · {{o.refund?'支持申请退款':'不支持退款'}}</p>
    <div class="native-tools"><t-select aria-label="购买周期" style="flex:1;min-width:135px" v-model="period[o.id]" :options="Object.entries(o.prices).map(([value,n])=>({value,label:value+' 天 · '+money(n)}))"/>
     <t-button :disabled="!o.available||busy" @click="start({offerId:o.id,period:period[o.id]})">立即订购</t-button></div>
   </article>
  </div>
  <t-dialog placement="center" v-if="quote" visible :header="quote.instanceId?'确认主机续期':'确认主机订单'" width="min(480px,95vw)" :footer="false" @close="quote=null">
   <div class="native-area"><strong>{{quote.name}} · {{money(quote.amount)}}</strong>
    <p>{{quote.amount?'使用钱包余额支付。':'本单无需支付。'}}{{order?'已生成订单，也可在订单页继续处理。':''}}</p>
    <p class="native-warn" role="alert">{{error}}</p><t-button :loading="busy" @click="checkout">{{quote.amount?'确认支付':'确认提交'}}</t-button>
   </div>
  </t-dialog>
 </section>
</template>
