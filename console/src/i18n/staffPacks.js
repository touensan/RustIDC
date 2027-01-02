import {siteName} from '../brand.js'
// Authenticated static serving allows scripts. Keep dictionaries in lazy chunks.
const packs=import.meta.glob(['./native/*.json','./plugins/*.json'],{import:'default'})
export async function load(kind,key) {
  const read=packs['./'+kind+'/'+key+'.json']
  if(!read) throw Error('Missing language pack')
  const data=await read()
  if(kind!=='native') return data
  const brand = text => text.replaceAll('__SITE_NAME__',()=>siteName)
  return Object.fromEntries(Object.entries(data).map(([k,v])=>[brand(k),brand(v)]))
}
