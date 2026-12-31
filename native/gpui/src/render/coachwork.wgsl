// Automotive coachwork materials: two-layer metallic clear-coat paint using
// ray-traced `mirrors`, dark smoked glass with real garage ceiling reflections,
// embossed tyre sidewalls, headlamp cover lenses, and ground contact shadows.

struct CarTyre { pigment:vec3f, n:vec3f, rough:f32 }

fn is_car_paint(style:u32, params:vec4f)->bool {
    return style==109u && params.x<.06;
}
fn is_car_glass(style:u32, params:vec4f)->bool {
    return style==105u && params.x<.08 && params.y>.10 && params.y<.20;
}
fn is_car_tyre(style:u32, params:vec4f)->bool {
    return style==110u && params.x>.75 && params.x<.80;
}

// Road grime and brake dust gather along lower rocker panels, wheel arch edges
// and lower bumpers. p is asset-local metres (y=0 at ground, z in -2.22..2.22).
fn car_panel_dust(local:vec3f, n_y:f32)->f32 {
    let low=1.-smoothstep(.15,.44,local.y);
    let wheel_zone=max(
        exp(-pow((abs(local.z)-1.36)*2.1,2.)),
        smoothstep(1.65,2.22,abs(local.z))*.85);
    let splash=.5+fleck(local*vec3f(7.,13.,7.)+vec3f(1.3,0.,2.7)).w;
    let fine=.5+fleck(local*31.+vec3f(4.1,2.2,0.8)).w;
    let upward=smoothstep(-.25,.35,n_y);
    let film=low*(.38+.62*wheel_zone)*smoothstep(.26,.78,splash*.65+fine*.35);
    return saturate(film*(.55+.45*upward)*.72);
}

// Subtle automotive polyurethane orange-peel normal undulation (~8 mm pitch),
// kept gentle and strictly close-up so liquid clear-coat reflections bend cleanly
// without sandpaper noise or moiré ripple.
fn car_orange_peel(local:vec3f, n:vec3f, pixel:f32)->vec3f {
    let fade=1.-smoothstep(.0006,.0026,pixel);
    if fade<=0. {return n;}
    let wave=fleck(local*92.+vec3f(3.7,1.9,5.3)).xyz*.75
        +fleck(local*185.+vec3f(9.1,4.4,2.1)).xyz*.25;
    let tangent=wave-n*dot(wave,n);
    return normalize(n-tangent*(.0022*fade));
}

// Clear-coat normal and roughness (~0.04) for `roomGloss` so `mirrored.wgsl`
// traces razor-sharp reflections of the ceiling strip lights bending cleanly
// across the body lines.
fn car_gloss_coat(v:Varying)->vec4f {
    let n0=normalize(v.n);
    let dp=dpdx(v.p); let dq=dpdy(v.p);
    let pixel=max(length(dp),length(dq));
    let n=car_orange_peel(v.local,n0,pixel);
    let dust=car_panel_dust(v.local,n0.y);
    let r=clamp(.038+.14*dust,.038,.28);
    return vec4f(9.+r,0.,folded(n));
}

// Fine pigmented metallic flake shimmer strictly inside the direct lamp specular
// cone at close range, faded cleanly with pixel size so panels never look speckled.
fn car_metal_flakes(local:vec3f, n:vec3f, h:vec3f, pixel:f32)->f32 {
    let fade=1.-smoothstep(.0007,.0042,pixel);
    if fade<=0. {return 0.;}
    let lobe=smoothstep(.88,.985,saturate(dot(n,h)));
    if lobe<=0.001 {return 0.;}
    let cell=grain_cell(local*620.);
    let flake_n=normalize(n+cell.xyz*.24);
    let spark=pow(saturate(dot(flake_n,h)),96.);
    return fade*lobe*spark*step(.52,cell.w)*.95;
}

