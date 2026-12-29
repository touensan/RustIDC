<script setup>
import { ref,onMounted,computed } from 'vue'
import { api } from '../api.js'
import original from '../branding/logo.svg'
import { siteLogo } from '../brand.js'

const saved=ref(null),name=ref(''),logo=ref(),busy=ref(false),error=ref('')
const preview=computed(()=>logo.value===undefined?siteLogo:logo.value?'data:image/png;base64,'+logo.value:original)
const changed=computed(()=>saved.value&&(name.value.trim()!==saved.value.name||logo.value!==undefined))
const success=ref(sessionStorage.getItem('brand-saved')==='yes')
sessionStorage.removeItem('brand-saved')
async function load(){
  error.value=''
  try{
    saved.value=await api('/admin/branding')
    name.value=saved.value.name
  }catch(e){error.value=e.message}
}
onMounted(load)
async function choose(event){
  const file=event.target.files[0]
  event.target.value=''
  if(!file)return
  success.value=false
  error.value=''
  if(!['image/png','image/jpeg','image/webp','image/svg+xml'].includes(file.type)||file.size>4194304){
    error.value='请选择不超过 4 MB 的 PNG、JPG、WebP 或 SVG 图片'
    return
  }
  busy.value=true
  try{
    const img=new Image()
    img.src=await new Promise((resolve,reject)=>{
      const reader=new FileReader()
      reader.onload=()=>resolve(reader.result)
      reader.onerror=()=>reject(reader.error)
      reader.readAsDataURL(file)
    })
    await img.decode()
    const canvas=document.createElement('canvas')
    canvas.width=canvas.height=256
    const scale=256/Math.max(img.width,img.height)
    const w=img.width*scale,h=img.height*scale
    canvas.getContext('2d').drawImage(img,(256-w)/2,(256-h)/2,w,h)
    logo.value=canvas.toDataURL('image/png').split(',')[1]
  }catch{error.value='无法读取图片，请换一张清晰的 PNG 图片。'}
  finally{busy.value=false}
}
async function save(){
  if(!changed.value||busy.value)return
  busy.value=true
  error.value=''
  success.value=false
  try{
    await api('/admin/branding',{revision:saved.value.revision,name:name.value.trim(),logo:logo.value},'PATCH')
    sessionStorage.setItem('brand-saved','yes')
    location.reload()
  }catch(e){error.value=e.message;busy.value=false}
}
</script>
<template>
  <section class="panel identity">
    <h3>站点名称与图标</h3>
    <p class="quiet">保存后，官网、登录页、控制台和浏览器标签页会一起更新。</p>
    <p v-if="error" role="alert">{{error}} <t-button v-if="!saved" variant="text" @click="load">重试</t-button></p>
    <p v-if="success&&!changed" role="status">站点设置已保存</p>
    <form v-if="saved" @submit.prevent="save">
      <div class="fields">
        <label>站点名称<t-input v-model="name" maxlength="24" placeholder="请输入站点名称"/></label>
        <div>站点图标</div>
        <div class="controls">
          <img :src="preview" alt="" width="56" height="56">
          <label class="upload">选择图片<input type="file" accept="image/png,image/jpeg,image/webp,image/svg+xml" :disabled="busy" @change="choose"></label>
          <t-button variant="text" :disabled="busy" @click="logo='';error=''">恢复默认图标</t-button>
        </div>
        <small class="quiet">支持 PNG、JPG、WebP、SVG，最大 4 MB。建议使用正方形透明图片。</small>
        <div class="controls">
          <t-button type="submit" :loading="busy" :disabled="!changed||!name.trim()">保存更改</t-button>
          <t-button variant="outline" :disabled="busy||!changed" @click="name=saved.name;logo=undefined;error=''">撤销修改</t-button>
        </div>
      </div>
      <aside><strong>显示预览</strong>
        <div class="sample"><img :src="preview" width="36" height="36" alt="">{{name.trim()||'站点名称'}}</div>
        <div class="sample night"><img :src="preview" width="36" height="36" alt="">{{name.trim()||'站点名称'}}</div>
      </aside>
    </form>
  </section>
</template>
<style scoped>
.identity{padding:clamp(16px,3vw,32px);border-radius:12px;background:var(--td-bg-color-container)}
h3{margin:0 0 8px}p{margin:6px 0 16px}
form{display:grid;grid-template-columns:1.25fr 1fr;gap:clamp(24px,5vw,72px);max-width:980px;margin-top:30px}
.fields,aside{display:grid;align-content:start;gap:14px;min-width:0}
label{display:grid;gap:10px}.controls,.sample{display:flex;align-items:center;gap:12px}.controls{flex-wrap:wrap}
.upload{position:relative;cursor:pointer;padding:7px 14px;border:1px solid var(--td-component-border);border-radius:6px;overflow:hidden}
.upload:focus-within{border-color:var(--td-brand-color)}input{position:absolute;inset:0;cursor:pointer;opacity:0;width:100%}
.sample{background:white;color:#182332;font-size:20px;font-weight:650;padding:22px;border:1px solid #dfe5ec;border-radius:10px;overflow-wrap:anywhere}
.night{background:#121820;color:white;border-color:#202932}
[role=alert]{color:var(--td-error-color)}[role=status]{color:var(--td-success-color)}
@media(max-width:850px){form{grid-template-columns:1fr}}
</style>
