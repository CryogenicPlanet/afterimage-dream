// Frozen negative. Encode the square root of the residual so the depth
// retains precision on distant windows even in a half-float attachment.
@fragment fn imprint(v:Vertex)->@location(0) vec4f{
    let size=vec2f(textureDimensions(hdr));
    let p=clamp(floor(v.uv*size),vec2f(0.),size-1.);
    let z=textureLoad(surfaces,vec2i(p),0);
    return vec4f(tap((p+.5)/size),sqrt(saturate(1.-z)));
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

// The dream finish takes a change of the world apart into its colours. Without it,
// or behind a clear lens, the room only shivers and sheds some dust.
fn prismatic()->f32 {return settings.finish.x*step(1e-4,settings.optics.x);}
// An edit is felt most where it happened, but it goes through the whole dream.
fn unmade(p:vec3f)->f32 {
    let near=upheaval(p,camera.rewrite,camera.scene.w);
    if camera.rewrite.w<0. {
        // Keep the one who was just found out in the clear.
        return mix(near,smoothstep(.6,3.2,distance(p,camera.rewrite.xyz)),prismatic());
    }
    return mix(near,max(near,.86),prismatic());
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
    let dream=prismatic();
    // Plain dust comes off bright surfaces only. In the dream everything lets go.
    let few=b<.16 || r>.014+.04*cue.x+saturate(b)*.035 || sample.a<.0001;
    let many=(b<.026 && r>.06) || r>.12+.38*cue.x+saturate(b)*.34 || (sample.a<.0001 && b<.47);
    if select(few,many,dream>0.) {return out;}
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
    let seen=camera.vp*vec4f(pos,1.);
    let at=vec4f(seen.xy-camera.jitter.xy*seen.w,seen.zw);
    if at.w<=0.05 || any(abs(at.xy)>at.ww*1.32) {return out;}
    let corner=array<vec2f,6>(vec2f(-1.,-1.),vec2f(1.,-1.),vec2f(-1.,1.),
        vec2f(-1.,1.),vec2f(1.,-1.),vec2f(1.,1.))[i];
    let beam=smoothstep(.58,3.7,b);
    let flash=pow(max(0.,sin(t*3.4+19.*s+wobble)),7.);
    // Ramp ghost flares continuously across marginal highlights instead of
    // jumping from a 1 px mote straight to a full-size cross at a step edge.
    let scale=clamp(camera.screen.y/800.,.75,1.8);
    // A point of one pixel reads as noise. Most motes are soft, and a few float
    // close to the eye, large and out of focus.
    let bokeh=mix(1.7+.9*s+4.5*pow(s,14.)+beam*.35,.72+.95*s+beam*.5,dream);
    let radius=bokeh*scale;
    // The brightest points flare into crosses, long ones while the dream comes apart.
    let star=max(select(0.,smoothstep(.24,.38,b),s>.992),select(0.,smoothstep(.71,.92,b),r<.032));
    let flare=mix(select(0.,smoothstep(.82,1.45,b),r<.008)*.45,star,dream);
    let flareSize=scale*mix(4.5+9.*flash+4.*beam,15.+72.*flash+28.*beam,dream)*cue.x;
    let span=mix(vec2f(radius),vec2f(flareSize,mix(.55,.43,dream)*flareSize),flare);
    // Motes inherit the real colour of the room surface they drifted off, warmed
    // slightly by chandelier light.
    let lum=luma(sample.rgb);
    let dust_tint=mix(min(sample.rgb,vec3f(1.8)),vec3f(1.,.82,.56)*lum,.35);
    let hue=spectral(.6*wobble+.35*p.y+.08*p.z+cue.w+.29*phase+(.22+.48*delta)*r)*vec3f(1.12,.74,1.16);
    let vapour=(hue+vec3f(flash*.27))*(.3+.99*saturate(b)+beam*1.4)+min(sample.rgb,vec3f(2.))*.41;
    let color=mix(dust_tint*(.42+.58*saturate(b)),vapour,dream);
    let life=smoothstep(0.,.18,phase)*(1.-smoothstep(.72,1.,phase));
    let bright=mix((.32+.68*crest)*(.28+.72*s)*1.6/(bokeh*bokeh),(.47+1.30*crest)*(.42+1.01*s),dream);
    let energy=life*cue.x*unmade(pos)*bright;
    out.clip=vec4f(at.xy+corner*span*at.w*2./camera.screen.xy,at.zw);
    out.q=corner;
    out.light=color*energy*(1.+flare*flash*mix(1.2,3.4,dream));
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

// The light is diffracted in bands that move across the actual depth field. Bright
// surfaces leave coloured caustics on nearby silhouettes. Keep black areas unlit
// between the waves and the middle of the field easier to read.
fn refraction(image:vec3f,uv:vec2f,p:vec3f,glow:vec3f,bloom:vec3f,face:f32)->vec3f {
    let dream=prismatic();
    let cue=camera.flux;
    let t=cue.z+cue.w*11.;
    let ray=p-camera.eye_time.xyz;
    let dist=length(ray);
    let at=camera.eye_time.xyz+ray*min(1.,14./max(.01,dist));
    let wobble=vortex(at,t);
    let crest=tide(at,t);
    let phase=.52+.45*sin(wobble*4.7+at.y*.84+t*.7);
    let power=cue.x*(.39+.8*crest)*(.52+.55*phase)*unmade(p);
    let anchor=dot(uv-.5,uv-.5);
    let f=power*(.34+.66*smoothstep(.0,.07,anchor));
    let axis=vec2f(.86+.34*wobble,.19*sin(at.z*1.11+t+at.y)-.22*wobble);
    let normal=vec2f(-axis.y,axis.x);
    let scale=vec2f(camera.screen.y/camera.screen.x,1.);
    if dream<=0. {
        // Only the air bends.
        let pull=axis*(.0025+.018*phase*phase+abs(wobble)*.014)*f*scale;
        let lens=uv+normal*(.002+.006*phase)*wobble*scale*f;
        let hot=textureSampleLevel(halo,bilinear,lens+pull*1.2,0.).rgb;
        let shadows=1.-smoothstep(.04,.45,max(image.x,max(image.y,image.z)));
        let refracted=mix(image,tap(lens+pull),saturate(power*.72)*mix(.72,.28,shadows));
        return max(vec3f(0.),refracted+(hot*.18+glow*.06+bloom*.02)*power*(.45+.55*phase));
    }
    // Sixteen wavelengths, each bent a little further along the same axis. Half a step
    // of noise joins them into one smooth spectrum.
    let grain=noise(floor(uv*camera.screen.xy)+f32(u32(camera.jitter.w)&63u)*vec2f(5.588,3.17));
    let pull=axis*(.006+.067*phase*phase+abs(wobble)*.05)*f*scale;
    let lens=uv+normal*(.004+.014*phase)*wobble*scale*f;
    var through=vec3f(0.);
    var rays=vec3f(0.);
    for(var j=0;j<16;j++) {
        let k=(f32(j)+grain)/16.;
        let u=2.*k-1.;
        let angle=6.283185*(.91*k-.12);
        let band=max(vec3f(0.),vec3f(.5)+.5*cos(vec3f(angle)-vec3f(0.,2.094,4.189)));
        let hue=band*band*band;
        let colour=tap(lens+pull*u);
        let b=max(colour.r,max(colour.g,colour.b));
        through+=hue*(colour*.55+.58*b);
        let wide=lens+pull*u*2.6;
        let hot=textureSampleLevel(halo,bilinear,wide,0.).rgb*2.2+textureSampleLevel(glow_blur,bilinear,wide,0.).rgb;
        rays+=hue*(max(hot.r,max(hot.g,hot.b))*.6+hot*.4+energy(colour))*(.32+abs(u));
    }
    let strength=saturate(power*1.48)*(1.-.45*face);
    let shadows=1.-smoothstep(.04,.5,max(image.x,max(image.y,image.z)));
    // Together the sixteen are white again.
    let refracted=mix(image,through*vec3f(.200,.173,.198),strength*mix(.69,.42,shadows));
    // White lace and a chandelier would add up to a white screen. Past a point more
    // light only gets more colourful.
    var spill=(rays*.80+glow*.10)*power*(.64+1.69*phase);
    let most=max(spill.r,max(spill.g,spill.b));
    let least=min(spill.r,min(spill.g,spill.b));
    spill=max(vec3f(0.),spill-.66*least)/(1.+.50*most);
    let dye=spectral(wobble+.027*at.x+.17*t);
    let glint=pow(grain,8.);
    let glisten=glint*dye*strength*(.05+.60*luma(image));
    return max(vec3f(0.),refracted*(1.-strength*(.22+.24*shadows))+spill+glisten);
}
