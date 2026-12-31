// Filmed weather: optical rain streaks, swaying far veils, splash crowns,
// raindrop ripples on puddles & river, glass rivulets, gradual wet darkening,
// tumbling snowflakes, snow settling + footprints, shared gusts, and lightning.
// Every entry point early-outs on uniform scalars so dry weather costs nothing.

// Bit 0 of f.storm[2].y = ballroom ceiling removed; bit 1 = pavilion canopy unfurled.
fn weather_roof_bits()->u32 {
    return u32(round(f.storm[2].y));
}

// 1 where point p is exposed to the open sky (or opened ballroom ceiling),
// 0 under intact roofs and under an unfurled terrace pavilion canopy.
fn weather_exposed(p:vec3f)->f32 {
    let bits=weather_roof_bits();
    let on_deck=all(p.xz>f.open_air.xy) && all(p.xz<f.open_air.zw);
    if on_deck {
        if (bits&2u)!=0u && p.y<4.4 && p.x>5. && p.x<11. && p.z>-14.76 && p.z<-9.24 {
            // Soft wet fringe at the canopy eaves.
            let edge=min(min(p.x-5.,11.-p.x),min(p.z+14.76,-9.24-p.z));
            return 1.-smoothstep(.0,.55,edge);
        }
        return 1.;
    }
    if (bits&1u)!=0u && abs(p.x)<9.9 && p.z>=-8.05 && p.z<8.9 {
        return 1.;
    }
    // Outside the hotel footprint (town, streets, river, hills).
    if f.scene.x==0. && (abs(p.x)>24. || abs(p.z)>17.) {
        return 1.;
    }
    return 0.;
}

// Shared gust vector with a travelling wind wave so trees, veil, string lights,
// awnings, rain veils and water ripple in coherent moving squalls.
fn weather_gust(p:vec3f)->vec2f {
    let base=f.storm[0].zw;
    let speed2=dot(base,base);
    if speed2<1e-5 {return vec2f(0.);}
    let dir=base*inverseSqrt(speed2);
    let t=f.eye_time.w;
    let phase=dot(p.xz,dir)*.11-t*1.85;
    let cross_phase=dot(p.xz,vec2f(-dir.y,dir.x))*.17+t*.73;
    let wave=1.+.34*sin(phase)+.18*sin(phase*2.17+cross_phase);
    return base*wave;
}

// Shared vertex-stage gust sway for trees, garden foliage, veil, flags,
// street awnings, and outdoor string lights.
fn weather_sway(style:u32,p:vec3f,local:vec3f,uv:vec2f,finish:vec4f,c0:vec3f,c2:vec3f)->vec3f {
    let base=f.storm[0].zw;
    let speed2=dot(base,base);
    if speed2<1e-5 {return vec3f(0.);}
    let gust=weather_gust(p);
    let speed=length(gust);
    let t=f.eye_time.w;
    // Outdoor trees, conifers, and meadow plants.
    if style==37u && finish.x>.5 && finish.y!=2. {
        let reach=local.y*local.y;
        let flutter=1.+.35*sin(t*3.8+p.x*1.3+p.z*1.7);
        let push=gust*(reach*.038*flutter);
        return vec3f(push.x,-abs(dot(push,push))*.18,push.y);
    }
    // Flags, pennants, and light hanging cloth.
    if style==10u {
        let wave=sin(t*7.2+p.y*9.+p.x*3.1-dot(p.xz,gust)*.4);
        let push=gust*(.012+.008*wave);
        return vec3f(push.x,0.,push.y);
    }
    // Bride's veil billows in outdoor gusts or drafts near the garden arch.
    if style==7u {
        let draft=max(weather_exposed(p),1.-smoothstep(-8.2,-4.0,p.z));
        if draft<=0. {return vec3f(0.);}
        let pin=smoothstep(1.24,1.69,local.y);
        let loose=(1.-pin)*uv.y*draft;
        let flutter=.55+.45*sin(t*4.6+uv.x*6.-local.y*4.5);
        let push=gust*(loose*.042*flutter);
        return vec3f(push.x,loose*min(.09,speed*.007)*flutter,push.y);
    }
    // Striped cafe awnings in the town flutter along their lower hem.
    if style==85u {
        let hem=saturate(.5-local.y);
        let ripple=sin(t*6.4+p.x*2.7+p.z*2.1);
        let lift=min(.11,speed*.009)*hem*hem*(.6+.4*ripple);
        return vec3f(gust.x*.004*hem,lift,gust.y*.004*hem);
    }
    // Outdoor garden tree pearl-light garlands and pergola/arch string lights.
    if (style==4u || style==119u) && p.y>2.2 && p.z<-7.2 {
        let expose=saturate(weather_exposed(p)+.45*(1.-smoothstep(-8.2,-7.1,p.z)));
        if expose<=0. {return vec3f(0.);}
        let swing=sin(t*2.6+p.x*.9+p.z*.7);
        let push=gust*(.010*expose*(.65+.35*swing));
        return vec3f(push.x,0.,push.y);
    }
    // Pergola wisteria leaves & garden foliage on the terrace.
    if (style==113u || style==114u || style==148u) && p.z<-8.0 {
        let flutter=sin(t*4.2+p.x*2.3+p.y*1.9+p.z*2.1);
        let push=gust*(.009*(.55+.45*flutter));
        return vec3f(push.x,0.,push.y);
    }
    return vec3f(0.);
}

