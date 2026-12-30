// All space and lighting calculations use metres and linear radiance.
struct Frame {
    vp: mat4x4f,
    inv: mat4x4f,
    eye_time: vec4f,
    screen: vec4f,      // viewport, projection scale, gravity-scaled time
    weather: vec4f,     // room power, snow, gravity, camera flash
    fire: vec4f,
    focus: vec4f,       // duet centre, intensity, tension
    scene: vec4f,       // layer, safelight, rendering pass, dream cut
    clip: vec4f,        // positive half-space in a reflected view
    silver: vec4f,      // active looking glass
    fabric: vec4f,      // opening of the overskirt seam
}
struct Material { tint:vec4f, params:vec4f }
@group(0) @binding(0) var<uniform> f: Frame;
@group(0) @binding(1) var<storage, read> skin: array<mat4x4f>;
@group(0) @binding(2) var tiles: sampler;
@group(0) @binding(3) var stone: texture_2d<f32>;
@group(0) @binding(4) var stone_n: texture_2d<f32>;
@group(0) @binding(5) var wall: texture_2d<f32>;
@group(0) @binding(6) var wall_n: texture_2d<f32>;
@group(0) @binding(7) var oak: texture_2d<f32>;
@group(0) @binding(8) var oak_n: texture_2d<f32>;
@group(0) @binding(9) var signs: texture_2d<f32>;
@group(0) @binding(10) var silhouettes:texture_depth_2d;
@group(0) @binding(11) var compare:sampler_comparison;
@group(0) @binding(12) var waves:texture_2d<f32>;
@group(0) @binding(13) var album:texture_2d<f32>;
@group(1) @binding(3) var pavement:texture_2d<f32>;
@group(1) @binding(4) var silver:texture_2d<f32>;
@group(1) @binding(5) var clamp_linear:sampler;
fn phase_time(style:u32)->f32{
    return select(f.eye_time.w,f.screen.w,style>=115u && style<=118u);
}
@group(1) @binding(0) var albedo: texture_2d<f32>;
@group(1) @binding(1) var detail: texture_2d<f32>;
@group(1) @binding(2) var<uniform> cloth:Material;

// Fixed oblique overhead projection. World-locked texels avoid shimmer
// when the camera walks or the player pans through the reception.
fn from_light(p:vec3f)->vec4f{
    return vec4f((p.x+.41*p.y)/26.,(p.z-.28*p.y)/19.,.93-p.y*.1,1.);
}
@vertex fn objectShadow(@location(0) pos:vec3f,@location(5) c0:vec4f,@location(6) c1:vec4f,@location(7) c2:vec4f,@location(8) c3:vec4f)->@builtin(position) vec4f{
    return from_light((mat4x4f(c0,c1,c2,c3)*vec4f(pos,1.)).xyz);
}
// A single pleat of the foot-driven satin layer. Keep the lining in
// place and pull its two edges away from the seam, including in shadow.
fn caught_satin(actor:u32,joint:u32,pos:vec3f,uv:vec2f)->vec3f {
    if f.fabric.x<=0. || actor!=0u || joint!=39u || uv.y<.82 || abs(uv.x-.094)>.044 {return pos;}
    let opening=smoothstep(.84,1.,uv.y)*smoothstep(.0,.68,f.fabric.x);
    let x=(uv.x-.094)*2.7;
    let edge=1.-smoothstep(.0,.064,abs(x));
    let flap=opening*edge;
    let movement=.0028*sin(7.*f.eye_time.w+uv.y*17.);
    let side=smoothstep(-.008,.008,x);
    return pos+vec3f(.010+side*.031,.008+side*.026,.011+movement)*flap;
}
@vertex fn castShadow(@builtin(instance_index) actor:u32,@location(0) pos:vec3f,@location(2) uv:vec2f,@location(3) weight:vec4f,@location(4) ids:vec4u)->@builtin(position) vec4f{
    let j=ids+vec4u(actor*40u);
    let m=skin[j.x]*weight.x+skin[j.y]*weight.y+skin[j.z]*weight.z+skin[j.w]*weight.w;
    return from_light((m*vec4f(caught_satin(actor,ids.x,pos,uv),1.)).xyz);
}
fn incident(p:vec3f,n:vec3f)->f32{
    // Project offsets onto the receiver plane. Uncorrected taps on steep
    // surfaces cut horizontal bands through cheeks, hair and fitted clothes.
    let to_key=dot(n,vec3f(-.41,1.,.28));
    let slope=n.xz/max(.26,to_key);
    let reach=smoothstep(.0,.36,to_key);
    let coord=from_light(p+n*(.008+.023*(1.-reach)));
    let uv=coord.xy*vec2f(.5,-.5)+.5;
    let texel=1./vec2f(textureDimensions(silhouettes));
    let d=coord.z-.0018;
    var visible=0.;
    for(var i=0;i<8;i++){
        let angle=f32(i)*2.39996;
        let offset=vec2f(cos(angle),sin(angle))*sqrt(f32(i)+.1);
        let o=offset*texel*.85;
        let shift=clamp(.10*dot(o*vec2f(52.,-38.),slope),-.008,.008)*reach;
        visible+=textureSampleCompareLevel(silhouettes,compare,uv+o,d+shift);
    }
    return mix(.58,visible*.125,smoothstep(-.17,.18,to_key));
}

