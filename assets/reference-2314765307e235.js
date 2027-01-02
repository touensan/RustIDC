export function bindReference(root,publicPage=false){
  const links=[...root.querySelectorAll('[data-op]')]
  const sections=[...root.querySelectorAll('.apiOperation')]
  const ops=root.querySelector('.apiOps')
  if(!publicPage)for(const link of links)link.href='/RustIDC/docs/api/'+link.hash
  function choose(candidate){
    const id=links.find(a=>a.dataset.op===candidate)?.dataset.op||links[0].dataset.op
    for(const a of links)a.setAttribute('aria-current',a.dataset.op===id?'true':'false')
    for(const section of sections)section.hidden=section.id!==id
    const active=links.find(a=>a.dataset.op===id)
    if(ops.scrollWidth>ops.clientWidth){
      ops.scrollLeft=active.offsetLeft-(ops.clientWidth-active.offsetWidth)/2
    }
  }
  choose(publicPage?location.hash.slice(1):'')
  const click=async e=>{
    const op=e.target.closest('[data-op]')
    if(op){
      if(e.metaKey||e.ctrlKey||e.shiftKey)return
      e.preventDefault()
      // Preserve the viewport when switching from a long POST example to a short GET.
      if(publicPage)document.body.style.minHeight=scrollY?Math.ceil(scrollY+innerHeight)+'px':''
      choose(op.dataset.op)
      if(publicPage)history.replaceState(null,'','#'+op.dataset.op)
      return
    }
    const button=e.target.closest('.apiCopy')
    if(!button)return
    const code=button.closest('.apiSample,.apiAddress').querySelector('code')
    const label=button.querySelector('span')
    try{
      await navigator.clipboard.writeText(code.textContent)
      label.textContent='已复制'
    }catch{
      const range=document.createRange()
      range.selectNodeContents(code)
      const selection=getSelection()
      selection.removeAllRanges()
      selection.addRange(range)
      label.textContent='请手动复制'
    }
    setTimeout(()=>{label.textContent='复制'},1800)
  }
  const onHash=()=>choose(location.hash.slice(1))
  if(publicPage)window.addEventListener('hashchange',onHash)
  root.addEventListener('click',click)
  return ()=>{
    root.removeEventListener('click',click)
    if(publicPage)window.removeEventListener('hashchange',onHash)
  }
}

bindReference(document.querySelector('.apiRef'),true)
