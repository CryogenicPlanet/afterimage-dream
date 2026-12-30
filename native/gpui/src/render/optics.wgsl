// A large bend brings out the same glass as the spectral preset. Leave
// normal play, the clear lens and the shutter's depth of field alone.
fn starLens()->f32 {
    if settings.exposure.z>0. || camera.weather.x<=0. || any(camera.screen_size.xy<vec2f(4.)) {
        return 0.;
    }
    let prism=settings.optics.x;
    let fold=smoothstep(1.,2.68,abs(camera.bend.w))*smoothstep(0.,1.,prism);
    return max(fold,smoothstep(1.,2.,prism))*smoothstep(0.,.5,settings.optics.y);
}
fn lightMass(c:vec4f)->f32 {
    let b=max(c.r,max(c.g,c.b));
    return clamp(b-.32,0.,6.)*smoothstep(.38,1.03,b)*smoothstep(.72,.98,c.a);
}

// The quarter-sized emulsion is bound as hdr for this pass. Its alpha
// contains the light in each cell. Binding 6 is the original full-size HDR.
struct Star {
    @builtin(position) clip:vec4f,
    @location(0) q:vec2f,
    @location(1) color:vec3f,
    @location(2) extent:f32,
    @location(3) power:f32,
    @location(4) tint:f32,
}
@vertex fn star(@builtin(vertex_index) i:u32,@builtin(instance_index) id:u32)->Star {
    let size=textureDimensions(hdr);
    let cell=vec2i(vec2u(id%size.x,id/size.x));
    let mass=textureLoad(hdr,cell,0).a*16.;
    var out=Star(vec4f(-2.,-2.,0.,1.),vec2f(0.),vec3f(0.),1.,0.,0.);
    if mass<.06 {return out;}
    // Hold back extended sources (sky, walls, a whole chandelier). Taper
    // the response continuously where a point straddles two or four cells.
    var sum=mass;
    for(var j=0;j<9;j++) {
        if j==4 {continue;}
        let delta=vec2i(j%3,j/3)-1;
        let p=clamp(cell+delta,vec2i(0),vec2i(size)-1);
        sum+=textureLoad(hdr,p,0).a*16.;
    }
    let sizeFalloff=1./(1.+.014*sum*sum);
    let gain=mass*sizeFalloff;
    if gain<.043 {return out;}
    // Use the exact integer footprint from soft(). Reconstructing it with
    // interpolated UVs can move a boundary by a texel during a camera pan.
    let base=cell*4;
    let center=vec2f(base)+2.;
    var moment=vec3f(0.);
    var brightest=0.;
    var source=vec3f(0.);
    for(var k=0;k<16;k++) {
        let p=base+vec2i(k%4,k/4);
        let c=textureLoad(local_glow,p,0);
        let weight=lightMass(c);
        source+=c.rgb*weight;
        brightest=max(brightest,weight);
        moment+=vec3f(vec2f(p)+.5-center,1.)*weight;
    }
    let isolation=smoothstep(.02,.143,brightest/max(1.,sum))*smoothstep(.012,.27,brightest);
    if isolation<.001 {return out;}
    let pos=center+moment.xy/max(.001,moment.z);
    let uv=pos/camera.screen_size.xy;
    let edge=min(min(uv.x,1.-uv.x),min(uv.y,1.-uv.y));
    // Keep the nearest practical lights, clues and lettering legible.
    let depth=distance(point(uv),camera.eye_time.xyz);
    let reach=smoothstep(10.,38.,depth);
    let focus=smoothstep(.7,5.7,sum)*(.6+.4*sizeFalloff)*(.18+.82*reach)*isolation;
    let peak=max(max(source.r,source.g),max(source.b,.008));
    let tint=.59+.41*source/peak;
    // A slightly tilted thin-film coating changes spectral order smoothly
    // with the angle of incidence. A camera pan sweeps the same grating
    // over the lights without rolling a new random number each frame.
    let slope=(uv-.5)*2.*vec2f(camera.screen_size.x/camera.screen_size.y,1.)/camera.screen_size.z
              +vec2f(.36,.24);
    let path=1.-inverseSqrt(1.+dot(slope,slope));
    let phase=8.9*path+.21*(source.b-source.r)/peak;
    let coherence=.5+.5*cos(6.283185*phase);
    let order=focus*(.144+.856*coherence*coherence*coherence);
    let scale=clamp(camera.screen_size.y/816.,.65,2.4);
    let lens=starLens()*settings.optics.y*smoothstep(0.,.008,edge);
    let radius=8.+57.*order;
    // One triangle encloses the diamond-shaped falloff including its tilt.
    let corner=array<vec2f,3>(vec2f(-1.,-1.),vec2f(2.,-1.),vec2f(-1.,2.))[i];
    let q=corner*(1.02*radius);
    out.clip=vec4f((pos+q*scale)/camera.screen_size.xy*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.);
    out.q=q;
    out.extent=radius;
    out.color=tint*lens*gain*(.011+.148*reach)*isolation;
    out.power=order;
    out.tint=phase*.411+.16+1.93*slope.x+1.49*slope.y;
    return out;
}

