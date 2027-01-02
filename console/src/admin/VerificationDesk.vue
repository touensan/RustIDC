<script setup>
import {onMounted,ref} from 'vue'
import {onPageRefresh} from '../pageRefresh'
import {api} from '../api'
import {time} from './model'
import SectionTabs from '../SectionTabs.vue'
import Pager from '../Pager.vue'

const tabs=['待审核企业实名','全部实名审核记录']
const labels={pending:'审核中',approved:'已认证',rejected:'已驳回',expired:'已过期',failed:'失败',starting:'申请中',superseded:'已替换'}
const tab=ref(0), q=ref(''), query=ref(''), page=ref(1), size=ref(10), total=ref(0), rows=ref([])
const busy=ref(false), error=ref(''), notice=ref(''), review=ref(null)
async function load(){
  busy.value=true
  error.value=''
  review.value=null
  rows.value=[]
  try{
    const result=await api('/admin/kyc/query',{query:query.value,page:page.value,size:size.value,
      kind:tab.value?'all':'enterprise',status:tab.value?'all':'pending'})
    rows.value=result.items
    total.value=result.total
  }catch(e){error.value=e.message}
  finally{busy.value=false}
}
onMounted(load)
onPageRefresh(load)
function search(index){
  if(busy.value)return
  tab.value=index
  page.value=1
  query.value=q.value
  notice.value=''
  load()
}
function start(id,action){
  notice.value=error.value=''
  review.value={id,action,rejectReason:''}
}
async function submit(){
  if(!review.value||busy.value)return
  const {id,action,rejectReason}=review.value
  if(action==='reject'&&!rejectReason.trim())return
  busy.value=true
  try{
    await api('/admin/kyc/'+encodeURIComponent(id)+'/review',{action,rejectReason})
    notice.value=action==='approve'?'企业实名认证已通过':'已驳回申请并通知客户'
    if(!tab.value&&rows.value.length===1&&page.value>1)page.value--
    await load()
  }catch(e){
    if(e.status===409){await load();notice.value='此申请已处理，列表已刷新。'}
    else review.value.error=e.message
  }finally{busy.value=false}
}
</script>
<template>
  <article class="panel verificationDesk">
    <SectionTabs :items="tabs" :model-value="tab" @update:model-value="search"/>
    <form class="row search" @submit.prevent="search(tab)">
      <input v-model.trim="q" type="search" aria-label="搜索实名记录" placeholder="客户、邮箱、企业名称或信用代码" maxlength="190">
      <t-button type="submit" :loading="busy">查询</t-button>
    </form>
    <p v-if="notice" role="status">{{notice}}</p>
    <p v-if="error" role="alert">{{error}} <button class="link" @click="load">重试</button></p>
    <Pager v-model:page="page" v-model:size="size" :total="total" :disabled="busy" @turn="load">
      <p v-if="!rows.length&&!error">{{busy?'读取中…':'暂无符合条件的实名记录'}}</p>
      <section v-for="r in rows" :key="r.kind+r.id">
        <header class="row">
          <h3>{{r.kind==='enterprise'?r.companyName:'个人实名认证 · 支付宝'}}</h3>
          <span class="mark" :class="{good:r.status==='approved',bad:['rejected','failed'].includes(r.status)}">{{labels[r.status]||r.status}}</span>
        </header>
        <dl>
          <div><dt>提交客户</dt><dd>{{r.name}} · {{r.email}} · {{r.uid}}</dd></div>
          <div><dt>提交时间</dt><dd>{{time(r.created)}}</dd></div>
          <template v-if="r.kind==='enterprise'">
            <div><dt>统一社会信用代码</dt><dd>{{r.creditCode}}</dd></div>
            <div><dt>法定代表人</dt><dd>{{r.legalPerson}}</dd></div>
            <div><dt>联系电话</dt><dd>{{r.contactPhone}}</dd></div>
            <div><dt>备注</dt><dd>{{r.licenseNote||'无'}}</dd></div>
          </template>
        </dl>
        <p v-if="r.rejectReason" class="rejected">驳回原因　{{r.rejectReason}}</p>
        <template v-if="r.kind==='enterprise'&&r.status==='pending'">
          <form v-if="review?.id===r.id" @submit.prevent="submit">
            <label v-if="review.action==='reject'">驳回原因（将发送给客户）
              <textarea required maxlength="300" rows="3" v-model.trim="review.rejectReason" :readonly="busy"></textarea>
            </label>
            <p v-else>确认已核验 {{r.companyName}} 的资料并通过认证？</p>
            <p v-if="review.error" role="alert">{{review.error}}</p>
            <div class="row">
              <t-button type="submit" :theme="review.action==='reject'?'danger':'primary'" :loading="busy"
                :disabled="review.action==='reject'&&!review.rejectReason">{{review.action==='reject'?'确认驳回':'确认通过'}}</t-button>
              <button type="button" class="link" :disabled="busy" @click="review=null">取消</button>
            </div>
          </form>
          <div v-else class="row">
            <t-button :disabled="busy" @click="start(r.id,'approve')">通过认证</t-button>
            <button type="button" class="rejected" :disabled="busy" @click="start(r.id,'reject')">驳回</button>
          </div>
        </template>
      </section>
    </Pager>
  </article>
</template>
<style scoped>
.verificationDesk{--red:#d54941;--green:var(--mint-solid,#007c70);min-width:0;overflow-wrap:anywhere;line-height:1.6}
:global(:root[theme-mode="dark"] .verificationDesk){--red:#f87171;--green:var(--mint,#39C5BB)}
.row{display:flex;align-items:center;gap:14px;flex-wrap:wrap}
.search{margin-bottom:16px}
input,textarea{min-width:0;box-sizing:border-box;font:inherit;color:inherit;background:var(--surface);border:1px solid var(--stroke);border-radius:8px;padding:9px}
input{flex:1}
textarea{width:100%}
section{padding:16px;border:1px solid var(--stroke);border-radius:14px;margin-bottom:12px}
header{justify-content:space-between}
h3,dd{margin:0}
dl{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,270px),1fr));gap:10px}
dt,p{color:var(--sub);font-size:13px}
.rejected,.failed,[role=alert]{color:var(--red)}
.approved,[role=status]{color:var(--green)}
.verificationDesk :deep(.t-button--theme-primary){background:var(--green);border-color:var(--green);color:var(--surface)}
.verificationDesk :deep(.t-button--theme-danger){background:var(--red);border-color:var(--red);color:var(--surface)}
@media(max-width:600px){
  dl>div{display:flex;justify-content:space-between;gap:18px}
  dl dt{flex:none}
  dl dd{text-align:right;font-size:13px}
.verificationDesk :deep(.sectionTabs button){flex:1 1 0;white-space:normal;font-size:12px;padding-inline:2px}}
</style>
