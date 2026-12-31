struct Material { tint:vec4f, params:vec4f, seams:array<vec4f,8> }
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
fn sunlit(p:vec3f,n:vec3f)->f32{
    let q=f.valley*vec4f(p+.064*n,1.);
    let uv=vec2f(.5)+q.xy*vec2f(.5,-.5);
    let depth=q.z-.00019;
    let dim=vec2f(textureDimensions(silhouettes));
    let border=max(max(abs(q.x),abs(q.y)),abs(2.*q.z-1.));
    if dim.x<768. {
        let single=textureSampleCompareLevel(silhouettes,compare,uv,depth);
        return mix(single,1.,smoothstep(.89,1.,border));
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
    let j=ids+vec4u(actor*42u);
    let m=skin[j.x]*weight.x+skin[j.y]*weight.y+skin[j.z]*weight.z+skin[j.w]*weight.w;
    let p=m*vec4f(caught_satin(actor,ids.x,pos,uv),1.);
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
    } else if dim.x<4000. {
        // Per-pixel IGN-rotated 4-tap Vogel disk matches the 8-tap penumbra
        // width without fixed-pattern banding while halving shadow fetches.
        let ang=6.2831853*fract(52.9829189*fract(dot(floor(frag_xy)+5.588238*f32(u32(f.jitter.w)&63u),vec2f(.06711056,.00583715))));
        let ca=cos(ang); let sa=sin(ang);
        let rot=mat2x2f(vec2f(ca,sa),vec2f(-sa,ca));
        let step=texel*.88;
        visible=.25*(key_tap(rot*vec2f(.760,0.),grade,slope,step,max_v)
            +key_tap(rot*vec2f(-.970,.889),grade,slope,step,max_v)
            +key_tap(rot*vec2f(.150,-1.696),grade,slope,step,max_v)
            +key_tap(rot*vec2f(1.224,1.596),grade,slope,step,max_v));
    } else {
        // Ultra 6144x4608 key shadow map: 8-tap IGN-rotated Vogel disk for
        // razor-sharp close contact shadows and silky noise-free penumbras.
        let ang=6.2831853*fract(52.9829189*fract(dot(floor(frag_xy)+5.588238*f32(u32(f.jitter.w)&63u),vec2f(.06711056,.00583715))));
        let ca=cos(ang); let sa=sin(ang);
        let rot=mat2x2f(vec2f(ca,sa),vec2f(-sa,ca));
        let step=texel*1.22;
        var sum=0.;
        for(var i=0;i<8;i++) {
            sum+=key_tap(rot*KEY_SPIRAL[i],grade,slope,step,max_v);
        }
        visible=sum*.125;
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
    let vertex=flexVertex(local,normal,motion);
    var p=(m*vec4f(vertex.p,1.)).xyz;
    if style==37u && finish.x>.5 && finish.y!=2. {
        let reach=local.y*local.y;
        p.x+=reach*.053*sin(f.eye_time.w*1.45+p.x*.37+p.z*.72);
        p.z+=reach*.046*sin(f.eye_time.w*1.13+p.z*1.87+p.y*.18);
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
    // Cofactors preserve the normal on banked spans and on non-uniformly
    // stretched local pieces. The sign accounts for mirrored meshes.
    let a=cross(c1.xyz,c2.xyz);
    let b=cross(c2.xyz,c0.xyz);
    let c=cross(c0.xyz,c1.xyz);
    var n=(a*vertex.n.x+b*vertex.n.y+c*vertex.n.z)*select(1.,-1.,dot(a,c0.xyz)<0.);
    p=landmarkMotion(p,motion,true);
    n=landmarkMotion(n,motion,false);
    if motion.w==SHUTTLE {p+=motion.xyz*shuttle();}
    var surface_uv=uv;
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
    var projected=f.vp*vec4f(p,1.);
    if motion.w==HELD {
        // Keep the grip clear of a wall at arm's length without moving
        // its lighting, nor placing the viewmodel in a remote reflection.
        projected.z*=.43;
        if f.scene.z>=.5 {projected=vec4f(0.,0.,2.,1.);}
    }
    let piece=fract(sin(dot(c3.xyz,vec3f(12.9898,78.233,37.719)))*43758.547);
    let seal=select(select(0.,-tint.a,designed),piece,fitted);
    return Varying(projected,p,normalize(n),surface_uv,paint,finish,local,select(seal,HELD,motion.w==HELD),intrinsic);
}

@vertex fn person(@builtin(instance_index) actor:u32,@location(0) pos:vec3f,@location(1) normal:vec3f,
      @location(2) uv:vec2f,@location(3) weight:vec4f,@location(4) ids:vec4u,@location(5) open:vec4f)->Varying {
    return figure(actor,pos,normal,uv,weight,ids,open);
}
// The same body with its position one frame ago, from the bones stored after
// everybody's current ones.
struct Stride { @builtin(position) @invariant clip:vec4f, @location(0) uv:vec2f, @location(1) p:vec3f,
    @location(2) now:vec3f, @location(3) was:vec3f, @location(4) n:vec3f }
@vertex fn personStride(@builtin(instance_index) actor:u32,@location(0) pos:vec3f,@location(1) normal:vec3f,
      @location(2) uv:vec2f,@location(3) weight:vec4f,@location(4) ids:vec4u,@location(5) open:vec4f)->Stride {
    let v=figure(actor,pos,normal,uv,weight,ids,open);
    let j=ids+vec4u(actor*42u+64u*42u);
    let m=skin[j.x]*weight.x+skin[j.y]*weight.y+skin[j.z]*weight.z+skin[j.w]*weight.w;
    let was=f.before*vec4f((m*vec4f(pos,1.)).xyz,1.);
    return Stride(v.clip,uv,v.p,steady(v.clip).xyw,was.xyw,v.n);
}
@fragment fn clothStride(v:Stride)->@location(0) vec4f {
    if textureSample(albedo,tiles,v.uv).a<.31 || clipped(v.p) {discard;}
    let trip=(v.now.xy/v.now.z-v.was.xy/max(.001,v.was.z))*vec2f(.5,-.5);
    // The normal folds onto an octahedron, y up, for the rays to start from.
    let n=v.n/(abs(v.n.x)+abs(v.n.y)+abs(v.n.z));
    let side=select(vec2f(-1.),vec2f(1.),n.xz>=vec2f(0.));
    return vec4f(trip,select((1.-abs(n.zx))*side,n.xz,n.y>=0.));
}
fn figure(actor:u32,pos:vec3f,normal:vec3f,uv:vec2f,weight:vec4f,ids:vec4u,open:vec4f)->Varying {
    let j=ids+vec4u(actor*42u);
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
    if actor>=8u && material==23. {
        // Reserve white silk for the couple. Dye background dresses once
        // in a restrained jewel-tone ensemble so repeated rigs stay distinct.
        let jewels=array<vec3f,8>(
            vec3f(.80,.24,.29),vec3f(.22,.59,.62),vec3f(.58,.34,.69),vec3f(.75,.54,.25),
            vec3f(.26,.43,.78),vec3f(.74,.34,.52),vec3f(.23,.59,.40),vec3f(.51,.57,.23));
        let slot=(actor-8u)/2u;
        tone*=jewels[(slot+(slot/8u)*2u)%8u];
    } else if actor>=8u && (material==25. || material==22.) {
        // Reserve white silk for the couple. Dye alternate outfits rather
        // than repeating the same outfit each time a background rig is reused.
        let dyes=array<vec3f,4>(vec3f(.41,.75,.72),vec3f(.72,.67,.81),vec3f(1.,.54,.46),vec3f(.71,.78,.55));
        let dye=dyes[(variant+actor*7u)%4u];
        tone*=select(dye*1.13,mix(vec3f(.73),dye,.44),material==22.);
        if material==25. {tone+=vec3f(.08,.04,.06);}
    }
    // Only fabric can carry fuel or a tear. Pass the facing weight and wearer.
    var fabric=vec3f(0.,0.,f32(actor));
    if actor<40u && (material==23. || material==25. || material==29.) {
        fabric.x=f.burning[actor/4u][actor%4u];
        let tear=f.tears[actor];
        if tear[0].w>0. {
            // Reject the far side of a narrow sleeve, even when it comes
            // within the reach of a long pulled thread.
            fabric.y=tear[0].w*smoothstep(-.46,.29,dot(normal,cross(tear[1].xyz,tear[2].xyz)));
        }
    }
    // An eye carries its optical axis. The pixel stage rounds the cornea.
    let facing=select(normal,vec3f(0.,0.,1.),material==21.);
    // Skin sends its opening in place of the finish, which clothPixel restores.
    var finish=cloth.params;
    if material==20. {finish=vec4f((m*vec4f(open.xyz,0.)).xyz,open.w);}
    return Varying(f.vp*p,p.xyz,normalize((m*vec4f(facing,0.)).xyz),uv,vec4f(tone,cloth.tint.a),finish,pos,select(0.,f.fabric.x,actor==0u && ids.x==39u),fabric);
}

fn perturb(n:vec3f,dp:vec3f,dq:vec3f,du:vec2f,dv:vec2f,sample_n:vec3f,strength:f32)->vec3f{
    let x=cross(dq,n); let y=cross(n,dp);
    let t=x*du.x+y*dv.x;let b=x*du.y+y*dv.y;
    let m=inverseSqrt(max(1e-11,max(dot(t,t),dot(b,b))));
    let xy=sample_n.xy*2.-1.;
    let sz=sqrt(max(.16,1.-dot(xy,xy)));
    return normalize(n*sz+strength*m*(xy.x*t+xy.y*b));
}
// Pores and lip creases are in the photograph. Raise them where a pixel is
// finer than they are, or they would shimmer.
fn pores(n:vec3f,color:vec3f,uv:vec2f,dp:vec3f,dq:vec3f,du:vec2f,dv:vec2f)->vec3f {
    let fine=1.-smoothstep(.0007,.0016,max(length(dp),length(dq)));
    var height=0.;
    if fine>0. {
        let grey=vec3f(.3,.59,.11);
        let broad=dot(textureSampleGrad(albedo,tiles,uv,du*7.,dv*7.).rgb,grey);
        height=.0008*fine*clamp(dot(color,grey)/max(broad,.01)-1.,-.5,.5);
    }
    // Neighbouring pixels can differ on that branch, so take the slope out here.
    let slope=vec2f(dpdx(height),dpdy(height));
    let x=cross(dq,n); let y=cross(n,dp);
    let area=dot(dp,x);
    // A crease can turn edge-on within a pixel. Fade through zero
    // as its projected area vanishes to avoid a flipped specular pin.
    let floor_area=max(1e-12,.15*length(dp)*length(dq));
    return normalize(n-(x*slope.x+y*slope.y)*(area/max(area*area,floor_area*floor_area)));
}
struct Eyeball { normal:vec3f, color:vec3f, blur:f32 }
// The atlas is an orthographic front view of both globes on one diagonal, so
// a UV offset is a direction on the sphere. Its v axis points down.
fn eyeball(v:Varying,dp:vec3f,dq:vec3f,du:vec2f,dv:vec2f)->Eyeball {
    const GLOBE=.272;   // UV per globe radius
    const IRIS=.42;     // limbus, as the sine of its angle from the axis
    let centre=select(vec2f(.293,.707),vec2f(.707,.297),v.uv.x>v.uv.y);
    let q=(v.uv-centre)/GLOBE;
    let r=min(length(q),.98);
    let ray=q/max(length(q),.0001);
    let axis=normalize(v.n);
    // World directions of +u and +v across the iris plane. The determinant
    // keeps them outward in mirrors, which reverse the screen derivatives.
    let x=cross(dq,axis); let y=cross(axis,dp);
    let side=select(-1.,1.,dot(dp,x)>0.);
    let across=side*(x*du.x+y*dv.x);
    let down=side*(x*du.y+y*dv.y);
    let right=across*inverseSqrt(max(1e-20,dot(across,across)));
    let below=down*inverseSqrt(max(1e-20,dot(down,down)));
    // The cornea has two thirds of the globe's radius of curvature.
    let steep=min(r*mix(1.54,1.,smoothstep(IRIS*.86,IRIS*1.12,r)),.98);
    let n=normalize((right*ray.x+below*ray.y)*steep+axis*sqrt(1.-steep*steep));
    // Look through the cornea to an iris that sits behind it.
    let view=normalize(f.eye_time.xyz-v.p);
    let slant=vec2f(dot(view,right),dot(view,below))/max(.42,dot(view,axis));
    let inside=1.-smoothstep(IRIS*.80,IRIS,r);
    let seen=q-slant*.105*inside*(1.-r*r/(IRIS*IRIS));
    let depth=length(seen);
    let pixel=max(length(du),length(dv))/GLOBE;
    var color=textureSampleGrad(albedo,tiles,centre+seen*GLOBE,du,dv).rgb;
    let value=dot(color,vec3f(.29,.59,.12));
    let iris=1.-smoothstep(IRIS-.022-pixel*.5,IRIS+.022+pixel*.5,r);
    // Off-white with a little warmth, shaded toward the lids and corners.
    let white=mix(vec3f(value),color,.55)*vec3f(1.,.94,.90)*(1.-.62*smoothstep(.40,.94,r));
    // Fibres run out from the pupil to a paler collarette and a dark limbus.
    let t=depth/IRIS;
    let angle=atan2(seen.y,seen.x);
    let fine=1.-smoothstep(.012,.05,pixel);
    let fibre=(sin(angle*37.+5.*sin(angle*5.)+t*3.)*.6+sin(angle*61.-t*7.)*.4)*fine;
    let ruff=exp(-pow((t-.53)/.10,2.));
    // The brown plate is nearly pure red. Bring only that hue back to umber,
    // with a little amber at the ruff of every iris.
    let hue=vec3f(color.r,max(color.g,color.r*.47),max(color.b,color.r*.21));
    let pigment=mix(vec3f(value),hue,.74)*(1.42+.24*fibre+.46*ruff)
        +vec3f(.034,.0185,.0085)*(.45+.25*fibre+ruff);
    var stroma=pigment*(1.-.72*smoothstep(.74,1.02,t));
    let open=.335+.05*(1.-f.weather.x);
    let pupil=1.-smoothstep(open-.035-pixel*.8,open+.035+pixel*.8,t);
    stroma=mix(stroma,vec3f(.0035,.003,.004),pupil);
    color=mix(white,stroma,iris);
    // The upper lid and lashes shade the top of the globe.
    color*=1.-.40*smoothstep(.02,.52,-q.y);
    let meniscus=exp(-pow((q.y-.36)/.045,2.))*(1.-smoothstep(.42,.70,abs(q.x)));
    eye_info=EyeInfo(axis,right,below,seen/IRIS,iris*(1.-pupil),meniscus);
    // A pupil is a few pixels wide. Hold most of it out of the soft focus and
    // colour split that the film pass gives a face, until it is far enough
    // away for a sharp dark dot to look like a hole.
    return Eyeball(n,color,smoothstep(.09,.30,pixel));
}
// Seed depth only for fully opaque texels. Leave the entire fringe and
// its strand-dependent coverage to the original colour pass below.
@fragment fn clothDepth(v:Varying){
    let alpha=textureSample(albedo,tiles,v.uv).a;
    if alpha<1. || clipped(v.p) {discard;}
}
@fragment fn clothPixel(skinned:Varying)->@location(0) vec4f{
    var v=skinned;
    var tex=textureSample(albedo,tiles,v.uv);
    let bump=textureSample(detail,tiles,v.uv).xyz;
    let ocular=v.params.w==21.;
    let dp=dpdx(v.p); let dq=dpdy(v.p);
    let du=dpdx(v.uv); let dv=dpdy(v.uv);
    var soften=1.;
    if ocular {
        let eye=eyeball(v,dp,dq,du,dv);
        v.n=eye.normal;
        tex=vec4f(eye.color,1.);
        soften=eye.blur;
    }
    var n=select(perturb(normalize(v.n),dp,dq,du,dv,bump,.61),v.n,ocular);
    if cloth.params.w==20. {
        flesh=Flesh(normalize(v.params.xyz),v.params.w,normalize(v.n),oil_film(v.uv));
        v.params=cloth.params;
        if f.scene.z!=1. || ultra_tier() {n=pores(n,tex.rgb,v.uv,dp,dq,du,dv);}
    }
    let hair=v.params.w==22.;
    let cosmetic=v.params.w==26. || v.params.w==27.;
    let lock=v.local.x*546.+v.local.y*94.+v.local.z*310.;
    let fibre=sin(lock+2.4*sin(lock*.46)+12.*v.local.y);
    let ratio=v.local.y/v.tint.w;
    let fringe=(1.-smoothstep(.949,.971,ratio))*smoothstep(.046,.106,v.local.z);
    let coverage=select(.31,.329+.034*fibre+.015*fringe,hair);
    if tex.a<coverage || dot(f.clip,vec4f(v.p,1.))<.002 {discard;}
    let actor=u32(round(v.intrinsic.z));
    let dye=pow(v.tint.rgb,vec3f(2.2));
    var color=tex.rgb*dye;
    if actor>=8u && v.params.w==23. {
        // Recover fabric structure from dark crimson damask (1854), charcoal
        // jacquard (1613) and lighter floral cloth (1730) before dyeing so
        // non-red jewel tones never cancel against coloured ground fabric.
        let level=dot(tex.rgb,vec3f(.2126,.7152,.0722));
        let peak=max(tex.r,max(tex.g,tex.b));
        let floor_c=min(tex.r,min(tex.g,tex.b));
        let chroma=(peak-floor_c)/max(peak,.0001);
        let fabric_v=mix(level,peak,chroma*chroma*chroma);
        let cloth_v=min(1.,fabric_v*3.6/(1.+1.8*fabric_v));
        let peak_dye=max(dye.r,max(dye.g,dye.b));
        let dyed=mix(dye,vec3f(peak_dye),.28*smoothstep(.45,.88,cloth_v));
        color=cloth_v*dyed;
    }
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
    // The alpha channel is an in-focus holdout in the film pass. Restrict
    // diffraction to the animated head; leave clothing and the room intact.
    // Its softness spans two millimetres of skin. A fixed number of pixels
    // wipes the eyes and mouth from everyone past arm's length. Measure it
    // here, where a face seen through a doorway still has its own distance.
    let portrait=smoothstep(.862,.900,ratio)*(1.-smoothstep(.99,1.03,ratio));
    let softness=saturate(.294*f.screen.z/max(.1,distance(f.eye_time.xyz,v.p)));
    var light=illuminate(v,n,color);
    if f.flux.x>0. && f.weather.x>0. && v.local.y>1.20 && !cosmetic && !ocular {
        let edge=1.-smoothstep(.02,select(.56,.82,hair),abs(dot(normalize(v.n),normalize(f.eye_time.xyz-v.p))));
        let phase=fibrePhase(v.local);
        let hue=fibreSpectrum(v.local,phase,0.);
        let colour=select(hue*2.1+vec3f(.29,.047,.024),vec3f(1.96,.23,.041)+hue*.28,v.params.w==20.);
        let comb=.5+.5*sin(phase*.74+v.local.x*16.+1.7*sin(v.local.x*51.+v.local.z*14.));
        let sheen=select(.33*edge*edge,(edge*edge+.28*comb*comb*smoothstep(1.27,1.60,v.local.y))*(.87+.69*fibre),hair);
        let gain=smoothstep(1.20,1.40,v.local.y)*(1.-smoothstep(5.,11.,1./v.clip.w));
        light+=f.flux.x*upheaval(v.p,f.rewrite,f.scene.w)*gain*sheen*colour;
    }
    if v.intrinsic.y>0. {light=mix(light,snagged(v,light,color),v.intrinsic.y);}
    let captured=wearerClock(actor).y;
    if captured>=0. {
        // A thin, stationary nacre edge. The highlights travel with the
        // observer while the underlying pose and clothing stay readable.
        let grazing=1.-saturate(abs(dot(normalize(v.n),normalize(f.eye_time.xyz-v.p))));
        let rim=grazing*grazing;
        let polar=dot(v.local,vec3f(2.8,5.2,1.7))+grazing*3.4+captured*.81;
        let iridescence=vec3f(.23,.44,.60)+vec3f(.2,.23,.22)*cos(vec3f(0.,-2.1,2.1)+polar);
        let sweep=1.-smoothstep(.02,.19,abs(v.local.y-(f.eye_time.w-captured)*4.5));
        let memory=mix(light,dot(light,vec3f(.21,.72,.07))*vec3f(.72,1.06,1.35),.30);
        light=memory+iridescence*((.08+.65*rim)*rim+sweep*(.1+.5*rim));
    }
    if v.intrinsic.x>0. {light=scorch(v,light,wearerTime(actor));}
    let holdout=1.-portrait*(.3+.7*soften*softness);
    return vec4f(light,select(holdout,v.clip.w,f.scene.z==1.));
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
        let band=.5+.5*cos(vec3f(.0,2.09,4.19)+line*6.1+3.5);
        let fleck=grain(floor(p*vec2f(113.,98.)));
        let glint=band*band*(.034+pow(fleck,9.))*exp(-line*line*2.4)*chandelier;
        return (red+thread+glint*1.38)*power+base*f.weather.w*.6;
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
        let broken=.5+.5*cos(vec3f(.0,2.09,4.19)+r.x*16.+phase*4.7);
        let gloss=reflection*base*(.34+.79*metal)+broken*broken*flicker*.92;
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
    let shaft=exp(-9.*pow(abs(p.y-3.1+.54*p.x),2.));
    let light=(.32+.78*pool+.31*smoothstep(.72,1.,abs(p.x))+.9*shaft)*face;
    let woven=weave(vec2f(.5+p.x*.5,.5+(fract(p.y*.35+.5)-.5)*.39916),base,true);
    let color=mix(base*.88,woven*.89,select(.23+.77*detail,.44*detail,edge>.25));
    let shine=.5+.5*cos(vec3f(0.,2.1,4.2)+p.x*4.8+p.y*2.7);
    let fleck=grain(floor(p*vec2f(89.,132.)));
    let glint=shine*shine*(.017+pow(fleck,13.)*.54)*(.38*crest+.46*shaft)*detail;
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
    let fire=spectral_order(.38*phase+.67*v.uv.y);
    if jewel {
        // Eight cuts around the stone, with a gold girdle at the equator.
        let cell=fract(v.uv*vec2f(8.,5.));
        let split=abs(cell.x+cell.y-1.);
        let plane=step(1.,cell.x+cell.y);
        let flare=pow(.5+.5*cos(phase*6.7+plane),13.);
        let iris=spectral_order(.77*phase+.13*plane+.29*split);
        let light=iris*(.073+.98*pow(1.-split,3.))+.46*reflection;
        let stone=vec3f(.007,.014,.031)+base*.056+light;
        let bezel=1.-smoothstep(.019,.055,abs(v.local.y));
        return mix(stone,vec3f(.78,.34,.065)*(.45+reflection),bezel)
            +(base+.87*fire)*(2.65*flare);
    }
    // Measure the path across the rod even when looking along its axis.
    let across=view-axis*(dot(axis,view)/max(1e-24,dot(axis,axis)));
    let face=saturate(dot(n,across)/max(.036,length(across)));
    let path=v.uv.y*4.;
    let wave=.5+.5*cos(6.283185*path+1.37*phase);
    let rib=pow(wave,7.);
    let glint=exp(-99.*(face-.64)*(face-.64));
    let glow=.055+pow(face,12.)*(.41+1.34*rib)+glint*(1.84+.65*wave);
    let tint=base*base/max(.025,max(base.r,max(base.g,base.b)));
    let lamp=pow(.5-.5*cos(6.283185*path),11.)*pow(face,23.);
    return mix(base,tint,.68)*glow+reflection*(.041+.14*wave)
        +fire*(.025+.56*rib+.39*glint)+.093*glint+lamp*(base+.47*fire)*1.47;
}

// Four marble squares span the existing map. Flip and exchange like-coloured
// cuts, preserving the joints and the correct mip at a change of tile.
fn marble_floor(v:Varying,base:vec3f,dx:vec2f,dy:vec2f,outside:bool)->vec4f {
    let aa=.5*(abs(dx)+abs(dy));
    let pixel=max(max(aa.x,aa.y),.0001);
    // Only rain on the uncovered stone pools.
    let laid=paving(v,base,dx,dy,select(0.,f.fabric.y,outside));
    let film=laid.film;
    let rough=laid.rough;
    let recess=laid.recess;
    var cover=vec3f(0.);
    if outside || frost[0].point.w>=0. {cover=driftCover(v.p,pixel,recess,select(0.,f.weather.y,outside));}
    let snow=cover.x;
    let polish=1.-smoothstep(.07,.70,rough);
    let n=normalize(vec3f(laid.slope.x,1.,laid.slope.y));
    let pigment=laid.pigment;
    var surface=v;
    surface.params.x=mix(rough,.36+.43*cover.z,snow);
    surface.params.y=laid.metal*(1.-snow);
    let frostColour=vec3f(.338,.539,.815)*(.12+1.18*cover.z)+.09*pigment;
    let diffuse=mix(pigment*(1.-.45*film),frostColour,snow*.86);
    let lit=radiance(surface,n,diffuse,false,false)+vec3f(.24,.59,1.08)*cover.y;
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
    let radius_y=min(.023,(.0014+.040*rough*rough)*contact_cone);
    let blur_px=radius_y*f32(textureDimensions(pavement).y);
    let streak=vec2f(1./aspect,1.)*radius_y*along*(.82-.45*facing);
    var image:vec3f;
    if ultra_tier() {
        // Ultra full-resolution 5-mip anisotropic reflection gather: silky
        // honed-stone sheen with razor-crisp contact at shoes and dress hems.
        let lod=clamp(log2(max(1.,blur_px*.85)),0.,4.);
        image=.30*textureSampleLevel(pavement,clamp_linear,at,lod).rgb
            +.22*(textureSampleLevel(pavement,clamp_linear,at+streak*.52,lod).rgb
                 +textureSampleLevel(pavement,clamp_linear,at-streak*.52,lod).rgb)
            +.13*(textureSampleLevel(pavement,clamp_linear,at+streak*1.16,lod).rgb
                 +textureSampleLevel(pavement,clamp_linear,at-streak*1.16,lod).rgb);
    } else {
        let lod=clamp(log2(max(1.,blur_px*.92)),0.,3.);
        image=.44*textureSampleLevel(pavement,clamp_linear,at,lod).rgb
            +.28*(textureSampleLevel(pavement,clamp_linear,at+streak,lod).rgb
                 +textureSampleLevel(pavement,clamp_linear,at-streak,lod).rgb);
    }
    let g=1.-facing;
    let fresnel=g*g*g;
    let coat=(.021+.22*polish*polish+.17*film+fresnel*(.095+select(.35,.42,ultra_tier())*polish))
            *(1.-.83*recess)*(1.-.93*snow);
    let light=dot(image,vec3f(.24,.64,.12));
    return vec4f(lit*(1.-coat*.84)+image*coat/(1.+light*.066),1.);
}

// A flat, pale sheet of guest glass is a window, not a thick casting. Curved
// ware, rounded rims and stained panes keep the blown-glass finish. Coarse
// derivatives give a whole quad the same answer, so it can branch safely.
fn pane_clarity(v:Varying,base:vec3f)->f32 {
    let bend=max(length(dpdxCoarse(v.n))/max(1.e-7,length(dpdxCoarse(v.p))),
        length(dpdyCoarse(v.n))/max(1.e-7,length(dpdyCoarse(v.p)))); // radians per metre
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
        if road.x>=0. {return vec4f(road,1.);}
    }
    var light=vista_light(v,style,base,n,pixel,screen_uv,metric);
    if f.boulevard[0].w>0. && (style==33u || style==35u || style==37u || style==38u || style==61u) {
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
    return floor_pack(v,glaze(v,roomRadiance(v,false,true,true),pixel));
}
@fragment fn roomPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return glaze(v,roomRadiance(v,false,true,true),pixel);
}
// Only fully covered room materials use the prepass. The same building
// vertex shader and clipping plane apply in the colour and depth draws.
fn clipped(p:vec3f)->bool {
    return dot(f.clip,vec4f(p,1.))<.002;
}
@fragment fn roomDepth(v:Varying){
    if clipped(v.p) {discard;}
}
@fragment fn coveredPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return floor_pack(v,glaze(v,roomRadiance(v,true,false,true),pixel));
}
@fragment fn clippedPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return floor_pack(v,glaze(v,roomRadiance(v,true,true,true),pixel));
}
@fragment fn coreWallPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return floor_pack(v,glaze(v,roomRadiance(v,true,false,false),pixel));
}
@fragment fn coreClippedPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return floor_pack(v,glaze(v,roomRadiance(v,true,true,false),pixel));
}
@fragment fn coreAlphaPixel(v:Varying)->@location(0) vec4f{
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    return glaze(v,roomRadiance(v,false,true,false),pixel);
}

