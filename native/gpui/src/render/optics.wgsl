// The glass of the finish: lateral dispersion, rainbows around lamps, a prism at
// the rim, iris starbursts, anamorphic streaks and mirrored element ghosts.
// `optics.x` is how strongly it splits colours. `dispersion` in mod.rs sets it from
// the scene's lens and the state of the dream. Zero cost when prism and stars are 0.
fn starLens()->f32 {
    if settings.exposure.z>0. || camera.weather.x<=0. || any(camera.screen.xy<vec2f(4.)) {
        return 0.;
    }
    return clamp(settings.optics.y,0.,3.);
}

// Only truly bright emitters (bulbs, candle flames, fire, sharp pinpoints)
// trigger iris starbursts and anamorphic streaks. White cloth stays clean.
fn lightMass(c:vec4f)->f32 {
    let b=max(c.r,max(c.g,c.b));
    let excess=max(0.,b-1.85);
    return (excess/(1.+.24*excess))*smoothstep(1.85,4.1,b)*smoothstep(.72,.98,c.a);
}

// The rim of the picture bends inwards, which also leaves room for the colours to
// spread. The middle keeps its own pixels, so it stays as sharp as it was drawn.
fn lens_warp(uv:vec2f)->vec2f {
    var o=uv-.5;
    if alfa()>0. {o=alfa_barrel(o);}
    if settings.optics.x<=0. {return select(uv,vec2f(.5)+o,alfa()>0.);}
    let r=length(o*vec2f(camera.screen.x/max(1.,camera.screen.y),1.));
    let bend=smoothstep(.22,1.05,r);
    return vec2f(.5)+o*(1.-.004*min(settings.optics.x,4.)*bend*bend);
}

// Nothing splits in the middle of the picture, where one looks, a few pixels at the
// shoulders of the room and most at the rim. While the room is rewritten even the
// middle comes apart for a moment.
fn rim(r:f32)->f32 {
    return max(pow(saturate((r-.09)/.93),1.3),.26*min(camera.flux.x,1.)*smoothstep(0.,.10,r));
}
// Green carries the detail of a picture, so it stays where it is and stays sharp.
// Red and blue leave it on either side, red on the outside, as at the edge of a
// simple lens. Four taps for each, so the edge of a lamp has no steps.
fn dispersed(uv:vec2f,shift:vec2f,green:f32)->vec3f {
    var red=0.; var blue=0.;
    for(var i=0;i<4;i++) {
        let at=shift*(.58+.18*f32(i));
        let w=select(.20,.30,i==1||i==2);
        red+=w*tap(uv+at).r;
        blue+=w*tap(uv-at).b;
    }
    return vec3f(red,green,blue);
}
// The quarter-sized emulsion is bound as hdr for this pass; its alpha holds
// the thresholded emitter mass. Binding 6 (local_glow) is the full-size HDR.
struct Star {
    @builtin(position) clip:vec4f,
    @location(0) q:vec2f,
    @location(1) color:vec3f,
    @location(2) extent:f32,
    @location(3) power:f32,
    @location(4) dispersion:f32,
}

