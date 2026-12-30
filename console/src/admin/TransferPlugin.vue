<script setup>
import {OperatorFields,useVerification} from './StaffDesk.vue'
const verification=useVerification()
import SectionTabs from '../SectionTabs.vue'
import {ref,onMounted} from 'vue'
import {api} from '../api'
import TransferGuide from '../TransferGuide.vue'
const part=ref(0)
const emit=defineEmits(['close','saved'])
const form=ref(),busy=ref(false),error=ref('')
async function run(fn){
  if(busy.value)return
  busy.value=true
  error.value=''
  try{await fn()}catch(e){error.value=e.message}
  finally{busy.value=false}
}
onMounted(()=>run(async()=>{form.value=await api('/admin/transfer-plugin')}))
function upload(event){
  const file=event.target.files[0]
  event.target.value=''
  if(!file)return
  run(async()=>{
    if(file.size>10485760||!['image/png','image/jpeg','image/webp'].includes(file.type))throw Error('请选择 10 MB 以内的 PNG、JPG 或 WebP 图片')
    const img=await createImageBitmap(file)
    try{
      const canvas=document.createElement('canvas')
      const ctx=canvas.getContext('2d')
      for(const size of [1400,1050,800]){
        const scale=Math.min(1,size/Math.max(img.width,img.height))
        canvas.width=img.width*scale
        canvas.height=img.height*scale
        ctx.fillStyle='white'
        ctx.fillRect(0,0,canvas.width,canvas.height)
        ctx.drawImage(img,0,0,canvas.width,canvas.height)
        const jpg=canvas.toDataURL('image/jpeg',.94).split(',')[1]
        if(jpg&&jpg.length<=720000){form.value.image=jpg;return}
      }
      throw Error('图片过大，请裁剪后再试')
    }finally{img.close()}
  })
}
const confirming=ref(false)
function cancel(){
  confirming.value=false
  verification.reset()
}
async function save(){
  if(busy.value||!confirming.value)return
  busy.value=true
  try{
    const result=await api('/admin/transfer-plugin',{...form.value,...verification.payload()},'PATCH')
    cancel()
    emit('saved',result)
    emit('close')
  }catch(e){verification.failed(e)}
  finally{busy.value=false}
}
</script>
<template>
  <t-dialog visible :header="confirming?'确认保存收款设置':'人工转账插件'" placement="center"  width="min(620px,94vw)" :footer="false" :close-on-overlay-click="false" @close="!busy&&(confirming?cancel():emit('close'))">
    <form v-if="confirming" @submit.prevent="save">
      <b>{{form.enabled?'将启用人工转账，请确认收款人及收款说明无误。':'将关闭人工转账。'}}</b>
      <OperatorFields :verification="verification"/>
      <div class="confirmActions"><t-button type="button" theme="default" :disabled="busy" @click="cancel">返回编辑</t-button>
        <t-button type="submit" :loading="busy">确认保存</t-button></div>
    </form>
    <form v-else-if="form" class="transferEditor" @submit.prevent="!busy&&(confirming=true)">
      <SectionTabs v-model="part" :items="['收款设置','自定义 HTML','用户端预览']"/>
      <div v-show="part===0" class="transferPart">
      <label class="enable"><input type="checkbox" v-model="form.enabled"/>启用人工转账</label>
      <label>收款二维码<input type="file" accept="image/png,image/jpeg,image/webp" :disabled="busy" @change="upload"/></label>
      <button v-if="form.image" type="button" class="link" @click="form.image=''">移除图片</button>
      <details><summary>其他收款信息（选填）</summary>
        <label>微信号<input v-model.trim="form.contact" maxlength="80"/></label>
        <label>收款码内容<input v-model.trim="form.qr" maxlength="1024" placeholder="无图片时使用 wxp:// 或 https:// 生成二维码"/></label>
      </details>
      </div>
      <div v-show="part===1" class="transferPart">
      <label>自定义 HTML<textarea v-model="form.html" rows="4" maxlength="8000" spellcheck="false" placeholder="&lt;p&gt;请扫码付款，转账时备注用户 ID。&lt;/p&gt;"/></label>
      <small>显示在收款码上方。支持标题、段落、列表、粗体、颜色、对齐和 HTTPS 链接。脚本、表单及外部图片会被过滤。</small>
      </div>
      <div v-show="part===2" class="transferPart">
      <b>用户端预览</b>
      <TransferGuide :config="form"/>
      <small>保存前请扫码核实收款人。上传图片会优先于收款码内容显示。</small>
      </div>
      <t-button type="submit" :loading="busy" :disabled="busy">保存插件设置</t-button>
    </form>
    <p v-if="error" role="alert">{{error}}</p>
  </t-dialog>
</template>
<style scoped>
form,label,.transferPart{display:grid;gap:8px;min-width:0}
form{grid-template-columns:minmax(0,1fr);max-height:68dvh;overflow:auto;padding:2px 6px}
.enable{display:flex;align-items:center}
input:not([type=checkbox]),textarea{box-sizing:border-box;min-width:0;width:100%;padding:8px;border:1px solid var(--stroke);border-radius:8px;color:inherit;background:transparent;font-size:16px}
summary{cursor:pointer}
small{color:var(--sub);line-height:1.5}
.transferGuide{background:var(--soft);border-radius:8px;padding:12px}
.confirmActions{display:flex;gap:10px;justify-content:flex-end;flex-wrap:wrap}
[role=alert]{color:#d54941}
:root[theme-mode="dark"] [role=alert]{color:#f87171}
</style>
