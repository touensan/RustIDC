<script setup>
import {computed,ref,onUnmounted} from 'vue'
import {api} from '../api'
import {time} from './model'
import InstanceStatus from '../InstanceStatus.vue'
import ActionIcon from '../ActionIcon.vue'
const props=defineProps({users:Map,refreshList:Function})
const clients=computed(()=>[...props.users.values()].filter(x=>x.role==='user').map(x=>({value:x.id,label:x.name+' · '+x.email+' · '+x.id})))
const target=ref(''),days=ref(''),rate=ref(''),verified=ref(false)
const valid=computed(()=>target.value&&verified.value&&/^[1-9]\d{0,3}$/.test(days.value)&&/^\d+(\.\d{1,2})?$/.test(rate.value)&&Number(rate.value)>0)
async function assign(){
  if(!valid.value||!password.value||sending.value)return
  sending.value=true
  emit('busy',true)
  error.value=note.value=''
  try{
    await api('/admin/ownedMofang/assign',{id:row.value.id,target:target.value,days:Number(days.value),rate:Math.round(Number(rate.value)*100),confirmed:true,password:password.value})
    row.value.owner=target.value
    note.value='已分配，客户可在我的产品中查看实例。'
    await props.refreshList()
  }catch(e){error.value=e.message}
  finally{sending.value=false;emit('busy',false);chosen.value=password.value='';verified.value=false}
}
const emit=defineEmits(['busy'])
const row=ref(),items=ref([]),query=ref(''),error=ref(''),note=ref(''),catalogError=ref('')
const pending=ref(false),sending=ref(false),chosen=ref(''),password=ref(''),catalogBusy=ref(false)
const actions={start:['开机','on','off'],stop:['关机','off','on'],reboot:['重启','reboot','on']}
const matches=computed(()=>items.value.filter(i=>[i.group,i.name,i.id].join(' ').toLowerCase().includes(query.value.trim().toLowerCase())))
async function refresh(){
  if(pending.value||sending.value)return
  pending.value=true
  error.value=''
  try{row.value=await api('/admin/ownedMofang')}
  catch(e){row.value=null;error.value=e.message}
  finally{pending.value=false}
}
async function catalog(){
  catalogBusy.value=true
  catalogError.value=''
  try{items.value=await api('/admin/ownedMofang/catalog')}
  catch(e){catalogError.value=e.message}
  finally{catalogBusy.value=false}
}
let timer,disposed=false
onUnmounted(()=>{disposed=true;clearTimeout(timer)})
async function send(){
  if(chosen.value==='assign')return assign()
  if(sending.value||!chosen.value||!password.value)return
  const [label,action]=actions[chosen.value]
  sending.value=true
  emit('busy',true)
  note.value=error.value=''
  try{
    const r=await api('/admin/ownedMofang/power',{action,id:row.value.id,password:password.value,confirmed:true})
    if(r.result==='accepted'){
      note.value=label+'请求已受理，请稍后同步状态。电源显示运行中时，系统可能仍在启动。'
      if(!disposed)timer=setTimeout(refresh,12000)
    }else error.value=r.result==='rejected'?'上游拒绝了操作，请同步状态。':'操作结果未知，请核对上游，避免重复提交。'
  }catch(e){error.value=e.status?e.message:'未收到确认，请核对上游，避免重复提交。'}
  finally{password.value=chosen.value='';sending.value=false;emit('busy',false)}
}
refresh()
catalog()
</script>
<template>
  <article class="panel stock">
    <div class="line"><h2>自有实例</h2><button class="instanceAction" :disabled="pending||sending" @click="refresh"><Glyph n="Refresh"/>同步状态</button></div>
    <div v-if="row" class="line">
      <strong><Glyph n="Server"/>{{row.name}}</strong><InstanceStatus :row="row" :task="sending?chosen:''"/>
    </div>
    <div v-if="row" class="line">
      <span>实例 #{{row.id}}</span><span>公网 IP　{{row.ip||'—'}}</span><span>到期　{{time(row.expires)}}</span>
      <div class="line">
        <button v-for="([label,,from],key) in actions" :key="key" class="instanceAction" :class="key" :disabled="pending||sending||row.powerStatus!==from" @click="chosen=key"><ActionIcon :name="key"/>{{label}}</button>
      </div>
    </div>
    <div v-if="row" class="line">
      <span v-if="row.owner">已分配给 {{users.get(row.owner)?.email||row.owner}}</span>
      <template v-else>
        <span class="quiet">尚未分配 · 可用租期受上游到期日限制</span>
        <button class="instanceAction" :disabled="pending||sending||row.status!=='已激活'" @click="chosen='assign';verified=false"><ActionIcon name="transfer"/>分配给客户</button>
      </template>
    </div>
    <p v-if="pending||error||note" role="status" :class="error?'ops-warn':'quiet'">{{pending?'正在读取上游状态…':error||note}}</p>
    <t-dialog :visible="!!chosen" :header="chosen==='assign'?'分配给客户':'确认'+(actions[chosen]?.[0]||'')" :footer="false" :close-on-overlay-click="false" @close="!sending&&(password=chosen='')">
      <form v-if="chosen" @submit.prevent="send">
        <p>{{row.name}} · #{{row.id}} · {{row.ip}}</p>
        <template v-if="chosen==='assign'">
          <label>接收客户<t-select v-model="target" filterable :options="clients" placeholder="搜索邮箱、名称或编号"/></label>
          <label>首次分配天数（不扣余额）<t-input v-model="days" placeholder="填写天数"/></label>
          <label>续费价格（元 / 30 天）<t-input v-model="rate" placeholder="填写金额，最多两位小数"/></label>
          <p>租期不得超过 {{time(row.expires)}}。到期后禁止客户电源操作，机器需管理员手动回收。</p>
          <label><input type="checkbox" v-model="verified"/> 已核对客户、机器数据和访问权限，允许该客户操作电源</label>
        </template>
        <p v-else-if="chosen!=='start'" class="ops-warn">操作会中断实例上的服务，请确认业务已停止写入。</p>
        <t-input v-model="password" type="password" autocomplete="current-password" placeholder="输入当前管理员登录密码"/>
        <t-button type="submit" :theme="chosen==='start'||chosen==='assign'?'primary':'danger'" :loading="sending" :disabled="!password||chosen==='assign'&&!valid">确认{{chosen==='assign'?'分配':actions[chosen][0]}}</t-button>
      </form>
    </t-dialog>
  </article>
  <article class="panel stock">
    <div class="line"><h2>上游商品 · {{matches.length}}</h2><span class="quiet">仅查看 · 未开放采购</span>
      <button class="instanceAction" :disabled="catalogBusy" @click="catalog"><Glyph n="Refresh"/>刷新目录</button>
    </div>
    <t-input v-model="query" clearable placeholder="搜索商品名称、分组或编号"/>
    <p v-if="catalogBusy||catalogError||!matches.length">{{catalogBusy?'正在读取目录…':catalogError||'暂无匹配商品'}}</p>
    <div v-else class="products">
      <div v-for="(item,i) in matches" :key="i"><span class="quiet">{{item.group}} · #{{item.id}}</span><b>{{item.name}}</b></div>
    </div>
  </article>
</template>
<style scoped>
.stock,form{display:grid;gap:16px;min-width:0;grid-template-columns:minmax(0,1fr)}
.line,strong{display:flex;align-items:center;gap:10px;flex-wrap:wrap;overflow-wrap:anywhere}
.line>button:only-of-type,.line>.line{margin-left:auto}
.products{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(260px,100%),1fr));gap:12px;max-height:46vh;overflow:auto}
.products div{padding:14px;border:1px solid var(--stroke);border-radius:10px;overflow-wrap:anywhere}
.products b{display:block;margin-top:6px}
@media(max-width:680px){.line>.line{margin-left:0}}
</style>