// Fast 2-layer hashed concentric raindrop impact ripples in world XZ metres.
// 2x2 centered neighborhood (8 taps total) avoids clipping while staying fast.
// Returns vec3f(slope_x, slope_z, crest_glint). Zero cost when dry or far.
fn rain_ripples(p:vec2f,pixel:f32)->vec3f {
    let rate=f.storm[0].y;
    if rate<=.002 || pixel>.075 {return vec3f(0.);}
    let fade=(1.-smoothstep(.018,.075,pixel))*saturate(rate*1.15);
    let t=f.eye_time.w*(1.05+.22*min(rate,1.8));
    var slope=vec2f(0.);
    var glint=0.;
    for(var layer=0;layer<2;layer++) {
        let scale=select(2.9,5.1,layer==1);
        let q=p*scale+vec2f(f32(layer)*13.7,f32(layer)*29.3);
        let base=floor(q-.5);
        let f_q=q-base;
        for(var j=0;j<=1;j++) {
            for(var i=0;i<=1;i++) {
                let cell=base+vec2f(f32(i),f32(j));
                let h0=grain(cell+vec2f(17.1,5.3));
                let h1=grain(cell+vec2f(41.9,73.7));
                let h2=grain(cell+vec2f(91.3,11.9));
                if h2>saturate(.34+.46*rate) {continue;}
                let period=.68+.62*h0;
                let age=fract(t/period+h1);
                let center=vec2f(f32(i),f32(j))+.26+.48*vec2f(h0,h1);
                let d=f_q-center;
                let r=length(d);
                let front=age*.68;
                let band=r-front;
                if abs(band)>.20 || r<.002 {continue;}
                let env=(1.-age)*(1.-age)*exp(-abs(band)*16.)*smoothstep(.0,.04,age);
                let wave=sin(band*46.);
                let deriv=cos(band*46.)*env;
                slope+=(d/r)*deriv;
                glint+=max(0.,wave)*env;
            }
        }
    }
    return vec3f(slope*(.32*fade),min(1.,glint*.62*fade));
}

// Enhance terrace/ballroom floor Paving with gradual wet darkening, expanded
// puddles, sharper reflections, and concentric raindrop impact rings.
struct WetPaving {
    pigment:vec3f,
    slope:vec2f,
    rough:f32,
    film:f32,
    recess:f32,
    glint:f32,
}
fn wet_paving(p:vec3f,pixel:f32,exposed:f32,pigment:vec3f,slope:vec2f,rough:f32,film:f32,recess:f32)->WetPaving {
    let wet=f.storm[0].x*exposed;
    if wet<=.001 {
        return WetPaving(pigment,slope,rough,film,recess,0.);
    }
    let pool=f.storm[2].x*exposed;
    // Grow standing water in low depressions and stone joints as rain continues.
    let hollow=fibres(p.xz*.18+vec2f(3.1,7.4))*.62+fibres(p.xz*.63+11.2)*.38;
    let extra_pool=smoothstep(.44-.22*pool,.36-.22*pool,hollow-.06*recess)*smoothstep(.15,.70,pool);
    let new_film=saturate(max(film,extra_pool));
    // Wet darkening (saturated porous stone drops ~45-55% in diffuse albedo
    // while keeping rich tonal contrast, matching wet night photography).
    let darken=mix(vec3f(1.),vec3f(.50,.53,.58),wet*(.65+.35*new_film));
    let new_pigment=pigment*darken;
    // Sharper wet reflections: damp stone drops to ~0.16-0.24 roughness for
    // stretched lantern streaks; flat puddles tighten to crisp mirror (~0.025).
    let wet_rough=mix(rough,min(rough,.17+.09*hollow),wet*.92);
    let new_rough=mix(wet_rough,.024,new_film);
    // Concentric raindrop ripples perturb puddle mirrors & wet stone film.
    let rip=rain_ripples(p.xz,pixel);
    let ripple_weight=mix(.09*wet,.32,new_film)*exposed;
    let new_slope=slope*(1.-.85*new_film)+rip.xy*ripple_weight;
    let new_recess=recess*(1.-.75*new_film);
    return WetPaving(new_pigment,new_slope,new_rough,new_film,new_recess,rip.z*mix(.25,1.,new_film));
}

