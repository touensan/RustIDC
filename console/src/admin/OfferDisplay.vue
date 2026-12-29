<script setup>
import Presentation from '../Presentation.vue'
const props=defineProps({config:Object,offer:Object,readonly:Boolean})
const templates={
  default:['默认展示',''],cloud:['云服务器','<b>云服务器 · {region}</b><p>{spec}</p>'],
  physical:['物理机','<h3>{name}</h3><p>机房 · {region}</p><p>硬件配置 · {spec}</p>'],
  domain:['域名','<b>{name}</b><p>注册与续费说明</p><p>{spec}</p>'],custom:['自定义 HTML',null]
}
const choices=Object.entries(templates).map(([value,[label]])=>({value,label}))
function select(key){
  const next=templates[key][1]
  if(next!==null&&props.config.html&&props.config.html!==templates[props.config.template]?.[1]&&!confirm('替换当前配置 HTML？')){return}
  props.config.template=key
  if(next!==null)props.config.html=next
}
</script>
<template>
  <section class="displayEdit">
    <template v-if="!readonly">
      <div class="formPair">
        <label>前台展示模板<t-select class="templateSelect" :value="config.template" :options="choices" @change="select"/></label>
        <label>本商品拨测 IP<input v-model.trim="config.ip" placeholder="管理员选填，留空不显示拨测"/></label>
      </div>
      <label>配置 HTML<textarea rows="4" v-model="config.html" placeholder="支持 {name}、{region}、{spec}、{ip}"/></label>
      <label>公开备注 HTML<textarea rows="2" v-model="config.note" placeholder="展示给客户，请勿填写内部信息"/></label>
      <small>拨测仅用本商品填写的 IP，显示在选购页和购物车。支持标题、段落、列表、颜色与 HTTPS 链接。配置变量可用 {name}、{region}、{spec}、{ip}。留空沿用默认规格。</small>
    </template>
    <div class="sample"><b>展示预览</b><div v-if="!config.html">{{offer.spec}}</div><Presentation :offer="offer" :config="config"/></div>
  </section>
</template>
<style scoped>
.displayEdit,.displayEdit label{display:grid;min-width:0;gap:8px}
input,textarea{width:100%;background:var(--surface);color:inherit;min-width:0;border:1px solid var(--stroke);border-radius:7px;padding:8px;font-size:15px}
.sample{background:var(--soft);border-radius:8px;padding:12px;overflow-wrap:anywhere}
</style>
