// Garden finishes. The scenery library supplies each tissue and patina. This
// file lights thin tissue from behind and cuts the relief at pixel scale.
struct Living { pigment:vec3f, normal:vec3f, rough:f32, metal:f32, through:vec3f, cover:f32, emit:f32 }

fn garden_finish(id:u32)->bool {
    return id==4u || id==13u || id==14u || (id>=46u && id<=52u) || id==55u || id==57u || id==59u || id==60u;
}
fn garden_surface(id:u32,v:Varying,normal:vec3f,base:vec3f,outside:bool,dx:vec3f,dy:vec3f)->Living {
    if id==13u || id==14u || id==48u {return living_surface(id,v,normal,base,outside,dx,dy);}
    if id==4u {return candle_surface(v,normal,base,outside,dx,dy);}
    if id==50u {return claret_surface(v,normal,base,outside);}
    if id==51u {return tulle_surface(v,normal,base,outside);}
    if id==59u {return ribbon_surface(v,normal,base,outside,dx,dy);}
    if id==57u {return Living(base,normal,.7,0.,vec3f(0.),script_cover(v.uv),0.);}
    var worn:Worn;
    switch id {
        case 46u: {worn=weathered_stone(v.local,base);}
        case 47u: {worn=planted_earth(v.local,base);}
        case 52u: {worn=letter_paper(v.local,base);}
        case 55u: {worn=table_linen(v.local,base);}
        case 60u: {worn=baked_dough(v.local,v.uv,base);}
        // Panels share one mesh, so their wear follows the place.
        default: {worn=wrought_iron(v.p,normal.y,base);}
    }
    // Relief finer than a pixel only shimmers.
    let fine=1.-smoothstep(.0015,.006,max(length(dx),length(dy)));
    let height=worn.height*fine;
    let bump=relief_normal(normal,dx,dy,vec2f(dpdx(height),dpdy(height)));
    // Lamplight behind a single sheet shows through it.
    let sheet=select(vec3f(0.),.30*worn.pigment*light_behind(v.p,bump,outside),id==52u);
    // A thin deposit on the paving breaks up toward its rim, at V=0.
    let thin=v.tint.a<.999;
    if thin {worn.pigment=base*(1.+.5*fleck(v.local*31.).w);}
    let ragged=smoothstep(.08,.62,v.uv.y+.9*fleck(v.local*11.).w+.3*fleck(v.local*47.).w);
    return Living(worn.pigment,bump,worn.rough,worn.metal,sheet,select(1.,ragged,thin),v.params.z);
}

// The room holds its breath. As the evening opens, petals on the runner come
// loose in a wave from the bride to the guest, hang, and lie down again where
// they lay. Those near a place where the dream is rewritten stir once more.
struct Adrift { by:vec3f, axis:vec3f, angle:f32 }
fn adrift(at:vec3f)->Adrift {
    let t=f.eye_time.w;
    let seed=vec3f(grain(at.xz*517.),grain(at.xz*331.+7.),grain(at.xz*719.+3.));
    var free=0.;
    if f.scene.x==0. && t<9.5 && abs(at.x)<1.9 && at.z>2. {
        let along=saturate((at.z-3.)/4.5);
        let rise=1.5+1.1*along+.4*seed.x;
        let sink=5.7+.5*along+.3*seed.y;
        free=smoothstep(rise,rise+2.,t)*(1.-smoothstep(sink,sink+2.5,t));
    }
    // The age of the change, which is over after 1.1 seconds.
    if f.flux.x>0. && f.flux.y>0. && f.rewrite.w>0. {
        let near=1.-smoothstep(.6,3.4,distance(at.xz,f.rewrite.xz)-f.rewrite.w);
        let stir=sin(3.1415927*saturate(f.flux.y/1.1));
        free=max(free,.35*near*stir*stir);
    }
    let phase=6.2831853*seed;
    let height=free*mix(.14,.92,seed.z);
    let sway=vec3f(.12*sin(.8*t+phase.x),.05*sin(1.1*t+phase.y),.12*cos(.7*t+phase.z));
    return Adrift(vec3f(0.,height,0.)+height*sway,normalize(vec3f(cos(phase.x),.8,sin(phase.x))),
        free*(1.2+2.2*seed.y+.6*sin(.9*t+phase.z)+.5*(min(t,9.)-4.2)));
}
fn spun(v:vec3f,axis:vec3f,angle:f32)->vec3f {
    let c=cos(angle);
    return v*c+cross(axis,v)*sin(angle)+axis*(dot(axis,v)*(1.-c));
}

