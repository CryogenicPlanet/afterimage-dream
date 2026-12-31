// skylight.wgsl bakes the country once. Lighting and sky controls stay live.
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
    let light_dir=normalize(vec3f(-.74,.58,.34));
    let fade=clamp(.0016/radius,.002,.18);
    // Earth's foreground air scatters softly across any body seen through the
    // atmosphere: the unlit night side recedes into the foreground sky rather
    // than glowing with a synthetic rim halo.
    let air_haze=air_light(d);
    let atm_ext=exp(-.085*f.air.y/max(.04,d.y+.03));
    let disc_mask=1.-smoothstep(1.-fade,1.+fade,lens);
    var image=behind;
    // Far-side rings sit behind the globe, shadowed by the planet's own umbra.
    let has_rings=b.tint.w>.5;
    if has_rings {
        let a=length(q*vec2f(1.,3.85));
        let in_ring=smoothstep(1.16,1.20+fade,a)*(1.-smoothstep(1.84,1.88+fade,a));
        if in_ring>.001 && (q.y<0. || lens>1.-fade) {
            let cassini=smoothstep(.010,.034+fade,abs(a-1.58));
            let encke=smoothstep(.004,.014+fade,abs(a-1.78));
            let radial=.58+.22*cos(a*165.)+.11*cos(a*62.+1.2)+.09*fibres(vec2f(a*38.,q.x*6.));
            // Planetary shadow cast across the rings away from light_dir.
            let ring_p=vec3f(q.x,q.y*3.85*0.26,q.y*3.85);
            let along=dot(ring_p,light_dir);
            let perp2=max(0.,dot(ring_p,ring_p)-along*along);
            let shadow=select(1.,smoothstep(.93,1.06,sqrt(perp2)),along<0.);
            let opacity=in_ring*cassini*(.45+.55*encke)*clamp(radial*.68,0.,.88);
            let ring_lit=mix(tint,vec3f(.95,.87,.74),.42)*(.025+.82*shadow*radial)*(1.+1.4*painted())*atm_ext;
            let ring_col=behind*(1.-opacity*.65)+ring_lit*opacity;
            let front=select(1.-disc_mask,1.,q.y<0.);
            image=mix(image,ring_col,front*in_ring);
        }
    }
    if lens<1.+.6*fade {
        let z=sqrt(max(0.,1.-dot(q,q)));
        let n=vec3f(q,z);
        let ndl=dot(n,light_dir);
        let lit=smoothstep(-.08,.12,ndl)*saturate(ndl+.04);
        // Atmospheric band structure and terminator limb darkening (Minnaert-like).
        let storm=fibres(q*vec2f(2.2,8.5)+2.4*z);
        let swirl=fibres(vec2f(q.x*3.6+storm*.55,q.y*22.+1.6*storm));
        let strip=fibres(vec2f(q.x*1.4+swirl*.22,q.y*42.+1.3*storm));
        let band=.52+.36*storm+.24*swirl+.18*strip;
        let limb_dark=pow(max(.04,z),.32);
        // Thin sunlit Rayleigh limb scatter ONLY on the lit crescent, never on the dark side.
        let crescent_rim=pow(max(0.,1.-z),3.4)*smoothstep(.05,.55,ndl);
        let sunlit=tint*(1.12*lit*limb_dark*band)+crescent_rim*(tint*.45+vec3f(.12,.18,.28));
        // Dark hemisphere hides stars behind it while showing Earth's foreground sky veil.
        let sky_veil=mix(air_haze*.78,behind,.58);
        let globe=sky_veil+sunlit*atm_ext;
        // Re-apply foreground rings (q.y < 0) in front of the globe cleanly.
        image=mix(image,globe,disc_mask);
        if has_rings && q.y<0. {
            let a=length(q*vec2f(1.,3.85));
            let in_ring=smoothstep(1.16,1.20+fade,a)*(1.-smoothstep(1.84,1.88+fade,a));
            if in_ring>.001 {
                let cassini=smoothstep(.010,.034+fade,abs(a-1.58));
                let radial=.58+.22*cos(a*165.)+.11*cos(a*62.+1.2);
                let opacity=in_ring*cassini*clamp(radial*.68,0.,.88);
                let ring_lit=mix(tint,vec3f(.95,.87,.74),.42)*(.025+.82*radial)*(1.+1.4*painted())*atm_ext;
                image=mix(image,image*(1.-opacity*.68)+ring_lit*opacity,in_ring);
            }
        }
    }
    return image;
}
fn polar_ribbons(d:vec3f)->vec3f {
    if d.y<.025 {return vec3f(0.);}
    let t=f.eye_time.w*.038;
    // Project onto a curved atmospheric shell (~115 km altitude) so ribbons
    // recede in perspective toward the northern mountains and rise into vertical
    // magnetic-field rays overhead. Negate d.z so North (-Z) is positive.
    let shell_z=1./max(d.y+.14,.14);
    let p=vec2f(d.x,-d.z)*shell_z*.38;
    let phi=atan2(d.x,-d.z);
    let ext=exp(-.095/max(.05,d.y))*smoothstep(.03,.15,d.y)*(1.-smoothstep(.76,.98,d.y));
    var col=vec3f(0.);
    // Four altitude slices trace translucent vertical geomagnetic curtains:
    // crisp emerald oxygen-557.7nm lower skirt fading up into wispy crimson/violet tips.
    for(var j=0;j<4;j++) {
        let k=f32(j);
        let u=k*.3333;
        let alt=1.+.20*k;
        let q=p*alt+vec2f(.12*k,-t*(.18+.06*k));
        let warp=fibres(q*1.25+vec2f(t*.12,k*.7))-.5;
        let fold=fibres(q*2.8+vec2f(warp*1.6,t*.28));
        let meander=sin(q.x*1.8+warp*3.4)+.44*sin(q.x*4.3-t*.9+fold*2.1);
        let band_y=abs(q.y)-(.72+.16*k+.28*meander);
        // Tight bottom ionization boundary; softer, taller diffusion higher up.
        let curtain=exp(-band_y*band_y*mix(19.,5.5,u));
        // Vertical magnetic field-line rays running upward from the lower edge.
        let rays=.38+.62*pow(fibres(vec2f(phi*34.+warp*6.5,d.y*3.2-t*.45+k*.18)),1.7);
        let shimmer=.68+.32*fibres(vec2f(phi*72.+fold*9.,d.y*7.+t*.9));
        let lower=vec3f(.038,.36,.20);
        let mid=vec3f(.045,.24,.24);
        let upper=vec3f(.24,.038,.17);
        let hue=mix(mix(lower,mid,smoothstep(.0,.55,u)),upper,smoothstep(.40,1.,u+.18*(fold-.5)));
        col+=hue*curtain*rays*shimmer*(.38-.07*k);
    }
    return col*ext*.62;
}

