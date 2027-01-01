struct Material { tint:vec4f, params:vec4f, seams:array<vec4f,8> }
@group(0) @binding(0) var<uniform> f: Frame;
@group(0) @binding(1) var<storage, read> skin: array<mat4x4f>;
@group(0) @binding(2) var tiles: sampler;
// Layer 0 = marble / cleft, layer 1 = loom / scratches.
@group(0) @binding(3) var surfaces: texture_2d_array<f32>;
@group(0) @binding(4) var reliefs: texture_2d_array<f32>;
@group(0) @binding(7) var oak: texture_2d<f32>;
@group(0) @binding(8) var oak_n: texture_2d<f32>;
@group(0) @binding(9) var signs: texture_2d<f32>;
@group(0) @binding(10) var silhouettes:texture_depth_2d;
@group(0) @binding(11) var compare:sampler_comparison;
@group(0) @binding(12) var waves:texture_2d_array<f32>;
@group(0) @binding(13) var album:texture_2d<f32>;
@group(0) @binding(18) var<uniform> frost: array<Front,2>;
@group(1) @binding(3) var pavement:texture_2d<f32>;
@group(1) @binding(4) var silver:texture_2d<f32>;
@group(1) @binding(5) var clamp_linear:sampler;
@group(1) @binding(6) var estuary:texture_2d<f32>;
// Sparkles are drawn over the settled image, so they leave out the camera's
// sub-pixel offset. It is zero in reflections and linked rooms.
fn steady(clip:vec4f)->vec4f {
    return vec4f(clip.xy-f.jitter.xy*clip.w,clip.zw);
}
fn phase_time(style:u32)->f32{
    return select(f.eye_time.w,f.screen.w,style>=115u && style<=118u);
}
fn ultra_tier()->bool {
    return f.impulse_color.w>.5;
}
@group(1) @binding(0) var albedo: texture_2d<f32>;
@group(1) @binding(1) var detail: texture_2d<f32>;
@group(1) @binding(2) var<uniform> cloth:Material;

// Fixed oblique overhead projection. World-locked texels avoid shimmer
// when the camera walks or the player pans through the reception.
fn from_light(p:vec3f)->vec4f{
    return vec4f((p.x+.41*p.y)/26.,(p.z-.28*p.y)/19.,.93-p.y*.1,1.);
}
// Explicitly flexible joints pass (phase radians, pivot Y, amplitude m, -3).
// Work before the joint transform so the seam follows any rigid swing or spin.
const FLEX_JOINT = -3.;
const HELD = -7.;
// A cable car. The rest of the motion slot is its journey, there and back.
const SHUTTLE = -5.;
fn shuttle()->f32 {
    let t=fract(f.eye_time.w/210.);
    return smoothstep(.02,.48,t)-smoothstep(.52,.98,t);
}
// Headlights on the far road. Every leg of the road has its own pair and
// shows it only while the car is there. The whole part tells which leg.
const LEGS = -16.;
fn driven(p:vec3f,s:vec4f)->vec3f {
    let along=fract(f.eye_time.w/190.)*128.-(LEGS-s.w);
    return select(vec3f(0.,-900.,0.),p+s.xyz*along,along>=0. && along<1.);
}
struct FlexVertex { p:vec3f, n:vec3f }
fn flexVertex(p:vec3f,n:vec3f,s:vec4f)->FlexVertex {
    if s.w!=FLEX_JOINT {return FlexVertex(p,n);}
    let h=p.y-s.y;
    let span=.08+1.5*s.z;
    let inv=1./(h*h+span*span);
    let gain=h*h*inv;
    // Both the offset and its slope vanish on the pin plane. Different
    // wavelengths carry a travelling bend out along each side of the pin.
    let along=vec2f(1.21,.91)/span;
    let across=vec2f(.64,-.51)/span;
    let phase=vec2f(s.x,s.x+1.24)-along*abs(h)+across*p.zx;
    let amp=s.z*vec2f(.8,.6);
    let wave=amp*sin(phase);
    let offset=wave*gain;
    // Cofactors of the two horizontal shears, before the instance cofactors.
    let rate=amp*cos(phase)*gain;
    let slope=wave*(2.*h*inv*(1.-gain))-rate*along*sign(h);
    let shear=rate*across;
    let xz=n.xz-shear.yx*n.zx;
    let y=n.y*(1.-shear.x*shear.y)-dot(xz,slope);
    return FlexVertex(p+vec3f(offset.x,0.,offset.y),vec3f(xz.x,y,xz.y));
}
// Keep every view and its shadow on the same clock, including reflections.
fn landmarkMotion(v:vec3f,s:vec4f,axis:bool)->vec3f{
    if (s.z==0. && s.w==0.) || s.w<0. {return v;}
    let base=select(vec3f(0.),vec3f(s.x,0.,s.y),axis);
    let p=v-base;
    let t=f.eye_time.w;
    let w=t*s.z;
    let spin=vec2f(cos(w),sin(w));
    let y=select(0.,s.w*(.5-.5*cos(t*.86+base.x*.23+base.z*.19)),axis);
    return base+vec3f(dot(p.xz,spin),p.y+y,dot(p.zx,spin*vec2f(1.,-1.)));
}
@vertex fn valleyShadow(@location(0) pos:vec3f,@location(5) c0:vec4f,@location(6) c1:vec4f,@location(7) c2:vec4f,@location(8) c3:vec4f,@location(10) params:vec4f,@location(11) motion:vec4f)->@builtin(position) vec4f {
    if motion.w==HELD || params.w==36. || params.w==39. {return vec4f(0.,0.,2.,1.);}
    let local=flexVertex(pos,vec3f(0.),motion).p;
    var world=(mat4x4f(c0,c1,c2,c3)*vec4f(local,1.)).xyz;
    world=landmarkMotion(world,motion,true);
    if motion.w>=0. || motion.w==FLEX_JOINT {world=bendPoint(world);}
    return f.valley*vec4f(world,1.);
}
fn sunlit_once(p:vec3f,n:vec3f)->f32 {
    let q=f.valley*vec4f(p+.064*n,1.);
    let border=max(max(abs(q.x),abs(q.y)),abs(2.*q.z-1.));
    let clear=textureSampleCompareLevel(silhouettes,compare,vec2f(.5)+q.xy*vec2f(.5,-.5),q.z-.00019);
    return mix(clear,1.,smoothstep(.89,1.,border));
}
fn sunlit(p:vec3f,n:vec3f)->f32{
    let q=f.valley*vec4f(p+.064*n,1.);
    let uv=vec2f(.5)+q.xy*vec2f(.5,-.5);
    let depth=q.z-.00019;
    let dim=vec2f(textureDimensions(silhouettes));
    let border=max(max(abs(q.x),abs(q.y)),abs(2.*q.z-1.));
    if dim.x<768. {
        return sunlit_once(p,n);
    }
    let d=1./dim;
    if dim.x>3000. {
        // Ultra 4096x4096 valley shadow map: 8-tap golden-angle disk for
        // crisp yet buttery soft outdoor penumbras with zero temporal flicker.
        let step=d*.78;
        var sum=0.;
        for(var i=0;i<8;i++) {
            sum+=textureSampleCompareLevel(silhouettes,compare,uv+KEY_SPIRAL[i]*step,depth);
        }
        return mix(sum*.125,1.,smoothstep(.89,1.,border));
    }
    let a=textureSampleCompareLevel(silhouettes,compare,uv+d*vec2f(.61,.24),depth);
    let b=textureSampleCompareLevel(silhouettes,compare,uv+d*vec2f(-.24,.61),depth);
    let c=textureSampleCompareLevel(silhouettes,compare,uv-d*vec2f(.61,.24),depth);
    let e=textureSampleCompareLevel(silhouettes,compare,uv-d*vec2f(-.24,.61),depth);
    return mix(.25*(a+b+c+e),1.,smoothstep(.89,1.,border));
}
// Keep the large scene / skin buffers bound through all shadow views.
// Mode 0 is the overhead key, 1 the ground map and 2 a lamp face.
struct ShadowCamera { vp:mat4x4f, mode:vec4u }
@group(1) @binding(7) var<uniform> shadow_camera:ShadowCamera;
@vertex fn objectShadow(@location(0) pos:vec3f,@location(4) props:vec4f,@location(5) c0:vec4f,@location(6) c1:vec4f,@location(7) c2:vec4f,@location(8) c3:vec4f,@location(10) params:vec4f,@location(11) motion:vec4f)->@builtin(position) vec4f{
    if motion.w==HELD {return vec4f(0.,0.,2.,1.);}
    let local=flexVertex(pos,vec3f(0.),motion).p;
    var world=(mat4x4f(c0,c1,c2,c3)*vec4f(local,1.)).xyz;
    if shadow_camera.mode.x!=0u {
        // A source mesh can share a draw with its housing. Clip just the
        // luminous triangles from the lamp maps to let the light escape.
        let glow=select(props.z,params.w,params.x<= -2. && params.w>=0.);
        if shadow_camera.mode.x==2u && params.x<0. && glow>0. {return vec4f(0.,0.,2.,1.);}
        if motion.w>=0. || motion.w==FLEX_JOINT {world=bendPoint(world);}
        return shadow_camera.vp*vec4f(world,1.);
    }
    return from_light(world);
}
// The wearer, hem, sewn sequins and shadows share the same time sample.
fn wearerClock(actor:u32)->vec2f {
    if actor>=64u {return vec2f(f.eye_time.w,-1.);}
    let pair=f.clocks[actor/2u];
    return select(pair.xy,pair.zw,(actor&1u)!=0u);
}
fn wearerTime(actor:u32)->f32 {
    return wearerClock(actor).x;
}
// A single pleat of the foot-driven satin layer. Keep the lining in
// place and pull its two edges away from the seam, including in shadow.
fn caught_satin(actor:u32,joint:u32,pos:vec3f,uv:vec2f)->vec3f {
    if f.fabric.x<=0. || actor!=0u || joint!=39u || uv.y<.82 || abs(uv.x-.094)>.044 {return pos;}
    let opening=smoothstep(.84,1.,uv.y)*smoothstep(.0,.68,f.fabric.x);
    let x=(uv.x-.094)*2.7;
    let edge=1.-smoothstep(.0,.064,abs(x));
    let flap=opening*edge;
    let movement=.0028*sin(7.*wearerTime(actor)+uv.y*17.)*smoothstep(.0,.66,skin[1][1].y);
    let side=smoothstep(-.008,.008,x);
    return pos+vec3f(.010+side*.031,.008+side*.026,.011+movement)*flap;
}
@vertex fn castShadow(@builtin(instance_index) actor:u32,@location(0) pos:vec3f,@location(2) uv:vec2f,@location(3) weight:vec4f,@location(4) ids:vec4u)->@builtin(position) vec4f{
    let j=ids+vec4u(actor*46u);
    let m=skin[j.x]*weight.x+skin[j.y]*weight.y+skin[j.z]*weight.z+skin[j.w]*weight.w;
    let p=vec4f((m*vec4f(caught_satin(actor,ids.x,pos,uv),1.)).xyz,1.);
    if shadow_camera.mode.x!=0u {return shadow_camera.vp*p;}
    return from_light(p.xyz);
}
// Golden-angle offsets, angle 2.39996i and radius sqrt(i+.1), in shadow texels.
// Written out so no pixel evaluates trigonometry or a guarded loop for them.
const KEY_SPIRAL=array<vec2f,8>(
    vec2f(0.316228,0.000000), vec2f(-0.773357,0.708463), vec2f(0.126683,-1.443590), vec2f(1.071281,1.397268),
    vec2f(-1.993897,-0.352666), vec2f(1.905448,-1.212133), vec2f(-0.641129,2.385153), vec2f(-1.228178,-2.364652));
fn key_tap(offset:vec2f,at:vec4f,slope:vec2f,step:vec2f,max_v:f32)->f32 {
    let o=offset*step;
    let shift=clamp(.10*dot(o*vec2f(52.,-38.),slope),-.008,.008)*at.w;
    let q=vec2f(at.x+o.x,min(at.y+o.y,max_v));
    return textureSampleCompareLevel(silhouettes,compare,q*vec2f(1.,.9),at.z+shift);
}
fn incident(p:vec3f,n:vec3f,frag_xy:vec2f)->f32{
    // Project offsets onto the receiver plane. Uncorrected taps on steep
    // surfaces cut horizontal bands through cheeks, hair and fitted clothes.
    let to_key=dot(n,vec3f(-.41,1.,.28));
    if to_key<=-.17 {return .58;}
    let slope=n.xz/max(.26,to_key);
    let reach=smoothstep(.0,.36,to_key);
    let coord=from_light(p+n*(.008+.023*(1.-reach)));
    let uv=coord.xy*vec2f(.5,-.5)+.5;
    // Keep the key's texel scale in the upper 90% of the combined atlas.
    let dim=vec2f(textureDimensions(silhouettes));
    let texel=1./vec2f(dim.x,dim.y*.9);
    let d=coord.z-.0018;
    let max_v=1.-.5*texel.y;
    let grade=vec4f(uv,d,reach);
    var visible=0.;
    if dim.x<1000. || (f.scene.z==1. && !ultra_tier()) {
        let q=vec2f(uv.x,min(uv.y,max_v));
        visible=textureSampleCompareLevel(silhouettes,compare,q*vec2f(1.,.9),d);
    } else if dim.x<2000. {
        let step=texel*.72;
        visible=.25*(key_tap(KEY_SPIRAL[0],grade,slope,step,max_v)
            +key_tap(KEY_SPIRAL[1],grade,slope,step,max_v)
            +key_tap(KEY_SPIRAL[2],grade,slope,step,max_v)
            +key_tap(KEY_SPIRAL[3],grade,slope,step,max_v));
    } else {
        let ang=6.2831853*fract(52.9829189*fract(dot(floor(frag_xy)+5.588238*f32(u32(f.jitter.w)&63u),vec2f(.06711056,.00583715))));
        let ca=cos(ang); let sa=sin(ang);
        let rot=mat2x2f(vec2f(ca,sa),vec2f(-sa,ca));
        if dim.x<4000. {
            let step=texel*.88;
            visible=.25*(key_tap(rot*vec2f(.760,0.),grade,slope,step,max_v)
                +key_tap(rot*vec2f(-.970,.889),grade,slope,step,max_v)
                +key_tap(rot*vec2f(.150,-1.696),grade,slope,step,max_v)
                +key_tap(rot*vec2f(1.224,1.596),grade,slope,step,max_v));
        } else {
            let step=texel*1.22;
            var sum=0.;
            for(var i=0;i<8;i++) {
                sum+=key_tap(rot*KEY_SPIRAL[i],grade,slope,step,max_v);
            }
            visible=sum*.125;
        }
    }
    return mix(.58,visible,smoothstep(-.17,.18,to_key));
}

