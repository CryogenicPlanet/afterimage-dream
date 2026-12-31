// Negative diameter on an unbent point marks a highlight fixed to a
// facet. The existing cross filter supplies its diffraction spikes.
fn ribbon_spark(clip:vec4f,p:vec3f,uv:vec2f,tint:vec4f)->Spark {
    let view=normalize(f.eye_time.xyz-p);
    let w=max(clip.w,.04);
    let angle=dot(view,vec3f(-2.2,1.1,3.4));
    let stage=dot(p.xz,vec2f(.78,.29))+.93*f.eye_time.w+angle;
    let flare=pow(saturate(.5+.5*cos(stage*3.+tint.g*17.)),7.);
    let size=clamp(-tint.w*f.screen.z*f.screen.y*.5/w,2.,178.);
    let delta=uv*size*(.46+.54*flare)*w/f.screen.xy;
    let phase=stage+1.37*tint.r;
    let colour=.5+.5*cos(phase*2.1+vec3f(0.,2.094,4.188));
    let amplitude=(.52+flare*(2.91+tint.r))*smoothstep(.45,1.45,w);
    let beam=(colour*colour*colour+.71*tint.b*flare+.049)*amplitude;
    return Spark(clip+vec4f(delta,0.,0.),uv,beam,-1.);
}

// Both faces share one marquetry. x is signed distance across the band in
// metres, y runs in baluster pitches. At the join x and the normal reverse.
fn ribbon_enamel(v:Varying,stone:vec3f,pixel:f32,across:vec3f)->vec3f{
    let half_w=v.params.x;
    let pitch=v.params.y;
    let gold=v.local;
    let view=normalize(f.eye_time.xyz-v.p);
    let n=normalize(v.n);
    let along=cross(n,across);
    let level=dot(n,view);
    let face=abs(level);
    let aa=clamp(.55*pixel,.0006,.028);
    let fine=1.-smoothstep(.008,.041,pixel);
    let u=abs(v.uv.x);
    let k=v.uv.y-round(v.uv.y*.5)*2.;
    let q=vec2f(u,k*pitch);
    let major=fract((v.uv.y+1.)*.25)>.5;
    let size=min(half_w*.53,pitch*.75)*select(.61,1.,major);
    let r=length(q)/size;
    let a=atan2(q.x,q.y+.00001);
    let t=f.eye_time.w;
    let outer=u/half_w;
    let edge=abs(outer-.774);
    let joint=inlay_line((fract(k*7.+.5)-.5)*pitch/7.,.004,aa);
    let lane=1.-smoothstep(.023,.027,edge);
    let lip=inlay_line((edge-.025)*half_w,.009,aa);
    let ticks=inlay_line((edge-.056)*half_w,.019,aa)*joint;
    let track=inlay_line((outer-.618)*half_w,.008,aa);
    let line=max(max(lip,ticks),track);
    // Compass and crescent alternate along the meridian. Pinstripes across
    // the moonstone disappear before their spacing falls under a pixel.
    let h=aa/size;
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
    let facet=step(0.,sin(a*8.))*.52+.18;
    let star=1.-smoothstep(petal-h,petal+h,r);
    let eclipse=length(q/size-vec2f(0.,.205));
    let crescent=(1.-smoothstep(.54-h,.54+h,r))*smoothstep(.54-h,.54+h,eclipse);
    let sun=inlay_line(r-petal,.012,h);
    let pin=inlay_line(r-.097,.023,h);
    let jewel=select(crescent,star*facet,major);
    let brass=max(line,max(engraved,select(0.,max(pin,max(sun,.43*thread)),major)));
    let radial=(across*v.uv.x+along*q.y)/(size*r+.0001);
    let bevel=clamp((margin-.079)*78.,-1.,1.)*cut*sign(r-.858)+.3*jewel*sin(8.*a);
    let rail=clamp((edge-.025)*74.,-1.,1.)*lip*sign(outer-.774);
    let slope=radial*bevel+across*rail*sign(v.uv.x);
    let normal=normalize(n+.54*slope*sign(level));
    let ray=reflect(-view,normal);
    let sky=dome(ray);
    let mirror=gallery_light(ray,.21);
    let rim=pow(1.-face,3.);
    // A continuous coordinate for streaks of inclusions in the obsidian.
    // One component changes sign every lap to follow the single edge.
    let spin=v.uv.y*3.14159265/v.params.z;
    let lane_x=v.uv.x*vec2f(cos(spin),sin(spin));
    let tile=vec2f(lane_x.x+.47*lane_x.y,v.p.x*.18+v.p.z*.19);
    let cloud=fibres(tile*5.)+.36*fibres(tile*27.);
    let phase=dot(ray,vec3f(4.9,2.8,-5.1))+3.35*cloud+t*.34;
    let sheen=.5+.5*cos(phase+vec3f(0.,2.0944,4.1888));
    let fire=sheen*sheen*sheen;
    let ink=stone*(.068+.086*cloud);
    let shell=vec3f(.11,.145,.19)+.23*sheen;
    let fleck=pow(.5+.5*cos(a*2.+r*2.+.33*t),12.);
    let metal=gold*(vec3f(.29,.2,.15)+mirror*.86+sky*.81+(.15+.84*fleck)*inset);
    var colour=ink*(1.-.64*inset)+.076*rays*dial*fire;
    colour=mix(colour,shell,max(lane*(.69-.57*joint),jewel));
    colour=mix(colour,metal,brass);
    colour+=sky*(.106+.34*rim)+mirror*(.006+.076*rim);
    // Glancing light splits across the facets in the glass. Keep the
    // caustics long in the direction of the path and broken across it.
    let vein=fibres(vec2f(u*248.+tile.y*.74,tile.y*17.));
    let grit=grain(floor((v.p.xz+lane_x*.5)*vec2f(276.,187.)));
    let speck=mix(.5,grit,.22+.78*fine);
    let scratch=pow(saturate(vein),4.)*(.22+1.54*speck);
    let prong=pow(.5+.5*cos(outer*19.+tile.y*4.1+phase*.53),10.);
    let aperture=pow(.5+.5*cos(tile.y*2.4+phase*.47),5.);
    let spray=(.048+.60*scratch)*(prong+.43*aperture);
    let scatter=spray+.71*lane+.078*brass+.28*lip;
    colour+=fire*scatter*(.42+2.24*speck*speck);
    // Approximate lantern reflections in the tangent plane of the glass.
    let bounce=vec2f(dot(ray,across),dot(ray,along))*1.17/max(face,.096);
    let path=v.uv+vec2f(bounce.x,bounce.y/pitch);
    let d=vec2f(abs(path.x)-(half_w-.09),(path.y-round(path.y*.25)*4.)*pitch);
    let lamp=select(vec3f(.13,.46,.91),vec3f(1.,.49,.17),level>0.);
    let shine=dot(d,d*vec2f(1.,.21));
    colour+=(lamp+fire*(.18+3.*scratch))*.004/(.002+shine);
    colour*=1.-.7*smoothstep(half_w-.24,half_w-.10,u);
    return colour*(.41+.59*f.weather.x);
}

