// Interpolate through the bind pose, so the texture wraps around a seam.
fn ashNoise(q:vec3f)->f32 {
    let u=fract(q.z);
    let step=vec2f(37.,13.);
    let p=q.xy+floor(q.z)*step;
    return mix(fibres(p),fibres(p+step),u*u*(3.-2.*u));
}

// Stressed threads run in two directions across the split. Work on the
// original cloth in metres so a seam or a twisting sleeve cannot move it.
fn frayed(v:Varying,light:vec3f)->vec3f {
    let seam=f.tears[u32(round(v.intrinsic.z))];
    let d=v.local-seam[0].xyz;
    if dot(d,d)>.005625 {return light;}
    let x=dot(d,seam[1].xyz);
    let y=dot(d,seam[2].xyz);
    let z=dot(d,cross(seam[1].xyz,seam[2].xyz));
    let graze=smoothstep(.05,.60,seam[1].w);
    let pixel=2./(v.clip.w*f.screen.y*f.screen.z);
    let fine=1.-smoothstep(.0009,.0035,pixel);
    let grain=ashNoise(v.local*116.)-.5;
    let p=vec2f(x/(1.+.39*graze),y+.12*x+.004*grain);
    let warp=fibres(p*vec2f(37.,197.)+seam[0].xy*81.);
    let weft=fibres(p*vec2f(207.,43.)+seam[0].yz*107.);
    let thread=mix(.5,ashNoise(v.local*471.),fine);
    let edge=(warp+weft-1.)*.011+grain*.013+(thread-.5)*.004;
    let split=length(p*vec2f(.91,1.02))+.67*edge;
    let pull=length(vec2f(.72*(p.x-.014),2.1*(p.y-.003*sin(187.*x))))+.81*edge;
    let bite=min(split,pull+.003);
    let fuzz=length(p)+edge;
    let rub=1.-smoothstep(.016,.053,fuzz);
    let fold=1.-smoothstep(.012,.023,bite);
    let fringe=1.-smoothstep(.001,.012,abs(bite-.023));
    let tips=smoothstep(.35,.80,max(warp,weft)+.59*(thread-.5));
    let strand=fine*smoothstep(.53,.80,fibres(p*vec2f(105.,696.)+weft));
    let tuft=fringe*tips+.53*strand*(1.-smoothstep(.013,.032,fuzz));
    let shadow=light*(1.-rub*(.73-.35*grain));
    let lining=light*(.023+.074*thread+.035*weft);
    let lint=light*1.16+vec3f(.29,.27,.24)*f.weather.x;
    let fray=mix(mix(shadow,lining,fold),lint,saturate(tuft*.78));
    let bend=.012*smoothstep(.006,.044,length(p));
    let layer=1.-smoothstep(.004+bend,.010+bend,abs(z));
    return mix(light,fray,layer*(1.-smoothstep(.062,.075,length(d))));
}

// Sample the same rest surface that the flames leave, even where the jacket
// folds at the waist. The bite stays fixed, only the live edge flickers.
fn scorch(v:Varying,incident:vec3f,time:f32)->vec3f {
    // Soot dulls specular highlights on the burning cloth.
    let peak=max(incident.r,max(incident.g,incident.b));
    let light=incident/(1.+.78*max(0.,peak-.66));
    var d=4.;
    for(var i=0u;i<8u;i++){
        let site=cloth.seams[i];
        let q=(v.local-site.xyz)*vec3f(1.,select(.96,.77,v.local.y>site.y),1.);
        d=min(d,length(q)/site.w);
    }
    let fuel=v.intrinsic.x;
    let fade=saturate(1.6*fuel);
    if d>=2.72 {return mix(incident,light,fade);}
    let uv=v.local;
    let scorched=ashNoise(uv*vec3f(29.,23.,29.));
    let irregular=(scorched-.5)*.58+(ashNoise(uv*90.)-.5)*.29+(ashNoise(uv*235.)-.5)*.15;
    let dist=d+irregular+.14*smoothstep(7.1,9.,fuel);
    let soot=1.-smoothstep(.72,1.38,dist);
    let weave=ashNoise(uv*328.);
    let crust=vec3f(.022,.009,.004)*(.28+weave);
    let warmth=1.-smoothstep(.88,2.22,dist);
    let bounce=.71+.29*ashNoise(uv*13.+vec3f(0.,-3.,0.)*time);
    let lightwrap=warmth*bounce*(vec3f(.215,.044,.003)+light*vec3f(.07,.004,0.));
    let lit=light*(1.-warmth*vec3f(.68,.79,.87))+lightwrap;
    let ember=ashNoise(uv*75.+vec3f(.7,-1.2,.3)*time);
    let sparks=smoothstep(.36,.78,ember+.21*weave);
    let live=(1.-smoothstep(.008,.062,abs(dist-.78)))*sparks;
    let coal=smoothstep(.62,.97,scorched+.21*weave)*smoothstep(.49,.81,ember);
    let heat=(1.-smoothstep(.19,.74,d))*(.35+.70*ember)*(.45+.54*weave);
    let glow=ashNoise(uv*vec3f(65.,19.,65.)-vec3f(0.,5.3*time,0.))+.29*ember+.22*weave;
    let wick=heat*smoothstep(.55,1.07,glow);
    let edge=vec3f(.92,.079,.001)*(live+.07*soot*ember+coal*soot)+heat*vec3f(.41,.034,.002)+wick*vec3f(.87,.18,0.);
    return mix(incident,mix(lit,crust,soot)+edge,fade);
}

