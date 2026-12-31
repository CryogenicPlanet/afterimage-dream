// Moving water stays clear. The stone under a pool and the coins on it have no
// mesh: both are found here, where the bent line of sight meets them. Shapes
// and levels follow scenery/src/fountain.rs and the cascade in water.rs.
const SUNK_LAMP=vec3f(.50,.170,.40);

fn water_finish(id:u32)->bool {return (id>=15u && id<=17u) || id==20u || id==53u;}
fn water_surface(id:u32,v:Varying,normal:vec3f,base:vec3f,outside:bool,dp:vec3f,dq:vec3f,dlx:vec3f,dly:vec3f,pixel:f32)->vec4f {
    if id==16u {return pool_surface(v,normal,outside,dp,dq,dlx,dly,pixel);}
    if id==53u {return wet_ground(v,normal,dlx,dly);}
    return stream_surface(id,v,normal,base,outside);
}
// One warm lamp stands on the floor of the basin and points at the surface.
fn sunk_lamp(p:vec3f)->vec3f {
    let d=p-SUNK_LAMP;
    let r2=dot(d,d);
    let beam=saturate(.30+.85*d.y*inverseSqrt(r2+1e-5));
    return vec3f(1.,.47,.135)*(.30*beam/(r2+.020))*f.weather.x;
}
// Ripples gather the light on the stone in a slack net of fine bright lines.
fn gathered(q:vec2f,t:f32)->f32 {
    let bend=vec2f(fibres(q*4.+vec2f(t*.31,0.)),fibres(q*4.+vec2f(19.,-t*.27)));
    let a=1.-abs(2.*fibres(q*13.+bend*1.7+vec2f(t*.42,t*.2))-1.);
    let b=1.-abs(2.*fibres(q.yx*19.-bend*2.3+vec2f(7.-t*.36,t*.31))-1.);
    let net=max(pow(a,9.),.7*pow(b,7.));
    return .78+.70*net+.10*(a-.5);
}
fn way_to_circle(o:vec2f,d:vec2f,r:f32,leaving:bool)->f32 {
    let a=max(dot(d,d),1e-9);
    let b=dot(o,d);
    let h=b*b-a*(dot(o,o)-r*r);
    if h<0. {return 1e5;}
    let s=(select(-1.,1.,leaving)*sqrt(h)-b)/a;
    return select(1e5,s,s>0.);
}
// Copper, brass and silver, a cell of the floor each. Alpha is cover.
fn tossed_coin(q:vec2f,aa:f32)->vec4f {
    let cell=floor(q/.082);
    let pick=grain(cell+vec2f(3.1,7.7));
    if pick<.56 {return vec4f(0.);}
    let at=(cell+.5+.55*(vec2f(grain(cell+11.3),grain(cell+23.9))-.5))*.082;
    let size=mix(.0092,.0135,grain(cell+5.4));
    let d=length(q-at);
    let metal=select(select(vec3f(.62,.23,.10),vec3f(.78,.52,.17),pick>.70),vec3f(.80,.80,.76),pick>.90);
    let relief=1.-.45*smoothstep(size*.70,size*.80,d)*(1.-smoothstep(size*.84,size*.94,d))
        -.25*step(.5,fibres((q-at)*620.+cell))*(1.-smoothstep(size*.5,size*.7,d));
    return vec4f(metal*relief*(.45+.9*grain(cell+31.7)),1.-smoothstep(size-aa,size+aa,d));
}

