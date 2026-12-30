// Compact constructors for the Architect's bounded geometry vocabulary.
// Returned values are plain JSON. The native side validates every field.
function craft(name,x,z,parts,suspended=false) {
    const pieces=parts.flat(3);
    if (!suspended && pieces.length<=48) fitStands(pieces);
    const p={asset:"custom",x,z,design:{name,parts:pieces,suspended}};
    w.props.push(p);
    return p;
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
    if(typeof finish!=="string")throw Error("Pass a finish name first, e.g. 'wood#45220C' or 'opal'.")
    const [type,color]=finish.split("#");
    if(type==="roseglass")return {finish:"glass",color:color??"DB5479",at,form,angles};
    if(type==="amber")return {finish:"opal",color:color??"F0911B",at,form,angles};
    const material=({iron:"metal",rubber:"ink",ivory:"porcelain"})[type]||type;
    return {finish:material,color,at,form,angles};
}
// Name the parts that shine. styleProp's glow then powers them alone, in
// their own colour. At 0 they keep the finish they were made with.
function lit(parts,glow=0) {
    for(const p of [parts].flat(4)) {
        if(!p?.form)throw Error("Wrap the parts that shine, e.g. lit(oval('glass#FFD9A0',[0,1.2,0],[.1,.1,.1])).")
        p.glow=glow;
    }
    return parts;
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
    // A complete mirrored outline and a half-profile describe the same
    // lathe. Only collapse an exact reflection with both tips on the axis.
    if(!Array.isArray(profile)||!profile.every(p=>Array.isArray(p)&&p.length===2&&p.every(Number.isFinite)))
        throw Error("turn(finish, [[radius,height],...], [x,y,z]) needs pairs of numbers.")
    if(profile.some(([r])=>r<0)){
        const n=profile.length-1, mid=n/2;
        if(n%2 || profile[0][0]!==0 || profile[mid][0]!==0 ||
           !profile.every(([r,y],i)=>profile[n-i][0]===-r&&profile[n-i][1]===y) ||
           !profile.slice(0,mid+1).every(([r])=>r*profile[1][0]>=0))
            throw Error("turn uses one side only. Use [nonnegative radius,y] from bottom to top, e.g. [[0,0],[.5,.1],[.28,.7],[0,1]].")
        profile=profile.slice(0,mid+1).map(([r,y])=>[Math.abs(r),y]);
        if(profile[0][1]>profile[mid][1])profile.reverse()
    }
    return piece(finish,at,{kind:"turn",profile},angles);
}
function rod(finish,path,radius,tip) {
    return piece(finish,[0,0,0],{kind:"tube",path,radius,tip});
}
function samples(n,fn) {
    if(!Number.isInteger(n) || n<2 || n>28)throw new Error("Use 2–28 samples");
    return Array.from({length:n},(_,i)=>fn(i/(n-1)));
}
function sweep(finish,rows,at=[0,0,0],angles) {
    const sections=rows.map(([x,y,z,r,depth=r,roll=0])=>[x,y,z,r,depth,roll]);
    return piece(finish,at,{kind:"sweep",sections},angles);
}
function ribbon(finish,rows,thickness=.006,at,angles) {
    return sweep(finish,rows.map(([x,y,z,width,roll=0])=>
        [x,y,z,width/2,width===0?0:thickness/2,roll]),at,angles);
}
function grid(uSteps,vSteps,fn) {
    if(![uSteps,vSteps].every(n=>Number.isInteger(n) && n>=1 && n<=24))
        throw new Error("Use 1–24 grid steps per axis");
    return samples(vSteps+1,v=>samples(uSteps+1,u=>{
        const point=fn(u,v);
        if(!Array.isArray(point) || point.length!==3 || !point.every(Number.isFinite))
            throw new Error("Return an [x,y,z] point for every grid sample");
        // Keep a full 25 by 25 grid inside one design's data budget.
        return point.map(n=>Math.round(n*1e5)/1e5);
    }));
}
function sheet(finish,rows,thickness=.006,at=[0,0,0],angles) {
    return piece(finish,at,{kind:"sheet",rows,thickness},angles);
}
// Periodic samples omit the duplicate endpoint. Return ordinary XY arrays
// so a contour can be reused as another piece's outline or opening.
function contour(n,fn) {
    if(!Number.isInteger(n)||n<3||n>192)throw Error("Use 3–192 contour points.");
    return Array.from({length:n},(_,i)=>{
        const p=fn(2*Math.PI*i/n,i);
        if(!projectionPoint(p,2))throw Error("Return an [x,y] point for every contour angle.");
        return p.map(v=>Math.round(v*1e5)/1e5);
    });
}
function extrude(finish,outline,options={}) {
    if(!options||typeof options!=="object"||Array.isArray(options)||
        Object.keys(options).some(k=>!["holes","thickness","bevel","at","angles"].includes(k)))
        throw Error("Use extrude(finish,outline,{holes,thickness,bevel,at,angles}).");
    const {holes=[],thickness=.04,bevel=0,at=[0,0,0],angles}=options;
    if(!Array.isArray(holes)||holes.length>16||![outline,...holes].every(r=>
        Array.isArray(r)&&r.length>=3&&r.length<=192&&[...r].every(p=>projectionPoint(p,2)))||
        holes.reduce((sum,r)=>sum+r.length,outline.length)>192)
        throw Error("Use XY loops of at least 3 points, up to 16 holes and 192 points total.");
    if(!Number.isFinite(thickness)||thickness<.002||thickness>6||!Number.isFinite(bevel)||bevel<0||bevel>1)
        throw Error("Use extrusion thickness .002–6 and bevel 0–1 metres.");
    if(!projectionPoint(at,3)||(angles!==undefined&&!projectionPoint(angles,3)))
        throw Error("Pass at and angles as [x,y,z] triples.");
    return piece(finish,at,{kind:"extrude",outline,holes,thickness,bevel},angles);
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
    // A turned collar over a full-length core often ends flush. Give the
    // outermost band ownership of each end cap, even if authored first.
    return bands.map(([finish,start,end,r,tip=r],i)=>{
        const covered=(edge,radius,outer)=>bands.some((b,j)=>{
            const other=b[outer]??b[3];
            return edge===b[outer-2] && (other>radius || (other===radius && j>i));
        });
        const recess=Math.min(.0015,Math.max(0,length*(end-start)*.07));
        const low=length*start+(covered(start,r,3)?recess:0);
        const high=length*end-(covered(end,tip,4)?recess:0);
        const bevel=Math.min(.005,Math.abs(high-low)*.14);
        const p=turn(finish,[[0,low],[r*.93,low],[r,low+bevel],[tip,high-bevel],[tip*.93,high],[0,high]],a,angles);
        turnedAxes.set(p,[a,b]);
        return p;
    });
}

