// Weakly compressible water by the material point method (MLS-MPM, quadratic
// weights, APIC transfer). Particles carry the water. A sparse grid of 4x4x4
// blocks, claimed again every tick, carries the forces, so the cost follows the
// wetted volume wherever it wanders. All lengths are metres and all positions
// are relative to the spot on the floor where the figure first stands.
struct Capsule { a:vec4f, b:vec4f, v:vec4f }      // radius in a.w, velocity
struct Slab { lo:vec4f, hi:vec4f }
struct Sim {
    step:vec4f,      // substep, cell, 1/cell, tick
    water:vec4f,     // rest density in particles per cell, c^2, viscosity, cohesion
    form:vec4f,      // form, seconds in it, seconds since the first drop, gravity
    look:vec4f,      // particle spacing, surface tension, spring ceiling, rest seconds
    lift:array<vec4f,5>,     // floating bodies: centre, radius
    source:array<vec4f,6>,   // springs: centre, radius
    lamp:vec4f,      // where the light comes from, metres of water per drop on one floor cell
    feet:vec4f,      // where she stands on the floor, how far she has seeped, how wet
    count:vec4u,     // particles, capsules, slabs, springs
    capsules:array<Capsule,16>,
    slabs:array<Slab,32>,
}
const LOOSE=0.; const FIGURE=1.; const LIFTED=2.;
// pos.w is the share of a whole drop, 0 for one that has yet to rise.
// vel.w is its share of wine.
// The depth is negative in her hair.
struct Target { rest:vec3f, joints:u32, weights:u32, normal:u32, rank:f32, depth:f32 }
struct Aim { at:vec3f, pull:f32, v:vec3f, hold:f32 }
struct Affine { x:vec4f, y:vec4f, z:vec4f }       // C by rows, surface normal in w
struct Plan { x:atomic<u32>, y:u32, z:u32, n:atomic<u32> }

@group(0) @binding(0) var<uniform> s:Sim;
@group(0) @binding(1) var<storage,read_write> pos:array<vec4f>;
@group(0) @binding(2) var<storage,read_write> vel:array<vec4f>;
@group(0) @binding(3) var<storage,read_write> affine:array<Affine>;
@group(0) @binding(4) var<storage,read_write> aims:array<Aim>;
@group(0) @binding(5) var<storage,read> targets:array<Target>;
@group(0) @binding(6) var<storage,read> bones:array<mat4x4f>;
@group(0) @binding(7) var<storage,read_write> claims:array<atomic<u32>>;
@group(0) @binding(8) var<storage,read_write> blocks:array<u32>;
@group(0) @binding(9) var<storage,read_write> plan:Plan;
@group(0) @binding(10) var<storage,read_write> cells:array<atomic<i32>>;
// On the floor below: drops that lie there in the low half, drops that stand in
// the light in the high half.
@group(0) @binding(11) var<storage,read_write> puddle:array<atomic<u32>>;
// Ripple height and speed, thickness of the film, then the stain it leaves in
// thousandths plus the share of light held back.
@group(0) @binding(16) var<storage,read_write> pool:array<vec4f>;
@group(0) @binding(36) var<storage,read> pool_in:array<vec4f>;
@group(0) @binding(12) var<storage,read_write> filled:array<f32>;
@group(0) @binding(15) var<storage,read_write> density:array<f32>; // over rest
@group(0) @binding(13) var<uniform> sub:vec4f;    // index and share of the tick left
// The same buffers in the passes that only read them.
@group(0) @binding(21) var<storage,read> pos_in:array<vec4f>;
@group(0) @binding(22) var<storage,read> vel_in:array<vec4f>;
@group(0) @binding(23) var<storage,read> affine_in:array<Affine>;
@group(0) @binding(24) var<storage,read> aims_in:array<Aim>;
@group(0) @binding(27) var<storage,read> claims_in:array<u32>;
@group(0) @binding(28) var<storage,read> blocks_in:array<u32>;
@group(0) @binding(30) var<storage,read> cells_in:array<vec4i>;
@group(0) @binding(35) var<storage,read> density_in:array<f32>;