// Rows of the panorama, in the order skylight.wgsl writes them.
const PANORAMA=3908.;
const RELIEF_ROWS=704.;
const SHELTER_ROWS=352.;
const CLOUD_ROWS=896.;
fn panorama(u:f32,first:f32,rows:f32,t:f32)->vec4f {
    return textureSampleLevel(sky_map,tiles,vec2f(u,(first+clamp(t*rows,.5,rows-.5))/PANORAMA),0.);
}
fn skyline_tap(k:i32)->f32 {
    let i=u32(k+32768)%32768u;
    let c=textureLoad(sky_map,vec2i(i32((i/2u)%8192u),2112+i32(i/16384u)),0);
    return dot(select(c.xy,c.zw,(i&1u)==1u),vec2f(256.,1.))*(255./131070.);
}
// Height of the outline against the sky at one bearing.
fn skyline(u:f32)->f32 {
    let x=fract(u)*32768.-.5;
    let k=i32(floor(x));
    return mix(skyline_tap(k),skyline_tap(k+1),fract(x));
}
fn pixel_angle()->f32 {return 2./(f.screen.y*f.screen.z);}
// Share of a pixel that lies above the mountains.
fn open_sky(u:f32,y:f32,pixel:f32)->f32 {
    let ridge=skyline(u);
    if abs(ridge-y)>.012+3.*pixel {return step(ridge,y);}
    let w=max(pixel*.8,.00004);
    let e=pixel*.159154943;
    let taps=vec4f(skyline(u-.375*e),skyline(u-.125*e),skyline(u+.125*e),skyline(u+.375*e));
    return dot(saturate(.5+(vec4f(y)-taps)/w),vec4f(.25));
}
// A pane or a distant reflection needs only the mass of the ranges.
fn ridge_sample(site:vec2f)->vec4f {
    let y=site.y-.10;
    let snow=panorama(site.x,0.,RELIEF_ROWS,(y+.04)/.38).z;
    let clear=smoothstep(-.002,.002,y-skyline(site.x));
    return vec4f(mix(vec3f(.018,.024,.045),vec3f(.10,.13,.21),snow)*(1.-clear),clear);
}

