// A large bend brings out the same glass as the spectral preset. Leave
// normal play, the clear lens and the shutter's depth of field alone.
fn starLens()->f32 {
    if settings.exposure.z>0. || camera.weather.x<=0. || any(camera.screen.xy<vec2f(4.)) {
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
    let mass_raw=textureLoad(hdr,cell,0).a;
    var out=Star(vec4f(-2.,-2.,0.,1.),vec2f(0.),vec3f(0.),1.,0.,0.);
    if mass_raw<.00375 {return out;}
    // Hold back extended sources (sky, walls, a whole chandelier). Taper
    // the response continuously where a point straddles two or four cells.
    let lim=vec2i(size)-1;
    let cx0=max(cell.x-1,0); let cx1=min(cell.x+1,lim.x);
    let cy0=max(cell.y-1,0); let cy1=min(cell.y+1,lim.y);
    let sum_raw=mass_raw
        +textureLoad(hdr,vec2i(cx0,cy0),0).a+textureLoad(hdr,vec2i(cell.x,cy0),0).a+textureLoad(hdr,vec2i(cx1,cy0),0).a
        +textureLoad(hdr,vec2i(cx0,cell.y),0).a+textureLoad(hdr,vec2i(cx1,cell.y),0).a
        +textureLoad(hdr,vec2i(cx0,cy1),0).a+textureLoad(hdr,vec2i(cell.x,cy1),0).a+textureLoad(hdr,vec2i(cx1,cy1),0).a;
    let mass=mass_raw*16.;
    let sum=sum_raw*16.;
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
        let ox=k&3;
        let oy=k>>2;
        let c=textureLoad(local_glow,base+vec2i(ox,oy),0);
        let weight=lightMass(c);
        source+=c.rgb*weight;
        brightest=max(brightest,weight);
        moment+=vec3f(f32(ox)-1.5,f32(oy)-1.5,1.)*weight;
    }
    let isolation=smoothstep(.02,.143,brightest/max(1.,sum))*smoothstep(.012,.27,brightest);
    if isolation<.001 {return out;}
    let pos=center+moment.xy/max(.001,moment.z);
    let uv=pos/camera.screen.xy;
    let edge=min(min(uv.x,1.-uv.x),min(uv.y,1.-uv.y));
    let lens=starLens()*settings.optics.y*smoothstep(0.,.008,edge);
    if lens<=0. {return out;}
    // Keep the nearest practical lights, clues and lettering legible.
    let depth=distance(point(uv),camera.eye_time.xyz);
    let reach=smoothstep(10.,38.,depth);
    let focus=smoothstep(.7,5.7,sum)*(.6+.4*sizeFalloff)*(.18+.82*reach)*isolation;
    let peak=max(max(source.r,source.g),max(source.b,.008));
    let tint=.59+.41*source/peak;
    // A slightly tilted thin-film coating changes spectral order smoothly
    // with the angle of incidence. A camera pan sweeps the same grating
    // over the lights without rolling a new random number each frame.
    let slope=(uv-.5)*2.*vec2f(camera.screen.x/camera.screen.y,1.)/camera.screen.z
              +vec2f(.36,.24);
    let path=1.-inverseSqrt(1.+dot(slope,slope));
    let phase=8.9*path+.21*(source.b-source.r)/peak;
    let coherence=.5+.5*cos(6.283185*phase);
    let order=focus*(.144+.856*coherence*coherence*coherence);
    let scale=clamp(camera.screen.y/816.,.65,2.4);
    let radius=8.+57.*order;
    // Minimum-area triangle enclosing the tilted diamond |p.x|+|p.y| < radius.
    // Apply the inverse tilt to the screen corner so out.q already carries p.
    let corner=array<vec2f,3>(vec2f(-1.,-2.),vec2f(1.,0.),vec2f(-1.,2.))[i];
    let p_corner=corner*(1.006*radius);
    let q_corner=(p_corner+vec2f(-.014,.014)*p_corner.yx)*(1./1.000196);
    out.clip=vec4f((pos+q_corner*scale)/camera.screen.xy*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.);
    out.q=p_corner;
    out.extent=1./radius;
    out.color=tint*lens*gain*(.011+.148*reach)*isolation;
    out.power=order;
    out.tint=phase*.411+.16+1.93*slope.x+1.49*slope.y;
    return out;
}

