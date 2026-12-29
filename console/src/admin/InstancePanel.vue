<script setup>
import InstanceStatus from '../InstanceStatus.vue'
import ActionIcon from '../ActionIcon.vue'
import {computed,ref,watch} from 'vue'
import {api} from '../api'
import {time} from './model'
const props=defineProps({row:Object,users:Map,preview:Boolean,initial:String})
const emit=defineEmits(['busy','saved'])
const r=props.row
const labels={edit:'编辑名称',transfer:'转移客户',extend:'延长到期',start:'开机',stop:'关机',reboot:'重启',reset:'重置密码',ssh:'更换 SSH 密钥',permissions:'客户权限'}
if(r.awaiting)labels.resolve='核对任务'
const policy=ref({access:true,power:true,renew:true,traffic:true,...r.policy})
const permissionNames={access:'查看连接信息',power:'电源控制',renew:'续费',traffic:'加购流量'}
const success=ref(false),publicKey=ref('')
const action=ref(props.initial||'edit'),name=ref(r.name),target=ref(''),days=ref(30),reason=ref(''),password=ref(''),secret=ref(''),again=ref(''),reference=ref(''),confirmed=ref(false),busy=ref(false),error=ref('')
const clients=computed(()=>[...props.users.values()].filter(x=>x.role==='user'&&x.id!==r.userId).map(x=>({value:x.id,label:x.name+' · '+x.email+' · '+x.id})))
const command=computed(()=>['start','stop','reboot','reset','ssh'].includes(action.value))
const manual=computed(()=>command.value&&!(props.preview||r.control==='rcs'||r.control==='rbm'&&['start','stop','ssh'].includes(action.value)))
const next=computed(()=>Math.max(Date.now(),r.expires)+Number(days.value)*86400000)
watch(busy,v=>emit('busy',v),{flush:'sync'})
const groups=[['服务管理',['edit','transfer','extend']],['电源控制',['start','stop','reboot']],['安全与访问',['reset','ssh','permissions',...(r.awaiting?['resolve']:[])]]]
const group=computed(()=>groups.findIndex(([,keys])=>keys.includes(action.value)))
const hints={edit:'修改实例在本站显示的名称。',start:'启动实例后，请等待系统和应用就绪。',stop:'关机会中断服务，请先确认业务已停止写入。',reboot:'重启期间网络连接会暂时中断。',reset:'请提前确认客户有可用的备用登录方式。',ssh:'请使用客户提供的 SSH 公钥。'}
watch(action,()=>{error.value=password.value=secret.value=again.value=reference.value=reason.value='';confirmed.value=false})
async function submit(){
  if(busy.value)return
  const task=action.value
  const body={action:manual.value?'record':task,owner:r.userId,revision:r.revision,reason:reason.value,password:password.value,confirmed:confirmed.value}
  if(task==='permissions')body.policy=policy.value
  if(task==='resolve')Object.assign(body,{reference:reference.value,success:success.value})
  if(task==='ssh'&&!manual.value)body.publicKey=publicKey.value
  if(task==='edit')body.name=name.value
  if(task==='extend')body.days=days.value
  if(task==='transfer'){
    if(!props.users.has(target.value)){error.value='请选择接收客户';return}
    body.target=target.value
  }
  if(manual.value)Object.assign(body,{task,reference:reference.value})
  else if(task==='reset'&&!props.preview){
    if(secret.value!==again.value){error.value='两次输入的密码不一致';return}
    body.newPassword=secret.value
  }
  busy.value=true
  try{
    if(props.preview){
      if(command.value)await new Promise(resolve=>setTimeout(resolve,950))
      const patch=task==='permissions'?{policy:policy.value}:task==='edit'?{name:name.value}:task==='extend'?{expires:next.value}:task==='transfer'?{userId:target.value}:task==='stop'?{status:'已关机'}:['start','reboot'].includes(task)?{status:'运行中'}:{}
      emit('saved',{patch,message:'体验操作 · '+labels[task]+'（仅模拟）'})
    }else emit('saved',await api('/admin/instances/'+encodeURIComponent(r.id)+'/manage',body))
  }catch(e){if(!props.preview&&command.value&&!manual.value&&e.status!==403)emit('saved',{message:e.message+'，请刷新核对任务'});else error.value=e.message}
  finally{busy.value=false;password.value=secret.value=again.value=''}
}
</script>
<template>
  <div class="instanceDesk">
    <header class="machine">
      <div class="machineName"><Glyph n="Server"/><h2>{{r.name}}</h2><InstanceStatus :row="r" :preview="preview" :task="busy&&command&&!manual?action:''"/></div>
      <p>{{r.id}}　·　{{users.get(r.userId)?.email||r.userId}}</p>
      <dl>
        <div><dt>公网 IP</dt><dd>{{r.ip||'未分配'}}</dd></div>
        <div><dt>地域</dt><dd>{{r.region}}</dd></div>
        <div><dt>到期时间</dt><dd>{{time(r.expires)}}</dd></div>
        <div><dt>实例规格</dt><dd>{{r.spec}}</dd></div>
      </dl>
    </header>
    <nav aria-label="实例操作">
      <div class="actionGroups">
        <button v-for="([title,keys],index) in groups" type="button" :key="title" :aria-pressed="group===index" :disabled="busy||!!r.awaiting&&index===1" @click="action=r.awaiting&&index===2?'resolve':keys[0]">{{title}}</button>
      </div>
      <section v-for="([title,keys],index) in groups" :key="title" :class="{active:group===index}">
        <h3>{{title}}</h3>
        <div class="actionRow">
          <button v-for="k in keys" :key="k" type="button" class="instanceAction" :class="k" :disabled="busy||!!r.awaiting&&!['resolve','edit','permissions'].includes(k)" :aria-pressed="k===action" @click="action=k">
            <ActionIcon :name="k"/>{{k==='ssh'?'SSH 密钥':labels[k]}}
          </button>
        </div>
      </section>
    </nav>
    <form @submit.prevent="submit" autocomplete="off">
        <h3><ActionIcon :name="action"/>{{labels[action]}}</h3>
        <p v-if="hints[action]" :class="{warning:['stop','reboot'].includes(action)}">{{hints[action]}}</p>
        <p v-if="preview">体验模式仅模拟操作，请勿填写真实密码或密钥。</p>
        <p v-if="r.awaiting">待核对 · {{labels[r.awaiting]}}。核对前暂停转移和其他上游指令。</p>
        <template v-if="action==='permissions'">
          <p>仅允许实例本身支持的功能。关闭后客户无法通过页面或接口使用。</p>
          <label v-for="(label,k) in permissionNames" :key="k" class="ack"><input type="checkbox" v-model="policy[k]"/>{{label}}</label>
        </template>
        <template v-if="action==='resolve'">
          <label>上游结果<t-select :value="success?'yes':'no'" @change="success=$event==='yes'" :options="[{value:'no',label:'已确认未执行成功'},{value:'yes',label:'已确认执行成功'}]"/></label>
          <label>核对凭证编号<input required v-model.trim="reference" maxlength="64"/></label>
          <p v-if="r.awaiting==='ssh'">请确认新公钥能登录，并在供应商控制台仅撤销此实例的旧密钥。</p>
        </template>
        <label v-if="action==='edit'">实例名称<input v-model.trim="name" maxlength="64" required/></label>
        <template v-if="action==='transfer'">
          <label>接收客户<t-select v-model="target" filterable :options="clients" placeholder="搜索邮箱、名称或编号"/></label>
          <p>仅转移本站实例管理权，保留原订单、账单及工单归属。请先核实双方授权、数据交接和旧密钥撤销。</p>
        </template>
        <template v-if="action==='extend'"><label>增加天数<input type="number" v-model.number="days" required min="1" max="3650"/></label>
          <p>新到期时间 {{time(next)}}。只变更本站服务期限，不扣款。请先确认上游已覆盖该日期。</p></template>
        <template v-if="manual">
          <p>该操作需要在供应商控制台执行。{{action==='ssh'?'请仅替换此实例的授权公钥，核验新密钥可用并撤销旧密钥。':''}}此处只登记已完成的操作。</p>
          <label>供应商操作回执编号<input required v-model.trim="reference" maxlength="64"/></label>
        </template>
        <template v-else-if="command&&!preview">
          <p>将向雨云提交{{labels[action]}}任务。关机或重启会中断业务，受理后请核对实际结果。</p>
          <template v-if="action==='ssh'">
            <label>新 SSH 公钥<input v-model.trim="publicKey" maxlength="4096" required placeholder="ssh-ed25519 …"/></label>
            <p>仅绑定新增的独立公钥。新密钥登录成功后请在上游撤销旧密钥，再核对任务。不要输入私钥。</p>
          </template>
          <template v-if="action==='reset'">
            <label>新系统密码<input v-model="secret" type="password" autocomplete="new-password" minlength="12" maxlength="64" placeholder="大小写字母、数字和符号" required/></label>
            <label>确认新密码<input type="password" v-model="again" autocomplete="new-password" required/></label>
          </template>
        </template>
        <label>操作原因<input v-model.trim="reason" maxlength="180" required placeholder="写入审计记录，请勿填写密码或私钥"/></label>
        <label v-if="!preview">管理员密码<input type="password" v-model="password" autocomplete="current-password" required/></label>
        <label v-if="action!=='edit'" class="ack"><input v-model="confirmed" type="checkbox" required/>{{manual?'已在上游完成操作并核实结果':'已核实实例、授权及上述影响'}}</label>
        <p role="alert" v-if="error">{{error}}</p>
        <t-button :theme="action==='stop'?'danger':'primary'" :loading="busy" type="submit">{{manual?'登记结果':'确认'+labels[action]}}</t-button>
      </form>
    </div>

