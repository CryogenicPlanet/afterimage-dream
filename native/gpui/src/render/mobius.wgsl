// Restrained incandescent lantern & moonlit bevel glints along the bridge.
// Never paint rainbow confetti; tiny optical highlights catch the rail lamps.
fn ribbon_spark(clip:vec4f,p:vec3f,uv:vec2f,tint:vec4f)->Spark {
    let view=normalize(f.eye_time.xyz-p);
    let w=max(clip.w,.06);
    let angle=dot(view,vec3f(-1.8,.9,2.6));
    let stage=dot(p.xz,vec2f(.55,.32))+.45*f.eye_time.w+angle;
    let flare=pow(saturate(.5+.5*cos(stage*2.4+tint.g*11.)),10.);
    let size=clamp(-tint.w*f.screen.z*f.screen.y*.16/w,1.4,18.);
    let delta=uv*size*(.48+.52*flare)*w/f.screen.xy;
    let warm=mix(vec3f(.78,.86,1.),vec3f(1.,.76,.44),saturate(.55+.45*f.weather.x));
    let amplitude=(.16+flare*.95)*smoothstep(.55,1.8,w)*(.25+.75*f.weather.x);
    return Spark(clip+vec4f(delta,0.,0.),uv,warm*amplitude,-1.);
}

