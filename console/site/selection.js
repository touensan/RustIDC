// The public catalog sends display specs in product-specific order. Preserve a new
// or custom spec verbatim when it doesn't match one of the known formats.
function describe(o){
  const words=(o.spec||'').split(/\s*·\s*/)
  let metrics=[],filter='',extra=''
  if(['rcs','rbm'].includes(o.family) && /^\d+ 核$/.test(words[0]) && words[1]?.endsWith(' 内存') && words[2]?.endsWith(' 硬盘') && words[3]?.endsWith(' Mbps')){
    const [cpu,mem,disk,bw,...rest]=words
    metrics=[['CPU',cpu],['内存',mem.slice(0,-3)],['硬盘',disk.slice(0,-3)],['带宽',bw]]
    filter=cpu
    extra=rest.join(' · ') || (o.charge==='package'?'不限流量':'')
  }else if(o.family==='rgs' && words.length===4){
    metrics=[['开服方式',words[0]],['计费',words[1].replace(/计费$/,'')],['内存',words[2]],['带宽',words[3]]]
    filter=words[0]
    extra=o.line!=='默认线路'?o.line:''
  }else if(o.family==='ros' && words.length===3 && words[0].endsWith(' 存储')){
    metrics=[['存储容量',words[0].slice(0,-3)],['带宽',words[1]],['存储类型',words[2]]]
    filter=words[2]
  }
  return {o,metrics,filter,extra}
}
// Surface different tiers and locations before showing similar offers.
// Input is ordered by monthly price. No sales or usage figures are inferred.
function picks(rows,count){
  const regions=new Set(),sizes=new Set(),chosen=[]
  for(const entry of rows){
    if(regions.has(region(entry.o))||sizes.has(entry.filter))continue
    chosen.push(entry)
    regions.add(region(entry.o))
    sizes.add(entry.filter)
    if(chosen.length===count)break
  }
  for(const entry of rows){
    if(chosen.length===count)break
    if(!regions.has(region(entry.o))){
      chosen.push(entry)
      regions.add(region(entry.o))
    }
  }
  return chosen.concat(rows.filter(e=>!chosen.includes(e))).slice(0,count)
}

