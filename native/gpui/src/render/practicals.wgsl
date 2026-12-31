// The room switch controls the hotel's fittings. Designed filaments have
// their own colour and power, including in a blackout or a reflection.
fn practical_light(p:vec3f, n:vec3f, nd:vec3f, view:vec3f, base:vec3f, rough:f32, metal:f32, skin_tone:bool, nook:vec3f, aa_var:f32)->vec3f {
    var sum=vec3f(0.);
    let f0=mix(vec3f(.04),base,metal);
    let diffuse=base*(1.-.72*metal);
    let ndv=max(.001,abs(dot(n,view)));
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
        let ndl_raw=dot(nd,wi);
        let NoL=saturate(ndl_raw);
        sum+=energy*diffuse*nook*.038;
        if NoL==0. && !skin_tone {continue;}
        // Broaden the reflected source roughness as its solid angle grows.
        let r_eff=clamp(sqrt(rough*rough+core*core/(.05+d2)),.12,1.);
        var highlight=.52*ggx_spec(n,view,ndv,wi,f0,r_eff,aa_var);
        var visible=1.;
        if i<2u {visible=bulb_visibility(i,lamp,-delta,n);}
        var diff_w=vec3f(NoL);
        if skin_tone {
            highlight=vec3f(skin_gloss(n,view,wi,aa_var));
            visible*=unshaded(wi);
            diff_w=skin_diffuse(ndl_raw);
        }
        sum+=energy*visible*(.92*diffuse*diff_w+highlight);
    }
    return sum;
}

