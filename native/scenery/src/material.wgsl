// Portable surface response. Input color is linear. p is in asset-local metres.
fn grain(p:vec2f) -> f32 {
    var k=fract(vec3f(p.xyx)*vec3f(.1031,.1099,.1371));
    k+=dot(k,k.yzx+33.33);
    return fract((k.x+k.y)*k.z);
}
fn fibres(p:vec2f)->f32{
    let i=floor(p);let f=fract(p);let t=f*f*(3.-2.*f);
    return mix(mix(grain(i),grain(i+vec2f(1,0)),t.x),mix(grain(i+vec2f(0,1)),grain(i+1.),t.x),t.y);
}
fn embroidery(d:f32,width:f32)->f32{
    return 1.-smoothstep(width*.61,width+.0015,abs(d));
}
fn medallion(p:vec2f)->vec3f{
    let a=atan2(p.x,p.y);
    let r=length(p);
    let wave=cos(8.*a);
    let leaf=abs(cos(a*4.));
    let edge=.735+.114*wave+.025*cos(24.*a);
    let petal=abs(r-.391)-.18*pow(leaf,3.);
    let outline=max(embroidery(petal,.013),embroidery(r-edge,.016));
    let ring=max(embroidery(r-.16-.028*wave,.017),embroidery(r-edge-.067,.008));
    let bud=embroidery(length(vec2f(r-.39,sin(a*4.)*.21))-.059,.018);
    let gold=max(max(outline,ring),max(bud,embroidery(r-.055,.034)));
    return vec3f(1.-smoothstep(edge-.014,edge+.014,r),1.-smoothstep(-.014,.014,petal),gold);
}
fn weave(uv:vec2f,base:vec3f,aisle:bool)->vec3f{
    let ratio=select(1.5,17./4.75,aisle);
    let q=(uv-.5)*vec2f(2.,2.*ratio);
    let a=abs(q);
    let d=min(1.-a.x,ratio-a.y);
    let braid=select(q.y,q.x,1.-a.x>ratio-a.y);
    let indigo=vec3f(.009,.022,.038);
    let gold=vec3f(.72,.46,.197);
    let copper=vec3f(.454,.181,.068);
    let ivory=vec3f(.91,.762,.47);
    let grid=q*vec2f(6.,6.);
    let vine=abs(sin(3.14159*grid.x)*sin(3.14159*grid.y));
    let detail=embroidery(vine-.58,.11);
    let row=round(grid.y*.5);
    let lobe=fract(grid*.5+vec2f(.5+.5*row,.5))-.5;
    let flourish=medallion(lobe*3.1);
    var ink=mix(base,base*.62,flourish.x);
    ink=mix(ink,copper,flourish.z*.35+.13*detail);
    let k=select(q.y,fract(q.y*0.7+.5)*1.42857-.714285,aisle);
    let motif=medallion(vec2f(q.x,k)/select(.68,.63,aisle));
    ink=mix(ink,indigo,.86*motif.x);
    ink=mix(ink,base*1.48,motif.y);
    ink=mix(ink,gold,motif.z*.9);
    let corner=a-vec2f(.76,ratio-.24);
    let sprays=medallion(corner*3.37);
    if !aisle && length(corner)<.32 {
        ink=mix(ink,indigo,sprays.x);
        ink=mix(ink,copper,sprays.y);
        ink=mix(ink,ivory,sprays.z);
    }
    if d<.224 {
        let wave=sin(braid*31.4);
        let stem=embroidery(d-.126-.029*wave,.004);
        let leaf=medallion(vec2f(fract(braid*5.+.5)-.5,(d-.12)*4.)*2.95);
        ink=mix(indigo,base*.66,leaf.x);
        ink=mix(ink,copper,leaf.y);
        ink=mix(ink,ivory,max(stem*.56,leaf.z));
    }
    let rails=max(embroidery(d-.214,.006),embroidery(d-.04,.008));
    let knot=max(embroidery(d-.183-.005*sin(braid*168.),.0035),embroidery(d-.064-.005*sin(braid*168.),.0035));
    ink=mix(ink,gold,max(rails,knot));
    ink=mix(ink,ivory,max(embroidery(d-.025,.003),embroidery(d-.234,.003)));
    let n=grain(floor(q*vec2f(500.,790.)));
    return ink*(.79+.28*n+.11*fibres(q*80.))*(.87+.15*pow(abs(cos(q.y*64.)),2.));
}
fn surface_tint(id:u32,p:vec3f,uv:vec2f,base:vec3f)->vec3f{
    let xz=p.xz+vec2f(p.y*.34,p.y*.79);
    let n=grain(floor(xz*811.));
    switch id {
        case 1u: {
            let q=vec2f(p.x+p.z*0.43,p.y);
            let bends=fibres(q*vec2f(10,2.2))*0.4+fibres(q*vec2f(31,4))*0.07;
            let growth=sin(q.x*292.+19.*bends);
            let lines=fibres(q*vec2f(330.,5.)+bends);
            return base*(0.78+0.23*lines+0.081*growth+0.29*bends+0.083*n);
        }
        case 2u,3u:{
            let weave=sin((xz.x+xz.y)*999.)*sin((xz.x-xz.y)*1040.);
            return base*(.9+.14*n+.034*weave+.07*fibres(xz*44.));
        }
        case 4u: {return base*(0.92+.08*n);}
        case 6u: {return base*(0.875+.11*n+.18*fibres(xz*23.));}
        case 7u,8u:{return weave(uv,base,id==8u);}
        case 10u:{return base*(.85+.19*n);}
        case 11u:{
            let s=fibres(xz*3.)+.36*fibres(xz*13.);
            return base*(0.65+.4*s+.19*n) + 0.035*pow(abs(sin(12.*s)),22.);
        }
        case 12u: {
            let x=atan2(p.x,p.z);
            let growth=sin(x*17.+fibres(p.xz*32.+p.y*2.)*6.);
            return base*(.83+.18*growth+.24*n);
        }
        case 13u:{
            let vein=exp(-abs(uv.x-.5)*38.);
            return base*(.65+.47*uv.y+.12*n)+vec3f(.036,.049,.006)*vein;
        }
        case 14u:{return base*(.5+.63*uv.y+.06*n);}
        case 21u:{
            let pelt=fibres(xz*217.+fibres(xz*52.)*1.4);
            return base*(.69+.21*n+.35*pelt+.12*fibres(xz*12.));
        }
        case 24u,25u:{
            // The unexposed plates contain a landscape contact proof.
            // Hosts may project a real portrait onto these UVs instead.
            let ridge=uv.y-.36-fibres(vec2f(uv.x*3.+1.,1.2))*.28;
            let treeline=smoothstep(.031,.043,ridge-.05*fibres(uv*54.));
            let moon=1.-smoothstep(.057,.062,length((uv-vec2f(.68,.73))*vec2f(1.37,1.)));
            let light=.34*treeline+.085+.21*uv.y+.68*moon+.15*fibres(uv*7.)+.082*n;
            let density=select(light,1.05-light,id==24u);
            return base*density*density;
        }
        default: {return base;}
    }
}
// Long rectangular emitters reflected in the panel clearcoat or glass.
// r is a unit reflection vector and rough is perceptual surface roughness.
fn gallery_light(r:vec3f,rough:f32)->vec3f{
    let env=mix(vec3f(.051,.027,.039),vec3f(.15,.21,.37),smoothstep(-.3,.6,r.y));
    let bars=exp(-abs(r.y-.51+.16*r.x)*23./(.26+3.*rough))+
        .62*exp(-abs(r.y-.61+.16*r.x)*51./(.31+4.*rough));
    let strip=exp(-abs(r.y-.12-.18*r.z)*26./(.32+3.*rough));
    let windows=smoothstep(.1,.55,r.y)*(1.-smoothstep(.66,.9,r.y))*smoothstep(.32,.6,-r.z);
    return env+vec3f(1.,.84,.69)*bars*2.6+vec3f(.95,.52,.37)*strip*1.35+vec3f(.28,.58,1.)*windows;
}

