// Slice a world-locked field separately in the primary lens and every mirror.
// The mesh supplies raster coverage, not the visible boundary of the gas.
fn plumeVertex(pos:vec3f,uv:vec2f,m:mat4x4f,tint:vec4f,params:vec4f,motion:vec4f)->Varying {
    let style=u32(params.w);
    let center=m[3].xyz;
    var q=pos;
    var p=center;
    var aspect=0.;
    let forward=vec3f(f.vp[0].w,f.vp[1].w,f.vp[2].w);
    let right=normalize(f.inv[0].xyz);
    let up=normalize(f.inv[1].xyz);
    if style==185u {
        let z=params.y;
        let corner=(uv*2.-1.)*sqrt(1.-z*z);
        aspect=motion.w;
        if aspect>0. {
            // Slice the ellipsoid in camera depth, including in a mirror.
            // Its short axis stays aligned to the impact normal.
            let n=m[1].xyz;
            let toCenter=motion.xyz-f.eye_time.xyz;
            let ray=select(forward,normalize(toCenter),dot(toCenter,toCenter)>.000001);
            let axis=normalize(ray+(1./aspect-1.)*n*dot(n,ray));
            let u=normalize(cross(axis,select(up,right,abs(dot(axis,up))>.95)));
            let v=cross(u,axis);
            q=u*corner.x+v*corner.y+axis*z;
            p=motion.xyz+m[0].x*(q+(aspect-1.)*n*dot(n,q));
        } else {
            q=right*corner.x+up*corner.y+forward*z;
            p=motion.xyz+m[0].x*q;
        }
    } else if style==187u && params.z<0. {
        p=bendPoint((m*vec4f(pos,1.)).xyz);
    } else if style==187u {
        // Shared corner noise keeps adjacent facets closed. Split a thicker
        // heel from a thin sheared edge; every eight-corner hull is distinct.
        let salt=motion.w*38.;
        let chip=vec3f(ember_hash(pos+salt),ember_hash(pos+salt+9.),ember_hash(pos+salt+16.));
        let slope=select(pos.x,-pos.x,motion.w>.5);
        q.x=pos.x*(.42+.62*chip.x)+.18*pos.y+.18*pos.z;
        q.z=pos.z*(.48+.56*chip.z)*(.86+.74*slope)+pos.x*(motion.w-.5)*.54;
        q.y=select(-.5,-.5+(.47+.5*chip.y)*(.88-.79*slope),pos.y>0.);
        p=(m*vec4f(q,1.)).xyz;
    } else if style==189u {
        p=(m*vec4f(pos,1.)).xyz;
    } else {
        let axis=m[0].xyz;
        let offset=f.eye_time.xyz-center;
        let view=select(-forward,normalize(offset),dot(offset,offset)>.000001);
        let across=cross(axis,view);
        let tangent=select(right,normalize(across),dot(across,across)>.00000001);
        let pixels=2.*max(.05,dot(center-f.eye_time.xyz,forward))/(f.screen.y*f.screen.z);
        let width=max(3.3*pixels,m[2].z);
        let along=axis+cross(view,tangent)*width;
        p=center+along*(uv.x-.5)+tangent*(uv.y-.5)*width;
    }
    return Varying(f.vp*vec4f(p,1.),p,forward,uv,tint,params,q,aspect,motion.xyz);
}

// Room illumination sampled for airborne dust and pyroclastic smoke so clouds
// inherit the lamps' warmth, darken on their shadow side, and never float flat.
fn plume_room_light(p:vec3f,n:vec3f)->vec3f {
    let power=.05+.95*f.weather.x;
    let lookup=volume_uv(p);
    let lamp=energy(lookup).rgb*power;
    let beam=textureSampleLevel(direct,tiles,lookup,0.).xyz*2.-1.;
    let to_lamp=normalize(beam+vec3f(0.,.05,0.));
    let strength=saturate(length(beam)*1.4);
    let wrap=mix(.45,saturate(.30+.70*dot(n,to_lamp)),strength);
    let sky_fill=overhead()*(.35+.65*saturate(.5+.5*n.y))*(.12+.88*f.air.x);
    return lamp*wrap+sky_fill+vec3f(.014,.012,.018)*power;
}

