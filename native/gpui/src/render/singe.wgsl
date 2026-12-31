// Surface fire. Only the rising sheets turn towards the current eye. The
// contact footprint stays in the receiver plane, including in reflections.
fn singeSheet(m:mat4x4f,uv:vec2f,paint:vec4f,props:vec4f)->Varying {
    let root=m[3].xyz;
    let eye=(f.eye_time.xyz-root)/max(.0001,distance(f.eye_time.xyz,root));
    let n=m[2].xyz;
    let rise=m[1].xyz;
    let width=paint.x;
    let q=2.*uv-1.;
    var p=root+width*(m[0].xyz*q.x+rise*q.y);
    var clearance=smoothstep(.025,.28,dot(n,eye));
    var st=q;
    if props.w>190.5 {
        let side=cross(eye,normalize(rise));
        let facing=length(side);
        let across=select(m[0].xyz,side/max(.0001,facing),facing>.0001);
        let crown=cross(across,eye)*(1.-smoothstep(.08,.71,facing));
        st=vec2f(q.x,uv.y);
        // Keep the sheet planar at grazing angles. Push the inclined
        // part of its width back into the tangent plane before the depth test.
        let lateral=across-.56*n*dot(n,across);
        let spread=crown-n*dot(n,crown);
        p=root+rise*st.y+width*(lateral*st.x+spread*(st.y-.19));
        clearance=dot(n,p-root)/width;
    }
    return Varying(f.vp*vec4f(p,1.),p,n,st,paint,props,root,clearance,p);
}

