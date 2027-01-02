<script setup>
import {computed,onMounted,onUnmounted,ref,watch} from 'vue'
import {api} from '../api'
import {time,units} from './model'
import {OperatorFields,useVerification} from './StaffDesk.vue'

// Guided setup for one supplier plugin: credential, catalogue, selection.
const props=defineProps({supplier:Object,total:Number,busy:Boolean,rows:Array,picked:Array})
const emit=defineEmits(['changed','done','progress'])
const verify=useVerification()
const open=ref(''),saving=ref(false),reading=ref(false),note=ref(''),failure=ref('')
const key=ref(''),kind=ref('bearer')
const form=ref({}),shelf=ref(null)
const ready=computed(()=>!!props.supplier?.configured)
const loaded=computed(()=>!!props.supplier?.lastSync&&props.total>0)
const chosen=computed(()=>{const ids=new Set(props.picked);return props.rows.filter(r=>ids.has(r.pid))})
const usable=computed(()=>chosen.value.filter(r=>r.trial).length)
const markup=computed(()=>units(form.value.markup??''))
const ratio=computed(()=>/^\d{1,2}(\.\d{1,2})?$/.test(form.value.ratio??'')?Math.round(Number(form.value.ratio)*10000):null)
const running=computed(()=>!!shelf.value?.running)
const percent=computed(()=>{const p=shelf.value?.progress;return p?.total?Math.min(100,Math.floor(p.done*100/p.total)):0})
let timer,gone=false,expect=false
async function poll(){
  clearTimeout(timer)
  try{
    const r=await api('/admin/rain/trial')
    if(gone)return
    const was=running.value
    shelf.value=r.shelf||null
    form.value.defaults=r.rules||null
    if(running.value){expect=false;timer=setTimeout(poll,5000)}
    else if(was){const x=shelf.value?.result;note.value=x?'导入完成，在架 '+(x.listed??0)+' 款，缺货 '+(x.empty??0)+' 款。':'导入完成。';emit('done')}
    else if(expect){expect=false;timer=setTimeout(poll,4000)}
  }catch{if(!gone&&(running.value||expect))timer=setTimeout(poll,10000)}
}
onMounted(()=>{if(props.supplier?.afterOnly)poll()})
watch(()=>props.supplier?.afterOnly,v=>{if(v&&!shelf.value)poll()})
onUnmounted(()=>{gone=true;clearTimeout(timer)})
function editKey(){verify.reset();key.value='';open.value='key'}
function choose(){
  verify.reset()
  const d=form.value.defaults
  form.value={defaults:d,markup:String((d?.markupBps??0)/100),ratio:String((d?.ratioBps??20000)/10000),requireKyc:false,publish:true,follow:false}
  open.value='import'
}
async function saveKey(){
  if(saving.value||!key.value.trim())return
  saving.value=true
  try{
    const r=await api('/admin/rain/key',{key:key.value.trim(),type:kind.value,...verify.payload()})
    key.value='';open.value='';verify.reset()
    await discover(r.message)
  }catch(e){verify.failed(e)}finally{saving.value=false}
}
async function discover(prefix){
  if(reading.value)return
  reading.value=true;failure.value='';note.value=''
  try{
    const r=await api('/admin/rain/discover',{})
    note.value=(typeof prefix==='string'?prefix+'。':'')+r.message+'。'
  }catch(e){failure.value=e.message}
  finally{reading.value=false;emit('changed')}
}
async function submit(){
  if(saving.value||markup.value===null||ratio.value===null)return
  saving.value=true
  try{
    const f=form.value
    const r=await api('/admin/rain/import',{pids:chosen.value.map(x=>x.pid),markupBps:markup.value,ratioBps:ratio.value,
      requireKyc:f.requireKyc,publish:f.publish,follow:f.follow,...verify.payload()})
    open.value='';verify.reset()
    note.value='已开始导入 '+r.count+' 款'+(r.skipped?'，跳过 '+r.skipped+' 款':'')+'。可以离开本页，导入会继续。'
    shelf.value={running:true,progress:{total:0,done:0}}
    expect=true;timer=setTimeout(poll,2500)
    emit('progress')
  }catch(e){verify.failed(e)}finally{saving.value=false}
}
defineExpose({choose})
</script>
<template>
  <section class="panel guide" aria-label="上游商品导入">
    <div class="sectionHead"><h2>导入商品</h2><span v-if="supplier.lastSync" class="quiet">最近读取 {{time(supplier.lastSync)}}</span></div>
    <ol>
      <li :class="{ok:ready}">
        <i>1</i><div><b>填写接口密钥</b><p>{{ready?'已填写，可随时更换。':'在供应商后台复制 API 密钥，粘贴到这里。'}}</p></div>
        <t-button :variant="ready?'outline':'base'" :theme="ready?'default':'primary'" :disabled="busy||reading" @click="editKey">{{ready?'更换密钥':'填写密钥'}}</t-button>
      </li>
      <li :class="{ok:loaded}">
        <i>2</i><div><b>读取全部商品</b><p>{{loaded?'已读取 '+total+' 款，其中 '+rows.filter(r=>r.trial).length+' 款支持试用。':'列出供应商在售的所有商品，只读取，不会下单。'}}</p></div>
        <t-button :variant="loaded?'outline':'base'" :theme="loaded?'default':'primary'" :disabled="!ready||busy" :loading="reading" @click="discover">{{loaded?'重新读取':'读取商品'}}</t-button>
      </li>
      <li>
        <i>3</i><div><b>筛选、勾选并导入</b><p>{{picked.length?'已选 '+picked.length+' 款。':'在下方按分类、地区、试用筛选，可一键全选结果。'}}</p></div>
        <slot :ready="loaded&&picked.length>0"/>
      </li>
    </ol>
    <div v-if="running" class="run" role="status"><span>{{shelf.progress?.total?'正在核对价格和库存　'+shelf.progress.done+' / '+shelf.progress.total:'正在准备导入…'}}</span>
      <t-progress :percentage="percent" :label="false"/></div>
    <p v-if="note" role="status" class="vendorGood">{{note}}</p>
    <p v-if="failure" role="alert" class="vendorRisk">{{failure}}</p>
  </section>
  <t-dialog v-if="open==='key'" visible header="填写接口密钥" placement="center" width="min(460px,94vw)" :footer="false" :close-on-overlay-click="false" @close="!saving&&(open='')">
    <form class="fields" @submit.prevent="saveKey">
      <label>密钥类型
        <t-radio-group v-model="kind" variant="default-filled"><t-radio-button value="bearer">新版密钥</t-radio-button><t-radio-button value="legacy">旧版密钥</t-radio-button></t-radio-group>
      </label>
      <label>接口密钥<t-input v-model="key" type="password" autocomplete="new-password" placeholder="粘贴完整密钥"/></label>
      <p class="quiet">保存前会先验证密钥是否有效。密钥只存放在服务器，页面不会再次显示。</p>
      <OperatorFields :verification="verify"/>
      <t-button type="submit" :loading="saving" :disabled="!key.trim()">验证并保存</t-button>
    </form>
  </t-dialog>
  <t-dialog v-if="open==='import'" visible header="导入并上架" placement="center" width="min(500px,94vw)" :footer="false" :close-on-overlay-click="false" @close="!saving&&(open='')">
    <form class="fields" @submit.prevent="submit">
      <p>已选 {{chosen.length}} 款，可导入 <b>{{usable}}</b> 款。<template v-if="chosen.length>usable">其余 {{chosen.length-usable}} 款不支持试用，会自动跳过。</template></p>
      <label>在官网价上加价（%）<t-input v-model="form.markup" inputmode="decimal" placeholder="0 表示按官网价销售"/></label>
      <label>退货折旧倍率<t-input v-model="form.ratio" inputmode="decimal" placeholder="2"/></label>
      <p class="quiet">客户在售后期内退货时，按试用成本乘以此倍率扣费。加价和倍率对全部试用商品生效。</p>
      <label class="switch"><t-switch v-model="form.publish"/><span>导入后立即上架<small>关闭则先存为未上架</small></span></label>
      <label class="switch"><t-switch v-model="form.follow"/><span>自动上架同地区的新款<small>以后供应商新增型号时无需再导入，同时会包含本次未勾选的同地区型号</small></span></label>
      <label class="switch"><t-switch v-model="form.requireKyc"/><span>新增地区要求实名<small>中国大陆地区默认要求实名</small></span></label>
      <p v-if="markup===null||ratio===null" class="vendorRisk">请检查加价和倍率，最多两位小数。</p>
      <OperatorFields :verification="verify"/>
      <t-button type="submit" :loading="saving" :disabled="!usable||markup===null||ratio===null">导入 {{usable}} 款</t-button>
    </form>
  </t-dialog>
