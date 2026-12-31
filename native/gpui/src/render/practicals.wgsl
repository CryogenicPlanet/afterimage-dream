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

// ---------------------------------------------------------------------------
// Light fittings: cut crystal, antique brass, flame bulbs with visible
// filaments, lit milk-glass sconces, clear string bulbs on sagging dark
// cables, and woven fabric lamp shades. Only the fittings' own look changes.
// ---------------------------------------------------------------------------

fn fitting_unit(v:vec3f)->vec3f {
    return v*inverseSqrt(max(1e-12,dot(v,v)));
}

fn fitting_power(p:vec3f)->f32 {
    if f.air.x<=0. {return f.weather.x;}
    let day=f.air.x;
    if f.scene.x==0. {
        // Terrace railing lanterns and pergola string bulbs turn off by noon;
        // sunlit ballroom fittings dim far below daylight while enclosed rooms stay lit.
        if p.z<-8.2 {return f.weather.x*(1.-smoothstep(.20,.80,day));}
        if p.z<8.9 && abs(p.x)<10.8 {return f.weather.x*(1.-.97*smoothstep(.42,.95,day));}
        return f.weather.x;
    }
    if f.scene.x==1. {return f.weather.x*(1.-.88*smoothstep(.30,.90,day));}
    return f.weather.x;
}

// Nearest chandelier flame-bulb ring vectors in chandelier-local space.
// Outer ring: 12 bulbs at r=0.68, y=0.94; inner ring: 6 bulbs at r=0.204, y=1.11.
fn fitting_chandelier_bulbs(local:vec3f,n:vec3f,view:vec3f,f0:vec3f,rough:f32,aa_var:f32)->vec3f {
    let ndv=max(.001,abs(dot(n,view)));
    let ang=atan2(local.x,local.z);
    let step_a=6.2831853/12.;
    let idx=round(ang/step_a);
    let warm=vec3f(1.,.64,.24);
    var sum=vec3f(0.);
    for(var k=-1;k<=1;k++) {
        let a=(idx+f32(k))*step_a;
        let bulb_p=vec3f(sin(a)*.68,.94,cos(a)*.68);
        let d=bulb_p-local;
        let d2=dot(d,d);
        let wi=d*inverseSqrt(max(1e-6,d2));
        let atten=1./(.08+d2*2.4);
        sum+=warm*ggx_spec(n,view,ndv,wi,f0,rough,aa_var)*atten;
    }
    let inner_a=round(ang/(6.2831853/6.))*(6.2831853/6.);
    let inner_d=vec3f(sin(inner_a)*.204,1.11,cos(inner_a)*.204)-local;
    let id2=dot(inner_d,inner_d);
    let iwi=inner_d*inverseSqrt(max(1e-6,id2));
    sum+=warm*ggx_spec(n,view,ndv,iwi,f0,rough,aa_var)*(.85/(.09+id2*2.8));
    return sum;
}

// High-contrast interior reflection environment for fittings: dark ceilings and
// room hollows between crisp warm practical sources and cool clerestory panes.
fn fitting_env(r:vec3f,rough:f32,power:f32)->vec3f {
    let dark_room=mix(vec3f(.005,.004,.005),vec3f(.014,.016,.024),smoothstep(-.1,.75,r.y));
    let k=1./(.028+rough*rough*2.4);
    // Warm overhead and wall-sconce pools separated by true dark gaps.
    let lamp_band=exp(-abs(r.y-.16+.12*r.x)*k*.48)*pow(max(0.,.5+.5*cos(r.x*7.5+r.z*5.2)),5.);
    let upper_glint=exp(-abs(r.y-.56-.14*r.z)*k*.72)*pow(max(0.,.5+.5*cos(r.x*9.2-r.z*6.4)),7.);
    let lower_warm=exp(-abs(r.y+.38)*k*.48)*pow(max(0.,.5+.5*cos(r.x*5.8+r.z*4.7)),4.)*.24;
    // Cool dusk clerestory skylight from the garden end (-Z) and side windows.
    let clerestory=smoothstep(.05,.45,r.y)*(1.-smoothstep(.58,.86,r.y))*smoothstep(.28,.72,-r.z);
    var sky_glow=vec3f(.14,.28,.56)*clerestory*(.45+.55*f.air.x);
    if f.air.x>0. {
        sky_glow+=vec3f(.28,.48,.88)*clerestory*f.air.x*1.35+vec3f(.08,.14,.26)*smoothstep(-.05,.80,r.y)*f.air.x;
    }
    let warm_light=vec3f(1.,.64,.24)*power*(1.75*lamp_band+2.35*upper_glint+lower_warm);
    return dark_room+warm_light+sky_glow;
}