const BLOCKS:u32=12288u;
// The pull on a drop that still falls as rain. It meets no other water, and so
// many scattered drops would fill every block of the grid.
const RAIN:f32=8.;
const FIXED:f32=262144.;
const PUDDLE:i32=512;
const PUDDLE_CELL:f32=.02;

fn hash(n:u32)->f32 {
    var x=n*747796405u+2891336453u;
    x=((x>>((x>>28u)+4u))^x)*277803737u;
    return f32((x>>22u)^x)*(1./4294967296.);
}
fn slot(b:vec3i)->u32 {
    let u=vec3u(b)&vec3u(127u,63u,127u);
    return u.x|(u.y<<7u)|(u.z<<13u);
}
fn pack_block(b:vec3i)->u32 {
    let u=vec3u(b+vec3i(1024,256,1024));
    return (u.x&2047u)|((u.y&1023u)<<11u)|((u.z&2047u)<<21u);
}
fn unpack_block(p:u32)->vec3i {
    return vec3i(vec3u(p&2047u,(p>>11u)&1023u,p>>21u))-vec3i(1024,256,1024);
}
fn weights(fx:vec3f)->array<vec3f,3> {
    let a=1.5-fx; let b=fx-1.; let c=fx-.5;
    return array<vec3f,3>(.5*a*a,.75-b*b,.5*c*c);
}

// --- once per tick -------------------------------------------------------

// Claim every block that a drop can touch before the tick is over.
@compute @workgroup_size(64) fn mark(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=s.count.x {return;}
    let p=pos_in[id.x];
    if p.w<=0. || aims_in[id.x].pull==RAIN {return;}
    let run=vel_in[id.x].xyz*s.step.w;
    let pad=1.6*s.step.y;
    let lo=vec3i(floor((p.xyz-pad+min(run,vec3f(0.)))*s.step.z*.25));
    let hi=min(lo+2,vec3i(floor((p.xyz+pad+max(run,vec3f(0.)))*s.step.z*.25)));
    for(var z=lo.z;z<=hi.z;z++) {for(var y=lo.y;y<=hi.y;y++) {for(var x=lo.x;x<=hi.x;x++) {
        let b=vec3i(x,y,z);
        let at=slot(b);
        // Most drops find their block taken. A plain load is much cheaper.
        var won=false;
        while !won && atomicLoad(&claims[at])==0u {
            won=atomicCompareExchangeWeak(&claims[at],0u,0xffffffffu).exchanged;
        }
        if !won {continue;}
        let n=atomicAdd(&plan.n,1u);
        if n>=BLOCKS {continue;}
        blocks[n]=pack_block(b);
        atomicStore(&claims[at],n+1u);
        atomicMax(&plan.x,n+1u);
    }}}
}

