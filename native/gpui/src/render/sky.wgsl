// skylight.wgsl bakes the fields once. Lighting and sky controls stay live.
fn planet_light(d:vec3f,b:Satellite,behind:vec3f)->vec3f{
    let axis=b.direction.xyz;
    let radius=b.direction.w;
    let lens=distance(axis,d)/radius;
    if lens>2.47 {return behind;}
    let zenith=select(vec3f(0.,1.,0.),vec3f(0.,0.,1.),abs(axis.y)>.96);
    let u=normalize(cross(axis,zenith));
    let v=cross(u,axis);
    let point=vec2f(dot(d,u),dot(d,v))/radius;
    let q=mat2x2f(.955,-.296,.296,.955)*point;
    let tint=b.tint.rgb;
    var image=behind+tint*.094*exp(-6.2*max(0.,lens-.90));
    let fade=clamp(.0013/radius,.002,.23);
    if lens<1.+.5*fade{
        let z=sqrt(max(0.,1.-dot(q,q)));
        let lit=saturate(dot(vec3f(q,z),normalize(vec3f(-.72,.75,.37))));
        let storm=fibres(q*vec2f(2.4,9.7)+3.2*z);
        let strip=fibres(vec2f(q.x+storm*.25,q.y*39.+1.43*storm));
        let band=.56+.47*storm+.336*strip;
        let rim=pow(1.-z,2.85);
        let globe=tint*(.117+1.5*lit)*band+rim*(tint*1.81+vec3f(.2,.28,.42));
        image=mix(image,globe,1.-smoothstep(1.-fade,1.+fade,lens));
    }
    if b.tint.w>.5 && (q.y<0. || lens>1.) {
        let a=length(q*vec2f(1.,3.85));
        let rings=smoothstep(1.14,1.18+fade,a)*(1.-smoothstep(1.85,1.88+fade,a));
        let cut=smoothstep(.012,.039+fade,abs(a-1.59));
        let fine=.65+.28*cos(a*179.)+.068*sin(a*56.);
        let ring_light=mix(tint,vec3f(.98,.854,.69),.38)*(.48+.81*fine);
        image=mix(image,ring_light,rings*cut*fine);
    }
    return image;
}
fn polar_ribbons(d:vec3f)->vec3f {
    let t=f.eye_time.w*.051;
    let phi=atan2(d.x,-d.z);
    let shift=.17*sin(phi*2.+t)+.048*sin(phi*7.-t*2.);
    var col=vec3f(0.);
    for(var j=0;j<3;j++){
        let k=f32(j);
        let across=d.xz*(4.+k*.61)+t*(1.+k*.33);
        let fold=fibres(across*1.9);
        let stripe=fibres(across*vec2f(51.,76.))*.5+.45;
        let y=d.y-(.22+shift+.116*k+.12*fold);
        let amplitude=exp(-5.36*abs(y))*smoothstep(-.033,.026,y);
        let hue=mix(vec3f(.021,.606,.42),vec3f(.421,.054,.64),smoothstep(.04,.19,y+.041*k));
        col+=hue*stripe*amplitude*(.35+.62*fold);
    }
    return col*smoothstep(.02,.14,d.y)*(1.-smoothstep(.73,.96,d.y));
}