struct Varying {
    @builtin(position) clip:vec4f,
    @location(0) p:vec3f,
    @location(1) n:vec3f,
    @location(2) uv:vec2f,
    @location(3) tint:vec4f,
    @location(4) params:vec4f,
    @location(5) local:vec3f,
    @location(6) satin:f32,
}
@vertex fn building(@location(0) pos:vec3f,@location(1) normal:vec3f,@location(2) uv:vec2f,
       @location(3) tint:vec4f,@location(4) props:vec4f,@location(5) c0:vec4f,@location(6) c1:vec4f,
       @location(7) c2:vec4f,@location(8) c3:vec4f,@location(9) color:vec4f,@location(10) params:vec4f)->Varying {
    let m=mat4x4f(c0,c1,c2,c3);
    let finish=select(params,props,params.x<0.);
    let style=u32(round(finish.w));
    var local=pos;
    if style>=100u {local=scenery_motion(style-100u,pos,uv,phase_time(style));}
    var p=(m*vec4f(local,1.)).xyz;
    if style==10u {p.x+=.006*sin(11.*f.eye_time.w+p.y*12.+p.z*3.);}
    if style==7u {
        // The comb follows the skull. The lower folds ride on the torso.
        let pin=smoothstep(1.24,1.69,local.y);
        p=mix(p,(skin[26]*vec4f(local,1.)).xyz,pin);
        let loose=(1.-pin)*uv.y;
        let phase=uv.x*7.+f.eye_time.w*1.93-local.y*2.;
        p+=loose*(c0.xyz*.018*sin(phase)+c2.xyz*.021*cos(phase*1.74));
    }
    let n=c0.xyz*(normal.x/max(dot(c0,c0),.0000001)) + c1.xyz*(normal.y/max(dot(c1,c1),.0000001)) + c2.xyz*(normal.z/max(dot(c2,c2),.0000001));
    return Varying(f.vp*vec4f(p,1.),p,normalize(n),uv,color*tint,finish,local,0.);
}

@vertex fn person(@builtin(instance_index) actor:u32,@location(0) pos:vec3f,@location(1) normal:vec3f,
      @location(2) uv:vec2f,@location(3) weight:vec4f,@location(4) ids:vec4u)->Varying {
    let j=ids+vec4u(actor*40u);
    let m=skin[j.x]*weight.x+skin[j.y]*weight.y+skin[j.z]*weight.z+skin[j.w]*weight.w;
    var p=m*vec4f(caught_satin(actor,ids.x,pos,uv),1.);
    // The fitted train belongs to the pelvis. Resolve its edge against the
    // actual carpet while the dancer sinks into a step.
    if actor==0u && cloth.params.w==23. {
        let edge=min(2.375-abs(p.x),8.5-abs(p.z-.5));
        p.y=max(p.y,.003+.017*smoothstep(-.045,.0,edge));
    }
    var tone=cloth.tint.rgb;
    let material=cloth.params.w;
    let variant=actor/8u;
    if actor>=8u && (material==23. || material==25. || material==22.) {
        // Reserve white silk for the couple. Dye alternate outfits rather
        // than repeating the same outfit each time a background rig is reused.
        let dyes=array<vec3f,4>(vec3f(.41,.75,.72),vec3f(.72,.67,.81),vec3f(1.,.54,.46),vec3f(.71,.78,.55));
        let dye=dyes[(variant+actor*7u)%4u];
        tone*=select(dye*1.13,mix(vec3f(.73),dye,.44),material==22.);
        if material==25. {tone+=vec3f(.08,.04,.06);}
    }
    return Varying(f.vp*p,p.xyz,normalize((m*vec4f(normal,0.)).xyz),uv,vec4f(tone,cloth.tint.a),cloth.params,pos,select(0.,f.fabric.x,actor==0u && ids.x==39u));
}