// Left edge and face size in the strip. Every lit spot takes a square.
fn lamp_faces(index:u32)->vec2f {
    var spots=0u;
    for(var i=0u;i<SPOTS;i++) {spots+=u32(f.spots[i].origin.w>0.);}
    if spots>1u {return vec2f(768.*f32(index),128.);}
    return vec2f(1152.*f32(index),select(192.,144.,index==1u && spots==1u));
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
    let slot=face+select(0u,1u,q.z<0.);
    let faces=lamp_faces(index);
    let size=faces.y;
    let focal=.45*size;
    let dim=vec2f(textureDimensions(silhouettes));
    let scale=dim.x/3072.;
    let px=vec2f(faces.x+size*(f32(slot)+.5),2304.+.5*size)+q.xy*vec2f(focal,-focal)/z;
    let depth=(1.-near/(z-.005))*far/(far-near);
    let texel=1./dim;
    let radius=max(.44,(.44+min(1.93,7.5*lamp.power.w))*scale);
    // Correct each depth comparison on the receiver plane, especially
    // near a cube seam where the floor can be very oblique.
    let normal=select(select(n.yzx,n.zxy,face==2u),n.xyz,face==4u);
    let slope=normal.xy*vec2f(1.,-1.)*(near*far/(far-near)) /
        (focal*scale*max(.07,-dot(normal,q)));
    // A slightly rotated cross plus the centre. Each comparison filters
    // four depths in hardware; no dynamically indexed per-pixel arrays.
    let uv=px/vec2f(3072.,2560.);
    if f.scene.z==1. && !ultra_tier() {
        return textureSampleCompareLevel(silhouettes,compare,uv,depth);
    }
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

// Each spot has a small shadow camera in the squares before the contact map.
fn spot_clear(i:u32,p:vec3f,offset:vec2f,size:vec2f)->f32 {
    let h=f.spots[i].vp*vec4f(p,1.);
    var q=h.xyz/max(.01,h.w);
    // A probe past the end of the throw asks whether the whole throw is clear.
    q.z=min(q.z,1.);
    let uv=spot_uv(i,f.spots[0].origin.w>0.,q.xy,size);
    if f.scene.z==1. && !ultra_tier() {
        return textureSampleCompareLevel(silhouettes,compare,uv,q.z);
    }
    let tap=offset.xy/size;
    let rot=vec2f(-offset.y,offset.x)/size;
    return .25*(textureSampleCompareLevel(silhouettes,compare,uv+tap,q.z)
       +textureSampleCompareLevel(silhouettes,compare,uv-tap,q.z)
       +textureSampleCompareLevel(silhouettes,compare,uv+rot,q.z)
       +textureSampleCompareLevel(silhouettes,compare,uv-rot,q.z));
}
// A tool projects from its physical tip, a standing light from its glass.
fn lens_light(i:u32,p:vec3f,n:vec3f,nd:vec3f,eye:vec3f,base:vec3f,rough:f32,metal:f32,cornea:bool,spread:f32,skin_tone:bool,nook:vec3f,aa_var:f32)->vec3f {
    let delta=p-f.spots[i].origin.xyz;
    let axis=f.spots[i].axis.xyz;
    let z=dot(delta,axis);
    let radius=spot_lens(i)+z*f.spots[i].axis.w;
    let across=delta-z*axis;
    if z<.028 || z>=f.spots[i].origin.w || dot(across,across)>3.1*radius*radius {return vec3f(0.);}
    let dir=normalize(-delta);
    let ndl_raw=dot(nd,dir);
    var facing=saturate(ndl_raw);
    let d=length(across)/radius;
    // Broad reflector spill, a soft inner hot spot and a faint caustic
    // around the polished lip. Keep even the narrow edge in the overscan.
    let light_core=(1.-smoothstep(.68,1.,d))*(.38+.58*exp(-6.*d*d)+.095*exp(-410.*(d-.72)*(d-.72)));
    let lamp=light_core+.115*(1.-smoothstep(.67,1.75,d));
    let size=vec2f(textureDimensions(silhouettes));
    var visible=1.;
    if size.x!=size.y {
        // A wide beam over a long throw has coarser texels to clear.
        let bias=min(select(.05,.014,i==0u),1.6*radius*24./size.x);
        let bias_pos=p+dir*(.0015+.0004*z)+n*(bias*(1.-facing));
        visible=spot_clear(i,bias_pos,vec2f(.69,.34),size);
        if i>0u {visible=.5*(visible+spot_clear(i,bias_pos,vec2f(.41,1.12),size));}
    }
    // A stage lamp has to read as a pool in a room full of chandeliers.
    let fade=select(2.,1.,i==0u)*(1.-smoothstep(.72,1.,z/f.spots[i].origin.w));
    let ndv=max(.001,abs(dot(n,eye)));
    var sheen=.48*ggx_spec(n,eye,ndv,dir,mix(vec3f(.04),base,metal),max(rough,.12),aa_var);
    if cornea {sheen=vec3f(.56*tear_glint(reflect(-eye,n),dir,.088,spread));}
    var diff_w=vec3f(facing);
    if skin_tone {
        // The beam's shadow tile is too coarse for a nose or a brow.
        let clear=unshaded(dir);
        sheen=vec3f(skin_gloss(n,eye,dir,aa_var)*clear);
        diff_w=skin_diffuse(ndl_raw)*clear;
    }
    return visible*lamp*fade*f.spots[i].colour.rgb*(base*((.16*nook+.91*diff_w)*(1.-.60*metal))+sheen)*(4.9/(5.6+z*z*.116));
}
// The largest patch of return light lies just in front of the
// illuminated surface. Keep this soft fill close to that patch.
fn return_light(i:u32,p:vec3f,n:vec3f)->vec3f {
    let distance=f.spots[i].colour.w;
    let origin=f.spots[i].origin.xyz;
    let axis=f.spots[i].axis.xyz;
    let gap=origin+axis*max(0.,distance-.21)-p;
    let r2=dot(gap,gap);
    if distance<=0. || r2>=1.65 {return vec3f(0.);}
    let wrap=.36+.64*saturate(dot(n,gap)*inverseSqrt(.0001+r2));
    var gain=.123*(1.-smoothstep(.24,1.65,r2))/(1.+3.4*r2+.048*distance*distance);
    if i>0u {
        // Nothing comes back from an aim that is blocked early or runs on
        // through empty air. The tool in hand has already traced its line.
        let size=vec2f(textureDimensions(silhouettes));
        let before=spot_clear(i,origin+axis*max(.1,distance-.6),vec2f(.69,.34),size);
        let beyond=spot_clear(i,origin+axis*(distance+.35),vec2f(.69,.34),size);
        // The pool fades out at the end of the throw, and its bounce with it.
        gain*=before*(1.-beyond)*(1.-smoothstep(.72,1.,distance/f.spots[i].origin.w));
    }
    return f.spots[i].colour.rgb*gain*wrap;
}

// Dust hangs in the room, not in the beam. Every mote belongs to a lattice
// fixed in space, repeated across a box about each length of the beam, so a
// lamp that swings sweeps its light over dust that stays where it was.
const MOTES=1400u;
struct Mote { @builtin(position) clip:vec4f,@location(0) uv:vec2f,@location(1) color:vec3f,
    @location(2) @interpolate(flat) shade:vec3f }
fn mote_hash(id:u32)->vec3f {
    var x=vec3u(id,id^0x5bd1e995u,id+0x9e3779b9u)*vec3u(1664525u,22695477u,1103515245u);
    x^=x>>vec3u(15u);
    x*=vec3u(2246822519u,3266489917u,668265263u);
    x^=x>>vec3u(13u);
    return vec3f(x>>vec3u(8u))/16777216.;
}
@vertex fn mote(@builtin(vertex_index) corner:u32,@builtin(instance_index) id:u32)->Mote {
    let hidden=Mote(vec4f(0.,0.,-1.,1.),vec2f(0.),vec3f(0.),vec3f(0.));
    let i=1u+id/MOTES;
    let index=id%MOTES;
    let origin=f.spots[i].origin.xyz;
    let axis=f.spots[i].axis.xyz;
    let slope=f.spots[i].axis.w;
    let lens=spot_lens(i);
    let throw_m=f.spots[i].origin.w;
    // Lengths grow with the radius, so that a box always fits its beam. The
    // wide end holds more dust, though never in proportion to its volume.
    let first=lens+.15*slope;
    let last=lens+slope*min(throw_m,18.);
    let count=min(64.,ceil(log(last/first)/log(1.+slope)));
    // A narrow beam runs out of lengths, so stretch them to span its throw.
    let growth=max(1.+slope,pow(last/first,1./count));
    let j=floor(count*pow((f32(index)+.5)/f32(MOTES),.62));
    let near=(first*pow(growth,j)-lens)/slope;
    let radius=first*pow(growth,j+1.);
    let len=(radius-first*pow(growth,j))/slope;
    let box=2.*sqrt(radius*radius+.25*len*len);
    let seed=mote_hash(index);
    let other=mote_hash(index+7919u);
    let time=f.eye_time.w;
    let wander=.035*sin(time*(.21+.34*other)+6.283*other.yzx)+vec3f(.013,-.006,.009)*time;
    let center=origin+axis*(near+.5*len);
    let p=center+(fract((seed*box+wander-center)/box+.5)-.5)*box;
    let delta=p-origin;
    let along=dot(delta,axis);
    let across=delta-along*axis;
    let r=lens+slope*along;
    let u=(along-near)/len;
    // Fade where one lattice hands over to the next.
    let section=beam_section(dot(across,across)/max(1e-6,r*r))*smoothstep(0.,.12,u)*(1.-smoothstep(.88,1.,u));
    if section<=.002 || along>=throw_m || dot(f.clip,vec4f(p,1.))<.003 {return hidden;}
    let clip=steady(f.vp*vec4f(p,1.));
    let px=(.0038+.0060*other.x*other.x)*f.screen.z*f.screen.y*.5/max(clip.w,.04);
    // Below a pixel and a half a mote dims by its width. Its full loss of
    // area would empty any beam across a room.
    let span=clamp(px,1.5,7.);
    let turn=.5+.5*cos(time*(.5+1.1*other.y)+40.*other.z);
    let glint=.35+2.4*turn*turn*turn;
    let light=9.*section*beam_air(along,r,throw_m)*glint*min(1.,px/1.5)*smoothstep(.22,.9,clip.w);
    // Hold the brightest below the point where the film would flare them.
    let energy=light/(1.+.28*light);
    let h=f.spots[i].vp*vec4f(p,1.);
    // A lit mote is well inside the square, so its clamp can stay nominal.
    let uv=spot_uv(i,f.spots[0].origin.w>0.,h.xy/h.w,vec2f(3072.,2560.));
    let corners=array<vec2f,6>(vec2f(-1.,-1.),vec2f(1.,-1.),vec2f(-1.,1.),vec2f(-1.,1.),vec2f(1.,-1.),vec2f(1.,1.));
    let at=corners[corner];
    return Mote(clip+vec4f(at*span*clip.w/f.screen.xy,0.,0.),at,
        f.spots[i].colour.rgb*energy,vec3f(uv,h.z/h.w-.00002));
}
@fragment fn motePixel(v:Mote)->@location(0) vec4f {
    let clear=textureSampleCompareLevel(silhouettes,compare,v.shade.xy,v.shade.z);
    return vec4f(v.color*(clear*exp(-3.6*dot(v.uv,v.uv))),1.);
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
