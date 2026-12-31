// Petals, leaves and wax lit from both sides. The scenery library supplies
// the tissue, this adds the room's baked lamps and the night sky behind it.
struct Living { pigment:vec3f, normal:vec3f, rough:f32, through:vec3f }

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
fn living_surface(id:u32,v:Varying,normal:vec3f,base:vec3f,outside:bool)->Living {
    let view=normalize(f.eye_time.xyz-v.p);
    // Mesh fronts are the outside of a petal and the upper face of a leaf.
    let front=dot(normal,view)>=0.;
    let n=select(-normal,normal,front);
    let petal=id==14u;
    var tissue:Tissue;
    if petal {tissue=petal_tissue(v.uv,base,front);} else {tissue=leaf_tissue(v.uv,base,!front);}
    let dx=dpdx(v.p); let dy=dpdy(v.p);
    let pixel=max(length(dx),length(dy));
    // Veins stand about a fifth of a millimetre proud.
    let close=1.-smoothstep(.0006,.0022,pixel);
    let height=select(.00022,.00012,petal)*tissue.height*close;
    let bump=relief_normal(n,dx,dy,vec2f(dpdx(height),dpdy(height)));
    // The body colours light twice on the way through.
    let peak=max(tissue.pigment.r,max(tissue.pigment.g,tissue.pigment.b));
    let hue=tissue.pigment/max(peak,.001);
    let stain=select(vec3f(1.45,1.28,.30)*hue*sqrt(peak)*.62,hue*hue*sqrt(peak)*.80,petal);
    let through=stain*tissue.clear*light_behind(v.p,bump,outside);
    // Papillae on a petal scatter a soft bloom toward grazing views.
    let graze=pow(1.-saturate(dot(bump,view)),3.);
    let nap=select(0.,.20*graze*tissue.clear,petal);
    let place=volume_uv(v.p+.14*n);
    let around=energy(place).rgb*f.weather.x+select(vec3f(.03),vec3f(.09,.11,.17),outside);
    return Living(tissue.pigment,bump,tissue.rough,through+sqrt(tissue.pigment)*around*nap);
}