fn pool_surface(v:Varying,normal:vec3f,outside:bool,dp:vec3f,dq:vec3f,dlx:vec3f,dly:vec3f,pixel:f32)->vec4f {
    let view=normalize(f.eye_time.xyz-v.p);
    let t=fountainClock(116u,v.intrinsic-v.local);
    let tiered=v.params.z>0.;
    let q=v.local.xz;
    // The rectangular pool of the cascade ends at y=.267. Each tier of the
    // fountain has its own reflecting, gravity-driven wave field.
    let tier=step(.63,v.local.y)+step(1.3,v.local.y);
    let radius=select(select(1.064,.704,tier>.5),.373,tier>1.5);
    let p12=pixel/.012;
    let calm=1./(1.+p12*p12);
    // Rings spread from where the water lands. V is the way to that radius.
    var fall=vec2f(0.,v.uv.y);
    if tiered {
        let r=length(q);
        let count=select(12.,7.,tier>.5);
        let turn=6.2831853/count;
        let a=atan2(q.x,q.y)-.35-.35*tier;
        let near=.35+.35*tier+round(a/turn)*turn;
        fall=q-vec2f(sin(near),cos(near))*(r-v.uv.y);
    }
    let gone=length(fall);
    var slope=fall/max(gone,.004)*(.21*cos(gone*81.-t*9.9)*exp(-5.*gone));
    slope+=.15*(vec2f(fibres(q*31.+vec2f(t*1.3,0.)),fibres(q*31.+vec2f(47.,t*1.1)))-.5);
    if tiered {
        let at=clamp(.5+.5*q/radius,vec2f(.012),vec2f(.988));
        slope+=1.38*(textureSampleLevel(waves,tiles,vec2f(at.x,(at.y+tier)/3.),0,0.).xy-.502);
    }
    let n=normalize(normal+vec3f(slope.x,0.,slope.y)*calm);

    // Follow the bent ray to the stone.
    let bent=refract(-view,n,.7502);
    let d=laid_over(dlx.xz,dly.xz,dp.xz,dq.xz,bent.xz);
    let sink=max(.08,-bent.y);
    var far=.046/sink;
    var wall=vec2f(0.);
    if tiered && tier<.5 {
        far=.143/sink;
        let rim=way_to_circle(q,d,1.044,true);
        let post=way_to_circle(q,d,.400,false);
        if min(rim,post)<far {far=min(rim,post); let wv=q+d*far; wall=wv*inverseSqrt(max(1e-12,dot(wv,wv)))*select(1.,-1.,rim<post);}
    } else if tiered {
        far=0.;
        for(var i=0;i<4;i++) {
            let x=length(q+d*far)/radius;
            far=.168*max(.02,1.-x*x*x*x)/sink;
        }
        let post=way_to_circle(q,d,select(.210,.105,tier>1.5),false);
        if post<far {far=post; let wv=q+d*far; wall=wv*inverseSqrt(max(1e-12,dot(wv,wv)));}
    }
    let hit=vec3f(q+d*far,v.local.y-sink*far).xzy;
    let footing=select(vec3f(0.,1.,0.),vec3f(wall.x,0.,wall.y),dot(wall,wall)>0.);

    let silt=fibres(hit.xz*7.+3.)*.6+fibres(hit.xz*23.)*.4;
    var stone=weathered_stone(hit,select(vec3f(.045,.062,.070),vec3f(.25,.215,.155),tiered)).pigment;
    stone=mix(stone,vec3f(.035,.046,.018),smoothstep(.42,.78,silt)*.8);
    // Joints between the slabs of the basin.
    if tiered && tier<.5 {
        let joint=min(abs(abs(hit.x)-.36),abs(abs(hit.z)-.36));
        stone*=1.-.65*(1.-smoothstep(.002,.002+max(.003,pixel),joint))*footing.y;
    }
    var coin=vec4f(0.);
    if tiered && tier<1.5 && footing.y>.5 {coin=tossed_coin(hit.xz,max(.0007,.7*pixel));}
    stone=mix(stone,coin.rgb,coin.a);

    let depth=max(0.,v.local.y-hit.y);
    let p14=pixel/.014;
    let net=mix(1.,gathered(hit.xz,t),saturate(depth*12.)/(1.+p14*p14));
    var light=level_light(v,outside)*net*(.35+.65*footing.y);
    light*=1.25*exp(-1.2*depth);
    let falls=.02+.98*pow5(saturate(dot(n,view)));
    let absorb=exp(-vec3f(1.0,.36,.40)*(far+depth));
    var below=stone*light;
    if tiered && tier<.5 {
        let tv=SUNK_LAMP+vec3f(0.,.035,0.)-hit;
        let toward=tv*inverseSqrt(max(1e-12,dot(tv,tv)));
        below+=stone*sunk_lamp(hit+vec3f(0.,.05,0.))*(.30+.70*saturate(dot(footing,toward)))*mix(1.,net,.7);
        // The glass of the lamp, its bronze collar, and its beam in the water.
        let off=length(hit.xz-SUNK_LAMP.xz);
        let aa=max(.001,pixel);
        let collar=1.-smoothstep(.074-aa,.074+aa,off);
        let glass=1.-smoothstep(.055-aa,.055+aa,off);
        below=mix(below,vec3f(.045,.032,.016),collar*footing.y);
        below+=vec3f(5.6,2.3,.56)*glass*footing.y*(1.-.45*smoothstep(0.,.055,off))*f.weather.x;
        let ray=vec3f(d.x,-sink,d.y);
        let o=vec3f(q.x,v.local.y,q.y);
        let near=o+ray*clamp(dot(SUNK_LAMP+vec3f(0.,.05,0.)-o,ray),0.,far)-SUNK_LAMP;
        below+=vec3f(1.,.45,.12)*(.0032*far/(dot(near,near)+.005))*f.weather.x;
    }
    var face=v;
    face.params=vec4f(.08,0.,0.,100.);
    face.satin=0.;
    var rgb=radiance(face,n,vec3f(0.),false,false)+(1.-falls)*below*absorb;
    // Air beaten into the water where a jet lands, rising as fine bubbles.
    let bubbles=fibres(q*95.+vec2f(t*2.1,-t*1.7))*fibres(q*210.-t*3.);
    if !tiered {
        // Archive cascade basin: churning white splash line where the falling
        // sheet hits, fading into lacy aerated plumes lit by moon & lamps.
        let boil_w=fibres(q*22.+vec2f(t*1.1,-t*3.2))*.62+fibres(q*54.-vec2f(t*1.9,t*5.4))*.38;
        let band=gone/(.085+.065*boil_w);
        let impact=exp(-(band*band))*(.45+.75*boil_w+.70*bubbles);
        let drift=exp(-gone*7.5)*smoothstep(.42,.80,boil_w)*.34;
        let up_a=vec2f(q.x+.60,q.y-.16);
        let up_b=vec2f(q.x-.60,q.y-.16);
        let basin_glow=vec3f(.44,.68,.92)*(.11/(dot(up_a,up_a)+.11)+.11/(dot(up_b,up_b)+.11))*f.weather.x;
        let room_l=energy(volume_uv(v.p+vec3f(0.,.18,0.))).rgb*f.weather.x;
        let moon_l=key_colour()*(.28+.40*saturate(f.moon.w*20.))+vault(vec3f(0.,.55,-.83))*.38;
        let foam_c=vec3f(.86,.93,.98)*(level_light(v,outside)*.52+moon_l*.48+room_l*.58+basin_glow*.55);
        rgb+=basin_glow*(.12+.22*impact);
        rgb=mix(rgb,foam_c,saturate(.76*impact+drift));
        return vec4f(rgb,1.);
    }
    let g40=gone/.040;
    let froth=exp(-(g40*g40))*(.35+1.5*bubbles);
    let foam=.75*level_light(v,outside)+select(vec3f(0.),.35*sunk_lamp(vec3f(q.x,v.local.y,q.y)),tiered);
    rgb=mix(rgb,foam,saturate(.62*froth));
    return vec4f(rgb,1.);
}

