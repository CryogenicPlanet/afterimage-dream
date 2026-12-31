// The far country, baked once. Uplift and running water carve the ranges on a
// log-polar grid around the hotel, where every cell covers the same angle.
// Snow then slides off whatever is too steep to hold it. The panorama keeps
// normals, ground cover, distance and the height of the surrounding horizon,
// so sky.wgsl can light it for any sun, haze or palette without a new bake.
const tau=6.283185307;
const NEAR=3.;                  // km to the first row of the grid
const SPAN=2.994331;            // ln(far/near), 61/128 of a turn
const COLUMNS=8192u;
const ROWS=1952u;
const OUTLINE=32768u;
struct Plan { size:vec2u, coarse:vec2u }
struct Ground { height:f32, water:f32, exit:f32, snow:f32 }
@group(0) @binding(0) var<uniform> plan:Plan;
@group(0) @binding(1) var<storage,read> before:array<vec4f>; // km, km², neighbour, km
@group(0) @binding(2) var<storage,read_write> after:array<vec4f>;
@group(0) @binding(3) var<storage,read_write> crust:array<vec4f>; // uplift, hardness, bedding, floor
@group(0) @binding(4) var<storage,read_write> reach:array<f32>;   // highest slope so far along each ray
@group(0) @binding(5) var atlas:texture_storage_2d<rgba8unorm,write>;

fn rand(p:vec2f)->f32 {
    var s=fract(vec3f(p.xyx)*vec3f(.1031,.1099,.1371));
    s+=dot(s,s.yzx+33.33);
    return fract((s.x+s.y)*s.z);
}
fn noise(p:vec2f)->f32 {
    let i=floor(p);let f=fract(p);let t=f*f*(3.-2.*f);
    return mix(mix(rand(i),rand(i+vec2f(1,0)),t.x),mix(rand(i+vec2f(0,1)),rand(i+1.),t.x),t.y);
}
fn fbm(p:vec2f,octaves:i32)->f32 {
    var u=p+31.7;
    var sum=0.;
    var gain=.5;
    for(var i=0;i<octaves;i++){
        sum+=(noise(u)-.5)*gain;
        u=mat2x2f(1.595,-1.215,1.215,1.595)*u+46.7;
        gain*=.5;
    }
    return sum;
}

// ---- Uplift and erosion

const AROUND=array<vec2i,8>(vec2i(1,0),vec2i(1,1),vec2i(0,1),vec2i(-1,1),
                            vec2i(-1,0),vec2i(-1,-1),vec2i(0,-1),vec2i(1,-1));
fn range_km(v:f32)->f32 {return NEAR*exp(v*SPAN);}
fn heading(u:f32)->vec2f {let a=(u-.5)*tau;return vec2f(sin(a),-cos(a));}

