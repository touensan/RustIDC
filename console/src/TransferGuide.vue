<script setup>
import {h} from 'vue'
import {QRCode} from 'tdesign-vue-next'
import {copy} from './cloud'
const props=defineProps({config:Object})
const tags=new Set('p div span section b strong em i u s small mark br hr h1 h2 h3 h4 blockquote ul ol li code pre a'.split(' '))
// Parse inertly and reconstruct only known HTML elements, never the input attributes.
function instructions(){
  const template=document.createElement('template')
  template.innerHTML=props.config.html||''
  function render(node,depth){
    if(node.nodeType===3)return node.data
    const tag=node.localName
    if(depth>24||!tags.has(tag)||node.namespaceURI!=='http://www.w3.org/1999/xhtml')return null
    const children=Array.from(node.childNodes,n=>render(n,depth+1))
    const attrs={}
    if(tag==='a'){
      try{
        const url=new URL(node.getAttribute('href'))
        if(url.protocol!=='https:'||url.username||url.password)return children
        Object.assign(attrs,{href:url.href,target:'_blank',rel:'noopener noreferrer nofollow'})
      }catch{return children}
    }
    const {color,textAlign}=node.style
    attrs.style={color:/^(#[a-f0-9]{3,8}|[a-z]+|rgb\([\d, ]+\))$/i.test(color)?color:'',textAlign}
    return h(tag,attrs,children)
  }
  return Array.from(template.content.childNodes,n=>render(n,0))
}
</script>
<template>
  <div class="transferGuide" translate="no">
    <div v-if="config.html" class="custom"><instructions/></div>
    <div v-if="config.contact">添加微信联系收款人 <button class="link" type="button" @click="copy(config.contact)">{{config.contact}} <Glyph n="Copy"/></button></div>
    <img v-if="config.image" :src="'data:image/jpeg;base64,'+config.image" alt="人工转账收款二维码"/>
    <div v-else-if="config.qr" class="code"><QRCode :value="config.qr" color="#111827" bg-color="#ffffff" :size="162" borderless/>扫码转账</div>
  </div>
</template>
<style scoped>
.transferGuide{display:grid;grid-template-columns:minmax(0,1fr);gap:10px;overflow-wrap:anywhere;line-height:1.6}
img{display:block;width:min(100%,240px);height:auto;justify-self:center}
.code{display:grid;justify-items:center;justify-self:center;background:white;color:#222;padding:8px;border-radius:8px}
.custom :deep(a){color:var(--td-brand-color);text-decoration:underline}
.custom :deep(pre){white-space:pre-wrap}
.custom :deep(ul),.custom :deep(ol){padding-inline-start:20px}
.custom :deep(li){list-style:revert}
</style>
