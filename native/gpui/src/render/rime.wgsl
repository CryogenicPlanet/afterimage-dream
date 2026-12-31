// Two recent impacts can overlap. The grid carries excess travel around
// obstacles. Preserve unreachable cells as a mask instead of interpolating
// infinity into the neighbouring tile, which leaves rectangular bare strips.
fn pathCost(front:u32,q:vec2i)->vec2f {
    if any(q<vec2i(0)) || any(q>=vec2i(64)) {return vec2f(0.);}
    let i=u32(q.x+64*q.y);
    let lane=frost[front].detour[i/16u][(i/4u)%4u];
    let cost=(lane>>((i%4u)*8u))&255u;
    return select(vec2f(f32(cost)/16.,1.),vec2f(0.),cost==255u);
}
fn extraPath(front:u32,p:vec2f)->vec2f {
    let tile=vec2f(32.)+p/.4375;
    let key=vec2i(floor(tile));
    let blend=fract(tile);
    let pair=mix(
        mix(pathCost(front,key),pathCost(front,key+vec2i(1,0)),blend.x),
        mix(pathCost(front,key+vec2i(0,1)),pathCost(front,key+vec2i(1)),blend.x),blend.y);
    return vec2f(pair.x/max(.0001,pair.y),smoothstep(.002,.50,pair.y));
}
fn frontRadius(t:f32) -> f32 {
    return 12.7*(1.-exp(-1.75*t));
}

// A hairline in the ice feeds two unequal fans. In the fan's frame,
// y runs away from the fissure and x measures across the nearest rib.
// The ribs splay apart as they grow, then split twice more into needles.
fn sprig(p:vec2f,aa:f32)->vec2f {
    if aa>=.057 {return vec2f(0.);}
    let uv=p+vec2f(fract(floor(p.y)*.618034),0.);
    let cell=floor(uv);
    let q=fract(uv)-.5;
    let h=grain(cell);
    let a=grain(cell.yx+17.);
    let axis=vec2f(cos(6.283*h),sin(6.283*h));
    let u=dot(q,axis);
    let v=dot(q,vec2f(-axis.y,axis.x))+(a-.5)*(.38-1.3*u*u);
    let y=abs(v);

    let bank=fract(17.*h+.65*step(0.,v));
    let pitch=(.084+.118*fract(a*13.+bank))*(1.+1.18*y);
    let key=(u-y*(bank-.45)*1.61)/pitch+bank;
    let seed=cell+vec2f(floor(key)*3.71,bank);
    let bud=grain(seed);
    let height=.069+.48*fract(bud*19.3);
    let reach=1.-smoothstep(.58*height,height,y);
    let x=(fract(key)-.31-.38*bud)*pitch;

    let fan=fract(bud*33.13+.41*step(0.,x));
    let barb=(y-abs(x)*(.48+.85*fan))*(31.+fan*38.)+fan;
    let j=grain(seed+vec2f(floor(barb),fan*18.));
    let d=abs(fract(barb)-.31-.38*j);
    let width=(.075+.235*j)*pitch*reach;
    let lobe=1.-smoothstep(width*.51,.001+width,abs(x));
    let stem=1.-smoothstep(.0008,.004+aa*.52,abs(x));
    let rib=1.-smoothstep(.018,.13+aa*13.,d);
    let fork=abs(fract(abs(x)*193.-d*1.74+bud)-.5);
    let hair=(1.-smoothstep(.03,.20+aa*35.,fork))*(1.-smoothstep(.04,.29,d));
    // Resolve the finest needles into a soft lobe at play distance.
    let soft=smoothstep(.005,.020,aa);
    let fringe=mix(max(rib,.8*hair),.32,soft);
    let ice=max(stem*(.97-.43*soft),lobe*fringe)*reach;
    let halo=max(lobe,1.-smoothstep(.003,.031,abs(x)))*reach;
    let root=1.-smoothstep(.0007,.004+aa*.53,y);
    let fade=(1.-smoothstep(.29,.50,max(abs(q.x),abs(q.y))))*(1.-smoothstep(.011,.057,aa));
    return vec2f(max(ice,root*(.67-.32*soft)),max(halo,1.-smoothstep(.004,.067,y)))*fade;
}

