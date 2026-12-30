// Rose glass outside, tapered dark leaves under the crown. Leave windows
// between the ribs and a clear band above the rolled lip.
const n=17,S=Math.sin,C=Math.cos,tau=2*Math.PI,twist=6,pearl="prism#FFE2B4";
const bell=fluted("opal#CE2459",[
  [1.056,0],[.991,.117],[.938,.289],[.818,.49],[.65,.646],
  [.455,.747],[.254,.805],[.104,.831],[0,.836]
],{count:n,twist,rib:"brass#F6AB66",gauge:.013,scallop:.052,beads:pearl,trim:"prism#FF8393"});
const seam=bell[1].form.path,lip=bell[2].form.path,profile=bell[0].form.profile;
const step=twist/(profile.length-1);
function glaze(f,start,rise,scale){
  const skin=turn(f,profile.slice(start).map(([r,y])=>[r*scale,y+rise]),[0,0,0],[0,step*start,0]);
  skin.form.flutes=[n,twist-step*start,0];
  return skin;
}
const leaf=grid(6,19,(u,t)=>{
  const i=Math.round(t*19)+2,[r,y]=profile[i];
  const v=.5+(u-.5)*(.95-.81*(1-t)**5);
  const a=tau*(i*step/360+v/n),radius=r*(.969+.025*S(Math.PI*v)**2);
  return [radius*S(a),y-.018,radius*C(a)];
});
const offset=(path,k,h)=>path.map(([x,y,z])=>[x*k,y+h,z*k]);
bell.push(radial(n,0,sheet("metal#63122F",leaf,.009)),
  glaze("glass#731938",2,-.032,.949),glaze("prism#FF8D8E",4,.006,1.007),
  radial(n,0,[
    rod("light#FFA468",offset(seam.slice(2,-4),1.016,.015),.005,.003),
    oval("light#FE3942",lip[4],[.069,.063,.065]),
    oval(pearl,lip[4],[.115,.091,.109]),
    rod("prism#F53D61",offset(lip,.989,-.02),.028),
    rod("light#F43956",offset(lip,1.031,-.009),.008)
  ]));
const parts=[
  joint(bell,{pivot:[0,.772,0],axis:[.58,0,.82],swing:15,pulse:.056,frequency:.12}),
  turn("opal#BF316C",[[.068,.201],[.203,.278],[.258,.292],[.302,.502],[.285,.648],[.159,.764],[0,.816]]),
  hoop(pearl,[0,.295,0],.237,.023)
];
// One wave per fan keeps adjacent threads together. Widen the optical
// envelope near each free end while the luminous core tapers away.
for(let i=0;i<7;i++){
  const group=[],a=.27+tau*i/7;
  for(let k=-2;k<=2;k++){
    const span=2.56-.16*C(i*2.41)-.052*k*k+.139*S(k*2.13+i);
    const path=samples(15,t=>{
      const q=a+.093*k+.18*t+.17*S(t*6+i)*t;
      const r=.222+(.892+.085*C(i*2.3)+.042*k)*t**1.61+.021*S(t*7+i)*t;
      const w=(.013+.041*t*t*(1+.41*C(14*t+k+i)))*(k ? .67 : 1.02);
      return [r*S(q),.293-span*t,r*C(q),t===1?0:w];
    });
    group.push(sweep(k?"fibre#FF91C8":"fibre#FFEFC4",path));
    if(!k)group.push(rod("light#CD4562",path.map(p=>p.slice(0,3)),.007,.002));
  }
  parts.push(joint(group,{pivot:[0,.293,0],phase:i*116,flex:.111,frequency:.229}));
}
// Four folded oral arms, a shorter rose pair and two long clear veils.
for(let i=0;i<4;i++){
  const a=tau*i/4+.21;
  const path=samples(25,t=>{
    const q=a+2.13*t+.57*S(14*t+a)*t;
    const r=.108+.217*t+.064*t*S(12*t-a);
    const w=t===1?0:.015+.117*S(t*Math.PI)**.59*(1+.29*S(23*t+a));
    return [r*S(q),.226-(2.36-.37*(i%2)+.057*i)*t,r*C(q),w,w*.195,i*90+t*675+26*S(12*t)];
  });
  parts.push(joint([sweep(i%2?"opal#F4446A":"prism#FFD0B6",path),
    sweep("fibre#FFFFC0",path.map(([x,y,z,w])=>[x,y,z,w*.33])),
    rod(i%2?"light#F65284":"light#F8AD8A",path.map(p=>p.slice(0,3)),.016,.003)],
    {pivot:[0,.226,0],phase:i*90,flex:.152,frequency:.242}));
}
animate("Water music",parts,"aisle",{lift:3.65,travel:"shuttle",solid:false,face:false,speed:.55,bob:.09,frequency:.38});
