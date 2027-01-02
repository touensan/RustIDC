<script setup>
import {states,taskLabel} from '../nativeStatus'
import {ref,onMounted} from 'vue'
import {api} from '../api'
import {time} from '../model'
import Editor from './Editor.vue'
import {OperatorFields,useVerification} from './StaffDesk.vue'
import '../native.css'
defineProps({local:Boolean,canPrice:Boolean})
const db=ref({nodes:[],hosts:[],offers:[]}),editing=ref(),dialog=ref(),error=ref(''),busy=ref(false),access=ref(),auth=useVerification()
import {copy} from '../cloud'
import {useView} from '../viewMode'
import {onPageRefresh} from '../pageRefresh'
const view=useView('card')
const gigs=mib=>Number((mib/1024).toFixed(1))
const labels={cpu_millis:'CPU',memory_mib:'内存',disk_bytes:'磁盘',mbps:'带宽'}
async function load(){
 error.value=''
 try{db.value=await api('/admin/native')}catch(e){error.value=e.message}
}
onMounted(load)
onPageRefresh(load)
function product(o={}){
 editing.value={...o,supplier:'native',nodes:db.value.nodes,count:db.value.hosts.filter(h=>h.offerId===o.id&&['running','suspended','isolated'].includes(h.state)).length}
}
function open(type,row={}){
 auth.reset();error.value='';access.value=null
 dialog.value={type,f:JSON.parse(JSON.stringify(type==='node'?{id:'',name:'',group:'',source:'',public:'',region:'overseas',httpPort:80,port:db.value.direct?443:18443,limits:{ram_floor:512,disk_floor:20,psi:50,swap_pages:256},water:20,enabled:false,rates:{cpu_millis:800,memory_mib:150,disk_bytes:200,mbps:100},...row}:{id:row.id,...(type==='rotate'?{enrolled:!!row.enrolled,ca:'production',directory:'',source:db.value.source||{custom:false}}:{}),op:'suspend',days:30,reason:'',confirm:''})),exists:!!row.id}
}
async function submit(){
 if(busy.value)return
 const {type,f}=dialog.value
 if(type==='node'&&(f.httpPort===f.port||f.httpPort!==80&&(f.httpPort<1024||[8080,19092].includes(f.httpPort))||!(db.value.direct&&f.port===443||f.port>=1024&&f.port<=65535&&![8080,19092].includes(f.port)))){
  error.value='请使用当前模式支持的端口，避开 8080 和 19092';return
 }
 busy.value=true
 try{
  const path=type==='revoke'?'rotate':type
  const result=await api('/admin/native/'+path,{...f,...(type==='node'?{}:auth.payload()),revoke:type==='revoke'})
  if(type==='rotate'&&result.ticket)access.value={...result,enrolled:f.enrolled}
  dialog.value=null;auth.reset();await load()
 }catch(e){error.value=e.message;auth.failed(e)}finally{busy.value=false}
}
</script>
<template>
 <section class="native-area">
  <article class="native-card">
   <header class="nodeHead">
    <div><h2>{{local?'自营主机商品':'自营主机节点'}}</h2>
     <p>{{local?'在自己的节点上开通网站空间。新商品默认不上架。':'节点主动连接平台，连续三次没有心跳就停止分配。停用只影响新分配，已有实例照常管理。'}}</p></div>
    <div class="nodeTools">
     <ViewSwitch v-if="local?db.offers.length:db.nodes.length" v-model="view"/>
     <t-button v-if="local&&canPrice" @click="product()"><template #icon><Glyph n="Add"/></template>新增主机商品</t-button>
     <t-button v-if="!local&&db.direct!=null" @click="open('node')"><template #icon><Glyph n="Add"/></template>新增节点</t-button>
    </div>
   </header>
   <p role="alert" v-if="error&&!dialog" class="native-warn">{{error}}</p>
   <template v-if="local">
    <p v-if="!db.offers.length" class="nodeEmpty">还没有自营主机商品。创建前请先在供应商管理添加节点。</p>
    <div v-else class="tableWrap" :data-view="view"><table class="rows">
     <thead><tr><th>商品</th><th>可售 / 总量</th><th>状态</th><th v-if="canPrice">操作</th></tr></thead>
     <tbody><tr v-for="o in db.offers" :key="o.id">
      <td class="cellTitle">{{o.name}}</td>
      <td data-label="可售 / 总量">{{o.available}} / {{o.stock}}</td>
      <td class="cellState"><span class="mark" :class="{good:o.active}">{{o.active?'已上架':'未上架'}}</span></td>
      <td v-if="canPrice" class="cellActs"><button class="link" @click="product(o)">编辑商品</button></td>
     </tr></tbody>
    </table></div>
   </template>
   <template v-else>
    <div v-if="access" class="nodeAccess">
     <b>仅显示一次，10 分钟内有效</b>
     <div><code>{{access.command}}</code><t-button theme="default" variant="outline" @click="copy(access.command)">{{access.enrolled?'复制轮换命令':'复制安装命令'}}</t-button></div>
     <p>在节点终端按提示输入一次码，勿写入命令历史。</p>
     <div><code>{{access.ticket}}</code><t-button theme="default" variant="outline" @click="copy(access.ticket)">复制一次码</t-button></div>
     <t-button @click="access=null">已保存，隐藏</t-button>
    </div>
    <p v-if="!db.nodes.length" class="nodeEmpty">还没有节点。添加后按提示在服务器上执行安装命令。</p>
    <div v-else class="tableWrap" :data-view="view"><table class="rows">
     <thead><tr><th>节点</th><th>公网地址</th><th>剩余资源</th><th>地址检查</th><th>新分配</th><th>状态</th><th>操作</th></tr></thead>
     <tbody><tr v-for="n in db.nodes" :key="n.id">
      <td class="cellTitle">{{n.name}}<small>{{n.id}} · {{n.group}} · {{n.region==='mainland'?'国内':'海外'}}</small></td>
      <td data-label="公网地址">{{n.public}}</td>
      <td data-label="剩余资源"><div v-if="n.capacity.available_mib!=null">内存 {{gigs(n.capacity.available_mib)}} GB<small>磁盘 {{n.capacity.free_gib??'—'}} GB</small></div><span v-else class="emptyValue">未上报</span></td>
      <td data-label="地址检查"><div v-if="n.capacity.address?.current||n.capacity.address?.blocked" :class="{danger:n.capacity.address.blocked}">{{n.capacity.address.blocked?(n.capacity.address.pending?'地址待同步':'节点地址异常'):'正常'}}
       <small v-if="n.capacity.address.blocked">暂停新售卖与开站</small>
       <small v-if="n.capacity.address.current">监听 {{n.capacity.address.current.source}} {{n.capacity.address.current.usable?'可用':'不可用'}}</small>
       <small v-if="n.capacity.address.current&&n.capacity.address.current.global.join()!==n.public">全局 IPv4 {{n.capacity.address.current.global.join('、')||'无'}}</small></div>
       <span v-else class="emptyValue">未上报</span></td>
      <td data-label="新分配"><div>{{n.enabled?'允许':'已停用'}}<small v-if="n.capacity.accepting===false" class="danger">暂无容量</small><small v-if="n.capacity.certificates" class="danger">临期证书 {{n.capacity.certificates}} 份</small></div></td>
      <td class="cellState"><span class="mark" :class="n.online?'good':'bad'">{{n.online?'在线':'离线'}}</span></td>
      <td class="cellActs"><button class="link" @click="open('node',n)">设置</button><button class="link" @click="open('rotate',n)">{{n.enrolled?'更换令牌':'安装命令'}}</button><button class="link danger" @click="open('revoke',n)">吊销</button></td>
     </tr></tbody>
    </table></div>
   </template>
  </article>
  <article v-if="!local&&db.hosts.length" class="native-card">
   <header class="nodeHead"><div><h2>主机实例 <small>共 {{db.hosts.length}} 台</small></h2></div><ViewSwitch v-if="!db.nodes.length" v-model="view"/></header>
   <div class="tableWrap" :data-view="view"><table class="rows">
    <thead><tr><th>实例</th><th>所在节点</th><th>到期时间</th><th>最近操作</th><th>状态</th><th>操作</th></tr></thead>
    <tbody><tr v-for="h in db.hosts" :key="h.id">
     <td class="cellTitle">{{h.name}}<small>{{h.id}}</small></td>
     <td data-label="所在节点">{{h.node||'—'}}</td>
     <td data-label="到期时间">{{h.expires?time(h.expires):'待交付'}}</td>
     <td data-label="最近操作"><div>{{taskLabel(h.task).replace(' · 完成','成功').replace(' · ','，')||'—'}}<small v-if="h.taskReason">{{h.taskReason}}</small></div></td>
     <td class="cellState"><span class="mark" :class="{good:h.state==='running',bad:h.state==='isolated'}">{{states[h.state]}}</span></td>
     <td class="cellActs"><button class="link" @click="open('action',h)">管理</button></td>
    </tr></tbody>
   </table></div>
  </article>
  <Editor v-if="editing" kind="offer" :row="editing" @close="editing=null" @save="editing=null;load()"/>
  <t-dialog placement="center" v-if="dialog" visible :header="{node:'主机节点',rotate:dialog.f.enrolled?'更换令牌':'安装命令',revoke:'吊销节点凭据',action:'管理实例'}[dialog.type]" :footer="false" width="min(680px,95vw)" @close="dialog=null;auth.reset()">
   <form class="native-form" @submit.prevent="submit">
    <div class="native-scroll">
     <template v-if="dialog.type==='node'">
      <h3>基本信息</h3>
      <div class="native-grid">
       <label v-for="(label,k) in {id:'节点标识',name:'显示名称',group:'节点组'}" :key="k">{{label}}<input required v-model.trim="dialog.f[k]" :disabled="k==='id'&&dialog.exists"><small>{{ {id:'小写字母、数字、短横线或下划线，保存后不可改。',name:'用于后台辨认这台机器。',group:'同组节点可共同承接商品。'}[k] }}</small></label>
       <label>实际区域<t-select v-model="dialog.f.region" :options="[{value:'overseas',label:'海外'},{value:'mainland',label:'国内'}]"/><small>按服务器实际所在位置选择。</small></label>
      </div>
      <h3>网络 · {{db.direct?'直连':'CDN'}}</h3>
      <div class="native-grid">
       <label>回源 IP<input required v-model.trim="dialog.f.source"><small>填写节点实际监听的 IPv4。使用端口转发时填写内网地址。</small></label>
       <label>公网 IP<input required v-model.trim="dialog.f.public"><small>填写外网访问的 IPv4。直连域名的 A 记录指向这里。</small></label>
       <label>HTTP 端口<input required type="number" min="80" max="65535" v-model.number="dialog.f.httpPort"><small>默认 80。替代端口需从公网 80 转发，以完成证书验证。</small></label>
       <label>HTTPS 回源端口<input required type="number" :min="db.direct?443:1024" max="65535" v-model.number="dialog.f.port"><small>{{db.direct?'直连默认 443':'CDN 默认 18443'}}，可选 1024 以上端口，避开 8080 和 19092。</small></label>
      </div>
      <template v-if="dialog.f.capacity?.address?.current">
       <p>上次基线 {{dialog.f.capacity.address.baseline.source}} / {{dialog.f.capacity.address.baseline.public}}，全局 IPv4 {{dialog.f.capacity.address.baseline.global.join('、')||'无'}}。</p>
       <p>当前监听 {{dialog.f.capacity.address.current.source}} {{dialog.f.capacity.address.current.usable?'可用':'不可用'}}，全局 IPv4 {{dialog.f.capacity.address.current.global.join('、')||'无'}}。使用 NAT 时请另核对公网映射。</p>
       <t-checkbox v-model="dialog.f.confirmAddress">已核实上述 IP，保存并下发新地址，等待心跳确认</t-checkbox>
       <p>已有站点保留。请同步更新直连 DNS 或 CDN 回源 IP，并检查证书及续签验证。</p>
      </template>
      <h3>容量与保护</h3>
      <label>安全保留（%）<input required type="number" min="0" max="99" v-model.number="dialog.f.water"><small>默认保留 20% 资源，余量不足时停止新分配。</small></label>
      <details><summary>高级设置 · 水位与超售倍率</summary>
      <p>修改后请重新接入节点以更新水位。倍率 100% 表示一倍。</p>
      <div class="native-grid"><label v-for="(label,k) in {ram_floor:'内存保留 MiB',disk_floor:'磁盘保留 GiB',psi:'CPU 压力 %',swap_pages:'每秒交换页数'}" :key="k">{{label}}<input type="number" :min="k==='psi'||k==='swap_pages'?1:0" required v-model.number="dialog.f.limits[k]"><small>{{ {ram_floor:'可用内存下限，默认 512。',disk_floor:'剩余磁盘下限，默认 20。',psi:'压力上限，默认 50。',swap_pages:'换页速率上限，默认 256。'}[k] }}</small></label></div>
      <div class="native-grid"><label v-for="(label,k) in labels" :key="k">{{label}} 倍率（%）<input required type="number" min="1" max="10000" v-model.number="dialog.f.rates[k]"><small>默认 {{ {cpu_millis:800,memory_mib:150,disk_bytes:200,mbps:100}[k] }}%，控制可分配的{{label}}总量。</small></label></div>
      </details>
      <t-checkbox v-model="dialog.f.enabled">允许新分配</t-checkbox>
     </template>
     <template v-else>
      <p>{{dialog.f.id}}</p>
      <p v-if="dialog.type==='revoke'" class="native-warn">确认立即吊销令牌和未使用的一次码？节点将停止领取任务，需要重新接入。</p>
      <div v-else-if="dialog.type==='rotate'">
       <p v-if="dialog.f.enrolled">在原节点执行轮换命令，网站不中断。新码兑换成功前旧令牌继续有效，未使用的码 10 分钟后失效。</p>
       <div v-else class="native-stack">
        <p>Debian 12 已支持。Debian 13、Ubuntu 22.04 和 24.04 未完整验证。</p>
        <label>证书机构<t-select v-model="dialog.f.ca" :options="[{value:'production',label:'Let’s Encrypt 正式'},{value:'staging',label:'Let’s Encrypt 测试'},{value:'custom',label:'自定义目录'}]"/></label>
        <label v-if="dialog.f.ca==='custom'">ACME 目录地址<input required type="url" v-model.trim="dialog.f.directory"></label>
        <p>安装器需要证书机构目录。使用即表示接受所选机构条款，测试证书不能用于正式网站。</p>
        <details><summary>高级 · {{dialog.f.source.custom?'正在使用自定义发布源':'使用自定义发布源'}}</summary>
         <t-checkbox v-model="dialog.f.source.custom">使用自定义发布源，保存后对全部节点生效</t-checkbox>
         <div v-if="dialog.f.source.custom" class="native-stack">
          <label>HTTPS 发布目录<input required type="url" v-model.trim="dialog.f.source.repo"></label>
          <label v-for="(label,k) in {install:'安装器 SHA256',pin:'发布公钥 SHA256'}" :key="k">{{label}}<input required pattern="[a-f0-9]{64}" v-model.trim="dialog.f.source[k]"></label>
         </div>
        </details>
       </div>
      </div>
      <div v-else class="native-grid"><label>操作<t-select v-model="dialog.f.op" :options="Object.entries({suspend:'暂停',resume:'恢复',extend:'延期',delete:'隔离并删除',cancelCleanup:'取消清理，保持隔离'}).map(([value,label])=>({value,label}))"/></label>
       <label v-if="dialog.f.op==='extend'">延期天数<input type="number" min="1" required v-model.number="dialog.f.days"></label>
       <label v-if="dialog.f.op==='delete'">输入实例编号确认删除<input required v-model="dialog.f.confirm"></label>
       <label>操作原因<input required v-model.trim="dialog.f.reason" maxlength="180"></label></div>
      <OperatorFields :verification="auth"/>
     </template>
    </div>
    <div class="native-tools"><span class="native-warn" role="alert">{{error}}</span><t-button theme="default" @click="dialog=null;auth.reset()">取消</t-button><t-button type="submit" :loading="busy">{{dialog.type==='revoke'?'确认吊销':dialog.type==='rotate'?'生成命令和一次码':'确认保存'}}</t-button></div>
   </form>
  </t-dialog>
 </section>
</template>
