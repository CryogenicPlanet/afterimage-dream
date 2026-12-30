// Compact constructors for the Architect's bounded geometry vocabulary.
// Returned values are plain JSON. The native side validates every field.
function craft(name,x,z,parts,suspended=false) {
    const pieces=parts.flat(3);
    if (!suspended && pieces.length<=48) fitStands(pieces);
    w.props.push({asset:"custom",x,z,design:{name,parts:pieces,suspended}});
}
// Preserve the common axis of turned pieces only while composing a recipe.
// No JS metadata is retained by the renderer.
const turnedAxes = new WeakMap();

// A stand can arrive upside down, with all three braces sharing one
// point near the floor and an instrument balancing on their outer ends.
// Only correct that specific assembly, never an arbitrary set of rods.
function uprightStand(pieces) {
    const braces=pieces.filter(p=>p.form.kind==="tube" && p.form.path.length===2 &&
        !p.repeat && !p.angles && p.at.every(v=>v===0) &&
        Math.abs(p.form.path[0][1]-p.form.path[1][1])>.55);
    if(braces.length!==3 || pieces.length>32)return;
    const legs=braces.map(b=>b.form.path.slice().sort((a,b)=>a[1]-b[1]));
    const [x,h,z]=legs[0][0],y=legs[0][1][1];
    if(h<0 || h>.52 || !legs.every(([a,b])=>a[0]===x && a[1]===h && a[2]===z && Math.abs(y-b[1])<.02))return;
    const feet=legs.map(l=>l[1]);
    const span=Math.max(...feet.map(p=>Math.hypot(p[0]-x,p[2]-z)));
    if(span<.14 || span>1.1 || feet.some((a,i)=>feet.some((b,j)=>i!==j && Math.hypot(a[0]-b[0],a[2]-b[2])<.18)))return;
    const pivot=[x,y,z];
    const axis=pieces.map(p=>turnedAxes.get(p)).find(v=>v && v.every(q=>q[1]>=y-.27) &&
        Math.hypot(v[1][0]-v[0][0],v[1][2]-v[0][2])>.19);
    if(!axis)return;
    const [a,b]=axis,d=b.map((v,i)=>v-a[i]);
    const dot=(a,b)=>a.reduce((s,v,i)=>s+v*b[i],0);
    const t=Math.min(1,Math.max(0,dot(d,pivot.map((v,i)=>v-a[i]))/dot(d,d)));
    const join=a.map((v,i)=>v+d[i]*t);
    const distance=Math.hypot(...join.map((v,i)=>v-pivot[i]));
    if(distance>.43)return;
    const plate=pieces.find(p=>p.form.kind==="box" && !p.repeat && !p.angles &&
        p.at[0]===x && p.at[2]===z && p.form.size[1]<=.17 &&
        Math.abs(p.at[1]+p.form.size[1]/2-h)<.025);
    if(!plate && h>.04)return;
    const base=plate ? plate.form.size[1] : 0;
    let radius=span;
    if(plate) {
        radius=Math.min(radius,Math.min(plate.form.size[0],plate.form.size[2])/2-.04);
        if(radius<.14)return;
        plate.at=[x,base/2,z];
    }
    const remaining=pieces.filter(p=>!braces.includes(p));
    const {finish,color}=braces[0];
    pieces.splice(0,pieces.length,...remaining,...tripod(finish+(color?"#"+color:""),pivot,radius,base));
    if(distance>.055)pieces.push(rod("metal",[pivot,join],.036),oval("brass",join,[.113,.096,.113]));
}