// Kilometres outside the nearest valley floor. The main valley leaves to the
// left of the moon and winds back between overlapping spurs.
fn valley(p:vec2f)->f32 {
    let arms=array<vec4f,4>( // bearing, meander, phase, final half width
        vec4f(-.31,1.9,.4,.55),vec4f(1.42,1.5,2.1,.45),vec4f(3.42,1.7,3.6,.6),vec4f(-1.51,1.4,5.2,.5));
    var d=1e3;
    for(var i=0;i<4;i++) {
        let a=arms[i];
        let along=vec2f(sin(a.x),-cos(a.x));
        let s=max(0.,dot(p,along));
        let bend=a.y*sin(s*.27+a.z)*smoothstep(3.,14.,s)+.35*sin(s*.8+a.z)*smoothstep(4.,9.,s);
        let t=dot(p,vec2f(-along.y,along.x))-bend;
        let width=mix(2.3,a.w,smoothstep(2.,17.,s));
        d=min(d,length(vec2f(t,min(0.,dot(p,along))))-width);
    }
    return d;
}
fn bedrock(p:vec2f)->vec4f {
    let peaks=array<vec4f,9>( // bearing, km, radius, strength
        vec4f(.60,10.8,2.7,1.25),vec4f(.93,14.5,3.2,.8),vec4f(-.83,10.5,2.9,1.15),vec4f(.09,21.,4.4,1.1),
        vec4f(-.62,24.,5.,.9),vec4f(2.05,10.5,3.,1.1),vec4f(2.75,13.,3.,1.2),vec4f(-2.2,11.,3.2,1.2),
        vec4f(-1.18,17.,4.2,1.));
    let wall=valley(p+.8*vec2f(fbm(p*.4,3),fbm(p*.4+9.,3)));
    var mass=.55+1.5*fbm(p*.085+3.,2)+.9*fbm(p*.27+17.,3);
    for(var i=0;i<9;i++) {
        let k=peaks[i];
        let d=(p-k.y*vec2f(sin(k.x),-cos(k.x)))/k.z;
        mass+=.75*k.w*exp(-dot(d,d));
    }
    let r=length(p);
    let uplift=smoothstep(-.1,4.2,wall)*max(.14,mass)*mix(.86,1.45,smoothstep(7.,30.,r));
    let hard=saturate(.5+1.5*fbm(p*.31+51.,3)+1.1*fbm(p*2.3+7.,5));
    let bed=dot(p,vec2f(.071,-.043))+.55*fbm(p*.19+80.,4);
    let base=.004*r+.03*smoothstep(-1.5,0.,wall);
    return vec4f(select(uplift,0.,wall<0.),hard,bed,base);
}
fn cell_at(id:vec2u)->u32 {return id.y*plan.size.x+id.x;}
fn seat(id:vec2u)->vec2f {
    let v=(f32(id.y)+.5)/f32(plan.size.y);
    return range_km(v)*heading((f32(id.x)+.5)/f32(plan.size.x));
}
@compute @workgroup_size(8,8) fn uplift(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy>=plan.size) {return;}
    let rock=bedrock(seat(id.xy));
    crust[cell_at(id.xy)]=rock;
    after[cell_at(id.xy)]=vec4f(rock.w+rock.x*(.3+.2*rand(vec2f(id.xy))),0.,8.,0.);
}
fn wrapped(x:i32,width:u32)->u32 {return u32(x+i32(width))%width;}
fn coarse(q:vec2i)->vec4f {
    return before[u32(clamp(q.y,0,i32(plan.coarse.y)-1))*plan.coarse.x+wrapped(q.x,plan.coarse.x)];
}
// Double the grid. A little roughness lets the next generation of gullies
// find their own way down.
@compute @workgroup_size(8,8) fn refine(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy>=plan.size) {return;}
    let p=seat(id.xy);
    let rock=bedrock(p);
    crust[cell_at(id.xy)]=rock;
    let q=(vec2f(id.xy)+.5)*vec2f(plan.coarse)/vec2f(plan.size)-.5;
    let b=vec2i(floor(q));
    let t=fract(q);
    let c=mix(mix(coarse(b),coarse(b+vec2i(1,0)),t.x),mix(coarse(b+vec2i(0,1)),coarse(b+1),t.x),t.y);
    let size=length(p)*tau/f32(plan.size.x);
    let rough=(rand(vec2f(id.xy)+.37)-.5)*size*.55*smoothstep(0.,.1,rock.x);
    after[cell_at(id.xy)]=vec4f(c.x+rough,c.y,8.,0.);
}
// One step of dh/dt = uplift - k sqrt(area) slope, implicit towards the
// steepest neighbour, with a limit on the slope each bed can hold.
@compute @workgroup_size(8,8) fn carve(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy>=plan.size) {return;}
    let at=cell_at(id.xy);
    let rock=crust[at];
    let here=before[at];
    let size=length(seat(id.xy))*tau/f32(plan.size.x);
    var water=size*size;
    var exit=8.;
    var steep=0.;
    var low=here.x;
    var run=size;
    for(var k=0;k<8;k++) {
        let y=i32(id.y)+AROUND[k].y;
        if y<0 || y>=i32(plan.size.y) {continue;}
        let n=before[u32(y)*plan.size.x+wrapped(i32(id.x)+AROUND[k].x,plan.size.x)];
        let far=size*select(1.,1.41421,(k&1)==1);
        let s=(here.x-n.x)/far;
        if s>steep {steep=s;low=n.x;run=far;exit=f32(k);}
        if i32(n.z)==(k+4)%8 {water+=n.y;}
    }
    if rock.x<=0. {
        after[at]=vec4f(rock.w,water,exit,0.);
        return;
    }
    // Hard beds stand as walls over ledges of softer rock.
    let bed=here.x*2.6+rock.z*4.;
    let band=smoothstep(.28,.5,abs(fract(bed)-.5)*2.)*smoothstep(.5,1.2,here.x);
    let k=select(0.,2.6*pow(max(water,0.),.42)*(1.35-.75*rock.y)*(1.15-.5*band)/run,exit<8.);
    let dt=.05;
    var h=(here.x+dt*(rock.x+k*low))/(1.+dt*k);
    let hold=mix(.5,1.15,rock.y)+smoothstep(.45,1.5,here.x)*(.25+1.7*band*rock.y*rock.y);
    if exit<8. {h=min(h,low+hold*run);}
    after[at]=vec4f(max(h,rock.w),water,exit,0.);
}
// Snow falls above a wandering line, thinner on exposed ribs.
@compute @workgroup_size(8,8) fn snowfall(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy>=plan.size) {return;}
    let at=cell_at(id.xy);
    let here=before[at];
    let p=seat(id.xy);
    var mean=0.;
    for(var k=0;k<8;k++) {
        let y=u32(clamp(i32(id.y)+AROUND[k].y*2,0,i32(plan.size.y)-1));
        mean+=before[y*plan.size.x+wrapped(i32(id.x)+AROUND[k].x*2,plan.size.x)].x*.125;
    }
    let size=length(p)*tau/f32(plan.size.x);
    let hollow=(mean-here.x)/size;
    let line=1.05+.5*fbm(p*.7,4);
    let depth=smoothstep(line,line+.75,here.x)*saturate(.62+1.1*hollow);
    after[at]=vec4f(here.xyz,depth*(.012+.55*size));
}
// Avalanches. Whatever stands above its angle of rest moves to the neighbour
// below, and the total never changes.
@compute @workgroup_size(8,8) fn settle(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy>=plan.size) {return;}
    let at=cell_at(id.xy);
    let here=before[at];
    let size=length(seat(id.xy))*tau/f32(plan.size.x);
    var snow=here.w;
    for(var k=0;k<8;k++) {
        let y=i32(id.y)+AROUND[k].y;
        if y<0 || y>=i32(plan.size.y) {continue;}
        let n=before[u32(y)*plan.size.x+wrapped(i32(id.x)+AROUND[k].x,plan.size.x)];
        let far=size*select(1.,1.41421,(k&1)==1);
        let d=here.x+here.w-n.x-n.w;
        let slip=max(0.,abs(d)-.78*far)*.06;
        snow-=select(-min(slip,n.w*.12),min(slip,here.w*.12),d>0.);
        // Wind evens out the drifts. Without it steep faces come out speckled.
        snow+=.009*(n.w-here.w);
    }
    after[at]=vec4f(here.xyz,max(0.,snow));
}

