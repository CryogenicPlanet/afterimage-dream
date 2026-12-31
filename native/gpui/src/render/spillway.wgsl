// Distances and ballistic time are measured before the city bends. With
// constant hydraulic head, exit speed scales as sqrt(g), as does f.screen.w.
struct Spill {
    @builtin(position) clip:vec4f,
    @location(0) p:vec3f,
    @location(1) axis:vec3f,
    @location(2) n:vec3f,
    @location(3) uv:vec2f,
    @location(4) data:vec4f, // progress, coverage, seed, width
    @location(5) @interpolate(flat) layer:u32,
    @location(6) @interpolate(flat) current:vec2f,
}
@vertex fn spillVertex(@location(0) pos:vec3f, @location(1) salt:vec3f,
        @location(2) wash:vec2f, @location(3) info:vec4f,
        @location(5) c0:vec4f, @location(6) c1:vec4f, @location(7) c2:vec4f,
        @location(8) c3:vec4f, @location(9) pool:vec4f, @location(10) jet:vec4f)->Spill {
    let kind=u32(pos.x);
    if kind==0u {
        // Retain the exact displaced vertices of the corresponding river
        // primitive. A two-ULP bias keeps depth ties stable at grazing angles.
        var p=vec3f(pos.y,salt.y,pos.z);
        p.y+=riverSwell(p.xz).z*smoothstep(.02,.51,salt.x);
        let world=bendPoint(p);
        var clip=f.vp*vec4f(world,1.);
        clip.z-=.00000012*clip.w;
        let up=normalize(bendNormal(vec3f(0.,1.,0.),p));
        return Spill(clip,world,vec3f(0.),up,wash,vec4f(0.,salt.x,salt.z,info.z),0u,info.xy);
    }
    let width=jet.x;
    let duration=jet.y;
    let speed=jet.z;
    let seed=jet.w;
    let clock=f.screen.w;
    let local=mat3x3f(c0.xyz,c1.xyz,c2.xyz);
    let lip=c3.xyz;
    let hit=lip+local*vec3f(0.,-4.905*duration*duration,speed*duration);
    let random=fract(salt+vec3f(4.31,9.12,1.33)*seed);
    let q=pos.yz*2.-1.;
    var uv=q;
    var data=vec4f(0.,1.,seed,width);
    var normal=c1.xyz;
    var p=hit;
    var radius=0.;
    var streak=vec3f(0.);
    if kind<=2u {
        // A rounded, closed cross section thins in inverse proportion
        // to velocity. The packed rows at the top run inside the throat.
        let angle=6.2831853*pos.y;
        var lane=cos(angle);
        var side=sin(angle);
        if kind==2u {
            lane=1.93*(random.x-.5)+.039*q.x;
            side=2.8*random.y-1.4;
        }
        let progress=max(0.,(pos.z-.125)*1.19);
        let time=progress*duration;
        let travel=time+min(0.,pos.z*8.-1.)*.308/speed;
        let born=travel-clock+seed*13.;
        let twist=sin(7.1*lane+born*14.6)+.52*sin(19.1*lane-22.1*born);
        let curl=sin(17.1*lane+16.4*born)+.31*cos(39.*born-32.*lane);
        let v=speed*(1.+.045*twist+select(0.,.36*(random.y-.5),kind==2u));
        let velocity=vec2f(v,9.81*time);
        let flank=normalize(velocity);
        let compression=1.-.17*progress;
        let thick=.048*flank.x*(1.+.13*curl)/compression;
        let x=lane*width*.5*compression+progress*(.014*twist+.009*curl);
        let offset=side*thick+progress*(.019*curl+.016*twist);
        let arc=vec2f(-4.905*time*time,travel*v)+offset*flank;
        p=lip+local*vec3f(x,arc);
        let face=select(side,select(-1.,1.,side>=0.),kind==2u);
        normal=local*normalize(vec3f(.16*lane,flank*face));
        uv=vec2f(lane,travel);
        data.x=progress;
        data.y=select(side,q.x,kind==2u);
        if kind==2u {data.z+=random.z;}
    } else {
        // Rebound velocities are a fraction of the actual impact speed.
        let a=6.2831853*random.z;
        let radial=vec2f(cos(a),sin(a));
        let x=width*(random.x-.5)*.91;
        let phase=fract(random.y*8.93+random.x*3.01);
        let rr=fract(random.z*7.22+random.y*5.77);
        let fall=9.81*duration;
        radius=.0018+.0062*rr*rr;
        data.z+=random.y;
        if kind==3u || kind==6u {
            let boil=kind==6u;
            let rise=fall*select(.147+.48*random.y*random.y,.096+.19*rr,boil);
            if boil {radius=.018+.036*random.y;}
            let life=2.*rise/9.81;
            let age=fract(clock/life+phase);
            let t=age*life;
            let cycle=floor(clock/life+phase);
            let jitter=grain(vec2f(seed+random.x,cycle))-.5;
            let h=(radial+jitter*vec2f(-radial.y,radial.x))*(.26+rr*.96)
                 +.22*pool.xy+vec2f(0.,.39*speed);
            let v=vec3f(h.x,rise,h.y);
            p.y+=riverSwell(hit.xz).z*smoothstep(.02,.51,pool.z);
            p+=local*(vec3f(x+.073*jitter,.013,(random.y-.5)*.182)+t*(v-vec3f(0.,4.905*t,0.)));
            streak=local*(v-vec3f(0.,9.81*t,0.));
            data.x=age;
        } else if kind==4u {
            let age=fract(clock/duration+phase);
            let t=age*duration;
            let cycle=floor(clock/duration+phase);
            let jitter=grain(vec2f(seed+random.y,cycle))-.5;
            let v=vec3f(.38*(random.y-.5)+.2*jitter,0.,speed*(.75+.5*random.z+.18*jitter));
            p=lip+local*(vec3f(x,0.,0.)+t*(v-vec3f(0.,4.905*t,0.)));
            streak=local*(v-vec3f(0.,9.81*t,0.));
            data.x=age;
        } else {
            let age=fract(clock*(.79+.55*rr)+phase);
            let drift=radial*(.1+.39*age);
            p+=local*vec3f(x+drift.x+(.23*pool.x+.24)*age,.04+age*(.16+.33*random.y),drift.y+.31*age);
            radius=(.09+.33*age)*(.75+.71*rr);
            data.x=age;
        }
    }
    let world=bendPoint(p);
    var clip=f.vp*vec4f(world,1.);
    if radius>0. {
        let pixel=max(.00001,max(.01,clip.w)*2./(f.screen.z*f.screen.y));
        let velocity=(f.vp*vec4f(bendDirection(streak,p),0.));
        let span=(velocity.xy-velocity.w*clip.xy/max(.04,clip.w))*f.screen.xy/(f.screen.z*f.screen.y);
        let axis=select(vec2f(1.,0.),span/max(length(span),.00001),length(span)>.00001);
        let long=length(span)*.0023;
        let short=max(radius,.64*pixel);
        data.y=(radius/short)*min(1.,(long+radius)/(long+short));
        let delta=q.x*vec2f(-axis.y,axis.x)*short+q.y*axis*(short+long);
        clip+=vec4f(delta*(f.screen.z*f.screen.y)/f.screen.xy,0.,0.);
    }
    return Spill(clip,world,bendDirection(c0.xyz,p),normalize(bendNormal(normal,p)),uv,data,kind,pool.xy);
}

