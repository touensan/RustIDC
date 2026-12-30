import {siteName} from '../brand.js'
import { shallowRef } from 'vue'
import { fromPath, languages } from './languages'
import { catalogText, isProductTerm, startCatalog } from './catalog'

// URL imports produce content-hashed files. Chinese never loads a foreign pack.
const packs=import.meta.glob(['./native/*.json','./plugins/*.json'],{eager:true,query:'?url&no-inline',import:'default'})
export const locale=shallowRef(languages[0])
const version=shallowRef(0)
let native={}, change=0
const han=/[㐀-䶿一-鿿]/
const fragment=/[㐀-䶿一-鿿]{1,120}/g
const attrs=['title','aria-label','aria-description','placeholder','alt','data-label']
const skip='script,style,pre,code,[translate="no"],[contenteditable="true"],.t-avatar'
const sources=new WeakMap()
const cache=new Map()

async function load(kind,key) {
  const url=packs['./'+kind+'/'+key+'.json']
  if(!url) throw Error('Missing language pack')
  if(!cache.has(url)) {
    const res=await fetch(url,{signal:AbortSignal.timeout(10000)})
    if(!res.ok) throw Error('Language pack unavailable')
    const data=await res.json()
    if(!data || typeof data!=='object' || Array.isArray(data)) throw Error('Invalid language pack')
    if(kind==='native') {
      const brand = text => text.replaceAll('__SITE_NAME__',()=>siteName)
      cache.set(url,Object.fromEntries(Object.entries(data).map(([k,v])=>[brand(k),brand(v)])))
    } else cache.set(url,data)
  }
  return cache.get(url)
}

function word(key,plugin) {
  if(plugin || isProductTerm(key)) return catalogText(key)
  return native[key] ?? catalogText(key)
}

function translated(source,plugin=false) {
  const key=locale.value.key
  if(key==='zh'||!han.test(source)) return source
  const text=source.trim()
  if(!plugin && key==='en') {
    const stock=text.match(/^(有货|仅剩)\s*(\d+)\s*(台|份)$/)
    if(stock) return source.replace(text,stock[1]==='有货'?stock[2]+' in stock':'Only '+stock[2]+' left')
    if(/^1\s*(种规格|项)$/.test(text)) return source.replace(text,'1 plan')
  }
  if(!plugin && native['核']==='vCPU' && /^CPU\s+\d+\s*核$/.test(text))
    return source.replace(text,text.match(/\d+/)[0]+' vCPU')
  const exact=word(text,plugin)
  if(exact!=null) return source.replace(text,()=>exact)
  const space=!['hk','jp'].includes(key)
  const result=text.replace(fragment,(token,index)=>{
    let value=word(token,plugin)
    // Vue frequently joins a system prefix with an upstream category.
    if(value==null && !plugin) {
      for(let i=token.length-1;i>0;i--){
        const a=word(token.slice(0,i),false), b=word(token.slice(i),false)
        if(a!=null && b!=null){value=a+(space?' ':'')+b;break}
      }
    }
    if(value==null) return token
    const before=text[index-1],after=text[index+token.length]
    if(space && value && before && /[a-zA-Z0-9]/.test(before)) value=' '+value
    if(space && value && after && /[a-zA-Z0-9]/.test(after)) value+=' '
    return value
  })
  const output=space?result.replace(/[，、]/g,', ').replace(/。/g,'. ').replace(/：/g,': ').replace(/（/g,' (').replace(/）/g,')').trim():result
  return source.replace(text,()=>output)
}
export function localOptions(options) {
  if(locale.value.key==='zh' || !Array.isArray(options)) return options
  void version.value
  return options.map(row => typeof row?.label==='string' ? {...row,label:translated(row.label)} : row)
}
export function localizedMatch(source,query) {
  const q=query.toLowerCase().trim()
  if(!q||source.toLowerCase().includes(q)) return true
  // Track asynchronous additions in Vue computed search results.
  void version.value
  return translated(source).toLowerCase().includes(q)
}
function render(node,attr,plugin) {
  const current=attr?node.getAttribute(attr):node.data
  const record=sources.get(node)
  const previous=record?.[attr]
  if(current==null || (!previous && !han.test(current))) return
  const original=previous?.output===current?previous.original:current
  const output=translated(original,plugin)
  if(!record) sources.set(node,{[attr]:{original,output}})
  else record[attr]={original,output}
  if(output===current) return
  if(attr) node.setAttribute(attr,output)
  else node.data=output
}
// Restrict updates to existing text and accessibility labels. This also covers
// async tables, dialogs and teleported TDesign menus without remounting Vue.
function visit(node,plugin=false) {
  if(node.nodeType===3) return render(node,'',plugin)
  if(node.nodeType!==1||node.matches(skip)) return
  plugin=plugin||node.hasAttribute('data-product-label')
  for(const name of attrs) if(node.hasAttribute(name)) render(node,name,plugin)
  if(node.tagName==='TEXTAREA')return
  for(const child of node.childNodes) visit(child,plugin)
}
const observer=new MutationObserver(records=>{
  for(const {type,target,addedNodes,attributeName} of records) {
    const parent=target.nodeType===3?target.parentElement:target
    if(!parent?.isConnected || parent.closest(skip) || (type!=='attributes'&&parent.closest('textarea'))) continue
    const plugin=!!parent.closest('[data-product-label]')
    if(type==='childList') for(const child of addedNodes) visit(child,plugin)
    else render(target,attributeName||'',plugin)
  }
})
function repaint() {
  version.value++
  observer.disconnect()
  visit(document.body)
  if(document.querySelector('title')) visit(document.querySelector('title'))
  if(locale.value.key!=='zh') observer.observe(document.documentElement,{
    childList:true,subtree:true,characterData:true,attributes:true,attributeFilter:attrs,
  })
}
export async function selectLanguage(next,navigate=true) {
  const serial=++change
  let labels={},seed={}
  if(next.key!=='zh') {
    // Missing plugin files can be recovered independently through the API.
    ;[labels,seed]=await Promise.all([load('native',next.key),load('plugins',next.key).catch(()=>({}))])
  }
  if(serial!==change) return
  if(navigate) history.replaceState(history.state,'',next.path+location.search+location.hash)
  native=labels
  locale.value=next
  document.documentElement.lang=next.tag
  startCatalog(next.key,seed,repaint)
  repaint()
}
export async function initializeLanguage() {
  const sync=async()=>{
    const next=fromPath(location.pathname)
    if(next===locale.value) return
    try { await selectLanguage(next,false) }
    catch {
      if(next.key!=='en') {
        try { await selectLanguage(languages.find(l=>l.key==='en'),false);return } catch {}
      }
      await selectLanguage(languages[0],false)
    }
  }
  window.addEventListener('popstate',sync)
  await sync()
}