</template>
<style scoped>
.instanceDesk{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1.2fr);align-content:start;gap:12px 26px;line-height:1.55;color:var(--ink);padding:3px;overflow-wrap:anywhere}
.machine{background:var(--soft);border:1px solid var(--edge);border-radius:12px;padding:12px 16px}
.machineName,h3,.ack{display:flex;align-items:center;gap:8px}
.machineName{flex-wrap:wrap}
.machineName>svg{color:var(--choice-accent);font-size:21px}
p,dt{font-size:13px;color:var(--sub);margin:0}
.machine p{margin:2px 0 6px}
dl{display:grid;grid-template-columns:1fr 1fr;gap:5px 12px;margin:0}
dd{margin:0;font-weight:500}
nav,form,label{display:grid;align-content:start;gap:14px;min-width:0}
h3{margin:0;font-size:15px}
.actionRow{display:flex;flex-wrap:wrap;gap:8px;margin-top:8px}
.actionGroups button,input:not([type=checkbox]){border:1px solid var(--stroke);border-radius:8px;min-height:40px;padding:8px;color:inherit;background:var(--surface);font-size:14px;min-width:0}
form :deep(.t-button[type=submit]){justify-self:end;width:auto;min-height:34px;padding-inline:16px;border-radius:11px;box-shadow:none}
form{grid-column:2;grid-row:1/3;padding:16px;border:1px solid var(--edge);border-radius:12px;gap:12px}
form h3{border-bottom:1px solid var(--edge);padding-bottom:12px}
label{gap:6px}
.ack{display:flex}
.warning{background:var(--td-warning-color-1);color:var(--td-warning-color-7);padding:10px;border-radius:7px}
[role=alert]{color:var(--td-error-color)}
.actionGroups{display:none}
@media(min-width:741px){
.instanceDesk{height:100%;grid-template-rows:auto minmax(0,1fr);padding:0}
form,nav{overflow:auto;overscroll-behavior:contain;gap:9px}
nav h3{font-size:13px;color:var(--sub)}
.actionRow{margin-top:6px}
dl{font-size:13px}
dl div:last-child{grid-column:1/-1}
dl div:nth-child(3){grid-column:1/-1;display:flex;gap:10px}
dl div:last-child dt{display:none}
}
@media(max-width:740px){
form{grid-area:auto}
.instanceDesk{grid-template-columns:minmax(0,1fr);gap:12px}
.machine,form{padding:12px}
dl{grid-template-columns:1fr 1fr;gap:8px}
nav{gap:0}
nav section:not(.active),nav section h3{display:none}
.actionGroups{display:flex;border-bottom:1px solid var(--edge)}
.actionGroups button{flex:1;background:none;border:0;border-bottom:2px solid transparent;border-radius:0;font-weight:500}
.actionGroups button[aria-pressed=true]{color:var(--choice-accent);border-bottom-color:currentColor}
.actionRow{justify-content:center;margin-block:12px 4px}
.actionRow .instanceAction{padding-inline:9px}

input:not([type=checkbox]){font-size:16px}
}
</style>
