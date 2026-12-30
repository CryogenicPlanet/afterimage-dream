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
    if style==190u {
        // Fractures stay put as the heat retreats through them.
        let p=v.uv+offset;
        let soot_radius=length(v.uv);
        if soot_radius>.97 {return vec4f(0.);}
        let grainy=mix(fibres(p*39.),.5,smoothstep(.021,.064,pixel));
        let lump=fibres(p*6.);
        let crushed=fibres(p*14.3+lump*1.4);
        let d=soot_radius+.38*(lump-.5)+.23*(crushed-.5)+.16*(grainy-.5);
        let glow=fibres(p*8.+vec2f(0.,-1.4*t));
        let soot=1.-smoothstep(.38,.82,d);
        let live=heat*smoothstep(.31,.91,glow+.25*grainy);
        let cracks=1.-smoothstep(.005,.066,abs(crushed-.43+.21*(grainy-.5)));
        let rim=1.-smoothstep(.005,.056,abs(d-.57));
        let ash=vec3f(.029,.021,.019)*(.22+grainy*crushed*2.4);
        let spark=smoothstep(.52,.93,grainy*.84+.42*crushed);
        let coal=live*(.12*soot+.31*rim*grainy+soot*(cracks*.41+.28*glow+1.23*spark));
        let rgb=ash+vec3f(.74,.034,.001)*coal+vec3f(.42,.19,.005)*coal*coal;
        let alpha=max(.97*gain,.99*heat)*(.87*soot+.13*(1.-smoothstep(.5,.93,d))+.81*live*rim);
        return vec4f(rgb,saturate(alpha)*v.satin*(1.-smoothstep(.61,.97,soot_radius)));
    }
    let fade=gain*smoothstep(.012,.34,heat);
    if style==193u {
        let dx=x+.38*(1.-y)*sin(4.2*y+seed*8.);
        let trail=exp2(-11.*dx*dx)*smoothstep(0.,.83,y)*(1.-smoothstep(.86,1.,y));
        let gold=vec3f(4.2,.92,.039)+spectral_order(seed+.34*y)*.51;
        return vec4f(gold,fade*trail);
    }
    if style==192u {
        if y<.12 || v.satin<=0. {return vec4f(0.);}
        let p=vec2f(x*2.3,y*5.-1.36*t)+offset;
        let curl=vec2f(fibres(p),fibres(p.yx+7.))-.5;
        let q=p+curl*1.43;
        let roll=fibres(q*2.13);
        let wisp=fibres(6.1*q+roll*1.77);
        let edge=fibres(13.*q+wisp*.82);
        let reach=abs(x+.54*curl.x+.18*(roll-.5));
        let trace=1.-smoothstep(.04,.3+.68*y,reach);
        let density=smoothstep(.12,1.02,roll+.42*curl.y+.47*(wisp-.5)+.2*(edge-.5));
        let air=smoothstep(.12,.37,y)*(1.-smoothstep(.63,1.,y))*(1.-smoothstep(.65,.98,abs(x)));
        let smoke=mix(vec3f(.19,.063,.018),vec3f(.076,.069,.081)*(.81+.41*wisp),smoothstep(.14,.51,y));
        return vec4f(smoke,fade*.77*air*trace*density*smoothstep(.0,.21,v.satin));
    }

    // Advect broad folds and finer rips at different rates. Fresh fuel at
    // the root stays continuous as the cooling edge tears into filaments.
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
            *(1.-smoothstep(.77,1.,y))*(1.-smoothstep(.56,.99,abs(x)));
    let hot=smoothstep(-.058,.073,fire);
    let intensity=smoothstep(.015,.735,fire-.09*y);
    let ribbon=1.-smoothstep(.015,.105,abs(tear-.47+.22*(lace-.5)));
    let thread=(1.-smoothstep(.012,.089,abs(fire-.052)))*smoothstep(.16,.75,vein)*ribbon;
    let colour=mix(vec3f(.65,.023,.001),vec3f(1.57,.215,.003),intensity)
              +vec3f(.80,.68,.071)*intensity*intensity*(.48+1.09*ribbon)
              +vec3f(1.18,.385,.041)*thread;
    let glow=smoothstep(-.23,.074,fire);
    let air=smoothstep(.0,.068+.074*lace,v.satin);
    return vec4f(colour,fade*edge*air*(.6*hot+.18*glow));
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
