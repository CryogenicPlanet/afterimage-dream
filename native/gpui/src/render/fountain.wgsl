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
    let g40=gone/.040;
    let froth=exp(-(g40*g40))*(.35+1.5*bubbles);
    let foam=.75*level_light(v,outside)+select(vec3f(0.),.35*sunk_lamp(vec3f(q.x,v.local.y,q.y)),tiered);
    rgb=mix(rgb,foam,saturate(.62*froth));
    return vec4f(rgb,1.);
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
    let ride=v.uv.y-t;
    let lane=select(v.uv.x*61.7,floor(v.uv.x)*3.71,sheet);
    // The pattern falls with the water.
    let along=select(vec2f(1.),vec2f(7.,.16),curtain);
    let lump=vec3f(fibres(vec2f(v.uv.x*4.,ride*31.)*along),fibres(vec2f(v.uv.x*7.+9.,ride*67.)*along),
        fibres(vec2f(v.uv.x*4.+31.,ride*29.)*along))-.5;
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
        if curtain {
            // It falls too fast for the eye to hold a drop, so each one draws a
            // long thread. Threads keep together in skeins with gaps between.
            let thread=fibres(vec2f(v.uv.x*61.,ride*5.))*.6+fibres(vec2f(v.uv.x*97.+7.,ride*13.))*.4;
            let skein=fibres(vec2f(v.uv.x*9.+31.,ride*2.2));
            cover=mix(.55+.45*thread,smoothstep(.40,.68,.72*thread+.34*skein),smoothstep(.03,.30,v.uv.y));
            white*=.35;
        }
    }
    var face=v;
    face.params=vec4f(.12,0.,0.,100.);
    face.satin=0.;
    // A rod of water gathers every lamp behind it into one bright line.
    let shine=select(2.6,1.1,curtain)*radiance(face,n,vec3f(0.),false,false);
    let strip=vec3f(1.,.76,.48)*(2.1/(1.+.8*max(0.,2.63-v.local.y)))*f.weather.x;
    let warm=select(select(vec3f(0.),strip,curtain),sunk_lamp(v.local),v.params.z>0.);
    let spark=select(0.,smoothstep(.62,.84,fibres(vec2f(v.uv.x*61.+3.,ride*11.))),curtain);
    let around=level_light(v,outside);
    // Broken water is full of surfaces, so it turns white as it tears.
    let rgb=shine+(.05+.60*edge+.34*white)*(.50*around+.55*warm)+.85*spark*warm;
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