// ---- Panorama

fn tap(x:i32,y:i32)->vec4f {
    let row=u32(clamp(y,0,i32(plan.size.y)-1));
    return before[row*plan.size.x+wrapped(x,plan.size.x)];
}
fn cubic(t:f32)->vec4f { // Catmull-Rom
    let t2=t*t;let t3=t2*t;
    return .5*vec4f(-t3+2.*t2-t,3.*t3-5.*t2+2.,-3.*t3+4.*t2+t,t3-t2);
}
fn spread(t:f32)->vec4f { // B-spline, for cover that must not ring
    let t2=t*t;let t3=t2*t;
    return vec4f(1.-3.*t+3.*t2-t3,4.-6.*t2+3.*t3,1.+3.*t+3.*t2-3.*t3,t3)/6.;
}
// Total height, snow and drainage at any bearing and distance.
fn terrain(u:f32,v:f32)->vec3f {
    let q=vec2f(u,v)*vec2f(plan.size)-.5;
    let b=vec2i(floor(q));
    let f=fract(q);
    let wx=cubic(f.x);
    let wy=cubic(f.y);
    let sx=spread(f.x);
    let sy=spread(f.y);
    var sum=vec3f(0.);
    for(var j=0;j<4;j++) {
        for(var i=0;i<4;i++) {
            let c=tap(b.x+i-1,b.y+j-1);
            sum+=vec3f(c.x+c.w,0.,log(c.y+1e-6))*(wx[i]*wy[j]);
            sum.y+=c.w*sx[i]*sy[j];
        }
    }
    return sum;
}
fn drop_off(r:f32)->f32 {return r*r/14800.;}
// Crags too small for the grid. Snow buries them.
fn crags(u:f32,v:f32,ground:vec3f)->f32 {
    let r=range_km(v);
    let p=r*heading(u);
    let pitch=r*tau/f32(plan.size.x);
    let q=p/pitch;
    let bare=1.-smoothstep(.0015,.009,ground.y);
    let tall=smoothstep(.55,1.3,ground.x);
    let a=1.-abs(2.*noise(q*.31)-1.);
    let b=1.-abs(2.*noise(q*.73+7.)-1.);
    let c=noise(q*1.9);
    return pitch*bare*tall*(1.05*(a-.5)+.55*(b-.5)+.3*(c-.5));
}
// Streaks along the fall line. Each of four fixed bearings has its own
// pattern, and a slope takes the ones it lies closest to: turning a single
// pattern with the slope would wind it into swirls.
fn streaks(q:vec2f,down:vec2f)->f32 {
    var sum=0.;
    var total=0.;
    for(var k=0;k<4;k++) {
        let a=f32(k)*tau/8.;
        let way=vec2f(cos(a),sin(a));
        let near=pow(abs(dot(way,down)),6.);
        let c=vec2f(dot(q,vec2f(-way.y,way.x)),dot(q,way));
        sum+=near*(noise(c*vec2f(.9,.17)+a*31.)-.5+.7*(noise(c*vec2f(2.1,.4)+a*17.+19.)-.5));
        total+=near;
    }
    return sum/max(total,1e-6);
}
fn slope_to(u:f32,v:f32)->f32 {
    let g=terrain(u,v);
    let r=range_km(v);
    return (g.x+crags(u,v,g)-drop_off(r))/r;
}
@compute @workgroup_size(64) fn sightlines(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=COLUMNS {return;}
    let u=(f32(id.x)+.5)/f32(COLUMNS);
    var top=-1.;
    for(var j=0u;j<ROWS;j++) {
        top=max(top,slope_to(u,(f32(j)+.5)/f32(ROWS)));
        reach[id.x*ROWS+j]=top;
    }
}
struct Hit { v:f32, slope:f32 }
// The highest slope met so far only ever grows, so the first hill in front of
// a ray is a binary search away. A ray over every summit takes the last one,
// which carries the colour of a ridge past its own edge for filtering.
fn first_hit(column:u32,slope:f32)->Hit {
    let base=(column%COLUMNS)*ROWS;
    let aim=min(slope,reach[base+ROWS-1u]-.00002);
    var lo=0u;
    var hi=ROWS-1u;
    for(var i=0;i<11;i++) {
        let mid=(lo+hi)/2u;
        if reach[base+mid]>=aim {hi=mid;} else {lo=mid;}
    }
    let a=reach[base+lo];
    let b=reach[base+hi];
    let t=saturate((aim-a)/max(1e-6,b-a));
    return Hit((f32(lo)+t+.5)/f32(ROWS),aim);
}
const RELIEF=704u;     // rows, from -.04 to .34 in ray height
const SHELTER=352u;
fn ray_slope(y:f32)->f32 {return y/sqrt(1.-y*y);}
struct Face { normal:vec3f, snow:f32, tone:f32, wood:f32, ice:f32, glow:f32 }
fn face(u:f32,v:f32,pixel:vec2f)->Face {
    let r=range_km(v);
    let p=r*heading(u);
    let e=.6/f32(plan.size.x);
    let ev=e*tau/SPAN;
    let g=terrain(u,v);
    let pitch=r*tau*e;
    let east=terrain(u+e,v);
    let west=terrain(u-e,v);
    let back=terrain(u,v+ev);
    let front=terrain(u,v-ev);
    let grade=vec2f(east.x-west.x,back.x-front.x)/(2.*pitch);
    // Ribs and flutes run down the face, finer than the grid.
    let size=r*tau/f32(plan.size.x);
    let steep=length(grade);
    let down=grade/max(steep,.001);
    let flute=streaks(vec2f(u*tau,v*SPAN)*f32(plan.size.x)/tau,down);
    // Rock breaks through the snow along its ribs, and snow holds in the
    // runnels between them.
    let torn=.8*flute+.9*fbm(vec2f(u*tau,v*SPAN)*f32(plan.size.x)/tau*.45,3);
    let held=g.y-size*(.05+.30*smoothstep(.55,1.25,steep))*(.35+1.6*torn);
    let bare=1.-smoothstep(.0008,.0032,held);
    let beds=g.x*(5.+5.*noise(p*.31+4.))+5.*fbm(p*1.7,4)+.5*flute;
    let ledge=fract(beds);
    let stout=smoothstep(.42,.75,rand(vec2f(floor(beds),3.))*.6+.55*noise(p*2.9+floor(beds)*7.));
    let rocky=bare*smoothstep(.45,1.1,steep)*smoothstep(.35,.9,g.x);
    let bump=rocky*(vec2f(-down.y,down.x)*flute*1.3+down*(smoothstep(.1,.3,ledge)-smoothstep(.55,.95,ledge))*.5*stout);
    let n=normalize(vec3f(-(grade+bump),1.)).xzy;
    let curve=(east.x+west.x+back.x+front.x-4.*g.x)/pitch;
    // Snow on ledges and in the runnels between the ribs.
    let dust=smoothstep(.95,1.7,g.x+.5*fbm(p*.9,3))*smoothstep(1.5,.75,steep-.8*flute+.5*(ledge-.5)*stout)*.75;
    let snow=max(1.-bare,dust);
    // Forest up to the tree line, broken by avalanche tracks and pasture.
    let track=smoothstep(-6.2,-3.2,g.z)*smoothstep(.25,.6,steep);
    let glade=fbm(p*1.3+5.,5);
    let line=.92+.35*fbm(p*.8+61.,3);
    let wood=smoothstep(line,line-.28,g.x)*smoothstep(1.25,.8,steep)*(1.-.8*track)
        *smoothstep(-.17,.02,glade+.25*smoothstep(.12,.4,steep)-.1)*smoothstep(.03,.12,g.x+.1*glade);
    let ice=smoothstep(.012,.03,g.y)*smoothstep(.75,.4,steep)*smoothstep(1.25,1.8,g.x);
    // Hamlets on the valley floor and the lower slopes.
    let village=smoothstep(.13,.26,fbm(p*vec2f(.9,1.1)+vec2f(12.,3.),3)+.12*smoothstep(.3,.05,g.x))
        *smoothstep(.55,.25,steep)*smoothstep(.75,.2,g.x);
    let lit=smoothstep(.965-.05*village,1.,rand(pixel+.5))*village;
    let tone=saturate(.5+.55*flute*rocky+.35*(noise(vec2f(g.x*34.,r*.7))-.5)*rocky+.8*fbm(p*3.,3)+.03*curve);
    return Face(n,snow,tone,wood,ice,lit);
}
@compute @workgroup_size(8,8) fn expose(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=COLUMNS || id.y>=RELIEF {return;}
    var a=vec4f(0.);
    var b=vec4f(0.);
    for(var j=0;j<2;j++) {
        let y=-.04+.38*(f32(id.y)+.25+.5*f32(j))/f32(RELIEF);
        for(var i=0;i<3;i++) {
            let column=wrapped(i32(id.x)+i-1,COLUMNS);
            let h=first_hit(column,ray_slope(y));
            let s=face((f32(column)+.5)/f32(COLUMNS),h.v,vec2f(id.xy));
            let w=select(.125,.25,i==1);
            a+=w*vec4f(s.normal.x*.5+.5,.5-s.normal.z*.5,s.snow,s.ice);
            b+=w*vec4f(h.v,s.tone,s.wood,s.glow);
        }
    }
    textureStore(atlas,vec2i(id.xy),a);
    textureStore(atlas,vec2i(i32(id.x),i32(RELIEF+id.y)),b);
}
// Sine of the horizon in eight directions around each point, turned with the
// bearing so that neighbouring columns filter.
@compute @workgroup_size(8,8) fn shelter(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=COLUMNS || id.y>=SHELTER {return;}
    let y=-.04+.38*(f32(id.y)+.5)/f32(SHELTER);
    let h=first_hit(id.x,ray_slope(y));
    let u=(f32(id.x)+.5)/f32(COLUMNS);
    let r=range_km(h.v);
    let p=r*heading(u);
    let g=terrain(u,h.v).x;
    let size=r*tau/f32(plan.size.x);
    let ahead=heading(u);
    var open=array<f32,8>();
    for(var k=0;k<8;k++) {
        let a=f32(k)*tau/8.;
        let way=ahead*cos(a)+vec2f(-ahead.y,ahead.x)*sin(a);
        var top=0.;
        var run=size*1.6;
        for(var i=0;i<20;i++) {
            let q=p+way*run;
            let far=max(NEAR,length(q));
            let at=vec2f(atan2(q.x,-q.y)/tau+.5,log(far/NEAR)/SPAN)*vec2f(plan.size);
            let c=tap(i32(floor(at.x)),i32(floor(at.y)));
            top=max(top,(c.x+c.w-g-size*.35)/run);
            run*=1.33;
        }
        open[k]=top/sqrt(1.+top*top);
    }
    textureStore(atlas,vec2i(i32(id.x),i32(2u*RELIEF+id.y)),vec4f(open[0],open[1],open[2],open[3]));
    textureStore(atlas,vec2i(i32(id.x),i32(2u*RELIEF+SHELTER+id.y)),vec4f(open[4],open[5],open[6],open[7]));
}
fn split(x:f32)->vec2f {
    let k=round(saturate(x)*65535.);
    let hi=floor(k/256.);
    return vec2f(hi,k-hi*256.)/255.;
}
// The outline against the sky is one height per bearing. At sixteen bits and
// a hundredth of a degree it stays sharp through a telephoto lens.
@compute @workgroup_size(64) fn outline(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=OUTLINE/2u {return;}
    var pair=vec2f(0.);
    for(var i=0u;i<2u;i++) {
        let u=(f32(id.x*2u+i)+.5)/f32(OUTLINE);
        var top=0.;
        for(var j=0u;j<ROWS;j+=2u) {
            top=max(top,slope_to(u,(f32(j)+1.)/f32(ROWS)));
        }
        pair[i]=top/sqrt(1.+top*top);
    }
    let texel=vec2i(i32(id.x%COLUMNS),i32(2u*(RELIEF+SHELTER)+id.x/COLUMNS));
    textureStore(atlas,texel,vec4f(split(pair.x*2.),split(pair.y*2.)));
}

