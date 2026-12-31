// Two filters over the traced light: with the last frames, then with the
// neighbours that lie on the same surface.
@group(0) @binding(0) var<uniform> f:Frame;
override REACH:i32=1;

@group(0) @binding(1) var depth:texture_depth_2d;
@group(0) @binding(2) var stride:texture_2d<f32>;
@group(0) @binding(3) var raw:texture_2d_array<f32>;
@group(0) @binding(4) var past:texture_2d_array<f32>;
@group(0) @binding(5) var kept:texture_storage_2d_array<rgba16float,write>;

const LONGEST=30.;

@compute @workgroup_size(8,8) fn gather(@builtin(global_invocation_id) id:vec3u) {
    let extent=vec2i(textureDimensions(raw));
    let px=vec2i(id.xy);
    if any(px>=extent) {return;}
    var shape=textureLoad(raw,px,0,0);
    var tint=textureLoad(raw,px,1,0);
    let face=textureLoad(raw,px,2,0);
    if face.w<=0. {
        for(var i=0;i<4;i++) {textureStore(kept,px,i,select(vec4f(0.),vec4f(0.,0.,60000.,1.),i==1));}
        return;
    }
    // A single bright path would leave a firefly for half a second.
    var mean=0.;
    var square=0.;
    for(var i=0;i<9;i++) {
        let y=textureLoad(raw,clamp(px+vec2i(i%3,i/3)-1,vec2i(0),extent-1),0,0).w;
        mean+=y/9.;
        square+=y*y/9.;
    }
    let ceiling=mean+3.*sqrt(max(0.,square-mean*mean))+1e-4;
    let scale=min(1.,ceiling/max(1e-6,shape.w));
    shape*=scale;
    tint=vec4f(tint.xy*scale,tint.zw);

    let size=vec2f(textureDimensions(depth));
    let at=min(px*2,vec2i(size)-1);
    let uv=(vec2f(at)+.5)/size;
    let h=f.inv*vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),textureLoad(depth,at,0),1.);
    let p=h.xyz/h.w;
    let was=f.before*vec4f(p,1.);
    var back=was.xy/was.w*vec2f(.5,-.5)+.5;
    let person=face.w>1.5;
    if person {back=uv-textureLoad(stride,at,0).xy;}
    let q=back*size*.5-.25;
    let base=floor(q);
    let t=q-base;
    var old_shape=vec4f(0.);
    var old_tint=vec4f(0.);
    var old_spread=vec4f(0.);
    var age=0.;
    var total=0.;
    if f.jitter.z<1. && was.w>.05 {
        for(var i=0;i<4;i++) {
            let o=vec2i(i&1,i>>1u);
            let s=vec2i(base)+o;
            if any(s<vec2i(0)) || any(s>=extent) {continue;}
            let there=textureLoad(past,s,1,0);
            let then=textureLoad(past,s,2,0);
            let slack=select(.022,.06,person)*was.w+.01;
            if then.w<=0. || abs(there.z-was.w)>slack || dot(then.xyz,face.xyz)<select(.82,.45,person) {continue;}
            let w=mix(1.-t.x,t.x,f32(o.x))*mix(1.-t.y,t.y,f32(o.y))+1e-4;
            old_shape+=w*textureLoad(past,s,0,0);
            old_tint+=w*there;
            old_spread+=w*textureLoad(past,s,3,0);
            age+=w*then.w;
            total+=w;
        }
    }
    if total>.02 {
        old_shape/=total; old_tint/=total; old_spread/=total; age/=total;
    } else {
        // Nothing to remember here yet, so ask the neighbours on this surface.
        age=0.; total=0.; old_shape=vec4f(0.); old_tint=vec4f(0.);
        old_spread=vec4f(mean,square,0.,0.);
        for(var i=0;i<25;i++) {
            let s=clamp(px+vec2i(i%5,i/5)-2,vec2i(0),extent-1);
            let there=textureLoad(raw,s,2,0);
            let far=textureLoad(raw,s,1,0);
            if there.w!=face.w || dot(there.xyz,face.xyz)<.8 || abs(far.z-tint.z)>.05*tint.z {continue;}
            let one=textureLoad(raw,s,0,0);
            let w=min(1.,ceiling/max(1e-6,one.w));
            old_shape+=w*one; old_tint+=vec4f(w*far.xy,far.zw); total+=1.;
        }
        shape=old_shape/max(1.,total);
        tint=vec4f(old_tint.xy/max(1.,total),tint.z,old_tint.w/max(1.,total));
        old_shape=shape; old_tint=tint;
    }
    let next=min(age+1.,select(LONGEST,14.,person));
    let k=1./next;
    shape=mix(old_shape,shape,k);
    let blended=mix(old_tint,tint,k);
    let y=textureLoad(raw,px,0,0).w*scale;
    let spread=mix(old_spread.xy,vec2f(y,y*y),max(k,.12));
    textureStore(kept,px,0,shape);
    textureStore(kept,px,1,vec4f(blended.xy,tint.z,blended.w));
    textureStore(kept,px,2,vec4f(face.xyz,next));
    textureStore(kept,px,3,vec4f(spread,max(0.,spread.y-spread.x*spread.x),0.));
}

