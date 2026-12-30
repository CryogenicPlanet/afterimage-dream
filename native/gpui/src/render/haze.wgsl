// Light from the standing lamps, scattered toward the eye by the air. Every
// camera integrates the same cones in world space, additively over its own
// depth. The lamps' shadow squares let a body or a pillar cut the beam.
@group(1) @binding(0) var silhouettes:texture_depth_2d;
@group(1) @binding(1) var compare:sampler_comparison;

fn standing_beam(i:u32,eye:vec3f,dir:vec3f,start:f32,wall:f32,dither:f32)->vec3f {
    let reach=camera.spots[i].origin.w;
    let axis=camera.spots[i].axis.xyz;
    let slope=camera.spots[i].axis.w;
    let lens=spot_lens(i);
    // Split the ray into its travel along the beam and away from its axis.
    let offset=eye-camera.spots[i].origin.xyz;
    let z=dot(offset,axis);
    let c=dot(dir,axis);
    let m=offset-z*axis;
    let n=dir-c*axis;
    // Between the plane of the glass and the end of the throw.
    var near=start;
    var far=wall;
    if abs(c)>1e-5 {
        let a=-z/c;
        let b=(reach-z)/c;
        near=max(near,min(a,b));
        far=min(far,max(a,b));
    } else if z<0. || z>reach {return vec3f(0.);}
    if far<=near {return vec3f(0.);}
    // |m+tn| = lens+slope(z+tc). The slab has removed the mirrored cone, so
    // a ray steeper than the wall of the cone only ever crosses it once.
    let rim=lens+slope*z;
    let s=slope*c;
    let a=dot(n,n)-s*s;
    let b=dot(m,n)-s*rim;
    let k=dot(m,m)-rim*rim;
    let disc=b*b-a*k;
    if a>=0. && disc<=0. {return vec3f(0.);}
    // A steep ray through the apex has a double root there, which rounding can
    // lose. The apex is behind the glass, so that ray is still in the light.
    let q=-(b+select(-1.,1.,b>=0.)*sqrt(max(0.,disc)));
    let r0=q/select(a,select(-1e-7,1e-7,a>=0.),abs(a)<1e-7);
    let r1=k/select(q,1e-7,abs(q)<1e-7);
    if a>=0. {
        near=max(near,min(r0,r1));
        far=min(far,max(r0,r1));
    } else if c>0. {
        near=max(near,max(r0,r1));
    } else {
        far=min(far,min(r0,r1));
    }
    if far<=near {return vec3f(0.);}

    let size=vec2f(textureDimensions(silhouettes));
    let hand=camera.spots[0].origin.w>0.;
    let from_lamp=camera.spots[i].vp*vec4f(eye,1.);
    let per_metre=camera.spots[i].vp*vec4f(dir,0.);
    let step_m=(far-near)/20.;
    let time=camera.eye_time.w;
    var mass=0.;
    for(var j=0u;j<20u;j++) {
        let t=near+step_m*(f32(j)+dither);
        let across=m+t*n;
        let along=z+t*c;
        let radius=lens+slope*along;
        let light=beam_section(dot(across,across)/(radius*radius))*beam_air(along,radius,reach);
        if light<.0001 {continue;}
        let h=from_lamp+t*per_metre;
        let clear=textureSampleCompareLevel(silhouettes,compare,
            spot_uv(i,hand,h.xy/h.w,size),h.z/h.w-.00002);
        // Slow, broad folds in the haze. Never enough to read as a texture.
        let p=eye+dir*t;
        let fold=sin(p.x*1.9+p.y*1.3+.23*time)*sin(p.z*2.3-p.y*2.1-.17*time);
        mass+=light*clear*(1.+.24*fold);
    }
    // Droplets throw most of their light forward, toward an eye in the beam.
    let toward=dot(dir,-axis);
    let phase=.66+.55*pow(saturate(.5+.5*toward),6.);
    return camera.spots[i].colour.rgb*(mass*step_m*phase*.27);
}

@fragment fn beam_haze(v:Vertex)->@location(0) vec4f {
    let uv=(floor(v.uv*camera.screen.xy)+.5)/camera.screen.xy;
    let eye=camera.eye_time.xyz;
    let ray=point(uv)-eye;
    let wall=length(ray);
    let dir=ray/max(1e-6,wall);
    // A reflected or linked eye stands behind its own glass.
    let behind=dot(camera.clip,vec4f(eye,1.));
    let start=select(0.,-behind/max(1e-5,dot(camera.clip.xyz,dir)),behind<0.);
    let dither=noise(v.clip.xy);
    var light=vec3f(0.);
    for(var i=1u;i<SPOTS;i++) {
        if camera.spots[i].origin.w<=0. {break;}
        light+=standing_beam(i,eye,dir,start,wall,dither);
    }
    return vec4f(light,0.);
}