// Falling water curtain in the archive glasshouse: fine braided accelerating
// threads, thin glossy refracting film between them bending the pink cherry
// orchard and moonlit sky, lacy white foam where the sheet tears and breaks,
// and a boiling splash line with delicate rising mist at the foot.
fn curtain_surface(v:Varying,normal:vec3f,outside:bool)->vec4f {
    let view=normalize(f.eye_time.xyz-v.p);
    let t=fountainClock(115u,v.intrinsic-v.local);
    let front=dot(normal,view)>=0.;
    let base_n=select(-normal,normal,front);
    let x=v.local.x;
    let y=v.local.y;
    let fall=saturate((2.64-y)/2.38);
    // Backing thin-film sheet tags uv.x < 0; front 30 braided ribbons have uv.x >= 0.
    let film_layer=v.uv.x<0.;
    // v.uv.y is gravitational fall time from the weir, so equal travel steps
    // naturally stretch vertically as the falling sheet accelerates.
    let travel=v.uv.y;

    // Fine counter-weaving liquid threads that braid, pinch and speed up as they fall.
    let sway1=.024*sin(y*3.6-t*3.1+x*5.4)+.013*cos(y*7.9-t*5.8-x*8.6);
    let sway2=-.022*sin(y*4.3-t*3.7-x*6.1)+.011*sin(y*9.4-t*6.8+x*10.2);
    let warp1=1.6*(fibres(vec2f(x*4.8,travel*9.5-t*4.4))-.5);
    let warp2=1.9*(fibres(vec2f(x*8.2+11.,travel*15.5-t*6.4))-.5);
    let ph1=(x+sway1)*62.+warp1;
    let ph2=(x+sway2)*104.+warp2;
    let s1=.5+.5*cos(ph1);
    let s2=.5+.5*cos(ph2);
    let fine=fibres(vec2f((x+sway1*.45)*36.,travel*34.-t*12.5))*.62
        +fibres(vec2f((x-sway2*.40)*74.+13.,travel*68.-t*21.5))*.38;
    let s1_p=s1*s1*s1;
    let s2_p=s2*s2*s2*s2;
    let thread=saturate(.68*s1_p+.56*s2_p+.38*smoothstep(.58,.92,fine));
    let cross_k=s1*s2;
    let braid_knot=saturate(cross_k*cross_k*cross_k*2.1);

    // Thin film stretches and tears into elongated vertical gaps between threads.
    let tear_n=fibres(vec2f((x+sway1*.35)*9.2,travel*13.5-t*5.6))*.62
        +fibres(vec2f((x-sway2*.42)*19.5+7.,travel*26.-t*9.8))*.38;
    let tear_open=smoothstep(.12,.72,fall)*smoothstep(.50,.22,tear_n+.38*thread);
    let tear_rim=smoothstep(.04,.30,tear_open)*(1.-smoothstep(.30,.70,tear_open));
    let sheet_cover=1.-.86*tear_open;

    // Cylindrical thread curvature + falling capillary ripples bend light strongly.
    let d_strand=-.54*sin(ph1)-.42*sin(ph2);
    let rip_x=fibres(vec2f(x*22.,travel*28.-t*10.5))-.5;
    let rip_y=fibres(vec2f(x*19.+19.,travel*44.-t*16.0))-.5;
    let weir_roll=exp(-fall*fall*180.)*.55;
    let n=normalize(base_n+vec3f(d_strand*.74+rip_x*.56,rip_y*.46+weir_roll,0.));
    let facing=saturate(abs(dot(n,view)));
    let edge=(1.-facing)*(1.-facing);
    let fres=.04+.96*pow5(1.-facing);

    // Refracted sightline through the thin film: moonlit sky above and bent pink
    // cherry-blossom canopies warped across each cylindrical thread.
    let refr=refract(-view,n,.7502);
    let sky_refr=vault(refr)*.55;
    let bend=vec2f(x*.62+refr.x*1.65+n.x*.44,y*.46+refr.y*1.45+n.y*.28);
    let clus=fibres(bend*vec2f(3.8,3.4))*.58+fibres(bend*vec2f(9.2,8.1)+5.3)*.42;
    let limb=1.-abs(2.*fibres(bend*vec2f(6.4,2.5)+13.7)-1.);
    let canopy=smoothstep(.16,.46,bend.y)*(1.-smoothstep(.90,1.22,bend.y));
    let pink_hi=vec3f(.86,.38,.52);
    let pink_lo=vec3f(.16,.07,.14);
    let tree_lit=f.sky_tint.rgb*(.24+.58*f.air.x+.32*saturate(f.moon.w*24.));
    let blossom=mix(pink_lo,pink_hi,smoothstep(.28,.76,clus))*tree_lit;
    let branch=smoothstep(.76,.92,limb)*canopy*.62;
    let orchard_mix=smoothstep(.22,.66,clus)*canopy;
    let orchard=mix(sky_refr*(.36+.64*smoothstep(.18,.72,y*.42)),blossom,orchard_mix)*(1.-branch);
    // Dark glossy water absorption in troughs; focused refractive caustic in threads.
    let lens=.55+.85*thread+.40*braid_knot;
    let refr_body=orchard*vec3f(.80,.92,1.)*lens;

    // Physical moonlight, conservatory lamps, cornice weir rail & twin basin uplights
    // calibrated to nocturnal HDR exposure (crisp glints, never blown-out flat white).
    var face=v;
    face.params=vec4f(.07,0.,0.,100.);
    face.satin=0.;
    let spec_room=.72*radiance(face,n,vec3f(0.),false,false);
    let refl=reflect(-view,n);
    let moon_dir=normalize(f.moon.xyz+vec3f(0.,.14,0.));
    let moon_col=key_colour()*(.28+.40*saturate(f.moon.w*24.))+vault(vec3f(0.,.52,-.85))*.42;
    let moon_h=saturate(dot(refl,moon_dir));
    let moon_h2=moon_h*moon_h;
    let moon_h4=moon_h2*moon_h2;
    let moon_h16=moon_h4*moon_h4*moon_h4*moon_h4;
    let dome_h=saturate(dot(refl,normalize(vec3f(-.12,.68,.72))));
    let moon_spec=moon_col*(1.15*moon_h16+.24*dome_h*dome_h*dome_h*dome_h);
    let refl_env=vault(refl)*(.16+.46*fres);

    let around=level_light(v,outside);
    let room_l=energy(volume_uv(v.p+vec3f(0.,0.,.26))).rgb*f.weather.x;
    let weir_glow=vec3f(.84,.92,1.)*(.58*exp(-3.4*max(0.,2.64-y)))*f.weather.x;
    let u1=v.local-vec3f(-.60,.24,.10);
    let u2=v.local-vec3f(.60,.24,.10);
    let basin_up=vec3f(.44,.68,.92)*(.11/(dot(u1,u1)+.14)+.11/(dot(u2,u2)+.14))*f.weather.x;
    let spark=smoothstep(.76,.94,fine)*(1.-.5*tear_open)*(.4+.6*thread);

    // Delicate white aerated lace ONLY where threads braid tightly, tear, or break.
    let weir_lip=exp(-fall*fall*360.)*(.45+.55*s1);
    let fast_foam=smoothstep(.66,.92,fine)*smoothstep(.24,.84,fall);
    let white_break=saturate(.52*braid_knot*smoothstep(.10,.65,fall)+.72*tear_rim+.55*fast_foam+.42*weir_lip);

    // Compact boiling white splash line + soft translucent rising mist at the foot.
    let foot_h=max(0.,y-.25);
    let boil_n=fibres(vec2f(x*13.5+t*.9,foot_h*20.-t*6.4))*.60
        +fibres(vec2f(x*31.-t*1.3,foot_h*38.-t*9.8))*.40;
    let sp_w=.085+.075*boil_n;
    let sp_t=foot_h/sp_w;
    let splash_line=exp(-(sp_t*sp_t))*(.62+.52*boil_n);
    let mist_n=fibres(vec2f(x*3.0+sin(t*.38)*.25,foot_h*3.6-t*.70))*.65
        +fibres(vec2f(x*6.8-t*.48,foot_h*7.4-t*1.15))*.35;
    let mist=exp(-foot_h*3.2)*smoothstep(.28,.86,mist_n)*.52;

    let foam_light=vec3f(.88,.94,1.)*(moon_col*.54+around*.46+room_l*.54+weir_glow*.28+basin_up*.55);
    let spec_total=spec_room+moon_spec+refl_env+(weir_glow+basin_up)*(.18+.52*edge+.44*thread)
        +spark*(moon_col*.75+room_l*.85);
    let foam_amt=saturate(white_break*.74+splash_line*.92+mist*.44);
    let clear_col=refr_body*(.78+.22*(1.-fres))+spec_total;
    let col=mix(clear_col,foam_light*(.78+.36*boil_n)+spec_total*.24,foam_amt);

    // Thin translucent film on backing layer; crisp liquid threads & lacy foam in front.
    var alpha:f32;
    if film_layer {
        alpha=saturate(max((.34+.22*fres)*sheet_cover,max(.82*splash_line,.38*mist)));
    } else {
        let rib_body=(.10+.44*thread*thread+.22*edge)*sheet_cover;
        alpha=saturate(max(rib_body,max(.78*white_break,max(.84*splash_line,.26*mist))));
    }
    alpha*=select(.42,1.,front);
    return vec4f(col,clamp(alpha,0.,.92));
}

