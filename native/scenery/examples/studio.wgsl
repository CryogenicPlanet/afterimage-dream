struct Scene { camera:mat4x4f, sunlight:mat4x4f, eye:vec4f, light:vec4f }
@group(0) @binding(0) var<uniform> scene: Scene;
@group(0) @binding(1) var depth:texture_depth_2d;
@group(0) @binding(2) var shadow_sampler:sampler_comparison;
struct Vtx { @location(0) p:vec3f, @location(1) n:vec3f, @location(2) uv:vec2f, @location(3) color:vec4f, @location(4) finish:vec4f }
struct Pass { @builtin(position) clip:vec4f, @location(0) p:vec3f, @location(1) n:vec3f, @location(2) uv:vec2f, @location(3) color:vec4f, @location(4) finish:vec4f }
@vertex fn shadow_vs(i:Vtx)->@builtin(position) vec4f { return scene.sunlight*vec4f(scenery_motion(u32(i.finish.w+.5),i.p,i.uv,scene.light.w),1); }
@vertex fn vs(i:Vtx)->Pass {
    let q=scenery_motion(u32(i.finish.w+.5),i.p,i.uv,scene.light.w);
    return Pass(scene.camera*vec4f(q,1.),q,i.n,i.uv,i.color,i.finish);
}
fn shadow(p:vec3f)->f32{
    let q=scene.sunlight*vec4f(p,1.);
    let tc=vec2f(0.5,-0.5)*q.xy+.5;
    var s=0.;
    for(var y=-2;y<=2;y++){
        for(var x=-2;x<=2;x++){
            s+=textureSampleCompareLevel(depth,shadow_sampler,tc+vec2f(f32(x),f32(y))/1200.,q.z-.00042);
        }
    }
    return s*.04;
}
@fragment fn fs(i:Pass,@builtin(front_facing) front:bool)->@location(0) vec4f{
    let view=normalize(scene.eye.xyz-i.p);
    let n0=normalize(i.n);
    let n=select(-n0,n0,dot(view,n0)>0.);
    let key=scene.light.xyz;
    let bounce=normalize(vec3f(.48,.56,-.38));
    let refl=reflect(-view,n);
    let id=u32(i.finish.w+.5);
    if id==98u{
        if !front{discard;}
        let fire=march_flame(i.p,view,scene.light.w,vec3f(2.,0.,4.),24);
        let heat=fire.rgb;
        return vec4f(heat*(2.51*heat+.03)/(heat*(2.43*heat+.59)+.14),fire.a);
    }
    let shine=i.finish.x;
    let metal=i.finish.y;
    let lamp=i.finish.z;
    let col=surface_tint(id,i.p,i.uv,pow(max(i.color.rgb,vec3f(0.)),vec3f(2.2)));
    let rim=pow(1.-saturate(dot(n,view)),4.);
    let occlusion=shadow(i.p+n*.00013*scene.eye.w);
    let fill=vec3f(.14,.114,.142)+vec3f(.19,.175,.19)*n.y*.5;
    let diffuse=fill+vec3f(1.,.88,.71)*1.47*saturate(dot(key,n))*occlusion+vec3f(.34,.51,.89)*saturate(dot(n,bounce))*.75;
    let fresnel=mix(vec3f(.032),col,metal);
    let spec=mix(fresnel,vec3f(1.),rim*(1.-shine*.66));
    let sky=gallery_light(refl,shine);
    let gleam=pow(max(0.,dot(refl,key)),mix(146.,7.,shine*shine))*occlusion;
    var light=col*diffuse*(1.-.73*metal)+spec*(sky*(1.-shine*.81)+gleam*vec3f(3.,2.28,2.07))+col*lamp;
    if id==2u || id==3u {light+=rim*.11*sqrt(col);}
    if id==4u || id==13u || id==14u {light+=col*(0.17+0.34*saturate(dot(-n,key)));}
    if id==99u{
        let range=length(i.p.xz)/scene.eye.w;
        light=mix(light*(1.4-.7*smoothstep(.08,1.2,range)),vec3f(.013,.010,.022),smoothstep(.5,2.1,range));
    }
    let a=select(i.color.a, min(1.,i.color.a+rim*.56),id==5u);
    let final_color=scenery_finish(id,i.p,i.uv,n,view,scene.light.w,vec4f(light,a));
    light=final_color.rgb;
    let mapped=light*(2.51*light+.03)/(light*(2.43*light+.59)+.14);
    return vec4f(mapped,final_color.a);
}
