// All inputs are in world metres and linear radiance. Keep the city separate
// from the indoor light grid: clamping an indoor lamp to the edge of a world
// casts an infinite stripe over the land and water.
fn evening(base:vec3f,n:vec3f)->vec3f{
    let moon=f.moon.xyz;
    let warm=max(0.,dot(n,normalize(vec3f(-.48,.23,.94))));
    return base*(vec3f(.084,.11,.26)+vec3f(.21,.39,.58)*max(0.,dot(n,moon))
      +vec3f(.21,.075,.04)*warm)+vec3f(.0015,.002,.005);
}
// Smooth noise in x with its slope along each axis of p in yz.
fn loam(p:vec2f)->vec3f{
    let i=floor(p);
    let q=p-i;
    let t=q*q*(3.-2.*q);
    let a=grain(i);
    let b=grain(i+vec2f(1.,0.))-a;
    let c=grain(i+vec2f(0.,1.))-a;
    let d=grain(i+1.)-a-b-c;
    return vec3f(a+b*t.x+c*t.y+d*t.x*t.y,6.*q*(1.-q)*(vec2f(b,c)+d*t.yx));
}
// Four upright blades against one ray, all in cells with the ray entering at
// the tips. q is the offset to each root, lean the horizontal run to each tip.
// Adds brightness and the share of straw, and returns what is still clear.
fn culms(qx:vec4f,qz:vec4f,lean:mat2x4f,sy:vec4f,vary:vec4f,ray:vec3f,tall:f32,px:f32,sun:vec2f,
    clear:f32,seen:ptr<function,vec2f>)->f32{
    let nx=-ray.y*lean[1]-ray.z*sy;
    let ny=ray.z*lean[0]-ray.x*lean[1];
    let nz=ray.x*sy+ray.y*lean[0];
    let scale=1./max(vec4f(.000001),nx*nx+ny*ny+nz*nz);
    // Closest approach of the two lines, from 0 at the root to 1 at the tip.
    let s=((qz*ray.y-tall*ray.z)*nx+(qz*ray.x-qx*ray.z)*ny+(tall*ray.x-qx*ray.y)*nz)*scale;
    let arc=.62*(vary.yzwx-.5)*s*(1.-s);
    let off=abs((qx*nx-tall*ny+qz*nz)*sqrt(scale)+arc);
    // Filter the width over the pixel. Thin blades then fade evenly into the
    // tone of the turf instead of breaking up.
    let width=max(vec4f(0.),.039*(1.-s*s)*(.6+.8*vary));
    let cover=clamp((width+.5*px-off)/px,vec4f(0.),min(vec4f(1.),2.*width/px))*step(vec4f(0.),s);
    let blade=(.24+1.3*s*sy/tall)*(.62+.76*vary.wzyx)*(1.-.9*(lean[0]*sun.x+lean[1]*sun.y));
    let straw=smoothstep(vec4f(.56),vec4f(.94),vary.zxwy);
    let gap=(1.-cover.x)*(1.-cover.y)*(1.-cover.z)*(1.-cover.w);
    let share=clear*(1.-gap)/max(.0001,dot(cover,vec4f(1.)));
    *seen+=share*vec2f(dot(cover,blade),dot(cover,straw));
    return clear*gap;
}
// Follow the view ray down through a short sward. The mesh is the tip of the
// grass, so stems and rocks stand in it. A cell holds one tuft and four loose
// blades that never cross its edge, and the ray visits the cells in order.
// ray has the horizontal direction in xz and the fall towards the soil in y.
// Returns the brightness, the share of straw and the soil left uncovered.
fn sward(p:vec2f,ray:vec3f,size:f32,vigour:f32,pitch:f32,key:vec2f)->vec3f{
    let turn=mat2x2f(.829,.559,-.559,.829);
    let o=turn*p/size;
    let flat=turn*ray.xz;
    let d=vec3f(flat.x,ray.y,flat.y);
    let sun=turn*key;
    let tall=1.24*vigour;
    let px=1.4*pitch/size;
    let ahead=flat>=vec2f(0.);
    let inv=1./max(abs(flat),vec2f(.0001));
    var cell=floor(o);
    var next=select(o-cell,1.-o+cell,ahead)*inv;
    var clear=1.;
    var seen=vec2f(0.);
    for(var i=0;i<4;i++) {
        let id=bitcast<vec2u>(vec2i(cell));
        let seed=(id.x*0x9e3779b1u)^(id.y*0x85ebca6bu);
        let a=fleck_corners(seed+vec4u(0u,40503u,9176u,61211u))+.5;
        let b=fleck_corners(seed+vec4u(7919u,104729u,51749u,23063u))+.5;
        let q=cell-o;
        // Splay the tuft around one crown, at right angles before jitter.
        let spin=6.283*a.z;
        let c=vec2f(cos(spin),sin(spin));
        let fan=mat2x4f(vec4f(c.x,-c.y,-c.x,c.y),vec4f(c.y,c.x,-c.y,-c.x));
        let crown=q+.24+.52*a.xy;
        let reach=.07+.14*b;
        clear=culms(crown.x+.04*fan[0],crown.y+.04*fan[1],mat2x4f(fan[0]*reach,fan[1]*reach),
            tall*(.25+.75*a.w)*(.6+.4*b.yzwx),b,d,tall,px,sun,clear,&seen);
        // Loose blades lean inwards from the whole cell. They close the lanes
        // between crowns, which would otherwise line up into planted rows.
        let e=fract(a.wxyz*7.31+b*3.17);
        let g=fract(b.zwxy*5.93+a*4.71);
        clear=culms(q.x+.05+.9*e,q.y+.05+.9*g,mat2x4f(.24*(b-e),.24*(b.yzwx-g)),
            tall*(.3+.56*e.yzwx),g.wxyz,d,tall,px,sun,clear,&seen);
        if clear<.04 || min(next.x,next.y)*d.y>=tall {break;}
        if next.x<next.y {
            cell.x+=select(-1.,1.,ahead.x);
            next.x+=inv.x;
        } else {
            cell.y+=select(-1.,1.,ahead.y);
            next.y+=inv.y;
        }
    }
    return vec3f(seen,clear);
}
struct Land { lit:vec3f, albedo:vec3f, normal:vec3f }
fn land_light(v:Varying,base:vec3f,n:vec3f,pixel:f32)->Land{
    let xz=v.intrinsic.xz;
    let east=bendDirection(vec3f(1.,0.,0.),v.intrinsic);
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let south=bendDirection(vec3f(0.,0.,1.),v.intrinsic);
    let vertical=dot(n,up);
    let delta=v.p-f.eye_time.xyz;
    // The ground is foreshortened, upright blades are not. pixel covers the
    // long axis of the footprint and pitch the short one.
    let distance=max(.0001,length(delta));
    let pitch=distance/(.5*f.screen.y*f.screen.z);
    let near=min(pixel,3.*pitch);
    // Drop each octave before it passes under a pixel.
    let keep=1.-smoothstep(vec3f(.28),vec3f(.85),pixel*vec3f(.73,1.93,5.19));
    let swell=loam(xz*.73);
    let mound=loam(xz*1.93+7.);
    let clod=loam(xz*5.19);
    let turf=swell.x;
    let field=fibres(xz*.162);
    let detail=mix(.5,clod.x,keep.z);
    let hummock=mix(.5,mound.x,keep.y);
    let frost=f.weather.y*smoothstep(.47,.95,vertical);
    let veins=mix(.5,fibres(xz*1.48+v.intrinsic.y*vec2f(3.1,2.4)),keep.y);
    let face=sin(v.intrinsic.y*7.4+field*5.8+veins*.92);
    let layers=1.-.29*smoothstep(.72,.99,face)*(1.-smoothstep(.13,.3,pixel));
    let root=mix(vec3f(.077,.067,.071),vec3f(.209,.187,.172),field)*(.56+detail*.42+veins*.47)*layers;
    let moss=smoothstep(.49,.94,vertical+veins*.17-.074);
    let path=paved_share(v,turf);
    let wet=1.-smoothstep(.24,1.1,v.uv.x);
    var slope=.12*keep.x*swell.yz+.13*keep.y*mound.yz+.09*keep.z*clod.yz;

    // Pasture dries on the crowns of the mounds and stays lush between them.
    let dry=smoothstep(.46,.78,.40*turf+.34*field+.17*hummock+.12*detail);
    let lush=smoothstep(.40,.74,.55*(1.-field)+.27*(1.-turf)+.22*(1.-hummock));
    var hue=mix(vec3f(.74,.99,.96),vec3f(1.46,1.22,.90),dry);
    hue=mix(hue,vec3f(.38,.78,.81),.86*lush);
    // Bare earth on worn crowns, along sheep tracks and at the damp margin.
    let grade=sqrt(max(0.,1.-vertical*vertical))/max(.2,vertical);
    let track=smoothstep(.5,.97,sin(v.intrinsic.y*5.3+field*9.+turf*4.1))*smoothstep(.25,.7,hummock+.3*(veins-.5))
        *smoothstep(.17,.36,grade)*(1.-smoothstep(.09,.27,pixel*min(1.,grade)));
    let damp=1.-smoothstep(.30,1.62,v.uv.x+.95*(turf-.5)+.8*(detail-.5));
    let worn=smoothstep(.64,.78,.56*(1.-turf)+.36*veins+.42*(detail-.5));
    let bare=saturate(max(damp,max(.84*worn,.62*track)));
    // Retain the palette of a custom landscape, including dark blue turf.
    let earth_tint=mix(base,vec3f(dot(base,vec3f(.27,.65,.08))),.62);
    var soil=earth_tint*vec3f(.84,.62,.51)*(.43+.63*detail+.32*veins+.21*field);

    // Beyond the resolved tufts keep the average of the same grass.
    let gaze=delta/distance;
    let fall=max(.045,-dot(gaze,n)/max(.2,vertical));
    let ray=normalize(vec3f(dot(gaze,east),fall,dot(gaze,south)));
    let key=vec2f(dot(f.moon.xyz,east),dot(f.moon.xyz,south));
    // In the water pass the grazing view, wave distortion and spatial
    // filtering already integrate the stalks. Portals and mirrors can zoom.
    let resolved=select(1.,0.,f.scene.z==3.)*(1.-smoothstep(.46,.96,frost));
    let grown=moss*(1.-path)*resolved;
    let transition=smoothstep(.008,.011,pitch);
    let blades=grown*(1.-transition);
    // Further off, bunch grass stands above the unresolved sward.
    let bunches=grown*transition*(1.-smoothstep(.014,.033,pitch));
    let flat=1.-blades-bunches;
    var tone=(.72+.56*detail)*flat;
    var straw=.26*flat;
    let fine=(1.-smoothstep(.012,.055,near))*resolved;
    // A step presses the grass flat, and it is up again within a minute.
    let tread=trodden(v.intrinsic,pixel);
    let bent=(1.-smoothstep(-.015,.075,tread.edge))*exp(-tread.age/40.);
    let stand=(.66+.44*hummock)*(1.-.5*bare)*(1.-.74*bent);
    var litter=.34;
    var gravel_slope=vec2f(0.);
    if fine>0. && path<.99 {
        let thatch=fibres(vec2f(xz.x+xz.y*.49,xz.y-xz.x*.42)*vec2f(83.,171.)+vec2f(turf,detail)*1.32);
        litter=mix(litter,.06+.56*thatch*thatch+.2*detail,fine*(1.-smoothstep(.0025,.007,pitch)));
        if bare>0. && moss>0. {
            // Crumbs and small stones, half sunk into the open earth.
            let crumb=loam(xz*31.+detail);
            soil*=1.+fine*(1.1*(crumb.x-.5)+.5*(thatch-.5));
            let grid=xz*9.1+.6*vec2f(turf,veins);
            let home=floor(grid);
            let shape=vec3f(grain(home),grain(home+17.),grain(home+31.));
            let size=.077+.17*shape.z*shape.z;
            // Keep the whole contact penumbra inside its home cell. Jitter
            // stays fixed as the camera changes the filtering footprint.
            let squash=vec2f(1.,.8+.7*shape.z);
            let room=vec2f(.5)-(size+.135)/squash;
            let q=(fract(grid)-.5-(2.*shape.xy-1.)*room)*squash;
            let sunk=step(.42,grain(home+54.))*fine*smoothstep(.42,.75,bare);
            let rim=(1.-smoothstep(size-.03,size+.05+min(.084,pixel*4.),length(q)))*sunk;
            let stone=mix(vec3f(.105,.097,.092),vec3f(.305,.285,.255),shape.y)*(.75+.5*crumb.x);
            soil=mix(soil*(1.-.45*sunk*(1.-smoothstep(size,size+.135,length(q)))),stone,rim);
            gravel_slope=fine*(1.-frost)*mix(.07*crumb.yz,-.65*q/size,rim);
        }
    }
    // The gravel of the river bed runs up the bank and shines where it is wet.
    let strand=(1.-smoothstep(.22,.95,v.uv.x+.9*(turf-.5)+.5*(detail-.5)))*moss*(1.-path)*resolved;
    var gloss=0.;
    if strand>0. && pixel<.095 {
        let soaked=1.-smoothstep(.10,.48,v.uv.x+.20*(detail-.5));
        soil=mix(soil,shingle(xz,key,pixel)*mix(1.25,.55,soaked),strand);
        gloss=strand*soaked;
    }
    // Displace both levels in the same world chart. The two independent
    // offsets bend entire patches without making individual stalks swim.
    let meadow=xz+.14*vec2f(turf,field)+.055*vec2f(hummock,veins)+.023*vec2f(detail,1.-detail);
    if blades>0. {
        let grass=sward(meadow,ray,.061,stand,pitch,key);
        tone+=2.4*(grass.x+grass.z*litter)*blades;
        straw+=(grass.y+grass.z*.5)*blades;
    }
    if bunches>0. {
        let grass=sward(meadow,ray,.19,stand,pitch,key);
        tone+=(.28+1.5*(grass.x+grass.z*.34))*bunches;
        straw+=(grass.y+grass.z*.4)*bunches;
    }
    // Lying down, it shows its sides to whoever looks along the way it fell.
    tone*=1.+bent*(.24-.85*dot(gaze,east*tread.toes.x+south*tread.toes.y));
    var green=base*hue*tone;
    green=mix(green,base*vec3f(1.49,1.13,.88)*tone,saturate(straw*(.19+.81*dry)));
    if fine>0. && path<.99 && moss>0. {
        // Baked contact weights concentrate fallen leaves under the plants.
        let bed=smoothstep(.016,.29,-v.uv.y);
        if bed>0. {
            let litter=xz*2.33;
            let cell=floor(litter);
            let seed=grain(cell);
            let axis=vec2f(cos(seed*6.28),sin(seed*6.28));
            let q=fract(litter)-.5-(vec2f(grain(cell+42.),grain(cell-9.))-.5)*.54;
            let uv=vec2f(dot(q,axis),dot(q,vec2f(axis.y,-axis.x)));
            let edge=abs(uv.y+.017*sin(uv.x*19.))+.36*abs(uv.x);
            let leaf=(1.-smoothstep(.027,.054+min(.024,pixel),edge))*smoothstep(.34,.62,detail);
            let tint=mix(vec3f(.19,.095,.062),vec3f(.43,.235,.105),seed);
            green=mix(green,tint,leaf*fine*bed*.82);
        }
    }
    // Tufts thin out over the earth instead of ending at a painted edge.
    let open=max(strand,bare*(1.-.75*(blades+bunches)*smoothstep(.7,1.4,tone)));
    // Falling snow fills a print in. In earth it stays.
    let dented=dent(tread,.013,pixel);
    let deep=frost*unfilled(tread);
    soil*=1.-.42*dented.floor;
    let grass=mix(root,mix(green,soil*(1.-.38*damp*(1.-strand)),open),moss);
    let ground=mix(grass,vec3f(.54,.52,.68)*(1.-.30*dented.floor*deep),frost)*(1.-soot(v.intrinsic,n));
    // Only displace the visible soil. A horizontal height-field
    // derivative rotates the normal in proportion to its up component.
    slope=(slope+open*moss*gravel_slope)*(1.-.6*frost)*max(0.,vertical);
    slope-=dented.slope*(.85*deep+.60*open*moss*(1.-frost));
    let normal=normalize(n-(east*slope.x+south*slope.y)*(1.-path));

    let earth=evening(mix(ground*1.3,ground,frost),normal);
    let lamp=max(0.,v.uv.y);
    let lamp_light=pow(max(f.lamps.rgb,vec3f(0.)),vec3f(2.2))*(1.-.96*f.air.x)*lamp*(.13+.093*detail);
    let contact=clamp(v.uv.y,-1.,0.);
    var land=Land((earth+ground*lamp_light*2.)*(1.+.64*contact)*(1.-wet*.26),ground*(1.+.4*contact),normal);
    if gloss>0. {
        let glance=pow(1.-saturate(-dot(gaze,normal)),4.);
        land.lit+=gloss*(.035+.55*glance)*heavens(reflect(gaze,normal));
    }
    return land;
}
// How far the paving of the quays and lots covers the ground. horizon.rs draws
// every triangle this can reach with the program for stone.
fn paved_share(v:Varying,turf:f32)->f32 {
    return (1.-smoothstep(6.95,7.55,v.uv.x+.31*turf))*smoothstep(.24,.99,v.uv.x)*smoothstep(0.,.2,v.params.x);
}
fn spume(p:vec2f,aa:f32)->f32{
    let c=floor(p);
    let seed=grain(c+63.);
    let bead=fract(p)-(.15+.7*vec2f(grain(c),grain(c-9.)));
    let size=.044+.137*seed;
    let radius=length(bead);
    let falloff=1.-smoothstep(size*.43,size+.025+aa*.45,radius);
    return falloff*seed*seed*min(1.,size/max(.001,aa*.74));
}
fn river_light(v:Varying,base:vec3f,n:vec3f,pixel:f32,uv:vec2f,metric:mat2x2f)->vec3f{
    let p=v.intrinsic.xz;
    let t=f.screen.w;
    let view=normalize(f.eye_time.xyz-v.p);
    let wind=fibres(p*vec2f(.87,3.54)+vec2f(t*.65,t*.39));
    let capillary=fibres(p*vec2f(2.6,12.3)+vec2f(-t*.49,1.32*t));
    // Transport trapped air with the moving surface. Two incommensurate
    // scales, broken by shear, keep an eddy from looking like a halftone.
    let wake=wakeAt(p);
    let wakePower=length(wake.xy)+abs(wake.z)*2.1;
    var froth=0.;
    var ripple=wake.xy*6.4;
    if (wake.w+wakePower>.002) {
        let shear=vec2f(fibres(p*13.+wake.xy),fibres(p*22.-wake.z*9.))-.5;
        let churn=fibres(p*5.4+shear*.86+wake.xy*.1);
        let spray=p+.030*shear+.026*wake.xy+vec2f(.31,.16)*wake.z;
        let beads=spume(spray*63.,pixel*63.)+.71*spume(vec2f(spray.x+spray.y,spray.x-spray.y)*83.,pixel*118.);
        let cut=fibres(spray*143.+4.*wake.xy);
        let white=smoothstep(.24,.74,cut*.61+churn*.43+shear.x*.29);
        let air=smoothstep(.011,.25,wake.w+.084*wakePower);
        let crest=smoothstep(.022,.27,wakePower)*(.084+.42*white*white);
        froth=(air*(.027+beads*1.4)+crest*(.17+1.56*beads))*white;
        ripple+=min(1.,wake.w+1.6*wakePower)*vec2f(cut-.5,shear.x)*1.04;
    }
    // Wavelengths in the local chart. The gradient is carried through the
    // same inverse-transpose as geometry, including the stretched arc.
    let far=smoothstep(.042,.29,pixel);
    let depth=max(0.,v.uv.x);
    let shore=1.-smoothstep(.015,.45,depth);
    let fade=smoothstep(.02,.51,depth);
    let tide=f.screen.w;
    // Two out-of-phase samples keep the pattern moving downstream
    // through a bend, without infinitely stretching the texture.
    let water=streamAt(p);
    let speed=water.xy;
    let rate=fract(tide*.43);
    let other=fract(rate+.5);
    let w=1.-abs(rate*2.-1.);
    let a=p-(rate-.5)*speed*2.32558;
    let b=p-(other-.5)*speed*2.32558;
    let gust=fibres(p*vec2f(.27,.59)+1.9*wind);
    let swell=riverSwell(p);
    // The second phase is turned and stretched, so that no crest comes round
    // again one tile further on.
    let turned=mat2x2f(.0650,.0489,-.0489,.0650);
    let cross=textureSampleGrad(waves,tiles,turned*b,0,turned*metric[0],turned*metric[1]);
    let swellPeak=mix(vec4f((cross.xy*turned)*12.3,cross.zw),
                 textureSampleGrad(waves,tiles,a/9.6,0,metric[0]/9.6,metric[1]/9.6),w);
    let cap=mix(textureSampleGrad(waves,tiles,b/1.12,1,metric[0]/1.12,metric[1]/1.12),
                textureSampleGrad(waves,tiles,a/1.12,1,metric[0]/1.12,metric[1]/1.12),w);
    // Gusts roughen the river in long patches and leave slicks between them.
    let slick=smoothstep(.36,.62,.7*fibres(p*vec2f(.041,.060)+tide*vec2f(.021,.013))+.3*fibres(p*vec2f(.17,.23)-tide*.03));
    let breeze=.30+.95*slick;
    let short=breeze*swellPeak.xy*(.59+.87*gust)+cap.xy*(.52+1.21*gust+water.z+.74*f.fabric.y);
    let slope=fade*(swell.xy+short*f.flow.y*(1.+water.z*.5)/sqrt(w*w+(1.-w)*(1.-w))+.18*ripple+weather_river_slope(p,pixel));
    let normal=normalize(bendNormal(vec3f(-slope.x,1.,-slope.y),v.intrinsic));
    let ray=reflect(-view,normal);
    let incident=saturate(dot(normal,view));
    let fresnel=.046+.88*pow(saturate(1.-incident),4.02)+min(.067,wakePower*.43);
    let run=dot(p,f.bend.xy)-f.hinge.x;
    let tilt=abs(f.bend.z)*clamp(run+3.,0.,f.hinge.y);
    let planar=select(0.,1.-smoothstep(.0,.30,tilt),f.scene.z<.5);
    var image=vec3f(0.);
    if planar>0. {
        // Project the perturbed ray into the actual mirror camera. A
        // stand-in distance keeps reflected detail pinned at the shore.
        let distanceToScene=clamp(4.6/max(ray.y,.108),1.,43.);
        let reflected=f.vp*vec4f(v.p+reflect(ray,vec3f(0.,1.,0.))*distanceToScene,1.);
        let q=clamp(.5+reflected.xy*vec2f(.5,-.5)/max(.01,reflected.w),vec2f(.002),vec2f(.998));
        // Ripples too small to draw still tilt the mirror towards the eye
        // and away from it, which pulls every light out into a long streak.
        let tilt=mix(.0012,.030,smoothstep(.006,.11,pixel))*breeze*f.flow.y;
        let long=vec2f(.0004+.02*tilt,tilt*f.screen.z*2.);
        let phase=fract(7.13*cap.w+3.7*swellPeak.w)-.5;
        var total=0.;
        for(var i=0;i<7;i++) {
            let k=(f32(i)-3.+phase)/3.;
            let share=exp(-1.6*k*k);
            let o=vec2f(long.x*sin(f32(i)*2.4),long.y*k);
            image+=share*textureSampleLevel(estuary,clamp_linear,clamp(q+o,vec2f(.002),vec2f(.998)),0.).rgb;
            total+=share;
        }
        image/=total;
    }
    if planar<1. {
        // Real world sky through the gap. Broad scattered light fills
        // opposing stretches of water which can't reflect the sky.
        let side=smoothstep(-.17,.18,ray.y);
        let air=mix(vec3f(.021,.035,.091),vec3f(.183,.225,.298),f.air.x);
        let sky=mix(air*.3,dome(normalize(vec3f(ray.x,max(.018,ray.y),ray.z)))*.62,side);
        var reflected=sky;
        if f.scene.z<.5 && tilt>.001 && pixel<.39 {
            reflected=mix(riverProbe(v.p+.042*n,ray,sky),sky,smoothstep(.12,.39,pixel));
        }
        image=mix(reflected,image,planar);
    }
    let foam=(1.-smoothstep(.009,.067+pixel*.21,abs(depth-.052-.051*capillary)))*smoothstep(.48,.78,wind);
    let visibility=sunlit(v.p,n);
    var transmittance=riverBed(v,normal,n,view,base,depth,pixel,visibility,tide);
    if f.air.x>0. {
        // Sunlit alpine river scatter: clean emerald-turquoise depth instead of midnight ink.
        let water_scatter=vec3f(.032,.118,.152)*f.air.x*(.42+.58*visibility)*(1.-.45*shore);
        transmittance+=water_scatter*mix(vec3f(1.),f.sky_tint.rgb,.5);
    }
    let nl=dot(normal,f.moon.xyz);
    let lobe=1.-saturate(dot(ray,f.moon.xyz));
    let disk=max(.004,f.moon.w);
    let power=1./(.88*disk*disk+.00006+.0019*far);
    let core=exp(-power*lobe)*(.09+.91/(1.+far*19.));
    let ring=1./(1.+141.*lobe);
    let spec=34.*core+.96*ring*ring;
    // Resolve isolated points of the glitter path around the solar image.
    // A broad wash comes from unresolved facets. Keep the same moving
    // crest phase in the pinpoints, so they don't sparkle in shadow.
    let variance=mix(.0018,.00031,smoothstep(.1,.82,incident));
    let hot=exp(-lobe/(.002+variance));
    let fragment=abs(cap.w)*.123+abs(swellPeak.w)*.48;
    let facets=smoothstep(.72,1.23,fragment)*clamp(f.flow.y,0.,1.);
    let auric=select(vec3f(1.,.69,.49),mix(vec3f(1.,.69,.49),key_colour()*.55,f.air.x),f.air.x>0.);
    let sparkle=(auric*spec+vec3f(1.,.91,.83)*hot*facets*(10.+31.*facets))*
        saturate(f.moon.w*52.)*visibility*smoothstep(-.01,.13,nl)*(.13+.87*f.air.x);
    let lights=pow(max(f.lamps.rgb,vec3f(0.)),vec3f(2.2))*vec3f(.22,.85,.95)*max(v.uv.y,0.)*.018*select(1.,1.-f.air.x,f.air.x>0.);
    var lamps=vec3f(0.);
    if f.scene.z<.5 && pixel<.26 {
        lamps=quayLights(v,normal,view,n,pixel)*(1.-smoothstep(.14,.26,pixel));
    }
    // Foam is white only in the light that falls on it. Where the river runs
    // fast it is drawn out into torn threads.
    var white=max(.8*foam,water.z*water.z*smoothstep(.5,1.41,-swellPeak.w));
    if white>.01 {
        let drawn=p+.05*vec2f(wind,capillary);
        let torn=.5*fibres(drawn*vec2f(9.,17.))+.5*fibres(drawn*vec2f(29.,41.)+7.);
        white*=mix(.35,smoothstep(.50,.68,torn),1.-smoothstep(.015,.06,pixel));
    }
    let above=overhead();
    let shine=mix(above,vec3f(dot(above,vec3f(.3,.5,.2))),.6)*2.2+key_colour()*visibility*saturate(f.moon.y)*.6+lamps*.35;
    let sheen=mix(transmittance,image,min(1.,fresnel))*(1.-.10*shore);
    return sheen+lamps+sparkle+lights+shine*(white+froth)*(.43+capillary);
}
// Centre a running bond on the crest. The same authored metres drive
// joints, dressed edges, inlay and both rows of lamps after a district edit.
fn bridge_finish(v:Varying,base:vec3f,pixel:f32)->vec3f {
    let p=v.local.xz;
    let side=abs(p.x);
    let aa=clamp(pixel*.45,.0007,.05);
    let fine=1.-smoothstep(.018,.094,pixel);
    let size=vec2f(.78,.412);
    var uv=p/size+vec2f(.5,.5);
    uv.x+=floor(uv.y)*.5;
    let slab=grain(floor(uv)+vec2f(18.,51.));
    let cell=fract(uv)-.5;
    let margin=(.5-abs(cell))*size;
    let pore=mix(.5,fibres(p*104.),1.-smoothstep(.004,.022,pixel));
    let joint=min(margin.x,margin.y)+.0038*(pore-.5);
    let bed=smoothstep(.005-aa,.009+aa,joint);
    let bevel=bed*(1.-smoothstep(.01,.023+aa,joint));
    let rake=select(-sign(cell.y),sign(cell.x),margin.x<margin.y);
    let cloud=fibres(p*vec2f(3.6,5.1)+slab*23.);
    let veins=fibres(p*vec2f(7.1,15.3)+cloud*2.63);
    let calcite=1.-smoothstep(.012,.074+aa*3.,abs(veins-.49));
    let grainy=.59+.26*slab+.24*cloud+.29*pore+.13*calcite*fine;
    let finish=grainy*(.29+.71*bed)+(.09+.36*rake)*bevel;
    let colour=mix(vec3f(.86,.95,1.13),vec3f(1.16,1.,.81),slab);
    var stonework=base*mix(vec3f(.93),colour*finish,1.-smoothstep(.06,.21,pixel));

    // A recessed basalt band with two brass fillets and a lozenge set
    // into every second stone. Preserve the iron sill's contact shadow.
    let rim=abs(side-1.229);
    let band=1.-smoothstep(.076-aa,.088+aa,rim);
    let fillet=1.-smoothstep(.005-aa,.012+aa,abs(rim-.077));
    let mark=rim+.72*abs(fract(p.y/(2.*size.y)+.5)-.5)*(2.*size.y);
    let lozenge=1.-smoothstep(.004-aa,.01+aa,abs(mark-.041));
    let stud=1.-smoothstep(.007-aa,.017+aa,mark);
    let brass=saturate(fillet+fine*(lozenge+stud))*(1.-smoothstep(.03,.12,pixel));
    stonework*=mix(vec3f(1.),vec3f(.21,.27,.34),band);
    let metal=vec3f(.62,.348,.127)*(.69+.39*pore+.17*cloud);
    stonework=mix(stonework,metal,brass);
    let foot=1.-smoothstep(1.22,1.408,side);
    let snow=f.weather.y*smoothstep(.74,1.34,side+.14*(cloud-.5));
    return mix(stonework,vec3f(.61,.67,.78),snow)*(.32+.68*foot);
}
fn bridge_light(v:Varying,albedo:vec3f,n:vec3f,pixel:f32)->vec3f {
    let p=v.local.xz;
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let eye=normalize(f.eye_time.xyz-v.p);
    let wet=fibres(p*vec2f(9.3,2.16));
    let film=smoothstep(.30,.72,wet*.5+.5*fibres(p*vec2f(1.3,.8)+4.));
    let relief=normalize(n+(vec3f(wet,.5,fibres(p*7.7))-.5)*.05*(1.-film)*(1.-smoothstep(.04,.18,pixel)));
    let edge=pow(1.-saturate(dot(eye,relief)),5.);
    let lamps=street_lamps(v,relief,eye,mix(.13,.02,film),.03,true);
    var sun_glint=vec3f(0.);
    if f.air.x>0. {
        let hv=eye+f.moon.xyz;
        let half_v=hv*inverseSqrt(max(1e-8,dot(hv,hv)));
        let spec=pow(saturate(dot(relief,half_v)),mix(28.,180.,film));
        sun_glint=key_colour()*spec*film*sunlit(v.p,n)*.45*f.air.x;
    }
    return albedo*town_light(lamps.field*1.8,relief,up,sunlit(v.p,n),1.)*(1.-.35*film)
        +lamps.shine*(.35+.65*film)*(1.-f.air.x)+sun_glint+roof_sky(reflect(-eye,relief),up)*(.03+.8*edge)*(.3+.7*film);
}

