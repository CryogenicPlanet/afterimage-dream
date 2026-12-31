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
    look:vec4f,      // particle spacing, substep count, spring ceiling, rest seconds
    lift:array<vec4f,5>,     // floating bodies: centre, radius
    source:array<vec4f,6>,   // springs: centre, radius
    count:vec4u,     // particles, capsules, slabs, springs
    capsules:array<Capsule,16>,
    slabs:array<Slab,32>,
}
const LOOSE=0.; const FIGURE=1.; const LIFTED=2.;
// pos.w is the share of a whole drop, 0 for one that has yet to rise.
// vel.w is its share of wine.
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
@group(0) @binding(11) var<storage,read_write> puddle:array<atomic<u32>>;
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
const FIXED:f32=262144.;
const PUDDLE:f32=512.;
const PUDDLE_SPAN:f32=12.8;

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
    if p.w<=0. {return;}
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
    let j=unpack4xU8(t.joints)+vec4u(frame*42u);
    let w=unpack4x8unorm(t.weights);
    let m=bones[j.x]*w.x+bones[j.y]*w.y+bones[j.z]*w.z+bones[j.w]*w.w;
    return (m*vec4f(t.rest,1.)).xyz/max(.001,w.x+w.y+w.z+w.w);
}
fn turned(t:Target,n:vec3f)->vec3f {
    let j=unpack4xU8(t.joints)+vec4u(42u);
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
// A ribbon leaves its spring, clears the heads of the guests and winds into the
// figure at the height it is about to fill.
fn ribbon(origin:vec4f,k:u32,to:vec3f,u:f32)->vec3f {
    let turn=f32(k)*2.399+1.1*to.y;
    let out=vec3f(cos(turn),0.,sin(turn));
    let side=vec3f(-out.z,0.,out.x);
    let far=length(origin.xz);
    let a=origin.xyz;
    let d=vec3f(to.x,to.y,to.z)*vec3f(.6,1.,.6)+out*.36;
    let rise=min(1.9,.7+.35*far);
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
    let k=min(i%max(1u,s.count.w),s.count.w-1u);
    let origin=s.source[k];
    let birth=t.rank*2.5+.35*seed;
    let span=.95+.16*length(origin.xz);
    let up=age-birth;
    if p.w<=0. {
        if form==LOOSE || up<0. || up>span+.5 || v.w<0. {return;}
        let r=origin.w*sqrt(seed2);
        let q=6.2831853*seed3;
        p=vec4f(origin.xyz+vec3f(r*cos(q),.02*seed,r*sin(q)),1.);
        v=vec4f((ribbon(origin,k,t.rest,.02)-origin.xyz)/(.02*span)*.35,select(0.,1.,seed<origin.y*.24 && origin.y>.3));
        affine[i]=Affine(vec4f(0.),vec4f(0.),vec4f(0.));
    }
    // Wine is soon lost in that much water.
    v.w=max(0.,v.w-s.step.w*.20);

    if form==FIGURE {
        let now=skinned(t,1u);
        let was=skinned(t,0u);
        let u=up/span;
        let n=turned(t,unfold(t.normal));
        // Slow swells run down the body and never quite repeat.
        let swell=sin(t.rest.y*31.+age*7.3+4.*t.rest.x+3.*sin(t.rest.z*17.+age*1.9));
        let body=now+n*(.0035*swell*(1.-saturate(t.depth*30.)));
        if u<1. && up>=0. {
            let q=6.2831853*(seed2+2.2*u);
            let w=(.018+.045*sqrt(seed3))*(1.-.45*smoothstep(.5,1.,u));
            let c=ribbon(origin,k,t.rest,u);
            let ahead=ribbon(origin,k,t.rest,u+.02);
            let axis=normalize(ahead-c+vec3f(0.,1e-5,0.));
            let e=normalize(cross(axis,vec3f(.31,.02,.95)));
            let g=cross(axis,e);
            let o=(e*cos(q)+g*sin(q))*w;
            let arrive=smoothstep(.78,1.,u);
            a.at=mix(c+o,body,arrive);
            a.v=(ahead-c)/(.02*span);
            a.pull=mix(9.,14.,arrive);
            a.hold=1.;
        } else {
            // After a fall the water is called back from wherever it lies,
            // the hem first, and climbs through her own skirts.
            let late=since-t.rank*1.5*step(1.,age-since)-.25*seed;
            let called=smoothstep(0.,.9,late);
            a.at=body;
            a.v=(now-was)/s.step.w;
            a.pull=mix(0.,16.,called);
            a.hold=called;
            // Fingers, elbows and chin let go of a drop now and then. It is
            // caught again before it is lost.
            let j=unpack4xU8(t.joints).x;
            let tips=(j>=8u && j<=14u) || (j>=18u && j<=24u);
            let loose=select(.018,.16,tips);
            if late>1.6 && seed<loose {
                let beat=fract(age/(2.1+2.4*seed3)+seed2);
                if beat<.24 {a.pull=0.;a.hold=0.;}
                else if beat<.5 {a.pull=mix(2.,16.,(beat-.24)/.26);}
            }
        }
    } else if form==LIFTED {
        // Weightless. Each body draws in what has strayed outside its own
        // volume and otherwise leaves the water to its surface tension.
        let c=s.lift[i%5u];
        let d=p.xyz-c.xyz;
        let r=length(d);
        let rise=smoothstep(0.,1.1,min(since,up)-.6*seed);
        a.at=c.xyz+d*min(1.,c.w/max(r,.001));
        a.pull=2.6*rise;
        a.hold=mix(.55,1.,rise)*step(.0001,rise);
        a.v=vec3f(-d.z,0.,d.x)*.22*rise;
    } else {
        // Puddles soak away and dry, the thinnest film first.
        let dry=s.look.w+13.*seed;
        if since>dry {p.w=max(0.,p.w-s.step.w*.5);}
        if p.w<=0. {v.w=-1.;}
    }
    let cell=vec2i(floor((p.xz/PUDDLE_SPAN+.5)*PUDDLE));
    if p.y<1.1*s.step.y && all(cell>=vec2i(1)) && all(cell<vec2i(i32(PUDDLE)-1)) {
        atomicAdd(&puddle[u32(cell.x)+u32(cell.y)*u32(PUDDLE)],u32(256.*p.w));
    }
    pos[i]=p; vel[i]=v; aims[i]=a;
}

// How much water has gathered around each point of her surface.
@group(0) @binding(14) var<storage,read> surface:array<Target>;
@compute @workgroup_size(64) fn fill(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=arrayLength(&surface) {return;}
    let t=surface[id.x];
    let p=skinned(t,1u)-turned(t,unfold(t.normal))*.4*t.depth;
    let g=p*s.step.z;
    let b=vec3i(floor(g)); let r=g-vec3f(b);
    var rho=0.;
    for(var k=0u;k<8u;k++) {
        let o=vec3i(vec3u(k&1u,(k>>1u)&1u,k>>2u));
        let w=mix(1.-r,r,vec3f(o));
        rho+=w.x*w.y*w.z*mass_at(b+o);
    }
    let full=smoothstep(.16,.62,rho/s.water.x)*select(0.,1.,s.form.x==FIGURE);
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
    var rho=0.; var heavy=vec3f(0.);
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
        }
    }}
    let g=4.*inv;
    let normal=-heavy/max(rho,1e-4);
    affine[i]=Affine(vec4f(bx*g,normal.x),vec4f(by*g,normal.y),vec4f(bz*g,normal.z));
    density[i]=rho/s.water.x;

    let a=aims_in[i];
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
