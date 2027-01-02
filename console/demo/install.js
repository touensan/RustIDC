// 拦住本站接口请求，由 api.js 在浏览器里回答，任何数据都不会发往服务器。
const ROOT = '__DEMO_BASE__'
const ENTRY = { user: ROOT + 'console/#/login', admin: ROOT + 'console/?as=admin#/login' }
// 直接打开运营后台时，先去登录页，站长账号已经填好；登录过就不用再登
const leaving = workspacePage ? !db.signed.admin : asking && db.signed.admin
if (leaving) location.replace(workspacePage ? ENTRY.admin : WORKSPACE)
// 回到后台就当作已经退出代客登录
if (workspacePage) db.imp = db.back = null

const nativeFetch = window.fetch.bind(window)
window.fetch = async (input, init = {}) => {
  const url = new URL(input instanceof Request ? input.url : input, location.href)
  if (url.origin !== location.origin || !url.pathname.startsWith('/api/v1/')) return nativeFetch(input, init)
  if (leaving) return new Promise(() => {})
  const method = (init.method || 'GET').toUpperCase()
  await new Promise(done => setTimeout(done, 60))
  const reply = (status, body) => new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })
  try {
    return reply(200, dispatch(method, url.pathname.slice(8), typeof init.body === 'string' ? JSON.parse(init.body) : undefined))
  } catch (e) {
    if (!e.status) console.error('[demo]', method, url.pathname, e)
    return reply(e.status || 422, { code: e.code || 'DEMO', message: e.status ? e.message : '演示站未开放此功能，安装后可正常使用', details: e.details, requestId: 'demo' })
  }
}
window.addEventListener('pageshow', e => { if (e.persisted) db = restore() || db })

// 项目页带子目录，把站内的根路径链接补上前缀。
const fixLink = e => {
  const link = e.target.closest?.('a[href]')
  if (!link || link.origin !== location.origin || link.pathname.startsWith(ROOT)) return
  link.href = ROOT + link.pathname.slice(1) + link.search + link.hash
}
// pointerdown 让中键、右键新标签打开也走对地址
for (const type of ['pointerdown', 'click']) document.addEventListener(type, fixLink, true)

// 登录和注册页：账号、密码、验证码都先填好，点一下就能进去。改成别的内容也能登录。
const PASS = 'demo123456'
let who = asking ? 'admin' : 'user', filled = new WeakSet()
function put(input, value, again) {
  if (!input || input.disabled || !again && (filled.has(input) || input.value)) return
  filled.add(input)
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, value)
  input.dispatchEvent(new Event('input', { bubbles: true }))
}
function prefill(again) {
  const card = document.querySelector('form.auth-card'), find = name => card?.querySelector(`input[name="${name}"]`)
  for (const input of document.querySelectorAll('.challenge .imageCode input')) put(input, '2357')
  // 弹窗里要求输入当前密码的地方
  for (const input of document.querySelectorAll('input[type="password"][autocomplete="current-password"]')) if (!card?.contains(input)) put(input, PASS)
  if (!card || !find('account')) return
  const signup = !!find('nickname')
  put(find('nickname'), '演示客户')
  put(find('account'), signup ? 'demo@example.com' : who === 'admin' ? 'admin@example.com' : 'demo@example.com', again)
  put(find('password'), PASS, again)
  put(find('confirmation'), PASS)
  const consent = card.querySelector('.auth-consent input[type="checkbox"]')
  if (consent && !consent.checked && !filled.has(consent)) { filled.add(consent); consent.click() }
  if (card.querySelector('.demoEntry')) return
  const note = document.createElement('div')
  note.className = 'demoEntry'
  note.innerHTML = signup ? '<p>资料已填好，点「注册」即可进入。</p>' : '<p>账号已填好，点「登录」即可进入。</p><div role="group" aria-label="演示账号"><button type="button" data-who="user">客户账号</button><button type="button" data-who="admin">站长账号</button></div>'
  const mark = () => note.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.who === who))
  note.onclick = e => { const pick = e.target.dataset?.who; if (pick) { who = pick; mark(); prefill(true) } }
  mark()
  card.querySelector('header')?.after(note)
}