// A white diffraction core with opposing orders of blue, green and amber.
// The strongest lines stay on-axis. Weaker light rolls off around the core.
@fragment fn starPixel(s:Star)->@location(0) vec4f {
    let p=s.q;
    let q=abs(p);
    let sum_q=q.x+q.y;
    let extent=sum_q*s.extent;
    if extent>=1. {discard;}
    let r2=dot(q,q);
    let fade=1.-smoothstep(.61,1.,extent);
    let warmth=1./(1.+.082*r2);
    // Far off-axis inside the diamond, spine/orders/wing/core-aura are all < 1e-6.
    if q.x>7.5 && q.y>10.5 {
        return vec4f(s.color*(.32*warmth*fade),0.);
    }
    let spine=exp2(-q.yx*q.yx*1.51-q*.37);
    let orders=exp2(-q.yx*q.yx*1.045/(1.+.024*q)-q*.089);
    let wing=exp2(-.18*q.y*q.y-.072*q.x);
    let crown=.54*spine.x+.47*spine.y;
    let band=1.04*orders.x+.66*orders.y+.21*wing*s.power;
    var stripe=vec3f(0.);
    if band>1e-6 {
        let path=(p.x-.76*p.y)*s.extent;
        let spectrum=spectral(s.tint-.68*path);
        let tint=mix(vec3f(.70),spectrum,smoothstep(.5,8.,sum_q));
        stripe=(.026+1.23*tint)*band;
    }
    let aura=1.37*exp2(-.47*r2)+.32*warmth;
    return vec4f(s.color*(crown*(.47+.71*s.power)+stripe*(.095+2.4*s.power)+aura)*fade,0.);
}

// A cross-screen filter works on bright sources, not ordinary outlines.
// Quarter-size rays are convolved at half display resolution. The central
// image stays sharp. Diffracted light shifts with radius and wavelength.
fn hot_sample(t:vec4f,q:vec2f,interior:bool) -> vec3f {
    if t.a<=0. {return vec3f(0.);}
    let peak=max(.05,max(t.x,max(t.y,t.z)));
    var w=t.a;
    if !interior {
        let radial=abs(q-.5);
        w*=smoothstep(0.,.008,.5-max(radial.x,radial.y));
    }
    return w*(.56+.44*t.rgb/peak);
}

@fragment fn diffraction(v:Vertex)->@location(0) vec4f {
    let strength=settings.optics.y*(1.-starLens());
    if strength<.001 {return vec4f(0.);}
    let pixel=1./vec2f(textureDimensions(hdr));
    let scale=clamp(camera.screen.y/930.,.42,2.2);
    let red_mix=min(1.,settings.optics.x*.71);
    let colour_base=vec3f(1.-red_mix);
    let colour_scale=1.95*red_mix;
    var star=vec3f(0.);
    // Thin meridional and equatorial spikes. A slight tilt keeps them
    // distinct from the horizontal and vertical lines in the architecture.
    let h_step=vec2f(1.,.034)*pixel*scale;
    let v_step=vec2f(-.034,1.)*pixel*(scale*.76);
    let margin=vec2f(.008)+14.*(abs(h_step)+abs(v_step));
    let interior=all(v.uv>margin) && all(v.uv<vec2f(1.)-margin);
    let da=.81*scale;
    let step_c=cos(da);
    let step_s=sin(da);
    var ca=cos(da-.2);
    var sa=sin(da-.2);
    var a=v.uv+h_step;
    var b=v.uv-h_step;
    var c=v.uv+v_step;
    var e=v.uv-v_step;
    var r=scale;
    for(var i=1u;i<=14u;i++){
        let ta=textureSampleLevel(hdr,bilinear,a,0.);
        let tb=textureSampleLevel(hdr,bilinear,b,0.);
        let tc=textureSampleLevel(hdr,bilinear,c,0.);
        let te=textureSampleLevel(hdr,bilinear,e,0.);
        if ta.a+tb.a+tc.a+te.a>0. {
            let cos3=vec3f(ca,
                -0.4961889*ca-0.8682146*sa,
                -0.5075931*ca+0.8615969*sa);
            let rain=max(vec3f(0.),vec3f(.45)+.55*cos3);
            let colour=colour_base+colour_scale*rain;
            let weight=f32(15u-i)/(.76+r);
            let energy_sum=hot_sample(ta,a,interior)+hot_sample(tb,b,interior)
                +.63*(hot_sample(tc,c,interior)+hot_sample(te,e,interior));
            star+=weight*colour*energy_sum;
        }
        let next_ca=ca*step_c-sa*step_s;
        sa=sa*step_c+ca*step_s;
        ca=next_ca;
        a+=h_step; b-=h_step; c+=v_step; e-=v_step;
        r+=scale;
    }
    return vec4f(star*(.086/15.)*strength,1.);
}