// Run trim on actual mesh edges, even on a warped sheet. Round the four
// junctions to cover the open ends of the native tubes.
function loft(finish,rows,{ribs=0,trim=finish,thickness=.006,radius=Math.max(.009,.8*thickness)}={}) {
    const w=rows[0].length-1,h=rows.length-1;
    if(!Number.isInteger(ribs) || ribs<0 || ribs>=w || w>24 || h>24 || h<1)
        throw Error("Use a sheet grid with at least ribs+1 steps across");
    if(radius<=thickness/2 || radius<.002)throw Error("Rib radius must exceed half the thickness and be at least .002");
    const column=x=>rows.map(row=>row[x]);
    const edge=1.25*radius,d=2*edge;
    const parts=[sheet(finish,rows,thickness)];
    for(const path of [rows[0],rows[h],column(0),column(w)])parts.push(rod(trim,path,edge));
    for(const y of [0,h])for(const x of [0,w])parts.push(oval(trim,rows[y][x],[d,d,d]));
    for(let j=1;j<=ribs;j++)parts.push(rod(trim,column(Math.round(j*w/(ribs+1))),radius));
    return parts;
}

// A pair of half loops puts both joins on straight chords. Their midpoints
// give matching sheet normals and tube end planes, even on a leaning hull.
function vessel(finish,profile,{thickness=.02,inside=finish,trim=finish,ribs=0,through=false,at=[0,0,0],angles}={}) {
    if(!Array.isArray(profile)||profile.length<2||profile.length>8||
       !Number.isFinite(thickness)||thickness<.004||thickness>.15||typeof through!=="boolean"||
       ![finish,inside,trim].every(s=>typeof s==="string"&&s.trim())||
       !projectionPoint(at,3)||at.some(v=>Math.abs(v)>7)||
       angles!==undefined&&(!projectionPoint(angles,3)||angles.some(v=>Math.abs(v)>360)))
        throw Error("Use 2–8 vessel rows, thickness .004–.15, finish names, XYZ placement and angles within ±360.");
    if(!Number.isInteger(ribs)||ribs<0||ribs>12||ribs%2)
        throw Error("Use an even number of ribs from 0 to 12.");
    const lip=.68*thickness,last=profile.length-1,lined=inside!==finish;
    const round=v=>Math.round(v*1e4)/1e4;
    const rows=Array.from(profile,(row,i)=>{
        if(!Array.isArray(row)||row.length<3||row.length>6||!projectionPoint(row,row.length))
            throw Error("Use [y,halfX,halfZ,roundness=1,offsetX=0,offsetZ=0].");
        const [y,w,d,p=1,x=0,z=0]=row;
        if(Math.abs(y)>7||Math.min(w,d)<2*thickness||Math.max(w,d)>5||
           Math.abs(x)+w>7||Math.abs(z)+d>7||p<.2||p>1||
           i&&y-profile[i-1][0]<.004+(i===1?lip:0)+(i===last?lip:0)-1e-9)
            throw Error("Use rising y, room for both lips, radii ≥ twice the thickness and roundness .2–1.");
        return [y+(i===0?lip:i===last?-lip:0),w,d,p,x,z];
    });
    // Split long diagonal spans to reduce how far the sheet's
    // axis-aligned collision boxes reach into the opening.
    const tilted=angles&&(angles[0]%180||angles[2]%180)&&angles.some(a=>a%90);
    // Don't spend the sampling budget on redundant straight sections.
    if(tilted)for(let i=rows.length-2;i>0;i--)
        if(rows[i].every((v,k)=>!k||v===rows[i-1][k]&&v===rows[i+1][k]))rows.splice(i,1);
    const span=(a,b)=>Math.hypot(tilted?b[0]-a[0]:0,b[4]-a[4],b[5]-a[5])/
        Math.min(a[1]+b[1],a[2]+b[2]);
    while(rows.length<(lined?9:17)){
        const gaps=rows.slice(1).map((b,i)=>span(rows[i],b));
        const i=gaps.indexOf(Math.max(...gaps));
        if(gaps[i]<=.72)break;
        rows.splice(i+1,0,rows[i].map((v,k)=>(v+rows[i+1][k])/2));
    }
    // Each sheet gets 32 boxes. Share a straight chord every three spans
    // on long bores. An odd arc count places the centre on a cell boundary.
    const cuts=span(rows[0],rows.at(-1))>2.5?Math.floor((rows.length-3)/3):0;
    const cost=rows.length+2*cuts+(lined&&!through?1:0);
    const n=2*Math.min(10,Math.floor((lined?64:112)/cost))-1;
    const delta=(a,b)=>a.map((v,k)=>v-b[k]);
    const parts=[],base=[];
    const panel=(paint,surface,t)=>{
        for(let i=0;i<cuts;i++){
            const seam=surface[4].map((q,j)=>q.map((v,k)=>round(v+surface[3][j][k])/2));
            parts.push(sheet(paint,[...surface.slice(0,4),seam],t,at,angles));
            surface=[seam,...surface.slice(4)];
        }
        parts.push(sheet(paint,surface,t,at,angles));
    };
    const rail=(path,r)=>parts.push({...rod(trim,path,r),at,angles});
    for(const side of [1,-1]){
        const wall=rows.map(([y,w,d,p,x,z])=>{
            const power=v=>Math.sign(v)*Math.abs(v)**p, width=w/Math.cos(Math.PI/(2*n))**p;
            const arc=Array.from({length:n},(_,j)=>{
                const a=(j-(n-1)/2)*Math.PI/n;
                return [x+width*power(Math.sin(a)),y,z+side*d*power(Math.cos(a))];
            });
            return [[x-w,y,z],...arc,[x+w,y,z]].map(q=>q.map(round));
        });
        if(!lined)panel(finish,wall,thickness);
        // Split the wall on its midsurface. Follow the sheet's actual
        // normals, so the lining stays inside even at a steep flare.
        else for(const sign of [1,-1]){
            const skin=wall.map((row,i)=>row.map((q,j)=>{
                // Keep the joining chords straight after offsetting each layer.
                const k=j===1?0:j===n?n+1:j;
                const [u,,v]=delta(row[k+1]??row[k],row[k-1]??row[k]);
                const [a,b,c]=delta(wall[i+1]?.[k]??row[k],wall[i-1]?.[k]??row[k]);
                const normal=[-v*b,v*a-u*c,u*b],scale=side*sign*thickness/(4*Math.hypot(...normal));
                return q.map((x,k)=>round(x+scale*normal[k]));
            }));
            panel(sign>0?finish:inside,skin,thickness/2);
        }
        // The 10- and 5-sided horizontal tubes reach cos(π/10) of their radius in Y.
        for(const i of [0,rows.length-1])rail(wall[i],lip/Math.cos(Math.PI/10));
        for(let i=1;i<ribs;i+=2){
            const t=.5+n*i/ribs,j=Math.floor(t);
            rail(wall.map(row=>row[j].map((v,k)=>round(v+(t-j)*(row[j+1][k]-v)))),.63*thickness);
        }
        base.push(wall[0].slice(1,-1));
    }
    if(!through)for(const sign of lined?[1,-1]:[0]){
        const face=base.map(row=>row.map(([x,y,z])=>[x,y-sign*thickness/4,z]));
        parts.push(sheet(sign<0?inside:finish,face,lined?thickness/2:thickness,at,angles));
    }
    return parts;
}

