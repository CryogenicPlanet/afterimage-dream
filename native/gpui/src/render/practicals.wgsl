// The room switch controls the hotel's fittings. Designed filaments have
// their own colour and power, including in a blackout or a reflection.
fn practical_light(p:vec3f, n:vec3f, view:vec3f, base:vec3f, rough:f32, metal:f32)->vec3f {
    var sum=vec3f(0.);
    let reflected=reflect(-view,n);
    let f0=mix(vec3f(.04),base,metal);
    let diffuse=base*(1.-.72*metal);
    for(var i=0u;i<4u;i++) {
        let lamp=f.practicals[i];
        let reach=lamp.center.w;
        if reach==0. {break;}
        let delta=lamp.center.xyz-p;
        let d2=dot(delta,delta);
        if d2>=reach*reach {continue;}
        let wi=delta*inverseSqrt(max(1e-6,d2));
        let core=lamp.power.w;
        let cutoff=1.-d2/(reach*reach);
        let energy=lamp.power.rgb*cutoff*cutoff/(.039+d2+core*core*2.);
        let NoL=saturate(dot(n,wi));
        sum+=energy*diffuse*.038;
        if NoL==0. {continue;}
        // Broaden the reflected source as its solid angle grows.
        let spread=rough*rough+core*core/(.05+d2);
        let shine=pow(saturate(dot(reflected,wi)),3./(.015+spread));
        let highlight=f0*(.27+1.63*(1.-rough))*shine;
        var visible=1.;
        if i<2u {visible=bulb_visibility(i,lamp,-delta,n);}
        sum+=energy*visible*(.92*diffuse*NoL+highlight);
    }
    return sum;
}

// Select the matching face in the 12 × 192 px strip. The 10% overscan
// leaves space around every edge for the whole filter footprint.
fn bulb_visibility(index:u32, lamp:Practical, ray:vec3f, n:vec3f)->f32 {
    let d=ray+n*(.004+.007*length(ray));
    let a=abs(d);
    var q=d.yzx;
    var face=0u;
    if a.y>=a.x && a.y>=a.z {
        q=d.zxy;
        face=2u;
    } else if a.z>=a.x {
        q=d.xyz;
        face=4u;
    }
    let near=.76*lamp.power.w;
    let far=lamp.center.w;
    let z=abs(q.z);
    if z<=near+.006 {return 1.;}
    let slot=index*6u+face+select(0u,1u,q.z<0.);
    let dim=vec2f(textureDimensions(silhouettes));
    let scale=dim.x/3072.;
    let px=vec2f(192.*f32(slot)+96.,2400.)+q.xy*vec2f(86.4,-86.4)/z;
    let depth=(1.-near/(z-.005))*far/(far-near);
    let texel=1./dim;
    let radius=max(.44,(.44+min(1.93,7.5*lamp.power.w))*scale);
    // Correct each depth comparison on the receiver plane, especially
    // near a cube seam where the floor can be very oblique.
    let normal=select(select(n.yzx,n.zxy,face==2u),n.xyz,face==4u);
    let slope=normal.xy*vec2f(1.,-1.)*(near*far/(far-near)) /
        (86.4*scale*max(.07,-dot(normal,q)));
    // A slightly rotated cross plus the centre. Each comparison filters
    // four depths in hardware; no dynamically indexed per-pixel arrays.
    let uv=px/vec2f(3072.,2560.);
    let x=vec2f(.94,.34)*radius;
    let y=vec2f(-x.y,x.x);
    let bias=clamp(vec2f(dot(x,slope),dot(y,slope)),vec2f(-.035),vec2f(.035));
    let clear=textureSampleCompareLevel(silhouettes,compare,uv,depth)
        +textureSampleCompareLevel(silhouettes,compare,uv+x*texel,depth+bias.x)
        +textureSampleCompareLevel(silhouettes,compare,uv-x*texel,depth-bias.x)
        +textureSampleCompareLevel(silhouettes,compare,uv+y*texel,depth+bias.y)
        +textureSampleCompareLevel(silhouettes,compare,uv-y*texel,depth-bias.y);
    return clear*.2;
}

// First depth above the walking surface, rendered from the actual feet.
// Short contacts stay dense. An elevated cage loses its footprint.
fn ground_contact(p:vec3f)->f32 {
    let delta=p.xz-f.contact.xy;
    let margin=f.contact.zw-abs(delta);
    let edge=min(margin.x,margin.y);
    // Fade at the camera window and keep all taps inside the contact tile.
    if edge<=.15 {return 1.;}
    let px=vec2f(2688.,2432.)+delta*vec2f(64.,32.);
    let scale=1./vec2f(3072.,2560.);
    // The low atlas has eight rows per metre. Leave half a texel
    // for the bilinear filter above even the furthest contact tap.
    let first=.9+.5/f32(textureDimensions(silhouettes).y);
    let uv=max(px*scale,vec2f(0.,first+.078*32.*scale.y));
    let d=scale*vec2f(64.,32.);
    let near=.15+2.5*(.054+p.y);
    let far=.15+2.5*(.12+p.y);
    let x=d*vec2f(.02,.023);
    let z=d*vec2f(-.023,.02);
    let a=d*vec2f(.078,0.);
    let b=d*vec2f(0.,.078);
    let clear=textureSampleCompareLevel(silhouettes,compare,uv+x,near)
        +textureSampleCompareLevel(silhouettes,compare,uv-x,near)
        +textureSampleCompareLevel(silhouettes,compare,uv+z,near)
        +textureSampleCompareLevel(silhouettes,compare,uv-z,near)
        +textureSampleCompareLevel(silhouettes,compare,uv+a,far)
        +textureSampleCompareLevel(silhouettes,compare,uv-a,far)
        +textureSampleCompareLevel(silhouettes,compare,uv+b,far)
        +textureSampleCompareLevel(silhouettes,compare,uv-b,far);
    return mix(1.,.08+.92*clear*.125,smoothstep(.15,.40,edge));
}