// Both faces share one marquetry. x is signed distance across the band in
// metres, y runs in baluster pitches. At the join x and the normal reverse.
fn ribbon_enamel(v:Varying,stone:vec3f,pixel:f32,across:vec3f)->vec3f{
    let half_w=v.params.x;
    let pitch=v.params.y;
    let gold=v.local;
    let view=normalize(f.eye_time.xyz-v.p);
    let n_raw=normalize(v.n);
    let level=dot(n_raw,view);
    let n=select(-n_raw,n_raw,level>=0.);
    let along=cross(n,across);
    let aa=clamp(.55*pixel,.0006,.028);
    let fine=1.-smoothstep(.008,.041,pixel);
    let u=abs(v.uv.x);
    let k=v.uv.y-round(v.uv.y*.5)*2.;
    let q=vec2f(u,k*pitch);
    let major=fract((v.uv.y+1.)*.25)>.5;
    let size=min(half_w*.53,pitch*.75)*select(.61,1.,major);
    let r=length(q)/max(size,.001);
    let a=atan2(q.x,q.y+.00001);
    let outer=u/max(half_w,.001);
    let edge=abs(outer-.774);
    let joint=inlay_line((fract(k*7.+.5)-.5)*pitch/7.,.004,aa);
    let lane=1.-smoothstep(.023,.027,edge);
    let lip=inlay_line((edge-.025)*half_w,.009,aa);
    let ticks=inlay_line((edge-.056)*half_w,.019,aa)*joint;
    let track=inlay_line((outer-.618)*half_w,.008,aa);
    let line=max(max(lip,ticks),track);

    // Compass and crescent alternate along the meridian. Pinstripes across
    // the inlaid stone disappear before their spacing falls under a pixel.
    let h=aa/max(size,.001);
    let wave=sin(4.*a);
    let petal=.133+.58*pow(saturate(1.-abs(wave)),2.3);
    let margin=abs(r-.858);
    let inset=1.-smoothstep(.94,.958,r);
    let dial=1.-smoothstep(.743,.75,r);
    let tick=inlay_line(sin(a*30.)*.081,.008,h);
    let index=inlay_line(sin(a*6.)*.38,.018,h);
    let minute=tick*(1.-smoothstep(.034,.038,margin))*fine;
    let hour=index*(1.-smoothstep(.069,.075,margin));
    let cut=inlay_line(margin-.079,.011,h);
    let mount=inlay_line(r-.99,.006,h);
    let engraved=max(max(hour,minute),max(cut,mount));
    let thread=inlay_line(r-(.56+.117*cos(a*8.)),.005,h)*fine;
    let rays=inlay_line(sin(a*48.)*.033,.003,h)*fine;
    let facet=step(0.,sin(a*8.))*.45+.24;
    let star=1.-smoothstep(petal-h,petal+h,r);
    let eclipse=length(q/max(size,.001)-vec2f(0.,.205));
    let crescent=(1.-smoothstep(.54-h,.54+h,r))*smoothstep(.54-h,.54+h,eclipse);
    let sun=inlay_line(r-petal,.012,h);
    let pin=inlay_line(r-.097,.023,h);
    let jewel=select(crescent,star*facet,major);
    let brass=max(line,max(engraved,select(0.,max(pin,max(sun,.43*thread)),major)));
    let radial=(across*v.uv.x+along*q.y)/(size*r+.0001);
    let bevel=clamp((margin-.079)*78.,-1.,1.)*cut*sign(r-.858)+.26*jewel*sin(8.*a);
    let rail=clamp((edge-.025)*74.,-1.,1.)*lip*sign(outer-.774);
    let slope=radial*bevel+across*rail*sign(v.uv.x);
    let normal=normalize(n+.48*slope);

    // Continuous natural honed dark slate/obsidian grain following the single edge.
    let spin=v.uv.y*3.14159265/max(v.params.z,.01);
    let lane_x=v.uv.x*vec2f(cos(spin),sin(spin));
    let tile=vec2f(lane_x.x+.47*lane_x.y,v.p.x*.18+v.p.z*.19);
    let cloud=fibres(tile*5.)+.36*fibres(tile*27.);
    let fine_tex=mix(fibres(tile*95.),.5,smoothstep(.005,.025,pixel));
    let scuff=fibres(tile*13.5+vec2f(4.2,9.7));
    let worn_rough=clamp(.22+.26*scuff+.10*(fine_tex-.5)-.10*brass,.12,.58);

    // Real materials: honed dark obsidian stone, pale travertine/mother-of-pearl inlay, aged brass.
    let stone_albedo=stone*(.09+.11*cloud+.05*fine_tex)*(1.-.38*inset);
    let shell_albedo=vec3f(.28,.29,.32)*(.76+.28*cloud);
    let brass_albedo=gold*(.78+.22*fine_tex);
    let shell_mask=max(lane*(.68-.52*joint),jewel);
    var albedo=mix(stone_albedo,shell_albedo,shell_mask);
    albedo=mix(albedo,brass_albedo,brass);
    let metal=saturate(brass*.88);
    let f0=mix(vec3f(.042),brass_albedo,metal);
    // Crevice darkening inside chased grooves and along the gutter curbs.
    let groove_ao=1.-.45*max(cut,joint)*.7;
    let curb_ao=1.-.68*smoothstep(half_w-.34,half_w-.06,u);

    // Real directional moonlight + dusk sky dome irradiance (inverted faces fall
    // naturally into deep shadow so the Möbius twist reads in light & shadow!).
    let day=f.air.x;
    let power=.08+.92*f.weather.x;
    let moon_dir=f.moon.xyz;
    let moon_col=mix(vec3f(.28,.35,.52),vec3f(1.25,1.12,.96),day)*saturate(f.moon.w*55.+.35);
    let sky_up=saturate(.5+.5*normal.y);
    let sky_amb=mix(vec3f(.016,.019,.030),overhead()*1.25+mix(vec3f(.04,.055,.10),vec3f(.28,.36,.48),day),sky_up);
    let ndl_moon=saturate(dot(normal,moon_dir));
    let ndv=max(.001,saturate(dot(normal,view)));
    let ray=reflect(-view,normal);
    let sky_refl=dome(normalize(vec3f(ray.x,max(-.18,ray.y),ray.z)));
    let f_env=f0+(max(vec3f(1.-worn_rough),f0)-f0)*pow5(1.-ndv);
    let moon_spec=ggx_spec(normal,view,ndv,moon_dir,f0,worn_rough,.014)*moon_col*1.9;

    // Physical balustrade lanterns spaced every 4 baluster pitches along both curbs.
    let lp_y=(round(v.uv.y*.25)*4.-v.uv.y)*pitch;
    let lp_x=(half_w-.09)-u;
    let lp_h=.92;
    let to_near=across*(lp_x*sign(v.uv.x))+along*lp_y+n*lp_h;
    let d2_near=dot(to_near,to_near);
    let wi_near=to_near*inverseSqrt(max(1e-5,d2_near));
    let att_near=2.45/(.38+d2_near*.85);
    let lantern_col=vec3f(1.0,.62,.27)*power*(1.-.72*day);
    let diff_near=saturate(dot(normal,wi_near));
    let spec_near=ggx_spec(normal,view,ndv,wi_near,f0,max(worn_rough,.14),.015);
    // Opposite rail lantern contributes softer cross-fill.
    let lp_x2=-(half_w-.09)-u;
    let to_far=across*(lp_x2*sign(v.uv.x))+along*lp_y+n*lp_h;
    let d2_far=dot(to_far,to_far);
    let wi_far=to_far*inverseSqrt(max(1e-5,d2_far));
    let att_far=1.65/(.52+d2_far*.85);
    let diff_far=saturate(dot(normal,wi_far));
    let spec_far=ggx_spec(normal,view,ndv,wi_far,f0,max(worn_rough,.16),.015);

    // Subtle specular reflection of the balustrade lamps in the honed obsidian clearcoat.
    let lantern_direct=lantern_col*(albedo*(1.-.72*metal)*(diff_near*att_near+diff_far*att_far)*.42
        +(spec_near*att_near+spec_far*att_far)*1.35);

    var colour=albedo*(1.-.72*metal)*(sky_amb+moon_col*ndl_moon*.88)
        +f_env*sky_refl*(.38+.52*sky_up)
        +moon_spec
        +lantern_direct;
    // Fine chased gold hairlines catch the nearest lamp softly.
    colour+=brass_albedo*rays*dial*lantern_col*att_near*.12;
    return colour*groove_ao*curb_ao;
}