@vertex fn star(@builtin(vertex_index) i:u32,@builtin(instance_index) id:u32)->Star {
    var out=Star(vec4f(-2.,-2.,0.,1.),vec2f(0.),vec3f(0.),1.,0.,0.);
    let star_gain=starLens();
    if star_gain<=0. {return out;}
    let lim=vec2i(textureDimensions(hdr))-1;
    // Two neighbours are never both a peak, so one instance looks after four cells.
    let across=u32(lim.x)/2u+1u;
    let block=vec2i(vec2u(id%across,id/across))*2;
    var cell=block;
    var mass_raw=0.;
    for(var k=0;k<4;k++) {
        let at=min(block+vec2i(k&1,k>>1),lim);
        let mass=textureLoad(hdr,at,0).a;
        if mass>mass_raw {cell=at; mass_raw=mass;}
    }
    if mass_raw<.015 {return out;}
    // Non-maximum suppression across the 3x3 neighbourhood keeps one clean,
    // centroid-locked iris starburst per point emitter instead of overlapping blobs.
    let cx0=max(cell.x-1,0); let cx1=min(cell.x+1,lim.x);
    let cy0=max(cell.y-1,0); let cy1=min(cell.y+1,lim.y);
    let n00=textureLoad(hdr,vec2i(cx0,cy0),0).a;
    let n10=textureLoad(hdr,vec2i(cell.x,cy0),0).a;
    let n20=textureLoad(hdr,vec2i(cx1,cy0),0).a;
    let n01=textureLoad(hdr,vec2i(cx0,cell.y),0).a;
    let n21=textureLoad(hdr,vec2i(cx1,cell.y),0).a;
    let n02=textureLoad(hdr,vec2i(cx0,cy1),0).a;
    let n12=textureLoad(hdr,vec2i(cell.x,cy1),0).a;
    let n22=textureLoad(hdr,vec2i(cx1,cy1),0).a;
    if (cell.x>0 && n01>=mass_raw) || (cell.y>0 && n10>=mass_raw)
        || (cell.x>0 && cell.y>0 && n00>=mass_raw)
        || (cell.x<lim.x && cell.y>0 && n20>=mass_raw)
        || (cell.x<lim.x && n21>mass_raw) || (cell.y<lim.y && n12>mass_raw)
        || (cell.x>0 && cell.y<lim.y && n02>mass_raw)
        || (cell.x<lim.x && cell.y<lim.y && n22>mass_raw) {
        return out;
    }
    let sum_raw=mass_raw+n00+n10+n20+n01+n21+n02+n12+n22;
    let mass=mass_raw*16.;
    let sum=sum_raw*16.;
    // Suppress extended bright sheets (walls, sky, large frosted glass) while
    // passing bulbs, candle flames, fire cores and sharp metallic glints.
    let size_falloff=1./(1.+.00075*sum*sum);
    // The edge of a lit panel has a brightest cell every few pixels, and each would
    // get a star. A lamp has nothing as bright a little way off.
    var around=0.;
    for(var k=0;k<8;k++) {
        let at=vec2f(cell)+3.5*cos(vec2f(f32(k)*.7853982)+vec2f(0.,1.5707963));
        around+=textureLoad(hdr,clamp(vec2i(round(at)),vec2i(0),lim),0).a;
    }
    let gain=mass*size_falloff/(1.+pow(1.6*around/mass_raw,2.));
    if gain<.10 {return out;}
    let base=cell*4;
    let center=vec2f(base)+2.;
    var moment=vec3f(0.);
    var brightest=0.;
    var source=vec3f(0.);
    for(var k=0;k<16;k++) {
        let ox=k&3;
        let oy=k>>2;
        let c=textureLoad(local_glow,base+vec2i(ox,oy),0);
        let weight=lightMass(c);
        source+=c.rgb*weight;
        brightest=max(brightest,weight);
        moment+=vec3f(f32(ox)-1.5,f32(oy)-1.5,1.)*weight;
    }
    let isolation=smoothstep(.012,.095,brightest/max(.5,sum))*smoothstep(.08,.42,brightest);
    if isolation<.002 {return out;}
    let pos=center+moment.xy/max(.001,moment.z);
    let uv=pos/camera.screen.xy;
    let edge=min(min(uv.x,1.-uv.x),min(uv.y,1.-uv.y));
    let margin=smoothstep(0.,.012,edge);
    if margin<=0. {return out;}
    let peak=max(max(source.r,source.g),max(source.b,.008));
    let tint=mix(vec3f(1.),source/peak,.72);
    let power=saturate(log2(1.+gain*1.35)*.28)*isolation;
    let scale=clamp(camera.screen.y/1080.,.55,2.4);
    let radius=clamp(16.+40.*power,16.,58.);
    // Equilateral triangle circumscribing the starburst disk of radius `radius`.
    let corner=array<vec2f,3>(
        vec2f(0.,2.),
        vec2f(-1.7320508,-1.),
        vec2f(1.7320508,-1.))[i];
    let p_corner=corner*radius;
    out.clip=vec4f((pos+p_corner*scale)/camera.screen.xy*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.);
    out.q=p_corner;
    out.extent=1./radius;
    out.color=tint*min(star_gain,2.4)*margin*isolation*(.085+.255*power);
    out.power=power;
    out.dispersion=clamp(settings.optics.x*.5,0.,1.2);
    return out;
}

