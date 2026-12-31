// Gilt, blackened lacquer, chased bronze and deep-cut stones obey the room's
// actual lamp volume, shadows, and practicals so portals stand in the room
// like real heavy architectural mirrors rather than glowing game props.
fn looking_glass(v:Varying, n_in:vec3f, base:vec3f, pixel:f32)->vec3f {
    let eye=normalize(f.eye_time.xyz-v.p);
    let n=faceForward(normalize(n_in),-eye,normalize(n_in));
    let r=reflect(-eye,n);
    let ndv=max(.001,saturate(dot(n,eye)));
    let grazing=pow5(1.-ndv);
    let power=f.weather.x;
    let day=.045+.955*power;

    // Sample the real ballroom light volume, primary lamp direction, and key shadow.
    let lookup=volume_uv(v.p+.10*n);
    let lamp_vol=energy(lookup);
    let beam=textureSampleLevel(direct,tiles,lookup,0.);
    let dir_raw=beam.xyz*2.-1.;
    let to_lamp=normalize(dir_raw+vec3f(0.,.012,0.));
    let lamp_str=saturate(length(dir_raw)*1.45);
    let key=normalize(vec3f(-.41,1.,.28));
    let shade=incident(v.p,n,v.clip.xy);
    let visibility=mix(vec3f(.20,.24,.36),vec3f(1.),shade);
    let lamp_irrad=lamp_vol.rgb*power*mix(.48,saturate(dot(n,to_lamp)),lamp_str)*mix(visibility,vec3f(1.),.55);
    let key_irrad=vec3f(.34,.24,.17)*saturate(dot(n,key))*visibility*day;
    let amb=vec3f(.038,.034,.052)*(.75+.35*n.y)*day;
    let floor_ao=mix(.36,1.,smoothstep(.0,.32,v.p.y));
    let env_refl=gallery_light(r,clamp(v.params.x,.12,.65))*day;

    let casting=v.local.xy+v.local.z*vec2f(.4,.55);
    let tool=mix(fibres(casting*96.)-.5,0.,smoothstep(.003,.014,pixel));
    let metal=saturate(v.params.y);
    let rough=clamp(v.params.x,.12,.72);
    let f0=mix(vec3f(.04),base,metal);
    let lamp_spec=ggx_spec(n,eye,ndv,to_lamp,f0,rough,.014)*lamp_vol.rgb*power*1.45;
    let key_spec=ggx_spec(n,eye,ndv,key,f0,rough,.014)*vec3f(.55,.42,.30)*visibility*day;
    var practical=vec3f(0.);
    if MADE_LIGHTS {
        practical=practical_light(v.p,n,n,eye,base,rough,metal,false,vec3f(1.),.012);
    }

    // Deep wine-garnet / cut ruby cabochon: internal dark absorption plus sharp
    // room-lamp facet glints, never uniform pink emission.
    if v.params.z>.5 && v.params.z<.9 {
        let ring=v.uv.x*10.;
        let h=sin(v.uv.y*1.5708);
        let girdle=abs(fract(ring)-.5);
        let bevel=step(.53+.66*girdle,h);
        let cut=floor(ring+.5*bevel);
        let facet_n=normalize(n+vec3f(cos(cut*2.42)*.26,sin(cut*2.42)*.26,0.)*(1.-step(.36,1.-h)));
        let fr=reflect(-eye,facet_n);
        let lamp_hit=pow(saturate(dot(fr,to_lamp)),96.)*lamp_vol.rgb*power*2.8;
        let key_hit=pow(saturate(dot(fr,key)),120.)*vec3f(1.,.86,.68)*visibility*day*1.8;
        let internal=base*(lamp_irrad*.55+key_irrad*.45+amb*.4)*(1.+.65*pow(max(.01,h),4.));
        let coat=gallery_light(fr,.08)*(.06+.55*grazing)*day;
        return (internal+lamp_hit+key_hit+coat+practical*.5)*floor_ao;
    }

    // Cut smoky crystal inlays: dark backing, crisp room-lamp reflections.
    if v.params.z>.5 {
        let cut=.28+.72*pow(.5+.5*cos(r.x*12.+r.y*10.+v.p.y*1.8),3.);
        let glass_refl=env_refl*(.35+.65*cut)+lamp_spec*1.6+key_spec*1.2;
        let body=base*(lamp_irrad*.35+amb*.5)*(.35+.45*cut);
        return (body+glass_refl*(.25+.75*grazing)+practical*.6)*floor_ao;
    }

    // Ebonized lacquer with subtle chased guilloche catching warm room lamps.
    if v.params.y<.5 {
        let line=sin(casting.x*336.+2.8*cos(casting.y*213.));
        let stroke=(1.-smoothstep(.001,.005,pixel))*pow(abs(line),9.);
        let diff=base*(.65+.45*stroke+.28*tool)*(lamp_irrad+key_irrad+amb);
        let spec=(env_refl*(.04+.38*grazing)+lamp_spec+key_spec)*(.75+.25*stroke);
        return (diff+spec+practical)*floor_ao;
    }

    // Brushed antique bronze moulding with subtle tool cuts.
    if v.params.y<.8 {
        let spiral=(v.local.x+v.local.y)*197.+v.uv.x*5.8;
        let mark=.5+.5*sin(spiral+tool*.49);
        let thread=pow(mark,6.)*(1.-smoothstep(.003,.012,pixel));
        let edge_wear=smoothstep(.25,.5,abs(v.uv.x-.5));
        let bronze=base*(.76+.20*tool+.24*thread+.18*edge_wear);
        let diff=bronze*(1.-.70*metal)*(lamp_irrad+key_irrad+amb);
        let f_env=bronze+(vec3f(1.-rough)-bronze)*grazing;
        let spec=f_env*env_refl*.55+(lamp_spec+key_spec)*(1.+.35*thread);
        return (diff+spec+practical)*floor_ao;
    }

    // Tarnished antique gilt leaf: rich directional specular, dark crevices.
    let marks=(.84+.16*cos(casting.y*791.+tool*4.))*(1.-smoothstep(.002,.008,pixel));
    let gilt=base*(.82+.18*tool)*marks;
    let diff=gilt*(1.-.78*metal)*(lamp_irrad+key_irrad+amb);
    let f_env=gilt+(max(vec3f(1.-rough),gilt)-gilt)*grazing;
    let spec=f_env*env_refl*.68+lamp_spec+key_spec;
    return (diff+spec+practical)*floor_ao;
}