// Cut lead crystal (style 122): mostly dark or clear with small, very bright
// moving facets, subtle prismatic fire at edges, and bead chains that sparkle
// one by one without flickering.
fn fitting_crystal(v:Varying,n_in:vec3f,base:vec3f,dp:vec3f,dq:vec3f)->vec4f {
    let view=fitting_unit(f.eye_time.xyz-v.p);
    let power=fitting_power(v.p);
    let time=f.eye_time.w;
    let px=max(length(dp),length(dq));

    // Geometric flat facet normal gives crisp planar cuts on drops, beads, and rods.
    let raw_flat=cross(dp,dq);
    let flat_ok=dot(raw_flat,raw_flat)>1e-20;
    var nf=select(n_in,fitting_unit(raw_flat),flat_ok);
    if dot(nf,n_in)<0. {nf=-nf;}
    let front=dot(nf,view)>=0.;
    let side=select(-1.,1.,front);
    let n_flat=nf*side;
    let n_smooth=fitting_unit(n_in*side);

    let is_sconce=v.p.y<3.6 && abs(n_in.y)<.42;
    let is_drop=!is_sconce && (abs(dpdx(v.uv.x))+abs(dpdy(v.uv.x))<1e-4);
    let is_bead=!is_sconce && !is_drop && (v.tint.b>v.tint.r);

    // Wall sconce vertical fluted crystal rods: clear centre with crisp dark
    // refractive edges and warm refracted streaks from the milk glass behind.
    if is_sconce {
        let facing=saturate(dot(n_flat,view));
        let facing_s=saturate(dot(n_smooth,view));
        let rim=pow(max(1.-facing_s,0.),2.4);
        let dark_band=(1.-smoothstep(.26,.68,facing_s))*smoothstep(.02,.22,facing_s);
        let edge_crease=saturate(length(n_smooth-n_flat)*3.2);
        let refl=reflect(-view,n_flat);
        let env=fitting_env(refl,.07,power);
        // The milk glass sits directly behind the rod in local -Z / radial-in.
        let across=fitting_unit(vec3f(-view.z,0.,view.x));
        let side_hit=abs(dot(n_flat,across));
        let sh=(side_hit-.46)*8.5;
        let flute_line=exp(-(sh*sh))*power;
        let h_rod=saturate(v.uv.y);
        let core_fall=exp(-4.2*(h_rod-.5)*(h_rod-.5));
        let fire=spectral_order(.42+dot(refl,vec3f(2.4,1.3,1.9))+side_hit*1.8)*edge_crease;
        let fresnel=.065+.935*pow5(facing);
        let dark_glass=vec3f(.016,.014,.014);
        let refracted=vec3f(1.,.64,.26)*(.14+.95*flute_line*core_fall)*power;
        let spec=env*fresnel*1.15+fire*(.38*power*core_fall+.08);
        var rgb=dark_glass+refracted*(1.-.78*dark_band)+spec;
        let pk=max(rgb.r,max(rgb.g,rgb.b));
        rgb=rgb/(1.+.18*pk);
        let alpha=clamp(.16+.56*dark_band+.26*rim+.42*saturate(pk*.65),.16,.92);
        return vec4f(rgb,alpha);
    }

    // Smooth, slow air-current sway so crystal sparkle moves coherently
    // between frames (--at 2 vs --at 2.4) without random flicker.
    var n_facet=n_flat;
    var bead_spark=vec3f(0.);
    var bevel=saturate(length(n_smooth-n_flat)*3.4);
    if is_drop {
        let phase=v.uv.x*9.7+v.local.x*4.3+v.local.z*5.1;
        let omega=.95+.38*fract(abs(v.uv.x*13.7));
        let sway=.11*sin(time*omega+phase);
        let nod=.075*cos(time*(omega*.78)+phase*1.3);
        let tx=fitting_unit(cross(vec3f(0.,1.,0.),n_flat+vec3f(.001,0.,0.)));
        let ty=cross(n_flat,tx);
        n_facet=fitting_unit(n_flat+tx*sway+ty*nod);
        // Thin specular edge along the profile facet transitions (no rainbow bands).
        let prof_dist=abs(fract(v.uv.y*5.+.5)-.5);
        let fw_y=max(fwidth(v.uv.y)*5.,.02);
        bevel=max(bevel*.85,(1.-smoothstep(.015,.065+fw_y,prof_dist))*.75);
    } else if is_bead {
        // Reconstruct each bead's centre continuously (no 3D grid seam) so
        // individual beads in a chain have distinct cut angles and phases.
        let bead_c=v.local-n_in*.012;
        let s1=dot(bead_c,vec3f(67.3,103.7,79.1));
        let s2=dot(bead_c,vec3f(-83.9,59.3,113.1));
        let tilt_a=.46*sin(s1)+.18*sin(time*1.35+s1);
        let tilt_b=.46*cos(s2)+.16*cos(time*1.12+s2);
        let tx=fitting_unit(cross(vec3f(0.,1.,0.),n_flat+vec3f(.001,0.,0.)));
        let ty=cross(n_flat,tx);
        n_facet=fitting_unit(n_flat+tx*tilt_a+ty*tilt_b);
        // Beads sparkle one by one: ~1 in 5 beads along each chain hits a
        // crisp diamond pinpoint flash that glides smoothly to its neighbour.
        let bead_dir=fitting_unit(vec3f(sin(s1+time*1.15),.32+.48*cos(s2+time*.86),cos(s1+time*1.15)));
        let b_refl=reflect(-view,n_facet);
        let b_hit=pow(saturate(dot(b_refl,bead_dir)),16.);
        let b_gate=pow(max(0.,.5+.5*cos(s1*1.9+dot(view,vec3f(5.2,2.4,4.9))+time*1.35)),5.);
        let b_fire=spectral_order(.5+dot(b_refl,vec3f(3.2,-1.9,2.7))+s1*.3);
        bead_spark=(vec3f(6.8,5.8,4.6)+b_fire*1.35)*b_hit*b_gate*power;
    } else {
        // Central crystal column and bobeche rings: synthetic diamond-cut facets
        // antialiased by pixel footprint so they catch crisp small reflections.
        let az=atan2(v.local.x,v.local.z);
        let cell_u=az*(14./6.2831853);
        let cell_v=v.local.y*22.;
        let fw=max(fwidth(cell_u),fwidth(cell_v));
        let fade=1.-smoothstep(.25,.75,fw);
        let fu=fract(cell_u+step(.5,fract(cell_v))*.5)-.5;
        let fv=fract(cell_v)-.5;
        let cut_tilt=vec2f(sign(fu),sign(fv))*.32*fade;
        let tx=fitting_unit(cross(vec3f(0.,1.,0.),n_smooth+vec3f(.001,0.,0.)));
        let ty=cross(n_smooth,tx);
        let sway=.065*sin(time*.95+floor(cell_u)*1.7+floor(cell_v)*2.3);
        n_facet=fitting_unit(n_smooth+tx*(cut_tilt.x+sway)+ty*cut_tilt.y);
        bevel=max(bevel*.6,(1.-smoothstep(.02,.09+fw,min(abs(fu),abs(fv))))*fade*.7);
    }

    let facing=saturate(dot(n_facet,view));
    let facing_s=saturate(dot(n_smooth,view));
    let dndx=dpdxCoarse(n_facet);
    let dndy=dpdyCoarse(n_facet);
    let aa_var=min(.10,.14*(dot(dndx,dndx)+dot(dndy,dndy)));

    // Exterior Fresnel reflection (lead crystal n=1.68 -> F0=0.065).
    let fresnel=.065+.935*pow5(facing);
    let refl=reflect(-view,n_facet);
    let ext_bulbs=fitting_chandelier_bulbs(v.local,n_facet,view,vec3f(fresnel),.048,aa_var)*power;
    let ext_env=fitting_env(refl,.05+sqrt(aa_var),power)*fresnel;

    // Internal refraction + back-facet total internal reflection (TIR) +
    // chromatic dispersion (fire) strictly gated by bright facet alignment.
    let inside=refract(-view,n_facet,1./1.68);
    let cross_axis=fitting_unit(cross(n_facet,vec3f(0.,1.,0.)+vec3f(.01,0.,.01)));
    let back_ang=select(v.uv.x*5.7+v.local.y*11.,dot(v.local,vec3f(17.,23.,19.)),!is_drop);
    let n_back=fitting_unit(-n_facet+cross_axis*(.48*sin(back_ang))+vec3f(0.,.24+.18*cos(back_ang*.7),0.));
    let tir=reflect(inside,n_back);
    let disp_axis=fitting_unit(cross(n_facet,cross(view,n_facet)+vec3f(0.,.001,0.)));

    // Evaluate nearest chandelier bulbs for crisp white-gold internal flashes
    // with delicate spectral fire only along the bright dispersion shoulders.
    let ang=atan2(v.local.x,v.local.z);
    let step_a=6.2831853/12.;
    let b_idx=round(ang/step_a);
    let a0=b_idx*step_a;
    let a1=(b_idx+1.)*step_a;
    let a2=(b_idx-1.)*step_a;
    let l0=fitting_unit(vec3f(sin(a0)*.68,.94,cos(a0)*.68)-v.local);
    let l1=fitting_unit(vec3f(sin(a1)*.68,.94,cos(a1)*.68)-v.local);
    let l2=fitting_unit(vec3f(sin(a2)*.68,.94,cos(a2)*.68)-v.local);
    let l_sky=fitting_unit(vec3f(0.,.28,-1.));

    let tight=mix(76.,22.,saturate(aa_var*8.+px*80.));
    let tir_r=fitting_unit(tir+disp_axis*.030);
    let tir_g=tir;
    let tir_b=fitting_unit(tir-disp_axis*.030);
    let hit0=vec3f(pow(saturate(dot(tir_r,l0)),tight),pow(saturate(dot(tir_g,l0)),tight),pow(saturate(dot(tir_b,l0)),tight));
    let hit1=vec3f(pow(saturate(dot(tir_r,l1)),tight),pow(saturate(dot(tir_g,l1)),tight),pow(saturate(dot(tir_b,l1)),tight));
    let hit2=vec3f(pow(saturate(dot(tir_r,l2)),tight),pow(saturate(dot(tir_g,l2)),tight),pow(saturate(dot(tir_b,l2)),tight));
    let hit_sky=vec3f(pow(saturate(dot(tir_r,l_sky)),tight*.55),pow(saturate(dot(tir_g,l_sky)),tight*.55),pow(saturate(dot(tir_b,l_sky)),tight*.55));

    let tir_sum=hit0+hit1*.85+hit2*.85;
    let tir_peak=max(tir_sum.r,max(tir_sum.g,tir_sum.b));
    let tir_flash=tir_sum*vec3f(1.32,1.12,.86)*power*4.8+hit_sky*vec3f(.55,.80,1.25)*(.45+.55*f.air.x);

    // Subtle prismatic fire ONLY at edges where a bright highlight or TIR hits
    // (zero constant rainbow striping on dark facets).
    let ext_pk=max(ext_bulbs.r,max(ext_bulbs.g,ext_bulbs.b));
    let bright_gate=smoothstep(.06,.55,tir_peak+ext_pk*1.4);
    let fire_phase=dot(tir,vec3f(4.3,-2.7,3.9))+v.uv.x*2.4;
    let edge_fire=spectral_order(fire_phase)*bevel*bright_gate*1.35*power;
    let bevel_spec=vec3f(1.,.86,.64)*bevel*smoothstep(.02,.35,ext_pk+tir_peak*.6)*.95*power;

    // Dark refractive rim band gives clear crystal crisp weight and outlines
    // without any milky white haze.
    let dark_band=(1.-smoothstep(.28,.68,facing_s))*smoothstep(.02,.22,facing_s);
    let dark_body=vec3f(.007,.009,.013);
    let glint=ext_bulbs*1.85+tir_flash+bead_spark+ext_env*.62+edge_fire+bevel_spec;

    var rgb=dark_body+glint;
    // Soft knee keeps tiny facets intensely sparkling without clipping broad areas.
    let pk=max(rgb.r,max(rgb.g,rgb.b));
    rgb=rgb/(1.+.11*pk);

    let spark_a=saturate(pk*.78);
    let clear_a=select(.15,.13,is_drop);
    let alpha=clamp(clear_a+.56*dark_band+.16*bevel+.82*spark_a,.13,.97);
    return vec4f(rgb,alpha*select(.52,1.,front));
}

