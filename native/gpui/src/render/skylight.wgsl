// One seamless HDR data texture for the sky, water and polished surfaces.
// Bake terrain and cloud geometry once. sky.wgsl lights them at the current
// sun bearing, daylight, haze and palette without rebuilding the panorama.
const tau = 6.283185307;
struct Dome { @builtin(position) clip:vec4f,@location(0) uv:vec2f }
@vertex fn vault(@builtin(vertex_index) i:u32)->Dome{
    let p=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Dome(vec4f(p*2.-1.,0.,1.),vec2f(p.x,1.-p.y));
}
fn rand(p:vec2f)->f32 {
    var s=fract(vec3f(p.xyx)*vec3f(.1031,.1099,.1371));
    s+=dot(s,s.yzx+33.33);
    return fract((s.x+s.y)*s.z);
}
fn noise(p:vec2f)->f32 {
    let i=floor(p);let f=fract(p);let t=f*f*(3.-2.*f);
    return mix(mix(rand(i),rand(i+vec2f(1,0)),t.x),mix(rand(i+vec2f(0,1)),rand(i+1.),t.x),t.y);
}
fn fbm(p:vec2f)->f32 {
    var u=p;
    var sum=0.;
    var gain=.50;
    for(var i=0;i<6;i++){
        sum+=noise(u)*gain;
        u=mat2x2f(1.595,-1.215,1.215,1.595)*u+46.7;
        gain*=.495;
    }
    return sum;
}
fn slope(xz:vec2f, phase:f32)->f32{
    var p=xz;
    var result=0.;
    var a=.55;
    var w=1.;
    for(var j=0;j<6;j++){
        let n=1.-abs(noise(p)*2.-1.);
        let r=n*n*w;
        result+=r*a;
        w=saturate(r*2.5);
        p=mat2x2f(1.748,-1.013,1.013,1.748)*p+phase;
        a*=.52;
    }
    return result;
}

// A shallow cloud deck seen in perspective. The curved horizon bounds the
// footprint of the lowest rays. Store density, two differences towards
// possible light sources and an independent high layer of windblown ice.
fn cloud_mass(p:vec2f)->f32 {
    let weather=fbm(p*1.43+vec2f(4.33,-23.21));
    let billows=fbm(p*5.9+weather*.79+vec2f(.41,.30));
    return .66*weather+.34*billows;
}
fn cloud_deck(across:vec2f,h:f32)->vec4f {
    let p=across*sqrt(max(0.,1.-h*h)/(.058+h*h));
    let mass=cloud_mass(p);
    let up=cloud_mass(p*.927);
    let side=cloud_mass(p+vec2f(-across.y,across.x)*.104);
    let cirrus=fbm(p*vec2f(4.5,9.8)+vec2f(-17.,3.07));
    return vec4f(mass,mass-up,mass-side,cirrus);
}
fn foothills(site:vec2f,t:f32,peak:f32)->f32 {
    return .018+peak*t+.116*(noise(site+vec2f(1.57,5.21))-.63);
}
fn rock_height(site:vec2f)->f32 {
    return .068*(slope(site*.93+13.115,18.92)-.37);
}
// Store the face's lateral slope, snow reflectance, optical depth and sky
// visibility. A negative reflectance marks an emissive valley window.
fn relief_map(across:vec2f,y:f32,pixel:vec2f)->vec4f {
    let clear=vec4f(0.,0.,0.,1.);
    if y>.38 {return clear;}
    if y<.06 {
        let forest=-.049+.093*fbm(across*5.6)+.013*noise(across*417.);
        if y<forest {
            let needles=noise(across*380.+y*7.);
            return vec4f(0.,0.,.02+.05*needles*smoothstep(-.08,.0,y),0.);
        }
    }
    let peak=.047+.22*(.7*fbm(across*5.44+61.)+.30*fbm(across*1.09+173.));
    // At any distance the base, hills and crags add less than .113.
    // Skip the entire near interval below this ray, including clear sky.
    let first=i32(max(0.,floor((y-.113)*88./peak)));
    for (var i=first;i<89;i++) {
        let t=f32(i)/88.;
        let site=across*(2.63+6.21*t);
        let belt=foothills(site,t,peak);
        // The six ridged octaves can add at most .052 to the envelope.
        if y>belt+.052 {continue;}
        if y>belt+rock_height(site) {continue;}

        // Resolve the first visible face inside the step. Sampling the step
        // itself stretches a single rock normal down the whole cliff.
        var lo=max(0.,t-1./88.);
        var hi=t;
        for(var j=0;j<4;j++){
            let mid=(lo+hi)*.5;
            let p=across*(2.63+6.21*mid);
            if y>foothills(p,mid,peak)+rock_height(p) {lo=mid;} else {hi=mid;}
        }
        let depth=.5*(lo+hi);
        let p=across*(2.63+6.21*depth);
        let delta=vec2f(-across.y,across.x)*.022;
        let left=foothills(p-delta,depth,peak)+rock_height(p-delta);
        let right=foothills(p+delta,depth,peak)+rock_height(p+delta);
        let tilt=(left-right)/.028;
        let normal=tilt*inverseSqrt(1.+tilt*tilt);
        // Snow catches on shelves, exposing the steep walls and gullies.
        let veins=fbm(p*9.5+vec2f(8.,-12.)*y);
        let snow=smoothstep(.094,.171,y+.108*(veins-.5)-.056*abs(normal));
        let albedo=(.047+.85*snow)*(.30+.85*smoothstep(.39,.63,veins));
        let valley=exp(-abs(y-.056)*24.)*fbm(across*8.5+vec2f(0.,y*12.));
        let plume=fbm(across*11.2+y*vec2f(28.,23.));
        let air=.04+depth*.82+valley*smoothstep(.32,.67,plume)*.31;
        let fields=fbm(across*8.4+vec2f(1.,y*21.));
        let lights=smoothstep(.993,1.,rand(pixel))*smoothstep(.37,.62,fields)
            *valley*(1.-smoothstep(.05,.095,y));
        return vec4f(normal,albedo-1.95*lights,saturate(air),0.);
    }
    return clear;
}
@fragment fn expose(q:Dome)->@location(0) vec4f {
    let phi=(q.uv.x-.5)*tau;
    let across=vec2f(sin(phi),-cos(phi));
    // The upper half resolves -.10 to .40 in ray height. The lower half
    // uses elevation angle so the overhead clouds converge at the pole.
    if q.uv.y>=.5 {
        return cloud_deck(across,sin((q.uv.y-.5)*tau*.5));
    }
    return relief_map(across,q.uv.y-.10,q.clip.xy);
}