// A low-contrast wide red exposure surrounds the white core. Spectral
// fringes arise from that same image displaced along the local prism,
// including glints close to the centre where lens aberration goes to zero.
fn emulsion(image:vec3f,uv:vec2f,glow:vec3f,glow_center:vec3f,bloom:vec3f,o:vec2f,radial:f32,
            edge:f32,c:vec3f,d:vec2f,face:f32,dream:f32)->vec3f {
    let lens=settings.optics;
    let amount=lens.x;
    let focus=select(1.,.29,settings.exposure.z>0.);
    let pixel=d*clamp(camera.screen.y/900.,.42,2.6);
    var shaft=vec3f(0.);
    if lens.y>0. {
        let direct=textureSampleLevel(spikes,bilinear,uv,0.).rgb;
        let delta_scale=focus*amount*(1.-dream);
        if delta_scale>0. {
            let delta=vec2f(1.,.09)*pixel*delta_scale;
            shaft=vec3f(textureSampleLevel(spikes,bilinear,uv-delta,0.).r,direct.g,textureSampleLevel(spikes,bilinear,uv+delta,0.).b);
        } else {
            shaft=direct;
        }
    }
    let fringe=min(2.4,amount+camera.flux.x*.43);
    var base=max(image,vec3f(0.));
    if amount>0. || edge!=0. {
        let offset=o*pixel*radial*(6.4+settings.exposure.y*4.7)*amount*(1.-.54*dream);
        let shift=(offset+o*edge*edge*.029*min(1.,settings.optics.x))*focus;
        let displaced=vec3f(tap(uv+shift).r-c.r,0.,tap(uv-shift).b-c.b);
        base=max(image+displaced*((.47+.36*edge)*(1.-.72*face)),vec3f(0.));
    }
    let diffractionGain=min(fringe,1.5);
    let haloGain=smoothstep(.03,.7,max(glow.r,max(glow.b,glow.g)));
    var flare=shaft*(.96-(.36+.11*dream)*haloGain)*(1.-.86*face*dream);
    if diffractionGain>0. {
        let glint=pixel*(vec2f(2.67,.89)+o*(13.+13.*radial))*fringe*focus*(1.-.58*dream);
        let left=tap(uv-glint);
        let right=tap(uv+glint);
        // Suppress the fringe inside a broad uniform lamp, and carry a
        // cooler secondary spectrum along the steepest half of the falloff.
        let surrounds=luma(glow);
        let middle=max(vec3f(0.),vec3f(luma_energy(left),luma_energy(c),luma_energy(right))-.52*surrounds);
        let smear=vec3f(luma_energy(tap(uv-1.8*glint)),
                         luma_energy(tap(uv-.49*glint)),
                         luma_energy(tap(uv+1.63*glint)));
        let a=textureSampleLevel(local_glow,bilinear,uv-glint*1.34,0.).rgb;
        let b=glow_center;
        let e=textureSampleLevel(local_glow,bilinear,uv+glint*1.34,0.).rgb;
        let colour=vec3f(a.r,b.g,e.b);
        let spread=max(vec3f(0.),smear-surrounds*.59)*(.034+.03*lens.x);
        flare+=(.166*colour+.206*middle+spread)*diffractionGain*(1.-.55*dream);
        if dream>0. {
            // Add colour at the shoulder of a bright source. Subtracting the
            // common component keeps the centre white and spares flat midtones.
            let order=vec3f(luma(a),luma(b),luma(e));
            let surplus=max(vec3f(0.),order-min(order.x,min(order.y,order.z))-.29*luma(bloom));
            let split=surplus/(1.+.72*max(surplus.x,max(surplus.y,surplus.z)));
            flare+=split*(.16*dream*diffractionGain)*(1.-.85*face);
        }
    }
    var red=bloom*vec3f(.35,.231,.278)*(1.-.15*dream)
        +glow*vec3f(.24,.215,.248)*(1.+.32*dream);
    if is_ultra() && dream<.5 {
        // 35mm dual-band crimson-amber optical halation (inspired by Terminus
        // optics.ts): tight crimson inner ring + wider warm amber veil around
        // bright candles, sconces and chandeliers, held off faces and dreams.
        let hot_g=max(glow.r,max(glow.g,glow.b));
        let hot_b=max(bloom.r,max(bloom.g,bloom.b));
        let hal_tight=smoothstep(.42,1.85,hot_g)*glow*vec3f(.24,.044,.013);
        let hal_wide=smoothstep(.28,1.45,hot_b)*bloom*vec3f(.16,.058,.015);
        red+=(hal_tight+hal_wide)*(1.-.85*face)*(1.-dream);
    }
    // Light from the high red windows falls across the two facing carpets.
    // Fade the room grade at the doors and preserve the selected lens.
    if camera.fabric.w>0. {
        let p=camera.eye_time.xyz;
        let extent=min(min(10.2-abs(p.x),8.9-abs(p.z-.5)),camera.fabric.w+1.-p.y);
        let glass=saturate(.7*extent);
        if glass>0. {
            let velvet=max(vec3f(0.),base*vec3f(.81,.70,.72)-vec3f(.008,.005,.007));
            var hue_term=vec3f(0.);
            if diffractionGain>0. && lens.z>0. {
                let axis=vec2f(.92,-.37)*pixel*camera.screen.y*.008;
                let scarlet=textureSampleLevel(local_glow,bilinear,uv-axis,0.).rgb;
                let violet=textureSampleLevel(local_glow,bilinear,uv+axis*1.14,0.).rgb;
                hue_term=.38*vec3f(luma(scarlet),luma(glow),luma(violet))*diffractionGain;
            }
            let lit=velvet+lens.z*(1.73*red+hue_term);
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
