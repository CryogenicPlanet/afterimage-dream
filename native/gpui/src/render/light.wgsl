@group(0) @binding(14) var bounce: texture_3d<f32>;
@group(0) @binding(15) var direct: texture_3d<f32>;

@group(0) @binding(16) var sky_map:texture_2d<f32>;
fn dome(d:vec3f)->vec3f {
    let azimuth=atan2(d.x,-d.z)*.159154943+.5;
    let uv=vec2f(azimuth,clamp((d.y+.32)/1.32,.002,.998));
    let sky=textureSampleLevel(sky_map,tiles,uv,0.).rgb;
    let tint=select(vec3f(1.),vec3f(.62,.93,1.52),f.scene.x==1.);
    return sky*tint;
}

// A metre-space volume, built when the set changes. Trilinear filtering is
// important for moving silhouettes. Clamp explicitly to avoid wrapping an
// offstage light back into the room.
fn volume_uv(p:vec3f)->vec3f{
    let size=vec3f(textureDimensions(bounce));
    return clamp((p+vec3f(25.6,1.,17.92))/.32, vec3f(.51), size-.51)/size;
}
fn energy(lookup:vec3f)->vec4f {
    let c=textureSampleLevel(bounce,tiles,lookup,0.);
    return vec4f(c.rgb/max(vec3f(.065),1.-c.rgb),c.a);
}

fn pointLight(p:vec3f,n:vec3f,source:vec3f,strength:f32)->f32{
    let d=source-p;
    return strength*(.17+.83*saturate(dot(n,normalize(d))))/(.53+dot(d,d));
}

