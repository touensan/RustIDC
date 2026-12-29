// Render pixels on the server. Neither character data nor the uncut scene is returned.
use super::*;
type Color=[u8;3];
struct Canvas {w:usize,h:usize,pixels:Vec<Color>}
impl Canvas {
    fn new(w:usize,h:usize)->Self{Self{w,h,pixels:vec![[255;3];w*h]}}
    fn dot(&mut self,x:i32,y:i32,c:Color){
        if (x as usize)<self.w && (y as usize)<self.h {
            self.pixels[y as usize*self.w+x as usize]=c
        }
    }
    fn uri(&self)->String{
        let stride=(self.w*3+3)&!3;
        let size=54+stride*self.h;
        let mut buf=vec![0u8;size];
        buf[..2].copy_from_slice(b"BM");
        for (pos,value) in [(2,size),(10,54),(14,40),(18,self.w),(22,self.h),(26,1+24*65536)] {
            buf[pos..pos+4].copy_from_slice(&(value as u32).to_le_bytes());
        }
        for (i,c) in self.pixels.iter().enumerate(){
            let k=54+(self.h-1-i/self.w)*stride+(i%self.w)*3;
            buf[k..k+3].copy_from_slice(&[c[2],c[1],c[0]]);
        }
        format!("data:image/bmp;base64,{}",STANDARD.encode(buf))
    }
}
fn mix(a:Color,b:Color,f:f32)->Color{
    std::array::from_fn(|i|(a[i] as f32+(b[i] as f32-a[i] as f32)*f.clamp(0.,1.)) as u8)
}

// Rounded strokes in a 10 by 14 grid, warped independently for each symbol.
const NUM:&[(char,&[u8])]=&[
 ('2',b"0312709294860e9e"),('3',b"01108093763787999c7e2e0c"),('4',b"7e70600999"),('5',b"9010063676989b7e2e0c"),
 ('6',b"8122030b2e7e9c99762708"),('7',b"00903e"),('8',b"277795927020020527 27090c2e7e9c997727"),
 ('9',b"1d5e8c99927020020416277796")
];
const ALPHA:&[(char,&[u8])]=&[
 ('A',b"0e409e 1979"),('C',b"927020020c2e7e9c"),('E',b"90101e9e 1777"),('F',b"1e1090 1777"),
 ('H',b"000e 909e 0797"),('K',b"000e 9009 469e"),('M',b"0e0048909e"),('N',b"0e009e90"),
 ('P',b"0e007092957707"),('R',b"0e007092957707 479e"),('T',b"0090 505e"),('X',b"009e 900e")
];
fn points(path:&[u8])->Vec<(f32,f32)>{
    path.chunks_exact(2).map(|p|{
        let num=|n:u8| if n>=b'a'{n-b'a'+10}else{n-b'0'};
        (num(p[0]) as f32,num(p[1]) as f32)
    }).collect()
}
pub(super) fn letters(mode:&str,length:usize)->(Answer,V){
    let mut rng=rand::thread_rng();
    let mut canvas=Canvas::new(12+length*35,54);
    for c in &mut canvas.pixels{
        *c=mix([247,249,253],[167,190,211],rng.gen_range(0.0..0.22))
    }
    let mut answer=String::new();
    for i in 0..length{
        let symbols=if mode=="digits"||(mode=="mixed"&&rng.gen_bool(0.5)){NUM}else{ALPHA};
        let (ch,path)=symbols[rng.gen_range(0..symbols.len())];
        answer.push(ch);
        let ink=[rng.gen_range(22..73),rng.gen_range(45..91),rng.gen_range(90..153)];
        let angle=rng.gen_range(-0.25f32..0.25);
        let top=rng.gen_range(8..15);
        for line in path.split(|n|*n==b' '){
            let ps=points(line);
            for y in -4..36{for x in -6..27{
                let u=x as f32+angle*(y as f32-15.);
                let v=y as f32-angle*(x as f32-10.);
                let mut dist=20f32;
                for pair in ps.windows(2){
                    let [(a,b),(c,d)]=[pair[0],pair[1]];
                    let (dx,dy)=((c-a)*2.1,(d-b)*2.1);
                    let (px,py)=(u-a*2.1,v-b*2.1);
                    let t=((px*dx+py*dy)/(dx*dx+dy*dy)).clamp(0.,1.);
                    dist=dist.min((px-dx*t).hypot(py-dy*t));
                }
                if dist<2.6{canvas.dot(i as i32*35+13+x,top+y,mix(ink,[240,245,251],dist-1.6));}
            }}
        }
    }
    for _ in 0..2{
        let phase=rng.gen_range(0.0..6.28);
        let off=rng.gen_range(16.0..37.0);
        for x in 0..canvas.w{
            let y=(off+10.*(phase+x as f32/32.).sin()) as usize;
            let pixel=&mut canvas.pixels[y*canvas.w+x];
            *pixel=mix(*pixel,[76,134,182],0.48)
        }
    }
    (Answer::Text(answer),json!({"image":canvas.uri()}))
}