// Six-blade cinema iris diffraction: 3 blade-edge axes at 60 degree intervals
// rotated off vertical/horizontal, a subtle hexagonal aperture Airy core, and
// delicate Fraunhofer wavelength scaling (red slightly longer than blue).
@fragment fn starPixel(s:Star)->@location(0) vec4f {
    let p=s.q;
    let r=length(p);
    let extent=r*s.extent;
    if extent>=1. {discard;}
    let fade=1.-smoothstep(.58,1.,extent);
    let u0=vec2f(.9702957,.2419219);
    let u1=vec2f(.2756374,.9612617);
    let u2=vec2f(-.6946584,.7193398);
    let inv_len=s.extent*2.95;
    let disp_wave=s.dispersion;
    var rays=vec3f(0.);
    for(var k=0;k<3;k++) {
        let axis=select(select(u2,u1,k==1),u0,k==0);
        let along=abs(dot(p,axis));
        let perp=abs(dot(p,vec2f(-axis.y,axis.x)));
        let half_w=.68+.018*along;
        let line=exp2(-2.05*(perp*perp)/(half_w*half_w));
        let decay=exp(-along*inv_len*vec3f(.87,1.,1.16))/(1.+.050*along);
        let shimmer=1.+.14*disp_wave*cos(along*vec3f(.28,.34,.42)+vec3f(0.,1.3,2.6));
        // Towards its tip a ray ends in its own spectrum, violet first and red last.
        let order=vec3f(.56,.44,.32)-along*s.extent;
        let tip=exp2(-110.*order*order)*(.34*disp_wave)*exp(-.012*along);
        rays+=line*(decay*mix(vec3f(1.),shimmer,smoothstep(2.5,14.,along))+tip);
    }
    // Hexagonal aperture core aligned to the 6 straight iris blades whose edges
    // cast the 6 rays perpendicular to them.
    let hex_d=max(abs(dot(p,u0)),max(abs(dot(p,u1)),abs(dot(p,u2))));
    let core=.40*exp2(-.19*hex_d*hex_d)+.05*exp2(-.45*(hex_d-4.)*(hex_d-4.));
    let energy=rays*(.56+.62*s.power)+vec3f(core);
    return vec4f(s.color*energy*fade,0.);
}

// Eleven wavelengths from red to violet. Each column adds up to 1.
const SPECTRUM=array<vec3f,11>(
    vec3f(.136,0.,0.),vec3f(.277,.003,0.),vec3f(.312,.021,0.),vec3f(.194,.094,0.),
    vec3f(.067,.228,.001),vec3f(.014,.308,.014),vec3f(.001,.228,.067),
    vec3f(0.,.094,.194),vec3f(0.,.021,.312),vec3f(0.,.003,.277),vec3f(0.,0.,.136));
// Spreads lamps, flames and glints over their spectrum. Mostly white light goes in,
// so a rainbow comes out.
fn rainbow(uv:vec2f,shift:vec2f)->vec3f {
    var sum=vec3f(0.);
    for(var i=0;i<11;i++) {
        let light=textureSampleLevel(hdr,bilinear,uv+shift*(f32(i)*.2-1.),0.).rgb;
        sum+=mix(light,vec3f(max(light.r,max(light.g,light.b))),.55)*SPECTRUM[i];
    }
    return sum;
}

// A cut crystal held to the edge of the lens. Its facets repeat the lamps, each a
// little further along and further apart in colour. Only light is repeated: a
// second copy of a guest would read as a mistake.
fn prism_rim(uv:vec2f,q:vec2f,aspect:f32,amount:f32)->vec3f {
    // The cut is canted 18 degrees off the vertical, like a filter turned by hand.
    let axis=vec2f(.9510565,-.3090170);
    let s=dot(q,axis);
    let mask=smoothstep(.40,.86,abs(s))*min(amount*.5,1.4);
    if mask<=.001 {return vec3f(0.);}
    let along=vec2f(axis.x/aspect,axis.y)*sign(s);
    return (rainbow(uv-along*.085,along*.014)
        +.6*rainbow(uv-along*.165,along*.026))*mask;
}

// The light that the glass throws off its lamps: spectra, the crystal at the rim and
// cylindrical anamorphic streaks. Runs at half resolution over the quarter-size
// thresholded emitter map (diffusion[0]) before starPixel adds iris starbursts.
// Compactness check keeps walls, sky and white fabric clean.
fn streak_tap(q:vec2f,pixel:vec2f,interior:bool)->vec3f {
    let t=textureSampleLevel(hdr,bilinear,q,0.);
    if t.a<.015 {return vec3f(0.);}
    var w=t.a;
    if !interior {
        let radial=abs(q-.5);
        w*=smoothstep(0.,.012,.5-max(radial.x,radial.y));
    }
    // Reject vertically tall bright sheets (walls, clouds, big windows) while
    // passing point bulbs, candle flames, fire tongues and sharp specular hits.
    let up=textureSampleLevel(hdr,bilinear,q+vec2f(0.,pixel.y*3.2),0.).a;
    let dn=textureSampleLevel(hdr,bilinear,q-vec2f(0.,pixel.y*3.2),0.).a;
    let compact=1./(1.+.32*(up+dn));
    let peak=max(.05,max(t.x,max(t.y,t.z)));
    let tint=mix(vec3f(1.),t.rgb/peak,.58);
    return tint*(w*compact);
}