// Model-written stands often put all three feet on a line, or leave
// a gap for a missing swivel between the apex and a turned head. Resolve
// just this joint. Unsupported free parts still fail the support test.
function fitStands(pieces) {
    uprightStand(pieces);
    const feet=pieces.filter(p=>p.form.kind==="tube" && p.form.path.length===2 &&
        p.form.path[0][1]===0 && p.form.path[1][1]>.24 && !p.repeat && !p.angles);
    const groups=new Map();
    for(const leg of feet) {
        const k=leg.form.path[1].join(",");
        if(!groups.has(k)) groups.set(k,[]);
        groups.get(k).push(leg);
    }
    for(const legs of groups.values()) {
        if(legs.length!==3)continue;
        const [x,y,z]=legs[0].form.path[1];
        const [a,b,c]=legs.map(p=>p.form.path[0]);
        const twiceArea=Math.abs((b[0]-a[0])*(c[2]-a[2])-(c[0]-a[0])*(b[2]-a[2]));
        const reach=Math.max(...[a,b,c].map(p=>Math.hypot(p[0]-x,p[2]-z)));
        if(reach<.06 || reach>1.8)continue;
        if(twiceArea<.15*reach*reach) {
            legs.forEach((p,i)=>{
                const t=i*2*Math.PI/3;
                p.form.path=[[x+reach*Math.sin(t),0,z+reach*Math.cos(t)],[x,y,z]];
            });
        }
        const tops=pieces.filter(p=>p.form.kind==="turn" && p.at[1]>y+.015 &&
            p.at[1]<y+.4 && Math.hypot(p.at[0]-x,p.at[2]-z)<.024 && !p.repeat);
        const top=tops.sort((a,b)=>a.at[1]-b.at[1])[0];
        if(top && pieces.length<=46) {
            const r=Math.min(.073,Math.max(.024,legs[0].form.radius));
            pieces.push(rod("metal",[[x,y,z],top.at],r),oval("brass",top.at,[r*3,r*3,r*3]));
        }
    }
}
function piece(finish,at,form,angles) {
    const [type,color]=finish.split("#");
    const material=({brass:"gold",iron:"metal",rubber:"ink",ivory:"porcelain",leather:"leather"})[type]||type;
    return {finish:material,color,at,form,angles};
}
function box(finish,at,size,bevel=0.01,angles) {
    return piece(finish,at,{kind:"box",size,bevel},angles);
}
function oval(finish,at,size,angles) {
    return piece(finish,at,{kind:"oval",size},angles);
}
function hoop(finish,at,radius,tube,angles) {
    return piece(finish,at,{kind:"ring",radius,tube},angles);
}
function turn(finish,profile,at=[0,0,0],angles) {
    return piece(finish,at,{kind:"turn",profile},angles);
}
function rod(finish,path,radius,tip) {
    return piece(finish,[0,0,0],{kind:"tube",path,radius,tip});
}
function radial(repeat,orbit,part) {
    if(Array.isArray(part))return part.map(p=>radial(repeat,orbit,p));
    return {...part,repeat,orbit};
}
function tripod(finish,apex,radius=.47,base=0) {
    const [x,y,z]=apex;
    const parts=[oval("brass",apex,[.169,.117,.169])];
    for(let j=0;j<3;j++) {
        const a=2*Math.PI*j/3;
        const foot=[x+Math.sin(a)*radius,base+.018,z+Math.cos(a)*radius];
        parts.push(...spindle(foot,apex,[[finish,0,1,.016,.035],["metal",.04,.14,.022],["brass",.53,.59,.033],["brass",.91,.957,.041]]));
        parts.push(oval("ink",foot,[.061,.036,.061]));
    }
    return parts;
}

// The joint is under the barrel at 38% of its length. Keep the end
// fittings and the collars on-axis when the player aims up or down.
function mounted(standFinish,height,length,elevation,yaw,bands) {
    const base=[0,height,0], pivot=[0,height+.152,0];
    const p=elevation*Math.PI/180, a=yaw*Math.PI/180;
    const d=[Math.sin(a)*Math.cos(p),Math.sin(p),Math.cos(a)*Math.cos(p)];
    const at=t=>pivot.map((v,i)=>v+(t-.38)*length*d[i]);
    return [
        ...tripod(standFinish,base,Math.min(.55,height*.34)),
        ...spindle(base,pivot,[["metal",0,1,.035],["brass",.15,.41,.047],["brass",.74,.97,.052]]),
        oval("metal",pivot,[.125,.125,.125]),
        ...spindle(at(0),at(1),bands),
    ];
}

// Attach turned parts to a common axis. The renderer receives just ordinary
// lathe profiles and Euler angles, no scene callback or retained code.
function spindle(a,b,bands) {
    const dx=b[0]-a[0],dy=b[1]-a[1],dz=b[2]-a[2];
    const length=Math.hypot(dx,dy,dz);
    const angles=[Math.atan2(Math.hypot(dx,dz),dy)*180/Math.PI,Math.atan2(dx,dz)*180/Math.PI,0];
    return bands.map(([finish,start,end,r,tip=r])=>{
        const low=length*start, high=length*end;
        const bevel=Math.min(.005,Math.abs(high-low)*.14);
        const p=turn(finish,[[0,low],[r*.93,low],[r,low+bevel],[tip,high-bevel],[tip*.93,high],[0,high]],a,angles);
        turnedAxes.set(p,[a,b]);
        return p;
    });
}
