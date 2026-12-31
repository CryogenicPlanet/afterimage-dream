// The bride's veil. src/wardrobe/tulle.rs lets twelve by sixteen points of each
// of its two tiers fall. A smooth sheet passes through them here, and the cloth
// there is no room for between two points is taken up in pleats.
const VEIL=2u*64u*42u;
const CLOTH=1.55;
const PLEATS=8.;
fn knot(tier:i32,row:i32,col:i32)->vec3f {
    let i=u32(tier*192+row*12+col);
    return skin[VEIL+i/4u][i%4u].xyz;
}
fn thread(tier:i32,row:i32,col:i32)->vec3f {
    if col<0 {return 2.*knot(tier,row,0)-knot(tier,row,1);}
    if col>11 {return 2.*knot(tier,row,11)-knot(tier,row,10);}
    return knot(tier,row,col);
}
fn spline(t:f32)->vec4f {
    let s=1.-t;
    return vec4f(s*s*s,t*t*(3.*t-6.)+4.,s*s*(3.*s-6.)+4.,t*t*t)/6.;
}
fn spline_slope(t:f32)->vec4f {
    let s=1.-t;
    return vec4f(-s*s,t*(3.*t-4.),s*(4.-3.*s),t*t)*.5;
}
@vertex fn tulle(@builtin(vertex_index) index:u32)->Varying {
    let tier=i32(index/(121u*41u));
    let corner=index%(121u*41u);
    let at=vec2f(vec2u(corner%121u,corner/121u))/vec2f(120.,40.);
    let grid=at*vec2f(11.,15.);
    let cell=min(vec2i(grid),vec2i(10,14));
    let t=grid-vec2f(cell);
    let wx=spline(t.x); let wy=spline(t.y);
    let sx=spline_slope(t.x); let sy=spline_slope(t.y);
    var p=vec3f(0.); var pu=vec3f(0.); var pv=vec3f(0.);
    for(var j=0;j<4;j++) {
        let r=cell.y+j-1;
        var line=vec3f(0.); var along=vec3f(0.);
        for(var i=0;i<4;i++) {
            let c=cell.x+i-1;
            var k:vec3f;
            if r<0 {k=2.*thread(tier,0,c)-thread(tier,1,c);}
            else if r>15 {k=2.*thread(tier,15,c)-thread(tier,14,c);}
            else {k=thread(tier,r,c);}
            line+=wx[i]*k;
            along+=sx[i]*k;
        }
        p+=wy[j]*line; pu+=wy[j]*along*11.; pv+=sy[j]*line*15.;
    }
    // A sine that swallows this much cloth, up to the depth where the sides of
    // a pleat touch. What is left over lies double and darkens nothing: it
    // only makes the net denser.
    let wide=max(length(pu),.02);
    let slack=max(CLOTH/wide,1.);
    let side=f32(tier);
    let lean=.22*sin(7.1*at.x+2.+4.*side)+.10*sin(19.*at.x+5.*at.y);
    let phase=6.28318*(PLEATS*at.x+lean)+.9*sin(3.*at.y+9.*at.x+side);
    let turn=vec2f(6.28318*(PLEATS+1.56*cos(7.1*at.x+2.+4.*side))+8.1*cos(3.*at.y+9.*at.x+side),
        2.7*cos(3.*at.y+9.*at.x+side));
    let wave=wide/PLEATS;
    let depth=min(min(.318*wave*sqrt(slack-1.),.62*wave),.018)*(.72+.28*sin(4.3*at.x+6.*at.y+side));
    let cr0=cross(pv,pu);
    let out=cr0*inverseSqrt(max(1e-12,dot(cr0,cr0)));
    let height=sin(phase)+.32*sin(2.*phase+1.3+4.*at.y);
    let rise=cos(phase)+.64*cos(2.*phase+1.3+4.*at.y);
    // They stand out from her back, and start in her hair.
    let tucked=1.-smoothstep(0.,.11,at.y);
    p+=out*(depth*(height*(1.-.7*tucked)-1.1*smoothstep(0.,.15,at.y))+.020*tucked);
    pu+=out*depth*rise*turn.x;
    pv+=out*depth*rise*turn.y;
    let dw=depth/wave;
    let taken=1.+4.*(dw*dw)*2.4;
    let a=2.*at.x-1.;
    let length=select(1.30,.66,tier==1)*(1.-.24*a*a*a*a);
    let axis=(skin[4]*vec4f(0.,1.32,0.,1.)).xyz;
    let cr1=cross(pv,pu);
    let n_out=cr1*inverseSqrt(max(1e-12,dot(cr1,cr1)));
    return Varying(f.vp*vec4f(p,1.),p,n_out,at,vec4f(1.),vec4f(axis.x,min(p.y,axis.y),axis.z,0.),
        vec3f(at.x*CLOTH,pow(max(at.y,0.),1.35)*length,length),max(1.,slack/taken),out);
}
// Rays light the surface under a pixel, and the net itself is not in the depth
// buffer. Borrow from what it lies on, or from her back where it hangs free.
fn beneath(clip:vec4f,back:vec3f)->vec4f {
    if f.mood.z<=0. {return clip;}
    let size=vec2f(textureDimensions(traced));
    let z=1./clip.w;
    let under=textureLoad(traced,vec2i(clip.xy*.5),1,0).z;
    if under>z-.02 && under<z+.35 {return vec4f(clip.xyz,1./max(under,1e-4));}
    let q=f.vp*vec4f(back,1.);
    let qw=select(min(q.w,-1e-4),max(q.w,1e-4),q.w>=0.);
    let place=clamp((q.xy/qw*vec2f(.5,-.5)+.5)*size,vec2f(1.),size-2.);
    let there=textureLoad(traced,vec2i(place),1,0).z;
    if abs(there-q.w)<.5 {return vec4f(place*2.,clip.z,1./max(there,1e-4));}
    return vec4f(clip.xyz,1./max(under,1e-4));
}
@fragment fn tullePixel(v:Varying)->@location(0) vec4f {
    let q=v.local.xy/.0021;
    let pixel=max(length(dpdx(q)),length(dpdy(q)));
    let edge=min(min(v.local.x,CLOTH-v.local.x),v.local.z-v.local.y);
    let rim=fwidth(edge);
    if clipped(v.p) {discard;}
    let view=normalize(f.eye_time.xyz-v.p);
    var n=normalize(v.n);
    if dot(n,view)<0. {n=-n;}
    // Light passes a slanted net through more thread. From the side it meets
    // every pleat in turn, and the net still shows her hair and the room. Only
    // at the comb is it gathered too close for that.
    let open=smoothstep(.05,.60,abs(dot(normalize(v.intrinsic),view)));
    let gathered=1.-smoothstep(.02,.14,v.uv.y);
    var net=.18*v.satin/max(mix(.45,.13,open),abs(dot(n,view)))*mix(mix(.10,.40,gathered),1.,open);
    // Within arm's length the net itself shows: hexagons two millimetres wide.
    let near=1.-smoothstep(.25,.7,pixel);
    if near>0. {
        let axes=vec3f(q.x,.5*q.x+.866*q.y,.5*q.x-.866*q.y);
        let ridge=abs(fract(axes)-.5);
        let hole=min(ridge.x,min(ridge.y,ridge.z));
        net*=mix(1.,3.*(1.-smoothstep(.05,.13+pixel,hole))+.25,near);
    }
    // One layer falls to the hem, where the gathers above have opened out.
    net*=1.-.6*smoothstep(.55,1.,v.uv.y);
    var cover=1.-exp(-net);
    // A narrow satin ribbon binds the cut edge.
    cover=max(cover,.45*(1.-smoothstep(.003,.0045+rim,edge))*saturate(.007/max(rim,.0001)));
    var lit=v;
    lit.clip=beneath(v.clip,v.params.xyz);
    lit.params=vec4f(.72,0.,0.,24.);
    lit.intrinsic=vec3f(0.);
    let pigment=vec3f(.95,.94,.92);
    // Round threads run every way in a net, so it takes light from all around
    // even where the cloth turns away.
    n=normalize(n+.45*view);
    var light=radiance(lit,n,pigment,true,false);
    // A lamp behind it comes through.
    let ray=traced_light(lit.clip);
    let through=select(energy(volume_uv(v.p-.4*view)).rgb*f.weather.x,received(ray.light,-n),ray.share>0.);
    light+=.55*pigment*through;
    // White net on a white gown must not look like a shadow on it.
    light*=1.3;
    return vec4f(light,cover);
}