fn skinned(t:Target,frame:u32)->vec3f {
    let j=unpack4xU8(t.joints)+vec4u(frame*46u);
    let w=unpack4x8unorm(t.weights);
    let m=bones[j.x]*w.x+bones[j.y]*w.y+bones[j.z]*w.z+bones[j.w]*w.w;
    return (m*vec4f(t.rest,1.)).xyz/max(.001,w.x+w.y+w.z+w.w);
}
fn turned(t:Target,n:vec3f)->vec3f {
    let j=unpack4xU8(t.joints)+vec4u(46u);
    let w=unpack4x8unorm(t.weights);
    let m=bones[j.x]*w.x+bones[j.y]*w.y+bones[j.z]*w.z+bones[j.w]*w.w;
    return normalize((m*vec4f(n,0.)).xyz);
}
fn unfold(n:u32)->vec3f {
    let e=unpack2x16snorm(n);
    var v=vec3f(e.x,e.y,1.-abs(e.x)-abs(e.y));
    let t=saturate(-v.z);
    v.x+=select(t,-t,v.x>=0.);
    v.y+=select(t,-t,v.y>=0.);
    return normalize(v);
}
// Springs this high are the rain. It falls to her, wide at first.
fn raining(origin:vec4f)->f32 {return step(3.,origin.y);}
// A ribbon leaves its spring, clears the heads of the guests and winds into the
// figure at the height it is about to fill.
fn ribbon(origin:vec4f,k:u32,to:vec3f,u:f32)->vec3f {
    let turn=f32(k)*2.399+1.1*to.y;
    let out=vec3f(cos(turn),0.,sin(turn));
    let side=vec3f(-out.z,0.,out.x);
    let far=length(origin.xz);
    let a=origin.xyz;
    let d=vec3f(to.x,to.y,to.z)*vec3f(.6,1.,.6)+out*.36;
    let rise=mix(min(1.9,.7+.35*far),-1.7,raining(origin));
    let b=a+vec3f(0.,rise,0.)-vec3f(a.x,0.,a.z)*.10;
    let c=d-side*min(1.7,.6+far*.28)+out*.35+vec3f(0.,.55+.18*far*step(1.,far),0.);
    let t=clamp(u,0.,1.); let q=1.-t;
    let base=q*q*q*a+3.*q*q*t*b+3.*q*t*t*c+t*t*t*d;
    return base+side*(.10*sin(9.*t+f32(k)))*t*q*4.;
}