// Delicate non-tiling wash micro-swirl glints visible only very close to the
// clear coat around bright overhead lamps (no visible low-frequency ripple).
fn car_swirl_marks(local:vec3f, n:vec3f, view:vec3f, wi:vec3f, pixel:f32)->f32 {
    let fade=1.-smoothstep(.0006,.0026,pixel);
    if fade<=0. {return 0.;}
    let hv=wi+view;
    let h=hv*inverseSqrt(max(1e-8,dot(hv,hv)));
    let ndh=saturate(dot(n,h));
    let halo=smoothstep(.88,.975,ndh)*(1.-smoothstep(.985,.999,ndh));
    if halo<=0.001 {return 0.;}
    let up=select(vec3f(0.,1.,0.),vec3f(1.,0.,0.),abs(n.y)>.9);
    let t1=normalize(cross(up,n));
    let t2=cross(n,t1);
    let q=vec2f(dot(local,t1),dot(local,t2));
    // Two non-periodic curved scratch sweeps oriented orthogonally to half-vector.
    let dir_t=vec2f(dot(h,t1),dot(h,t2));
    let dlen=max(1e-4,length(dir_t));
    let tang=vec2f(-dir_t.y,dir_t.x)/dlen;
    let warp=fleck(local*14.+vec3f(1.7,3.1,2.3)).xy*.018;
    let u1=dot(q+warp,tang);
    let u2=dot(q-warp*1.3,vec2f(tang.x*.85-tang.y*.52,tang.x*.52+tang.y*.85));
    let sc1=pow(.5+.5*cos(u1*420.+fleck(local*29.).w*4.5),16.);
    let sc2=pow(.5+.5*cos(u2*510.+fleck(local*37.+vec3f(4.,1.,2.)).w*4.5),16.);
    let zone=smoothstep(.45,.82,.5+fleck(local*9.5).w);
    return fade*halo*(sc1*.55+sc2*.45)*zone*.18;
}