// A cord of clear water. It shows the light at its edges and little else, and
// tears into beads as it speeds up. V is the time since it left the stone.
fn stream_surface(id:u32,v:Varying,normal:vec3f,base:vec3f,outside:bool)->vec4f {
    let view=normalize(f.eye_time.xyz-v.p);
    let t=fountainClock(115u,v.intrinsic-v.local);
    let sheet=id==15u;
    // The cascade in water.rs is a curtain of broad ribbons, each many
    // strands across, under a strip of lamps. The fountain throws cords.
    let curtain=sheet && v.params.z<=0.;
    if curtain {
        return curtain_surface(v,normal,outside);
    }
    // Archive cascade splash flecks (id == 17u, .lit(3) -> params.z > 2.).
    // Fountain spray drops use .lit(1) and fall through untouched below.
    if id==17u && v.params.z>2. {
        let front=dot(normal,view)>=0.;
        let n=select(-normal,normal,front);
        let facing=saturate(abs(dot(n,view)));
        let rim=(1.-facing)*(1.-facing);
        let moon_col=key_colour()*(.28+.40*saturate(f.moon.w*24.))+vault(vec3f(0.,.55,-.83))*.40;
        let room_l=energy(volume_uv(v.p+vec3f(0.,.15,.20))).rgb*f.weather.x;
        let u1=v.local-vec3f(-.60,.24,.10);
        let u2=v.local-vec3f(.60,.24,.10);
        let basin_up=vec3f(.48,.72,.96)*(.14/(dot(u1,u1)+.12)+.14/(dot(u2,u2)+.12))*f.weather.x;
        let lit_drop=vec3f(.92,.97,1.)*(level_light(v,outside)*.68+moon_col*.68+room_l*.75+basin_up*.70);
        let sparkle=smoothstep(.48,.88,fibres(vec2f(v.uv.x*37.+t*4.5,v.local.y*19.-t*7.)));
        let col=lit_drop*(.84+.42*rim+.55*sparkle);
        return vec4f(col,saturate(.22+.26*rim+.22*sparkle)*select(.45,1.,front));
    }
    // Zero-gravity floating water pearls (BEAD, id == 20u).
    if id==20u {
        let front=dot(normal,view)>=0.;
        let n=select(-normal,normal,front);
        let facing=saturate(abs(dot(n,view)));
        let fres=.06+.94*pow5(1.-facing);
        let refr=refract(-view,n,.7502);
        let refl=reflect(-view,n);
        var face=v;
        face.params=vec4f(.05,0.,0.,100.);
        face.satin=0.;
        let spec=2.4*radiance(face,n,vec3f(0.),false,false)+vault(refl)*(.55+.65*fres);
        let body=vault(refr)*vec3f(.78,.92,1.)*(.55+.45*facing)+level_light(v,outside)*.22;
        let col=mix(body,spec,saturate(.30+.70*fres))+spec*.45;
        return vec4f(col,saturate(.32+.62*fres)*select(.45,1.,front));
    }
    let ride=v.uv.y-t;
    let lane=select(v.uv.x*61.7,floor(v.uv.x)*3.71,sheet);
    // The pattern falls with the water.
    let lump=vec3f(fibres(vec2f(v.uv.x*4.,ride*31.)),fibres(vec2f(v.uv.x*7.+9.,ride*67.)),
        fibres(vec2f(v.uv.x*4.+31.,ride*29.)))-.5;
    let front=dot(normal,view)>=0.;
    let n=normalize(select(-normal,normal,front)+select(0.,.95,sheet)*lump);
    let facing=saturate(abs(dot(n,view)));
    let edge=pow(1.-facing,2.);
    var cover=1.;
    var white=1.;
    if sheet {
        // Drops of every length, and longer gaps the longer it has fallen.
        let torn=smoothstep(.08,.36,v.uv.y);
        white=smoothstep(.24,.60,v.uv.y);
        let beads=fibres(vec2f(lane,ride*46.))*.62+fibres(vec2f(lane+7.,ride*113.))*.38;
        cover=mix(1.,smoothstep(.34,.50,beads),torn);
    }
    var face=v;
    face.params=vec4f(.12,0.,0.,100.);
    face.satin=0.;
    // A rod of water gathers every lamp behind it into one bright line.
    let shine=2.6*radiance(face,n,vec3f(0.),false,false);
    let warm=select(vec3f(0.),sunk_lamp(v.local),v.params.z>0.);
    let around=level_light(v,outside);
    // Broken water is full of surfaces, so it turns white as it tears.
    let rgb=shine+(.05+.60*edge+.34*white)*(.50*around+.55*warm);
    let glow=max(rgb.r,max(rgb.g,rgb.b));
    let alpha=saturate(.05+.46*edge+.24*white+.8*glow)*cover*select(.35,1.,front);
    return vec4f(rgb/max(.25,saturate(.20+.9*edge+.36*white+glow)),alpha*.92);
}