struct Varying {
    @builtin(position) @invariant clip:vec4f,
    @location(0) p:vec3f,
    @location(1) n:vec3f,
    @location(2) uv:vec2f,
    @location(3) tint:vec4f,
    @location(4) params:vec4f,
    @location(5) local:vec3f,
    @location(6) satin:f32,
    @location(7) intrinsic:vec3f,
}
// The ray fan is packed in angular order from +X toward +Z.
fn ridge_sine(first:vec4f,last:vec2f,index:u32)->f32 {
    let lane = index/3u;
    let word = select(first[min(3u,lane)],last[lane%2u],lane>=4u);
    return f32((u32(word)>>((index%3u)*8u))&255u)/255.;
}
// Mesh::make() marks the construction of painted shapes in the emission slot.
const BOARD=-1.;
const CARVED=-2.;
// Nothing made by hand has a perfect edge. Draw the corners of each face in
// by a few millimetres, so the seams between faces open into rounded arrises.
fn arris(side:vec3f,normal:vec3f)->vec3f {
    let thin=min(side.x,min(side.y,side.z));
    let round=min(.3*thin,clamp(.06*thin,.0012,.0075));
    return mix(1.-2.*round/side,vec3f(1.),abs(normal));
}
@vertex fn building(@location(0) pos:vec3f,@location(1) normal:vec3f,@location(2) uv:vec2f,
       @location(3) tint:vec4f,@location(4) props:vec4f,@location(5) c0:vec4f,@location(6) c1:vec4f,
       @location(7) c2:vec4f,@location(8) c3:vec4f,@location(9) color:vec4f,@location(10) params:vec4f,@location(11) motion:vec4f)->Varying {
    let m=mat4x4f(c0,c1,c2,c3);
    var finish=select(params,props,params.x<0.);
    var paint=color*tint;
    // Negative source alpha on opaque creations holds -(1 + local exposure).
    // Retain the actual instance fade (formation, erasure and transparencies).
    let designed=tint.a<=-1. && props.w>=100. && params.w!=35.;
    if designed {paint.a=color.a;}
    if params.w==35. {
        paint=color;
        let wind=atan2(f.moon.z,f.moon.x)*2.54647909+16.;
        let i=u32(wind);
        let horizon=mix(ridge_sine(tint,props.xy,i%16u),ridge_sine(tint,props.xy,(i+1u)%16u),fract(wind));
        // An unfolding valley recovers its ray lighting as it lies flat.
        let flat=1.-smoothstep(.0001,.013,abs(f.bend.z));
        finish.y=mix(1.,props.z,flat);
        finish.z=mix(1.,smoothstep(-.043,.052,f.moon.y-horizon),flat);
    }
    // A mesh that is always painted keeps its construction in this slot.
    let form=props.z;
    finish.z=select(finish.z,max(finish.z,0.),params.x<0.);
    if params.x == -2. || params.x == -3. {
        if params.x == -2. {
            let level=dot(tint.rgb,vec3f(.2126,.7152,.0722));
            // Paint replaces the dye. Preserve local value contrast before
            // the fragment shader linearises it without double-darkening.
            paint=vec4f(color.rgb*(.78+level*.38),paint.a);
        }
        finish=vec4f(select(finish.xyz,params.yzw,params.yzw>=vec3f(0.)),props.w);
    }
    if params.w==86. && props.w>=100. {finish=vec4f(props.xyz,86.);}
    if params.w==60. {finish=vec4f(props.xyz,60.);}
    if params.w==72. {finish=select(vec4f(props.xyz,73.),params,props.w==109.);}
    // The unbent Strata sweep passes its chart dimensions to the carpet.
    if motion.w == -1. && motion.z == 62. {
        if finish.w == 108. {
            finish=vec4f(motion.xy,0.,62.);
        }else if finish.z>1.{
            finish=vec4f(finish.xyz,64.);
        }else{
            finish=vec4f(motion.x,finish.yz,65.);
        }
    }
    // A packed 24-bit tint fits exactly in the lift's spare motion slot.
    if motion.w == -1. && motion.z == 91. {
        finish.w=91.;
        paint=vec4f(paint.rgb*unpack4x8unorm(u32(motion.x)).zyx,paint.a);
    }
    let style=u32(round(finish.w));
    if style>=185u && style<=189u {return plumeVertex(pos,uv,m,paint,finish,motion);}
    if style==32u {return scorchVertex(pos,normal,uv,m,paint,finish,motion);}
    if style>=190u && style<=193u {return singeSheet(m,uv,paint,finish);}
    if style==49u {return garmentSheet(c3.xyz,c1.xyz,uv,paint,finish,motion.x);}
    var local=pos;
    let waterloop=motion.w == -2.;
    let tick=select(fountainClock(style,m[3].xyz),motion.x,waterloop);
    if waterloop {
        local=waterloop_motion(style,pos,uv,tick);
    } else if style>=100u && motion.w!=FLEX_JOINT {
        local=scenery_motion(style-100u,pos,uv,tick);
    }
    let fitted=style>=13u && style<=19u;
    var side=vec3f(1.);
    if form<0. {
        side=vec3f(length(c0.xyz),length(c1.xyz),length(c2.xyz));
        if form==CARVED {
            // Sticks of a frame meet on the diagonal of their own section.
            local.x+=sign(pos.x)*pos.y*props.y*side.y/side.x;
        }else if (style<=5u || fitted) && min(side.x,side.z)<3. {
            local*=arris(side,normal);
        }
    }
    let is_cable=style==13u && form<0. && side.y<.028 && side.z<.028 && side.x>.30 && c3.y>4.95 && c3.y<6.92;
    let bulb_r=length(c0.xyz);
    let is_string_bulb=style==4u && finish.y>.05 && c3.y>4.5 && abs(c3.x)<11.5 && bulb_r<.045 && abs(length(c1.xyz)-bulb_r)<.005;
    var shape_p=local;
    var shape_n=normal;
    if is_cable {
        // Slim the string-light wire to a sleek 8.5 mm electrical cord.
        shape_p.y*=.44;
        shape_p.z*=.44;
    } else if is_string_bulb {
        // Sculpt each string-light sphere into a teardrop glass bulb hanging
        // from a narrow neck and dark socket that meets the sagging cable.
        if pos.y>.42 {
            let u=saturate((pos.y-.42)/.58);
            let r_s=mix(.70,.36,smoothstep(0.,.35,u));
            shape_p=vec3f(pos.x*r_s,mix(.42,2.06,u),pos.z*r_s);
            shape_n=normalize(mix(normal,vec3f(pos.x,pos.y*.15,pos.z)+vec3f(0.,.001,0.),smoothstep(0.,.35,u)));
        } else {
            let t_b=saturate((pos.y+1.)/1.42);
            let r_b=mix(.94,.72,t_b*t_b);
            shape_p=vec3f(pos.x*r_b,pos.y*.96,pos.z*r_b);
        }
    }
    let vertex=flexVertex(shape_p,shape_n,motion);
    var p=(m*vec4f(vertex.p,1.)).xyz;
    if is_cable {
        // Match the exact parabolic catenary across each cable segment.
        let dx_seg=p.x-c3.x;
        p.y+=.018*dx_seg*dx_seg;
    }
    if style==37u && finish.x>.5 && finish.y!=2. {
        let reach=local.y*local.y;
        p.x+=reach*.053*sin(f.eye_time.w*1.45+p.x*.37+p.z*.72);
        p.z+=reach*.046*sin(f.eye_time.w*1.13+p.z*1.87+p.y*.18);
        // Low plants. The others are trees.
        if finish.y==3. || finish.y==4. {p=parted(p);}
    }
    if style==118u {p=guttered(p,uv.y,f.eye_time.w);}
    if style==150u {p=sloshed(p,local,m);}
    if style==148u {p=parted(p);}
    let dropped=m[3].y>-.01 && m[3].y<.05 && dot(c0.xyz,c0.xyz)<.004;
    var aloft=Adrift(vec3f(0.),vec3f(0.,1.,0.),0.);
    if (style==113u || style==114u || style==156u) && dropped {
        let at=m[3].xyz;
        if style!=113u {aloft=adrift(at);}
        if style==114u {p=at+aloft.by+spun(p-at,aloft.axis,aloft.angle);}
        // The shade stays on the floor and spreads as its petal rises.
        if style==156u {p+=vec3f(aloft.by.x,0.,aloft.by.z)+(p-at)*(6.*aloft.by.y);}
        p=strewn(p,at,f.eye_time.w);
    }
    if style==105u && m[3].y>3. {p=rattled(p,local,f.eye_time.w);}
    // Tulle lying on the ground.
    if style==151u {
        let speed=min(length(draught(p)),5.);
        p.y+=.012*speed*(.5+.5*sin(7.*f.eye_time.w+9.*local.x+5.*local.z));
    }
    // Table napkins and hanging tablecloth skirts lift and ripple in wingbeat gusts.
    if style==103u && p.y>.72 && p.y<.92 {
        let push=draught(p);
        let speed=min(length(push),6.);
        if speed>.15 {
            let flutter=smoothstep(.025,.095,abs(local.z));
            let wave=.5+.5*sin(17.*f.eye_time.w+23.*p.x+19.*p.z);
            p+=push*(.0022*flutter*wave)+vec3f(0.,.0045*speed*flutter*wave,0.);
        }
    }
    if style==155u && p.y<.74 {
        let push=draught(p);
        let speed=min(length(push),6.);
        if speed>.15 {
            let hang=saturate((.74-p.y)/.70);
            let wave=.65+.35*sin(11.*f.eye_time.w+5.*p.x+4.*p.z+6.*p.y);
            p+=vec3f(push.x,0.,push.z)*(.012*hang*hang*wave);
        }
    }
    if style==10u {p.x+=.006*sin(11.*f.eye_time.w+p.y*12.+p.z*3.);}
    if style==7u {
        // The comb follows the skull. The lower folds ride on the torso.
        let pin=smoothstep(1.24,1.69,local.y);
        p=mix(p,(skin[26]*vec4f(local,1.)).xyz,pin);
        let loose=(1.-pin)*uv.y*smoothstep(.0,.66,c1.y);
        let phase=uv.x*7.+f.eye_time.w*1.93-local.y*2.;
        p+=loose*(c0.xyz*.018*sin(phase)+c2.xyz*.021*cos(phase*1.74));
    }
    p+=weather_sway(style,p,local,uv,finish,c0.xyz,c2.xyz);
    // Cofactors preserve the normal on banked spans and on non-uniformly
    // stretched local pieces. The sign accounts for mirrored meshes.
    let a=cross(c1.xyz,c2.xyz);
    let b=cross(c2.xyz,c0.xyz);
    let c=cross(c0.xyz,c1.xyz);
    var n=(a*vertex.n.x+b*vertex.n.y+c*vertex.n.z)*select(1.,-1.,dot(a,c0.xyz)<0.);
    if style==114u {n=spun(n,aloft.axis,aloft.angle);}
    p=landmarkMotion(p,motion,true);
    n=landmarkMotion(n,motion,false);
    if motion.w==SHUTTLE {p+=motion.xyz*shuttle();}
    if motion.w<=LEGS {p=driven(p,motion);}
    var surface_uv=uv;
    if style==156u {surface_uv.y/=pow(1.+6.*max(aloft.by.y,0.),.5);}
    if fitted {
        // x follows the longest side, in metres.
        if form>=0. {side=vec3f(length(c0.xyz),length(c1.xyz),length(c2.xyz));}
        local*=side;
        surface_uv=vec2f(-1.,select(.5,uv.y,form==CARVED));
        if style==15u || style==16u {
            let flat=side.y<min(side.x,side.z);
            let along=side.x>side.z || flat;
            local=vec3f(select(local.z,local.x,along),select(local.y,local.z,flat),0.);
            surface_uv=.5*vec2f(select(side.z,side.x,along),select(side.y,side.z,flat));
        }else if side.y>max(side.x,side.z) {
            local=local.yxz;side=side.yxz;
        }else if side.z>side.x {
            local=local.zyx;side=side.zyx;
        }
        if form==BOARD && style!=15u && style!=16u {surface_uv=.5*side.yz;}
    }
    if waterloop {
        // An aqueduct has its own signed clock. Tag only these scenery
        // IDs for the fragment pass and carry the clock in the satin slot.
        finish.w+=200.;
        return Varying(f.vp*vec4f(p,1.),p,normalize(n),uv,paint,finish,local,tick,p);
    }
    if style==95u {
        // Station, section height and transverse axis in bridge metres.
        // Keep the survey frame through all world-space motion and folds.
        let axis=normalize(c1.xyz);
        local=vec3f(pos.x*length(c0.xyz),finish.y+dot(axis,pos.y*c1.xyz+pos.z*c2.xyz),finish.z+pos.z*finish.x);
        surface_uv=normal.yx;
    }
    if style==38u && finish.y!=0. {
        // The bridge is made of sheared blocks. Keep coordinates in the
        // authored span, before any district rotation, stretch or motion.
        let deck=finish.y>0.;
        let width=select(3.18,3.32,deck);
        let to_metres=width/max(.0001,length(c0.xyz));
        let depth=select(length(c2.xyz)*to_metres,finish.x,deck);
        let q=vec3f(pos.x*width,select(finish.x-pos.y*finish.y,pos.y*.26,deck),finish.z+pos.z*depth);
        let top=deck && normal.y>.5;
        local=vec3f(q.x,select(-to_metres,to_metres,top),q.z);
        surface_uv=select(select(q.xy,q.zy,abs(normal.x)>.5),q.xz,abs(normal.y)>.5);
        if top {
            // View projected into the moving span for lantern glints. Use
            // one frame for the full arch so a highlight can cross a join.
            let across=normalize(landmarkMotion(c0.xyz,motion,false));
            let up=landmarkMotion(c1.xyz,motion,false);
            let along=normalize(cross(across,up));
            let eye=f.eye_time.xyz-p;
            // Deck thickness is 0.26m before vertical stretching.
            let height=dot(eye,up)*.26/max(.0000001,dot(up,up));
            surface_uv=vec2f(dot(eye,across),dot(eye,along))*to_metres*(2.502/max(.25,height));
        }
    }
    var satin=select(0.,-tint.a,designed);
    if style==33u || style==61u {
        // Chart the town in metres before any fold bends it.
        let chart=town_chart(pos,normal,uv,finish,c0.xyz,c1.xyz,c2.xyz);
        surface_uv=chart.uv;
        paint.a=chart.span;
        satin=chart.tall;
    }
    if style==36u {
        // The broad swell moves the silhouette. Fine crests stay in the
        // lighting pass. Pin the shore and avoid drawing the reflected
        // surface into its own half-resolution buffer.
        p.y+=riverSwell(p.xz).z*smoothstep(.02,.51,uv.x);
    }
    if style==72u {local=motion.xyz;}
    let intrinsic=p;
    if f.bend.z!=0. && (motion.w>=0. || motion.w==FLEX_JOINT) {
        n=bendNormal(n,intrinsic);
        p=bendPoint(intrinsic);
    }
    if style==31u && f.bend.z==0. && dot(n,f.eye_time.xyz-p)< -1e-4 {
        return Varying(vec4f(0.,0.,2.,1.),p,n,surface_uv,paint,finish,local,satin,intrinsic);
    }
    var projected=f.vp*vec4f(p,1.);
    if motion.w==HELD {
        // Keep the grip clear of a wall at arm's length without moving
        // its lighting, nor placing the viewmodel in a remote reflection.
        projected.z*=.43;
        if f.scene.z>=.5 {projected=vec4f(0.,0.,2.,1.);}
    }
    let piece=fract(sin(dot(c3.xyz,vec3f(12.9898,78.233,37.719)))*43758.547);
    let seal=select(satin,piece,fitted);
    return Varying(projected,p,normalize(n),surface_uv,paint,finish,local,select(seal,HELD,motion.w==HELD),intrinsic);
}

@vertex fn person(@builtin(instance_index) actor:u32,@location(0) pos:vec3f,@location(1) normal:vec3f,
      @location(2) uv:vec2f,@location(3) weight:vec4f,@location(4) ids:vec4u,@location(5) open:vec4f)->Varying {
    return figure(actor,pos,normal,uv,weight,ids,open);
}
// The same body with its position one frame ago, from the bones stored after
// everybody's current ones.
struct Stride { @builtin(position) @invariant clip:vec4f, @location(0) uv:vec2f, @location(1) p:vec3f,
    @location(2) now:vec3f, @location(3) was:vec3f, @location(4) n:vec3f, @location(5) @interpolate(flat) wearer:f32,
    @location(6) @interpolate(flat) veil:f32 }
// Someone stepping out of the cheap figure of townlife.wgsl fills exactly the
// pixels that it leaves. The fraction of an actor's number says how many.
fn dissolved(clip:vec4f,actor:f32)->bool {
    let c=vec2u(clip.xy)&vec2u(3u);
    let x=c.x^c.y;
    let b=f32((x&1u)*8u+(c.y&1u)*4u+((x>>1u)&1u)*2u+((c.y>>1u)&1u))+.5;
    return fract(actor)*32.>b;
}
@vertex fn personStride(@builtin(instance_index) actor:u32,@location(0) pos:vec3f,@location(1) normal:vec3f,
      @location(2) uv:vec2f,@location(3) weight:vec4f,@location(4) ids:vec4u,@location(5) open:vec4f)->Stride {
    let v=figure(actor,pos,normal,uv,weight,ids,open);
    let j=ids+vec4u(actor*46u+64u*46u);
    let m=skin[j.x]*weight.x+skin[j.y]*weight.y+skin[j.z]*weight.z+skin[j.w]*weight.w;
    let i=ids+vec4u(actor*46u);
    let now=skin[i.x]*weight.x+skin[i.y]*weight.y+skin[i.z]*weight.z+skin[i.w]*weight.w;
    // Whatever else shapes the body this frame shaped it the last one too.
    let was=f.before*vec4f((m*vec4f(pos,1.)-now*vec4f(pos,1.)).xyz+v.p,1.);
    return Stride(v.clip,uv,v.p,steady(v.clip).xyw,was.xyw,v.n,select(0.,wearer_mark(actor),cloth.params.w==23.),v.intrinsic.z);
}
fn strode(v:Stride)->vec4f {
    let trip=clamp((v.now.xy/v.now.z-v.was.xy/max(.001,v.was.z))*vec2f(.5,-.5),vec2f(-2.),vec2f(2.));
    return vec4f(trip,folded(v.n)+vec2f(v.wearer,0.));
}
// Everything that shows of a cut-out cloth. Its fringe leaves the depth alone.
@fragment fn clothStride(v:Stride)->@location(0) vec4f {
    let hair=cloth.params.w==22.;
    if textureSample(albedo,tiles,select(v.uv,lock_uv(v.uv),hair)).a<select(.31,LOCK_CORE,hair) || clipped(v.p) || dissolved(v.clip,v.veil) {discard;}
    return strode(v);
}
// Its solid part, which writes depth. The same texels as in clothDepth.
@fragment fn coreClothStride(v:Stride)->@location(0) vec4f {
    if !solid_cloth(v.uv) || clipped(v.p) || dissolved(v.clip,v.veil) {discard;}
    return strode(v);
}
// Opaque Finish::Solid parts, with nothing to discard on stage.
@fragment fn solidClothStride(v:Stride)->@location(0) vec4f {return strode(v);}
// What has no polish and stands still: settle and the rays follow the depth buffer.
@fragment fn stillDepth()->@location(0) vec4f {return vec4f(9.,0.,0.,0.);}
// A dress tells the rays who wears it by shifting its normal, which spans less
// than two, to one of seven places. `marked` in rays.wgsl takes it off again.
fn wearer_mark(actor:u32)->f32 {
    let i=f32(actor%6u);
    return 2.1*(i-select(2.,3.,i<3.));
}
// A normal on an octahedron, y up, for the rays to start from.
fn folded(normal:vec3f)->vec2f {
    let n=normal/max(1e-8,abs(normal.x)+abs(normal.y)+abs(normal.z));
    let side=select(vec2f(-1.),vec2f(1.),n.xz>=vec2f(0.));
    return select((1.-abs(n.zx))*side,n.xz,n.y>=0.);
}
// Hip, knee, ankle and toe, from the shape the rig was made in.
fn leg_line(person:u32,leg:u32,rest:array<vec3f,4>)->array<vec3f,4> {
    let side=vec3f(select(-1.,1.,leg==0u),1.,1.);
    let bone=person*46u+27u+3u*leg;
    return array<vec3f,4>((skin[bone]*vec4f(rest[0]*side,1.)).xyz,(skin[bone+1u]*vec4f(rest[1]*side,1.)).xyz,
        (skin[bone+2u]*vec4f(rest[2]*side,1.)).xyz,(skin[bone+2u]*vec4f(rest[3]*side,1.)).xyz);
}
// The player's own body. Through its own eyes the head folds away into the
// collar, and an arm that the tool in hand already shows into its shoulder.
const WEARER=63u;
// Somebody from the street, whom passers.rs gives a body for a while.
fn townsperson(actor:u32)->bool {return actor>=40u && actor!=WEARER;}
fn tucked(p:vec3f,weight:vec4f,ids:vec4u)->vec3f {
    let head=dot(weight,select(vec4f(0.),vec4f(1.),(ids>=vec4u(25u) & ids<=vec4u(26u)) | (ids>=vec4u(33u) & ids<vec4u(42u))));
    let arm=dot(weight,select(vec4f(0.),vec4f(1.),(ids>=vec4u(16u) & ids<=vec4u(24u)) | ids>=vec4u(44u)));
    let q=mix(p,f.collar.xyz,f.collar.w*smoothstep(0.,.6,head));
    return mix(q,f.shoulder.xyz,f.shoulder.w*smoothstep(0.,.6,arm));
}
// Her partner steps in between the folds of the gown. Let the satin give way
// in front of his legs instead of closing over them.
fn pressed(p:vec3f)->vec3f {
    if all(skin[46u+1u][3].xyz==vec3f(0.)) {return p;}
    var q=p;
    let axis=skin[39][3].xz;
    for(var leg=0u;leg<2u;leg++) {
        let ends=leg_line(1u,leg,array<vec3f,4>(vec3f(.116,.95,0.),vec3f(.16,.557,.031),vec3f(.205,.09,0.),vec3f(.225,.045,.20)));
        for(var part=0;part<3;part++) {
            let a=ends[part]; let b=ends[part+1];
            let along=b-a;
            let c=a+along*saturate(dot(q-a,along)/dot(along,along));
            let inward=axis-c.xz;
            let far=length(inward);
            if far<.02 || distance(c,q)>.50 {continue;}
            let d=vec3f(inward/far,0.).xzy;
            let off=q-c;
            let ahead=dot(off,d);
            let wide=length(off-d*ahead);
            // A soft shoulder on both sides keeps the dent from reading as a hole.
            // The front of the gown stays a little ahead of the back it is
            // pressed against, or the two would show through each other.
            let reach=(.122-.022*f32(part))*(1.-smoothstep(.05,.20,wide));
            q+=d*max(0.,reach-ahead)*.94;
        }
    }
    // Her own legs are behind it. There the satin comes back the way it went.
    for(var leg=0u;leg<2u;leg++) {
        let ends=leg_line(0u,leg,array<vec3f,4>(vec3f(.101,.877,.019),vec3f(.143,.483,.051),vec3f(.175,.08,.032),vec3f(.19,.03,.17)));
        for(var part=0;part<3;part++) {
            let back=p-q; let given=length(back);
            if given<.001 {return q;}
            let a=ends[part]; let along=ends[part+1]-a;
            let off=q-a-along*saturate(dot(q-a,along)/dot(along,along));
            let ahead=dot(off,back/given);
            let wide=length(off-back*(ahead/given));
            let room=.085*(1.-smoothstep(.05,.13,wide));
            if ahead>-.25 {q+=back*saturate((room-ahead)/given);}
        }
    }
    return q;
}
// What a coat or a hat covers draws in, or it would show through wherever the
// two bend differently. `Passer::sign` leaves the measures in unused rows.
fn drawn_in(actor:u32,at:vec3f,normal:vec3f)->vec3f {
    let a=skin[actor*46u+3u];
    let b=skin[actor*46u+4u];
    if cloth.params.w==22. {return vec3f(at.x,select(at.y,min(at.y,b[1].w+.09*at.z),b[1].w>0.),at.z);}
    if a[0].w<=0. || !(cloth.params.w==20. || cloth.params.w==23. || cloth.params.w==25.) {return at;}
    let arm=smoothstep(.15,.25,abs(at.x));
    let shirt=smoothstep(a[1].w-.05,a[1].w,at.y)*(1.-smoothstep(.09,.13,abs(at.x)))*step(0.,at.z);
    let under=smoothstep(a[0].w-.07,a[0].w+.02,at.y)*(1.-smoothstep(a[2].w-.05,a[2].w-.02,abs(at.x)))
        *(1.-smoothstep(b[0].w-.05,b[0].w-.01,at.y))*(1.-shirt);
    // The trunk draws in toward its middle, so that flaps and linings go along.
    let far=length(at.xz);
    let dress=cloth.params.w==23.;
    let skirt=smoothstep(.25,.50,a[1].w-at.y)*select(.012,.30,dress);
    let trunk=vec3f(at.x,0.,at.z)*(min(.040+skirt,select(.55,.85,dress)*far)/max(far,1.e-4))
        +vec3f(0.,.016*smoothstep(b[0].w-.16,b[0].w-.07,at.y),0.);
    return at-under*mix(trunk,normal*.013,arm);
}
fn figure(actor:u32,pos:vec3f,normal:vec3f,uv:vec2f,weight:vec4f,ids:vec4u,open:vec4f)->Varying {
    let j=ids+vec4u(actor*46u);
    let m=skin[j.x]*weight.x+skin[j.y]*weight.y+skin[j.z]*weight.z+skin[j.w]*weight.w;
    var rest=caught_satin(actor,ids.x,pos,uv)+expression(actor,pos,uv);
    if townsperson(actor) {rest=drawn_in(actor,rest,normal);}
    var p=vec4f((m*vec4f(rest,1.)).xyz,1.);
    // The fitted train belongs to the pelvis. Resolve its edge against the
    // actual carpet while the dancer sinks into a step.
    if actor==0u && cloth.params.w==23. {
        let edge=min(2.375-abs(p.x),8.5-abs(p.z-.5));
        p.y=max(p.y,.003+.017*smoothstep(-.045,.0,edge));
        p=vec4f(pressed(p.xyz),1.);
    }
    if actor==WEARER {p=vec4f(tucked(p.xyz,weight,ids),1.);}
    var tone=cloth.tint.rgb;
    let material=cloth.params.w;
    if townsperson(actor) {
        let bone=skin[actor*46u+5u];
        if material==23. || material==25. {tone=vec3f(bone[0].w,bone[1].w,bone[2].w);}
    } else if actor>=8u && material==23. {
        // Reserve white silk for the couple. Dye background dresses once
        // in a restrained jewel-tone ensemble so repeated rigs stay distinct.
        let jewels=array<vec3f,8>(
            vec3f(.80,.24,.29),vec3f(.22,.59,.62),vec3f(.58,.34,.69),vec3f(.75,.54,.25),
            vec3f(.26,.43,.78),vec3f(.74,.34,.52),vec3f(.23,.59,.40),vec3f(.51,.57,.23));
        let slot=(actor-8u)/2u;
        tone*=jewels[(slot+(slot/8u)*2u)%8u];
    }
    // Only fabric can carry fuel or a tear. Pass the facing weight and wearer.
    var fabric=vec3f(0.,0.,f32(actor)+.49*select(0.,skin[actor*46u+2u][0].w,actor>=40u));
    if actor<40u && (material==23. || material==25. || material==29.) {
        fabric.x=f.burning[actor/4u][actor%4u];
        let tear=f.tears[actor];
        if tear[0].w>0. {
            // Reject the far side of a narrow sleeve, even when it comes
            // within the reach of a long pulled thread.
            fabric.y=tear[0].w*smoothstep(-.46,.29,dot(normal,cross(tear[1].xyz,tear[2].xyz)));
        }
    }
    if material==22. {return lock(m,p.xyz,normal,uv,open,cloth.tint,pos,fabric);}
    // An eye carries its optical axis. The pixel stage rounds the cornea.
    let facing=select(normal,vec3f(0.,0.,1.),material==21.);
    // Skin sends its opening in place of the finish, which clothPixel restores.
    var finish=cloth.params;
    if material==20. {
        // Its length marks the roots of hair. Two bones at a sharp bend would shorten it.
        let turned=(m*vec4f(open.xyz,0.)).xyz;
        finish=vec4f(turned*length(open.xyz)*inverseSqrt(max(1e-8,dot(turned,turned))),open.w);
    }
    else if material==23. || material==25. || material==29. {finish=tailored(open,actor);}
    else if material==28. {
        finish=open;
        // Coat and hat share one dye, the scarf and the umbrella another.
        let stuff=u32(round(open.w*127.));
        let bone=skin[actor*46u+select(0u,1u,stuff==5u || stuff==8u)];
        tone=vec3f(bone[0].w,bone[1].w,bone[2].w);
    }
    var worn=select(0.,f.fabric.x,actor==0u && ids.x==39u);
    // On a face it is how angry it is, or below nothing how frightened.
    if material==20. && uv.x>.77 {worn=dot(feeling(actor),vec2f(1.,-1.));}
    if material==25. || material==29. {
        // How much of this cloth moves with an arm tells a sleeve from a coat.
        let arms=(ids>=vec4u(6u) & ids<=vec4u(14u)) | (ids>=vec4u(16u) & ids<=vec4u(24u)) | ids>=vec4u(42u);
        worn=dot(weight,select(vec4f(0.),vec4f(1.),arms));
    }
    return Varying(f.vp*p,p.xyz,normalize((m*vec4f(facing,0.)).xyz),uv,vec4f(tone,cloth.tint.a),finish,pos,worn,fabric);
}