// x = coverage, y = clear reflective edges, z = granular relief. Also
// used by the pavement and the rippled marble, which keep their own BSDF.
fn snowOn(point:vec3f,normal:vec3f,pixel:f32,joint:f32,deposit:f32)->vec3f {
    if frost[0].point.w<0. && deposit<=.0001 {return vec3f(0.);}
    let plane=select(select(point.zy,point.xy,abs(normal.z)>abs(normal.x)),point.xz,abs(normal.y)>.65);
    let axis=mat2x2f(.707,.707,-.707,.707);
    let cap=vec2f(fibres(plane*1.88),fibres(axis*plane*3.5+.31))-.5;
    let wide=.54*fibres(axis*plane*.62+cap*.55)+.31*fibres(plane*5.13+cap*1.3)+.15*fibres(plane*37.8);
    let crystal=mix(fibres(axis*plane*124.),.5,smoothstep(.004,.017,pixel));
    let fluff=.28*joint+.27*wide+.06*crystal;
    var coverage=smoothstep(.36,.87,deposit*.71+fluff)*smoothstep(0.,.17,deposit);
    var snow_glint=0.;
    if deposit>.0001 {
        // Compress snow inside recent outdoor footprints and raise a subtle rim.
        if abs(point.y)<.16 && normal.y>.82 {
            let fp=snow_footprint(point.xz);
            coverage=saturate(coverage*(1.-.82*fp.x)+fp.y*.22*smoothstep(.05,.35,deposit));
        }
        // Subtle anti-aliased snow-crystal glints under moonlight and lanterns.
        let gl_cell=axis*plane*108.+cap*4.2;
        let gl_h=grain(floor(gl_cell));
        let gl_q=fract(gl_cell)-.5;
        snow_glint=(1.-smoothstep(.002,.042,dot(gl_q,gl_q)))*smoothstep(.88,.99,gl_h)
            *(1.-smoothstep(.002,.011,pixel))*coverage*.24;
    }
    if frost[0].point.w<0. {return vec3f(coverage,snow_glint,wide*.7+crystal*.3);}

    let turn=mat2x2f(.925,.38,-.38,.925);
    let leaf=sprig(turn*plane*1.71+cap*.36,pixel*1.71);
    let needles=sprig(axis*plane*4.54+cap.yx*.49,pixel*4.54);
    let detail=leaf+.61*needles;
    let vein=saturate(detail.x*(.62+.83*crystal)+.15*detail.y+joint*(.2+.47*wide));

    // Jitter the glints in surface space and fade them before they alias.
    let speck=axis*plane*97.+cap*6.1;
    let facet=grain(floor(speck));
    let fleck=fract(speck)-.5+.59*(fract(vec2f(19.1,47.3)*facet)-.5);
    let gloss=(1.-smoothstep(.001,.039,dot(fleck,fleck)))*smoothstep(.56,.97,facet)
        *(1.-smoothstep(.002,.010,pixel));
    var shine=0.;
    for(var i=0u;i<2u;i++){
        let impact=frost[i].point;
        let t=impact.w;
        if t<0. {break;}
        let q=point-impact.xyz;
        let r=length(q);
        let radius=frontRadius(t);
        if r>radius*1.19+1. {continue;}
        // Adjacent faces are allowed to gather a low fringe. A vertical
        // strike spreads along the face it hit before reaching the floor.
        let n=frost[i].normal;
        let planeDistance=dot(n.xyz,q);
        // Coplanarity alone is never evidence of a path across
        // the ground. Floors on the far side of a partition share Y.
        let coplanar=(1.-smoothstep(.022,.21,abs(planeDistance)))*smoothstep(.25,.77,dot(n.xyz,normal));
        let face=select(0.,coplanar,abs(n.y)<.65 || (impact.y>.12 && r<1.1));
        let route=extraPath(i,q.xz);
        let mask=max(route.y*select(1.,1.-smoothstep(.04,.22,-planeDistance),abs(n.y)<.45),face);
        if mask<.001 {continue;}
        let climb=abs(q.y)*(1.-face);
        let spoke=atan2(q.z+.088*cap.x,q.x+.088*cap.y)+n.w;
        let ray=pow(abs(cos(6.*spoke)),4.);
        let distance=r*(1.026-.056*ray+.13*cap.x)+route.x*(1.-face)+climb*.61;
        let edge=radius-distance+.92*(wide-.5)+.33*(crystal-.5)+.34*detail.y+.11*joint;
        let transient=1.-smoothstep(1.65,3.8,t);
        let amount=transient*mask;
        let cover=smoothstep(-.13,.51,edge)*amount;
        let fiber=saturate(.29+1.2*(wide-.34)+.24*vein+.35*detail.y+.26*(crystal-.45));
        let rim=1.-smoothstep(.02,.50,abs(edge));
        let flash=pow(saturate(.5+.5*sin(t*13.+wide*37.+cap.x*17.+crystal*3.1)),6.);
        let twinkle=gloss*(.09+2.35*flash)+vein*(.132+.20*flash);
        coverage=max(coverage,cover*clamp(.06+fiber,.14,.98));
        shine=max(shine,(rim*(.11+.27*vein+.072*ray)*amount+cover*twinkle)*(1.-smoothstep(1.15,3.6,t)));
    }
    return vec3f(coverage,shine,wide*.35+crystal*.34+.31*vein);
}
fn driftCover(p:vec3f,pixel:f32,joint:f32,deposit:f32)->vec3f {
    return snowOn(p,vec3f(0.,1.,0.),pixel,joint,deposit);
}