function banner() {
  const bar = document.createElement('aside')
  bar.id = 'demoBar'
  bar.setAttribute('translate', 'no')
  const here = () => workspacePage ? 2 : location.pathname.startsWith(ROOT + 'console') ? 1 : 0
  bar.innerHTML = '<b>演示站</b><span>数据虚构，操作只在本页生效</span><a href="' + ROOT + '">官网</a><a href="' + ENTRY.user + '" data-to="user">用户中心</a><a href="' + ENTRY.admin + '" data-to="admin">运营后台</a><a href="https://github.com/touensan/RustIDC">GitHub</a><button type="button" data-do="reset">重置</button><button type="button" data-do="close" aria-label="收起演示提示">×</button>'
  bar.querySelectorAll('a')[here()].setAttribute('aria-current', 'page')
  bar.onclick = e => {
    const to = e.target.dataset.to, act = e.target.dataset.do
    if (act === 'close') { bar.remove(); document.documentElement.classList.remove('demoBarred') }
    if (act === 'reset') { reset(); location.assign(ROOT) }
    // 已经登录过的身份直接进去，不用再点一次登录
    if (to && db.signed[to]) { e.preventDefault(); location.assign(ROOT + (to === 'admin' ? 'workspace/#/admin' : 'console/#/home')) }
  }
  const css = document.createElement('style')
  // 固定在最上面单独占一行，页头和侧栏整体下移，不压住任何内容
  css.textContent = ':root{--demo:0px}:root.demoBarred{--demo:34px}:root.demoBarred body{padding-top:34px}'
    + '#demoBar{position:fixed;inset:0 0 auto;z-index:900;box-sizing:border-box;height:34px;display:flex;align-items:center;justify-content:center;gap:16px;padding:0 10px;overflow-x:auto;scrollbar-width:none;background:#17211f;color:#e8efed;font:13px/20px system-ui,sans-serif;white-space:nowrap}#demoBar>*{flex:none}#demoBar a{color:#b9cfca;text-decoration:none}#demoBar a:hover,#demoBar a[aria-current]{color:#fff}#demoBar a[aria-current]{font-weight:600}#demoBar span{color:#93a8a3}#demoBar button{min-width:26px;height:26px;padding:0 6px;border:0;border-radius:6px;background:none;color:#b9cfca;font:inherit;cursor:pointer}#demoBar button:hover{background:#ffffff1f}#demoBar [data-do=close]{font-size:16px}'
    + '.demoBarred .top.t-layout__header{top:var(--demo)}.demoBarred .shell .sidebar.t-layout__sider{top:calc(var(--top) + var(--demo))}.demoBarred .shell .overlay{top:calc(var(--top) + var(--demo))}.demoBarred .mast{top:var(--demo)}.demoBarred .impersonationBanner{top:calc(var(--top) + var(--demo))}.demoBarred .languagePanel{top:calc(56px + var(--demo))}.demoBarred .reader nav{top:calc(var(--bar) + var(--gap) + var(--demo))}.demoBarred .veil{top:calc(var(--bar) + var(--demo))}.demoBarred :is(.shell,.workspace){min-height:calc(100vh - var(--demo))}.demoBarred .shopColumns .shopSummary{top:calc(var(--top) + var(--g) + var(--demo))}'
    + '@media(max-width:640px){#demoBar{gap:13px;justify-content:space-between;font-size:12px}#demoBar span{display:none}#demoBar button{padding:0 2px}.demoBarred .bar nav{top:calc(var(--bar) + 8px + var(--demo))}}@media print{#demoBar{display:none}:root.demoBarred body{padding-top:0}}'
    + '.demoEntry{display:grid;gap:10px;margin:0 0 16px;padding:12px;border:1px solid var(--stroke,#dfe6e4);border-radius:10px;font-size:13px;line-height:20px}.demoEntry p{margin:0;color:var(--auth-muted,#5c6b68)}.demoEntry div{display:grid;grid-template-columns:1fr 1fr;gap:8px}.demoEntry button{height:36px;border:1px solid var(--stroke,#dfe6e4);border-radius:8px;background:none;color:inherit;font:inherit;cursor:pointer}.demoEntry button[aria-pressed=true]{border-color:#168a7d;color:#168a7d;font-weight:600}'
  document.head.append(css)
  document.body.prepend(bar)
  document.documentElement.classList.add('demoBarred')
}
document.addEventListener('DOMContentLoaded', () => {
  banner()
  let queued = false
  const later = () => { if (!queued) { queued = true; requestAnimationFrame(() => { queued = false; prefill() }) } }
  new MutationObserver(later).observe(document.body, { childList: true, subtree: true })
  window.addEventListener('hashchange', () => { filled = new WeakSet(); setTimeout(later, 60) })
  later()
})
window.addEventListener('pagehide', save)
