import { byEntry, entryPrice, soldOut, unique } from './selection'
import { machineLabel, computeSize, specParts } from './productInfo'
import { money } from './model'

export function startingPrice(o) {
  if(soldOut(o))return '暂时缺货'
  if(!Number.isFinite(entryPrice(o)))return o.metered?'按量计费':'查看价格'
  const unit={monthly:'月',annually:'年'}[o.periods[0].code]
  return '¥'+money(entryPrice(o))+(unit?' / '+unit:'')+'起'
}
function networkTags(o){
  const rates=o.hardware?.ipRates||[]
  const flags=rates.map(x=>x.id)
  const tags=[]
  if(o.line==='优化三网')tags.push('三网优化')
  if(o.line==='单线' && ['cn-sz1','cn-wz1','cn-nb1'].includes(o.zone))tags.push('电信')
  if(o.line==='极速三网' && o.zone==='jp-tk1')tags.push('三网直连')
  if(o.line==='联通 4837'||o.line==='精品 9929')tags.push('联通')
  if(flags.includes('sz_txip'))tags.push('可选腾讯 BGP')
  if(flags.includes('home_ip'))tags.push('可选住宅 IP')
  if(flags.some(f=>f.includes('ddos')))tags.push('可选高防')
  if(flags.includes('nat'))tags.push('共享 NAT')
  return tags.slice(0,2)
}
export function lineChoice(rows){
  const o=[...rows].sort(byEntry)[0]
  const {group,line,region}=o
  const short=group.startsWith(region+' · ')?group.slice(region.length+3):group
  const label=short===region && line ? line : short
  const manual=unique(rows.flatMap(r=>(r.networkTags||'').split(/[,，]/).map(t=>t.trim()))).filter(Boolean)
  const tags=manual.length?manual:unique([line && line!=='默认线路' && line!==label && (line==='优化三网'?'三网优化':line),...networkTags(o)])
  return {id:group,label,tags,price:startingPrice(o)}
}
function keyFor(o){
  const h=o.hardware||{}
  const [cpu,ram]=computeSize(o)
  if(!(cpu>0 && ram>0)||!machineLabel(o))return o.id
  // Keep different lines, platform types, dedicated hosts and Plus tiers separate.
  return JSON.stringify([o.category,o.family,o.region,o.zone,o.group,o.line,o.charge,h.platform,h.dedicated,cpu,ram,
    o.family==='rcs' && o.name.endsWith('+')])
}
export function availableVariant(rows,original){
  const key=keyFor(original)
  return rows.filter(o=>!soldOut(o) && keyFor(o)===key).sort(byEntry)[0]
}
function variant(o){
  const label=machineLabel(o)
  const description=specParts(o.spec).filter(s=>/硬盘|系统盘|Mbps|流量|显存/.test(s)).join(' · ')
  return {id:o.id,offer:o,label,description,price:startingPrice(o),disabled:soldOut(o)}
}
export function planCards(rows,activeId,preferences){
  const grouped=new Map()
  for(const o of rows){
    const key=keyFor(o)
    if(!grouped.has(key))grouped.set(key,[])
    grouped.get(key).push(o)
  }
  const cards=[...grouped].flatMap(([key,offers])=>{
    offers.sort(byEntry)
    // An ambiguous SKU must stay reachable even when its model name is identical.
    if(unique(offers.map(machineLabel)).length<2)
      return offers.map(item=>({key:item.id,item,variants:[]}))
    const item=offers.find(o=>o.id===activeId&&!soldOut(o)) || offers.find(o=>o.id===preferences[key]&&!soldOut(o)) || offers[0]
    return [{key,item,variants:offers.map(variant)}]
  })
  // Sort on the lowest available variant, never on a manually selected
  // upgrade. Switching CPU must not move this card into another slot.
  const entry=card=>card.variants[0]?.offer||card.item
  return cards.sort((a,b)=>byEntry(entry(a),entry(b)))
}
