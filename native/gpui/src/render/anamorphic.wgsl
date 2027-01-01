// Cinema glass: a detuned 2x anamorphic in the manner of the ARRI ALFA primes. The
// middle of the field is crisp. Towards the sides the field of focus curves away, the
// lens goes astigmatic and its barrel cuts into the pupil. What is out of focus turns
// into tall ovals with coloured rims, lamps draw a soft line across the picture, and
// bright light veils the whole frame. It bends light and never grades it.
//
// The light passes through here before it meets the film, so every finish, dream print
// and threshold sees the same glass. All passes share the film's bindings. Blur is half
// the height of the oval that a point becomes, as a share of the height of the picture.
// It is positive behind the plane of focus and negative in front of it.
@group(0) @binding(6) var flare_short:texture_2d<f32>;
@group(0) @binding(7) var veil:texture_2d<f32>;
@group(0) @binding(8) var flare_middle:texture_2d<f32>;
@group(0) @binding(9) var defocused:texture_2d<f32>;
@group(0) @binding(10) var flare_long:texture_2d<f32>;
@group(0) @binding(6) var stray:texture_2d<f32>;

// How much anamorphic glass is in front of the film. 0 is a spherical lens.
fn alfa()->f32 {return settings.finish.y;}

// 1 at the left and right edges. The field is flatter from top to bottom, where a
// cylinder has no power.
fn field_radius(o:vec2f)->f32 {return length(o*vec2f(2.,1.3));}
fn field_blur(o:vec2f)->f32 {
    let t=max(0.,field_radius(o)-.34);
    return min(.026*t*t,.016)*alfa();
}
// What the focus puller looks at: a face near the middle if there is one, or else the
// nearest thing there. An average would land between a sitter and the wall behind.
fn alfa_subject(o:vec2f,near:f32,alpha:f32)->f32 {
    let r=dot(o,o);
    let head=smoothstep(.02,.25,1.-alpha);
    return (exp2(-420.*r)+9.*head*exp2(-300.*r))*(.02+near)*(.02+near);
}
const ALFA_MOST=.021;
// `near` is one over the distance. Nobody needs to see the front of a table, but the
// player needs their own hands and the guest who walks past, so the foreground is held back.
fn depth_blur(near:f32,focus:f32)->f32 {
    let off=focus-near;
    let slack=.06*focus+.004;
    let behind=.050*max(0.,off-slack);
    let front=.011*max(0.,-off-slack);
    let most=ALFA_MOST*sqrt(alfa());
    return most*(1.-exp(-behind*alfa()/most))-.0052*(1.-exp(-front*alfa()/.0052));
}
// The sides are soft at any distance.
fn with_field(blur:f32,field:f32)->f32 {
    return select(blur+field,-length(vec2f(blur,field)),blur<0.);
}
fn inverse_depth(at:vec2i,last:vec2i)->f32 {
    return camera.inv[2].w*textureLoad(surfaces,clamp(at,vec2i(0),last),0)+camera.inv[3].w;
}

// Half size. Keeps the least blurred of four pixels, so a sharp sitter never leaks
// into what lies behind. A lamp is far brighter than the picture can hold, which shows
// once the lens spreads it over an oval. Skies, windows and white cloth are not lamps.
@fragment fn alfa_prefilter(v:Vertex)->@location(0) vec4f {
    let base=vec2i(v.clip.xy)*2;
    let last=vec2i(textureDimensions(hdr))-1;
    let size=vec2f(textureDimensions(surfaces));
    let jitter=vec2i(round(camera.jitter.xy*vec2f(.5,-.5)*size));
    let focus=textureLoad(metered,vec2i(0),0).z;
    let field=field_blur(v.uv-.5);
    let around=textureSampleLevel(halo,bilinear,v.uv,0.).rgb;
    let crowd=max(around.r,max(around.g,around.b));
    var total=vec3f(0.);
    var blur=1.;
    for(var k=0;k<4;k++) {
        let at=min(base+vec2i(k&1,k>>1),last);
        let c=textureLoad(hdr,at,0);
        let mine=with_field(depth_blur(inverse_depth(at+jitter,last),focus),field);
        blur=min(blur,mine);
        let b=max(c.r,max(c.g,c.b));
        let lone=1.-smoothstep(.10,.55,crowd/max(b,.01));
        let lamp=smoothstep(1.5,4.,b)*smoothstep(.72,.98,c.a)*lone;
        total+=min(c.rgb,vec3f(40.))*(1.+11.*lamp*smoothstep(.0012,.0075,abs(mine)));
    }
    return vec4f(total*.25,blur);
}

