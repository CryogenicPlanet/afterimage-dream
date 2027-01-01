@group(0) @binding(14) var bounce: texture_3d<f32>;
@group(0) @binding(15) var direct: texture_3d<f32>;

@group(0) @binding(16) var sky_map:texture_2d<f32>;
@group(0) @binding(19) var traced:texture_2d_array<f32>;
@group(0) @binding(20) var mirrors:texture_2d<f32>;
// A metre-space volume, built when the set changes. Trilinear filtering is
// important for moving silhouettes. Clamp explicitly to avoid wrapping an
// offstage light back into the room.
fn volume_uv(p:vec3f)->vec3f{
    let size=vec3f(textureDimensions(bounce));
    return clamp((p-FIELD_CORNER)/FIELD_CELL, vec3f(.51), size-.51)/size;
}
fn energy(lookup:vec3f)->vec4f {
    let c=textureSampleLevel(bounce,tiles,lookup,0.);
    return vec4f(c.rgb/max(vec3f(.065),1.-c.rgb),c.a);
}

// Soft-edged disc in reflection. Once it is smaller than a pixel, keep its
// energy instead of its brightness so that a far eye stays dark.
fn tear_glint(ray:vec3f,toward:vec3f,size:f32,spread:f32)->f32 {
    let off=length(ray-toward);
    let edge=max(size*.30,spread*.75);
    let covered=size/(size+spread*.5);
    return (1.-smoothstep(size-edge,size+edge,off))*covered*covered;
}
struct Traced { light:Harmonics, open:f32, share:f32 }
// The light rays found on the surface under this pixel, from the half-size
// samples that lie on it. Glass, and all else outside the depth pass, has none.
fn traced_light(clip:vec4f)->Traced {
    let z=1./clip.w;
    let slack=.010*z+2.5*fwidth(z)+.004;
    if f.mood.z<=0. {return Traced(Harmonics(vec4f(0.),vec2f(0.)),1.,0.);}
    let limit=vec2i(textureDimensions(traced))-1;
    let q=(clip.xy-.5)*.5;
    let base=floor(q);
    let t=q-base;
    var shape=vec4f(0.);
    var tint=vec3f(0.);
    var total=0.;
    for(var i=0;i<4;i++) {
        let o=vec2i(i&1,i>>1u);
        let s=min(vec2i(base)+o,limit);
        let c=textureLoad(traced,s,1,0);
        let off=abs(c.z-z);
        if off>slack {continue;}
        let w=(mix(1.-t.x,t.x,f32(o.x))*mix(1.-t.y,t.y,f32(o.y))+.002)*(1.02-off/slack);
        shape+=w*textureLoad(traced,s,0,0);
        tint+=w*c.xyw;
        total+=w;
    }
    if total<=0. {return Traced(Harmonics(vec4f(0.),vec2f(0.)),1.,0.);}
    return Traced(Harmonics(shape/total,tint.xy/total),tint.z/total,1.);
}
fn pointLight(p:vec3f,n:vec3f,source:vec3f,strength:f32)->f32{
    let d=source-p;
    let dn=d*inverseSqrt(max(1e-8,dot(d,d)));
    return strength*(.17+.83*saturate(dot(n,dn)))/(.53+dot(d,d));
}