// The plaster and masonry dust released by the facing takes the room's lamps,
// darkens inside its dense shadow core, and carries the detonation flash outward.
fn spallDust(v:Varying,r:f32)->vec4f {
    let t=v.tint.z;
    let a=v.local*4.3+v.tint.x*67.-vec3f(.7,2.8,-.6)*t;
    let cloud=ember_noise(a);
    let roll=ember_noise(a.yzx*2.71+cloud*2.3);
    let grit=ember_noise(a.zxy*8.13+roll*1.53);
    let swirl=vec2f(a.x+.31*a.z,a.y-.51*a.z);
    let powder=fibres(swirl*19.3+grit*3.77);
    let fines=fibres(swirl*53.1+powder*2.37);
    let torn=.52*(cloud-.5)+.41*(roll-.5)+.32*(grit-.5)+.27*(powder-.5)+.18*(fines-.5);
    let edge=1.-smoothstep(.67,.97,r-.64*torn);
    let fill=1.-smoothstep(.84,.98,r);
    let density=(edge*8.2+.29)*fill;
    let near=smoothstep(.05,.24,1./v.clip.w);
    let ground=smoothstep(.0,min(.13,v.params.x*.045),v.p.y-min(0.,v.intrinsic.y));
    let opacity=1.-exp(-v.params.z*v.tint.a*density*near*ground);
    // Directional normal across the expanding dust billow for true light/shadow side.
    let n_raw=v.local+vec3f(cloud-.5,roll-.5,grit-.5)*.95+vec3f(0.,.18,0.);
    let n=n_raw*inverseSqrt(max(1e-6,dot(n_raw,n_raw)));
    let room=plume_room_light(v.p,n);
    let self_ao=saturate(.22+.78*(.45+.55*r-.55*torn));
    let plaster=mix(vec3f(.14,.12,.11),vec3f(.46,.40,.34),saturate(.38+.30*v.local.y-.95*torn));
    let dust=plaster*room*self_ao*2.4;
    let dist=length(v.p-v.intrinsic)/max(.01,v.params.x);
    let heat=v.tint.y*exp(-t*18.)*(1.-smoothstep(.02,.64,dist+.44*torn));
    let light=vec3f(2.1,.42,.036)*heat*(.24+roll)+vec3f(3.2,1.65,.55)*heat*heat*heat;
    return vec4f(dust+light,opacity);
}

fn plumeGas(v:Varying)->vec4f {
    let step=v.params.z;
    let heat=v.tint.y;
    let phase=v.tint.x*vec3f(27.,61.,12.);
    let q=v.local;
    let r=length(q);
    if r>=.98 {discard;}
    if v.satin>0. {return spallDust(v,r);}
    // A vortex around the updraft turns the head outwards and back down.
    let clock=v.tint.z;
    let torus=length(q.xz);
    let d=vec2f(torus-.44,q.y-.085);
    let turn=clock*.91/(1.+4.*dot(d,d));
    let cs=vec2f(cos(turn),sin(turn));
    let rolled=vec2f(dot(d,cs*vec2f(1.,-1.)),dot(d.yx,cs))-d;
    let roll_axis=vec3f(q.xz*(rolled.x/max(.47,torus)),rolled.y).xzy;
    let flow=q+roll_axis-vec3f(.053*clock,.195*clock,-.063*clock);
    let p=flow*3.13+phase;
    let lobe=ember_noise(p);
    let spin=ember_noise(p.yzx+vec3f(17.,23.,7.));
    let curl=p*2.24+vec3f(lobe,spin,spin-lobe)*2.14;
    let roll=ember_noise(curl);
    let turbulent=ember_noise(curl.zxy*2.43+roll*1.63);
    let grain=fibres((curl.xy+.71*curl.z)*5.83+turbulent*1.76);
    let fray=fibres((curl.yz-.58*curl.x)*13.67+grain*2.6);
    let ripple=.58*(lobe-.5)+.36*(spin-.5)+.31*(roll-.5)+.17*(turbulent-.5)+.09*(grain-.5)+.06*(fray-.5);
    let body=.635-r+.93*ripple;
    let edge=1.-smoothstep(.79,.98,r);
    let clump=smoothstep(-.047,.096,body);
    let density=edge*(clump*7.4+.61*smoothstep(-.21,.0,body));
    let vein=.64*roll+.41*turbulent+.18*grain+.13*fray-.68;
    let fuel=.77-.97*r+.55*vein+.37*(spin-.5)+.19*(lobe-.5)+.32*ripple-.015*q.y;
    let burn=smoothstep(.15,.36,fuel-.64*(1.-heat))*smoothstep(.03,.39,heat);
    let hot=smoothstep(.20,.74,fuel-.46*(1.-heat));
    let white=hot*hot*hot*hot*(.76+.24*heat);
    let light=vec3f(.95,.038,.001)+vec3f(1.95,.46,.018)*hot+vec3f(2.8,2.95,1.25)*white;

    // Dense rolling charcoal-soot folds take real directional room lighting on
    // their outer crown while catching deep warm fire scatter inside cracks.
    let n_raw=q+vec3f(lobe-.5,spin-.5,roll-.5)*1.15+vec3f(0.,.22,0.);
    let n=n_raw*inverseSqrt(max(1e-6,dot(n_raw,n_raw)));
    let room=plume_room_light(v.p,n);
    let scatter=clamp(.52+.44*q.y+.34*spin-.48*roll-.52*vein-.22*clump,0.,1.);
    let soot_albedo=mix(vec3f(.016,.014,.017),vec3f(.24,.20,.17),scatter*scatter);
    let ash=soot_albedo*(.18+room*2.6);
    let inner_fire=vec3f(.62,.105,.012)*heat*heat*smoothstep(-.12,.38,fuel)*(.25+scatter);
    let smoke=ash+inner_fire;

    // Resolve partial sections where the ray hits the deck or near plane.
    let span=v.params.x*step;
    let slope=abs((v.p.y-f.eye_time.y)*v.clip.w);
    let ground=smoothstep(.026,.026+span*(.18+1.45*slope),v.p.y-min(0.,v.intrinsic.y));
    let near=smoothstep(.05,.05+span,1./v.clip.w);
    let alpha=1.-exp(-step*density*v.tint.a*near*ground);
    let exposure=.51+.49*smoothstep(.35,1.08,distance(f.eye_time.xyz,v.intrinsic)/max(.01,v.params.x));
    return vec4f(mix(smoke,light*exposure,burn),alpha);
}