fn perturb(n:vec3f,dp:vec3f,dq:vec3f,du:vec2f,dv:vec2f,sample_n:vec3f,strength:f32)->vec3f{
    let x=cross(dq,n); let y=cross(n,dp);
    let t=x*du.x+y*dv.x;let b=x*du.y+y*dv.y;
    let m=inverseSqrt(max(1e-11,max(dot(t,t),dot(b,b))));
    let xy=sample_n.xy*2.-1.;
    let sz=sqrt(max(.16,1.-dot(xy,xy)));
    return normalize(n*sz+strength*m*(xy.x*t+xy.y*b));
}
// Use the swept chart for the nap and lamp pools, so the weave, the
// light and the shadow register as gravity turns through 90 degrees.
fn strataTextiles(v:Varying,base:vec3f,pixel:f32,style:u32)->vec3f{
    let power=.063+.937*f.weather.x;
    if style==62u{
        let half_width=v.params.x;
        let span=v.params.y;
        let uv=v.uv;
        let p=vec2f((uv.x-.5)*1.4*half_width,uv.y*span);
        let edge=.7*half_width-abs(p.x);
        let curve=min(abs(v.local.x),min(abs(v.local.y),abs(v.local.z)));
        let landing=1.-smoothstep(.0,.022,curve);
        let pool=(fract(uv.y*4.+.5)-.5)*span*.25;
        let light=vec2f(edge+.13,pool);
        let rail=1./(1.+dot(light,light)*1.59);
        let arch=p-vec2f(.07,.4*span);
        let chandelier=landing*exp(-dot(arch,arch)*.39);
        let seam=1.-smoothstep(.004,.007+pixel,abs(edge-.043));
        let yarn=grain(floor(p*vec2f(311.,236.)));
        let nap=(yarn-.5)*(1.-smoothstep(.009,.041,pixel));
        let row=p*vec2f(2.84,40./span);
        let cell=abs(fract(row+vec2f(.5*floor(row.y),.0))-.5);
        let point=length(cell);
        let leaf=length(cell-vec2f(.124,.143));
        let detail=1.-smoothstep(.016,.06,pixel);
        let aa=clamp(1.67*pixel,.005,.08);
        let seed=1.-smoothstep(.021,.031+aa,point);
        let braid=1.-smoothstep(.007,.018+aa,abs(min(leaf,point)-.084));
        let rose=detail*(seed*.55+braid*.35);
        let roll=.174+.049*cos(uv.y*12.566)+.046*cos(p.x*2.3);
        let red=base*(roll+1.21*rail+1.39*chandelier)*(1.+nap*.65+rose);
        let thread=vec3f(1.,.38,.092)*(rose*(.041+.14*rail)+.044*seam);
        let line=arch.y+.42*arch.x+.16*arch.x*arch.x;
        let fleck=grain(floor(p*vec2f(113.,98.)));
        let sheen=vec3f(.82,.56,.30)*(.022+pow(fleck,12.)*.18)*exp(-line*line*2.4)*chandelier;
        return (red+thread+sheen)*power+base*f.weather.w*.6;
    }
    if style==64u && v.params.z>1.{
        // Twenty-four gathered folds between two rolled gilt rims.
        let pleat=.5+.5*cos(v.uv.y*150.79645);
        let heat=.64+.26*sin(3.14159*v.uv.x);
        let edge=pow(pleat,8.);
        let silk=base*(.57+.78*pleat)+vec3f(.92,.27,.14)*edge;
        return silk*power*heat;
    }
    if style==65u{
        let swept=v.params.x>1.;
        let n=normalize(v.n);
        let eye=f.eye_time.xyz-v.p;
        let r=reflect(-normalize(eye),n);
        let metal=v.params.y;
        let cube=floor(v.p*156.);
        let patina=grain(cube.xz+vec2f(5.,13.)*cube.y);
        let reflection=gallery_light(r,.13);
        let bevel=1.-smoothstep(.011,.12,abs(r.y-.19));
        let glow=pow(.5+.5*cos(18.*r.y+7.*r.z),8.);
        let phase=select(v.local.y,v.uv.y*4.,swept);
        let shade=pow(.5+.5*cos(phase*6.2831853),3.);
        let brass=metal*metal*(.021+.42*shade+.47*glow+.38*bevel);
        let varnish=(mix(.34,.062,metal)+.075*shade+v.params.z*.62+brass)*base;
        let detail=grain(cube.xy+vec2f(11.,7.)*cube.z);
        let flicker=pow(detail,13.)*pow(shade,5.)*metal*metal;
        let gloss=reflection*base*(.34+.79*metal)+vec3f(1.,.74,.44)*flicker*.28;
        let grain_leg=.5+.5*cos(8.6*v.p.y+2.5*v.p.z+fibres(v.p.xy*4.3));
        let light=vec3f(.038,.015,.007)*shade*(.38+.62*grain_leg)*(1.-metal);
        return (varnish+gloss+light)*(.91+.18*patina)*power;
    }
    let q=v.local.xy;
    let fold=.5+.5*cos(q.x*49.+.7*sin(q.x*37.+q.y*2.7));
    let lamp=vec2f(q.x*2.1,(q.y+.095)*1.77);
    let falloff=exp(-3.4*dot(lamp,lamp));
    if style==63u{
        let glare=.18+.39*fold+1.1*falloff;
        return (base*glare+vec3f(.93,.16,.05)*falloff*falloff)*v.params.z*power;
    }
    let silk=(.074+.17*fold+.25*pow(fold,5.))*(.49+falloff);
    return base*silk*power;
}

// Unfold the runner across the actual tread and riser in carpet half-widths.
// A mitre turns the woven border through each square landing.
fn stairWeave(v:Varying,base:vec3f,pixel:f32)->vec3f{
    var p=vec2f(2.*v.local.x,v.params.z+v.params.x*(v.local.y+.5)+v.params.y*(.5-v.local.z));
    let corner=v.params.y==0.;
    if corner {
        p=2.*select(v.local.xz,-v.local.zx,v.local.x> -v.local.z);
    }
    let edge=1.-abs(p.x);
    let crest=select(1.-smoothstep(.0,.046,.5-v.local.z),0.,corner || abs(v.n.y)<.5);
    let front=abs(v.n.y)<.5;
    let face=select(1.,.25+.4*smoothstep(-.36,.53,v.local.y),front);
    let detail=1.-smoothstep(.002,.014,pixel);
    let pool=.5+.5*cos(1.6*p.y+1.2*p.x);
    let dy_s=p.y-3.1+.54*p.x;
    let shaft=exp(-9.*dy_s*dy_s);
    let light=(.32+.78*pool+.31*smoothstep(.72,1.,abs(p.x))+.9*shaft)*face;
    let woven=weave(vec2f(.5+p.x*.5,.5+(fract(p.y*.35+.5)-.5)*.39916),base,true);
    let color=mix(base*.88,woven*.89,select(.23+.77*detail,.44*detail,edge>.25));
    let fleck=grain(floor(p*vec2f(89.,132.)));
    let glint=vec3f(.85,.58,.32)*(.010+pow(fleck,14.)*.18)*(.34*crest+.40*shaft)*detail;
    let thread=vec3f(1.,.51,.19)*(1.-smoothstep(.003,.01+pixel,abs(edge-.024)));
    return (color*light+.29*thread*face+glint+base*crest*.29)*(.095+.905*f.weather.x);
}

// Each lunette has a pleated red lining, etched brass fanlight and ivory beads.
fn stairGallery(v:Varying,base:vec3f,pixel:f32)->vec3f{
    let p=v.local.xy*vec2f(v.params.x,3.82);
    let r=.5*v.params.x-.19;
    let q=vec2f(p.x,max(.0,p.y-.28)*r/1.36);
    let d=r-length(q);
    let aa=clamp(pixel,.001,.04);
    let a=atan2(q.x,max(.0001,q.y));
    let fan=sin(13.*a)*length(q);
    let arch=smoothstep(.27,.38,p.y);
    let spoke=arch*(1.-smoothstep(.022,.046+8.*aa,abs(fan)));
    let trim=1.-smoothstep(.008,.014+aa,abs(min(abs(d),abs(d-.08))-.017));
    let scallop=.23+.059*sin(a*13.);
    let ring=arch*(1.-smoothstep(.003,.012+aa,abs(d-scallop)));
    let brass=vec3f(.79,.43,.135)*(.32+.12*sin(5.*p.y+3.*p.x));
    let pleat=.5+.5*cos(43.*p.x+.63*sin(p.x*21.+p.y*1.71));
    let beam=vec2f(1.5*p.x,1.12*(p.y+.21));
    let heat=exp(-dot(beam,beam));
    let stitch=.5+.5*cos(236.*p.x+.74*cos(87.*p.y));
    let close=1.-smoothstep(.003,.009,pixel);
    let silk=(.028+.123*pleat+.091*pow(pleat,6.)+.018*stitch*close)*(.4+heat*5.7);
    let glass=base*silk+vec3f(.65,.078,.024)*heat*heat;
    let wood=vec3f(.014,.006,.009)*(.27+.32*pleat);
    let inside=smoothstep(.032,.076,d);
    let light=mix(wood,glass,inside)+brass*(trim+inside*(spoke+ring));
    return light*v.params.z*(.07+.93*f.weather.x);
}

// Amber glass is dark at the rolled rims and brightest in a thin
// filament. Reduce the flute contrast as the ribs become subpixel.
fn stairGlass(v:Varying,base:vec3f,pixel:f32)->vec3f{
    let facing=saturate(dot(normalize(v.n),normalize(f.eye_time.xyz-v.p)));
    let pleat=.5+.5*cos(150.79645*v.uv.x);
    let rib=mix(.44,pleat,1.-smoothstep(.002,.009,pixel));
    let heat=(1.-smoothstep(.16,.51,abs(v.local.y)))*(.2+.8*facing);
    let core=pow(rib,4.)*heat;
    let glass=base*(.16+.42*rib+.47*heat)+vec3f(.75,.77,.65)*core;
    let distance_gain=1.+1.21*smoothstep(1.1,5.,1./max(.005,v.clip.w));
    return glass*distance_gain*(.043+.957*f.weather.x);
}

// Ebonised wood, a shell inlay around each clock and narrow strips of
// brass that reflect a softer version of the opposite landing light.
fn stairCasework(v:Varying,base:vec3f,pixel:f32)->vec3f {
    let p=v.local.xy*v.params.xy;
    let x=abs(p.x);
    let cut=.5*v.params.x-x;
    let ring=length(p);
    let a=atan2(p.x,p.y);
    let aa=clamp(.66*pixel,.0009,.025);
    let ray=.5+.5*cos(24.*a);
    let flutes=.5+.5*cos(63.*p.x+1.08*sin(3.7*p.x+.27*p.y));
    let burl=fibres(p*vec2f(16.,2.7));
    let glow=exp(-2.4*abs(ring-.47));
    let bevel=exp(-55.*abs(cut-.05));
    let recess=smoothstep(0.,.096,cut);
    let lining=base*(.19+.79*flutes+.56*burl)*(.54+.46*recess);
    let shell=1.-smoothstep(.005,.015+aa,abs(ring-.798-.075*ray));
    let trim=1.-smoothstep(.006,.009+aa,min(abs(cut-.07),abs(cut-.118)));
    let enamel=vec3f(.66,.31,.12)*(trim*.34+shell*.59+bevel*.081);
    let eye=normalize(f.eye_time.xyz-v.p);
    let r=reflect(-eye,normalize(v.n));
    let spec=pow(.5+.5*cos(17.*r.y+2.*r.x+4.*r.z),9.);
    let grain=vec3f(.076,.026,.011)*flutes*spec*(.44+.74*burl);
    let aura=glow*(.15+.27*ray)*vec3f(.68,.24,.042);
    return (lining+enamel+grain+aura)*(.072+.928*f.weather.x);
}

// Cut glass carries the edge tint. The facets catch window light as the
// wire turns. Keep the brightest fire in the stones at the intersections.
fn lantern_glass(v:Varying,base:vec3f,n:vec3f,flat:vec3f,axis:vec3f,jewel:bool)->vec3f{
    let view=normalize(f.eye_time.xyz-v.p);
    let cut=flat*sign(dot(flat,n))*inverseSqrt(max(1e-24,dot(flat,flat)));
    let ray=reflect(-view,normalize(mix(n,cut,select(.15,.87,jewel))));
    let reflection=gallery_light(ray,.145);
    let phase=dot(ray,vec3f(2.21,-1.57,1.33));
    // Cut glass & gilt rods obey room light with warm specular catch — no rainbow fire.
    let room_l=energy(volume_uv(v.p)).rgb*(.08+.92*f.weather.x);
    if jewel {
        let cell=fract(v.uv*vec2f(8.,5.));
        let split=abs(cell.x+cell.y-1.);
        let plane=step(1.,cell.x+cell.y);
        let flare=pow(.5+.5*cos(phase*6.7+plane),15.);
        let light=(room_l*.45+vec3f(.18,.15,.12)*pow(1.-split,3.))+.46*reflection;
        let stone=vec3f(.007,.012,.024)+base*.18+light;
        let bezel=1.-smoothstep(.019,.055,abs(v.local.y));
        return mix(stone,vec3f(.78,.34,.065)*(.45+reflection),bezel)
            +(base+room_l)*(1.15*flare);
    }
    let across=view-axis*(dot(axis,view)/max(1e-24,dot(axis,axis)));
    let face=saturate(dot(n,across)/max(.036,length(across)));
    let path=v.uv.y*4.;
    let wave=.5+.5*cos(6.283185*path+1.37*phase);
    let rib=pow(wave,7.);
    let glint=exp(-99.*(face-.64)*(face-.64));
    let glow=.045+pow(face,12.)*(.32+.85*rib)+glint*(1.15+.45*wave);
    let tint=base*base/max(.025,max(base.r,max(base.g,base.b)));
    let lamp=pow(.5-.5*cos(6.283185*path),11.)*pow(face,23.);
    return mix(base,tint,.55)*glow*(.45+room_l)+reflection*(.08+.22*wave)
        +vec3f(1.,.82,.56)*(.08*glint+lamp*.75);
}