// How far the sky is a painted one. The dream finish keeps the clouds, the stars and
// the mountains of the real sky, but gives them the colours of a stage set. The
// hotel is nearest to waking and keeps half of its blue hour.
fn painted()->f32 {return f.mood.x*select(1.,.5,f.scene.x==0.);}
// Clear air. By day a blue gradient, reddened by the length of air the sun
// crosses. By night the full moon stands opposite the sun that has just set:
// it rises through the rose belt above the slate shadow of the earth, and the
// last warm light is behind the hotel.
fn heavens(d:vec3f)->vec3f {
    let day=f.air.x;
    let y=max(0.,d.y);
    let sun=f.moon.xyz;
    let level=length(d.xz);
    let facing=dot(d.xz,sun.xz)/max(.02,level*length(sun.xz));
    var night=vec3f(0.);
    if day<1. {
        let warm=.5-.5*facing;
        let zenith=vec3f(.0068,.0165,.062);
        let dusk=vec3f(.044,.078,.205);
        let slate=mix(vec3f(.070,.098,.190),vec3f(.50,.205,.082),warm*warm);
        // The belt is brightest straight across from the sunset and fades
        // round the sides, where the blue comes down to the hills.
        let rose=mix(vec3f(.235,.108,.165),vec3f(.33,.150,.120),warm);
        let across=facing*facing;
        let by=(y-.135+.060*warm)/.070;
        let belt=exp(-by*by)*(.10+.80*across*across);
        night=mix(zenith,dusk,exp(-2.7*y));
        night=mix(night,slate,exp(-y*y*150.)*.80);
        night=mix(night,rose,belt*.72);
    }
    var light=vec3f(0.);
    if day>0. {
        // Rich azure zenith down to a clean sunlit horizon, warmed toward the
        // sun by Mie forward scattering (stronger at golden hour and low sun).
        let blue=mix(mix(vec3f(.86,.98,1.16),vec3f(.15,.42,.92),1.-exp(-6.5*y)),
            vec3f(.032,.155,.52),1.-exp(-2.1*y));
        // Higher air is lit over a shorter path, so the zenith stays blue.
        let low=1./(max(0.,sun.y)+.045+.12*day);
        let path=low*(1.+2.4*(1.-day)*(1.-day))*mix(1.,.26,1.-exp(-4.5*y))-.9;
        let passed=exp(-vec3f(.048,.132,.280)*max(0.,path));
        let near=saturate(.5+.5*dot(d,sun));
        let n4=near*near*near*near;
        let glow=n4*n4*near*exp(-3.6*y);
        let low_sun=1.-smoothstep(.12,.68,sun.y);
        let golden=mix(.45,1.35,low_sun)+1.15*(1.-day);
        let sun_scatter=vec3f(1.55,1.16,.76)*passed*(.16*pow(near,12.)+.34*pow(near,96.)+.42*glow*golden);
        let warm_belt=vec3f(1.18,.78,.46)*passed*exp(-5.5*y)*n4*(.28*low_sun+.48*(1.-day));
        light=blue*mix(passed,vec3f(dot(passed,vec3f(.3,.5,.2))),.22*(1.-glow))*(.76+.24*near)
            +sun_scatter+warm_belt;
        light*=day*(1.35-.35*day);
    }
    var col=night*(1.-day)*(1.-day)+light;
    let rise=1.-exp(-3.6*y);
    let own=vec2f(f.horizon.w*(1.-rise),f.zenith.w*rise);
    col=mix(col,pow(max(f.horizon.rgb,vec3f(0.)),vec3f(2.2))*(1.-rise)+pow(max(f.zenith.rgb,vec3f(0.)),vec3f(2.2))*rise,own.x+own.y);
    return col;
}
// The sky one looks at. In a dream it is plum over the hills, with an ember belt above
// them, strongest at the moon. Rooms are still lit by the real one.
fn backdrop(d:vec3f)->vec3f {
    let sky=heavens(d);
    let paint=painted()*(1.-f.air.x)*(1.-f.air.x);
    if paint<=0. {return sky;}
    let y=max(0.,d.y);
    let near=saturate(.5+.5*dot(d,f.moon.xyz));
    let glow=near*near*near*saturate(f.moon.w*55.);
    let belt=(y-.139)*8.4;
    let plum=mix(vec3f(.105,.066,.180)+vec3f(.135,.045,.056)*glow,vec3f(.0050,.0072,.040),smoothstep(.004,.56,y))
        +vec3f(.421,.11,.053)*((.10+.62*glow)/((1.+belt*belt)*(1.+belt*belt)));
    return mix(sky,plum,paint*(1.-max(f.horizon.w,f.zenith.w)));
}
// heavens() straight up. Everything lit by the sky asks for this one, so it
// skips the terms that vanish at the zenith.
fn overhead()->vec3f {
    let day=f.air.x;
    let night=vec3f(.0093,.0207,.0716)*(1.-day)*(1.-day);
    var sky=night;
    if day>0. {
        let path=(1./(max(0.,f.moon.y)+.045+.12*day))*(1.+2.4*(1.-day)*(1.-day))*.268-.9;
        let blue=vec3f(.046,.182,.540)*exp(-vec3f(.048,.132,.280)*max(0.,path));
        sky+=blue*(.86+.14*f.moon.y)*day*(1.35-.35*day);
    }
    return mix(sky,pow(max(f.zenith.rgb,vec3f(0.)),vec3f(2.2)),f.zenith.w*.973);
}
// What a long column of air adds to a view in this direction. By day it has
// the colour of the horizon behind it. At night the whole vault lights it.
fn air_light(d:vec3f)->vec3f {
    let day=f.air.x;
    let level=normalize(vec3f(d.x,max(.032,.30*d.y+.028)*max(.05,length(d.xz)),d.z));
    let near=saturate(.5+.5*dot(level,f.moon.xyz));
    let source=saturate(f.moon.w*55.);
    let n2=near*near;
    let n4=n2*n2;
    if day>0. {
        let low_sun=1.-smoothstep(.15,.70,f.moon.y);
        let noon_clear=mix(1.,.38,smoothstep(.55,1.,day));
        let mie=(vec3f(.38,.28,.16)*n4+vec3f(.56,.38,.18)*n4*n4*n2)*source*(.65+.50*low_sun+.45*(1.-day))*noon_clear;
        return mix(overhead()*3.2,heavens(level),.48+.52*day)*mix(.72,.68,day)+mie*day;
    }
    let warm=mix(vec3f(.10,.092,.105),vec3f(.55,.40,.26),day)*source*n4*n4*n2;
    return mix(overhead()*4.2,backdrop(level),.42+.58*day)*mix(.72,.80,day)+warm*(.32+.68*day);
}

