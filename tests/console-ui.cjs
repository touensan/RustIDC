// With Playwright and Chromium available, run node tests/console-ui.cjs after building console/dist.
// DIST, SITE_LOGO, CHROME_BIN and SHOT_DIR override paths. All requests stay in the fixture.
const { chromium } = require('playwright')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const root = fs.realpathSync(process.env.DIST || path.join(__dirname, '../console/dist'))
const logo = process.env.SITE_LOGO || path.join(__dirname, '../console/src/branding/logo.svg')
const origin = 'https://idc.example.invalid'
const now = Date.now(), day = 86400000
const user = { id:'U10001', accountNo:10001, name:'云端工作室', email:'team@example.com',
  emailVerified:true, role:'user', admin:false, origin:'current' }
const categories = ['云服务器', '游戏云', '裸金属服务器', '对象存储']
const offers = categories.map((category, i) => ({
  id:'P'+i, category, family:['rcs','rgs','rbm','ros'][i], name:category+' S2',
  group:'标准型', version:1, active:true, region:'广东深圳', stock:12, options:[],
  periods:[{code:'monthly', label:'1 个月', months:1, price:6900}]
}))
const resources = ['web-gateway','api-server','game-01','db-primary','worker-02'].map((name,i) => {
  const offer = offers[[0,0,1,2,0][i]]
  return { id:'I'+(30001+i), name, type:offer.family, offerId:offer.id,
    region:['广东深圳','上海','北京','广东深圳','上海'][i], ip:'192.0.2.'+(11+i),
    created:now-20*day, expires:now+[15,42,6,30,22][i]*day, rate:6900,
    status:i===4?'已关机':'运行中', powerStatus:i===4?'off':'on', active:true,
    lifecycle:'active', capabilities:['renew'], image:'Debian 12', period:'monthly' }
})
const emailHint = 't***m@example.com'
const fixtures = {
  'public/site':{siteName:'RustIDC'}, 'public/agreements':[], 'public/offers':{offers},
  'auth/state':{user, qq:{enabled:false}}, messages:{items:[], unread:0},
  console:{account:user.id, accountNo:user.accountNo, user:user.name, username:'cloudteam',
    avatar:{kind:'custom',url:'/api/v1/avatars/team?v=1',hasCustom:true},
    email:user.email, emailVerified:true, role:'普通用户', balance:32800, frozen:0,
    points:128, offers, resources, orders:[], cart:[], notices:[], serverTime:now},
  'me/sessions':{sessions:[{sessionId:'S1', current:true, ip:'192.0.2.10',
    userAgent:'Chrome · Linux', created:now-day, lastSeen:now}]},
  developer:{emailHint, suffix:'d28c41', recoverable:true, created:now-14*day,
    lastUsed:now-3600000, power:true, spend:false},
  identity:{enabled:true, status:'none', provider:'alipay', providers:[
    {id:'alipay', name:'支付宝认证', description:'使用支付宝完成核验', consent:'同意身份核验声明'}]},
  'identity/enterprise':{status:'none'}
}