// Four marble squares span the existing map. Flip and exchange like-coloured
// cuts, preserving the joints and the correct mip at a change of tile.
fn marble_floor(v:Varying,base:vec3f,dx:vec2f,dy:vec2f,outside:bool)->vec4f {
    let aa=.5*(abs(dx)+abs(dy));
    let pixel=max(max(aa.x,aa.y),.0001);
    // Only rain on uncovered stone (or an opened ballroom ceiling) pools.
    let exposed=weather_exposed(v.p);
    let dream_floor=f.scene.x==1. || f.scene.x==2.;
    var laid:Paving;
    if dream_floor {
        laid=dream_paving(v,base,dx,dy,f.fabric.y);
    } else {
        laid=paving(v,base,dx,dy,f.fabric.y*exposed);
    }
    let tread=trodden(v.intrinsic,pixel);
    let damp=wet_print(tread,v.intrinsic,pixel);
    laid.film=max(laid.film,damp);
    laid.rough=mix(laid.rough,.07,damp);
    var wet=wet_paving(v.p,pixel,exposed,laid.pigment,laid.slope,laid.rough,laid.film,laid.recess);
    let film=wet.film;
    let rough=wet.rough;
    let recess=wet.recess;
    var cover=vec3f(0.);
    if exposed>0. || frost[0].point.w>=0. {cover=driftCover(v.p,pixel,recess,f.weather.y*exposed);}
    if exposed>0. && cover.x>0. {
        // Trodden snow is packed, with a rim around it.
        let pressed=dent(tread,.012,pixel);
        let left=unfilled(tread);
        wet.slope+=pressed.slope*(.55*cover.x*left);
        cover.x*=1.-.58*pressed.floor*left;
    }
    let snow=cover.x;
    let polish=1.-smoothstep(.07,.70,rough);
    let n=normalize(vec3f(wet.slope.x,1.,wet.slope.y));
    let pigment=wet.pigment;
    var surface=v;
    surface.params.x=mix(rough,.36+.43*cover.z,snow);
    surface.params.y=laid.metal*(1.-snow);
    let frostColour=vec3f(.44,.58,.82)*(.26+1.02*cover.z)+.08*pigment;
    let diffuse=mix(pigment*(1.-.45*film),frostColour,snow*.86)*(1.-soot(v.p,n));
    var lit=radiance(surface,n,diffuse,false,false)+vec3f(.24,.59,1.08)*cover.y+vec3f(.48,.62,.86)*wet.glint*.14*(1.-snow);
    if dream_floor && snow<.95 {
        // Glass-roofed platform and archive floors receive cool moonlit sky light
        // overhead, keeping stone grain and mortar readable rather than black.
        let sky_up=vault(normalize(vec3f(wet.slope.x*.35,1.,wet.slope.y*.35)))*(1.-.70*recess);
        let roof_fill=select(.34,.44,f.scene.x==2.)*(1.-.35*film)*(1.-snow);
        lit+=diffuse*sky_up*roof_fill;
    }
    if f.scene.z<.5 && f.fabric.z< -1e5 {
        // Without a floor reflection pass (Performance preset), blend an
        // analytic gallery/sky reflection so wet puddles and marble still read.
        let eye=normalize(f.eye_time.xyz-v.p);
        let facing=saturate(dot(eye,n));
        let ray=reflect(-eye,n);
        let env=select(gallery_light(ray,rough)*(.55+.45*f.weather.x),dome(ray),outside || dream_floor);
        let g=1.-facing;
        let damp_gain=select(0.,.06+.14*polish+g*g*g*.18,dream_floor);
        let coat=(.018+.075*polish*polish+.17*film+g*g*g*(.095+.30*polish)+damp_gain)*(1.-.83*recess)*(1.-.93*snow);
        return vec4f(lit*(1.-coat*.84)+env*coat/(1.+dot(env,vec3f(.24,.64,.12))*.066),1.);
    }
    if f.scene.z>=.5 || f.fabric.z!=0. {return vec4f(lit,v.tint.a);}

    // Project the perturbed ray through the flat mirror's camera and scale
    // parallax and blur by the reflected inverse depth packed in pavement.a
    // during pass 0. Near floor contact (shoes, hems, tripod and furniture
    // feet), parallax and cone radius tighten to crisp mirror contact while
    // respecting the 0.49 scissor bound in reflections::floor().
    let eye=normalize(f.eye_time.xyz-v.p);
    let facing=saturate(dot(eye,n));
    let ray=reflect(-eye,n);
    let clip=f.vp*vec4f(ray.x,-ray.y,ray.z,0.);
    let screen=v.clip.xy/f.screen.xy;
    let target_uv=.5+clip.xy*vec2f(.5,-.5)/max(.16,clip.w);
    let inv_w=max(1e-5,v.clip.w);
    let inv_d0=textureSampleLevel(pavement,clamp_linear,screen,0.).a;
    let hit0=saturate(1.-inv_d0/inv_w);
    let at=mix(screen,target_uv,min(.49,hit0*1.08));
    let contact_cone=mix(.06,1.,smoothstep(.005,.42,hit0));
    // Stretch the lobe along projected vertical, including when the view rolls.
    // Sample prefiltered floor mips for smooth rough-marble reflections while
    // keeping mip 0 razor-sharp at floor contact (shoes, hems, furniture feet).
    let aspect=f.screen.x/f.screen.y;
    let up=f.vp[1].xy*vec2f(aspect,-1.);
    let along=up*inverseSqrt(max(.04,dot(up,up)));
    let radius_y=select(
        min(.023,(.0014+.040*rough*rough)*contact_cone),
        min(.088,(.0016+.185*rough*rough)*contact_cone),
        dream_floor,
    );
    let blur_px=radius_y*f32(textureDimensions(pavement).y);
    let streak=vec2f(1./aspect,1.)*radius_y*along*(select(.82,.96,dream_floor)-.45*facing);
    var image:vec3f;
    if ultra_tier() {
        // Ultra full-resolution 5-mip anisotropic reflection gather: silky
        // honed-stone sheen with razor-crisp contact at shoes and dress hems.
        let lod=clamp(log2(max(1.,blur_px*select(.85,.62,dream_floor))),0.,4.);
        let s1=select(.52,.60,dream_floor);
        let s2=select(1.16,1.38,dream_floor);
        image=.30*textureSampleLevel(pavement,clamp_linear,at,lod).rgb
            +.22*(textureSampleLevel(pavement,clamp_linear,at+streak*s1,lod).rgb
                 +textureSampleLevel(pavement,clamp_linear,at-streak*s1,lod).rgb)
            +.13*(textureSampleLevel(pavement,clamp_linear,at+streak*s2,lod).rgb
                 +textureSampleLevel(pavement,clamp_linear,at-streak*s2,lod).rgb);
    } else {
        let lod=clamp(log2(max(1.,blur_px*select(.92,.68,dream_floor))),0.,3.);
        let s1=select(1.,1.25,dream_floor);
        image=.44*textureSampleLevel(pavement,clamp_linear,at,lod).rgb
            +.28*(textureSampleLevel(pavement,clamp_linear,at+streak*s1,lod).rgb
                 +textureSampleLevel(pavement,clamp_linear,at-streak*s1,lod).rgb);
    }
    let g=1.-facing;
    let fresnel=g*g*g;
    // Stone and oak are dielectric. Head on they give back a few hundredths,
    // and only a wet or a waxed patch comes near a mirror.
    var coat=(.018+.075*polish*polish+.17*film+fresnel*(.095+select(.30,.36,ultra_tier())*polish))
            *(1.-.83*recess)*(1.-.93*snow);
    if dream_floor {
        // Wet night flagstones & conservatory slate stretch every lamp and the
        // moonlit glass-vault sky across damp stone between standing puddles.
        let damp_sheen=1.-smoothstep(.08,.62,rough);
        let sky_refl=vault(normalize(vec3f(ray.x,max(.08,ray.y),ray.z)));
        let sky_mix=(.12+.22*damp_sheen+.18*fresnel)*(1.-.65*film);
        image=max(image,sky_refl*sky_mix)+sky_refl*(.09+.14*fresnel)*(1.-.75*film);
        let wet_coat=(.045+.115*damp_sheen+.20*film+fresnel*(.15+.36*damp_sheen))
            *(1.-.76*recess)*(1.-.93*snow);
        coat=max(coat,wet_coat);
    }
    let edge_shadow=carpet_marble_shadow(v.p,pixel);
    let floor_lit=lit*edge_shadow.x;
    coat*=edge_shadow.y;
    let light=dot(image,vec3f(.24,.64,.12));
    return vec4f(floor_lit*(1.-coat*.84)+image*coat/(1.+light*.066),1.);
}

// A flat, pale sheet of guest glass is a window, not a thick casting. Curved
// ware, rounded rims and stained panes keep the blown-glass finish. Coarse
// derivatives give a whole quad the same answer, so it can branch safely.
fn pane_clarity(base:vec3f,dpx:vec3f,dpy:vec3f,dnx:vec3f,dny:vec3f)->f32 {
    let bend=max(length(dnx)/max(1.e-7,length(dpx)),
        length(dny)/max(1.e-7,length(dpy))); // radians per metre
    let pale=min(base.r,min(base.g,base.b))/max(.001,max(base.r,max(base.g,base.b)));
    return (1.-smoothstep(.8,2.4,bend))*smoothstep(.12,.30,pale);
}
// Premultiplied. Both faces of the sheet reflect by Fresnel, over a trace of
// absorption. Dark tints stay smoked. The room's own lamps supply the glints.
fn window_glass(surface:Varying,n:vec3f,view:vec3f,base:vec3f,room:vec3f)->vec4f {
    let side=select(-1.,1.,dot(n,view)>=0.);
    let grazing=1.-saturate(abs(dot(n,view)));
    let bounce=.04+.96*pow(grazing,5.);
    let mirror=2.*bounce/(1.+bounce)*select(.45,1.,side>0.);
    // Stay above the .08 cut-off in glaze(), or frost skips the pane.
    let depth=mix(surface.tint.a,.085,smoothstep(.02,.40,max(base.r,max(base.g,base.b))));
    // At night only the lamps read in a window. Drop the ambient floor of the
    // reflection, which would lay a grey veil over whatever is inside.
    let lamps=gallery_light(reflect(-view,n*side),.04);
    let shine=radiance(surface,n,vec3f(0.),false,false)+mirror*room*lamps*lamps/(.7+lamps);
    let peak=max(shine.r,max(shine.g,shine.b));
    return vec4f(shine+.05*depth*base*room,clamp(max(depth,max(mirror,.6*peak)),0.,.94));
}

fn horizonColour(v:Varying,style:u32,n:vec3f,base:vec3f,pixel:f32,metric:mat2x2f)->vec4f {
    if style>=83u && style<=85u {
        return vec4f(street_trim(v,n,base,pixel,style),1.);
    }
    let screen_uv=v.clip.xy/f.screen.xy;
    if style==35u && f.streets[0].end>0. {
        let road=street_material(v,n,pixel);
        if road.x>=0. {return vec4f(weather_street_finish(v,n,vec3f(.18),road,pixel),1.);}
    }
    var light=vista_light(v,style,base,n,pixel,screen_uv,metric);
    if f.boulevard[0].w>0. && style==35u {
        light+=boulevard_glint(v,n,base);
    }
    return vec4f(light,1.);
}

// Pack reflected inverse depth into pavement.a on pass 0 (f.scene.z == 1)
// for opaque draws, keeping alpha untouched for blended draws and stage passes.
fn floor_pack(v:Varying,c:vec4f)->vec4f {
    return vec4f(c.rgb,select(c.a,v.clip.w,f.scene.z==1.));
}
// The landscape batch has its own depth atlas and never samples indoor material maps.
@fragment fn horizonPixel(v:Varying)->@location(0) vec4f {
    return floor_pack(v,horizonSurface(v,true));
}
@fragment fn openHorizonPixel(v:Varying)->@location(0) vec4f {
    return floor_pack(v,horizonSurface(v,false));
}
// The town has a program for each kind of surface. Only the pierced pieces,
// and a pass with a clipping plane, may discard.
@fragment fn frontPixel(v:Varying)->@location(0) vec4f {
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return town_pack(v,house_front(v,pixel),pixel);
}
@fragment fn frontClipped(v:Varying)->@location(0) vec4f {
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    if clipped(v.p) {discard;}
    return town_pack(v,house_front(v,pixel),pixel);
}
@fragment fn trimPixel(v:Varying)->@location(0) vec4f {
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return town_pack(v,house_trim(v,pixel),pixel);
}
@fragment fn trimClipped(v:Varying)->@location(0) vec4f {
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    if clipped(v.p) {discard;}
    return town_pack(v,house_trim(v,pixel),pixel);
}
@fragment fn piercedPixel(v:Varying)->@location(0) vec4f {
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    if clipped(v.p) {discard;}
    return town_pack(v,pierced_work(v,pixel),pixel);
}
@fragment fn quayPixel(v:Varying)->@location(0) vec4f {
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return quay_pack(v,pixel);
}
@fragment fn quayClipped(v:Varying)->@location(0) vec4f {
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    if clipped(v.p) {discard;}
    return quay_pack(v,pixel);
}
fn quay_pack(v:Varying,pixel:f32)->vec4f {
    let n=normalize(v.n);
    if v.params.w<36. && f.streets[0].end>0. {
        let road=street_material(v,n,pixel);
        if road.x>=0. {return floor_pack(v,vec4f(weather_street_finish(v,n,vec3f(.18),road,pixel),1.));}
    }
    let albedo=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    let lit=weather_facade_finish(v,n,albedo,quay_stone(v,pixel));
    return floor_pack(v,vec4f(outdoor_air(v,lit),1.));
}
fn town_pack(v:Varying,town:Town,pixel:f32)->vec4f {
    var lit=town.lit*mix(vec3f(1.),f.sky_tint.rgb,.73);
    lit=weather_facade_finish(v,town.normal,town.albedo,lit);
    return floor_pack(v,vec4f(outdoor_air(v,lit),1.));
}
fn horizonSurface(v:Varying,streets:bool)->vec4f {
    let style=u32(round(v.params.w));
    let n=normalize(v.n);
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    let metric=mat2x2f(dpdx(v.intrinsic.xz),dpdy(v.intrinsic.xz));
    if clipped(v.p) || (style==36u && f.scene.z==3.) {discard;}
    let base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    if !streets {
        return vec4f(vista_light(v,style,base,n,pixel,v.clip.xy/f.screen.xy,metric),1.);
    }
    let colour=horizonColour(v,style,n,base,pixel,metric);
    if style>=83u && style<=85u {return glaze(v,colour,pixel);}
    return colour;
}

@fragment fn opaquePixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return floor_pack(v,glaze(v,roomRadiance(v,false,true,true,true),pixel));
}
@fragment fn roomPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return glaze(v,roomRadiance(v,false,true,true,true),pixel);
}
// Only fully covered room materials use the prepass. The same building
// vertex shader and clipping plane apply in the colour and depth draws.
fn clipped(p:vec3f)->bool {
    return dot(f.clip,vec4f(p,1.))<.002;
}
@fragment fn roomDepth(v:Varying){
    if clipped(v.p) {discard;}
}
// For the rays: where a surface faces, and how rough it is behind a 9 that
// tells it from the stride of a person. The floor has a mirror of its own.
// Runs only on stage, which is never clipped, and lays down the depth as well.
@fragment fn roomGloss(v:Varying)->@location(0) vec4f {
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    if is_car_paint(u32(round(v.params.w)),v.params) {return car_gloss_coat(v,pixel);}
    let floor=abs(v.p.y)<.016 && abs(v.n.y)>.99;
    return vec4f(9.+select(clamp(v.params.x,.05,1.),1.,floor),0.,folded(normalize(v.n)));
}
@fragment fn coveredPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return floor_pack(v,glaze(v,roomRadiance(v,true,false,true,true),pixel));
}
@fragment fn clippedPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return floor_pack(v,glaze(v,roomRadiance(v,true,true,true,true),pixel));
}
@fragment fn coreWallPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return floor_pack(v,glaze(v,roomRadiance(v,true,false,false,false),pixel));
}
@fragment fn coreClippedPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return floor_pack(v,glaze(v,roomRadiance(v,true,true,false,false),pixel));
}
@fragment fn coreAlphaPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return glaze(v,roomRadiance(v,false,true,false,false),pixel);
}

// Specialized shader for the glass on a laid table: lead crystal, the light it gathers
// on the cloth, and the stock finishes that share its mesh.
@fragment fn tablewarePixel(v:Varying)->@location(0) vec4f{
    let dp=dpdx(v.p);let dq=dpdy(v.p);
    let chart_u=dpdx(v.uv);let chart_v=dpdy(v.uv);
    let dlx=dpdx(v.local);let dly=dpdy(v.local);
    let turn=length(dpdxCoarse(v.n))+length(dpdyCoarse(v.n));
    let pixel=max(length(dp),length(dq));
    let id=u32(round(v.params.w))-100u;
    if clear_finish(id) {
        if clipped(v.p) {discard;}
        let outside=all(v.p.xz>f.open_air.xy) && all(v.p.xz<f.open_air.zw);
        return glaze(v,clear_surface(id,v,normalize(v.n),outside,dp,dq,chart_u,chart_v,dlx,dly,turn),pixel);
    }
    return glaze(v,roomRadiance(v,false,true,false,false),pixel);
}

// Specialized water shader (styles 115..=117, 120 and 153). All water hands `radiance`
// the same bare face of style 100.
@fragment fn waterPixel(v:Varying)->@location(0) vec4f{
    let dp=dpdx(v.p);let dq=dpdy(v.p);
    let dlx=dpdx(v.local);let dly=dpdy(v.local);
    let pixel=max(length(dp),length(dq));
    if clipped(v.p) {discard;}
    let base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    let outside=all(v.p.xz>f.open_air.xy) && all(v.p.xz<f.open_air.zw);
    return glaze(v,water_surface(u32(round(v.params.w))-100u,v,normalize(v.n),base,outside,dp,dq,dlx,dly,pixel),pixel);
}

// Specialized prepassed architecture shader (styles 0,2,4,5,7,8,10,12..=19):
// prunes carpet, velvet, flora, crystal, handled furnishings and signs.
@fragment fn coreArchPixel(v:Varying)->@location(0) vec4f{
    let style=u32(round(v.params.w));
    var n=normalize(v.n);
    let plane=on_face(v.p,n);
    let uv=plane*.475;
    let dp=dpdx(v.p);let dq=dpdy(v.p);let du=dpdx(uv);let dv=dpdy(uv);
    let dlx=dpdx(v.local);let dly=dpdy(v.local);
    let pixel=max(length(dp),length(dq));
    var base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    if style>=13u && style<=19u {
        if style==13u && v.p.y>4.9 && v.p.y<6.95 && v.uv.x>0. && v.uv.x<.013 && v.uv.y>0. && v.uv.y<.013 {
            return floor_pack(v,glaze(v,vec4f(fitting_cable(v,n,dp,dq),v.tint.a),pixel));
        }
        let coat=interior(v,style,base,n,dp,dq,dlx,dly,plane,on_face(dp,n),on_face(dq,n),coarse(pixel));
        var surface=v;
        surface.params=vec4f(coat.rough,coat.metal,v.params.z,0.);
        return floor_pack(v,glaze(v,vec4f(radiance(surface,coat.n,coat.pigment*(1.-soot(v.p,coat.n)),false,false),v.tint.a),pixel));
    }
    if style==4u && abs(v.params.y-.1)<.02 {
        return floor_pack(v,glaze(v,vec4f(fitting_bulb(v,n,base,dp,dq),v.tint.a),pixel));
    }
    if style==2u {
        let trowel=textureSampleGrad(surfaces,tiles,uv,1,du,dv);
        base*=.74+.30*trowel.g+.26*trowel.b;
        n=perturb(n,dp,dq,du,dv,textureSampleGrad(reliefs,tiles,uv,0,du,dv).rgb,.09);
    }else if style==5u {
        base*=.53+1.2*textureSampleGrad(oak,tiles,uv,du,dv).rgb;
        n=perturb(n,dp,dq,du,dv,textureSampleGrad(oak_n,tiles,uv,du,dv).rgb,.3);
    }
    var surface=v;
    var sheen=vec3f(0.);
    let exposed=weather_exposed(v.p);
    if exposed>0. && v.params.z<.5 && style!=4u && style!=7u {
        let wc=wet_surface(v.p,n,base,surface.params.x,exposed);
        base=wc.pigment;
        surface.params.x=wc.rough;
        if frost[0].point.w<0. {
            let sc=snow_settle(v.p,n,pixel,exposed,base,surface.params.x);
            base=sc.pigment;
            surface.params.x=sc.rough;
            sheen+=sc.shine;
        }
    }
    let black=1.-soot(v.p,n);
    base*=black;
    sheen*=black;
    let lit=vec4f(radiance(surface,n,base,false,false)+sheen,surface.tint.a);
    return floor_pack(v,glaze(v,lit,pixel));
}

// Specialized prepassed marble floor / veined stone shader (style 1 only).
@fragment fn coreFloorPixel(v:Varying)->@location(0) vec4f{
    let n_in=normalize(v.n);
    let dp=dpdx(v.p);let dq=dpdy(v.p);
    let pixel=max(length(dp),length(dq));
    var base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    let outside=all(v.p.xz>f.open_air.xy) && all(v.p.xz<f.open_air.zw);
    if f.scene.z!=1. && abs(v.p.y)<.016 && n_in.y>.99 {
        return floor_pack(v,glaze(v,marble_floor(v,base,dp.xz,dq.xz,outside),pixel));
    }
    var n=n_in;
    var surface=v;
    if f.scene.x==1. && v.p.y>.005 && v.p.y<.05 && v.p.x>1.54 && v.p.x<2.24 {
        let slab=floor(v.p.z/.49);
        let st=grain(vec2f(slab,19.3));
        let s0=textureSampleGrad(surfaces,tiles,v.p.xz*1.45+vec2f(st,st*2.1),0,dp.xz*1.45,dq.xz*1.45);
        let s1=textureSampleGrad(surfaces,tiles,v.p.xz*4.2,1,dp.xz*4.2,dq.xz*4.2);
        let seam=1.-smoothstep(.008,.034,abs(fract(v.p.z/.49+.5)-.5)*.49);
        let rail_soot=smoothstep(1.94,2.16,v.p.x)*(.55+.45*s1.b);
        let damp=smoothstep(.44,.72,s1.g*.6+s0.b*.4);
        base=base*mix(vec3f(.82,.85,.90),vec3f(1.06,1.02,.96),st)*(.62+.58*s0.b)*(.86+.28*s1.a);
        base*=mix(vec3f(1.),vec3f(.46,.49,.54),damp*.65)*(1.-.38*rail_soot)*(1.-.58*seam);
        n=perturb(n,dp,dq,dp.xz*2.6,dq.xz*2.6,textureSampleGrad(reliefs,tiles,v.p.xz*2.6,0,dp.xz*2.6,dq.xz*2.6).rgb,.26);
        surface.params.x=clamp(mix(.78,.34,damp)+.16*rail_soot,.26,.90);
    } else {
        let plane=on_face(v.p,n_in);
        let uv=plane*.475;
        let du=dpdx(uv);let dv=dpdy(uv);
        base=veined(base,textureSampleGrad(surfaces,tiles,uv,0,du,dv));
        n=perturb(n_in,dp,dq,du,dv,textureSampleGrad(reliefs,tiles,uv*2.1,1,du*2.1,dv*2.1).rgb,.09);
    }
    var sheen=vec3f(0.);
    let exposed=weather_exposed(v.p);
    if exposed>0. && v.params.z<.5 {
        let wc=wet_surface(v.p,n,base,surface.params.x,exposed);
        base=wc.pigment;
        surface.params.x=wc.rough;
        if frost[0].point.w<0. {
            let sc=snow_settle(v.p,n,pixel,exposed,base,surface.params.x);
            base=sc.pigment;
            surface.params.x=sc.rough;
            sheen+=sc.shine;
        }
    }
    let black=1.-soot(v.p,n);
    base*=black;
    sheen*=black;
    let lit=vec4f(radiance(surface,n,base,false,false)+sheen,surface.tint.a);
    return floor_pack(v,glaze(v,lit,pixel));
}