// Wet darkening and slick specular sheen on outdoor stone, iron railings,
// planters, tables, pergola wood, and facades.
struct WetCoat { pigment:vec3f, rough:f32 }
fn wet_surface(p:vec3f,n:vec3f,base:vec3f,rough:f32,exposed:f32)->WetCoat {
    let wet=f.storm[0].x*exposed;
    if wet<=.001 {return WetCoat(base,rough);}
    // Upward faces soak fastest; vertical faces get wet streaked runoff.
    let up=smoothstep(-.15,.75,n.y);
    let streak=fibres(vec2f(p.x*5.2+p.z*4.7,p.y*1.4-f.eye_time.w*.35*f.storm[0].y));
    let soak=wet*mix(.42+.36*streak,1.,up);
    let dark=base*mix(vec3f(1.),vec3f(.46,.49,.54),soak*.82);
    let gloss=mix(rough,min(rough,.13+.14*(1.-up)),soak*.85);
    return WetCoat(dark,gloss);
}

// Snow footprints carved into settled snow: depressed sole/heel oval with a
// subtle pushed rim around the tread. Zero cost when no footprints exist.
fn snow_footprint(p:vec2f)->vec2f {
    if f.prints[0].w<=0. || f.weather.y<=.05 {return vec2f(0.);}
    var press=0.;
    var rim=0.;
    for(var i=0u;i<24u;i++) {
        let fp=f.prints[i];
        if fp.w<=0. {break;}
        let d=p-fp.xy;
        if dot(d,d)>.12 {continue;}
        let s=sin(fp.z);
        let c=cos(fp.z);
        // Local shoe frame: x across sole, y forward along foot.
        let q=vec2f(d.x*c-d.y*s,d.x*s+d.y*c);
        // Forefoot + heel capsule with narrow arch waist.
        let fore=length((q-vec2f(0.,.055))/vec2f(.054,.082));
        let heel=length((q-vec2f(0.,-.078))/vec2f(.044,.054));
        let shoe=min(fore,heel);
        let dent=(1.-smoothstep(.76,1.04,shoe))*fp.w;
        let bank=(smoothstep(.88,1.12,shoe)*(1.-smoothstep(1.12,1.52,shoe)))*fp.w;
        press=max(press,dent);
        rim=max(rim,bank);
    }
    return vec2f(press,rim);
}

// Settled snow on outdoor ledges, railings, planters, tables, fountain rims,
// flowers, and opened rooms. Preserves crystalline sparkle and drifts.
struct SnowCoat { pigment:vec3f, rough:f32, shine:vec3f, cover:f32 }
fn snow_settle(p:vec3f,n:vec3f,pixel:f32,exposed:f32,base:vec3f,rough:f32)->SnowCoat {
    let deposit=f.weather.y*exposed;
    if deposit<=.002 || n.y<.38 {
        return SnowCoat(base,rough,vec3f(0.),0.);
    }
    let up=smoothstep(.38,.86,n.y);
    let drift=fibres(p.xz*1.9+p.y*1.3)*.62+fibres(p.xz*8.4-p.y*2.7)*.38;
    // Slight windward pile-up on railings, planter rims and ledges.
    let ledge_boost=smoothstep(.25,1.15,p.y)*.16;
    let cover=saturate(smoothstep(.28,.82,deposit*.82+drift*.42+ledge_boost- (1.-up)*.55)*up*smoothstep(0.,.14,deposit));
    if cover<=.004 {
        return SnowCoat(base,rough,vec3f(0.),0.);
    }
    // Fine snow grain and anti-aliased crystalline sparkle under lamps/moon.
    let crystal=mix(fibres(p.xz*92.+p.y*61.),.5,smoothstep(.003,.015,pixel));
    let speck=floor(p.xz*140.+p.y*80.);
    let glint_h=grain(speck);
    let spark=smoothstep(.92,.995,glint_h)*(1.-smoothstep(.002,.012,pixel))*cover;
    let snow_albedo=vec3f(.68,.75,.88)*(.74+.36*drift+.18*crystal);
    let new_base=mix(base,snow_albedo,cover*.92);
    let new_rough=mix(rough,.72+.16*crystal,cover);
    let shine=vec3f(.55,.72,1.05)*spark*.42;
    return SnowCoat(new_base,new_rough,shine,cover);
}

// Snow dusting on people's shoulders, collars and hair crowns, plus subtle wet
// cloth darkening when caught outside in rain.
fn weather_person_coat(p:vec3f,local:vec3f,n:vec3f,style:u32,color:vec3f)->vec3f {
    let snow=f.weather.y;
    let wet=f.storm[0].x;
    if snow<=.01 && wet<=.01 {return color;}
    if style==21u || style==26u || style==27u {return color;}
    let exposed=weather_exposed(p);
    if exposed<=.01 {return color;}
    var out=color;
    if wet>.01 {
        let up=smoothstep(-.1,.75,n.y);
        let cloth=select(.45,1.,style!=20u);
        out*=mix(vec3f(1.),vec3f(.54,.57,.62),wet*exposed*up*cloth*.75);
    }
    if snow>.01 && n.y>.46 && local.y>1.08 {
        let shoulders=smoothstep(1.08,1.38,local.y)*smoothstep(.46,.86,n.y);
        let clump=fibres(local.xz*18.+local.y*12.)*.65+fibres(local.xz*47.)*.35;
        let dust=smoothstep(.34,.80,snow*.78*exposed+clump*.48-.28)*shoulders;
        out=mix(out,vec3f(.72,.78,.90)*(.82+.28*clump),dust*.82);
    }
    return out;
}