function mountSelection(rows){
  const families=all('.families .product')
  const shop=get('.shop'),list=get('#shortlist'),sort=get('.sort')
  const scope=rows.filter(o=>['rcs','rbm','rgs','ros'].includes(o.family))
  const regions=new Set(scope.map(o=>o.region).filter(Boolean))
  if(shop && scope.length)get('#coverage').textContent=`${regions.size} 个地域  ·  ${scope.length} 款在售配置`
  const filterBox=get('.filters'), place=get('#place'), size=get('#size')
  const compareBar=get('.compareBar'), dialog=get('.comparison'),chosen=new Set()
  const symbols=get('#symbols').content
  let entries=[],location='',tier='',order=0,limit=6

  function flag(o){
    const code=({'中国香港':'hk','韩国':'kr','美国洛杉矶':'us','德国法兰克福':'de'})[o.region] ||
      (/^cn-/.test(o.zone)?'cn':'')
    const img=symbols.querySelector(`[data-flag="${code}"]`)||symbols.querySelector('svg')
    return img.cloneNode(true)
  }
  const preview=get('#previewOffers')
  if(preview){
    const cards=picks(scope.filter(o=>o.family==='rcs').map(describe),3)
    if(!cards.length){
      preview.replaceChildren(node('p','notice','暂无可售云服务器，请稍后再来查看。'))
      return
    }
    preview.replaceChildren(...cards.map(({o,metrics})=>{
      const a=orderLink(o,'选购')
      a.className='spot'
      const head=node('span','spotHead')
      head.append(flag(o),node('strong','',region(o)),node('span','model',o.name))
      const spec=node('span','spotSpec',metrics.length ? metrics.map(([,value])=>value).join(' · ') : o.spec)
      const action=node('span','spotAction')
      action.append(price(monthly(o)),symbols.querySelector('span svg').cloneNode(true))
      a.replaceChildren(head,spec,action)
      a.removeAttribute('aria-label')
      return a
    }))
    return
  }
  function updateComparison(){
    const n=chosen.size
    compareBar.hidden=!n
    shop.classList.toggle('comparing',n>0)
    compareBar.querySelector('span').textContent=`已选 ${n} / 3 款`
    compareBar.querySelector('.primary').disabled=n<2
    for(const input of list.querySelectorAll('input')){
      input.checked=chosen.has(input.value)
      input.disabled=n>=3&&!input.checked
    }
  }
  function compare(){
    const models=entries.filter(e=>chosen.has(e.o.id))
    const grid=dialog.querySelector('.grid')
    grid.replaceChildren()
    const table=node('table')
    const row=(heading,extract)=>{
      const tr=node('tr')
      const th=node('th','',heading)
      th.scope='row'
      tr.append(th)
      for(const entry of models){
        const td=node('td')
        td.append(extract(entry)||'—')
        tr.append(td)
      }
      table.append(tr)
    }
    row('产品',e=>e.o.name)
    row('地域',e=>region(e.o))
    row('月价',e=>price(monthly(e.o)))
    if(models.every(e=>e.metrics.length)){
      for(const [name] of models[0].metrics)row(name,e=>e.metrics.find(([key])=>key===name)?.[1])
    }else row('配置',e=>e.o.spec)
    if(models.some(e=>e.extra))row('附加信息',e=>e.extra)
    if(models.some(e=>e.o.line))row('线路',e=>e.o.line)
    if(models.some(e=>e.o.machine && e.o.machine!=='default'))row('机型',e=>e.o.hardware?.model||e.o.machine)
    row('操作',e=>orderLink(e.o,'选购'))
    grid.append(table)
    dialog.showModal()
  }
  compareBar.querySelector('button').onclick=()=>{chosen.clear();updateComparison()}
  compareBar.querySelector('.primary').onclick=compare
  dialog.querySelector('button').onclick=()=>dialog.close()

  function offerCard({o,metrics,extra}){
    const article=node('article','offer')
    const top=node('div','offerTitle')
    top.append(flag(o),node('h3','',region(o)),node('span','model',o.name))
    const label=node('label','check')
    const box=node('input')
    box.type='checkbox'
    box.value=o.id
    box.addEventListener('change',()=>{
      if(box.checked)chosen.add(o.id)
      else chosen.delete(o.id)
      updateComparison()
    })
    label.append(box,'对比')
    top.append(label)
    article.append(top)
    if(metrics.length){
      const fields=node('dl')
      for(const [name,value] of metrics){
        const metric=node('div')
        metric.append(node('dt','',name),node('dd','',value))
        fields.append(metric)
      }
      article.append(fields)
    }else article.append(node('p','spec',o.spec||o.category))
    const line=[o.line!=='默认线路' && o.line,extra].filter(Boolean)
    const foot=node('div','offerFoot')
    const buy=orderLink(o,'选购')
    buy.append(symbols.querySelector('span svg').cloneNode(true))
    foot.append(price(monthly(o)),node('span','terms',[...new Set(line)].join(' · ')),buy)
    article.append(foot)
    return article
  }
  function options(el,values,current,hint,apply){
    const label=el.querySelector('summary')
    label.querySelector('span').textContent=current||hint
    label.setAttribute('aria-label',current||hint)
    el.classList.toggle('applied',!!current)
    const buttons=['',...new Set(values.filter(Boolean))].map(value=>{
      const option=control(value||hint,()=>{
        el.open=false
        label.focus({preventScroll:true})
        limit=6
        apply(value)
        draw()
      })
      option.setAttribute('aria-pressed',String(value===current))
      return option
    })
    el.querySelector('div').replaceChildren(...buttons)
    el.hidden=buttons.length<2
  }
  function draw(){
    const nearby=entries.filter(e=>!location||region(e.o)===location)
    const sizes=nearby.map(e=>e.filter).sort((a,b)=>a.localeCompare(b,'zh-CN',{numeric:true}))
    if(!sizes.includes(tier))tier=''
    options(place,entries.map(e=>region(e.o)),location,'全部地域',value=>location=value)
    options(size,sizes,tier,'全部规格',value=>tier=value)
    const matches=nearby.filter(e=>!tier||e.filter===tier)
    const show=order===0?picks(matches,limit):order===1?matches.slice(0,limit):matches.slice().reverse().slice(0,limit)
    sort.dataset.order=order
    sort.setAttribute('aria-label',['月付价格，默认排序','月付价格，从低到高','月付价格，从高到低'][order])
    get('#picks h2').textContent=location||tier||order?'在售配置':'热门配置'
    filterBox.hidden=!entries.length
    list.replaceChildren(...show.map(offerCard))
    if(!show.length)list.append(node('p','notice','暂无可售配置，请选择其他产品。'))
    if(matches.length>limit){
      const next=control('加载更多',()=>{limit+=6;draw()})
      next.className='expand'
      list.append(next)
    }
    updateComparison()
  }
  sort.onclick=()=>{order=(order+1)%3;limit=6;draw()}
  function closeMenus(e){
    for(const el of [place,size])if(!el.contains(e.target))el.open=false
  }
  document.addEventListener('click',closeMenus)
  document.addEventListener('focusin',closeMenus)
  filterBox.addEventListener('keydown',e=>{
    if(e.key==='Escape') for(const el of [place,size])if(el.open){
      el.open=false
      el.querySelector('summary').focus()
    }
  })
  function select(tab){
    for(const el of families)el.setAttribute('aria-current',String(tab===el))
    chosen.clear()
    tier=location=''
    order=0
    limit=6
    entries=scope.filter(o=>o.family===tab.dataset.family).map(describe)
    get('#picks .heading a').href=tab.dataset.guide
    get('.browse a').href=tab.href
    get('.browse a span').textContent='查看全部'+tab.querySelector('strong').textContent
    draw()
  }
  for(const tab of families)tab.addEventListener('click',e=>{
    if(e.metaKey||e.ctrlKey||e.shiftKey||e.altKey||e.button)return
    e.preventDefault()
    if(tab.getAttribute('aria-current')!=='true')select(tab)
  })
  select(families[0])
}
