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
const labels={cpu_millis:'CPU',memory_mib:'内存',disk_bytes:'磁盘',mbps:'带宽'}
async function load(){
 error.value=''
 try{db.value=await api('/admin/native')}catch(e){error.value=e.message}
}
onMounted(load)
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
   <div class="native-tools"><strong>自营主机 · {{local?'商品来源':'节点管理'}}</strong><t-button theme="default" variant="outline" @click="load">刷新</t-button>
    <t-button v-if="local&&canPrice" @click="product()">新增自营主机</t-button><t-button v-if="!local&&db.direct!=null" @click="open('node')">新增节点</t-button></div>
   <p role="alert" v-if="error&&!dialog" class="native-warn">{{error}}</p>
   <template v-if="local">
    <p v-if="!db.offers.length">创建商品前，请先在供应商管理添加节点。新商品默认不上架。</p>
    <div v-for="o in db.offers" :key="o.id" class="native-tools"><strong>{{o.name}}</strong><span>{{o.active?'已上架':'未上架'}} · 余 {{o.available}} / {{o.stock}}</span><t-button v-if="canPrice" theme="default" @click="product(o)">编辑商品</t-button></div>
   </template>
   <template v-else>
    <p>节点主动连接平台。停用仅停止新分配，已有实例仍可管理。连续三次未收到心跳即停止调度。</p>
    <div v-for="n in db.nodes" :key="n.id" class="native-tools">
     <strong>{{n.name}} · {{n.group}} / {{n.region==='mainland'?'国内':'海外'}}<br>{{n.public}}</strong>
     <span>{{n.online?'在线':'离线'}} · {{n.enabled?'已启用':'已停用'}}<br>余 {{n.capacity.available_mib??'—'}} MiB / {{n.capacity.free_gib??'—'}} GiB<br><span class="native-warn" v-if="n.capacity.certificates">临期证书 {{n.capacity.certificates}} 份</span><span class="native-warn" v-if="n.capacity.accepting===false"> 暂无容量</span></span>
     <span :class="{'native-warn':n.capacity.address?.blocked}">
      {{n.capacity.address?.blocked?(n.capacity.address.pending?'地址待同步':'节点地址异常'):(n.capacity.address?.current?'地址正常':'地址未上报')}}
      <template v-if="n.capacity.address?.current"><br>监听 {{n.capacity.address.current.source}} {{n.capacity.address.current.usable?'可用':'不可用'}}<br>全局 IPv4 {{n.capacity.address.current.global.join('、')||'无'}}</template>
      <template v-if="n.capacity.address?.blocked"><br>暂停新售卖与开站</template>
     </span>
     <t-button theme="default" @click="open('node',n)">设置</t-button><t-button theme="default" @click="open('rotate',n)">{{n.enrolled?'更换令牌':'安装命令'}}</t-button><t-button theme="danger" variant="text" @click="open('revoke',n)">吊销</t-button>
    </div>
    <div v-if="access" class="native-card"><b>仅显示一次，10 分钟内有效</b><code>{{access.command}}</code><t-button @click="copy(access.command)">{{access.enrolled?'复制轮换命令':'复制安装命令'}}</t-button><p>在节点终端按提示输入一次码，勿写入命令历史。</p><code>{{access.ticket}}</code><t-button theme="default" @click="copy(access.ticket)">复制一次码</t-button><t-button @click="access=null">已保存，隐藏</t-button></div>
    <h3 v-if="db.hosts.length">实例管理</h3>
    <div v-for="h in db.hosts" :key="h.id" class="native-tools"><strong>{{h.name}} · {{h.node}}<br>实例编号 {{h.id}}</strong><span>{{states[h.state]}} · {{h.expires?time(h.expires)+' 到期':'待交付'}}<br>最近操作　{{taskLabel(h.task).replace(' · 完成','成功').replace(' · ','，')}}<span v-if="h.taskReason"><br>{{h.taskReason}}</span></span><t-button theme="default" @click="open('action',h)">操作</t-button></div>
   </template>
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
