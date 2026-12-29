<script setup>
import { ref, shallowRef, computed, watch } from 'vue'
import { api } from '../api'
import { time } from './model'
import { unique, rank } from '../selection'
import OwnedProvider from './OwnedProvider.vue'
import ProductCards from './ProductCards.vue'
const props=defineProps({ db:Object, preview:Boolean, busy:Boolean, users:Map, initial:String, local:Boolean, post:Function, refresh:Function })
const emit=defineEmits(['edit','go'])
const selected=ref([]), current=ref('rainyun'), rain=shallowRef({}), primary=shallowRef([])
const loading=ref(false), writing=ref(false), info=ref(''), error=ref(''), dialog=ref(''), form=ref({})
const details=ref(false)
const review=computed(()=>props.db.offers.filter(o=>(o.supplier||'primary')===current.value&&(o.stale||o.unavailable)).length)
const pending=computed(()=>props.busy||writing.value||loading.value)
const offers=computed(()=>new Map(props.db.offers.map(o=>[o.pid,o])))
const imported=computed(()=>new Set(offers.value.keys()))
const sources=computed(()=>(!props.preview&&props.db.ownedMofang?['rainyun','primary','ownedMofang']:['rainyun','primary']).map(key=>{
  if(key==='ownedMofang')return {key,name:'魔方自有实例',configured:true,platform:'魔方财务'}
  const data=key==='rainyun'?rain.value:props.db.provider
  const profile=props.db.supplierProfiles?.[key]||{}
  const local=props.db.offers.filter(o=>(o.supplier||'primary')===key)
  return {...data,...profile,key,name:profile.name||(key==='rainyun'?'雨云':data.name),
    platform:props.preview?'示例接口':key==='rainyun'?'雨云开放平台':data.name,count:local.length,active:local.filter(o=>o.active).length}
}))
const source=computed(()=>sources.value.find(s=>s.key===current.value))
const records=computed(()=>{
  if(props.local)return props.db.offers.slice().sort((a,b)=>Number(b.family==='rcs')-Number(a.family==='rcs'))
  if(current.value!=='rainyun')return primary.value
  const rows=rain.value.items||[]
  return props.preview?rows.slice().sort(rank):rows
})
let round=0
async function read() {
  if(props.local)return
  const n=++round
  loading.value=true
  try {
    const [r,m]=await Promise.all(props.preview?[props.db.rain,{items:props.db.catalog}]:
      [api('/admin/rain'),props.db.provider.configured?api('/admin/catalog'):{items:[]}])
    if(n!==round)return
    rain.value=r||{};primary.value=m?.items||[]
    if(current.value==='rainyun'&&!r?.configured&&!r?.items?.length)current.value='primary'
  }catch(e){if(n===round)error.value='读取供应商失败，请刷新。'+e.message}
  finally{if(n===round)loading.value=false}
}
watch(()=>props.db,read,{immediate:true})
watch(current,()=>{selected.value=[];info.value=error.value=''})
const names=computed(()=>unique(props.db.offers.map(o=>o.category)))
const groups=computed(()=>unique(props.db.offers.filter(o=>!form.value.category||o.category===form.value.category).map(o=>o.group)))
function manage(){
  const s=source.value
  form.value={key:s.key,name:s.name,note:s.note||'',paused:!!s.paused,version:s.version||0}
  dialog.value='供应商设置'
}
function prepare(ids) {
  const local=ids.map(pid=>offers.value.get(pid))
  const item=ids.length===1 ? local[0]||records.value.find(o=>o.pid===ids[0]) : null
  form.value={items:ids.map((pid,i)=>({pid,version:local[i]?.version})),category:item?.category||'',group:item?.group||'',fresh:local.filter(i=>!i).length}
  dialog.value=props.local?'批量调整分类':'选品导入'
}
async function run(kind){
  if(pending.value||props.preview)return
  writing.value=true
  info.value=error.value=''
  const key=current.value
  try{
    if(kind==='供应商设置'){
      await props.post('/admin/providers/profile',form.value)
      info.value='已更新供应商资料'
    }else if(kind==='选品导入'||kind==='批量调整分类'){
      const {items,category,group,fresh}=form.value
      if(!props.local&&key==='primary'){
        for(const row of items.filter(i=>!i.version)){
          const linked=await props.post('/admin/offers/import',{pid:row.pid})
          row.version=linked.version
        }
      }
      await props.post('/admin/offers/assign',{items,category:category?.trim()||undefined,group:group?.trim()||undefined})
      info.value='已处理 '+items.length+' 项，新增草稿 '+fresh+' 项。已有商品保留定价和上架状态。'
      selected.value=[]
    }else{
      const data=await props.post((key==='rainyun'?'/admin/rain/':'/admin/providers/')+(kind==='测试连接'?'test':'sync'),{})
      info.value=data.message||('目录已同步'+(data.total?'，共 '+data.total+' 项':''))
      if(kind==='同步目录')selected.value=[]
    }
    dialog.value=''
    if(kind!=='测试连接')await props.refresh()
  }catch(e){
    error.value=e.message+(kind==='选品导入'?'。如涉及魔方商品，请刷新核对已导入草稿。':'')
    dialog.value=''
    await props.refresh()
  }finally{writing.value=false}
}
</script>
<template>
  <article v-if="!local" class="panel vendors">
    <div class="sectionHead"><h2>上游供应商</h2><span class="quiet">{{sources.filter(s=>s.configured).length}} 家已配置</span></div>
    <div class="vendorGrid">
      <button v-for="s in sources" :key="s.key" :aria-pressed="current===s.key" :disabled="writing" @click="current=s.key">
        <span><Glyph :n="s.key==='rainyun'?'Internet':'Server'"/><b>{{s.name}}</b><small :class="s.configured&&!s.paused?'ops-good':'ops-warn'">{{s.paused?'已暂停':s.configured?'已配置':'待配置'}}</small></span>
        <span v-if="s.key==='ownedMofang'">魔方财务　自有实例与商品目录</span><span v-else>目录 {{s.total??0}} 项　已对接 {{s.count}}　已上架 {{s.active}}</span>
      </button>
    </div>
    <div v-if="current!=='ownedMofang'" class="vendorSheet">
      <div><b>{{source.platform}}</b>　<span :class="source.enabled?'ops-good':'ops-warn'">{{source.enabled?'已开放采购':'真实采购关闭'}}</span>
        <p>最近同步　{{preview?'体验环境':source.lastSync?time(source.lastSync):'暂无同步时间'}}<template v-if="source.history">　已跳过停售 {{source.history}} 项</template></p>
        <p v-if="source.note">{{source.note}}</p>
      </div>
      <div class="ops-actions">
        <t-button theme="default" variant="outline" @click="details=true">接口详情</t-button>
        <template v-if="!preview">
        <t-button theme="default" variant="outline" :disabled="pending" @click="manage"><template #icon><Glyph n="Setting"/></template>设置</t-button>
        <t-button theme="default" variant="outline" :disabled="pending||!source.configured" @click="run('测试连接')">测试连接</t-button>
        <t-button :disabled="pending||!source.configured||source.paused" @click="dialog='同步目录'"><template #icon><Glyph n="Refresh"/></template>同步目录</t-button>
        </template>
      </div>
    </div>
  </article>
  <div v-if="error||info" class="ops-message" :class="error?'ops-warn':'ops-good'" role="status">{{error||info}}</div>
  <OwnedProvider :users="users" :refresh-list="refresh" v-if="!local&&current==='ownedMofang'" @busy="writing=$event"/>
  <ProductCards v-else :key="local?'offers':current" :rows="records" :section="local?'offers':'catalog'" :initial="initial"
    :vendor="source.name" :preview="preview" :busy="pending" :imported="imported" v-model="selected">
    <template #tools>
      <button v-if="selected.length" class="link" @click="selected=[]">清除所选</button>
      <t-button v-if="!preview&&(!local||selected.length)" :disabled="pending||!selected.length||selected.length>200||(!local&&source.paused)" @click="prepare(selected)">
        {{local?'调整分类':'导入商品'}}（{{selected.length}}）
      </t-button>
      <t-button v-if="local" @click="emit('go','catalog')">{{preview?'查看供应商':'从供应商添加'}}</t-button>
      <t-button theme="default" variant="outline" v-else @click="emit('go','offers')">本地商品 <Glyph n="ChevronRight"/></t-button>
    </template>
    <template #action="{row}">
      <t-button v-if="local" :disabled="pending" @click="emit('edit','offer',row)">
        <template #icon><Glyph n="Edit"/></template>编辑与定价
      </t-button>
      <t-button v-else-if="!local&&imported.has(row.pid)" theme="default" variant="outline" @click="emit('go','offers',row.pid)">
        查看商品 <Glyph n="ChevronRight"/>
      </t-button>
      <t-button v-else-if="!local&&!preview" :disabled="pending||source.paused" @click="prepare([row.pid])">
        <template #icon><Glyph n="Add"/></template>导入商品
      </t-button>
      <span class="quiet" v-else>只读</span>
    </template>
  </ProductCards>
  <t-dialog v-if="details" visible header="供应商接口详情" width="min(440px,94vw)" placement="center" :footer="false" @close="details=false">
    <dl class="vendorInfo">
      <dt>供应商名称</dt><dd>{{source.name}}</dd>
      <dt>接口类型</dt><dd>{{source.platform}}</dd>
      <dt>对接环境</dt><dd>{{preview?'免登录体验':source.internal?'内部联调':'正式接口'}}</dd>
      <dt>同步和导入</dt><dd>{{source.paused?'已暂停':source.configured?'可用':'待配置'}}</dd>
      <dt>已同步商品</dt><dd>{{source.total??0}} 项</dd>
      <dt>待复核商品</dt><dd>{{review}} 项</dd>
      <dt>接口凭据</dt><dd>{{preview?'体验模式不读取凭据':'由服务器管理'}}</dd>
    </dl>
    <p class="quiet">{{current==='rainyun'?'云服务器、游戏云、裸金属及对象存储按所选配置询价。支持在线收款及人工开通，自动采购关闭。':'可测试商户余额与购物车状态。新商品导入后，需在商品与定价中确认上架。'}}</p>
  </t-dialog>
  <t-dialog v-if="dialog" visible :header="dialog" placement="center" :footer="false" width="min(480px,94vw)" :close-on-overlay-click="false" :close-btn="!writing" @close="dialog=''">
    <div class="formBody ops-form">
      <template v-if="dialog==='供应商设置'">
        <label>供应商名称<t-input v-model="form.name" :maxlength="40"/></label>
        <label>运营备注<t-input v-model="form.note" :maxlength="120" placeholder="如负责人或适用的商品线"/></label>
        <label><t-switch v-model="form.paused"/> 暂停同步及导入</label>
        <p class="quiet">此设置不影响已上架商品。接口凭据仅保存在服务端。</p>
      </template>
      <p v-else-if="dialog==='同步目录'">从{{source.name}}拉取最新目录，更新已对接商品的规格和库存。新商品需勾选导入，停售商品将停止展示。此操作不会采购。</p>
      <template v-else>
        <p>已选 {{form.items.length}} 项，其中 {{form.fresh}} 项将导入为草稿。已有商品仅调整分类和分组。</p>
        <label>商品分类<t-select v-model="form.category" @create="v=>form.category=v" filterable creatable clearable :options="names.map(value=>({value,label:value}))" placeholder="输入新分类或选择已有分类"/></label>
        <label>商品分组<t-select v-model="form.group" @create="v=>form.group=v" filterable creatable clearable :options="groups.map(value=>({value,label:value}))" placeholder="如香港一区、香港二区"/></label>
        <p class="quiet">输入新名称后按回车创建。留空时沿用原分类或供应商分组。</p>
      </template>
      <div class="ops-actions"><t-button variant="outline" theme="default" :disabled="writing" @click="dialog=''">取消</t-button>
        <t-button :loading="writing" @click="run(dialog)">确认{{dialog==='供应商设置'?'保存':dialog==='同步目录'?'同步':'应用'}}</t-button></div>
    </div>
  </t-dialog>