// A white diffraction core with opposing orders of blue, green and amber.
// The strongest lines stay on-axis. Weaker light rolls off around the core.
@fragment fn starPixel(s:Star)->@location(0) vec4f {
    let p=s.q+vec2f(.014,-.014)*s.q.yx;
    let q=abs(p);
    let r2=dot(q,q);
    let extent=(q.x+q.y)/s.extent;
    if extent>=1. {return vec4f(0.);}
    let fade=1.-smoothstep(.61,1.,extent);
    let spine=exp2(-q.yx*q.yx*1.51-q*.37);
    let path=(p.x-.76*p.y)/s.extent;
    let spectrum=spectral(s.tint-.68*path);
    let orders=exp2(-q.yx*q.yx*1.045/(1.+.024*q)-q*.089);
    let wing=exp2(-.18*q.y*q.y-.072*q.x);
    let crown=.54*spine.x+.47*spine.y;
    let tint=mix(vec3f(.70),spectrum,smoothstep(.5,8.,q.x+q.y));
    let stripe=(.026+1.23*tint)*(1.04*orders.x+.66*orders.y+.21*wing*s.power);
    let warmth=1./(1.+.082*r2);
    let aura=1.37*exp2(-.47*r2)+.32*warmth;
    return vec4f(s.color*(crown*(.47+.71*s.power)+stripe*(.095+2.4*s.power)+aura)*fade,0.);
}

// A cross-screen filter works on bright sources, not ordinary outlines.
// Quarter-size rays are convolved at half display resolution. The central
// image stays sharp. Diffracted light shifts with radius and wavelength.
fn hot(q:vec2f) -> vec3f {
    let t=textureSampleLevel(hdr,bilinear,q,0.);
    let peak=max(.05,max(t.x,max(t.y,t.z)));
    let radial=abs(q-.5);
    let edge=smoothstep(0.,.008,.5-max(radial.x,radial.y));
    return t.a*edge*(.56+.44*t.rgb/peak);
}

@fragment fn diffraction(v:Vertex)->@location(0) vec4f {
    let strength=settings.optics.y*(1.-starLens());
    if strength<.001 {return vec4f(0.);}
    let pixel=1./vec2f(textureDimensions(hdr));
    let scale=clamp(camera.screen_size.y/930.,.42,2.2);
    let red=settings.optics.x;
    var star=vec3f(0.);
    // Thin meridional and equatorial spikes. A slight tilt keeps them
    // distinct from the horizontal and vertical lines in the architecture.
    let h=vec2f(1.,.034)*pixel;
    let v_axis=vec2f(-.034,1.)*pixel;
    for(var i=1u;i<=14u;i++){
        let r=f32(i)*scale;
        let a=v.uv+h*r;
        let b=v.uv-h*r;
        let c=v.uv+v_axis*r*.76;
        let e=v.uv-v_axis*r*.76;
        let rain=max(vec3f(0.),vec3f(.45)+.55*cos(vec3f(-.2,1.89,3.98)+r*.81));
        let colour=mix(vec3f(1.),rain*1.95,min(1.,red*.71));
        let weight=(1.-f32(i)/15.)/(.76+r);
        star+=weight*colour*(hot(a)+hot(b)+.63*(hot(c)+hot(e)));
    }
    return vec4f(star*.086*strength,1.);
}