function pathMarks(path) {
    if(path.length<2 || path.length>28)throw Error("Use 2–28 path points");
    let total=0;
    const marks=path.map((p,i)=>{
        if(p.length!==3 || !p.every(Number.isFinite))throw Error("Use XYZ path points");
        const a=path[i?i-1:0],b=path[i||1];
        const delta=b.map((v,k)=>v-a[k]),len=Math.hypot(...delta);
        if(len<.002)throw Error("Space path points at least .002 apart");
        if(i)total+=len;
        return {p,t:total,len:i?len:0,dir:delta.map(v=>v/len)};
    });
    for(const m of marks)m.t/=total;
    return marks;
}

function along(path,count,fn) {
    const marks=pathMarks(path);
    let j=1,i=0;
    return samples(count,t=>{
        while(t>marks[j].t)j++;
        const a=marks[j-1],b=marks[j],f=(t-a.t)/(b.t-a.t);
        const p=a.p.map((v,k)=>f===1?b.p[k]:v+f*(b.p[k]-v));
        return fn(p,t,i++,b.dir.slice());
    });
}

function strands(finish,path,count,spread,radius,tip=0,twistDeg=0) {
    const [r0,r1]=Array.isArray(spread)?spread:[spread,spread];
    if(!Number.isInteger(count) || count<1 || count>16 || ![r0,r1,radius,tip,twistDeg].every(Number.isFinite) ||
       (count>1 && r0+r1===0) || Math.min(r0,r1,tip)<0 || radius<.002 || (tip>0 && tip<.002))
        throw Error("Use 1–16 strands, positive bundle spread and radii ≥.002 or zero tip");
    const marks=pathMarks(path);
    const dot=(a,b)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
    const unit=a=>{const n=Math.hypot(...a);return a.map(v=>v/n)};
    const rows=Array.from({length:count},()=>[]);
    let prev=marks[0].dir;
    let x=Math.abs(prev[0])>.95?[0,0,1]:[1,0,0];
    x=unit(x.map((v,k)=>v-dot(x,prev)*prev[k]));
    for(let j=0;j<marks.length;j++) {
        const {p,t,dir,len}=marks[j],a=marks[j?j-1:0];
        const start=prev,next=marks[j+1]?.dir||dir;
        if(dot(dir,next)<=-.999)throw Error("Avoid path reversals");
        const end=unit(dir.map((v,k)=>v+next[k]));
        const n=Math.max(1,Math.ceil(Math.abs(twistDeg)*(t-a.t)/45-1e-9));
        if(rows[0].length+n>28)throw Error("Reduce twist or path points to fit 28 sections");
        for(let s=1;s<=n;s++) {
            // Sample the same Hermite spine as sweep at extra twist steps.
            const f=s/n,g=1-f,u=s===n?t:a.t+f*(t-a.t);
            const axis=unit(dir.map((v,k)=>6*f*g*v+g*(1-3*f)*start[k]+f*(3*f-2)*end[k]));
            const centre=p.map((v,k)=>a.p[k]+(v-a.p[k])*f*f*(3-2*f)+len*f*g*(g*start[k]-f*end[k]));
            // Minimal rotation between successive tangents, with absolute twist.
            const d=dot(x,axis)/(1+dot(prev,axis));
            x=unit(x.map((v,k)=>v-d*(prev[k]+axis[k])));
            prev=axis;
            const y=x.map((_,k)=>axis[(k+1)%3]*x[(k+2)%3]-axis[(k+2)%3]*x[(k+1)%3]);
            const r=r0+u*(r1-r0),width=u===1?tip:Math.max(.002,radius+u*(tip-radius));
            rows.forEach((row,i)=>{
                const angle=Math.PI*(2*i/count+u*twistDeg/180);
                const c=r*Math.cos(angle),b=r*Math.sin(angle);
                row.push([...centre.map((v,k)=>v+c*x[k]+b*y[k]),width].map(v=>Math.round(v*1e5)/1e5));
            });
        }
    }
    return rows.map(row=>sweep(finish,row));
}