// Water belonging to one spring must use one clock. Delay motion smoothly
// after the wave reaches its base, then join the live clock during thaw.
fn fountainClock(style:u32,anchor:vec3f)->f32 {
    let clock=phase_time(style);
    if style<115u || style>117u || frost[0].point.w<0. {return clock;}
    var lag=0.;
    for(var i=0u;i<2u;i++){
        let impact=frost[i].point;
        if impact.w<0. {break;}
        let q=anchor-impact.xyz;
        if length(q)>12.2 {continue;}
        let path=extraPath(i,q.xz);
        let reach=length(q)+path.x;
        let delay=-log(max(.0001,1.-reach/12.7))/1.75;
        let elapsed=max(0.,impact.w-delay);
        let slowdown=elapsed-.12*(1.-exp(-elapsed/.12));
        lag=max(lag,path.y*.985*slowdown*(1.-smoothstep(1.68,3.8,impact.w)));
    }
    return clock-lag*sqrt(max(0.,f.weather.z));
}

fn glaze(v:Varying,sample:vec4f,pixel:f32)->vec4f {
    if frost[0].point.w<0. || v.satin==HELD || sample.a<.08 {return sample;}
    let style=u32(round(v.params.w));
    let n=normalize(v.n);
    if style==1u && abs(v.p.y)<.016 && n.y>.99 {return sample;}
    // Thin particles, lighting cards, live haze and UI surfaces must
    // remain transparent. Only actual solids, glass, and water can frost.
    if !((style<=6u && style!=4u) || style>=13u && style<=19u || style==34u || style>=62u && style<=92u ||
          style>=100u && style<=129u && style!=118u && style!=119u ||
          style>=146u && style<=155u) {return sample;}
    let near=distance(frost[0].point.xyz,v.p);
    if near>14. && (frost[1].point.w<0. || distance(frost[1].point.xyz,v.p)>14.) {return sample;}
    let deposit=snowOn(v.p,n,pixel,0.,0.);
    if deposit.x+deposit.y<.004 {return sample;}
    let head=normalize(f.eye_time.xyz-v.p);
    let fres=pow(1.-saturate(abs(dot(head,n))),3.);
    let water=style>=115u && style<=117u;
    let strength=select(.68,.94,water);
    let bloom=deposit.y*vec3f(.37,.76,1.31);
    let faceted=vec3f(.144,.286,.505)*(.21+deposit.z*1.04+fres*.51)*(.64+.45*f.weather.x);
    let lit=sample.rgb;
    let color=mix(lit,lit*.48+faceted,deposit.x*strength)+bloom;
    return vec4f(color,mix(sample.a,1.,strength*deposit.x));
}