// Turned bronze, tarnished brass, and blackened ironwork along the Möbius rails
// and clock tower. Obeys moonlight, sky dome, and warm rail lantern pools.
fn ribbon_alloy(v:Varying,base:vec3f,n:vec3f)->vec3f {
    let view=normalize(f.eye_time.xyz-v.p);
    let nn=faceForward(normalize(n),-view,normalize(n));
    let ndv=max(.001,saturate(dot(nn,view)));
    let fres=pow5(1.-ndv);
    let ray=reflect(-view,nn);
    let day=f.air.x;
    let power=.08+.92*f.weather.x;
    let rough=clamp(v.params.x,.14,.78);
    let metal=saturate(v.params.y);
    let f0=mix(vec3f(.04),base,metal);

    let moon_dir=f.moon.xyz;
    let moon_col=mix(vec3f(.26,.34,.50),vec3f(1.22,1.08,.94),day)*saturate(f.moon.w*55.+.35);
    let sky_up=saturate(.5+.5*nn.y);
    let sky_amb=mix(vec3f(.015,.018,.028),overhead()*1.15+mix(vec3f(.04,.055,.095),vec3f(.26,.34,.46),day),sky_up);
    let horizon=dome(normalize(vec3f(ray.x,max(-.18,ray.y),ray.z)));
    let f_env=f0+(max(vec3f(1.-rough),f0)-f0)*fres;

    // Fine brushed patina & wear variation along the metalwork (no noisy pixel grain).
    let patina=.82+.24*fibres(v.p.xz*6.5+v.p.y*3.2)+.10*fibres(v.local.xy*42.);
    let albedo=base*patina;
    let moon_spec=ggx_spec(nn,view,ndv,moon_dir,f0,rough,.014)*moon_col*1.85;
    // Warm bounce from nearby bridge lanterns on lower/inward-facing railings.
    let lamp_dir=normalize(vec3f(-.35,.65,.55));
    let lamp_col=vec3f(1.0,.60,.26)*power*(1.-.70*day);
    let lamp_spec=ggx_spec(nn,view,ndv,lamp_dir,f0,clamp(rough*1.1,.18,.82),.016)*lamp_col*.75;
    let lamp_diff=albedo*(1.-.72*metal)*lamp_col*(.14+.26*saturate(dot(nn,lamp_dir)));
    let occlusion=.46+.54*saturate(.45+.55*nn.y);

    let lit=albedo*(1.-.72*metal)*(sky_amb+moon_col*saturate(dot(nn,moon_dir))*.85)
        +f_env*horizon*(.42+.48*sky_up)
        +moon_spec+lamp_spec+lamp_diff
        +base*v.params.z*(.45+.55*power);
    return lit*occlusion;
}