// Light that lands on the far side of a thin sheet and leaves on this one.
fn light_behind(p:vec3f,n:vec3f,outside:bool)->vec3f {
    let place=volume_uv(p-.15*n);
    let lamp=energy(place);
    let beam=textureSampleLevel(direct,tiles,place,0.).xyz*2.-1.;
    let facing=saturate(.34-.8*dot(n,normalize(beam+vec3f(0.,.012,0.))));
    let steady=saturate(length(beam)*1.47);
    var light=lamp.rgb*(.10+.80*mix(.4,facing,steady))*f.weather.x*(1.-.5*lamp.w);
    // The moonlit sky, from the same fixed key that casts the shadows.
    let key=saturate(.2-.8*dot(n,normalize(vec3f(-.41,1.,.28))));
    light+=select(vec3f(.11,.08,.07),vec3f(.24,.28,.42),outside)*key*(.045+.955*f.weather.x);
    return light;
}
fn living_surface(id:u32,v:Varying,normal:vec3f,base:vec3f,outside:bool,dx:vec3f,dy:vec3f)->Living {
    let view=normalize(f.eye_time.xyz-v.p);
    // Mesh fronts are the outside of a petal and the upper face of a leaf.
    let front=dot(normal,view)>=0.;
    let n=select(-normal,normal,front);
    let petal=id==14u;
    var tissue:Tissue;
    if petal {tissue=petal_tissue(v.uv,base,front);}
    else if id==48u {tissue=grass_tissue(v.uv,base);}
    else {tissue=leaf_tissue(v.uv,base,!front);}
    let pixel=max(length(dx),length(dy));
    // Veins stand about a fifth of a millimetre proud.
    let close=1.-smoothstep(.0006,.0022,pixel);
    let height=select(.00022,.00012,petal)*tissue.height*close;
    let bump=relief_normal(n,dx,dy,vec2f(dpdx(height),dpdy(height)));
    // The body colours light twice on the way through.
    let peak=max(tissue.pigment.r,max(tissue.pigment.g,tissue.pigment.b));
    let hue=tissue.pigment/max(peak,.001);
    let stain=select(vec3f(.98,1.12,.34)*hue*sqrt(peak)*.44,hue*hue*sqrt(peak)*.60,petal);
    let through=stain*tissue.clear*light_behind(v.p,bump,outside);
    // Papillae on a petal scatter a soft bloom toward grazing views.
    let graze=pow(1.-saturate(dot(bump,view)),3.);
    let nap=select(0.,.20*graze*tissue.clear,petal);
    let place=volume_uv(v.p+.14*n);
    let around=energy(place).rgb*f.weather.x+select(vec3f(.03),vec3f(.09,.11,.17),outside);
    return Living(tissue.pigment,bump,tissue.rough,0.,through+sqrt(tissue.pigment)*around*nap,1.,v.params.z);
}

// Double-faced satin. Its threads float along the ribbon, so a lamp draws out
// into a bar across it, and drawing it tight leaves slack ridges at a slant.
fn ribbon_surface(v:Varying,normal:vec3f,base:vec3f,outside:bool,dx:vec3f,dy:vec3f)->Living {
    let view=normalize(f.eye_time.xyz-v.p);
    let n=select(-normal,normal,dot(normal,view)>=0.);
    let bound=v.uv.x>=1.;
    let x=(v.uv.x-select(0.,1.,bound))/.98;
    let s=2.*x-1.;
    let pixel=max(length(dx),length(dy));
    let close=1.-smoothstep(.0004,.0016,pixel);
    let slack=fibres(vec2f(v.uv.y*2.6+2.2*x,x*1.7))+.4*fibres(vec2f(v.uv.y*7.1-3.*x,x*3.+5.));
    // A corded edge of half a millimetre.
    let cord=smoothstep(.93,.97,abs(s));
    let height=.0011*slack+.00022*cord*close;
    let bump=relief_normal(n,dx,dy,vec2f(dpdx(height),dpdy(height)));
    let ribs=vein_line(v.uv.y*26.,2.);
    let shade=1.-.62*smoothstep(-.05,.5,s)*select(0.,1.,bound);
    let body=base*(1.-.10*cord-.05*ribs)*shade;
    // Light comes through a loose end, and the floats catch it edge on.
    let graze=pow(1.-saturate(dot(bump,view)),3.);
    let around=energy(volume_uv(v.p+.14*n)).rgb*f.weather.x+select(vec3f(.03),vec3f(.09,.11,.17),outside);
    let lit=.22*base*light_behind(v.p,bump,outside)*select(1.,0.,bound)+base*around*.16*graze;
    return Living(body,bump,.34+.10*ribs*close,0.,lit*shade,1.,0.);
}

