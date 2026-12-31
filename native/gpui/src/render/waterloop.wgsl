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

// Shared helper still referenced by spillway.wgsl; waterloop no longer paints rainbows.
fn dispersion(phase:f32)->vec3f {
    let split=.5+.5*cos(phase+vec3f(.0,2.0943951,4.18879));
    return split*split*split*split+.003;
}

// Physical light arriving at the courtyard: dusk moon/sun plus warm aqueduct
// lanterns along the court railing and beside the timber waterwheel.
fn waterloop_lamps(p:vec3f,n:vec3f,view:vec3f,rough:f32,f0:vec3f)->vec3f {
    let day=f.air.x;
    let power=(.06+.94*f.weather.x)*(1.-.78*day);
    if power<=.001 {return vec3f(0.);}
    let ndv=max(.001,abs(dot(n,view)));
    var sum=vec3f(0.);
    // Warm amber lanterns at the wheel race, upper sluice weir, and railing corners.
    let posts=array<vec4f,4>(
        vec4f(-.75,2.25,4.15,1.15),
        vec4f(1.35,1.45,3.50,.95),
        vec4f(-2.60,4.75,-3.50,.95),
        vec4f(2.60,1.55,-3.50,.85),
    );
    let warm=vec3f(1.0,.62,.27)*power;
    for(var i=0u;i<4u;i++) {
        let lp=posts[i];
        let d=lp.xyz-p;
        let d2=dot(d,d);
        let wi=d*inverseSqrt(max(1e-5,d2));
        let att=lp.w/(.42+d2*.38);
        let ndl=saturate(dot(n,wi));
        let spec=ggx_spec(n,view,ndv,wi,f0,max(rough,.12),.01);
        sum+=warm*att*(ndl*.34+spec*1.25);
    }
    return sum;
}

// Refractive caustics cast by moving water onto wet stone: crisp silver-gold
// filaments focused by two crossing wave trains, obeying actual scene light.
fn waterloop_light(q:vec2f,t:f32)->vec3f {
    let warp=fibres(q*2.3+vec2f(-.62,.24)*t);
    let a=fibres(q*5.4+vec2f(warp+.36*t,warp*1.61-.75*t));
    let b=fibres(q.yx*8.7+vec2f(-t,.46*t)+a*1.31);
    let web=exp(-36.*abs(.61*a+.39*b-.52));
    let day=f.air.x;
    let tint=mix(vec3f(.46,.56,.72),vec3f(.96,.92,.84),day)
        +vec3f(.42,.24,.09)*f.weather.x*(1.-day);
    return tint*(.12+.24*warp+web*1.15);
}

