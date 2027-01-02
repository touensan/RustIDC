// Advance only while the demonstration is visible. Manual choices stay put.
function playback(target,button,label,advance){
  const reduced=matchMedia('(prefers-reduced-motion: reduce)')
  let playing=!reduced.matches,visible=false,timer,last
  function sync(){
    clearInterval(timer)
    button.textContent=playing?'暂停':'播放'
    button.setAttribute('aria-label',button.textContent+label)
    button.classList.toggle('playing',playing)
    if(!playing||!visible||document.hidden)return
    last=performance.now()
    timer=setInterval(()=>{
      const now=performance.now()
      advance(Math.min(now-last,150))
      last=now
    },50)
  }
  function pause(){playing=false;sync()}
  button.onclick=()=>{playing=!playing;sync()}
  reduced.addEventListener('change',()=>{if(reduced.matches)pause()})
  document.addEventListener('visibilitychange',sync)
  new IntersectionObserver(([entry])=>{
    visible=entry.intersectionRatio>=.35
    sync()
  },{threshold:.35}).observe(target)
  sync()
  return pause
}

// Public tools use catalog data and local arithmetic only.
function initHome(){
  const tabs=all('.sceneTabs button'),scenes=get('#scenes')
  const reduced=matchMedia('(prefers-reduced-motion: reduce)')
  let current=0
  function select(index,focus=false){
    current=(index+tabs.length)%tabs.length
    keepPosition(tabs[0],()=>tabs.forEach((tab,i)=>{
      tab.setAttribute('aria-selected',i===current)
      tab.tabIndex=i===current?0:-1
      document.getElementById(tab.getAttribute('aria-controls')).hidden=i!==current
    }))
    if(focus)tabs[current].focus({preventScroll:true})
  }
  tabs.forEach((tab,i)=>{
    tab.onclick=()=>select(i)
    tab.onkeydown=e=>{
      const next={ArrowLeft:i-1,ArrowRight:i+1,Home:0,End:tabs.length-1}
      if(!Object.hasOwn(next,e.key))return
      e.preventDefault()
      select(next[e.key],true)
    }
  })
  let drag
  scenes.addEventListener('touchstart',e=>{drag=e.touches.length===1?e.touches[0]:null},{passive:true})
  scenes.addEventListener('touchend',e=>{
    if(!drag||e.touches.length)return
    const end=e.changedTouches[0],distance=drag.clientX-end.clientX
    if(Math.abs(distance)>50 && Math.abs(distance)>1.65*Math.abs(end.clientY-drag.clientY))select(current+Math.sign(distance))
    drag=null
  },{passive:true})

  const rates=all('.rates button'),hours=get('#duration'),ticks=all('.meter i')
  const format=new Intl.NumberFormat('zh-CN',{maximumFractionDigits:3})
  function estimate(){
    const bandwidth=Number(get('.rates button[aria-pressed=true]').dataset.rate)
    const duration=hours.valueAsNumber
    const speed=bandwidth/8
    const gb=speed*3600*duration*30/1000
    get('#traffic').value=format.format(gb)+' GB'
    get('#speed').value=format.format(speed)+' MB/s'
    get('#hours').value=format.format(duration)+' 小时'
    hours.setAttribute('aria-valuetext',get('#hours').value)
    hours.style.setProperty('--value',100*(duration-.5)/23.5+'%')
    ticks.forEach((tick,i)=>tick.classList.toggle('filled',i<duration*2))
  }
  function setRate(button){
    for(const choice of rates)choice.setAttribute('aria-pressed',String(choice===button))
    estimate()
  }
  let elapsed=0
  const pauseDemo=playback(get('.calculator'),get('.calculator .playback'),'流量演示',delta=>{
    elapsed+=delta
    const end=hours.valueAsNumber===24
    if(elapsed<(end?1600:250))return
    elapsed=0
    if(end){
      const index=rates.findIndex(b=>b.getAttribute('aria-pressed')==='true')
      hours.value=.5
      setRate(rates[(index+1)%rates.length])
    }else{
      hours.stepUp()
      estimate()
    }
  })
  for(const button of rates)button.onclick=()=>{pauseDemo();setRate(button)}
  hours.onpointerdown=pauseDemo
  hours.oninput=()=>{pauseDemo();estimate()}
  estimate()
  const welcome=get('.welcome')
  welcome.addEventListener('pointermove',e=>{
    if(e.pointerType!=='mouse'||reduced.matches)return
    const rect=welcome.getBoundingClientRect()
    welcome.style.setProperty('--drift',(e.clientY-rect.top-rect.height/2)*.08+'px')
  })
  welcome.onpointerleave=()=>welcome.style.removeProperty('--drift')
  return initGlobe(get('#globe'),reduced)
}