// The atlas stores lateral slope, signed albedo and depth. Probe the
// neighbouring shoulder toward the light for sheltered snow and mist.
fn ridge_light(d:vec3f,site:vec2f,rock:vec3f,twilight:f32,solar:f32,lower:vec3f)->vec3f {
    let day=f.air.x;
    let across=dot(vec2f(-d.z,d.x),f.moon.xz);
    let along=dot(d.xz,f.moon.xz);
    let offset=vec2f(.008*across,min(.499-site.y,.006+.064*f.moon.y));
    let shoulder=textureSampleLevel(sky_map,tiles,site+offset,0.);
    let sun=saturate(f.moon.w*55.);
    let shadow=sun*smoothstep(.016,.18,rock.z*(1.-shoulder.w)-shoulder.z);
    let key=saturate(.21+.72*f.moon.y+.89*rock.x*across-.58*along);
    let light=key*sun*(1.-.78*shadow);
    let shade=mix(vec3f(.005,.008,.026),vec3f(.032,.06,.091),day);
    let fill=mix(vec3f(.033,.049,.109),vec3f(.19,.221,.288),day);
    let rim=mix(mix(vec3f(.145,.16,.25),vec3f(1.65,1.31,.98),day),vec3f(1.09,.56,.32),twilight);
    let stone=shade+max(0.,rock.y)*(fill+rim*light)+rim*(.044*light*day);
    let towns=f.lamps.rgb*f.lamps.rgb*(2.8*max(0.,-rock.y)*(1.-day)*f.foothills.z);

    // Reuse the seamless wind field to let banks of vapour settle at
    // different heights. The nearest forest stays darker than the far crags.
    let uv=vec2f(site.x+f.eye_time.w*f.clouds.y*.24,clamp(.64+.72*d.y,.501,.998));
    let wind=textureSampleLevel(sky_map,tiles,uv,0.);
    let bank=wind.x+.34*wind.w;
    let height=d.y-.021-.092*(bank-.66);
    let layer=exp(-138.*height*height)*bank;
    let air=mix(vec3f(.053,.072,.148),vec3f(.399,.473,.574),day);
    let mist=mix(air,lower,saturate(.17*layer+.23*solar+.54*f.horizon.w));
    let scatter=mist*(1.-.23*shadow)+lower*solar*solar*(.86*layer+.26*rock.z*twilight);
    let city=smoothstep(.34,.95,f.foothills.z);
    let plain=1.-smoothstep(.15,.95,f.sky_tint.w);
    let depth=max(.061,rock.z)*(.7+1.12*layer)+(.2+.83*city+.94*plain)*layer;
    let fog=1.-exp(-mix(f.air.y,sqrt(f.air.y),plain*.76)*depth);
    return mix(stone,scatter,fog)+towns*(1.-.64*fog);
}