fn redwood(v:Varying,base:vec3f,n:vec3f,pixel:f32)->vec3f{
    let p=v.local;
    let top=v.uv.x>.5;
    let panel=top && v.params.x>.14 && v.params.x<.23 && abs(p.x)<.92;
    let q=select(vec2f(p.z,p.y+p.x),vec2f(p.x,p.z),panel);
    let whorl=fibres(q*vec2f(1.8,8.8));
    let ring=fibres(q*vec2f(4.2,44.)+vec2f(whorl,whorl*3.1));
    let satin=1.-smoothstep(.011,.064,pixel);
    let seam=max(0.,.5*v.params.x-abs(p.z-v.params.z));
    let joint=select(1.,smoothstep(0.,.006+pixel*.58,seam),panel);
    let light=mix(.52,1.,joint)*(.76+.4*whorl+.52*satin*(ring-.5));
    let eye=normalize(f.eye_time.xyz-v.p);
    let rim=pow(1.-saturate(dot(n,eye)),3.);
    let luster=vault(reflect(-eye,n))*(.035+.21*rim)*light;
    let reflected=vec3f(.31,.062,.19)*smoothstep(.48,1.,abs(p.x))*(.42+.58*whorl);
    return evening(base,n)*light+luster+reflected*.51;
}

// The rim lies behind the last hills. Keep it there as the valley rises.
// Only a returning tail can overhang the hotel. Project its centre line
// (bendPoint at height zero) so everything above a footprint fades together.
fn valley_edge(p:vec2f)->f32 {
    let rim=smoothstep(610.,690.,max(abs(p.x),abs(p.y)));
    let back=2.*f.hinge.z*f.hinge.z-1.; // -cos(turn)
    if back<=0. {return rim;}
    let station=dot(p,f.bend.xy);
    let tail=station-f.hinge.x-f.hinge.y;
    let end=f.hinge.x+2.*f.hinge.z*f.hinge.w/f.bend.z;
    // Leave at least 14 m of scenery beyond WALK_LIMIT even on tight turns.
    let past=min(tail*back-end,station-91.);
    return max(rim,smoothstep(14.,60.,past));
}

