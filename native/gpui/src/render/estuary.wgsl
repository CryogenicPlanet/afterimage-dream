// Paired with render/horizon/water.rs. Occupancy and real quay lights are
// baked in the unfurled map. Project a ray back into it, even on the return
// leg of the fold, instead of clamping to pixels in the current viewport.
struct WaterRow { cells:array<vec4f,384> }
struct StreamRow { cells:array<vec4f,256> }
struct Waterfront {
    columns:array<WaterRow,384>, // ground, bottom and top of second layer, material
    lights:array<vec4f,1024>,   // alternating xyz/colour and animation
    bins:array<vec4f,32768>,
    stream:array<StreamRow,256>,
    wakeOrigin:vec4f,
    wake:array<vec4f,9216>,
}
@group(0) @binding(17) var<storage,read> quay:Waterfront;

fn riverSwell(p:vec2f)->vec3f {
    let a=vec2f(1.27,.63);
    let b=vec2f(.71,-1.53);
    let s=dot(p,a)-f.screen.w*3.73;
    let t=dot(p,b)-f.screen.w*4.07;
    return f.flow.y*vec3f(.015*a*cos(s)+.010*b*cos(t),.015*sin(s)+.010*sin(t));
}
// Bilinear sampling matches Current::sample at cell centres.
fn streamAt(p:vec2f)->vec4f {
    let q=clamp(p+127.5,vec2f(0.),vec2f(255.));
    let b=min(vec2u(q),vec2u(254u));
    let u=q-vec2f(b);
    return mix(mix(quay.stream[b.y].cells[b.x],quay.stream[b.y].cells[b.x+1u],u.x),
               mix(quay.stream[b.y+1u].cells[b.x],quay.stream[b.y+1u].cells[b.x+1u],u.x),u.y);
}
fn wakeAt(p:vec2f)->vec4f {
    let domain=quay.wakeOrigin;
    let q=(p-domain.xy)*domain.z;
    if(domain.w<=0. || any(q<vec2f(0.)) || any(q>vec2f(95.))){return vec4f(0.);}
    let b=min(vec2u(q),vec2u(94u));
    let u=q-vec2f(b);
    let i=b.x+b.y*96u;
    return mix(mix(quay.wake[i],quay.wake[i+1u],u.x),
               mix(quay.wake[i+96u],quay.wake[i+97u],u.x),u.y);
}
fn waterCell(p:vec2f)->vec4f {
    let q=vec2u(clamp(floor((p+128.)*1.5),vec2f(0.),vec2f(383.)));
    return quay.columns[q.y].cells[q.x];
}
// Same inverse as Bend::unmap: this probe only needs the compressed height
// for its interval tests. It can pass through the empty centre of the curl.
fn riverChart(world:vec3f)->vec3f {
    let k=f.bend.z;
    let axis=f.bend.xy;
    let x=dot(world.xz,axis)-f.hinge.x;
    let z=1.-k*world.y;
    if abs(k)<.000001 || (x<=0. && z>=0.) {return world;}
    let h=f.hinge.zw;
    let tangent=vec2f(1.-2.*h.x*h.x,2.*h.x*h.y);
    let delta=vec2f(x,world.y)-h.yx*(2.*h.x/k);
    let tail=dot(delta,tangent);
    var d=f.hinge.y+tail;
    var y=dot(delta,vec2f(-tangent.y,tangent.x));
    if tail<0. {
        if x<0. {return vec3f(1e5);}
        let a=k*x;
        d=atan2(a,z)/k;
        y=(2.*world.y-k*(x*x+world.y*world.y))/(1.+length(vec2f(a,z)));
    }
    let q=world.xz+axis*(d-x);
    return vec3f(q.x,y,q.y);
}

fn riverProbe(origin:vec3f,ray:vec3f,sky:vec3f)->vec3f {
    var run=.33;
    let base=vec3f(.007,.010,.026)+vec3f(.026,.033,.045)*f.air.x;
    for(var i=0u;i<25u;i++){
        run+=.43+.0065*f32(i*i);
        let p=riverChart(origin+ray*run);
        if any(abs(p.xz)>vec2f(128.)){continue;}
        let c=waterCell(p.xz);
        let bottom=bendProfile(c.y).x;
        let top=bendProfile(c.z).x;
        let inside=c.w>0. && p.y>bottom-.035 && p.y<top;
        let ground=bendProfile(c.x).x;
        let fade=smoothstep(24.,40.,run);
        if inside {
            if c.w<1.5 || c.w>3.5 {return mix(base*.53,sky,fade);}
            // Diffuse windows in the reflection have the rhythm of the
            // storeys. The sharply resolved windows come from the mirror.
            let bay=(p.x*.77+p.z*.61)*select(.76,.99,c.w>2.5);
            let window=vec2f(bay,(p.y-bottom)*.3521);
            let q=abs(fract(window)-.5);
            let mask=(1.-smoothstep(.23,.33,q.x))*(1.-smoothstep(.29,.4,q.y));
            let bright=grain(floor(window)+floor(c.z)*.172);
            let tint=mix(f.lamps.rgb*vec3f(.77,.48,.28),vec3f(.15,.28,.58),step(.93,bright));
            let room=tint*mask*smoothstep(.42,.67,bright)*(1.-.89*f.air.x);
            return mix(base+room,sky,fade);
        }
        if p.y<ground && c.x>f.channel.z-.04 {
            return mix(base*.74,sky,fade);
        }
    }
    return sky;
}