// Antique burnished brass/bronze on fittings (style 106 warm metals): deep dark
// bronze between highlights, concave tarnish, rubbed convex rims, and crisp
// metallic specular ribbons from nearby bulbs and room lights.
fn fitting_brass(v:Varying,n_in:vec3f,base:vec3f,dp:vec3f,dq:vec3f)->vec3f {
    let view=fitting_unit(f.eye_time.xyz-v.p);
    var n=n_in;
    if dot(n,view)<0. {n=-n;}
    let power=fitting_power(v.p);
    let px=max(length(dp),length(dq));
    let near=1.-smoothstep(.0012,.007,px);

    // Signed surface curvature separates rubbed bright edges from dark hollows.
    let curv=max(dot(dpdx(n),dp)/max(1e-9,dot(dp,dp)),dot(dpdy(n),dq)/max(1e-9,dot(dq,dq)));
    let convex=smoothstep(4.,26.,curv);
    let hollow=smoothstep(-2.,-18.,curv);

    // Subtle hand-rubbed patina and fine lathe/brush marks (AA-faded).
    let q=v.local;
    let patina=fleck(q*28.).w;
    let lathe=sin(length(q.xz)*180.)*(1.-smoothstep(.002,.012,px));
    let brush=(fibres(vec2f(atan2(q.x,q.z+1e-5)*18.,q.y*160.))-.5)*near+.18*lathe;
    let tarnish=saturate(.52*hollow+.38*smoothstep(.02,.36,patina)*(1.-.65*convex)+.22*(1.-saturate(n.y+.5)));

    let metal_col=mix(base*vec3f(1.06,.90,.58),base*vec3f(.20,.13,.07),tarnish);
    let rough=clamp(v.params.x*(.74+.40*patina)+.24*tarnish-.07*convex+.05*brush,.10,.68);
    let metal=saturate(v.params.y+.14*(1.-tarnish)-.32*tarnish);

    // Micro-slope from subtle brush grain when close.
    if near>.01 {
        let h_b=.00018*brush*near;
        n=relief_normal(n,dp,dq,vec2f(dpdx(h_b),dpdy(h_b)));
    }

    let facing=saturate(dot(n,view));
    let ndv=max(.001,facing);
    let dndx=dpdxCoarse(n);
    let dndy=dpdyCoarse(n);
    let aa_var=min(.14,.16*(dot(dndx,dndx)+dot(dndy,dndy)));

    let f0=mix(vec3f(.04),metal_col,metal);
    let f_env=f0+(max(vec3f(1.-rough),f0)-f0)*pow5(facing);
    let refl=reflect(-view,n);

    // Sample the room's actual baked light field for directional highlights.
    let probe=volume_uv(v.p+.14*n);
    let lamp=energy(probe);
    let beam=textureSampleLevel(direct,tiles,probe,0.);
    let dir_raw=beam.xyz*2.-1.;
    let to_lamp=fitting_unit(dir_raw+vec3f(0.,.012,0.));
    let key=fitting_unit(vec3f(-.41,1.,.28));

    // Real brass has almost zero diffuse: shadowed undersides stay genuinely dark.
    let occ=1.-.46*lamp.w-.36*hollow;
    let diff_w=.038+.14*(1.-metal);
    let diffuse=metal_col*diff_w*(vec3f(.012,.010,.012)+lamp.rgb*power*(.12+.62*saturate(dot(n,to_lamp))))*occ;

    // Sharp reflections of the dark room, warm lamps, and cool clerestory.
    let env=fitting_env(refl,rough,power);
    let coat=(1.-rough)*(1.-rough);
    var spec=f_env*(.10+.90*coat)*env*occ;
    spec+=lamp.rgb*power*ggx_spec(n,view,ndv,to_lamp,f0,rough,aa_var)*.75;
    spec+=vec3f(.42,.30,.22)*(.15+.85*power)*ggx_spec(n,view,ndv,key,f0,rough,aa_var)*occ;

    // On chandeliers, add crisp specular ribbons from the chandelier's own bulbs.
    if v.p.y>3.7 {
        let own=fitting_chandelier_bulbs(v.local,n,view,f0,clamp(rough*.85,.10,.55),aa_var)*power;
        spec+=own*1.15*(1.-.45*hollow);
    }
    return diffuse+spec;
}

