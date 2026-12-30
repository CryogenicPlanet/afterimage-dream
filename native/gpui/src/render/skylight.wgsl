// Bake a continuous 360 degree, linear HDR panorama once at startup.
// The same sky is visible through the windows, in polished cars and in water.
// The projection reserves most texels for the band around the horizon.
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
@fragment fn expose(q:Dome)->@location(0) vec4f {
    let phi=(q.uv.x-.5)*tau;
    let across=vec2f(sin(phi),-cos(phi));
    let y=q.uv.y*1.32-.32;
    let d=vec3f(across.x*sqrt(max(1.-y*y,0.)),y,across.y*sqrt(max(1.-y*y,0.)));
    let source=normalize(vec3f(.14,.247,-1.));
    let sun=distance(d,source);
    let lilac=.5+.5*across.x;
    let band=exp(-9.7*abs(y-.118));
    let low=mix(vec3f(.076,.027,.13),vec3f(.183,.033,.112),lilac);
    var col=mix(low,vec3f(.0032,.0064,.037),smoothstep(.05,.58,y));
    col+=vec3f(.236,.061,.054)*band;
    col+=vec3f(1.,.359,.22)*(.33/(1.+sun*sun*26.)) * (1.-smoothstep(.28,.91,y));
    if y>.10 {
        // Light grazes the undersides of lenticular clouds.
        let haze=vec2f(d.x,d.z)/(.088+y);
        let wide=fbm(haze*2.28);
        let clouds=fbm(haze*vec2f(3.11,5.74)+wide*1.43);
        let amount=smoothstep(.42,.7,clouds*.57+wide*.43);
        let light=vec3f(.29,.099,.127)*exp(-sun*1.85)+vec3f(.030,.022,.074);
        let cloud=light*(.25+1.35*smoothstep(.37,.615,wide));
        col=mix(col,cloud,amount*.75);
        col+=vec3f(.225,.051,.044)*amount*(1.-amount)*band;
        let s=vec2f(atan2(d.x,-d.z),asin(y))*264.;
        let seed=rand(floor(s));
        let pixel=fract(s)-vec2f(rand(floor(s)+1.),rand(floor(s)+4.))*.72-.14;
        let spark=exp(-25.*dot(pixel,pixel))*smoothstep(.994,1.,seed);
        col+=vec3f(.65,.82,1.16)*spark*(1.-amount)*smoothstep(.15,.52,y);
        let craters=fbm(d.xy*96.);
        col+=vec3f(1.,.81,.677)*(1.-smoothstep(.0196,.0214,sun))*(1.12+1.5*craters);
        col+=vec3f(1.,.53,.31)*.25/(1.+sun*sun*574.);
    }
    if y<.405 {
        // Successive valleys. March the relief from front to back so peaks
        // mask their own foothills. Higher ridges scatter more warm light.
        var terrain=vec3f(0.);
        var hit=false;
        let horizon=fbm(across*5.44+61.);
        let plateau=fbm(across*1.09+173.);
        let peak=.047+.22*(.7*horizon+.30*plateau);
        for (var i=0;i<89;i++) {
            let t=f32(i)/88.;
            let site=across*(2.63+6.21*t);
            let hills=noise(site+vec2f(1.57,5.21));
            let belt=.018+peak*t+.116*(hills-.63);
            if y>belt+.073 {continue;}
            let cuts=slope(site*.93+13.115,18.92);
            let altitude=belt+.068*(cuts-.37);
            if altitude<y {continue;}
            let side=vec2f(-across.y,across.x)*.015;
            let lateral=slope(site*.93+13.115+side,18.92);
            let form=saturate(.41+(cuts-lateral)*3.8);
            let snow=smoothstep(.121,.25,y+.075*cuts-.025*hills);
            let crag=fbm(d.xy*vec2f(71.,37.)+vec2f(d.z*47.,0.));
            let rock=vec3f(.005,.0056,.023)+vec3f(.016,.012,.049)*form*(.32+.9*crag);
            let glaze=mix(vec3f(.04,.042,.116),vec3f(.58,.29,.34),form*form)*(.32+.68*crag);
            let face=mix(rock,glaze,snow*smoothstep(.25,.62,crag+.34*form));
            let mist=vec3f(.144,.039,.139)*(.34+.48*band);
            let scattering=1.-exp(-.93*t);
            terrain=mix(face,mist,scattering*.86);
            terrain+=vec3f(.103,.032,.04)*exp(-2.27*sun)*(.24+.76*form)*t;

            hit=true;
            break;
        }
        if hit {
            let valley=exp(-abs(y-.032)*17.)*fbm(8.5*across+vec2f(0.,y*12.));
            let fields=fbm(across*8.4+vec2f(1.,y*21.));
            let dust=rand(vec2f(phi*3521.,y*6431.));
            let windows=smoothstep(.994,1.,dust)*smoothstep(.44,.64,fields)*valley;
            col=terrain+valley*vec3f(.029,.011,.065)+vec3f(2.8,1.19,.38)*windows;
            // Close tree line along the water. At this distance clustered
            // needles become one dense irregular edge.
            let forest=-.049+.093*fbm(across*5.6)+.013*noise(across*417.);
            if y<forest {
                let trees=fbm(vec2f(phi*269.,y*17.));
                col=mix(col,vec3f(.002,.005,.018)*(.39+1.27*trees),.80);
                col+=vec3f(.31,.13,.074)*windows;
            }
        }
    }
    return vec4f(col,1.);
}