// Raindrops and gravity-sliding rivulets running down exterior window panes
// and curved greenhouse glass roofs. Zero cost when dry.
fn window_rain_glass(v:Varying,n:vec3f,view:vec3f,base:vec3f,lit:vec4f,pixel:f32)->vec4f {
    let wet=f.storm[0].x;
    if wet<=.002 || pixel>.09 {return lit;}
    // Only exterior windows & greenhouse/station glass get rain outside.
    let exterior=f.scene.x>.5 || v.p.y>4.35 || v.p.z<-7.4 || abs(v.p.x)>9.4 || v.p.z>8.4;
    if !exterior {return lit;}

    let rate=f.storm[0].y;
    let t=f.eye_time.w;
    // Build orthonormal tangent frame on both vertical panes & curved roof vaults.
    let up_ref=select(vec3f(0.,1.,0.),vec3f(0.,0.,1.),abs(n.y)>.94);
    let tx=normalize(cross(up_ref,n));
    let ty=normalize(cross(n,tx));
    let u=dot(v.p,tx);
    let h=dot(v.p,ty);
    // Slight sideways slant from crosswind across the glass face.
    let gust_u=dot(vec3f(f.storm[0].z,0.,f.storm[0].w),tx);
    let slant=clamp(gust_u*.032,-.28,.28);
    let gp=vec2f(u-h*slant,h);

    let fine=1.-smoothstep(.008,.065,pixel);
    var grad=vec2f(0.);
    var drop_mask=0.;
    var wiped=0.;

    // Layer 1: Gravity-sliding rivulets with sinusoidal stick-slip wiggle and
    // trailing micro-beads along each wet track.
    for(var layer=0;layer<2;layer++) {
        let cell_size=select(vec2f(.115,.34),vec2f(.072,.22),layer==1);
        let q=gp/cell_size+vec2f(f32(layer)*7.3,f32(layer)*19.1);
        let speed=(.36+.24*f32(layer))*(.28+.85*min(rate,1.6));
        let col=floor(q.x);
        let col_seed=grain(vec2f(col,f32(layer)*41.+3.7));
        let y_shift=q.y+t*speed*(.55+.75*col_seed);
        let row=floor(y_shift);
        let id=vec2f(col,row);
        let s0=grain(id+vec2f(13.1,29.7));
        let s1=grain(id+vec2f(57.3,11.3));
        let f_cell=vec2f(fract(q.x),fract(y_shift));

        // Sinuous track wobbling horizontally down the glass lane.
        let wig=.24*sin(gp.y*13.5+col_seed*37.)+.11*sin(gp.y*31.+s0*19.);
        let x_pos=.5+wig*(.5+.5*s0);
        // Leading heavy drop slides smoothly with intermittent pause-and-slip.
        let cycle=fract(s1+t*(.18+.22*s0)*(.2+.8*min(rate,1.5)));
        let head_y=1.-cycle-sin(cycle*6.28318)*.09;
        let to_head=vec2f((f_cell.x-x_pos)*cell_size.x,(f_cell.y-head_y)*cell_size.y);
        let r_head=length(to_head*vec2f(1.25,.82));
        let drop_r=(.0055+.0048*s0)*mix(.7,1.25,wet);
        let live=step(.28-.22*wet,s1);
        if r_head<drop_r*1.5 && live>.5 {
            let cap_h=1.-smoothstep(drop_r*.25,drop_r,r_head);
            drop_mask=max(drop_mask,cap_h);
            grad+=to_head*(cap_h/max(drop_r,.001))*1.55;
        }
        // Trail of tiny residual beads left behind above the sliding head.
        let behind=smoothstep(head_y,head_y+.05,f_cell.y)*(1.-smoothstep(.88,1.,f_cell.y));
        let track_dx=(f_cell.x-x_pos)*cell_size.x;
        let track_clear=(1.-smoothstep(.003,.010,abs(track_dx)))*behind*live;
        wiped=max(wiped,track_clear);
        if behind>.05 && abs(track_dx)<.009 && live>.5 {
            let bead_y=(fract(f_cell.y*9.+s0*5.)-.5)*cell_size.y/9.;
            let rb=length(vec2f(track_dx,bead_y));
            let br=.0026+.0022*s1;
            let bd=(1.-smoothstep(br*.2,br,rb))*behind;
            drop_mask=max(drop_mask,bd*.82);
            grad+=vec2f(track_dx,bead_y)*(bd/max(br,.001))*1.05;
        }
    }

    // Layer 2: Clinging micro-droplets across the unwiped misted pane.
    if fine>.01 {
        let g2=gp*44.;
        let c2=floor(g2);
        let f2=fract(g2)-.5;
        let h0=grain(c2+vec2f(3.7,19.1));
        let h1=grain(c2+vec2f(71.3,5.9));
        let off=f2-(vec2f(h0,h1)-.5)*.62;
        let rr=length(off);
        let rad=(.14+.22*h0)*wet;
        let bead=(1.-smoothstep(rad*.3,rad,rr))*step(.36-.28*wet,h1)*(1.-.85*wiped)*fine;
        drop_mask=max(drop_mask,bead*.75);
        grad+=off*(bead/max(rad,.05))*.75;
    }

    // Refracted & reflected highlights on every water dome on the glass.
    let drop_n=normalize(n+tx*grad.x*.95+ty*grad.y*.95);
    let refl=reflect(-view,drop_n);
    let room_glint=gallery_light(refl,.045)*(.28+.85*f.weather.x);
    let sky_glint=dome(refl)*(.55+.65*f.air.x)+vec3f(.72,.84,1.22)*f.storm[1].w*.85;
    let rim=pow(1.-saturate(abs(dot(drop_n,view))),2.6);
    let bead_light=(room_glint*1.15+sky_glint*(.48+1.1*rim))*drop_mask;
    // Faint misty condensation film between wiped rivulet tracks.
    let mist=wet*(1.-.78*wiped)*.11*(.5+.5*fibres(gp*6.5));
    let mist_col=mix(vec3f(.10,.13,.19),vec3f(.24,.20,.17),f.weather.x*.45)*mist;
    let out_rgb=lit.rgb+bead_light+mist_col;
    let out_a=clamp(lit.a+drop_mask*.34+mist*.55,0.,.92);
    return vec4f(out_rgb,out_a);
}