</template>
<style scoped>
.guide{margin-top:var(--g)}
ol{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:12px;list-style:none;margin:12px 0 0;padding:0}
li{display:grid;grid-template-columns:26px minmax(0,1fr);align-content:space-between;gap:12px 10px;padding:14px;border:1px solid var(--edge);border-radius:10px;min-width:0}
li i{display:grid;place-items:center;width:26px;height:26px;border-radius:50%;background:var(--soft);color:var(--sub);font-style:normal;font-size:13px}
li.ok i{background:color-mix(in srgb,var(--mint-solid) 14%,var(--surface));color:var(--mint-solid)}
li p{margin:3px 0 0;color:var(--sub);font-size:12px;line-height:1.6}
li>:last-child:not(div){grid-column:1/-1}
.run{display:grid;gap:6px;margin-top:14px;color:var(--sub);font-variant-numeric:tabular-nums}
.fields{display:grid;grid-template-columns:minmax(0,1fr);gap:13px;max-height:72dvh;overflow:auto;padding:2px}
.fields p{margin:0;line-height:1.65}
.fields label:not(.switch):not(.t-radio-button){display:grid;gap:6px;min-width:0}
.switch{display:flex;align-items:flex-start;gap:10px}
.switch small{display:block;color:var(--sub);line-height:1.5}
.vendorRisk{color:#d54941}.vendorGood{color:var(--mint-solid)}
:root[theme-mode="dark"] .vendorRisk{color:#f87171}
:root[theme-mode="dark"] :is(.vendorGood,li.ok i){color:var(--mint-link)}
@media(max-width:820px){ol{grid-template-columns:minmax(0,1fr)}li{grid-template-columns:26px minmax(0,1fr) auto;align-items:center}li>:last-child:not(div){grid-column:auto}}
@media(max-width:420px){li>:last-child:not(div){grid-column:1/-1}}
</style>
