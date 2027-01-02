<script setup>
import ActionIcon from './ActionIcon.vue'
import { useCloud } from './cloud'
import Pager from './Pager.vue'
const page=ref(1),size=ref(10)
import { ref,computed } from 'vue'

import { api,uuid } from './api'
import { packRule, perGB } from './productInfo'
import { money,time } from './model'
const props=defineProps({instance:Object,offer:Object})
const c=useCloud()
const manual=computed(()=>!busy.value && !message.value && !data.value?.enabled && !data.value?.note && !props.instance.afterSale && !pending.value &&
  c.db.desk?.plugins.support.enabled && props.instance.expires>Date.now() &&
  ['已激活','运行中','已关机'].includes(props.instance.status))
const tiers=computed(()=>data.value?.packs||props.offer.hardware?.packs||[])
const open=ref(false), data=ref(null), pack=ref(null), password=ref(''), error=ref(''), message=ref(''), busy=ref(false)
const path='/instances/'+encodeURIComponent(props.instance.id)+'/traffic'
const pending=computed(()=>data.value?.history.some(x=>x.state==='pending'))
const states={done:'已到账',released:'已解冻',pending:'待核对'}
async function load(){
  busy.value=true;pack.value=null;error.value='';data.value=null
  if(c.db.visitor){busy.value=false;return}
  try{data.value=await api(path)}catch(e){error.value=e.message}finally{busy.value=false}
}
function select(item){pack.value=item;password.value='';error.value=''}
async function submit(){
  if(!data.value?.enabled||pending.value||!pack.value||busy.value)return
  busy.value=true
  try{
    const result=await api(path,{gb:pack.value.gb,expected:pack.value.fen,password:password.value},'POST',uuid())
    message.value='流量加购'+states[result.state]+'，请核对记录。'
    await load()
  }catch(e){
    if(!e.status||e.status>=500){message.value='暂未确认结果，请核对记录，勿重复提交。';data.value=null}
    error.value=e.message
  }finally{busy.value=false;password.value=''}
}
</script>
<template>
  <t-button theme="default" variant="outline" @click="open=true;message='';load()"><ActionIcon name="traffic"/>流量加购</t-button>
  <t-dialog v-if="open" visible :close-btn="!busy" header="流量加购" width="min(660px,96vw)" placement="center" dialog-class-name="wideDetail" :footer="false" @close="!busy && (open=false, password='')">
    <section class="trafficBody">
      <h2>{{instance.name}}</h2><small>{{instance.id}}</small>
      <p v-if="message">{{message}}</p>
      <template v-if="manual">
        <p>选择流量包后提交工单，客服将确认费用和到账时间。提交申请不会扣款。</p>
        <div class="trafficBands">
          <button v-for="p in tiers" :key="p.gb" @click="c.go('tickets/new/'+instance.id+'/traffic/'+p.gb)">＋ {{p.gb}} GB <small>{{perGB(p)}}</small><b>¥{{money(p.fen)}} / 包</b></button>
        </div>
        <button class="link" @click="c.go('tickets/new/'+instance.id+'/traffic')">申请加购流量</button>
      </template>
      <p v-if="error && !manual" role="alert">{{error}}</p>
      <t-button v-if="!data && !manual" :loading="busy" variant="outline" @click="load">刷新记录</t-button>
      <template v-if="data">
        <div v-if="data.remaining!=null" class="left"><span>剩余流量</span><strong>{{(data.remaining/1073741824).toFixed(2)}} GB</strong></div>
        <p v-if="data.note" class="note" role="status">{{data.note}}</p>
        <div v-if="!manual && data.packs.length" class="trafficBands">
          <button v-for="p in data.packs" :key="p.gb" type="button" :aria-pressed="pack===p" :disabled="busy||!data.enabled||pending||!!message" @click="select(p)"><strong>{{p.gb}} GB</strong><small>{{perGB(p)}}</small><b>¥{{money(p.fen)}}</b></button>
        </div>
        <p v-if="!manual && !data.note && !pending && (!data.enabled || !data.packs.length)" class="quiet">当前实例暂未开放流量加购。</p>
        <p v-else-if="pending">有一笔加购待核对，请勿重复提交。</p>
        <form v-else-if="pack && !message" @submit.prevent="submit">
          <p>为此实例加购 {{pack.gb}} GB，确认后从钱包扣除 ¥{{money(pack.fen)}}。</p>
          <t-input type="password" autocomplete="off" v-model="password" placeholder="输入登录密码确认"/>
          <t-button block :disabled="!password" :loading="busy" type="submit">确认支付 ¥{{money(pack.fen)}}</t-button>
        </form>
        <p class="quiet">{{packRule}}</p>
        <h3>最近加购记录</h3>
        <Pager v-if="data.history.length" v-model:page="page" v-model:size="size" :total="data.history.length" :disabled="busy">
          <p v-for="r in data.history.slice((page-1)*size,page*size)" :key="r.id">{{r.gb}} GB · ¥{{money(r.amount)}} · {{states[r.state]}}<br><small>{{time(r.created)}}　{{r.id}}</small></p>
        </Pager>
        <p v-if="!data.history.length" class="quiet">暂无加购记录</p>
      </template>
    </section>
  </t-dialog>
</template>
<style scoped>
.trafficBody :deep(.pageRows){display:grid;gap:14px}
.trafficBody{display:grid;gap:14px;overflow-wrap:anywhere}
form{display:grid;gap:10px}
.left{display:flex;align-items:baseline;justify-content:space-between;gap:10px;padding:14px 16px;border-radius:14px;background:var(--tile)}
.left span{color:var(--mute)}
.left strong{font-size:20px;font-variant-numeric:tabular-nums}
.note{padding:11px 14px;border-radius:12px;background:var(--mint-wash);color:var(--mint-link);font-weight:550}
.trafficBands{display:grid;grid-template-columns:repeat(auto-fill,minmax(132px,1fr));gap:10px}
.trafficBands button{display:grid;gap:3px;justify-items:start;text-align:left;padding:13px 15px;border:1px solid var(--stroke);border-radius:14px;background:var(--surface);color:var(--ink)}
.trafficBands button:enabled:hover{border-color:var(--mint-focus)}
.trafficBands button[aria-pressed=true]{border-color:var(--mint-line);box-shadow:0 0 0 1px var(--mint-line)}
.trafficBands button:disabled{opacity:1;cursor:default;background:var(--tile);border-color:transparent}
.trafficBands strong{font-size:15px}
.trafficBands small{color:var(--mute);font-size:12px}
.trafficBands b{margin-top:5px;font-size:16px;color:var(--mint-link)}
</style>