// Half size. Gathers over the pupil: the squeeze makes it twice as tall as it is wide,
// astigmatism draws it out from the middle of the picture, and the barrel trims the
// side that faces the edge. Alpha is how much of the pixel a blurred foreground covers.
const ALFA_TAPS=52;
@fragment fn alfa_gather(v:Vertex)->@location(0) vec4f {
    let here=textureLoad(hdr,vec2i(v.clip.xy),0);
    let size=vec2f(textureDimensions(hdr));
    let aspect=size.x/size.y;
    var front=min(0.,here.a);
    for(var k=0;k<8;k++) {
        let a=f32(k)*.7853982+.3;
        let reach=select(.0045,.0022,(k&1)==1);
        front=min(front,textureSampleLevel(hdr,bilinear,v.uv+vec2f(cos(a)*.5/aspect,sin(a))*reach,0.).a);
    }
    let radius=max(here.a,-front);
    if radius*size.y<.55 {return vec4f(here.rgb,0.);}
    let o=v.uv-.5;
    let q=o*vec2f(aspect,1.);
    let out=q*inverseSqrt(max(1e-8,dot(q,q)));
    let rho=field_radius(o);
    let bent=field_blur(o)/max(radius,1e-5);
    let stretch=mix(vec2f(1.),vec2f(1.30,.82),saturate(bent)*smoothstep(.3,.9,rho));
    let barrel=out*(.55*smoothstep(.35,1.15,rho)*min(1.,alfa()));
    // Room between two taps, so a small lamp fills its oval evenly.
    let edge=max(1./size.y,radius*.15);
    let spiral=mat2x2f(vec2f(-.737369,.67549),vec2f(-.67549,-.737369));
    // Four neighbours look through different parts of the pupil. Together they see four
    // times as much of it, and alfa_compose averages them.
    let turn=(u32(v.clip.x)&1u)+2u*(u32(v.clip.y)&1u);
    var at=array<vec2f,4>(vec2f(1.,0.),vec2f(-.7071,.7071),vec2f(0.,-1.),vec2f(.7071,.7071))[turn];
    let phase=(f32(turn)+.5)*.25;
    var back=vec4f(here.rgb,1.)*.5;
    var fore=vec4f(0.);
    for(var i=0;i<ALFA_TAPS;i++) {
        let r=sqrt((f32(i)+phase)/f32(ALFA_TAPS));
        let p=at*r;
        at=spiral*at;
        let open=saturate((1.13-length(p+barrel))*6.);
        if open<=0. {continue;}
        let along=dot(p,out);
        let pupil=(out*along*stretch.x+(p-out*along)*stretch.y)*vec2f(.5/aspect,1.);
        let s=textureSampleLevel(hdr,bilinear,v.uv+pupil*radius,0.);
        let far=radius*r;
        // Something nearer than this pixel only reaches it by its own blur.
        let behind=saturate((min(s.a,here.a)-far)/edge+1.)*open;
        back+=vec4f(s.rgb,1.)*behind;
        if s.a<0. {
            let spread=min(radius/-s.a,3.);
            let over=saturate((-s.a-far)/edge+1.)*spread*spread*open;
            fore+=vec4f(s.rgb,1.)*over;
        }
    }
    let cover=saturate(fore.a*1.5/f32(ALFA_TAPS));
    return vec4f(mix(back.rgb/back.a,fore.rgb/max(fore.a,1e-4),cover),cover);
}

