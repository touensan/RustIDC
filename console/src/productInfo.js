import { byEntry, chargeName, soldOut, unique } from './selection'
import { money } from './model'

// A series can cover several hosts. Never turn its marketing code into a guaranteed SKU.
const series = {
  G6v1:'Intel Xeon Gold 第一代',G6v2:'Intel Xeon Gold 第二代',
  EPYCv2:'AMD EPYC 7K62 / 7702 系列',EPYCv3:'AMD EPYC 7A23 系列',
  P8v2:'Intel Xeon Platinum 8272CL / 8171M 系列',P8v4:'Intel Xeon Platinum 第四代',E5v4:'Intel Xeon E5 v4'
}
export function processor(o) {
  if(o.cpuLabel)return o.cpuLabel
  const m=o.machine
  if(m==='P8v4' && /[（(]8470[）)]/.test(o.name))return 'Intel Xeon Platinum 8470'
  if (series[m] && ['rcs','rgs','rbm'].includes(o.family)) return series[m]
  if (!['rbm','rgs'].includes(o.family) || m==='rhs') return ''
  const code=(o.family==='rbm' && m!=='1270v5' ? o.hardware?.model : m)?.toUpperCase()
  if(!code) return ''
  if(/^MACMINI-M4-/.test(code))return 'Apple M4'
  if(/^EPYC7/.test(code))return 'AMD EPYC '+code.slice(4)
  if(/^[GP]\d{4}(CL)?$/.test(code))return 'Intel Xeon '+(code[0]==='G'?'Gold ':'Platinum ')+code.slice(1)
  if(/^\d{4}L?V\d$/.test(code))return 'Intel Xeon '+(code[0]==='1'?'E3-':'E5-')+code.replace('V',' v')
  if(/^1[34]900(KS?|HX)$/.test(code)) return 'Intel Core i9-'+code
  if(code==='14700HX')return 'Intel Core i7-14700HX'
  if(code==='8745HS')return 'AMD Ryzen 7 8745HS'
  if(/^(5900|7950|9950)X$/.test(code))return 'AMD Ryzen 9 '+code
  if(code==='3495X')return 'Intel Xeon w9-3495X'
  return ''
}
export function machineLabel(o) {
  if(!o)return ''
  const cpu=processor(o)||(!['default','generic','game','rhs'].includes(o.machine)&&o.machine)
  return unique([cpu,o.hardware?.gpu]).join(' · ')
}
export const billing = (o,k=o.charge) => o.family==='ros'?'存储套餐': k==='package'&&!['rcs','rbm'].includes(o.family)?'套餐计费':chargeName(k)
// Normalize presentation only. Option identifiers, units and order payloads
// remain exactly as supplied by the catalog adapter.
export function specParts(spec){
  return (spec||'').split(/\s*·\s*/).filter(Boolean).map(part=>part
    .replace(/^CPU\s*([.\d]+)\s*核$/i,'$1 核')
    .replace(/^内存\s*([.\d]+)\s*GB$/i,'$1 GB 内存')
    .replace(/^系统盘\s*([.\d]+)\s*GB$/i,'$1 GB 系统盘')
    .replace(/^带宽\s*([.\d]+)\s*Mbps$/i,'$1 Mbps'))
}
// Dedicated x86 servers are sold by thread count.
export const coreUnit=o=>/\d 线程/.test(o?.spec)?'线程':'核'
export function computeSize(o){
  const h=o.hardware
  if(h?.cores>0 && h.memoryGB>0)return [Number(h.cores),Number(h.memoryGB)]
  const match=o.spec?.match(/([.\d]+)\s*(?:核|线程)\s*·\s*(?:内存\s*)?([.\d]+)\s*GB/i)
  return match?match.slice(1).map(Number):[]
}
export function selectedOptions(config,options){
  return (config?.options||[]).flatMap(opt=>{
    const raw=options?.[opt.key]
    if(raw==null || raw==='')return []
    const value=opt.values?.find(v=>String(v.id)===String(raw))?.label
      ?? (opt.kind==='range'?[raw,opt.unit].filter(Boolean).join(' '):'')
    return value?[[opt.label,value]]:[]
  })
}
const area=o=>/^香港/.test(o.group)?o.group:o.region
export function title(o) {
  const [cpu,ram]=computeSize(o)
  if(o.family==='rgs' && +o.hardware?.cores>0 && +o.hardware?.memoryGB>0)
    return [area(o),o.spec.split(' · ')[0],o.hardware.cores+' 核 '+o.hardware.memoryGB+' GB 起'].join(' · ')
  const spec=cpu>0&&ram>0?cpu+' '+coreUnit(o)+' '+ram+' GB':o.family==='ros'?o.spec.split(' · ').slice(0,2).join(' · '):o.name
  return unique([area(o)!=='全球'&&area(o),spec]).join(' · ')
}
// These are published reference prices, never inputs to the quote request.
export const ipPrice = ip => !ip || !Number.isFinite(ip.fen) ? '按配置计费' :
  ip.id==='nat' ? '免费' : '¥'+money(ip.fen)+' / 月'