fn illuminate(v:Varying,n_in:vec3f,base:vec3f)->vec3f{
    let style=u32(round(v.params.w));
    let human=style>=20u && style<30u;
    let skin_tone=style==20u;
    let rough=clamp(v.params.x,.08,1.);
    let metal=saturate(v.params.y);
    let p=v.p; let eye=f.eye_time.xyz;
    let view=normalize(eye-p);
    var n=n_in;
    if dot(n,view)<0. && (style==7u || style==9u || style==11u || style==12u || style==22u || style==23u || style>=100u) {n=-n;}
    let facing=saturate(abs(dot(n,view)));
    let rim=pow(1.-facing,3.);
    let power=f.weather.x;
    let day=.045+.955*power;
    let garden=select(0.,1.-smoothstep(-8.4,-7.5,p.z),f.scene.x==0.);
    let studio=step(1.5,f.scene.x);
    let station=select(0.,1.,f.scene.x==1.);
    let lookup=volume_uv(p+.136*n);
    let lamp=energy(lookup);
    let direction=textureSampleLevel(direct,tiles,lookup,0.).xyz*2.-1.;
    let to_lamp=normalize(direction+vec3f(0.,.012,0.));
    let wrap=select(.10,.31,skin_tone);
    let cosine=saturate((dot(n,to_lamp)+wrap)/(1.+wrap));
    let approach=mix(.53,cosine,saturate(length(direction)*1.47));
    let occlusion=1.-lamp.w*.56;
    let light_field=lamp.rgb*(.113+.83*approach);
    let key=normalize(vec3f(-.41,1.,.28));
    let fill=normalize(vec3f(.49,.43,-.81));
    let a=saturate((dot(n,key)+wrap)/(1.+wrap));
    let b=saturate(dot(n,fill));
    let ambient=mix(vec3f(.051,.049,.113),vec3f(.131,.159,.335),garden)*(.81+.36*n.y);
    let cool=vec3f(.198,.327,.68)*(1.+.34*station);
    let pin=mix(vec3f(.34,.237,.174),vec3f(.42,.48,.71),garden);
    let spectral=.52+.48*cos(p.z*.61+p.x*.37+vec3f(.2,2.6,4.7));
    let veil=vec3f(.071,.042,.108)*spectral*(.5+.5*n.y);
    let spot=f.focus.z*(1.-smoothstep(.95,3.,distance(p.xz,f.focus.xy)));
    let shade=select(1.,incident(p,normalize(v.n)),p.y<4. && dot(abs(p.xz),vec2f(.035,.001))<1.);
    let visibility=mix(vec3f(.16,.21,.36),vec3f(1.),shade);
    // Clear edge light on people in front of a cool window. A diffuse wrap
    // and a little back-scattered red soften skin in deep shadow.
    var stage=(ambient+veil+cool*.46*b+pin*a*visibility)*occlusion;
    stage+=power*light_field*mix(visibility,vec3f(1.),.55);
    stage+=vec3f(1.,.73,.52)*spot*(.12+.68*a)*visibility;
    if human {
        let camera=normalize(view+vec3f(-.4,.45,.32));
        let fill_face=.026+.086*saturate(dot(n,camera));
        stage+=fill_face*vec3f(.92,.88,1.)*.70+vec3f(.15,.044,.047)*(1.-shade)*b;
        let side=select(vec3f(.21,.49,1.),vec3f(1.,.174,.32),dot(n,vec3f(1.,0.,.5))>0.);
        stage+=side*(.24+rim*1.18)*b;
        if skin_tone {
            stage+=vec3f(.12,.043,.024)*(1.-a)+vec3f(.081,.069,.063);
        }
    }
    var irradiance=stage*day;
    let fire=pointLight(p,n,f.fire.xyz+vec3f(0,.46,0),f.fire.w*(3.42+.39*sin(15.*f.eye_time.w)));
    irradiance+=vec3f(1.,.23,.029)*fire+vec3f(1.34,1.51,1.9)*f.weather.w;
    let red=vec3f(1.,.038,.008)*studio*f.scene.y*power;
    irradiance+=red*(pointLight(p,n,vec3f(-3.96,1.62,-2.2),5.6)+pointLight(p,n,vec3f(0.,1.45,-1.66),3.1));

    let reflect_dir=reflect(-view,n);
    let fresnel=mix(vec3f(.035),base,metal);
    let spec_power=mix(280.,6.,rough*rough);
    let spec=pow(saturate(dot(n,normalize(key+view))),spec_power);
    let glint=gallery_light(reflect_dir,rough);
    var environment=glint*(.56+b*.23)+.21*light_field;
    if metal>.21 && rough<.57 {environment+=dome(reflect_dir)*(.82+garden*1.5);}
    var rgb=base*irradiance*(1.-.65*metal);
    let coat=(1.-rough)*(1.-rough);
    let lamp_sheen=pow(saturate(dot(n,normalize(to_lamp+view))),spec_power*.56);
    rgb+=day*(.78*spec*(1.-rough)*visibility+(.07+coat*.85+rim*.58))*environment*fresnel*occlusion;
    rgb+=day*lamp.rgb*lamp_sheen*fresnel*(.25+coat*1.08)*approach;
    if style==21u {
        // The translucent cornea faces outward even when the captured
        // iris mesh uses a separate inward-facing disc.
        let cornea=faceForward(normalize(v.n),-view,normalize(v.n));
        let catchlight=pow(saturate(dot(cornea,normalize(view+vec3f(-.139,.16,.02)))),189.);
        let glimmer=pow(saturate(dot(cornea,normalize(view+vec3f(.156,.11,.04)))),641.);
        rgb=rgb*1.75+day*base*.38+vec3f(1.,.94,.82)*(catchlight*1.68+.86*glimmer)*power;
    }else if skin_tone {
        rgb+=day*(vec3f(.106,.054,.024)*rim+vec3f(.062,.047,.031)*spec);
    } else if style==23u {
        // Two lobes for satin, with a cool narrow highlight at grazing angles.
        let silk=dot(n,normalize(key+view));
        rgb+=day*(.39*rim+.25*spec+.073*pow(saturate(silk),6.))*sqrt(base);
    } else if style==22u {
        // Comb the reflection into a narrow band transverse to the lock.
        let tangent=normalize(vec3f(.0001,1.,.0001) - n*n.y);
        let lobe=dot(tangent,normalize(view+fill));
        let anisotropy=pow(saturate(1.-lobe*lobe),24.)*b;
        rgb+=day*(vec3f(.049,.089,.158)*rim+.015*sqrt(base)+vec3f(.17,.14,.154)*anisotropy);
    } else if style==25u || style==29u {
        rgb+=day*(vec3f(.081,.142,.217)*rim+.036*sqrt(base));
    }
    if style==8u || (style>=115u && style<=117u) {
        let wave=sin(35.*p.x+sin(14.*p.z+f.eye_time.w*3.)+f.eye_time.w*sqrt(f.weather.z+.01)*5.+v.uv.y*22.);
        rgb+=day*glint*(.09+.16*rim+.10*wave*wave)+day*vec3f(.022,.11,.19)*(.5+.5*wave);
    }
    if style==9u {
        // A vein running down each finger blooms only along the thin
        // trailing film. Dispersion depends on the incident direction.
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
    if style==11u {
        let a=v.local.y*6.+dot(n,vec3f(-.4,.9,.4))*3.6+v.local.z*3.;
        let oil=.5+.5*cos(a+vec3f(.0,2.1,4.2));
        let polish=saturate(.62+.38*sin(110.*v.local.y+36.*v.local.z));
        rgb+=day*(.003+rim*(.062+.26*polish*polish))*oil*oil*oil;
    }
    if style==12u {
        let stripe=pow(abs(sin(7.*n.x+3.*n.z+view.x)),28.);
        rgb+=day*(vec3f(.19,.21,.34)*rim+vec3f(1.,.88,.64)*stripe*(.24+.52*rim));
    }
    if style==7u {
        let threads=cos(p.y*26.+n.x*5.+vec3f(0.,2.1,4.2));
        rgb+=day*(.8+1.94*rim)*(threads*.21+vec3f(.88,.81,.89));
    }
    if style==4u || style==119u {rgb=rgb*power;}
    rgb+=base*v.params.z*select(1.,power,style==4u || style==119u);
    let fog=1.-exp(-(.013+.009*station+.008*studio)*max(length(p-eye)-3.2,0.));
    return mix(rgb,vec3f(.065,.052,.124)*day,fog);
}