// A thin convecting sheet faces the eye around its updraft. Keep its true
// depth between folds, arms and other people. The top spreads as the
// viewer looks down the length of the flame, including in a mirror.
fn garmentSheet(origin:vec3f,rise:vec3f,uv:vec2f,paint:vec4f,props:vec4f,time:f32)->Varying {
    let eye=normalize(f.eye_time.xyz-origin);
    let right=cross(eye,normalize(rise));
    let width=props.x;
    let across=select(vec3f(1.,0.,0.),right*inverseSqrt(max(.00001,dot(right,right))),dot(right,right)>.00001);
    let cap=cross(across,eye)*(1.-smoothstep(.14,.84,length(right)));
    let y=uv.y*1.45;
    let p=origin+rise*y+width*((uv.x-.5)*across+(y-.174)*cap)+eye*width*.034;
    return Varying(f.vp*vec4f(p,1.),p,eye,vec2f(uv.x-.5,y),paint,props,origin,time,p);
}

fn garmentFire(v:Varying)->vec4f {
    let x=v.uv.x;
    let y=v.uv.y;
    let phase=v.params.z;
    let t=v.satin*(1.19+.48*phase);
    let shift=vec2f(57.4,34.9)*phase;
    // Carry two scales of folds up the sheet, then break up the edges
    // with finer filaments. A separate core stays attached at the root.
    let uv=vec2f(x,y-t);
    let wave=vec2f(fibres(uv*vec2f(3.5,4.1)+shift),
                   fibres(uv*vec2f(3.5,4.5)+shift.yx))-.5;
    let q=uv+wave*vec2f(.16+.34*y,.095);
    let roll=vec2f(fibres(q*vec2f(10.6,6.4)+shift),fibres(q*vec2f(8.,6.3)+shift.yx))-.5;
    let fold=q+.093*roll;
    let source=fibres(vec2f(fold.x*9.,3.4*t-2.3*y)+shift);
    let edge=fibres(fold*vec2f(23.,9.)+shift.yx+.53*wave);
    let thread=fibres(fold*vec2f(54.,26.)+roll*1.3+shift);
    let silk=fibres(fold*vec2f(111.,52.)+roll*1.75+shift);
    let detail=.47*roll.y+.30*(edge-.5)+.22*(thread-.5)+.118*(silk-.5);
    let radius=abs(x+wave.x*(.08+.37*y)+.113*roll.x+.043*(edge-.5));
    let cool=.77*y+2.03*radius;
    let core=.425-.94*y-2.31*abs(x+wave.x*(.08+.31*y));
    let flame=max(.532+.41*(source-.5)+detail-cool,core+.21*roll.y);
    let base=y-.023+.058*(edge-.5)+.051*roll.y+.045*(thread-.5)-.066*radius;
    let fade=smoothstep(.0,.032,y)*smoothstep(-.060,.047,base)*(1.-smoothstep(.68,.94,y))*(1.-smoothstep(.24,.46,abs(x)));
    let hot=smoothstep(-.106,.109,flame)*fade;
    let glow=smoothstep(-.23,.064,flame)*fade;
    let heat=smoothstep(.0,.45,flame-.09*y);
    let seam=pow(saturate(1.-abs(2.*edge-1.)),4.)*smoothstep(.02,.18,flame);
    // Keep the brightest amber below the bloom of the white dinner jacket.
    let emission=mix(vec3f(.48,.014,.0),vec3f(1.06,.117,.0),smoothstep(.0,.47,heat))
               +vec3f(.24,.235,.0)*(heat*heat+.44*seam);
    let ash=wave.x*.28+roll.y*.094;
    let spread=abs(x+ash+.09*wave.y);
    let smoke=.59*smoothstep(.26,.73,y)*(1.-smoothstep(.81,1.43,y))
              *(1.-smoothstep(.054,.38,spread))*(1.-smoothstep(.35,.49,abs(x)))
              *smoothstep(.03,.94,edge+.28*thread+.42*roll.x);
    let burn=hot*.80+glow*.185;
    let alpha=burn+smoke*(1.-burn);
    let haze=mix(vec3f(.18,.086,.028),vec3f(.065,.058,.061),smoothstep(.24,.71,y));
    let color=mix(haze,emission,burn/max(.001,alpha));
    return vec4f(color,alpha*v.params.y);
}