// A low-contrast wide red exposure surrounds the white core. Spectral
// fringes arise from that same image displaced along the local prism,
// including glints close to the centre where lens aberration goes to zero.
fn emulsion(image:vec3f,uv:vec2f,glow:vec3f,bloom:vec3f,o:vec2f,radial:f32,
            edge:f32,c:vec3f,d:vec2f,face:f32)->vec3f {
    let lens=settings.optics;
    let amount=lens.x;
    let dream=starLens();
    let focus=select(1.,.29,settings.exposure.z>0.);
    let pixel=d*clamp(camera.screen_size.y/900.,.42,2.6);
    let delta=vec2f(1.,.09)*pixel*focus*lens.x*(1.-dream);
    let direct=textureSampleLevel(spikes,bilinear,uv,0.).rgb;
    let shaft=vec3f(textureSampleLevel(spikes,bilinear,uv-delta,0.).r,direct.g,textureSampleLevel(spikes,bilinear,uv+delta,0.).b);
    let fringe=min(2.4,amount+camera.flux.x*.43);
    let offset=o*pixel*radial*(6.4+settings.exposure.y*4.7)*amount*(1.-.54*dream);
    let shift=(offset+o*edge*edge*.033)*focus;
    let displaced=vec3f(tap(uv+shift).r-c.r,0.,tap(uv-shift).b-c.b);
    var base=max(image+displaced*((.47+.36*edge)*(1.-.72*face)),vec3f(0.));
    let glint=pixel*(vec2f(2.67,.89)+o*(13.+13.*radial))*fringe*focus*(1.-.58*dream);
    let left=tap(uv-glint);
    let right=tap(uv+glint);
    // Suppress the fringe inside a broad uniform lamp, and carry a
    // cooler secondary spectrum along the steepest half of the falloff.
    let surrounds=luma(glow);
    let middle=max(vec3f(0.),vec3f(luma(energy(left)),luma(energy(c)),luma(energy(right)))-.52*surrounds);
    let smear=vec3f(luma(energy(tap(uv-1.8*glint))),
                     luma(energy(tap(uv-.49*glint))),
                     luma(energy(tap(uv+1.63*glint))));
    let a=textureSampleLevel(local_glow,bilinear,uv-glint*1.34,0.).rgb;
    let b=textureSampleLevel(local_glow,bilinear,uv,0.).rgb;
    let e=textureSampleLevel(local_glow,bilinear,uv+glint*1.34,0.).rgb;
    let colour=vec3f(a.r,b.g,e.b);
    // Add colour at the shoulder of a bright source. Subtracting the
    // common component keeps the centre white and spares flat midtones.
    let order=vec3f(luma(a),luma(b),luma(e));
    let surplus=max(vec3f(0.),order-min(order.x,min(order.y,order.z))-.29*luma(bloom));
    let split=surplus/(1.+.72*max(surplus.x,max(surplus.y,surplus.z)));
    let diffractionGain=min(fringe,1.5);
    let haloGain=smoothstep(.03,.7,max(glow.r,max(glow.b,glow.g)));
    let spread=max(vec3f(0.),smear-surrounds*.59)*(.034+.03*lens.x);
    let flare=shaft*(.96-(.36+.11*dream)*haloGain)*(1.-.86*face*dream)
        +(.166*colour+.206*middle+spread)*diffractionGain*(1.-.55*dream)
        +split*(.16*dream*diffractionGain)*(1.-.85*face);
    let red=bloom*vec3f(.35,.231,.278)*(1.-.15*dream)
        +glow*vec3f(.24,.215,.248)*(1.+.32*dream);
    // Light from the high red windows falls across the two facing carpets.
    // Fade the room grade at the doors and preserve the selected lens.
    if camera.fabric.w>0. {
        let p=camera.eye_time.xyz;
        let extent=min(min(10.2-abs(p.x),8.9-abs(p.z-.5)),camera.fabric.w+1.-p.y);
        let glass=saturate(.7*extent);
        let axis=vec2f(.92,-.37)*pixel*camera.screen_size.y*.008;
        let scarlet=textureSampleLevel(local_glow,bilinear,uv-axis,0.).rgb;
        let violet=textureSampleLevel(local_glow,bilinear,uv+axis*1.14,0.).rgb;
        let hue=vec3f(luma(scarlet),luma(glow),luma(violet));
        let velvet=max(vec3f(0.),base*vec3f(.81,.70,.72)-vec3f(.008,.005,.007));
        let lit=velvet+lens.z*(1.73*red+.38*hue*diffractionGain);
        return mix(base+lens.z*red,lit*max(.42,1.-.78*radial),glass)+flare;
    }
    return base+lens.z*red+flare;
}

fn response(light:vec3f)->vec3f {
    let strength=settings.optics.w;
    let l=max(luma(light),0.);
    let low=1.-smoothstep(.0,.21,l);
    // Lower the black point without tinting pale satin or blowing out faces.
    let deep=exp2(-strength*low*(.78+.65*(1.-smoothstep(.005,.058,l))));
    let high=1.+.24*strength*smoothstep(.10,.78,l);
    let tone=light*deep*high;
    return max(vec3f(0.),mix(vec3f(luma(tone)),tone,1.+.075*strength));
}