// Bare skin, set by the wardrobe's pixel stage. The direction in which it is
// open, the closed share of its sky, its smooth normal and its film of oil.
struct Flesh { open:vec3f, closed:f32, bare:vec3f, oil:f32 }
var<private> flesh:Flesh;
struct EyeInfo { axis:vec3f, right:vec3f, below:vec3f, iris_uv:vec2f, iris_mask:f32, meniscus:f32 }
var<private> eye_info:EyeInfo;
// The part of a lamp that clears the brow, nose and chin. Compare the opening
// with a bare horizon, so that the terminator is not darkened twice.
fn unshaded(to:vec3f)->f32 {
    let limit=sqrt(saturate(flesh.closed-.03));
    let seen=smoothstep(limit-.34,limit+.34,dot(flesh.open,to));
    let bare=smoothstep(-.34,.34,dot(flesh.bare,to));
    return min(1.,(seen+.04)/(bare+.04));
}
fn pow5(x:f32)->f32 {
    let t=1.-x;
    let t2=t*t;
    return t2*t2*t;
}
// Energy-conserving GGX microfacet specular with Hammon's height-correlated
// Smith visibility (zero sqrt, single division) and Schlick Fresnel.
fn ggx_lobe(ndv:f32,ndl:f32,ndh:f32,a:f32)->f32 {
    let a2=a*a;
    let denom=ndh*ndh*(a2-1.)+1.;
    let vis_denom=mix(2.*ndl*ndv,ndl+ndv,a);
    return a2*ndl/max(1e-5,6.2831853*denom*denom*vis_denom);
}
fn ggx_spec(n:vec3f,view:vec3f,ndv:f32,wi:vec3f,f0:vec3f,rough:f32,aa_var:f32)->vec3f {
    let ndl=dot(n,wi);
    if ndl<=0. {return vec3f(0.);}
    let hv=wi+view;
    let h=hv*inverseSqrt(max(1e-8,dot(hv,hv)));
    let ndh=saturate(dot(n,h));
    let vdh=saturate(dot(view,h));
    let a=clamp(rough*rough+aa_var,.05,1.);
    let f=f0+(1.-f0)*pow5(vdh);
    return f*ggx_lobe(ndv,ndl,ndh,a);
}
// Chromatic subsurface wrap for skin: red light scatters further past the
// terminator than green or blue, keeping facial planes warm and soft without
// muddying pores, washing out deep skin tones, or spiking red on backlit rims.
fn skin_diffuse(ndl:f32)->vec3f {
    let w=vec3f(.42,.37,.33);
    let wrapped=saturate((vec3f(ndl)+w)/(1.+w));
    let band=exp2(-14.*(ndl+.05)*(ndl+.05))*vec3f(.034,.014,.007);
    return wrapped+band;
}
// Skin reflects through a thin film of oil. Dual-lobe GGX with geometric AA:
// a broad dermis sheen draws the planes of a cheek or brow, while a crisp
// narrow oil lobe sits on the nose, forehead and lips without subpixel shimmer.
fn skin_gloss(n:vec3f,view:vec3f,to:vec3f,aa_var:f32)->f32 {
    let ndl=dot(n,to);
    if ndl<=0. {return 0.;}
    let ndv=max(.001,abs(dot(n,view)));
    let hv=to+view;
    let h=hv*inverseSqrt(max(1e-8,dot(hv,hv)));
    let ndh=saturate(dot(n,h));
    let f=.028+.972*pow5(saturate(dot(view,h)));
    // Dry skin, on an arm or a shoulder, is chalkier than a face.
    let dry=1.-smoothstep(.05,.22,flesh.oil);
    let broad=ggx_lobe(ndv,ndl,ndh,clamp(.21+.15*dry+aa_var,.16,1.));
    let oil=ggx_lobe(ndv,ndl,ndh,clamp(.05+aa_var,.05,1.));
    return f*((1.02-.25*dry)*broad+flesh.oil*.60*oil);
}
// Microfiber grazing sheen (Estevez & Kulla Charlie-style falloff) for satin,
// velvet and wool silhouettes.
fn cloth_sheen(n:vec3f,view:vec3f,wi:vec3f,rough:f32)->f32 {
    let ndl=saturate(dot(n,wi));
    if ndl<=0. {return 0.;}
    let hv=wi+view;
    let h=hv*inverseSqrt(max(1e-8,dot(hv,hv)));
    let sin2h=max(.001,1.-dot(n,h)*dot(n,h));
    let inv_r=1./max(.22,rough);
    return (2.+inv_r)*pow(sin2h,inv_r*.5)*.032*ndl;
}
fn illuminate(v:Varying,n:vec3f,base:vec3f)->vec3f {
    // Past the terrace the town lights people, not the hotel.
    let out=select(0.,smoothstep(17.,21.,-v.p.z),f.scene.x==0.);
    if out<=0. {return radiance(v,n,base,true,false);}
    let lit=abroad(v,n,base);
    if out>=1. {return lit;}
    return mix(radiance(v,n,base,true,false),lit,out);
}
// A person under the sun or moon, the sky and the lanterns of the street. Only
// those within a few metres have a body, where the air does not show.
fn abroad(person:Varying,facing:vec3f,base:vec3f)->vec3f {
    var v=person;
    v.intrinsic=v.p;
    let style=u32(round(v.params.w));
    let skin=style==20u;
    let has_hair=style==22u;
    let day=f.air.x;
    let rough=clamp(v.params.x,.16,1.);
    let eye=normalize(f.eye_time.xyz-v.p);
    var n=facing;
    if dot(n,eye)<0. && (has_hair || style==23u) {n=-n;}
    var nd=n;
    var open=1.;
    if skin {
        nd=normalize(mix(flesh.bare,n,.38));
        open=max(1.-flesh.closed,.0001);
    } else if style==23u || style==25u || style>=28u {open=1.-.82*cut.closed;}
    let nook=select(vec3f(open),pow(vec3f(open),vec3f(.88,1.03,1.09)),skin);
    let up=normalize(bendDirection(vec3f(0.,1.,0.),v.p));
    let clear=sunlit_once(v.p,normalize(v.n));
    let field=lantern_field(v)*2.;
    let reach=length(field);
    let toward=field/max(reach,1.e-5);
    let dusk=(1.-day)*(1.-day);
    let sun=(key_colour()*1.08*day+vec3f(.40,.56,.86)*saturate(f.moon.w*55.)*(1.-day))*clear;
    let lantern=lamp_hue*(reach*8.6*dusk);
    var light=town_light(field,nd,up,clear,.92)*select(1.,mix(.68,.47,day),skin);
    if skin {
        // Red light travels furthest under skin, past the edge of a shadow.
        let a=dot(nd,f.moon.xyz);
        let b=dot(nd,toward);
        light+=(skin_diffuse(a)-saturate(a))*.7*sun+(skin_diffuse(b)-saturate(b))*lantern;
    }
    let facing_eye=saturate(abs(dot(n,eye)));
    let rim=pow(1.-facing_eye,3.);
    // Below the horizon lies the street, which is darker.
    let mirrored=reflect(-eye,n);
    let sky=roof_sky(mirrored,up)*mix(.22,1.,smoothstep(-.35,.1,dot(mirrored,up)));
    var lit=base*light*nook;
    if style==21u {
        let window=normalize(eye+f.moon.xyz*.5+up*.2);
        let spread=max(length(fwidth(n)),.0005);
        lit+=sky*.05+(key_colour()*day*.55+vec3f(.30,.34,.44))*tear_glint(mirrored,window,.085,spread)
            +min(lantern,vec3f(2.))*tear_glint(mirrored,normalize(eye+toward*.6),.07,spread);
    } else if skin {
        lit+=nook*(sun*skin_gloss(n,eye,f.moon.xyz,0.)+lantern*skin_gloss(n,eye,toward,0.)+sky*(.03+.25*rim));
    } else if has_hair {
        let deep=mix(.32,1.,strand.open*strand.open);
        lit=base*light*deep+hair_light(eye,f.moon.xyz,n,base)*sun+hair_light(eye,toward,n,base)*lantern+sky*(.10*rim*deep);
    } else {
        let nap=cloth_sheen(n,eye,f.moon.xyz,.5)*sun+cloth_sheen(n,eye,toward,.5)*lantern;
        // Shoe leather and horn shine, wool does not.
        let gloss=(1.-rough)*(1.-rough);
        let half_way=normalize(eye+mix(toward,f.moon.xyz,day));
        let shine=pow(saturate(dot(n,half_way)),mix(90.,8.,rough*rough))*gloss;
        lit+=nook*(nap*(base*.8+vec3f(.06))+(sun+lantern)*shine*.35+sky*rim*(.10+.5*(1.-rough)));
    }
    if f.handheld.w>.001 {
        let to=f.handheld.xyz-v.p;
        let d2=dot(to,to);
        lit+=base*f.hand_color.rgb*nook*(f.handheld.w*saturate(dot(nd,to*inverseSqrt(max(d2,1.e-5))))*(1.-smoothstep(12.,35.,d2))/(2.34+d2));
    }
    return lit*mix(vec3f(1.),f.sky_tint.rgb,.73);
}
// Pass person=false as a constant where no skin, hair or clothing can
// appear, so the compiler can drop those finishes.
fn radiance(v:Varying,n_in:vec3f,pigment:vec3f,person:bool,worked:bool)->vec3f{
    // Clear vessels are thinner than .12 and their contents are opaque.
    let cast_body=!CORE_ONLY && !person && worked && casting.opacity>0. && v.tint.a>=.12 && v.tint.a<.99;
    let base=select(pigment,casting.body,cast_body);
    let style=u32(round(v.params.w));
    let human=person && style>=20u && style<30u;
    let skin_tone=person && style==20u;
    let has_hair=person && style==22u;
    let coach_finish=!person && style>=140u && style<=144u;
    let rough=clamp(v.params.x,.08,1.);
    let metal=saturate(v.params.y);
    let p=v.p; let eye=f.eye_time.xyz;
    let view=normalize(eye-p);
    var n=n_in;
    // A fold of a dress curves a little past the eye before it shows its inside.
    // Flipped there, its normal would find no light and draw a black slit.
    let past=dot(n,view);
    if past<0. && person && style==23u && dot(v.n,view)>=-.05*length(v.n) {n=normalize(n-past*view);}
    else if past<0. && (style==7u || style==9u || style==11u || style==12u || style==22u || style==23u || style>=100u) {n=-n;}
    // On skin, diffuse light scatters smoothly beneath the epidermis while
    // pores and fine creases sharpen only the surface oil specular.
    var nd=n;
    if skin_tone {nd=normalize(mix(flesh.bare,n,.38));}
    let facing=saturate(abs(dot(n,view)));
    let rim=pow(1.-facing,3.);
    let power=f.weather.x;
    let day=.045+.955*power;
    let garden=select(0.,1.-smoothstep(-8.4,-7.5,p.z),f.scene.x==0.);
    let studio=select(0.,1.,f.scene.x==2.);
    let station=select(0.,1.,f.scene.x==1.);
    // The reflected hotel shares the original room's baked lamp field.
    let reflected=f.fabric.w>0. && p.y>f.fabric.w*.5 && p.y<f.fabric.w+.25 &&
        abs(p.x)<10.4 && abs(p.z-.5)<8.95;
    var ray=traced_light(v.clip);
    // The rays meet a solid body where a skirt or an armpit shows its inside.
    let lining=person && (style==23u || style==25u || style>=28u) && dot(v.n,view)<-.05*length(v.n);
    if lining {ray.share=0.;}
    var lamp=vec4f(0.);
    var direction=vec3f(0.);
    var beam_w=0.;
    var lamp_return=vec4f(0.);
    var sky_return=vec4f(0.);
    var transfer=0.;
    if ray.share>0. {
        // Treat what arrives as one lamp in its brightest direction, so gloss
        // and sheen are cut off by the same shadows as the diffuse light.
        let steer=length(ray.light.shape.xyz);
        direction=ray.light.shape.xyz/max(1e-6,steer);
        lamp=vec4f(received(ray.light,direction),0.);
        direction*=.68*saturate(steer/(1.6*ray.light.shape.w+1e-6));
    } else {
        let probe=p+.136*n;
        let lookup=volume_uv(select(probe,vec3f(probe.x,f.fabric.w-probe.y,probe.z),reflected));
        lamp=energy(lookup);
        let beam=textureSampleLevel(direct,tiles,lookup,0.);
        direction=beam.xyz*2.-1.;
        beam_w=beam.w;
        // The two half-resolution levels are independent, prefiltered diffuse
        // returns. Sample on the receiver's air side, never a wrapped texel.
        let air=p+.60*n;
        let cell=select(air,vec3f(air.x,f.fabric.w-air.y,air.z),reflected);
        let border=vec3f(1.02)/vec3f(textureDimensions(bounce));
        let uvw=clamp(volume_uv(cell),border,1.-border);
        lamp_return=textureSampleLevel(bounce,tiles,uvw,1.);
        sky_return=textureSampleLevel(direct,tiles,uvw,1.);
        let axes=vec3f(lamp_return.a,max(0.,1.-lamp_return.a-sky_return.a),sky_return.a);
        // Two parallel patches near a probe seldom see one another. Suppress
        // their self-return while preserving floor-to-wall colour.
        transfer=1.-.81*dot(n*n,axes);
        if reflected {direction.y=-direction.y;}
    }
    let to_lamp=normalize(direction+vec3f(0.,.012,0.));
    let wrap=select(.10,.31,skin_tone);
    let lamp_dot=dot(nd,to_lamp);
    let cosine=saturate((lamp_dot+wrap)/(1.+wrap));
    let lamp_strength=saturate(length(direction)*1.47);
    var approach=mix(.53,cosine,lamp_strength);
    // A single plane should not heavily shadow its own face. Keep the
    // original contact weight on floors and between adjoining solids.
    // The doubled ballroom has no ceiling to hang its chandeliers from.
    let no_rays=f.scene.z<.5 && f.mood.z<=0. && f.fabric.w<=0.;
    let corner=max(beam_w,abs(n.y));
    var occlusion=select(1.-lamp.w*select(.24+.32*corner,.36+.38*corner,no_rays),mix(.42,1.,ray.open),ray.share>0.);
    // A layer of clothing shades the one beneath it.
    if human && (style==23u || style==25u || style>=28u) {occlusion*=1.-.82*cut.closed;}
    if lining {occlusion*=.4;}
    let key=normalize(vec3f(-.41,1.,.28));
    let fill=normalize(vec3f(.49,.43,-.81));
    let key_dot=dot(nd,key);
    var a=saturate((key_dot+wrap)/(1.+wrap));
    var b=saturate(dot(nd,fill));
    var lamp_clear=1.;
    var key_clear=1.;
    // Light returned by neighbouring skin keeps a crease red instead of grey.
    var nook=vec3f(1.);
    var light_field=lamp.rgb*(.113+.83*approach);
    if skin_tone {
        lamp_clear=unshaded(to_lamp);
        key_clear=unshaded(key);
        approach*=lamp_clear;
        a*=key_clear;
        b*=unshaded(fill);
        nook=pow(vec3f(max(1.-flesh.closed,.0001)),vec3f(.88,1.03,1.09));
        light_field=lamp.rgb*(.113*nook+.83*mix(vec3f(.53),skin_diffuse(lamp_dot),lamp_strength)*lamp_clear);
    }
    if ray.share>0. {
        light_field=received(ray.light,nd);
        if skin_tone {light_field=mix(light_field,received(ray.light,flesh.bare*.70),vec3f(.80,.62,.52))*mix(vec3f(1.),nook,.6);}
    }
    // Rays already found the light of the sky, the walls and the floor. What
    // stands in for it elsewhere would only fill the shadows again.
    let guess=1.-ray.share;
    // The rays dim each lamp themselves, and what remains in the dark is fire and dusk.
    let lamp_power=mix(power,1.,ray.share);
    let kept=mix(power*day,1.,ray.share);
    let fallback=select(1.,mix(.32,.92,garden),no_rays);
    let cool_scale=select(1.,mix(.16,.78,garden),no_rays);
    let ambient=mix(vec3f(.040,.036,.055),vec3f(.112,.140,.270),garden)*(.81+.36*nd.y)*nook*guess*fallback;
    let cool=vec3f(.198,.327,.68)*(1.+.34*station)*cool_scale;
    var pin=mix(vec3f(.34,.237,.174),vec3f(.42,.48,.71),garden)*mix(.55*garden,select(1.,mix(.26,.70,garden),no_rays),guess);
    if f.air.x>0. {
        // Real traced sunlight replaces the fixed night moonlight key on the terrace.
        pin*=1.-f.air.x*garden*ray.share;
    }
    let veil=vec3f(.026,.018,.028)*(.5+.5*nd.y)*guess*fallback;
    var spot=0.;
    if f.focus.z>0. {spot=f.focus.z*(1.-smoothstep(.95,3.,distance(p.xz,f.focus.xy)));}
    let projected=abs(from_light(p).xy);
    let coverage=(1.-smoothstep(3.60,4.40,p.y))*(1.-smoothstep(.92,1.,max(projected.x,projected.y)));
    var shade=1.;
    if coverage>0. {shade=mix(1.,incident(p,normalize(v.n),v.clip.xy),coverage);}
    let visibility=mix(vec3f(.16,.21,.36),vec3f(1.),shade);
    // Clear edge light on people in front of a cool window. A diffuse wrap
    // and a little back-scattered red soften skin in deep shadow.
    var stage:vec3f;
    var behind=vec3f(0.);
    if skin_tone {
        let a_rgb=skin_diffuse(key_dot)*key_clear;
        stage=(ambient+veil+cool*(.46*b*guess)+pin*a_rgb*visibility)*occlusion;
        stage+=vec3f(1.,.73,.52)*spot*(.12+.68*a_rgb)*visibility;
    } else {
        stage=(ambient+veil+cool*(.46*b*guess)+pin*a*visibility)*occlusion;
        stage+=vec3f(1.,.73,.52)*spot*(.12+.68*a)*visibility;
    }
    // Traced light already carries sun and lamp shadows and dimming; only
    // relax the fixed overhead night shadow map on traced pixels by day, and
    // apply hall lamp dimming solely to the non-traced fallback.
    let vis_mix=select(mix(visibility,vec3f(1.),.55),
        mix(mix(visibility,vec3f(1.),.55),vec3f(1.),f.air.x),f.air.x>0. && ray.share>0.);
    var hall_lamp_keep=1.;
    if f.air.x>0. && ((f.scene.x==0. && p.z<8.9 && abs(p.x)<10.8) || f.scene.x==1.) {
        hall_lamp_keep=1.-.97*smoothstep(.42,.95,f.air.x);
    }
    var found=kept*mix(hall_lamp_keep,1.,ray.share)*light_field*vis_mix;
    if human {
        let camera=normalize(view+vec3f(-.4,.45,.32));
        let fill_face=.014+.052*saturate(dot(n,camera));
        var kindness=fill_face*vec3f(.92,.88,1.)*.70*nook+vec3f(.07,.020,.021)*(1.-shade)*b;
        // Lamps on the far side graze the outline.
        if ray.share>0. {
            let bv=n-1.4*view;
            behind=received(ray.light,bv*inverseSqrt(max(1e-8,dot(bv,bv))));
        }else{
            let around=p-view*1.3+vec3f(0.,.3,0.);
            behind=energy(volume_uv(select(around,vec3f(around.x,f.fabric.w-around.y,around.z),reflected))).rgb;
        }
        behind*=kept;
        behind*=(.55+.45*n.y)*occlusion/(1.+.9*max(behind.r,max(behind.g,behind.b)));
        found+=behind*rim*1.5;
        // Subtle warm-key / cool-shadow rim shift while the dream bends (no neon cyan/pink).
        let bend_w=dream_bend();
        if bend_w>0. {
            let side_rim=mix(vec3f(.12,.16,.24),vec3f(.34,.22,.14),smoothstep(-.25,.25,dot(n,vec3f(1.,0.,.5))));
            stage+=side_rim*(.06+rim*.28)*b*bend_w*power;
        }
        if skin_tone {
            kindness+=(vec3f(.060,.018,.010)*(1.-a)+vec3f(.043,.036,.033))*nook;
        }
        // A person in a dream is lit for the audience, not by the backdrop.
        let limelight=f.mood.x*step(.5,f.scene.x)*f.weather.x;
        kindness+=vec3f(.150,.122,.104)*(limelight*nook*(.22+.78*saturate(dot(n,camera))));
        stage+=kindness*mix(.10,1.,max(guess,limelight));
    }
    let outdoors=saturate(garden+.51*station+.58*studio+.87*step(2.5,f.scene.x));
    var irradiance=stage*day+found;
    if guess>0. {
        let sky_bounce=select(1.,mix(.20,1.,outdoors),no_rays);
        let returned=lamp_return.rgb*lamp_return.rgb*(5.1*power*hall_lamp_keep)+sky_return.rgb*sky_return.rgb*(3.8*f.air.x*sky_bounce);
        let peak=max(returned.r,max(returned.g,returned.b));
        irradiance+=returned*nook*occlusion*transfer*(guess/(1.+.78*peak));
        if f.air.x>0. {
            // Non-traced fallback: warm sun key plus cool sky fill instead of blue wash.
            let sun_l=key_colour()*saturate(dot(nd,f.moon.xyz))*mix(.18*sky_bounce,1.18,outdoors);
            let sky_l=mix(vec3f(.16,.22,.32),vec3f(.28,.44,.76),.5+.5*nd.y)*f.air.x*mix(.22*sky_bounce,.82,outdoors);
            irradiance+=(sun_l+sky_l)*occlusion*guess;
        }
    }
    irradiance*=mix(vec3f(1.),f.sky_tint.rgb,.21+outdoors*.49);
    if f.air.z>0. && outdoors>0. {
        irradiance+=vec3f(.018,.073,.057)*outdoors*f.air.z*(.73+.27*sin(p.x*.9+f.eye_time.w*.4));
    }
    // The room probes cannot resolve a millimetre between the layers of
    // a prop. Leave direct flash and fire alone even in deep crevices.
    let designed=!CORE_ONLY && !person && style>=100u && v.satin>.5;
    let cavity=select(1.,mix(.42,1.,saturate(v.satin-1.)),designed);
    irradiance*=cavity;
    var fire=0.;
    if f.fire.w*guess>.0001 {
        fire=pointLight(p,n,f.fire.xyz+vec3f(0,.46,0),f.fire.w*guess*(3.42+.39*sin(15.*f.eye_time.w)));
    }
    irradiance+=vec3f(1.,.23,.029)*fire+vec3f(1.34,1.51,1.9)*f.weather.w;
    if f.impulse.w > .001 {
        let d = f.impulse.xyz - p;
        let d2 = dot(d,d);
        let incoming = d * inverseSqrt(max(d2, .00001));
        let edge = .09 + .91*saturate(dot(n,incoming));
        let shine = pow(saturate(dot(reflect(-view,n),incoming)), 48.);
        irradiance+=f.impulse_color.rgb * f.impulse.w * (edge + shine * (1.-rough))
            * (1.-smoothstep(18., 63., d2)) / (1.18 + d2);
    }
    var distance2=0.;
    var handLight=vec3f(0.);
    var handDir=vec3f(0.,1.,0.);
    var hand_clear=1.;
    if f.handheld.w>.001 {
        let handDelta=f.handheld.xyz-p;
        distance2=dot(handDelta,handDelta);
        // Compress the near-field peak from an impulse, retaining the
        // continuous lamp's exposure and the flash grazing the barrel.
        let handPeak=max(f.handheld.w-7.,0.);
        let handIntensity=f.handheld.w-handPeak*.59*(1.-smoothstep(1.5,16.,distance2));
        handLight=f.hand_color.rgb*handIntensity*(1.-smoothstep(12.,35.,distance2))/(2.34+distance2);
        handDir=handDelta*inverseSqrt(max(.00001,distance2));
        if skin_tone {hand_clear=unshaded(handDir);}
        let hand_diff=select(vec3f(saturate(dot(nd,handDir))),skin_diffuse(dot(nd,handDir)),skin_tone);
        irradiance+=handLight*(.075*nook+.88*hand_clear*hand_diff)*mix(.16,1.,smoothstep(.06,.6,distance2));
    }
    if studio>0. && f.scene.y>0. {
        let red=vec3f(1.,.038,.008)*studio*f.scene.y*power;
        irradiance+=red*(pointLight(p,n,vec3f(-3.96,1.62,-2.2),5.6)+pointLight(p,n,vec3f(0.,1.45,-1.66),3.1));
    }

    let reflect_dir=reflect(-view,n);
    let cornea=person && style==21u;
    var eye_spread=.0005;
    if person {eye_spread=max(length(fwidth(reflect_dir)),eye_spread);}
    let fresnel=mix(vec3f(.035),base,metal);
    let spec_power=mix(280.,6.,rough*rough);
    let need_glint=(ray.share<=0. && !(human && !cornea)) || cornea
        || (!person && (style==8u || (coach_finish && style<=143u) || (!CORE_ONLY && (style==126u || style==127u || style==128u || style==130u))));
    var glint=vec3f(0.);
    if need_glint {glint=gallery_light(reflect_dir,rough);}
    var environment=.21*light_field;
    if human && !cornea {
        // Cloth and skin are too rough to mirror a window bar.
        if ray.share>0. {environment=.45*received(ray.light,reflect_dir);}
    } else if !human && ray.share>0. {
        // The rays know what is over there. The bars are a guess.
        environment=.8*received(ray.light,reflect_dir);
    } else {
        environment=glint*(.56+b*.23)+.21*light_field;
    }
    if !person && metal>.21 && rough<.57 {environment+=vault(reflect_dir)*(.82+garden*1.5);}
    if !person && f.air.x>0. && outdoors>0. {
        // Wet terrace stone, puddles and outdoor fittings mirror the day sky.
        let sky_env=vault(normalize(vec3f(reflect_dir.x,max(.02,reflect_dir.y),reflect_dir.z)));
        environment=mix(environment,sky_env*(.85+.45*garden),f.air.x*outdoors*(1.-.45*rough));
    }
    // What is polished mirrors the room itself.
    var polish=0.;
    var mirror=vec3f(0.);
    let dream_mirror=f.scene.x==1. || f.scene.x==2.;
    let mirror_cut=select(.5,.41,dream_mirror);
    if !person && f.mood.z>0. && rough<mirror_cut && textureLoad(mirrors,vec2i(v.clip.xy),0).a>0. {
        polish=1.-smoothstep(.36,mirror_cut,rough);
        // The rays of nine neighbours cover the lean of one evenly.
        let z=1./v.clip.w;
        let share=smoothstep(.055,.15,v.params.x);
        let last=vec2i(textureDimensions(mirrors))-1;
        var seen=vec4f(0.);
        for(var i=0;i<9;i++) {
            let o=vec2i(i%3,i/3)-1;
            let one=textureLoad(mirrors,clamp(vec2i(v.clip.xy)+o,vec2i(0),last),0);
            let weight=select(share,1.,all(o==vec2i(0)))*step(abs(one.a-z),.01*z+.02);
            seen+=vec4f(one.rgb,1.)*weight;
        }
        if seen.a<=0. {polish=0.;}
        mirror=seen.rgb/max(seen.a,.001)*polish;
        environment*=1.-polish;
    }
    let true_mirror=!person && polish>.9 && metal>.92 && v.params.x<.10;
    var rgb=base*irradiance*select(1.-.65*metal,1.-metal,true_mirror);
    if designed {environment*=cavity; mirror*=cavity;}
    if designed && v.params.z<=0. && !true_mirror {
        // A broad window and a narrower warm return, fixed in the room so
        // glints travel over the piece as the player walks around it.
        let distance_fade=1.-smoothstep(3.4,12.,length(eye-p));
        let daylight=.045+.84*power+.43*f.air.x;
        let room=mix(vec3f(1.),f.sky_tint.rgb,.21+outdoors*.49);
        let wrap_light=room*(distance_fade*daylight*cavity*occlusion*guess*(1.-studio*f.scene.y));
        let vertical=select(reflect_dir.y,-reflect_dir.y,reflected);
        let across=reflect_dir.x*.90+reflect_dir.z*.436;
        let width=.034+.32*rough*rough;
        let skylight=exp(-abs(across+.47)/(width*1.38))*smoothstep(-.43,.26,vertical);
        let sidelight=exp(-abs(across-.65)/width)*(1.-smoothstep(.21,.67,abs(vertical-.06)));
        let window=vec3f(.45,.72,1.22)*skylight+vec3f(1.40,.72,.33)*sidelight;
        let edge=pow(1.-facing,2.);
        let glancing=mix(vec3f(.042+.058*rough),base,metal)+edge*.12;
        // Use one strip reflection. Surfaces already finished by the
        // material pass receive its sheen and a smaller diffuse return.
        let diffuse=base*(.048+.18*a+.10*b)*(1.-.6*metal);
        let strip=glancing*window*(.21+.81*(1.-rough))
            +edge*vec3f(.06,.10,.19)*(.28+.62*b);
        rgb+=wrap_light*select(diffuse+strip*(1.-polish),.68*diffuse,worked);
    }
    let coat=(1.-rough)*(1.-rough);
    let ultra=ultra_tier();
    let use_ggx=!person && rough<.78 && (f.scene.z!=1. || ultra);
    let dndx=dpdxCoarse(n); let dndy=dpdyCoarse(n);
    let aa_var=select(0.,min(.16,.16*(dot(dndx,dndx)+dot(dndy,dndy))),person || use_ggx);
    if f.handheld.w>.001 {
        if cornea {
            rgb+=handLight*tear_glint(reflect_dir,handDir,.098,eye_spread)*.67;
        }else if skin_tone {
            rgb+=handLight*skin_gloss(n,view,handDir,aa_var)*hand_clear;
        }else{
            rgb+=handLight*fresnel*(.3+coat)*pow(saturate(dot(reflect_dir,handDir)),spec_power*.3);
        }
        // Broad amber reflection of the gas jet on the near side of the glove
        // and receiver. The ordinary point-light glint is subpixel on these.
        if f.handheld.w>4. {
            let jet=(f.handheld.w-4.)*(1.-smoothstep(.042,.193,distance2));
            rgb+=jet*f.hand_color.rgb*f.hand_color.rgb*(.026+.11*metal)*(.09+.91*rim+.38*saturate(dot(n,handDir)));
        }
    }
    var spec=0.;
    var lamp_sheen=0.;
    if !use_ggx || (coach_finish && style<=142u) || (!CORE_ONLY && (style==126u || style==127u || style==128u || style==130u)) {
        let hvk=key+view;
        let hvl=to_lamp+view;
        spec=pow(saturate(dot(n,hvk*inverseSqrt(max(1e-8,dot(hvk,hvk))))),spec_power);
        lamp_sheen=pow(saturate(dot(n,hvl*inverseSqrt(max(1e-8,dot(hvl,hvl))))),spec_power*.56);
    }
    let car_coat=!CORE_ONLY && !person && is_car_paint(style,v.params);
    if car_coat {
        rgb=car_paint_radiance(v,n,base,view,irradiance,lamp.rgb,to_lamp,approach,key,pin,visibility,occlusion,day,environment,mirror,polish);
    } else if use_ggx {
        // Energy-conserving GGX + roughness-attenuated Schlick Fresnel + geometric
        // specular AA for marble, brass, lacquered wood and furnishings.
        let ndv=max(.001,facing);
        let f_env=fresnel+(max(vec3f(1.-rough),fresnel)-fresnel)*pow5(facing);
        let r_eff=clamp(rough,.10,1.);
        let key_ggx=ggx_spec(n,view,ndv,key,fresnel,r_eff,aa_var);
        let lamp_ggx=ggx_spec(n,view,ndv,to_lamp,fresnel,clamp(r_eff*1.12,.14,1.),aa_var);
        let mirror_spec=select(1.,.06,true_mirror);
        rgb+=day*occlusion*(f_env*(.07+coat*.82)*environment+key_ggx*visibility*(.55*environment+pin*.72)*mirror_spec);
        rgb+=day*lamp.rgb*lamp_ggx*(1.35*approach*mirror_spec);
        if ultra && rough<.48 && metal<.35 {
            // Ultra dual-lobe dielectric clearcoat for lacquered oak, honed
            // marble, grand pianos and fine furnishings (strictly AA-clamped).
            let r_coat=clamp(rough*.46,.07,.24);
            let coat_k=ggx_spec(n,view,ndv,key,vec3f(.04),r_coat,aa_var);
            let coat_l=ggx_spec(n,view,ndv,to_lamp,vec3f(.04),clamp(r_coat*1.12,.09,.28),aa_var);
            rgb+=day*occlusion*coat*.22*(coat_k*visibility*(.45*environment+pin*.65)+lamp.rgb*coat_l*approach);
        }
    } else {
        rgb+=day*(.78*spec*(1.-rough)*visibility+(.07+coat*.85+rim*.58))*environment*fresnel*occlusion;
        rgb+=day*lamp.rgb*lamp_sheen*fresnel*(.25+coat*1.08)*approach;
    }
    if polish>0. && !car_coat {
        rgb+=mirror*(fresnel+(max(vec3f(1.-rough),fresnel)-fresnel)*pow5(facing));
    }
    // People, vehicles, glass, water and the other individual finishes.
    if style>=7u && (style<30u || coach_finish || (!CORE_ONLY && !person && style>=115u)) {
        if coach_finish {
            if style<=142u {
                // The high windows and roofline of a station reflected in the clearcoat.
                // Use the world-space ray, so pools of light travel along a moving car.
                let r=reflect_dir;
                let high=exp(-abs(r.y-.38-.079*r.x)*19.);
                let cloud=exp(-abs(r.y-.17+.044*r.z)*8.);
                let q=dot(p.xz+9.*r.xz,vec2f(.386,.922));
                let pane=abs(fract(q*.37)-.5);
                let trim=1.-smoothstep(.091,.19,pane);
                let window=trim*trim*exp(-abs(r.y-.16-.033*r.x)*14.);
                let night=mix(vec3f(.02,.025,.048),vec3f(.129,.224,.36),smoothstep(-.1,.71,r.y));
                var coat_env=night+vec3f(.35,.61,.95)*(high+.17*cloud)+vec3f(1.,.52,.214)*window;
                if f.air.x>0. {
                    let sky_coat=vault(normalize(vec3f(r.x,max(.02,r.y),r.z)))*.72+vec3f(1.,.52,.214)*window*(1.-.85*f.air.x);
                    coat_env=mix(coat_env,sky_coat,f.air.x);
                }
                let silver=mix(coat_env,1.3*mirror,polish);
                let field=(.35+.65*day)*(silver+.37*glint+.48*lamp.rgb*lamp_sheen);
                let diffraction=spectral_order(.5+7.8*(r.y-.146-.033*r.x));
                let gleam=window*window*diffraction*(.27+.73*day);
                if style==140u {
                    let reflection=(.014+.25*rim+.043*coat)*(1.-.76*rough);
                    rgb=rgb*.71+field*reflection+base*(.054+.131*a+.021*n.y+field*.28)+gleam*.058;
                    // Fine double lining with a row of peened fasteners along
                    // the lower panels. Integrate it across oblique pixels.
                    let q=vec2f(v.local.z+.8, v.local.y-1.4);
                    let fq=fwidth(q);
                    if abs(q.x)<5.684 && abs(q.y)<.374 && abs(v.local.x)>1.442 {
                        let aa=clamp(.62*fq.y,.001,.10);
                        let stripe=inlay_line(abs(q.y)-.296,.009,aa)+inlay_line(abs(q.y)-.257,.003,aa);
                        let cell=abs(fract(q.x/1.442+.5)-.5)*1.442;
                        let seam=inlay_line(cell,.005,clamp(.55*fq.x,.001,.10));
                        let bolt=length(vec2f(fract(q.x*5.54+.5)-.5,5.54*(abs(q.y)-.331)));
                        let head=inlay_line(bolt,.051,5.54*aa)*(1.-smoothstep(.016,.063,aa));
                        let gilt=vec3f(.49,.26,.091)*(.46+.41*field);
                        rgb=mix(rgb,gilt,.39*stripe+.73*head)*(1.-.56*seam);
                    }
                }else if style==141u {
                    let roll=exp(-abs(r.y+.29+.11*r.z)*37.);
                    rgb=rgb*.39+base*(field*1.02+.066+.096*a+.185*roll)+sqrt(base)*(.133*high+.099*rim+.085*spec)+gleam*.19;
                }else {
                    rgb=rgb*.31+field*(.34+rim*.62)+vec3f(.072,.19,.262)*(.137+.35*rim)
                        +gleam*.39+(.047+.26*rim)*vault(r);
                }
                rgb+=boulevard_glint(v,n,base);
            }else if style==143u {
                let fletch=pow(.5+.5*cos(v.uv.x*81.6814),6.);
                let arc=spectral_order(.5+v.uv.y*.47-.32*facing+.036*fletch);
                rgb=(base*(.19+.72*facing*facing+fletch*.22)+arc*(.78+fletch*1.74)+.11*glint)*power;
            }else {
                // The writing lamp pools on the folded drapery and the compartment walls.
                let q=v.local;
                let height=q.y-2.471;
                let axis=abs(q.x)-1.04;
                let warm=exp2(-3.2*height*height-1.84*axis*axis);
                let weave=.86+.14*grain(floor(q.zy*741.));
                let pleat=.5+.5*abs(dot(n,normalize(vec3f(.83,.26,.49))));
                let reach=1.-smoothstep(5.82,6.42,q.z);
                rgb=.40*rgb+base*vec3f(1.,.612,.387)*weave*(.23+.86*abs(n.y)+1.67*warm)
                    *(.24+power*.76)*pleat*(.31+.69*reach);
            }
        }
        if !CORE_ONLY && !person {
            if style==126u || style==127u || style==130u {
                let coat_light=day*occlusion*(glint+lamp.rgb*lamp_sheen+2.2*spec*visibility);
                rgb=blown_glass(v.local,v.uv,base,facing,reflect_dir,style-100u,irradiance,coat_light);
            } else if style==128u {
                // Tight tool marks under a broader, warm reflected strip.
                let q=vec2f(v.local.x+.24*v.local.y,v.local.z-.41*v.local.y);
                let brush=fibres(q*45.);
                let marks=vec2f(v.uv.y*376.99+brush*1.8,250.*length(q)+brush*1.1);
                let grooves=cos(marks)*(1.-smoothstep(vec2f(1.),vec2f(3.14),fwidth(marks)));
                let band=exp(-abs(reflect_dir.y+.24+.22*reflect_dir.x)*31.);
                let gleam=exp(-abs(reflect_dir.z-.39-.21*reflect_dir.x)*48.);
                let copper=base*(.64+.1*grooves.x+.07*grooves.y+.31*brush);
                rgb=rgb*.57+(.09+.94*day)*occlusion*(copper*(glint*1.33+2.25*band+1.35*gleam)
                    +sqrt(base)*(.81*spec*visibility+.81*lamp.rgb*lamp_sheen+.19*rim));
            } else if style==129u {
                let lateral=normalize(vec3f(view.z,.0001,-view.x));
                rgb=.013*rgb+light_fibre(v.local,v.uv,base,dot(lateral,normalize(v.n)),f.eye_time.w);
            }
        }
        if person {
            if cornea {
                // Tears mirror the room's lamps as one small window, with a weaker
                // return from the far side. Lean both toward the observer, since a
                // lamp behind the head would leave the eye without any life. They
                // follow the lamp and not the iris, which turns underneath them.
                let up=vec3f(0.,1.,0.);
                let source=normalize(view+to_lamp*vec3f(.50,.20,.50)+up*.11);
                let returned_light=normalize(view-to_lamp*.36-up*.10);
                let spread=eye_spread;
                let window=tear_glint(reflect_dir,source,.085,spread);
                let low=tear_glint(reflect_dir,returned_light,.06,spread);
                let tint=normalize(lamp.rgb+vec3f(.30))*1.73;
                let wet=pow(1.-facing,4.);
                // Corneal refraction focuses room light onto the opposite side
                // of the concave iris stroma, plus a thin wet tear meniscus.
                let iris_world=eye_info.right*eye_info.iris_uv.x+eye_info.below*eye_info.iris_uv.y;
                let concave=normalize(eye_info.axis*.60-iris_world*1.40);
                let iris_caustic=pow(saturate(dot(concave,to_lamp)),2.2)*lamp.rgb*lamp_power
                    +pow(saturate(dot(concave,key)),2.2)*pin*visibility;
                let tear_line=tint*(select(.22,.28,ultra)*eye_info.meniscus*saturate(dot(eye_info.axis,view)));
                rgb+=day*base*(.03+iris_caustic*eye_info.iris_mask*.18)
                    +power*(tint*1.25*window+vec3f(.46,.62,.94)*.20*low+light_field*wet*.10+tear_line);
            }else if skin_tone {
                // Peach fuzz catches the light that grazes a cheek.
                rgb+=behind*rim*nook*vec3f(.115,.078,.054);
                // At a grazing angle even the darkest skin mirrors the room.
                if ray.share>0. {
                    rgb+=received(ray.light,reflect_dir)*nook*(occlusion*unshaded(reflect_dir)*(.034+.33*rim));
                }
                // The lit room behind the viewer, from the side of the face fill.
                let across=normalize(view+vec3f(-.62,.62,.32));
                // Hold violet lamps to half their tint. On dark skin it looks like ash.
                let lit=mix(lamp.rgb,dot(lamp.rgb,vec3f(.3,.59,.11))*vec3f(1.16,.97,.80),.5);
                rgb+=day*occlusion*(lit*skin_gloss(n,view,to_lamp,aa_var)*lamp_clear
                    +pin*1.4*visibility*skin_gloss(n,view,key,aa_var)*key_clear
                    +(.55*lit+vec3f(.135,.112,.10))*skin_gloss(n,view,across,aa_var)*unshaded(across));
            } else if style==23u {
                // Satin: directional Charlie sheen plus pearlescent grazing fold depth.
                let fold=(cloth_sheen(n,view,key,.34)*visibility+cloth_sheen(n,view,to_lamp,.42)*lamp.rgb*lamp_power*approach)*select(1.,1.15,ultra);
                rgb+=behind*rim*.22*sqrt(base)+day*(.16*spec*sqrt(base)+fold*(base*.65+vec3f(.35))*occlusion);
                // Its floats lie flat enough to mirror the brighter side of the
                // room, which is what draws the folds.
                if ray.share>0. {rgb+=received(ray.light,reflect_dir)*(.02+.05*max(base.r,base.b)+.25*rim)*occlusion;}
            } else if has_hair {
                let deep=mix(.32,1.,strand.open*sqrt(strand.open));
                let hb=vec3f(0.,.35,0.)-view;
                let back_dir=hb*inverseSqrt(max(1e-8,dot(hb,hb)));
                var hair_direct=hair_light(view,key,n,base)*pin*visibility*2.6
                    +hair_light(view,to_lamp,n,base)*lamp.rgb*(1.9*lamp_power*lamp_strength);
                if guess>0. {hair_direct+=hair_light(view,fill,n,base)*cool*(.8*guess);}
                rgb=(base*.85+mix(.050,.012,strand.gloss))*(stage*day+found)*deep+day*occlusion*hair_direct
                    +behind*hair_light(view,back_dir,-n,base)*(1.-facing)*(1.-facing)*5.;
                if f.handheld.w>.001 {rgb+=hair_light(view,handDir,n,base)*handLight*3.;}
            } else if style==25u || style>=28u {
                // Tailored wool and evening velvet: directional microfiber sheen on lapels and shoulders.
                let nap=(cloth_sheen(n,view,key,.54)*visibility+cloth_sheen(n,view,to_lamp,.58)*lamp.rgb*lamp_power*approach)*select(1.,1.15,ultra);
                rgb+=behind*rim*.10+day*(.022*sqrt(base)+nap*(base*.85+vec3f(.16))*occlusion);
            }
        } else {
            if style==8u {
                let wave=sin(35.*p.x+sin(14.*p.z+f.eye_time.w*3.)+f.eye_time.w*sqrt(f.weather.z+.01)*5.+v.uv.y*22.);
                rgb+=day*glint*(.09+.16*rim+.10*wave*wave)+day*vec3f(.022,.11,.19)*(.5+.5*wave);
            }
            if !CORE_ONLY && style==9u {
                if v.params.z<.05 {
                    // Summoned dragon wing membrane: obeys room light with organic
                    // leather texture, dark vascular ridges, and warm translucent
                    // subsurface transmission where lamps shine behind thin webbing.
                    let u=abs(2.*v.uv.x-1.);
                    let thin=smoothstep(.15,.92,v.uv.y)*(1.-u*u*.65);
                    let stria=sin(58.*v.local.y+2.6*sin(v.local.x*6.)+24.*v.local.z);
                    let micro=fibres(v.local.xy*34.+v.local.z*19.);
                    let vein=pow(saturate(.5+.5*cos(68.*u+sin(16.*v.uv.y)*1.8)),6.);
                    let backlit=saturate(dot(-n,to_lamp))*lamp.rgb*lamp_power+saturate(dot(-n,key))*pin*visibility*day;
                    let sss=vec3f(.38,.055,.022)*thin*(1.-.55*vein)*(backlit*1.45+irradiance*.28);
                    let ridge_ao=1.-.42*vein-.20*pow(saturate(u),8.);
                    let leather_spec=day*occlusion*(.03+.18*rim)*(.55+.45*micro)*environment*(.35+.25*stria);
                    rgb=rgb*ridge_ao*(.82+.28*micro)+sss+leather_spec;
                } else {
                    // Bridal pearls and cut stones retain their baseline look unchanged.
                    let u=abs(2.*v.uv.x-1.);
                    let thin=smoothstep(.865,1.,v.uv.y);
                    let stria=sin(63.*v.local.y+3.*sin(v.local.x*6.)+27.*v.local.z);
                    let phase=v.local.x*4.5+v.local.y*3.1+facing*4.7+stria*.38;
                    let opal=.5+.5*cos(phase+vec3f(0.,2.1,4.2));
                    let scatter=opal*opal*(.36+.31*stria)*(.91+.57*rim);
                    let scar=pow(saturate(u),10.);
                    let vein=pow(saturate(.5+.5*cos(74.*u+sin(18.*v.uv.y)*2.)),5.);
                    let film=vec3f(.172,.017,.025)*(.31+.08*stria)*(1.-u*u);
                    rgb+=film*(.38+vein*.51+rim)+scatter*(thin*thin+.12*vein+.39*scar);
                }
            }
            if !CORE_ONLY && style==11u {
                // Dragon keratin scales, armour plates and horn ridges: dark matte-satin
                // organic texture with crevice occlusion and directional room-lamp sheen
                // — zero oil-slick rainbow or unlit uniform rim.
                let sc_p=v.local.xz*28.+v.local.y*vec2f(19.,-23.);
                let scale_cell=fibres(sc_p);
                let ridge=fibres(sc_p*2.6+scale_cell*1.4);
                let crevice=smoothstep(.18,.62,scale_cell*.65+ridge*.35);
                let ridge_spec=pow(saturate(ridge),3.)*(.12+.88*rim);
                let lit_rim=(lamp.rgb*lamp_power*approach+pin*visibility*day+environment*.45)*ridge_spec*.22;
                rgb=rgb*(.58+.52*crevice)+lit_rim*(base*.6+vec3f(.16,.15,.18));
            }
            if style==12u {
                if v.params.z>.2 {
                    // Strata gallery lamps and glass tabletops: real Fresnel catch of
                    // the gallery lights, no view-locked sine stripe.
                    rgb+=day*occlusion*(environment*(.12+.36*rim)+lamp.rgb*lamp_sheen*.25);
                } else {
                    let stripe=pow(abs(sin(7.*n.x+3.*n.z+view.x)),28.);
                    rgb+=day*(vec3f(.19,.21,.34)*rim+vec3f(1.,.88,.64)*stripe*(.24+.52*rim));
                }
            }
            if style==7u {
                // In the dream the threads of a veil split the light like a grating.
                let threads=cos(p.y*26.+n.x*5.+vec3f(0.,2.1,4.2));
                rgb+=day*(.8+1.94*rim)*(vec3f(.92,.91,.89)+threads*(.21*f.mood.x));
            }
        }
    }
    if f.fabric.w>0. && abs(p.x)<10.4 && abs(p.z-.5)<8.75 {
        // Warm chandelier spill falls naturally onto both mirrored floors (no rainbow ribbon).
        let high=min(p.y,f.fabric.w-p.y);
        let across=p.x+.62*p.z-.12*high;
        let shaft=exp(-across*across*.095);
        let grazing=(1.-smoothstep(.07,.45,high))*(1.-smoothstep(2.,7.,abs(p.x)));
        rgb+=power*vec3f(.18,.13,.085)*shaft*grazing*(.24+.24*base);
        if reflected {
            rgb+=base*vec3(.34,.14,.10)*power*(.52-.48*n.y);
            rgb+=vec3(.06,.024,.014)*power*max(0.,-n.y);
        }
    }
    if f.fabric.w>0. && p.y>7.5 && p.z < -8. && abs(p.x)<3.8 {
        let bar=1.-smoothstep(.27,1.75,abs(p.x));
        rgb+=power*(base*vec3(.6,.16,.13)+vec3(.31,.055,.035)*bar*max(.0,-n.y));
    }
    if !person {
        if cast_body {rgb+=casting.shine*day*occlusion;}
        if style==4u || style==119u {rgb=rgb*power;}
        var emit_gain=select(1.,power,style==4u || style==119u);
        if f.air.x>0. {
            if garden>.35 {
                // Outdoor terrace lanterns and pergola bulbs turn off in broad daylight.
                emit_gain*=mix(1.,1.-.98*smoothstep(.20,.80,f.air.x),garden);
            } else if style==4u || style==119u {
                emit_gain*=hall_lamp_keep;
            }
        }
        rgb+=base*v.params.z*emit_gain;
        if !CORE_ONLY && v.satin==HELD {
            // Nearby polished fittings can be almost black if they sample the
            // same low-frequency irradiance as a wall. Add two soft reflected
            // strips, along the skylight and the warm side of the camera.
            let right=normalize(vec3f(f.vp[0].x,f.vp[1].x,f.vp[2].x));
            let up=normalize(vec3f(f.vp[0].y,f.vp[1].y,f.vp[2].y));
            let over=dot(up,n);
            let side=dot(right,n);
            let horizon=dot(up,reflect_dir);
            let reflected=dot(right,reflect_dir);
            let bevel=pow(saturate(1.-facing),2.);
            let fine=smoothstep(.16,.74,metal);
            let blue=vec3f(.47,.69,1.);
            let gold=vec3f(1.,.59,.32);
            let stripe=exp2(-abs(horizon-.36+.18*reflected)*mix(23.,5.,rough));
            let warm=exp2(-abs(reflected+.67-.1*horizon)*mix(18.,4.,rough));
            let fillSky=blue*(.015+.043*saturate(over+.27)+.032*bevel);
            let edge=gold*(.016*saturate(-side)+.089*warm)+blue*(.13*stripe);
            let optic=mix(vec3f(1.),normalize(max(base,vec3f(.001)))*1.73,.64);
            let grain=.93+.07*fibres(v.local.xz*vec2f(920.,86.)+v.local.y*1017.);
            let polished=mix(.063,1.,fine)*(1.-rough*.61);
            rgb+=day*grain*(base*(.087+.16*saturate(over-.43*side))+
                (edge+fillSky)*optic*polished);
        }
    }
    if MADE_LIGHTS && (person || !(style==100u && v.params.z>0.)) {
        if !car_coat && !true_mirror {rgb+=practical_light(p,n,nd,view,base,rough,metal,skin_tone,nook,aa_var)*hall_lamp_keep;}
        var lit=vec3f(0.);
        var fill=vec3f(0.);
        for(var i=0u;i<SPOTS;i++) {
            // A tool never lights itself, though it can enter another beam.
            if f.spots[i].origin.w<=0. || (!person && !CORE_ONLY && i==0u && v.satin==HELD) {continue;}
            lit+=lens_light(i,p,n,nd,view,base,rough,metal,cornea,eye_spread,skin_tone,nook,aa_var);
            fill+=return_light(i,p,n);
        }
        // Keep the eye catchlights, folds and skin values readable at
        // arm's length while letting polished surfaces catch the beam.
        let peak=max(lit.r,max(lit.g,lit.b));
        rgb+=lit/(1.+peak*select(.19,1.31,human))+base*nook*fill*(1.-.85*metal);
    }
    if !person && f.contact.z>0. && (style<=5u || style==107u || style==108u) &&
       abs(p.y)<.048 && n.y>.85 {
        let shadow_size=textureDimensions(silhouettes);
        if shadow_size.x!=shadow_size.y {rgb*=ground_contact(p);}
    }
    let fog=1.-exp(-(.013+.009*station+.008*studio)*max(length(p-eye)-3.2,0.)*f.air.y);
    rgb+=weather_lightning_ground(p,n,base,view,rough,max(outdoors,weather_exposed(p)));
    // Indoors the air pass already adds the lamplight between here and there.
    if f.air.x>0. {
        // Keep outdoor sky haze strictly outdoors so enclosed rooms stay deep and crisp.
        let sky_fog=air_light(normalize(p-eye))*f.sky_tint.rgb;
        let room_fog=vec3f(.050,.048,.056)*day;
        let col_fog=mix(room_fog,sky_fog,outdoors);
        let weight=fog*mix(.12,mix(.55,1.,outdoors),outdoors);
        return mix(rgb,col_fog,weight);
    }
    return mix(rgb,vec3f(.065,.052,.124)*day*f.sky_tint.rgb+f.air.x*vec3f(.35,.47,.62),
        fog*mix(mix(.30,1.,outdoors),1.,guess));
}
