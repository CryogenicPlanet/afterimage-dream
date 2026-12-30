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
// Gradient noise bends the long fault lines. Ridged octaves cut the rock.
fn gradient(cell:vec2f,d:vec2f)->f32 {
    let g=abs(4.*fract(rand(cell)+vec2f(0.,.25))-2.)-1.;
    return dot(g,d);
}
fn perlin(p:vec2f)->f32 {
    let cell=floor(p);
    let f=fract(p);
    let t=f*f*f*(f*(f*6.-15.)+10.);
    let x=vec2f(1.,0.);
    let z=vec2f(0.,1.);
    return mix(mix(gradient(cell,f),gradient(cell+x,f-x),t.x),
               mix(gradient(cell+z,f-z),gradient(cell+1.,f-1.),t.x),t.y);
}
// Eight overlapping fault blocks, each with a shoulder and subsidiary
// summit. A wrapped block ID keeps both slopes continuous at the meridian.
fn massif(u:f32,across:vec2f)->f32 {
    let x=u*8.-.122+.106*(noise(across*5.9+23.1)-.5)+.123*perlin(across*4.35+16.7);
    var crest=0.;
    for(var j=-1;j<=1;j++){
        let block=floor(x)+f32(j);
        let id=vec2f(fract(block*.125)*8.,39.23);
        let offset=x-block-.23-.54*rand(id);
        let grade=.269+.187*rand(id+select(3.,8.,offset>0.));
        let height=.091+.128*rand(id+10.);
        let spur=select(-1.,1.,rand(id+18.)>.5)*(.18+.16*rand(id+11.));
        let saddle=.036+.062*rand(id+15.);
        crest=max(crest,height-saddle-.38*abs(offset+spur));
        let flank=abs(offset);
        let shoulder=flank*(.51+.49*smoothstep(.03,.25,flank));
        crest=max(crest,height-grade*shoulder);
    }
    let shoulders=fbm(across*6.3+16.4);
    return .053+.078*(shoulders-.5)+crest+.029*smoothstep(.026,.184,crest);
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
    return vec4f(saturate(mass),saturate(mass-up+.5),saturate(mass-side+.5),saturate(cirrus));
}
fn foothills(site:vec2f,t:f32,peak:vec2f)->f32 {
    let range=peak.x*t*(.36+.64*t);
    let spur=peak.y*max(0.,1.-2.84*abs(t-.56));
    let low=(1.-t)*(1.-t);
    let folds=(.111-.039*t*t)*(noise(site+vec2f(1.57,5.21))-.58);
    return .016-.085*low*low+max(range,spur)+folds;
}
fn rock_height(site:vec2f)->f32 {
    return .078*(slope(site*.93+13.115,18.92)-.38);
}
// Store the face's lateral slope, snow reflectance, optical depth and sky
// visibility. A negative reflectance marks an emissive valley window.
fn relief_map(across:vec2f,uv:vec2f,pixel:vec2f)->vec4f {
    let y=uv.y-.10;
    let clear=vec4f(0.,0.,0.,1.);
    if y>.38 {return clear;}
    if y<.06 {
        let forest=-.049+.093*fbm(across*5.6)+.013*noise(across*417.);
        if y<forest {
            let needles=noise(across*380.+y*7.);
            return vec4f(.5,.5,.02+.05*needles*smoothstep(-.08,.0,y),0.);
        }
    }
    // Separate the broad slope from the rock face. The same two
    // bearings give a rounded crest and its outward lateral normal.
    let side=vec2f(-across.y,across.x);
    let arc=.042;
    let west=massif(uv.x-arc/tau,across-side*arc);
    let east=massif(uv.x+arc/tau,across+side*arc);
    let crest=(west+east)*.5;
    let grade=(west-east)/(2.*arc);
    let foot=.038+.081*fbm(across*4.+29.);
    let peak=vec2f(crest,foot);
    let strike=1.3*perlin(across*2.3+7.);
    let toe=across*3.06+side*strike;
    let run=across*5.79-side*strike;
    // At every depth the base and crags add less than .122 to uplift.
    let first=select(0,i32(floor((y-.122)/crest*72.)),y>foot+.122);
    for (var i=first;i<=72;i++) {
        let t=f32(i)/72.;
        let site=toe+run*t;
        let belt=foothills(site,t,peak);
        // The six ridged octaves can add at most .059 to the envelope.
        if y>belt+.059 {continue;}
        if y>belt+rock_height(site) {continue;}

        // Resolve the first visible face inside the step. Sampling the step
        // itself stretches a single rock normal down the whole cliff.
        var lo=max(0.,t-1./72.);
        var hi=t;
        for(var j=0;j<4;j++){
            let mid=(lo+hi)*.5;
            let p=toe+run*mid;
            if y>foothills(p,mid,peak)+rock_height(p) {lo=mid;} else {hi=mid;}
        }
        let depth=.5*(lo+hi);
        let p=toe+run*depth;
        let delta=side*.025;
        let left=foothills(p-delta,depth,peak)+rock_height(p-delta);
        let right=foothills(p+delta,depth,peak)+rock_height(p+delta);
        let next=p+.003*run;
        let back=foothills(next,depth+.003,peak)+rock_height(next);
        let incline=(left-right)/.013+grade*smoothstep(.58,.96,depth);
        let rise=max(0.,back-y)/.004;
        let face=normalize(vec3f(incline,1.,rise));
        // Fresh snow collects on shelves and in chutes. Dry cliff walls
        // interrupt the snowline even high up under a cornice.
        let veins=fbm(p*11.2+vec2f(5.,-11.)*y);
        let bands=fbm(p*3.1+vec2f(19.,184.)*y);
        let cliff=1.-smoothstep(.42,.91,face.y);
        let snow=smoothstep(.106,.195,y+.128*(veins-.5)+.065*(bands-.5)-.079*cliff);
        let mantle=snow*(1.-.69*cliff);
        let albedo=(.043+1.01*mantle)*(.47+.60*smoothstep(.25,.67,veins)+.64*(bands-.5));
        let valley=exp(-abs(y-.051)*25.)*fbm(across*8.5+vec2f(0.,y*12.));
        let plume=fbm(across*11.2+y*vec2f(28.,23.));
        let shelves=.17*smoothstep(.36,.44,depth)+.23*smoothstep(.64,.76,depth);
        let air=.037+depth*.49+shelves+valley*smoothstep(.32,.67,plume)*.24;
        let fields=fbm(across*8.4+vec2f(1.,y*21.));
        let lights=smoothstep(.993,1.,rand(pixel))*smoothstep(.37,.62,fields)
            *valley*(1.-smoothstep(.05,.095,y));
        return vec4f(
            saturate(face.x*.5+.5),
            saturate((albedo-1.95*lights+2.)*.25),
            saturate(air),
            0.,
        );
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
    return relief_map(across,q.uv,q.clip.xy);
}
