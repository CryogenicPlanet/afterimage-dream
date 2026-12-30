const G="gold#FFC866",B="metal#143773",P="prism#83DFF4",L="light#FFE79A",O=[0,0,0],T=2*Math.PI;
// From [3,1.63,4] look at [0,3.05,1]. E is that eye in orrery space.
const E=[3,-1.42,3],sun=gearPlane(E),D=Math.hypot(...E);
const orb=(f,p,r)=>oval(f,p,[r,r,r]);
const polar=({x,y,normal})=>(a,d,h=0)=>O.map((_,j)=>d*(x[j]*Math.cos(a)+y[j]*Math.sin(a))+h*normal[j]);
const parts=[];
for(let k=0;k<3;k++){
 const r=1.33+.55*k,A=[[.32,1,-.73],[-.37,1,.4],[.086,1,-.074]][k];
 const plane=gearPlane(A),p=polar(plane),{angles}=plane;
 const band=k===2?.14:.038;
 const frame=[turn(k===2?B:P,[[r-.04,-band],[r,-band],[r,band],[r-.04,band],[r-.04,-band]],O,angles)];
 const mount=group=>parts.push(joint(group,{axis:A,spin:[29,-18,7][k]}));
 for(const s of [-1,1]){
  frame.push(hoop(G,p(0,0,s*band),r,.024,angles));
  // The sky chart is legible from either side of the band.
  if(k===2){
   const face=[];
   for(let n=0;n<8;n++){
    const a=T*n/8,R=r-.02+.026*s;
    if(n%2===0)for(const u of [-1,1])face.push(rod(G,samples(25,t=>p(a+t*T/4,R,u*.111*Math.sin(t*2*T))),.013));
    face.push(orb(n%3?L:P,p(a,R),n%3?.069:.14),orb(L,p(a+T/16,R),.039));
    const c=a+T/32;
    face.push(rod(G,samples(17,t=>{
     const d=.112*(.6+.4*Math.cos(4*t*T));
     return p(c+d*Math.sin(t*T)/r,R+s*.01,d*Math.cos(t*T));
    }),.01),orb(P,p(c,R),.082));
    const stars=[];
    for(let i=0;i<5;i++){
     const b=c+T/16+(i-2)*.059,h=.059*Math.sin(n*7.321+i*i+2)*(1-.1*(i-2)**2);
     for(const e of [-1,0,1])stars.push([...p(b+e*.012,R+s*.009,h),e?.007:.022+i*.003]);
    }
    face.push(sweep("opal#A8DDFF",stars));
   }
   mount(face);
  }
 }
 if(k<2)for(let n=0;n<4;n++){
  const a=T*n/4;
  frame.push(hoop(G,p(a,r),.193,.018,angles),orb((n+k)%2?P:"opal#C54768",p(a,r),.27),
   vane([P,null],p(a-.16,r),p(a-.88,r),.26,{normal:A,trim:G,bend:.14,bow:.11,twist:98}));
 }
 mount(frame);
}
const p=polar(sun);
const crown=[orb("brass#E69236",O,1.02),hoop(L,O,.54,.021,sun.angles)];
for(let i=0;i<6;i++)crown.push(hoop(G,O,.51,.013,[90,30*i,0]));
for(const t of [-.238,.238])crown.push(hoop(G,[0,t,0],.454,.018));
for(let n=0;n<16;n++){
 const a=n*T/16;
 crown.push(sweep(n%2?G:L,[[...p(a,.5),.018],[...p(a+.06,.61,.04),.062],[...p(a,n%2?.76:.98),0]]));
}
parts.push(joint(crown,{axis:E,spin:-15,pulse:.039,frequency:.24}));
for(const s of [-1,1]){
 // Pulse about the eye so depth changes without changing angular size.
 const h=s===1?.88:2.19,f=1-h/D;
 const arc=(t,r=.529)=>p((t+.5*s)*Math.PI,r*f,h);
 const leaf=[sheet("metal#09132B",grid(1,24,(u,t)=>arc(t,.009+.52*u)),.044),
  rod(G,samples(25,t=>arc(t)),.017*f),rod(G,[arc(0),arc(1)],.012*f),
  rod(P,samples(25,t=>arc(t,.675)),.03*f)];
 for(let i=0;i<=8;i++){
  const t=i/8;
  leaf.push(rod(G,[arc(t),arc(t,.675)],.008*f),orb(i%2?G:L,arc(t,.607),f*(i%2?.033:.073)));
 }
 // The two rings are split at x=0. Keep every engraving on its sight line.
 for(const j of [-1,1]){
  const path=samples(25,t=>{
   const a=(2*t-1)*Math.acos(-.14*j/.204),x=-s*(.14*j+.204*Math.cos(a)),y=.204*Math.sin(a);
   const z=h+f*(.082+.15*j*s*y);
   return p(Math.atan2(y,x),Math.hypot(x,y)*(1-z/D),z);
  });
  leaf.push(rod(j*s>0?G:"brass#FF9776",path,.023*f));
  if(j===1)leaf.push(orb(P,path[12],.108*f),orb(L,path[12],.038*f));
 }
 parts.push(joint(leaf,{axis:E,spin:18,pivot:E,pulse:.036*s,frequency:.12}));
}
parts.push(hoop("light#EFB652",[3,-2.98,3],.21,.014));
animate("The second eclipse",parts,[0,3.05,1],{ground:false,solid:false,face:false});
const idx=motion("The second eclipse").joints.length-2;
const seams=[0,1].map(k=>[[idx,2,k],[idx+1,2,1-k]]);
onAlign("The second eclipse",[3,1.63,4],[0,3.05,1],seams,`
announce("Two moons, one shadow. Time slows.");
timeScale(.5);
lens("spectral");
`,"Slow time under the eclipse");
