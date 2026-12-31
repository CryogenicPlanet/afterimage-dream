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
            let tc2=dot(toCenter,toCenter);
    let ray=select(forward,toCenter*inverseSqrt(max(tc2,.000001)),tc2>.000001);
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
        let off2=dot(offset,offset);
        let view=select(-forward,offset*inverseSqrt(max(off2,.000001)),off2>.000001);
        let across=cross(axis,view);
        let ac2=dot(across,across);
        let tangent=select(right,across*inverseSqrt(max(ac2,.00000001)),ac2>.00000001);
        let pixels=2.*max(.05,dot(center-f.eye_time.xyz,forward))/(f.screen.y*f.screen.z);
        let width=max(3.3*pixels,m[2].z);
        let along=axis+cross(view,tangent)*width;
        p=center+along*(uv.x-.5)+tangent*(uv.y-.5)*width;
    }
    return Varying(f.vp*vec4f(p,1.),p,forward,uv,tint,params,q,aspect,motion.xyz);
}

// The dust released by the facing carries the flash out to the perimeter.
// The uncompressed coordinate follows each lobe as it leaves the wall.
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
    let dust=mix(vec3f(.014,.010,.011),vec3f(.235,.178,.139),saturate(.39+.28*v.local.y-1.35*torn));
    let distance=length(v.p-v.intrinsic)/v.params.x;
    let heat=v.tint.y*exp(-t*19.)*(1.-smoothstep(.02,.62,distance+.46*torn));
    let light=vec3f(1.79,.31,.029)*heat*(.24+roll)+vec3f(2.31,1.13,.42)*heat*heat*heat;
    return vec4f(dust*(.6+.4*f.weather.x)+light,opacity);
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
    let density=edge*(clump*7.1+.61*smoothstep(-.21,.0,body));
    let vein=.64*roll+.41*turbulent+.18*grain+.13*fray-.68;
    let fuel=.77-.97*r+.55*vein+.37*(spin-.5)+.19*(lobe-.5)+.32*ripple-.015*q.y;
    let burn=smoothstep(.13,.34,fuel-.63*(1.-heat))*smoothstep(.03,.39,heat);
    let hot=smoothstep(.19,.72,fuel-.45*(1.-heat));
    let white=hot*hot*hot*hot*(.76+.24*heat);
    let light=vec3f(.91,.031,.001)+vec3f(1.69,.365,.012)*hot+vec3f(2.06,2.61,1.08)*white;
    let scatter=clamp(.62+.43*q.y+.36*spin-.47*roll-.55*vein-.18*clump,0.,1.);
    let ash=mix(vec3f(.014,.012,.018),vec3f(.235,.197,.161),scatter*scatter)*(.52+.48*f.weather.x);
    let smoke=ash+vec3f(.41,.072,.011)*heat*heat*smoothstep(-.09,.36,fuel)*(.33+scatter);
    // Resolve partial sections where the ray hits the deck or near plane.
    let span=v.params.x*step;
    let slope=abs((v.p.y-f.eye_time.y)*v.clip.w);
    let ground=smoothstep(.026,.026+span*(.18+1.45*slope),v.p.y-min(0.,v.intrinsic.y));
    let near=smoothstep(.05,.05+span,1./v.clip.w);
    let alpha=1.-exp(-step*density*v.tint.a*near*ground);
    let exposure=.51+.49*smoothstep(.35,1.08,distance(f.eye_time.xyz,v.intrinsic)/v.params.x);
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
    let skin=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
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
    if style==187u {
        let cn=cross(dq,dp);
        let normal=cn*inverseSqrt(max(1e-12,dot(cn,cn)));
        let n=faceForward(normal,v.p-f.eye_time.xyz,normal);
        if v.params.z<0. {return spallStone(v,n,dp,dq);}
        let grit=.52+.69*ember_noise(v.local*22.);
        let rock=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
        let rim=saturate(dot(n,normalize(v.intrinsic-v.p)));
        let lamp=energy(volume_uv(v.p+.079*n)).rgb;
        let skylight=vec3f(.32,.26,.23)*saturate(dot(n,vec3f(-.36,.86,.26)));
        let light=vec3f(.12,.083,.107)+skylight+.41*lamp;
        let glow=vec3f(1.24,.32,.041)*v.params.z*rim;
        return vec4f((rock*light*(.24+.76*f.weather.x)+glow)*grit,1.);
    }
    if style==188u {
        let x=v.uv.x;
        let y=q.y/(.51+.49*x);
        let flare=exp2(-7.*y*y);
        let tail=smoothstep(.0,.74,x)*(1.-smoothstep(.76,1.,x));
        let ghost=mix(vec3f(.19,.83,1.72),vec3f(1.12,.24,.57),x);
        let color=mix(vec3f(2.8,.19,.014),vec3f(7.,3.82,1.22),flare*(.27+.73*x)*(.33+.67*heat));
        return vec4f(mix(color,ghost,v.tint.z),tail*(.71*flare+.29*(1.-smoothstep(.0,1.,abs(y))))*v.tint.a);
    }
    if style==189u {
        let r=length(q);
        if r<.39 || r>.99 {discard;}
        let a=q/r;
        let torn=fibres(a*5.4+salt*88.);
        let gust=fibres(q*14.+torn*1.31);
        let spray=fibres(q*43.+gust*2.);
        let d=r-.755-.09*(torn-.5)-.084*(gust-.5)-.037*(spray-.5);
        let sweep=exp2(-96.*d*d);
        let line=exp2(-1370.*d*d);
        let fringe=exp2(-1790.*(d+.038)*(d+.038));
        let rupture=smoothstep(.76,1.13,torn*.72+gust*.55+spray*.42);
        let pressure=.21*sweep+.16*line+.116*fringe;
        return vec4f(vec3f(.52,.29,.17)+vec3f(.04,.47,.73)*fringe+.28*line,pressure*rupture*v.tint.a);
    }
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
    let soot=mix(vec3f(.018,.011,.012),vec3f(.33,.26,.191),saturate(.71-noise-width+.26*v.tint.z));
    let lit=soot+vec3f(.94,.19,.027)*heat*heat*(1.-v.uv.x)*(.13+v.tint.z);
    return vec4f(lit,thickness*v.tint.a*.69);
}