fn singePixel(v:Varying,style:u32,pixel:f32)->vec4f {
    let x=v.uv.x;
    let y=v.uv.y;
    let heat=v.params.x;
    let gain=v.params.y;
    let t=v.tint.y;
    let seed=v.tint.z;
    let offset=seed*vec2f(62.1,25.7);

    // Style 190: Charred contact scorch, powdery ash, and glowing coal fissures.
    // Obeys actual room lamps and casts a dark soot apron into the surface.
    if style==190u {
        let p=v.uv+offset;
        let soot_radius=length(v.uv);
        if soot_radius>.98 {return vec4f(0.);}
        let grainy=mix(fibres(p*39.),.5,smoothstep(.021,.064,pixel));
        let lump=fibres(p*5.5);
        let crushed=fibres(p*14.3+lump*1.4);
        let d=soot_radius+.44*(lump-.5)+.24*(crushed-.5)+.14*(grainy-.5);
        let glow=fibres(p*8.+vec2f(0.,-1.2*t));
        // Irregular soot apron blends softly into the surrounding floor/wood.
        let apron=1.-smoothstep(.42,.95,d);
        let char_core=1.-smoothstep(.30,.70,d);
        let cracks=(1.-smoothstep(.004,.052,abs(crushed-.44+.18*(grainy-.5))))*char_core;
        let live=heat*smoothstep(.28,.88,glow+.22*grainy);
        let room=energy(volume_uv(v.p+.06*v.n)).rgb*(.05+.95*f.weather.x)+vec3f(.012,.010,.015);
        let soot_col=vec3f(.007,.006,.007)*room*2.8;
        let pale_ash=vec3f(.095,.082,.074)*room*(.45+1.1*grainy*crushed)*smoothstep(.35,.72,d)*(1.-smoothstep(.65,.92,d));
        let ember_cell=smoothstep(.54,.94,grainy*.82+.44*crushed);
        let coal=live*char_core*(cracks*1.35+.20*glow+.95*ember_cell*smoothstep(.25,.75,glow));
        // True blackbody coal ramp: deep cherry-red up to incandescent amber inside cracks.
        let ember_rgb=vec3f(.82,.038,.001)*coal+vec3f(1.45,.34,.012)*coal*coal;
        let rgb=soot_col+pale_ash+ember_rgb;
        let alpha=max(.95*gain,.98*heat)*(.78*char_core+.34*apron+.45*saturate(coal));
        return vec4f(rgb,saturate(alpha)*v.satin*(1.-smoothstep(.66,.98,soot_radius)));
    }

    let fade=gain*smoothstep(.012,.34,heat);
    // Style 193: Airborne incandescent cinders with shutter-streak motion blur.
    // Pure blackbody orange-white cooling to cherry-red tail — zero rainbow spectrum.
    if style==193u {
        let dx=x+.34*(1.-y)*sin(4.2*y+seed*8.);
        let trail=exp2(-13.*dx*dx)*smoothstep(0.,.78,y)*(1.-smoothstep(.84,1.,y));
        let temp=smoothstep(.15,.92,y)*(.65+.35*fract(seed*17.3));
        let ember=mix(vec3f(1.65,.18,.008),vec3f(6.2,2.65,.42),temp*temp);
        return vec4f(ember,fade*trail);
    }

    // Style 192: Convective soot and smoke plume lit from underneath by the
    // fire itself and from above by the actual room chandeliers.
    if style==192u {
        if y<.10 || v.satin<=0. {return vec4f(0.);}
        let p=vec2f(x*2.2,y*4.8-1.32*t)+offset;
        let curl=vec2f(fibres(p),fibres(p.yx+7.))-.5;
        let q=p+curl*1.45;
        let roll=fibres(q*2.13);
        let wisp=fibres(6.1*q+roll*1.77);
        let edge=fibres(13.*q+wisp*.82);
        let reach=abs(x+.52*curl.x+.18*(roll-.5));
        let trace=1.-smoothstep(.04,.28+.66*y,reach);
        let density=smoothstep(.14,1.02,roll+.40*curl.y+.45*(wisp-.5)+.20*(edge-.5));
        let air=smoothstep(.10,.34,y)*(1.-smoothstep(.60,1.,y))*(1.-smoothstep(.62,.98,abs(x)));
        // Sample the actual room light volume so smoke darkens in dark rooms and
        // takes warm lamp scatter on top billows + fire underglow near the flames.
        let room=energy(volume_uv(v.p)).rgb*(.06+.94*f.weather.x)+overhead()*.12*f.air.x;
        let top_lit=.30+.70*saturate(.55+curl.y+.45*(wisp-.5));
        let soot=vec3f(.016,.014,.016)+room*vec3f(.16,.14,.15)*top_lit*(.65+.55*wisp);
        let underglow=vec3f(.95,.22,.024)*heat*exp(-3.4*(y-.10))*(.35+.65*(1.-roll));
        return vec4f(soot+underglow,fade*.82*air*trace*density*smoothstep(.0,.21,v.satin));
    }

    // Style 191: Physical turbulent flame sheet with blackbody temperature ramp,
    // subtle faint blue pyrolysis foot at the fuel contact, and soot-cooled tips.
    let flow=vec2f(x*1.9,y*3.6-t*2.79)+offset;
    let roll=vec2f(fibres(flow),fibres(flow.yx+14.))-.5;
    let q=vec2f(x,y-t*.87)+roll*vec2f(.22+.68*y,.12);
    let swirl=vec2f(fibres(q*vec2f(4.9,6.2)+offset),fibres(q*vec2f(3.9,7.)+offset.yx))-.5;
    let fold=q+swirl*vec2f(.205,.097);
    let tear=fibres(fold*vec2f(11.,12.)+offset);
    let lace=fibres(fold*vec2f(25.,24.)+1.5*swirl+offset.yx);
    var vein=.5;
    if pixel<.04 {
        let fine=fibres(fold*vec2f(53.,44.)+2.1*swirl+offset);
        vein=mix(fine,.5,smoothstep(.012,.04,pixel));
    }
    let r=abs(fold.x+.073*(tear-.5));
    let fuel=.522+.48*roll.y+.59*swirl.y+.35*(tear-.5)+.26*(lace-.5)+.16*(vein-.5);
    let core=.36-1.28*y-.84*abs(x+.17*roll.x)+.25*swirl.y+.18*(tear-.5);
    let fire=max(core,fuel-y-.38*r-.66*r*r);
    let foot=y-.042-.073*r+.096*roll.y+.085*swirl.x+.075*(lace-.5)+.040*(vein-.5);
    let edge=smoothstep(.0,.039,y)*smoothstep(-.063,.078,foot)
            *(1.-smoothstep(.76,1.,y))*(1.-smoothstep(.54,.98,abs(x)));
    let hot=smoothstep(-.058,.073,fire);
    let temp=smoothstep(.01,.72,fire-.10*y);
    let ribbon=1.-smoothstep(.015,.105,abs(tear-.47+.22*(lace-.5)));
    let thread=(1.-smoothstep(.012,.089,abs(fire-.052)))*smoothstep(.16,.75,vein)*ribbon;
    // Blackbody flame: dark soot-red licking tips -> rich luminous orange -> white-amber core.
    let cool_tip=smoothstep(.42,.82,y)*(1.-temp);
    var colour=mix(vec3f(.52,.018,.001),vec3f(1.85,.28,.006),temp)
              +vec3f(1.65,1.18,.22)*temp*temp*(.45+.95*ribbon)
              +vec3f(1.15,.36,.035)*thread;
    // Subtle hydrocarbon blue-violet pyrolysis base right at the surface contact.
    let base_zone=(1.-smoothstep(.03,.16,y))*smoothstep(.01,.05,y)*(1.-smoothstep(.12,.38,abs(x)));
    colour=mix(colour,vec3f(.16,.34,1.15),base_zone*.38);
    // Cooling soot darkens the ragged top curls into black smoke.
    colour=mix(colour,vec3f(.035,.018,.012),cool_tip*.62);
    let glow=smoothstep(-.22,.074,fire);
    let air=smoothstep(.0,.068+.074*lace,v.satin);
    return vec4f(colour,fade*edge*air*(.66*hot+.16*glow));
}

