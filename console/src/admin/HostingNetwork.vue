<script setup>
import { computed, onMounted, ref } from 'vue'
import { api } from '../api'

const form=ref(), certs=ref([]), busy=ref(false), message=ref(''), error=ref('')
const uploadEntry=ref(''), chainFile=ref(), keyFile=ref()
async function upload(){
 if(busy.value)return
 message.value=error.value=''
 const chain=chainFile.value.files[0],key=keyFile.value.files[0]
 if(!chain||!key||chain.size>=65536||key.size>=16384||!/^[a-z0-9]{12}$/.test(uploadEntry.value.trim())){
  error.value='请填写主机标识并选择证书链和私钥文件';return
 }
 busy.value=true
 try{
  const result=await api('/admin/hosting/network/upload',{version:form.value.version,entry:uploadEntry.value.trim(),cert:await chain.text(),key:await key.text()})
  update(result);message.value='证书已上传并核对。若原任务失败，请在主机域名页重试。'
 }catch(e){error.value=e.message}
 finally{if(chainFile.value)chainFile.value.value='';if(keyFile.value)keyFile.value.value='';busy.value=false}
}
const readback=ref({})
const verification=computed(()=>{
 const saved=readback.value
 if(['provider','cdn_url','account','package'].some(k=>String(saved[k])!==String(form.value[k])))return 'unknown'
 return saved.verify_status
})
const limits=[
 ['audit_minutes','证书与入口巡检间隔（分钟）'],['warn_days','到期提醒（天）'],['urgent_days','紧急提醒（天）'],
 ['domain_limit','默认域名数','商品未指定时生效'],['txt_minutes','TXT 有效期（分钟）'],
 ['partial_minutes','部分节点异常提醒（分钟）'],['poll_seconds','部分节点复查间隔（秒）'],
 ['review_minutes','内容巡检间隔（分钟）'],['sync_attempts','普通同步最多推进次数'],
]
const cdn=[['cdn_url','CDN 接口','https://cdn.example.net'],['account','账号 ID'],['package','套餐 ID'],['cname_suffix','CDN 分配的 CNAME 后缀'],['alias_root','平台别名根域','host.example.org']]
const dns=[['dns_url','DNS 接口','https://dns.example.net'],['dns_uid','DNS 用户 ID'],['zone_name','DNS 区域名','example.org'],['zone','DNS 区 ID'],['line','线路 ID'],['ttl','TTL（秒）']]
const sensitive={api_key:'API Key',api_secret:'API Secret',dns_secret:'DNS 密钥'}
const numeric=new Set([...limits.map(x=>x[0]),'zone','ttl','package','account'])
function update(v){
 readback.value={provider:v.provider,cdn_url:v.cdn_url,account:v.account,package:v.package,verify_status:v.verify_status}

 form.value={...v, api_key:'',api_secret:'',dns_secret:''}
 certs.value=Object.entries(v.certificates||{}).map(([entry,row])=>({entry,...row}))
}
async function request(action){
 if(busy.value)return
 busy.value=true
 message.value=error.value=''
 try{
  const data={...form.value}
  delete data.verify_status
  if(action!=='settings'){
   for(const k of numeric)data[k]=Number(data[k])
   data.certificates={}
   for(const row of certs.value){
    const entry=row.entry.trim()
    if(!/^[a-z0-9]{12}$/.test(entry)||Object.hasOwn(data.certificates,entry))throw Error('请填写不重复的 12 位主机标识')
    data.certificates[entry]={...(row.fingerprint?{fingerprint:row.fingerprint}:{}),id:Number(row.id),name:row.name.trim(),domains:row.domains.trim().toLowerCase().split(/\s+/).sort().join(' ')}
   }
  }
  const reply=await api('/admin/hosting/network/'+action,data)
  if(action==='test')message.value=reply.message
  else {update(reply);if(action==='save')message.value='网络设置已保存'}
 }catch(e){error.value=e.message}
 finally{busy.value=false}
}
onMounted(()=>request('settings'))
</script>
<template>
 <section class="network">
  <p v-if="error" class="danger" role="alert">{{error}}</p>
  <t-button v-if="!form && !busy" @click="request('settings')">重新加载</t-button>
  <form v-if="form" autocomplete="off" @submit.prevent="request('save')">
   <fieldset :disabled="busy">
    <article class="panel">
     <h3>域名接入方式</h3>
     <div class="choices">
      <label><input v-model="form.provider" type="radio" value="direct">直连节点</label>
      <label><input v-model="form.provider" type="radio" value="cdnfly">使用 CDNFly</label>
     </div>
     <p>{{form.provider==='direct'?'客户将 A 或 AAAA 记录指向节点公网地址。无需配置 CDN 或 DNS 服务。':'客户域名指向平台别名。可使用共用入口或按站点分别维护解析。'}}</p>
     <label>平台保留域名<t-input v-model="form.reserved" placeholder="多个域名用空格分隔，同时保留子域名"/></label>
    </article>
    <template v-if="form.provider==='cdnfly'">
     <article class="panel">
      <h3>CDNFly 连接</h3>
      <div class="fields">
       <label v-for="[key,title,hint] in cdn" :key="key">{{title}}<t-input v-model="form[key]" :placeholder="hint||title"/></label>
       <label v-for="k in ['api_key','api_secret']" :key="k">{{sensitive[k]}}<t-input v-model="form[k]" type="password" autocomplete="new-password" :placeholder="form[k+'_saved']?'已保存，留空保留':'请填写'"/></label>
      </div>
      <label class="choice"><t-switch v-model="form.verify_tls"/>请求 CDN 校验源站证书</label>
      <p>此设置仅在新建站点时提交。更改开关不会修改现有站点。</p>
      <p>站点最近回读 · {{verification==='enabled'?'CDN 已启用校验（回读确认，不等于实测）':verification==='disabled'?'未校验':'未能确认，按未校验处理'}}</p>
      <p v-if="verification!=='enabled'" class="danger">未能确认该 CDN 会校验源站证书，当前按未校验处理。回源链路若被劫持，网页内容和回源密钥可能泄露。需要严格校验请使用直连。</p>
      <label class="choice"><t-switch v-model="form.write_enabled"/>允许同步站点和解析记录</label>
      <p>测试连接只读取上游信息。更换地址或账号后请重新填写密钥。</p>
     </article>
     <article class="panel">
      <h3>平台别名解析</h3>
      <div class="choices"><label><input v-model="form.dns" type="radio" value="shared">共用别名（推荐）</label><label><input v-model="form.dns" type="radio" value="manual">逐条手动维护</label><label><input v-model="form.dns" type="radio" value="rainbow">逐条使用彩虹聚合 DNS</label></div>
      <template v-if="form.dns==='shared'">
       <label>固定 CDN 入口<t-input v-model="form.shared_target" placeholder="edge.example.net"/></label>
       <p>在 DNS 服务商处添加一条 *.{{form.alias_root||'别名根域'}} 的 CNAME，指向长期保留的固定入口。请勿使用会随客户站点删除的地址。无需 DNS 密钥。系统将定期核对入口和各节点证书。</p>
      </template>
      <div v-else-if="form.dns==='rainbow'" class="fields">
       <label v-for="[key,title,hint] in dns" :key="key">{{title}}<t-input v-model="form[key]" :placeholder="hint||title"/></label>
       <label>DNS 密钥<t-input v-model="form.dns_secret" type="password" autocomplete="new-password" :placeholder="form.dns_secret_saved?'已保存，留空保留':'请填写'"/></label>
      </div>
      <p v-else>在主机域名页查看每台主机的 CNAME 目标。添加或移除解析后，系统会自动核对。</p>
     </article>
     <article class="panel">
      <h3>站点证书</h3>
      <p>可引用 CDN 已签发的证书，或在下方上传完整证书链与对应私钥。证书须覆盖该主机的全部已验证域名。</p>
      <div class="fields cert" v-for="(row,i) in certs" :key="i">
       <label>主机标识<t-input v-model="row.entry" maxlength="12"/></label>
       <label>证书 ID<t-input v-model="row.id"/></label>
       <label>证书名称<t-input v-model="row.name"/></label>
       <label>域名列表<t-input v-model="row.domains" placeholder="多个域名用空格分隔"/></label>
       <small v-if="row.fingerprint" class="digest">SHA-256 {{row.fingerprint}}</small>
       <t-button theme="danger" variant="text" @click="certs.splice(i,1)">移除引用</t-button>
      </div>
      <t-button variant="outline" @click="certs.push({entry:'',id:'',name:'',domains:''})">添加证书引用</t-button>
      <details>
       <summary>平台上传证书</summary>
       <p>请先保存网络设置并开启同步。上传将使用已保存的连接，将证书和私钥发送到 CDN。平台只保留引用和指纹。</p>
       <div class="fields cert">
        <label>主机标识<t-input v-model="uploadEntry" maxlength="12" placeholder="12 位主机标识"/></label>
        <label>完整证书链（PEM）<input type="file" ref="chainFile"></label>
        <label>对应私钥（PEM）<input type="file" ref="keyFile"></label>
        <t-button variant="outline" @click="upload">上传并核对</t-button>
       </div>
      </details>
     </article>
    </template>
    <article class="panel">
     <h3>验证与巡检</h3>
     <div class="fields"><label v-for="[k,title,hint] in limits" :key="k">{{title}}<t-input v-model="form[k]" inputmode="numeric" :aria-label="title"/><small v-if="hint">{{hint}}</small></label></div>
    </article>
    <div class="actions">
     <p aria-live="polite">{{error||message}}</p>
     <t-button :disabled="busy" variant="outline" @click="request('test')">测试连接</t-button>
     <t-button type="submit" :disabled="busy">保存设置</t-button>
    </div>
   </fieldset>
  </form>
 </section>
</template>
<style scoped>
summary{cursor:pointer}details,.digest{min-width:0;overflow-wrap:anywhere}input[type=file]{max-width:100%}
.network{max-width:1050px;min-width:0}
fieldset{display:grid;gap:16px;border:0;margin:0;padding:0;min-width:0}
article.panel{display:grid;gap:16px;min-width:0;padding:22px}
.fields{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}
h3,p{margin:0}p,small{color:var(--muted);line-height:1.6}
label{display:grid;gap:7px;min-width:0}
.choices,.choices label,.choice,.actions{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
.choices{gap:20px}input{accent-color:var(--accent)}
.actions{justify-content:flex-end}.actions p{flex:1;min-width:100px}
.cert{padding:12px 0;border-top:1px solid var(--border)}
.danger{color:var(--danger)}
@media(max-width:680px){.fields{grid-template-columns:minmax(0,1fr)}article.panel{padding:16px}.actions p{flex-basis:100%}}
</style>
