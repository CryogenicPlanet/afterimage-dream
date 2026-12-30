const gold="gold#F4BC56",nacre="porcelain#FCFFFF",glass="prism#89C4E2",blue="metal#154587",glow="light#FFF3D0";
const O=[-.33,.085,0],shell=volute("opal#A8B7DC",O,1,{turns:2.16,end:-52,ribs:18,depth:1.16,flare:.4,coat:glass,trim:gold});
const rim=(j,k)=>shell[j*2+2].form.path[k].map((v,i)=>v+O[i]);
const A=[-.905,.003,.584],B=[-.769,-.34,.584];
const train=gears(gold,A,B,{spin:36});
const parts=[shell,train,sweep("metal#A5C9FC",[
 [.07,-.83,0,.39,.5],[.41,-.71,0,.35,.446],[.62,-.53,0,.236,.345],[.88,-.484,0,.169,.246],[1,-.466,0,.11,.156],[1.057,-.478,0,.07,.09],[1.075,-.513,0,0]
]),oval("opal#FDEBD2",[-.322,.066,0],[.284,.281,.263])];
for(const [i,[x,y,z]] of [A,B].entries()){
 const r=i?.117:.163,p=[x,y,-.519];
 parts.push(spindle(p,[x,y,z],[[gold,0,1,.039],[blue,.833,.94,.056]]),
  oval(gold,p,[r*2,r*2,.093]),oval(blue,[x,y,-.54],[r*1.68,r*1.68,.069]));
 train[i].articulation.parts.push(sweep(gold,[[x,y,-.572,.027],[x+r*.73,y,-.581,0]]));
}
for(let j=7;j<=15;j++){
 const p=rim(j,9),a=Math.atan2(p[1]-O[1],p[0]-O[0])+.48,l=.792+.272*Math.sin((j-7)*.39);
 const fin=grid(4,12,(u,t)=>{
  const c=Math.cos(a),s=Math.sin(a),f=2*u-1,g=Math.sin(Math.PI*t);
  const d=t*l,w=.235*l*g+f*(.007+.13*g*(1.3-t));
  return [p[0]+d*c+w*s,p[1]+d*s-w*c,.13*g*Math.sin(2*j)+g*(1-f*f)*.037+.04*t*f*g+.2*t*Math.cos(j*1.73)];
 });
 parts.push(joint([sheet("prism#1238AF",fin,.004),rod(gold,fin.map(r=>r[0]),.012,.003),
    oval(gold,p,[.128,.128,.116]),oval(glass,[p[0],p[1],.04],[.09,.09,.08])],
   {pivot:p,axis:[0,0,1],frequency:.28,swing:(j-11)*4.9,phase:j*5}));
}
const band=[];
for(const s of [-1,1]){
 band.push(sweep(gold,[[.11,-.946,s*.482,.034],[.491,-.853,s*.408,.065],[.688,-.678,s*.264,.057],[.9,-.617,s*.158,.047],[1.044,-.544,s*.09,0]]));
 const track=Array.from({length:18},(_,i)=>rim(i,9+s*8));
 band.push(sweep(gold,track.map((p,i)=>[...p,.081-i*.003,.034])));
 for(const j of [0,1,2,3,8,9,10,11,12]){
   const p=track[j],r=.111-j*.0047;
   band.push(turn(gold,[[0,-.038],[r*.8,-.03],[r,.015],[r*.93,.044],[r*.75,.032],[r*.68,.061],[r*.54,.069],[0,.054]],p,[90*s,0,0]),
    oval(j%2?"opal#87CCD4":glass,[p[0],p[1],p[2]+s*.054],[r*1.17,r*1.17,.072]));
 }
}
parts.push(joint(band));
const hood=grid(8,14,(u,t)=>[.132+1.045*t,.14-.768*t+.395*t*t-.46*(1-.94*t)*(2*u-1)**2,(u-.5)*.967*(1-.94*t**1.65)]);
const face=[sheet("prism#B78052",hood,.011),rod(gold,hood[0],.015),...[0,8].map(i=>rod(gold,hood.map(r=>r[i]),.014,.005))];
for(const s of [-1,1]){
 const eye=z=>[.752,-.481,s*z];
 face.push(oval(gold,eye(.257),[.31,.247,.135]),oval("light#93D7DA",eye(.275),[.274,.213,.10]),oval("opal#87FCD7",eye(.292),[.271,.212,.119]),
   oval("ink",eye(.348),[.058,.099,.029]),oval(glow,[.763,-.457,s*.362],[.024,.024,.018]));
}
for(let i=1;i<12;i++)for(const k of i%2?[1,7]:[0,2,6,8]){
 const p=hood[i][k].slice(),d=.027+.014*Math.sin(i*2+k)**2;
 p[2]+=(k-4)*.0019;
 face.push(oval(i%3?glow:"light#7ECDFF",p,[d,d,d]));
}
parts.push(joint(face,{pivot:[.15,-.23,0],swing:1.2,axis:[0,0,1],frequency:.26}));
const arms=[[],[]];
for(let i=0;i<12;i++){
 const c=i*Math.PI/6,k=Math.cos(c),y=Math.sin(c);
 const path=samples(10,t=>[.846+(.965+.324*k+.127*y)*t,
    -.49+(.084+.354*t)*y+.147*t*Math.sin(6.2*t+2*c)-.088*t*t,(.126+.353*t)*k+.123*t*Math.cos(4*t+c),.052*(1-t)**1.17]);
 arms[i%2].push(sweep(i%3?"opal#D1F7FB":nacre,path.slice(0,7)),sweep("prism#CEBFDF",path.slice(6)));
}
parts.push(arms.map((p,i)=>joint(p,{axis:[0,0,1],pivot:[.846,-.49,0],swing:i?-10:10,frequency:.29})));
animate("Clockwork Nautilus",parts,"aisle",{lift:3.2,speed:.35,travel:"shuttle",face:false,solid:false,bob:.045,frequency:.27,scale:1.1});
