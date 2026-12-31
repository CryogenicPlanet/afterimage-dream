// Two filters over the traced light: with the last frames, then with the
// neighbours that lie on the same surface.
@group(0) @binding(0) var<uniform> f:Frame;
override REACH:i32=1;

@group(0) @binding(1) var depth:texture_depth_2d;
@group(0) @binding(2) var stride:texture_2d<f32>;
@group(0) @binding(3) var raw:texture_2d_array<f32>;
@group(0) @binding(4) var past:texture_2d_array<f32>;
@group(0) @binding(5) var kept:texture_storage_2d_array<rgba16float,write>;

const LONGEST=36.;

@compute @workgroup_size(8,8) fn gather(@builtin(global_invocation_id) id:vec3u) {
    let extent=vec2i(textureDimensions(raw));
    let px=vec2i(id.xy);
    if any(px>=extent) {return;}
    var shape=textureLoad(raw,px,0,0);
    var tint=textureLoad(raw,px,1,0);
    let face=textureLoad(raw,px,2,0);
    if face.w==0. {
        for(var i=0;i<4;i++) {textureStore(kept,px,i,select(vec4f(0.),vec4f(0.,0.,60000.,1.),i==1));}
        return;
    }
    let rested=face.w<0.;
    let person=abs(face.w)>1.5;
    let size=vec2f(textureDimensions(depth));
    let at=min(px*2,vec2i(size)-1);
    let uv=(vec2f(at)+.5)/size;
    let ndc=uv*vec2f(2.,-2.)+vec2f(-1.,1.);
    let h=f.inv*vec4f(ndc,textureLoad(depth,at,0),1.);
    let p=h.xyz/h.w;
    let was=f.before*vec4f(p,1.);
    // Match the jittered grid when still so history is never recursively blurred.
    var trip=(ndc-f.jitter.xy-was.xy/max(.001,was.w))*vec2f(.5,-.5);
    if person {trip=textureLoad(stride,at,0).xy;}
    let back=uv-trip;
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
            let slack=select(.022,.055,person)*was.w+.01;
            if then.w<=0. || abs(there.z-was.w)>slack || dot(then.xyz,face.xyz)<select(.82,.50,person) {continue;}
            let w=mix(1.-t.x,t.x,f32(o.x))*mix(1.-t.y,t.y,f32(o.y))+1e-4;
            old_shape+=w*textureLoad(past,s,0,0);
            old_tint+=w*there;
            old_spread+=w*textureLoad(past,s,3,0);
            age+=w*then.w;
            total+=w;
        }
    }
    if rested {
        if total>.02 {
            old_shape/=total; old_tint/=total; old_spread/=total; age/=total;
            textureStore(kept,px,0,old_shape);
            textureStore(kept,px,1,vec4f(old_tint.xy,tint.z,old_tint.w));
            textureStore(kept,px,2,vec4f(face.xyz,age));
            textureStore(kept,px,3,old_spread);
            return;
        }
        // Newly disoccluded rested pixel: borrow from the 4 orthogonal active neighbours.
        var sum_sh=vec4f(0.);
        var sum_ti=vec3f(0.);
        var sum_y=0.;
        var sum_y2=0.;
        var cnt=0.;
        for(var i=0;i<4;i++) {
            let o=select(vec2i(0,select(-1,1,i==2)),vec2i(select(-1,1,i==0),0),i<2);
            let s=clamp(px+o,vec2i(0),extent-1);
            let nf=textureLoad(raw,s,2,0);
            let nt=textureLoad(raw,s,1,0);
            if nf.w<=0. || dot(nf.xyz,face.xyz)<.65 || abs(nt.z-tint.z)>.08*tint.z+.02 {continue;}
            let ns=textureLoad(raw,s,0,0);
            sum_sh+=ns;
            sum_ti+=vec3f(nt.xy,nt.w);
            sum_y+=ns.w;
            sum_y2+=ns.w*ns.w;
            cnt+=1.;
        }
        if cnt<=0. {
            // Relax normal/depth check so a fresh thin edge still gets active GI.
            for(var i=0;i<4;i++) {
                let o=select(vec2i(0,select(-1,1,i==2)),vec2i(select(-1,1,i==0),0),i<2);
                let s=clamp(px+o,vec2i(0),extent-1);
                let nf=textureLoad(raw,s,2,0);
                if nf.w<=0. {continue;}
                let ns=textureLoad(raw,s,0,0);
                let nt=textureLoad(raw,s,1,0);
                sum_sh+=ns;
                sum_ti+=vec3f(nt.xy,nt.w);
                sum_y+=ns.w;
                sum_y2+=ns.w*ns.w;
                cnt+=1.;
            }
        }
        let inv_c=1./max(1.,cnt);
        let sh=sum_sh*inv_c;
        let ti=sum_ti*inv_c;
        let mu=sum_y*inv_c;
        let sp_var=max(0.,sum_y2*inv_c-mu*mu);
        textureStore(kept,px,0,sh);
        textureStore(kept,px,1,vec4f(ti.xy,tint.z,ti.z));
        textureStore(kept,px,2,vec4f(face.xyz,1.));
        textureStore(kept,px,3,vec4f(mu,mu*mu+sp_var,sp_var,0.));
        return;
    }
    // Clamp fireflies against surrounding active neighbours (excluding the centre
    // pixel itself, which would otherwise inflate its own ceiling) and reuse
    // their spatial variance to seed young or disoccluded pixels.
    var sum_same=0.;
    var sq_same=0.;
    var n_same=0.;
    var sum_all=0.;
    var sq_all=0.;
    var n_all=0.;
    for(var i=0;i<9;i++) {
        if i==4 {continue;}
        let s=clamp(px+vec2i(i%3,i/3)-1,vec2i(0),extent-1);
        let nf=textureLoad(raw,s,2,0);
        if nf.w<0. {continue;}
        let ly=textureLoad(raw,s,0,0).w;
        sum_all+=ly;
        sq_all+=ly*ly;
        n_all+=1.;
        if nf.w>0. && dot(nf.xyz,face.xyz)>.5 {
            sum_same+=ly;
            sq_same+=ly*ly;
            n_same+=1.;
        }
    }
    let use_same=n_same>=2.;
    let denom=max(1.,select(n_all,n_same,use_same));
    let n_mean=select(sum_all,sum_same,use_same)/denom;
    let spatial_var=max(0.,select(sq_all,sq_same,use_same)/denom-n_mean*n_mean);
    let n_std=sqrt(spatial_var);
    let ceiling=max(n_mean+3.2*n_std,1.5*n_mean)+.002;
    let scale=min(1.,ceiling/max(1e-6,shape.w));
    shape*=scale;
    let y=shape.w;
    tint=vec4f(tint.xy*scale,tint.zw);
    var fresh_n=1.;
    if total>.02 {
        old_shape/=total; old_tint/=total; old_spread/=total; age/=total;
        // Shorten history when lighting genuinely shifts (e.g. a moving shadow).
        let shift=abs(old_shape.w-n_mean)/(2.4*n_std+.015);
        let lag_cap=mix(LONGEST,5.,smoothstep(1.2,3.2,shift));
        age=min(age,lag_cap);
    } else {
        // Nothing to remember here yet, so average fresh neighbours on this surface.
        age=0.; total=0.; old_shape=vec4f(0.); old_tint=vec4f(0.);
        old_spread=vec4f(n_mean,n_mean*n_mean+spatial_var,spatial_var,0.);
        for(var i=0;i<25;i++) {
            let s=clamp(px+vec2i(i%5,i/5)-2,vec2i(0),extent-1);
            let there=textureLoad(raw,s,2,0);
            let far=textureLoad(raw,s,1,0);
            if there.w!=face.w || dot(there.xyz,face.xyz)<.8 || abs(far.z-tint.z)>.05*tint.z {continue;}
            let one=textureLoad(raw,s,0,0);
            let w=min(1.,ceiling/max(1e-6,one.w));
            old_shape+=w*one; old_tint+=vec4f(w*far.xy,far.zw); total+=1.;
        }
        fresh_n=max(1.,total);
        shape=old_shape/fresh_n;
        tint=vec4f(old_tint.xy/fresh_n,tint.z,old_tint.w/fresh_n);
        old_shape=shape; old_tint=tint;
    }
    let speed=length(trip*size);
    let max_age=select(mix(LONGEST,18.,saturate(speed*.08)),10.,person);
    let next=min(age+1.,max_age);
    let k=1./next;
    shape=mix(old_shape,shape,k);
    let blended=mix(old_tint,tint,k);
    let spread=mix(old_spread.xy,vec2f(y,y*y),max(k,.08));
    let temp_var=max(0.,spread.y-spread.x*spread.x);
    // Young and disoccluded samples have not measured temporal variance yet;
    // scale by the fresh neighbour count so smooth_light clears residual seams.
    let init_var=spatial_var/sqrt(fresh_n);
    let out_var=mix(init_var,temp_var,smoothstep(1.,5.,next));
    textureStore(kept,px,0,shape);
    textureStore(kept,px,1,vec4f(blended.xy,tint.z,blended.w));
    textureStore(kept,px,2,vec4f(face.xyz,next));
    textureStore(kept,px,3,vec4f(spread,out_var,0.));
}

