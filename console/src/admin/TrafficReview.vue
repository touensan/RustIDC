<script setup>
import Pager from '../Pager.vue'
const page=ref(1),size=ref(10)
import { ref } from 'vue'
import { api } from '../api'
import { money,time } from './model'
defineProps({rows:Array})
const emit=defineEmits(['refresh'])
const target=ref(''), delivered=ref(''), reason=ref(''), password=ref(''), busy=ref(false), error=ref('')
function select(id){
  target.value=id;reason.value='';password.value='';error.value='';delivered.value=''
}
async function resolve(){
  if(!delivered.value || busy.value || !reason.value.trim())return
  busy.value=true
  try{
    await api('/admin/traffic/'+target.value,{delivered:delivered.value==='done',reason:reason.value,password:password.value})
    select('');emit('refresh')
  }catch(e){error.value=e.message}finally{busy.value=false;password.value=''}
}
</script>
<template>
  <article class="panel">
    <h2>流量加购待核对 · {{rows.length}}</h2>
    <p class="quiet">请先核实实例流量和供应商扣款记录。提交满 5 分钟后可处理，不会再次向供应商发起加购。</p>
    <Pager v-model:page="page" v-model:size="size" :total="rows.length" :disabled="busy">
      <div v-for="r in rows.slice((page-1)*size,page*size)" :key="r.id">
        <div class="ops-line"><span>{{r.gb}} GB · {{money(r.amount)}}<small>{{r.instanceId}} · {{time(r.created)}}</small></span><t-button class="ops-tail" :disabled="busy" @click="select(r.id)">核对回执</t-button></div>
        <form v-if="target===r.id" @submit.prevent="resolve">
          <small>流水 {{r.id}} · 客户 {{r.userId}}</small>
          <t-select v-model="delivered" placeholder="选择核对结果" :options="[{value:'done',label:'已到账，扣除冻结金额'},{value:'released',label:'未交付且未扣款，解冻返还'}]"/>
          <t-input v-model="reason" placeholder="填写凭证号与核对说明" :maxlength="160"/>
          <t-input v-model="password" type="password" placeholder="管理员密码" autocomplete="off"/>
          <p v-if="error" role="alert">{{error}}</p>
          <div><t-button :loading="busy" :disabled="!password||!delivered||!reason.trim()" type="submit">确认{{delivered==='done'?'扣款':delivered?'解冻':'处理'}}</t-button></div>
        </form>
      </div>
    </Pager>
  </article>
</template>
<style scoped>form{display:grid;gap:10px;overflow-wrap:anywhere;max-width:480px}small{display:block;overflow-wrap:anywhere}</style>
