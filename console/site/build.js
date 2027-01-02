import { createHash } from 'node:crypto'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { apiReference } from '../src/apiReference.js'
import { endpoints } from '../src/openApi.js'
import { products, guides } from './content.js'
import { cloudSky, landPoints, diagram } from './art.js'
import { loadLogo, renameIds } from './logo.js'

// Without an address the release build keeps a placeholder that the server replaces at run time.
const site = new URL(process.env.RUSTIDC_ORIGIN || 'https://idc.example.invalid')
if (site.protocol !== 'https:' || site.username || site.password || site.href !== site.origin + '/')
  throw Error('RUSTIDC_ORIGIN 必须为 HTTPS 站点根地址')
const origin = site.origin
const art = loadLogo()
// Filing number shown in the footer, for sites hosted in mainland China.
const icp = process.env.RUSTIDC_ICP || ''
const panel='/console/#/'
const help='/docs/'
const apiPath=help+'api/'
const svgPaths = {
  moon:'M20.7 14.5A9 9 0 0 1 9.5 3.3a9 9 0 1 0 11.2 11.2Z',
  sun:'M17 12a5 5 0 1 1-10 0 5 5 0 0 1 10 0ZM12 1.5V4m0 16v2.5M1.5 12H4m16 0h2.5M4.6 4.6l1.8 1.8m11.2 11.2 1.8 1.8M4.6 19.4l1.8-1.8M17.6 6.4l1.8-1.8',
  top:'M12 21V4m-7 7 7-7 7 7',left:'m15 6-6 6 6 6',
  home:'M3 10 12 3l9 7v10H15v-7H9v7H3z',check:'m5 12 4 4L19 6',close:'M5 5l14 14M5 19 19 5',
  info:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM12 11v6m0-10h.01',
  cloud:'M6 19a5 5 0 0 1-.7-10A7 7 0 0 1 19 10.6 4.2 4.2 0 0 1 18 19Z',
  arrow:'M4 12h16m-6-6 6 6-6 6', up:'M6 18 18 6M6 6h12v12', right:'m9 6 6 6-6 6', down:'m6 9 6 6 6-6',
  menu:'M3 6h18M3 12h18M3 18h18', search:'M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0ZM16 16l5 5',
  rocket:'M10 15 8 13c1-5 5-10 13-10 0 8-5 12-10 13zm4-9H8l-5 5 5 1m10-2v6l-5 5-1-5m-6-1-3 6 6-3M17 8a1 1 0 1 1-2 0 1 1 0 1 1 2 0',
  layers:'M2 7 12 2l10 5-10 5L2 7Zm0 5 10 5 10-5M2 17l10 5 10-5',
  globe:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM2 12h20m-10 10C6 16 6 8 12 2c6 6 6 14 0 20Z',
  clock:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM12 6v6l4 2',
  game:'M8 6h8c4 0 5 7 6 11 0 4-4 3-7-1H9c-3 4-7 5-7 1C3 13 4 6 8 6Zm-2 5h4M8 9v4m7-1h.1m2-2h.1',
  wallet:'M20 6H5a2 2 0 0 1 0-4h12v4M3 4v14a2 2 0 0 0 2 2h15V6m1 5h-6v4h6Z',
  swap:'M3 7h17l-4-4m5 14H4l4 4', headset:'M3 13v-2a9 9 0 0 1 18 0v7q0 3-4 3h-5M3 11h4v7H5a2 2 0 0 1-2-2Zm18 0h-4v7h4Z',
  user:'M16 7a4 4 0 1 1-8 0 4 4 0 1 1 8 0ZM4 21a8 7 0 0 1 16 0',
  code:'m7 6-6 6 6 6M17 6l6 6-6 6M14 3l-4 18',
  book:'M12 6Q8 3 2 4v15q6-1 10 2 4-3 10-2V4q-6-1-10 2v15',
  screen:'M3 4h18v13H3zm5 17h8m-4-4v4M7 8l2 2-2 2m5 0h4',
  copy:'M9 9h12v12H9zM5 15H3V3h12v2',
  pin:'M20 10c0 6-8 12-8 12S4 16 4 10a8 8 0 0 1 16 0Zm-5 0a3 3 0 1 1-6 0 3 3 0 1 1 6 0Z',
}
const icon=n=>`<svg class="icon" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${svgPaths[n]}"/></svg>`
const round=n=>icon(n).replace('class="icon"','class="icon roundIcon"')
const productIcons={cloud:'cloud',dedicated:'screen',game:'game',storage:'layers'}
const escape=text=>String(text).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;')
const doc=g=>help+g.key+'/'
const link=(href,title,cls='')=>`<a class="${cls}" href="${href}">${title}</a>`
const inlinePattern=/\[([^\]]+)\]\((\/[\w/#-]*)\)/g
const plain=copy=>copy.replace(inlinePattern,'$1')
const inline=copy=>escape(copy).replace(inlinePattern,(_,label,url)=>link(url,label,'stepLink'))
// The annotated PNGs are captured with synthetic accounts. These captions also feed search.
const illustrations={
  'start-1':'在云服务器的在售配置中找到目标套餐，点「选择配置」。',
  'choose-1':'框内的 4 GB 是内存容量，右侧 60 GB 是硬盘容量。',
  'network-1':'规格末尾的 40 Mbps 表示带宽。',
  'website-1':'在「购买设置」中填写资源名称，例如 web-test。',
  'storage-1':'框内的 20 GB 是存储容量，右侧 20 Mbps 是带宽。',
  'game-server-1':'规格首项「容器」标明了这款游戏云的开服方式。',
  'recharge-1':'选好付款方式，核对到账金额，再点右下角「去支付」。',
  'renew-nav':'展开「我的产品」，进入「全部资源」。',
  'renew-1':'核对实例编号和到期日，点同一行「管理」旁的「续费」。',
  'renew-2':'选好续费时长，核对账单明细后点「提交续费订单」。',
  'market-1':'展开「筛选」，在价格区间下方勾选「仅看可续费」。',
  'support-3':'在「关联实例或订单」中核对资源名称和编号。',
  'account-2':'账户设置中的用户名用于登录，用户昵称用于展示。',
  'api-1':'在访问密钥区域点「开通 API」。',
  'api-2':'已开通后点「查看密钥」，按提示验证绑定邮箱。',
}
const sharedSteps={
  'start-2':['website-1'],'start-4':['renew-nav'],
  'choose-3':['game-server-1'],'choose-4':['storage-1'],
  'support-1':['renew-nav'],'renew-1':['renew-nav','renew-1'],
}
function imageKeys(g,i){
  const step=g.key+'-'+(i+1)
  return sharedSteps[step]??(illustrations[step]?[step]:[])
}
const apiKeywords=endpoints.map(([verb,path,scope,description,body])=>[verb,path,scope,description,body].join(' ')).join(' ')
const indexText=g=>g.sections.map(([title,copy],i)=>[title,plain(copy),...imageKeys(g,i).map(key=>illustrations[key])].join(' ')).join(' ')+(g.key==='api'?' '+apiKeywords+' Bearer IDC_TOKEN Authorization Idempotency-Key REQUEST_ID X-RustIDC cURL 401 402 403 404 409 422 429 requestId':'')
const button=(href,label)=>link(href,label+icon('arrow'),'btn primary')
const tag=(title,desc)=>`<div><h3>${title}</h3><p>${desc}</p></div>`
const guideLink=g=>link(doc(g),icon(g.icon)+`<span>${g.title}</span>`+icon('right'),'guideLink')
const quickLinks=keys=>keys.map(key=>guideLink(guides.find(g=>g.key===key))).join('')
const productPath=p=>'/'+p.key+'/'
const productLinks=products.map(p=>link(productPath(p),p.name)).join('')
const bottomLinks=(h,links)=>`<section><h2>${h}</h2>${links}</section>`
const write=(file,data)=>{mkdirSync(dirname(file),{recursive:true});writeFileSync(file,data)}

export function generateSite(dir,consolePage){
  const paths = new Set()
  function asset(name,ext,content){
    const hash=createHash('sha256').update(content).digest('hex').slice(0,14)
    const file=`/assets/${name}-${hash}.${ext}`
    write(join(dir,file),content)
    return file
  }
  const figures=new Map(Object.keys(illustrations).map(key=>{
    const file='site/guide-images/'+key+'.png'
    const bytes=readFileSync(file)
    if(bytes.toString('hex',0,8)!=='89504e470d0a1a0a'||bytes.toString('ascii',12,16)!=='IHDR')throw Error('Invalid PNG '+file)
    const width=bytes.readUInt32BE(16),height=bytes.readUInt32BE(20)
    const src=asset('guide-'+key,'png',bytes)
    const caption=escape(illustrations[key])+(/^(start|choose|network|website|storage|game-server)-1$|^renew-2$/.test(key)?'价格以实际报价为准。':'')
    return [key,`<figure class="walkthrough">
      <a href="${src}" target="_blank" rel="noopener" aria-label="在新窗口查看原图 · ${caption}">
        <img src="${src}" width="${width}" height="${height}" alt="${caption}" decoding="async">
      </a><figcaption>操作示例 · ${caption}<span>点击图片放大</span></figcaption></figure>`]
  }))
  const stepMarkup=g=>g.sections.map(([title,copy],i)=>`<section class="guideStep" id="s${i+1}">
    <h2><span>${String(i+1).padStart(2,'0')}</span>${escape(title)}</h2>
    <p>${inline(copy)}</p>${imageKeys(g,i).map(key=>figures.get(key)).join('')}</section>`).join('')
  write(join(dir,'console/index.html'),consolePage)
  if(art?.mail){write(join(dir,'brand/mail.gif'),art.mail.gif);write(join(dir,'brand/mail.color'),art.mail.color+'\n')}
  const fonts=['base','sc','tc','jp','kr'].map(name=>readFileSync('src/fonts/'+name+'.css','utf8')).join('\n')
  const css=asset('site','css',fonts+readFileSync('src/brand.css','utf8')+readFileSync('site/site.css','utf8')+(art?'\n'+art.css:''))
  const js=asset('site','js',readFileSync('site/site.js'))
  const entry=asset('entry','js',readFileSync('site/entry.js'))
  const logo='__SITE_LOGO__'
  const homeStyle=asset('home','css',readFileSync('site/home.css'))
  const land=landPoints(JSON.parse(readFileSync('site/ne_110m_land.geojson','utf8')))
  const homeScript=asset('home','js',`const continents=${JSON.stringify(land)}\n`+readFileSync('site/home.js','utf8'))
  const sky=asset('sky','svg',cloudSky())
  const network=asset('network','svg',readFileSync('site/network.svg'))
  const selection=asset('selection','js',readFileSync('site/selection.js'))
  const flags=['cn','hk','us','de','kr','jp'].map(k=>`<img data-flag="${k}" src="${asset('flag-'+k,'svg',readFileSync('src/i18n/flags/'+k+'.svg'))}" width="22" height="16" alt="">`).join('')
  const referenceCss=asset('reference','css',readFileSync('src/apiReference.css'))
  const referenceJs=asset('reference','js',readFileSync('src/apiControls.js','utf8')+"\nbindReference(document.querySelector('.apiRef'),true)\n")
  const brand=link('/',art?art.full:`<img src="${logo}" alt="" width="34" height="34"><span>__SITE_NAME__</span>`,'brand'+(art?' logoArt logoMove':''))
  const footBrand=art?link('/',renameIds(art.full,'foot-'),'brand logoArt'):brand
  function header(path){
    const active=(href,name,symbol,on=path===href)=>link(href,icon(symbol)+name,on?'current':'')
    const isProduct=products.some(p=>path===productPath(p))
    return `<header class="mast"><div class="wrap bar">
      <button id="navBtn" aria-controls="mainNav" aria-expanded="false" aria-label="展开导航">${icon('menu')}${icon('close')}</button>
      ${brand}
      <div class="veil" aria-hidden="true"></div>
      <nav id="mainNav" aria-label="主导航">
        ${active('/','首页','home')}
        <details class="drop"><summary class="${isProduct?'current':''}">${icon('cloud')}云产品${icon('down')}</summary>
          <div class="menu">${products.map(p=>link(productPath(p),`<span>${p.name}<small>${p.tagline}</small></span>`+icon('right'),path===productPath(p)?'chosen':'')).join('')}</div>
        </details>
        ${active('/pricing/','产品定价','wallet')}
        ${active('/#solutions','解决方案','layers')}
        ${active(panel+'exchange','交易市场','swap')}
        ${active(help,'帮助中心','book',path.startsWith(help)&&path!==apiPath)}
        ${active(apiPath,'API 文档','code')}
        ${link('/#about',icon('info')+'关于 __SITE_NAME__','panelLink')}
        ${link(panel+'home',icon('screen')+'控制台','panelLink')}
      </nav>
      <div class="tools">
        <button id="theme" type="button" aria-label="切换到夜间模式">${icon('moon')}${icon('sun')}</button>
        <a data-anon href="${panel}login">登录</a><a class="register" data-anon href="${panel}register">注册</a>
        <details class="identity" hidden>
          <summary><span id="role">我的账户</span>${icon('down')}</summary>
          <div class="menu">
            <a href="${panel}account">我的主页</a>
            <a data-operator hidden></a>
            <button type="button" id="signout">退出登录</button>
          </div>
        </details>
        <a class="btn primary dashboard" href="${panel}home">${icon('screen')}控制台</a>
      </div>
    </div></header>`
  }
  const footer=`<footer>
    <div class="wrap"><div class="card assistance">
      ${round('headset')}<div><h2>需要技术支持？</h2><p>附上实例编号和问题发生时间，方便技术人员定位问题。</p></div>
      <div class="buttons">${link('/docs/support/','工单指南','more')}${button(panel+'tickets','提交工单')}</div>
    </div></div>
    <div class="sheet"><div class="wrap footer">
      <div>${footBrand}<p>云计算与存储服务</p>
        <div class="footNav">${link('/#about','关于 __SITE_NAME__')}${link('/#solutions','解决方案')}${link('/pricing/','产品定价')}</div></div>
      ${bottomLinks('云产品',productLinks)}
      ${bottomLinks('文档与支持',link(help,'帮助中心')+link(apiPath,'API 对接文档')+link('/docs/market/','实例交易指南')+link('/docs/network/','网络与线路'))}
      ${bottomLinks('用户中心',link(panel+'home','控制台')+link(panel+'all','我的产品')+link(panel+'finance','我的订单')+link(panel+'finance/flows','我的钱包'))}
    </div>
    <details class="wrap company">
      <summary>关于 __SITE_NAME__ 与联系方式${icon('down')}</summary>
      <dl>
        <div><dt>服务范围</dt><dd>云服务器、物理机、游戏云和对象存储</dd></div>
        <div><dt>官方网站</dt><dd>${link('/',new URL(origin).hostname)}</dd></div>
        <div><dt>联系我们</dt><dd>${link(panel+'tickets','登录控制台提交工单')} · ${link('/docs/account/','账户帮助')}</dd></div>
      </dl>
    </details>
    <div class="wrap copyright"><span>© __SITE_NAME__</span>${icp?`<a href="https://beian.miit.gov.cn/" target="_blank" rel="noopener">${escape(icp)}</a>`:''}${link('/sitemap.xml','网站地图')}${link('#top','返回顶部'+icon('top'),'toTop')}</div></div>
    </footer>`
  function page(path,title,description,body,type='WebPage',crumbs=[]){
    if(paths.has(path))throw Error('Duplicate public path '+path)
    paths.add(path)
    const url=origin+path
    const schema=[{'@type':type,url,name:title,description,inLanguage:'zh-CN'}]
    if(path==='/'){
      const publisher=origin+'/#organization'
      schema[0].publisher={'@id':publisher}
      schema.push({'@type':'Organization','@id':publisher,name:'__SITE_NAME__',url,logo:origin+logo,description})
    }
    if(type.endsWith('Article')) Object.assign(schema[0],{headline:crumbs.at(-1)[0],author:{'@type':'Organization',name:'__SITE_NAME__',url:origin+'/'}})
    const guide=guides.find(g=>doc(g)===path)
    if(guide) Object.assign(schema[0],{
      isPartOf:{'@type':'CollectionPage',url:origin+help,name:'__SITE_NAME__ 帮助中心'},
      articleSection:guide.group,
      hasPart:guide.sections.map(([name,copy],i)=>({'@type':'WebPageElement',name,text:plain(copy),url:url+'#s'+(i+1)})),
    })
    if(crumbs.length) schema.push({'@type':'BreadcrumbList',itemListElement:[['首页','/'],...crumbs].map(([name,href],i)=>({'@type':'ListItem',position:i+1,name,item:origin+href}))})
    write(join(dir,path,'index.html'),`<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width,initial-scale=1">
  <title>${escape(title)}</title>
  <meta name="description" content="${escape(description)}">
  <link rel="canonical" href="${url}">
  <link rel="icon" href="${logo}">
  <meta property="og:url" content="${url}">
  <meta property="og:title" content="${escape(title)}">
  <meta property="og:description" content="${escape(description)}">
  <meta property="og:image" content="${origin+logo}">
  <meta property="og:type" content="${type.endsWith('Article')?'article':'website'}">
  <meta name="theme-color" content="#ffffff">
  <script src="${entry}"></script>
  <link rel="stylesheet" href="${css}">
  ${path==='/'?`<link rel="stylesheet" href="${homeStyle}"><script defer src="${homeScript}"></script>`:''}
  ${path===apiPath?`<link rel="stylesheet" href="${referenceCss}"><script type="module" src="${referenceJs}"></script>`:''}
  <script type="application/ld+json">${JSON.stringify({'@context':'https://schema.org','@graph':schema}).replaceAll('<','\\u003c')}</script>
  ${['/','/pricing/'].includes(path)?`<script defer src="${selection}"></script>`:''}
  <script defer src="${js}"></script>
</head>
<body id="top">${header(path)}<main>${body}</main>${footer}</body></html>`)
  }
  const families=products.map((p,i)=>`<a class="product ${p.key}" data-family="${p.family}" data-guide="/docs/${p.guide}/" href="${productPath(p)}" aria-current="${i===0}">
    ${round(productIcons[p.key])}<span><strong>${p.name}</strong><span data-price="${p.family}">${p.tagline}</span></span></a>`).join('')
  const choose=(id,label)=>`<details class="filter" id="${id}"><summary aria-label="${label}"><span>${label}</span>${icon('down')}</summary><div></div></details>`
  const symbols=`<template id="symbols">${flags}${icon('pin')}<span>${icon('arrow')}</span></template>`
  page('/pricing/','云产品定价与配置对比 - __SITE_NAME__','比较云服务器、物理机、游戏云和对象存储的在售月价。按地域、CPU 或存储类型筛选配置，查看带宽、硬盘和流量。',
    `<section class="wrap hero">
      <div class="card intro">
        <img class="network" src="${network}" width="680" height="270" alt="">
        <h1>云产品选购</h1>
        <p id="coverage">按地域、配置与月价挑选云服务</p>
      </div>
    </section>
    <div class="wrap shop" id="products">
      <nav class="families" aria-label="选择产品类型">${families}</nav>
      <section id="picks">
        <div class="heading"><h2>热门配置</h2>${link('/docs/choose/',icon('book')+'选购指南'+icon('right'),'more')}</div>
        <div class="filters" hidden>
          ${choose('place','全部地域')}${choose('size','全部规格')}
          <button type="button" class="sort">月付价格<svg aria-hidden="true" viewBox="0 0 16 16" fill="currentColor"><path d="M3 7l5-6 5 6z"/><path d="M3 9l5 6 5-6z"/></svg></button>
        </div>
        <div id="shortlist" aria-live="polite"><p class="notice">${link('/cloud/','查看在售云服务器 →')}</p></div>
        <div class="browse">${link('/cloud/','<span>查看全部云服务器</span>'+icon('right'),'more')}</div>
      </section>
      ${symbols}
      <div class="compareBar" hidden><span></span><button type="button">清空</button><button type="button" class="btn primary">开始对比</button></div>
      <dialog class="comparison" aria-labelledby="compareTitle"><div class="heading"><h2 id="compareTitle">配置对比</h2><button aria-label="关闭对比" type="button">×</button></div><div class="grid"></div></dialog>
    </div>
    <div class="wrap pricingNote">页面显示在售配置的月付参考价，实际价格与库存以选配时为准。${link('/docs/choose/','查看规格说明')}</div>`,
    'CollectionPage',[['产品定价','/pricing/']])

  const useCases={
    cloud:['网站与应用部署','用云服务器运行网站和后端接口。访问量增长时，把图片与安装包移到对象存储，为应用留出更多带宽。','website','查看建站方案'],
    dedicated:['数据库与计算任务','持续编译、数据分析和自建数据库都需要稳定的资源。物理机独享整机，按任务规模选择处理器、内存和硬盘。','choose','比较计算资源'],
    game:['多人游戏开服','先按玩家所在地区挑选线路，再根据在线人数和模组选择内存。为世界存档预留空间，更新前做好备份。','game-server','查看开服指南'],
    storage:['文件分发与备份','把应用附件、图片和安装包按用途存放。分开管理公开文件与私有备份，根据下载次数规划出站流量。','storage','查看存储方案'],
  }
  const scenes=products.map((p,i)=>{
    const [title,copy,guide,label]=useCases[p.key]
    return `<article id="scene-${p.key}" role="tabpanel" aria-labelledby="tab-${p.key}" ${i?'hidden':''}>
      <div class="blueprint" aria-hidden="true">${diagram(p.key)}</div>
      <div class="story">
        <h3>${title}</h3><p>${copy}</p>
        <div class="buttons">${link(productPath(p),'了解'+p.name+icon('arrow'),'btn')}${link(help+guide+'/',label+icon('right'),'more')}</div>
      </div>
    </article>`
  }).join('')
  page('/','__SITE_NAME__ - 云服务器、物理机、游戏云与对象存储服务平台','__SITE_NAME__ 面向个人开发者和企业提供云服务器、独立物理机、游戏云和对象存储。了解建站、应用部署、游戏开服和备份方案，比较不同地域的配置与月付价格。',
    `<div class="wrap bento">
      <section class="welcome card">
        <img class="sky" src="${sky}" alt="" width="800" height="420" fetchpriority="high">
        <div>
          ${link('/docs/market/','<i></i>实例交易市场'+icon('arrow'),'headlineLink')}
          <h1>让应用<em>轻松上线</em></h1>
          <p>__SITE_NAME__ 为开发者和企业提供计算、网络与存储服务。</p>
          <ul class="benefits">${['多地域部署','三线 BGP','开放 API'].map(label=>`<li>${label}</li>`).join('')}</ul>
          <div class="buttons">${button('/pricing/','选购云产品')}${link('#about','了解平台'+icon('down'),'btn')}</div>
        </div>
      </section>
      <nav id="products" class="catalogStrip card" aria-label="云产品分类">
        <h2>云产品</h2>
        ${products.map(p=>link(productPath(p),
          round(productIcons[p.key])+`<span><strong>${p.name}</strong><small data-price="${p.family}">${p.tagline}</small></span>`+icon('right'),'catalogEntry')).join('')}
      </nav>
    </div>
    <section class="featured">
      <div class="wrap">
        <div class="heading"><h2>推荐云服务器</h2>${link('/pricing/','全部配置与价格'+icon('right'),'more')}</div>
        <div id="previewOffers" aria-live="polite">${link('/cloud/','查看云服务器的在售配置')}</div>
        ${symbols}
      </div>
    </section>
    <div class="wrap"><section class="card about" id="about">
      <div class="story">
        <span class="overline">关于 __SITE_NAME__</span>
        <h2>让服务更靠近用户</h2>
        <p>__SITE_NAME__ 提供国内多线机房与海外节点。按用户分布选择地域，在同一个控制台管理实例、续费和账单。</p>
        <p id="coverage">浏览 __SITE_NAME__ 的云服务器地域与线路</p>
        <div id="locations" role="group" aria-label="查看云服务器地域"></div>
        ${link('/cloud/','查看云服务器'+icon('arrow'),'more regionLink')}
      </div>
      <div class="planet">
        <canvas id="globe" width="590" height="410" aria-label="云服务器地域示意，可左右拖动旋转"></canvas>
        <div class="locationBar" hidden>
          <button type="button" aria-label="上一个地域">${icon('left')}</button>
          <div><strong id="regionName"></strong><span id="regionLine"></span></div>
          <button type="button" aria-label="下一个地域">${icon('right')}</button>
        </div>
        <div class="tour" hidden><div class="segments" aria-hidden="true"></div><button type="button" class="playback"></button></div>
      </div>
    </section>
    <section class="card solutions" id="solutions">
        <div class="sectionTitle">
          <div><span class="overline">解决方案</span><h2>为业务选择合适的云产品</h2></div>
        <div class="segmented sceneTabs" role="tablist" aria-label="产品方案">${products.map((p,i)=>
          `<button type="button" id="tab-${p.key}" role="tab" aria-selected="${!i}" tabindex="${i?-1:0}" aria-controls="scene-${p.key}">${p.name}</button>`).join('')}
        </div></div>
        <div id="scenes">${scenes}</div>
    </section>
    <section class="estimate">
      <div class="story card">
        <span class="overline">带宽与流量</span>
        <h2>每月能传多少数据？</h2>
        <p>带宽决定每秒能传多少数据，流量记录实际传输总量。选择带宽，拖动每天的满速传输时长，估算网站分发或备份需要的流量。</p>
        ${link('/docs/network/','了解带宽与计费'+icon('arrow'),'more')}
      </div>
      <div class="calculator card">
        <div class="capacity">
          <div>每月理论流量<output id="traffic" for="duration">810 GB</output></div>
          <div>最高传输速度<output id="speed">3.75 MB/s</output></div>
        </div>
        <div class="segmented rates" role="group" aria-label="带宽">${[10,30,50,100].map(rate=>`<button type="button" aria-pressed="${rate===30}" data-rate="${rate}">${rate} Mbps</button>`).join('')}</div>
        <div class="durationRow"><label for="duration">每天满速传输</label><button type="button" class="playback"></button><output id="hours" for="duration">2 小时</output></div>
        <div class="meter" aria-hidden="true">${'<i></i>'.repeat(48)}</div>
        <input id="duration" type="range" min="0.5" max="24" step="0.5" value="2">
        <div class="scale"><span>0.5 小时</span><span>24 小时</span></div>
        <p>按 30 天、十进制单位估算，实际用量受线路和套餐限制。</p>
      </div>
    </section>
    <section id="articles" class="paths">
      <div class="card reading"><div class="heading"><h2>文章与帮助</h2>${link(help,'全部文档'+icon('right'),'more')}</div>
      <div class="links">${quickLinks(['start','choose','network','recharge','market','support'])}</div></div>
      <div class="devPanel"><span>${icon('code')} 开发者</span><h2>用 API 管理云资源</h2><p>从你的应用查询余额、订单和实例状态，也可以按授权范围接入电源控制、交易与续费。</p>
        <code>GET &nbsp; /api/v1/open/instances</code>${link(apiPath,'查看 API 文档'+icon('arrow'),'more')}</div>
    </section></div>`,'WebSite')
  for(const p of products){
    const path=productPath(p)
    page(path,p.name+' · '+p.keywords+' - __SITE_NAME__',p.description,
      `<section class="productHero ${p.key}"><div class="wrap card">
        <div><div class="crumb">${link('/','首页')}${icon('right')}${link('/#products','云产品')}</div>
        <h1>${p.name}</h1><p>${p.description}</p>
        <div class="buttons">${button('#plans','选购'+p.name)}${link(help+p.guide+'/','阅读选购指南'+icon('right'),'more')}</div></div>
        <div class="productArt" aria-hidden="true">${diagram(p.key)}</div>
      </div></section>
      <section id="plans" class="wrap block" data-family="${p.family}">
        <div class="heading"><h2>在售配置</h2>${link(panel+'catalog','控制台选购'+icon('up'),'more')}</div>
        <p>价格仅供参考，实际报价与库存以选配时为准。</p>
        <div id="regions" aria-label="按地域筛选"></div>
        <div id="offerList" aria-live="polite"><p class="notice">${link(panel+'catalog','进入控制台查看当前配置 →')}</p></div>
        <div id="pages"></div>
        ${symbols}
      </section>
      <section class="wrap block"><h2>如何选择${p.name}</h2><div class="tips">${p.hints.map(([title,desc],i)=>`<div>${icon(['globe','layers','screen'][i])}${tag(title,desc)}</div>`).join('')}</div></section>
      <section class="wrap block"><h2>常见问题</h2><div class="card questions">${p.faq.map(([q,a])=>`<details class="question"><summary>${q}${icon('down')}</summary><p>${a}</p></details>`).join('')}</div></section>`,
      'CollectionPage',[[p.name,path]])
  }
  const groups=[...new Set(guides.map(g=>g.group))]
  const docsGroup=group=>guides.filter(g=>g.group===group)
  page(help,'帮助中心 · 产品使用指南与操作文档 - __SITE_NAME__','__SITE_NAME__ 云服务器和游戏云使用文档，查阅规格选型、实例管理、网络带宽、充值与续费、交易市场、API 接入以及常见问题。',
    `<section class="wrap"><div class="card docsHero"><h1>帮助中心</h1><p>选购、实例管理、账单与接口的操作指南</p>
      <label class="search">${icon('search')}<input id="query" type="search" aria-label="搜索帮助文档" placeholder="搜索产品、问题或操作步骤"></label>
      <div class="hot">常用文档 ${['start','recharge','api'].map(k=>link(help+k+'/',({start:'云服务器选购',recharge:'余额充值',api:'API 对接'})[k])).join('')}</div>
    </div></section>
    <section class="wrap block"><h2>帮助文档</h2><div class="indexGrid">
     ${groups.map(group=>`<section class="topic"><h3>${group}</h3>${docsGroup(group).map(g=>link(doc(g),icon(g.icon)+`<span>${g.title}<small>${g.summary}</small><span hidden>${escape(indexText(g))}</span></span>`+icon('right'),'guideLink')).join('')}</section>`).join('')}
    </div><p id="noResult" class="notice" role="status" hidden>没有找到相关文档，换个关键词或${link(panel+'tickets','提交工单')}。</p></section>`,
    'CollectionPage',[['帮助中心',help]])
  for(const g of guides){
    const path=doc(g)
    if(path===apiPath){
      page(path,g.title+' - __SITE_NAME__ 开发者中心',g.summary+' 查看 Bearer 认证、权限范围、接口参数、请求示例和错误码。',
        `<div class="apiPage"><div class="wrap"><div class="card heading"><div><h1>API 对接文档</h1>
          <p>查询账户与云资源，接入实例控制、交易和续费。</p></div>
          ${link(panel+'developer',icon('code')+'管理访问密钥','btn primary')}</div>
          <article class="keyGuide">${stepMarkup(g)}</article>
          ${apiReference(origin)}</div></div>`,
        'TechArticle',[['帮助中心',help],[g.title,path]])
      continue
    }
    const sections=stepMarkup(g)
    page(path,g.title+' - __SITE_NAME__ 帮助中心',g.summary+' '+plain(g.sections[0][1]).slice(0,84),
      `<div class="wrap crumb">${link('/','首页')}${icon('right')}${link(help,'帮助中心')}${icon('right')}${g.group}</div>
      <div class="wrap reader"><aside><nav aria-label="帮助文档导航">${groups.map(group=>`<h3>${group}</h3>${docsGroup(group).map(a=>link(doc(a),a.title,a===g?'current':'')).join('')}`).join('')}</nav></aside>
      <article><h1>${g.title}</h1><p class="summary">${g.summary}</p>
      ${sections}
      <div class="articleEnd">${button(g.action[1],g.action[0])}${link(help,'所有帮助文档','more')}</div>
      </article>
      <nav class="toc" aria-label="本文目录"><h3>本文目录</h3>${g.sections.map(([t],i)=>link('#s'+(i+1),t)).join('')}</nav></div>`,
      'Article',[['帮助中心',help],[g.title,path]])
  }
  write(join(dir,'sitemap.xml'),`<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${[...paths].map(path=>`  <url><loc>${origin+path}</loc></url>`).join('\n')}
</urlset>\n`)
  write(join(dir,'llms.txt'),[
    '# __SITE_NAME__ 帮助中心','',
    '> 云产品选购、实例管理、交易、账户与开放 API 的公开操作文档。价格、库存和账户权限以控制台为准。','',
    '- [帮助中心]('+origin+help+')','- [网站地图]('+origin+'/sitemap.xml)',
    ...groups.flatMap(group=>['','## '+group,'',...docsGroup(group).map(g=>'- ['+g.title+']('+origin+doc(g)+') '+g.summary)]),
    '','## 开放 API 接口','',
    ...endpoints.map(([verb,path,scope,description])=>'- ['+verb+' /api/v1/open/'+path+']('+origin+apiPath+'#api-'+path.replaceAll('/','-').replaceAll(/[{}]/g,'')+') '+scope+' · '+description),'',
  ].join('\n'))
  write(join(dir,'robots.txt'),`User-agent: *\nAllow: /\nDisallow: /api/\nSitemap: ${origin}/sitemap.xml\n`)
}