// Chandelier flame bulb (OPAL at y>3.7): clear flame-shaped glass envelope
// with a dark brass collar, a visible glowing tungsten hairpin filament inside,
// tight amber scatter, and crisp Fresnel glass rim—never a flat white shape.
fn fitting_flame_bulb(v:Varying,n_in:vec3f,base:vec3f)->vec3f {
    let view=fitting_unit(f.eye_time.xyz-v.p);
    var n=n_in;
    if dot(n,view)<0. {n=-n;}
    let power=fitting_power(v.p);
    let facing=saturate(dot(n,view));
    let t=saturate(v.uv.y);

    // Dark brass collar & pinched glass neck at the very base of the bulb.
    let collar=1.-smoothstep(.08,.18,t);

    // Horizontal radial coordinate across the bulb silhouette (-1..+1).
    let rad_xz=vec3f(n.x,0.,n.z);
    let rad=select(vec3f(1.,0.,0.),fitting_unit(rad_xz),dot(rad_xz,rad_xz)>1e-6);
    let vh=vec3f(-view.z,0.,view.x);
    let u_axis=select(vec3f(1.,0.,0.),fitting_unit(vh),dot(vh,vh)>1e-5);
    let across=dot(rad,u_axis);
    let view_az=atan2(view.x,view.z);
    let spread=.14+.09*abs(sin(view_az+v.local.x*9.+v.local.z*7.));

    // Curved incandescent hairpin tungsten filament loop inside the envelope.
    let y_base=.19;
    let y_top=.66;
    let leg_x=mix(spread*.52,spread,smoothstep(y_base,y_top-.08,t));
    let d_legs=abs(abs(across)-leg_x)+max(0.,y_base-t)*2.4+max(0.,t-(y_top-.05))*2.4;
    let arch_q=vec2f(across/max(spread,.05),(t-(y_top-.06))/.11);
    let d_arch=abs(length(arch_q)-1.)*spread+max(0.,(y_top-.08)-t)*2.2;
    let d_fil=min(d_legs,d_arch);

    // Anti-alias wire thickness by screen footprint so it stays razor-crisp at 1m
    // and integrates smoothly into a tiny hot flame core at 8m without flickering.
    let fw=max(fwidth(across),fwidth(t)*.8);
    let wire_r=.021;
    let soft=max(.010,fw*.75);
    let energy_keep=wire_r/max(wire_r,soft);
    let filament=(1.-smoothstep(wire_r*.4,wire_r+soft,d_fil))*energy_keep;
    let filament_halo=exp(-d_fil*d_fil/(max(.008,.012+fw*fw*.45)));
    let td=(t-.45)*3.0;
    let bulb_scatter=exp(-(td*td)-across*across*3.4);

    // Clear glass envelope: dark warm-smoky glass around the filament, crisp
    // bright Fresnel rim, tip caustic, and exterior glass specular glint.
    let refl=reflect(-view,n);
    let glass_rim=pow(max(1.-facing,0.),3.6);
    let spec=pow(saturate(dot(n,fitting_unit(view+vec3f(-.35,.85,.40)))),110.)*1.1;
    let tip_caustic=smoothstep(.78,.97,t)*(.32+.68*glass_rim)*.36;
    let dark_glass=vec3f(.028,.013,.006)+fitting_env(refl,.05,power)*(.05+.42*glass_rim);

    let hot_core=vec3f(7.6,4.3,1.75)*filament;
    let warm_aura=vec3f(1.45,.52,.11)*filament_halo*.78+vec3f(.42,.14,.025)*bulb_scatter;
    let rim_glow=vec3f(1.05,.46,.12)*(glass_rim*(.26+.52*bulb_scatter)+tip_caustic);
    var lit_glass=dark_glass+power*(hot_core+warm_aura+rim_glow)+vec3f(.95,.85,.70)*spec*(.25+.75*power);
    if f.air.x>0. {
        lit_glass+=vec3f(.26,.36,.52)*(.06+.42*glass_rim)*f.air.x*(1.-power);
    }

    let brass_base=vec3f(.055,.032,.012)+vec3f(.45,.25,.08)*pow(saturate(dot(n,fitting_unit(view+vec3f(0.,.6,.2)))),18.)*power;
    return mix(lit_glass,brass_base,collar);
}

