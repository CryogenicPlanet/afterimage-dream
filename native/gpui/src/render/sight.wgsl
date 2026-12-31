// Following a ray through the room, for the compute passes and for whatever is
// polished. The including module binds `still`, `live`, `facets` and `bodies`,
// and the baked field in `bounce` and `direct`.
const CORNER=vec3f(-25.6,-1.,-17.92);
const LIVE_BODIES=16384u;
fn gradient_noise(p:vec2f)->f32 {return fract(52.9829189*fract(dot(p,vec2f(.06711056,.00583715))));}
fn basis(n:vec3f)->mat3x3f {
    let s=select(-1.,1.,n.z>=0.);
    let a=-1./(s+n.z);
    let b=n.x*n.y*a;
    return mat3x3f(vec3f(1.+s*n.x*n.x*a,s*b,-s*n.x),vec3f(b,s+n.y*n.y*a,-n.y),n);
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
// `wearer` holds the mask of whoever wears the cloth the ray leaves.
fn look(start:vec3f,toward:vec3f,near:f32,far:f32,wearer:u32)->Found {
    var q:ray_query;
    rayQueryInitialize(&q,still,RayDesc(0u,0xffu,.002,far,start,toward));
    while rayQueryProceed(&q) {}
    var hit=rayQueryGetCommittedIntersection(&q);
    var first=0u;
    let reach=select(far,hit.t,hit.kind!=RAY_QUERY_INTERSECTION_NONE);
    rayQueryInitialize(&q,live,RayDesc(RAY_FLAG_CULL_BACK_FACING,0xffu&~wearer,min(near,.5*reach),reach,start,toward));
    while rayQueryProceed(&q) {}
    let nearer=rayQueryGetCommittedIntersection(&q);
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
    return Found(hit.t,n,pow(max(paint,vec3f(0.)),vec3f(2.2)),8.*select(own.a,dye.a,(body.z&1u)!=0u));
}
// What the baked field knows about the light arriving at a distant surface.
fn known(p:vec3f,n:vec3f)->vec3f {
    let size=vec3f(textureDimensions(bounce));
    let uvw=clamp((p+.17*n-CORNER)/.32,vec3f(.51),size-.51)/size;
    let c=textureSampleLevel(bounce,tiles,uvw,0.);
    let beam=textureSampleLevel(direct,tiles,uvw,0.).xyz*2.-1.;
    let near=c.rgb/max(vec3f(.065),1.-c.rgb);
    let steady=saturate(length(beam)*1.47);
    let facing=mix(.53,saturate(dot(n,normalize(beam+vec3f(0.,.012,0.)))),steady);
    let wide=clamp(uvw,1.02/size,1.-1.02/size);
    let back=textureSampleLevel(bounce,tiles,wide,1.).rgb;
    if f.air.x>0. {
        let day=textureSampleLevel(direct,tiles,wide,1.).rgb;
        let daylight=f.air.x;
        let in_hall=(f.scene.x==0. && p.z<8.9 && abs(p.x)<10.8) || f.scene.x==1.;
        let lamp_keep=select(1.,1.-.97*smoothstep(.42,.95,daylight),in_hall);
        let sun_bounce=day*day*(6.2+6.4*daylight)*vec3f(.90,1.00,1.22);
        let hall_sky_fill=select(vec3f(0.),vec3f(.058,.082,.128)*smoothstep(.20,.88,daylight),in_hall);
        return f.weather.x*lamp_keep*(near*(.08+.86*facing)+4.6*back*back)+daylight*sun_bounce+hall_sky_fill
            +vec3f(.019,.017,.024);
    }
    return f.weather.x*(near*(.08+.86*facing)+4.6*back*back)+vec3f(.019,.017,.024);
}
fn dusk(d:vec3f)->vec3f {
    let up=smoothstep(-.06,.62,d.y);
    if f.air.x>0. {
        let day=f.air.x;
        let night=mix(vec3f(.30,.215,.30),vec3f(.075,.088,.205),up)*(1.-day)*(1.-day);
        let sun=f.moon.xyz;
        let near=saturate(.5+.5*dot(d,sun));
        let n4=near*near*near*near;
        let dusk_warm=mix(.16,1.15,(1.-day)*(1.-day));
        let warm=vec3f(1.28,.76,.38)*n4*dusk_warm*saturate(f.moon.w*55.);
        let blue=mix(vec3f(.66,.92,1.30),vec3f(.16,.44,1.16),up);
        let sky=night+(blue+warm)*(day*mix(1.15,1.95,day));
        return sky*mix(vec3f(1.),f.sky_tint.rgb,.7)*smoothstep(-.32,.02,d.y);
    }
    let sky=mix(vec3f(.30,.215,.30),vec3f(.075,.088,.205),up)+f.air.x*vec3f(.46,.60,.78);
    return sky*mix(vec3f(1.),f.sky_tint.rgb,.7)*smoothstep(-.32,.02,d.y);
}
