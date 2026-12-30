// Short shoulder preserves detail on ivory fabric and candle-lit faces.
// All optical effects are in linear scene colour and stay behind the GPUI.
struct Camera {
    vp:mat4x4f, inv:mat4x4f, eye_time:vec4f, screen_size:vec4f, weather:vec4f,
    fire:vec4f, focus:vec4f, scene:vec4f, clip:vec4f, silver:vec4f
}
@group(0) @binding(0) var hdr:texture_2d<f32>;
@group(0) @binding(1) var bilinear:sampler;
@group(0) @binding(2) var<uniform> exposure:vec4f;
@group(0) @binding(3) var<uniform> camera:Camera;
@group(0) @binding(4) var field:texture_3d<f32>;
@group(0) @binding(5) var surfaces:texture_depth_2d;
@group(0) @binding(6) var local_glow:texture_2d<f32>;
@group(0) @binding(7) var halo:texture_2d<f32>;
@group(0) @binding(8) var room_air:texture_2d<f32>;
struct Vertex { @builtin(position) clip:vec4f,@location(0) uv:vec2f }
@vertex fn screen(@builtin(vertex_index) i:u32)->Vertex{
    let p=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Vertex(vec4f(p*2.-1.,0.,1.),vec2f(p.x,1.-p.y));
}
fn tap(p:vec2f)->vec3f {return textureSampleLevel(hdr,bilinear,p,0.).rgb;}
fn energy(c:vec3f)->vec3f {
    let b=max(c.r,max(c.g,c.b));
    return c*smoothstep(.27,1.6,b)*.93/(1.+.05*b);
}
fn luma(c:vec3f)->f32{return dot(c,vec3f(.2126,.7152,.0722));}
fn noise(p:vec2f)->f32 {
    return fract(52.982*.9997*fract(dot(p,vec2f(.06711056,.00583715))));
}
@fragment fn soft(v:Vertex)->@location(0) vec4f{
    let d=1./vec2f(textureDimensions(hdr));
    var total=vec3f(0.);
    for(var j=0u;j<4u;j++) {
        let o=vec2f(f32(j&1u),f32(j>>1u))*2.-1.;
        total+=energy(tap(v.uv+d*o));
    }
    return vec4f(total*.25,1.);
}
@fragment fn wide(v:Vertex)->@location(0) vec4f{
    let d=1./vec2f(textureDimensions(hdr));
    var total=vec3f(0.);
    for(var j=0u;j<16u;j++){
        let delta=(vec2f(f32(j&3u),f32(j>>2u))-1.5)*d*1.71;
        total+=tap(v.uv+delta);
    }
    return vec4f(total/16.,1.);
}

