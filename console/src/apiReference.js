import { endpoints, curlExample } from './openApi.js'

const labels={
  wallet:'查询余额',offers:'商品目录',orders:'订单列表',instances:'实例列表',
  'instances/{id}':'实例详情',exchange:'公开挂牌与交易（不含定向 Push）','instances/{id}/actions':'控制电源',
  'exchange/{id}/buy':'购买实例','instances/{id}/stock-renew':'实例续费',
}
const params={
  'instances/{id}/actions':[['action','string','sync 同步状态，start 开机，stop 关机，reboot 重启']],
  'exchange/{id}/buy':[['ask','integer','当前挂牌价，单位为分'],['confirmed','boolean','确认购买时传 true']],
  'instances/{id}/stock-renew':[['before','integer','当前到期时间 expires，Unix 毫秒'],['rate','integer','实例的 stockRate，单位为分'],['confirmed','boolean','确认续费时传 true']],
}
// Excerpts only. Synthetic IDs are deliberately distinct for orders, listings and instances.
const results={
  wallet:[{balance:1200,frozen:0},'balance 为可用余额，1200 分即 12 元。对照「我的钱包」，冻结金额单独列出。'],
  offers:[[{id:'P101',name:'示例云主机',periods:[{code:'monthly',price:1600}]}],'遍历数组，在 periods 中按 code 匹配周期。找不到 monthly 时不要把其他周期的价格当作月价。'],
  orders:[[{id:'B101',status:'已支付',amount:1600,resourceIds:['I101']}],'按订单 id 匹配记录。新购订单已付款但 resourceIds 为空时，先查交付进度，勿重复下单。'],
  instances:[[{id:'I101',ip:'192.0.2.10',expires:1800000000000,capabilities:['sync','renew']}],'从数组复制目标实例 id。空数组表示没有返回实例，先核实密钥所属账户。'],
  'instances/{id}':[{id:'I101',expires:1800000000000,stockRate:1000,capabilities:['sync','renew']} ,'先看 capabilities。仅支持自有租期续费的实例才使用 stockRate，禁止用商品月价代替。'],
  exchange:[[{id:'E101',state:'listed',ask:800,mine:false}],'购买前筛选 state 为 listed 且 mine 为 false 的挂牌，再核对剩余期限和 ask。'],
  'instances/{id}/actions':[{id:'A101'},'保存操作编号。受理后再读实例详情核对 powerStatus。若状态未更新，先查操作记录，不要连续重启。'],
  'exchange/{id}/buy':[{id:'E101',state:'sold',orderId:'B102'},'用 orderId 查询订单列表，核对实例归属。报价变化时重新读取挂牌，取得购买确认后再发起新操作。'],
  'instances/{id}/stock-renew':[{id:'B103',expires:1802592000000},'返回的 id 是订单号。再次查询实例详情，确认到期时间增加 2,592,000,000 毫秒（30 天）。'],
}
const statusCodes=[
  [401,'检查 Bearer 前缀及密钥是否已轮换或撤销。'],
  [402,'核对可用余额，充值后先确认原交易状态。'],
  [403,'核对密钥权限、账户限制和写入请求头。'],
  [404,'核对路径、编号类型和资源归属。'],
  [409,'重新查询价格、到期时间或待处理订单。'],
  [422,'按参数表检查类型、必填字段和单位。'],
  [429,'暂停请求，下一分钟降低频率再试。'],
]
const badge=verb=>`<b class="verb ${verb.toLowerCase()}">${verb}</b>`
const copy=`<button type="button" class="apiCopy" aria-label="复制"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" aria-hidden="true"><rect x="8" y="8" width="13" height="13" rx="2"/><path d="M5 16H3V3h13v2"/></svg><span aria-live="polite">复制</span></button>`
const esc=value=>value.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;')
const sample=(title,value)=>`<div class="apiSample"><div><b>${title}</b>${copy}</div><pre><code translate="no">${esc(value)}</code></pre></div>`
const slug=path=>'api-'+path.replaceAll('/','-').replaceAll(/[{}]/g,'')
const row=([verb,path,scope])=>`<a href="#${slug(path)}" data-op="${slug(path)}">${badge(verb)}<span>${labels[path]}</span><span class="access">${scope}</span><svg width="15" height="15" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><path d="m8 5 5 5-5 5"/></svg></a>`
function operation(item,root){
  const [verb,path,scope,description]=item
  const [response,check]=results[path]
  const post=verb==='POST'
  const fields=params[path]||[]
  return `<section class="apiOperation" id="${slug(path)}">
    <div class="apiHead"><h3>${labels[path]}</h3><span>${scope}权限</span></div>
    <div class="apiBody">
      <div class="apiPath">${badge(verb)}<code translate="no">/${path}</code></div>
      <p>${esc(description)}</p>
      ${path.includes('{id}')?`<p>路径中的 <code>{id}</code> 替换为${path.startsWith('exchange')?'GET /exchange 返回的挂牌':'GET /instances 返回的实例'}编号，不保留花括号。</p>`:''}
      ${fields.length?`<h4>请求参数</h4><dl>${fields.map(([name,type,desc])=>`<div><dt><code>${name}</code> <small>${type}</small></dt><dd>${desc}</dd></div>`).join('')}</dl>`:''}
      ${post?`<p class="apiNote">${scope==='消费'?'此操作会实际扣款。':''}示例中的价格、编号和时间仅供说明。发送 JSON 并保留 X-RustIDC: 1。为每笔新操作生成唯一编号并写入环境变量 REQUEST_ID，限 8–96 位字母、数字、短横线或下划线。超时先查询结果，重试沿用原编号和参数。</p>`:''}
      ${sample('请求示例 · cURL',curlExample(root,item))}
      ${sample('返回示例 · JSON 节选',JSON.stringify(response,null,2))}
      <p class="apiCheck">${esc(check)}</p>
    </div>
  </section>`
}
// Only constants and the escaped service origin enter this markup. No account data or tokens.
export function apiReference(origin){
  const root=origin+'/api/v1/open'
  return `<div class="apiRef">
    <section class="apiIntro">
      <div class="apiAddress"><strong>服务地址</strong><code translate="no">${esc(root)}</code>${copy}</div>
      <p>先将访问密钥保存在服务端环境变量 <code>IDC_TOKEN</code>，请求头使用 <code>Authorization: Bearer $IDC_TOKEN</code>。复制下方「查询余额」的 cURL 在服务端运行，返回 balance 和 frozen 后再接入其他接口。不要把密钥写入浏览器、公开仓库或日志。</p>
      <div class="apiMeta"><span>每账户每分钟 60 次</span><span>金额单位为分</span><span>时间为 Unix 毫秒</span><span>JSON</span></div>
    </section>
    <div class="apiGrid">
      <nav class="apiList" aria-label="接口目录">
        <div class="apiHead"><h3>接口目录</h3><span>${endpoints.length} 个接口</span></div>
        <div class="apiOps">${endpoints.map(row).join('')}</div>
      </nav>
      <div class="apiExamples">${endpoints.map(op=>operation(op,root)).join('')}</div>
    </div>
    <section class="apiRules"><h3>密钥与权限</h3>
      <p>在<a href="/console/#/developer">API 管理</a>核对权限和「上次调用」时间。若怀疑密钥泄露，请立即撤销或轮换，更新所有服务端配置后再查询余额。</p>
      <p>新密钥默认只读。电源权限允许同步状态、开关机和重启，消费权限允许购买和续费。请勿将密钥放进前端代码、公开仓库或工单。</p>
      <h3>错误码</h3><p>请求失败时，使用响应中的 <code>code</code>、<code>message</code> 和 <code>requestId</code> 定位问题。超时先查<a href="/console/#/finance">我的订单</a>和<a href="/console/#/all">全部资源</a>，不要换编号重复扣款。仍未解决时，向<a href="/console/#/tickets/new">工单中心</a>提供请求时间和 requestId，隐去认证头。</p>
      <div class="apiCodes">${statusCodes.map(([n,s])=>`<span><b>${n}</b>${s}</span>`).join('')}</div>
    </section>
  </div>`
}
