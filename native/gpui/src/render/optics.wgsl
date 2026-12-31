// Physical camera glass optics: iris diffraction starbursts, anamorphic streaks,
// mirrored element ghosts, edge lateral dispersion, focus breathing, coma, and
// a front-mounted beveled split prism. Zero cost when prism and stars are 0.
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

// Mild focus breathing tied to the metered focus distance, paired with subtle
// vintage barrel curvature at the perimeter. Always pulls strictly inward so
// samples stay inside the frame without border streaking.
fn lens_warp(uv:vec2f,focus_inv_z:f32)->vec2f {
    let p=min(settings.optics.x,3.)*.5;
    if p<=0. {return uv;}
    let focus_scale=select(1.,.35,settings.exposure.z>0.);
    let o=uv-.5;
    let aspect=camera.screen.x/max(1.,camera.screen.y);
    let q=o*vec2f(aspect,1.);
    let r2=dot(q,q);
    let breath=clamp(focus_inv_z*.014,0.,.018)*p*focus_scale;
    let barrel=.018*p*focus_scale;
    let scale=(1.-breath)*(1.-barrel*r2)/(1.-barrel*.16);
    return clamp(vec2f(.5)+o*scale,vec2f(.0005),vec2f(.9995));
}

// 5-band energy-conserving Cauchy dispersion sample along an optical axis.
// Weights sum strictly to (1, 1, 1) so flat midtones never shift colour.
fn cauchy_sample(uv:vec2f,centre:vec3f,step_uv:vec2f)->vec3f {
    let t0=tap(clamp(uv+step_uv,vec2f(.0005),vec2f(.9995)));
    let t1=tap(clamp(uv+step_uv*.46,vec2f(.0005),vec2f(.9995)));
    let t3=tap(clamp(uv-step_uv*.46,vec2f(.0005),vec2f(.9995)));
    let t4=tap(clamp(uv-step_uv,vec2f(.0005),vec2f(.9995)));
    return t0*vec3f(.62,.04,0.)
        +t1*vec3f(.38,.30,.02)
        +centre*vec3f(0.,.42,.08)
        +t3*vec3f(0.,.24,.38)
        +t4*vec3f(0.,0.,.52);
}

// 7-band energy-conserving spectral dispersion for the front split prism.
// Sub-pixel tap spacing keeps point bulbs continuous without discrete beads.
fn prism_cauchy(uv:vec2f,step_uv:vec2f)->vec3f {
    let lo=vec2f(.0005); let hi=vec2f(.9995);
    return tap(clamp(uv+step_uv,lo,hi))*vec3f(.34,0.,0.)
        +tap(clamp(uv+step_uv*.6667,lo,hi))*vec3f(.36,.08,0.)
        +tap(clamp(uv+step_uv*.3333,lo,hi))*vec3f(.24,.24,.02)
        +tap(clamp(uv,lo,hi))*vec3f(.06,.36,.08)
        +tap(clamp(uv-step_uv*.3333,lo,hi))*vec3f(0.,.24,.24)
        +tap(clamp(uv-step_uv*.6667,lo,hi))*vec3f(0.,.08,.36)
        +tap(clamp(uv-step_uv,lo,hi))*vec3f(0.,0.,.30);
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
    let size=textureDimensions(hdr);
    let cell=vec2i(vec2u(id%size.x,id/size.x));
    let mass_raw=textureLoad(hdr,cell,0).a;
    if mass_raw<.015 {return out;}
    // Non-maximum suppression across the 3x3 neighbourhood keeps one clean,
    // centroid-locked iris starburst per point emitter instead of overlapping blobs.
    let lim=vec2i(size)-1;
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
    let gain=mass*size_falloff;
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
        rays+=line*decay*mix(vec3f(1.),shimmer,smoothstep(2.5,14.,along));
    }
    // Hexagonal aperture core aligned to the 6 straight iris blades whose edges
    // cast the 6 rays perpendicular to them.
    let hex_d=max(abs(dot(p,u0)),max(abs(dot(p,u1)),abs(dot(p,u2))));
    let core=.40*exp2(-.19*hex_d*hex_d)+.05*exp2(-.45*(hex_d-4.)*(hex_d-4.));
    let energy=rays*(.56+.62*s.power)+vec3f(core);
    return vec4f(s.color*energy*fade,0.);
}