// Cloud internal illumination for two-stroke lightning plus brooding storm
// underside darkening when storming. Zero cost when dry and clear.
fn weather_cloud_light(d:vec3f,bearing:f32,mass:f32,body_y:f32,sides:vec4f,light:vec3f)->vec3f {
    let dark=f.storm[2].z;
    let flash=f.storm[1].w;
    if dark<=.001 && flash<=.001 {return light;}
    var out=light;
    if dark>.001 {
        // Darken thick cloud bellies into bruised storm slate while preserving
        // subtle moonlit tops so lightning has dramatic contrast.
        let belly=mix(.36,.78,body_y);
        out=mix(out,out*belly*vec3f(.78,.84,1.02)+vec3f(.008,.012,.024)*(1.-body_y),dark);
    }
    if flash>.001 {
        let bolt=f.storm[1].xyz;
        let ang=distance(d,bolt);
        // Volumetric internal scatter: thin cloud edges and interior creases
        // glow electric blue-white from inside the anvil.
        let core=exp(-ang*ang*24.)*1.55+exp(-ang*ang*5.2)*.78;
        let trans=.32+1.28*exp(-mass*4.4)+.75*body_y;
        let lateral=dot(sides,vec4f(.25));
        // Subtle branching fork glimpsed inside the semi-opaque cloud core.
        let wiggle=fibres(vec2f(bearing*36.,d.y*18.))-.5;
        let fork=exp(-abs((d.x-bolt.x)+wiggle*.055)*65.)*smoothstep(.04,.22,d.y)*exp(-ang*ang*14.);
        let bolt_col=vec3f(.66,.80,1.26)*flash;
        out+=bolt_col*(core*trans*(.65+.55*lateral)+fork*1.65);
    }
    return out;
}

// Sky dome modulation: deepens overcast dusk into stormy slate and throws an
// atmospheric horizon flash during lightning strikes.
fn weather_sky_mod(d:vec3f,col:vec3f)->vec3f {
    let dark=f.storm[2].z;
    let flash=f.storm[1].w;
    if dark<=.001 && flash<=.001 {return col;}
    var out=col;
    if dark>.001 {
        let gloom=mix(vec3f(.016,.022,.038),vec3f(.032,.042,.064),exp(-4.*max(0.,d.y)));
        out=mix(out,out*.42+gloom,dark*.68);
    }
    if flash>.001 {
        let bolt=f.storm[1].xyz;
        let mu=saturate(dot(d,bolt));
        let glow=pow(mu,6.)*.52+exp(-abs(d.y)*.8)*.14;
        out+=vec3f(.52,.66,1.08)*flash*glow;
    }
    return out;
}

// Directional + specular lightning flash lighting across town, mountains,
// terrace, streets and river. Zero cost between strikes.
fn weather_lightning_ground(p:vec3f,n:vec3f,albedo:vec3f,view:vec3f,rough:f32,outdoor:f32)->vec3f {
    let flash=f.storm[1].w;
    if flash<=.001 || outdoor<=.001 {return vec3f(0.);}
    let bolt=f.storm[1].xyz;
    let nl=saturate(dot(n,bolt)*.78+.22);
    let r=reflect(-view,n);
    let spec_p=mix(140.,14.,rough*rough);
    let spec=pow(saturate(dot(r,bolt)),spec_p)*(1.-rough*.85)*(.12+.88*f.storm[0].x);
    let rim=pow(1.-saturate(dot(n,view)),3.)*.22;
    let col=vec3f(.68,.81,1.22)*(flash*outdoor);
    return col*(albedo*nl*.72+(spec+rim)*.65);
}

