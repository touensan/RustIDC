<script setup>
import SectionTabs from '../SectionTabs.vue'
import Pager from '../Pager.vue'
import { useView } from '../viewMode'
import { computed, inject, ref, watch } from 'vue'

import { time } from '../model'
import { options,types } from './desk'
const {props,desk,busy,write,go,canRead,privateRows,privateError,loadingInbox}=inject('services')
const staff=props.staff, inbox=props.page==='messages'
const tab=ref(0)
const view=useView()
const personal=computed(()=>canRead.value && tab.value===1)
const privateCount=computed(()=>desk.value.unreadMessages||0)
const q=ref(''),filter=ref(''),onlyUnread=ref(false),page=ref(1),size=ref(10)
const kind=ref(staff&&Object.hasOwn(types,props.initial)?props.initial:staff?'news':'knowledge')
const draft=ref(null),opened=ref(null),sample=ref(false)
const source=computed(()=>personal.value?privateRows.value:inbox?props.db.notices:desk.value.items.filter(i=>i.kind===kind.value))
const categories=computed(()=>options([...new Set(source.value.map(i=>inbox?i.type:i.category))]))
const rows=computed(()=>source.value.filter(i=>(!onlyUnread.value||!i.read)&&(!filter.value||filter.value===(inbox?i.type:i.category))&&
 [i.subject,i.title,i.body,i.content,i.category,i.status].join(' ').toLowerCase().includes(q.value.trim().toLowerCase())))