export const perGB = pack => {
  const n=pack.fen/100/pack.gb
  const exact=pack.fen%pack.gb===0
  return (exact?'':'约 ')+'¥'+(exact?n.toFixed(2):n.toFixed(4).replace(/0+$/,''))+'/GB'
}
export const diskRule='选购时可来回调整。系统盘开通后只能扩容，不能缩小。独立数据盘可以删除，删除前请备份数据。'
export const packRule='上行和下行共用额度，每月补充，剩余叠加到下月。用完后限速，可随时加购，按整包收费。'
export function details(o) {
  const h=o.hardware||{},cpu=processor(o)
  const spec=specParts(o.spec).filter(t=>!(
    (/流量$/.test(t)&&h.traffic>0)||(/Mbps$/.test(t)&&h.out>0)||t===h.cluster||
    (/硬盘$/.test(t)&&h.diskRates?.length)||(/^0 GB/.test(t))||
    (computeSize(o).length&&(/(核|线程)$/.test(t)||/GB 内存$/.test(t)))||
    (o.family==='ros'&&/存储$/.test(t))
  )).join(' · ')
  const route=unique([o.group!==o.region && o.group!==o.region+' · '+o.line && o.group,
    o.line!=='默认线路'&&o.line]).filter(x=>!title(o).includes(x)).join(' · ')
  return [
    ['线路',route], [series[o.machine]?'处理器系列':'处理器型号',cpu],
    ['机型',!cpu && o.machine && !['default','generic','game'].includes(o.machine)&&o.machine],
    ['规格',spec!==o.name && spec],
    ['带宽',h.out>0 && o.family!=='ros' && (h.in>0?'入站 '+h.in+' / 出站 ':'出站 ')+h.out+' Mbps'],
    ['流量',h.traffic>0?h.traffic+' GB / 月':o.charge==='package'&&['rcs','rbm'].includes(o.family)&&'不限流量'],
    ['存储集群',h.cluster],['套餐说明',o.description!==o.spec&&o.description],
  ].filter(([,v])=>v)
}
export function collections(rows) {
  const groups=new Map()
  for (const o of rows) {
    const k=JSON.stringify([o.category,o.region,o.group,o.line])
    if(!groups.has(k))groups.set(k,[])
    groups.get(k).push(o)
  }
  return [...groups.values()].map(list=>{
    const active=list.filter(o=>!soldOut(o)).sort(byEntry)
    const o=active[0]||list[0], location=area(o)
    const span=(i,unit)=>{
      const v=(active.length?active:list).map(x=>computeSize(x)[i]).filter(n=>n>0)
      return v.length?unique([String(Math.min(...v)),String(Math.max(...v))]).join('–')+' '+unit:''
    }
    const range=[span(0,coreUnit(o)),span(1,'GB')].filter(Boolean).join(' / ')
    const line=unique([o.group!==location && o.group!==location+' · '+o.line && o.group,o.line!=='默认线路'&&o.line]).join(' · ')
    const prefix=location && location!=='全球'?location:o.category
    const name=unique([prefix,range||o.category]).join(' · ')
    const variants=unique(list.map(x=>processor(x)||x.name))
    return {...o,heading:name,sub:unique([range&&o.category,line]).join(' · '),
      count:list.length,models:variants.slice(0,2).join('、')+(variants.length>2?' 等':''),
      min:active.length&&!o.metered&&o.periods[0].price>0?o.periods[0]:null}
  })
}
export const dataDiskRule='每台最多添加 3 块数据盘，按容量和购买月数计费。开通后可通过工单加购、扩容或删除，不能缩小。删除前请备份。'
