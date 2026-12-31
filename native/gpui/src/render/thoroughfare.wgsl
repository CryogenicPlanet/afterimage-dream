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

fn boulevard_pool(v:Varying,n:vec3f,base:vec3f,polish:f32)->vec3f{
    let view=normalize(f.eye_time.xyz-v.p);
    var bounce=vec3f(0.);
    for(var i=0u;i<16u;i++) {
        let lamp=f.boulevard[i];
        if lamp.w<=0. {break;}
        let d=bendPoint(lamp.xyz)-v.p;
        let r2=dot(d,d);
        if r2>149. {continue;}
        let pool=19./(3.5+r2)*(.47+.53*smoothstep(.16,.54,length(d.xz)))*(1.-smoothstep(93.,149.,r2));
        let glint=street_sparkle(view,n,d);
        bounce+=pool*(base*pool*.72+glint*polish*1.34);
    }
    return gaslight()*bounce;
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
    var light=vec3f(0.);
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
    if style==83u {
        let rail=1.-smoothstep(.36,.5,abs(v.local.x));
        let sky=mix(vec3f(.21,.23,.36),vec3f(.54,.66,.76),f.air.x);
        let rim=pow(1.-saturate(dot(n,view)),2.);
        let steel=base*(.18+.33*noise+.59*rim)*(.46+.46*rail);
        light=steel*sky*(.49+.51*n.y)+boulevard_pool(v,n,steel,.85);
        return passing(v,n,light,steel,.86)+sky*rail*.074*saturate(n.y);
    }
    let side=max(abs(v.local.x),abs(v.local.z));
    let lip=smoothstep(.43,.5,side)*smoothstep(.38,.47,v.local.y);
    let edge=1.-smoothstep(.3,.49,abs(v.local.z));
    let stone=base*(.59+.33*edge+.26*noise+.49*lip);
    light=evening(stone,n)+stone*f.air.x*.85;
    return light+boulevard_pool(v,n,stone,.055);
}