@compute @workgroup_size(64) fn aim(@builtin(global_invocation_id) id:vec3u) {
    let i=id.x;
    if i>=s.count.x {return;}
    var p=pos[i];
    var v=vel[i];
    let t=targets[i];
    let seed=hash(i*3u);
    let seed2=hash(i*3u+1u);
    let seed3=hash(i*3u+2u);
    let form=s.form.x; let since=s.form.y; let age=s.form.z;
    var a=Aim(p.xyz,0.,vec3f(0.),0.);

    // Everything rises once. The lowest part of her fills first.
    let k=min(u32(hash(i*3u+90001u)*f32(s.count.w)),s.count.w-1u);
    let origin=s.source[k];
    let birth=t.rank*2.5+.35*seed;
    let span=.95+.16*length(origin.xz);
    let up=age-birth;
    // A late replay after the beat buffer wraps (or after a figure swap) has no
    // early ticks left; seat unborn, undried drops directly into the live shape.
    let late_born=p.w<=0. && form!=LOOSE && up>span+.5 && v.w>=0.;
    if p.w<=0. && !late_born {
        if form==LOOSE || up<0. || v.w<0. {return;}
        let r=origin.w*sqrt(seed2);
        let q=6.2831853*seed3;
        p=vec4f(origin.xyz+vec3f(r*cos(q),.02*seed,r*sin(q)),1.);
        v=vec4f((ribbon(origin,k,t.rest,.02)-origin.xyz)/(.02*span)*.35,select(0.,1.,seed<origin.y*.24 && origin.y>.3 && origin.y<3.));
        affine[i]=Affine(vec4f(0.),vec4f(0.),vec4f(0.));
    }
    // Wine is soon lost in that much water.
    v.w=max(0.,v.w-s.step.w*.20);

    if form!=LOOSE {
        // Where it belongs, how that place moves and the way in from outside.
        var home:vec3f; var drift:vec3f; var gate:vec3f; var stray=1.;
        if form==FIGURE {
            let now=skinned(t,1u);
            // Slow swells run down the body and never quite repeat.
            let swell=sin(t.rest.y*31.+age*7.3+4.*t.rest.x+3.*sin(t.rest.z*17.+age*1.9));
            home=now+turned(t,unfold(t.normal))*(.0035*swell*(1.-saturate(abs(t.depth)*30.)));
            drift=(now-skinned(t,0u))/s.step.w;
            gate=t.rest;
            if late_born {
                p=vec4f(home,1.);
                v=vec4f(drift,0.);
                affine[i]=Affine(vec4f(0.),vec4f(0.),vec4f(0.));
            }
        } else {
            // A few beads keep circling each of the floating bodies.
            let part=f32(i)/f32(s.count.x);
            let which=u32(step(.36,part)+step(.60,part)+step(.78,part)+step(.91,part));
            let c=s.lift[which];
            if late_born {
                let zs=2.*seed2-1.;
                let qs=6.2831853*seed3;
                let rs=sqrt(max(0.,1.-zs*zs));
                let os=vec3f(rs*cos(qs),zs,rs*sin(qs));
                p=vec4f(c.xyz+os*(c.w*.72*pow(max(seed,1e-6),.3333333)),1.);
                v=vec4f(vec3f(-os.z,0.,os.x)*.10,0.);
                affine[i]=Affine(vec4f(0.),vec4f(0.),vec4f(0.));
            }
            let d=p.xyz-c.xyz;
            let d2=dot(d,d);
            let o=select(vec3f(0.,1.,0.),d*inverseSqrt(max(d2,1e-6)),d2>1e-6);
            // Only strays are drawn in. The rest is left to its own pressure.
            let bead=step(.9975,seed);
            let edge=c.w*ring(o,which,age)*mix(1.04,1.5+1.1*seed2,bead);
            stray=max(bead,smoothstep(.86,1.,length(d)/edge));
            home=c.xyz+o*edge*mix(.72,1.,bead);
            drift=vec3f(-o.z,0.,o.x)*(.10+.25*bead);
            gate=c.xyz;
        }
        let u=up/span;
        if u<1. && up>=0. {
            let q=6.2831853*(seed2+2.2*u);
            let w=(.018+.045*sqrt(seed3))*(1.-.45*smoothstep(.5,1.,u))
                *(1.+11.*raining(origin)*(1.-smoothstep(0.,.75,u)));
            let c=ribbon(origin,k,gate,u);
            let ahead=ribbon(origin,k,gate,u+.02);
            let axis=normalize(ahead-c+vec3f(0.,1e-5,0.));
            let e=normalize(cross(axis,vec3f(.31,.02,.95)));
            let g=cross(axis,e);
            let o=(e*cos(q)+g*sin(q))*w;
            let arrive=smoothstep(.78,1.,u);
            a.at=mix(c+o,home,arrive);
            a.v=(ahead-c)/(.02*span);
            a.pull=mix(select(9.,RAIN,raining(origin)>0.),14.,arrive);
            a.hold=1.;
        } else {
            // After a fall the water is called back from wherever it lies,
            // the hem first, and climbs through her own skirts.
            let late=since-t.rank*1.5*step(1.,age-since)-.25*seed;
            let called=smoothstep(0.,.9,late);
            a.at=home;
            a.v=drift;
            a.pull=called*select(11.*stray,16.,form==FIGURE);
            a.hold=called;
            // Hair and hem are the loosest of her. They follow a little late.
            let trail=select(0.,1.,form==FIGURE)*max((1.-smoothstep(.1,.75,t.rest.y)),select(0.,1.,t.depth<0.));
            a.v*=1.-.30*trail;
            a.pull*=1.-.35*trail;
            // Fingers and hem let go of a drop now and then, the rest of her
            // hardly ever. It is caught again before it is lost.
            let j=unpack4xU8(t.joints).x;
            let tips=(j>=8u && j<=14u) || (j>=18u && j<=24u);
            let loose=select(.004,.16,tips)+.10*(1.-smoothstep(.05,.30,t.rest.y));
            if form==FIGURE && late>1.6 && seed<loose {
                let beat=fract(age/(2.1+2.4*seed3)+seed2);
                if beat<.24 {a.pull=0.;a.hold=0.;}
                else if beat<.5 {a.pull=mix(2.,16.,(beat-.24)/.26);}
            }
        }
    } else {
        // Puddles soak away and dry, the thinnest film first.
        let dry=s.look.w+13.*seed;
        if since>dry {p.w=max(0.,p.w-s.step.w*.5);}
        if p.w<=0. {v.w=-1.;}
    }
    if p.y<1.1*s.step.y {drip(p.xz,u32(64.*p.w));}
    if p.y>.04 && p.y<s.lamp.y-.3 {
        drip(p.xz+(p.xz-s.lamp.xz)*p.y/(s.lamp.y-p.y),8u<<16u);
    }
    pos[i]=p; vel[i]=v; aims[i]=a;
}

