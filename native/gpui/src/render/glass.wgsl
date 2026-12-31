// Cut glass and wine: things that show little but the light they bend.
fn clear_finish(id:u32)->bool {return id==54u || id==56u;}
fn clear_surface(id:u32,v:Varying,normal:vec3f,outside:bool,dp:vec3f,dq:vec3f,chart_u:vec2f,chart_v:vec2f,dlx:vec3f,dly:vec3f,turn:f32)->vec4f {
    if id==54u {return crystal_surface(v,normal,outside,dp,dq,dlx,dly,turn);}
    return wine_caustic(v,outside,dp,dq,chart_u,chart_v);
}

// Express a level direction in the room in coordinates laid over a level mesh.
fn laid_over(dqx:vec2f,dqy:vec2f,dpx:vec2f,dpy:vec2f,w:vec2f)->vec2f {
    let det=dpx.x*dpy.y-dpx.y*dpy.x;
    let share=vec2f(w.x*dpy.y-w.y*dpy.x,dpx.x*w.y-dpx.y*w.x)/select(min(det,-1e-12),max(det,1e-12),det>0.);
    return share.x*dqx+share.y*dqy;
}
// What reaches a level surface from the lamps and the sky.
fn level_light(v:Varying,outside:bool)->vec3f {
    let ray=traced_light(v.clip);
    let up=vec3f(0.,1.,0.);
    let near=volume_uv(v.p+.15*up);
    let lamp=select(energy(near).rgb*(.55*f.weather.x),received(ray.light,up),ray.share>0.);
    let sky=select(vec3f(.035,.03,.045),vec3f(.10,.125,.23),outside)*(1.-.6*ray.share);
    return lamp+(sky+f.air.x*vec3f(.5,.62,.75))*mix(vec3f(1.),f.sky_tint.rgb,.5);
}

// Every candle on a laid table leaves a small upright image of its flame in
// each glass. The four stand where layout() in scenery/src/furniture.rs puts
// them, so no glass has to search for them. Loose glasses are their own meshes.
fn flame_images(v:Varying,n:vec3f,view:vec3f,dp:vec3f,dq:vec3f,dlx:vec3f,dly:vec3f)->vec3f {
    if v.local.y<.70 || v.local.y>1.1 || dot(v.local.xz,v.local.xz)>1.21 {return vec3f(0.);}
    // The table is level but may be turned. Read its turn from the pixel grid.
    let wide=dot(dlx.xz,dlx.xz)>dot(dly.xz,dly.xz);
    let l=select(dly.xz,dlx.xz,wide);
    let w=select(dq.xz,dp.xz,wide);
    let turn=vec2f(dot(l,w),l.x*w.y-l.y*w.x)/max(dot(l,l),1e-12);
    let ray=reflect(-view,n);
    // The bowl is a mirror about 4 cm across, so one pixel spans a wide arc.
    let pixel=55.*min(length(dp),length(dq));
    var sum=0.;
    for(var i=0;i<4;i++) {
        let at=vec2f(select(-.3132,.3132,i%2==0),select(-.3132,.3132,i<2));
        let q=at-v.local.xz;
        let way=vec3f(turn.x*q.x-turn.y*q.y,.99-v.local.y,turn.y*q.x+turn.x*q.y);
        let far=length(way);
        let toward=way/max(far,.001);
        let off=ray-toward;
        let level=normalize(vec3f(toward.z,0.,-toward.x)+vec3f(1e-5,0.,0.));
        let wide=max(.004+.0055/far,pixel);
        let tall=max(.008+.0175/far,pixel);
        let x=dot(off,level)/wide;
        let y=dot(off,cross(toward,level))/tall;
        // A chimney is too close around its own flame to show it apart.
        sum+=exp(-x*x-y*y)*step(0.,dot(ray,toward))*smoothstep(.06,.12,far)*(.004+.0055/far)*(.008+.0175/far)/(wide*tall);
    }
    // A flame is far brighter than anything it lights, so the few parts in a
    // hundred that glass returns still burn out.
    return vec3f(150.,82.,30.)*sum;
}
// Lead crystal has no colour. Its wall turns dark where one looks along it,
// since that light comes from the unlit room, with a bright line at the very
// edge. A lamp leaves one sharp point.
fn crystal_surface(v:Varying,normal:vec3f,outside:bool,dp:vec3f,dq:vec3f,dlx:vec3f,dly:vec3f,turn:f32)->vec4f {
    let view=normalize(f.eye_time.xyz-v.p);
    let front=dot(normal,view)>=0.;
    let n=select(-normal,normal,front);
    let graze=1.-saturate(dot(n,view));
    let mirror=.07+.93*pow5(graze);
    var face=v;
    face.params=vec4f(.08,0.,0.,100.);
    face.satin=0.;
    let around=level_light(v,outside);
    let shine=radiance(face,n,vec3f(0.),false,false)*select(.5,1.5,front)
        +flame_images(v,n,view,dp,dq,dlx,dly)*select(.45,1.,front)*mirror;
    let glow=max(shine.r,max(shine.g,shine.b));
    let wall=smoothstep(.50,.80,graze)*(1.-smoothstep(.90,.975,graze));
    let line=smoothstep(.90,.985,graze);
    // A stem only a few pixels wide shows its dark sides and bright core at once.
    let stem=smoothstep(.22,.75,turn);
    let alpha=saturate(max(max(.02+.62*wall+.34*line,.46*stem),min(.96,1.1*glow)));
    let body=around*max(.012+.045*wall+.26*line,.15*stem);
    return vec4f((shine+body)/max(alpha,.02),alpha);
}

// Light that a full or empty bowl has gathered on the cloth, on the side away
// from the lamp. It folds into two bright lines that meet in a cusp.
fn wine_caustic(v:Varying,outside:bool,dp:vec3f,dq:vec3f,chart_u:vec2f,chart_v:vec2f)->vec4f {
    if v.satin==HELD || abs(v.n.y)<.99 {return vec4f(0.);}
    // Black glow is the shade under a foot. V=1 where it touches the cloth.
    if v.tint.g<.001 {return vec4f(0.,0.,0.,.72*v.uv.y*v.uv.y);}
    let beam=textureSampleLevel(direct,tiles,volume_uv(v.p+vec3f(0.,.14,0.)),0.).xyz*2.-1.;
    // A laid table is one mesh, so UV holds the metres from the glass.
    let away=laid_over(chart_u,chart_v,dp.xz,dq.xz,-beam.xz/max(length(beam.xz),.001));
    let q=v.uv-away*(.120*min(.85,length(beam.xz)/max(.18,beam.y)));
    let s=dot(q,away)/.038+.55;
    let w=abs(q.x*away.y-q.y*away.x)/.038;
    let cusp=max(s,0.)*sqrt(max(s,0.))*.42;
    let wc=(w-cusp)/(.05+.10*max(s,0.));
    let line=exp(-(wc*wc))*smoothstep(-.06,.10,s)*(1.-smoothstep(.75,1.75,s));
    let pool=exp(-.9*dot(q,q)/(.038*.038));
    // Clear crystal keeps the colour of the lamp, wine stains it.
    let red=v.tint.g<.5;
    let light=level_light(v,outside)*(select(vec3f(.10,.09,.075),vec3f(1.05,.047,.063),red)*pool
        +select(vec3f(1.5,1.2,.85),vec3f(1.9,.30,.24),red)*line);
    // The patch itself covers a little of the cloth, so its rim has to fade.
    return vec4f(light/.05,.05*(1.-smoothstep(.08,.168,length(v.uv))));
}