fn waterloop_stream(v:Varying,id:u32,base:vec3f,n:vec3f,view:vec3f,pixel:f32)->vec4f {
    let lane=v.uv.x;
    let t=v.satin;
    let dt=v.uv.y-t;
    let p=v.local;
    let rim=id==16u;
    let day=f.air.x;
    let key=normalize(mix(f.moon.xyz,normalize(vec3f(-.55,.64,.52)),.22));
    let moon_col=mix(vec3f(.24,.30,.46),vec3f(1.25,1.12,.96),day)*saturate(f.moon.w*55.+.35);
    let foam_lit=overhead()*(.65+.55*day)+moon_col*.48+waterloop_lamps(p,vec3f(0.,1.,0.),view,.85,vec3f(.04))*.55;

    // Expanding splash collar at the foot of the rear drain fall.
    if rim && p.y<.024 {
        let scatter=fibres(p.xz*33.+t*1.73);
        let wave=sin(lane*29.-t*11.+.9*sin(v.uv.y*31.4)+1.4*scatter);
        let ring=exp(-lane*2.8)*(.24+pow(.5+.5*wave,4.)*.62+.45*scatter);
        let froth=foam_lit*(.72+.55*scatter);
        return vec4f(froth*ring,clamp(ring*(.82-.48*lane),0.,.88));
    }

    // Free-falling water curtain & broken droplets spilling off the aqueduct lip.
    if id==17u {
        let u=v.uv.y;
        let wet=fibres(vec2f(lane*1.8,dt*7.5));
        let wave=fibres(vec2f(lane*4.1,dt*14.)+wet*1.6);
        let pearl=fibres(vec2f(lane*7.4,dt*25.)+wave);
        let film=smoothstep(.16,.66,wet*.48+wave*.28+pearl*.24+.22-.46*u);
        let crest=smoothstep(.52,.84,.48*wave+.52*pearl);
        let strand=abs(2.*fract(lane)-1.);
        let edge=exp(-11.*abs(strand-.68+.48*(wave-.5)));
        let r=reflect(-view,normalize(n+vec3f(wave-.5,pearl-.5,wet-.5)*.45));
        let sky=dome(r);
        let fres=.03+.97*pow5(saturate(1.-abs(dot(view,n))));
        let deep=vec3f(.014,.032,.044)*(overhead()+moon_col*.35);
        let lamp=waterloop_lamps(p,n,view,.16,vec3f(.03));
        let body=mix(deep,sky*(.55+.55*day)+lamp*.65,clamp(.25+.65*fres,0.,1.));
        let spray=foam_lit*(.22*edge+.95*crest);
        let beads=smoothstep(.46,.80,pearl+.21*wave);
        return vec4f(body+spray,clamp(film*(.34+.42*edge)+.56*crest*beads,.06,.90));
    }

    let folded=id==22u && p.z<0.;
    let edge=pow(saturate(abs(2.*lane-1.)),5.);
    let wet=select(edge,1.,rim);
    let fall=select(1.-smoothstep(.42,.98,abs(n.y)),0.,rim);
    // Damp high-frequency capillaries analytically before they shimmer subpixel.
    let strength=1.-smoothstep(.006,.032,pixel);
    let flow=vec2f(lane,dt+select(0.,v.uv.y*1.42,folded));
    let swell=fibres(flow*vec2f(4.7,4.1));
    let eddy=fibres(vec2f(lane*8.3,v.uv.y*8.7-t*6.5)+1.47*swell);
    let bend=vec2f(.075*(eddy-.5)+.045*(swell-.5),.042*(swell-.5)-.024*(eddy-.5));
    let shear=flow+bend;
    let wave=fibres(shear*vec2f(14.,12.6)+.98*eddy);
    let roll=fibres(shear*vec2f(33.,19.)+.84*wave);
    let cap=vec2f(lane*108.,v.uv.y*122.-t*9.)+vec2f(1.35*roll,.78*wave)+bend*16.;
    let facet=mix(.5,fibres(cap),strength);
    let dust=mix(.5,fibres(cap.yx*2.2+.9*facet),strength);
    let filament=mix(.5,fibres(vec2f(164.*(lane+.34*bend.x),16.*flow.y)+.48*roll),strength);

    // Perturbed water surface normal from waves and capillaries.
    let rough_n=vec3f(wave-.5,roll-.5,eddy-.5)*.46+vec3f(facet-.5,dust-.5,roll-.5)*(.24*strength);
    let ray=normalize(n+(.48+.26*fall)*rough_n);
    let r=reflect(-view,ray);
    let ndv=saturate(abs(dot(view,ray)));
    let fresnel=.025+.975*pow5(1.-ndv);

    // Real Beer-Lambert dark mineral water depth + submerged stone trough scatter.
    let depth_t=mix(.35,1.,smoothstep(.0,.35,1.-abs(2.*lane-1.)));
    let absorb=exp(-vec3f(2.6,.95,.68)*(depth_t*1.15));
    let trough=base*vec3f(.14,.20,.22)*(overhead()*.9+moon_col*.35)*absorb;
    let caust=smoothstep(.45,.86,.62*swell+.38*eddy)*(1.-.6*fall);
    let sub_caustic=trough*(1.+1.15*caust);

    // Real sky dome reflection + crisp moonlight specular + warm aqueduct lanterns.
    let sky_refl=dome(normalize(vec3f(r.x,max(.015,r.y),r.z)));
    let moon_spec=ggx_spec(ray,view,max(.001,ndv),key,vec3f(.035),.11+.08*fall,.015)*moon_col*3.2;
    let lantern_refl=waterloop_lamps(p,ray,view,.13+.08*fall,vec3f(.035));
    var rgb=mix(sub_caustic,sky_refl*(.82+.35*day),fresnel)+moon_spec+lantern_refl;

    // Entrained white water at the paddle impact, hydraulic jump, weir falls,
    // and channel walls — takes real ambient moonlight and warm wheel lanterns.
    let strike=length((p.xy-vec2f(-.17,2.71))*vec2f(1.6,1.));
    let jet=exp(-4.6*strike)*smoothstep(2.76,2.99,p.z);
    let d=p.xz-vec2f(.513,3.5);
    let splash=length(vec2f(d.x*select(1.7,.74,d.x>0.),max(0.,abs(d.y)-.22)));
    let churn=exp(-3.1*splash)*(1.-smoothstep(.94,1.34,p.y));
    let pearl=smoothstep(.54,.84,.36*filament+.34*facet+.30*dust);
    let crest=smoothstep(.58,.90,.42*wave+.36*roll+.22*facet);
    let wall_foam=edge*smoothstep(.42,.80,wave*.6+roll*.4)*.38;
    let froth=saturate(.72*jet+.92*churn+.22*fall+wall_foam);
    let bubble_tex=.42+.58*(.55*pearl+.45*crest);
    let foam_col=foam_lit*(.95+.55*bubble_tex)+moon_col*.25*saturate(dot(ray,key));
    rgb=mix(rgb,foam_col,saturate(froth*(.35+.75*bubble_tex)));
    // Subtle dark air-water meniscus at the stone rim edge.
    if rim {
        let bevel=exp(-22.*abs(lane-.174))+.35*exp(-19.*abs(lane-.874));
        rgb+=foam_lit*bevel*(.14+.42*wave);
        rgb*=.35+.65*pow(abs(2.*lane-1.),1.8);
    }
    let a=select(.82+.12*edge,.78,rim);
    return vec4f(rgb,clamp(a-.18*fall+select(0.,.07,folded)+.16*froth,.38,.96));
}