// Panel-space coordinates keep the broken bond and mortar continuous around
// the reveal and through a move, restoration or change of viewing side.
fn spallStone(v:Varying,n:vec3f,dp:vec3f,dq:vec3f)->vec4f {
    let p=v.local;
    let m=p.xy+p.z*vec2f(.65,.27);
    let pixel=max(length(dp),length(dq));
    let pores=mix(ember_noise(p*48.),.5,smoothstep(.014,.04,pixel));
    let grit=mix(fibres(m*162.+pores*1.8),.5,smoothstep(.003,.013,pixel));
    let chips=ember_noise(p*13.+pores*1.14);
    let rough=(chips-.5)*.69+(pores-.5)*.43+(grit-.5)*.32;
    let st=vec2f(p.x,p.y)+vec2f(.033,-.021)*rough;
    let row=floor(st.y/.19);
    let brick=vec2f(st.x/.39+row*.5,st.y/.19);
    let joint=(.5-abs(fract(brick)-.5))*vec2f(.39,.19);
    let edge=min(joint.x,joint.y);
    let aa=min(.024,.75*pixel);
    let seam=1.-smoothstep(.003-aa,.011+aa,edge+.011*rough);
    let bed=ember_hash(vec3f(floor(brick),.73));
    let brickColor=mix(vec3f(.122,.056,.043),vec3f(.46,.212,.114),bed);
    let lime=vec3f(.49,.386,.277);
    let exposed=mix(brickColor,vec3f(.089,.066,.053),seam);
    let depth=abs(p.z)/v.params.x;
    let d=v.uv.x/max(.01,v.uv.y);
    let gouge=d+.112*rough;
    let mortar=smoothstep(.77,.93,depth+.24*rough);
    var core=mix(exposed,lime,mortar);
    let skin=pow(v.tint.rgb,vec3f(2.2));
    var coat=skin;
    if v.params.y>0. {
        let scale=vec2f(1.6,.41);
        let wood=textureSampleGrad(oak,tiles,v.p.xy*scale,dp.xy*scale,dq.xy*scale).rgb;
        let inlay=marquetry(p.xy,v.params.y,wood,clamp(.46*pixel,.00048,.024));
        coat=inlay.base*mix(skin,vec3f(1.),saturate(inlay.metal+.19));
        core=vec3f(.34,.165,.074)*(.51+wood)*(.6+.7*pores);
    } else {
        let end=abs(n.x)>abs(n.z);
        let coord=select(v.p.xy,v.p.zy,end);
        let du=select(dp.xy,dp.zy,end);
        let dv=select(dq.xy,dq.zy,end);
        coat*=.86+.20*textureSampleGrad(wall,tiles,coord*.475,du*.475,dv*.475).a;
    }
    let ash=mix(vec3f(.009,.007,.009),coat,smoothstep(.28,.56,gouge));
    let broken=1.-smoothstep(.15,.29,gouge+.075*(bed-.5));
    let shade=.61+.39*depth;
    let grain=clamp(.63+.57*grit+.87*rough,.16,1.54);
    let base=mix(ash,core*shade,broken)*mix(grain,1.,smoothstep(.31,.57,gouge));
    var surface=v;
    surface.n=n;
    surface.params=vec4f(.91,0.,0.,111.);
    return vec4f(radiance(surface,n,base,false,false),1.);
}