// Air settles in the valley. A thin even haze reaches every height, a denser
// layer lies over the water, and banks of mist drift across the river plain.
fn valley_air(v:Varying,lit:vec3f,delta:vec3f,d:f32)->vec3f {
    // A painted backdrop keeps its hills in silhouette.
    let haze=(f.air.y*(.30+.70*f.air.y)+.04)*(1.-.45*f.air.x)*(1.-.72*painted());
    let here=max(0.,f.eye_time.y-f.channel.z);
    let there=max(0.,v.p.y-f.channel.z);
    let rise=there-here;
    let mean=select((exp(-here/15.)-exp(-there/15.))*15./rise,exp(-here/15.),abs(rise)<.05);
    let run=max(0.,d-14.);
    var depth=haze*run*(.00120+.0036*mean);
    let low=exp(-there*.17)*smoothstep(70.,240.,d);
    if low>.01 {
        let at=v.p.xz+f.eye_time.w*vec2f(.55,.12);
        let bank=fibres(at*.0125)*.62+fibres(at*vec2f(.031,.047)+7.)*.38;
        depth+=haze*low*smoothstep(.34,.74,bank)*1.15;
    }
    var sheet=0.;
    // Sheets of mist lie in the hollows behind each ridge, higher up the
    // further back they are. A ridge in front of one stands clear of it.
    if d>150. {
        // The height shifts the pattern, or it would run down steep ground in streaks.
        let at=v.p.xz*.0074+v.p.y*vec2f(.013,-.009)-f.eye_time.w*vec2f(.0021,.0004);
        let torn=fibres(at)*.65+fibres(at*2.7+5.)*.35;
        let level=vec3f(15.,33.,58.)+vec3f(10.,16.,24.)*(torn-.5);
        let below=smoothstep(level+vec3f(3.,5.,8.),level-vec3f(5.,8.,12.),vec3f(there));
        let behind=smoothstep(vec3f(165.,245.,345.),vec3f(215.,320.,430.),vec3f(d));
        sheet=haze*dot(below*behind,vec3f(.8,1.1,1.4))*smoothstep(.22,.74,torn);
    }
    let ray=delta/max(d,.001);
    let through=exp(-vec3f(.86,1.,1.24)*depth);
    let air=air_light(ray);
    let far=lit*through+air*f.sky_tint.rgb*(1.-through);
    let mist_key=select(mix(.10,.36,f.air.x),mix(.10,.14,f.air.x),f.air.x>0.);
    var misty=mix(far,(air*mix(1.35,.72,f.air.x)+key_colour()*mist_key)*f.sky_tint.rgb,1.-exp(-sheet));
    // The mist over the streets holds the light of the lamps and signs below.
    let town=f.foothills.z*(1.-f.air.x)*smoothstep(38.,95.,d)*(1.-smoothstep(.001,.012,abs(f.bend.z)));
    if town>0. {
        let level=max(.05,length(ray.xz));
        let at=f.eye_time.xyz+ray*min(d,62./level);
        let low=exp(-max(0.,at.y-f.channel.z-3.)/7.)*smoothstep(24.,46.,length(at.xz));
        let drift=fibres(at.xz*.055+f.eye_time.w*vec2f(.011,.004));
        // Little of it on the mountains, because the sky beside them has none.
        misty+=gas_hue()*haze*town*low*(.35+1.3*drift)*mix(.34,.07,smoothstep(130.,320.,d));
    }
    let fogged=weather_valley_air(misty,delta,d);
    // Spruces and the mountain train enter here directly, as well as the
    // terrain, water and town surfaces that come through outdoor_air.
    let edge=valley_edge(v.intrinsic.xz);
    if edge<=0. {return fogged;}
    return mix(fogged,beyond(normalize(delta)),edge);
}
fn outdoor_air(v:Varying,lit:vec3f)->vec3f {
    let delta=v.p-f.eye_time.xyz;
    return valley_air(v,lit,delta,length(delta));
}
// Which slopes carry forest. outskirts.rs plants the trees on the skyline by
// the same rule.
fn woods(p:vec2f,h:f32)->f32 {
    let n=.55*fibres(p*.0113+12.)+.30*fibres(p*.034+5.)+.15*fibres(p*.11+71.);
    let edge=.66-.34*f.foothills.w;
    let line=h+40.*(fibres(p*.021+33.)-.5);
    return smoothstep(edge-.018,edge+.018,n)*smoothstep(1.5,3.5,h)*(1.-smoothstep(34.,88.,line));
}
// Follow the view ray down through a stand of conifers. The plot is the square
// of the ground plane: angles are kept, and trees shrink with their distance
// from the hotel, so that a few hundred metres of hillside read as miles.
// Returns the side of the crown, its light, its own tint and the cover.
fn treetops(p:vec2f,grade:vec2f,view:vec3f,pixel:f32,stand:f32)->vec4f {
    let r=length(p);
    let turn=p/r;
    let scale=r/504.;               // plots in a metre
    let o=vec2f(p.x*p.x-p.y*p.y,2.*p.x*p.y)/1008.;
    let level=max(.02,length(view.xz));
    let back=-view.xz/level;        // from the ground towards the eye
    let e=vec2f(turn.x*back.x-turn.y*back.y,turn.x*back.y+turn.y*back.x);
    let climb=max(.07,-view.y/level-dot(grade,back));
    let aa=clamp(pixel*scale*.6,.02,.6);
    // Branches fade out before they pass under a pixel.
    let fine=1.-smoothstep(.05,.20,aa);
    var s=min(8.,2.5/climb);
    var cell=floor(o+e*s);
    let ahead=-e;
    let inv=1./max(abs(ahead),vec2f(.0001));
    var next=select(o+e*s-cell,1.-(o+e*s)+cell,ahead>=vec2f(0.))*inv;
    let scrub=stand<.3;
    let gaps=select(.18,.55,scrub);
    var clear=1.;
    var seen=vec3f(0.);
    for(var i=0;i<11;i++) {
        let seed=grain(cell+.5);
        // Clearings open and close from one plot to the next.
        if seed<stand*(1.-gaps+gaps*sin(cell.x*.61+2.*sin(cell.y*.37))) {
            let more=fract(vec3f(seed)*vec3f(317.7,911.3,533.9));
            let axis=cell+.22+.56*more.xy-o;
            let at=dot(axis,e);
            let off=e.x*axis.y-e.y*axis.x;
            // One in six is a beech or a maple with a round, paler crown.
            // Outside the woods most of what grows is scrub.
            let bush=scrub && more.x<.85;
            let leafy=bush || fract(more.x*17.3+more.y*5.1)<.17;
            let tall=(.9+1.6*more.z)*select(select(1.,.72,leafy),.30,bush);
            let up=climb*at/tall;
            var tuft=.5;
            var twig=.5;
            if fine>0. && abs(off)<.7 && up>-.03 && up<1. {
                let leaf=vec2f(off,climb*at)+seed*311.;
                tuft=mix(.5,.5*fibres(leaf*7.)+.5*fibres(leaf*17.),fine);
                // Branches hang, step in towards the leader, out of turn on
                // each side, and each tier keeps the light off the one below.
                twig=mix(.5,fract(up*tall*3.4+abs(off)*1.1+seed*9.+select(0.,.5,off>0.)),fine);
            }
            let ball=select(1.9*up-.92,up,bush);
            let edge=select((1.-up)*(1.13-.42*twig),sqrt(max(0.,1.-ball*ball))*(.55+.70*tuft),leafy);
            let reach=(.52+.12*more.x)*edge*select(1.,.35+.75*more.z,bush);
            let hit=smoothstep(aa,-aa,abs(off)-reach)*step(-.03,up)*step(up,1.);
            let lit=(select(.45,.75,bush)+1.05*up)*select((1.23-.46*twig)*(.65+.7*tuft),1.6*tuft,leafy);
            seen+=clear*hit*vec3f(off/max(reach,.03),lit,select(.85*more.y,.9+.5*more.y,leafy));
            clear*=1.-hit;
        }
        if clear<.05 || min(next.x,next.y)>s+.6 {break;}
        if next.x<next.y {cell.x+=sign(ahead.x);next.x+=inv.x;}
        else {cell.y+=sign(ahead.y);next.y+=inv.y;}
    }
    return vec4f(seen/max(.001,1.-clear),1.-clear);
}
// Light from the whole sky on a slope, as mountain_light sees it.
fn country_sky(n:vec3f,view:vec3f)->vec3f {
    if f.air.x>0. {
        let day=f.air.x;
        // Keep sky shadow fill rich cobalt-blue yet well below direct sun so
        // alpine peaks and valley forests read with real sunlit relief.
        let above=overhead()*mix(5.4,1.45,day);
        let flat=view.xz*inverseSqrt(max(1e-8,dot(view.xz,view.xz)));
        let turned=saturate(.42-.58*dot(n.xz,flat));
        let back=heavens(normalize(vec3f(-view.x,.10,-view.z)))*turned*(1.-.75*day);
        let bounce=vec3f(.085,.082,.068)*day*(1.-.45*saturate(n.y));
        return (above*(.45+.75*n.y)+back*.85)*(1.9-1.05*day)+bounce;
    }
    let above=overhead()*mix(5.4,3.,f.air.x);
    let flat=view.xz*inverseSqrt(max(1e-8,dot(view.xz,view.xz)));
    let turned=saturate(.42-.58*dot(n.xz,flat));
    let back=heavens(normalize(vec3f(-view.x,.10,-view.z)))*turned*(1.-.75*f.air.x);
    return (above*(.45+.75*n.y)+back*mix(vec3f(.30,.62,.80),vec3f(.85),f.air.x))*(1.9-.9*f.air.x);
}
// Moonlight is faint beside the blue hour. The hills take more of it than the
// town does, so that they show which way they face.
fn country_key()->f32 {return mix(3.4,1.25,f.air.x);}
// Shadows of the cloud deck, sliding over the hills with the wind.
fn cloud_shade(p:vec2f)->f32 {
    let q=p*.0072-f.eye_time.w*vec2f(.0125,.0048);
    let cloud=.68*fibres(q)+.32*fibres(q*2.9+7.);
    return mix(1.,smoothstep(.62,.40,cloud),saturate(f.clouds.x*1.7));
}
// Pasture, lanes and rock, where the forest leaves them in view.
fn meadow(v:Varying,base:vec3f,n:vec3f,pixel:f32,size:f32,broad:f32,patchy:f32,steep:f32,lane:f32)->Land {
    let p=v.intrinsic.xz;
    let r=length(p);
    let h=v.intrinsic.y-f.channel.z;
    let fine=mix(.5,fibres(p*.61/size),1.-smoothstep(.5,1.6,pixel/size));
    // Hay meadows in strips of different ages, divided by lanes.
    let field=mat2x2f(.88,.47,-.47,.88)*p*vec2f(.030,.052)/size+vec2f(1.5,.9)*broad;
    let strip=grain(floor(field));
    let hay=mix(vec3f(.058,.084,.030),vec3f(.205,.182,.078),.55*strip+.45*patchy);
    // Hedges and walls divide them, with gaps, so that no line runs on.
    let margin=1.-smoothstep(.44,.48,max(abs(fract(field.x)-.5),abs(fract(field.y)-.5)))*smoothstep(.40,.62,fibres(p*.19/size+60.))*.7;
    let rows=1.+.16*sin(field.y*62.)*(1.-smoothstep(.12,.30,pixel/size));
    let pasture=mix(hay,base,.18)*(.66+.68*strip*strip)*(.70+.42*fine)*rows*(.45+.55*margin);
    var ground=mix(pasture,vec3f(.17,.145,.115),.5*lane);
    var normal=n+vec3f(patchy-.5,0.,fine-.5)*.30;
    let bluff=steep+.0016*max(0.,h-46.);
    if bluff>.12 {
        // Beds of rock weather to different depths. Some stand out along the
        // whole face and others are lost under scree, or the hill would be
        // ruled like paper.
        let level=v.intrinsic.y/size+5.*patchy+3.*broad;
        let bed=fibres(vec2f(level*.31,.013*(p.x+p.y)));
        let strata=mix(.5,fibres(vec2f(level*.83+9.,.021*(p.x-p.y))),.25+.75*smoothstep(.4,.7,bed));
        // Ribs and chimneys run down the rock, too fine for the mesh. Most
        // faces in view fall towards the town, so its bearing runs across them.
        let turn=p/max(r,1.);
        let across=140.*atan2(p.x,select(-p.y,1.,r<1.));
        let rib=(fibres(vec2f(across*.23,v.intrinsic.y*.03/size))-.5)
            +.6*(fibres(vec2f(across*.61,v.intrinsic.y*.09/size+9.))-.5)*(1.-smoothstep(1.,3.,pixel/size));
        let stone=mix(vec3f(.070,.066,.070),vec3f(.215,.200,.185),.22*strata+.25*bed+.30*fine+.5*rib+.10);
        let crag=smoothstep(.20,.36,bluff+.16*(strata-.5));
        ground=mix(ground,stone,crag);
        normal+=(vec3f(-turn.y,0.,turn.x)*rib*2.3+vec3f(0.,(strata-.5)*.5,0.))*crag;
    }
    return Land(vec3f(0.),ground,normalize(normal));
}
// Pasture, forest, rock and lanes beyond the last walkable street.
fn country_light(v:Varying,base:vec3f,n:vec3f,pixel:f32,delta:vec3f,d:f32)->vec3f {
    let p=v.intrinsic.xz;
    let h=v.intrinsic.y-f.channel.z;
    let view=delta/max(d,.001);
    let r=length(p);
    let size=140./max(140.,r);      // the same perspective as the trees
    let steep=1.-n.y;
    let broad=fibres(p*.021+40.);
    let patchy=fibres(p*.083/size+3.);
    let lane=smoothstep(.016,.006,abs(broad-.5))*smoothstep(.45,.2,steep);

    var wood=smoothstep(.38,.26,steep)*(1.-lane);
    if wood>0. {wood*=woods(p,h);}
    let stand=max(.95*wood,.20*smoothstep(.46,.36,steep)*(1.-lane)*smoothstep(1.5,3.5,h)*smoothstep(104.,80.,h));
    var cover=0.;
    var green=vec3f(0.);
    var crown=n;
    if stand>0. {
        // Under one pixel the trees become the average of the same stand.
        let lod=smoothstep(.55,1.3,pixel*r/504.);
        var tree=vec4f(0.);
        if lod<1. {tree=treetops(p,-n.xz/max(.2,n.y),view,pixel,stand);}
        let flat=view.xz*inverseSqrt(max(1e-8,dot(view.xz,view.xz)));
        let right=vec3f(-flat.y,0.,flat.x);
        let toward=vec3f(-flat.x,0.,-flat.y);
        crown=mix(normalize(-right*tree.x*.85+toward*.55+vec3f(0.,.42,0.)),n,lod);
        let night=mix(vec3f(.012,.026,.019),vec3f(.034,.052,.026),tree.z);
        let noon=mix(vec3f(.020,.042,.015),vec3f(.048,.074,.024),tree.z);
        green=mix(mix(night,noon,f.air.x)*tree.y,mix(vec3f(.016,.028,.017),vec3f(.024,.046,.016),f.air.x),lod);
        cover=mix(tree.w,.97*wood,lod);
    }
    var ground=green;
    var normal=crown;
    if cover<.96 {
        let open=meadow(v,base,n,pixel,size,broad,patchy,steep,lane);
        ground=mix(open.albedo*mix(1.,.34,wood),green,cover);
        normal=normalize(mix(open.normal,crown,cover));
    }
    // Snow on the highest crests.
    let snow=smoothstep(104.,128.,h+44.*(patchy-.5)-70.*steep+f.weather.y*110.);
    let snow_col=select(vec3f(.66,.73,.84),mix(vec3f(.66,.73,.84),vec3f(.86,.88,.90),f.air.x),f.air.x>0.);
    ground=mix(ground,snow_col,snow);

    let sky=v.params.y;
    let patchy_sun=cloud_shade(p);
    let ckey_gain=select(country_key(),mix(country_key(),1.05,f.air.x),f.air.x>0.);
    let key=key_colour()*ckey_gain*patchy_sun*min(v.params.z,sunlit(v.p,n))*max(0.,dot(normal,f.moon.xyz));
    return ground*(country_sky(normal,view)*sky*sky*(.62+.42*patchy_sun)+key)*f.sky_tint.rgb;
}
// The fringe of trees that outskirts.rs plants on each crest, in the light and
// colours of the forest below it.
fn spruce_light(v:Varying,n:vec3f,view:vec3f)->vec3f {
    let tier=(.45+1.05*v.uv.y)*(.70+.58*v.uv.x);
    var green=mix(vec3f(.012,.026,.019),vec3f(.034,.052,.026),v.params.z)*tier;
    let ckey_gain=select(country_key(),mix(country_key(),1.05,f.air.x),f.air.x>0.);
    var key=key_colour()*ckey_gain*cloud_shade(v.intrinsic.xz)*(.25+.75*max(0.,dot(n,f.moon.xyz)));
    if f.air.x>0. {
        green=mix(green,mix(vec3f(.020,.042,.015),vec3f(.048,.074,.024),v.params.z)*tier,f.air.x);
        key=key_colour()*ckey_gain*cloud_shade(v.intrinsic.xz)*mix(.25+.75*max(0.,dot(n,f.moon.xyz)),.16+.88*max(0.,dot(n,f.moon.xyz)),f.air.x);
    }
    return green*(country_sky(n,view)+key)*f.sky_tint.rgb;
}