fn waterloop_floor(v:Varying,base:vec3f,n:vec3f,view:vec3f,pixel:f32)->vec3f {
    let q=v.local.xz;
    let day=f.air.x;
    let slabs=q/vec2f(1.25,1.125);
    let tile=floor(slabs);
    let seams=abs(fract(slabs+.5)-.5);
    let joint=1.-smoothstep(.001,.005+pixel*.54,min(seams.x,seams.y));
    let mottling=fibres(q*1.64)+.29*fibres(q*11.);
    let fine_grit=mix(fibres(q*47.),.5,smoothstep(.006,.028,pixel));
    // Puddles and splash darkening gather around the lower trough, wheel and tower drain.
    let bank=q-vec2f(clamp(q.x,-2.25,2.25),0.);
    let d=abs(length(bank)-3.5);
    let spill=distance(q,vec2f(-.16,3.5));
    let tower=distance(q,vec2f(0.,-3.5));
    let pool=exp(-.52*spill*spill)+exp(-.62*tower*tower)+.55*exp(-1.9*d);
    let wet=saturate(smoothstep(.25,.78,mottling)*.55+pool*.72);

    // Contact shadow from piers, low channel, millwheel truss, and drain tower.
    let a=atan2(max(.00001,-bank.x),-bank.y);
    let to_pier=abs(fract((a*3.5+2.25)/2.615+.5)-.5)*2.615;
    let pier=vec2f(max(0.,d-.46),max(0.,to_pier-.34));
    let col=mix(1.,smoothstep(.0,.56,length(pier)),1.-smoothstep(-2.29,-1.89,q.x));
    let bank_shadow=smoothstep(.38,1.22,d);
    let truss=max(abs(abs(q-vec2f(-.75,3.5))-vec2f(.66,.71))-vec2f(.155,.142),vec2f(0.));
    let ambient=select(col,bank_shadow,q.x>=0.)*smoothstep(.0,.42,length(truss));
    let tower_ao=.28+.72*smoothstep(.42,1.15,tower);

    // Wet stone darkens deeply in diffuse albedo while gaining crisp reflection.
    let stone_albedo=base*(.48+.18*grain(tile)+.24*mottling+.10*fine_grit)*mix(1.,.48,wet);
    let sky_fill=overhead()*(.85+.55*day)+mix(vec3f(.12,.14,.21),vec3f(.52,.58,.66),day)*.24;
    let key=normalize(mix(f.moon.xyz,normalize(vec3f(-.55,.64,.52)),.22));
    let moon_col=mix(vec3f(.20,.26,.40),vec3f(1.15,1.02,.88),day)*saturate(f.moon.w*55.+.3);
    let lamp_col=waterloop_lamps(v.local,n,view,mix(.58,.14,wet),vec3f(.04));
    var light=stone_albedo*(sky_fill+moon_col*saturate(dot(n,key))*.72)+lamp_col*(.42+.58*wet);
    // Subtle focused water caustics ONLY near the lit splash pools.
    let bounce=(.065*pool+.032*exp(-2.4*d))*(.35+.65*day+.55*f.weather.x);
    light+=waterloop_light(q,v.satin)*bounce*stone_albedo*2.2;

    // Planar reflection of the wet stone court, sharpened in standing puddles.
    if f.scene.z==0. && abs(v.p.y-f.fabric.z)<.02 {
        let uv=v.clip.xy/f.screen.xy;
        let step_uv=vec2f(.0009,.0033)*(1.45-.85*wet);
        let reflection=uv+vec2f(fibres(q*4.)-.5,fibres(q*6.)-.5)*step_uv*1.5;
        var image=textureSampleLevel(pavement,clamp_linear,reflection,0.).rgb*.32;
        for (var i=0u;i<5u;i++) {
            let ang=f32(i)*2.4;
            let shift=vec2f(cos(ang),sin(ang))*step_uv*sqrt(f32(i)+1.);
            image+=textureSampleLevel(pavement,clamp_linear,reflection+shift,0.).rgb*.136;
        }
        let fres=pow5(saturate(1.-dot(n,view)));
        let coat=.022+.13*wet+.07*pool+.24*fres*mix(.4,1.,wet);
        light+=image*coat/(1.+dot(image,vec3f(.13,.21,.08)));
    }
    return light*(1.-.58*joint)*(.18+.82*ambient)*tower_ao;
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
    let ndv=saturate(dot(n,view));
    let edge=pow5(1.-ndv);
    let day=f.air.x;
    let sun=normalize(mix(f.moon.xyz,normalize(vec3f(-.62,.58,.44)),.25));
    let key_light=saturate(dot(n,sun));
    let moon_col=mix(vec3f(.24,.30,.46),vec3f(1.22,1.08,.92),day)*saturate(f.moon.w*55.+.35);
    let skylight=(.52+.48*n.y)*(overhead()*1.25+mix(vec3f(.055,.065,.115),vec3f(.32,.40,.52),day));
    let diffuse=skylight+moon_col*key_light*.92;
    let grain_uv=p.xz+vec2f(.38,.87)*p.y;
    let grain0=fibres(grain_uv*4.);
    let grain1=mix(fibres(grain_uv*31.),.5,smoothstep(.008,.036,pixel));

    // Carved travertine / limestone piers, arches, and aqueduct troughs.
    if id==11u {
        let vein=1.-smoothstep(.0,.055,abs(grain0+.18*grain1-.39));
        let panel=abs(fract(p.y*2.2+.5)-.5);
        let seam=(1.-smoothstep(.002,.012+pixel*.68,panel))*(1.-abs(n.y));
        let travertine=.68+.28*grain0+.18*grain1-.10*vein-.38*seam;
        // Ground contact darkening + moisture staining near the water channel and wheel splash.
        let d=abs(length(p.xz-vec2f(clamp(p.x,-2.25,2.25),0.))-3.5);
        let upper=abs(p.y-4.03);
        let damp=saturate(exp(-2.2*(d+upper))+.75*exp(-1.9*abs(p.y-.73)-2.6*d)*step(0.,p.x)
            +.65*exp(-1.8*length(p.xz-vec2f(.15,3.5)))*(1.-smoothstep(.2,1.6,p.y)));
        let ambient=(.36+.64*smoothstep(.02,.85,p.y))*(.74+.26*n.y);
        let stone_albedo=base*travertine*mix(1.,.52,damp);
        let wet_rough=mix(.78,.22,damp);
        let lamps=waterloop_lamps(p,n,view,wet_rough,vec3f(.04));
        let wash=.045*exp(-.95*upper-1.9*d)+.055*exp(-1.9*abs(p.y-.73)-3.0*d)*step(.0,p.x);
        let caust=waterloop_light(grain_uv,v.satin)*wash;
        let wet_spec=dome(r)*(.04+.18*edge)*damp;
        let stone_color=stone_albedo*(diffuse*(.45+.55*day)+caust)+lamps*stone_albedo+wet_spec+base*v.params.z*.08;
        return vec4f(stone_color*ambient,1.);
    }
    if id==5u {
        return vec4f(base*(.45+.45*edge)+dome(r)*.35, v.tint.a);
    }
    if id==9u {return vec4f(base*(v.params.z+diffuse),v.tint.a);}

    // Brushed antique brass, timber, and bronze ironwork of the millwheel & rails.
    let rough=clamp(v.params.x,.14,.85);
    let metal=saturate(v.params.y);
    let graininess=.82+.16*grain1+.12*grain0;
    let f0=mix(vec3f(.04),base,metal);
    let sky=dome(r);
    let moon_spec=ggx_spec(n,view,max(.001,ndv),sun,f0,rough,.012)*moon_col*1.6;
    let lamps=waterloop_lamps(p,n,view,rough,f0);
    let f_env=f0+(max(vec3f(1.-rough),f0)-f0)*edge;
    var lit=base*diffuse*(1.-.68*metal)+f_env*sky*(.55+.55*day)+moon_spec+lamps;
    lit+=base*v.params.z;
    if id==1u {lit*=.86+.24*mix(fibres(grain_uv*vec2f(146.,13.)),.5,smoothstep(.005,.024,pixel));}
    // Warm bounce from the millwheel lantern & caustic sheen on the wet brass paddles.
    if v.uv.x<0. {
        let angle=v.uv.x*v.satin;
        let xy=mat2x2f(cos(angle),sin(angle),-sin(angle),cos(angle))*p.xy;
        let dist_jet=length(xy-vec2f(.58,.98));
        let shine=exp(-1.55*dist_jet)+.40*exp(-1.8*length(xy-vec2f(1.26,-.85)));
        let water_c=waterloop_light(xy,v.satin);
        let wet_sheen=water_c*(.04+.38*shine)*(base+.06);
        lit+=wet_sheen*(.45+key_light+.55*edge);
    }
    return vec4f(lit*graininess,1.);
}

// Restrained specular water droplet glints: strip the neon RGB confetti and
// clamp size to crisp photographic water-highlight pinpoints.
fn waterloop_spark(clip:vec4f,uv:vec2f,tint:vec4f)->Spark {
    let px=(-tint.w-8.)*f.screen.z*f.screen.y*.22/max(clip.w,.08);
    let size=clamp(px,1.5,14.);
    let offset=uv*size*clip.w/f.screen.xy;
    let lum=dot(tint.rgb,vec3f(.21,.72,.07));
    let natural=mix(vec3f(.72,.82,.96),vec3f(1.,.82,.56),.45+.35*f.weather.x*(1.-f.air.x));
    let light=natural*lum*.48*smoothstep(.15,.65,clip.w)*saturate(px*.18);
    return Spark(clip+vec4f(offset,0.,0.),uv,light,-2.);
}

fn waterloop_glint(v:Spark)->vec4f {
    let uv=abs(v.uv);
    let r=dot(uv,uv);
    let core=exp(-42.*r);
    let cross_g=(exp(-uv.x*36.-uv.y*4.5)+exp(-uv.y*36.-uv.x*4.5))*.22*max(0.,1.-sqrt(r));
    return vec4f(v.color*(core+cross_g),1.);
}