function projectionPoint(p,n) {
    return Array.isArray(p)&&p.length===n&&[...p].every(Number.isFinite);
}
// Draw on the local z=0 plane. Each convex face gets its own depth.
// Lift one vertex along its sight line to make an isosceles triangle:
// the base can then be a sweep section perpendicular to its spine.
function anamorph(eye,faces,thickness=.008) {
    if(!projectionPoint(eye,3) || eye[2]<.1 || !Array.isArray(faces) || !faces.length || faces.length>48 ||
        !Number.isFinite(thickness)||!(thickness>=.004 && thickness<=.15))throw Error("Use eye [x,y,z>0], faces and thickness .004–.15.");
    const sub=(a,b)=>a.map((x,i)=>x-b[i]);
    const dot=(a,b)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
    const pieces=[];
    function panel(finish,b,c,a,d=a) {
        const base=b.map((x,k)=>(x+c[k])/2), tip=a.map((x,k)=>(x+d[k])/2);
        const width=sub(b,c), spine=sub(tip,base), length=Math.hypot(...spine);
        if(!(length>=.002))throw Error("Give each face area.");
        if(pieces.length>=48)throw Error("Use at most 48 panels.");
        const axis=spine.map(x=>x/length);
        // Match the initial width basis in design.rs before applying roll.
        const [x,y,z]=width;
        const roll=180/Math.PI*(Math.abs(axis[0])>.95?
            Math.atan2(x*axis[1]-y*axis[0],z):Math.atan2(y*axis[2]-z*axis[1],x));
        pieces.push(ribbon(finish,[[...base,Math.hypot(...width),roll],
            [...tip,Math.hypot(...sub(a,d)),roll]],thickness));
    }
    for(const face of faces) {
        if(!Array.isArray(face)||face.length<5||face.length>52)
            throw Error("Use convex faces with 3 or more points, up to 48 triangles total.");
        const [finish,z,...points]=face;
        if(!Number.isFinite(z)||Math.abs(z)>5||z>=eye[2]-.05||!points.every(p=>projectionPoint(p,2)))
            throw Error("Use [finish,z,[x,y],...] behind the eye.");
        const rows=points.map(([x,y])=>[x,y,0].map((v,i)=>v+(eye[i]-v)*z/eye[2]));
        // Every other vertex must sit on the same side of each oriented edge.
        let side=0;
        for(let i=0;i<rows.length;i++) {
            const a=rows[i], b=rows[(i+1)%rows.length];
            for(const p of rows)if(p!==a&&p!==b) {
                const area=(b[0]-a[0])*(p[1]-a[1])-(b[1]-a[1])*(p[0]-a[0]);
                if(!Number.isFinite(area)||Math.abs(area)<1e-8||area*side<0)
                    throw Error("Use ordered convex facets. Split concave shapes into triangles.");
                side=Math.sign(area);
            }
        }
        // A symmetric trapezoid is already one tapered flat section.
        if(rows.length===4) {
            const [a,b,c,d]=rows;
            const u=sub(a,b), v=sub(d,c), axis=sub(a.map((x,k)=>x+b[k]),c.map((x,k)=>x+d[k]));
            if(dot(u,v)>0 && Math.abs(dot(u,axis))+Math.abs(dot(v,axis))<1e-9) {
                panel(finish,a,b,c,d);
                continue;
            }
        }
        for(let i=2;i<rows.length;i++) {
            const t=[rows[0],rows[i-1],rows[i]];
            const lengths=t.map((p,k)=>Math.hypot(...sub(p,t[(k+1)%3])));
            const errors=lengths.map((l,k)=>Math.abs(l-lengths[(k+2)%3]));
            const j=errors.indexOf(Math.min(...errors));
            const a=t[j];
            let b=t[(j+1)%3], c=t[(j+2)%3];
            if(lengths[j]<lengths[(j+2)%3])[b,c]=[c,b];
            const r=sub(c,eye), u=sub(c,a), v=sub(b,a);
            // |u + delta*r|² = |v|². Use the nearer of the two solutions.
            const q=dot(u,r), gap=Math.max(0,dot(v,v)-dot(u,u));
            const root=Math.sqrt(q*q+gap*dot(r,r));
            let delta=gap===0?0:gap/(q+(q<0?-root:root));
            if(delta<=-1)delta=(root-q)/dot(r,r);
            c=c.map((x,k)=>x+delta*r[k]);
            panel(finish,b,c,a);
        }
    }
    return pieces;
}

// Rotate in ordered coordinate planes in degrees, then project from +W.
function project4(point,planes=[],distance=4) {
    if(!projectionPoint(point,4)||
        !Array.isArray(planes)||planes.length>12||!Number.isFinite(distance)||distance<=0)
        throw Error("Use [x,y,z,w], up to twelve rotations and a positive eye distance.");
    const p=point.slice();
    for(const [plane,degrees] of planes) {
        if(typeof plane!=="string"||!/^[xyzw]{2}$/.test(plane)||plane[0]===plane[1]||!Number.isFinite(degrees))
            throw Error("Use plane rotations like ['xw',35].");
        const a="xyzw".indexOf(plane[0]), b="xyzw".indexOf(plane[1]);
        const r=(degrees%360)*Math.PI/180, c=Math.cos(r), s=Math.sin(r);
        [p[a],p[b]]=[c*p[a]-s*p[b],s*p[a]+c*p[b]];
    }
    if(!(distance-p[3]>.05))throw Error("Increase distance beyond the rotated W coordinates.");
    const xyz=p.slice(0,3).map(v=>v*distance/(distance-p[3]));
    if(!xyz.every(Number.isFinite))throw Error("Reduce the size of your coordinates.");
    return xyz;
}
function wire4(vertices,edges,planes=[],center=[0,1.63,0],scale=.5,radius=.02,distance=4) {
    if(!Array.isArray(vertices)||vertices.length>96||!Array.isArray(edges)||!edges.length||edges.length>48||
        !projectionPoint(center,3)||!Number.isFinite(scale)||!Number.isFinite(radius)||
        scale<=0||!(radius>=.002&&radius<=6))throw Error("Use up to 96 points and 1–48 edges with positive size.");
    const p=Array.from(vertices,v=>project4(v,planes,distance).map((x,i)=>center[i]+x*scale));
    if(!p.every(v=>v.every(Number.isFinite)))throw Error("Reduce the projected scale.");
    return Array.from(edges,([a,b,finish="brass"])=>{
        if(!Number.isInteger(a)||!Number.isInteger(b)||!p[a]||!p[b]||
            !(Math.hypot(...p[a].map((x,i)=>x-p[b][i]))>=.002))
            throw Error("Use valid indices and leave space between projected endpoints.");
        return rod(finish,[p[a],p[b]],radius);
    });
}