@group(0) @binding(1) var rough:texture_2d_array<f32>;
@group(0) @binding(2) var smoothed:texture_storage_2d_array<rgba16float,write>;

fn place(px:vec2i,z:f32,extent:vec2i)->vec3f {
    // View-space position up to a common rotation is enough for a plane test.
    let ndc=(vec2f(px)+.5)/vec2f(extent)*vec2f(2.,-2.)+vec2f(-1.,1.);
    let far=f.inv*vec4f(ndc,1.,1.);
    let ray=far.xyz/far.w-f.eye_time.xyz;
    let ahead=(f.vp*vec4f(f.eye_time.xyz+ray,1.)).w;
    return ray*(z/max(1e-4,ahead));
}
@compute @workgroup_size(8,8) fn smooth_light(@builtin(global_invocation_id) id:vec3u) {
    let extent=vec2i(textureDimensions(rough));
    let px=vec2i(id.xy);
    if any(px>=extent) {return;}
    let shape=textureLoad(rough,px,0,0);
    let tint=textureLoad(rough,px,1,0);
    let face=textureLoad(rough,px,2,0);
    let spread=textureLoad(rough,px,3,0);
    textureStore(smoothed,px,2,face);
    if face.w<=0. {
        textureStore(smoothed,px,0,shape);
        textureStore(smoothed,px,1,tint);
        textureStore(smoothed,px,3,spread);
        return;
    }
    let p=place(px,tint.z,extent);
    // A young sample has not measured its own noise yet.
    let doubt=1.+6./(face.w*face.w);
    let slack=2.2*sqrt(max(0.,spread.z)*doubt)+.02*shape.w+.0008;
    var sum=shape*.14;
    var hue=vec3f(tint.xy,tint.w)*.14;
    var noise=spread.z*.14*.14;
    var total=.14;
    for(var i=0;i<9;i++) {
        if i==4 {continue;}
        let o=vec2i(i%3,i/3)-1;
        let s=px+o*REACH;
        if any(s<vec2i(0)) || any(s>=extent) {continue;}
        let there=textureLoad(rough,s,2,0);
        if there.w<=0. {continue;}
        let colour=textureLoad(rough,s,1,0);
        let light=textureLoad(rough,s,0,0);
        let gap=abs(dot(place(s,colour.z,extent)-p,face.xyz));
        let level=pow(saturate(dot(there.xyz,face.xyz)),24.);
        let kernel=select(.0751,.1238,o.x==0 || o.y==0);
        let w=kernel*level*exp(-gap/(.006*tint.z+.002)-abs(light.w-shape.w)/slack);
        sum+=light*w;
        hue+=vec3f(colour.xy,colour.w)*w;
        noise+=textureLoad(rough,s,3,0).z*w*w;
        total+=w;
    }
    sum/=total; hue/=total; noise/=total*total;
    textureStore(smoothed,px,0,sum);
    textureStore(smoothed,px,1,vec4f(hue.xy,tint.z,hue.z));
    textureStore(smoothed,px,3,vec4f(spread.xy,noise,0.));
}
