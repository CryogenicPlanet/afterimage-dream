// A world-space burn cell. Pass the front of a 1.6 x 1.7 x 1.6 box, in
// cell-local coordinates, and the local ray towards the viewer. Empty
// space is transparent. Identity fixes the noise field while the player moves.
fn ember_hash(v:vec3f)->f32 {
    var q=fract(v*.1031);
    q+=dot(q,q.zyx+33.33);
    return fract((q.x+q.z)*q.y);
}
fn ember_noise(p:vec3f)->f32{
    let c=floor(p);
    let f=fract(p);
    let u=f*f*(3.-2.*f);
    let a=mix(ember_hash(c),ember_hash(c+vec3f(1,0,0)),u.x);
    let b=mix(ember_hash(c+vec3f(0,1,0)),ember_hash(c+vec3f(1,1,0)),u.x);
    let d=mix(ember_hash(c+vec3f(0,0,1)),ember_hash(c+vec3f(1,0,1)),u.x);
    let e=mix(ember_hash(c+vec3f(0,1,1)),ember_hash(c+1.),u.x);
    return mix(mix(a,b,u.y),mix(d,e,u.y),u.z);
}
fn march_flame(front:vec3f,towards_eye:vec3f,clock:f32,identity:vec3f,steps:i32)->vec4f{
    let lower=vec3f(-.8,0.,-.8);
    let upper=vec3f(.8,1.7,.8);
    let ray=-normalize(towards_eye);
    let end=(select(lower,upper,ray>vec3f(0.))-front)/select(vec3f(1.e-7),ray,abs(ray)>vec3f(1.e-7));
    let span=clamp(min(end.x,min(end.y,end.z)),0.,2.5);
    let stride=span/f32(steps);
    let time=clock*1.21;
    var intensity=vec3f(0.);
    var through=1.;
    let phase=ember_hash(identity+vec3f(1.9,7.2,2.1));
    let jitter=.08+.84*ember_hash(floor(front*913.));
    let wind=vec2f(sin(time*1.91+phase*5.),cos(time*1.17+phase*3.));
    for (var i=0;i<steps;i++){
        let p=front+ray*((f32(i)+jitter)*stride);
        let y=p.y;
        let fade=smoothstep(.0,.048,y)*(1.-smoothstep(1.14,1.66,y));
        let q=p.xz-wind*(.09*y);
        let radius=length(q);
        if radius>.738||fade<.002{continue;}
        let center=1.-smoothstep(.235,.737,radius);
        let stream=vec3f(q.x*3.44,y*1.98-time*2.47,q.y*3.44)+identity;
        let curl=ember_noise(stream);
        let k=vec2f(curl-.5,ember_noise(stream+vec3f(41.,0.,24.))-.5);
        let fuel=length(q+k*(.18+.326*y));
        let tongues=ember_noise(vec3f(q.x*7.8+k.x,y*2.57-3.21*time,q.y*7.8+k.y)+identity*.7);
        let detail=ember_noise(stream*4.22+curl*2.1);
        let updraft=.812*curl+.88*tongues+.46*detail;
        let heat=updraft+.322-y*.951-fuel*1.92;
        let glow=smoothstep(.193,.361,heat);
        let temperature=saturate((heat-.19)*1.32-.075*y);
        let smoke=smoothstep(.52,1.01,y)*center*smoothstep(.41,.68,curl*.72+.28*detail);
        let density=fade*center*(glow*5.6+.58*smoke);
        let opacity=1.-exp(-density*stride);
        let light=mix(vec3f(.82,.018,.002),vec3f(3.84,.376,.011),smoothstep(.02,.71,temperature))+
            vec3f(1.66,2.61,.741)*pow(max(temperature,0.),4.);
        let blue=(1.-smoothstep(.02,.112,y))*(1.-temperature);
        let color=mix(vec3f(.082,.064,.078),light+vec3f(.04,.11,1.44)*blue,glow);
        intensity+=through*opacity*color;
        through*=1.-opacity;
        if through<.021{break;}
    }
    let alpha=1.-through;
    return vec4f(intensity/max(.002,alpha),alpha);
}