fn spillSheet(v:Spill,eye:vec3f,foam:vec3f,footprint:vec2f,key:f32)->vec4f {
    let u=v.uv.x;
    let age=v.data.x;
    let seed=v.data.z;
    let dt=v.uv.y-f.screen.w+seed*13.;
    let swell=fibres(vec2f(u*4.1,dt*5.6));
    let fillet=vec2f(u+.137*(swell-.5)*age,dt);
    // Fade subpixel threads into a continuous sheet at grazing angles.
    let fine=1.-smoothstep(.34,1.48,dot(footprint,vec2f(47.,19.)));
    let rib=mix(.5,fibres(fillet*vec2f(17.,8.2)+swell),
                1.-smoothstep(.62,2.,dot(footprint,vec2f(17.,8.2))));
    let thread=mix(.5,fibres(fillet*vec2f(47.,19.)+.67*rib),fine);
    let bubbles=mix(.5,fibres(fillet*vec2f(88.,31.)+.7*thread),fine*fine);
    let froth=smoothstep(.31,.88,.32*thread+.38*rib+.16*bubbles+.14*swell+.245*age-.085);
    let tangent=cross(v.n,v.axis);
    let roll=tangent/max(.001,length(tangent));
    let n=normalize(v.n+v.axis*(.6*(rib-.5)+.49*(thread-.5))+roll*(.27*(swell-.5)+.39*(bubbles-.5)));
    let r=reflect(-eye,n);
    let fresnel=pow(1.-saturate(abs(dot(n,eye))),3.7);
    let sky=vault(r);
    let rim=exp(-8.7*abs(r.y-.31));
    let source=pow(saturate(dot(f.moon.xyz,r)),156.)*key;
    let glint=smoothstep(.575,.82,.61*thread+.39*bubbles);
    let spark=dispersion(16.*rib+6.9*thread+3.1*u+r.y*2.2);
    let lamp=pow(max(f.lamps.rgb,vec3f(0.)),vec3f(2.2))*(1.-f.air.x);
    let hot=exp(-10.*max(0.,v.uv.y));
    let gleam=lamp*(.12+.69*hot)*(rim+.13+glint);
    // Under-lip light scattered through the entrained air. Its strongest
    // return is right at the mouth and it switches off in daylight.
    let led=mix(vec3f(.85,.88,1.12),f.lamps.rgb,.13)*(1.-smoothstep(.06,.71,f.air.x));
    let scattered=led*(.03+.42*exp(-9.*age))*(.15+.98*rib*rib+.31*thread);
    let water=mix(vec3f(.013,.043,.056),foam,.09+.79*froth);
    var light=water*(.41+froth)+(.075+.34*fresnel)*sky+.13*rim*foam+.54*gleam+scattered;
    light+=source*vec3f(3.,2.3,1.7)+glint*(foam*.64+spark*.86*(1.-f.air.x));
    // The sheet leaves the pipe as clear water, tears and only then whitens.
    let holes=smoothstep(.30,.58,rib*.62+swell*.20+.18*thread+.16-age*.22);
    var opacity=(.14+.60*froth*smoothstep(.0,.55,age+.25*thread)+.30*fresnel)*(.10+.90*holes);
    if v.layer==2u {
        opacity=(1.-abs(v.data.y))*smoothstep(.08,.46,age)*smoothstep(.24,.62,swell)*.79;
        light+=foam*(.36+glint*.4);
    }
    return vec4f(light,saturate(opacity));
}