// Lit milk glass body (shared between sconces with separate brass caps and
// cylinder sconces with integrated caps).
fn fitting_milk_glass_body(v:Varying,n:vec3f,view:vec3f,base:vec3f,h:f32,u_around:f32,fw_u:f32,px:f32)->vec3f {
    let power=fitting_power(v.p);
    let facing=saturate(dot(n,view));
    // Internal bulb hot spot: brightest in the middle, warm falloff to edges
    // and top/bottom caps, darkening cleanly into the brass socket lips.
    let v_dist=h-.5;
    let v_fall=exp(-5.4*v_dist*v_dist);
    let cap_shadow=smoothstep(0.,.14,h)*smoothstep(1.,.86,h);
    let edge_fall=pow(max(facing,1e-4),.92);
    let hot=v_fall*edge_fall*cap_shadow;

    // Pressed milk-glass mould seams (two opposite vertical seams) and organic
    // blown-opal clouding, antialiased by footprint.
    let seam_u=min(abs(fract(u_around*2.+.5)-.5),abs(fract(u_around*2.)-.5));
    let seam=(1.-smoothstep(.008,.024+fw_u,seam_u))*(1.-smoothstep(.006,.025,px));
    let opal_cloud=(fibres(vec2f(u_around*10.,h*6.5)+v.p.xz*1.7)-.5)*(1.-smoothstep(.004,.02,px));

    // Optical thickness shifts colour from creamy ivory core to warm honey-amber
    // at the rim and near the caps; nothing clips to flat white over a large area.
    let thickness=saturate(1.-hot)+.22*seam-.10*opal_cloud;
    let warm_body=mix(vec3f(1.92,1.28,.58),vec3f(.34,.11,.022),smoothstep(.08,.96,thickness));
    let center_boost=vec3f(.42,.26,.09)*pow(max(hot,1e-4),2.4);
    let emissive=(warm_body*(.16+.84*cap_shadow)*(1.-.26*seam)+center_boost)*power;

    // Unlit milky-ivory body (from room ambient only) + glossy glass sheen.
    let refl=reflect(-view,n);
    let fresnel=.04+.96*pow5(facing);
    let glass_spec=fitting_env(refl,.12,power)*fresnel*.85+vec3f(.8,.68,.55)*seam*.08*power;
    let unlit=base*vec3f(.14,.13,.12)*(.45+.55*facing)*cap_shadow*(.08+.92*power);
    var col=unlit+emissive+glass_spec;
    if f.air.x>0. {
        // Unlit milk glass in daylight reads as crisp frosted glass lit by sky and sun.
        let sun_l=key_colour()*.26*saturate(dot(n,f.moon.xyz));
        let sky_l=mix(vec3f(.18,.24,.34),vec3f(.30,.44,.68),.5+.5*n.y);
        let day_glass=base*(sky_l+sun_l)*cap_shadow*(.45+.55*facing);
        let sky_spec=vault(normalize(vec3f(refl.x,max(.02,refl.y),refl.z)))*fresnel*.55;
        col+=(day_glass+sky_spec)*f.air.x*(1.-power);
    }
    return col;
}