@group(0) @binding(1) var rough:texture_2d_array<f32>;
@group(0) @binding(2) var smoothed:texture_storage_2d_array<rgba16float,write>;

// World ray per unit view-Z: since inv = vp^-1, far = inv*(ndc,1,1) has
// ahead = 1/far.w, so ray/ahead = far.xyz - eye*far.w is affine in pixel coords.
fn ray_unit(ndc:vec2f)->vec3f {
    let far=f.inv*vec4f(ndc,1.,1.);
    return far.xyz-f.eye_time.xyz*far.w;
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
    let ext_f=vec2f(extent);
    let ndc=(vec2f(px)+.25)/ext_f*vec2f(2.,-2.)+vec2f(-1.,1.);
    let dir_c=ray_unit(ndc);
    let p=dir_c*tint.z;
    let step_ndc=vec2f(2.,-2.)*(f32(REACH)/ext_f);
    let d_dir_x=(f.inv[0].xyz-f.eye_time.xyz*f.inv[0].w)*step_ndc.x;
    let d_dir_y=(f.inv[1].xyz-f.eye_time.xyz*f.inv[1].w)*step_ndc.y;
    // Smooth the local variance estimate so edge-stopping weights do not boil.
    let last=extent-1;
    let v_smooth=.40*spread.z+.15*(
        textureLoad(rough,clamp(px+vec2i(1,0),vec2i(0),last),3,0).z
        +textureLoad(rough,clamp(px-vec2i(1,0),vec2i(0),last),3,0).z
        +textureLoad(rough,clamp(px+vec2i(0,1),vec2i(0),last),3,0).z
        +textureLoad(rough,clamp(px-vec2i(0,1),vec2i(0),last),3,0).z
    );
    // Filter more strongly where history is short (disoccluded bands).
    let young=1.-smoothstep(1.,5.,face.w);
    let doubt=1.+10./(face.w*face.w);
    let slack=2.4*sqrt(max(0.,v_smooth)*doubt)+(.02+.06*young)*shape.w+.001;
    let inv_gap=1./(.006*tint.z+.002);
    let inv_slack=1./slack;
    let c_w=mix(.14,.055,young);
    var sum=shape*c_w;
    var hue=vec3f(tint.xy,tint.w)*c_w;
    var noise=spread.z*c_w*c_w;
    var total=c_w;
    for(var i=0;i<9;i++) {
        if i==4 {continue;}
        let o=vec2i(i%3,i/3)-1;
        let s=px+o*REACH;
        if any(s<vec2i(0)) || any(s>=extent) {continue;}
        let there=textureLoad(rough,s,2,0);
        if there.w<=0. {continue;}
        let ndn=dot(there.xyz,face.xyz);
        if ndn<=.55 {continue;}
        let colour=textureLoad(rough,s,1,0);
        let light=textureLoad(rough,s,0,0);
        let ps=(dir_c+f32(o.x)*d_dir_x+f32(o.y)*d_dir_y)*colour.z;
        let gap=abs(dot(ps-p,face.xyz));
        let n2=ndn*ndn;
        let n4=n2*n2;
        let n8=n4*n4;
        let level=n8*n8*n8;
        let kernel=select(.0751,.1238,o.x==0 || o.y==0);
        let w=kernel*level*exp(-gap*inv_gap-abs(light.w-shape.w)*inv_slack);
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