// A finite lamp subtends a lobe on the capillary waves. Resolve the narrow
// glints even if the source is off screen, without sampling a glowing
// billboard. The same world-space reflection works in the vertical stretch.
fn quayLights(v:Varying,normal:vec3f,view:vec3f,up:vec3f,pixel:f32)->vec3f {
    let p=v.intrinsic.xz;
    if any(abs(p)>vec2f(128.)) || f.air.x>.996 {return vec3f(0.);}
    let q=min(vec2u((p+128.)*.25),vec2u(63u));
    let tile=(q.y*64u+q.x)*8u;
    // Ripples smaller than a pixel widen the lobe and dim its middle.
    let rough=.021+.060*smoothstep(.012,.17,pixel);
    let peak=7.45*sqrt(.018/rough);
    let along=normalize(view-up*dot(view,up)+vec3f(1e-5,0.,0.));
    var total=vec3f(0.);
    for(var slot=0u;slot<32u;slot++){
        let j=u32(abs(quay.bins[tile+slot/4u][slot%4u]));
        if j==0u {break;}
        let l=quay.lights[2u*j-2u];
        let pos=landmarkMotion(l.xyz,quay.lights[2u*j-1u],true);
        let ds=distance(pos.xz,p);
        if ds>=17.9 {continue;}
        let to=bendPoint(pos)-v.p;
        let dist2=max(.1,dot(to,to));
        let li=to*inverseSqrt(dist2);
        let exposure=dot(up,li);
        if exposure<.017 {continue;}
        let hv=view+li;
        let h=hv*inverseSqrt(max(1e-8,dot(hv,hv)));
        // The river's waves lie across its banks, so light runs further
        // along the line of sight than to its sides.
        let off=h-normal*dot(normal,h);
        let run=dot(off,along);
        let u=.5*(dot(off,off)-.80*run*run);
        let falloff=(1.-smoothstep(9.8,17.9,ds))/(1.+.046*dist2);
        let width=rough+.082*inverseSqrt(dist2);
        let core=1./(1.+2.*u/(width*width));
        let wash=1./(1.+49.*u);
        let color=u32(abs(l.w));
        let light=vec3f(vec3u(color>>16u,color>>8u,color)&vec3u(255u))/255.;
        let glint=peak*core*core+.022*wash*wash;
        // What enters the water comes back green. Red is absorbed first.
        let body=light*vec3f(.0022,.0100,.0092)*exposure;
        total+=((light*light+.37*core)*glint+body)*falloff*smoothstep(.017,.19,exposure);
    }
    return total*(1.-f.air.x)*(1.-f.air.x*.7);
}

