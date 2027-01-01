// One ray to a lamp and one into the room, for every second pixel both ways.
@group(0) @binding(0) var<uniform> f:Frame;
@group(0) @binding(1) var depth:texture_depth_2d;
@group(0) @binding(2) var stride:texture_2d<f32>;
@group(0) @binding(3) var bounce:texture_3d<f32>;
@group(0) @binding(4) var direct:texture_3d<f32>;
@group(0) @binding(5) var tiles:sampler;
@group(0) @binding(6) var still:acceleration_structure;
@group(0) @binding(7) var live:acceleration_structure;
@group(0) @binding(8) var<storage,read> facets:array<vec2u>;
@group(0) @binding(9) var<storage,read> bodies:array<vec4u>;
struct Bulb { at:vec3f, core:f32, intensity:vec3f, radius:f32, axis:vec3f, pad:f32 }
@group(0) @binding(10) var<storage,read> bulbs:array<Bulb>;
@group(0) @binding(11) var<storage,read> cells:array<array<u32,8>>;
@group(0) @binding(12) var canvas:texture_storage_2d_array<rgba16float,write>;

// 8-point orthogonal Latin hypercube that averages to zero over every 8 frames,
// pure ALU switch to avoid function-local array spills during ray queries.
fn strata8(i:u32)->vec2f {
    switch i {
        case 0u: {return vec2f(.4375,.4375);}
        case 1u: {return vec2f(.6875,.8125);}
        case 2u: {return vec2f(.1875,.6875);}
        case 3u: {return vec2f(.8125,.1875);}
        case 4u: {return vec2f(.3125,.9375);}
        case 5u: {return vec2f(.9375,.5625);}
        case 6u: {return vec2f(.0625,.3125);}
        default: {return vec2f(.5625,.0625);}
    }
}
fn stratified(px:vec2f,slot:u32)->vec2f {
    // High traces GI on alternating checkerboard frames, so advance strata
    // by frame >> 1 so every pixel walks all 8 strata cleanly.
    let frame=u32(f.jitter.w)>>select(1u,0u,f.impulse_color.w>.5);
    let phase=(frame+slot*3u)&7u;
    let cycle=(frame>>3u)&3u;
    let sub=(vec2f(f32(cycle&1u),f32(cycle>>1u))-.5)*.0625;
    let p=px+vec2f(47.*f32(slot),17.*f32(slot));
    let shift=vec2f(gradient_noise(p),gradient_noise(p.yx+vec2f(113.5,71.3)));
    return fract(strata8(phase)+sub+shift);
}
fn point(px:vec2i,size:vec2f)->vec3f {
    let q=clamp(px,vec2i(0),vec2i(size)-1);
    let h=f.inv*vec4f((vec2f(q)+.5)/size*vec2f(2.,-2.)+vec2f(-1.,1.),textureLoad(depth,q,0),1.);
    return h.xyz/h.w;
}
fn clear_way(start:vec3f,toward:vec3f,near:f32,far:f32,own:u32)->bool {
    // Rounded bodies may enclose the skin they stand for, so leave through
    // their far side unseen. Everything else is as solid from behind.
    var q:ray_query;
    rayQueryInitialize(&q,live,RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT|RAY_FLAG_CULL_BACK_FACING,0xfeu&~own,near,far,start,toward));
    while rayQueryProceed(&q) {}
    if rayQueryGetCommittedIntersection(&q).kind!=RAY_QUERY_INTERSECTION_NONE {return false;}
    rayQueryInitialize(&q,still,RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT,2u,.002,far,start,toward));
    while rayQueryProceed(&q) {}
    return rayQueryGetCommittedIntersection(&q).kind==RAY_QUERY_INTERSECTION_NONE;
}
fn day_bulb_dim(at:vec3f)->f32 {
    if f.air.x<=0. {return 1.;}
    let day=f.air.x;
    if f.scene.x==0. {
        // Outdoor terrace lamps turn off by noon; sunlit ballroom lamps dim far below
        // daylight while windowless rooms (garage, kitchen, suites) stay lit.
        if at.z<-8.2 {return 1.-smoothstep(.22,.80,day);}
        if at.z<8.9 && abs(at.x)<10.8 {return 1.-.97*smoothstep(.42,.95,day);}
        return 1.;
    }
    if f.scene.x==1. {return 1.-.88*smoothstep(.30,.90,day);}
    return 1.;
}
// The plane of the depth buffer round a pixel, from its nearer neighbours.
fn facet(px:vec2i,p:vec3f,size:vec2f)->vec3f {
    let a=point(px+vec2i(1,0),size)-p;
    let b=p-point(px-vec2i(1,0),size);
    let c=point(px+vec2i(0,1),size)-p;
    let d=p-point(px-vec2i(0,1),size);
    let raw=cross(select(d,c,dot(c,c)<dot(d,d)),select(b,a,dot(a,a)<dot(b,b)));
    return raw*inverseSqrt(max(1e-19,dot(raw,raw)));
}
// Whose dress this is, from `wearer_mark` in hotel.wgsl, as a mask of `Limb`.
fn marked(place:f32)->u32 {
    if place==0. {return 0u;}
    return 4u<<u32(place+select(2.,3.,place<0.));
}
// Cells of the lamp lists, each four of the baked field wide.
const LAMP_GRID=vec3i(40,8,28);
@compute @workgroup_size(8,8) fn trace(@builtin(global_invocation_id) id:vec3u) {
    let extent=textureDimensions(canvas);
    let size=vec2f(textureDimensions(depth));
    var out:vec2i;
    // On High after frame 0, dispatch (extent.x/2 x extent.y): each thread
    // writes its rested checkerboard neighbour's depth/normal (zero rays) and
    // traces its active pixel in full SIMD32 lockstep with zero idle lanes.
    if f.impulse_color.w<=.5 && f.jitter.z<1. {
        let x0=id.x*2u;
        let y=id.y;
        if x0>=extent.x || y>=extent.y {return;}
        let parity=(y+u32(f.jitter.w))&1u;
        let rx=x0+(1u-parity);
        if rx<extent.x {
            let r_out=vec2i(i32(rx),i32(y));
            let r_px=min(r_out*2,vec2i(size)-1);
            let r_here=textureLoad(depth,r_px,0);
            let r_p=point(r_px,size);
            let r_cell=vec3i(floor((r_p-FIELD_CORNER)/(4.*FIELD_CELL)));
            if r_here>=1. || (r_cell.y>=LAMP_GRID.y && all(r_cell.xz>=vec2i(0)) && all(r_cell.xz<LAMP_GRID.xz)) {
                textureStore(canvas,r_out,0,vec4f(0.));
                textureStore(canvas,r_out,1,vec4f(0.,0.,60000.,1.));
                textureStore(canvas,r_out,2,vec4f(0.,1.,0.,0.));
            } else {
                let r_trip=textureLoad(stride,r_px,0);
                let r_person=r_trip.x<8.;
                var r_n:vec3f;
                if r_trip.x!=9. {
                    r_n=opened(r_trip.zw);
                } else {
                    let a=point(r_px+vec2i(1,0),size)-r_p;
                    let b=r_p-point(r_px-vec2i(1,0),size);
                    let c=point(r_px+vec2i(0,1),size)-r_p;
                    let d=r_p-point(r_px-vec2i(0,1),size);
                    let raw=cross(select(d,c,dot(c,c)<dot(d,d)),select(b,a,dot(a,a)<dot(b,b)));
                    r_n=raw*inverseSqrt(max(1e-19,dot(raw,raw)));
                }
                let r_z=(f.vp*vec4f(r_p,1.)).w;
                textureStore(canvas,r_out,0,vec4f(0.));
                textureStore(canvas,r_out,1,vec4f(0.,0.,r_z,1.));
                textureStore(canvas,r_out,2,vec4f(r_n,select(-1.,-2.,r_person)));
            }
        }
        let ax=x0+parity;
        if ax>=extent.x {return;}
        out=vec2i(i32(ax),i32(y));
    } else {
        if any(id.xy>=extent) {return;}
        out=vec2i(id.xy);
    }
    let out_f=vec2f(out);
    let px=min(out*2,vec2i(size)-1);
    let here=textureLoad(depth,px,0);
    let p=point(px,size);
    let cell=vec3i(floor((p-FIELD_CORNER)/(4.*FIELD_CELL)));
    let trip=textureLoad(stride,px,0);
    let person=trip.x<8.;
    // The lamps' grid ends below the hall that hangs overhead. Leave that to the baked field.
    // People in the town are lit by `abroad`, which asks for no rays.
    if here>=1. || (cell.y>=LAMP_GRID.y && all(cell.xz>=vec2i(0)) && all(cell.xz<LAMP_GRID.xz))
        || (person && f.scene.x==0. && p.z<-21.) {
        textureStore(canvas,out,0,vec4f(0.));
        textureStore(canvas,out,1,vec4f(0.,0.,60000.,1.));
        textureStore(canvas,out,2,vec4f(0.,1.,0.,0.));
        return;
    }
    var n:vec3f;
    var own=0u;
    if trip.x!=9. {
        let place=select(0.,round(trip.z/2.1),person);
        own=marked(place);
        n=opened(trip.zw-vec2f(2.1*place,0.));
    } else {
        n=facet(px,p,size);
    }
    let eye=f.eye_time.xyz-p;
    let range=length(eye);
    // Cloth and hair that curve just out of sight are still lit from outside,
    // but a petal or a leaf seen from behind is lit on the side that shows.
    let turned_away=dot(n,eye)/range;
    var behind=turned_away<-.4;
    if turned_away<0. && !behind {let plane=facet(px,p,size);behind=dot(n,plane)*dot(plane,eye)<0.;}
    if behind {n=-n;} else {n=normalize(n-eye/range*min(0.,turned_away));}
    let start=p+n*(.004+.0016*range+select(0.,.03,person));
    // Where two rounded limbs overlap, one would shade the skin of the other.
    let near=select(.002,.13,person);
    var light=Harmonics(vec4f(0.),vec2f(0.));

    // Weigh every lamp in reach, and test the shadow of one via bitmask-pruned
    // 1D CDF inversion so 8-frame stratification stays exact without array spills.
    if all(cell>=vec3i(0)) && all(cell<LAMP_GRID) {
        let slot=u32((cell.z*LAMP_GRID.y+cell.y)*LAMP_GRID.x+cell.x);
        var total=0.;
        var hits=0u;
        var mask=0u;
        var chosen=vec3f(0.);
        var weight=0.;
        var toward=vec3f(0.,1.,0.);
        var bulb=0u;
        for(var k=0u;k<16u;k++) {
            let i=(cells[slot][k/2u]>>(16u*(k&1u)))&0xffffu;
            if i==0xffffu {break;}
            let l=bulbs[i];
            let to=l.at-p;
            let d2=dot(to,to);
            let fade=1.-d2/(l.radius*l.radius);
            if fade<=0. {continue;}
            let dir=to*inverseSqrt(d2+.008);
            let turned=saturate(dot(n,dir)*.94+.06);
            var facing=1.;
            if any(l.axis!=vec3f(0.)) {facing=saturate(-dot(l.axis,dir)*1.32+.59);}
            let e=l.intensity*(facing*turned*fade*fade/(d2+.16*l.core*l.core))*day_bulb_dim(l.at);
            let w=dot(e,vec3f(.2126,.7152,.0722));
            if w<=0. {continue;}
            total+=w;
            hits+=1u;
            mask|=1u<<k;
            chosen=e; weight=w; toward=dir; bulb=i;
        }
        if hits>1u {
            let pick=stratified(out_f,0u).x*total;
            var acc=0.;
            var rem=mask;
            while rem!=0u {
                let k=countTrailingZeros(rem);
                rem&=rem-1u;
                let i=(cells[slot][k/2u]>>(16u*(k&1u)))&0xffffu;
                let l=bulbs[i];
                let to=l.at-p;
                let d2=dot(to,to);
                let fade=1.-d2/(l.radius*l.radius);
                let dir=to*inverseSqrt(d2+.008);
                let turned=saturate(dot(n,dir)*.94+.06);
                var facing=1.;
                if any(l.axis!=vec3f(0.)) {facing=saturate(-dot(l.axis,dir)*1.32+.59);}
                let e=l.intensity*(facing*turned*fade*fade/(d2+.16*l.core*l.core))*day_bulb_dim(l.at);
                let w=dot(e,vec3f(.2126,.7152,.0722));
                chosen=e; weight=w; toward=dir; bulb=i;
                acc+=w;
                if acc>=pick {break;}
            }
        }
        if weight>0. {
            let l=bulbs[bulb];
            // Aim at a point on the lamp, and stop outside its own shade.
            let v=stratified(out_f,1u);
            let z=1.-2.*v.x;
            let r=sqrt(max(0.,1.-z*z));
            let o=vec3f(r*cos(6.283185*v.y),z,r*sin(6.283185*v.y))*(.26*l.core);
            let to=l.at+o-start;
            let far=length(to);
            let shade=clamp(.72*l.core,.2,.85);
            if far<=shade+near+.02 || clear_way(start,to/max(far,1e-5),near,far-shade,own) {
                light=harmonic(chosen*(total/weight)*.90,toward);
            }
        }
    }
    // Every fire lights the room and throws its shadows about.
    let fires=min(u32(bulbs[4096].pad),32u);
    if fires>0u {
        var total=0.;
        var hits=0u;
        var mask=0u;
        var e=vec3f(0.);
        var weight=0.;
        var bulb=0u;
        for(var i=0u;i<fires;i++) {
            let l=bulbs[4096u+i];
            let to=l.at-p;
            let d2=dot(to,to);
            let fade=saturate(1.-d2/(l.radius*l.radius));
            if fade<=0. {continue;}
            let turned=saturate(dot(n,to)*inverseSqrt(d2+.01)*.9+.1);
            let t=f.eye_time.w+7.3*f32(i);
            let flicker=1.+.16*sin(15.*t)+.11*sin(23.7*t+1.3)+.07*sin(41.*t+4.);
            let fl=l.intensity*(flicker*turned*fade*fade/(d2+.4*l.core*l.core));
            let w=fl.x+fl.y+fl.z;
            if w<=0. {continue;}
            total+=w;
            hits+=1u;
            mask|=1u<<i;
            e=fl; weight=w; bulb=i;
        }
        if hits>1u {
            let pick=stratified(out_f,3u).x*total;
            var acc=0.;
            var rem=mask;
            while rem!=0u {
                let i=countTrailingZeros(rem);
                rem&=rem-1u;
                let l=bulbs[4096u+i];
                let to=l.at-p;
                let d2=dot(to,to);
                let fade=saturate(1.-d2/(l.radius*l.radius));
                let turned=saturate(dot(n,to)*inverseSqrt(d2+.01)*.9+.1);
                let t=f.eye_time.w+7.3*f32(i);
                let flicker=1.+.16*sin(15.*t)+.11*sin(23.7*t+1.3)+.07*sin(41.*t+4.);
                let fl=l.intensity*(flicker*turned*fade*fade/(d2+.4*l.core*l.core));
                let w=fl.x+fl.y+fl.z;
                e=fl; weight=w; bulb=i;
                acc+=w;
                if acc>=pick {break;}
            }
        }
        if weight>0. {
            let l=bulbs[4096u+bulb];
            let vf=stratified(out_f,4u);
            let o=l.core*vec3f(.5*(vf.x-.5),.9*(vf.y-.35),.5*fract(7.*vf.x)-.25);
            let to=l.at+o-start;
            let far=length(to);
            let shade=.5*l.core;
            if far<=shade+near+.01 || clear_way(start,to/max(far,1e-5),near,far-shade,own) {
                // Right under a fire all there is to see is flame, and no spot
                // is lit brighter than that.
                let h=harmonic(e*(total/weight/(1.+total/16.)),to/max(far,1e-5));
                light=Harmonics(light.shape+h.shape,light.tint+h.tint);
            }
        }
    }
    // The rest of the hemisphere, weighted towards the normal.
    let u=stratified(out_f,2u);
    let r=sqrt(u.x);
    let dir=normalize(basis(n)*vec3f(r*cos(6.283185*u.y),r*sin(6.283185*u.y),sqrt(max(.0001,1.-u.x))));
    let hit=look(start,dir,near,60.,own);
    var arriving:vec3f;
    var open=1.;
    if hit.distance<0. {
        arriving=dusk(dir);
    } else {
        open=saturate(hit.distance/.75);
        arriving=hit.colour*known(start+dir*hit.distance,hit.normal);
    }
    let h=harmonic(min(arriving,vec3f(select(3.,5.5,f.air.x>0.))),dir);
    light=Harmonics(light.shape+h.shape,light.tint+h.tint);
    // Direct sunlight through open windows, garden doors and onto the terrace.
    if f.air.x>0. && f.moon.w>0. {
        let day=f.air.x;
        let sun=f.moon.xyz;
        let su=stratified(out_f,5u);
        let sr=sqrt(su.x)*mix(.018,.0065,day);
        let sdir=normalize(sun+basis(sun)*vec3f(sr*cos(6.283185*su.y),sr*sin(6.283185*su.y),0.));
        let ndl=dot(n,sdir);
        if ndl>0. && clear_way(start,sdir,near,80.,own) {
            let path=1./(max(0.,sun.y)+.05+.1*day);
            let airmass=max(0.,path-.88)+1.85*(1.-day)*(1.-day);
            let scol=vec3f(5.8,5.05,3.95)*exp(-vec3f(.055,.150,.330)*airmass)
                *smoothstep(0.,.18,day)*mix(.50,1.,day)*saturate(f.moon.w*55.);
            let sh=harmonic(scol*ndl*mix(vec3f(1.),f.sky_tint.rgb,.55),sdir);
            light=Harmonics(light.shape+sh.shape,light.tint+sh.tint);
        }
    }
    let z=(f.vp*vec4f(p,1.)).w;
    textureStore(canvas,out,0,light.shape);
    textureStore(canvas,out,1,vec4f(light.tint,z,open));
    textureStore(canvas,out,2,vec4f(n,select(1.,2.,person)));
}