// Apply in both the color and the shadow pass. Surface motion remains in
// local space, including while the owner is being moved or turned.
fn scenery_motion(id:u32,p:vec3f,uv:vec2f,t:f32)->vec3f {
    var q=p;
    if id==13u || id==14u || id==12u {
        let w=smoothstep(.67,3.3,p.y);
        let gust=sin(1.8*t+.87*p.x)+.37*sin(3.1*t+2.6*p.z);
        q.x+=w*gust*.042;
        q.z+=w*.019*cos(p.y+t*.74);
        if id==13u {q.y+=w*uv.y*.014*sin(t*4.1+p.z*11.);}
    } else if id==18u {
        let x=fract(sin(dot(floor(p.xz*3.),vec2f(120.,71.)))*251.)*11.;
        q.x+=.006*uv.y*uv.y*(sin(12.*t+x)+.46*sin(21.4*t+x-.8));
        q.y+=.004*uv.y*(cos(17.*t+x)+sin(10.9*t+x*.62));
    } else if id==20u {
        let phase=uv.x*6.283;
        q += vec3f(sin(t+phase),cos(.7*t+phase),sin(.88*t-phase))*.05*uv.y;
    } else if id==17u {
        let phase=uv.x;
        let wave=fract(phase+t*(2.4+phase*1.63));
        let h=4.*wave*(1.-wave);
        q.y+=h*uv.y*(.075+.88*pow(phase,3.));
        q.x+=sin(phase*31.52)*uv.y*.42*wave;
        q.z+=cos(phase*31.52)*uv.y*.53*wave;
    } else if id==15u {
        let tick=(t-uv.y)*20.;
        q.x+=sin(tick+p.x*7.)*.006*smoothstep(.05,.7,uv.y);
        q.z+=.003*cos(p.x*31.+tick*.79);
    } else if id==16u {
        let r=uv.y;
        q.y+=.0048*sin(r*81.-t*9.9+1.5*sin(uv.x*18.))*exp(-3.1*r);
        q.y+=.0029*sin(p.x*26.+t*4.6)*sin(p.z*28.-t*3.2);
    }
    return q;
}