// Moon, sun and the open sky over anything that grows or lies on the land.
fn under_sky(v:Varying,style:u32,night:vec3f,albedo:vec3f,relief:vec3f,n:vec3f)->vec3f {
    let day=f.air.x;
    if style==39u {
        if day>0. {
            let off=1.-smoothstep(.25,.82,day);
            let glass=vec3f(.24,.30,.38)+key_colour()*.18*saturate(dot(n,f.moon.xyz));
            return night*off+glass*day*.55;
        }
        return night*(1.-day*.93);
    }
    var lit=night;
    let terrain=style==35u;
    let sky=select(1.,v.params.y,terrain);
    let visible=min(sunlit(v.p,n),select(1.,v.params.z,terrain));
    if day>0. {
        // Retire the night lighting completely by noon and replace it with
        // directional sun, cool sky shadow fill and sunlit leaf translucency.
        if terrain {
            lit*=mix(vec3f(.21,.29,.46),vec3f(1.),sky*sky);
        }
        let neon=smoothstep(.13,.52,max(lit.r,max(lit.g,lit.b)));
        lit*=mix(.63+.37*visible,1.,neon);
        lit*=(1.-day)*(1.-.45*day);
        let sky_fill=mix(vec3f(.13,.17,.24),vec3f(.26,.42,.72),.5+.5*relief.y)*sky*(.55+.45*sky);
        let bounce_fill=vec3f(.14,.12,.09)*(1.-.5*saturate(relief.y))*sky;
        let sun_direct=key_colour()*visible*saturate(dot(relief,f.moon.xyz))*1.05;
        let indirect=select(albedo,albedo*(.44+.78*saturate(v.local.y)),style==37u);
        var day_lit=indirect*(sky_fill+bounce_fill+sun_direct);
        if style==37u {
            // Sunlight filtering through leaves and foliage crowns.
            let view=normalize(v.p-f.eye_time.xyz);
            let through=pow(saturate(dot(view,f.moon.xyz)),3.)*visible;
            day_lit+=indirect*key_colour()*vec3f(.95,1.15,.55)*through*.38;
        }
        return (lit+day*day_lit)*mix(vec3f(1.),f.sky_tint.rgb,.73);
    }
    // Occluded valleys keep a cool skylight fill. Soft local contact
    // from trees and masonry is independent of this long-range pass.
    if terrain {
        lit*=mix(vec3f(.21,.29,.46),vec3f(1.),sky*sky);
        lit+=day*albedo*vec3f(.18,.25,.36)*sky*(1.-visible);
    }
    let sun=.105+visible*1.51*saturate(dot(relief,f.moon.xyz));
    let neon=smoothstep(.13,.52,max(lit.r,max(lit.g,lit.b)));
    lit*=mix(.63+.37*visible,1.,neon);
    lit*=1.-day*.45;
    let indirect=select(albedo,albedo*(.38+.84*saturate(v.local.y)),style==37u);
    lit+=day*(indirect*sun*vec3f(1.18,1.12,1.)+vec3f(.008,.015,.023));
    return lit*mix(vec3f(1.),f.sky_tint.rgb,.73);
}
// How far the open country has replaced the ground of the town.
fn open_country(v:Varying)->f32 {
    return smoothstep(96.,150.,max(abs(v.intrinsic.x),abs(v.intrinsic.z)));
}
fn countryside(v:Varying,near:vec3f,base:vec3f,n:vec3f,pixel:f32)->vec3f {
    let plain=open_country(v);
    if plain<=0. {return near;}
    let delta=v.p-f.eye_time.xyz;
    return mix(near,country_light(v,base,n,pixel,delta,length(delta)),plain);
}

