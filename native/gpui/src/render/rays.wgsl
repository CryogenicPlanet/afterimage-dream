// One ray to a lamp and one into the room, for every second pixel both ways.
@group(0) @binding(0) var<uniform> f:Frame;
@group(0) @binding(1) var depth:texture_depth_2d;
@group(0) @binding(2) var stride:texture_2d<f32>;
@group(0) @binding(3) var bounce:texture_3d<f32>;
@group(0) @binding(4) var direct:texture_3d<f32>;
@group(0) @binding(5) var linear:sampler;
@group(0) @binding(6) var still:acceleration_structure;
@group(0) @binding(7) var live:acceleration_structure;
@group(0) @binding(8) var<storage,read> facets:array<vec2u>;
@group(0) @binding(9) var<storage,read> bodies:array<vec4u>;
struct Bulb { at:vec3f, core:f32, intensity:vec3f, radius:f32, axis:vec3f, pad:f32 }
@group(0) @binding(10) var<storage,read> bulbs:array<Bulb>;
@group(0) @binding(11) var<storage,read> cells:array<array<u32,8>>;
@group(0) @binding(12) var canvas:texture_storage_2d_array<rgba16float,write>;

const CORNER=vec3f(-25.6,-1.,-17.92);
const LIVE_BODIES=16384u;

fn point(px:vec2i,size:vec2f)->vec3f {
    let q=clamp(px,vec2i(0),vec2i(size)-1);
    let h=f.inv*vec4f((vec2f(q)+.5)/size*vec2f(2.,-2.)+vec2f(-1.,1.),textureLoad(depth,q,0),1.);
    return h.xyz/h.w;
}
fn gradient_noise(p:vec2f)->f32 {return fract(52.9829189*fract(dot(p,vec2f(.06711056,.00583715))));}
fn chance(px:vec2f,k:f32)->vec2f {
    let turn=f32(u32(f.jitter.w)&63u);
    let p=px+5.588238*turn+vec2f(47.*k,17.*k);
    return vec2f(gradient_noise(p),gradient_noise(p.yx+vec2f(113.5,71.3)));
}
fn basis(n:vec3f)->mat3x3f {
    let s=select(-1.,1.,n.z>=0.);
    let a=-1./(s+n.z);
    let b=n.x*n.y*a;
    return mat3x3f(vec3f(1.+s*n.x*n.x*a,s*b,-s*n.x),vec3f(b,s+n.y*n.y*a,-n.y),n);
}
fn clear_way(start:vec3f,toward:vec3f,near:f32,far:f32)->bool {
    // Rounded bodies may enclose the skin they stand for, so leave through
    // their far side unseen. Everything else is as solid from behind.
    var q:ray_query;
    rayQueryInitialize(&q,live,RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT|RAY_FLAG_CULL_BACK_FACING,2u,near,far,start,toward));
    while rayQueryProceed(&q) {}
    if rayQueryGetCommittedIntersection(&q).kind!=RAY_QUERY_INTERSECTION_NONE {return false;}
    rayQueryInitialize(&q,still,RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT,2u,.002,far,start,toward));
    while rayQueryProceed(&q) {}
    return rayQueryGetCommittedIntersection(&q).kind==RAY_QUERY_INTERSECTION_NONE;
}
fn opened(e:vec2f)->vec3f {
    var n=vec3f(e.x,1.-abs(e.x)-abs(e.y),e.y);
    if n.y<0. {
        let s=select(vec2f(-1.),vec2f(1.),n.xz>=vec2f(0.));
        let q=(1.-abs(n.zx))*s;
        n=vec3f(q.x,n.y,q.y);
    }
    return normalize(n);
}
struct Found { distance:f32, normal:vec3f, colour:vec3f, glow:f32 }
fn look(start:vec3f,toward:vec3f,near:f32,far:f32)->Found {
    var q:ray_query;
    rayQueryInitialize(&q,still,RayDesc(0u,0xffu,.002,far,start,toward));
    while rayQueryProceed(&q) {}
    var hit=rayQueryGetCommittedIntersection(&q);
    var first=0u;
    let reach=select(far,hit.t,hit.kind!=RAY_QUERY_INTERSECTION_NONE);
    var r:ray_query;
    rayQueryInitialize(&r,live,RayDesc(RAY_FLAG_CULL_BACK_FACING,0xffu,min(near,.5*reach),reach,start,toward));
    while rayQueryProceed(&r) {}
    let nearer=rayQueryGetCommittedIntersection(&r);
    if nearer.kind!=RAY_QUERY_INTERSECTION_NONE {hit=nearer; first=LIVE_BODIES;}
    if hit.kind==RAY_QUERY_INTERSECTION_NONE {return Found(-1.,vec3f(0.),vec3f(0.),0.);}
    let body=bodies[first+hit.instance_custom_data];
    let facet=facets[body.x+hit.primitive_index];
    let own=unpack4x8unorm(facet.y);
    let dye=unpack4x8unorm(body.y);
    // The same dyeing as `building` in hotel.wgsl, then out of print space.
    var paint=own.rgb*dye.rgb;
    if (body.z&2u)!=0u {paint=dye.rgb*(.78+.38*dot(own.rgb,vec3f(.2126,.7152,.0722)));}
    let w=hit.world_to_object;
    var n=normalize(opened(unpack2x16snorm(facet.x))*mat3x3f(w[0],w[1],w[2]));
    if dot(n,toward)>0. {n=-n;}
    return Found(hit.t,n,pow(paint,vec3f(2.2)),8.*select(own.a,dye.a,(body.z&1u)!=0u));
}
// What the baked field knows about the light arriving at a distant surface.
fn known(p:vec3f,n:vec3f)->vec3f {
    let size=vec3f(textureDimensions(bounce));
    let uvw=clamp((p+.17*n-CORNER)/.32,vec3f(.51),size-.51)/size;
    let c=textureSampleLevel(bounce,linear,uvw,0.);
    let beam=textureSampleLevel(direct,linear,uvw,0.).xyz*2.-1.;
    let near=c.rgb/max(vec3f(.065),1.-c.rgb);
    let steady=saturate(length(beam)*1.47);
    let facing=mix(.53,saturate(dot(n,normalize(beam+vec3f(0.,.012,0.)))),steady);
    let wide=clamp(uvw,1.02/size,1.-1.02/size);
    let back=textureSampleLevel(bounce,linear,wide,1.).rgb;
    let day=textureSampleLevel(direct,linear,wide,1.).rgb;
    return f.weather.x*(near*(.08+.86*facing)+4.6*back*back)+3.8*f.air.x*day*day
        +vec3f(.019,.017,.024);
}
fn dusk(d:vec3f)->vec3f {
    let up=smoothstep(-.06,.62,d.y);
    let sky=mix(vec3f(.30,.215,.30),vec3f(.075,.088,.205),up)+f.air.x*vec3f(.46,.60,.78);
    return sky*mix(vec3f(1.),f.sky_tint.rgb,.7)*smoothstep(-.32,.02,d.y);
}

