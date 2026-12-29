// Two families of curved lines form a continuous, lightweight background.
export function cloudSky(){
  const wave=Array.from({length:94},(_,i)=>
    `<path d="M340 ${548+i}C${730+i} ${526-i*4} ${736+i*2} ${454-i*4} 1080 ${264+i*2}S1400 ${50+3*i} 1560 ${54+i}"/>`
  ).join('')
  const crest=Array.from({length:48},(_,i)=>
    `<path d="M600 600Q${968+3*i} ${535-i*4} 1150 ${230-i*2}T1690 ${-12+i*4}"/>`
  ).join('')
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1440" height="540" viewBox="0 0 1440 540" fill="none">
    <defs>
      <linearGradient id="wave" x1="0" x2="1" y1=".6" y2=".4">
        <stop stop-color="#019986" stop-opacity="0"/>
        <stop offset=".44" stop-color="#029f89" stop-opacity=".42"/>
        <stop offset=".68" stop-color="#39c5bb" stop-opacity=".89"/>
        <stop offset=".88" stop-color="#06b39a" stop-opacity=".82"/>
        <stop offset="1" stop-color="#28dabc" stop-opacity=".18"/>
      </linearGradient>
      <linearGradient id="light" x1="0" x2="1" y1=".9" y2="0">
        <stop stop-color="#008979" stop-opacity=".05"/>
        <stop offset=".46" stop-color="#51e7c4" stop-opacity=".62"/>
        <stop offset=".72" stop-color="#22c5ae" stop-opacity=".48"/>
        <stop offset="1" stop-color="#047f72" stop-opacity="0"/>
      </linearGradient>
    </defs>
    <g stroke="url(#wave)" stroke-width=".92">${wave}</g>
    <g stroke="url(#light)" stroke-width=".9">${crest}</g>
  </svg>`
}

// Natural Earth 1:110m land, public domain. The build samples coastlines into
// longitude intervals. Only these compact rows go to the browser, no map SDK.
// https://github.com/nvkelso/natural-earth-vector/blob/master/geojson/ne_110m_land.geojson
export function landPoints(geo){
  const rings=geo.features.flatMap(f=>f.geometry.coordinates)
  const rows=[]
  for(let lat=-84;lat<=84;lat+=1.55){
    const cuts=[]
    for(const ring of rings){
      for(let i=1;i<ring.length;i++){
        const [ax,ay]=ring[i-1],[bx,by]=ring[i]
        if((ay>lat)!==(by>lat))cuts.push(Math.round(10*(ax+(bx-ax)*(lat-ay)/(by-ay))))
      }
    }
    cuts.sort((a,b)=>a-b)
    if(cuts.length%2)throw Error('Invalid coastline')
    rows.push([Math.round(lat*100),...cuts])
  }
  return rows
}

const repeat=(count,draw)=>Array.from({length:count},(_,i)=>draw(i)).join('')
// Architectural illustrations are built once. Geometry is shared by the landing pages.
export function diagram(key){
  const gradient=`url(#ink-${key})`
  const lines=`url(#traces-${key})`
  const node=(x,y,r=5)=>`<circle cx="${x}" cy="${y}" r="${r}" fill="var(--surface)" stroke="var(--electric)" stroke-width="2"/>`
  const draw={
    cloud:()=>`
      <g transform="translate(40 14)">
        ${repeat(3,i=>`<rect x="${80+i*14}" y="${12+i*14}" width="292" height="196" rx="11" fill="var(--surface)" stroke="var(--electric)" stroke-width="1.5" opacity="${.22+i*.28}"/>`)}
        <path d="M108 74H400" stroke="var(--line)"/>
        ${repeat(3,i=>`<circle cx="${128+i*10}" cy="57" r="3" fill="var(--electric)" opacity="${1-i*.27}"/>`)}
        <path d="M356 57H382" stroke="var(--line)" stroke-width="5" stroke-linecap="round"/>
        <g transform="translate(128 94)">
          <rect width="252" height="88" rx="5" fill="var(--tint)"/>
          <path d="M0 72Q55 74 75 55T130 38T192 48T252 9V88H0Z" fill="${gradient}" opacity=".21"/>
          <path d="M0 72Q55 74 75 55T130 38T192 48T252 9" stroke="var(--electric)" stroke-width="2.5"/>
          ${node(75,55,4)}${node(192,48,4)}
          <path d="M21 21H69M21 32H45" stroke="var(--electric)" stroke-width="4" opacity=".56" stroke-linecap="round"/>
          <path d="M2 106H80M2 118H48M98 106H154M98 118H133" stroke="var(--line)" stroke-width="6" stroke-linecap="round"/>
          <rect x="190" y="101" width="62" height="20" rx="5" fill="${gradient}"/>
        </g>
        <g stroke="var(--electric)" stroke-width="1.5">
          <path d="M-25 185H25L72 138H107 M400 132H438L478 92H550" class="transit"/>
          <path d="M-30 170H22L69 123H107M400 147H444L484 107H550" opacity=".35"/>
        </g>
        ${node(25,185)}${node(438,132)}
      </g>`,
    dedicated:()=>`
      <g transform="translate(285 147)">
        ${repeat(4,side=>`<g transform="rotate(${side*90})">
          ${repeat(13,i=>{
            const x=(i-6)*11
            const d=`M${x} -74v-${16+(i%3)*7}l${x*.64} -${Math.abs(x)*.64}v-170`
            return `<path d="${d}" stroke="var(--electric)" opacity=".34"/><path d="M${x} -74v-9" stroke="var(--electric)" stroke-width="4"/>${i%4===0?`<path d="${d}" class="transit" stroke="var(--electric)" stroke-width="2"/>${node(x,-90-(i%3)*7,3)}`:''}`
          })}
        </g>`)}
        <rect x="-73" y="-73" width="146" height="146" rx="10" fill="var(--surface)" stroke="var(--electric)" stroke-width="2"/>
        <rect x="-60" y="-60" width="120" height="120" rx="5" fill="${gradient}"/>
        ${repeat(9,i=>`<path d="M-51 ${-46+i*10}h102" stroke="white" opacity=".14"/>`)}
        <text x="0" y="10" font-size="31" font-family="monospace" text-anchor="middle" fill="white" font-weight="600">CPU</text>
      </g>`,
    game:()=>`
      <g stroke="${lines}">
        ${repeat(24,i=>{
          const points=Array.from({length:145},(_,x)=>{
            const z=x-72
            const y=147+Math.exp(-(z*z)/980)*Math.sin(z/5-i/15)*(115-i*2.7)+Math.cos(z/17+i/9)*24
            return `${4*x} ${Math.round(y)}`
          })
          return `<polyline points="${points.join(' ')}" opacity="${1-i*.029}" stroke-width="1.4"/>`
        })}
        ${repeat(4,i=>`<path class="transit" d="M${96+128*i} 32v234" opacity=".55"/>`)}
      </g>${node(96,146)}${node(224,128)}${node(352,183)}${node(480,165)}`,
    storage:()=>`
      <g transform="translate(115 39)">
        ${repeat(3,row=>`<g transform="translate(0 ${row*76})">
          <rect width="340" height="60" rx="8" fill="var(--surface)" stroke="var(--electric)" stroke-opacity=".5" stroke-width="1.5"/>
          ${repeat(19,i=>`<rect x="${16+i*13}" y="13" width="9" height="34" fill="${gradient}" opacity="${i<16-4*row?1:.13}" rx="2"/>`)}
          <path d="M278 17v26" stroke="var(--line)"/>
          ${node(299,30,3)}${node(317,30,3)}
          <path d="M-100 30H0m340 0h100" stroke="${lines}" class="transit" stroke-width="1.8"/>
        </g>`)}
      </g>`,
  }
  return `<svg class="diagram" viewBox="0 0 570 294" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
    <defs>
      <linearGradient id="ink-${key}" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#4ad5bc"/><stop offset="1" stop-color="#008372"/></linearGradient>
      <linearGradient id="traces-${key}" gradientUnits="userSpaceOnUse" x1="4" x2="562"><stop stop-color="#39c5bb" stop-opacity="0"/><stop offset=".23" stop-color="#39c5bb"/><stop offset=".6" stop-color="#00a08e"/><stop offset="1" stop-color="#15bca9" stop-opacity="0"/></linearGradient>
    </defs>${draw[key]()}</svg>`
}