// World metres in the plane a surface faces.
fn on_face(p:vec3f,n:vec3f)->vec2f {
    return select(select(p.zy,p.xy,abs(n.z)>abs(n.x)),p.xz,abs(n.y)>.65);
}

// Constant arguments specialize each entry point. A finish that
// covered_finish() or CORE_ONLY excludes is dead code there, as are its registers.
fn roomRadiance(v:Varying,covered:bool,clip:bool,has_floor:bool)->vec4f {
    let style=u32(round(v.params.w));
    var n=normalize(v.n);
    let plane=on_face(v.p,n);
    let uv=plane*.475;
    let dp=dpdx(v.p);let dq=dpdy(v.p);let du=dpdx(uv);let dv=dpdy(uv);
    if clip && (clipped(v.p) || (!CORE_ONLY && style==36u && f.scene.z==3.)) {discard;}
    var base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    if !CORE_ONLY {
        let metric=mat2x2f(dpdx(v.intrinsic.xz),dpdy(v.intrinsic.xz));
        let chart_u=dpdx(v.uv);let chart_v=dpdy(v.uv);
        if !covered && style>=190u && style<=193u {return singePixel(v,style,max(length(chart_u),length(chart_v)));}
        if !covered && style>=185u && style<=189u {return plumePixel(v,style,dp,dq);}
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
                let across=normalize(dp*chart_v.y-dq*chart_u.y)*sign(chart_u.x*chart_v.y-chart_u.y*chart_v.x);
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
        if !covered && (style==33u || (style>=35u && style<=39u) || style==60u || style==61u || (style>=83u && style<=85u) || style==95u) {
            return horizonColour(v,style,n,base,max(length(dp),length(dq)),metric);
        }
        if !covered && style==31u {
            let eye=f.eye_time.xyz-v.p;
            if dot(n,eye)<=0.{discard;}
            let dims=v.params.xyx;
            let local_scale=vec3f(1.6,1.7,1.6);
            let towards=eye*local_scale/dims;
            let front=(v.local+vec3f(0.,.5,0.))*local_scale;
            let phase=v.params.z*vec3f(3.6,8.1,12.33);
            let count=select(10,17,f.scene.z<.5 && length(eye)<5.8);
            let fire=march_flame(front,towards,f.eye_time.w,phase,count);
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
            let ash=1.-smoothstep(.24,.98,length(2.*v.uv-1.)+grain(floor(v.p.xz*120.))*.096);
            return vec4f(base+f.weather.x*.001,ash*v.tint.a);
        }
        if style>=123u && style<=125u {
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
        }
    }
    if style>=40u && style<60u {
        let labels=vec2f(v.uv.x,(f32(style-40u)+1.-v.uv.y)*128./f32(textureDimensions(signs).y));
        let glyph=textureSampleLevel(signs,tiles,labels,0.).r;
        let px=vec2f(v.uv.x*768.,(1.-v.uv.y)*128.);
        let edge=min(min(px.x,768.-px.x),min(px.y,128.-px.y));
        let border=step(6.,edge)*(1.-step(9.,edge));
        // Exact linear equivalents of the sRGB navy [13,24,43], gold [166,122,73], ivory [255,229,195].
        let bg=mix(vec3f(.0040,.0091,.0242),vec3f(.3813,.1946,.0666),border);
        let ink=vec3f(1.,.7835,.5457);
        return vec4f(mix(bg,ink,glyph)*(.09+f.weather.x*.95),1.);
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
        let coat=interior(v,style,base,n,dp,dq,plane,on_face(dp,n),on_face(dq,n),max(length(dp),length(dq)));
        var surface=v;
        surface.params=vec4f(coat.rough,coat.metal,v.params.z,0.);
        return vec4f(radiance(surface,coat.n,coat.pigment,false,false),v.tint.a);
    }
    if style==1u {
        base=veined(base,textureSampleGrad(stone,tiles,uv,du,dv));
        n=perturb(n,dp,dq,du,dv,textureSampleGrad(wall_n,tiles,uv*2.1,du*2.1,dv*2.1).rgb,.09);
    }else if style==2u {
        // Lime plaster, floated by hand.
        let trowel=textureSampleGrad(wall,tiles,uv,du,dv);
        base*=.74+.30*trowel.g+.26*trowel.b;
        n=perturb(n,dp,dq,du,dv,textureSampleGrad(stone_n,tiles,uv,du,dv).rgb,.09);
    }else if style==5u {
        base*=.53+1.2*textureSampleGrad(oak,tiles,uv,du,dv).rgb;
        n=perturb(n,dp,dq,du,dv,textureSampleGrad(oak_n,tiles,uv,du,dv).rgb,.3);
    }
    // The rectangular waterfall pool ends at y=.267. Above that surface
    // each fountain tier uses its own reflecting, gravity-driven wave field.
    if !CORE_ONLY && style==116u && v.local.y>.276 {
        let tier=step(.63,v.local.y)+step(1.3,v.local.y);
        let radius=select(select(1.064,.704,tier>.5),.373,tier>1.5);
        let p=clamp(.5+.5*v.local.xz/radius,vec2f(.012),vec2f(.988));
        let slopes=textureSampleLevel(waves,tiles,vec2f(p.x,(p.y+tier)/3.),0,0.).xy-.502;
        n=normalize(n+vec3f(slopes.x,0.,slopes.y)*1.38);
    }
    if style==3u {base=surface_tint(2u,v.p,v.uv,base);}
    return roomFinish(v,n,base,style,outside,max(length(dp),length(dq)),false);
}