// The aperture is the boundary of the two spaces, even inside the 5 cm
// near plane. Clip in XY and W and restore threshold depth per fragment.
struct Threshold {
    @builtin(position) pos:vec4f,
    @location(0) plane:vec3f,
    @location(1) point:vec2f,
    @location(2) @interpolate(flat) half_span:vec2f,
    @location(3) @interpolate(flat) eye:vec3f,
    @location(4) @interpolate(flat) interval:f32,
    @location(5) world:vec3f,
    @location(6) parallel:vec3f,
}
@vertex fn threshold(@builtin(vertex_index) id:u32,@location(0) world:vec3f,@location(1) door:vec4f)->Threshold {
    let corner=array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(1,1),vec2f(0,0),vec2f(1,1),vec2f(0,1));
    let p=vec4f(world,1.);
    let c=f.vp*p;
    let span=vec2f(length(door.xy),door.z);
    let q=(corner[id%6u]-.5)*span;
    let side=door.xy/span.x;
    let to_eye=f.eye_time.xyz-world;
    let eye=vec3f(q+vec2f(dot(to_eye.xz,side),to_eye.y),abs(dot(to_eye.xz,vec2f(-side.y,side.x))));
    let tangent=vec3f(side.x,0.,side.y);
    let parallel=tangent*(q.x-eye.x)+vec3f(0.,q.y-eye.y,0.);
    return Threshold(vec4f(c.xy,0.,c.w),vec3f(c.zw,dot(f.clip,p)),q,span*.5,eye,door.w,world,parallel);
}