fn point(uv:vec2f)->vec3f {
    let sz=camera.screen_size.xy;
    let pixel=clamp(floor(uv*sz),vec2f(0.),sz-1.);
    let z=textureLoad(surfaces,vec2i(pixel),0);
    let h=camera.inv*vec4f((pixel+.5)/sz*vec2f(2.,-2.)+vec2f(-1.,1.),z,1.);
    return h.xyz/h.w;
}
fn contact(uv:vec2f,p:vec3f,dist:f32,seed:f32)->f32 {
    if dist>19. {return 1.;}
    // Air is half size. Its pixel centres fall on the boundaries between
    // four depth samples. Use full-size texel centres for *all* differences,
    // or a rounding error selects the same texel twice and forms dark bands.
    let step_xy=1./camera.screen_size.xy;
    let dx=step_xy*vec2f(2.,0.);
    let dy=step_xy*vec2f(0.,2.);
    let a=point(uv+dx)-p;
    let b=p-point(uv-dx);
    let c=point(uv+dy)-p;
    let d=p-point(uv-dy);
    let n=cross(select(d,c,dot(c,c)<dot(d,d)),select(b,a,dot(a,a)<dot(b,b)));
    let normal=n*inverseSqrt(max(1e-19,dot(n,n)));
    let angle=seed*6.28318;
    let radius=clamp(.16*camera.screen_size.z*camera.screen_size.y/(dist+.1),4.,53.);
    var occlusion=0.;
    for(var j=0;j<12;j++){
        let phi=angle+f32(j)*2.399963;
        let r=.074+.925*f32(j)/11.;
        let o=vec2f(cos(phi),sin(phi))*max(1.7,radius*r*r)*step_xy;
        let delta=point(uv+o)-p;
        let len=length(delta);
        let elevation=max(0.,(dot(normal,delta)-.0025)/(len+.001)-.11);
        occlusion+=elevation*(1.-smoothstep(.083,.36,len));
    }
    return clamp(1.-occlusion*.166,.36,1.);
}
@fragment fn air(v:Vertex)->@location(0) vec4f{
    let uv=(floor(v.uv*camera.screen_size.xy)+.5)/camera.screen_size.xy;
    let p=point(uv);
    let ray=p-camera.eye_time.xyz;
    let dist=length(ray);
    let seed=noise(v.clip.xy);
    let shade=contact(uv,p,dist,seed);
    let depth=min(dist,21.);
    let step_len=depth*.0833333;
    let size=vec3f(textureDimensions(field));
    let ruler=1./(size*.32);
    let start=(camera.eye_time.xyz+vec3f(25.6,1.,17.92))*ruler;
    let delta=normalize(ray)*ruler*step_len;
    var fog=vec3f(0.);
    for(var j=0u;j<12u;j++){
        let k=f32(j)+seed;
        let loc=start+delta*k;
        let density=textureSampleLevel(field,bilinear,loc,0.);
        let e=density.rgb/max(vec3f(.092),1.-density.rgb);
        let strength=(1.-density.a*.91)*exp(-.035*step_len*k);
        fog+=e*strength;
    }
    let haze=select(.0045,.0073,camera.scene.x>0.);
    return vec4f(fog*haze*step_len*camera.weather.x,shade);
}
fn diffuse(source:texture_2d<f32>,uv:vec2f,size:vec2f)->vec3f{
    var total=textureSampleLevel(source,bilinear,uv,0.).rgb*.20;
    for(var j=0u;j<8u;j++){
        let phi=f32(j)*2.39996;
        let delta=vec2f(cos(phi),sin(phi))*size*sqrt(f32(j)+.35);
        total+=textureSampleLevel(source,bilinear,uv+delta,0.).rgb*.10;
    }
    return total;
}
// Only the shuttered camera has a wide aperture. Gather the linear
// radiance of a finite disk of rays. A foreground sitter can never be
// borrowed by the background, even along a narrow silhouette.
fn circle_of_confusion(uv:vec2f, centre:vec3f, distance:f32)->vec3f {
    let p=point(uv);
    let depth=(camera.vp*vec4f(p,1.)).w;
    let blur=saturate(1.-(distance+.35)/max(.1,depth));
    if blur<.012 {return centre;}
    let pupil=vec2f(camera.screen_size.y/camera.screen_size.x,1.)*.0135*blur;
    let z_min=distance+.35;
    let start=noise(floor(uv*camera.screen_size.xy))*6.283185;
    var sample=vec2f(cos(start),sin(start));
    let spiral=mat2x2f(vec2f(-.737369,.67549),vec2f(-.67549,-.737369));
    var total=vec4f(centre,1.);
    for(var i=0u;i<52u;i++){
        let q=uv+pupil*sample*sqrt((f32(i)+.5)/52.);
        let z=(camera.vp*vec4f(point(q),1.)).w;
        let valid=smoothstep(z_min,z_min+.15,z);
        total+=vec4f(tap(q),1.)*valid;
        sample=spiral*sample;
    }
    return mix(centre,total.rgb/total.a,smoothstep(.012,.107,blur));
}
fn print_film(c:vec3f)->vec3f {
    let t=max(vec3f(0.),c-.0023);
    let x=t*(1.12*t+.137)/(t*(1.055*t+.604)+.125);
    // A restrained blue toe and warm shoulder.
    let toe=1.-smoothstep(.008,.34,luma(x));
    let shade=vec3f(.0,.00074,.0023)*toe;
    return mix(vec3f(luma(x)),x,1.028)+shade;
}
@fragment fn film(v:Vertex)->@location(0) vec4f{
    let d=1./vec2f(textureDimensions(hdr));
    let o=v.uv-.5;
    let radial=dot(o,o);
    let edge=camera.scene.w;
    let uv=v.uv-o*edge*edge*(.126+.073*radial);
    let center=textureSampleLevel(hdr,bilinear,uv,0.);
    let c=center.rgb;
    let a=tap(uv+d*vec2f(.57,.57));let b=tap(uv+d*vec2f(-.57,.57));
    let u=tap(uv-d*vec2f(.57,.57));let t=tap(uv+d*vec2f(.57,-.57));
    let avg=(a+b+u+t)*.25;
    let contrast=max(max(length(a-u),length(b-t)),length(c-avg));
    var image=mix(c,avg,.44*smoothstep(.08,.45,contrast));
    let face=smoothstep(.08,.74,1.-center.a);
    if face>.0 {
        let radius=clamp(camera.screen_size.y*.0034,1.8,8.);
        let falloff=diffuse(hdr,uv,d*radius*.86);
        let grain=noise(vec2f(floor(v.clip.y*.77),10.));
        let line=sin(2.7*camera.eye_time.w+floor(v.clip.y/7.)*.91);
        let scan=.27+.73*pow(.5+.5*sin(uv.y*21.+camera.eye_time.w*1.6+line*.11),5.);
        let split=d*vec2f((.6+.39*line+.65*grain+exposure.y*1.76)*radius*scan,0.);
        let front=vec3f(tap(uv+split).r,falloff.g,tap(uv-split).b);
        image=mix(image,mix(falloff,front,.43),face*.84);
    }
    if exposure.z>0. {image=circle_of_confusion(uv,image,exposure.z);}
    let atmosphere=textureSampleLevel(room_air,bilinear,uv,0.);
    image=image*atmosphere.a+atmosphere.rgb;
    let glow=diffuse(local_glow,uv,d*3.45);
    let bloom=diffuse(halo,uv,d*14.5);
    let streak=textureSampleLevel(local_glow,bilinear,uv+d*vec2f(6,0),0.).rgb+
               textureSampleLevel(local_glow,bilinear,uv-d*vec2f(6,0),0.).rgb;
    var x=image+glow*.21+bloom*.346+streak*vec3f(.031,.02,.032);
    let offset=o*d*(radial*(3.9+exposure.y*5.2)+edge*edge*camera.screen_size.y*.033);
    x+=vec3f(tap(uv+offset).r-c.r,0.,tap(uv-offset).b-c.b)*(.41+edge*.59);
    x*=.75-1.03*radial;
    x=print_film(x);
    x=mix(x,vec3f(.944,.807,.962),edge*edge*.94);
    let salt=noise(v.clip.xy)-.5;
    x+=salt*.016*(.11+sqrt(max(0.,luma(x))));
    if exposure.x>.5 {x=pow(max(x,vec3f(0.)),vec3f(1./2.2));}
    return vec4f(x,1.);
}