// Lit milk glass for wall sconces, suite over-door cylinders, and globes:
// brighter warm centre, rich amber falloff to edges and caps, mould seam,
// cased-opal mottling, and brass caps when the mesh has none of its own.
fn fitting_milk_glass(v:Varying,n_in:vec3f,base:vec3f,h_raw:f32,u_around:f32,with_caps:bool)->vec3f {
    let view=fitting_unit(f.eye_time.xyz-v.p);
    var n=n_in;
    if dot(n,view)<0. {n=-n;}
    let power=fitting_power(v.p);
    let px=max(length(dpdx(v.p)),length(dpdy(v.p)));
    let cap_fw=max(fwidth(h_raw),.002);
    let fw_u=max(fwidth(u_around*2.),.003);

    let h=saturate(h_raw);
    if with_caps {
        let cap_edge=min(h,1.-h);
        let is_cap=1.-smoothstep(.125-cap_fw,.135+cap_fw,cap_edge);
        let ce=(cap_edge-.11)*45.;
        let rim_bead=exp(-(ce*ce));
        let refl=reflect(-view,n);
        let brass=vec3f(.38,.21,.065)*(.05+fitting_env(refl,.20,power)*1.05+vec3f(.52,.28,.08)*rim_bead*power);
        if is_cap>.99 {return brass;}
        let glass=fitting_milk_glass_body(v,n,view,base,clamp((h-.13)/.74,0.,1.),u_around,fw_u,px);
        return mix(glass,brass,is_cap);
    }
    return fitting_milk_glass_body(v,n,view,base,h,u_around,fw_u,px);
}