// Specialized prepassed Axminster runner & rug shader (styles 102, 107, 108 only).
// Inlines id==2 weave/handled paths and omits scenery_finish (identity for 2/7/8)
// so wgsl_prune drops surface_tint, handled, candle_wax, scenery_finish and refraction.
@fragment fn coreCarpetPixel(v:Varying)->@location(0) vec4f{
    let style=u32(round(v.params.w));
    let id=style-100u;
    var n=normalize(v.n);
    let dp=dpdx(v.p);let dq=dpdy(v.p);
    let pixel=max(length(dp),length(dq));
    var base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    var surface=v;
    var sheen=vec3f(0.);
    var cavity_shade=1.;
    if (id==7u || id==8u) && n.y>.6 {
        let wool=axminster_carpet(v,base,n,id==8u,coarse(pixel));
        base=wool.pigment;
        n=wool.n;
        surface.params.x=wool.rough;
        surface.params.y=wool.metal;
        sheen+=wool.sheen;
        cavity_shade=wool.shade;
    }else if id==2u {
        let xz=v.local.xz+vec2f(v.local.y*.34,v.local.y*.79);
        let gn=grain(floor(xz*811.));
        let wv=sin((xz.x+xz.y)*999.)*sin((xz.x-xz.y)*1040.);
        base*=.9+.14*gn+.034*wv+.07*fibres(xz*44.);
        if v.p.y<.032 && (abs(v.params.x-.71)<.015 || abs(v.params.x-.82)<.015) {
            let edge_trim=carpet_selvedge(v,base,n,coarse(pixel));
            base=edge_trim.pigment;
            n=edge_trim.n;
            surface.params.x=edge_trim.rough;
            surface.params.y=edge_trim.metal;
            sheen+=edge_trim.sheen;
            cavity_shade=edge_trim.shade;
        }else{
            let px=coarse(pixel);
            let fade=1.-smoothstep(.002,.008,px);
            if fade>0. {
                let q=v.local;
                let at=vec2f(q.x+.61*q.z,q.y+.43*q.z);
                let wear=slow(at*1.9,px*1.9);
                let view=normalize(f.eye_time.xyz-v.p);
                let nap=smoothstep(.34,.66,wear.g)*2.-1.;
                let edge=1.-saturate(dot(view,n));
                base*=1.+fade*nap*(.09+.24*edge)+.22*edge*edge;
                surface.params.x=clamp(surface.params.x+.10*nap*fade,.2,1.);
            }
        }
    }
    if surface.satin>.5 {sheen*=mix(.34,1.,saturate(surface.satin-1.));}
    let exposed=weather_exposed(v.p);
    if exposed>0. && v.params.z<.5 {
        let wc=wet_surface(v.p,n,base,surface.params.x,exposed);
        base=wc.pigment;
        surface.params.x=wc.rough;
        if frost[0].point.w<0. {
            let sc=snow_settle(v.p,n,pixel,exposed,base,surface.params.x);
            base=sc.pigment;
            surface.params.x=sc.rough;
            sheen+=sc.shine;
        }
    }
    let black=1.-soot(v.p,n);
    base*=black;
    sheen*=black;
    let lit=vec4f(radiance(surface,n,base,false,false)*cavity_shade+sheen,surface.tint.a);
    return floor_pack(v,glaze(v,lit,pixel));
}

// Specialized floor contact shadow decal shader (style 6 only; no radiance).
@fragment fn shadowDecalPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    if clipped(v.p) {discard;}
    let d=2.*v.uv-1.;
    return glaze(v,vec4f(0.006,0.003,0.012,v.tint.a*(1.-smoothstep(.033,.97,dot(d,d)))*(1.-.7*f.mood.z)),pixel);
}

// Specialized window & clerestory pane shader (style 0 alpha only).
@fragment fn paneAlphaPixel(v:Varying)->@location(0) vec4f{
    let dp=dpdx(v.p);let dq=dpdy(v.p);
    let pixel=max(length(dp),length(dq));
    if clipped(v.p) {discard;}
    let n=normalize(v.n);
    var base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    var surface=v;
    var sheen=vec3f(0.);
    let exposed=weather_exposed(v.p);
    let glass_pane=v.tint.a<.72 && v.params.x<.30 && v.params.y>.15;
    if exposed>0. && !glass_pane && v.params.z<.5 {
        let wc=wet_surface(v.p,n,base,surface.params.x,exposed);
        base=wc.pigment;
        surface.params.x=wc.rough;
        if frost[0].point.w<0. {
            let sc=snow_settle(v.p,n,pixel,exposed,base,surface.params.x);
            base=sc.pigment;
            surface.params.x=sc.rough;
            sheen+=sc.shine;
        }
    }
    var lit=vec4f(radiance(surface,n,base,false,false)+sheen,surface.tint.a);
    if glass_pane {
        let view_w=normalize(f.eye_time.xyz-v.p);
        lit=window_rain_glass(v,n,view_w,base,lit,pixel);
    }
    return glaze(v,lit,pixel);
}

// Specialized cut-crystal chandelier & sconce shader (style 122 only; no radiance).
@fragment fn crystalAlphaPixel(v:Varying)->@location(0) vec4f{
    let dp=dpdx(v.p);let dq=dpdy(v.p);
    let pixel=max(length(dp),length(dq));
    if clipped(v.p) {discard;}
    let base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    return glaze(v,fitting_crystal(v,normalize(v.n),base,dp,dq),pixel);
}

// Specialized volumetric flame shader (style 31 alpha only).
@fragment fn flameAlphaPixel(v:Varying)->@location(0) vec4f{
    if clipped(v.p) {discard;}
    let eye=f.eye_time.xyz-v.p;
    let n=normalize(v.n);
    if dot(n,eye)<=0. {discard;}
    let dist=length(eye);
    let dims=v.params.xyx;
    let local_scale=vec3f(1.6,1.7,1.6);
    let towards=eye*local_scale/dims;
    let front=(v.local+vec3f(0.,.5,0.))*local_scale;
    let count=select(4,select(5,7,ultra_tier() && dist<7.5),f.scene.z<.5 && dist<15.);
    let room_lamp=energy(volume_uv(v.p+vec3f(0.,dims.y*.5,0.))).rgb*f.weather.x;
    let fire=march_flame_ex(front,towards,v.p,-eye/max(.0001,dist),dist,f.eye_time.w,v.params.z,v.clip.xy,f.jitter.w,room_lamp,f.weather.x,count);
    return vec4f(fire.rgb*v.tint.rgb,fire.a);
}

// Specialized carpet scorch shader (style 32 alpha only).
@fragment fn scorchAlphaPixel(v:Varying)->@location(0) vec4f{
    let dp=dpdx(v.p);let dq=dpdy(v.p);
    if clipped(v.p) {discard;}
    return scorchPixel(v,dp,dq);
}

// Specialized volumetric fire smoke, ceiling blanket, heat shimmer, and steam shader (style 185, mode < -0.5).
@fragment fn fireSmokePixel(v:Varying)->@location(0) vec4f{
    if clipped(v.p) {discard;}
    return fireSmoke(v);
}

// Specialized surface singe and garment fire shader (styles 49, 190..=193 alpha only).
@fragment fn surfaceFirePixel(v:Varying)->@location(0) vec4f{
    let chart_u=dpdx(v.uv);let chart_v=dpdy(v.uv);
    if clipped(v.p) {discard;}
    let style=u32(round(v.params.w));
    if style==49u {return garmentFire(v);}
    return singePixel(v,style,max(length(chart_u),length(chart_v)));
}

// World metres in the plane a surface faces.
fn on_face(p:vec3f,n:vec3f)->vec2f {
    return select(select(p.zy,p.xy,abs(n.z)>abs(n.x)),p.xz,abs(n.y)>.65);
}

// Constant arguments specialize each entry point. A finish that
// covered_finish() or CORE_ONLY excludes is dead code there, as are its registers.
fn roomRadiance(v:Varying,covered:bool,clip:bool,has_floor:bool,carpet:bool)->vec4f {
    let style=u32(round(v.params.w));
    var n=normalize(v.n);
    let plane=on_face(v.p,n);
    let uv=plane*.475;
    let dp=dpdx(v.p);let dq=dpdy(v.p);let du=dpdx(uv);let dv=dpdy(uv);
    let chart_u=dpdx(v.uv);let chart_v=dpdy(v.uv);
    let dlx=dpdx(v.local);let dly=dpdy(v.local);
    let dpx=dpdxCoarse(v.p);let dpy=dpdyCoarse(v.p);
    let dnx=dpdxCoarse(v.n);let dny=dpdyCoarse(v.n);
    let metric=mat2x2f(dpdx(v.intrinsic.xz),dpdy(v.intrinsic.xz));
    if clip && (clipped(v.p) || (!CORE_ONLY && style==36u && f.scene.z==3.)) {discard;}
    var base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    if !CORE_ONLY {
        if !covered && style>=190u && style<=193u {return singePixel(v,style,max(length(chart_u),length(chart_v)));}
        if !covered && style>=185u && style<=189u {return plumePixel(v,style,dp,dq);}
        if !covered && style==158u {return car_shadow_pixel(v);}
        let screen_uv=v.clip.xy/f.screen.xy;
        if !covered && style==49u {return garmentFire(v);}
        // Ordinary walls, floors and furniture skip both chains of rare
        // finishes with one comparison each. Keep new IDs inside these ranges.
        if style>=34u && (style<100u || style>=300u) {
            if style>=300u {
                return waterloop_pixel(v,style-300u,base,max(length(dp),length(dq)));
            }
            if style>=76u && style<=79u {
                let pixel=max(length(dp),length(dq));
                if style==76u {return vec4f(stairWeave(v,base,pixel),1.);}
                if style==77u {return vec4f(stairGallery(v,base,pixel),1.);}
                if style==78u {return vec4f(stairGlass(v,base,pixel),1.);}
                return vec4f(stairCasework(v,base,pixel),1.);
            }
            if style==72u {
                let ac=dp*chart_v.y-dq*chart_u.y;
                let across=ac*inverseSqrt(max(1e-12,dot(ac,ac)))*sign(chart_u.x*chart_v.y-chart_u.y*chart_v.x);
                return vec4f(ribbon_enamel(v,base,max(length(dp),length(dq)),across),1.);
            }
            if style==73u {return vec4f(ribbon_alloy(v,base,n),1.);}
            if style==74u || style==75u {
                let axis=dp*chart_v.x-dq*chart_u.x;
                return vec4f(lantern_glass(v,base,n,cross(dp,dq),axis,style==75u),1.);
            }
            if style>=89u && style<=92u {
                return vec4f(palais(v,base,n,max(length(dp),length(dq)),style),1.);
            }
            if style>=62u && style<=65u {
                return vec4f(strataTextiles(v,base,max(length(dp),length(dq)),style),1.);
            }
            if style==86u {return vec4f(looking_glass(v,n,base,max(length(dp),length(dq))),1.);}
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
                    return vec4f(radiance(panel,n,mix(base*(.46+oak_color),patina,bead),false,false),1.);
                }
                let surface=marquetry(vec2f(v.p.x-v.params.x,v.p.y),v.params.z,oak_color,
                  clamp(.46*max(length(dp),length(dq)),.00048,.024));
                panel.params=vec4f(surface.roughness,surface.metal,surface.glint*f.weather.x,0.);
                n=normalize(n+vec3f(surface.normal_xy,0.));
                return vec4f(radiance(panel,n,surface.base*mix(base,vec3f(1.),saturate(surface.metal+.19)),false,false),1.);
            }
        }
        if !covered && ((style>=35u && style<=37u) || style==39u || style==60u || (style>=83u && style<=85u) || style==95u) {
            return horizonColour(v,style,n,base,max(length(dp),length(dq)),metric);
        }
        if !covered && style==31u {
            let eye=f.eye_time.xyz-v.p;
            if dot(n,eye)<=0.{discard;}
            let dist=length(eye);
            let dims=v.params.xyx;
            let local_scale=vec3f(1.6,1.7,1.6);
            let towards=eye*local_scale/dims;
            let front=(v.local+vec3f(0.,.5,0.))*local_scale;
            let count=select(4,select(5,7,ultra_tier() && dist<7.5),f.scene.z<.5 && dist<15.);
            let room_lamp=energy(volume_uv(v.p+vec3f(0.,dims.y*.5,0.))).rgb*f.weather.x;
            let fire=march_flame_ex(front,towards,v.p,-eye/max(.0001,dist),dist,f.eye_time.w,v.params.z,v.clip.xy,f.jitter.w,room_lamp,f.weather.x,count);
            return vec4f(fire.rgb*v.tint.rgb,fire.a);
        }
        if !covered && style==176u {
            let q=2.*v.uv-1.;
            let t=v.params.x;
            let u=q*3.4+vec2f(v.params.y*31.,-t*11.);
            let warp=fibres(u)*.57+fibres(u*2.69)*.29+fibres(u*7.7)*.14;
            if v.params.z>2.5 {
                // An emissive gas discharge has a blue-white throat and a
                // translucent expanding shell, tinted by the emitted charge.
                let side=v.params.z>3.5;
                let axis=select(length(q),abs(q.y)*1.51+abs(q.x+.44)*.87,side);
                let r=axis+.24*(warp-.47);
                let core=1.-smoothstep(.04,.48,r);
                let ring=exp(-abs(r-.52-4.*t)*19.);
                let edge=1.-smoothstep(.73,.99,axis);
                return vec4f(v.tint.rgb*(1.2+2.2*ring+4.4*core)+vec3f(1.8*core*core),
                  edge*(.13+core*.71+ring*.6)*v.tint.a);
            }
            if v.params.z>1.5 {
                let along=v.uv.x;
                let taper=smoothstep(.0,.36,along)*(1.-smoothstep(.29,1.,along));
                let cut=abs(q.y+.29*(warp-.5)*along);
                let r=cut/(.14+.74*taper)+along*.57;
                let hot=1.-smoothstep(.01,.97,r+(warp-.5)*.9);
                let a=(1.-smoothstep(.15,.92,r+(warp-.54)*.7))*(1.-smoothstep(.72,1.,along));
                return vec4f(mix(vec3f(2.74,.24,.018),vec3f(11.,7.,3.8),hot)*v.tint.rgb,a*v.tint.a);
            }
            let a=atan2(q.y,q.x+.00001);
            let edge=fibres(u*1.71+q*2.+v.params.y);
            let lobe=pow(saturate(.5+.5*cos(a*5.+warp*4.7+edge*3.1+v.params.y*12.)),5.);
            let r=length(q);
            let heat=1.-smoothstep(.04,.56,r+.31*(warp-.5)+.11*(edge-.5)-lobe*.11);
            let hot=heat*heat;
            let centre=1.-smoothstep(.0,.24,r);
            let veil=exp(-r*r*5.6);
            let alpha=(1.-smoothstep(.69,.98,r))*saturate(heat*1.6+.41*veil);
            let glow=mix(vec3f(1.84,.139,.019),vec3f(6.7,2.62,.31),hot);
            let colour=mix(glow,vec3f(12.,9.7,5.6),centre+hot*(1.-centre)*.38);
            return vec4f(colour*v.tint.rgb,alpha*v.tint.a);
        }
        if !covered && style==177u {
            let q=2.*v.uv-1.;
            let seed=v.params.y;
            let t=v.params.x;
            let u=q*1.83+vec2f(seed*173.,t*1.8);
            let flow=vec2f(fibres(u),fibres(u+22.3))-.5;
            let drift=u+flow*1.9;
            let curl=fibres(drift*1.91)+.46*fibres(drift*5.1)+.21*fibres(drift*12.2);
            let edge=length(q+flow*.33);
            let density=smoothstep(.32,1.18,curl)*(1.-smoothstep(.11,.94,edge));
            let rim=.28+.71*smoothstep(.51,1.28,curl);
            return vec4f(v.tint.rgb*rim,density*v.tint.a);
        }
        if !covered && style==178u {
            let q=2.*v.uv-1.;
            let crossfall=1.-smoothstep(.02,.93,abs(q.y));
            let alpha=crossfall*(1.-smoothstep(.21,1.,abs(q.x)));
            return vec4f(v.tint.rgb*(.54+crossfall*.74),alpha*v.tint.a);
        }
        if !covered && style==32u {
            return scorchPixel(v,dp,dq);
        }
    }
    if style>=123u && style<=125u {
        if style==123u && f.scene.z<.5 && abs(dot(f.silver,vec4f(v.p,1.)))<.008 {
            let screen_uv=v.clip.xy/f.screen.xy;
            let image=textureSampleLevel(silver,clamp_linear,screen_uv,0.).rgb;
            let reflection=image*vec3f(.90,.96,.98);
            let edge=smoothstep(.76,.94,length((v.local.xy-vec2f(0.,1.19))*vec2f(2.,.93)));
            return vec4f(reflection*(1.-edge*.25)+vec3f(.006,.012,.016)*f.weather.x,1.);
        }
        if style==124u || style==125u {
            let developed=style==124u;
            var cell=select(vec2f(step(0.,v.local.x), step(1.22,v.local.y)),vec2f(0.,2.),developed);
            var uv_print=mix(vec2f(.006),vec2f(.994),vec2f(v.uv.x,1.-v.uv.y));
            var tone=vec3f(1.,.84,.64);
            var exposure=1.4;
            if !developed && abs(v.local.x)>1.2 {
                // Overhead archive drying lines: vary portrait frame, crop zoom,
                // flip and darkroom selenium/silver chemistry per hanging sheet.
                let pid=floor(v.p.x*1.15+v.p.z*2.15+37.);
                let h0=grain(vec2f(pid,floor(v.p.y*2.)+11.));
                let h1=grain(vec2f(pid+19.,7.3));
                let h2=grain(vec2f(pid+53.,23.1));
                let idx=u32(floor(h0*97.));
                cell=vec2f(f32(idx%2u),f32((idx/2u)%3u));
                let mirror=select(uv_print.x,1.-uv_print.x,(idx&1u)!=0u);
                let zoom=mix(.74,.96,h1);
                let pan=(vec2f(h1,h2)-.5)*(1.-zoom)*.7;
                uv_print=clamp((vec2f(mirror,uv_print.y)-.5)*zoom+.5+pan,vec2f(.01),vec2f(.99));
                tone=mix(vec3f(.82,.86,.90),vec3f(1.06,.82,.56),h2);
                exposure=mix(1.05,1.52,h1);
            }
            let at=(cell+uv_print)/vec2f(2.,3.);
            let density=textureSampleLevel(album,clamp_linear,at*vec2f(960./1024.,960./2048.),0.).r;
            let scratches=grain(floor(at*vec2f(960.,960.)));
            let paper=tone*(.025+exposure*density)*(.93+.14*scratches);
            let oblique=pow(saturate(1.-abs(dot(n,normalize(v.p-f.eye_time.xyz)))),4.);
            if developed {
                let latent=vec3f(.028,.061,.086)*(.76-.73*sqrt(density));
                let red=vec3f(1.16,.275,.12);
                return vec4f(mix(latent,red*(paper+.008),f.scene.y)+oblique*.064*f.weather.x,1.);
            }
            return vec4f(paper*(.038+f.weather.x*.87)+.044*oblique,1.);
        }
    }
    if !CORE_ONLY && style>=57u && style<=59u {
        return station_sign(v,style,n);
    }
    if style>=40u && style<60u {
        // Engraved brass room plates (high metal) and printed paper place cards (low metal).
        let row=vec2f(textureDimensions(signs));
        let at=vec2f(v.uv.x,(f32(style-40u)+1.-v.uv.y)*128./row.y);
        let o=vec2f(1.5)/row;
        let cut=textureSampleLevel(signs,tiles,at,0.).r;
        let lean=vec2f(textureSampleLevel(signs,tiles,at+vec2f(o.x,0.),0.).r-textureSampleLevel(signs,tiles,at-vec2f(o.x,0.),0.).r,
            textureSampleLevel(signs,tiles,at-vec2f(0.,o.y),0.).r-textureSampleLevel(signs,tiles,at+vec2f(0.,o.y),0.).r);
        let brushed=textureSampleGrad(surfaces,tiles,v.uv*vec2f(.31,9.),0,chart_u*vec2f(.31,9.),chart_v*vec2f(.31,9.)).r;
        let brass=v.params.y>.5;
        n=perturb(n,dp,dq,chart_u*vec2f(6.,1.),chart_v*vec2f(6.,1.),vec3f(.5-.5*lean,1.),select(.18,.8,brass));
        var plate=v;
        plate.params=vec4f(
            select(mix(.52,.62,cut),mix(.38+.18*brushed,.65,cut),brass),
            select(0.,mix(.76,0.,cut),brass),
            v.params.z,
            0.,
        );
        let field=select(base*(.92+.08*brushed),base*(.72+.36*brushed),brass);
        return vec4f(radiance(plate,n,mix(field,vec3f(.011,.009,.008),cut),false,false),1.);
    }
    if style==6u {
        // A painted shadow, for where rays do not find the real one.
        let d=2.*v.uv-1.;
        return vec4f(0.006,0.003,0.012,v.tint.a*(1.-smoothstep(.033,.97,dot(d,d)))*(1.-.7*f.mood.z));
    }
    let outside=all(v.p.xz>f.open_air.xy) && all(v.p.xz<f.open_air.zw);
    if has_floor && style==1u && abs(v.p.y)<.016 && n.y>.99 {
        return marble_floor(v,base,dp.xz,dq.xz,outside);
    }
    if style>=13u && style<=19u {
        if style==13u && v.p.y>4.9 && v.p.y<6.95 && v.uv.x>0. && v.uv.x<.013 && v.uv.y>0. && v.uv.y<.013 {
            return vec4f(fitting_cable(v,n,dp,dq),v.tint.a);
        }
        let coat=interior(v,style,base,n,dp,dq,dlx,dly,plane,on_face(dp,n),on_face(dq,n),coarse(max(length(dp),length(dq))));
        var surface=v;
        surface.params=vec4f(coat.rough,coat.metal,v.params.z,0.);
        return vec4f(radiance(surface,coat.n,coat.pigment*(1.-soot(v.p,coat.n)),false,false),v.tint.a);
    }
    if style==4u && abs(v.params.y-.1)<.02 {
        return vec4f(fitting_bulb(v,n,base,dp,dq),v.tint.a);
    }
    if style==1u {
        if f.scene.x==1. && v.p.y>.005 && v.p.y<.05 && v.p.x>1.54 && v.p.x<2.24 {
            // Chiseled weathered granite platform coping slabs: per-slab tone,
            // rain-darkened mortar joints, rail-edge soot and granular bump.
            let slab=floor(v.p.z/.49);
            let st=grain(vec2f(slab,19.3));
            let s0=textureSampleGrad(surfaces,tiles,v.p.xz*1.45+vec2f(st,st*2.1),0,dp.xz*1.45,dq.xz*1.45);
            let s1=textureSampleGrad(surfaces,tiles,v.p.xz*4.2,1,dp.xz*4.2,dq.xz*4.2);
            let seam=1.-smoothstep(.008,.034,abs(fract(v.p.z/.49+.5)-.5)*.49);
            let rail_soot=smoothstep(1.94,2.16,v.p.x)*(.55+.45*s1.b);
            let damp=smoothstep(.44,.72,s1.g*.6+s0.b*.4);
            base=base*mix(vec3f(.82,.85,.90),vec3f(1.06,1.02,.96),st)*(.62+.58*s0.b)*(.86+.28*s1.a);
            base*=mix(vec3f(1.),vec3f(.46,.49,.54),damp*.65)*(1.-.38*rail_soot)*(1.-.58*seam);
            n=perturb(n,dp,dq,dp.xz*2.6,dq.xz*2.6,textureSampleGrad(reliefs,tiles,v.p.xz*2.6,0,dp.xz*2.6,dq.xz*2.6).rgb,.26);
            var coping_v=v;
            coping_v.params.x=clamp(mix(.78,.34,damp)+.16*rail_soot,.26,.90);
            return roomFinish(coping_v,n,base,style,outside,dp,dq,chart_u,chart_v,dlx,dly,dpx,dpy,dnx,dny,max(length(dp),length(dq)),false,covered,carpet);
        }
        base=veined(base,textureSampleGrad(surfaces,tiles,uv,0,du,dv));
        n=perturb(n,dp,dq,du,dv,textureSampleGrad(reliefs,tiles,uv*2.1,1,du*2.1,dv*2.1).rgb,.09);
    }else if style==2u {
        // Lime plaster, floated by hand.
        let trowel=textureSampleGrad(surfaces,tiles,uv,1,du,dv);
        base*=.74+.30*trowel.g+.26*trowel.b;
        n=perturb(n,dp,dq,du,dv,textureSampleGrad(reliefs,tiles,uv,0,du,dv).rgb,.09);
    }else if style==5u {
        base*=.53+1.2*textureSampleGrad(oak,tiles,uv,du,dv).rgb;
        n=perturb(n,dp,dq,du,dv,textureSampleGrad(oak_n,tiles,uv,du,dv).rgb,.3);
    }
    return roomFinish(v,n,base,style,outside,dp,dq,chart_u,chart_v,dlx,dly,dpx,dpy,dnx,dny,max(length(dp),length(dq)),false,covered,carpet);
}