// Coordinates are approximate markers for advertised regions. No network
// measurements or connections to customer machines are made.
const coordinates={
  '中国香港':[114.17,22.3],'广东深圳':[114.06,22.55],'重庆':[106.55,29.56],
  '江苏宿迁':[118.28,33.96],'浙江宁波':[121.55,29.87],'浙江温州':[120.7,28.0],
  '湖北十堰':[110.8,32.6],'德国法兰克福':[8.68,50.11],'美国洛杉矶':[-118.24,34.05],
  '韩国':[127.8,36.5],'日本东京':[139.69,35.68],'江苏镇江':[119.46,32.2],
  '浙江绍兴':[120.58,30.01],'华东 · 上海':[121.47,31.23],'华北 · 北京':[116.4,39.9],'华南 · 深圳':[114.06,22.55]
}

function initGlobe(canvas,reduced){
  const ctx=canvas.getContext('2d')
  if(!ctx)return ()=>{canvas.hidden=true}
  const rad=Math.PI/180,pi=Math.PI
  const land=[]
  for(const [lat,...cuts] of continents){
    const phi=lat/100*rad,scale=Math.cos(phi)
    const step=1.55/scale
    for(let i=0;i<cuts.length;i+=2){
      for(let x=Math.ceil(cuts[i]/10/step)*step;x<cuts[i+1]/10;x+=step)
        land.push([x*rad,Math.sin(phi),scale])
    }
  }
  let angle=98*rad,tilt=23*rad,spots=[],selected,frame=0,origin
  const radius=175
  function draw(){
    const dark=document.documentElement.getAttribute('theme-mode')==='dark'
    const pigment=getComputedStyle(canvas).getPropertyValue('--mint-map')
    const ink=a=>`rgba(${pigment},${a})`
    const sin=Math.sin(tilt),cos=Math.cos(tilt)
    const project=(lon,y,r)=>{
      const x=lon-angle,z=r*Math.cos(x)
      return [radius*r*Math.sin(x),radius*(z*sin-y*cos),z*cos+y*sin]
    }
    const position=([lon,lat])=>project(lon*rad,Math.sin(lat*rad),Math.cos(lat*rad))
    const circle=(x,y,r,style,fill=true)=>{
      ctx.beginPath()
      ctx.arc(x,y,r,0,2*pi)
      if(fill){ctx.fillStyle=style;ctx.fill()}else{ctx.strokeStyle=style;ctx.stroke()}
    }
    ctx.resetTransform()
    ctx.clearRect(0,0,canvas.width,canvas.height)
    ctx.scale(canvas.width/590,canvas.height/410)
    ctx.translate(295,202)
    ctx.lineWidth=1
    const glow=ctx.createRadialGradient(-60,-44,0,0,0,radius)
    glow.addColorStop(0,ink(.02))
    glow.addColorStop(.8,ink(.06))
    glow.addColorStop(1,ink(.19))
    circle(0,0,radius,glow)
    circle(0,0,radius,ink(.19),false)
    // A front-facing spherical graticule. Back-facing points are culled.
    ctx.save()
    ctx.clip()
    ctx.beginPath()
    function scan(coord,start,end){
      let visible=false
      for(let t=start;t<=end;t+=2){
        const [x,y,z]=position(coord(t))
        if(z>=0)visible?ctx.lineTo(x,y):ctx.moveTo(x,y)
        visible=z>=0
      }
    }
    for(let i=-60;i<=60;i+=20)scan(t=>[t,i],-180,180)
    for(let i=-180;i<180;i+=20)scan(t=>[i,t],-90,90)
    ctx.strokeStyle=ink(.13)
    ctx.stroke()
    ctx.beginPath()
    for(const point of land){
      const [x,y,z]=project(...point)
      if(z<=0)continue
      const size=.6+.95*z
      ctx.moveTo(x+size,y)
      ctx.arc(x,y,size,0,2*pi)
    }
    ctx.fillStyle=ink(dark ? .65 : .48)
    ctx.fill()
    ctx.restore()
    for(const [i,rotation] of [-.32,.37].entries()){
      ctx.beginPath()
      ctx.ellipse(0,0,269,68,rotation,-.84,pi+.84)
      ctx.strokeStyle=ink(.32)
      ctx.stroke()
      const t=angle*.3+(i?2.5:.46)
      const x=269*Math.cos(t),y=68*Math.sin(t)
      circle(x*Math.cos(rotation)-y*Math.sin(rotation),x*Math.sin(rotation)+y*Math.cos(rotation),3.7,ink(.85))
    }
    for(const [name,point] of spots){
      const [x,y,z]=position(point)
      if(z<0 || name===selected)continue
      circle(x,y,3,ink(.95))
    }
    const location=spots.find(([name])=>name===selected)
    if(!location)return
    const [x,y,z]=position(location[1])
    if(z<0)return
    circle(x,y,20,ink(.15))
    circle(x,y,13,ink(.7),false)
    circle(x,y,7.5,'white')
    circle(x,y,5.5,'#008774')
    const dx=x<0?-1:1
    ctx.beginPath()
    ctx.moveTo(x+dx*10,y-10)
    ctx.lineTo(x+dx*41,y-42)
    ctx.lineTo(dx*247,y-42)
    ctx.strokeStyle=ink(.7)
    ctx.stroke()
    circle(dx*247,y-42,3,ink(1))
    ctx.font='600 17px sans-serif'
    ctx.textAlign=dx===1?'right':'left'
    ctx.fillStyle=dark?'#adf5de':'#00574d'
    ctx.fillText(selected,dx*247,y-52,127)
  }
  function focus(name){
    cancelAnimationFrame(frame)
    selected=name
    const coords=coordinates[name]
    if(!coords){draw();return}
    const start=performance.now(),from=angle,before=tilt
    const diff=(coords[0]-19)*rad-from
    const travel=Math.atan2(Math.sin(diff),Math.cos(diff))
    function tick(now){
      const t=reduced.matches?1:Math.min(1,(now-start)/1100)
      const factor=t*t*(3-2*t)
      angle=from+travel*factor+Math.sin(t*pi)*.18
      tilt=before+((coords[1]-8)*rad-before)*factor
      draw()
      if(factor<1)frame=requestAnimationFrame(tick)
    }
    tick(start)
  }
  canvas.onpointerdown=e=>{
    if(!e.isPrimary||e.button!==0)return
    cancelAnimationFrame(frame)
    origin={x:e.clientX,angle}
    canvas.setPointerCapture(e.pointerId)
  }
  canvas.onpointermove=e=>{
    if(!origin||!canvas.hasPointerCapture(e.pointerId))return
    angle=origin.angle+(origin.x-e.clientX)*4/canvas.clientWidth
    cancelAnimationFrame(frame)
    frame=requestAnimationFrame(draw)
  }
  canvas.onlostpointercapture=()=>{origin=null}
  new ResizeObserver(()=>{
    const size=Math.max(1,Math.min(devicePixelRatio,2)*canvas.clientWidth/590)
    canvas.width=Math.round(590*size);canvas.height=Math.round(410*size)
    draw()
  }).observe(canvas)
  new MutationObserver(draw).observe(document.documentElement,{attributes:true,attributeFilter:['theme-mode']})
  return names=>{
    spots=names.filter(name=>Object.hasOwn(coordinates,name)).map(name=>[name,coordinates[name]])
    return focus
  }
}

