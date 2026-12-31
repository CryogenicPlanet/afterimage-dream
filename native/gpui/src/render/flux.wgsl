// Frozen negative. Encode the square root of the residual so the depth
// retains precision on distant windows even in a half-float attachment.
@fragment fn imprint(v:Vertex)->@location(0) vec4f{
    let size=vec2f(textureDimensions(hdr));
    let p=clamp(floor(v.uv*size),vec2f(0.),size-1.);
    let z=textureLoad(surfaces,vec2i(p),0);
    return vec4f(tap((p+.5)/size),sqrt(saturate(1.-z)));
}
fn spectral(t:f32)->vec3f {
    let a=6.283185*t;
    let ca=cos(a);
    let sa=sin(a)*0.4330127;
    let hm=.5-.25*ca;
    let c=vec3f(.5+.5*ca,hm+sa,hm-sa);
    return c*c*c;
}
fn vortex(p:vec3f, t:f32)->f32 {
    let a=p*.72+vec3f(0.,t*.34,-t*.57);
    return .51*sin(a.x+a.y+sin(1.4*a.z))+.31*sin(1.73*a.z-a.y)+.18*sin(3.7*a.x+a.z);
}
fn tide(p:vec3f, tick:f32)->f32 {
    let close=camera.rewrite.w;
    let origin=select(camera.eye_time.xyz,camera.rewrite.xyz,close>.0);
    let radius=distance(p,origin)/max(1.,close);
    let front=smoothstep(0.,.4,camera.flux.y);
    let wave=cos(sqrt(radius+1.)*3.6-tick*2.3+vortex(p,tick));
    return mix(.59+.41*wave*wave,.9,front)/(1.+min(radius*.013,.62));
}

// Attenuate the old exposure and the spectral convolution together.
// Keeping this in projected world space avoids a mask stuck to the lens.
fn revealWeight(ndc:vec2f)->f32 {
    if camera.rewrite.w>=0. {return 1.;}
    let subject_at=camera.vp*vec4f(camera.rewrite.xyz,1.);
    if subject_at.w<=.05 {return 1.;}
    let delta=(ndc-subject_at.xy/subject_at.w)*vec2f(camera.screen.x/camera.screen.y,1.);
    return mix(.012,1.,smoothstep(.53,1.33,length(delta)));
}

fn scatter(seed:u32)->f32 {
    var x=seed*747796405u+2891336453u;
    x=((x>>((x>>28u)+4u))^x)*277803737u;
    return f32((x>>22u)^x)*2.3283064e-10;
}
struct Trace {
    @builtin(position) clip:vec4f,
    @location(0) q:vec2f,
    @location(1) light:vec3f,
    @location(2) kind:f32,
}
// A point can remember where it was even after the object it belonged to
// has ceased to exist. Scatter off the old surface in world space, then
// project through the *new* camera, with depth testing against the new set.
@vertex fn ghost(@builtin(vertex_index) i:u32,@builtin(instance_index) id:u32)->Trace {
    let sz=textureDimensions(hdr);
    let cell=vec2u(id%sz.x,id/sz.x);
    let sample=textureLoad(hdr,vec2i(cell),0);
    let uv=(vec2f(cell)+.5)/vec2f(sz);
    let cue=camera.flux;
    let r=scatter(id+u32(cue.w*19043.));
    let s=scatter(id+871191u);
    let b=max(sample.r,max(sample.g,sample.b));
    var out=Trace(vec4f(-4.,-4.,2.,1.),vec2f(0.),vec3f(0.),0.);
    if (b<.026 && r>.10) || r>.19+.49*cue.x+saturate(b)*.39 || (sample.a<.0001 && b<.47) {
        return out;
    }
    let h=camera.past*vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),1.-sample.a*sample.a,1.);
    let p=h.xyz/max(.00001,h.w);
    let rel=p-camera.source.xyz;
    let dist=length(rel);
    let t=cue.z+cue.w*11.;
    let wobble=vortex(p,t);
    let crest=tide(p,t);
    let phase=fract(r*.568+s*.87+t*.29+wobble*.35);
    let delta=clamp(cue.y*.83,0.,1.);
    let wind=vec3f(.91+.29*wobble,.52*wobble+.21*sin(p.x*2.+t),-.55*cos(p.y*.9+t))*(.26+phase*1.31);
    let flow=(wind*(.12+.88*crest)*cue.x*(.37+delta*1.7)
        +vec3f(r-.5,s-.32,r*s-.27)*phase*phase*(.09+.22*delta))*clamp(dist*.19,.2,4.6);
    // At a threshold the old triangles come apart along the ray.
    // Nearby silhouettes travel faster than the ceiling and skyline.
    var pos=p+flow-rel*(.009+.018*phase);
    let crossing=camera.source.w;
    if crossing!=0. {
        let age=1.-camera.scene.w;
        let peel=smoothstep(0.,.76,age*(.78+.57*s)+.065*wobble);
        let drift=mix(.09,.73,peel);
        let slide=peel*(.22+.24*r+.25/(1.+.17*dist));
        pos=p+flow*drift-rel*(.045+crossing*slide);
    }
    let at=camera.vp*vec4f(pos,1.);
    if at.w<=0.05 || any(abs(at.xy)>at.ww*1.32) {return out;}
    let corner=array<vec2f,6>(vec2f(-1.,-1.),vec2f(1.,-1.),vec2f(-1.,1.),
        vec2f(-1.,1.),vec2f(1.,-1.),vec2f(1.,1.))[i];
    let beam=smoothstep(.58,3.7,b);
    let flash=pow(max(0.,sin(t*3.4+19.*s+wobble)),7.);
    // Ramp ghost flares continuously across marginal highlights instead of
    // jumping from a 1 px mote straight to a full-size cross at a step edge.
    let low_flare=select(0.,smoothstep(.24,.38,b),s>.992);
    let high_flare=select(0.,smoothstep(.71,.92,b),r<.032);
    let flare=max(low_flare,high_flare);
    let scale=clamp(camera.screen.y/800.,.75,1.8);
    let radius=(.53+.91*s+beam*.46)*scale;
    let flareSize=scale*(17.+76.*flash+30.*beam)*cue.x;
    let span=mix(vec2f(radius),vec2f(flareSize,.43*flareSize),flare);
    let hue=spectral(.6*wobble+.35*p.y+.08*p.z+cue.w+.29*phase+(.04+.48*delta)*r);
    let color=(hue+vec3f(flash*.27))*(.3+.99*saturate(b)+beam*1.4)+min(sample.rgb,vec3f(2.))*.41;
    let life=smoothstep(0.,.15,phase)*(1.-smoothstep(.76,1.,phase));
    let energy=life*cue.x*revealWeight(at.xy/at.w)*(.47+1.47*crest)*(.42+1.01*s);
    out.clip=vec4f(at.xy+corner*span*at.w*2./camera.screen.xy,at.zw);
    out.q=corner;
    out.light=color*energy*(1.+flare*flash*3.8);
    out.kind=flare;
    return out;
}
@fragment fn ghostPixel(v:Trace)->@location(0) vec4f{
    let q=abs(v.q);
    if v.kind>0. {
        let line=exp(-q.x*76.-q.y*4.)+exp(-q.y*116.-q.x*4.);
        let core=exp(-length(q*vec2f(1.8,.85))*22.);
        let dot_q=q*vec2f(1.+38.*v.kind,1.+17.*v.kind);
        let dot_body=max(0.,1.-dot(dot_q,dot_q));
        return vec4f(v.light*mix(dot_body,line+core*2.,v.kind),0.);
    }
    return vec4f(v.light*max(0.,1.-dot(q,q)),0.);
}