// Two-layer automotive metallic clear coat:
//   Base layer: deep pigmented metallic resin with view-angle flop, micro-flake
//   sparkle and broad colored specular, softened by lower-panel road dust.
//   Clear coat: pure dielectric polyurethane (F0=0.04) with Schlick Fresnel,
//   subtle orange peel, swirl marks near lamps, and sharp ray-traced `mirrors`.
fn car_paint_radiance(
    v:Varying, n_geo:vec3f, base:vec3f, view:vec3f,
    irradiance:vec3f, lamp_rgb:vec3f, to_lamp:vec3f, approach:f32,
    key:vec3f, pin:vec3f, visibility:vec3f,
    occlusion:f32, day:f32, environment:vec3f, mirror:vec3f, polish:f32
)->vec3f {
    let dp=dpdx(v.p); let dq=dpdy(v.p);
    let pixel=max(length(dp),length(dq));
    let dust=car_panel_dust(v.local,n_geo.y);
    let n_coat=car_orange_peel(v.local,n_geo,pixel);
    let ndv=max(.001,saturate(dot(n_coat,view)));
    let ndv_geo=max(.001,saturate(dot(n_geo,view)));

    // Metallic paint flop: bright, vibrant face color at normal incidence;
    // deeper, richer, more saturated tone at grazing angles as path length
    // through the tinted lacquer increases.
    let flop=pow(ndv_geo,.65);
    let deep_tint=pow(max(base,vec3f(.002)),vec3f(1.38))*.72;
    let face_tint=base*1.28+sqrt(max(base,vec3f(.0)))*.022;
    var paint=mix(deep_tint,face_tint,flop);
    let dust_col=vec3f(.13,.125,.115);
    paint=mix(paint,dust_col,dust*.62);

    // Geometric specular AA variance for curved panels.
    let dndx=dpdxCoarse(n_coat); let dndy=dpdyCoarse(n_coat);
    let aa_var=min(.12,.14*(dot(dndx,dndx)+dot(dndy,dndy)));

    // Layer 1: Metallic flake base coat.
    let f0_base=mix(mix(vec3f(.045),paint*1.55+vec3f(.04),.68),vec3f(.035),dust);
    let r_base=mix(.27,.72,dust);
    let base_k=ggx_spec(n_geo,view,ndv_geo,key,f0_base,r_base,aa_var);
    let base_l=ggx_spec(n_geo,view,ndv_geo,to_lamp,f0_base,clamp(r_base*1.08,.24,1.),aa_var);

    // Micro-flake glitter catching overhead lamps and key light.
    let h_lamp=normalize(to_lamp+view);
    let h_key=normalize(key+view);
    let flake_col=mix(sqrt(max(base,vec3f(.004))),vec3f(1.),.38);
    let flakes=(car_metal_flakes(v.local,n_geo,h_lamp,pixel)*lamp_rgb*approach*1.35
        +car_metal_flakes(v.local,n_geo,h_key,pixel)*pin*visibility*.75)*(1.-dust);

    var base_layer=paint*irradiance*(.88-.18*(1.-dust))
        +day*occlusion*base_k*visibility*(pin*.95+.35*environment)
        +day*lamp_rgb*base_l*(1.45*approach)
        +day*flake_col*flakes*.28;

    // Practical room lamps (garage ceiling strips & wall sconces) on base + coat.
    var coat_direct=vec3f(0.);
    var swirl=0.;
    let r_coat=mix(.042,.30,dust);
    if MADE_LIGHTS {
        for(var i=0u;i<4u;i++) {
            let lp=f.practicals[i];
            let reach=lp.center.w;
            if reach==0. {break;}
            let delta=lp.center.xyz-v.p;
            let d2=dot(delta,delta);
            if d2>=reach*reach {continue;}
            let wi=delta*inverseSqrt(max(1e-6,d2));
            let ndl=saturate(dot(n_coat,wi));
            let core=lp.power.w;
            let cutoff=1.-d2/(reach*reach);
            let lamp_e=lp.power.rgb*cutoff*cutoff/(.039+d2+core*core*2.);
            base_layer+=lamp_e*paint*.032;
            if ndl<=0. {continue;}
            var vis=1.;
            if i<2u {vis=bulb_visibility(i,lp,-delta,n_coat);}
            let r_p=clamp(sqrt(r_coat*r_coat+core*core/(.06+d2)),.065,.45);
            coat_direct+=lamp_e*vis*ggx_spec(n_coat,view,ndv,wi,vec3f(.04),r_p,aa_var)*.85;
            let r_bp=clamp(sqrt(r_base*r_base+core*core/(.05+d2)),.22,1.);
            base_layer+=lamp_e*vis*(.58*paint*ndl+ggx_spec(n_geo,view,ndv_geo,wi,f0_base,r_bp,aa_var)*.62);
            let h_p=normalize(wi+view);
            base_layer+=lamp_e*vis*flake_col*car_metal_flakes(v.local,n_geo,h_p,pixel)*(1.-dust)*.22;
            swirl+=car_swirl_marks(v.local,n_coat,view,wi,pixel)*dot(lamp_e,vec3f(.3,.59,.11))*vis;
        }
    }

    // Layer 2: Dielectric clear coat (metal=0, IOR ~1.5 -> F0 = 0.04) with sharp
    // Fresnel using real traced `mirrors` reflections instead of an invented sky.
    let clean=1.-.78*dust;
    let f_coat=(.045+.955*pow5(ndv))*clean;
    let coat_k=ggx_spec(n_coat,view,ndv,key,vec3f(.045),r_coat,aa_var);
    let coat_l=ggx_spec(n_coat,view,ndv,to_lamp,vec3f(.045),clamp(r_coat*1.10,.05,.42),aa_var);
    swirl+=car_swirl_marks(v.local,n_coat,view,to_lamp,pixel)*dot(lamp_rgb,vec3f(.3,.59,.11))*approach*.9;

    // When ray-traced `mirrors` is available (polish > 0), light.wgsl has
    // already scaled `environment` by (1 - polish) and `mirror` by polish.
    let coat_env=environment*day*occlusion+mirror;
    let clear_coat=coat_env*f_coat*(1.12+.22*polish)
        +day*occlusion*coat_k*visibility*pin*.85*clean
        +day*lamp_rgb*coat_l*(1.55*approach)*clean
        +coat_direct*clean
        +vec3f(1.,.94,.85)*swirl*clean*day*.24;

    // Energy-conserving composite: dielectric clear coat over rich dark metallic base.
    return base_layer*(1.-f_coat*.90)+clear_coat;
}