fn vista_light(v:Varying,style:u32,base:vec3f,n:vec3f,pixel:f32,screen_uv:vec2f,metric:mat2x2f)->vec3f {
    let delta=v.p-f.eye_time.xyz;
    let d=length(delta);
    if style==37u && v.params.y==5. {
        return valley_air(v,spruce_light(v,n,delta/max(d,.001)),delta,d);
    }
    // Most ground in view from the terrace is open country, and needs none of
    // the work below.
    let near=style!=35u || open_country(v)<1.;
    var lit=vec3f(0.);
    var albedo=base;
    var relief=n;
    switch style {
        case 95u: {lit=redwood(v,base,n,pixel);}
        case 35u: {
            if near {
                let land=land_light(v,base,n,pixel);
                lit=land.lit;
                // Daylight below has to see the same grass and earth.
                albedo=land.albedo;
                relief=land.normal;
            }
        }
        case 36u: {lit=river_light(v,base,n,pixel,screen_uv,metric);}
        case 37u: {
            let seeds=vec2f(v.params.z*36.,0.);
            // Bark, needles and leaf clusters stay on the moving branch
            // through district edits, wind, reflections and street folds.
            let q=select(v.p,v.local*vec3f(2.4,6.8,2.4),v.params.y<1.5);
            let needle=fibres(select(q.xz*4.23+q.y*6.83,
                q.xz*vec2f(11.8,-13.4)+q.y*vec2f(5.7,10.5),v.params.y<1.5)+seeds);
            let tuft=fibres(q.xy*2.73+q.z*1.38+seeds);
            let trunk=v.uv.x<0. && v.params.y<1.5;
            let frost=smoothstep(.36,.98,n.y)*f.weather.y*smoothstep(.42,.73,needle);
            if v.params.y==2. {
                let strata=fibres(v.p.xz*1.8+v.p.y*vec2f(7.1,8.8));
                let facets=fibres(v.p.xz*12.4+v.p.y*16.76);
                let veins=smoothstep(.28,.68,strata*.58+facets*.34+cos(v.p.y*12.+tuft*2.1)*.27);
                let lichen=smoothstep(.58,.91,tuft*.6+needle*.4)*smoothstep(.18,.96,n.y);
                let dry=mix(base,vec3f(.14,.17,.074),lichen);
                albedo=mix(dry,vec3f(.56,.62,.71),frost)*(.28+.45*tuft+.23*needle+.34*veins+.51*facets);
                let glint=pow(saturate(dot(reflect(normalize(delta),n),f.moon.xyz)),31.);
                lit=evening(albedo,n)*(.57+.57*saturate(v.local.y))+.113*glint*vec3f(.86,.74,.58);
            }else if trunk {
                let flutes=fibres((q.xz+q.y*.04)*37.);
                albedo=vec3f(.118,.069,.051)*(.74+.53*flutes+.41*tuft);
                lit=evening(albedo,n)*(.45+.61*saturate(v.local.y));
            }else if v.params.y==4. {
                // Garden drifts. UV encodes the organ and the distance
                // from its base. Preserve the dark soil between crowns.
                let seed=v.params.z;
                let tip=v.uv.y;
                let growth=saturate(1.59*v.local.y);
                let leaf=mix(vec3f(.012,.066,.047),vec3f(.14,.376,.031),.46*seed+.42*tuft);
                let rib=1.-smoothstep(.02,.135,abs(v.uv.x-.5));
                let blades=leaf*(.24+.37*needle+.91*growth+.18*rib)*select(1.,.34,v.uv.x<0.);
                let silk=base*(.57+.68*tip)+vec3f(.014)*tip*tip;
                let pollen=select(vec3f(.29,.064,.013)+tip*vec3f(.71,.49,.046),vec3f(.74,.55,.32),v.uv.x>5.5);
                let flower=select(silk,pollen*(.41+.72*tip),v.uv.x>3.5);
                albedo=mix(select(blades,flower,v.uv.x>1.5),vec3f(.72,.74,.89),frost);
                let dusk=(1.-smoothstep(.055,.51,f.air.x))*(1.-frost);
                let intensity=select(growth*(.42+4.14*tip*tip),select(1.87,.43,v.uv.x>5.5),v.uv.x>1.5);
                let glow=seed*seed*dusk*(.54+.68*tuft+.38*needle)*intensity;
                lit=evening(albedo,n)+albedo*(.056+glow);
            }else if v.params.y==3. {
                let seed=v.params.z;
                let growth=smoothstep(.015,.86,v.local.y);
                let back=saturate(dot(normalize(delta),f.moon.xyz));
                let rim=back*back*back;
                if v.uv.x>1.5 {
                    let petal=mix(vec3f(.98,.31,.39),vec3f(.97,.79,.62),smoothstep(.09,.52,seed));
                    let silk=mix(petal,vec3f(.54,.49,.94),smoothstep(.65,.95,seed));
                    let pollen=vec3f(1.,.43,.07);
                    let straw=vec3f(.72,.53,.28);
                    let pigment=select(silk,select(pollen,straw,v.uv.x>5.5),v.uv.x>3.5);
                    let face=mix(pigment,base,.26)*(.62+.53*v.uv.y);
                    albedo=mix(face,vec3f(.81,.78,.93),frost);
                    lit=evening(albedo,n)+albedo*(.053+.16*rim)*(.64+.36*v.uv.y);
                }else{
                    let vein=1.-smoothstep(.025,.13,abs(v.uv.x-.5));
                    let hue=mix(vec3f(.74,1.03,1.19),vec3f(1.18,1.12,.78),seed);
                    let leaf=base*hue*(.47+.92*growth+.23*vein+.37*tuft)*select(1.,.34,v.uv.x<0.);
                    let tint=mix(leaf,vec3f(.31,.39,.17),growth*(.062+.14*v.uv.y));
                    albedo=mix(tint,vec3f(.64,.73,.85),frost);
                    lit=evening(albedo,n)*(.52+.83*growth)+albedo*(.021+growth*(.071+.19*rim));
                }
            }else{
                let fine=1.-smoothstep(.033,.109,pixel);
                let density=v.params.z-.5;
                var detail=needle;
                var edge=0.;
                if v.uv.x>1.5 {
                    // Shoots break into separate strands, bending at the
                    // free end. Their attachment stays on the fork.
                    let t=v.uv.y;
                    let wind=sin(1.67*f.eye_time.w+seeds.x+q.x+q.z);
                    let u=(v.uv.x-2.+t*t*.062*wind)*5.1+.32*tuft+.24*needle;
                    let strand=grain(vec2f(floor(u),seeds.x));
                    let tip=.48+.52*strand;
                    // Vary each blade along the stem. The central rib stays
                    // continuous while alternating leaf pairs catch light.
                    let node=t*(11.+7.*strand)+strand+.28*needle;
                    let pair=grain(vec2f(floor(node),strand*73.));
                    let lane=fract(u)-.5;
                    let axis=abs(lane+.27*(strand-.5)*t+.24*(tuft-.5));
                    let blades=abs(fract(node-.63*axis+lane*.32)-.5);
                    let taper=1.-smoothstep(tip-.24,tip,t);
                    let leaf=mix(.24,(1.-1.86*blades)*(.14+.27*pair),fine);
                    if axis>=taper*(.19+.21*needle-.145*t+leaf) {discard;}
                    detail=.21*strand+.33*needle+.18*pair+.27*(1.-1.86*blades*fine);
                    edge=t;
                }else if v.params.y==1. {
                    // Drift the leaf groups along the lobe. Small sprays
                    // merge into the coarser silhouette as they recede.
                    let branch=v.uv*vec2f(16.7,15.3)+seeds+vec2f(tuft,needle)*1.56;
                    let spray=fibres(branch);
                    let cluster=.52*tuft+.48*needle;
                    let leaf=grain(floor(branch*1.64+q.xy*4.12+q.z*3.45));
                    let coverage=mix(cluster,.88*spray+.12*leaf,fine);
                    let r=length(v.uv*2.-1.);
                    edge=smoothstep(.12,.91,r);
                    if r>min(.79+.095*cluster,.083+1.23*coverage+.13*density)
                        || coverage+.11*needle<.403 {discard;}
                    detail=mix(smoothstep(.30,.84,coverage),leaf,.32*fine);
                }else{
                    let axis=abs(v.uv.x*2.-1.);
                    let along=v.uv.y;
                    let twig=vec2f(along+.48*axis,along-.51*axis)*vec2f(6.7,12.8);
                    let sprig=fibres(twig+seeds+vec2f(needle,tuft)*1.78);
                    // Shrinking upper boughs resolve fewer needles.
                    let pitch=2.*d/(f.screen.y*f.screen.z);
                    let scale=fine*(1.-.47*smoothstep(.042,.118,pitch/max(.25,1.12-v.local.y)));
                    let coverage=mix(.32*tuft+.68*needle,sprig,.68*scale);
                    let fringe=.025+.76*coverage+.33*needle+.10*tuft+.12*density;
                    if axis>fringe || coverage+.21*tuft<.322 || along>.51+.58*coverage+.22*tuft {discard;}
                    edge=along;
                    detail=mix(.35+.25*tuft,smoothstep(.23,.83,coverage),.68*scale);
                }
                // Soft lateral light separates whole crowns. Bright foliage
                // faces the key, while the dense core picks up cool sky fill.
                let tips=smoothstep(.24,.98,v.local.y);
                let sun=saturate(dot(n,f.moon.xyz)*.67+.33);
                let fresh=saturate(.49*v.params.z+.33*tips+.27*tuft+.28*sun-.24);
                // No two trees in a grove are the same age, and one limb
                // always turns before the rest.
                let peak=max(base.r,max(base.g,base.b));
                let own=grain(vec2f(floor(v.params.z*977.),5.));
                let limb=fibres(v.local.xz*vec2f(3.7,4.1)+v.local.y*vec2f(2.3,-1.7)+seeds);
                let pale=smoothstep(.45,.95,own)*.55+.35*smoothstep(.50,.80,limb);
                var tone=mix(base,mix(vec3f(peak),base,.42),pale)*(.62+.62*own);
                let turned=smoothstep(.57,.80,limb*.75+.40*fract(own*7.3));
                tone=mix(tone,tone*vec3f(.62,.95,.30)+peak*vec3f(.055,.050,.006),.80*turned);
                let gold=min(tone.b,max(0.,tone.g-tone.r));
                let hue=tone*vec3f(.96,.78,.82)+vec3f(.65,.08,-.53)*gold*fresh;
                let tuft_light=.27*tuft+.32*needle+.59*detail;
                let mottling=.15+1.95*tuft_light*tuft_light;
                let leaves=hue*mottling*(.62+.35*tips+.04*sun);
                albedo=mix(leaves,vec3f(.61,.67,.78),frost);
                let through=pow(saturate(dot(normalize(delta),f.moon.xyz)),4.);
                let scatter=(.18+.67*through)*(.28+.72*edge)*(.29+.71*tips)+.096*(1.-sun)*tips;
                lit=evening(albedo,n)*(.64+.42*tips+.34*detail)
                    +albedo*vec3f(1.46,1.,.58)*scatter;
                // The street lamps shine up into a crown and through its leaves.
                let field=lantern_field(v);
                lit+=albedo*lamp_hue*(max(0.,dot(n,field))+.40*length(field))*(.5+.8*detail)*7.4;
            }
        }
        case 60u: {
            let view=normalize(delta);
            let r=reflect(view,n);
            let sheen=pow(1.-saturate(abs(dot(view,n))),3.);
            let spec=pow(saturate(dot(r,f.moon.xyz)),mix(120.,12.,v.params.x));
            let metal=v.params.y;
            let glass=vault(r)*mix(vec3f(1.),base,.72*metal);
            // A farmhouse stands in the light of the hills, not of the town.
            let far=open_country(v);
            var falling=evening(base,n);
            if far>0. {
                let key=key_colour()*country_key()*max(0.,dot(n,f.moon.xyz));
                falling=mix(falling,base*(country_sky(n,view)+key),far*(1.-f.air.x));
            }
            let diffuse=falling*(.9+.22*fibres(v.p.xz+v.p.y));
            lit=diffuse+glass*(.047+.68*metal+.5*sheen)*(1.-.62*v.params.x);
            lit+=vec3f(1.,.8,.64)*spec*(1.-v.params.x)*(1.+metal);
            // Broad horizon and a warm key on polished metals. The sky contains
            // very small stars, so give curved surfaces a larger source.
            let horizon=exp(-6.2*abs(r.y-.12));
            let source=pow(saturate(dot(r,normalize(vec3f(-.41,.42,.81)))),21.);
            let crescent=pow(1.-saturate(abs(dot(n,view))),2.6);
            lit+=base*metal*(.21+horizon*1.22+source*2.2+1.2*crescent);
            lit+=v.params.z*base;
        }
        default: {
            lit=base*(5.26+.7*v.params.z);
            if v.params.x>.5 {
                let u=select(v.local.x,v.local.z,abs(v.local.x)>abs(v.local.z));
                let pane=vec2f(u,v.local.y);
                let hot=1.-smoothstep(.016,.49,length(pane*vec2f(1.,1.28)));
                let shade=.15+.85*smoothstep(0.,.39,.5-abs(u));
                let frost=.85+.29*fibres(pane*vec2f(13.,19.));
                let ribs=.92+.08*cos(59.*u)*(1.-smoothstep(.006,.028,pixel));
                lit=base*(.35+2.28*shade)*frost*ribs+mix(base,vec3f(1.),.48)*hot*5.;
            }
        }
    }
    if style!=36u && near {lit=under_sky(v,style,lit,albedo,relief,n);}
    if style==35u {lit=countryside(v,lit,base,n,pixel);}
    if style!=39u {lit+=weather_lightning_ground(v.p,relief,albedo,-delta/max(d,.001),select(.48,.12,style==36u || f.storm[0].x>.3),1.);}
    return outdoor_air(v,lit);
}
