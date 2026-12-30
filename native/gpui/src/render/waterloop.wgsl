// Local fluid tick is the same signed clock as the wheel and float.
// The second UV coordinate measures seconds along a streamline.
fn waterloop_motion(style:u32,p:vec3f,uv:vec2f,t:f32)->vec3f {
    let phase=uv.y-t;
    if style==115u || style==122u {
        let lane=uv.x-.5;
        let chop=sin(13.*phase+lane*8.+.7*sin(5.*phase-lane*11.))+.57*sin(23.*phase-lane*12.);
        let side=smoothstep(.27,.5,abs(lane));
        // Confine the big waves to the channel. The falling film accelerates
        // away from the lip, gathering folds perpendicular to its surface.
        let fall=smoothstep(2.7,2.9,p.z)*smoothstep(.88,1.22,p.y)*(1.-smoothstep(2.75,3.55,p.y));
        let kick=exp(-4.*length(p.xz-vec2f(.51,3.5)))*(1.-smoothstep(.9,1.26,p.y));
        // The seam identifies two different time coordinates. Pin its
        // endpoints so opposing wave phases cannot open a hairline crack.
        let mouth=abs(p.x)+max(0.,abs(p.z+3.5)-.61)+min(abs(p.y-.4),abs(p.y-4.52));
        let ripple=smoothstep(0.,.22,mouth)*(.023-.017*side+.051*kick)*chop;
        return p+vec3f(.027*chop*fall,ripple,.017*fall*sin(12.*phase+lane*23.));
    }
    if style==117u {
        let crest=exp(-3.*length(p-vec3f(.71,1.,3.5)));
        let hop=(p.y-.88)*crest*(.63*sin(uv.x*5.+t*12.)+.33*sin(uv.x*8.7+t*21.));
        return p+vec3f(.038*uv.y*sin(16.*phase+uv.x*9.),hop,.041*uv.y*cos(18.*phase-.38*uv.x));
    }
    return p;
}
fn dispersion(phase:f32)->vec3f {
    let split=.5+.5*cos(phase+vec3f(.0,2.0943951,4.18879));
    return split*split*split*split+.003;
}
// Two travelling wave trains focus light into short, branching filaments.
// Use the same water clock on the receiving stone as on the film itself.
fn waterloop_light(q:vec2f,t:f32)->vec3f {
    let warp=fibres(q*2.3+vec2f(-.62,.24)*t);
    let a=fibres(q*5.4+vec2f(warp+.36*t,warp*1.61-.75*t));
    let b=fibres(q.yx*8.7+vec2f(-t,.46*t)+a*1.31);
    let web=exp(-31.*abs(.61*a+.39*b-.52));
    return (vec3f(.21,.52,1.)+.62*dispersion(6.*warp+t))*(.28+.5*warp+web*.84);
}
fn waterloop_stream(v:Varying,id:u32,base:vec3f,n:vec3f,view:vec3f,pixel:f32)->vec4f {
    let lane=v.uv.x;
    let t=v.satin;
    let dt=v.uv.y-t;
    let p=v.local;
    let rim=id==16u;
    let ice=vec3f(.48,.73,1.);
    if rim && p.y<.024 {
        let scatter=fibres(p.xz*33.+t*1.73);
        let wave=sin(lane*29.-t*11.+.9*sin(v.uv.y*31.4)+1.4*scatter);
        let wash=exp(-lane*2.6)*(.48+pow(.5+.5*wave,5.)+.67*scatter);
        return vec4f(wash*(ice+.48*dispersion(14.*scatter)), .87-.54*lane);
    }
    if id==17u {
        // A glassy neck above the free fall, separating into droplets below.
        let u=v.uv.y;
        let wet=fibres(vec2f(lane*1.7,dt*8.));
        let wave=fibres(vec2f(lane*3.7,dt*15.)+wet*1.7);
        let pearl=fibres(vec2f(lane*6.3,dt*26.)+wave);
        let film=smoothstep(.17,.68,wet*.49+wave*.27+pearl*.24+.23-.48*u);
        let crest=smoothstep(.53,.83,.48*wave+.52*pearl);
        let beam=dispersion(2.7*floor(lane)+dt*3.+wet*3.8);
        let strand=abs(2.*fract(lane)-1.);
        let edge=exp(-12.*abs(strand-.69+.52*(wave-.5)));
        let sheen=.074+.48*edge+.71*crest;
        let beads=smoothstep(.48,.8,pearl+.21*wave);
        return vec4f(ice*sheen+beam*(.074+crest*1.72),film*(.44+.47*edge)+.62*crest*beads);
    }
    let folded=id==22u && p.z<0.;
    let edge=pow(saturate(abs(2.*lane-1.)),6.);
    let wet=select(edge,1.,rim);
    let fall=select(1.-smoothstep(.42,.98,abs(n.y)),0.,rim);
    // Eddies draw the small crests across the main current. At grazing
    // angles suppress the capillary waves before they become subpixel.
    let strength=1.-smoothstep(.007,.036,pixel);
    let flow=vec2f(lane,dt+select(0.,v.uv.y*1.42,folded));
    let swell=fibres(flow*vec2f(4.7,4.1));
    let eddy=fibres(vec2f(lane*8.3,v.uv.y*8.7-t*6.5)+1.47*swell);
    let bend=vec2f(.079*(eddy-.5)+.047*(swell-.5),.045*(swell-.5)-.026*(eddy-.5));
    let shear=flow+bend;
    let wave=fibres(shear*vec2f(14.,12.6)+.98*eddy);
    let roll=fibres(shear*vec2f(33.,19.)+.84*wave);
    let cap=vec2f(lane*111.,v.uv.y*127.-t*9.)+vec2f(1.42*roll,.83*wave)+bend*17.;
    let facet=mix(.5,fibres(cap),strength);
    let dust=mix(.5,fibres(cap.yx*2.32+.95*facet),strength);
    let filament=mix(.5,fibres(vec2f(173.*(lane+.37*bend.x),17.*flow.y)+.51*roll),strength);
    let rough=vec3f(wave-.5,roll-.5,eddy-.5)+.39*vec3f(facet-.5,dust-.5,roll-.5);
    let ray=normalize(n+(.64+.3*fall)*rough);
    let r=reflect(-view,ray);
    let sky=dome(r);
    let fresnel=pow(saturate(1.-abs(dot(view,ray))),3.);
    let crest=smoothstep(.47,.89,.41*wave+.35*roll+.24*facet);
    let caustic=smoothstep(.4,.82,.64*swell+.36*eddy);
    let pearl=smoothstep(.55,.83,.34*filament+.36*facet+.30*dust);
    let silk=exp(-22.*abs(r.y-.22+r.x*.27));
    let split=dispersion(4.7*swell+7.2*lane+dt*2.6+eddy*.92);
    let flash=dispersion(10.*lane+dt*1.34+wave*4.+roll*2.+r.x*.34);
    let chroma=(.28+1.08*wet+.25*fall)*(.66+.36*strength);
    var rgb=base*(.052+.16*wave)+vec3f(.002,.006,.02);
    rgb+=sky*(.27+.68*fresnel)+ice*(.031*fresnel+.31*silk);
    let scatter=.06+3.02*filament*dust;
    rgb+=chroma*(.036+1.47*caustic+1.54*crest)*(.19*flash+.81*split)*scatter;
    rgb+=(ice*.72+.87*flash)*(.05*crest+pearl*(.57+.86*wet+.44*fall));
    rgb+=ice*pow(saturate(.54*facet+.46*filament),9.)*(.82+1.42*fall);
    // White air entrained at the paddle and hydraulic jump. The surge
    // spreads downstream through the low channel, breaking into foam.
    let strike=length((p.xy-vec2f(-.17,2.71))*vec2f(1.6,1.));
    let jet=exp(-4.6*strike)*smoothstep(2.76,2.99,p.z);
    let d=p.xz-vec2f(.513,3.5);
    let splash=length(vec2f(d.x*select(1.7,.74,d.x>0.),max(0.,abs(d.y)-.22)));
    let churn=exp(-3.3*splash)*(1.-smoothstep(.94,1.31,p.y));
    let froth=.59*jet+.81*churn+.12*fall;
    rgb+=ice*froth*(.12+.27*roll+1.23*pearl+.31*facet);
    if rim {
        let bevel=exp(-25.*abs(lane-.174))+.38*exp(-21.*abs(lane-.874));
        rgb+=bevel*(.43*ice+split*1.94)*(.17+1.58*wave);
        rgb*=.26+.62*pow(abs(2.*lane-1.),2.7);
    }
    let a=select(.81+.14*edge,.83,rim);
    return vec4f(rgb,clamp(a-.22*fall+select(0.,.07,folded)+.16*froth,.33,.96));
}