// A common profile defines the shell, its ribs and the rolled edges. Clamp
// collars to the skin, even when the widest section is between the ends.
function fluted(finish,profile,{count=12,rib="brass",gauge=.012,twist=0,beads,scallop=0,trim=rib}={}) {
    if (!Array.isArray(profile) || profile.length<2 || profile.length>26 ||
        !profile.every(row=>projectionPoint(row,2)) ||
        !Number.isInteger(count) || count<2 || count>32 || !(gauge>=.002 && gauge<=.15) ||
        !Number.isFinite(twist) || Math.abs(twist)>360 || !Number.isFinite(scallop) || Math.abs(scallop)>.5)
        throw Error("Use 2–26 [radius,y] samples, 2–32 ribs, gauge .002–.15, twist ±360°, scallop ±.5 m.");
    // Round sparse shoulders, keeping every supplied radius and height.
    // Monotone slopes prevent an overshoot at a waist or an axial tip.
    const n=profile.length-1;
    const steps=Math.min(Math.max(6,Math.ceil(Math.abs(twist)/(15*n))),Math.floor(25/n));
    const slope=(i,k)=>{
        const d=i=>profile[i+1][k]-profile[i][k];
        const a=d(Math.max(0,i-1)),b=d(Math.min(i,n-1));
        return a*b>0?2*a*b/(a+b):0;
    };
    const rows=[];
    for(let i=0;i<n;i++)for(let j=0;j<steps;j++){
        const t=j/steps,s=1-t;
        rows.push(profile[i].map((v,k)=>v+(profile[i+1][k]-v)*t*t*(3-2*t)+
            s*t*(s*slope(i,k)-t*slope(i+1,k))));
    }
    rows.push(profile[n]);
    const seam=i=>i*twist*Math.PI/(180*(rows.length-1));
    const point=(r,y,a)=>[r*Math.sin(a),y,r*Math.cos(a)];
    const path=rows.map(([r,y],i)=>point(r,y,seam(i)));
    const skin=turn(finish,rows);
    skin.form.flutes=[count,twist,scallop];
    const pieces=[skin,radial(count,0,rod(rib,path,gauge))];
    const ranks=rows.filter(([r])=>r>gauge*2);
    if(!ranks.length)throw Error("Ribs wider than the surface.");
    const band=ranks.reduce((a,b)=>a[0]>=b[0]?a:b);
    for(const row of new Set([rows[0],band,rows.at(-1)])){
        if(row[0]<=gauge*2)continue;
        const [r,y]=row,i=rows.indexOf(row),a=seam(i);
        const rise=scallop*(1-i/(rows.length-1))**5;
        const arc=samples(count<8?17:9,t=>{
            const lobe=Math.sin(t*Math.PI)**2;
            return point(r*(1+Math.min(.13,.51/count)*lobe),y+rise*lobe,a+t*2*Math.PI/count);
        });
        pieces.push(radial(count,0,rod(trim,arc,(trim===rib?1.28:2.7)*gauge)));
        // Bind a contrasting rolled edge with fine wires. Allow room for
        // three full collars, the ribs and the studs in the copy budget.
        if(trim!==rib && i===0 && count<=24)for(const side of [-1,1]){
            const edge=arc.map(([x,y,z])=>[x,y+side*2.53*gauge,z]);
            pieces.push(radial(count,0,rod(rib,edge,Math.max(.002,.58*gauge))));
        }
    }
    if(beads){
        const d=3.3*gauge;
        pieces.push(radial(count,0,oval(beads,path[rows.indexOf(band)],[d,d,d])));
    }
    return pieces;
}

// One cambered blade between exact 3D sockets. Share sample positions
// between all three inlays and their four metal seams. Omit a pane for openwork.
function vane(finishes,root,tip,width,{trim="gold",normal,bend=0,bow=0,twist=0,skew=0,radius=Math.max(.003,Math.min(.018,.03*width))}={}) {
    if(typeof finishes!=="string" && !(Array.isArray(finishes) && finishes.length===2 &&
        [...finishes].every(t=>t===null || typeof t==="string")))
        throw Error('vane takes finish names first. Try vane(["prism","opal"],[0,0,0],[1,.4,.1],.32,{trim:"gold"}). Use a numeric width.');
    if(!projectionPoint(root,3)||!projectionPoint(tip,3)||!projectionPoint(normal??[0,0,1],3)||
        ![width,bend,bow,twist,skew,radius].every(Number.isFinite)||
        width<6*radius||radius<.002||Math.abs(twist)>180||Math.abs(skew)>.9)
        throw Error("Use XYZ endpoints, width ≥6 radii, radius ≥.002, twist ±180° and skew ±.9.");
    const unit=a=>{
        const length=Math.hypot(...a);
        if(length<.001)throw Error("Separate vane endpoints and choose a normal across its length.");
        return a.map(v=>v/length);
    };
    const cross=(a,b)=>a.map((_,i)=>a[(i+1)%3]*b[(i+2)%3]-a[(i+2)%3]*b[(i+1)%3]);
    const delta=tip.map((v,k)=>v-root[k]),axis=unit(delta);
    const x=unit(cross(axis,normal??(Math.abs(axis[2])>.95?[0,1,0]:[0,0,1])));
    const z=cross(x,axis);
    const rows=grid(6,18,(u,t)=>{
        const arch=Math.sin(Math.PI*t),a=twist*t*Math.PI/180;
        const span=radius+(.5*width-radius)*Math.pow(arch,.68)*(1+skew*(2*t-1));
        const seam=.82-.39*Math.pow(arch,6);
        const f=[-1,-seam,-seam*.5,0,seam*.5,seam,1][Math.round(6*u)];
        const d=span*f,h=span*.26*(1-f*f);
        const side=bend*arch+d*Math.cos(a)-h*Math.sin(a);
        const rise=bow*arch+d*Math.sin(a)+h*Math.cos(a);
        return root.map((v,k)=>v+t*delta[k]+side*x[k]+rise*z[k]);
    });
    const [core,rim=core]=Array.isArray(finishes)?finishes:[finishes];
    const parts=[];
    for(const [finish,lo,hi] of [[rim,0,1],[core,1,5],[rim,5,6]]) {
        if(finish!=null)parts.push(sheet(finish,rows.map(row=>row.slice(lo,hi+1)),Math.min(.15,radius)));
    }
    for(const i of [0,1,5,6])parts.push(rod(trim,rows.map(row=>row[i]),radius));
    for(const p of [root,tip])parts.push(oval(trim,p,[5*radius,5*radius,5*radius]));
    return parts;
}

// Map the default XY dial into the plane perpendicular to the axle.
// Native turn profiles start on Y. Sheets and spokes use a Z axis.
function gearPlane(axis) {
    if(!projectionPoint(axis,3))throw Error("Use an XYZ axle.");
    const norm=Math.hypot(...axis);
    if(!Number.isFinite(norm)||norm<.0001)throw Error("Use a nonzero XYZ axle.");
    const normal=axis.map(x=>x/norm);
    const [x,y,z]=normal,yaw=Math.atan2(x,z),up=Math.hypot(x,z);
    const c=Math.cos(yaw),s=Math.sin(yaw);
    return {normal,x:[c,0,-s],y:[-y*s,up,-y*c],angles:[Math.atan2(up,y)*180/Math.PI,yaw*180/Math.PI,0]};
}

// For planar paths, keep the first radius in the plane across the
// native frame's switch to a Z basis near the X axis.
function dialSweep(finish,rows,at,angles) {
    const [a,b]=rows,dx=b[0]-a[0],dy=b[1]-a[1];
    const flip=Math.abs(dx)>.95*Math.hypot(dx,dy);
    return sweep(finish,flip?rows.map(([x,y,z,w,d])=>[x,y,z,d,w]):rows,at,angles);
}

