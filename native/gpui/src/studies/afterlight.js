const N="Afterlight",E=[0,1.63,4],G="brass#FFCE73",O="opal#AEDCFF",L="light#FFF4CC",J={};
const V={a:[-.98,2.66],b:[0,2.66],c:[.98,2.66],d:[-1.48,2.04],e:[-.7,2.04],f:[.7,2.04],g:[1.48,2.04],h:[0,.5],j:[-.9472,1.4856],k:[.9472,1.4856],l:[0,1.53]};
const mix=(a,b,t)=>a.map((x,i)=>x+t*(b[i]-x));
const blue="metal#0E1743 prism#1456B9 opal#3073DA metal#2447C6 light#136DB1 prism#7EEAFF opal#703EE0 light#183BBA metal#284BA1".split(" ");
const cut=(f,a,b,c)=>sheet(f,[[a,b],[mix(a,c,.997),mix(b,c,.997)]],.005);
const faces="aed aeb efb cfb cfg ejd ejh efl hel hfl fkg fkh".split(" ").map((ids,i)=>{
 let z=[1.28,-1.1,1.72,-.22,-1.6,-1.52,.8,.58,-1.14,1.37,1.6,-.32][i],s=1-z/4;
 let at=([x,y],d=0)=>mix(E,[x,y,0],s*(1-d/4)),A=[...ids].map(id=>V[id]),B=A.map(p=>at(p));
 let c=mix(mix(A[0],A[1],.48+.15*Math.cos(i*27)),A[2],.32+.09*Math.sin(6.97*i)),D=A.map((a,u)=>at(mix(a,c,.37+.11*Math.sin(i+u)),.12)),q=at(c,.2);
 let R=[cut(blue[0],...A.map(a=>at(a,-.02)))];
 B.forEach((a,k)=>{
  let j=(k+1)%3,b=B[j],f=t=>blue[(i*2+k*3+t)%9],rim=[2,2,-1,2,2,1,1,-1,-1,-1,1,1][i]==k;
  (J[ids[k]]??=[]).push([i,k+1,0]);
  R[k+1]=rod(G,[a,b],s*(rim?.031:.014));
  R[4+k*3]=cut(f(0),a,b,D[j]);R[5+k*3]=cut(f(1),a,D[j],D[k]);R[6+k*3]=cut(f(2),D[k],D[j],q);
  if(rim){
   R[13]=sweep(O,samples(27,t=>[...at(mix(A[k],A[j],t),.031),s*(Math.round(26*t)%2?.025:.007)]));
   R[14]=rod(G,samples(25,t=>at(mix(mix(A[k],A[j],t),c,.21*Math.abs(Math.sin(9.425*t))),.08)),.009*s);
  }
 });
 R.push(rod("prism#80DFFF",[...D,D[0]],.006*s));
 return joint(R,{pivot:E,pulse:.09,frequency:.15,phase:137*i})
});
const deco=[],at=(x,y,z=0)=>mix(E,[x,y,z],.45),ring=(x,y,r,w=.014)=>hoop(G,at(x,y),r*.45,w*.45,[90,0,0]);
for(let k of [-1,1]){
 let chain=(t,h)=>at(k*(.132*(1-t)+(1.6+.38*h)*Math.sin(Math.PI*t)),2.85+3.5*t-.05*h*(1-t),-1.4*t*t);
 deco.push(sweep(G,samples(27,t=>[...chain(t,0),Math.round(t*26)%2?.023:.008])),
 rod(G,samples(25,t=>chain(t,1)),.005));
}
deco.push(ring(0,2.81,.154,.023),ring(0,2.81,.115),ring(0,.435,.068),
 oval("light#2AB3EB",at(0,.165),[.057,.083,.051]),
 sweep(O,[[...at(0,.035),0],[...at(0,.14),.045],[...at(0,.37),0]]));
for(let [x,y] of [[0,2.04],[-.98,2.66],[.98,2.66],[0,2.64],[0,.36],[-.7,2.04],[.7,2.04]]){
 let r=x||y!=2.04?.055:.14;
 deco.push(ring(x,y,r),oval("light#41A2D7",at(x,y,-.012),[r*.63,r*.63,r*.5]),
 oval(O,at(x,y),[r*.87,r*.87,r*.85]),rod(G,samples(17,t=>{
 let a=t*6.283,h=r*(Math.round(t*16)%2?.95:1.75);
 return at(x+Math.cos(a)*h,y+Math.sin(a)*h,.021)
 }),.005));
}
for(let k of [-1,1])deco.push(rod(G,samples(17,t=>at(k*.1*Math.sin(Math.PI*t)*(1.36-.8*t),.035+.31*t)),.006));
deco.push(oval(L,at(-.033,2.08,.121),[.019,.019,.019]),ring(0,2.04,.163,.009));
const spark=[[-1.48,2.04],[.98,2.66]].map(([x,y],i)=>{
 let pivot=at(x,y);
 return joint([0,1].map(k=>sweep(L,[-1,0,1].map(t=>[...at(x+.128*t*k,y+.19*t*(1-k)),t?0:.008]))),{pivot,pulse:.57,phase:i*180,frequency:.42})
});
let mark=[hoop("light#FFC46B",[0,.067,4],.31,.018),hoop("light#5FEBE1",[0,.067,4],.105,.016),rod("light#FFE499",[[-.14,.067,3.61],[0,.067,3.43],[.14,.067,3.61]],.024)];
animate(N,[faces,spark,joint(deco,{pivot:E,pulse:.08,frequency:.14}),mark],[1.34,.38],{face:false,solid:false,ground:false});
onAlign(N,[1.34,1.63,4.38],[1.34,1.63,.38],Object.values(J),`
const m=motion("Afterlight");
let gold="45132C CF6433 FFBE51 942F12 C44D15 FFF4BB F79552 B85B16 E18129".split(" ");
for(let a of m.joints)for(let p of a.parts){
 let i=${JSON.stringify(blue.map(f=>f.split("#")[1]))}.indexOf(p.color);
 if(i>=0)p.color=gold[i];
}
m.body=[];
let rays=[];
for(let i=0;i<25;i++){
 let a=(i/24-.5)*Math.PI*1.3,h=i%4?i%2?.13:.27:.48,p=r=>[Math.sin(a)*(1.70+r),1.63+Math.cos(a)*(1.39+r),0];
 rays.push(rod("light#FFE5A0",[p(0),p(h)],.016,.003))
}
m.joints.push(joint(rays,{pivot:[0,1.63,0],frequency:.65,pulse:.045}).articulation);
announce("The last edge meets. The jewel turns to gold.");
`,"Turn the jewel to gold");