// Woven fabric lamp shades (console table lamp and obelisk lantern shades):
// visible cloth weave/slub, warm bulb hot spot with rich amber edge falloff,
// dark taped/stitched top & bottom hems, and faint wire-rib / seam shadows.
fn fitting_lampshade(v:Varying,n_in:vec3f,base:vec3f)->vec3f {
    let view=fitting_unit(f.eye_time.xyz-v.p);
    var n=n_in;
    if dot(n,view)<0. {n=-n;}
    let power=fitting_power(v.p);
    let facing=saturate(dot(n,view));
    let px=max(length(dpdx(v.p)),length(dpdy(v.p)));
    let is_panel=v.params.z>1.1; // Obelisk hexagonal lantern vs conical table shade.

    let u=v.uv.x;
    let h=saturate(v.uv.y);

    // Antialiased linen weave (horizontal weft + vertical warp + organic slub).
    let uv_m=vec2f(u*select(.82,.36,is_panel),h*select(.24,.31,is_panel));
    let fw_m=max(abs(dpdx(uv_m))+abs(dpdy(uv_m)),vec2f(1e-5));
    let wf=vec2f(260.,320.);
    let weave_fade=vec2f(1.)-smoothstep(vec2f(.18),vec2f(.52),fw_m*wf);
    let warp=cos(uv_m.x*wf.x*6.2831853)*weave_fade.x;
    let weft=cos(uv_m.y*wf.y*6.2831853)*weave_fade.y;
    let slub_h=(fibres(uv_m*vec2f(24.,210.)+vec2f(1.3,4.7))-.5)*(1.-smoothstep(.002,.010,px));
    let slub_v=(fibres(uv_m*vec2f(140.,32.)+vec2f(7.1,2.3))-.5)*(1.-smoothstep(.002,.010,px));
    let cloth_var=.065*(warp+weft)+.16*slub_h+.10*slub_v;

    // Rolled taped hem + dashed stitched seam along top and bottom edges.
    let border=min(h,1.-h);
    let fw_h=max(fwidth(h),.0015);
    let hem=1.-smoothstep(.062-fw_h,.074+fw_h,border);
    let stitch_dist=abs(border-.054);
    let stitch_line=1.-smoothstep(.004,.009+fw_h,stitch_dist);
    let dash_freq=select(140.,64.,is_panel);
    let fw_u=max(fwidth(u*dash_freq),.01);
    let dash=.45+.55*cos(u*dash_freq*6.2831853)*(1.-smoothstep(.25,.75,fw_u));
    let stitch=stitch_line*dash*(1.-smoothstep(.003,.014,px));

    // Overlap seam + faint interior wire-frame harp shadows.
    var seam_occ=0.;
    if !is_panel {
        let overlap=1.-smoothstep(.006,.016+max(fwidth(u),.002),abs(u-.18));
        let ribs=pow(max(0.,.5+.5*cos(u*4.*6.2831853)),28.)*.22;
        seam_occ=.42*overlap+ribs;
    } else {
        // Darken cleanly toward the six vertical brass corner struts.
        let side_d=min(u,1.-u);
        let fw_s=max(fwidth(u),.002);
        let side_hem=1.-smoothstep(.055-fw_s,.072+fw_s,side_d);
        seam_occ=.55*side_hem+.32*(1.-smoothstep(.06,.24,side_d));
    }

    // Internal bulb hot spot: warm golden-cream near the bulb, falling into
    // rich amber-ochre toward the rims and grazing edges (never flat white).
    let bulb_h=select(.37,.46,is_panel);
    let dy=h-bulb_h;
    let hot_y=exp(-select(7.4,5.6,is_panel)*dy*dy);
    var hot_x=pow(max(facing,1e-4),.65);
    if is_panel {
        let cx=u-.5;
        hot_x*=exp(-4.2*cx*cx);
    }
    let hot=hot_y*(.32+.68*hot_x);

    // Double-layered hem, seam, and thicker slubs transmit less light.
    let transmit=(1.-.56*hem)*(1.-seam_occ)*clamp(1.-cloth_var*.75,.68,1.22);
    let shade_col=mix(vec3f(.30,.115,.026),vec3f(1.62,1.02,.40),saturate(hot*1.12));
    let bulb_peak=vec3f(.38,.24,.09)*pow(max(hot,1e-4),2.6);
    let backlit=(shade_col+bulb_peak)*transmit*power;

    // Exterior diffuse lighting on the linen fabric + crisp stitched thread.
    let probe=volume_uv(v.p+.12*n);
    let room_l=energy(probe).rgb*power+vec3f(.024,.022,.028);
    var ext_cloth=base*(1.+cloth_var)*.22*room_l*(1.-.28*hem);
    if f.air.x>0. {
        let day_linen=base*(1.+cloth_var)*(vec3f(.24,.30,.40)+key_colour()*.22*saturate(dot(n,f.moon.xyz)))*(1.-.28*hem);
        ext_cloth+=day_linen*f.air.x*(1.-power);
    }
    let thread_col=mix(vec3f(.24,.12,.04),vec3f(.95,.66,.32),hot*power);
    return mix(ext_cloth+backlit,thread_col,.68*stitch);
}

// Clear string-light bulbs, suite over-door milk-glass cylinders, kitchen
// pendant diffusers, and pavilion globes (style 4, metal > 0.05).
fn fitting_bulb(v:Varying,n_in:vec3f,base:vec3f,dp:vec3f,dq:vec3f)->vec3f {
    let view=fitting_unit(f.eye_time.xyz-v.p);
    var n=n_in;
    if dot(n,view)<0. {n=-n;}
    let power=fitting_power(v.p);
    let facing=saturate(dot(n,view));

    // Kitchen buffet flat pendant diffuser discs (horizontal under brass cones).
    if abs(n_in.y)>.78 && v.p.x<-10. {
        let r=saturate(length(v.local.xz)*2.);
        let fall=exp(-2.8*r*r)*smoothstep(1.,.86,r);
        let grain_g=(fibres(v.local.xz*38.)-.5)*.08;
        let warm=mix(vec3f(.38,.14,.03),vec3f(1.85,1.25,.58),fall);
        return vec3f(.04,.035,.03)*(.15+.85*power)+warm*(1.+grain_g)*power;
    }

    // Small clear string-light bulbs (ballroom ceiling & garden pavilion eaves).
    let is_string=v.p.y>4.5 && (v.p.z>-8.6 || v.p.y>4.8);
    if is_string {
        // Upper reshaped neck is a dark bakelite socket with a thin brass ring.
        let sock_fw=max(fwidth(v.local.y),.02);
        let is_sock=smoothstep(.42-sock_fw,.48+sock_fw,v.local.y);
        let ly=(v.local.y-.46)*16.;
        let brass_lip=exp(-(ly*ly));
        if is_sock>.99 {
            let s_env=fitting_env(reflect(-view,n),.38,power);
            return vec3f(.010,.009,.009)+s_env*.14+vec3f(.42,.22,.06)*brass_lip*power;
        }
        // Clear glass envelope with a tiny visible incandescent tungsten filament
        // projected onto the camera plane (pole-free from below and side-on).
        let up_ref=select(vec3f(0.,1.,0.),vec3f(0.,0.,1.),abs(view.y)>.92);
        let cam_r=fitting_unit(cross(up_ref,view));
        let cam_u=cross(view,cam_r);
        let q_r=dot(v.local,cam_r);
        let q_u=dot(v.local,cam_u)+.10;
        let fw=max(fwidth(q_r),fwidth(q_u));
        // Miniature hairpin tungsten filament inside the clear bulb.
        let leg_d=abs(abs(q_r)-.16)+max(0.,abs(q_u)-.18)*1.8;
        let arc_d=abs(length(vec2f(q_r/.16,(q_u+.12)/.14))-1.)*.16+max(0.,q_u+.10)*1.6;
        let d_coil=min(leg_d,arc_d);
        let core_r=.085;
        let blur=max(.035,fw*.75);
        let fil=(1.-smoothstep(core_r*.35,core_r+blur,d_coil))*(core_r/max(core_r,blur));
        let aura=exp(-d_coil*d_coil/(max(.045,.07+fw*fw*.45)));
        let rim=pow(max(1.-facing,0.),3.0);
        let spec=pow(saturate(dot(n,fitting_unit(view+vec3f(-.3,.8,.5)))),92.);
        let glass=vec3f(.020,.010,.005)+fitting_env(reflect(-view,n),.06,power)*(.04+.38*rim);
        let emit=power*(vec3f(8.2,4.6,1.85)*fil+vec3f(1.85,.72,.15)*aura*.82+vec3f(.95,.46,.12)*rim*.40);
        var bulb_col=glass+emit+vec3f(.95,.85,.70)*spec*(.2+.8*power);
        if f.air.x>0. {
            let r_day=reflect(-view,n);
            bulb_col+=vault(normalize(vec3f(r_day.x,max(.02,r_day.y),r_day.z)))*(.10+.45*rim)*f.air.x*(1.-power);
        }
        let sock_col=vec3f(.008,.007,.007)+vec3f(.42,.22,.06)*brass_lip*power;
        return mix(bulb_col,sock_col,is_sock);
    }

    // Suite over-door milk-glass sconces, pavilion globes, and standing lanterns.
    let h_cyl=select(clamp(v.local.y+.5,0.,1.),clamp(v.local.y*.5+.5,0.,1.),v.p.z<-8.6);
    return fitting_milk_glass(v,n,base,h_cyl,v.uv.x,true);
}