// Narrow reflected lines follow the turned lips of the fittings. Their
// hue changes with the reflected environment and the cuts in the metal.
fn ribbon_alloy(v:Varying,base:vec3f,n:vec3f)->vec3f {
    let view=normalize(f.eye_time.xyz-v.p);
    let face=abs(dot(n,view));
    let rim=pow(1.-face,2.);
    let ray=reflect(-view,n);
    let horizon=dome(ray);
    let strip=gallery_light(ray,v.params.x);
    let phase=dot(ray,vec3f(7.3,-6.2,4.9))+.71*v.p.x+.42*v.p.z+.68*f.eye_time.w;
    let hue=.5+.5*cos(phase+vec3f(0.,2.0944,4.1888));
    let fire=hue*hue*hue;
    let reflection=pow(.5+.5*cos(phase*1.07+.56*v.p.z),4.);
    let spray=grain(floor((v.p.xz+v.local.y*.36)*255.));
    let occlusion=.58+.42*saturate(dot(n,vec3f(-.41,1.,.28)));
    let exposure=(.25+.75*f.weather.x);
    let metal=v.params.y;
    let polish=base*(.063+v.params.z*.63+occlusion*.088);
    let sheen=mix(vec3f(.051),base,metal);
    let reflected=(strip*.6+horizon*1.12)*(.44+.57*metal+.52*rim);
    let brilliance=.045+.84*smoothstep(.09,.61,base.r);
    let streak=(fire+.052)*reflection*(.34+1.61*spray*spray)*metal*metal*brilliance;
    return (polish+reflected*sheen+streak*(.67+1.56*rim))*exposure;
}