// Cylindrical anamorphic front-element streaks. Runs at half resolution over
// the quarter-size thresholded emitter map (diffusion[0]) before starPixel adds
// iris starbursts. Compactness check keeps walls, sky and white fabric clean.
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
    let strength=starLens();
    if strength<.001 {return vec4f(0.);}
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
    return vec4f(streak*(.056*min(strength,2.2)),1.);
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

// Front-mounted optical split prism: keeps the centre of the frame crystal
// clear while opposing beveled crystal facets at the perimeter refract and
// repeat a real displaced slice of the frame with continuous glass dispersion.
fn split_prism(base:vec3f,uv:vec2f,o:vec2f,aspect:f32,strength:f32)->vec3f {
    if strength<=0. {return base;}
    let q=o*vec2f(aspect,1.);
    // Bevel normal canted ~18 degrees off vertical like a rotated matte-box filter.
    let n_axis=vec2f(.9510565,-.3090170);
    let t_axis=vec2f(.3090170,.9510565);
    let s=dot(q,n_axis);
    let along=dot(q,t_axis);
    let mask_r=smoothstep(.49,.72,s);
    let mask_l=smoothstep(.54,.78,-s)*.74;
    let mask=max(mask_r,mask_l)*strength;
    if mask<=.001 {return base;}
    let side=select(-1.,1.,mask_r>=mask_l);
    let n_uv=vec2f(n_axis.x/aspect,n_axis.y);
    let t_uv=vec2f(t_axis.x/aspect,t_axis.y);
    // Refract rays inward across the glass bevel to repeat part of the actual
    // scene (chandeliers, sconces, candles, arches, windows) inside the facet.
    let shift_uv=n_uv*(.122*side)+t_uv*(.013*along*side);
    let uv_rep=clamp(uv-shift_uv,vec2f(.002),vec2f(.998));
    let disp_uv=n_uv*(.0028*side);
    let rep_col=prism_cauchy(uv_rep,disp_uv);
    // Soft internal bloom from emitters repeated through the crystal bevel.
    let glow_rep=vec3f(
        textureSampleLevel(glow_blur,bilinear,clamp(uv_rep+disp_uv*1.3,vec2f(.002),vec2f(.998)),0.).r,
        textureSampleLevel(glow_blur,bilinear,uv_rep,0.).g,
        textureSampleLevel(glow_blur,bilinear,clamp(uv_rep-disp_uv*1.3,vec2f(.002),vec2f(.998)),0.).b);
    // Subtle Fresnel glass sheen along the out-of-focus bevel ridge, lit only
    // by actual scene light (stays dark in unlit shadows).
    let edge_d=abs(s)-select(.63,.58,mask_r>=mask_l);
    let ridge=exp2(-48.*edge_d*edge_d)*strength;
    let sheen=ridge*(glow_rep*.12+rep_col*.03);
    return max(base*(1.-.28*mask)+rep_col*(.38*mask)+glow_rep*(.14*mask)+sheen,vec3f(0.));
}