// Distant districts beyond the near meshes. Intersect the sightline with
// a cylinder in world metres so the roofs track a moving or reflected eye.
fn far_district(d:vec3f,behind:vec3f,air:vec3f,radius:f32,lots:f32)->vec3f {
    let eye=f.eye_time.xz;
    let ray=normalize(d.xz);
    let along=dot(eye,ray);
    let range=sqrt(max(0.,radius*radius+along*along-dot(eye,eye)))-along;
    let y=f.eye_time.y-f.channel.z+range*d.y/length(d.xz);
    if range<1. || y<=0. || y>117. {return behind;}
    let p=eye+ray*range;
    let seed=f.channel.w+lots;
    let u=fract(atan2(p.x,-p.y)*.159154943+seed*.00731)*lots;
    let id=vec2f(floor(u),seed);
    let rnd=grain(id);
    let town=f.foothills.z;
    let width=6.283185*radius/lots;
    let x=(fract(u)-.5)*width;
    let tangent=vec2f(-p.y,p.x)/radius;
    let cluster=smoothstep(.26,.77,fibres((p-tangent*x)*.0048+seed));
    let roof=(15.+town*(11.+78.*rnd*rnd*rnd))*(.34+.66*cluster);
    let local=x+width*.16*(grain(id+7.)-.5);
    let inset=.181+.218*grain(id+23.)-.09*step((.82+.24*grain(id+2.))*roof,y);
    let aa=1.62*range/(f.screen.y*f.screen.z);
    let sdf=max(abs(local)-width*inset,y-roof);
    let cover=(1.-smoothstep(-aa,aa,sdf))*smoothstep(0.,22.,y);
    let face=smoothstep(-aa,aa,local-width*(grain(id+52.)-.5)*.44);
    let key=dot(tangent,f.moon.xz)*saturate(f.moon.w*55.);
    let day=f.air.x;
    let fog=1.-exp(-.00156*range*sqrt(f.air.y));
    let shade=mix(vec3f(.008,.011,.03),vec3f(.072,.094,.123),day);
    let tint=mix(shade,air,fog)*(.78+.33*rnd+.41*key*(face-.5));
    let panes=vec2f(local*.42,y*.305);
    let lamps=grain(floor(panes)+id*47.);
    let window=exp(-19.*dot(fract(panes)-.5,fract(panes)-.5))*smoothstep(.8,1.,lamps);
    let windows=mix(window,.016,smoothstep(.84,1.83,aa));
    let glow=f.lamps.rgb*f.lamps.rgb*windows*(1.-day)*(.45-.33*fog);
    return mix(behind,tint+glow,cover*smoothstep(.32,.8,town));
}
// One sample for the low deck and a slower one for cirrus. Both move in
// front of the celestial bodies, behind the mountain silhouettes.
fn cloud_light(d:vec3f,bearing:f32,behind:vec3f,twilight:f32,solar:f32,
               corona:vec3f,lower:vec3f,upper:vec3f)->vec3f {
    let day=f.air.x;
    let cover=f.clouds.x;
    let phase=f.eye_time.w*f.clouds.y;
    let h=clamp(.5+asin(clamp(d.y,0.,1.))*.318309886,.5005,.9995);
    let deck=textureSampleLevel(sky_map,tiles,vec2f(bearing+phase-.30,h),0.);
    let wisp=textureSampleLevel(sky_map,tiles,vec2f(bearing+phase*.73-.27,h),0.).w;
    let field=deck.x+.072*(wisp-.49);
    let density=smoothstep(.579-cover*.30,.754-cover*.30,field)*smoothstep(0.,.32,cover);
    let tangent=dot(vec2f(-d.z,d.x),f.moon.xz);
    let edge=saturate(.26+2.25*(deck.y+deck.z*tangent));
    let powder=.08+.32*(1.-density)+1.32*edge+.16*smoothstep(.4,.70,wisp);
    let shadow=mix(vec3f(.020,.015,.048),vec3f(.09,.169,.311),day);
    let bright=mix(vec3f(.082,.055,.11),vec3f(1.05,1.04,1.09),day);
    let dark=mix(shadow,vec3f(.061,.049,.113),twilight);
    let lit=mix(bright,mix(vec3f(.212,.235,.319),vec3f(.615,.27,.193),solar),twilight);
    let body=dark+lit*(powder*.84)+corona*solar*(.14+.57*day)*(.42+.69*powder);
    let tint=max(f.horizon.w,f.zenith.w);
    let shade=mix(body,lower*(.18+.32*day)+upper*(.28+.24*day)+body*.36,.65*tint);
    let bank=smoothstep(.015,.17,d.y);
    let silk=smoothstep(.495,.74,wisp)*bank*.23*smoothstep(.03,.56,cover);
    let high=mix(behind,mix(dark+lit*.92,shade,tint),silk);
    let cloud=mix(high,shade,density*bank*(.79+.2*cover));
    return cloud+corona*density*(1.-density)*bank*(.29+.79*day)*(.37+solar);
}
fn dome(d:vec3f)->vec3f {
    let bearing=atan2(d.x,select(-d.z,1.,abs(d.y)>=1.))*.159154943+.5;
    let relief=f.sky_tint.w;
    let site=vec2f(bearing+f.clouds.z,clamp(d.y/max(.032,relief)+.10,.001,.499));
    let ridge=textureSampleLevel(sky_map,tiles,site,0.);
    let ridges=smoothstep(0.,.04,relief);
    let ridge_mask=mix(smoothstep(-.12,.004,d.y),ridge.w,ridges);

    let day=f.air.x;
    let twilight=4.*day*(1.-day);
    let distance_sun=distance(f.moon.xyz,d);
    let source=saturate(f.moon.w*55.);
    let solar=exp(-distance_sun*1.87)*source;
    let night=vec3f(.119,.079,.197)+vec3f(.135,.045,.056)*solar;
    let sunset=solar*solar*(.37+.63*smoothstep(.01,.18,d.y));
    let dawn=vec3f(.284,.455,.791)+vec3f(1.23,.32,.034)*sunset;
    let low=mix(mix(night,vec3f(.8,1.02,1.26),day),dawn,twilight);
    let high=mix(vec3f(.0032,.0064,.037),vec3f(.044,.198,.53),day);
    let lower=mix(low,pow(f.horizon.rgb,vec3f(2.2)),f.horizon.w);
    let upper=mix(mix(high,vec3f(.025,.057,.189),twilight*.98),pow(f.zenith.rgb,vec3f(2.2)),f.zenith.w);

    var col=lower*(.27+day*.32);
    if ridge_mask<1. && ridges>0. {
        // Uncover the terrain data at bilinearly filtered silhouette texels.
        let rock=ridge.rgb/max(.001,1.-ridge.w);
        col=mix(col,ridge_light(d,site,rock,twilight,solar,lower),ridges);
    }
    if ridge_mask>0. {
        let veil=exp(-4.7*max(0.,d.y));
        let rise=mix(smoothstep(.004,.524,d.y),1.-veil,.38+.62*day);
        let layer=d.y-.139;
        let band=exp(-91.*layer*layer);
        let afterglow=vec3f(.421,.11,.053)*band*(.108+1.23*solar)*(1.-f.horizon.w);
        let light=mix(vec3f(.65,.74,1.),vec3f(1.,.875,.72),day);
        let corona=mix(light,vec3f(1.,.615,.387),twilight);
        var space=mix(lower,upper,rise)+(1.-day)*afterglow;
        space+=corona*(.395/(1.+distance_sun*distance_sun*31.))*source;
        if f.air.w>0. && d.y>.1 && day<1. {
            // Equal-area disk. A single star field crosses the azimuth seam
            // and keeps the same density directly overhead.
            let cell=d.xz*(264.*sqrt(2./(1.+d.y)));
            let seed=grain(floor(cell));
            let dv=fract(cell)-vec2f(grain(floor(cell)+1.),grain(floor(cell)+4.))*.72-.14;
            let star=exp(-23.*dot(dv,dv))*smoothstep(1.-.007*f.air.w,1.,seed);
            space+=vec3f(.72,.82,1.26)*star*(1.-day)*smoothstep(.112,.41,d.y)*sqrt(f.air.w);
        }
        if f.moon.w>0. {
            let radius=f.moon.w;
            let h=distance_sun/radius;
            let edge=clamp(.0016/radius,.002,.26);
            if h<1.+edge {
                let z=sqrt(saturate(1.-h*h));
                // Project onto the disk without a pole at high elevation.
                let axial=(dot(d,f.moon.xyz)+d.y)/(1.+f.moon.y);
                let uv=(d.xz-axial*f.moon.xz)*(1.34-.34*z)/radius;
                let rough=.47*fibres(uv*3.3)+.33*fibres(uv*7.1)+.2*fibres(uv*19.);
                let disk=vec3f(1.,.916,.799)*(.42+.404*z+.83*smoothstep(.23,.78,rough)+day*3.7);
                space=mix(space,disk,1.-smoothstep(1.-edge,1.+edge,h));
            }
            space+=corona*.18/(1.+h*h*.245);
        }
        for(var i=0u;i<u32(f.lamps.w);i++){
            space=planet_light(d,f.orbs[i],space);
        }
        if f.air.z>0. && d.y>.02 && d.y<.96 {space+=polar_ribbons(d)*f.air.z;}
        if f.clouds.x>0. && d.y>0. {
            space=cloud_light(d,bearing,space,twilight,solar,corona,lower,upper);
        }
        col=mix(col,space,ridge_mask);
    }
    if f.foothills.z>.32 && d.y>-.025 && d.y<.32 {
        let air=lower*mix(.57,.22,smoothstep(.17,.95,relief));
        let far=far_district(d,col,air,934.,368.);
        let near=far_district(d,far,air,563.,174.);
        col=mix(col,near,smoothstep(-.025,.012,d.y));
    }
    if f.air.y>1. {
        let fog=(f.air.y-1.)*.21*exp(-3.2*max(0.,d.y));
        let air=mix(vec3f(.12,.094,.22)+day*vec3f(.58,.61,.64),lower,.64*f.horizon.w);
        col=mix(col,air,fog);
    }
    return col*f.sky_tint.rgb;
}