// The ray enters at -pull on this axis. The cloth pulls towards the
// facing panel at zero. Keep the whole split fixed in the bind mesh.
fn snagged(v:Varying,light:vec3f,dye:vec3f)->vec3f {
    let seam=f.tears[u32(round(v.intrinsic.z))];
    let d=v.local-seam[0].xyz;
    if dot(d,d)>.0256 {return light;}
    // An oblique hit can tug a long thread around a lapel, but only
    // the point where the thread caught splits open.
    let pull=seam[2].w;
    let contact=d+pull*seam[1].xyz;
    if dot(contact,contact)>.0036 {return light;}
    let along=dot(contact,seam[1].xyz);
    let y=dot(d,seam[2].xyz);
    let z=dot(d,cross(seam[1].xyz,seam[2].xyz));
    // Follow the bend of the panel without flipping sides at a crease.
    let x=along*sqrt(1.+z*z/(along*along+.0001));
    let graze=smoothstep(0.,.58,seam[1].w);
    let pixel=min(.018,2./(v.clip.w*f.screen.y*f.screen.z));
    let fine=1.-smoothstep(.0012,.0046,pixel);
    let seed=seam[0].xy*163.+seam[0].z*71.;
    let p=vec2f(x,y)*2.6;
    let clump=fibres(p*vec2f(41.,64.)+seed)-.5;
    let grain=fibres(p*vec2f(89.,147.)+seed.yx)-.5;
    let yarn=(fibres(p*vec2f(147.,573.)+seed)-.5)*fine;
    // A broken, tapered opening follows the pull. Keep the outer nap
    // coarser than the exposed threads so the scuff survives minification.
    let lengthwise=.015+.011*graze+min(.004,pull*.15);
    let u=(x+.009)/(lengthwise+.009);
    let gap=saturate(4.*u*(1.-u));
    let path=.002*sin(128.*x+seed.x)+clump*.005+grain*.003;
    let dy=y-path-max(x,0.)*.32;
    let rough=grain*.004+clump*.006+yarn*.004;
    let width=gap*(.006+.003*graze+rough*.62);
    var dist=max(abs(dy)-width,max(-u,u-1.)*.042)+rough*.79;
    // Fitted jackets join at x=0 in the back. Only unravel stitching
    // reached by this split, leaving the trousers and dresses alone.
    if v.params.w>24. && v.local.z<-.02 && v.local.y>.49*v.tint.w && abs(v.local.x-contact.x)<.02 {
        let opened=abs(v.local.x+.0015*grain)-.002+rough*.35;
        dist=min(dist,max(opened,.55*(dist-.012)));
    }
    let aa=max(.0013,pixel*.65);
    let split=1.-smoothstep(-aa,aa,dist);
    let soot=1.-smoothstep(-.001,.012,dist+rough);
    let dirt=1.-smoothstep(.002,.020,dist+clump*.009+grain*.006);
    let dull=light*(1.-vec3f(.45,.55,.64)*dirt);
    let ash=mix(dull,dull*vec3f(.25,.19,.16),soot*(.84-.32*grain));
    let fold=smoothstep(-.005,.006,dy+.007*grain);
    let crease=dy+.007*smoothstep(-.012,.01,x)-.004+.002*grain;
    let ridge=(1.-smoothstep(.0,.003+aa,abs(crease)))*(1.-smoothstep(.004,.016,abs(x+.002)));
    // Folded charcoal on ivory, pale backing under dark wool.
    let dark=1.-smoothstep(.025,.21,dot(dye,vec3f(.27,.58,.15)));
    let backing=light*vec3f(.09,.034,.042)+dark*f.weather.x*vec3f(.041,.034,.027);
    let lining=backing*(.54+fold+.46*grain+.53*yarn+2.2*ridge);
    let under=mix(ash,lining,split);
    let lift=1.-smoothstep(.0004,.002+aa,abs(dist-.0006));
    let tufts=lift*smoothstep(-.12,.46,grain+.56*clump+.98*yarn+fold*.17);
    let lint=light*.94+vec3f(.29,.25,.19)*f.weather.x;
    let edge=mix(under,lint,tufts*.59);
    // The short crosswise threads start at the actual contact, even if
    // the facing panel is several centimetres away around a curved seam.
    var entry=v;
    entry.local=seam[0].xyz+contact*2.3;
    let layer=1.-smoothstep(.012+abs(x)*.59,.026+abs(x)*.70,abs(z));
    let fray=mix(edge,frayed(entry,edge),.38);
    return mix(light,fray,layer*(1.-smoothstep(.036,.060,length(contact))));
}