fn street_material(v:Varying,n:vec3f,pixel:f32)->vec3f{
    var p=vec2f(0.);
    var curb=0.;
    var gauge=0.;
    var nearest=-100.;
    for(var i=0u;i<8u;i++){
        let s=f.streets[i];
        if s.end<=0. {break;}
        let d=v.intrinsic.xz-s.center;
        let q=vec2f(dot(d,vec2f(s.along.y,-s.along.x)),dot(d,s.along));
        let clear=s.curb-abs(q.x);
        if abs(q.y)<=s.end && clear> -s.walk && clear>nearest {
            nearest=clear;
            p=q;
            curb=s.curb;
            gauge=s.gauge;
        }
    }
    if curb==0. {return vec3f(-1.);}
    let aa=clamp(pixel*.38,.001,.035);
    let fine=1.-smoothstep(.029,.139,pixel);
    let stone=fibres(p*1.23);
    let grit=fibres(p*31.3);
    let mottled=fibres(p*vec2f(6.41,9.73));
    var base=mix(vec3f(.083,.091,.117),vec3f(.249,.19,.155),stone);
    var size=vec2f(.241,.146);
    var chart=p;
    var coating=.83;
    if nearest<0. {
        // Limestone flags with a narrow basalt border and brass inlay.
        base=mix(vec3f(.234,.207,.199),vec3f(.517,.418,.306),stone);
        size=vec2f(.714,.431);
        chart=vec2f(p.y,nearest+.18);
        let edge=abs(nearest+1.47);
        base=mix(base,vec3f(.047,.048,.072),1.-smoothstep(.073,.081+aa,edge));
        base+=vec3f(.52,.32,.122)*(1.-smoothstep(.008,.015+aa,abs(edge-.052)));
        coating=.52;
    }else if nearest<.32 {
        // Wet basalt channel with flanged iron grates and paired slots.
        size=vec2f(.48,.32);
        chart=vec2f(p.y,nearest);
        let slat=vec2f(abs(fract(p.y/6.72)-.5)*6.72,abs(nearest-.16));
        let iron=max(slat.x-.31,slat.y-.135);
        let grate=1.-smoothstep(-aa,aa,iron);
        let border=1.-smoothstep(.006,.012+aa,abs(iron+.026));
        let hole=max(abs(fract(p.y/.056)-.5)*.056-.015,abs(slat.y-.059)-.039);
        let slot=(1.-smoothstep(-aa,aa,hole))*step(slat.x,.257);
        base=vec3f(.043,.046,.057)+grate*vec3f(.14,.093,.057)*(.61+1.43*border-.55*slot);
        coating=1.1-grate*slot;
    }else{
        let edge=1.-smoothstep(.012,.024+aa,abs(nearest-.35));
        base=mix(base,vec3f(.519,.349,.175),edge*.81);
        let wear=abs(abs(p.x)-select(curb*.42,gauge,gauge>0.));
        base*=.65+.35*smoothstep(.01,.37,wear);
        if gauge>0. {
            let inset=1.-smoothstep(.09,.17+aa,wear/gauge);
            base*=1.-.82*inset;
            coating*=1.-.71*inset;
        }
    }
    // Stagger the bond, radius the arrises and vary each stone's cant.
    var cell=chart/size;
    cell.x+=floor(cell.y)*.5;
    let id=floor(cell);
    let clinker=grain(id);
    let q=(fract(cell)-.5)*size;
    let rim=abs(q)-size*.5+.023;
    let joint=.023-min(max(rim.x,rim.y),0.)-length(max(vec2f(0.),rim));
    let coverage=smoothstep(.003-aa,.011+aa,joint);
    let bevel=coverage*(1.-smoothstep(.011,.024+aa,joint));
    let bond=mix(.89,.28+.72*coverage+.34*bevel,fine);
    base*=bond*(1.+(.53*(clinker-.5)+.31*(mottled-.5)+.22*(grit-.5))*fine);
    base*=.6+.4*smoothstep(.0,.14,abs(nearest));
    var rime=driftCover(v.p,pixel,1.-bond,f.weather.y);
    let tread=trodden(v.intrinsic,pixel);
    let soaked=wet_print(tread,v.intrinsic,pixel);
    let dented=dent(tread,.012,pixel);
    let left=rime.x*unfilled(tread);
    rime.x-=.58*dented.floor*left;
    base*=1.-.38*soaked;
    base=mix(base,vec3f(.47,.56,.72)*(.56+.75*rime.z),rime.x*.72)+vec3f(.22,.61,1.12)*rime.y;
    let slope=vec2f(clinker,grain(id+37.))-.5;
    let rough=vec2f(grit,mottled)-.5;
    let tilt=fine*(slope*.048+rough*.068+bevel*q*.49)+dented.slope*(.5*left);
    let normal=normalize(n+vec3f(tilt.x,0.,tilt.y));
    let view=normalize(f.eye_time.xyz-v.p);
    let reflected=reflect(-view,normal);
    let eye=pow(1.-saturate(dot(view,normal)),2.);
    let pool=smoothstep(.22,.66,stone*.69+.18*mottled+.13*grit);
    let wet=coating*max(.15+.86*pool+.54*f.fabric.y,soaked)*(1.-rime.x*.96);
    let polish=wet*(.30+.70*bond)*(.98+.52*fine*(grit-.5));
    let sky=mix(vec3f(.095,.124,.217),vec3f(.337,.427,.575),f.air.x);
    let moon=pow(saturate(dot(reflected,f.moon.xyz)),129.)*saturate(f.moon.w*53.);
    let visible=sunlit(v.p,n);
    var light=evening(base,normal)*(.62+.38*visible)*(1.-.53*f.air.x);
    light+=base*f.air.x*(.15+1.32*visible*saturate(dot(normal,f.moon.xyz)));
    light*=mix(vec3f(1.),f.sky_tint.rgb,.73)*(1.+.45*clamp(v.uv.y,-1.,0.));
    light+=gaslight()*max(v.uv.y,0.)*(.17+.38*base);
    light+=polish*(sky*eye*1.04+vec3f(1.,.71,.42)*moon*.43*visible);
    light+=boulevard_pool(v,normal,base,polish);
    return passing(v,normal,light,base,polish);
}