// Sun or moon in the frame of a viewing direction: right, up and ahead.
fn sun_across(ahead:vec2f)->vec3f {
    let s=f.moon.xyz;
    return vec3f(dot(s.xz,vec2f(-ahead.y,ahead.x)),s.y,dot(s.xz,ahead));
}
fn key_colour()->vec3f {
    let day=f.air.x;
    let src=saturate(f.moon.w*55.);
    if day<=0. {return vec3f(.185,.225,.34)*src;}
    let path=1./(max(0.,f.moon.y)+.05+.1*day);
    let airmass=max(0.,path-.88)+1.85*(1.-day)*(1.-day);
    let sun=vec3f(3.35,2.95,2.42)*exp(-vec3f(.055,.150,.330)*airmass);
    let strength=smoothstep(0.,.18,day)*mix(.62,1.,day);
    return mix(vec3f(.185,.225,.34),sun,strength)*src;
}
fn mountain_light(d:vec3f,u:f32,y:f32,air:vec3f)->vec3f {
    let day=f.air.x;
    let t=(y+.04)/.38;
    let a=panorama(u,0.,RELIEF_ROWS,t);
    let b=panorama(u,RELIEF_ROWS,RELIEF_ROWS,t);
    let first=panorama(u,2.*RELIEF_ROWS,SHELTER_ROWS,t);
    let last=panorama(u,2.*RELIEF_ROWS+SHELTER_ROWS,SHELTER_ROWS,t);
    let ahead=d.xz*inverseSqrt(max(1e-8,dot(d.xz,d.xz)));
    let s=sun_across(ahead);
    // Normal to the right, up and ahead. The bake stores the side it turns
    // towards the hotel.
    let side=a.xy*2.-1.;
    let n=vec3f(side.x,sqrt(max(.01,1.-dot(side,side))),-side.y);
    // Eight horizon angles, clockwise from straight ahead.
    let turn=fract(atan2(s.x,s.z)*.159154943+1.)*8.;
    let k=u32(turn)%8u;
    let ring=array<f32,8>(first.x,first.y,first.z,first.w,last.x,last.y,last.z,last.w);
    let edge=mix(ring[k],ring[(k+1u)%8u],fract(turn));
    let open=1.-.125*(dot(first,first)+dot(last,last));
    let seen=smoothstep(-.035,.045,s.y-edge);
    let facing=max(0.,dot(n,s))*seen;

    let r=3.*exp(b.x*2.994331);
    let height=r*max(0.,y);
    let tone=b.y;
    let rock=mix(vec3f(.060,.058,.064),vec3f(.225,.205,.190),tone*tone);
    var pasture=mix(vec3f(.030,.044,.022),vec3f(.085,.088,.042),tone);
    var forest=vec3f(.010,.019,.017)*(.6+.9*tone);
    var powder=mix(vec3f(.80,.86,.94),vec3f(.50,.68,.80),.55*a.w)*(.80+.34*tone);
    if day>0. {
        // Under sun, snow is white so sky ambient supplies the blue shadow;
        // alpine timber warms out of its blue night tint into pine green.
        pasture=mix(pasture,mix(vec3f(.038,.056,.020),vec3f(.115,.118,.042),tone),day);
        forest=mix(forest,vec3f(.018,.036,.014)*(.6+.9*tone),day);
        powder=mix(powder,mix(vec3f(.90,.91,.92),vec3f(.68,.76,.86),.42*a.w)*(.84+.28*tone),day);
    }
    var ground=mix(pasture,rock,smoothstep(.55,1.05,height+.6*(1.-n.y)));
    ground=mix(ground,forest,b.z);
    ground=mix(ground,powder,a.z);

    // The sky above, the bright horizon on each side and light returned by
    // the snow across the valley.
    let flat=vec3f(ahead.x,0.,ahead.y);
    let world=vec3f(-ahead.y,0.,ahead.x)*n.x+vec3f(0.,n.y,0.)+flat*n.z;
    let ambient=country_sky(world,normalize(d))*open*open;
    var lit=ground*(ambient+key_colour()*facing*mix(1.25,1.02,day));
    // Snow is grained: it returns some light towards a low sun behind it.
    lit+=a.z*key_colour()*seen*pow(saturate(dot(normalize(d),f.moon.xyz)),6.)*.10*(1.-n.y);
    let lamps=pow(max(f.lamps.rgb,vec3f(0.)),vec3f(2.2))*b.w*(1.-day)*(1.-day)*f.foothills.z*3.2;

    // Air thins with height. Its density at the hotel sets the haze, and
    // banks of mist keep to the valley floors.
    let drift=panorama(u*3.+f.eye_time.w*f.clouds.y*.35,2116.,CLOUD_ROWS,.42+.5*y).x;
    let rise=max(.02,height);
    let haze=f.air.y*(.34+.66*f.air.y);
    let clear=.17*haze*r*(1.-exp(-rise/1.5))*1.5/rise*select(1.,mix(1.,.50,day),day>0.);
    let bank=smoothstep(.34,.0,height-.55*(drift-.45))*smoothstep(3.2,8.,r);
    let mist=haze*bank*(.10+.028*r)*select(1.,mix(1.,.56,day),day>0.);
    let through=exp(-vec3f(.80,1.,1.32)*clear-mist);
    return lit*through+lamps*mix(through,vec3f(1.),.3)+air*(1.-through)*(1.+.22*bank);
}

