<script setup>
import {computed,inject,ref,watch} from 'vue'
import {time} from '../model'
import Pager from '../Pager.vue'
import {options} from './desk'
import { localizedMatch } from '../i18n'
const {props,desk,go}=inject('services')
const guides=[
  {id:'topup',category:'订单与财务',title:'如何充值和继续付款？',path:'finance/flows',
   steps:[['Wallet','我的钱包','在充值中心选择金额和付款方式。选择自定义时，可输入 1 至 1000 元，精确到分。'],
          ['Time','继续支付','发起充值后，钱包会列出最近三笔。请在五分钟内在线付款或提交人工转账凭证。超时关闭，请新建充值单。'],
          ['FilePaste','核对记录','打开我的订单查看所有充值请求。若已扣款，请先核对收支明细，切勿重复支付。需要帮助时请附上订单编号。']]},
  {id:'access',category:'账户安全',title:'如何更换登录邮箱和绑定 QQ？',path:'account/settings',
   steps:[['Setting','账户设置','昵称用于展示。设置用户名后，用户名和邮箱都能用于登录。手机号为选填联系方式。'],
          ['Secured','更换邮箱','输入新邮箱和当前密码，完成图形验证后发送验证码。在五分钟内输入新邮箱收到的验证码，确认更换。'],
          ['UserCircle','绑定 QQ','在登录方式中选择绑定 QQ，核对授权页面上的账号并完成授权。解绑前请确认可以使用密码登录。']]},
  {id:'storage',category:'云服务器',title:'怎样选择系统盘和数据盘？',path:'create/rcs',
   steps:[['Server','选择配置','先选地域、线路和套餐。切换处理器后，请按当前套餐确认支持的磁盘类型和容量。'],
          ['HardDiskStorage','存储与网络','系统盘用于安装操作系统。按业务需要添加数据盘，分别选择磁盘类型和容量。扩容前请先备份重要数据。'],
          ['File','账单预览','核对系统盘扩容费、数据盘费用、购买时长和数量。选购的数据盘费用会计入本次应付金额。']]}
]
const icon=category=>({'云服务器':'Server','订单与财务':'Wallet','服务支持':'Service','账户安全':'Secured'})[category]||'File'
const articles=computed(()=>desk.value.plugins.knowledge.enabled?[...desk.value.items.filter(i=>i.kind==='knowledge'&&i.status==='发布'),...guides]:[])
const current=computed(()=>articles.value.find(i=>i.id===props.initial))
const term=ref(''),filter=ref(''),page=ref(1),size=ref(10)
const categories=computed(()=>options([...new Set(articles.value.map(i=>i.category))]))
const rows=computed(()=>articles.value.filter(i=>{
  if(filter.value&&i.category!==filter.value)return false
  return [i.title,i.category,i.content,...(i.steps||[]).flat()].filter(Boolean).some(t=>localizedMatch(t,term.value))
}))
watch([term,filter],()=>page.value=1)
const visible=computed(()=>rows.value.slice((page.value-1)*size.value,page.value*size.value))
</script>
<template>
  <article v-if="current" class="panel reader">
    <button class="link" @click="go('help')"><Glyph n="ArrowLeft"/> 全部文章</button>
    <div class="byline">{{current.category}} <time v-if="current.updated">{{time(current.updated)}}</time></div>
    <h2>{{current.title}}</h2>
    <figure v-if="current.steps" class="guide" aria-label="操作步骤">
      <template v-for="([glyph,name],index) in current.steps" :key="glyph">
        <Glyph v-if="index" n="ChevronRight"/><span><Glyph :n="glyph"/>{{name}}</span>
      </template>
    </figure>
    <template v-for="([,name,text],index) in current.steps" :key="index">
      <h3>{{index+1}}. {{name}}</h3><p>{{text}}</p>
    </template>
    <p v-for="(paragraph,index) in current.content?.split(/\n+/)" :key="index">{{paragraph}}</p>
    <footer>
      <t-button v-if="current.path" @click="go(current.path)">{{current.steps[0][1]}} <Glyph n="ChevronRight"/></t-button>
      <button v-if="desk.plugins.support.enabled" class="link" @click="go('tickets/new')">仍需帮助，提交工单 <Glyph n="ChevronRight"/></button>
    </footer>
  </article>
  <article v-else class="panel articles">
    <p v-if="!desk.plugins.knowledge.enabled" class="desk-hint">帮助中心暂未开放。</p>
    <template v-else>
      <div class="desk-bar">
        <t-input class="desk-search" v-model="term" clearable placeholder="搜索文章"><template #prefix-icon><Glyph n="Search"/></template></t-input>
        <t-select v-model="filter" clearable :options="categories" style="width:166px" placeholder="全部分类"/>
      </div>
      <Pager v-model:page="page" v-model:size="size" :total="rows.length">
        <p v-if="!visible.length" class="empty">没有匹配的记录</p>
        <a v-for="i in visible" :key="i.id" class="articleLink" :href="'#/help/'+encodeURIComponent(i.id)">
          <span class="art"><Glyph :n="icon(i.category)"/></span>
          <div><small>{{i.category}}</small><h3>{{i.title}}</h3><p>{{i.content||i.steps[0][2]}}</p></div>
          <Glyph n="ChevronRight"/>
        </a>
      </Pager>
    </template>
  </article>
</template>
<style scoped>
.reader,.articles{overflow-wrap:anywhere;min-width:0}
.articleLink{display:grid;grid-template-columns:auto minmax(0,1fr) auto;align-items:center;text-align:left;gap:clamp(10px,2vw,20px);padding:19px 0;color:inherit;text-decoration:none}
.articleLink+.articleLink{border-top:1px solid var(--edge)}
.art{display:grid;place-items:center;background:var(--soft);border:1px solid var(--edge);color:var(--accent);border-radius:13px;width:46px;height:46px;font-size:23px}
.articleLink h3,.reader h3{margin:5px 0;font-size:16px;line-height:1.55}
.articleLink:hover h3{color:var(--accent)}
.articleLink small,.byline{font-size:13px;color:var(--sub)}
.articleLink p{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;color:var(--sub);line-height:1.65}
.reader{max-width:900px;margin-inline:auto;padding:clamp(18px,4vw,48px)}
.reader h2{font-size:clamp(21px,3vw,27px);line-height:1.5;margin:6px 0 20px}
.byline,.reader h3{margin-top:24px}
.reader p{font-size:16px;line-height:1.95;margin-block:12px}
.reader footer{display:flex;flex-wrap:wrap;gap:18px;border-top:1px solid var(--edge);padding-top:22px;margin-top:30px}
.guide{display:flex;align-items:center;gap:4px;padding:20px 8px;border-radius:12px;background:var(--soft);margin:0;color:var(--sub)}
.guide span{display:grid;justify-items:center;flex:1;gap:10px;font-size:14px;text-align:center;min-width:0}
.guide span .t-icon{font-size:28px;color:var(--accent)}
</style>
