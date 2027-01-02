// The general translation catalogue also contains operator-only labels.
// Build a subset from the modules in this client instead of publishing it all.
export function publicDictionaries() {
  const blocked = JSON.parse(process.env.RUSTIDC_PUBLIC_TERMS || '[]')
  if (!Array.isArray(blocked) || !blocked.every(w => typeof w==='string' && w.trim())) throw Error('Invalid RUSTIDC_PUBLIC_TERMS')
  return {
    name:'public-dictionaries',
    apply:'build',
    enforce:'post',
    generateBundle(_, bundle) {
      const used=new Set()
      for(const row of Object.values(bundle)){
        if(row.type!=='chunk')continue
        for(const term of row.code.match(/[㐀-䶿一-鿿]{1,120}/g)||[]) used.add(term)
      }
      for(const row of Object.values(bundle)){
        if(row.type!=='asset'||!row.fileName.endsWith('.json'))continue
        const src=JSON.parse(Buffer.from(row.source).toString())
        const entries=Object.entries(src).filter(([key,value])=>{
          if(typeof value!=='string')return false
          const text=(key+' '+value).toLowerCase()
          return !blocked.some(w=>text.includes(w.toLowerCase())) && (used.has(key)||key.includes('__SITE_NAME__')||row.originalFileNames?.some(name=>name.includes('/plugins/')))
        })
        row.source=JSON.stringify(Object.fromEntries(entries))
      }
    },
  }
}