// Perspective continuation of the vista. Use the same surface for the last
// band of the mesh and the background, including reflected or rolled views.
fn highland(p:vec2f)->vec2f {
    let ridges=fibres(p*.0082+f.channel.w);
    let bend=vec2f(p.x-104.,p.y-f.channel.y+56.);
    let west=8.*sin((p.x+104.)*.038)*smoothstep(105.,256.,-p.x);
    let outlet=mix(f.channel.x,f.channel.y,smoothstep(-104.,104.,p.x));
    let into_hills=smoothstep(0.,171.,-bend.y);
    let meander=49.+83.*sin(.012*p.y+.52)+32.*sin(.027*p.y+1.2);
    // Distances to the straight quay, quarter-circle and winding section.
    // Take the nearer branch in the inside of the bend.
    let quay=length(vec2f(max(bend.x,0.),p.y-outlet-west));
    let river=length(vec2f(p.x-mix(160.,meander,into_hills),max(bend.y,0.)));
    let channel=select(min(quay,river),abs(length(bend)-56.),all(bend>vec2f(0.)));
    let width=f.foothills.y*mix(1.,1.45+2.17*ridges,into_hills);
    let bank=select(120.,channel-width,width>0.);
    let height=24.*ridges*ridges*smoothstep(0.,86.,bank)*min(1.,f.foothills.x);
    return vec2f(height,bank);
}
// Low pitched roofs, lit frontages and lanes. Cast a short ray through
// each lot to distinguish the sunlit roofs from their shaded walls.
fn hamlet(p:vec2f,d:vec3f,base:vec3f,population:f32,range:f32)->vec3f {
    let turn=mat2x2f(.903,.431,-.431,.903);
    let parcel=turn*p/8.2+1.12*vec2f(fibres(p*.018+15.),fibres(p*.013));
    let across=turn*d.xz;
    let id=floor(parcel-.145*across);
    let rnd=grain(id);
    let size=vec2f(.16,.19)+.093*vec2f(grain(id+9.),grain(id+12.));
    let height=.16+.13*rnd;
    let local=parcel-id-.5-.19*(vec2f(grain(id+31.),grain(id+39.))-.5);
    let side=select(vec2f(-1.),vec2f(1.),across>=vec2f(0.));
    let slab=(local*side+size)/max(abs(across),vec2f(.001));
    let h=max(0.,min(height,min(slab.x,slab.y)));
    let face=local-across*h;
    let box=abs(face)-size;
    let house=step(max(box.x,box.y),.0001)*step(.001,h);
    let wall=select(0.,1.,h<height);
    let u=select(face.x,face.y,slab.x<slab.y);
    let glazing=vec2f(abs(u)-.101,h-.48*height);
    let windows=wall*exp(-283.*dot(glazing,glazing))*step(.16,grain(id+sign(u)));
    let sun=.81+.43*step(0.,face.x)*sign(dot(turn[0],f.moon.xz));
    let roof=mix(vec3f(.09,.069,.108),vec3f(.34,.23,.19),f.air.x)*sun;
    let building=mix(roof,base*.49,wall);
    let lamp=f.lamps.rgb*f.lamps.rgb*(1.-f.air.x);
    let glow=lamp*(.028+.021*rnd)*saturate(1.-length(local));
    let lot=mix(base*.62+glow,building+windows*lamp*(1.3+rnd),house);
    let village=population*smoothstep(.22,.62,rnd);
    let lod=smoothstep(.55,1.74,range/(f.screen.y*f.screen.z));
    return mix(base,mix(lot,base+glow,lod),village);
}
fn valley_floor(d:vec3f)->vec3f {
    let drop=f.eye_time.y-f.channel.z;
    let ground=drop/max(.001,-d.y);
    // Interpolate the first hillside between altitude slices. It conceals
    // both the river and the lights in the next valley.
    let stride=min(24.,drop*.68)/8.;
    var gap=0.;
    var range=ground;
    for(var i=8;i>=0;i--){
        let y=f32(i)*stride;
        let ray=ground*(1.-y/drop);
        let h=y-highland(f.eye_time.xz+d.xz*ray).x;
        if h<=0. {
            let t=select(-h/max(.0001,gap-h),0.,i==8);
            range=ray-stride*ground/drop*t;
            break;
        }
        gap=h;
    }
    let p=f.eye_time.xz+d.xz*range;
    let slope=highland(p);
    let day=f.air.x;
    let woods=fibres(p*.0294+12.);
    let brush=fibres(p*.152);
    let tree=mat2x2f(.47,.72,-.72,.47)*p;
    let needles=.62*fibres(tree)+.38*fibres(tree*2.6);
    let inland=smoothstep(104.,170.,length(p));
    let bank=slope.y+inland*(7.*(woods-.5)+3.*(brush-.5));
    let forest=smoothstep(.25,.75,woods+.045*slope.x+.27*brush-.16)*min(1.,f.foothills.w*1.6);
    let lit=saturate(.56+.24*(slope.x-highland(p+f.moon.xz*5.).x));
    let moss=mix(vec3f(.029,.041,.106),vec3f(.175,.27,.226),day);
    let valley=moss*(.57+.94*lit)*(.41+.65*needles+.54*brush)*(.97-.56*forest);
    var col=valley;
    if bank<.75 {
        let flicker=fibres(p*vec2f(.52,2.1)+f.eye_time.w*.35)-.5;
        let reflection=vec3f(d.x+flicker*.094,-d.y+flicker*.19,d.z);
        let delta=reflection-f.moon.xyz;
        let gleam=saturate(f.moon.w*51.)/(1.+dot(delta,delta)*310.);
        let wet=f.water.rgb*vec3f(.11,.125,.235)+vec3f(.074,.032,.052);
        let sky=mix(wet,vec3f(.32,.52,.69),day)*(.86+.51*flicker);
        let moon=vec3f(1.,.67,.35)*gleam*(.57+.99*flicker);
        col=mix(col,(sky+moon)*(.38+.62*inland),1.-smoothstep(-1.,.75,bank));
    } else {
        let plots=smoothstep(.29,.75,.94*woods+.51*brush-.052*slope.x);
        let build=plots*(1.-.67*forest)+.54*exp(-abs(bank-11.)*.13);
        col=hamlet(p,d,col,saturate(build*f.foothills.z*1.5)*inland,range);
    }
    col+=f.lamps.rgb*f.lamps.rgb*(1.-day)*f.foothills.z*exp(-.46*abs(bank-1.7))*(.13+.17*needles);
    let mist=mix(vec3f(.058,.025,.097),vec3f(.266,.4,.578),day);
    let depth=1.-exp(-.00156*range*f.air.y);
    return mix(col,mist,depth*.89)*f.sky_tint.rgb;
}
fn lowlands(d:vec3f)->vec3f {
    let raised=smoothstep(5.,22.,f.eye_time.y)*(1.-smoothstep(.03,.48,f.water.w));
    let amount=raised*smoothstep(0.,.027,-d.y);
    if amount<=0. {return dome(d);}
    let ground=valley_floor(d);
    if amount>=1. {return ground;}
    return mix(dome(d),ground,amount);
}

fn beyond(d:vec3f)->vec3f {
    if d.y>=0. || f.water.w==0. {return lowlands(d);}
    // Continue a flooded basin to the optical horizon with the same sky
    // and light as the nearer reflection. No flat dark band at the rim.
    let dist=abs(d.y);
    let ripple=fibres(d.xz*vec2f(191.,144.)+vec2f(659.,357.)*d.y+f.eye_time.w*.31)-.5;
    let visibility=smoothstep(0.,.026,dist);
    let v=normalize(vec3f(d.x+ripple*.013*visibility,dist+ripple*.043*visibility,d.z));
    let far=mix(dome(v),f.water.rgb*vec3f(.03,.055,.08),.16+.17*visibility+.15*ripple);
    if f.water.w*visibility>=1. {return far;}
    return mix(lowlands(d),far,f.water.w*visibility);
}
