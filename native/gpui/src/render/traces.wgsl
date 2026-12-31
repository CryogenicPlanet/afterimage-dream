// Shoe prints. The game files the last few dozen under half-metre squares, so
// that a pixel looks at four of them at most.
struct Footfall { at:vec4f, way:vec4f }
struct Gust { at:vec4f, way:vec4f }
struct Traces { squares:array<vec4u,64>, prints:array<Footfall,128>, legs:vec4f, scorches:array<vec4f,6>, gusts:array<Gust,8>, slosh:Gust }
@group(0) @binding(21) var<uniform> traces:Traces;

// `edge` is the distance to the outline of the nearest sole, negative under it,
// and `out` points away from it. A place that nobody stepped on is a metre off.
struct Trace { edge:f32, out:vec2f, toes:vec2f, weight:f32, wet:f32, age:f32 }

fn trodden(p:vec3f,pixel:f32)->Trace {
    var t=Trace(1.,vec2f(0.),vec2f(0.),0.,0.,0.);
    if pixel>.05 {return t;}
    let square=vec2u(vec2i(floor(p.xz*2.))&vec2i(15));
    var ids=traces.squares[square.x/4u+square.y*4u][square.x%4u];
    for(;ids!=0u;ids>>=8u) {
        let print=traces.prints[(ids&255u)-1u];
        let d=p-print.at.xyz;
        if abs(d.y)>.09 {continue;}
        let toes=print.way.xy;
        let across=vec2f(-toes.y,toes.x)*sign(print.at.w);
        // Outwards from the big toe, and forwards from the ball of the foot.
        var q=vec2f(dot(d.xz,across),dot(d.xz,toes));
        let fore=q.y-.018;
        q.x+=.9*fore*fore;
        let tip=vec2f(q.x,sign(fore)*max(abs(fore)-.062,0.));
        let sole=length(tip)-.046+.012*smoothstep(-.01,-.09,fore);
        let block=vec2f(q.x,q.y+.165);
        let corner=sign(block)*max(abs(block)-vec2f(.014,.018),vec2f(0.));
        let heel=length(corner)-.020;
        let edge=min(sole,heel);
        // The newest print wins, unless it only just reaches here.
        if edge>=t.edge || t.edge<.004 {continue;}
        let out=select(corner,tip,sole<heel)/max(.0001,length(select(corner,tip,sole<heel)));
        t=Trace(edge,across*out.x+toes*out.y,toes,abs(print.at.w),print.way.z,print.way.w);
    }
    t.edge=mix(t.edge,1.,smoothstep(.02,.05,pixel));
    return t;
}
// Stems lean away from the legs that wade through them, and swing back after.
fn parted(p:vec3f)->vec3f {
    let off=p.xz-traces.legs.xz;
    let h=p.y-traces.legs.y;
    let r=max(.02,length(off));
    let push=traces.legs.w*(1.-smoothstep(.10,.60,r))*smoothstep(.02,.45,h)*(1.-smoothstep(1.1,1.5,h));
    return p+push*vec3f(.34*off.x/r,-.16,.34*off.y/r);
}
// Which way moving air pushes here, in metres a second.
fn draught(p:vec3f)->vec3f {
    var push=vec3f(0.);
    for(var i=0u;i<8u;i++) {
        let gust=traces.gusts[i];
        if gust.at.w<=0. {break;}
        let d=p-gust.at.xyz;
        let r=dot(d,d)/(gust.at.w*gust.at.w);
        if r<1. {push+=(gust.way.xyz+gust.way.w*d/max(.05,length(d)))*(1.-r)*(1.-r);}
    }
    return push;
}
// A blast blew out the candles this far around it. See SNUFFED in traces.rs.
fn snuffed(p:vec3f)->bool {
    for(var i=0u;i<6u;i++) {
        let mark=traces.scorches[i];
        if mark.w<=0. {break;}
        if distance(p,mark.xyz)<3.*mark.w {return true;}
    }
    return false;
}
// A candle flame leans with the air and gutters in it. `up` runs from the wick
// to the tip.
fn guttered(p:vec3f,up:f32,t:f32)->vec3f {
    if snuffed(p) {return p-vec3f(0.,.05*up,0.);}
    let push=draught(p);
    let speed=length(push);
    if speed<.02 {return p;}
    let flutter=.75+.25*sin(29.*t+p.x*13.)*sin(17.*t+p.z*11.);
    let lean=push/speed*(.030*(1.-exp(-.55*speed))*flutter*pow(up,1.4));
    return p+lean-vec3f(0.,.5*length(lean),0.);
}
// Loose petals lie where shoes and blasts left them, and moving air lifts them.
fn strewn(p:vec3f,at:vec3f,t:f32)->vec3f {
    var by=vec3f(0.);
    let seed=grain(at.xz*913.);
    let tread=trodden(at,0.);
    if tread.edge<.05 {
        let aside=tread.out*(.05-tread.edge)*(.7+.9*seed)+tread.toes*(.11*seed);
        by+=vec3f(aside.x,0.,aside.y);
    }
    for(var i=0u;i<6u;i++) {
        let mark=traces.scorches[i];
        if mark.w<=0. {break;}
        let d=at-mark.xyz;
        let r=max(.01,length(d.xz));
        let swept=2.6*mark.w*(.7+.5*seed);
        if r<swept && abs(d.y)<swept {by+=vec3f(d.x,0.,d.z)*((swept-r)*.8/r);}
    }
    let push=draught(at);
    let speed=min(length(push),7.);
    if speed>.02 {
        let hop=abs(sin(8.*t+40.*seed));
        by+=push*(.010*hop)+vec3f(0.,.009*speed*hop*seed,0.);
    }
    return p+by;
}
// Hung glass shivers for as long as the air is moving.
fn rattled(p:vec3f,local:vec3f,t:f32)->vec3f {
    let speed=length(draught(p));
    if speed<.05 {return p;}
    let drop=floor(local*11.);
    let phase=6.28*vec2f(grain(drop.xz+drop.y),grain(drop.zx-drop.y+5.));
    return p+min(.011,.0035*speed)*vec3f(sin(31.*t+phase.x),0.,sin(27.*t+phase.y));
}
// Wine swings in its glass when somebody runs into the table. Eight glasses
// stand in a ring on a laid table, and one that has been moved stands alone.
fn sloshed(p:vec3f,local:vec3f,m:mat4x4f)->vec3f {
    let table=traces.slosh.at;
    if distance(p.xz,table.xz)>table.w || abs(p.y-table.y)>.3 {return p;}
    var middle=vec3f(0.);
    if length(local.xz)>.2 {
        let turn=round((atan2(local.x,local.z)+.2382)/.7854)*.7854-.2382;
        middle=vec3f(.7204*sin(turn),.78,.7204*cos(turn));
    }
    let off=local-middle;
    let rise=dot((m*vec4f(off.x,0.,off.z,0.)).xz,traces.slosh.way.xy);
    return p+vec3f(0.,rise*smoothstep(.105,.136,off.y),0.);
}
// Soot flies out in a ragged star and blackens the faces that it meets.
fn soot(p:vec3f,n:vec3f)->f32 {
    var dark=0.;
    for(var i=0u;i<6u;i++) {
        let mark=traces.scorches[i];
        if mark.w<=0. {break;}
        let d=p-mark.xyz;
        let far=length(d);
        if far>1.15*mark.w {continue;}
        let ray=d/max(.001,far);
        let star=fibres(ray.xz*5.3+ray.y*vec2f(3.1,1.7)+mark.xz);
        let cloud=fibres(p.xz*3.1+p.y*vec2f(2.3,1.9));
        let fines=fibres(p.xz*17.+p.y*vec2f(9.,13.));
        let reach=.22+.85*star*star+.34*(cloud-.4)+.10*(fines-.5);
        let facing=saturate(.80-.7*dot(n,ray));
        dark=max(dark,(1.-smoothstep(.45*reach,reach,far/mark.w))*facing);
    }
    return .95*dark;
}
// A wet print dries from its edge inwards, and the last of it breaks up.
fn wet_print(t:Trace,p:vec3f,pixel:f32)->f32 {
    if t.wet<=0. || t.edge>.03 {return 0.;}
    let ragged=.010*(fibres(p.xz*47.)-.5)+.022*(1.-saturate(t.wet*1.5))*fibres(p.xz*13.);
    let aa=max(pixel,.0012);
    return smoothstep(aa,-aa,t.edge+ragged+.020*(1.-saturate(t.wet*1.3)))*saturate(t.wet*2.4);
}
// What falling snow has left of a print. The wind levels it slowly by itself.
fn unfilled(t:Trace)->f32 {
    return exp(-t.age*(.006+.028*f.storm[2].w));
}
// Soft ground gives way under the sole and rises in a rim around it. `slope`
// tilts the surface, `floor` is the pressed part and `rim` the raised one.
struct Dent { slope:vec2f, floor:f32, rim:f32 }
fn dent(t:Trace,wall:f32,pixel:f32)->Dent {
    if t.edge>.5 {return Dent(vec2f(0.),0.,0.);}
    let w=max(wall,.7*pixel);
    let x=(t.edge+.3*w)/w;
    let lip=(t.edge-1.6*w)/w;
    let rim=exp(-lip*lip);
    // The wall falls inwards, the rim falls both ways.
    let steep=exp(-x*x)*1.6-.8*lip*rim;
    return Dent(-t.out*steep*min(1.4,.6+.5*t.weight),1.-smoothstep(-w,.4*w,t.edge),rim);
}