fn candle_surface(v:Varying,normal:vec3f,base:vec3f,outside:bool,dx:vec3f,dy:vec3f)->Living {
    let wax=candle_wax(v.local,v.uv,base);
    let fine=1.-smoothstep(.0004,.002,max(length(dx),length(dy)));
    let liquid=v.params.x<.2;
    let height=select(wax.height*fine,0.,liquid);
    let bump=relief_normal(normal,dx,dy,vec2f(dpdx(height),dpdy(height)));
    // The flame lights the wall from inside. It reddens as the wax thickens.
    let depth=1.-saturate(v.uv.y);
    let flame=select(0.,1.,v.params.z>.05 && !snuffed(v.p))*
        (vec3f(1.45,.66,.21)*exp(-depth*vec3f(7.,9.5,14.))+vec3f(.16,.05,.012)*exp(-depth*2.6));
    let through=wax.pigment*(flame+.42*light_behind(v.p,bump,outside)*vec3f(1.,.82,.60));
    let rough=select(clamp(v.params.x+wax.rough-.46,.08,.98),v.params.x,liquid);
    return Living(wax.pigment*.82,bump,rough,0.,through,1.,0.);
}
// A full flute is a lens. It turns the room upside down and stains it gold.
// Strings of beads climb the inside of the glass and grow as they rise.
fn champagne_surface(v:Varying,normal:vec3f,outside:bool)->Living {
    let reach=f.eye_time.xyz-v.p;
    let view=normalize(reach);
    let n=select(-normal,normal,dot(normal,view)>=0.);
    let within=refract(-view,n,1./1.34);
    let beyond=normalize(2.*dot(within,-view)*within+view);
    let there=energy(volume_uv(v.p+beyond*.9)).rgb+energy(volume_uv(v.p+beyond*2.8)).rgb;
    let depth=max(-dot(within,n),0.);
    let gold=exp(-depth*vec3f(.05,.34,1.32))*mix(.38,1.,smoothstep(.62,.97,depth));
    // Lamps behind the glass gather low in the bowl, where the lens is strongest.
    let gather=light_behind(v.p,n,outside)*pow(depth,6.)*.22;
    let lane=v.uv.x*24.;
    let luck=fract(sin(floor(lane)*vec2f(127.1,311.7))*43758.55);
    let pitch=.0052+.006*luck.y;
    let climb=(v.local.y-f.eye_time.w*(.024+.026*luck.x))/pitch+luck.y;
    let at=vec2f((fract(lane)-.3-.4*luck.x)*.0065,(fract(climb)-.5)*pitch);
    let size=.00026+.0045*max(v.local.y-.066,0.);
    let pixel=.0009*length(reach);
    let bead=(1.-smoothstep(size-.5*pixel,size+.5*pixel,length(at)))*min(1.,size*size/(pixel*pixel*.3))*step(.35,luck.x);
    // Foam clings in a thin ring where the drink meets the wall.
    let foam=.35*smoothstep(.8,1.,v.uv.y);
    let light=(there*.155*f.weather.x+gather)*gold+light_behind(v.p,n,outside)*(.30*bead+foam)*vec3f(1.,.9,.68);
    return Living(vec3f(.05,.035,.012),normal,.06,0.,light,1.,0.);
}
// Red wine is nearly black in the bowl. V is 1 where it thins to ruby.
fn claret_surface(v:Varying,normal:vec3f,base:vec3f,outside:bool)->Living {
    if base.g>.3 {return champagne_surface(v,normal,outside);}
    let thick=pow(max(1.-saturate(v.uv.y),1e-6),1.6);
    let ruby=exp(-thick*vec3f(1.5,7.5,6.));
    let glow=light_behind(v.p,normal,outside)*vec3f(1.25,.16,.20)*ruby;
    // Drawn unsorted with the glass, so only the near side may show.
    let near=step(0.,dot(normal,f.eye_time.xyz-v.p));
    return Living(base*mix(.10,.6,saturate(v.uv.y)),normal,.08,0.,glow,near,0.);
}
// Fine net. Seen edge on, a fold stacks many threads into each pixel, which
// is what draws the bright lines of tulle.
fn tulle_surface(v:Varying,normal:vec3f,base:vec3f,outside:bool)->Living {
    let view=normalize(f.eye_time.xyz-v.p);
    // Creases too fine for the mesh run down the length and lean both ways.
    let q=v.uv*vec2f(.741,1.121);
    let height=.0042*fibres(vec2f(q.x*31.+q.y*9.,q.y*6.))+.0034*fibres(vec2f(q.x*38.-q.y*17.,q.y*11.+7.))
        +.0011*fibres(q*vec2f(120.,41.));
    let crimped=relief_normal(normal,dpdx(v.p),dpdy(v.p),vec2f(dpdx(height),dpdy(height)));
    let facing=max(.07,abs(dot(crimped,view)));
    let open=1.-tulle_cover(v.uv);
    let cover=1.-pow(max(open,0.),min(1./facing,9.));
    let n=select(-crimped,crimped,dot(crimped,view)>=0.);
    let through=.25*base*light_behind(v.p,n,outside);
    return Living(base,n,.62,0.,through,cover,0.);
}