fn waterloop_floor(v:Varying,base:vec3f,n:vec3f,view:vec3f,pixel:f32)->vec3f {
    let q=v.local.xz;
    let slabs=q/vec2f(1.25,1.125);
    let tile=floor(slabs);
    let seams=abs(fract(slabs+.5)-.5);
    let joint=1.-smoothstep(.001,.005+pixel*.54,min(seams.x,seams.y));
    let mottling=fibres(q*1.64)+.29*fibres(q*11.);
    let wet=smoothstep(.15,.8,mottling);
    // The court is high above the room's shadow atlas. Soften contact
    // from the nearest pier, the low channel and the mill's sole plates.
    let bank=q-vec2f(clamp(q.x,-2.25,2.25),0.);
    let d=abs(length(bank)-3.5);
    let a=atan2(max(.00001,-bank.x),-bank.y);
    let to_pier=abs(fract((a*3.5+2.25)/2.615+.5)-.5)*2.615;
    let pier=vec2f(max(0.,d-.46),max(0.,to_pier-.34));
    let col=mix(1.,smoothstep(.0,.51,length(pier)),1.-smoothstep(-2.29,-1.89,q.x));
    let bank_shadow=smoothstep(.41,1.14,d);
    let truss=max(abs(abs(q-vec2f(-.75,3.5))-vec2f(.66,.71))-vec2f(.155,.142),vec2f(0.));
    let ambient=select(col,bank_shadow,q.x>=0.)*smoothstep(.0,.37,length(truss));
    let spill=distance(q,vec2f(-.16,3.5));
    let tower=distance(q,vec2f(0.,-3.5));
    let pool=exp(-.7*spill*spill)+exp(-.78*tower*tower);
    var light=base*vec3f(.41,.47,.65)*(.55+.16*grain(tile)+.32*mottling);
    let bounce=.077*pool+.047*exp(-2.7*d);
    light+=waterloop_light(q,v.satin)*bounce;
    if f.scene.z==0. && abs(v.p.y-f.fabric.z)<.02 {
        let uv=v.clip.xy/f.screen.xy;
        let step_uv=vec2f(.0009,.0033)*(1.4-.78*wet);
        let reflection=uv+vec2f(fibres(q*4.)-.5,fibres(q*6.)-.5)*step_uv*1.7;
        var image=textureSampleLevel(pavement,clamp_linear,reflection,0.).rgb*.32;
        for (var i=0u;i<5u;i++) {
            let t=f32(i)*2.4;
            let shift=vec2f(cos(t),sin(t))*step_uv*sqrt(f32(i)+1.);
            image+=textureSampleLevel(pavement,clamp_linear,reflection+shift,0.).rgb*.136;
        }
        let coat=.038+.12*wet+.061*pool+.18*pow(saturate(1.-dot(n,view)),3.);
        light+=image*coat/(1.+dot(image,vec3f(.13,.21,.08)));
    }
    return light*(1.-.51*joint)*(.22+.78*ambient)*(.39+.61*smoothstep(.44,1.07,tower));
}

