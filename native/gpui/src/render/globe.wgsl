// The shape of a floating body of water, for the solver and for the picture.
// A net of points covers it, ROUND of them on each circle of latitude.
const ROUND:u32=48u;
const CIRCLES:u32=25u;
const GLOBE:u32=ROUND*CIRCLES;
fn toward(k:u32)->vec3f {
    let a=f32(k%ROUND)/f32(ROUND)*6.2831853;
    let b=f32(k/ROUND)/f32(CIRCLES-1u)*3.1415927;
    return vec3f(sin(b)*cos(a),cos(b),sin(b)*sin(a));
}
fn nearest(o:vec3f)->u32 {
    let a=atan2(o.z,o.x)/6.2831853;
    return u32(round((a+1.)*f32(ROUND)))%ROUND+u32(round(acos(clamp(o.y,-1.,1.))/3.1415927*f32(CIRCLES-1u)))*ROUND;
}
// Its radius over that of a ball. It never stops ringing from being poured.
fn ring(o:vec3f,which:u32,age:f32)->f32 {
    let beat=f32(which)*1.7;
    return 1.+.17*cos(age*2.3+beat)*(1.5*o.y*o.y-.5)+.26*sin(age*3.1+beat)*o.x*o.z
        +.05*sin(age*4.7+beat+7.*o.y+5.*o.x)+.016*sin(age*7.9+beat+13.*o.z-9.*o.y);
}