// Accurate reflection of the garage ceiling strip lamps, wall sconces and
// surrounding room bounce for translucent car glass (which skips the opaque
// `mirrors` depth pass).
fn car_room_reflection(p:vec3f, ray:vec3f, aa:f32)->vec3f {
    let power=.045+.955*f.weather.x;
    let blur=clamp(.035+aa*1.6,.035,.32);
    // Sample the real 3D room bounce field where the ray reaches the walls/ceiling.
    let t_probe=select(2.4,min(4.4,(5.13-p.y)/max(ray.y,.15)),ray.y>.05);
    let probe=p+ray*t_probe;
    let bounce_c=energy(volume_uv(probe)).rgb*power;
    var env=bounce_c*.09;

    // Inside the hotel garage (z in 9..17, ceiling y = 5.13): intersect the
    // actual ceiling light strips and rear/front wall sconces from hotel.rs so
    // the windscreen and side windows mirror the exact overhead fixtures.
    let in_garage=f.scene.x==0. && p.z>8.2 && p.z<17.6 && abs(p.x)<24.5;
    if in_garage {
        if ray.y>.025 {
            let t=(5.13-p.y)/ray.y;
            let hit=p.xz+ray.xz*t;
            // Six ceiling fluorescent/warm strip tubes: x = s*(6,12,18) - 2.1, z in 9.65..16.35
            let in_z=smoothstep(9.50,9.85,hit.y)*(1.-smoothstep(16.15,16.50,hit.y));
            let in_x=step(1.5,abs(hit.x+2.1))*step(abs(hit.x),23.5);
            let shifted=hit.x+2.1;
            let nearest=round(shifted/6.)*6.;
            let dx=abs(shifted-nearest);
            let width=.080+blur*t*.30;
            let tube=exp(-dx*dx/(width*width))*in_z*in_x*step(.5,abs(nearest));
            // Subtle warm soffit halo around each ceiling tube.
            let halo=exp(-dx*dx/(.48+.22*t))*in_z*in_x*step(.5,abs(nearest));
            env+=vec3f(1.,.82,.54)*power*(tube*4.4+halo*.22);
            // Dark bronze ceiling cross-beams between bays break up the ceiling.
            let beam=1.-smoothstep(.08,.22,abs(fract((hit.x-1.5)/4.5+.5)-.5)*4.5);
            env*=1.-.32*beam*(1.-tube);
        }
        // Wall sconces along rear garage wall (z ~ 16.9) and front partition (z ~ 9.0).
        if ray.z>.05 {
            let t=(16.9-p.z)/ray.z;
            if t>0. && t<22. {
                let hit=p.xy+ray.xy*t;
                let sconce_x=abs(fract((hit.x-1.86)/6.+.5)-.5)*6.;
                let sconce_y=abs(hit.y-2.24);
                let d=length(vec2f(sconce_x*2.4,sconce_y*1.2));
                let lamp=exp(-d*d/(.055+.035*t))*step(abs(hit.x),23.);
                env+=vec3f(1.,.78,.46)*power*lamp*2.8;
                // Red brick lower dado wall vs muted plaster upper wall.
                let dado=smoothstep(1.42,1.58,hit.y);
                let wall_c=mix(vec3f(.08,.014,.012),vec3f(.07,.065,.060),dado);
                env+=wall_c*power*.28;
            }
        } else if ray.z< -.05 {
            let t=(9.05-p.z)/ray.z;
            if t>0. && t<22. {
                let hit=p.xy+ray.xy*t;
                let dado=smoothstep(1.42,1.58,hit.y);
                let wall_c=mix(vec3f(.075,.014,.012),vec3f(.065,.060,.055),dado);
                env+=wall_c*power*.24;
            }
        }
    } else {
        // Outdoors, ballroom or custom sets: reflect the real sky dome & room lamps.
        env+=dome(ray)*(.35+.65*f.air.x)+gallery_light(ray,.08)*power*.45;
    }
    return env;
}