// A quarter of the height and a sixteenth of the width. Lamps, flames and glints, but
// not tall bright sheets such as shop windows, and no wide ones such as a sky.
@fragment fn alfa_spark(v:Vertex)->@location(0) vec4f {
    let px=1./vec2f(textureDimensions(hdr));
    var total=vec3f(0.);
    for(var i=0;i<8;i++) {
        let x=(f32(i)-3.5)*1.1;
        let at=v.uv+vec2f(x*px.x,0.);
        let c=textureSampleLevel(hdr,bilinear,at,0.).rgb;
        let b=max(c.r,max(c.g,c.b));
        if b<=.01 {continue;}
        let up=textureSampleLevel(hdr,bilinear,at+vec2f(0.,px.y*5.),0.).rgb;
        let down=textureSampleLevel(hdr,bilinear,at-vec2f(0.,px.y*5.),0.).rgb;
        let tall=max(up.r,max(up.g,up.b))+max(down.r,max(down.g,down.b));
        total+=c*(exp(-.11*x*x)/(1.+9.*tall*tall/(b*b+.02)));
    }
    return vec4f(total*.19,1.);
}
// Run twice. Each time the line gets four times as long.
@fragment fn alfa_streak(v:Vertex)->@location(0) vec4f {
    let px=1./f32(textureDimensions(hdr).x);
    var total=vec3f(0.);
    var sum=0.;
    for(var i=-7;i<=7;i++) {
        let x=f32(i);
        let w=exp(-.050*x*x);
        total+=textureSampleLevel(hdr,bilinear,v.uv+vec2f(x*px,0.),0.).rgb*w;
        sum+=w;
    }
    return vec4f(total/sum,1.);
}
// One of the four diagonal neighbours.
fn corner(k:i32)->vec2f {return vec2f(f32(k&1),f32(k>>1))*2.-1.;}
@fragment fn alfa_reduce(v:Vertex)->@location(0) vec4f {
    let px=1./vec2f(textureDimensions(hdr));
    var total=vec3f(0.);
    for(var k=0;k<4;k++) {
        total+=textureSampleLevel(hdr,bilinear,v.uv+px*corner(k),0.).rgb;
    }
    return vec4f(total*.25,1.);
}
// What scatters inside the lens lands everywhere, and most of it near its source. The
// picture is some 35 by 22 pixels here, so each one can afford to look at all others.
@fragment fn alfa_veil(v:Vertex)->@location(0) vec4f {
    let size=vec2i(textureDimensions(hdr));
    let px=1./f32(size.y);
    var total=vec3f(0.);
    for(var y=0;y<size.y;y++) { for(var x=0;x<size.x;x++) {
        let d=(vec2f(f32(x),f32(y))+.5-v.clip.xy)*px;
        total+=textureLoad(hdr,vec2i(x,y),0).rgb/(1.+55.*dot(d,d));
    } }
    return vec4f(total*px*px*6.,1.);
}

// A line in the lamp's own colour. The glass splits it like everything else: red and blue
// part above and below, and red reaches furthest.
fn alfa_flare(uv:vec2f)->vec3f {
    let apart=vec2f(0.,.0009+.0009*min(settings.optics.x,3.));
    var line=vec3f(0.);
    for(var k=0;k<3;k++) {
        let at=uv+apart*f32(k-1);
        line[k]=textureSampleLevel(flare_short,bilinear,at,0.)[k]*.13
            +textureSampleLevel(flare_middle,bilinear,at,0.)[k]*.25
            +textureSampleLevel(flare_long,bilinear,at,0.)[k]*(.34-.05*f32(k));
    }
    // A tail light draws a line too, but not a red bar.
    line=mix(vec3f(luma(line)),line,.7);
    return line/(1.+1.6*max(line.r,max(line.g,line.b)));
}
// All the light that lands where it should not. It is smooth, so a small picture holds it.
@fragment fn alfa_stray(v:Vertex)->@location(0) vec4f {
    // A tent, because one pixel of the veil is many of these.
    let wide=.5/vec2f(textureDimensions(veil));
    var glare=vec3f(0.);
    for(var k=0;k<4;k++) {
        glare+=.25*textureSampleLevel(veil,bilinear,v.uv+corner(k)*wide,0.).rgb;
    }
    return vec4f((alfa_flare(v.uv)+glare*.24)*settings.finish.z,1.);
}
@fragment fn alfa_compose(v:Vertex)->@location(0) vec4f {
    let size=vec2f(textureDimensions(surfaces));
    let last=vec2i(size)-1;
    let c=textureLoad(hdr,vec2i(v.clip.xy),0);
    let o=v.uv-.5;
    let focus=textureLoad(metered,vec2i(0),0).z;
    // Read depth where the settled picture is, or outlines shiver with the jitter.
    let at=(v.uv+camera.jitter.xy*vec2f(.5,-.5))*size-.5;
    let base=vec2i(round(at));
    let field=field_blur(o);
    // Of the points around this pixel, those out of focus hide the sharp picture by
    // their share, which keeps an outline as smooth as it was drawn.
    var blur=0.;
    var gone=0.;
    for(var k=0;k<9;k++) {
        let point=base+vec2i(k%3,k/3)-1;
        let b=abs(with_field(depth_blur(inverse_depth(point,last),focus),field));
        let reach=saturate(1.5-abs(vec2f(point)-at));
        let share=reach.x*reach.y*.25;
        blur+=b*share;
        gone+=smoothstep(.8,2.8,b*size.y)*share;
    }
    let oval=vec2f(.5*size.y/size.x,1.)*min(blur,ALFA_MOST);
    // The taps of the gather lie this far apart in a large oval.
    let px=max(.65/vec2f(textureDimensions(defocused)),
        oval*.07);
    // Red lands further out than blue, so an oval has a red rim and a blue one. They part
    // further in a dream, by the same prism that splits the rest of its picture.
    let q=o*vec2f(size.x/size.y,1.);
    let split=q/(length(q)+.07)*oval*min(.55,.22+.16*settings.optics.x)
        +o*(.0015*min(alfa(),2.)*smoothstep(.3,1.1,field_radius(o)));
    var soft=vec4f(0.);
    for(var k=0;k<4;k++) {soft+=.25*textureSampleLevel(defocused,bilinear,v.uv+corner(k)*px,0.);}
    let cover=saturate(soft.a*1.25);
    let share=gone+cover-gone*cover;
    var light=c.rgb;
    if share>0. {
        var red=0.;
        var blue=0.;
        for(var k=0;k<4;k++) {
            let at=v.uv+corner(k)*px;
            red+=.25*textureSampleLevel(defocused,bilinear,at-split,0.).r;
            blue+=.25*textureSampleLevel(defocused,bilinear,at+split,0.).b;
        }
        light=mix(light,vec3f(red,soft.g,blue),share);
    }
    light+=textureSampleLevel(stray,bilinear,v.uv,0.).rgb;
    return vec4f(light,c.a);
}

