// Gilt, chased silver and cut stones share a reflected bank of ballroom lights.
fn looking_glass(v:Varying, n:vec3f, base:vec3f, pixel:f32)->vec3f {
    let eye=normalize(f.eye_time.xyz-v.p);
    let r=reflect(-eye,n);
    let grazing=pow(1.-saturate(abs(dot(n,eye))),3.);
    let room=.24+.76*f.weather.x;
    let lamp=gallery_light(r,v.params.x);
    let pin=exp(-abs(r.x-.61*r.z-.11*r.y)*55.);
    let casting=v.local.xy+v.local.z*vec2f(.4,.55);
    let tool=fibres(casting*96.)-.5;
    let phase=v.p.y*6.3+dot(v.p.xz,vec2f(.73,3.83))+r.y*8.+r.x*4.;
    let pulse=.5+.5*cos(phase-f.eye_time.w*.86);
    let color=.5+.5*cos(vec3f(.6,2.69,4.79)+phase*1.81+f.eye_time.w*.61);
    let fire=color*color*color;
    if v.params.z>.5 && v.params.z<.9 {
        // A brilliant cut, with the crown above a ring of triangular
        // facets. The pavilion fires back through the stone on a turn.
        let ring=v.uv.x*10.;
        let h=sin(v.uv.y*1.5708);
        let girdle=abs(fract(ring)-.5);
        let bevel=step(.53+.66*girdle,h);
        let cut=floor(ring+.5*bevel);
        let sun=dot(r,vec3f(.67,.68,.33));
        let facet=.5+.5*cos(cut*2.42+sun*2.3+bevel*3.23);
        let table=1.-smoothstep(.33,.39,h);
        let flash=pow(saturate(dot(r,normalize(vec3f(.22,.22,.91)))),172.);
        let blaze=pow(facet,5.);
        let ruby=base*(.09+.49*facet+2.31*blaze)+vec3f(.37,.067,.024)*blaze;
        let caustic=base*(.065+.97*pow(max(.01,h),8.)+.11*lamp);
        let glass=lamp*.13+flash*vec3f(3.3,2.57,2.08)+.34*grazing;
        return (mix(ruby,base*(.46+.31*sun)+.026*lamp,table)+caustic+glass)*room;
    }
    if v.params.z>.5 {
        let cut=.23+.77*pow(.5+.5*cos(r.x*14.+r.y*11.+v.p.y*2.2),3.);
        let foil=base*(.14+.56*cut)+fire*(.09+.45*cut);
        let light=base*(lamp*.45+pow(pulse,11.)*2.4)+pin*.96;
        return (foil+light+grazing*fire)*(.61+.39*room);
    }
    if v.params.y<.5 {
        // Brown-black lacquer with a shallow, nearly invisible guilloche.
        let line=sin(casting.x*336.+2.8*cos(casting.y*213.));
        let stroke=(1.-smoothstep(.001,.005,pixel))*pow(abs(line),9.);
        return (base*(.28+.69*stroke+.43*tool)+lamp*.024+grazing*.029)*room;
    }
    // Short, diagonal tool cuts interrupt the broad faces of the bronze
    // moulding. Fade them below one pixel instead of letting them crawl.
    if v.params.y<.8 {
        let spiral=(v.local.x+v.local.y)*197.+v.uv.x*5.8;
        let mark=.5+.5*sin(spiral+tool*.49);
        let thread=pow(mark,6.)*(1.-smoothstep(.003,.012,pixel));
        let edge=abs(v.uv.x-.5);
        return base*(.15+lamp*.53+thread*(.52+lamp*.9)+.19*tool+.53*edge)*room;
    }
    let marks=(.81+.19*cos(casting.y*791.+tool*4.))*(1.-smoothstep(.002,.008,pixel));
    let glint=pow(pulse,9.)*fire;
    let sheen=mix(vec3f(.026),base,v.params.y);
    let gold=base*(.086+.20*saturate(n.y+.42)+.079*tool);
    let highlight=sheen*(.78*lamp+.85*pin+.51*grazing+glint*.32);
    return (gold+highlight*(.75+marks*.25+tool*.26))*room;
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
    let centre=exp(-length(ray)*104.);
    let paper=vec3f(.012,.005,.024)+vec3f(.98,.53,.28)*centre;
    if v.interval>0. && f.scene.z==4. {
        let next=(v.half_span-sign(ray)*v.point)/max(abs(ray)*v.interval,vec2f(.00001));
        let n=1.+floor(min(next.x,next.y));
        // A negative alpha is private to a resolved child. Its parent
        // restores the usual film holdout before writing to the stage.
        if n<=19. {return vec4f(paper,-n);}
    }
    // Unresolved side doors have no coaxial view to continue. Leave
    // their backing dark, with the room's stars in the silver.
    let reflected=normalize(vec3f(ray.x,ray.y,1.));
    let facets=fibres(ray*38.+v.point*2.);
    let glow=vec3f(1.,.71,.39)*pow(facets,17.)*1.8;
    return vec4f(paper+glow+gallery_light(reflected,.42)*.06,1.);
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
    let fade=smoothstep(.12,.72,v.eye.z);
    if edge<.21 && fade>0. {
        let along=select(v.point.x,v.point.y,d.x<d.y);
        let time=f.eye_time.w;
        let phase=along*8.-time*.85;
        let wave=sin(phase+1.8*sin(along*3.+time*.4));
        let strength=fade*(1.-smoothstep(.0,.17+.03*wave,edge));
        let bend=.017+.006*wave+.009*sin(along*3.-time*1.25+edge*51.);
        let uv=inward/pixel*min(11.,bend/pixel)*strength/f.screen.xy;
        let split=vec3f(textureSampleLevel(pavement,clamp_linear,screen_uv+uv*.4,0.).r,
            textureSampleLevel(pavement,clamp_linear,screen_uv+uv*.88,0.).g,
            textureSampleLevel(pavement,clamp_linear,screen_uv+uv*1.38,0.).b);
        let bands=.5+.5*cos(vec3f(0.,2.09,4.19)+phase*.77+edge*85.+wave*1.67);
        let caustic=exp(-abs(edge-bend)*137.);
        let frost=exp(-edge*36.);
        let cell=vec2f(along-.085*time,edge)*vec2f(7.,29.);
        let id=floor(cell);
        let seed=grain(id);
        let spark=length((fract(cell)-.5)*vec2f(.142,.034)+vec2f(.089*(seed-.5),.008*sin(phase)));
        let fleck=step(.79,seed)*(1.-smoothstep(.0007,.0024+pixel*.6,spark));
        let arc=bands*bands*(.018+.16*caustic+.11*frost)+fleck*vec3f(5.,3.6,2.7);
        room=vec4f(mix(room.rgb,split,.87*strength)+arc*strength,room.a);
    }
    return Passage(vec4f(room.rgb,select(room.a,v.pos.w,f.scene.z==1.)),depth);
}
