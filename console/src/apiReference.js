import { endpoints, curlExample } from './openApi.js'

const labels={
  wallet:'查询余额',offers:'商品目录',orders:'订单列表',instances:'实例列表',
  'instances/{id}':'实例详情',exchange:'在售与交易','instances/{id}/actions':'控制电源',
  'exchange/{id}/buy':'购买实例','instances/{id}/stock-renew':'实例续费',
}
const params={
  'instances/{id}/actions':[['action','string','sync 同步状态，start 开机，stop 关机，reboot 重启']],
  'exchange/{id}/buy':[['ask','integer','当前挂牌价，单位为分'],['confirmed','boolean','确认购买时传 true']],
  'instances/{id}/stock-renew':[['before','integer','当前到期时间 expires，Unix 毫秒'],['rate','integer','实例的 stockRate，单位为分'],['confirmed','boolean','确认续费时传 true']],
}
const statusCodes=[[401,'密钥无效或已撤销'],[402,'可用余额不足'],[403,'操作未授权'],[404,'未找到记录'],[409,'状态发生变化'],[422,'请求参数无效'],[429,'请求过于频繁']]
const badge=verb=>`<b class="verb ${verb.toLowerCase()}">${verb}</b>`
const copy=`<button type="button" class="apiCopy" aria-label="复制"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" aria-hidden="true"><rect x="8" y="8" width="13" height="13" rx="2"/><path d="M5 16H3V3h13v2"/></svg><span aria-live="polite">复制</span></button>`
const esc=value=>value.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;')
const sample=(title,value)=>`<div class="apiSample"><div><b>${title}</b>${copy}</div><pre><code translate="no">${esc(value)}</code></pre></div>`
const slug=path=>'api-'+path.replaceAll('/','-').replaceAll(/[{}]/g,'')
const row=([verb,path,scope])=>`<a href="#${slug(path)}" data-op="${slug(path)}">${badge(verb)}<span>${labels[path]}</span><span class="access">${scope}</span><svg width="15" height="15" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><path d="m8 5 5 5-5 5"/></svg></a>`
function operation(item,root){
  const [verb,path,scope,description]=item
  const post=verb==='POST'
  const fields=params[path]||[]
  return `<section class="apiOperation" id="${slug(path)}">
    <div class="apiHead"><h3>${labels[path]}</h3><span>${scope}权限</span></div>
    <div class="apiBody">
      <div class="apiPath">${badge(verb)}<code translate="no">/${path}</code></div>
      <p>${esc(description)}</p>
      ${path.includes('{id}')?`<p>路径中的 <code>{id}</code> 填写${path.startsWith('exchange')?'挂牌':'实例'}编号。</p>`:''}
      ${fields.length?`<h4>请求参数</h4><dl>${fields.map(([name,type,desc])=>`<div><dt><code>${name}</code> <small>${type}</small></dt><dd>${desc}</dd></div>`).join('')}</dl>`:''}
      ${post?`<p class="apiNote">${scope==='消费'?'此操作会实际扣款。':''}每笔操作使用唯一的 REQUEST_ID，限 8–96 位字母、数字、短横线或下划线。超时先查询结果，重试沿用原编号和参数。</p>`:''}
      ${sample('请求示例 · cURL',curlExample(root,item))}
      ${path==='wallet'?sample('返回示例 · JSON','{\n  "balance": 1200,\n  "frozen": 0\n}')+'<p>可用余额 12 元，冻结余额 0 元。</p>':''}
    </div>
  </section>`
}
// Only constants and the escaped service origin enter this markup. No account data or tokens.
export function apiReference(origin){
  const root=origin+'/api/v1/open'
  return `<div class="apiRef">
    <section class="apiIntro">
      <div class="apiAddress"><strong>服务地址</strong><code translate="no">${esc(root)}</code>${copy}</div>
      <p>将访问密钥保存在服务端环境变量 <code>IDC_TOKEN</code>，请求头使用 <code>Authorization: Bearer $IDC_TOKEN</code>。</p>
      <div class="apiMeta"><span>每枚密钥每分钟 60 次</span><span>金额单位为分</span><span>时间为 Unix 毫秒</span><span>JSON</span></div>
    </section>
    <div class="apiGrid">
      <nav class="apiList" aria-label="接口目录">
        <div class="apiHead"><h3>接口目录</h3><span>${endpoints.length} 个接口</span></div>
        <div class="apiOps">${endpoints.map(row).join('')}</div>
      </nav>
      <div class="apiExamples">${endpoints.map(op=>operation(op,root)).join('')}</div>
    </div>
    <section class="apiRules"><h3>密钥与权限</h3>
      <p>登录控制台，进入「API 管理 → 访问密钥」签发密钥。每个账户可用一枚密钥，签发时仅展示一次。轮换或撤销后旧密钥立即失效。</p>
      <p>新密钥默认只读。电源权限允许开关机和重启，消费权限允许购买和续费。请勿将密钥放进前端代码、公开仓库或工单。</p>
      <h3>错误码</h3><p>请求失败时，使用响应中的 <code>code</code>、<code>message</code> 和 <code>requestId</code> 定位问题。</p>
      <div class="apiCodes">${statusCodes.map(([n,s])=>`<span><b>${n}</b>${s}</span>`).join('')}</div>
    </section>
  </div>`
}