// --- What the film makes of it. These run inside film_core.

// Contact shadows and beams are added after the glass, so they blur here to match.
fn alfa_air(uv:vec2f,sharp:vec4f)->vec4f {
    let size=vec2f(textureDimensions(surfaces));
    let last=vec2i(size)-1;
    let blur=abs(with_field(depth_blur(inverse_depth(vec2i(uv*size),last),
        textureLoad(metered,vec2i(0),0).z),field_blur(uv-.5)));
    let gone=smoothstep(.8,3.5,blur*size.y);
    if gone<=0. {return sharp;}
    var total=sharp;
    for(var k=0;k<8;k++) {
        let a=f32(k)*2.3999632;
        let out=vec2f(cos(a)*.5*size.y/size.x,sin(a))*sqrt((f32(k)+.5)/8.);
        total+=textureSampleLevel(room_air,bilinear,uv+out*blur,0.);
    }
    return mix(sharp,total/9.,gone);
}
// Barrel distortion, stronger across than up and down. The corners stay in the corners.
fn alfa_barrel(o:vec2f)->vec2f {
    let q=2.*o;
    let k=.016*min(alfa(),2.);
    return o*((1.+k*(q.x*q.x+.35*q.y*q.y))/(1.+1.35*k));
}
// Catmull-Rom in five taps. Bending the picture must not soften the middle of it.
fn alfa_resample(uv:vec2f)->vec3f {
    let size=vec2f(textureDimensions(hdr));
    let at=uv*size;
    let mid=floor(at-.5)+.5;
    let f=at-mid;
    let w0=f*(-.5+f*(1.-.5*f));
    let w1=1.+f*f*(-2.5+1.5*f);
    let w3=f*f*(-.5+.5*f);
    let w12=1.-w0-w3;
    let p12=(mid+(w12-w1)/w12)/size;
    let p0=(mid-1.)/size;
    let p3=(mid+2.)/size;
    let total=vec4f(tap(p12),1.)*w12.x*w12.y
        +vec4f(tap(vec2f(p0.x,p12.y)),1.)*w0.x*w12.y+vec4f(tap(vec2f(p3.x,p12.y)),1.)*w3.x*w12.y
        +vec4f(tap(vec2f(p12.x,p0.y)),1.)*w12.x*w0.y+vec4f(tap(vec2f(p12.x,p3.y)),1.)*w12.x*w3.y;
    return max(vec3f(0.),total.rgb/total.a);
}
// The barrel of the lens shades the sides.
fn alfa_shade(o:vec2f)->f32 {return 1.-.34*min(alfa(),1.5)*smoothstep(.45,1.35,field_radius(o));}
// Grains clump, so they are a little larger than a pixel. Most show in the middle tones.
fn alfa_grain(x:vec3f,pixel:vec2f)->vec3f {
    let t=u32(camera.jitter.w)&1023u;
    let p=pixel/clamp(camera.screen.y/1100.,1.,2.2);
    let cell=vec2u(p);
    let f=fract(p);
    var clump=0.;
    for(var k=0u;k<4u;k++) {
        let c=cell+vec2u(k&1u,k>>1u);
        let w=mix(1.-f.x,f.x,f32(k&1u))*mix(1.-f.y,f.y,f32(k>>1u));
        clump+=(scatter(c.x+c.y*8192u+t*7919u)-.5)*w;
    }
    let fine=scatter(u32(pixel.y)+u32(pixel.x)*8192u+t*6841u)-.5;
    let tone=sqrt(max(x,vec3f(0.)));
    let y=luma(tone);
    let amount=.036*min(alfa(),1.5)*(.28+1.9*y*(1.-.82*y));
    let silver=tone+(clump*1.1+fine*.35)*amount;
    return silver*max(silver,vec3f(0.));
}