fn refraction(d:vec3f)->vec3f{
    let beam=exp(-abs(d.y-.22)*16.);
    let band=.5+.5*cos(7.*d.x+3.1*d.z+vec3f(.09,2.16,4.22));
    return gallery_light(d,.22)*.31+(.06+beam*.79)*band*band;
}

// A narrow, dispersed reflection. The three caustics meet in the white
// highlight but separate before falling back into the unlit glass.
fn spectral_order(phase:f32)->vec3f {
    let delta=fract(phase)-.5+vec3f(-.166,0.,.166);
    return exp(-delta*delta*153.);
}

fn blown_glass(p:vec3f,uv:vec2f,base:vec3f,facing:f32,ray:vec3f,id:u32,
    irradiance:vec3f,reflection:vec3f)->vec3f {
    let opal=id==27u;
    let prism=id==30u;
    let rim=pow(1.-facing,3.);
    let path=inverseSqrt(.54+.46*facing*facing);
    let q=vec2f(p.x+.31*p.z,p.y-.26*p.z)*3.2;
    let curl=fibres(q+vec2f(1.4*path,0.));
    let wisps=fibres(q*vec2f(2.1,6.4)+vec2f(curl,2.6*curl));
    let flute=.5-.5*cos(6.283185*uv.x);
    let depth=4.7*path+2.7*curl+1.36*wisps+.83*flute;
    let strand=pow(.5+.5*cos(6.7*depth+.5*p.y),10.);
    let fire=spectral_order(depth*.47);
    let tint=base*base/max(.01,max(base.g,max(base.r,base.b)));
    let key=dot(irradiance,vec3f(.25,.56,.19));
    let body=tint*(.17+.92*wisps+.36*flute)*(.13+key);
    let sheen=fire*(.07+.39*strand+.17*rim)*select(1.,2.2,opal);
    let albedo=select(body,body*.46,prism);
    let coat=reflection*(.1+.5*rim+.23*strand);
    let pin=pow(abs(cos(3.141593*uv.x)),110.);
    let silver=select(0.,pin*(.28+1.7*strand),prism);
    let phase=uv.y*2.71+.36*ray.y+.13*ray.z+.051*flute+.12*wisps;
    let band=spectral_order(phase);
    let window=.5+.5*cos(4.6*ray.x+2.7*ray.z+2.4*ray.y+curl*1.15);
    let light=.55+1.11*key+.31*length(reflection);
    let strength=select(select(1.42,.93,opal),8.2,prism);
    let spark=pow(.5+.5*cos(ray.y*32.+ray.x*18.+3.2*wisps),23.);
    let glints=pow(.5+.5*cos(ray.z*62.+28.*ray.x+depth),7.)*spark;
    return albedo+coat+sheen*(.23+key)+silver*(.68*sqrt(base)+.42*fire)+light*strength*
        (band*(.004+pow(window,5.))*(.21+.87*flute)+glints*(.19+1.12*fire));
}

