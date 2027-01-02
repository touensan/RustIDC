const continents=[[-8400,-1719,-1695,-1507,1717],[-8245,-1527,-595,-547,1639],[-8090,-1482,-705,-646,-637,-617,-601,-531,-491,-343,1599],[-7935,-1622,-1593,-1498,-774,-506,-434,-357,-323,-297,1615],[-7780,-1581,-738,-333,1643],[-7625,-1461,-699,-242,1636],[-7470,-1373,-1123,-1122,-1104,-1004,-635,-163,1657],[-7315,-1034,-983,-899,-875,-868,-859,-803,-802,-703,-607,-155,1699],[-7160,-748,-684,-673,-614,-111,-87,-74,-3,-1,682,717,1710],[-7005,-717,-691,-685,-625,75,82,92,96,131,148,159,211,297,683,737,1600],[-6850,-676,-651,427,693,788,1497],[-6695,-673,-645,505,580,873,888,1003,1069,1081,1175,1215,1374,1375,1456],[-6540,-644,-626,1351,1353],[-6385,-596,-576],[-6230],[-6075],[-5920],[-5765],[-5610],[-5455,-721,-659],[-5300,-745,-740,-734,-709,-703,-683],[-5145,-752,-689,-604,-593,-591,-579],[-4990,-755,-679],[-4835,-755,-664],[-4680,-749,-669],[-4525,-746,-668,1669,1710],[-4370,-730,-652,1694,1730],[-4215,-741,-734,-733,-648,-639,-637,1453,1483,1713,1739],[-4060,-738,-622,1726,1729,1751,1765],[-3905,-733,-623,1741,1780],[-3750,-736,-572,1401,1499,1747,1759],[-3595,-727,-574,1393,1502,1737,1745],[-3440,-721,-585,-579,-538,188,208,1156,1194,1352,1362,1374,1382,1382,1510],[-3285,-716,-525,180,281,1157,1246,1341,1520],[-3130,-716,-510,180,299,1155,1530],[-2975,-714,-499,170,310,1150,1533],[-2820,-712,-487,160,325,1143,1536],[-2665,-708,-486,151,328,1136,1532],[-2510,-706,-478,147,336,443,466,1138,1527],[-2355,-704,-450,144,354,437,476,1137,1510],[-2200,-702,-411,142,354,433,481,1140,1142,1145,1496,1660,1669],[-2045,-701,-404,132,347,441,486,1181,1488,1642,1650],[-1890,-703,-397,125,358,442,491,1216,1464],[-1735,-715,-392,117,380,440,495,1223,1392,1409,1460,1784,1784],[-1580,-744,-389,118,403,459,497,501,503,1243,1369,1414,1454],[-1425,-762,-389,122,406,479,501,1257,1258,1261,1278,1295,1358,1416,1438,1444,1446],[-1270,-768,-381,131,406,489,497,1305,1368,1418,1434],[-1115,-777,-371,137,405,1323,1324,1421,1428],[-960,-785,-356,131,397,1190,1203,1238,1249,1473,1497,1596,1607,1614,1617],[-805,-793,-349,131,392,1104,1150,1378,1436,1460,1481,1590,1597],[-650,-806,-350,124,388,1056,1085,1107,1109,1342,1345,1385,1478,1551,1560],[-495,-813,-369,118,391,1037,1058,1195,1204,1224,1232,1369,1458,1513,1523],[-340,-803,-390,105,400,1020,1060,1120,1123,1137,1163,1190,1203,1209,1223,1261,1272,1280,1288,1295,1306,1328,1431,1519,1524],[-185,-808,-447,92,413,1008,1046,1101,1166,1192,1216,1320,1343,1372,1387],[-30,-804,-486,91,426,998,1036,1091,1175,1197,1201,1277,1280],[125,-791,-500,93,444,989,1026,1035,1038,1091,1186,1208,1210,1245,1251,1275,1287],[280,-779,-508,97,465,975,1000,1014,1035,1116,1177],[435,-774,-517,-76,-75,58,69,87,478,960,983,1006,1034,1141,1183],[590,-773,-567,-559,-545,-104,10,47,489,1003,1026,1160,1179,1247,1256],[745,-810,-802,-781,-586,-126,498,798,818,994,1005,1220,1228,1229,1233,1241,1265],[900,-836,-822,-818,-817,-807,-778,-764,-608,-133,505,766,785,799,810,983,1000,1049,1057,1176,1181,1255,1263],[1055,-857,-835,-755,-716,-714,-677,-673,-661,-643,-624,-617,-609,-147,440,450,510,760,799,985,994,1040,1076,1191,1197,1220,1222,1229,1234,1236,1240,1248,1252],[1210,-867,-837,-721,-711,-700,-699,-165,433,752,799,984,999,1026,1092,1246,1255],[1365,-900,-835,-167,420,432,474,747,802,981,1093,1211,1212,1222,1239],[1520,-929,-833,-170,402,426,512,741,801,977,1089,1200,1215],[1675,-998,-883,-165,390,427,537,734,822,944,969,973,1073,1203,1224],[1830,-1035,-946,-939,-881,-879,-878,-783,-767,-744,-710,-706,-701,-689,-686,-672,-657,-162,380,415,566,730,839,943,1062,1092,1097,1206,1218,1220,1223],[1985,-1560,-1551,-1054,-965,-905,-875,-732,-725,-716,-707,-163,371,406,577,728,859,931,1060,1092,1109],[2140,-1582,-1577,-1053,-974,-890,-869,-786,-768,-170,371,391,592,699,870,921,1078,1098,1108],[2295,-1101,-1097,-1062,-978,-834,-802,-163,357,389,592,692,1162,1202,1212],[2450,-1117,-1107,-1079,-976,-783,-776,-151,352,374,515,544,567,672,1186,1207,1218],[2605,-1124,-1114,-1094,-972,-818,-801,-774,-771,-146,342,365,501,511,513,561,564,573,1198],[2760,-1149,-1125,-1105,-973,-827,-804,-132,334,355,490,524,1208],[2915,-1148,-1137,-1123,-951,-909,-901,-830,-810,-103,326,328,347,349,482,507,1220],[3070,-1162,-1147,-1131,-815,-97,182,198,1213],[3225,-1170,-806,-94,153,202,232,348,1214,1304,1316],[3380,-1184,-786,-75,103,354,1205,1305,1311,1327,1348,1352,1362],[3535,-1209,-759,-61,-46,-43,-34,-19,109,235,258,329,341,359,1195,1265,1293,1325,1404],[3690,-1222,-760,-89,-88,-81,-78,-65,-19,58,77,79,102,106,111,145,152,216,229,275,508,534,1224,1269,1294,1365,1373,1375,1409],[3845,-1233,-765,-763,-751,-93,-3,158,164,210,236,265,489,538,1178,1249,1285,1395,1412],[4000,-1241,-741,-90,0,84,98,154,166,181,184,198,227,233,240,268,495,531,1198,1217,1279,1400,1419],[4155,-1242,-703,-90,26,89,93,124,159,195,283,320,364,416,488,526,529,540,1297],[4310,-1244,-706,-92,32,105,138,171,279,405,475,515,1319,1325,1342,1402,1447],[4465,-1240,-673,-658,-633,-13,123,150,288,334,346,376,467,513,1363,1416,1430],[4620,-1240,-644,-636,-623,-612,-603,-14,305,326,350,382,489,532,1381,1420,1423,1434,1435],[4775,-1244,-1230,-1224,-699,-693,-650,-593,-542,-542,-528,-37,1393,1420,1427],[4930,-1263,-1245,-1236,-678,-632,-619,-583,-536,-18,1403,1420,1432,1432,1445],[5085,-1274,-591,-572,-560,-48,7,16,1406,1422,1436],[5240,-1319,-1314,-1281,-816,-787,-557,-95,-67,-43,16,43,1414,1416,1433,1562,1584],[5395,-1332,-1318,-1300,-823,-791,-570,-96,-61,-30,-2,87,138,146,1373,1384,1402,1424,1428,1558,1602],[5550,-1626,-1608,-1320,-855,-776,-600,-56,-54,-47,-18,81,97,110,126,129,142,212,1364,1555,1618],[5705,-1586,-1565,-1545,-1532,-1333,-899,-766,-615,-61,-22,85,104,121,164,213,233,241,1389,1563,1631],[5860,-1600,-1600,-1593,-1588,-1573,-1536,-1380,-931,-782,-681,-666,-629,-50,-47,-35,-30,57,89,112,168,234,1415,1591,1625],[6015,-1673,-1656,-1645,-1525,-1517,-1481,-1446,-946,-775,-696,-648,-644,-450,-434,52,187,225,249,288,1548,1615,1658,1659,1675,1698,1705],[6170,-1660,-935,-800,-796,-780,-720,-494,-425,50,173,215,1587,1594,1627,1640,1740],[6325,-1704,-1687,-1627,-907,-856,-850,-719,-680,-672,-647,-511,-417,79,190,216,1789],[6480,-1754,-1725,-1665,-873,-862,-829,-784,-662,-522,-407,-235,-142,109,213,245,349,366,385,404,1795],[6635,-1800,-1744,-1743,-1707,-1655,-1637,-1620,-859,-851,-839,-739,-671,-667,-621,-535,-352,-228,-220,-167,-145,129,338,363,402,418,432,442,713,726,1800],[6790,-1800,-1768,-1651,-1153,-1103,-1098,-1078,-1024,-985,-961,-956,-883,-863,-817,-770,-751,-731,-652,-534,-324,150,403,441,466,498,733,749,1800],[6945,-1631,-1391,-1351,-1243,-1239,-1202,-1165,-1026,-997,-962,-949,-905,-855,-821,-767,-672,-541,-525,-510,-244,184,334,602,639,670,726,737,1609,1610,1681,1703,1783],[7100,-1800,-1782,-1576,-1548,-1232,-1226,-1179,-1045,-964,-925,-890,-713,-526,-253,-246,-219,245,258,265,290,535,569,667,725,738,1305,1315,1524,1563,1574,1788,1800],[7255,-1253,-1191,-1181,-1113,-1108,-1089,-1080,-1053,-1025,-965,-958,-935,-899,-858,-858,-806,-783,-769,-548,-244,-240,-223,525,557,690,727,748,754,806,1289,1396,1446],[7410,-1246,-1173,-946,-924,-566,-212,545,582,866,1101],[7565,-1171,-1111,-1093,-1058,-1025,-978,-928,-893,-852,-809,-592,-197,581,641,905,1140,1373,1445],[7720,-1201,-1163,-878,-798,-698,-189,144,173,1018,1051],[7875,-1118,-1106,-1046,-1007,-986,-967,-939,-879,-872,-758,-707,-197,115,202,1006,1052],[8030,-965,-878,-826,-701,-676,-178,174,260,466,489,915,989],[8185,-916,-653,-619,-457,-454,-254,-244,-223,-166,-148],[8340,-391,-262]]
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
    a.href='/RustIDC/cloud/?region='+encodeURIComponent(name)+'#plans'
    a.firstChild.textContent='查看'+name+'云服务器'
    focus?.(name)
  }
  get('#locations').replaceChildren(...buttons)
  controls.hidden=false
  controls.querySelector('button').onclick=()=>{pauseTour();activate(active-1)}
  controls.querySelector('button:last-child').onclick=()=>{pauseTour();activate(active+1)}
  activate(0)
}