// Translucent glass, opal, brass, fibre and prism finishes (126..130).
// Keep the window and frost paths. Only blown glass can have a worked coat.
@fragment fn opticalPixel(v:Varying)->@location(0) vec4f {
    let style=u32(round(v.params.w));
    let dp=dpdx(v.p);let dq=dpdy(v.p);
    let chart_u=dpdx(v.uv);let chart_v=dpdy(v.uv);
    let dlx=dpdx(v.local);let dly=dpdy(v.local);
    let dpx=dpdxCoarse(v.p);let dpy=dpdyCoarse(v.p);
    let dnx=dpdxCoarse(v.n);let dny=dpdyCoarse(v.n);
    let pixel=max(length(dp),length(dq));
    if clipped(v.p) {discard;}
    let outside=all(v.p.xz>f.open_air.xy) && all(v.p.xz<f.open_air.zw);
    let base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    return glaze(v,roomFinish(v,normalize(v.n),base,style,outside,dp,dq,chart_u,chart_v,dlx,dly,dpx,dpy,dnx,dny,pixel,true,false,false),pixel);
}
fn roomFinish(v:Varying,normal:vec3f,pigment:vec3f,style:u32,outside:bool,dp:vec3f,dq:vec3f,chart_u:vec2f,chart_v:vec2f,dlx:vec3f,dly:vec3f,dpx:vec3f,dpy:vec3f,dnx:vec3f,dny:vec3f,pixel:f32,optical:bool,covered:bool,carpet:bool)->vec4f {
    var n=normal;
    var base=pigment;
    var surface=v;
    var sheen=vec3f(0.);
    var cavity_shade=1.;
    var worked=false;
    var clarity=0.;
    var window=vec4f(0.);
    if style==122u {
        return fitting_crystal(v,n,base,dp,dq);
    }
    if style==3u && !optical {
        let drape=velvet_drapery(v,base,n,coarse(pixel));
        base=drape.pigment;
        n=drape.n;
        surface.params.x=drape.rough;
        surface.params.y=drape.metal;
        sheen+=drape.sheen;
        cavity_shade=drape.shade;
    }
    if style>=100u {
        let id=style-100u;
        if !CORE_ONLY && !optical && clear_finish(id) {return clear_surface(id,v,n,outside,dp,dq,chart_u,chart_v,dlx,dly,length(dnx)+length(dny));}
        if !CORE_ONLY && !optical && water_finish(id) {return water_surface(id,v,n,base,outside,dp,dq,dlx,dly,pixel);}
        // Keep the grain, wear and room reflections of a crafted piece
        // when it enters the hand. The glass lens uses its own optics.
        // Stock furnishings keep all normal material effects. The CPU excludes
        // every crafted_finish match from the core pipeline before drawing.
        worked=!CORE_ONLY && (!optical || id==26u) &&
            (v.satin>=0. || (v.satin==HELD && id!=26u)) && crafted_finish(id,v.params.xy);
        if worked {
            let view=normalize(f.eye_time.xyz-v.p);
            let distance_to_eye=length(f.eye_time.xyz-v.p);
            let air=exp(-.019*f.air.y*max(distance_to_eye-3.2,0.));
            let fill=mix(vec3f(1.),f.sky_tint.rgb,.23+.36*f.air.x);
            let room=air*fill*(.06+.88*f.weather.x+.31*f.air.x);
            if !covered && id==26u {
                clarity=pane_clarity(base,dpx,dpy,dnx,dny);
                if clarity>0. {
                    surface.params.w=100.;
                    window=window_glass(surface,n,view,base,room);
                    if clarity>=1. {
                        let pane=window_rain_glass(v,n,view,base,window,pixel);
                        return vec4f(pane.rgb/max(pane.a,.0001),pane.a);
                    }
                }
            }
            let beam=2.*distance_to_eye/max(1.,f.screen.y*f.screen.z);
            let coat=worked_surface(select(id,26u,optical),v.local,v.uv,v.p,n,view,base,v.params.xy,beam,f.eye_time.w,dp,dq,dlx,dly);
            base=coat.pigment;
            n=coat.normal;
            // The new clear coat supplies its own internal reflection. Keep
            // the glass ID below for transmission and back-face opacity.
            surface.params=vec4f(coat.finish,v.params.z,select(v.params.w,100.,id==26u));
            sheen=coat.reflection*room;
            if !optical && coat.soft>0. {
                // Matte bodies have little reflection to describe their form.
                // Shape them with the baked lamps already around them, wrapped
                // over the pile and closed off beside a solid.
                let near=volume_uv(v.p+.22*n);
                let lamp=energy(near);
                let beam=textureSampleLevel(direct,tiles,near,0.);
                let to_lamp=normalize(beam.xyz*2.-1.+vec3f(-.59,.36,.29));
                let turn=saturate(.42+.58*dot(n,to_lamp));
                sheen+=coat.pigment*lamp.rgb*(coat.soft*f.weather.x*air*turn*turn*(1.-.68*lamp.w));
            }
        }else if !optical && garden_finish(id) {
            let living=garden_surface(id,v,n,base,outside,dp,dq);
            base=living.pigment;
            n=living.normal;
            surface.params.x=living.rough;
            surface.params.y=living.metal;
            surface.params.z=living.emit;
            sheen=living.through;
            surface.tint.a*=living.cover;
            // Wax hands its own light on into every crevice.
            if id==4u && v.satin>.5 {surface.satin=2.;}
        }else if !optical {
            if !CORE_ONLY && is_car_glass(style,v.params) {
                return car_glass_pixel(v,n,base,chart_u,chart_v);
            }
            if !CORE_ONLY && id==45u {
                let art=painting_surface(v,n,pixel);
                base=art.pigment; n=art.n; surface.params.x=art.rough; sheen+=art.sheen;
            }
            else if id!=7u && id!=8u {base=surface_tint(id,v.local,v.uv,base);}
            if !CORE_ONLY && is_car_tyre(style,v.params) {
                let rubber=car_tyre_coat(v,base,n,dp,dq,chart_u,chart_v,pixel);
                base=rubber.pigment;
                n=rubber.n;
                surface.params.x=rubber.rough;
            }else if carpet && (id==7u || id==8u) && n.y>.6 {
                let wool=axminster_carpet(v,base,n,id==8u,coarse(pixel));
                base=wool.pigment;
                n=wool.n;
                surface.params.x=wool.rough;
                surface.params.y=wool.metal;
                sheen+=wool.sheen;
                cavity_shade=wool.shade;
            }else if carpet && id==2u && v.p.y<.032 && (abs(v.params.x-.71)<.015 || abs(v.params.x-.82)<.015) {
                let edge_trim=carpet_selvedge(v,base,n,coarse(pixel));
                base=edge_trim.pigment;
                n=edge_trim.n;
                surface.params.x=edge_trim.rough;
                surface.params.y=edge_trim.metal;
                sheen+=edge_trim.sheen;
                cavity_shade=edge_trim.shade;
            }else if id==40u || id==41u || id==42u || id==44u {
                let worn=coach_wear(v,id,base,n,dp,dq,dlx,dly,pixel);
                base=worn.pigment;
                n=worn.n;
                surface.params.x=worn.rough;
                surface.params.y=worn.metal;
                if id==42u {
                    // Frost and warm-breath condensation gathered along the cold pane edges.
                    surface.tint.a=clamp(surface.tint.a+worn.rough*.58,.18,.88);
                }
            }else if id==1u || id==2u || id==6u || id==21u || (id==11u && v.params.x<.3 && v.params.y<.01) {
                let used=handled(v,id,base,n,dp,dq,dlx,dly,dpx,dpy,dnx,dny,chart_u,chart_v,coarse(pixel));
                base=used.pigment;
                n=used.n;
                surface.params.x=used.rough;
                surface.params.y=used.metal;
            }
        }
        if surface.satin>.5 {sheen*=mix(.34,1.,saturate(surface.satin-1.));}
        if !optical && !worked {
            if id==0u && v.params.z>.5 {
                if v.params.y>.06 && v.params.z<2.4 {
                    if v.p.y>3.7 {return vec4f(fitting_flame_bulb(v,n,base),surface.tint.a);}
                    let curv_o=max(length(dnx)/max(1e-6,length(dpx)),length(dny)/max(1e-6,length(dpy)));
                    if abs(n.y)<.85 && curv_o>4. {
                        return vec4f(fitting_milk_glass(v,n,base,clamp((v.uv.y-.4)*5.,0.,1.),v.uv.x,false),surface.tint.a);
                    }
                } else if v.params.z>2.5 && v.params.y<.06 {
                    return vec4f(fitting_candle_core(v,n,base),surface.tint.a);
                }
            } else if id==0u && v.params.z==0. && v.p.y>3.7 && abs(v.params.x-.47)<.03 && abs(v.params.y-.05)<.02 {
                return vec4f(fitting_candle_sleeve(v,n,base),surface.tint.a);
            } else if id==3u && v.params.z>.05 {
                return vec4f(fitting_lampshade(v,n,base),surface.tint.a);
            } else if id==6u && v.p.y>3.2 && v.params.y>.60 && base.r>base.b*1.35 {
                return vec4f(fitting_brass(v,n,base,dp,dq),surface.tint.a);
            }
        }
    }
    let exposed=weather_exposed(v.p);
    let glass_pane=!covered && (style==0u || style==105u) && v.tint.a<.72 && v.params.x<.30 && v.params.y>.15;
    if exposed>0. && !glass_pane && v.params.z<.5 && (style<115u || style>119u) && style!=4u && style!=6u && style!=7u {
        let wc=wet_surface(v.p,n,base,surface.params.x,exposed);
        base=wc.pigment;
        surface.params.x=wc.rough;
        if frost[0].point.w<0. {
            let sc=snow_settle(v.p,n,pixel,exposed,base,surface.params.x);
            base=sc.pigment;
            surface.params.x=sc.rough;
            sheen+=sc.shine;
        }
    }
    if !optical {
        let black=1.-soot(v.p,n);
        base*=black;
        sheen*=black;
    }
    var lit=vec4f(radiance(surface,n,base,false,worked)*cavity_shade+sheen,surface.tint.a);
    let view_w=normalize(f.eye_time.xyz-v.p);
    if !covered && glass_pane {lit=window_rain_glass(v,n,view_w,base,lit,pixel);}
    if style>=100u {
        let solid=scenery_finish(style-100u,v.local,v.uv,n,view_w,phase_time(style),lit);
        if covered || clarity<=0. {return solid;}
        let pane=window_rain_glass(v,n,view_w,base,window,pixel);
        let blend=mix(vec4f(solid.rgb*solid.a,solid.a),pane,clarity);
        return vec4f(blend.rgb/max(blend.a,.0001),blend.a);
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
    return vec4f(beyond(dir),select(1.,0.,f.scene.z==1.));
}
struct Spark { @builtin(position) clip:vec4f,@location(0) uv:vec2f,@location(1) color:vec3f,@location(2) glow:f32 }
@vertex fn sprites(@builtin(vertex_index) id:u32,@location(0) pos:vec4f,@location(1) tint:vec4f)->Spark{
    // A square, then a triangle that holds the same disc for half the work.
    let corners=array<vec2f,9>(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),vec2f(-1,1),vec2f(1,-1),vec2f(1,1),
        vec2f(-1.7320508,-1.),vec2f(1.7320508,-1.),vec2f(0.,2.));
    var p=vec4f(pos.xyz,1.);
    if pos.w==.5 && tint.w<0. {
        var clip=steady(f.vp*p);
        if dot(f.clip,p)<.003 {clip=vec4f(0,0,-1,1);}
        if tint.w<= -8. {return waterloop_spark(clip,corners[id],tint);}
        return ribbon_spark(clip,p.xyz,corners[id],tint);
    }
    if tint.w<0. && floor(pos.w)!=2. {
        let a=f.eye_time.w*.24+p.x*3.7+p.y;
        p+=vec4f(sin(a),cos(a*1.4),0,0)*.085;
    }
    if pos.w!=.5 && pos.w!=.625 {p=vec4f(bendPoint(p.xyz),1.);}
    var clip=steady(f.vp*p);
    if dot(f.clip,p)<.003 {clip=vec4f(0,0,-1,1);}
    let diameter=abs(tint.w);
    let px=diameter*f.screen.z*f.screen.y*.5/max(clip.w,.04);

    // Rain and meteors project their velocity independently in each
    // view, including a reflection or a camera tilted into the sky.
    if pos.w>=2. {
        let kind=floor(pos.w);
        let uv=corners[id];
        let w=max(.04,clip.w);
        if kind>=6.5 {
            return weather_sprite_vertex(kind,pos,tint,uv,clip,px,w);
        }
        let is_rain=kind<2.5;
        let span=select(clamp(px,1.52,128.),clamp(1.6*px,2.5,9.),is_rain);
        let fade=smoothstep(.32,1.,clip.w)*min(1.,px/select(1.52,1.02,is_rain));
        var energy=tint.rgb*fade;
        var out_glow=kind;
        if kind<3.5 {
            // Signed 7-bit velocity components. Rain has a short
            // exposure. A meteor leaves a longer trail of hot gas.
            let bits=u32(fract(pos.w)*2097152.);
            let velocity=vec3f(vec3u(bits>>14u,(bits>>7u)&127u,bits&127u))-63.;
            let axis=velocity*vec3f(1.,sqrt(max(0.,f.weather.z)),1.)*select(.0145,.23,kind>2.5);
            let d=f.vp*vec4f(bendDirection(axis,pos.xyz),0.);
            let projected=(d.xy-clip.xy*(d.w/w))*(.5*f.screen.xy/w);
            let n=length(projected);
            let along=select(vec2f(0.,-1.),projected/max(n,.0001),n>.0001);
            let across=vec2f(along.y,-along.x);
            let trail=min(n,select(165.,420.,kind>2.5));
            let delta=across*(uv.x*span)+along*(uv.y*max(trail,span)-trail);
            clip+=vec4f(delta*clip.w/f.screen.xy,0.,0.);
            if is_rain {
                // A drop close to the lens is a broad smear, not a bright needle.
                let seen=fade*rain_front(pos.xyz)*.62/(1.+.5*px*px);
                // Drops beside a street lantern come with its light on them.
                var lit=vec4f(tint.rgb*(1.-f.air.x),1.);
                if tint.w>0. {lit=weather_sprite_light(pos.xyz,tint.rgb,true,true);}
                energy=lit.rgb*seen;
                out_glow=2.+lit.a*.98;
            }
        } else if kind<5.5 {
            // Real rotating planes, so the fold turns edge-on and back.
            let bits=u32(fract(pos.w)*1048576.);
            let a=vec2f(vec2u(bits&1023u,bits>>10u))*(6.2831853/1024.);
            let side=vec3f(cos(a.y),0.,sin(a.y));
            let axis=vec3f(-side.z*cos(a.x),sin(a.x),side.x*cos(a.x));
            let delta=(.66*uv.x*side+uv.y*axis)*(span*w/(f.screen.y*f.screen.z));
            clip+=f.vp*vec4f(bendDirection(delta,pos.xyz),0.);
            energy*=.69+.41*abs(cos(a.x));
        } else {
            clip+=vec4f(uv*span*clip.w/f.screen.xy,0.,0.);
        }
        return Spark(clip,uv,energy,out_glow);
    }
    if pos.w==.625 {
        // Fine suspended dust retains energy without turning into opaque
        // discs when the eye passes through a shaft of light.
        let span=clamp(px,1.53,2.08);
        let shift=corners[id]*span*clip.w/f.screen.xy;
        let glint=.5+.5*cos(p.x*79.+p.y*55.+p.z*91.+f.eye_time.w*.78);
        let light=(.79+2.11*glint*glint)*f.weather.x;
        let energy=tint.rgb*smoothstep(.4,1.4,clip.w)*min(1.,px*px)*light;
        return Spark(clip+vec4f(shift,0.,0.),corners[id],energy,.62);
    }
    let offset=corners[id]*clamp(px,1.,540.)*clip.w/f.screen.xy;
    var c=tint.rgb*smoothstep(.18,.85,clip.w)*min(1.,px*px);
    if pos.w==1.25 || pos.w< -1.5 {
        c*=max(f.mood.x,2.2*scaffold(p.xyz,f.rewrite,f.eye_time.xyz,f.flux));
    }
    if pos.w< -1.5 {
        let glint=sin(pos.w*8.15+.93*f.eye_time.w+p.z*.514+p.x*.324);
        let pulse=pow(saturate(glint),9.);
        c*=.57+1.38*pulse+f.scene.w;
        if f.scene.x>1.5 {c=mix(c,vec3f(1.13,.086,.019)*dot(c,vec3f(.79)),f.scene.y*.86);}
    }
    return Spark(clip+vec4f(offset,0.,0.),corners[id],c,select(step(.19,diameter),pos.w,pos.w== -1.));
}
@fragment fn sparkPixel(v:Spark)->@location(0) vec4f{
    if v.glow>=7. || (v.glow>=2. && v.glow<3.) {return weather_sprite_pixel(v);}
    if v.glow>1.5 {
        let x=v.uv.x;
        let y=v.uv.y;
        var light:f32;
        if v.glow<3.5 {
            let rim=1.-smoothstep(.015,1.,x*x);
            let u=.5+.5*y;
            let rain=(.08+.53*u*u)*smoothstep(-1.,-.53,y)*(1.-smoothstep(.82,1.,y));
            light=rim*select(rain,u*u*u,v.glow>2.5);
        } else if v.glow<4.5 {
            // A creased petal narrows at the stem and parts at the tip.
            let rib=1.-smoothstep(.01,.24,abs(x-.09*y));
            let q=vec2f(x*(1.-.32*y),y+.16*rib);
            light=(1.-smoothstep(.7,1.,dot(q,q)))*(.73+.25*x+.19*rib);
        } else if v.glow<5.5 {
            let torn=max(max(abs(x+.31*y),abs(y-.2*x)),abs(x-y)*.75);
            let bite=step(0.,x)*.24*(1.-smoothstep(.01,.35,abs(y+.12)));
            light=(1.-smoothstep(.63,.96,torn+bite))*(.72+.28*step(.23,x+.4*y));
        } else {
            let r=dot(v.uv,v.uv);
            light=exp(-31.*r)+.1*exp(-4.*r);
        }
        return vec4f(v.color*light,1.);
    }
    if v.glow== -2. {return waterloop_glint(v);}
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
// The rim and the points it releases share one wave on the fitted garment.
fn fibrePhase(p:vec3f)->f32 {
    return p.y*64.+p.x*9.+2.7*f.flux.z+6.283*f.flux.w;
}
// Subtle room-lit dust & warm silk filaments during dream disturbance (no rainbow).
// Uses only VERTEX_FRAGMENT uniforms so coatGrain never samples fragment-only volumes.
fn fibreSpectrum(p:vec3f,phase:f32,drift:f32)->vec3f {
    let power=.08+.92*f.weather.x;
    var room=vec3f(.24,.18,.13)*power;
    for(var i=0u;i<4u;i++) {
        let lp=f.practicals[i];
        if lp.center.w<=0. {break;}
        let d=lp.center.xyz-p;
        let d2=dot(d,d);
        if d2<lp.center.w*lp.center.w {
            room+=lp.power.rgb*(.06/(.35+d2));
        }
    }
    let warm=mix(vec3f(.82,.72,.58),vec3f(1.,.84,.60),.5+.5*sin(phase*.25+drift));
    return room*warm*.75;
}

// A sequin is a tiny mirror sewn on at its own angle. It flashes when it
// throws a lamp at the eye, so glints run over a gown as it turns.
fn sequin(at:vec3f,n:vec3f,eye:vec3f,seed:vec2f,actor:u32,corner:vec2f)->Spark {
    let none=Spark(vec4f(0.,0.,-1.,1.),vec2f(0.),vec3f(0.),0.);
    if seed.y<1.2 || dot(n,eye)<.05 {return none;}
    let r=fract(seed.x*vec3f(113.7,291.3,857.1));
    // One gown in three has a few.
    let share=select(select(0.,.16,actor%3u==1u),.62,seed.y>1.7);
    if fract(seed.x*1741.9)>share {return none;}
    let facet=normalize(n+(r-.5)*.95);
    let out=reflect(-eye,facet);
    let lamps=max(pow(saturate(dot(out,normalize(vec3f(-.30,1.,.22)))),90.),
        .7*pow(saturate(dot(out,normalize(vec3f(.62,.30,-.72)))),120.));
    let p=vec4f(at+n*.002,1.);
    let clip=steady(f.vp*p);
    if lamps<.02 || dot(f.clip,p)<.003 || clip.w<.23 {return none;}
    // Two millimetres across. Below a pixel it dims instead of shrinking.
    let size=f.screen.z*f.screen.y*.5/clip.w*.0022;
    let drawn=max(size,1.1);
    let dim=size/drawn;
    let warm=mix(vec3f(1.,.86,.68),vec3f(.86,.93,1.),r.x);
    let power=.05+.95*f.weather.x;
    return Spark(clip+vec4f(corner*drawn*1.7*clip.w/f.screen.xy,0.,0.),corner,
        warm*(lamps*power*3.4*max(dim*dim,.10*(1.-smoothstep(4.,9.,clip.w)))),0.);
}
// Facets on cloth catch narrow bands of the same spectrum as the vaulted roof.
// A point stays on its triangle as the rig moves. A small fraction separate
// from the contour into the air when attention or dream tension increases.
@vertex fn coatGrain(@builtin(vertex_index) vertex:u32,@builtin(instance_index) actor:u32,
   @location(0) pos:vec3f, @location(1) normal:vec3f, @location(2) seed:vec2f,
   @location(3) weight:vec4f, @location(4) ids:vec4u)->Spark{
    let j=ids+vec4u(actor*46u);
    let m=skin[j.x]*weight.x+skin[j.y]*weight.y+skin[j.z]*weight.z+skin[j.w]*weight.w;
    let n=normalize((m*vec4f(normal,0.)).xyz);
    let surface=(m*vec4f(pos,1.)).xyz;
    let eye=normalize(f.eye_time.xyz-surface);
    let t=wearerTime(actor);
    let near=upheaval(surface,f.rewrite,f.scene.w);
    let unreal=max(f.mood.x,f.flux.x*near);
    let s=seed.x;
    let contour=1.-smoothstep(.03,.56,abs(dot(n,eye)));
    let memory=.27*max(f.focus.w,f.scene.w);
    let subject=select(.26,.96,actor==0u || (actor==2u && f.scene.x>0.5));
    let couple=select(0.,f.focus.z,actor<=1u);
    // Preserve the prismatic crest as the world changes. A calm dress
    // still needs dark folds and a readable face between the sequins.
    let restraint=mix(select(.53,.41,actor==0u),1.,saturate(f.flux.x*2.+couple));
    let amp=(subject+memory*.71+couple*.42)*restraint;
    let phase=surface.y*10.4+f32(actor)*1.64;
    let r=fract(81.13*s);
    let corners=array<vec2f,3>(vec2f(-1.7320508,-1.),vec2f(1.7320508,-1.),vec2f(0.,2.));
    let uv=corners[vertex%3u];
    // Use only ordinary facets for the flowing strands. Keep the glints and
    // split highlights, and the entire unmodified coat below the shoulders.
    if f.flux.x>0. && pos.y>1.20 && r<.24*min(1.,f.flux.x*8.) && fract(39.78*s)<=.87 {
        // diffraction::cloud tags skin, hair and clothing with .46, .84 and 1.
        let hair=seed.y>.5 && seed.y<.9;
        let axis=vec3f(eye.z,0.,-eye.x);
        let right=axis*inverseSqrt(max(.00001,dot(axis,axis)));
        let side=dot(right,(m*vec4f(pos.x,0.,pos.z-.025,0.)).xyz);
        let rim=1.-smoothstep(.19,.84,abs(dot(n,eye)));
        let mask=smoothstep(1.20,1.40,pos.y)*smoothstep(.016,select(.133,.082,hair),abs(side));
        let spread=mask*select(rim*rim*.55,select(.47*rim,.21+.79*rim,hair),seed.y>.5);
        if spread>.015 {
            // Neighbouring fibres follow one curl. Compress their paths at
            // the crests and release the ends as each rewrite takes hold.
            let flow=f.flux.z;
            let age=fract(s*233.9+flow*(.49+.24*r));
            let phase=fibrePhase(pos);
            let bend=pos.y*17.+pos.z*3.+flow*1.93+f32(actor)*2.4+6.283*f.flux.w;
            let drift=mix(.28,1.,smoothstep(-.054,.046,side*sign(f.flux.w-.5)));
            let reach=(.24+.22*smoothstep(0.,.25,f.flux.y))*sqrt(f.flux.x)*drift;
            let run=reach*age*age*(.34+.66*mask)*select(.45,1.,hair);
            let angle=bend+run*21.;
            let curl=.017*(sin(angle)-sin(bend))+run*.045;
            let crest=.014*sin(phase)*smoothstep(.0,.047,run);
            let away=right*sign(side);
            let p=vec4f(surface+eye*.005+n*(.003+.011*rim)+away*run+vec3f(0.,curl+crest,0.),1.);
            let clip=steady(f.vp*p);
            let fade=smoothstep(0.,.055,age)*(1.-smoothstep(.61,1.,age))*(1.-smoothstep(5.,11.,clip.w));
            if dot(f.clip,p)<.003 || clip.w<.23 || fade<.005 {
                return Spark(vec4f(0.,0.,-1.,1.),vec2f(0.),vec3f(0.),0.);
            }
            let scale=f.screen.z*f.screen.y*.5/max(.45,clip.w);
            let fine=clamp(scale*.0061,2.45,6.9);
            let whole=min(1.,scale*.0061/2.45);
            let pulse=.5+.5*sin(s*103.+flow*(5.7+3.*r));
            let flash=pulse*pulse*pulse*pulse;
            let fibre=r<.34 && (seed.y>.5 || pos.y<1.42);
            let hue=fibreSpectrum(pos,phase,run*21.+r*.63+select(0.,uv.x*.86,fibre));
            let energy=(hue+vec3f(.12*flash)*f.weather.x)*(spread*fade*f.flux.x*near*(.75+1.8*flash)*whole*whole);
            if fibre {
                // Slope and curvature of the sine above. The integral part of
                // glow is a stable strand ID, its fractional offset the bend.
                let tangent=away+vec3f(0.,.045+.357*cos(angle),0.);
                let dir=f.vp*vec4f(tangent,0.);
                let d=(dir.xy-clip.xy*(dir.w/clip.w))*f.screen.xy;
                let along=d*inverseSqrt(max(.0001,dot(d,d)));
                let span=clamp(scale*(.046+.076*age)*(.67+2.11*r)*sqrt(f.flux.x*drift),3.,136.);
                let width=fine*(1.79+1.27*fract(s*173.));
                let arc=clamp(-1.874*sin(angle)*sign(along.x)*span*span/(scale*width),-.49,.49);
                let delta=along*uv.x*span+vec2f(-along.y,along.x)*uv.y*width;
                return Spark(clip+vec4f(delta*clip.w/f.screen.xy,0.,0.),uv,energy,4.+floor(79.*s)+arc);
            }
            return Spark(clip+vec4f(uv*fine*.72*clip.w/f.screen.xy,0.,0.),uv,energy*1.44,0.);
        }
    }
    let bend=dream_bend();
    if fract(s*577.3)>max(bend*.22,f.mood.x) {return sequin(surface,n,eye,seed,actor,uv);}
    let wave=sin(phase-t*1.64+1.7*n.y);
    let band=pow(saturate(.5+.5*wave),3.);
    let flare=pow(saturate(sin(s*91.+t*(1.75+r*2.3))),6.);
    let eyes=select(1.,smoothstep(.03,.068,abs(pos.y-1.554)),seed.y<.5 && actor==0u);
    let strength=eyes*(contour*(.24+.78*band)+.083*band)*(.21+1.67*flare)*amp*min(seed.y,1.)*unreal
        *select(1.,.12,seed.y>.8 && seed.y<.9); // barely in hair, or it looks strung with lamps
    let lift=(.002+r*r*r*(.013+memory*.032))*contour;
    let p=vec4f(surface+eye*.004+n*lift,1.);
    var clip=steady(f.vp*p);
    if dot(f.clip,p)<.003 || strength<.011 || clip.w<.23 {
        return Spark(vec4f(0.,0.,-1.,1.),vec2f(0.),vec3f(0.),0.);
    }
    // Keep the angular size of a sequin through portal views, thumbnails
    // and Retina playback. Integrate subpixel glints over their footprint
    // instead of painting every distant outfit in full-energy stars.
    let pixelPitch=clamp(f.screen.y/840.,.34,2.5);
    let projected=min(f.screen.z*f.screen.y*.5/max(1.,clip.w)*.007,5.2*pixelPitch);
    let fine=max(1.55,projected);
    let coverage=projected/fine;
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
    let power=.06+.94*f.weather.x;
    let palette=vec3f(.5)+.5*cos(vec3f(phase*.79+.63*t+3.*r)+vec3f(0.,2.09,4.19));
    let prism=(.05+palette*palette*1.45)*power;
    var energy=prism*strength*2.24;
    if star {energy=(prism+vec3f(.65)*power)*strength*3.25*smoothstep(.50,.81,flare);}
    if split {energy=vec3f(strength*power*1.43);}
    if f.scene.x>1.5 {energy=mix(energy,vec3f(1.,.11,.03)*dot(energy,vec3f(.51)),f.scene.y*.85);}
    energy*=coverage*coverage*(1.-smoothstep(9.,13.,clip.w));
    return Spark(clip+vec4f(uv*size*clip.w/f.screen.xy,0.,0.),uv,energy,kind);
}
@fragment fn grainPixel(v:Spark)->@location(0) vec4f {
    let d=dot(v.uv,v.uv);
    if v.glow>2.5 {
        // Subpixel dust clings to a curved thread. Each interrupted strand
        // keeps the same grains from birth through release.
        let id=round(v.glow);
        let x=v.uv.x;
        let y=v.uv.y-(v.glow-id)*x*x;
        let phase=sin(12.*x+id);
        let t=17.*x+.4*phase;
        let scatter=fract((floor(t)+id)*.618034);
        let knot=vec2f(fract(t)-.5,y-.48*(scatter-.5));
        let dust=exp(-26.*dot(knot,knot));
        let thread=.081*exp(-6.*y*y)+(.31+.24*phase)*exp(-43.*y*y);
        let taper=max(0.,1.-x*x);
        return vec4f(v.color*taper*taper*(thread+3.3*dust*scatter*scatter),1.);
    }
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

// Weathered station flagstones with puddles pooled along the drainage channel
// and conservatory slate with damp splash pools around the water curtain & trees.
fn dream_paving(v:Varying,base:vec3f,dx:vec2f,dy:vec2f,rain:f32)->Paving {
    let p=v.p.xz;
    let aa=max(.5*max(max(abs(dx.x)+abs(dy.x),abs(dx.y)+abs(dy.y)),.0002),.0001);
    let broad=textureSampleGrad(surfaces,tiles,p*.095,1,dx*.095,dy*.095);
    let fine=textureSampleGrad(surfaces,tiles,p*.46,1,dx*.46,dy*.46);
    if f.scene.x==1. {
        // Railway platform: coursed Yorkstone flagstones and worn granite coping stones.
        let coping=smoothstep(1.54,1.62,p.x);
        let cell=select(vec2f(.86,.64),vec2f(.72,.49),coping>.5);
        let row=floor(p.y/cell.y);
        let stagger=select(.5*(row-2.*floor(row*.5))+.12*(grain(vec2f(row,3.1))-.5),0.,coping>.5);
        let g=vec2f(p.x/cell.x+stagger,p.y/cell.y);
        let id=floor(g);
        let q=(g-id-.5)*cell;
        let seed=vec2f(grain(id+.7),grain(id+41.3));
        let flip=step(vec2f(.5),seed)*2.-1.;
        let uv=q*flip*.56+seed;
        let s=textureSampleGrad(surfaces,tiles,uv,0,dx*flip*.56,dy*flip*.56);
        let cut=(textureSampleGrad(reliefs,tiles,uv,0,dx*flip*.56,dy*flip*.56).xy-.5)*flip;
        let h=.5*cell-abs(q);
        let chip=(.05+.05*seed.x)*step(.72,grain(id+sign(q)*.4));
        let chamfer=(h.x+h.y-chip+.02*(fine.g-.5))*.7071;
        let edge=min(min(h.x,h.y),chamfer)-.008*(s.a-.5);
        let joint=within(edge-.0055,max(aa,.0007));
        let bevel=(1.-smoothstep(.0055,.024,edge))*(1.-smoothstep(.008,.032,aa));
        let out=select(vec2f(0.,1.),vec2f(1.,0.),h.x<h.y)*sign(q);
        var stone_c=mix(base*vec3f(1.52,1.58,1.66),vec3f(.24,.22,.19),coping);
        let var_tint=mix(vec3f(.86,.90,.96),vec3f(1.16,1.06,.92),seed.x);
        stone_c*=var_tint*(.78+.44*seed.y)*(.68+.50*s.b)*(.86+.30*s.a);
        // Soot and shoe-tread darkening near the track edge and along the boarding path.
        let soot=smoothstep(1.92,2.30,p.x)*(.45+.55*fine.b);
        stone_c*=1.-.30*soot-.20*smoothstep(.52,.78,broad.b*.6+fine.g*.4);
        stone_c=mix(stone_c,vec3f(.032,.030,.028),.86*joint);
        // Puddles pool specifically along the drainage gutter (x~1.44), the canopy
        // drip line (x~-4.65), and occasional low depressions; damp night flags between
        // puddles stay slick enough to stretch every lamp and the vault sky.
        let drain_d=abs(p.x-1.42);
        let drip_d=abs(p.x+4.68);
        let gutter=exp(-drain_d*drain_d*1.85)+.72*exp(-drip_d*drip_d*1.35);
        let micro_h=.20*(s.b-.5)+.12*(s.a-.5)-.09*joint;
        let basin=.58*broad.g+.26*fine.g+.16*s.b+micro_h-.36*gutter-.14*rain+.18*coping;
        let damp=saturate(.24+.76*(1.-smoothstep(.36,.60,basin+.06*(fine.b-.5))));
        let film=saturate(1.-smoothstep(.295,.326,basin));
        stone_c*=mix(vec3f(1.),vec3f(.62,.65,.71),damp);
        let rough=mix(mix(.52+.14*s.a-.08*coping,.22+.09*s.a,damp),.038,film);
        let tilt=(cut*.55+out*bevel*.44+(seed-.5)*.022)*(1.-.92*film)*(1.-.5*joint);
        return Paving(stone_c,tilt,rough,0.,film,joint*(1.-film));
    }
    // Archive glasshouse: aged dark conservatory slate with damp splash zones around
    // the water curtain, tree planters, and dripping print drying lines.
    const cell=.74;
    let g=p/cell;
    let id=floor(g);
    let q=(g-id-.5)*cell;
    let seed=vec2f(grain(id+1.3),grain(id+63.7));
    let flip=step(vec2f(.5),seed)*2.-1.;
    let uv=q*flip*.52+seed;
    let s=textureSampleGrad(surfaces,tiles,uv,0,dx*flip*.52,dy*flip*.52);
    let cut=(textureSampleGrad(reliefs,tiles,uv,0,dx*flip*.52,dy*flip*.52).xy-.5)*flip;
    let h=.5*cell-abs(q);
    let edge=min(h.x,h.y)-.006*(s.a-.5);
    let joint=within(edge-.0045,max(aa,.0006));
    let bevel=(1.-smoothstep(.0045,.018,edge))*(1.-smoothstep(.008,.028,aa));
    let out=select(vec2f(0.,1.),vec2f(1.,0.),h.x<h.y)*sign(q);
    var c=base*vec3f(1.82,1.94,2.04)*mix(vec3f(.84,.94,1.02),vec3f(1.14,1.04,.90),seed.x)*(.76+.44*seed.y)*(.70+.48*s.b);
    c=mix(c,c*1.38+.018,.24*s.r);
    // Subtle conservatory moss along outer perimeter joints and near the water curtain.
    let near_glass=smoothstep(3.3,4.8,abs(p.x))+smoothstep(6.2,8.1,abs(p.y));
    let moss=saturate(near_glass*(.45+.55*fine.b)*smoothstep(.38,.68,broad.g));
    c=mix(c,mix(vec3f(.032,.034,.032),vec3f(.048,.082,.034),moss),.84*joint);
    // Concentrated wet puddles around the waterfall, tree planters, and drip lines,
    // with humid conservatory dampness stretching lamps & moonlit sky across the slate.
    let wf=exp(-dot(p-vec2f(-.85,-7.15),p-vec2f(-.85,-7.15))*.24);
    let t1=exp(-dot(p-vec2f(-3.79,-4.55),p-vec2f(-3.79,-4.55))*.65);
    let t2=exp(-dot(p-vec2f(3.86,-2.75),p-vec2f(3.86,-2.75))*.65);
    let t3=exp(-dot(p-vec2f(3.81,6.79),p-vec2f(3.81,6.79))*.65);
    let t4=exp(-dot(p-vec2f(-3.76,6.69),p-vec2f(-3.76,6.69))*.65);
    let ld=p.x-4.42;
    let line_drip=exp(-ld*ld*3.5)*(1.-smoothstep(1.5,3.3,abs(p.y-.55)));
    let wet_zone=saturate(wf+.52*(t1+t2+t3+t4)+.42*line_drip);
    let micro_h=.22*(s.b-.5)+.14*(s.a-.5)-.10*joint;
    let basin=.60*broad.g+.24*fine.g+.16*s.b+micro_h-.52*wet_zone-.08*rain;
    let damp=saturate(.28+.72*(1.-smoothstep(.32,.58,basin+.06*(fine.b-.5))));
    let film=saturate(1.-smoothstep(.248,.282,basin));
    // Conservatory slate keeps warm/cool stone readability while damp zones stretch reflections.
    c*=mix(vec3f(1.),vec3f(.64,.68,.74),damp);
    let rough=mix(mix(.46+.14*s.a+.06*broad.b,.19+.09*s.a,damp),.038,film);
    let tilt=(cut*.46+out*bevel*.36+(seed-.5)*.018)*(1.-.90*film)*(1.-.5*joint);
    return Paving(c,tilt,rough,0.,film,joint*(1.-film));
}

// Weathered rolling stock: riveted painted steel panels, grime streaks below
// the roof vents, worn door handles and steps, and frosted/misty coach windows.
fn coach_wear(v:Varying,id:u32,pigment:vec3f,face:vec3f,dp:vec3f,dq:vec3f,dlx:vec3f,dly:vec3f,pixel:f32)->Coat {
    var c=Coat(pigment,face,v.params.x,v.params.y);
    let q=v.local;
    let fade=1.-smoothstep(.003,.022,pixel);
    let at=vec2f(q.z,q.y);
    let du=dlx.zy; let dv=dly.zy;
    let grime_tex=textureSampleGrad(surfaces,tiles,at*vec2f(.55,1.25),1,du*vec2f(.55,1.25),dv*vec2f(.55,1.25));
    let micro=textureSampleGrad(reliefs,tiles,at*2.8,1,du*2.8,dv*2.8).rgb;
    if id==40u {
        // Painted steel coach shell & curved roof: soldered sheet seams, rivets,
        // roof coal-soot patina, rain-streaked vent grime and boarding wear.
        let on_flank=abs(q.x)>1.35 && q.z<6.3 && q.z>-7.9;
        let on_roof=q.y>3.26;
        let aa=max(pixel*.5,.0008);
        let bay_z=fract((q.z+5.847)/1.442+.5)-.5;
        let v_seam=select(0.,1.-smoothstep(.002,.007+aa,abs(bay_z)*1.442),on_flank || on_roof);
        // Horizontal rivet lines along cantrail (3.24), belt rail (1.88) and lower skirt (1.04).
        let h_dist=min(min(abs(q.y-3.235),abs(q.y-1.955)),abs(q.y-1.055));
        let riv_cell=vec2f(fract(q.z*13.5)-.5,h_dist*13.5);
        let rivet=select(0.,(1.-smoothstep(.16,.34,length(riv_cell)))*fade,on_flank && h_dist<.05);
        let bay_id=floor((q.z+5.847)/1.442);
        let sheet_tone=.95+.10*grain(vec2f(bay_id,step(1.9,q.y)+step(3.26,q.y)));
        c.pigment*=sheet_tone*(1.-.42*v_seam)+.08*rivet;
        // Coal soot, oxidized lead-grey paint & rainwater streaks across the curved steel roof.
        if on_roof {
            let roof_uv=vec2f(q.z*.65,q.x*.85);
            let r_du=vec2f(dlx.z*.65,dlx.x*.85);
            let r_dv=vec2f(dly.z*.65,dly.x*.85);
            let soot_tex=textureSampleGrad(surfaces,tiles,roof_uv,1,r_du,r_dv);
            let soot_n=textureSampleGrad(reliefs,tiles,roof_uv*3.2,1,r_du*3.2,r_dv*3.2).rgb;
            let crown_soot=smoothstep(.4,1.35,1.45-abs(q.x))*(.45+.55*soot_tex.g);
            let rain_wash=smoothstep(.35,.78,soot_tex.b);
            c.pigment=mix(c.pigment*(.78+.38*soot_tex.a),vec3f(.055,.058,.066),crown_soot*.62);
            c.pigment=mix(c.pigment,c.pigment*1.28,rain_wash*.22);
            c.rough=clamp(mix(.34,.74,crown_soot*.65+.35*soot_tex.g)-.12*rain_wash,.22,.82);
            c.metal=clamp(c.metal*(1.-.45*crown_soot),.18,.78);
            c.n=normalize(perturb(face,dp,dq,r_du*3.2,r_dv*3.2,soot_n,.14*fade));
            return c;
        }
        // Vertical rain & soot grime streaks dripping directly below the 4 roof vents.
        let vz0=(q.z+5.94)*1.35; let v0=exp(-vz0*vz0);
        let vz1=(q.z+2.104)*1.35; let v1=exp(-vz1*vz1);
        let vz2=(q.z-1.18)*1.35; let v2=exp(-vz2*vz2);
        let vz3=(q.z-4.31)*1.35; let v3=exp(-vz3*vz3);
        let under_vent=saturate(v0+v1+v2+v3)*smoothstep(1.15,3.45,q.y)*(1.-smoothstep(3.48,3.62,q.y));
        let streak_n=textureSampleGrad(surfaces,tiles,vec2f(q.z*4.8,q.y*.42),1,du*vec2f(4.8,.42),dv*vec2f(4.8,.42));
        let drip=under_vent*smoothstep(.34,.74,streak_n.g*.65+grime_tex.b*.35);
        // Grime streaks beneath the lower window sill corners too.
        let sill_drop=smoothstep(1.25,1.98,q.y)*(1.-smoothstep(1.99,2.08,q.y))
            *smoothstep(.26,.48,abs(bay_z))*smoothstep(.42,.74,streak_n.a);
        // Brake-dust and road-soot spray along the lower skirt.
        let skirt=(1.-smoothstep(.58,1.22,q.y))*(.45+.55*grime_tex.b);
        // Rubbed bare steel & chipped lacquer around both boarding doors, handles & steps.
        let door_d=min(abs(q.z-5.59),abs(q.z+7.22));
        let hd=(door_d-.36)*4.8; let hy=(q.y-1.92)*4.2;
        let handle_wear=exp(-hd*hd-hy*hy);
        let step_wear=(1.-smoothstep(.18,.65,door_d))*(1.-smoothstep(.76,1.42,q.y));
        let scuff=saturate(handle_wear*1.3+step_wear*.85)*smoothstep(.36,.68,grime_tex.g+.25*grime_tex.b);
        let grime=saturate(drip*1.12+sill_drop*.68+skirt*.72);
        c.pigment=mix(c.pigment,c.pigment*vec3f(.28,.26,.22),grime);
        c.pigment=mix(c.pigment,vec3f(.42,.40,.36),scuff*.68);
        c.rough=clamp(c.rough*(.82+.48*grime_tex.g)+.38*grime+.20*scuff-.07*rivet,.14,.88);
        c.metal=mix(c.metal,.72,scuff*.68)*(1.-.55*grime);
        let oil_can=vec3f(0.,sin(q.y*6.5+bay_id)*.012,cos(q.z*4.4)*.014)*select(0.,1.,on_flank);
        let riv_bump=vec3f(0.,riv_cell.y*.16,riv_cell.x*.16)*rivet;
        c.n=normalize(perturb(face,dp,dq,du,dv,micro,.09*fade)+oil_can+riv_bump);
        return c;
    }
    if id==41u {
        // Coach metal: oil-darkened iron on underframe vs hand-polished brass at doors & steps.
        let door_d=min(abs(q.z-5.59),abs(q.z+7.22));
        let hand_zone=(1.-smoothstep(.15,.68,door_d))*smoothstep(.92,1.65,q.y)*(1.-smoothstep(2.35,2.75,q.y));
        let underframe=1.-smoothstep(.55,1.05,q.y);
        let tarnish=saturate(.52*underframe+.34*smoothstep(.45,.75,grime_tex.g))*(1.-.80*hand_zone);
        c.pigment*=mix(vec3f(1.08,1.04,.96),vec3f(.44,.38,.34),tarnish);
        c.rough=clamp(c.rough*(.85+.40*grime_tex.a)+.26*tarnish-.09*hand_zone,.12,.88);
        c.metal=clamp(c.metal*(1.-.42*tarnish)+.10*hand_zone,.15,.96);
        c.n=perturb(face,dp,dq,du,dv,micro,.14*fade);
        return c;
    }
    if id==42u {
        // Coach glass: clear warm center over the reading lamps, with frost and
        // breath condensation crystallizing toward the cold pane perimeter and sill.
        let bay_u=abs(fract((q.z+5.847)/1.442+.5)-.5)*2.;
        let pane_v=(q.y-2.549)/.52;
        let sill=1.-smoothstep(-.92,-.18,pane_v);
        let rim_edge=smoothstep(.46,.98,max(bay_u,abs(pane_v)));
        let crystal=fibres(at*24.+vec2f(grime_tex.g*2.4,grime_tex.b*2.4));
        let fine_ice=fibres(at*82.+crystal*3.1);
        let frost_mask=saturate((rim_edge*.78+sill*.68)*(.45+.85*crystal)-.16);
        let breath=smoothstep(.26,.78,frost_mask+.24*(fine_ice-.5));
        c.pigment=mix(c.pigment,vec3f(.62,.74,.84)*(.82+.32*fine_ice),breath*.72);
        c.rough=clamp(mix(.12,.58,breath),.10,.72);
        c.n=perturb(face,dp,dq,du,dv,micro,.11*breath*fade);
        return c;
    }
    // id == 44u: brocade curtains & tufted velvet seats inside the saloon.
    let jacquard=fibres(at*18.)*.55+fibres(at*54.)*.45;
    let depth_ao=mix(.62,1.,smoothstep(.35,1.28,abs(q.x)));
    c.pigment*=(.80+.36*jacquard)*depth_ao;
    c.rough=clamp(c.rough+.14*(jacquard-.5),.34,.92);
    c.n=perturb(face,dp,dq,du,dv,micro,.14*fade);
    return c;
}

// Crisp 5x7 uppercase & digit bitmap font for vintage railway enamel signs and
// departure timetables (bit-packed into pure register ALU; zero local array spills).
fn sign_glyph(ch:u32,gx:i32,gy:i32)->f32 {
    if gx<0 || gx>=5 || gy<0 || gy>=7 {return 0.;}
    var g=vec2u(0u,0u);
    switch ch {
        case 65u: { g=vec2u(0xfc62eu,0x4631u); }
        case 66u: { g=vec2u(0xf463eu,0x7a31u); }
        case 67u: { g=vec2u(0x8422eu,0x3a30u); }
        case 68u: { g=vec2u(0x8c63eu,0x7a31u); }
        case 69u: { g=vec2u(0xf421fu,0x7e10u); }
        case 70u: { g=vec2u(0xf421fu,0x4210u); }
        case 71u: { g=vec2u(0xbc22eu,0x3a31u); }
        case 72u: { g=vec2u(0xfc631u,0x4631u); }
        case 73u: { g=vec2u(0x2108eu,0x3884u); }
        case 75u: { g=vec2u(0xc5251u,0x4654u); }
        case 76u: { g=vec2u(0x84210u,0x7e10u); }
        case 77u: { g=vec2u(0xad771u,0x4631u); }
        case 78u: { g=vec2u(0x9d731u,0x4631u); }
        case 79u: { g=vec2u(0x8c62eu,0x3a31u); }
        case 80u: { g=vec2u(0xf463eu,0x4210u); }
        case 82u: { g=vec2u(0xf463eu,0x4654u); }
        case 83u: { g=vec2u(0x7420fu,0x7821u); }
        case 84u: { g=vec2u(0x2109fu,0x1084u); }
        case 85u: { g=vec2u(0x8c631u,0x3a31u); }
        case 86u: { g=vec2u(0x8c631u,0x1151u); }
        case 87u: { g=vec2u(0xac631u,0x4775u); }
        case 88u: { g=vec2u(0x22a31u,0x462au); }
        case 48u: { g=vec2u(0xace2eu,0x3a39u); }
        case 49u: { g=vec2u(0x21184u,0x3884u); }
        case 50u: { g=vec2u(0x3062eu,0x7e08u); }
        case 51u: { g=vec2u(0x7043eu,0x7821u); }
        case 52u: { g=vec2u(0x928c2u,0x85fu); }
        case 53u: { g=vec2u(0xfa1fu,0x3a21u); }
        case 58u: { g=vec2u(0x1080u,0x84u); }
        default: { return 0.; }
    }
    let r=select((g.y>>u32((gy-4)*5))&31u,(g.x>>u32(gy*5))&31u,gy<4);
    return f32((r>>u32(4-gx))&1u);
}

fn sign_text_row(uv:vec2f,row:u32,style:u32,variant:u32)->f32 {
    let cols=select(13i,16i,style==58u);
    let cell=vec2f(uv.x*f32(cols),uv.y*7.);
    let idx=i32(floor(cell.x));
    let sub=fract(cell.x)*6.;
    let gx=i32(floor(sub));
    let gy=i32(floor(cell.y));
    if idx<0 || idx>=cols || gx>=5 {return 0.;}
    var pack=vec4u(0x20202020u);
    if style==57u {
        if variant==0u {
            // " PLATFORM 4  "
            pack=vec4u(0x414c5020u,0x524f4654u,0x2034204du,0x20202020u);
        } else if variant==1u {
            // " BAGGAGE DESK"
            pack=vec4u(0x47414220u,0x45474147u,0x53454420u,0x2020204bu);
        } else {
            // " WAITING ROOM"
            pack=vec4u(0x49415720u,0x474e4954u,0x4f4f5220u,0x2020204du);
        }
    } else if style==59u {
        if variant==0u {
            // "NIGHT EXPRESS"
            pack=vec4u(0x4847494eu,0x58452054u,0x53455250u,0x20202053u);
        } else {
            // " ALPINE LINE "
            pack=vec4u(0x504c4120u,0x20454e49u,0x454e494cu,0x20202020u);
        }
    } else {
        if row==0u {
            // "   DEPARTURES   "
            pack=vec4u(0x44202020u,0x52415045u,0x45525554u,0x20202053u);
        } else if row==1u {
            // "23:45 ALPINE  P4"
            pack=vec4u(0x343a3332u,0x4c412035u,0x454e4950u,0x34502020u);
        } else if row==2u {
            // "00:15 VALLON  P2"
            pack=vec4u(0x313a3030u,0x41562035u,0x4e4f4c4cu,0x32502020u);
        } else if row==3u {
            // "00:40 GLACIER P1"
            pack=vec4u(0x343a3030u,0x4c472030u,0x45494341u,0x31502052u);
        } else {
            // "NIGHT EXP   HELD"
            pack=vec4u(0x4847494eu,0x58452054u,0x20202050u,0x444c4548u);
        }
    }
    let u=u32(idx);
    var word=pack.w;
    switch u>>2u {
        case 0u: { word=pack.x; }
        case 1u: { word=pack.y; }
        case 2u: { word=pack.z; }
        default: { word=pack.w; }
    }
    let ch=(word>>((u&3u)*8u))&255u;
    return sign_glyph(ch,gx,gy);
}

fn station_sign(v:Varying,style:u32,n:vec3f)->vec4f {
    let uv=vec2f(v.uv.x,1.-v.uv.y);
    let variant=select(select(2u,1u,v.tint.r>.25),0u,v.tint.r>.75);
    let edge=min(min(uv.x,1.-uv.x),min(uv.y,1.-uv.y));
    let wear=fibres(uv*19.+vec2f(f32(style)*3.1+f32(variant)*7.3,1.7));
    let rust_chip=(1.-smoothstep(.006,.048,edge))*smoothstep(.52,.78,wear);
    let border=step(.045,edge)*(1.-step(.072,edge));
    let screw=step(length((abs(uv-.5)-vec2f(.44,.38))*vec2f(2.2,1.)),.028);
    let bevel=smoothstep(.0,.065,edge);
    var bg=vec3f(.010,.022,.050);
    var ink=vec3f(.94,.86,.68);
    var text=0.;
    if style==59u {
        bg=select(vec3f(.014,.056,.038),vec3f(.095,.014,.018),variant==0u);
        let box_uv=(uv-vec2f(.08,.22))/vec2f(.84,.56);
        if all(box_uv>=vec2f(0.)) && all(box_uv<=vec2f(1.)) {
            text=sign_text_row(box_uv,0u,style,variant);
        }
    } else if style==57u {
        let box_uv=(uv-vec2f(.07,.22))/vec2f(.86,.56);
        if all(box_uv>=vec2f(0.)) && all(box_uv<=vec2f(1.)) {
            text=sign_text_row(box_uv,0u,style,variant);
        }
    } else {
        // Departure timetable board: dark slate enamel, ruled header & 4 train rows.
        bg=vec3f(.015,.019,.028);
        let rule_h=step(abs(uv.y-.236),.006)+step(abs(uv.y-.414),.0035)+step(abs(uv.y-.593),.0035)+step(abs(uv.y-.771),.0035);
        let header_bg=1.-smoothstep(.225,.242,uv.y);
        bg=mix(bg,vec3f(.045,.018,.018),header_bg);
        let band=uv.y*5.6-.32;
        if band>=0. && band<5. {
            let r_idx=u32(floor(band));
            let ly=fract(band);
            if uv.x>.07 && uv.x<.93 && ly>.16 && ly<.84 {
                text=sign_text_row(vec2f((uv.x-.07)/.86,(ly-.16)/.68),r_idx,style,variant);
            }
            ink=mix(vec3f(.92,.83,.62),vec3f(.98,.52,.22),step(3.5,f32(r_idx))*step(.65,uv.x));
        }
        bg=mix(bg,vec3f(.42,.29,.12),saturate(rule_h)*.75);
    }
    var col=mix(bg,vec3f(.46,.30,.12),border);
    col=mix(col,ink,text);
    col=mix(col,vec3f(.08,.035,.018),saturate(rust_chip*.75+screw*.85));
    col*=(.72+.28*bevel)*(.86+.20*wear);
    var s=v;
    s.params=vec4f(mix(.24,.72,rust_chip),.08+.55*screw,0.,0.);
    return vec4f(radiance(s,n,col,false,false),1.);
}