const W:usize=360;
const H:usize=176;
const TILE:usize=56;
fn scene()->Canvas{
    let mut rng=rand::thread_rng();
    let mut img=Canvas::new(W,H);
    let warm=rng.gen_bool(0.5);
    let (sky,haze,water)=if warm{([73,114,169],[255,204,157],[43,102,137])}else{([33,117,185],[207,235,248],[15,111,126])};
    let sun=rng.gen_range(62..300);
    let phase=rng.gen_range(0.0..6.28);
    let mut rough=0.;
    let mut tree=0;
    for x in 0..W{
        let dx=x as i32-sun;
        let u=x as f32;
        rough=rough*0.94+rng.gen_range(-1.45..1.45);
        let wave=|k:f32|(u/k+phase).sin();
        let ridge=68.+wave(35.)*17.+wave(12.)*7.+rough;
        let near=91.+wave(43.)*10.+wave(18.)*6.+rough*0.6;
        let bank=111.+wave(29.)*5.+rough*0.4-rng.gen_range(0.0..7.0);
        for y in 0..118 {
            let v=y as f32;
            let d=(dx as f32).hypot(v-42.);
            let mut c=mix(sky,haze,v/79.);
            c=mix(c,[255,246,211],0.45*(1.-d/74.).max(0.));
            if d<14.{c=[255,251,226]}
            if v>=ridge{
                let snow=v<ridge+3.+wave(4.)*2.+wave(9.)*5. && ridge<66.;
                c=if snow{[228,235,239]}else{mix([78,111,150],haze,(v-45.)/98.)};
            }
            if v>=near{c=mix([38,84,119],[96,154,166],(v-near)/42.)}
            if v>=bank{c=[24,72,87]}
            img.dot(x as i32,y,c)
        }
        for y in 118..H{
            let v=(y-118) as f32;
            let shift=rng.gen_range(-4..5);
            let reflection=img.pixels[(235-y)*W+(x as i32+shift).clamp(0,W as i32-1) as usize];
            let mut c=mix(reflection,water,0.28+v/104.);
            if dx.abs()<rng.gen_range(4..23)&&rng.gen_bool(0.32){c=mix(c,haze,0.68)}
            if y%3==0{c=mix(c,[248,254,255],rng.gen_range(0.0..0.16))}
            img.dot(x as i32,y as i32,c)
        }
    }
    for _ in 0..55{
        tree+=rng.gen_range(2..7);
        let x=if tree%2==0{tree/2}else{359-tree/2};
        let h=rng.gen_range(12..80)*(140-tree/2).max(0)/140+7;
        for i in 0..h{
            let width=(i*5/h+2)*i/36+rng.gen_range(0..2);
            for xx in x-width..=x+width{img.dot(xx,H as i32-h+i,[17,53,64])}
        }
    }
    img
}

pub(super) fn slider()->(Answer,V){
    let mut rng=rand::thread_rng();
    let mut bg=scene();
    let mut tile=Canvas::new(TILE,TILE);
    let left=rng.gen_range(85..W-TILE-10);
    let top=rng.gen_range(26..H-TILE-9);
    // Circle tabs on the top and right, notch on the left. The client receives only this crop.
    let inside=|x:i32,y:i32|{
        let disk=|cx:i32,cy:i32|(x-cx).pow(2)+(y-cy).pow(2)<=8*8;
        (((4..48).contains(&x)&&(9..53).contains(&y))||disk(26,9)||disk(47,31))&&!disk(4,31)
    };
    for y in 0..TILE{for x in 0..TILE{
        let pixel=&mut bg.pixels[(top+y)*W+left+x];
        let (i,j)=(x as i32,y as i32);
        if inside(i,j){
            let border= !inside(i-1,j)||!inside(i+1,j)||!inside(i,j-1)||!inside(i,j+1);
            tile.pixels[y*TILE+x]=if border{[255;3]}else{*pixel};
            *pixel=if border{[210,226,240]}else{mix(*pixel,[8,23,38],0.73)};
        }
    }}
    (Answer::Position((left*1000/(W-TILE)) as i32),json!({"image":bg.uri(),"piece":tile.uri(),"top":top}))
}
