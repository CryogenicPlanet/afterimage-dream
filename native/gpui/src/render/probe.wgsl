// Fold six square views of the room into one map of every direction.
@group(0) @binding(0) var faces:texture_2d_array<f32>;
@group(0) @binding(1) var smoothly:sampler;
struct Corner { @builtin(position) clip:vec4f, @location(0) uv:vec2f }
@vertex fn whole(@builtin(vertex_index) i:u32)->Corner {
    let p=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Corner(vec4f(p*2.-1.,0.,1.),vec2f(p.x,1.-p.y));
}
@fragment fn fold(v:Corner)->@location(0) vec4f {
    let e=v.uv*2.-1.;
    var d=vec3f(e.x,1.-abs(e.x)-abs(e.y),e.y);
    let t=saturate(-d.y);
    d.x+=select(t,-t,d.x>=0.);
    d.z+=select(t,-t,d.z>=0.);
    // Match FACES in probe.rs.
    var ahead=array<vec3f,6>(vec3f(1.,0.,0.),vec3f(-1.,0.,0.),vec3f(0.,1.,0.),vec3f(0.,-1.,0.),vec3f(0.,0.,1.),vec3f(0.,0.,-1.));
    var above=array<vec3f,6>(vec3f(0.,1.,0.),vec3f(0.,1.,0.),vec3f(0.,0.,1.),vec3f(0.,0.,1.),vec3f(0.,1.,0.),vec3f(0.,1.,0.));
    var face=0;
    for(var i=1;i<6;i++) {if dot(d,ahead[i])>dot(d,ahead[face]) {face=i;}}
    let z=dot(d,ahead[face]);
    let at=vec2f(dot(d,cross(ahead[face],above[face])),-dot(d,above[face]))/z;
    return vec4f(textureSampleLevel(faces,smoothly,at*.5+.5,face,0.).rgb,1.);
}