// Valley air & rain-mist scattering during storms and lightning flashes.
fn weather_valley_air(lit:vec3f,delta:vec3f,d:f32)->vec3f {
    let rain=f.storm[0].y;
    let flash=f.storm[1].w;
    if rain<=.002 && flash<=.001 {return lit;}
    let ray=delta/max(d,.001);
    var out=lit;
    if rain>.002 {
        // Distant grey-blue rain mist softens mountain ridges and far roofs.
        let dist_m=max(0.,d-16.);
        let veil=1.-exp(-dist_m*(.0022+.0026*min(rain,1.8)));
        let mist_col=mix(vec3f(.032,.044,.072),vec3f(.14,.18,.24),f.air.x)*f.sky_tint.rgb;
        out=mix(out,mist_col,veil*.58);
    }
    if flash>.001 {
        let bolt=f.storm[1].xyz;
        let forward=.25+.75*pow(saturate(.5+.5*dot(ray,bolt)),4.);
        let air_depth=1.-exp(-max(0.,d-8.)*.0065);
        out+=vec3f(.46,.58,.96)*(flash*forward*air_depth*.45);
    }
    return out;
}

// River rain ripples, wind chop, and lightning sheen.
fn weather_river_slope(p:vec2f,pixel:f32)->vec2f {
    let rate=f.storm[0].y;
    let gust=f.storm[0].zw;
    if rate<=.002 && dot(gust,gust)<.2 {return vec2f(0.);}
    var extra=vec2f(0.);
    if rate>.002 {
        extra+=rain_ripples(p,pixel).xy*.55;
    }
    if dot(gust,gust)>.2 {
        let w=gust*.018;
        let chop=fibres(p*vec2f(2.4,3.1)-f.eye_time.w*w*22.)-.5;
        extra+=w*chop*.65;
    }
    return extra;
}

// Town & street wet darkening, puddle ripples, and lightning finish.
fn weather_town_finish(v:Varying,n:vec3f,albedo:vec3f,lit:vec3f,pixel:f32)->vec3f {
    let wet=f.storm[0].x;
    let flash=f.storm[1].w;
    if wet<=.001 && flash<=.001 {return lit;}
    var out=lit;
    let view=normalize(f.eye_time.xyz-v.p);
    let up=smoothstep(.25,.88,n.y);
    if wet>.001 {
        // Wet roofs and street cobbles darken and catch sharp sky/lantern glints.
        out*=mix(vec3f(1.),vec3f(.62,.65,.70),wet*(.28+.48*up));
        if up>.2 {
            let rip=rain_ripples(v.intrinsic.xz,pixel);
            let wn=normalize(n+vec3f(rip.x,0.,rip.y)*.22);
            let refl=reflect(-view,wn);
            let fres=pow(1.-saturate(dot(wn,view)),4.);
            let sky_r=dome(normalize(vec3f(refl.x,max(.04,refl.y),refl.z)));
            out+=sky_r*(fres*.42*wet*up)+vec3f(.55,.68,.88)*(rip.z*.08*up);
        }
    }
    if flash>.001 {
        out+=weather_lightning_ground(v.p,n,albedo,view,mix(.55,.16,wet*up),1.);
    }
    return out;
}