fn perturb(n:vec3f,dp:vec3f,dq:vec3f,du:vec2f,dv:vec2f,sample_n:vec3f,strength:f32)->vec3f{
    let x=cross(dq,n); let y=cross(n,dp);
    let t=x*du.x+y*dv.x;let b=x*du.y+y*dv.y;
    let m=inverseSqrt(max(1e-11,max(dot(t,t),dot(b,b))));
    let s=sample_n*2.-1.;
    return normalize(n*max(.4,s.z)+strength*m*(s.x*t+s.y*b));
}
@fragment fn clothPixel(v:Varying)->@location(0) vec4f{
    let tex=textureSample(albedo,tiles,v.uv);
    let bump=textureSample(detail,tiles,v.uv).xyz;
    let n=perturb(normalize(v.n),dpdx(v.p),dpdy(v.p),dpdx(v.uv),dpdy(v.uv),bump,.61);
    let hair=v.params.w==22.;
    let cosmetic=v.params.w==26. || v.params.w==27.;
    let lock=v.local.x*546.+v.local.y*94.+v.local.z*310.;
    let fibre=sin(lock+2.4*sin(lock*.46)+12.*v.local.y);
    let ratio=v.local.y/v.tint.w;
    let fringe=(1.-smoothstep(.949,.971,ratio))*smoothstep(.046,.106,v.local.z);
    let coverage=select(.31,.329+.034*fibre+.015*fringe,hair);
    if tex.a<coverage || dot(f.clip,vec4f(v.p,1.))<.002 {discard;}
    var color=tex.rgb*pow(v.tint.rgb,vec3f(2.2));
    if hair {
        let lit_strand=sin(1238.*v.uv.x+8.*v.uv.y+6.1*fibre);
        color*=.82+.2*lit_strand+.11*fibre;
        color+=vec3f(.058,.024,.014)*fringe*saturate(1.28-tex.a);
    }
    if v.params.w==29. {
        // Ada wears ink wool over a cream blouse. Retain the actual seam
        // and button shadows in the suit atlas.
        let level=dot(tex.rgb,vec3f(.3,.55,.15));
        let shirt=smoothstep(-.015,.034,tex.g-tex.r)*smoothstep(.042,.18,level);
        color=level*mix(vec3f(.094,.19,.28),vec3f(1.03,.81,.6),shirt);
    }
    if cosmetic {
        let soft=vec3f(.174,.078,.049);
        color=mix(soft,color,select(.65,.76,v.params.w==27.)*tex.a);
    }
    if v.params.w==21. {
        let value=dot(color,vec3f(.29,.59,.12));
        color=mix(vec3f(value)*vec3f(1.04,.95,.87),color,.48);
    }
    if v.satin>0. && v.local.x>.13 && abs(v.uv.x-.094)<.04 && v.uv.y>.82 {
        // A torn outer layer, a darker folded lining and short frayed
        // threads. Keep the underskirt opaque even as the dancer turns.
        let h=1.-v.uv.y;
        let seam=(v.uv.x-.094)*2.7+.071*h+.0027*sin(139.*h)+.00086*sin(915.*h);
        let span=saturate((.157*v.satin-h)/.157);
        let gap=span*(.008+.011*span+.003*sin(82.*h));
        let dist=abs(seam)-gap;
        let cut=(1.-smoothstep(-.0015,.0015,dist))*smoothstep(.0,.045,span);
        let thread=pow(.5+.5*cos(1160.*h+seam*44.+sin(h*230.)*2.3),13.);
        let fray=(1.-smoothstep(.0005,.0035+thread*.004,abs(dist)))*smoothstep(.0,.08,span);
        let lining=vec3f(.29,.18,.17)*(.28+.48*smoothstep(-.014,.016,seam)+.24*thread);
        color=mix(color,lining,cut);
        color=mix(color,vec3f(1.,.89,.73),fray*(.67+.31*thread));
    }
    let portrait=smoothstep(.845,.928,ratio)*(1.-smoothstep(.99,1.03,ratio));
    // The alpha channel is an in-focus holdout in the film pass. Restrict
    // diffraction to the animated head; leave clothing and the room intact.
    var light=illuminate(v,n,color);
    if v.params.w==21. {
        // A pair of lamps reflected in the tear film of each eye. Both
        // hemispheres occupy the same diagonal in the MakeHuman iris atlas.
        let centre=select(vec2f(.293,.704),vec2f(.704,.295),v.uv.x>.5);
        let look=normalize(f.eye_time.xyz-v.p);
        let iris=v.uv-centre-look.xy*.024;
        let key=length((iris+vec2f(.048,.029))*vec2f(1.23,1.));
        let fill=length(iris-vec2f(.054,-.018));
        let anti=max(.004,min(.026,fwidth(iris.x)));
        let sparkle=(1.-smoothstep(.014-anti,.014+anti,key))+.53*(1.-smoothstep(.011-anti,.011+anti,fill));
        light+=vec3f(1.04,.93,.81)*sparkle*f.weather.x;
    }
    return vec4f(light,1.-portrait*.94);
}
@fragment fn roomPixel(v:Varying)->@location(0) vec4f{
    let style=u32(round(v.params.w));
    var n=normalize(v.n);
    let plane=select(select(v.p.zy,v.p.xy,abs(n.z)>abs(n.x)),v.p.xz,abs(n.y)>.65);
    let uv=plane*.475;
    let dp=dpdx(v.p);let dq=dpdy(v.p);let du=dpdx(uv);let dv=dpdy(uv);
    if dot(f.clip,vec4f(v.p,1.))<.002 { discard; }
    var base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    let screen_uv=v.clip.xy/f.screen.xy;
    if style==34u {
        let wood_uv=v.p.xy*vec2f(1.6,.41);
        let oak_color=textureSampleGrad(oak,tiles,wood_uv,dp.xy*vec2f(1.6,.41),dq.xy*vec2f(1.6,.41)).rgb;
        var panel=v;
        panel.params=vec4f(.58,.066,0.,0.);
        if abs(n.z)<.5 {
            let edge=abs(v.p.z-v.params.y);
            let bead=smoothstep(.174,.197,edge)+.69*(1.-smoothstep(.004,.011,abs(edge-.14)));
            let band=.5+.5*cos(vec3f(0.,2.1,4.19)+v.p.y*3.6+v.p.x*4.+edge*14.);
            let patina=vec3f(.69,.44,.22)*(.64+band*band*.66);
            panel.params=vec4f(.27,.36+bead*.41,(.011+bead*.42)*f.weather.x,0.);
            return vec4f(illuminate(panel,n,mix(base*(.46+oak_color),patina,bead)),1.);
        }
        let surface=marquetry(vec2f(v.p.x-v.params.x,v.p.y),v.params.z,oak_color,
          clamp(.46*max(length(dp),length(dq)),.00048,.024));
        panel.params=vec4f(surface.roughness,surface.metal,surface.glint*f.weather.x,0.);
        n=normalize(n+vec3f(surface.normal_xy,0.));
        return vec4f(illuminate(panel,n,surface.base*mix(base,vec3f(1.),saturate(surface.metal+.19))),1.);
    }
    if style==33u {
        let pixel=max(length(dp),length(dq));
        return vec4f(hillside(v.local,n,base,v.params.xy,v.params.z,
            length(f.eye_time.xyz-v.p),pixel,f.weather.y),1.);
    }
    if style==31u {
        let eye=f.eye_time.xyz-v.p;
        if dot(n,eye)<=0.{discard;}
        let dims=v.params.xyx;
        let local_scale=vec3f(1.6,1.7,1.6);
        let towards=eye*local_scale/dims;
        let front=(v.local+vec3f(0.,.5,0.))*local_scale;
        let phase=v.params.z*vec3f(3.6,8.1,12.33);
        let count=select(10,17,f.scene.z<.5 && length(eye)<5.8);
        return march_flame(front,towards,f.eye_time.w,phase,count);
    }
    if style==32u {
        let ash=1.-smoothstep(.24,.98,length(2.*v.uv-1.)+grain(floor(v.p.xz*120.))*.096);
        return vec4f(base+f.weather.x*.001,ash*v.tint.a);
    }
    if style==123u && f.scene.z<.5 && abs(dot(f.silver,vec4f(v.p,1.)))<.008 {
        let image=textureSampleLevel(silver,clamp_linear,screen_uv,0.).rgb;
        let reflection=image*vec3f(.90,.96,.98);
        let edge=smoothstep(.76,.94,length((v.local.xy-vec2f(0.,1.19))*vec2f(2.,.93)));
        return vec4f(reflection*(1.-edge*.25)+vec3f(.006,.012,.016)*f.weather.x,1.);
    }
    if style==124u || style==125u {
        let developed=style==124u;
        let cell=select(vec2f(step(0.,v.local.x), step(1.22,v.local.y)),vec2f(0.,2.),developed);
        let uv_print=mix(vec2f(.006),vec2f(.994),vec2f(v.uv.x,1.-v.uv.y));
        let at=(cell+uv_print)/vec2f(2.,3.);
        let density=textureSampleLevel(album,clamp_linear,at,0.).r;
        let scratches=grain(floor(at*vec2f(960.,960.)));
        let paper=vec3f(1.,.84,.64)*(.025+1.4*density)*(.93+.14*scratches);
        let oblique=pow(1.-abs(dot(n,normalize(v.p-f.eye_time.xyz))),4.);
        if developed {
            let latent=vec3f(.028,.061,.086)*(.76-.73*sqrt(density));
            let red=vec3f(1.16,.275,.12);
            return vec4f(mix(latent,red*(paper+.008),f.scene.y)+oblique*.064*f.weather.x,1.);
        }
        return vec4f(paper*(.038+f.weather.x*.87)+.044*oblique,1.);
    }
    if style>=40u && style<100u {
        let labels=vec2f(v.uv.x,(f32(style-40u)+1.-v.uv.y)*128./f32(textureDimensions(signs).y));
        return vec4f(textureSampleLevel(signs,tiles,labels,0.).rgb*(.09+f.weather.x*.95),1.);
    }
    if style==6u {
        let d=2.*v.uv-1.;
        return vec4f(0.006,0.003,0.012,v.tint.a*(1.-smoothstep(.033,.97,dot(d,d))));
    }
    if style==1u || style==2u || style==5u {
        var tint:vec3f; var normal:vec3f;
        if style==1u {
            tint=textureSampleGrad(stone,tiles,uv,du,dv).rgb;
            normal=textureSampleGrad(stone_n,tiles,uv,du,dv).rgb;
        }else if style==2u{
            tint=textureSampleGrad(wall,tiles,uv,du,dv).rgb;
            normal=textureSampleGrad(wall_n,tiles,uv,du,dv).rgb;
        }else{
            tint=textureSampleGrad(oak,tiles,uv,du,dv).rgb;
            normal=textureSampleGrad(oak_n,tiles,uv,du,dv).rgb;
        }
        base*=.53+1.2*tint;
        n=perturb(n,dp,dq,du,dv,normal,.3);
    }
    // The rectangular waterfall pool ends at y=.267. Above that surface
    // each fountain tier uses its own reflecting, gravity-driven wave field.
    if style==116u && v.local.y>.276 {
        let tier=step(.63,v.local.y)+step(1.3,v.local.y);
        let radius=select(select(1.064,.704,tier>.5),.373,tier>1.5);
        let p=clamp(.5+.5*v.local.xz/radius,vec2f(.012),vec2f(.988));
        let slopes=textureSampleLevel(waves,tiles,vec2f(p.x,(p.y+tier)/3.),0.).xy-.502;
        n=normalize(n+vec3f(slopes.x,0.,slopes.y)*1.38);
    }
    if style==3u {base=surface_tint(2u,v.p,v.uv,base);}
    if style>=100u {base=surface_tint(style-100u,v.local,v.uv,base);}
    if v.p.z< -8.05 && v.p.y<.15 && n.y>.9 {base=mix(base,vec3f(.83,.87,1.),f.weather.y*.65);}
    var lit=vec4f(illuminate(v,n,base),v.tint.a);
    if style==1u && f.scene.z<.5 && abs(v.p.y)<.016 && n.y>.75 {
        let eye=normalize(f.eye_time.xyz-v.p);
        let facing=saturate(dot(eye,n));
        let edge=pow(1.-facing,3.);
        let wet=1.-smoothstep(.19,.66,v.params.x);
        let offset=(n.xz-vec2f(.0))*.043;
        let uv_ground=screen_uv+offset;
        let blur=vec2f(.0023,.0045)*(.72+2.1*(1.-wet));
        var image=textureSampleLevel(pavement,clamp_linear,uv_ground,0.).rgb*.30;
        for (var j=0u;j<6u;j++){
            let angle=f32(j)*2.39996;
            let delta=blur*vec2f(cos(angle),sin(angle))*sqrt(f32(j));
            image+=textureSampleLevel(pavement,clamp_linear,uv_ground+delta,0.).rgb*.11666;
        }
        let coat=(.048+.23*wet+edge*(.26+.14*wet))*(1.-.91*f.weather.y);
        let luminance=dot(image,vec3f(.24,.64,.12));
        lit=vec4f(lit.rgb*(1.-coat*.65)+image*vec3f(.85,.88,1.)*coat/(1.+luminance*.19),1.);
    }
    if style>=100u {
        let view=normalize(f.eye_time.xyz-v.p);
        return scenery_finish(style-100u,v.local,v.uv,n,view,phase_time(style),lit);
    }
    return lit;
}

