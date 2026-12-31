// Travel in metres in the unbent chart. Two independent bands resolve
// the wind sea and the fine capillaries that break up reflected light.
// RG and BA are two complex transforms: slopes and height/curvature.
@group(0) @binding(0) var<storage,read> initial:array<vec4f>;
@group(0) @binding(1) var<storage,read_write> scratch:array<vec4f>;
@group(0) @binding(2) var<uniform> clock:vec4f;
@group(0) @binding(3) var surface:texture_storage_2d_array<rgba16float,write>;
@group(0) @binding(4) var finer:texture_2d_array<f32>;
var<workgroup> row:array<vec4f,256>;
var<workgroup> next:array<vec4f,256>;

fn rotateComplex(z:vec4f,cs:vec2f)->vec4f {
    return z*cs.x+z.yxwz*vec4f(-cs.y,cs.y,-cs.y,cs.y);
}
fn component(x:u32,y:u32,layer:u32)->vec4f {
    let base=layer*65536u;
    let a=initial[base+256u*y+x];
    let b=initial[base+256u*((256u-y)&255u)+((256u-x)&255u)];
    let k=a.zw;
    let r=length(k);
    // Gravity waves approach capillary dispersion at short wavelengths.
    let phase=-clock.x*sqrt(r*(9.81+.000073*r*r));
    let z=rotateComplex(vec4f(a.xy,b.xy),vec2f(cos(phase),sin(phase)));
    let h=z.xy+z.zw*vec2f(1.,-1.);
    let ih=vec2f(-h.y,h.x);
    return vec4f(ih*k.x-h*k.y,h-ih*(r*r));
}
// Stockham autosort. One workgroup owns an entire 256-sample transform.
// The input already contains the energy normalisation of each band.
fn inverse(j:u32) {
    workgroupBarrier();
    for(var m=1u;m<=128u;m*=2u) {
        let o=j&(m-1u);
        let pos=2u*j-o;
        let theta=3.14159265359*f32(o)/f32(m);
        let cs=vec2f(cos(theta),sin(theta));
        if (m&85u)!=0u {
            let a=row[j];
            let b=rotateComplex(row[j+128u],cs);
            next[pos]=a+b;
            next[pos+m]=a-b;
        }else{
            let a=next[j];
            let b=rotateComplex(next[j+128u],cs);
            row[pos]=a+b;
            row[pos+m]=a-b;
        }
        workgroupBarrier();
    }
}
@compute @workgroup_size(128)
fn horizontal(@builtin(local_invocation_index) j:u32,@builtin(workgroup_id) id:vec3u) {
    row[j]=component(j,id.x,id.y);
    row[j+128u]=component(j+128u,id.x,id.y);
    inverse(j);
    let base=id.y*65536u+256u*id.x;
    scratch[base+j]=row[j];
    scratch[base+j+128u]=row[j+128u];
}
@compute @workgroup_size(128)
fn vertical(@builtin(local_invocation_index) j:u32,@builtin(workgroup_id) id:vec3u) {
    let base=id.y*65536u+id.x+256u*j;
    row[j]=scratch[base];
    row[j+128u]=scratch[base+32768u];
    inverse(j);
    textureStore(surface,vec2i(i32(id.x),i32(j)),i32(id.y),row[j]);
    textureStore(surface,vec2i(i32(id.x),i32(j+128u)),i32(id.y),row[j+128u]);
}
@compute @workgroup_size(8,8)
fn downsample(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy>=textureDimensions(surface)){ return; }
    let p=vec2i(id.xy)*2;
    let layer=i32(id.z);
    let s=textureLoad(finer,p,layer,0)+textureLoad(finer,p+vec2i(1,0),layer,0)
        +textureLoad(finer,p+vec2i(0,1),layer,0)+textureLoad(finer,p+vec2i(1,1),layer,0);
    textureStore(surface,vec2i(id.xy),layer,s*.25);
}