// Vertex-stage lamp & lightning illumination for raindrops, rain veils,
// splash crowns, and snowflakes. Uses only VERTEX_FRAGMENT uniform buffers!
fn weather_sprite_light(p:vec3f,base:vec3f,is_rain:bool)->vec4f {
    // Cool ambient night sky / moon illumination.
    var sky_col=mix(vec3f(.20,.28,.44),vec3f(.65,.74,.86),f.air.x);
    var warm=vec3f(0.);
    var lamp_catch=0.;

    // 1. Live practical lights (ballroom chandeliers, lamps near eye).
    for(var i=0u;i<4u;i++) {
        let lp=f.practicals[i];
        if lp.center.w<=0. {break;}
        let d=lp.center.xyz-p;
        let d2=dot(d,d);
        let reach=lp.center.w;
        if d2>reach*reach*1.4 {continue;}
        let att=1./(.35+d2*.42)*(1.-smoothstep(reach*.55,reach*1.18,sqrt(d2)));
        warm+=lp.power.rgb*(att*.18);
        lamp_catch+=att*.55;
    }

    // 2. Street lanterns along the town quays and avenues.
    if f.boulevard[0].w>0. && f.air.x<.95 {
        let gas=pow(max(f.lamps.rgb,vec3f(0.)),vec3f(2.2))*(1.-.9*f.air.x);
        for(var i=0u;i<16u;i++) {
            let bl=f.boulevard[i];
            if bl.w<=0. {break;}
            let d=bl.xyz-p;
            let d2=dot(d,d);
            if d2>95. {continue;}
            let att=1./(.45+d2*.28)*(1.-smoothstep(5.5,9.7,sqrt(d2)));
            warm+=gas*(att*.85);
            lamp_catch+=att*.75;
        }
    }

    // 3. Terrace railing lanterns (every ~4.8m along z = -16.94, y = 1.24)
    //    and warm ballroom doorway spill at (0, 2.4, -8.0).
    if f.scene.x==0. && f.weather.x>.1 {
        let rail_x=clamp(round(p.x/4.78)*4.78,-23.9,23.9);
        let to_rail=vec3f(rail_x,1.28,-16.94)-p;
        let rd2=dot(to_rail,to_rail);
        if rd2<38. {
            let att=1./(.22+rd2*.45)*(1.-smoothstep(3.2,6.1,sqrt(rd2)));
            warm+=vec3f(1.35,.82,.38)*(att*1.15);
            lamp_catch+=att*1.1;
        }
        let to_arch=vec3f(clamp(p.x,-3.4,3.4),2.4,-7.9)-p;
        let ad2=dot(to_arch,to_arch);
        if ad2<64. {
            let att=1./(.85+ad2*.22)*(1.-smoothstep(4.0,8.0,sqrt(ad2)));
            warm+=vec3f(1.25,.84,.48)*(att*.62);
            lamp_catch+=att*.65;
        }
    }

    // 4. Lightning flash makes every rain streak, veil and splash flare silver-blue.
    let flash=f.storm[1].w;
    let bolt_light=vec3f(.78,.90,1.35)*(flash*select(.95,1.45,is_rain));
    let lit=base*(sky_col+bolt_light)+warm*mix(vec3f(1.),base,.35)*select(.92,1.25,is_rain);
    return vec4f(lit,saturate(lamp_catch+flash*.75));
}

// Vertex placement for weather sprite kinds 7 (far swaying rain veil),
// 8 (3D splash crown), and 9 (tumbling varied-size snowflake).
fn weather_sprite_vertex(kind:f32,pos:vec4f,tint:vec4f,uv:vec2f,clip_in:vec4f,px:f32,w:f32)->Spark {
    if clip_in.z < -.5 {return Spark(clip_in,uv,vec3f(0.),0.);}
    var clip=clip_in;
    let bits=u32(fract(pos.w)*1048576.);
    let lo=bits&1023u;
    let hi=(bits>>10u)&1023u;
    let base_fade=smoothstep(.28,1.0,clip.w);

    // Kind 7: Far swaying grey-blue rain curtain / sheet.
    if kind<7.5 {
        let seed=f32(lo)/1023.;
        let slant=f32(hi)/511.;
        let width_m=abs(tint.w);
        let height_m=width_m*1.65;
        let right=normalize(vec3f(f.vp[0].x,f.vp[1].x,f.vp[2].x));
        let gust=weather_gust(pos.xyz);
        let shear=vec3f(gust.x,0.,gust.y)*(.16*slant);
        let world_off=right*(uv.x*width_m*.5)+vec3f(0.,uv.y*height_m*.5,0.)+shear*uv.y;
        clip=steady(f.vp*vec4f(bendPoint(pos.xyz+world_off),1.));
        let lit=weather_sprite_light(pos.xyz,tint.rgb,true);
        return Spark(clip,uv,lit.rgb*base_fade,7.+seed*.98);
    }

    // Kind 8: Animated 3D rain splash crown on stone, railing, planter, river.
    if kind<8.5 {
        let life=f32(lo)/1023.;
        let seed=f32(hi)/1023.;
        let grow=.35+1.15*sqrt(life);
        let span=clamp(px*grow,2.2,46.);
        let right=normalize(vec3f(f.vp[0].x,f.vp[1].x,f.vp[2].x));
        let up=vec3f(0.,1.,0.);
        let world_s=abs(tint.w)*grow;
        // Anchor bottom of splash crown on the impact surface; droplets leap up.
        let off=right*(uv.x*world_s)+up*((uv.y*.5+.5)*world_s*.88);
        clip=steady(f.vp*vec4f(bendPoint(pos.xyz+off),1.));
        let lit=weather_sprite_light(pos.xyz,tint.rgb,true);
        let fade=base_fade*min(1.,span/2.5)*smoothstep(0.,.12,life)*(1.-smoothstep(.62,1.,life));
        return Spark(clip,uv,lit.rgb*fade,8.+clamp(life*.95+.02*seed,.01,.99));
    }

    // Kind 9: Tumbling varied-size snowflake with foreshortening & near bokeh.
    let spin=f32(lo)*(6.2831853/1024.);
    let shape=f32(hi&15u)/15.;
    let tumble=f32(hi>>4u)*(6.2831853/64.);
    let foreshorten=.38+.62*abs(cos(tumble));
    let span=clamp(px,1.35,44.);
    let bokeh=smoothstep(4.5,24.,span);
    let c=cos(spin);
    let s=sin(spin);
    let rot_uv=vec2f(uv.x*c-uv.y*s*foreshorten,uv.x*s+uv.y*c*foreshorten);
    let shift=rot_uv*span*clip.w/f.screen.xy;
    clip+=vec4f(shift,0.,0.);
    let lit=weather_sprite_light(pos.xyz,tint.rgb,false);
    // Keep soft foreground bokeh puffs luminous and airy, never opaque discs.
    let energy=lit.rgb*base_fade*min(1.,px/1.35)*mix(1.,.34,bokeh);
    let q_bokeh=floor(bokeh*3.99);
    return Spark(clip,uv,energy,9.+clamp((q_bokeh+shape*.95)*.25,.01,.99));
}