// ---- Clouds

const DECK=2u*(RELIEF+SHELTER)+4u;
const CLOUDS=896u;
@group(0) @binding(6) var billows:texture_storage_3d<rgba8unorm,write>;
@group(0) @binding(7) var heaps:texture_3d<f32>;
@group(0) @binding(8) var tiled:sampler;
fn scatter(c:vec3f)->vec3f {
    let q=vec3f(dot(c,vec3f(127.1,311.7,74.7)),dot(c,vec3f(269.5,183.3,246.1)),dot(c,vec3f(113.5,271.9,124.6)));
    return fract(sin(q)*43758.5453);
}
// Round heads packed together: high in the middle of a cell, with a crease
// where two of them meet.
fn heads(p:vec3f,cells:f32)->f32 {
    let q=p*cells;
    let home=floor(q);
    var near=1.;
    for(var k=0;k<27;k++) {
        let c=home+vec3f(f32(k%3)-1.,f32((k/3)%3)-1.,f32(k/9)-1.);
        let wrapped=c-cells*floor(c/cells);
        let d=q-c-scatter(wrapped+cells);
        near=min(near,dot(d,d));
    }
    return 1.-sqrt(near);
}
@compute @workgroup_size(8,8) fn vapour(@builtin(global_invocation_id) at:vec3u) {
    let id=vec3u(at.x,at.y%128u,at.y/128u);
    let p=(vec3f(id)+.5)/128.;
    let broad=.68*heads(p,4.)+.24*heads(p,9.)+.08*heads(p,19.);
    let small=.60*heads(p+.37,11.)+.40*heads(p+.61,25.);
    textureStore(billows,vec3i(id),vec4f(broad,small,0.,1.));
}
// Fair-weather cumulus in a layer from one to THICK above it, in units of the
// height of its base. Flat below, heaped above. Cloud is where this passes
// the threshold that the cover sets.
const THICK=.62;
const CLEAR=.47;
fn cumulus(p:vec2f,z:f32,fine:f32)->f32 {
    let q=p+.5*vec2f(fbm(p*.45+3.,2),fbm(p*.45+41.,2));
    let weather=fbm(q*.27+11.,3);
    let at=vec3f(q,z*THICK);
    let big=textureSampleLevel(heaps,tiled,at/3.3,0.).x-.5;
    let form=-.36*pow(max(z,0.),1.4)-.55*smoothstep(.10,0.,z);
    let body=.625+1.70*weather+form+.56*big;
    // Finer heads only ever carve, hardest along the rim. Adding them would
    // scatter loose puffs around every cloud.
    let rim=saturate(1.-(body-CLEAR)/.17);
    if body<CLEAR-.06 {return body;}
    // The wind shears the finer heads into strands, most of all at the rim.
    let torn=.12*(.25+rim)*vec3f(fbm(q*11.+3.,4),fbm(q*11.+19.,4),fbm(q*11.+37.+4.*z,4));
    let small=textureSampleLevel(heaps,tiled,(at+torn)/1.25+.4,0.).y;
    let shreds=textureSampleLevel(heaps,tiled,(at+torn)*vec3f(1.,.62,1.4)/.71+.2,0.).y;
    let grain=textureSampleLevel(heaps,tiled,(at+torn)/.47+.7,0.).y;
    let carved=body-fine*((.17+.13*rim)*(1.-small)+(.045+.05*rim)*(1.-grain)+.17*rim*rim*(1.-shreds));
    // A head cut loose from the rim has little left in it: a wisp, no ball.
    let worn=carved-.88*max(0.,carved-CLEAR)*(1.-smoothstep(.04,.22,body-CLEAR));
    return mix(body,worn,smoothstep(CLEAR-.06,CLEAR-.02,body));
}
fn dimmed(p:vec2f,z:f32,way:vec3f)->f32 {
    var depth=0.;
    var run=.022;
    for(var i=0;i<6;i++) {
        let q=vec3f(p,z*THICK)+way*run;
        let up=q.z/THICK;
        if up<1. {depth+=max(0.,cumulus(q.xy,max(up,.1),1.)-CLEAR)*run*.8;}
        run*=1.75;
    }
    // Light that has bounced around inside a cloud goes further.
    return .72*exp(-44.*depth)+.28*exp(-7.*depth);
}
@compute @workgroup_size(8,8) fn billow(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=COLUMNS || id.y>=CLOUDS {return;}
    let t=(f32(id.y)+.5)/f32(CLOUDS);
    let h=sin(t*t*tau*.25);
    let ahead=heading((f32(id.x)+.5)/f32(COLUMNS));
    let aside=vec2f(-ahead.y,ahead.x);
    let out=sqrt((1.-h*h)/(h*h+.011));
    let p=ahead*out;
    // The ray climbs through the layer. Its densest point says at which cover
    // it first meets a cloud. Light arrives at the mean depth that the eye sees
    // into it: the first surface alone jumps from one cloud to the next, and
    // cut a jagged line across the deck wherever it did.
    const STEPS=96;
    var mass=0.;
    var seat=0.;
    var weight=0.;
    var through=1.;
    let path=sqrt(1.+out*out)*THICK/f32(STEPS);
    // Heads smaller than a step would show the steps.
    let fine=1.-smoothstep(.014,.055,path);
    for(var i=0;i<STEPS;i++) {
        let z=(f32(i)+.5)/f32(STEPS);
        let c=cumulus(p*(1.+z*THICK),z,fine);
        mass=max(mass,c);
        let passed=exp(-125.*path*.02*log(1.+exp((c-CLEAR)*50.)));
        seat+=through*(1.-passed)*z;
        weight+=through*(1.-passed);
        through*=passed;
    }
    seat/=max(weight,1e-6);
    let at=p*(1.+seat*THICK);
    let ways=array<vec2f,4>(aside,-aside,ahead,-ahead);
    var light=vec4f(0.);
    for(var k=0;k<4;k++) {light[k]=dimmed(at,seat,normalize(vec3f(ways[k],.36)));}
    let above=dimmed(at,seat,vec3f(0.,0.,1.));
    // Ice streaks far above, combed by the wind at that height.
    let q=mat2x2f(.94,.34,-.34,.94)*p;
    let comb=q+.55*vec2f(fbm(q*.5+7.,3),fbm(q*.5+23.,3));
    let veil=smoothstep(-.12,.3,fbm(comb*vec2f(.35,.8)+5.,4));
    let ice=saturate(.5+1.5*fbm(comb*vec2f(.8,6.4),6))*veil;
    let ripple=saturate(.5+fbm(comb*vec2f(4.2,9.6),4)*1.8)*smoothstep(.0,.26,fbm(comb*.6+60.,4));
    textureStore(atlas,vec2i(i32(id.x),i32(DECK+id.y)),vec4f(mass,above,ice,ripple));
    textureStore(atlas,vec2i(i32(id.x),i32(DECK+CLOUDS+id.y)),light);
}