fn drip(at:vec2f,share:u32) {
    let cell=vec2i(floor(at/PUDDLE_CELL))+PUDDLE/2;
    if any(cell<vec2i(1)) || any(cell>=vec2i(PUDDLE-1)) {return;}
    atomicAdd(&puddle[cell.x+cell.y*PUDDLE],share);
}
// The floor remembers. Drops merge into a film that carries ripples, thins,
// and leaves the stone and the wool dark for a while.
@compute @workgroup_size(8,8) fn soak(@builtin(global_invocation_id) id:vec3u) {
    let c=vec2i(id.xy);
    let at=c.x+c.y*PUDDLE;
    let got=atomicExchange(&puddle[at],0u);
    if any(c<vec2i(1)) || any(c>=vec2i(PUDDLE-1)) {return;}
    let own=pool_in[at];
    let l=pool_in[at-1]; let r=pool_in[at+1]; let u=pool_in[at-PUDDLE]; let d=pool_in[at+PUDDLE];
    let near=(l+r+u+d)*.25;
    // Keep the explicit puddle wave equation strictly within its CFL bound
    // even when the MPM solver runs at a coarser calm-standing cadence.
    let dt=min(s.step.w,0.0167);
    let fallen=f32(got&0xffffu)/64.*s.lamp.w;
    var film=mix(own.z,near.z,.16);
    let more=min(fallen,.012)-film;
    film+=more*select(0.,min(1.,14.*dt),more>0.);
    film=max(0.,film-film*dt*.11-.00002*dt);
    // She never stops running, so a puddle spreads round her feet, and drops
    // fall into it.
    var struck=0.;
    if s.feet.w>0. {
        let q=(vec2f(c)-f32(PUDDLE/2)+.5)*PUDDLE_CELL-s.feet.xy;
        let a=atan2(q.y,q.x);
        let rim=s.feet.z*(1.+.13*sin(a*3.+1.)+.08*sin(a*7.+2.6)+.04*sin(a*13.));
        film=max(film,s.feet.w*(1.-smoothstep(.55*rim,rim,length(q))));
        let beat=u32(s.form.z*7.);
        let spot=s.feet.z*.85*sqrt(hash(beat*2u+7u))*vec2f(cos(f32(beat)*2.4),sin(f32(beat)*2.4));
        struck=exp(-dot(q-spot,q-spot)/.0011)*(1.-smoothstep(0.,.25,fract(s.form.z*7.)));
    }
    // A quick falling drop starts a ring. The rim of the film sends it back.
    var v=own.y+dt*(.10/(PUDDLE_CELL*PUDDLE_CELL)*4.*(near.x-own.x)-1.9*own.y)+clamp(more,-.004,.004)*1.1*step(.0001,fallen)-struck*7.*dt;
    var h=(own.x+v*dt)*smoothstep(.00004,.00030,film);
    if film<.00004 {v=0.;}
    let old=floor(own.w); let around=(floor(l.w)+floor(r.w)+floor(u.w)+floor(d.w))*.25;
    let stain=clamp(max(mix(old,around,.02)-1000.*dt/75.,1000.*smoothstep(.00003,.0003,film)),0.,1000.);
    let held=1.-exp(-f32(got>>16u)*.0052);
    let shade=mix(mix(fract(own.w),fract(near.w),.55),held,.34);
    pool[at]=vec4f(clamp(h,-.02,.02),clamp(v,-1.,1.),film,floor(stain)+min(shade,.99));
}