// Mirror the tread, inset rim and stepped hub across the same axle centre.
function wheel(finish,at,r,{width,axis=[1,0,0],spokes=5,rim,trim="brass"}={}) {
    const material=typeof finish==="string"&&finish.split("#")[0];
    const wood=material==="wood",rubber=["rubber","ink","leather"].includes(material);
    if(width===undefined)width=Math.max(.02,(wood ? .26 : .62)*r);
    if(rim===undefined)rim=wood ? "brass" : "metal";
    if(!projectionPoint(at,3)||!Number.isFinite(r)||r<.04||r>4||
        !Number.isFinite(width)||width<.02||width>6||
        !Number.isInteger(spokes)||(spokes!==0&&(spokes<3||spokes>16)))
        throw Error("Use a wheel centre, radius .04–4 m, width .02–6 m and 0 or 3–16 spokes.");
    const {angles}=gearPlane(axis),face=[angles[0]-90,angles[1],0],h=width/2;
    const round=v=>Math.round(v*1e6)/1e6;
    const band=(paint,side)=>{
        const rows=side.map(([d,z])=>[round(d*r),round(-z*h)]);
        rows.push(...rows.slice().reverse().map(([d,z])=>[d,-z]));
        if(rows[0][0])rows.push(rows[0]);
        return turn(paint,rows,at,angles);
    };
    // A narrow metal tyre binds a wooden felloe. Rubber has a rounded
    // shoulder and drainage grooves. A hard roller has a flat bearing face.
    const tread=wood ? [[.68,.5],[.72,.8],[.77,.84],[.82,.76],[.9,.76],[.945,.7]] :
        rubber ? [[.66,.81],[.7,.95],[.79,1],[.87,.98],[.96,.85],[.995,.7],
            [1,.54],[.969,.5],[1,.46],[1,.2],[.969,.16],[1,.12]] :
        [[.66,.82],[.7,.9],[.85,.9],[.88,.98],[.96,.98],[1,.87],[1,.78],[.976,.75],[1,.72]];
    const parts=[
        band(finish==="rubber" ? "ink#25252B" : finish,tread),
        band(rim,wood ? [[.9,.69],[.93,.89],[.97,.9],[1,.77]] :
            [[.56,.61],[.59,.88],[.63,.96],[.69,.95],[.71,.88],[.68,.75]]),
        band(rim,[[0,.93],[.13,.93],[.16,.87],[.17,.64],[.215,.5],[.22,.32]]),
        band(trim,[[0,.988],[.078,.98],[.112,.95],[.116,.89]]),
        box("ink",at,[.12*r,Math.max(.002,.029*r),width],.001,face)
    ];
    const reach=wood ? .71 : .59,web=wood ? finish : rim;
    if(!spokes)parts.push(band(web,[[.18,.49],[.29,.33],[.46,.32],[reach,.57]]));
    for(let i=0;i<spokes;i++) {
        const a=2*Math.PI*i/spokes,curve=wood ? 0 : .19;
        const row=(d,b,w,z)=>[d*r*Math.cos(a+b),d*r*Math.sin(a+b),0,
            Math.max(.002,w*r*Math.min(1,8/spokes)),Math.max(.002,z*h)].map(round);
        parts.push(dialSweep(web,[row(.16,0,.078,.41),row(.65*reach,.74*curve,.048,.25),
            row(reach,curve,.082,.42)],at,face));
    }
    return parts;
}

// Short 20 degree involute teeth. Give each flank .004 modules of
// clearance and sink the root slightly into the turned rim.
function gear(finish,at,r,teeth=18,{axis=[0,0,1],angle=0,trim="gold#FFE08A",inset="metal#125468"}={}) {
    if(!projectionPoint(at,3)||!(Number.isFinite(r)&&r>=.08&&r<=4)||
        !Number.isInteger(teeth)||teeth<12||teeth>24||!Number.isFinite(angle))
        throw Error("Use a gear centre, pitch radius .08–4, 12–24 teeth and an angle in degrees.");
    const {angles}=gearPlane(axis),face=[angles[0]-90,angles[1],0];
    // Leave the native .15 sheet-thickness limit intact on large wheels.
    const m=2*r/teeth,h=Math.min(.085,.68*m),root=r-.95*m,inside=root-.165*r;
    const lathe=(material,rows)=>turn(material,rows,at,angles);
    const parts=[
        lathe(finish,[[inside,-h],[root-.015*r,-h],[root,-.82*h],[root,.82*h],
            [root-.015*r,h],[inside,h],[inside-.015*r,.8*h],[inside-.015*r,-.8*h],[inside,-h]]),
        lathe(inset,[[inside+.035*r,-1.03*h],[inside+.085*r,-1.03*h],
            [inside+.085*r,1.03*h],[inside+.035*r,1.03*h],[inside+.035*r,-1.03*h]]),
        lathe(trim,[[0,-1.76*h],[.18*r,-1.76*h],[.19*r,-1.5*h],[.18*r,-h],[.25*r,-.9*h],
            [.25*r,.9*h],[.18*r,h],[.19*r,1.5*h],[.18*r,1.76*h],[0,1.76*h]]),
        lathe(inset,[[0,-2.3*h],[.09*r,-2.2*h],[.145*r,-1.72*h],[.145*r,1.72*h],[.09*r,2.2*h],[0,2.3*h]]),
        lathe(finish,[[0,-2.49*h],[.046*r,-2.43*h],[.062*r,-2.23*h],[.062*r,2.23*h],[.046*r,2.43*h],[0,2.49*h]])
    ];
    const polar=(a,d,z=0)=>[d*Math.cos(a),d*Math.sin(a),z];
    const alpha=20*Math.PI/180,base=r*Math.cos(alpha);
    const half=Math.PI/(2*teeth)+Math.tan(alpha)-alpha-.004*m/r;
    const phase=(angle%360)*Math.PI/180;
    for(let i=0;i<teeth;i++) {
        const a=phase+2*Math.PI*i/teeth;
        const rows=grid(1,8,(u,t)=>{
            const d=root-.08*m+1.82*m*t;
            const b=Math.acos(Math.min(1,base/d));
            return polar(a+(2*u-1)*(half+b-Math.tan(b)),d);
        });
        parts.push(sheet(finish,rows,1.73*h,at,face));
    }
    const arms=teeth<16?4:6;
    for(let i=0;i<arms;i++) {
        const a=phase+2*Math.PI*i/arms;
        const spine=samples(5,t=>[...polar(a+.32*(1-t*t),.16*r+t*(inside-.125*r)),
            r*(.045+.045*(2*t-1)**2),h*.72]);
        parts.push(dialSweep(finish,spine,at,face));
        parts.push(sweep(trim,[-1,1].map(s=>[...polar(a,inside+.06*r,s*1.22*h),.032*r]),at,face));
    }
    return parts;
}

