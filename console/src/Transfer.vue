<script setup>
import {ref,onMounted} from 'vue'
import TransferGuide from './TransferGuide.vue'
import {api} from './api'
import {useCloud} from './cloud'
const props=defineProps({id:String})
const emit=defineEmits(['sent'])
const c=useCloud(), config=ref(null),guideError=ref('')
async function loadGuide(){
  guideError.value=''
  try{config.value=await api('/epay/orders/'+props.id+'/transfer')}
  catch(e){guideError.value=e.message}
}
onMounted(loadGuide)
const account=ref(''),confirmed=ref(false),proof=ref(''),error=ref(''),busy=ref(false)
async function select(e){
  const file=e.target.files[0]
  proof.value=error.value=''
  if(!file)return
  busy.value=true
  try{
    if(file.size>15*1024*1024)throw Error()
    const img=await createImageBitmap(file)
    const canvas=document.createElement('canvas')
    for(const max of [1800,1400,1000]){
      const scale=Math.min(1,max/Math.max(img.width,img.height))
      canvas.width=img.width*scale
      canvas.height=img.height*scale
      const ctx=canvas.getContext('2d')
      ctx.fillStyle='#fff'
      ctx.fillRect(0,0,canvas.width,canvas.height)
      ctx.drawImage(img,0,0,canvas.width,canvas.height)
      const url=canvas.toDataURL('image/jpeg',0.85)
      if(url.length<=800000){proof.value=url.split(',')[1];break}
    }
    img.close()
    if(!proof.value)throw Error()
  }catch{error.value='请选择清晰的付款截图（15 MB 以内）'}
  finally{busy.value=false}
}
async function send(){
  if(!confirmed.value||!proof.value||busy.value)return
  busy.value=true
  try{
    await api('/epay/orders/'+props.id+'/proof',{accountNo:account.value,proof:proof.value})
    emit('sent')
    await c.refresh(false)
  }catch(e){error.value=e.message}
  finally{busy.value=false}
}
</script>
<template>
  <form @submit.prevent="send">
    <TransferGuide v-if="config" :config="config"/>
    <p v-else-if="guideError">{{guideError}} <button class="link" type="button" @click="loadGuide">重试</button></p>
    <p v-else>正在读取收款信息</p>
    <div v-if="config&&!config.html&&c.db.funding" style="white-space:pre-wrap">{{c.db.funding}}</div>
    <div>转账请备注用户 ID <b>{{c.db.accountNo}}</b></div>
    <div v-if="!confirmed" class="verify">
      <input v-model.trim="account" inputmode="numeric" placeholder="输入用户 ID" aria-label="用户 ID" maxlength="20"/>
      <t-button :disabled="account!==String(c.db.accountNo)" @click="confirmed=true">确认</t-button>
    </div>
    <template v-else>
      <label>上传付款截图<input type="file" accept="image/png,image/jpeg,image/webp" :disabled="busy" @change="select"/></label>
      <t-button type="submit" :disabled="busy||!proof">提交付款截图</t-button>
    </template>
    <small>请在倒计时结束前提交，提交后 24 小时内核款到账。已转账请勿重复付款。</small>
    <span v-if="error" role="alert">{{error}}</span>
  </form>
</template>
<style scoped>
form,label,.code{display:grid;gap:10px;min-width:0}
form{text-align:left;margin-top:12px;line-height:1.55}
.code{justify-items:center;justify-self:center;background:white;color:#222;padding:8px;border-radius:8px}
.verify{display:flex;gap:8px}
input{min-width:0;max-width:100%;flex:1;background:transparent;color:inherit;border:1px solid var(--stroke);border-radius:7px;padding:7px;font-size:16px}
small{color:var(--sub)}
</style>