// How much water has gathered around each point of the surface that is drawn.
@group(0) @binding(14) var<storage,read> surface:array<Target>;
@compute @workgroup_size(64) fn fill(@builtin(global_invocation_id) id:vec3u) {
    var p:vec3f;
    if s.form.x==LIFTED {
        let which=id.x/GLOBE;
        if which>=5u {return;}
        let o=toward(id.x%GLOBE);
        p=s.lift[which].xyz+o*s.lift[which].w*ring(o,which,s.form.z)*.86;
    } else {
        if id.x>=arrayLength(&surface) {return;}
        let t=surface[id.x];
        p=skinned(t,1u)-turned(t,unfold(t.normal))*.4*t.depth;
    }
    let g=p*s.step.z;
    let b=vec3i(floor(g)); let r=g-vec3f(b);
    var rho=0.;
    for(var k=0u;k<8u;k++) {
        let o=vec3i(vec3u(k&1u,(k>>1u)&1u,k>>2u));
        let w=mix(1.-r,r,vec3f(o));
        rho+=w.x*w.y*w.z*mass_at(b+o);
    }
    let full=smoothstep(.16,.62,rho/s.water.x)*select(0.,1.,s.form.x!=LOOSE);
    let old=filled[id.x];
    filled[id.x]=old+(full-old)*(1.-exp(-s.step.w*select(24.,7.,full>old)));
}
fn mass_at(n:vec3i)->f32 {
    let at=claims_in[slot(n>>vec3u(2u))];
    if at==0u || at>BLOCKS {return 0.;}
    let l=vec3u(n&vec3i(3));
    return f32(cells_in[(at-1u)*64u+l.x+4u*l.y+16u*l.z].w)/FIXED;
}

// --- every substep -------------------------------------------------------

@compute @workgroup_size(64) fn wipe(@builtin(global_invocation_id) id:vec3u) {
    let at=id.x*4u;
    atomicStore(&cells[at],0);
    atomicStore(&cells[at+1u],0);
    atomicStore(&cells[at+2u],0);
    atomicStore(&cells[at+3u],0);
}

// The eight blocks around a drop's stencil. Look each of them up once.
struct Stencil { base:vec3i, fx:vec3f, at:array<u32,8>, cut:vec3i }
fn stencil(p:vec3f)->Stencil {
    let g=p*s.step.z;
    let base=vec3i(floor(g-.5));
    var out:Stencil;
    out.base=base;
    out.fx=g-vec3f(base);
    let lo=base>>vec3u(2u);
    let hi=(base+2)>>vec3u(2u);
    out.cut=lo;
    for(var k=0u;k<8u;k++) {
        let pick=vec3<bool>((k&1u)!=0u,(k&2u)!=0u,(k&4u)!=0u);
        if any(pick & (hi==lo)) {continue;}
        out.at[k]=claims_in[slot(select(lo,hi,pick))];
    }
    return out;
}
fn cell(st:ptr<function,Stencil>,n:vec3i)->u32 {
    let far=vec3u((n>>vec3u(2u))!=(*st).cut);
    let b=(*st).at[far.x+2u*far.y+4u*far.z];
    if b==0u || b>BLOCKS {return 0xffffffffu;}
    let l=vec3u(n&vec3i(3));
    return (b-1u)*64u+l.x+4u*l.y+16u*l.z;
}