struct Quad { @builtin(position) clip:vec4f, @location(0) uv:vec2f }
@vertex fn screen(@builtin(vertex_index) i:u32)->Quad{
    let p=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Quad(vec4f(p*2.-1.,1.,1.),vec2f(p.x,1.-p.y));
}
@fragment fn sky(q:Quad)->@location(0) vec4f{
    let ray=f.inv*vec4f(q.uv*vec2f(2.,-2.)+vec2f(-1.,1.),1.,1.);
    let dir=normalize(ray.xyz/ray.w-f.eye_time.xyz);
    return vec4f(dome(dir),1.);
}
struct Spark { @builtin(position) clip:vec4f,@location(0) uv:vec2f,@location(1) color:vec3f,@location(2) glow:f32 }
@vertex fn sprites(@builtin(vertex_index) id:u32,@location(0) pos:vec4f,@location(1) tint:vec4f)->Spark{
    let corners=array<vec2f,6>(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),vec2f(-1,1),vec2f(1,-1),vec2f(1,1));
    var p=vec4f(pos.xyz,1.);
    if tint.w<0. {
        let a=f.eye_time.w*.24+p.x*3.7+p.y;
        p+=vec4f(sin(a),cos(a*1.4),0,0)*.085;
    }
    var clip=f.vp*p;
    if dot(f.clip,p)<.003 {clip=vec4f(0,0,-1,1);}
    let diameter=abs(tint.w);
    let px=diameter*f.screen.z*f.screen.y*.5/max(clip.w,.04);

    let offset=corners[id]*clamp(px,1.,540.)*clip.w/f.screen.xy;
    var c=tint.rgb*smoothstep(.18,.85,clip.w)*min(1.,px*px);
    if pos.w< -1.5 {
        let glint=sin(pos.w*8.15+.93*f.eye_time.w+p.z*.514+p.x*.324);
        let pulse=pow(saturate(glint),9.);
        c*=.57+1.38*pulse+f.scene.w;
        if f.scene.x>1.5 {c=mix(c,vec3f(1.13,.086,.019)*dot(c,vec3f(.79)),f.scene.y*.86);}
    }
    return Spark(clip+vec4f(offset,0.,0.),corners[id],c,select(step(.19,diameter),pos.w,pos.w== -1.));
}
@fragment fn sparkPixel(v:Spark)->@location(0) vec4f{
    if v.glow<0. {
        let cross=exp(-abs(v.uv)*29.);
        let radial=length(v.uv);
        let streak=(cross.x+cross.y)*.54*pow(saturate(1.-radial),2.);
        return vec4f(v.color*(streak+exp(-129.*radial*radial)),1.);
    }
    let d=dot(v.uv,v.uv);
    let power=mix(1.-smoothstep(.04,1.,d),exp(-6.*d)*.44+exp(-36.*d)*.56,v.glow);
    return vec4f(v.color*power,1.);
}