@compute @workgroup_size(8,8) fn trace(@builtin(global_invocation_id) id:vec3u) {
    let extent=textureDimensions(canvas);
    if any(id.xy>=extent) {return;}
    let size=vec2f(textureDimensions(depth));
    let px=min(vec2i(id.xy)*2,vec2i(size)-1);
    let here=textureLoad(depth,px,0);
    if here>=1. {
        textureStore(canvas,id.xy,0,vec4f(0.));
        textureStore(canvas,id.xy,1,vec4f(0.,0.,60000.,1.));
        textureStore(canvas,id.xy,2,vec4f(0.,1.,0.,0.));
        return;
    }
    let p=point(px,size);
    let a=point(px+vec2i(1,0),size)-p;
    let b=p-point(px-vec2i(1,0),size);
    let c=point(px+vec2i(0,1),size)-p;
    let d=p-point(px-vec2i(0,1),size);
    let raw=cross(select(d,c,dot(c,c)<dot(d,d)),select(b,a,dot(a,a)<dot(b,b)));
    var n=raw*inverseSqrt(max(1e-19,dot(raw,raw)));
    let trip=textureLoad(stride,px,0);
    let person=trip.x<8.;
    if person {n=opened(trip.zw);}
    let eye=f.eye_time.xyz-p;
    let range=length(eye);
    if dot(n,eye)<0. {n=-n;}
    let start=p+n*(.004+.0016*range+select(0.,.03,person));
    // Where two rounded limbs overlap, one would shade the skin of the other.
    let near=select(.002,.13,person);
    var light=Harmonics(vec4f(0.),vec2f(0.));

    // Weigh every lamp in reach, and test the shadow of one.
    let cell=vec3i(floor((p-CORNER)/1.28));
    if f.weather.x>0. && all(cell>=vec3i(0)) && all(cell<vec3i(40,8,28)) {
        let slot=u32((cell.z*8+cell.y)*40+cell.x);
        let u=chance(vec2f(id.xy),0.);
        var pick=u.x;
        var total=0.;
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
            let e=l.intensity*(facing*turned*fade*fade/(d2+.16*l.core*l.core));
            let w=dot(e,vec3f(.2126,.7152,.0722));
            if w<=0. {continue;}
            total+=w;
            // Reuse one random number for the whole list.
            let odds=w/total;
            if pick<odds {pick/=odds; chosen=e; weight=w; toward=dir; bulb=i;}
            else {pick=(pick-odds)/max(1e-6,1.-odds);}
        }
        if weight>0. {
            let l=bulbs[bulb];
            // Aim at a point on the lamp, and stop outside its own shade.
            let v=chance(vec2f(id.xy),1.);
            let z=1.-2.*v.x;
            let r=sqrt(max(0.,1.-z*z));
            let o=vec3f(r*cos(6.283185*v.y),z,r*sin(6.283185*v.y))*(.26*l.core);
            let to=l.at+o-start;
            let far=length(to);
            let shade=clamp(.72*l.core,.2,.85);
            if far<=shade+near+.02 || clear_way(start,to/far,near,far-shade) {
                light=harmonic(chosen*(total/weight)*(.90*f.weather.x),toward);
            }
        }
    }
    // Every fire lights the room and throws its shadows about.
    let fires=u32(bulbs[4096].pad);
    if fires>0u {
        let v=chance(vec2f(id.xy),3.);
        var pick=v.x;
        var total=0.;
        var weight=0.;
        var e=vec3f(0.);
        var bulb=0u;
        for(var i=0u;i<fires;i++) {
            let l=bulbs[4096u+i];
            let to=l.at-p;
            let d2=dot(to,to);
            let fade=saturate(1.-d2/(l.radius*l.radius));
            let turned=saturate(dot(n,to)*inverseSqrt(d2+.01)*.9+.1);
            let t=f.eye_time.w+7.3*f32(i);
            let flicker=1.+.16*sin(15.*t)+.11*sin(23.7*t+1.3)+.07*sin(41.*t+4.);
            let light=l.intensity*(flicker*turned*fade*fade/(d2+.4*l.core*l.core));
            let w=light.x+light.y+light.z;
            if w<=0. {continue;}
            total+=w;
            let odds=w/total;
            if pick<odds {pick/=odds; e=light; weight=w; bulb=i;}
            else {pick=(pick-odds)/max(1e-6,1.-odds);}
        }
        if weight>0. {
            let l=bulbs[4096u+bulb];
            let o=l.core*vec3f(.5*(v.x-.5),.9*(v.y-.35),.5*fract(7.*v.x)-.25);
            let to=l.at+o-start;
            let far=length(to);
            if clear_way(start,to/far,near,max(near+.01,far-.5*l.core)) {
                let h=harmonic(e*(total/weight),to/far);
                light=Harmonics(light.shape+h.shape,light.tint+h.tint);
            }
        }
    }
    // The rest of the hemisphere, weighted towards the normal.
    let u=chance(vec2f(id.xy),2.);
    let r=sqrt(u.x);
    let dir=normalize(basis(n)*vec3f(r*cos(6.283185*u.y),r*sin(6.283185*u.y),sqrt(max(.0001,1.-u.x))));
    let hit=look(start,dir,near,60.);
    var arriving:vec3f;
    var open=1.;
    if hit.distance<0. {
        arriving=dusk(dir);
    } else {
        open=saturate(hit.distance/.75);
        arriving=hit.colour*known(start+dir*hit.distance,hit.normal);
    }
    let h=harmonic(min(arriving,vec3f(3.)),dir);
    light=Harmonics(light.shape+h.shape,light.tint+h.tint);
    let z=(f.vp*vec4f(p,1.)).w;
    textureStore(canvas,id.xy,0,light.shape);
    textureStore(canvas,id.xy,1,vec4f(light.tint,z,open));
    textureStore(canvas,id.xy,2,vec4f(n,select(1.,2.,person)));
}