// Fragment shading for weather sprite kinds 2 (optical rain), 7 (rain veil),
// 8 (splash crown), and 9 (tumbling snowflake).
fn weather_sprite_pixel(v:Spark)->vec4f {
    let kind=floor(v.glow);
    let frac=fract(v.glow);
    let x=v.uv.x;
    let y=v.uv.y;

    // Kind 2: Filmed thin optical rain streak — refractive meniscus highlight
    // near the leading tip and lamp-lit glistening edges, never white chalk!
    if kind<2.5 {
        let u=.5+.5*y;
        // Thin refractive filament: crisp narrow core + delicate double-edge glint.
        let core=exp(-x*x*11.);
        let mx=(abs(x)-.38)/.22;
        let meniscus=exp(-mx*mx)*.48;
        let along=smoothstep(-1.,-.35,y)*(1.-smoothstep(.84,1.,y));
        // Raindrop leading head beads brighter; trailing motion tail tapers softly.
        let hu=(u-.16)/.14;
        let head=exp(-hu*hu)*(.55+1.35*frac);
        let tail=.11+.28*(1.-u)*(1.-u);
        let shimmer=.82+.18*sin(u*19.+frac*27.);
        let intensity=(core*(tail+head)+meniscus*(.18+head*.65))*along*shimmer;
        return vec4f(v.color*intensity,1.);
    }

    // Kind 7: Far swaying grey-blue rain curtain / veil.
    if kind<7.5 {
        let edge=(1.-smoothstep(.25,1.,abs(x)))*(1.-smoothstep(.30,1.,abs(y)));
        let t=f.eye_time.w;
        let su=vec2f(x*7.5+frac*31.,y*1.35+t*2.6+frac*17.);
        let streak=fibres(su)*.62+fibres(su*vec2f(2.4,1.6)+9.1)*.38;
        let curtain=smoothstep(.24,.82,streak)*edge;
        return vec4f(v.color*curtain,1.);
    }

    // Kind 8: Animated 3D rain splash crown (expanding ring + leaping droplet prongs).
    if kind<8.5 {
        let life=frac;
        let q=vec2f(x,y);
        // Horizontal impact ring at the base (y ≈ -0.65).
        let ring_d=length(vec2f(x,(y+.65)*3.1));
        let ring_r=.22+.70*life;
        let rd=(ring_d-ring_r)/.11;
        let ring=exp(-rd*rd)*(1.-life*.65);
        // 5 leaping crown droplets following ballistic arcs upward from center.
        let ang=atan2(y+.72,x);
        let prongs=pow(saturate(.5+.5*cos(ang*5.+life*2.1)),5.);
        let r_arc=length(vec2f(x,y+.72));
        let peak_r=.18+.68*sin(life*2.4);
        let rc=(r_arc-peak_r)/.14;
        let crown=exp(-rc*rc)*prongs*step(-.72,y);
        let dot_hit=exp(-dot(q-vec2f(0.,-.65),q-vec2f(0.,-.65))*28.)*(1.-smoothstep(.0,.35,life));
        let alpha=(ring*.72+crown*1.15+dot_hit*.9)*(1.-smoothstep(.72,1.,max(abs(x),abs(y))));
        return vec4f(v.color*alpha,1.);
    }

    // Kind 9: Tumbling crystalline/clumped snowflake with near-camera bokeh.
    let bokeh=floor(frac*4.)/3.;
    let shape=fract(frac*4.);
    let r=length(v.uv);
    let ang=atan2(y,x);
    // 6-armed stellar crystal + organic asymmetric clumping (NOT a round dot!).
    let arms=cos(ang*6.+shape*6.28)*.18+cos(ang*3.-shape*4.1)*.11+cos(ang*9.+shape*11.)*.06;
    let crystal_r=r/(1.+arms*(1.-bokeh*.75));
    let flake=1.-smoothstep(.16+.35*bokeh,.86,crystal_r);
    let core=exp(-r*r*mix(7.5,2.4,bokeh));
    let texture=.72+.28*cos(ang*6.+r*9.+shape*12.);
    let intensity=mix(flake*texture*.68+core*.52,core*.55+flake*.28,bokeh);
    return vec4f(v.color*intensity,1.);
}
