// Incoming light as a brightness that varies with direction, and one tint.
// Smooth it like a colour, and light any normal with it afterwards.
struct Harmonics { shape:vec4f, tint:vec2f }
fn harmonic(c:vec3f,toward:vec3f)->Harmonics {
    let co=c.r-c.b;
    let t=c.b+co*.5;
    let cg=c.g-t;
    let y=max(0.,t+cg*.5);
    return Harmonics(vec4f(.488603*toward,.282095)*y,vec2f(co,cg));
}
fn received(h:Harmonics,n:vec3f)->vec3f {
    let y=max(0.,2.*(1.023326*dot(h.shape.xyz,n)+.886226*h.shape.w));
    let tint=h.tint*(y*.282095/(h.shape.w+1e-6));
    let t=y-tint.y*.5;
    let g=tint.y+t;
    let b=t-tint.x*.5;
    return max(vec3f(0.),vec3f(b+tint.x,g,b));
}