// Dark smoked automotive cabin glass (and clear/ruby lamp cover lenses).
fn car_glass_pixel(v:Varying, n_in:vec3f, base:vec3f)->vec4f {
    let view=normalize(f.eye_time.xyz-v.p);
    var n=n_in;
    if dot(n,view)<0. {n=-n;}
    let ndv=saturate(dot(n,view));
    let ray=reflect(-view,n);
    let aa=length(fwidth(ray));
    let power=.045+.955*f.weather.x;
    let is_lens=v.tint.a<.42;

    // Fresnel for laminated glass (IOR 1.52 -> F0 = 0.045).
    let fresnel=.045+.955*pow5(ndv);
    let refl=car_room_reflection(v.p,ray,aa);

    // Direct specular from practical garage lamps.
    var spec=vec3f(0.);
    let dndx=dpdxCoarse(n); let dndy=dpdyCoarse(n);
    let aa_var=min(.08,.12*(dot(dndx,dndx)+dot(dndy,dndy)));
    if MADE_LIGHTS {
        for(var i=0u;i<4u;i++) {
            let lp=f.practicals[i];
            let reach=lp.center.w;
            if reach==0. {break;}
            let delta=lp.center.xyz-v.p;
            let d2=dot(delta,delta);
            if d2>=reach*reach {continue;}
            let wi=delta*inverseSqrt(max(1e-6,d2));
            let ndl=saturate(dot(n,wi));
            if ndl<=0. {continue;}
            let core=lp.power.w;
            let cutoff=1.-d2/(reach*reach);
            let lamp_e=lp.power.rgb*cutoff*cutoff/(.039+d2+core*core*2.);
            let r_g=clamp(sqrt(.003+core*core/(.06+d2)),.05,.35);
            spec+=lamp_e*ggx_spec(n,view,max(.001,ndv),wi,vec3f(.045),r_g,aa_var)*.9;
        }
    }

    if is_lens {
        // Outer polycarbonate headlamp / tail-lamp cover lens: crystal clear
        // in the middle so reflector bowls and bulbs shine through cleanly,
        // with crisp grazing Fresnel and subtle internal edge refraction.
        let edge_rim=pow(1.-ndv,3.);
        let alpha=clamp(v.tint.a+fresnel*.68,.12,.88);
        let body=base*(.04+.10*edge_rim)*power;
        let rgb=body+(refl*fresnel+spec)/(max(alpha,.14));
        return vec4f(rgb,alpha);
    }

    // Cabin glass: dark tinted smoked glass with a crisp narrow ceramic black frit
    // band framing the perimeter of windscreen, side and rear windows.
    let border=min(min(v.uv.x,1.-v.uv.x),min(v.uv.y,1.-v.uv.y));
    let frit=1.-smoothstep(.014,.030,border);
    // Tight dot-matrix transition right along the inner ceramic frit edge.
    let dot_fade=smoothstep(.018,.040,border)*(1.-smoothstep(.040,.058,border));
    let dots=1.-smoothstep(.22,.36,length(fract(v.uv*vec2f(170.,85.))-.5));
    let mask=saturate(frit+dot_fade*dots*.50*(1.-smoothstep(.0015,.0055,fwidth(v.uv.x))));

    let tint=mix(base*.16,vec3f(.003,.004,.005),mask);
    // Straight-on: dark smoked transparency (~0.52) clearly revealing the
    // leather seats, steering wheel and glowing instruments inside.
    // Grazing: sharp dark mirror reflecting the golden ceiling strips.
    let alpha=clamp(mix(mix(.52,.94,fresnel),.97,mask),.48,.97);
    let sheen=(refl*(fresnel*1.12)+spec)*(1.-.38*mask);
    let rgb=tint*(.05+.08*power)+sheen/max(alpha,.2);
    return vec4f(rgb,alpha);
}