// A logarithmic coil grows by the same factor as its cross section.
// The sweep is planar in XY before placement. Use its actual section
// tangents for the fitted ferrules and the two raised edge wires.
function volute(finish,at,radius,{turns=1.85,end=-65,width=.48,depth=1.4,ribs=16,trim="gold",echo,angles,flare=0,coat=finish}={}) {
    if(!projectionPoint(at,3)||![radius,turns,end,width,depth].every(Number.isFinite)||
        radius<.12||radius>4||Math.abs(turns)<.3||Math.abs(turns)>2.25||
        width<.1||width>.65||depth<.25||depth>2.5||!Number.isInteger(ribs)||ribs<0||ribs>28)
        throw Error("Use a centre, radius .12–4, ±.3–2.25 turns, end degrees, width .1–.65, depth .25–2.5, 0–28 ribs.");
    if(!Number.isFinite(flare)||flare<0||flare>.65||flare&&(ribs<4||ribs>22))
        throw Error("For flared plates, use flare up to .65 and 4–22 ribs.");
    if(angles!==undefined&&(!projectionPoint(angles,3)||angles.some(a=>Math.abs(a)>360)))
        throw Error("Use optional XYZ angles in degrees within ±360.");
    // Whole subdivisions keep the requested ribs evenly spaced, including
    // both end rings. Each ring coincides with an exact section of the skin.
    const intervals=flare?1:Math.max(1,ribs-1),stride=Math.floor(27/intervals);
    const n=1+stride*intervals;
    const slope=Math.atanh(width)/Math.PI,hand=Math.sign(turns);
    const quantize=v=>Math.round(v*1e5)/1e5;
    const section=t=>{
        const a=(end%360)*Math.PI/180-2*Math.PI*t*hand;
        const r=radius*Math.exp(-2*Math.PI*t*slope);
        return [r*Math.cos(a),r*Math.sin(a),0,r*width,r*width*depth];
    };
    const rows=samples(n,t=>section((1-t)*Math.abs(turns)));
    const dir=i=>{
        const a=rows[i],b=rows[i+1],dx=b[0]-a[0],dy=b[1]-a[1],len=Math.hypot(dx,dy);
        if(len<.0021)throw Error("Increase the radius or reduce the turn count.");
        return [dx/len,dy/len];
    };
    if(Math.min(...rows[0].slice(3))<.0021)throw Error("Widen the innermost turn.");
    const frames=rows.map(([x,y,,w,d],i)=>{
        const a=dir(Math.max(0,i-1)),b=dir(Math.min(i,n-2)),dx=a[0]+b[0],dy=a[1]+b[1];
        const scale=Math.sign(turns)*w/Math.hypot(dx,dy);
        return angle=>[x+scale*dy*Math.cos(angle),y-scale*dx*Math.cos(angle),d*Math.sin(angle)]
            .map(quantize);
    });
    const parts=[dialSweep(finish,rows,at,angles)];
    // Sheath the outside turn in overlapping, flared plates. The lip is
    // swept forward at the crest and rolls back into the skin at each side.
    const step=Math.min(1,Math.abs(turns))/Math.max(1,ribs);
    // Each later plate is a scaled rotation of the first. Do the
    // expensive curvature work once, then quantize after placement.
    const plate=flare&&samples(5,v=>samples(19,u=>{
        const a=(u-.5)*4.36,c=Math.cos(a);
        const [x,y,,,d]=section((1.08-1.16*v-.35*c-.105*Math.cos(3*a))*step);
        const h=1-Math.abs(2*u-1)**6;
        const scale=.954+h*(.083*Math.sin(Math.PI*v)+v*flare*(.7+.52*c));
        const k=width*scale*c/Math.hypot(1,slope);
        return [x+k*(x+hand*slope*y),y+k*(y-hand*slope*x),d*scale*Math.sin(a)];
    }));
    for(let j=0;j<ribs;j++) {
        if(flare) {
            const a=-2*Math.PI*j*step,shrink=Math.exp(a*slope);
            const c=shrink*Math.cos(a),s=shrink*hand*Math.sin(a);
            const lip=plate.map(row=>row.map(p=>[
                quantize(c*p[0]-s*p[1]),quantize(s*p[0]+c*p[1]),quantize(shrink*p[2])]));
            const gauge=Math.max(.002,radius*width*shrink*.028);
            parts.push(sheet(coat,lip,gauge*.86,at,angles),
                {...rod(trim,lip.at(-1),gauge),at,angles});
            continue;
        }
        const i=n-1-j*stride;
        const gauge=Math.max(.002,rows[i][3]*(j?.037:.093));
        const path=samples(25,t=>frames[i](t*2*Math.PI));
        parts.push({...rod(trim,path,gauge),at,angles});
    }
    if(echo)for(const side of [-1,1]) {
        const line=frames.map((p,i)=>[...p(side*.87),Math.max(.002,.044*rows[i][3])]);
        parts.push(sweep(echo===true?trim:echo,line,at,angles));
    }
    return parts;
}

// Tensioned or sagging wires between actual supports. Each support lists
// left and right tips; their separation can vary across a harp, rail or sail.
function lace(finish,bars,count,{radius=.005,rail="brass",sag=0,pins=false,gauge=Math.max(.009,2.6*radius)}={}) {
    if(!Number.isInteger(count)||count<2||count>24||!Number.isFinite(radius)||radius<.002||radius>.18||
       !Number.isFinite(gauge)||gauge<.002||gauge>.4||!Number.isFinite(sag)||Math.abs(sag)>1||
       !Array.isArray(bars)||bars.length<2||bars.length>7)
        throw Error("lace needs 2–7 support pairs, 2–24 strings, radius .002–.18 and sag between -1 and 1.");
    const span=(a,b)=>Math.hypot(...a.map((x,i)=>x-b[i]));
    const mix=(a,b,t)=>a.map((x,i)=>x+(b[i]-x)*t);
    const parts=[];
    for(const pair of bars){
        if(!Array.isArray(pair)||pair.length!==2||!projectionPoint(pair[0],3)||!projectionPoint(pair[1],3)||
           span(...pair)<2*radius*(count-1))
            throw Error("Specify each bar with two XYZ ends, left then right, wide enough to space the strings.");
        if(rail)parts.push(rod(rail,pair,gauge));
    }
    const steps=sag===0?1:Math.floor(27/(bars.length-1));
    for(let i=0;i<count;i++){
        const at=bars.map(([a,b])=>mix(a,b,i/(count-1)));
        const path=[at[0]];
        for(let j=1;j<at.length;j++){
            if(span(at[j-1],at[j])<.002*steps)throw Error("Space the supports further apart.");
            for(let k=1;k<=steps;k++){
                const t=k/steps,p=k===steps?at[j]:mix(at[j-1],at[j],t);
                p[1]-=sag*4*t*(1-t);
                path.push(p);
            }
        }
        parts.push(rod(finish,path,radius));
        if(pins)for(const p of [at[0],at[at.length-1]])
            parts.push(oval(pins===true?rail||finish:pins,p,Array(3).fill(gauge*2.4)));
    }
    return parts;
}