// Spray has soaked the ground. V runs from the wet stone to the dry.
fn wet_ground(v:Varying,normal:vec3f,dlx:vec3f,dly:vec3f)->vec4f {
    let view=normalize(f.eye_time.xyz-v.p);
    let soil=textureSampleGrad(surfaces,tiles,v.local.xz*.43,1,dlx.xz*.43,dly.xz*.43);
    let grime=textureSampleGrad(surfaces,tiles,v.local.zx*.13+.37,1,dlx.zx*.13,dly.zx*.13);
    let ragged=v.uv.y+1.3*(soil.g-.5)+.9*(grime.b-.5);
    let damp=1.-smoothstep(.40,.95,ragged);
    let film=1.-smoothstep(-.10,.02,ragged);
    var face=v;
    face.params=vec4f(mix(.42,.09,film),0.,0.,100.);
    face.satin=0.;
    let wave=.05*film*(vec2f(fibres(v.local.xz*37.),fibres(v.local.xz*37.+51.))-.5);
    let n=normalize(normal+vec3f(wave.x,0.,wave.y));
    let shine=radiance(face,n,vec3f(0.),false,false)*mix(.22,1.,film);
    let shade=damp*mix(.42,.60,film);
    let glow=max(shine.r,max(shine.g,shine.b))*damp;
    let alpha=saturate(max(shade,glow));
    return vec4f(shine*damp/max(alpha,.001),alpha);
}