// The light is diffracted in bands that move across the actual depth field.
// Bright surfaces leave coloured caustics on nearby silhouettes. Keep black
// areas unlit between the waves and the middle of the field easier to read.
fn refraction(image:vec3f,uv:vec2f,p:vec3f,glow:vec3f,bloom:vec3f)->vec3f {
    let cue=camera.flux;
    let t=cue.z+cue.w*11.;
    let ray=p-camera.eye_time.xyz;
    let dist=length(ray);
    let at=camera.eye_time.xyz+ray*min(1.,14./max(.01,dist));
    let wobble=vortex(at,t);
    let crest=tide(at,t);
    let phase=.52+.45*sin(wobble*4.7+at.y*.84+t*.7);
    let power=cue.x*(.39+.8*crest)*(.52+.55*phase)*revealWeight(uv*vec2f(2.,-2.)+vec2f(-1.,1.));
    let anchor=dot(uv-.5,uv-.5);
    let f=power*(.34+.66*smoothstep(.0,.07,anchor));
    let axis=vec2f(.86+.34*wobble,.19*sin(at.z*1.11+t+at.y)-.22*wobble);
    let normal=vec2f(-axis.y,axis.x);
    let scale=vec2f(camera.screen.y/camera.screen.x,1.);
    let freq=noise(floor(uv*camera.screen.xy));
    let pull=axis*(.006+.067*phase*phase+abs(wobble)*.05)*f*scale;
    let lens=uv+normal*(.004+.014*phase)*wobble*scale*f+pull*(freq-.5)*.085;
    var prismatic=vec3f(0.);
    var rays=vec3f(0.);
    let a0=(.22+.56*freq)*.1;
    var u=2.*a0-1.;
    let ang0=6.283185*(.773*a0-.035);
    var ca=cos(ang0);
    var sa=sin(ang0);
    let step_u=pull*.2;
    let step_split=step_u*2.1;
    var pos=lens+pull*u;
    var pos_split=lens+pull*(u*2.1);
    for (var j=0;j<10;j++){
        let hm=.5-.25*ca;
        let sb=sa*0.4330127;
        let sc=vec3f(.5+.5*ca,hm+sb,hm-sb);
        let sc2=sc*sc;
        let hue=sc2*sc2*sc2;
        let colour=tap(pos);
        let b=max(colour.r,max(colour.g,colour.b));
        prismatic+=hue*(colour*.55+.58*b);
        let hot=textureSampleLevel(halo,bilinear,pos_split,0.).rgb;
        let e=energy(colour);
        rays+=hue*(hot*2.6+e)*(.32+abs(u));
        let next_ca=ca*0.8843530-sa*0.4668189;
        sa=sa*0.8843530+ca*0.4668189;
        ca=next_ca;
        u+=.2;
        pos+=step_u;
        pos_split+=step_split;
    }
    let strength=saturate(power*1.48);
    let shadows=1.-smoothstep(.04,.5,max(image.x,max(image.y,image.z)));
    let refracted=mix(image,prismatic*.35,strength*mix(.69,.42,shadows));
    let scattered=(rays*.44+glow*.13+bloom*.025)*power*(.64+1.69*phase);
    let filmDye=spectral(wobble+.027*at.x+.17*t);
    let f2=freq*freq;
    let f4=f2*f2;
    let glisten=f4*f4*filmDye*strength*(.088+.79*luma(image));
    return max(vec3f(0.),refracted*(1.-strength*(.48+.38*shadows))+scattered+glisten);
}