fn plumePixel(v:Varying,style:u32,dp:vec3f,dq:vec3f)->vec4f {
    if style==185u {return plumeGas(v);}
    let age=v.params.x;
    let salt=v.tint.x;
    let heat=v.tint.y;
    let q=2.*v.uv-1.;
    // Style 187: Flying rubble shards & plaster chips lit by room lamps + scorch.
    if style==187u {
        let normal=normalize(cross(dq,dp));
        let n=faceForward(normal,v.p-f.eye_time.xyz,normal);
        if v.params.z<0. {return spallStone(v,n,dp,dq);}
        let grit=.54+.64*ember_noise(v.local*22.);
        let fine=.85+.30*ember_noise(v.local*64.);
        let rock=pow(v.tint.rgb,vec3f(2.2));
        let blast_dir=normalize(v.intrinsic-v.p+vec3f(1e-5));
        let rim=saturate(dot(n,blast_dir));
        let room=plume_room_light(v.p,n);
        let soot_side=mix(1.,.42,rim*smoothstep(.0,.5,v.params.z+.3));
        let glow=vec3f(1.45,.36,.038)*v.params.z*rim;
        return vec4f((rock*soot_side*room*1.65+glow)*grit*fine,1.);
    }
    // Style 188: Incandescent blast sparks & hot shrapnel streaks (pure blackbody,
    // no cyan/magenta sci-fi streaks).
    if style==188u {
        let x=v.uv.x;
        let y=q.y/(.51+.49*x);
        let flare=exp2(-8.*y*y);
        let tail=smoothstep(.0,.72,x)*(1.-smoothstep(.76,1.,x));
        let temp=flare*(.24+.76*x)*(.35+.65*heat);
        let color=mix(vec3f(2.4,.22,.015),vec3f(8.5,5.0,1.75),temp);
        let cool_spark=mix(vec3f(1.4,.34,.04),vec3f(4.2,2.1,.55),x);
        let out_col=mix(color,cool_spark,v.tint.z*.55);
        return vec4f(out_col,tail*(.72*flare+.24*(1.-smoothstep(.0,1.,abs(y))))*v.tint.a);
    }
    // Style 189: Physical compressed-air dust & blast-wave condensation front —
    // warm airborne plaster mist lit by room lamps & blast flash, zero cyan ring.
    if style==189u {
        let r=length(q);
        if r<.38 || r>.99 {discard;}
        let a=q/r;
        let torn=fibres(a*5.4+salt*88.);
        let gust=fibres(q*14.+torn*1.31);
        let spray=fibres(q*43.+gust*2.);
        let d=r-.755-.09*(torn-.5)-.084*(gust-.5)-.037*(spray-.5);
        let sweep=exp2(-72.*d*d);
        let shear=exp2(-640.*d*d);
        let rupture=smoothstep(.68,1.15,torn*.70+gust*.55+spray*.45);
        let room=plume_room_light(v.p,vec3f(0.,1.,0.));
        let dust_col=vec3f(.42,.35,.29)*(.35+room*1.6)+vec3f(.95,.46,.16)*shear*heat;
        let alpha=(.15*sweep+.10*shear)*rupture*v.tint.a;
        return vec4f(dust_col,alpha);
    }
    // Style 186: Trailing smoke & plaster ribbons behind flying rubble chunks.
    let p=vec2f(v.uv.x*5.89-age*1.63,q.y*1.87)+salt*156.;
    let drift=fibres(p);
    let flow=p+vec2f(1.2,1.5)*(drift-.5);
    let billow=fibres(flow*2.47);
    let wisp=fibres(flow*6.8+billow*1.77);
    let grit=fibres(flow*14.+wisp*2.56);
    let noise=drift*.65+billow*.48+wisp*.27+grit*.21-.805;
    let width=abs(q.y+.48*(drift-.5));
    let taper=(1.-smoothstep(.45,.99,abs(q.x)))*(1.-smoothstep(.74,.99,abs(q.y)));
    let shape=width+.45*q.x*q.x;
    let thickness=smoothstep(-.06,.34,.48-shape+noise*1.32)*taper;
    let room=plume_room_light(v.p,vec3f(0.,1.,0.));
    let soot_col=mix(vec3f(.025,.020,.022),vec3f(.34,.29,.25),saturate(.68-noise-width+.24*v.tint.z));
    let lit=soot_col*(.22+room*2.1)+vec3f(1.05,.24,.032)*heat*heat*(1.-v.uv.x)*(.14+v.tint.z);
    return vec4f(lit,thickness*v.tint.a*.72);
}