function showLocations(offers,locate){
  const byName=new Map()
  for(const offer of offers){
    if(offer.family!=='rcs'||!offer.region)continue
    if(!byName.has(offer.region))byName.set(offer.region,[])
    byName.get(offer.region).push(offer)
  }
  if(!byName.size)return
  const names=[...byName.keys()]
  const total=[...byName.values()].reduce((sum,rows)=>sum+rows.length,0)
  get('#coverage').textContent=`${names.length} 个地域 · ${total} 款在售云服务器`
  const focus=locate(names)
  const controls=get('.locationBar')
  const tour=get('.tour')
  const segments=names.map(()=>document.createElement('i'))
  get('.segments').replaceChildren(...segments)
  tour.hidden=names.length<2
  let elapsed=0
  const pauseTour=playback(get('.planet'),get('.tour .playback'),'地域轮播',delta=>{
    if(names.length<2)return
    elapsed+=delta
    if(elapsed>=4800)activate(active+1)
    segments[active].style.setProperty('--progress',elapsed/48+'%')
  })
  get('#globe').addEventListener('pointerdown',pauseTour)
  const buttons=names.map((name,i)=>control(name,()=>{pauseTour();activate(i)}))
  let active=0
  function activate(i){
    active=(i+names.length)%names.length
    elapsed=0
    segments.forEach((s,j)=>{
      s.classList.toggle('current',j===active)
      s.style.setProperty('--progress',j<active?'100%':'0%')
    })
    buttons.forEach((b,j)=>b.setAttribute('aria-pressed',j===active))
    const name=names[active],items=byName.get(name)
    const lines=[...new Set(items.map(o=>o.line).filter(Boolean))]
    get('#regionName').textContent=name
    get('#regionLine').textContent=[items.length+' 款配置',...lines.slice(0,2)].join(' · ')
    const a=get('.regionLink')
    a.href='/cloud/?region='+encodeURIComponent(name)+'#plans'
    a.firstChild.textContent='查看'+name+'云服务器'
    focus?.(name)
  }
  get('#locations').replaceChildren(...buttons)
  controls.hidden=false
  controls.querySelector('button').onclick=()=>{pauseTour();activate(active-1)}
  controls.querySelector('button:last-child').onclick=()=>{pauseTour();activate(active+1)}
  activate(0)
}