const visible=computed(()=>rows.value.slice((page.value-1)*size.value,page.value*size.value))
const unread=computed(()=>source.value.filter(i=>!i.read))
const valid=computed(()=>['title','category','content'].every(k=>draft.value?.[k].trim())&&draft.value?.content.length<=(kind.value==='quick'?3000:4000))
watch(tab,()=>{filter.value=q.value='';onlyUnread.value=false;page.value=1;opened.value=null})
watch(kind,()=>{filter.value=q.value=''})
watch([filter,q,onlyUnread,kind],()=>page.value=1)
watch(rows,list=>page.value=Math.min(page.value,Math.ceil(list.length/size.value)||1))
function edit(item){
  sample.value=false
  draft.value=item?{...item}:{kind:kind.value,title:'',category:({quick:'技术支持',news:'服务公告',knowledge:'云服务器'})[kind.value],content:'',status:'草稿'}
}
async function save(status){
  if(valid.value&&await write('content',{...draft.value,status},'内容已保存'))draft.value=null
}
function mark(ids){return write('messages/read',{ids},'')}
async function markPrivate(row){
  const result=await write('messages/read',row?{id:row.id}:{all:true},'')
  if(!result)return
  desk.value.unreadMessages=result.unread
  for(const item of privateRows.value)if(!row||item.id===row.id)item.read=true
}
async function read(row){
  opened.value=row
  if(!row.read)await mark([row.id])
}
async function all(){
  const ids=unread.value.map(i=>i.id)
  for(let i=0;i<ids.length;i+=200)if(!await mark(ids.slice(i,i+200)))break
}
</script>
<template>
  <article class="panel">
    <SectionTabs v-if="canRead" v-model="tab" :items="['公告与提醒','站内私信'+(privateCount?'（'+privateCount+'）':'')]"/>
    <div class="contentHead" v-if="staff">
      <SectionTabs :items="Object.values(types)" :model-value="Object.keys(types).indexOf(kind)" @update:model-value="kind=Object.keys(types)[$event]"/>
      <div class="grow"/><t-button @click="edit()"><template #icon><Glyph n="Add"/></template>新建{{types[kind]}}</t-button>
    </div>
    <p v-if="!staff&&!inbox&&!desk.plugins.knowledge.enabled" class="desk-hint">帮助中心暂未开放。</p>
    <p v-if="staff&&!desk.plugins[kind].enabled" class="desk-hint">插件已停用，内容暂不展示。<button class="link" @click="go('plugins')">前往插件中心</button></p>
    <div class="desk-bar">
      <t-input class="desk-search" v-model="q" clearable :placeholder="inbox?'搜索消息':staff?'搜索标题或正文':'搜索问题或解决方法'"><template #prefix-icon><Glyph n="Search"/></template></t-input>
      <t-select v-if="!personal" style="width:146px" v-model="filter" clearable :options="categories" placeholder="全部分类"/>
      <t-checkbox v-if="inbox" v-model="onlyUnread">仅未读（{{personal?privateCount:unread.length}}）</t-checkbox>
      <span class="quiet">共 {{rows.length}} 条{{inbox&&source.length===500?' · 仅展示最近 500 条':''}}</span><div class="grow"/>
      <button v-if="personal" class="link" :disabled="busy || loadingInbox || !privateCount" @click="markPrivate()">全部已读</button>
      <button class="link" v-else-if="inbox" :disabled="busy||!unread.length" @click="all">全部标为已读</button>
      <ViewSwitch v-if="staff" v-model="view"/>
    </div>
    <p v-if="personal && privateError" class="desk-hint" role="alert">{{privateError}}</p>
    <p v-else-if="personal && loadingInbox && !privateRows.length" class="desk-hint">正在读取私信…</p>
    <Pager v-else v-model:page="page" v-model:size="size" :total="rows.length">
      <div v-if="!visible.length" class="empty"><Glyph :n="inbox?'Notification':'Folder'"/>{{filter||q||onlyUnread?'没有匹配的记录':inbox?'暂无站内消息':'暂无内容'}}</div>
      <div v-else-if="staff" class="tableWrap desk-rows" :data-view="view">
        <table class="rows desk-table">
          <thead><tr><th>标题</th><th>分类</th><th>状态</th><th>更新时间</th><th>操作</th></tr></thead>
          <tbody><tr v-for="r in visible" :key="r.id">
            <td class="cellTitle"><button class="link desk-subject" @click="edit(r)">{{r.title}}</button></td><td data-label="分类">{{r.category}}</td>
            <td class="cellState"><span class="mark" :class="{good:r.status==='发布'}">{{r.status}}</span></td>
            <td data-label="更新时间">{{time(r.updated)}}</td>
            <td class="cellActs"><button class="link" @click="edit(r)">编辑</button></td>
          </tr></tbody>
        </table>
      </div>
      <template v-else-if="personal">
        <article class="privateMessage" v-for="m in visible" :key="m.id">
          <div class="messageMeta">
            <span>{{m.category}}</span><b v-if="!m.read">未读</b>
            <time>{{time(m.time)}}</time>
            <button v-if="!m.read" class="link" :disabled="busy" @click="markPrivate(m)">标为已读</button>
          </div>
          <h3 translate="no">{{m.subject}}</h3>
          <p class="desk-body" translate="no">{{m.body}}</p>
        </article>
        <p v-if="source.length===200" class="desk-hint">仅展示最近 200 条私信</p>
      </template>
      <template v-else-if="inbox">
        <button v-for="m in visible" :key="m.id" :class="['inbox-line',{fresh:!m.read}]" @click="read(m)">
          <span>{{m.type}}</span><div><b translate="no">{{m.subject}}</b><small>{{m.body}}</small></div><time>{{time(m.time)}}</time><Glyph n="ChevronRight"/>
        </button>
      </template>
    </Pager>
  </article>
  <t-dialog v-if="draft" visible :header="(draft.id?'编辑':'新建')+types[kind]" width="min(1080px,96vw)" placement="center" dialog-class-name="wideDetail" :footer="false" :close-on-overlay-click="false" @close="draft=null">
    <div class="service-pane desk-form">
      <div class="desk-bar"><span class="quiet">{{draft.id?'当前状态 · '+draft.status:'尚未保存'}}</span><div class="grow"/><button class="link" @click="sample=!sample">{{sample?'继续编辑':'预览'}}</button></div>
      <template v-if="sample"><h2>{{draft.title}}</h2><p class="desk-body">{{draft.content}}</p></template>
      <template v-else>
        <label>标题<t-input v-model="draft.title" placeholder="请输入标题" :maxlength="80"/></label>
        <label>分类<t-input v-model="draft.category" placeholder="请输入分类" :maxlength="30"/></label>
        <label>正文<t-textarea v-model="draft.content" placeholder="请输入正文" :maxlength="kind==='quick'?3000:4000" :autosize="{minRows:9,maxRows:18}"/></label>
      </template>
      <p class="desk-hint">{{kind==='quick'?'仅客服可见，插入回复框后仍需人工发送。':kind==='news'?'发布后将出现在所有客户的消息中心。':'发布后所有客户均可在帮助中心查阅。'}}{{props.preview?'本次为体验，仅当前标签页可见。':''}}</p>
      <div class="desk-bar">
        <button v-if="draft.id&&draft.status!=='归档'" class="link" :disabled="busy" @click="save('归档')">归档下架</button>
        <div class="grow"/>
        <t-button v-if="draft.status!=='发布'" theme="default" variant="outline" :disabled="!valid||busy" @click="save('草稿')">保存草稿</t-button>
        <t-button :loading="busy" :disabled="!valid" @click="save('发布')">{{draft.status==='发布'?'更新并发布':'确认发布'}}</t-button>
      </div>
    </div>
  </t-dialog>
  <t-dialog v-if="opened" visible placement="center" width="min(560px,92vw)"
    :footer="false" aria-label="消息详情" @close="opened=null">
    <template #header>
      <h2 class="messageTitle" translate="no">{{opened.subject}}</h2>
    </template>
    <article class="messageReader">
      <div class="messageMeta">
        <span>{{opened.type}}</span>
        <span v-if="opened.category && opened.category!==opened.type">{{opened.category}}</span>
        <time>{{time(opened.time)}}</time>
      </div>
      <p class="desk-body">{{opened.body}}</p>
      <div class="messageActions">
        <t-button theme="default" variant="outline" @click="opened=null">关闭</t-button>
        <t-button v-if="opened.path" @click="go(opened.path)">{{opened.action}}</t-button>
      </div>
    </article>
  </t-dialog>
</template>
<style scoped>
.privateMessage{border-top:1px solid var(--edge);padding:16px 0;overflow-wrap:anywhere}
.privateMessage h3{margin:10px 0 5px;font-size:15px}
.privateMessage p{white-space:pre-wrap;margin:0}
.privateMessage b{font-size:12px;border-radius:5px;padding:2px 6px;background:var(--soft);color:var(--choice-accent)}
.messageTitle{margin:0;padding-right:14px;color:var(--ink);font-size:18px;font-weight:600;line-height:1.5;overflow-wrap:anywhere}
.messageReader{color:var(--ink);overflow-wrap:anywhere}
.messageMeta{display:flex;align-items:center;gap:4px 12px;flex-wrap:wrap;font-size:13px;color:var(--sub)}
.messageMeta span:first-child{color:var(--choice-accent);font-weight:600}
.messageMeta time{margin-left:auto;font-variant-numeric:tabular-nums}
.messageReader .desk-body{margin:16px 0 22px;padding-top:16px;border-top:1px solid var(--edge);font-size:15px;line-height:1.85}
.messageActions{display:flex;justify-content:flex-end;gap:10px}
</style>