fn spillWash(v:Spill,foam:vec3f,pixel:f32)->vec4f {
    let q=v.uv;
    let width=v.data.w;
    let t=f.screen.w+v.data.z*7.;
    let foot=vec2f(q.x-clamp(q.x,-.34*width,.34*width),q.y);
    let r=length(foot);
    // Bilinear current at the landing, plus the jet's own outward run.
    let drift=(v.current+vec2f(0.,.14))*t;
    let wake=fibres((q-drift)*4.);
    let chop=fibres((q-drift)*11.+wake*2.);
    let cell=fibres((q-drift)*32.+chop*2.);
    let fleck=mix(.5,fibres((q-drift)*104.+cell),1.-smoothstep(.006,.024,pixel));
    let d=r+.124*(wake-.5)+.093*(chop-.5);
    let pulse=sin(29.*d-16.*t+1.2*chop);
    let white=smoothstep(.29,.82,.41*chop+.29*cell+.3*fleck);
    let eddy=length((q-vec2f(clamp(v.current.x*.69,-.5,.5),.17))*vec2f(.74,1.24));
    let lace=smoothstep(.53,.79,.39*cell+.39*chop+.22*fleck);
    let rings=pow(.5+.5*pulse,5.)*(.13+.41*white)*exp(-1.87*r);
    let impact=(1.-smoothstep(.048,.395,d))*(.61+.52*white);
    let tail=lace*(1.-smoothstep(.15,.91,eddy+.2*(wake-.43)));
    let edge=smoothstep(.01,.14,v.data.y);
    let amount=saturate(impact+rings+tail)*(1.-smoothstep(.85,1.11,r))*edge;
    return vec4f(foam*(.49+.87*white+.22*fleck+.31*rings),amount);
}

@fragment fn spillPixel(v:Spill)->@location(0) vec4f {
    let pixel=max(length(dpdx(v.p)),length(dpdy(v.p)));
    let footprint=abs(dpdx(v.uv))+abs(dpdy(v.uv));
    let d=dot(v.uv,v.uv);
    if dot(f.clip,vec4f(v.p,1.))<.002 || (v.layer>=3u && d>1.) {discard;}
    if v.layer==0u && (d>1.81 || v.data.y<=.01) {discard;}
    let eye=normalize(f.eye_time.xyz-v.p);
    let day=f.air.x;
    let key=sunlit(v.p,v.n)*saturate(f.moon.w*52.);
    let fill=mix(vec3f(.59,.73,1.),vec3f(.78,.96,1.18),day)*f.sky_tint.rgb;
    let foam=fill*(.49-.194*day)+vec3f(1.,.81,.58)*key*(.059+.19*day);
    var result=vec4f(0.);
    if v.layer==0u {
        result=spillWash(v,foam,pixel);
    } else if v.layer<=2u {
        result=spillSheet(v,eye,foam,footprint,key);
    } else {
        let age=v.data.x;
        if v.layer==5u {
            let w=v.uv*1.84+v.data.z*31.-vec2f(.43,1.53)*age;
            let noise=fibres(w)+.5*fibres(3.*w)+.17*fibres(8.*w);
            let vapor=.2*noise*(1.-d)*(1.-d)*sin(3.14159*age);
            result=vec4f(foam*(.68+.34*key),vapor);
        } else {
            let gate=select(smoothstep(0.,.084,age)*(1.-smoothstep(.85,1.,age)),smoothstep(.04,.51,age),v.layer==4u);
            let opacity=(1.-smoothstep(.13,1.,d))*gate*v.data.y;
            if v.layer==6u {
                let bubble=fibres(3.4*v.uv+23.*v.data.z);
                result=vec4f(foam*(.86+.88*bubble),opacity*(.23+.68*bubble));
            } else {
                result=vec4f(foam*(.93+1.67*v.data.z),opacity);
            }
        }
    }
    let veil=exp(-.0087*max(0.,distance(f.eye_time.xyz,v.p)-22.)*f.air.y);
    let fade=1.-smoothstep(82.,126.,length(v.p.xz));
    return vec4f(result.rgb,result.a*veil*fade);
}