// Dark braided sagging electrical cable for ballroom string lights.
fn fitting_cable(v:Varying,n_in:vec3f,dp:vec3f,dq:vec3f)->vec3f {
    let view=fitting_unit(f.eye_time.xyz-v.p);
    var n=n_in;
    if dot(n,view)<0. {n=-n;}
    let power=fitting_power(v.p);
    let px=max(length(dp),length(dq));
    // Round the square cable cross-section visually and add braided twist.
    let across=clamp(v.local.z/.010,-1.,1.);
    let braid=sin((v.p.x*145.+v.p.y*90.)*6.2831853)*(1.-smoothstep(.001,.005,px));
    let cyl_n=fitting_unit(n+vec3f(0.,0.,across*.45)+vec3f(0.,braid*.08,0.));
    let facing=saturate(dot(cyl_n,view));
    let rim=pow(max(1.-facing,0.),3.2);
    // Subtle warm underside catchlight right above each hanging bulb.
    let near_bulb=exp(-v.local.x*v.local.x*260.)*saturate(-cyl_n.y+.35);
    let dark_cord=vec3f(.0055,.0050,.0050)*(1.+.16*braid);
    let sheen=fitting_env(reflect(-view,cyl_n),.48,power)*(.018+.085*rim);
    return dark_cord+sheen+vec3f(.24,.10,.025)*near_bulb*power;
}

// Candle inner flame core (LIGHT): cool blue throat into hot golden core.
fn fitting_candle_core(v:Varying,n_in:vec3f,base:vec3f)->vec3f {
    let view=fitting_unit(f.eye_time.xyz-v.p);
    let facing=saturate(abs(dot(n_in,view)));
    let h=saturate(v.uv.y);
    let blue=vec3f(.09,.22,1.05)*(1.-smoothstep(.02,.24,h));
    let hot=vec3f(4.6,2.55,.78)*pow(max(facing,1e-4),1.2)*smoothstep(.08,.36,h)*(1.-smoothstep(.65,1.,h));
    let tip=vec3f(2.1,.52,.06)*smoothstep(.35,.85,h);
    let flame=blue+hot+tip;
    if f.air.x>0. && f.scene.x==0. && v.p.z<-8.2 {
        // Terrace railing gas mantles turn off in broad daylight; leave pale ceramic mantle.
        let on=1.-smoothstep(.20,.80,f.air.x);
        let mantle=vec3f(.30,.33,.36)*(.45+.55*facing)*f.air.x;
        return flame*on+mantle*(1.-on);
    }
    return flame;
}

// Ivory chandelier candle sleeves: warm top rim lit directly by the flame bulb.
fn fitting_candle_sleeve(v:Varying,n_in:vec3f,base:vec3f)->vec3f {
    let view=fitting_unit(f.eye_time.xyz-v.p);
    var n=n_in;
    if dot(n,view)<0. {n=-n;}
    let power=fitting_power(v.p);
    let h=saturate(v.uv.y);
    let top_lit=exp(-3.8*(1.-h));
    let facing=saturate(dot(n,view));
    let collar_shade=smoothstep(0.,.18,h);
    let env=fitting_env(reflect(-view,n),.38,power);
    let wax_body=base*mix(vec3f(.16,.115,.072)*(.12+.88*power),vec3f(1.06,.74,.38),top_lit*power)*(.42+.58*facing)*(.35+.65*collar_shade);
    let rim_lip=vec3f(.62,.32,.09)*smoothstep(.88,1.,h)*power;
    var col=wax_body+rim_lip+env*(.03+.09*pow5(facing));
    if f.air.x>0. {
        col+=base*vec3f(.24,.28,.36)*(.40+.60*facing)*f.air.x*(1.-power);
    }
    return col;
}