// One layer of water-worn stones, each an ellipse with a flattened crown.
// Where two overlap the higher one hides the other, so every stone keeps a
// round outline. Returns the slope of the crown, its height and a number for
// its colour. Between stones the height is minus the gap to the nearest one.
fn cobbles(p:vec2f,size:f32,share:f32)->vec4f {
    let q=p/size;
    let home=floor(q);
    var top=vec4f(0.,0.,-1.,0.);
    for(var k=0;k<9;k++) {
        let c=home+vec2f(f32(k%3)-1.,f32(k/3)-1.);
        let s=vec3f(grain(c),grain(c+17.3),grain(c+41.9));
        if s.z>share {continue;}
        let turn=6.2831853*fract(s.x*7.3+s.y*3.1);
        let axis=vec2f(cos(turn),sin(turn));
        let r=vec2f(.60,.45)*(.62+.60*fract(s.x*31.+s.y));
        let d=q-c-.5-(s.xy-.5)*.62;
        let u=vec2f(dot(d,axis),dot(d,vec2f(-axis.y,axis.x)))/r;
        let l=dot(u,u);
        if l<1. {
            let h=r.y*sqrt(1.-l*l);
            if h>top.z {
                let g=min(2.*l*r.y*r.y/max(h,.01),1.6)*u/r;
                top=vec4f(g.x*axis+g.y*vec2f(-axis.y,axis.x),h,fract(s.z*57.+s.x));
            }
        } else if top.z<=0. {top.z=max(top.z,1.-l);}
    }
    return top;
}
// The bed of the river and the strand beside it: boulders over cobbles over
// gravel, with sand where the current is slack. All sizes are in metres.
fn shingle(p:vec2f,light:vec2f,pixel:f32)->vec3f {
    let slack=fibres(p*.47+13.);
    let gravel=fibres(p*23.)*.55+fibres(p*7.4)*.45;
    let sand=mix(vec3f(.075,.062,.048),vec3f(.215,.178,.118),fibres(p*1.41))*(.42+.9*gravel);
    let worn=mix(vec3f(.155,.150,.140),sand,.35+.4*smoothstep(.55,.75,slack));
    let fade=smoothstep(.030,.095,pixel);
    if fade>=1. {return worn*(.75+.5*gravel);}
    // Bend the lattice, so that no outline is an exact ellipse.
    let q=p+.045*(vec2f(fibres(p*6.1),fibres(p*6.1+19.))-.5)+.012*(gravel-.5);
    var bed=cobbles(q,.62,.34*smoothstep(.72,.45,slack));
    var shade=1.;
    if bed.z<=0. {
        shade=smoothstep(-.1,.55,-bed.z);
        bed=cobbles(q+31.7,.23,.94-.75*smoothstep(.55,.75,slack));
    }
    if bed.z<=0. && pixel<.03 {
        shade*=.25+.75*smoothstep(0.,.8,-bed.z);
        bed=cobbles(q*mat2x2f(.8,.6,-.6,.8),.085,.80);
    }
    var ground=sand*shade*(.45+.55*smoothstep(0.,.8,-bed.z));
    if bed.z>0. {
        let kind=bed.w;
        let grit=fibres(p*61.+kind*90.)*.6+fibres(p*(17.+20.*kind)+7.)*.4;
        var stone=mix(vec3f(.070,.078,.088),vec3f(.245,.228,.202),kind*kind);
        stone=mix(stone,vec3f(.185,.112,.080),.7*step(.80,kind)*step(kind,.90));
        stone=mix(stone,vec3f(.47,.455,.425),step(.955,kind));
        // Slime greens the crowns where the water stands.
        stone=mix(stone,vec3f(.050,.060,.028),.55*smoothstep(.35,.7,slack)*smoothstep(.5,.15,length(bed.xy)));
        let n=normalize(vec3f(-bed.xy*1.15,1.));
        let lit=.42+.70*saturate(dot(n,normalize(vec3f(light,.75))))*n.z;
        ground=stone*(.66+.62*grit)*lit*shade;
    }
    return mix(ground,worn,fade);
}
fn riverBed(v:Varying,normal:vec3f,n:vec3f,view:vec3f,base:vec3f,depth:f32,pixel:f32,visibility:f32,tide:f32)->vec3f {
    let light=f.air.x;
    let water=vec3f(.0016,.003,.007)+base*vec3f(.109,.183,.114)*(.082+.88*light)*(.69+.31*visibility);
    let x=bendDirection(vec3f(1.,0.,0.),v.intrinsic);
    let cz=cross(x,n);
    let z=cz*inverseSqrt(max(1e-8,dot(cz,cz)));
    let r=refract(-view,normal,.75019);
    let slope=vec2f(dot(r,x),dot(r,z))/max(.33,-dot(n,r));
    // Two corrections against the actual edited bed. A flat constant
    // depth would make the stones slide when looking along a bank. The bed
    // meets the bank at the waterline, so nothing jumps there.
    let p=v.intrinsic.xz;
    let near=streamAt(p+slope*depth).w;
    let second=streamAt(p+slope*max(0.,near)).w;
    let metres=clamp(.39*depth+.33*near+.28*second,.02,2.2*depth+.02);
    let uv=p+slope*metres;
    let path=metres*(.9+1./max(.34,-dot(n,r)));
    let silt=.44*fibres(uv*.37)+.55*fibres(uv*.083);
    let turbidity=1.09+.82*silt+.65*f.foothills.z;
    let transmit=exp(-path*(turbidity/f.flow.z)*vec3f(1.62,.99,1.06));
    let lit=saturate(dot(n,f.moon.xyz));
    var bottom=vec3f(0.);
    if transmit.b>.007 {
        let sun=vec2f(dot(x,f.moon.xyz),dot(z,f.moon.xyz));
        let stones=shingle(uv,sun,pixel);
        let lens=textureSampleLevel(waves,tiles,(uv+sun*metres*.36-tide*vec2f(.17,.04))/9.6,0,clamp(log2(max(pixel,.01)*26.),0.,5.)).w;
        let caustic=1.+1.49*pow(saturate(-.43*lens*f.flow.y),3.)*(1.-smoothstep(.012,.072,pixel));
        let direct=vec3f(1.16,.95,.71)*visibility*(.16+lit)*caustic;
        let indirect=vec3f(.235,.341,.47);
        bottom=stones*(vec3f(.008,.013,.024)+(direct+indirect)*light);
        bottom*=mix(.86, .34+.46*fibres(uv*2.7),smoothstep(.06,.57,metres));
    }
    return mix(water,bottom,transmit);
}