// A fine, lit thread within the sweep. Its wider lower envelope admits
// dispersed highlights. Filter the beads as their pitch approaches a pixel.
fn light_fibre(p:vec3f,uv:vec2f,base:vec3f,across:f32,time:f32)->vec3f {
    let phase=uv.y*9.3-time*.81+p.x*5.7+p.z*7.2;
    let index=uv.y*(140.-55.*uv.y)+p.x*1.43+p.z*1.7;
    let d=fract(index)-.5;
    let pulse=.5+.5*cos(8.43*floor(index)+phase*2.3);
    let tint=.5+.5*cos(vec3f(0.,2.1,4.19)+floor(index)*2.4+phase*1.37);
    let blur=min(.6,fwidth(index));
    let width2=1./(73.+165.*uv.y*uv.y);
    let coverage=width2+.12*blur*blur;
    let bead=sqrt(width2/coverage)*exp(-d*d/coverage);
    let hot=pow(pulse,11.);
    let wire=exp(-across*across*29.);
    let flare=spectral_order(across*.32+.5);
    let tail=.06+uv.y*uv.y;
    let core=exp(-across*across*(14.+128.*tail));
    let fire=2.4*sqrt(base)+.54;
    return base*(.012+wire*(.39+.24*cos(phase)))+bead*
        (core*(tint*tint*tint*tint*(.78+12.*pulse)+hot*fire*2.55)+
        flare*hot*tail*12.);
}

// The ribbons contain flight time rather than height. Advect highlights with
// the local stream velocity. Ripples use distance to the impact curve.
fn scenery_finish(id:u32,p:vec3f,uv:vec2f,n:vec3f,view:vec3f,t:f32,lit:vec4f)->vec4f{
    let facing=saturate(abs(dot(view,n)));
    if id==26u || id==27u || id==30u {
        let edge=pow(1.-facing,2.);
        let alpha=mix(lit.a,.94,edge);
        return vec4f(lit.rgb,alpha*select(.59,1.,dot(view,n)>0.));
    }
    if id==29u {
        return vec4f(lit.rgb,.03+.83*smoothstep(.015,.56,max(lit.r,max(lit.g,lit.b))));
    }
    if id==18u {
        let height=uv.y;
        let core=pow(facing,1.44)*(1.-smoothstep(.2,.91,height));
        let heat=mix(vec3f(.07,.21,1.05),vec3f(2.19,.29,.022),smoothstep(.01,.26,height));
        let fire=mix(heat,vec3f(3.91,1.85,.49),core);
        return vec4f(fire,(.16+.84*facing)*smoothstep(0.,.15,height)*(1.-smoothstep(.84,1.,height)));
    }
    if id==23u {
        let ray=reflect(-view,n);
        return vec4f(.34*lit.rgb+.62*gallery_light(ray,.15)+.12*refraction(ray),1.);
    }
    if id==22u {
        let ray=reflect(-view,n);
        let fire=vec3f(.48)+.47*cos(vec3f(1.8,3.9,6.)+9.*ray.x+5.*ray.z+uv.x*3.);
        let spark=pow(saturate(.5+.5*sin(ray.y*17.+ray.x*8.+uv.x*11.+.33*sin(t))),27.);
        let glow=gallery_light(ray,.09);
        return vec4f(.39*lit.rgb+glow*(fire+.47)+spark*(fire*2.4+1.25),clamp(.31+spark+.49*(1.-facing),.31,.96));
    }
    if id==20u {
        let glint=pow(.5+.5*cos(uv.x*39.8+t*3.45),6.)*(1.-facing);
        let interference=.5+.5*cos(vec3f(1.5,3.6,5.7)+uv.x*23.+t);
        return vec4f(vec3f(.13,.31,.48)+glint*(2.+1.25*interference),.5+.36*(1.-facing));
    }
    if id==17u {
        let twinkle=pow(.5+.5*sin(uv.x*456.+t*18.),6.);
        return vec4f(vec3f(.43,.71,.93)+vec3f(.86,.41,.26)*twinkle*3.,.46+.51*twinkle);
    }
    if id==15u {
        let travel=uv.y-t;
        let flow=vec2f(uv.x*8.6,travel*8.4);
        let a=fibres(flow+vec2f(.44*sin(travel*27.+uv.x),0.));
        let b=fibres(flow*vec2f(3.46,3.1)+52.);
        let c=fibres(flow*vec2f(1.71,1.63)+16.);
        let normal=normalize(n+vec3f(a-.5,b-.5,c-.5)*.78);
        let refl=reflect(-view,normal);
        let glare=pow(1.-abs(dot(normal,view)),3.);
        let spark=smoothstep(.63,.89,b*.61+a*.39);
        let rgb=refraction(refl)*(.43+.8*glare)+vec3f(.026,.088,.103);
        let pearl=vec3f(.75,.78,.91)*(spark*2.+.32*glare);
        return vec4f(rgb+pearl,clamp(.06+.49*a+.24*glare+spark*.63,.15,.85));
    }
    if id==16u{
        let r=uv.y;
        let jitter=fibres(p.xz*28.+t*.8);
        let foam=exp(-r*20.)*jitter;
        let rip=sin(r*81.-t*9.9+1.5*sin(uv.x*18.))*exp(-3.1*r);
        let q=vec3f(cos(1.7*p.x+p.z),.07,sin(2.3*p.z-p.x));
        let flex=vec3f(cos(p.x*28.-t*3.4),0.,sin(p.z*29.+t*3.2));
        let surface=normalize(n+q*(rip*.32+(jitter-.5)*.15)+.082*flex);
        let reflectance=pow(1.-abs(dot(view,surface)),3.);
        let env=refraction(reflect(-view,surface));
        let bed=vec3f(.013,.048,.062)*(.68+.29*jitter);
        let edge=pow(saturate(.5+.5*rip),9.)*exp(-r*7.);
        return vec4f(bed+env*(.26+reflectance)+foam*.17+edge*.31,1.);
    }
    return lit;
}