// Combine physical glass aberrations, iris starbursts, anamorphic streaks,
// mirrored element ghosts, split-prism framing and 35mm emulsion halation.
fn emulsion(image:vec3f,uv:vec2f,glow:vec3f,haloed:vec3f,o:vec2f,radial:f32,
            edge:f32,c:vec3f,d:vec2f,face:f32,stars_on:f32,blurred:f32)->vec3f {
    let lens=settings.optics;
    let amount=lens.x;
    let focus=select(1.,.32,settings.exposure.z>0.);
    let aspect=camera.screen.x/max(1.,camera.screen.y);
    let q=o*vec2f(aspect,1.);
    let r=length(q);
    let r_edge=smoothstep(.16,1.02,r);
    let res_scale=clamp(camera.screen.y/1080.,.55,2.4);
    var base=max(image,vec3f(0.));

    // 1. Edge-only lateral chromatic dispersion (0 px on-axis, growing smoothly
    // to a few pixels at the extreme frame corners) plus dream-crossing smear.
    let fringe=max(min(amount,2.6),min(1.15*dreaming(),2.8));
    if fringe>0. || edge!=0. {
        let rad_px=q*inverseSqrt(max(1e-8,dot(q,q)));
        let tan_px=vec2f(-rad_px.y,rad_px.x);
        let step_px=d*res_scale;
        let ca_px=(2.35*fringe+1.1*settings.exposure.y*min(amount,1.5))*r_edge*r_edge;
        let shift=(rad_px*step_px*ca_px+o*(edge*edge*.029*min(1.,amount)))*focus;
        if dot(shift,shift)>1e-10 {
            // The sharp picture's fringes would draw outlines on a blurred one.
            let dispersed=cauchy_sample(uv,c,shift);
            let ca_mix=(.92+.08*edge)*(1.-.70*face)*(1.-blurred);
            base=max(base+(dispersed-c)*ca_mix,vec3f(0.));
        }
        // 2. Peripheral coma and mild field-curvature astigmatism near corners.
        let coma_w=smoothstep(.30,1.05,r)*min(amount*.5,1.25)*focus;
        if coma_w>.005 {
            // Subtle tangential field-curvature softening at extreme corners.
            let t_off=tan_px*step_px*(1.45*coma_w);
            let soft_tan=(tap(clamp(uv+t_off,vec2f(.0005),vec2f(.9995)))
                +tap(clamp(uv-t_off,vec2f(.0005),vec2f(.9995))))*.5;
            let corner_soft=.22*coma_w*r_edge*(1.-.82*face)*(1.-blurred);
            base=max(base+(soft_tan-c)*corner_soft,vec3f(0.));
            // Sagittal coma wings on off-axis bright highlights only.
            let in1=clamp(uv-rad_px*step_px*(2.0*coma_w),vec2f(.0005),vec2f(.9995));
            let wing_a=clamp(uv-(rad_px*3.8+tan_px*1.5)*step_px*coma_w,vec2f(.0005),vec2f(.9995));
            let wing_b=clamp(uv-(rad_px*3.8-tan_px*1.5)*step_px*coma_w,vec2f(.0005),vec2f(.9995));
            let tail=clamp(uv-rad_px*step_px*(6.6*coma_w),vec2f(.0005),vec2f(.9995));
            let coma_light=energy(tap(in1))*vec3f(1.06,.98,.90)*.48
                +(energy(tap(wing_a))+energy(tap(wing_b)))*.28
                +energy(tap(tail))*vec3f(.78,.90,1.12)*.24;
            base+=coma_light*(.16*coma_w*(1.-.78*face));
        }
        // Subtle natural peripheral falloff of a fast cinema lens barrel.
        base*=1.-.13*min(amount*.5,1.)*r_edge*r_edge;
    }

    // 3. Front-mounted crystal split prism on spectral lenses (prism > 0.65).
    let prism_strength=smoothstep(.65,1.85,amount)*focus*(1.-.78*face);
    if prism_strength>0. {
        base=split_prism(base,uv,o,aspect,prism_strength);
    }

    // 4. Real 6-blade iris starbursts and cobalt-coated anamorphic streaks.
    var flare=vec3f(0.);
    if stars_on>0. {
        let direct=textureSampleLevel(spikes,bilinear,uv,0.).rgb;
        let halo_damp=smoothstep(.08,.95,max(glow.r,max(glow.g,glow.b)));
        flare+=direct*(1.-.22*halo_damp)*(1.-.62*face);
    }

    // 5. Faint internal element ghosts mirrored cleanly through the centre.
    let ghost_strength=clamp(amount*.45+stars_on*.28,0.,1.35)*focus*(1.-.68*face);
    if ghost_strength>0. {
        flare+=lens_ghosts(o,ghost_strength);
    }

    // 6. Emulsion bloom and 35mm dual-band crimson-amber halation.
    // The glass spreads red further out than blue, so a lamp far from the middle
    // has a warm rim on one side and a violet one on the other.
    var bloom=haloed;
    if dreaming()>0. {
        let spread=o*radial*.055*dreaming();
        bloom.r=textureSampleLevel(halo,bilinear,uv-spread,0.).r;
        bloom.b=textureSampleLevel(halo,bilinear,uv+spread,0.).b;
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