@compute @workgroup_size(64) fn scatter(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=s.count.x {return;}
    let p=pos_in[id.x];
    if p.w<=0. {return;}
    let v=vel_in[id.x].xyz;
    let c=affine_in[id.x];
    var st=stencil(p.xyz);
    let w=weights(st.fx);
    let dt=s.step.x; let inv=s.step.z; let dx=s.step.y;
    // Stiffened equation of state. Slight suction below the rest density
    // draws a thread together, but never tears the solver apart.
    let ratio=max(.05,density_in[id.x]);
    let pressure=clamp(s.water.y/3.*(ratio*ratio*ratio-1.)/ratio,-s.water.w,s.water.y*2.);
    let k=4.*inv*inv*dt;
    var q=mat3x3f(c.x.xyz,c.y.xyz,c.z.xyz);          // rows of C as columns
    let shear=s.water.z*k;
    let strain=q+transpose(q);
    q=q-strain*shear;
    q[0].x+=k*pressure; q[1].y+=k*pressure; q[2].z+=k*pressure;
    for(var z=0;z<3;z++) {for(var y=0;y<3;y++) {
        let wzy=w[z].z*w[y].y*p.w*FIXED;
        for(var x=0;x<3;x++) {
            let o=vec3i(x,y,z);
            let at=cell(&st,st.base+o);
            if at==0xffffffffu {continue;}
            let m=wzy*w[x].x;
            let d=(vec3f(o)-st.fx)*dx;
            let mv=vec4i(vec4f(m*(v+d*q),m));
            atomicAdd(&cells[at*4u],mv.x);
            atomicAdd(&cells[at*4u+1u],mv.y);
            atomicAdd(&cells[at*4u+2u],mv.z);
            atomicAdd(&cells[at*4u+3u],mv.w);
        }
    }}
}

@compute @workgroup_size(64) fn settle(@builtin(workgroup_id) group:vec3u,@builtin(local_invocation_index) li:u32) {
    let at=(group.x*64u+li)*4u;
    let m=f32(atomicLoad(&cells[at+3u]));
    if m<=0. {return;}
    var v=vec3f(vec3i(atomicLoad(&cells[at]),atomicLoad(&cells[at+1u]),atomicLoad(&cells[at+2u])))/m;
    let b=unpack_block(blocks_in[group.x]);
    let n=b*4+vec3i(vec3u(li&3u,(li>>2u)&3u,li>>4u));
    let p=vec3f(n)*s.step.y;
    let dt=s.step.x;
    if n.y<=0 {
        v.y=max(v.y,0.);
        v=vec3f(v.x,v.y,v.z)*vec3f(exp(-1.1*dt),1.,exp(-1.1*dt));
    }
    for(var i=0u;i<s.count.z;i++) {
        let lo=s.slabs[i].lo.xyz; let hi=s.slabs[i].hi.xyz;
        if any(p<lo) || any(p>hi) {continue;}
        // Leave by the nearest face. Only motion into the solid is stopped.
        let a=p-lo; let c=hi-p;
        let near=min(a,c);
        if near.y<=near.x && near.y<=near.z {
            v.y=select(min(v.y,0.),max(v.y,0.),c.y<a.y);
        } else if near.x<near.z {
            v.x=select(min(v.x,0.),max(v.x,0.),c.x<a.x);
        } else {
            v.z=select(min(v.z,0.),max(v.z,0.),c.z<a.z);
        }
    }
    for(var i=0u;i<s.count.y;i++) {
        let c=s.capsules[i];
        let ab=c.b.xyz-c.a.xyz;
        let h=saturate(dot(p-c.a.xyz,ab)/max(1e-6,dot(ab,ab)));
        let d=p-c.a.xyz-ab*h;
        let r=length(d);
        if r>=c.a.w {continue;}
        let o=d/max(r,1e-4);
        let into=dot(v-c.v.xyz,o);
        if into<0. {v-=o*into;}
    }
    let fast=.9*s.step.y/dt;
    v*=min(1.,fast/max(length(v),1e-6));
    atomicStore(&cells[at],i32(v.x*FIXED));
    atomicStore(&cells[at+1u],i32(v.y*FIXED));
    atomicStore(&cells[at+2u],i32(v.z*FIXED));
}