async function run(browser) {
  const page = await browser.newPage({viewport:{width:1280,height:800}, serviceWorkers:'block',
    locale:'zh-CN', timezoneId:'Asia/Shanghai', reducedMotion:'reduce'})
  page.setDefaultTimeout(6000)
  const errors = [], writes = []
  page.on('pageerror', e => errors.push(e.message))
  page.on('console', m => { if (m.type()==='error') errors.push(m.text()) })
  await page.context().route('**/*', route => {
    const req = route.request(), {origin:host, pathname} = new URL(req.url())
    const reject = () => { errors.push(req.method()+' '+pathname); return route.abort() }
    if (host!==origin) return reject()
    if (pathname.startsWith('/api/v1/')) {
      const key = pathname.slice(8)
      if (key==='avatars/team') return route.fulfill({contentType:'image/svg+xml',
        body:'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="#087f75"/><text x="32" y="42" fill="white" font-family="sans-serif" font-size="28" font-weight="bold" text-anchor="middle">CT</text></svg>'})
      if (req.method()==='POST' && key==='developer') {
        writes.push(req.postDataJSON())
        return route.fulfill({json:{retryAfter:60}})
      }
      if (req.method()!=='GET') return reject()
      if (key.startsWith('public/i18n/')) return route.fulfill({json:{}})
      return Object.hasOwn(fixtures,key) ? route.fulfill({json:fixtures[key]}) : reject()
    }
    if (pathname==='/site-logo') return route.fulfill({path:logo})
    const file = path.join(root, pathname, pathname.endsWith('/')?'index.html':'')
    if (!fs.existsSync(file) || !fs.realpathSync(file).startsWith(root+path.sep)) return reject()
    if (file.endsWith('.html')) return route.fulfill({contentType:'text/html; charset=utf-8',
      body:fs.readFileSync(file,'utf8').replaceAll('__SITE_NAME__','RustIDC').replaceAll('__SITE_LOGO__','/site-logo')})
    return route.fulfill({path:file})
  })
  const button = name => page.getByRole('button',{name,exact:true})
  const go = route => page.goto(origin+'/console/#/'+route)
  async function check(name) {
    await page.mouse.move(0,0)
    await page.evaluate(async () => {
      await document.fonts.ready
      await Promise.all([...document.images].filter(img=>img.loading!=='lazy').map(img=>img.decode()))
    })
    assert(await page.evaluate(() => [document.body,document.documentElement].every(el=>el.scrollWidth<=innerWidth+1)),name+' overflow')
    assert.deepEqual(errors,[])
    if (process.env.SHOT_DIR) await page.screenshot({
      clip:name==='identity'?{x:0,y:0,width:1280,height:352}:name==='guides'?{x:0,y:0,width:1280,height:878}:undefined,
      path:path.join(process.env.SHOT_DIR,'v020-'+name+'.png'), animations:'disabled'})
    console.log('OK',name)
  }
  try {
    await go('all')
    const rows = page.locator('.resources tbody tr')
    await rows.last().waitFor()
    assert.equal(await rows.count(),resources.length)
    const owned = page.locator('.sidebar [data-group=owned]')
    assert.deepEqual((await owned.locator('[aria-label^="管理"]').allTextContents()).map(s=>s.trim()),categories)
    await check('resources')
    await owned.locator('[aria-label="管理游戏云"]').click()
    await rows.filter({hasText:'game-01'}).waitFor()
    assert.equal(await rows.count(),1)
    await owned.locator('[aria-label="管理对象存储"]').click()
    await page.locator('.emptyInventory').getByText('暂无对象存储').waitFor()

    await go('developer')
    await button('查看密钥').click()
    await page.getByText(emailHint,{exact:true}).waitFor()
    assert(await button('验证并查看').isDisabled())
    assert.equal(await page.locator('.keyForm code').count(),0)
    await check('api')
    await button('发送验证码').click()
    await page.getByText(/秒后重发/).waitFor()
    assert.deepEqual(writes,[{action:'sendCode'}])
    await page.keyboard.press('Escape')

    await go('account/identity')
    await page.getByText('选择认证类型').waitFor()
    assert(await button('企业认证').isEnabled())
    await check('identity')
    await button('个人认证').click()
    await page.locator('.identityFlow input[maxlength="18"]').waitFor()

    await page.setViewportSize({width:1280,height:940})
    await go('account/settings')
    await page.locator('.security .device').waitFor()
    await check('account')
    await button('修改密码').click()
    await page.locator('#passwordPanel input').first().waitFor()

    await page.goto(origin+'/docs/')
    await page.fill('#query','到期时间 续费订单')
    await page.locator('.topic a[href="/docs/renew/"]').click()
    const figures = page.locator('.walkthrough img')
    await figures.first().waitFor()
    assert(await figures.count()>=2)
    assert(await figures.evaluateAll(images=>images.every(img=>img.naturalWidth>0 && img.alt && img.closest('a').href===img.src)))
    await check('guides')
    assert.deepEqual(errors,[])
  } finally {
    if (errors.length) console.error(errors)
    await page.close()
  }
}
;(async () => {
  const browser = await chromium.launch({executablePath:process.env.CHROME_BIN})
  try { await run(browser) } finally { await browser.close() }
})().catch(err=>{console.error(err); process.exitCode=1})