@fragment fn diffraction(v:Vertex)->@location(0) vec4f {
    let amount=settings.optics.x;
    var light=vec3f(0.);
    if amount>0. {
        let aspect=camera.screen.x/max(1.,camera.screen.y);
        let q=(v.uv-.5)*vec2f(aspect,1.);
        let throw_px=q*inverseSqrt(max(1e-8,dot(q,q)))/camera.screen.xy
            *(clamp(camera.screen.y/1080.,.55,2.4)*(9.+20.*rim(length(q)))*min(sqrt(amount),1.5));
        light=rainbow(v.uv,-throw_px)*(.42*min(amount,2.5))+prism_rim(v.uv,q,aspect,amount);
        light*=select(1.,.32,settings.exposure.z>0.);
    }
    let strength=starLens();
    if strength<.001 {return vec4f(light,1.);}
    let pixel=1./vec2f(textureDimensions(hdr));
    let scale=clamp(camera.screen.y/1080.,.55,2.2);
    // Constant 1.35-texel stride stays inside the bilinear footprint of a
    // 1-texel point source so long anamorphic streaks never break into beads.
    let h_dir=vec2f(1.,.0085)*pixel*(scale*1.35);
    let coating=clamp(settings.optics.x*.42,.12,.82);
    let margin=vec2f(.012)+abs(h_dir)*22.;
    let interior=all(v.uv>margin) && all(v.uv<vec2f(1.)-margin);
    var streak=vec3f(0.);
    streak+=streak_tap(v.uv,pixel,interior)*.24;
    for(var i=1u;i<=22u;i++) {
        let fi=f32(i);
        let u=fi/22.;
        let off=h_dir*fi;
        let pair=streak_tap(v.uv-off,pixel,interior)+streak_tap(v.uv+off,pixel,interior);
        if max(pair.r,max(pair.g,pair.b))>0. {
            let falloff=exp(-u*4.6)+.25*exp(-u*1.45);
            let coat_hue=mix(vec3f(1.),vec3f(.44,.76,1.34),coating*smoothstep(.08,.62,u));
            streak+=pair*coat_hue*falloff;
        }
    }
    return vec4f(light+streak*(.056*min(strength,2.2)),1.);
}

// Multi-coated internal element ghosts mirrored cleanly through the optical
// centre from the already-thresholded blurred emitter buffers (glow_blur/halo).
fn ghost_tap(p_uv:vec2f,disp:vec2f,wide:bool)->vec3f {
    let border=smoothstep(0.,.065,min(min(p_uv.x,1.-p_uv.x),min(p_uv.y,1.-p_uv.y)));
    if border<=0. {return vec3f(0.);}
    var g=vec3f(0.);
    if wide {
        g=vec3f(
            textureSampleLevel(halo,bilinear,p_uv-disp,0.).r,
            textureSampleLevel(halo,bilinear,p_uv,0.).g,
            textureSampleLevel(halo,bilinear,p_uv+disp,0.).b);
    } else {
        g=vec3f(
            textureSampleLevel(glow_blur,bilinear,p_uv-disp,0.).r,
            textureSampleLevel(glow_blur,bilinear,p_uv,0.).g,
            textureSampleLevel(glow_blur,bilinear,p_uv+disp,0.).b);
    }
    let peak=max(g.r,max(g.g,g.b));
    let gate=smoothstep(.07,.38,peak)/(1.+.58*peak);
    return g*gate*border;
}

fn lens_ghosts(o:vec2f,strength:f32)->vec3f {
    if strength<=0. {return vec3f(0.);}
    let d_dir=o*clamp(settings.optics.x*.5,.25,1.1);
    let g1=ghost_tap(vec2f(.5)-o*.56,d_dir*.018,false)*vec3f(.44,.94,1.08);
    let g2=ghost_tap(vec2f(.5)-o*1.16,d_dir*.030,true)*vec3f(1.12,.72,.52)*.82;
    let g3=ghost_tap(vec2f(.5)-o*.27,d_dir*.010,false)*vec3f(.68,.56,1.14)*.58;
    let g4=ghost_tap(vec2f(.5)-o*.86,d_dir*.022,true)*vec3f(.78,1.04,.78)*.52;
    let barrel_fade=1.-.34*saturate(dot(o,o)*2.2);
    return (g1+g2+g3+g4)*(.082*strength*barrel_fade);
}