// Lacquer with brass and mother-of-pearl inlay. Work in panel metres so
// a cut panel retains its original grain and lines on every surviving strip.
fn inlay_line(distance_m:f32, width:f32, aa:f32)->f32 {
    return 1.-smoothstep(width-aa,width+aa,abs(distance_m));
}
struct Lacquer {
    base:vec3f,
    normal_xy:vec2f,
    roughness:f32,
    metal:f32,
    glint:f32,
}
fn marquetry(p:vec2f, span:f32, wood:vec3f, aa:f32)->Lacquer {
    let x=abs(p.x);
    let width=span/max(round(span/.94),1.);
    let centre=(floor(x/width)+.5)*width;
    let a=vec2f(x-centre,p.y-1.5);
    let q=abs(a);
    let k=vec2f(.5*width,1.5)-q;
    let edge=min(k.x,k.y*.72);
    let inner=min(k.x-.103,k.y-.23);
    let step=smoothstep(.022,.049,edge)-smoothstep(.059,.094,edge);
    let stop=smoothstep(.002,.023,inner)-smoothstep(.023,.041,inner);
    let shade=.58+.37*smoothstep(.006,.029,edge)-.57*step+.30*stop;
    let edge_normal=select(vec2f(0.,sign(a.y)),vec2f(sign(a.x)*sign(p.x),0.),k.x<k.y*.72);
    let normal=edge_normal*((step*sign(edge-.06)-stop*.75)*.43);
    let stripe=inlay_line(edge-.035,.005,aa)+inlay_line(inner,.005,aa);
    let stem=inlay_line(inner-.023,.0024,aa);
    let box=vec2f(q.x/(width*.36),q.y/1.20);
    let corner=abs(box.x*.46+box.y-1.045);
    let band=inlay_line(corner*.45,.003,aa);
    let heart=abs(box.x*.64+box.y-.82);
    let ray=abs(box.x-.16-.67*box.y);
    let fern=1.-smoothstep(.005-aa,.012+aa,abs(fract(box.y*12.+box.x*.72)-.5)*.45);
    let leaf=(.3+.7*fern)*(1.-smoothstep(.0,.19,ray))*smoothstep(.17,.21,box.y)*(1.-smoothstep(.53,.59,box.y));
    let diamond=inlay_line(heart*.51,.004,aa)+inlay_line(heart*.51-.021,.0018,aa);
    let border=max(stripe,.56*stem)+smoothstep(.038,.049,inner)*(band+diamond+leaf*.86);
    let gem=1.-smoothstep(.096-aa,.102+aa,q.x+q.y*.44);
    let pin=inlay_line(q.x+q.y*.44-.134,.0026,aa);
    let seam=smoothstep(.005,.013,edge);
    let lacquer=mix(vec3f(.015,.011,.015),vec3f(.50,.54,.69)+wood*.79,seam)*shade;
    let g=grain(floor(p*vec2f(76.,214.)));
    let brass=vec3f(.96,.54,.171)*(.83+.25*g);
    let shell=vec3f(.27,.36,.26)+.18*cos(vec3f(.1,1.64,1.91)+p.x*12.+p.y*21.);
    let metallic=saturate(border+pin);
    let highlight=gem*(.27+.49*select(0.,1.,a.x>0.)+.14*sign(a.y));
    return Lacquer(mix(mix(lacquer,shell*highlight,gem),brass,metallic),
        normal,mix(.36,.226,metallic+gem),.096+.68*metallic,.154*metallic+.06*highlight);
}