fn star_colour(t:f32)->vec3f {
    return mix(mix(vec3f(1.,.72,.50),vec3f(1.,.95,.88),smoothstep(0.,.45,t)),vec3f(.72,.84,1.25),smoothstep(.45,1.,t));
}
// The magnitude law gives ten faint stars for every one twice as bright. A
// star is a point, so its image is as wide as a pixel at any focal length.
fn starfield(d:vec3f,dark:f32,pixel:f32)->vec3f {
    // The galaxy leans across the valley, with a dust lane along its middle.
    let pole=vec3f(.742,.381,-.552);
    let off=dot(d,pole);
    let along=d-pole*off;
    let q=vec2f(atan2(dot(along,vec3f(.597,0.,.802)),along.y)*2.6,off*5.);
    var band=0.;
    if abs(off)<.36 {
        let cloudy=fibres(q*1.7+8.)*.6+fibres(q*4.6)*.4;
        let dust=smoothstep(.36,.66,fibres(q*vec2f(2.3,5.)+31.)*.65+fibres(q*vec2f(6.,13.))*.35)
            *exp(-off*off*150.);
        band=exp(-off*off*(24.+16.*cloudy))*(.35+.9*cloudy)*(1.-.78*dust)*smoothstep(.36,.28,abs(off));
    }
    // Equal-area disc: one field crosses the azimuth seam and keeps the
    // same density directly overhead.
    let scale=264.*sqrt(2./(1.+d.y));
    let cell=d.xz*scale;
    let home=floor(cell);
    let lot=grain(home);
    let share=.0042*(1.+2.2*band);
    var col=vec3f(.55,.62,.86)*band*.017;
    if lot>1.-share {
        let id=(1.-lot)/share;
        let at=.2+.6*vec2f(grain(home+11.),grain(home+47.));
        let wide=max(pixel*.62,.00022)*scale;
        let away=fract(cell)-at;
        let flux=min(5.,.055*pow(id+.002,-.86));
        let steady=1.-.22*(1.-d.y)*sin(f.eye_time.w*(5.+4.*id)+lot*9e4);
        col+=star_colour(grain(home+83.))*flux*steady*exp(-dot(away,away)/(wide*wide));
    }
    return col*dark*smoothstep(.02,.34,d.y);
}