// Everything the glass and the film do to light, in the order it passes them.
fn emulsion(image:vec3f,uv:vec2f,glow:vec3f,haloed:vec3f,o:vec2f,radial:f32,
            edge:f32,c:vec3f,d:vec2f,face:f32,stars_on:f32,blurred:f32)->vec3f {
    let lens=settings.optics;
    let amount=lens.x;
    let focus=select(1.,.32,settings.exposure.z>0.);
    let aspect=camera.screen.x/max(1.,camera.screen.y);
    let q=o*vec2f(aspect,1.);
    let r=length(q);
    var base=max(image,vec3f(0.));
    var flare=vec3f(0.);

    // 1. Lateral dispersion.
    if amount>0. {
        let away=q*inverseSqrt(max(1e-8,dot(q,q)));
        let step_px=d*clamp(camera.screen.y/1080.,.55,2.4);
        let shift=away*step_px*(5.5*pow(amount,.8)*rim(r)*focus)+o*(edge*edge*.029*focus);
        // The sharp picture's fringes would draw outlines on a blurred one.
        base=max(base+(dispersed(uv,-shift,c.g)-c)*((1.-.5*face)*(1.-blurred)),vec3f(0.));
    }

    // 2. Spectra of the lamps, iris starbursts and cobalt-coated anamorphic streaks.
    if amount>0. || stars_on>0. {
        let direct=textureSampleLevel(spikes,bilinear,uv,0.).rgb;
        let halo_damp=smoothstep(.08,.95,max(glow.r,max(glow.g,glow.b)));
        flare+=direct*(1.-.22*halo_damp)*(1.-.62*face);
    }

    // 3. Faint internal element ghosts mirrored cleanly through the centre.
    let ghost_strength=clamp(amount*.45+stars_on*.28,0.,1.35)*focus*(1.-.68*face);
    if ghost_strength>0. {
        flare+=lens_ghosts(o,ghost_strength);
    }

    // 4. Emulsion bloom and 35mm dual-band crimson-amber halation.
    // The glass spreads red further out than blue, so a lamp far from the middle
    // has a warm rim on one side and a violet one on the other.
    var bloom=haloed;
    if amount>0. {
        let spread=o*(.016+.075*radial)*amount;
        bloom.r=textureSampleLevel(halo,bilinear,uv-spread,0.).r;
        bloom.b=textureSampleLevel(halo,bilinear,uv+spread,0.).b;
        // The glass has a thin coating. Its hue follows the brightness of the glow, so
        // each lamp stands in faint rings of gold, rose, violet and teal.
        let film=.5+.5*cos(6.2831853*(.30*log2(luma(bloom)+.004)+.4*r+vec3f(0.,.33,.67)));
        bloom*=mix(vec3f(1.),2.3*film,min(.32+.16*amount,.85)*(1.-face));
    }
    var red=bloom*vec3f(.35,.231,.278)+glow*vec3f(.24,.215,.248);
    if is_ultra() {
        let hot_g=max(glow.r,max(glow.g,glow.b));
        let hot_b=max(bloom.r,max(bloom.g,bloom.b));
        let hal_tight=smoothstep(.42,1.85,hot_g)*glow*vec3f(.24,.044,.013);
        let hal_wide=smoothstep(.28,1.45,hot_b)*bloom*vec3f(.16,.058,.015);
        red+=(hal_tight+hal_wide)*(1.-.85*face);
    }
    // Light from the high red windows falls across the two facing carpets.
    // Fade the room grade at the doors and preserve the selected lens.
    if camera.fabric.w>0. {
        let p=camera.eye_time.xyz;
        let extent=min(min(10.2-abs(p.x),8.9-abs(p.z-.5)),camera.fabric.w+1.-p.y);
        let glass=saturate(.7*extent);
        if glass>0. {
            let velvet=max(vec3f(0.),base*vec3f(.81,.70,.72)-vec3f(.008,.005,.007));
            let lit=velvet+lens.z*(1.73*red);
            return mix(base+lens.z*red,lit*max(.42,1.-.78*radial),glass)+flare;
        }
    }
    return base+lens.z*red+flare;
}

fn response(light:vec3f)->vec3f {
    let strength=settings.optics.w;
    let l_raw=luma(light);
    let l=max(l_raw,0.);
    let low=1.-smoothstep(.0,.21,l);
    // Lower the black point without tinting pale satin or blowing out faces.
    let deep=exp2(-strength*low*(.20+.16*(1.-smoothstep(.005,.058,l))));
    let high=1.+.24*strength*smoothstep(.10,.78,l);
    let scale=deep*high;
    let tone=light*scale;
    return max(vec3f(0.),mix(vec3f(l_raw*scale),tone,1.+.075*strength));
}
