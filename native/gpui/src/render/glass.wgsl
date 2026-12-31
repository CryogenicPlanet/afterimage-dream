// Cut glass and wine: things that show little but the light they bend.
fn clear_finish(id:u32)->bool {return id==54u || id==56u;}
fn clear_surface(id:u32,v:Varying,normal:vec3f,outside:bool,dp:vec3f,dq:vec3f,chart_u:vec2f,chart_v:vec2f)->vec4f {
    if id==54u {return crystal_surface(v,normal,outside);}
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

// Lead crystal has no colour. Its wall is dark where one looks along it, since
// that light comes from somewhere else, and a lamp leaves one sharp point.
fn crystal_surface(v:Varying,normal:vec3f,outside:bool)->vec4f {
    let view=normalize(f.eye_time.xyz-v.p);
    let front=dot(normal,view)>=0.;
    let n=select(-normal,normal,front);
    let graze=1.-saturate(dot(n,view));
    var face=v;
    face.params=vec4f(.08,0.,0.,100.);
    face.satin=0.;
    let shine=radiance(face,n,vec3f(0.),false,false)*select(.5,1.5,front);
    let glow=max(shine.r,max(shine.g,shine.b));
    let wall=smoothstep(.52,.90,graze)*(1.-.55*smoothstep(.93,1.,graze));
    let alpha=saturate(max(.015+.50*wall,min(.95,1.1*glow)));
    let dim=.10*wall*level_light(v,outside);
    return vec4f((shine+dim)/max(alpha,.02),alpha);
}

// Candlelight that a bowl of wine has gathered on the cloth, on the side away
// from the light. It folds into two bright lines that meet in a cusp.
fn wine_caustic(v:Varying,outside:bool,dp:vec3f,dq:vec3f,chart_u:vec2f,chart_v:vec2f)->vec4f {
    if v.satin==HELD || abs(v.n.y)<.99 {return vec4f(0.);}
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
    let light=level_light(v,outside)*(vec3f(1.,.045,.060)*1.05*pool+vec3f(1.25,.20,.16)*1.5*line);
    return vec4f(light/.05,.05);
}