// The near side of the moon. Positions of the seas, rays and larger craters
// are selenographic, in units of the radius with north up.
fn sea(q:vec2f,at:vec2f,size:vec2f,lean:f32)->f32 {
    let c=cos(lean);let s=sin(lean);
    let v=mat2x2f(c,-s,s,c)*(q-at)/size;
    return smoothstep(1.25,.62,length(v));
}
fn moon_face(q:vec2f,fine:f32)->f32 {
    let rough=vec2f(fibres(q*5.1+3.),fibres(q*5.1+31.))-.5;
    let w=q+.12*rough+.05*(vec2f(fibres(q*13.),fibres(q*13.+9.))-.5);
    var dark=sea(w,vec2f(-.27,.52),vec2f(.32,.27),.1);        // Imbrium
    dark=max(dark,sea(w,vec2f(.29,.45),vec2f(.18,.16),.0));   // Serenitatis
    dark=max(dark,sea(w,vec2f(.50,.14),vec2f(.25,.20),-.4));  // Tranquillitatis
    dark=max(dark,sea(w,vec2f(.83,.29),vec2f(.075,.12),.1));  // Crisium
    dark=max(dark,.8*sea(w,vec2f(.76,-.10),vec2f(.11,.18),.1)); // Fecunditatis
    dark=max(dark,.8*sea(w,vec2f(.53,-.25),vec2f(.11,.11),0.)); // Nectaris
    dark=max(dark,sea(w,vec2f(-.72,.22),vec2f(.22,.50),-.15)); // Procellarum
    dark=max(dark,.9*sea(w,vec2f(-.60,-.40),vec2f(.13,.12),0.)); // Humorum
    dark=max(dark,.85*sea(w,vec2f(-.26,-.30),vec2f(.24,.18),.3)); // Nubium
    dark=max(dark,.75*sea(w,vec2f(-.36,.02),vec2f(.22,.18),0.)); // Insularum
    dark=max(dark,.6*sea(w,vec2f(.0,.84),vec2f(.55,.06),0.));  // Frigoris
    var tone=1.-dark*(.44+.16*fibres(q*9.+2.));
    tone+=.13*(fibres(q*11.)-.5)+.12*(fibres(q*26.)-.5)*fine;
    // Bright ejecta. Tycho reaches across half of the disc.
    let craters=array<vec4f,5>(vec4f(-.14,-.68,.052,1.),vec4f(-.33,.17,.045,.42),vec4f(-.61,.14,.026,.3),
        vec4f(-.68,.40,.026,.36),vec4f(.57,-.63,.022,.16));
    for(var i=0;i<5;i++) {
        let v=q-craters[i].xy;
        let r=length(v)/craters[i].z;
        let ang=atan2(v.y,v.x);
        let ray=smoothstep(.55,.88,fibres(vec2f(ang*4.3+f32(i)*7.,r*.09)))*exp(-r*.11/craters[i].w)*smoothstep(1.,2.4,r);
        let cr=(r-1.)*3.2;
        tone+=craters[i].w*(.34*ray+.36*exp(-r*r*.45))+.10*exp(-cr*cr)*fine;
    }
    return max(.12,tone);
}
fn moon_disc(d:vec3f,behind:vec3f,pixel:f32)->vec3f {
    let day=f.air.x;
    let axis=f.moon.xyz;
    let radius=f.moon.w*mix(.40,1.,painted());
    let off=distance(axis,d);
    var col=behind;
    if radius>0. && off<radius+pixel {
        let zenith=select(vec3f(0.,1.,0.),vec3f(0.,0.,1.),abs(axis.y)>.97);
        let right=normalize(cross(axis,zenith));
        let p=vec2f(dot(d,right),dot(d,cross(right,axis)))/radius;
        // The face tilts as it rises. The full disc has no limb darkening.
        let q=mat2x2f(.911,.412,-.412,.911)*p;
        let face=moon_face(q,smoothstep(.10,.02,pixel/radius));
        let warm=mix(vec3f(1.,.80,.56),vec3f(1.,.95,.87),smoothstep(.04,.42,axis.y));
        let disc=mix(warm*face*face*1.15,vec3f(14.,12.4,10.2)*(.6+.4*smoothstep(.0,.4,axis.y)),smoothstep(.25,.6,day));
        col=mix(col,disc,saturate((radius-off)/max(pixel,.0002)+.5));
    }
    if radius>0. {
        let h=off/radius;
        col+=mix(vec3f(.65,.70,1.),vec3f(1.,.70,.45),max(f.horizon.w,.4))*(painted()*.13/(1.+h*h*.35));
    }
    return col;
}

