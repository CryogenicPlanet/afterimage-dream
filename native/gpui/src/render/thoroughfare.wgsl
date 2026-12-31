fn gaslight()->vec3f{
    return pow(max(f.lamps.rgb,vec3f(0.)),vec3f(2.2))*(1.-.98*f.air.x);
}

// Project visible lanterns onto nearby walls, foliage and the coachwork.
fn boulevard_glint(v:Varying,n:vec3f,base:vec3f)->vec3f{
    if f.boulevard[0].w<=0. || f.air.x>.995 {return vec3f(0.);}
    let r=reflect(normalize(v.p-f.eye_time.xyz),n);
    let polish=select(.015,.74,v.params.w>=140. && v.params.w<=142.);
    var shine=vec3f(0.);
    for(var i=0u;i<16u;i++) {
        let lamp=f.boulevard[i];
        if lamp.w<=0. {break;}
        let delta=lamp.xyz-v.intrinsic;
        if dot(delta,delta)>56.25 {continue;}
        let d=bendPoint(lamp.xyz)-v.p;
        let unit=d*inverseSqrt(max(1e-8,dot(d,d)));
        let falloff=max(0.,1./(.85+dot(d,d))-.0175);
        let gloss=pow(saturate(dot(r,unit)),71.);
        shine+=falloff*(base*6.3*saturate(dot(n,unit))+polish*(.08+17.*gloss));
    }
    return gaslight()*shine;
}

// A stretched, broken image on the wet setts. The half-vector reduces to
// the surface normal at the reflection of the real source.
fn street_sparkle(view:vec3f,n:vec3f,d:vec3f)->f32{
    let h=view+d*inverseSqrt(max(1e-8,dot(d,d)));
    let x=saturate(dot(n,h)*inverseSqrt(max(.00001,dot(h,h))));
    return pow(x,91.)*.25+pow(x,630.)*1.44;
}

// A short contact penumbra and reflected headlights, locked to the chassis.
fn passing(v:Varying, n:vec3f, light:vec3f, base:vec3f,polish:f32)->vec3f {
    var shadow=0.;
    var lamps=vec3f(0.);
    let view=normalize(f.eye_time.xyz-v.p);
    for(var i=0u;i<24u;i++){
        let car=f.traffic[i];
        if car.half.x==0. {break;}
        let d=v.intrinsic.xz-car.base.xz;
        let lateral=vec2f(car.along.y,-car.along.x);
        let q=vec2f(abs(dot(d,lateral)),dot(d,car.along));
        let edge=abs(q)-car.half;
        if edge.x>4. || edge.y>8. {continue;}
        let h=abs(car.base.y+q.y*car.slope-v.intrinsic.y);
        let fade=1.-smoothstep(.15,1.72,h);
        let distance=length(max(edge,vec2f(0.)))+min(max(edge.x,edge.y),0.);
        let penumbra=.37+.37*h;
        shadow=max(shadow,(1.-smoothstep(-.35,penumbra,distance))*fade);
        if car.lamp.w>0. {
            let ahead=q.y-car.half.y;
            let width=car.half.x*.61;
            let front=car.base+vec3f(car.along.x,car.slope,car.along.y)*car.half.y;
            let head=front+vec3f(0.,max(.24,car.half.x),0.);
            let off=vec3f(lateral.x,0.,lateral.y)*width;
            let streak=street_sparkle(view,n,bendPoint(head+off)-v.p)+street_sparkle(view,n,bendPoint(head-off)-v.p);
            let beam=(q.x-width)/(.42+.28*max(0.,ahead));
            let pool=exp2(-beam*beam-.16*(ahead-1.8)*(ahead-1.8))*smoothstep(0.,.55,ahead);
            let tint=mix(vec3f(1.,.73,.45),car.lamp.rgb,.37);
            lamps+=(pool*base*.53+streak*polish*.51)*tint*car.lamp.w*fade;
        }
    }
    return light*(1.-shadow*.73)+lamps*(1.-.94*f.air.x);
}

fn street_trim(v:Varying,n:vec3f,base:vec3f,pixel:f32,style:u32)->vec3f{
    let view=normalize(f.eye_time.xyz-v.p);
    let noise=fibres(v.intrinsic.xz*36.);
    if style==85u {
        let stripe=(v.local.x+.5)*7.;
        let edge=abs(fract(stripe)-.5);
        let cord=1.-smoothstep(.025,.046+pixel*2.,abs(edge-.394));
        let cream=vec3f(.95,.75,.48);
        let thread=mix(base,cream,cord*.8);
        let fold=.79+.21*cos(stripe*6.2831853);
        let fabric=thread*fold*(.87+.19*noise);
        let hem=v.local.y+.49-edge*edge*.72;
        if v.params.x>.5 && hem<0. {discard;}
        let braid=select(0.,1.-smoothstep(.03,.06+pixel,abs(hem-.14)),v.params.x>.5);
        let sun=.36+.77*sunlit(v.p,n)*saturate(dot(n,f.moon.xyz));
        let shine=vec3f(.38,.24,.15)*(1.-f.air.x);
        return fabric*(shine+sun*f.air.x)+braid*cream*.34+boulevard_glint(v,n,base)*.41;
    }
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let rail=style==83u;
    // Trains keep the rail heads bright. The kerb is worn granite.
    let side=max(abs(v.local.x),abs(v.local.z));
    let lip=smoothstep(.43,.5,side)*smoothstep(.38,.47,v.local.y);
    let head=1.-smoothstep(.36,.5,abs(v.local.x));
    let stone=vec3f(.30,.285,.265)*(.55+.42*fibres(v.intrinsic.xz*5.)+.5*(noise-.5)+.35*lip);
    let albedo=select(stone,vec3f(.055,.050,.050)*(.6+.8*noise),rail);
    let lamps=street_lamps(v,n,view,select(.20,.09,rail),select(.03,.62*head,rail),true);
    var lit=albedo*town_light(lamps.field*1.8,n,up,sunlit(v.p,n),1.)+lamps.shine*select(.5,1.,rail);
    lit+=roof_sky(reflect(-view,n),up)*select(.03,.45*head,rail)*saturate(dot(n,up));
    return outdoor_air(v,passing(v,n,lit*mix(vec3f(1.),f.sky_tint.rgb,.73),albedo,select(.2,.9,rail)));
}

// The road a dream lays through the town is paved like the quay, turned to
// run along the street and with its kerb and pavement on both sides.
fn street_material(v:Varying,n:vec3f,pixel:f32)->vec3f{
    var along=vec2f(0.);
    var nearest=-100.;
    for(var i=0u;i<8u;i++){
        let s=f.streets[i];
        if s.end<=0. {break;}
        let d=v.intrinsic.xz-s.center;
        let clear=s.curb-abs(dot(d,vec2f(s.along.y,-s.along.x)));
        if abs(dot(d,s.along))<=s.end && clear> -s.walk && clear>nearest {
            nearest=clear;
            along=s.along;
        }
    }
    if nearest==-100. {return vec3f(-1.);}
    let road=setts(v,n,pixel,along,3.19-nearest);
    let lit=under_sky(v,35u,road.lit,road.albedo,road.normal,n)+wet_daylight(v,road.normal,n,pixel);
    return outdoor_air(v,passing(v,road.normal,lit,road.albedo,puddled));
}
