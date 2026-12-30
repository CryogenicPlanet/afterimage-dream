// Same bearing and half-angle convention as vista::Bend. Always pass the
// original position, after local motion and before the spatial transform.
fn bendHalf(d:f32)->vec2f {
    if d>=f.hinge.y {return f.hinge.zw;}
    let a=.5*d*f.bend.z;
    return vec2f(sin(a),cos(a));
}
// Height and reciprocal derivative on the inside of the turn.
fn bendProfile(y:f32)->vec2f {
    let t=f.bend.z*y-.7;
    if t<=0. {return vec2f(y,1.);}
    let root=sqrt(1.+16.*t);
    let scale=.5*(1.+root);
    return vec2f((.7+t/(scale*scale))/f.bend.z,root*scale*scale);
}
fn bendPoint(original:vec3f)->vec3f {
    if f.bend.z==0. {return original;}
    let d=dot(original.xz,f.bend.xy)-f.hinge.x;
    let y=bendProfile(original.y).x;
    if d<=0. {return vec3f(original.x,y,original.z);}
    let h=bendHalf(d);
    let tangent=vec2f(1.-2.*h.x*h.x,2.*h.x*h.y);
    let arc=h.yx*(2.*h.x/f.bend.z);
    let q=arc+tangent*max(0.,d-f.hinge.y)+vec2f(-tangent.y,tangent.x)*y;
    let xz=original.xz+f.bend.xy*(q.x-d);
    return vec3f(xz.x,q.y,xz.y);
}
fn bendDirection(dir:vec3f,original:vec3f)->vec3f {
    let d=dot(original.xz,f.bend.xy)-f.hinge.x;
    if f.bend.z==0. || d<=0. {return dir;}
    let h=bendHalf(d);
    let s=2.*h.x*h.y;
    let c=1.-2.*h.x*h.x;
    let along=dot(dir.xz,f.bend.xy);
    let xz=dir.xz+f.bend.xy*((c-1.)*along-s*dir.y);
    return vec3f(xz.x,s*along+c*dir.y,xz.y);
}
// Apply the inverse transpose before normalising. The two stretch factors
// are the length of the parallel arc and the local height derivative.
fn bendNormal(n:vec3f,original:vec3f)->vec3f {
    if f.bend.z==0. {return n;}
    let d=dot(original.xz,f.bend.xy)-f.hinge.x;
    var v=n;
    let profile=bendProfile(original.y);
    v.y*=profile.y;
    if d>0. && d<f.hinge.y {
        let stretch=1.-f.bend.z*profile.x;
        v+=vec3f(f.bend.x,0.,f.bend.y)*((1./stretch-1.)*dot(n.xz,f.bend.xy));
    }
    return bendDirection(v,original);
}