// Facets on cloth catch narrow bands of the same spectrum as the vaulted roof.
// A point stays on its triangle as the rig moves. A small fraction separate
// from the contour into the air when attention or dream tension increases.
@vertex fn coatGrain(@builtin(vertex_index) vertex:u32,
   @location(0) pos:vec3f, @location(1) normal:vec3f, @location(2) seed:vec2f,
   @location(3) weight:vec4f, @location(4) ids:vec4u)->Spark{
    let actor=vertex/6u;
    let j=ids+vec4u(actor*40u);
    let m=skin[j.x]*weight.x+skin[j.y]*weight.y+skin[j.z]*weight.z+skin[j.w]*weight.w;
    let n=normalize((m*vec4f(normal,0.)).xyz);
    let surface=(m*vec4f(pos,1.)).xyz;
    let eye=normalize(f.eye_time.xyz-surface);
    let t=f.eye_time.w;
    let s=seed.x;
    let contour=1.-smoothstep(.03,.56,abs(dot(n,eye)));
    let memory=max(f.focus.w,f.scene.w);
    let subject=select(.26,.96,actor==0u || (actor==2u && f.scene.x>0.5));
    let couple=select(0.,f.focus.z,actor<=1u);
    let amp=subject+memory*.93+couple*.42;
    let phase=surface.y*10.4+f32(actor)*1.64;
    let r=fract(81.13*s);
    let wave=sin(phase-t*1.64+1.7*n.y);
    let band=pow(saturate(.5+.5*wave),3.);
    let flare=pow(saturate(sin(s*91.+t*(1.75+r*2.3))),6.);
    let eyes=select(1.,smoothstep(.03,.068,abs(pos.y-1.554)),seed.y<.5 && actor==0u);
    let strength=eyes*(contour*(.24+.78*band)+.083*band)*(.21+1.67*flare)*amp*seed.y;
    let lift=(.002+r*r*r*(.029+memory*.076))*contour;
    let p=vec4f(surface+eye*.004+n*lift,1.);
    var clip=f.vp*p;
    if dot(f.clip,p)<.003 || strength<.011 || clip.w<.23 {
        return Spark(vec4f(0.,0.,-1.,1.),vec2f(0.),vec3f(0.),0.);
    }
    let corners=array<vec2f,6>(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),vec2f(-1,1),vec2f(1,-1),vec2f(1,1));
    let uv=corners[vertex%6u];
    let fine=clamp(f.screen.z*f.screen.y*.5/max(1.,clip.w)*.007,2.10,5.2);
    let star=flare>.5 && r>.69;
    let split=fract(39.78*s)>.87 && !star;
    var size=vec2f(fine*(.82+.48*r));
    var kind=0.;
    if star {
        size=vec2f(fine*(4.+5.*flare));
        kind=1.;
    }
    if split {
        size=vec2f(fine*(3.+11.*band+14.*memory),fine*.74);
        kind=2.;
    }
    let palette=vec3f(.5)+.5*cos(vec3f(phase*.79+.63*t+3.*r)+vec3f(0.,2.09,4.19));
    let prism=.05+palette*palette*1.45;
    var energy=prism*strength*2.24;
    if star {energy=(prism+vec3f(.65))*strength*3.25*smoothstep(.50,.81,flare);}
    if split {energy=vec3f(strength*1.43);}
    if f.scene.x>1.5 {energy=mix(energy,vec3f(1.,.11,.03)*dot(energy,vec3f(.51)),f.scene.y*.85);}
    energy*=1.-smoothstep(12.,18.,clip.w);
    return Spark(clip+vec4f(uv*size*clip.w/f.screen.xy,0.,0.),uv,energy,kind);
}
@fragment fn grainPixel(v:Spark)->@location(0) vec4f {
    let d=dot(v.uv,v.uv);
    if v.glow>1.5 {
        let skew=vec3f(v.uv.x)+vec3f(-.36,0.,.36);
        let gradient=exp(-11.*skew*skew-4.*v.uv.y*v.uv.y);
        return vec4f(v.color*gradient,1.);
    }
    if v.glow>.5 {
        let blades=exp(-abs(v.uv)*30.);
        let energy=exp(-d*126.)+.33*(blades.x+blades.y)*pow(saturate(1.-d),4.);
        return vec4f(v.color*energy,1.);
    }
    return vec4f(v.color*exp(-3.1*d),1.);
}