</template>
<style scoped>
.vendorGrid {display:grid;grid-template-columns:repeat(auto-fit,minmax(min(250px,100%),1fr));gap:12px;margin:12px 0 16px}
.vendorGrid button {display:block;border-radius:10px;border:1px solid var(--stroke);padding:13px 15px;text-align:left;background:var(--surface);min-width:0}
.vendorGrid button[aria-pressed=true]{border-color:var(--accent);box-shadow:inset 0 0 0 .45px var(--accent),0 2px 6px #161c2713;background:color-mix(in srgb,var(--accent) 3%,var(--surface))}
.vendorGrid span {display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.vendorGrid b{font-size:15px;overflow-wrap:anywhere}
.vendorGrid svg{font-size:19px}
.vendorGrid small{margin-left:auto;font-size:12px}
.vendorGrid span+span,.vendorSheet p{color:var(--sub);margin-top:7px;line-height:1.55;font-size:12px;overflow-wrap:anywhere}
.vendorSheet{display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:12px}
.vendorSheet b{font-weight:600}
.vendorInfo{display:grid;grid-template-columns:auto minmax(0,1fr);gap:10px 12px;color:var(--sub);margin:0 0 15px}
.vendorInfo dd{color:var(--ink);text-align:right;overflow-wrap:anywhere;margin:0}
@media(max-width:680px){.vendorGrid{grid-template-columns:1fr;gap:8px}.vendorGrid button{padding:10px 12px}.vendorSheet .ops-actions{width:100%;justify-content:space-between}}
</style>