@compute @workgroup_size(64) fn gather(@builtin(global_invocation_id) id:vec3u) {
    let i=id.x;
    if i>=s.count.x {return;}
    var p=pos[i];
    if p.w<=0. {return;}
    var st=stencil(p.xyz);
    let w=weights(st.fx);
    let dt=s.step.x; let dx=s.step.y; let inv=s.step.z;
    var v=vec3f(0.); var bx=vec3f(0.); var by=vec3f(0.); var bz=vec3f(0.);
    var rho=0.; var heavy=vec3f(0.); var met=0.;
    for(var z=0;z<3;z++) {for(var y=0;y<3;y++) {
        let wzy=w[z].z*w[y].y;
        for(var x=0;x<3;x++) {
            let o=vec3i(x,y,z);
            let at=cell(&st,st.base+o);
            if at==0xffffffffu {continue;}
            let c=vec4f(cells_in[at])/FIXED;
            let k=wzy*w[x].x;
            let d=vec3f(o)-st.fx;
            let kv=k*c.xyz;
            v+=kv;
            bx+=kv.x*d; by+=kv.y*d; bz+=kv.z*d;
            rho+=k*c.w;
            heavy+=k*c.w*d;
            met+=k;
        }
    }}
    let a=aims_in[i];
    // Where the grid has no room a drop flies on as it was.
    if a.pull==RAIN {v=vec3f(0.); bx=v; by=v; bz=v; heavy=v; rho=0.; met=0.;}
    v+=(1.-met)*vel[i].xyz;
    let g=4.*inv;
    let normal=-heavy/max(rho,1e-4);
    affine[i]=Affine(vec4f(bx*g,normal.x),vec4f(by*g,normal.y),vec4f(bz*g,normal.z));
    density[i]=rho/s.water.x;

    // Threads that thin in the air break into beads. The grid cannot part drops
    // that share a cell, so each one there goes its own way.
    if s.form.x==LOOSE && p.y>2.*dx {
        let lone=1.-smoothstep(.14,.42,rho/s.water.x);
        let own=vec3f(hash(i*11u+1u),hash(i*11u+2u),hash(i*11u+3u))-.5;
        v=mix(v,vel[i].xyz+own*9.*dt,lone*.8);
    }
    // The outermost drops are drawn in, which rounds a body and mends its edge.
    v-=normal*smoothstep(.04,.30,length(normal))*s.look.y*dt;

    if a.pull>0. {
        // Critically damped, taken implicitly so that it never overshoots.
        // The ceiling lets a splash win against the memory of a shape.
        let left=sub.y*s.step.w;
        let to=a.at-a.v*left;
        let kk=a.pull*a.pull; let c=2.*a.pull;
        var dv=(kk*(to-p.xyz-v*dt)+c*(a.v-v))*dt/(1.+c*dt+kk*dt*dt);
        dv*=min(1.,s.look.z*dt/max(length(dv),1e-6));
        v+=dv;
    }
    v.y-=s.form.w*(1.-a.hold)*dt;
    if p.y<1.3*dx && a.hold<.5 {
        // Stone and wool grip the lowest layer, some of it for good.
        let grip=hash(i*7u+3u);
        let slow=exp(-dt*mix(.7,17.,grip*grip));
        v=vec3f(v.x*slow,v.y,v.z*slow);
    }
    p=vec4f(p.xyz+v*dt,p.w);
    let floor_y=.18*dx;
    if p.y<floor_y {p.y=floor_y;v.y=max(0.,v.y);}
    for(var k=0u;k<s.count.z;k++) {
        let lo=s.slabs[k].lo.xyz; let hi=s.slabs[k].hi.xyz;
        if any(p.xyz<lo) || any(p.xyz>hi) {continue;}
        let near=min(p.xyz-lo,hi-p.xyz);
        if near.y<=near.x && near.y<=near.z && hi.y-p.y<p.y-lo.y {p.y=hi.y;v.y=max(0.,v.y);}
    }
    pos[i]=p;
    vel[i]=vec4f(v,vel[i].w);
}