// An XY outline with a shallow arched table, back and separate edge band.
// Widths are half spans, depths are full centre thicknesses. +Z faces out.
function shell(finish,profile,{depth=.12,crown=.28,trim="gold",binding,inlay,gauge,at=[0,0,0],angles}={}) {
    if(!Array.isArray(profile)||profile.length<2||profile.length>10||
        !Number.isFinite(depth)||depth<.012||depth>2||!Number.isFinite(crown)||crown<0||crown>.7||
        !projectionPoint(at,3)||at.some(v=>Math.abs(v)>7)||
        angles!==undefined&&(!projectionPoint(angles,3)||angles.some(v=>Math.abs(v)>360)))
        throw Error("Use 2–10 rows, depth .012–2, crown 0–.7, XYZ position and optional angles within ±360.");
    const n=profile.length-1;
    const keys=Array.from(profile,(row,i)=>{
        if(!projectionPoint(row,2)&&!projectionPoint(row,3))
            throw Error("Use [halfWidth,y,optionalDepth] rows.");
        const [w,y,d=depth]=row;
        const tip=w===0&&(i===0||i===n);
        if(!tip&&w<.004||w>5||Math.abs(y)>7||
            i&&y-profile[i-1][1]<.012-1e-9||d<.012||d>2)
            throw Error("Use half-width .004–5 (zero only at tips), rising y at least .012 apart, depth .012–2.");
        if(i){
            const [a,b,c=depth]=profile[i-1],rise=y-b;
            if(Math.abs(d-c)>1.5*rise+1e-9||Math.abs(w-a)>12*rise+1e-9)
                throw Error("Raise y by at least 1/12 of the width change and 2/3 of the depth change.");
        }
        // Keep a small flat beneath the rolled lip instead of a collapsed cell.
        return [w||.004,y,d];
    });
    const span=Math.max(...keys.map(p=>p[0])),thin=Math.min(...keys.map(p=>p[2]));
    if(gauge===undefined)gauge=Math.max(.002,Math.min(.022,span*.034,thin*.16));
    if(!Number.isFinite(gauge)||gauge<.002||gauge>Math.min(span/4,thin/4,.1))
        throw Error("Give the outline width and depth at least four times the trim radius (minimum .002).");
    const [insert,lo,hi]=Array.isArray(inlay)?inlay:[inlay,0,.72];
    if(Array.isArray(inlay)&&inlay.length!==3||
        ![finish,trim,binding===undefined?finish:binding,inlay===undefined?finish:insert].every(s=>typeof s==="string"&&s.trim())||
        ![lo,hi].every(Number.isFinite)||lo<0||lo>0&&lo<.08||hi-lo<.08-1e-9||hi>.9)
        throw Error("Use a finish or [finish,inner,outer] for inlay. Inner is zero or ≥.08, outer at least .08 farther and ≤.9.");
    // Interpolate each coordinate monotonically. All surfaces and their
    // seams share these stations, including the original control rows.
    const steps=n===1?1:Math.min(6,Math.floor(18/n)),rows=[];
    const slope=(i,k)=>{
        const diff=j=>keys[j+1][k]-keys[j][k];
        const a=diff(Math.max(0,i-1)),b=diff(Math.min(i,n-1));
        return a*b>0?2*a*b/(a+b):0;
    };
    for(let i=0;i<n;i++)for(let j=0;j<steps;j++){
        const t=j/steps,s=1-t;
        rows.push(keys[i].map((v,k)=>v+(keys[i+1][k]-v)*t*t*(3-2*t)+
            t*s*(s*slope(i,k)-t*slope(i+1,k))));
    }
    rows.push(keys[n]);
    const round=v=>Math.round(v*1e4)/1e4;
    const f=lo||hi/2,cols=[-1,-hi,-f,0,f,hi,1];
    // One parabola across the whole outline. The crown falls away
    // quadratically at a waist, so the end doesn't pinch into a fold.
    let curve=Math.min(thin*crown/(2*span),.18);
    for(let i=1;i<rows.length;i++){
        const [a,b]=rows[i-1],[x,y]=rows[i];
        if(x!==a)curve=Math.min(curve,.36*(y-b)/Math.abs(x-a));
    }
    curve/=span;
    // Flatten relief below two rounding steps to keep tiny tips level.
    const front=rows.map(([w,y,d])=>cols.map(u=>{
        const x=w*u;
        return [round(x),round(y),Math.round(1e5*(d/2-(curve*w*w<.00002?0:curve*x*x)))/1e5];
    }));
    const back=front.map(row=>row.map(([x,y,z])=>[x,y,-z]));
    const parts=[],last=front.length-1;
    const panel=(paint,grid)=>parts.push(sheet(paint,grid,.001,at,angles));
    const line=(paint,path,r)=>parts.push({...rod(paint,path,r),at,angles});
    panel(finish,back);
    for(const i of [0,last])panel(binding??finish,[back[i],front[i]]);
    // The native sheet averages tangents at interior rows. Break at
    // sharp corners where this would turn a normal inside out.
    let start=0;
    for(let j=1;j<=last;j++){
        if(j<last){
            const [a,b,c]=rows.slice(j-1,j+2);
            if((b[0]-a[0])*(c[0]-b[0])+(b[1]-a[1])*(c[1]-b[1])>0)continue;
        }
        for(const i of [0,6])panel(binding??finish,front.slice(start,j+1).map((row,k)=>[back[start+k][i],row[i]]));
        start=j;
    }
    // Meet halfway across both caps, with one shared segment either side
    // of the centre. Native tubes have open ends.
    for(const face of [front,back])for(const s of [-1,1]){
        const cap=i=>[-1,0,1,2].map(j=>face[i][3+s*j]);
        line(trim,[...cap(0),...face.map(row=>row[3+3*s]),...cap(last).reverse()],gauge);
    }
    const fine=Math.max(.002,gauge*.45);
    if(binding)for(const i of [0,6]){
        const t=.38;
        line(binding,front.map(row=>row[i].map((v,k)=>round(v+t*(row[i?5:1][k]-v)))),fine);
    }
    // Inlays replace the corresponding front panels. No coincident skins.
    const cuts=!insert?[0,6]:lo?[0,1,2,4,5,6]:[0,1,5,6];
    for(let i=1;i<cuts.length;i++){
        const a=cuts[i-1],b=cuts[i];
        panel(i%2?finish:insert,front.map(row=>row.slice(a,b+1)));
        if(b<6)line(trim,front.map(row=>row[b]),fine);
    }
    // 10 base parts, ≤10 decorative parts and two per sharp interior row.
    return parts;
}
