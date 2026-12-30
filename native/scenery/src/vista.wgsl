// Distant facades. Filter sash bars and courses of stone to projected size.
// The same building is lit consistently in the main and reflected views.
fn hillside(local:vec3f, n:vec3f, base:vec3f, dims:vec2f, seed:f32,
            distance_m:f32, pixel_m:f32, snow:f32)->vec3f {
    let moon=normalize(vec3f(-.15,.41,1.));
    let bounce=max(dot(n,moon),0.);
    var lit=base*(vec3f(.092,.092,.21)+vec3f(.41,.233,.145)*bounce)
        +vec3f(.003,.003,.013);
    if dims.y>0. && abs(n.y)<.4 {
        let side=abs(local.x)>abs(local.z);
        let u=select(local.x,local.z,side);
        let bays=(vec2f(u,local.y)+.5)*dims;
        let cell=floor(bays);
        let room=fract(bays)-.5;
        let id=cell+seed*vec2f(473.,-223.)+select(0.,55.,side);
        let family=grain(id);
        let shutters=grain(id+vec2f(41.,5.));
        let warm=mix(vec3f(1.0,.331,.127),vec3f(1.,.62,.275),grain(id-123.));
        let lamp=select(warm,vec3f(.31,.62,.94),family>.924);
        let aa=clamp(pixel_m*.29,.009,.144);
        let arch=max(0.,room.y-.109);
        let frame=vec2f(abs(room.x)+arch*arch*2.,abs(room.y));
        let openings=1.-smoothstep(-aa,aa,max(frame.x-.21,frame.y-.266));
        let sill=1.-smoothstep(.019,.045+aa,abs(room.y+.29));
        let lintel=1.-smoothstep(.02,.036+aa,abs(room.y-.31));
        let grout=1.-smoothstep(.482-aa,.5,abs(room.y));
        let moulding=1.-smoothstep(.28,.34+aa,abs(room.x));
        let bars=smoothstep(.008-aa,.027+aa,abs(room.x)) *
            smoothstep(.005-aa,.021+aa,abs(room.y-.094));
        let glass=(1.-smoothstep(.34,.54,shutters))*smoothstep(-.5,.09,room.x+family*.63);
        let lamps=lamp*(.096+1.1*shutters+.32*family)*glass;
        let walls=lit*(.78+.18*grout+.62*sill*moulding-.58*lintel*moulding);
        let pool=exp(-12.*dot(room,room))*(1.-openings*.85);
        lit=mix(walls,lamps*(.18+.82*bars)+lit*.155,openings)+lamps*pool*.12;
    } else {
        let rim=smoothstep(.24,.81,n.y);
        lit+=rim*(vec3f(.023,.019,.044)+snow*vec3f(.093,.088,.139));
    }
    let veil=1.-exp(-max(0.,distance_m-23.)*.0125);
    return mix(lit,vec3f(.043,.027,.086),veil);
}