// Torn cloud under a closed deck. It lies on a plane overhead, so the rags
// crowd together and flatten towards the horizon. The bake has no detail there.
fn rags(d:vec3f,phase:f32)->f32 {
    let far=1./(max(0.,d.y)+.06);
    var q=d.xz*far+vec2f(phase*31.,phase*9.);
    q+=.9*(vec2f(fibres(q*.8+3.),fibres(q*.8+47.))-.5);
    // Drop each octave before it passes under a pixel.
    let keep=1.-smoothstep(vec3f(.25),vec3f(.8),pixel_angle()*far*far*vec3f(.7,1.9,4.7));
    let n=vec3f(fibres(q*vec2f(.7,.9)),fibres(q*vec2f(1.9,2.3)+7.),fibres(q*vec2f(4.7,5.6)+19.))-.5;
    return 1.+dot(n*keep,vec3f(.95,.65,.40));
}
// Six directions of baked shade make the deck solid under any light. The
// view through it comes from its own depth, so thin edges near the moon shine.
fn cloud_light(d:vec3f,bearing:f32,behind:vec3f,air:vec3f)->vec3f {
    let day=f.air.x;
    let cover=f.clouds.x;
    let phase=f.eye_time.w*f.clouds.y;
    let t=sqrt(asin(clamp(d.y,0.,1.))*.636619772);
    let low=bearing+phase-.30;
    let body=panorama(low,2116.,CLOUD_ROWS,t);
    let high=panorama(bearing+phase*.62-.27,2116.,CLOUD_ROWS,t).zw;
    let s=sun_across(normalize(d.xz+vec2f(1e-5)));
    let mu=dot(d,f.moon.xyz);
    let key=key_colour();
    let sky=overhead();
    let forward=pow(saturate(mu),9.);
    let bank=smoothstep(.0,.045,d.y);
    let faint=smoothstep(0.,.10,cover);
    let ckey=select(key,key*mix(1.,.48,day),day>0.);

    let ice=(smoothstep(.36,.95,high.x)*.42+smoothstep(.52,1.,high.y)*.22)*bank*faint*(.45+.8*cover);
    let silk=air*.55+sky*.9+ckey*(.16+.75*forward+1.2*pow(saturate(mu),60.));
    let col=mix(behind,silk,saturate(ice));

    // The bake holds the cover at which this ray first meets a cloud.
    // The last tenths of cover close the holes that are left between them.
    let fill=smoothstep(.70,.95,cover);
    let mass=max(0.,body.x-(.660-.42*cover))+.14*fill;
    // Vapour thins out towards the rim and lets the sky through.
    let alpha=(1.-exp(-mass*(2.+150.*mass)))*faint
        // They part around the moon, which is what the eye goes to.
        *(1.-painted()*(.12+.80*exp(-pow(distance(f.moon.xyz,d)/max(.02,1.7*f.moon.w),4.))));
    if alpha<=.002 {return col;}
    let sides=panorama(low,2116.+CLOUD_ROWS,CLOUD_ROWS,t);
    let flat=max(.05,length(s.xz));
    let w=vec4f(s.x,-s.x,s.z,-s.z)/flat;
    let toward=max(w,vec4f(0.))*max(w,vec4f(0.));
    let away=max(-w,vec4f(0.))*max(-w,vec4f(0.));
    // The bake is lit for scattered clouds. More cover fills the gaps between
    // them with vapour that it never saw, and that lets less light through.
    let shut=.12+.88*exp(-11.*clamp(.42*cover-.19+.14*fill,0.,mass));
    let above=body.y*shut;
    let lit=mix(dot(toward,sides)*shut,above,saturate(s.y*s.y*1.2));
    // Thin edges in front of the light glow. Thick ones keep it out.
    let lining=(pow(saturate(mu),14.)*1.6+pow(saturate(mu),110.)*6.)*exp(-mass*20.)*shut;
    // The last colour of the day still reaches the side turned to the west.
    // One colour for every ray, bluer than heavens() there: white vapour in the
    // full rose light turned the whole deck lilac.
    let west=vec3f(.132,.106,.158)*(1.-day)*(1.-day)+vec3f(.21,.27,.33)*day*(.45+day);
    var belly_sky=select(sky*(.35+1.25*above)+air*.20,
        sky*(.58+1.15*above)+air*(.28+.18*day),day>0.);
    // No blue gets through a closed deck, or its thickest parts look like holes.
    belly_sky=mix(vec3f(dot(belly_sky,vec3f(.3,.5,.2))),belly_sky,.2+.8*shut);
    var light=weather_cloud_light(d,bearing,mass,body.y,sides,
        ckey*(lit*(.85+.9*forward)+lining*select(1.,1.15,day>0.))
        +belly_sky
        +west*dot(away,sides)*.55*(1.-day)
        +pow(max(f.lamps.rgb,vec3f(0.)),vec3f(2.2))*(1.-above)*exp(-3.6*d.y)*.055*f.foothills.z*(1.-day)*(1.-day));
    let clear=exp(-.050*f.air.y/(d.y+.035));
    let dye=painted();
    if dye>0. {
        // Clouds of a painted sky take their light from its own two colours.
        let y=dot(light,vec3f(.3,.5,.2));
        let lift=y/(y+.30);
        let low=mix(vec3f(.150,.082,.190),pow(max(f.horizon.rgb,vec3f(0.)),vec3f(2.2)),f.horizon.w);
        let high=mix(vec3f(.0050,.0072,.040),pow(max(f.zenith.rgb,vec3f(0.)),vec3f(2.2)),f.zenith.w);
        light=mix(light,high*(1.2-1.2*lift)+low*(.06+.76*lift)+light*.07,dye*(.74+.18*max(f.horizon.w,f.zenith.w)));
    }
    if fill>0. {return mix(col,mix(air,light*mix(1.,rags(d,phase),fill),clear),alpha*bank);}
    return mix(col,mix(air,light,clear),alpha*bank);
}
fn dome(d:vec3f)->vec3f {
    let bearing=atan2(d.x,select(-d.z,1.,abs(d.y)>=1.))*.159154943+.5;
    let u=bearing+f.clouds.z;
    let pixel=pixel_angle();
    let relief=max(.032,f.sky_tint.w);
    let y=d.y/relief;
    let ridges=smoothstep(0.,.04,f.sky_tint.w);
    let clear=mix(smoothstep(-pixel,pixel,d.y),open_sky(u,y,pixel/relief),ridges);

    let day=f.air.x;
    let air=air_light(d);
    var col=vec3f(0.);
    if clear>0. {
        let source=saturate(f.moon.w*55.);
        let off=distance(f.moon.xyz,d);
        let corona=mix(vec3f(.80,.80,.86),vec3f(1.6,1.32,.98),day)*source;
        var space=backdrop(d)+corona*(.050/(1.+off*off*260.)+.020/(1.+off*off*14.));
        if f.air.w>0. && d.y>.02 && day<.6 {
            let dark=(1.-day/.6)*(1.-smoothstep(.02,.24,dot(space,vec3f(.3,.5,.2))))*sqrt(f.air.w);
            space+=starfield(d,dark,pixel);
        }
        // Long bars of stratus lie across the last light.
        if d.y<.24 {
            let u=fract(bearing+f.eye_time.w*.00024);
            let wrap=smoothstep(0.,.06,u);
            let wave=d.y*54.+2.*sin(bearing*31.415927);
            let bar=mix(fibres(vec2f((u+1.)*17.,wave)),fibres(vec2f(u*17.,wave)),wrap);
            let detail=mix(fibres(vec2f((u+1.)*61.,d.y*130.)),fibres(vec2f(u*61.,d.y*130.)),wrap);
            let drawn=smoothstep(.52,.86,bar+.25*detail-.12);
            space=mix(space,air*vec3f(.80,.78,.86),drawn*.62*smoothstep(.24,.09,d.y)*smoothstep(0.,.15,f.clouds.x)*(1.-.6*day));
        }
        if f.moon.w>0. {space=moon_disc(d,space,pixel);}
        for(var i=0u;i<u32(f.lamps.w);i++){
            space=planet_light(d,f.orbs[i],space);
        }
        var aurora=vec3f(0.);
        if f.air.z>0. && d.y>.02 && d.y<.96 {aurora=polar_ribbons(d)*f.air.z*(1.+1.5*painted());}
        space+=aurora;
        if f.clouds.x>0. && d.y>0. {space=cloud_light(d,bearing,space,air)+aurora*.55*painted();}
        // The lowest degree of sky shines through the most haze.
        col=mix(space,air,saturate(.5*f.air.y*exp(-26.*max(0.,d.y))));
    }
    if clear<1. {
        let land=mix(air*.62,mountain_light(d,u,y,air),ridges);
        col=mix(land,col,clear);
    }
    if f.air.y>1. {
        let fog=(f.air.y-1.)*.21*exp(-3.2*max(0.,d.y));
        col=mix(col,air,fog);
    }
    col=weather_sky_mod(d,col,1.-clear);
    return col*f.sky_tint.rgb;
}

