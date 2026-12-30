// The jewel has three separated leaves. They only meet along rays from the viewing mark.
const h=Math.sqrt(.75),D=5.4,S=.355,V=[[1,0],[-.5,h],[-.5,-h]];
const eye=[0,1.63,4],heights=[.93,-1.12,.05],gild="brass#E59C42",pearl="opal#FBEFC5";
const ring=[[],[],[]],enamel=["prism#1D3563","prism#3F233F","prism#39768C"];
let o=[-D*S*.5,1.60-S*D*h/3];
for(let k=0;k<3;k++){
  const i=(k+1)%3,j=(k+2)%3;
  const at=(a,b=0,c=0)=>o.map((x,d)=>x+S*(V[k][d]*a+V[i][d]*b+V[j][d]*c));
  for(const side of [i,j]){
    const front=side===i,z=heights[side],f=1-z/4,p=ring[side];
    const point=(u,t,a=0)=>{
      const [x,y]=front?at((D-t)*u-1+t,t):at((D-1+t)*u,0,t);
      return [x*f,eye[1]+(y-eye[1])*f,z+a*f];
    }
    const sample=(u,t)=>point(u,t,.054*Math.sin(Math.PI*t)+.013*Math.cos(14*Math.PI*u));
    p.push(sheet(front?enamel[k]:"opal#3B1426",grid(14,4,sample),.044*f));
    for(const t of [0,1])p.push(rod(gild,[point(0,t),point(1,t)],.024*f));
    for(const t of [.12,.88])p.push(rod(front?"light#72DDEE":gild,[point(0,t,.043),point(1,t,.043)],.007*f));
    for(const sign of [-1,1])p.push(rod(front?pearl:gild,samples(25,u=>point(u,.5+sign*.30*Math.sin(6*Math.PI*u),.070)),.013*f));
    for(let n=0;n<6;n++){
      const u=(n+.5)/6,a=point(u,.5,.081);
      const jewel=front?(n%2?"opal#BD4670":"prism#EFF4FF"):(n%2?"brass#CE8F51":"opal#01354B");
      p.push(oval(jewel,a,[.102*f,.102*f,.063*f]));
      p.push(rod(gild,samples(13,r=>{
        const b=2*Math.PI*r, cut=n%2?1-.16*Math.cos(4*b):1;
        return [a[0]+.061*cut*f*Math.cos(b),a[1]+.061*cut*f*Math.sin(b),a[2]+.006*f];
      }),.008*f));
    }
  }
  const z=heights[j],f=1-z/4,a=at(-1/3,0,1/3);
  ring[j].push(...anamorph(eye,[[gild,z,at(-1),at(0),at(0,0,1)]]),
    rod(gild,[at(-1),at(0),at(0,0,1),at(-1)].map(([x,y])=>[x*f,1.63+(y-1.63)*f,z+.025]),.014*f),
    oval("prism#EA3452",[a[0]*f,1.63+(a[1]-1.63)*f,z+.03],[.161*f,.161*f,.183*f]));
  o=at(D);
}
const groups=ring.map((leaf,i)=>joint(leaf,{pivot:eye,pulse:.061,phase:i*120,frequency:1/6}));
animate("Moving aperture",groups,mark,{yaw,face:false,ground:false,solid:false});