// At the last live view of a repeating pair, count the additional
// thresholds before this ray meets a jamb, lintel, or floor. The parent
// can then sample the same architecture in this view at the correct angle.
fn portal_horizon(v:Threshold)->vec4f {
    let ray=(v.point-v.eye.xy)/max(v.eye.z,.00001);
    let centre=exp(-length(ray)*130.);
    let room_amb=energy(volume_uv(v.world)).rgb*f.weather.x;
    let paper=vec3f(.005,.004,.008)+room_amb*.04*centre;
    if v.interval>0. && f.scene.z==4. {
        let next=(v.half_span-sign(ray)*v.point)/max(abs(ray)*v.interval,vec2f(.00001));
        let n=1.+floor(min(next.x,next.y));
        // A negative alpha is private to a resolved child. Its parent
        // restores the usual film holdout before writing to the stage.
        if n<=19. {return vec4f(paper,-n);}
    }
    // Unresolved side doors show dark smoked glass reflecting the room's lamps.
    let reflected=normalize(vec3f(ray.x,ray.y,1.));
    return vec4f(paper+gallery_light(reflected,.28)*(.04+.06*f.weather.x),1.);
}
fn farther(v:Threshold,seam:vec4f)->vec4f {
    let n=-seam.a;
    let sample_point=v.world+v.parallel*(n*v.interval/(v.interval+v.eye.z));
    let clip=f.vp*vec4f(sample_point,1.);
    let uv=clip.xy/max(.001,clip.w)*vec2f(.5,-.5)+.5;
    let echo=textureSampleLevel(pavement,clamp_linear,uv,0.);
    let border=min(uv,1.-uv)*f.screen.xy;
    let fade=exp(-.17*n)*smoothstep(0.,6.,min(border.x,border.y));
    return vec4f(seam.rgb+echo.rgb*fade,1.);
}

struct Passage { @location(0) light:vec4f, @builtin(frag_depth) depth:f32 }
@fragment fn linkedRoom(v:Threshold)->Passage {
    let d=v.half_span-abs(v.point);
    let edge=min(d.x,d.y);
    let inward=vec2f(dpdx(edge),dpdy(edge));
    let pixel=max(.0001,length(inward));
    if v.plane.z<.002 || v.plane.x>v.plane.y {discard;}
    let depth=saturate(v.plane.x/v.plane.y);
    if textureDimensions(pavement).x<=1u {
        let h=portal_horizon(v);
        return Passage(vec4f(h.rgb,select(h.a,v.pos.w,f.scene.z==1.)),depth);
    }
    let screen_uv=v.pos.xy/f.screen.xy;
    var room=textureSampleLevel(pavement,clamp_linear,screen_uv,0.);
    if room.a<0. {
        let far=farther(v,room);
        return Passage(vec4f(far.rgb,select(far.a,v.pos.w,f.scene.z==1.)),depth);
    }
    // Physical threshold optics: the deep 28 cm jamb casts a real contact
    // shadow right inside the opening, and a razor-thin (~4.5 cm) beveled
    // air-refraction seam bends the room behind it — zero neon rainbow, zero confetti.
    let fade=smoothstep(.10,.65,v.eye.z);
    if edge<.065 && fade>0. {
        let along=select(v.point.x,v.point.y,d.x<d.y);
        let time=f.eye_time.w;
        let ripple=sin(along*6.5-time*.65+1.4*sin(along*2.4+time*.32));
        let bevel=fade*(1.-smoothstep(.0,.048+.008*ripple,edge));
        // Subtle optical bend like a cut antique bevel mirror edge (max ~5 px).
        let bend=(.0045+.0018*ripple)*bevel;
        let uv=inward/pixel*min(5.5,bend/pixel)/f.screen.xy;
        // Faint crown-glass dispersion ONLY on actual scene highlights passing the bevel.
        let split=vec3f(
            textureSampleLevel(pavement,clamp_linear,screen_uv+uv*.88,0.).r,
            textureSampleLevel(pavement,clamp_linear,screen_uv+uv*1.00,0.).g,
            textureSampleLevel(pavement,clamp_linear,screen_uv+uv*1.12,0.).b);
        // Architectural reveal darkening where the deep doorframe blocks side light.
        let reveal_ao=mix(1.,.58,fade*(1.-smoothstep(.0,.052,edge)));
        // Hairline specular catch of the room's actual lamps right on the 6 mm glass arris.
        let arris_line=exp(-edge*edge*24000.)*fade;
        let room_lamp=energy(volume_uv(v.world)).rgb*(.06+.94*f.weather.x);
        let rim_catch=room_lamp*arris_line*(.22+.18*(.5+.5*ripple));
        room=vec4f(mix(room.rgb,split,.72*bevel)*reveal_ao+rim_catch,room.a);
    }
    return Passage(vec4f(room.rgb,select(room.a,v.pos.w,f.scene.z==1.)),depth);
}
