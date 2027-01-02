import {siteName} from '../brand.js'
// URL imports produce content-hashed files. Chinese never loads a foreign pack.
const packs=import.meta.glob(['./native/*.json','./plugins/*.json'],{eager:true,query:'?url&no-inline',import:'default'})
const cache=new Map()

export async function load(kind,key) {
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