fn waterloop_pixel(v:Varying,id:u32,base:vec3f,pixel:f32)->vec4f {
    let p=v.local;
    let view=normalize(f.eye_time.xyz-v.p);
    let n=faceForward(normalize(v.n),-view,normalize(v.n));
    if (id>=15u && id<=17u) || id==22u {return waterloop_stream(v,id,base,n,view,pixel);}
    if id==11u && abs(p.y)<.001 && n.y>.95 {
        return vec4f(waterloop_floor(v,base,n,view,pixel),1.);
    }
    let r=reflect(-view,n);
    let edge=pow(saturate(1.-dot(n,view)),3.);
    let day=f.air.x;
    let key=normalize(vec3f(-.73,.52,.38));
    let sun=normalize(mix(key,f.moon.xyz,day*.76));
    let key_light=saturate(.15+.85*dot(n,sun));
    let back=saturate(dot(n,vec3f(.23,.6,-.76)));
    let skylight=(.71+.28*n.y)*mix(vec3f(.135,.124,.24),vec3f(.46,.58,.73),day);
    let diffuse=skylight+vec3f(1.,.65,.38)*key_light*(.56+.34*day)+vec3f(.17,.21,.31)*back;
    let grain_uv=p.xz+vec2f(.38,.87)*p.y;
    let grain0=fibres(grain_uv*4.);
    let grain1=fibres(grain_uv*31.);
    if id==11u {
        let vein=1.-smoothstep(.0,.058,abs(grain0+.18*grain1-.39));
        let panel=abs(fract(p.y*2.2+.5)-.5);
        let seam=(1.-smoothstep(.002,.012+pixel*.68,panel))*(1.-abs(n.y));
        let travertine=.71+.29*grain0+.16*grain1-.082*vein-.34*seam;
        let ambient=.48+.52*smoothstep(.02,.74,p.y);
        let rim=vec3f(.34,.61,.81)*edge*.23;
        let d=abs(length(p.xz-vec2f(clamp(p.x,-2.25,2.25),0.))-3.5);
        let upper=abs(p.y-4.03);
        let glow=exp(-2.61*(d+upper))*(.67+.46*grain0);
        let wash=.075*exp(-.88*upper-1.86*d)+.083*exp(-1.9*abs(p.y-.73)-3.2*d)*step(.0,p.x);
        let leak=waterloop_light(grain_uv,v.satin)*wash;
        let stone_color=base*(diffuse*(.094+day*.63)+glow*vec3f(.15,.13,.31)+leak)*ambient*travertine;
        return vec4f(stone_color+rim*.28+base*v.params.z*.09,1.);
    }
    if id==5u {
        return vec4f(base*(.69+.68*edge)+dome(r)*.4, v.tint.a);
    }
    if id==9u {return vec4f(base*(v.params.z+diffuse),v.tint.a);}
    let graininess=.82+.17*grain1+.12*grain0;
    let metal=v.params.y;
    let sky=dome(r);
    let ribbon=exp(-abs(r.y+.27*r.x-.26)*13.);
    let lobe=pow(saturate(dot(r,sun)),33.);
    let hot=vec3f(1.,.73,.39)*(lobe*1.59+.63*ribbon);
    let reflection=sky*(1.34+.8*edge)+hot+vec3f(.21,.35,.53)*edge;
    var lit=base*diffuse*(1.-.43*metal)+reflection*mix(vec3f(.072),base,metal);
    lit+=base*v.params.z;
    if id==1u {lit*=.88+.25*fibres(grain_uv*vec2f(146.,13.));}
    lit*=.31+day*.61;
    // The wheel's vertices use axle coordinates. Rotate them back into the
    // stationary light shed by the water, including the rear brass race.
    if v.uv.x<0. {
        let angle=v.uv.x*v.satin;
        let xy=mat2x2f(cos(angle),sin(angle),-sin(angle),cos(angle))*p.xy;
        let distance_to_jet=length(xy-vec2f(.58,.98));
        let shine=exp(-1.42*distance_to_jet)+.47*exp(-1.6*length(xy-vec2f(1.26,-.85)));
        let water=waterloop_light(xy,v.satin);
        // The concentric brass work picks up a narrow streak of skylight.
        let radial=xy/max(.01,length(xy));
        let polish=exp(-18.*abs(dot(radial,vec2f(.86,-.51))+.21*r.y));
        let gilt=base*(.034+.091*key_light+.29*ribbon+.11*edge+.35*metal*polish);
        let light=water*(.018+.58*shine)*(base+.105);
        lit+=gilt+light*(.61+key_light+.73*edge)+.23*vec3f(.58,.78,1.)*shine*edge;
    } else {
        let pool=exp(-1.45*length(p-vec3f(.51,.88,3.5)));
        let halo=exp(-2.1*length(p.xy-vec2f(-.75,1.73)))*smoothstep(2.1,2.55,p.z);
        lit+=(base+.15)*vec3f(.23,.47,.91)*pool+base*halo*vec3f(.14,.106,.071);
    }
    return vec4f(lit*graininess,1.);
}

// The water clock already supplied the energy of each point. A diameter
// below -8 marks these rigid glints so a pause freezes every sparkle.
fn waterloop_spark(clip:vec4f,uv:vec2f,tint:vec4f)->Spark {
    let px=(-tint.w-8.)*f.screen.z*f.screen.y*.5/max(clip.w,.04);
    let size=clamp(px,4.,233.);
    let offset=uv*size*clip.w/f.screen.xy;
    let light=tint.rgb*smoothstep(.09,.4,clip.w)*saturate(px*.08);
    return Spark(clip+vec4f(offset,0.,0.),uv,light,-2.);
}

fn waterloop_glint(v:Spark)->vec4f {
    let uv=abs(v.uv);
    let cross=exp(-uv*63.)*pow(max(vec2f(0.),1.-uv.yx),vec2f(3.));
    let r=dot(uv,uv);
    let star=cross.x+cross.y+1.2*exp(-375.*r);
    let halo=(.5+.5*cos(vec3f(.0,2.1,4.2)+uv.xyx*53.))*exp(-22.*r);
    return vec4f(v.color*(.36*star+.083*halo),1.);
}