// Translucent glass, opal, brass, fibre and prism finishes (126..130).
// Keep the window and frost paths. Only blown glass can have a worked coat.
@fragment fn opticalPixel(v:Varying)->@location(0) vec4f {
    let style=u32(round(v.params.w));
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    if clipped(v.p) {discard;}
    let outside=all(v.p.xz>f.open_air.xy) && all(v.p.xz<f.open_air.zw);
    let base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    return glaze(v,roomFinish(v,normalize(v.n),base,style,outside,pixel,true),pixel);
}
fn roomFinish(v:Varying,normal:vec3f,pigment:vec3f,style:u32,outside:bool,pixel:f32,optical:bool)->vec4f {
    var n=normal;
    var base=pigment;
    var surface=v;
    var sheen=vec3f(0.);
    var worked=false;
    var clarity=0.;
    var window=vec4f(0.);
    if style>=100u {
        let id=style-100u;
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
            if id==26u {
                clarity=pane_clarity(v,base);
                if clarity>0. {
                    surface.params.w=100.;
                    window=window_glass(surface,n,view,base,room);
                    if clarity>=1. {return vec4f(window.rgb/window.a,window.a);}
                }
            }
            let beam=2.*distance_to_eye/max(1.,f.screen.y*f.screen.z);
            let coat=worked_surface(select(id,26u,optical),v.local,v.uv,v.p,n,view,base,v.params.xy,beam,f.eye_time.w);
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
            let living=garden_surface(id,v,n,base,outside);
            base=living.pigment;
            n=living.normal;
            surface.params.x=living.rough;
            surface.params.y=living.metal;
            sheen=living.through;
            surface.tint.a*=living.cover;
        }else if !optical {
            base=surface_tint(id,v.local,v.uv,base);
            if (id==7u || id==8u) && n.y>.6 {
                let wool=pile(v,base,n,id==8u,pixel);
                base=wool.pigment;
                n=wool.n;
                surface.params.x=wool.rough;
                surface.params.y=wool.metal;
            }
        }
        if v.satin>.5 {sheen*=mix(.34,1.,saturate(v.satin-1.));}
    }
    if outside && v.p.y<.15 && n.y>.9 && frost[0].point.w<0. {
        let powder=driftCover(v.p,pixel,0.,f.weather.y);
        base=mix(base,vec3f(.45,.58,.84)*(.48+.61*powder.z),powder.x*.85)+vec3f(.2,.55,1.)*powder.y;
    }
    let lit=vec4f(radiance(surface,n,base,false,worked)+sheen,surface.tint.a);
    if style>=100u {
        let view=normalize(f.eye_time.xyz-v.p);
        let solid=scenery_finish(style-100u,v.local,v.uv,n,view,fountainClock(style,v.intrinsic-v.local),lit);
        if clarity<=0. {return solid;}
        let blend=mix(vec4f(solid.rgb*solid.a,solid.a),window,clarity);
        return vec4f(blend.rgb/blend.a,blend.a);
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
    let corners=array<vec2f,6>(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),vec2f(-1,1),vec2f(1,-1),vec2f(1,1));
    var p=vec4f(pos.xyz,1.);
    if pos.w==.5 && tint.w<0. {
        var clip=steady(f.vp*p);
        if dot(f.clip,p)<.003 {clip=vec4f(0,0,-1,1);}
        if tint.w<= -8. {return waterloop_spark(clip,corners[id],tint);}
        return ribbon_spark(clip,p.xyz,corners[id],tint);
    }
    if tint.w<0. {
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
        let span=clamp(px,1.52,128.);
        var energy=tint.rgb*smoothstep(.32,1.,clip.w)*min(1.,px/1.52);
        let w=max(.04,clip.w);
        if kind<3.5 {
            // Signed 7-bit velocity components. Rain has a short
            // exposure. A meteor leaves a longer trail of hot gas.
            let bits=u32(fract(pos.w)*2097152.);
            let velocity=vec3f(vec3u(bits>>14u,(bits>>7u)&127u,bits&127u))-63.;
            let axis=velocity*vec3f(1.,sqrt(max(0.,f.weather.z)),1.)*select(.01,.23,kind>2.5);
            let d=f.vp*vec4f(bendDirection(axis,pos.xyz),0.);
            let projected=(d.xy-clip.xy*(d.w/w))*(.5*f.screen.xy/w);
            let n=length(projected);
            let along=select(vec2f(0.,-1.),projected/max(n,.0001),n>.0001);
            let across=vec2f(along.y,-along.x);
            let trail=min(n,420.);
            let delta=across*(uv.x*span)+along*(uv.y*max(trail,span)-trail);
            clip+=vec4f(delta*clip.w/f.screen.xy,0.,0.);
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
        return Spark(clip,uv,energy,kind);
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
fn fibreSpectrum(p:vec3f,phase:f32,drift:f32)->vec3f {
    let fold=phase+1.54*sin(p.z*27.+p.x*34.+phase*.48);
    let hue=.5+.5*cos(vec3f(fold+drift)+vec3f(0.,2.0944,4.1888));
    return hue*hue+vec3f(.025);
}

// Facets on cloth catch narrow bands of the same spectrum as the vaulted roof.
// A point stays on its triangle as the rig moves. A small fraction separate
// from the contour into the air when attention or dream tension increases.
@vertex fn coatGrain(@builtin(vertex_index) vertex:u32,
   @location(0) pos:vec3f, @location(1) normal:vec3f, @location(2) seed:vec2f,
   @location(3) weight:vec4f, @location(4) ids:vec4u)->Spark{
    let actor=vertex/6u;
    let j=ids+vec4u(actor*42u);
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
    let corners=array<vec2f,6>(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),vec2f(-1,1),vec2f(1,-1),vec2f(1,1));
    let uv=corners[vertex%6u];
    // Use only ordinary facets for the flowing strands. Keep the glints and
    // split highlights, and the entire unmodified coat below the shoulders.
    if f.flux.x>0. && pos.y>1.20 && r<.69*min(1.,f.flux.x*12.) && fract(39.78*s)<=.87 {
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
            let pulse=.5+.5*sin(s*103.+flow*(5.7+3.*r));
            let flash=pulse*pulse*pulse*pulse;
            let fibre=r<.34 && (seed.y>.5 || pos.y<1.42);
            let hue=fibreSpectrum(pos,phase,run*21.+r*.63+select(0.,uv.x*.86,fibre));
            let energy=(hue+vec3f(.22*flash))*spread*fade*f.flux.x*near*(2.13+6.6*flash);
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
    let wave=sin(phase-t*1.64+1.7*n.y);
    let band=pow(saturate(.5+.5*wave),3.);
    let flare=pow(saturate(sin(s*91.+t*(1.75+r*2.3))),6.);
    let eyes=select(1.,smoothstep(.03,.068,abs(pos.y-1.554)),seed.y<.5 && actor==0u);
    let strength=eyes*(contour*(.24+.78*band)+.083*band)*(.21+1.67*flare)*amp*seed.y*unreal;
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
    let projected=clamp(f.screen.z*f.screen.y*.5/max(1.,clip.w)*.007,2.10*pixelPitch,5.2*pixelPitch);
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
    let palette=vec3f(.5)+.5*cos(vec3f(phase*.79+.63*t+3.*r)+vec3f(0.,2.09,4.19));
    let prism=.05+palette*palette*1.45;
    var energy=prism*strength*2.24;
    if star {energy=(prism+vec3f(.65))*strength*3.25*smoothstep(.50,.81,flare);}
    if split {energy=vec3f(strength*1.43);}
    if f.scene.x>1.5 {energy=mix(energy,vec3f(1.,.11,.03)*dot(energy,vec3f(.51)),f.scene.y*.85);}
    energy*=coverage*coverage*(1.-smoothstep(12.,18.,clip.w));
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
        let taper=1.-x*x;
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