// Tyre rubber finish: matte vulcanized rubber grain, dusty tread shoulders,
// concentric mold ribs, and crisp fwidth-filtered embossed sidewall lettering.
fn car_tyre_coat(v:Varying, pigment:vec3f, face:vec3f, dp:vec3f, dq:vec3f, pixel:f32)->CarTyre {
    let fade=1.-smoothstep(.0015,.011,pixel);
    let u=v.uv.x;
    let t=v.uv.y;
    // t in [0.24..0.76] is the road tread; t > 0.76 is outer sidewall (0.76 shoulder -> 1.0 bead).
    let tread=smoothstep(.22,.28,t)*(1.-smoothstep(.72,.78,t));
    let sidewall=smoothstep(.76,.82,t)*(1.-smoothstep(.97,1.,t));

    // Fine rubber micro-grain.
    let grit=fleck(v.local*260.);
    let broad=fleck(v.local*32.+vec3f(2.1,5.3,1.7));

    // Subtle warm road dust sitting in the tread crown and outer tread shoulder.
    let shoulder=smoothstep(.66,.78,t)*(1.-smoothstep(.78,.86,t));
    let dust=saturate((tread*.65+shoulder*.42)*(.55+.55*broad.w));

    var col=pigment*(.88+.20*grit.w*fade+.10*broad.w);
    col=mix(col,vec3f(.085,.080,.076),dust*.52);
    var rough=clamp(.78+.12*dust-.14*sidewall+.08*grit.w*fade,.54,.95);
    var bump=grit.xyz*.025*fade;

    if sidewall>.01 && fade>.01 {
        // Radial parameter s in [0..1] from outer shoulder (0) to rim bead (1).
        let s=saturate((t-.78)/.21);
        let fw_s=max(fwidth(s),.001);
        let fw_u=max(fwidth(u),.0005);

        // Two concentric molded sidewall ribs framing the lettering band.
        let rib1=1.-smoothstep(.018,.032+fw_s,abs(s-.18));
        let rib2=1.-smoothstep(.018,.032+fw_s,abs(s-.82));
        let ribs=max(rib1,rib2);

        // Embossed sidewall lettering arranged in 4 opposing arcs around the tyre.
        let band=smoothstep(.26,.34,s)*(1.-smoothstep(.66,.74,s));
        let sector=fract(u*4.);
        let in_arc=smoothstep(.08,.12,sector)*(1.-smoothstep(.88,.92,sector));
        let ch_u=sector*26.;
        let ch_id=floor(ch_u);
        let ch_x=fract(ch_u);
        let ch_y=(s-.30)/.40;
        // Distinct raised glyph strokes per slot (skipping spaces for realistic text cadence).
        let space=step(.18,grain(vec2f(ch_id,7.3)));
        let h=grain(vec2f(ch_id,13.7));
        let stroke_l=1.-smoothstep(.12,.22+fw_u*22.,abs(ch_x-.22));
        let stroke_r=1.-smoothstep(.12,.22+fw_u*22.,abs(ch_x-.74))*step(.25,h);
        let bar_top=1.-smoothstep(.12,.22+fw_s*2.5,abs(ch_y-.82))*step(.35,fract(h*3.7));
        let bar_mid=1.-smoothstep(.12,.22+fw_s*2.5,abs(ch_y-.50))*step(.42,fract(h*7.1));
        let bar_bot=1.-smoothstep(.12,.22+fw_s*2.5,abs(ch_y-.18))*step(.50,fract(h*11.3));
        let inside_box=step(.16,ch_x)*step(ch_x,.82)*step(.12,ch_y)*step(ch_y,.88);
        let letter=saturate(max(max(stroke_l,stroke_r),max(bar_top,max(bar_mid,bar_bot))))
            *inside_box*band*in_arc*space*(1.-smoothstep(.012,.045,fw_u*26.));

        let emboss=saturate(ribs*.75+letter)*sidewall*fade;
        // Embossed rubber catches slightly tighter specular and is a shade brighter.
        col*=1.+.28*emboss;
        rough=mix(rough,.52,emboss*.75);
        let h_m=emboss*.0018;
        let n_emboss=relief_normal(face,dp,dq,vec2f(dpdx(h_m),dpdy(h_m)));
        let tbump=bump-face*dot(bump,face);
        return CarTyre(col,normalize(n_emboss+tbump),rough);
    }

    // Subtle transverse sipes on the tread blocks.
    if tread>.01 && fade>.01 {
        let sipe=pow(.5+.5*cos(u*301.59+t*14.),12.)*(1.-smoothstep(.003,.012,fwidth(u)*48.));
        col*=1.-.26*sipe*tread*fade;
        rough=min(rough+.10*sipe*tread*fade,.96);
    }
    let tbump=bump-face*dot(bump,face);
    return CarTyre(col,normalize(face+tbump),rough);
}

// Analytical soft dark underbody & 4-tyre contact shadow card at y ~ 0.008.
// Fades cleanly to zero if the car is levitated off the ground by a dream edit.
fn car_shadow_pixel(v:Varying)->vec4f {
    // World height attenuation so floating cars never carry a shadow in mid-air.
    let grounded=1.-smoothstep(.04,.65,v.p.y);
    if grounded<=.001 {return vec4f(0.);}

    // Local footprint coordinates (x in -1.35..1.35, z in -2.65..2.65).
    let q=abs(v.local.xz);
    // Rounded chassis rectangle SDF (half-extents ~0.88 x 2.12, corner r = 0.34).
    let d_body=length(max(q-vec2f(.54,1.78),vec2f(0.)))-.34;
    let core=1.-smoothstep(-.18,.12,d_body);
    let penumbra=1.-smoothstep(-.05,.52,d_body);

    // Tight pitch-black contact patches right underneath each of the 4 tyres.
    let axle=v.uv.x; // encoded per-style axle z in uv.x!
    let t_off=abs(vec2f(q.x-.82,q.y-axle))/vec2f(.20,.42);
    let tyre_patch=1.-smoothstep(.35,1.25,length(t_off));

    let power=.25+.75*f.weather.x;
    let alpha=saturate((core*.76+penumbra*.34+tyre_patch*.52)*grounded*power);
    return vec4f(.003,.003,.005,min(alpha,.93));
}