// What metal and cloth see of the sky: its colour, with neither stars nor an
// outline of the mountains. A full dome() in every polished surface indoors
// cost more than the view from the terrace.
fn vault(d:vec3f)->vec3f {
    let high=overhead();
    let sky=mix(heavens(d),high*1.6+key_colour()*.12,.35*f.clouds.x);
    return mix(high*.5,sky,smoothstep(-.04,.12,d.y))*f.sky_tint.rgb;
}

fn beyond(d:vec3f)->vec3f {
    if d.y>=0. || f.water.w==0. {return dome(d);}
    // Continue a flooded basin to the optical horizon with the same sky
    // and light as the nearer reflection. No flat dark band at the rim.
    let dist=abs(d.y);
    let ripple=fibres(d.xz*vec2f(191.,144.)+vec2f(659.,357.)*d.y+f.eye_time.w*.31)-.5;
    let visibility=smoothstep(0.,.026,dist);
    let v=normalize(vec3f(d.x+ripple*.013*visibility,dist+ripple*.043*visibility,d.z));
    let far=mix(dome(v),f.water.rgb*vec3f(.03,.055,.08),.16+.17*visibility+.15*ripple);
    if f.water.w*visibility>=1. {return far;}
    return mix(dome(d),far,f.water.w*visibility);
}
