// People. Skin, eyes, hair and clothing, and the light that is particular to
// them. The room's own lamps are gathered in light.wgsl.

// Hair ribbons are drawn from their centre line. The sheet has eight kinds of
// lock side by side, named by the whole part of the first coordinate.
struct Strand { along:vec3f, open:f32, tone:f32, height:f32, tip:f32, gloss:f32 }
var<private> strand:Strand;
fn lock_uv(uv:vec2f)->vec2f {
    let id=floor(uv.x);
    return vec2f((id-8.*floor(id*.125)+uv.x-id)*.125,uv.y);
}
// The share of its locks that `thin` in mod.rs still draws at this distance.
fn locks_drawn(at:vec3f)->f32 {
    return clamp(pow(1.8*f.screen.z/max(distance(f.eye_time.xyz,at),1e-4),1.25),.12,1.);
}
fn lock(m:mat4x4f,at:vec3f,normal:vec3f,uv:vec2f,open:vec4f,tint:vec4f,rest:vec3f,fabric:vec3f)->Varying {
    // Vary the sweep and loft of a cut. Pin the roots and keep the
    // fringe out of the eyes. The same ribbons still carry the fibre data.
    let cut=cloth.seams[2].xy;
    let coil=uv.x-8.*floor(uv.x*.125)>=6.;
    let free=smoothstep(.08,.95,uv.y)*select(1.,.12,coil);
    let top=smoothstep(tint.a-.095,tint.a-.024,rest.y);
    let nape=1.-smoothstep(.010,.080,rest.z);
    let flow=vec3f(cut.x*(.010*top+.010*nape),max(-.002,cut.y*.012)*top,-cut.y*.006*nape);
    var p=at+(m*vec4f(flow*free,0.)).xyz;
    // Far away there are fewer locks. Widen those that are left.
    let share=locks_drawn(at);
    let widen=pow(share,-.62);
    let rest_half=max(length(normal),1e-6);
    let half=rest_half*widen;
    let along=normalize((m*vec4f(open.xyz,0.)).xyz);
    let face=normalize((m*vec4f(normal/rest_half,0.)).xyz);
    let edge=select(-1.,1.,fract(uv.x)>.5);
    if open.w<0. {
        // A fine strand always shows its width. It keeps the normal of the
        // hair beneath, so it only stands out along the edge of the head.
        let side=cross(along,f.eye_time.xyz-p);
        let across=side*inverseSqrt(max(1e-8,dot(side,side)));
        p+=across*half*edge;
    } else {
        p+=cross(along,face)*(half-rest_half)*edge;
    }
    return Varying(f.vp*vec4f(p,1.),p,face,uv,tint,vec4f(along,abs(open.w)),rest,0.,fabric);
}
// Along the edge of hair that is drawn back, each short hair ends in its own
// place. They lie toward the knot, so their number is the angle around it.
// The mask names the four rigs with such hair: 0, 8, 10 and 14.
fn short_hairs(roots:f32,at:vec3f,height:f32,actor:u32,pixel:f32)->f32 {
    let rig=select(actor,8u+actor%8u,actor>=8u);
    if roots<=0. || roots>=1. || ((0x4501u>>rig)&1u)==0u {return roots;}
    let up=select(vec3f(0.,1.,0.),vec3f(0.,.75,.66),rig==0u);
    let d=at-vec3f(0.,.938*height,.03);
    let around=vec2f(d.x,dot(d,up));
    let turn=atan2(around.x,around.y)*220.;
    let seen=1.-smoothstep(.25,.9,220.*pixel/max(length(around),1e-3));
    let own=grain(vec2f(floor(turn),7.));
    let across=abs(fract(turn)-.5)*2.;
    let hair=smoothstep(.0,.16,roots-.75*own)*(1.-smoothstep(.45,.95,across));
    return mix(roots,max(roots*roots,hair),seen);
}
// The scattering of a hair fibre after Marschner, in the closed form of Karis:
// a pale reflection off the cuticle, light that passes straight through, and a
// coloured return from the far wall, each tilted by the scales of the cuticle.
fn hair_lobes(t:vec3f,view:vec3f,wi:vec3f,base:vec3f,rough:f32,tilt:f32,through:f32)->vec3f {
    let vl=dot(view,wi);
    let sl=dot(t,wi); let sv=dot(t,view);
    let cos_d=sqrt(max(.04,.5+.5*sqrt(max(0.,(1.-sl*sl)*(1.-sv*sv)))+.5*sl*sv));
    let lp=wi-sl*t; let vp=view-sv*t;
    let cos_phi=dot(lp,vp)*inverseSqrt(dot(lp,lp)*dot(vp,vp)+1e-4);
    let half_phi=sqrt(saturate(.5+.5*cos_phi));
    let bend=1./(1.19/cos_d+.36*cos_d);
    let b=vec3f(1.,.5,2.)*rough*rough;
    let shift=vec3f(-.07,.035,.14)+tilt;
    let x=vec3f(sl+sv)-shift;
    let r_width=b.x*1.414*max(.2,half_phi);
    let g=vec3f(exp(-.5*x.x*x.x/(r_width*r_width))/(2.507*r_width),
        exp(-.5*x.y*x.y/(b.y*b.y))/(2.507*b.y),exp(-.5*x.z*x.z/(b.z*b.z))/(2.507*b.z));
    let pale=max(base,vec3f(.0006));
    // R
    let fr=.0465+.9535*pow5(sqrt(saturate(.5+.5*vl)));
    var s=vec3f(g.x*.17*half_phi*fr);
    // TT
    let h=half_phi*(1.+bend*(.6-.8*cos_phi));
    let ft=1.-(.0465+.9535*pow5(cos_d*sqrt(saturate(1.-h*h))));
    let kt=pow(max(pale,vec3f(1e-4)),vec3f(.5*sqrt(max(0.,1.-h*h*bend*bend))/cos_d));
    s+=g.y*exp(-3.65*cos_phi-3.98)*ft*ft*through*kt;
    // TRT
    let fb=.0465+.9535*pow5(cos_d*.5);
    s+=g.z*exp(17.*cos_phi-16.78)*(1.-fb)*(1.-fb)*fb*pow(max(pale,vec3f(1e-4)),vec3f(.8/cos_d));
    return s;
}
// Light from one side of a whole head of hair. Every lock shades the ones
// behind it, and light that has crossed a few of them takes their colour.
fn hair_light(view:vec3f,wi:vec3f,n:vec3f,base:vec3f)->vec3f {
    // Hair that stands up still lies along the head as far as a lamp can tell.
    let t=normalize(strand.along-n*(.6*dot(strand.along,n)-(strand.height-.5)*.30));
    let facing=dot(n,wi);
    let clear=saturate(.34+.66*facing)*mix(.50,1.,strand.open);
    let lobes=hair_lobes(t,view,wi,base,.30,(strand.tone-.5)*.42,.55*strand.open);
    let fibre=1.-abs(dot(t,wi));
    let deep=mix(saturate(.5+.5*facing),fibre,.33);
    return lobes*clear*(1.35*strand.gloss)+sqrt(base)*base*deep*.30*mix(.35,1.,strand.open);
}
// Cloth learns from `crease` in cloth.rs where it lies on a limb, and from
// `layers` in faces.rs how much covers it.
struct Cut { along:f32, crook:f32, fold:f32, closed:f32 }
var<private> cut:Cut;
fn tailored(open:vec4f,actor:u32)->vec4f {
    const bends=array<vec2u,8>(vec2u(6u,7u),vec2u(16u,17u),vec2u(27u,28u),vec2u(30u,31u),
        vec2u(5u,6u),vec2u(15u,16u),vec2u(1u,27u),vec2u(1u,30u));
    let code=round(max(open.z,0.)*127.);
    let k=floor(code/15.);
    let bones=bends[min(u32(k),7u)]+vec2u(actor*46u);
    let a=skin[bones.x]; let b=skin[bones.y];
    // The trace of a rotation gives its angle.
    let turned=1.-.5*(dot(a[0].xyz,b[0].xyz)+dot(a[1].xyz,b[1].xyz)+dot(a[2].xyz,b[2].xyz)-1.);
    let strength=(code-15.*k)/14.;
    // A sleeve keeps the creases of every time its elbow has been bent.
    let kept=select(.26,.46,k<2.);
    return vec4f(open.x*.18,open.y,strength*(kept+1.05*smoothstep(.02,.80,turned)),max(0.,open.w));
}
// Tilt a normal by a height in metres.
fn relief(n:vec3f,height:f32,dp:vec3f,dq:vec3f)->vec3f {
    let slope=vec2f(dpdx(height),dpdy(height));
    let x=cross(dq,n); let y=cross(n,dp);
    let area=dot(dp,x);
    // A crease can turn edge-on within a pixel. Fade through zero
    // as its projected area vanishes to avoid a flipped specular pin.
    let floor_area=max(1e-12,.15*length(dp)*length(dq));
    return normalize(n-(x*slope.x+y*slope.y)*(area/max(area*area,floor_area*floor_area)));
}
// The height of a suit's folds, in metres. A bend squeezes cloth into ridges that run
// round the limb and meet in its crook. Trousers break over the shoe. The second
// value is how much of its sky the bottom of a fold loses.
fn folds(local:vec3f,uv:vec2f,height:f32)->vec2f {
    let q=uv*1.9;
    let broad=vec2f(fibres(q*vec2f(6.,5.)+3.7),fibres(q*vec2f(5.,7.)+21.3));
    let fine=fibres(q*vec2f(17.,13.)+9.1)-.5;
    let inner=smoothstep(-.75,.85,cut.crook);
    // No fold runs all the way round. Each swells, wanders and dies away.
    let phase=cut.along*mix(62.,118.,inner)+(broad.x-.5)*7.+fine*1.1+cut.crook*1.6;
    let ridge=.5+.5*sin(phase);
    let small=.5+.5*sin(phase*2.3+broad.y*9.);
    let bent=cut.fold*mix(.40,1.,inner);
    let crease=bent*(ridge*ridge*.0090*smoothstep(.22,.62,broad.y)
        +small*small*.0010*smoothstep(.35,.70,broad.x));
    let ankle=smoothstep(.32,.10,local.y)*smoothstep(.02,.07,local.y);
    let stack=.5+.5*sin(local.y*47.+(broad.x-.5)*8.+fine);
    // Cloth is never quite flat where it hangs.
    let hang=broad.x*.0072+fine*.0019;
    // The button holds a jacket shut and draws it in from both sides.
    let pull=vec2f(local.x,local.y-.585*height);
    let reach=length(pull*vec2f(1.,1.25));
    let drag_c=.5+.5*cos(atan2(pull.y,abs(pull.x))*8.+broad.x*3.);
    let drag=drag_c*drag_c
        *smoothstep(.02,.07,reach)*(1.-smoothstep(.10,.21,reach))*smoothstep(0.,.05,local.z);
    let deep=bent*(1.-ridge)*(1.-ridge)*.85*smoothstep(.22,.62,broad.y)+ankle*(1.-stack)*(1.-stack)*.35;
    return vec2f(crease+ankle*stack*stack*.0085*smoothstep(.2,.6,broad.y)+hang+drag*.0028,min(.7,deep));
}
// Where a coat is sewn together, and how the cloth lies next to it: the height
// in metres, how dark the join is and how much of its sky the cloth beside it
// loses. `pixel` is how much cloth one covers.
fn seams(local:vec3f,uv:vec2f,height:f32,sleeve:f32,pixel:f32)->vec3f {
    let x=abs(local.x);
    let y=local.y/height;
    let behind=smoothstep(.0,-.025,local.z)*smoothstep(.45,.47,y);
    // Down the middle of the back, and from each armhole in to the waist.
    let t=saturate((y-.48)/.27);
    let side=.084-.026*sin(3.14159*min(1.,1.25*t))+.075*t*t*t*t;
    let coat=smoothstep(.5,.35,sleeve)*behind;
    // Over the shoulder from the collar to the sleeve.
    let yoke=smoothstep(.5,.35,sleeve)*smoothstep(.80,.815,y)*smoothstep(.05,.07,x);
    // The armhole is cut nearly flat, square to the arm, and a little further
    // in over the chest and the shoulder blade.
    let down=.852-y;
    let scoop=.30*down*exp(-down*down*170.)*height;
    let into=x-(.1010*height-.13*(local.y-.812*height)-.09*local.z-scoop);
    let shoulder=smoothstep(.70,.74,y);
    let off=vec4f(local.x,x-side,local.z+.012,into);
    let there=vec4f(coat,coat*smoothstep(1.,.96,t),yoke,shoulder);
    let wide=.0009+.7*pixel;
    let line=exp(-off*off/(wide*wide))*there*(.0009/wide)*vec4f(1.,1.,1.,.6);
    // Cloth is drawn up a little on both sides of the stitches.
    let near=exp(-off*off/.00012)*there;
    let pucker=fibres(vec2f(local.y*95.,7.*x))-.35;
    // A set-in sleeve is fuller than the hole it is sewn into.
    let head=smoothstep(-.002,.012,into)*exp(-max(into,0.)*30.)*shoulder*smoothstep(.75,.80,y);
    // It pulls at the back and chest below the arm.
    let pit=vec2f(x-.150,local.y-.745*height);
    let r=length(pit);
    let drag=fibres(vec2f(atan2(pit.y,pit.x)*3.1+sign(local.x)*3.+uv.x,r*5.+11.))*smoothstep(.015,.06,r)*exp(-r*7.);
    // The sleeve stands out over the armhole and shades the coat beside it.
    let under=.26*exp(-into*into/.00030)*smoothstep(.004,-.004,into)*shoulder;
    return vec3f(dot(near,vec4f(.0011,.0011,.0009,.0007))*pucker+.0030*head+.0125*drag
        -.0013*dot(line,vec4f(1.)),saturate(dot(line,vec4f(1.))),under);
}
// Warp over weft, with threads of uneven thickness. Returns the height of
// the weave from zero to one and how much of it a pixel can still resolve.
fn yarns(uv:vec2f,du:vec2f,dv:vec2f)->vec2f {
    const THREADS=2100.;
    let q=uv*THREADS;
    let pixel=THREADS*max(length(du),length(dv));
    let seen=1.-smoothstep(.28,.75,pixel);
    if seen<=0. {return vec2f(.5,0.);}
    let over=step(.5,fract((floor(q.x)+floor(q.y))*.5));
    let warp=sin(3.14159*fract(q.x)); let weft=sin(3.14159*fract(q.y));
    let slub=vec2f(fibres(vec2f(floor(q.x)*.73,q.y*.09)),fibres(vec2f(q.x*.09,floor(q.y)*.73)));
    return vec2f(mix(warp*(.45+.75*slub.x),weft*(.45+.75*slub.y),over),seen);
}
// How far the dream has come apart. People are lit by the room alone at rest.
fn dream_bend()->f32 {
    return saturate(3.*f.flux.x+smoothstep(.35,1.,f.focus.w));
}
// A complexion drawn over the photographed skin. Every head shares one atlas:
// the midline is at .518, the eyes at .838, the mouth at .911, and one unit is
// about 85 cm. A detail fades out before a pixel is too coarse to hold it.
struct Skin { color:vec3f, oil:f32, height:f32 }
fn spot(q:vec2f,at:vec2f,size:vec2f)->f32 {
    let d=(q-at)/size;
    return exp(-dot(d,d));
}
// The nearest of a scatter of points: how far, and two numbers of its own.
fn speck(q:vec2f)->vec3f {
    // Nothing drawn round a point reaches further than half a cell.
    let cell=floor(q-.5);
    var best=vec3f(9.,0.,0.);
    for(var i=0;i<4;i++) {
        let c=cell+vec2f(f32(i&1),f32(i>>1));
        let a=grain(c+.5); let b=grain(c.yx+47.5);
        let d=distance(q,c+.5+.7*vec2f(a-.5,b-.5));
        if d<best.x {best=vec3f(d,fract(a*7.31+b),fract(b*5.77+a));}
    }
    return best;
}
// Anger and fear, from `Motion::send_face`.
fn feeling(actor:u32)->vec2f {
    let brow=skin[actor*46u+35u];
    return vec2f(brow[0].w,brow[1].w);
}
// Anger draws the inner ends of the brows down and together, fright lifts
// them. One joint cannot bend both, and the hairs have to go with the skin.
fn expression(actor:u32,pos:vec3f,uv:vec2f)->vec3f {
    let bare=cloth.params.w==20.;
    if !(bare && uv.x>.77) && cloth.params.w!=26. {return vec3f(0.);}
    let mood=feeling(actor);
    if mood.x+mood.y<.001 {return vec3f(0.);}
    let x=abs(pos.x);
    var held=1.;
    if bare {held=smoothstep(.772,.812,uv.x)*(1.-smoothstep(.8265,.8385,uv.x))*(1.-smoothstep(.075,.10,abs(uv.y-.518)));}
    let inner=1.-smoothstep(.012,.043,x);
    let lift=mood.x*(.0004-.0048*inner)+mood.y*(.0022+.0056*inner);
    let pinch=(.0026*mood.x+.0012*mood.y)*inner*smoothstep(.002,.011,x);
    return vec3f(-sign(pos.x)*pinch,lift,.0012*mood.x*inner)*held;
}
// Where each finger's tendon leaves the wrist, its two knuckles and its nail
// are in the atlas. The two hands mirror each other in it.
const FINGERS=array<array<vec2f,4>,5>(
    array<vec2f,4>(vec2f(.0454,.8996),vec2f(.0405,.9143),vec2f(.0338,.9289),vec2f(.0249,.9426)),
    array<vec2f,4>(vec2f(.0613,.8875),vec2f(.0781,.9377),vec2f(.0710,.9607),vec2f(.0613,.9821)),
    array<vec2f,4>(vec2f(.0698,.8838),vec2f(.0942,.9375),vec2f(.1069,.9619),vec2f(.1168,.9849)),
    array<vec2f,4>(vec2f(.0784,.8813),vec2f(.1101,.9277),vec2f(.1290,.9406),vec2f(.1489,.9546)),
    array<vec2f,4>(vec2f(.0869,.8777),vec2f(.1187,.9119),vec2f(.1376,.9167),vec2f(.1538,.9188)));
fn hand(skin:Skin,uv:vec2f,actor:u32,own:f32,pixel:f32)->Skin {
    var s=skin;
    let man=(actor&1u)==1u;
    let h=vec2f(abs(uv.x-.5625),uv.y);
    let fine=1.-smoothstep(.0006,.0018,pixel);
    var cord=0.; var bone=0.; var fold=0.; var nail=0.; var tip=0.; var quick=0.;
    for(var i=0;i<5;i++) {
        let finger=FINGERS[i];
        let run=finger[1]-finger[0];
        let t=saturate(dot(h-finger[0],run)/dot(run,run));
        let off=length(h-finger[0]-run*t)/.0023;
        cord+=exp(-off*off)*smoothstep(0.,.3,t)*(1.-.4*smoothstep(.8,1.,t));
        bone+=spot(h,finger[1],vec2f(.0065));
        let along=normalize(finger[3]-finger[2]);
        let bent=vec2f(dot(h-finger[2],along),dot(h-finger[2],vec2f(-along.y,along.x)));
        let there=spot(bent,vec2f(0.),vec2f(.0034,.0060));
        bone+=.8*there;
        fold+=there*pow(.5+.5*sin(bent.x*4700.+500.*bent.y*sin(f32(i))),2.);
        let q=h-finger[3];
        let r=vec2f(dot(q,along),dot(q,vec2f(-along.y,along.x)))/select(vec2f(.0042,.0033),vec2f(.0030,.0025),i==4);
        let edge=length(r);
        let here=1.-smoothstep(.86,1.02+pixel/.0033,edge);
        nail=max(nail,here);
        tip+=here*smoothstep(.48,.62,r.x);
        quick+=spot(vec2f(edge,0.),vec2f(1.06,0.),vec2f(.14,1.))*step(r.x,.6);
    }
    // Veins branch between the tendons, more on some than on others.
    let bend=.0035*(vec2f(fibres(uv*130.),fibres(uv*130.+7.))-.5);
    let web=abs(2.*fibres((h+bend)*vec2f(105.,62.)+3.7*own)-1.);
    let back=(1.-smoothstep(.034,.047,length((h-vec2f(.088,.910))*vec2f(1.,1.1))))*(1.-nail);
    let vein=(1.-smoothstep(.02,.16+20.*pixel,web))*back*(.45+.55*own)*select(.55,1.,man);
    s.color*=mix(vec3f(1.),vec3f(.80,.91,.98),.55*vein);
    s.color*=mix(vec3f(1.),vec3f(1.05,.72,.66),saturate(.70*bone+.5*quick))*(1.-.22*fold*fine);
    s.height+=fine*(.00042*cord*select(.6,1.,man)+.00026*vein+.00030*bone-.00016*fold-.00022*quick);
    if nail>0. {
        let paints=array<vec3f,4>(vec3f(.56,.34,.29),vec3f(.62,.36,.33),vec3f(.44,.025,.035),vec3f(.19,.022,.050));
        let which=select(select(u32(own*53.)%4u,1u,actor==0u),0u,man);
        // An unpainted nail shows the skin below it, and is white where it ends.
        let bare=mix(mix(s.color,paints[0],.5),vec3f(.68,.62,.54),.75*tip);
        s.color=mix(s.color,select(paints[which],bare,which==0u),nail*select(.92,.8,which==0u));
        s.oil=mix(s.oil,select(2.6,1.1,which==0u),nail);
    }
    return s;
}
// Shoulder to wrist, the arms mirror each other in the atlas as well.
fn arm(skin:Skin,uv:vec2f,local:vec3f,own:f32,pixel:f32)->Skin {
    let a=vec2f(abs(uv.x-.3805),uv.y);
    // The back and the nape lie beside the arms in the photograph.
    let here=smoothstep(.165,.215,abs(local.x))*(1.-smoothstep(.372,.384,a.x))*step(uv.y,.6);
    if here<=0. {return skin;}
    var s=skin;
    // The side that faces the sky has seen more sun than the side that rests
    // against the body, where the veins show.
    // The photograph is cut along the underside: both ends must agree.
    let within=max(smoothstep(.178,.222,a.y)*(1.-.6*smoothstep(.245,.275,a.y)),.4-.4*smoothstep(.105,.135,a.y))*here;
    s.color*=mix(vec3f(1.),mix(vec3f(.93,.885,.85),vec3f(1.05,1.06,1.07),within)*mix(1.,.93,own),here);
    let below=smoothstep(.265,.30,a.x);
    let bend=.010*(vec2f(fibres(uv*52.),fibres(uv*52.+7.))-.5);
    let web=abs(2.*fibres((a+bend)*vec2f(21.,64.)+5.3*own)-1.);
    let vein=(1.-smoothstep(.02,.20+14.*pixel,web))*within*below*(.35+.65*own);
    s.color*=mix(vec3f(1.),vec3f(.80,.90,.96),.50*vein);
    // Bone under thin, dry, folded skin at the elbow, and at the wrist.
    let elbow=spot(a,vec2f(.2765,.1385),vec2f(.0135,.0150));
    let ulna=spot(a,vec2f(.3610,.1480),vec2f(.0085,.0080));
    let sides=spot(a,vec2f(.2700,.1590),vec2f(.0080,.0070));
    s.color*=mix(vec3f(1.),vec3f(1.02,.76,.68),.62*elbow*(.55+.9*fibres(uv*190.)));
    s.color*=mix(vec3f(1.),vec3f(1.04,.88,.84),.5*ulna);
    let fine=1.-smoothstep(.0006,.0018,pixel);
    let wrinkle=fibres(vec2f(a.x*560.+3.*fibres(uv*90.),a.y*110.));
    s.height+=.0019*elbow+.0014*ulna+.0009*sides+fine*(.00052*elbow*(wrinkle-.5)+.00020*vein);
    s.color*=1.-.20*elbow*fine*smoothstep(.55,.25,wrinkle);
    // Two creases cross the inside of the elbow, and two the wrist.
    let cross=vec4f(a.x)-vec4f(.2660,.2705,.3650,.3690)-.0022*(fibres(vec2f(a.y*85.,own*9.))-.5);
    let into=vec4f(vec2f(spot(vec2f(a.y,0.),vec2f(.198,0.),vec2f(.017,1.))),vec2f(within));
    let crease=dot(exp(-cross*cross/(.0000008+.5*pixel*pixel)),into*vec4f(.9,.55,.8,.6))*here*min(1.,.0009/pixel);
    s.height-=fine*.00030*crease;
    s.color*=mix(vec3f(1.),vec3f(.86,.72,.66),.55*crease);
    s.oil*=1.-.8*elbow;
    return s;
}
// The photographs were lit until the pale faces nearly reached white and the
// dark ones kept only their red. Bring both back to how much light skin returns.
fn measured(photo:vec3f)->vec3f {
    return vec3f(.685,.545,.485)*pow(max(photo,vec3f(1e-4)),vec3f(.74,.61,.56));
}
// Teeth, along the row from zero to one and from the gum to the edge. The two
// in the middle are the widest. See teeth.rs.
fn enamel(q:vec2f)->Skin {
    let a=abs(2.*q.x-1.);
    let place=5.9*a-.45*smoothstep(0.,.25,a);
    let from_gap=.5-abs(fract(place)-.5);
    let own=fract(floor(place)*.618+.2);
    let gap=1.-smoothstep(0.,.11,from_gap);
    let corner=smoothstep(.90,1.04,q.y+.22*pow(1.-2.*from_gap,4.));
    let gum=1.-smoothstep(.10,.16,q.y-.10*(1.-2.*from_gap));
    var color=vec3f(.50,.425,.325)*(.93+.10*own)*mix(vec3f(1.),vec3f(.90,.80,.62),.5*a+.4*(1.-q.y));
    color=mix(color*(1.-.70*gap),vec3f(.30,.085,.075),gum)*(1.-.85*corner);
    return Skin(color,.55*(1.-corner),0.);
}
fn complexion(scan:vec3f,uv:vec2f,local:vec3f,actor:u32,frown:f32,du:vec2f,dv:vec2f)->Skin {
    let photo=measured(scan);
    let pixel=max(length(du),length(dv));
    let q=vec2f(uv.x,abs(uv.y-.518));
    let side=sign(uv.y-.518);
    let face=cloth.seams[1]; // age, undertone, exposure, generated
    let own=fract(f32(actor)*.618+.31+face.y);
    let twin=fract(f32(actor)*.755+.17+face.z);
    let man=(actor&1u)==1u;
    let head=smoothstep(.735,.775,uv.x)*(1.-smoothstep(.17,.20,q.y));
    let hands=step(.79,uv.y)*step(.35,uv.x)*step(uv.x,.775);
    // Skin is never one colour. Blood gathers where it is thin or cold.
    // The photograph is cut across the back and arms, and a patch would end
    // there in a line, so measure below the chin on the body itself.
    let at=select(1.7*vec2f(local.y+.43*local.z,local.x+.71*local.z),uv,uv.x>.70);
    let broad=fibres(at*31.+11.*own);
    let patchy=fibres(at*84.+1.6*broad+5.3);
    // From across the room the finest of it is narrower than a pixel.
    let close=1.-smoothstep(.0012,.0028,pixel);
    var mottle=.5;
    if close>0. {mottle=mix(.5,fibres(at*240.+2.7),close);}
    let nose=spot(q,vec2f(.873,0.),vec2f(.013,.013));
    let cheek=spot(q,vec2f(.869,.057),vec2f(.019,.026))*(1.+.35*side*(twin-.5));
    let ear=spot(q,vec2f(.852,.146),vec2f(.034,.026));
    let chin=spot(q,vec2f(.941,0.),vec2f(.013,.020));
    let lid=spot(q,vec2f(.838,.037),vec2f(.009,.021));
    let under=spot(q,vec2f(.853,.034),vec2f(.0065,.016));
    let lips=1.-smoothstep(.62,1.,length((q-vec2f(.911,0.))/vec2f(.0165,.0215)));
    let flush=.55+.75*own;
    var blood=(.80*nose+.34*cheek+1.15*ear+.42*chin+.46*hands)*flush*(.45+1.1*patchy)
        +.30*lid+.34*(patchy-.5)+.20*(mottle-.5);
    let sun=face.z*.68;
    let powder=select(.42*smoothstep(.2,.7,twin),0.,man)*head;
    blood*=1.-.6*powder;
    // Bring out the photograph's own creases, spots and hairs.
    var soft=photo;
    if close>0. {soft=mix(photo,measured(textureSampleGrad(albedo,tiles,uv,du*12.,dv*12.).rgb),close);}
    let raise=select(.42,.95,hands>0.)*(1.-.5*powder);
    var color=max(photo+(photo-soft)*raise,photo*.35);
    color*=mix(vec3f(1.),vec3f(.62,.52,.46),max(0.,sun))*(1.-.36*min(0.,sun));
    color*=1.+vec3f(.065,.004,-.10)*face.y;
    color*=mix(vec3f(1.),vec3f(1.09,.74,.67),clamp(blood,-.35,1.25));
    // The jaw is a little cooler than the cheeks above it.
    let jowl=smoothstep(.900,.950,uv.x)*(1.-smoothstep(.11,.16,q.y));
    color*=mix(vec3f(1.),vec3f(.97,.99,1.01),jowl*(1.-chin));
    color*=(1.+.15*(broad-.5))*mix(vec3f(1.03,1.,.94),vec3f(.985,1.,1.05),fibres(at*17.+3.1*own));
    // Tired under the eyes, more on some than on others.
    color*=mix(vec3f(1.),vec3f(.80,.74,.80),under*(.40+.55*twin)*(1.-.5*powder));
    var height=0.;
    var oil=.08+.28*(spot(q,vec2f(.790,0.),vec2f(.028,.060))+nose+spot(q,vec2f(.852,0.),vec2f(.020,.007))
        +.45*chin+.85*spot(q,vec2f(.858,.052),vec2f(.012,.022)));
    // Grease lies in patches, which is what breaks up a highlight.
    oil*=(.20+1.6*patchy*mix(1.,.5+mottle,.8))*(1.-.75*powder)*(.7+.6*twin);
    // On dark skin the highlights are most of what shows its shape.
    oil*=1.+.55*(1.-smoothstep(.10,.28,photo.g));

    let fine=1.-smoothstep(.0004,.0011,pixel);
    if fine>0. {
        height+=fine*(mix(.00015,.00034,head)*(mottle-.5)+mix(.00030,.00038,head)*(patchy-.5));
        let pit=speck(uv*760.);
        let porous=saturate(.60+1.3*nose+.9*spot(q,vec2f(.868,.030),vec2f(.018,.018))+.4*spot(q,vec2f(.79,0.),vec2f(.03,.06)));
        let sharp=1.-smoothstep(.0002,.0007,pixel);
        let pore=(1.-smoothstep(.10,.42,pit.x))*step(.25,pit.y)*porous*sharp*head;
        height-=pore*.00011;
        color*=1.-.14*pore;
        oil*=1.-.5*pore;
    }
    // Freckles come in crowds, across the nose and shoulders of the fair.
    let fair=smoothstep(.30,.50,dot(soft,vec3f(.3,.59,.11)));
    let freckled=select(smoothstep(.72,.9,own)*.7,1.,actor%8u==4u)*fair;
    let seen=1.-smoothstep(.0008,.0022,pixel);
    if freckled*seen>0. {
        let mark=speck(uv*250.+9.*own);
        let crowd=smoothstep(.30,.75,broad)*(.35+.65*max(max(nose,cheek),1.-head));
        let there=step(1.-.62*crowd,mark.y);
        color*=mix(vec3f(1.),vec3f(.82,.67,.55),there*(1.-smoothstep(.04,.12+.24*mark.z,mark.x))*freckled*seen*(.45+.55*mark.z));
    }
    if seen>0. {
        let mole=speck(uv*24.+31.*own);
        let r=(mole.x*.0417-.0005-.0009*mole.z)/max(.0005,pixel);
        color*=mix(vec3f(1.),vec3f(.42,.30,.24),step(.93,mole.y)*(1.-smoothstep(-.5,.7,r))*.8*seen*(1.-lips));
    }
    if man {
        // A shadow of beard on everyone by evening, and stubble on some.
        let days=saturate(.14+1.25*smoothstep(.35,1.,fract(own*3.7+.2)))*select(1.,.35,actor==1u);
        let jaw=smoothstep(0.,.016,uv.x-(.866+.36*max(0.,.122-q.y)))*(1.-smoothstep(.120,.138,q.y))*(1.-smoothstep(.955,.985,uv.x));
        let lip=smoothstep(.030,.022,q.y)*smoothstep(.884,.889,uv.x);
        let bristly=max(jaw,lip)*(1.-smoothstep(.0,.35,lips))*(.55+.75*patchy);
        let hair=speck(vec2f(uv.x*620.,uv.y*1150.));
        let resolved=1.-smoothstep(.0003,.0009,pixel);
        let bristle=(1.-smoothstep(.16,.36,hair.x))*step(.18,hair.y);
        let cover=bristly*days*mix(.36,.92*bristle,resolved)*mix(1.,.65,face.w);
        color=mix(color,cloth.seams[0].rgb*.55+color*.10,cover*.80);
        height+=bristle*bristly*days*resolved*.00005;
        oil*=1.-.7*bristly*days;
    }
    // Foreheads crease with age, and under raised brows at any age.
    let aged=select(.25,1.,(actor%8u)==7u || actor==3u || actor==9u || actor==13u);
    let age=select(select(0.,aged,man),face.x,face.w>0.);
    let worn=max(age,-1.4*frown)*fine;
    if worn>0. && head>0. {
        let line=vec3f(.782,.7925,.8035)+.0016*sin(uv.y*vec3f(61.,47.,53.)+vec3f(0.,2.,5.)*own*7.)
            +.0011*(fibres(vec2f(uv.y*52.,own*9.))-.5);
        let gap=(vec3f(uv.x)-line)/.0011;
        let furrow=dot(exp(-gap*gap),vec3f(.7,1.,.6))*(1.-smoothstep(.028,.062,q.y))*worn;
        height-=furrow*.00034;
        color*=1.-.10*furrow;
    }
    if frown*seen>0. {
        // Drawn together, the brows fold the skin between them.
        // No two folds are alike: they wander, and one side runs deeper.
        let wander=fibres(vec2f(uv.x*170.,uv.y*55.+9.*own))-.5;
        let fold=(q.y-.0072-.10*(uv.x-.822)-.0018*wander)/(.0021+.0016*smoothstep(.826,.808,uv.x));
        let deep=exp(-fold*fold)*smoothstep(.803,.819,uv.x)*(1.-smoothstep(.826,.837,uv.x))*frown*seen
            *(.78+.9*wander)*mix(.62,1.,step(0.,(uv.y-.5)*(own-.5)));
        height-=deep*.00065;
        color*=mix(vec3f(1.),vec3f(.93,.88,.87),deep);
    }
    if lips>0. {
        // Lips are creased from top to bottom. Some are painted.
        let groove=pow(max(abs(sin(uv.y*1450.+3.*sin(uv.y*410.)+2.4*fibres(uv*vec2f(120.,300.)))),1e-6),.7);
        let near=1.-smoothstep(.0004,.0010,pixel);
        height+=lips*(groove-.6)*.00016*near;
        color*=1.-lips*(1.-groove)*.30*near;
        if !man && own>.30 {
            let paints=array<vec3f,4>(vec3f(.50,.060,.066),vec3f(.40,.120,.120),vec3f(.52,.165,.150),vec3f(.55,.150,.115));
            let paint=paints[u32(own*97.)%4u]*(.55+.9*dot(color,vec3f(.3,.59,.11)));
            color=mix(color,paint,smoothstep(.15,.6,lips)*mix(.62,.26,face.w));
        }
        oil=mix(oil,(.45+.75*groove)*select(.55,1.,!man)*mix(1.,.74,face.w),lips);
    }
    // The eye sits in a hollow, deepest against the nose. The upper lid folds
    // over itself, and its lashes darken the edge they grow from.
    let socket=max(spot(q,vec2f(.833,.018),vec2f(.013,.011)),.75*spot(q,vec2f(.830,.038),vec2f(.007,.022)));
    let rim=length((q-vec2f(.8385,.0365))/vec2f(.0075,.0172));
    let upper=smoothstep(.8405,.8365,uv.x);
    let off=(vec2f(rim)-vec2f(1.62,1.))/vec2f(.16,.17);
    let drawn=exp(-off*off)*upper;
    color*=mix(vec3f(1.),vec3f(.72,.66,.67),socket*.62)*(1.-.30*drawn.x*fine)*mix(vec3f(1.),vec3f(.30,.24,.22),drawn.y*.85);
    oil*=1.-.7*socket;
    // The rim of the lower lid is wet and pink.
    let rw=(rim-.92)/.16;
    let wet=exp(-rw*rw)*smoothstep(.8385,.842,uv.x);
    color=mix(color,color*vec3f(1.10,.72,.70),wet*.6);
    oil+=1.5*wet;
    let skin=Skin(color,oil,height);
    if pixel>.005 {return skin;}
    if hands>0. {return hand(skin,uv,actor,own,pixel);}
    return arm(skin,uv,local,own,pixel);
}
// Pores and wrinkles are in the photograph too. Raise them where a pixel is
// finer than they are, or they would shimmer. `height` adds the drawn relief.
fn pores(n:vec3f,color:vec3f,uv:vec2f,dp:vec3f,dq:vec3f,du:vec2f,dv:vec2f,drawn:f32)->vec3f {
    let fine=1.-smoothstep(.0007,.0016,max(length(dp),length(dq)));
    var height=drawn;
    if fine>0. {
        let grey=vec3f(.3,.59,.11);
        let broad=dot(textureSampleGrad(albedo,tiles,uv,du*7.,dv*7.).rgb,grey);
        height+=.0008*fine*clamp(dot(color,grey)/max(broad,.01)-1.,-.5,.5);
    }
    // Neighbouring pixels can differ on that branch, so take the slope out here.
    return relief(n,height,dp,dq);
}
struct Eyeball { normal:vec3f, color:vec3f, blur:f32 }
// The atlas is an orthographic front view of both globes on one diagonal, so
// a UV offset is a direction on the sphere. Its v axis points down.
fn eyeball(v:Varying,dp:vec3f,dq:vec3f,du:vec2f,dv:vec2f)->Eyeball {
    const GLOBE=.272;   // UV per globe radius
    const IRIS=.42;     // limbus, as the sine of its angle from the axis
    let centre=select(vec2f(.293,.707),vec2f(.707,.297),v.uv.x>v.uv.y);
    let q=(v.uv-centre)/GLOBE;
    let r=min(length(q),.98);
    let ray=q/max(length(q),.0001);
    let axis=normalize(v.n);
    // World directions of +u and +v across the iris plane. The determinant
    // keeps them outward in mirrors, which reverse the screen derivatives.
    let x=cross(dq,axis); let y=cross(axis,dp);
    let side=select(-1.,1.,dot(dp,x)>0.);
    let across=side*(x*du.x+y*dv.x);
    let down=side*(x*du.y+y*dv.y);
    let right=across*inverseSqrt(max(1e-20,dot(across,across)));
    let below=down*inverseSqrt(max(1e-20,dot(down,down)));
    // The cornea has two thirds of the globe's radius of curvature.
    let steep=min(r*mix(1.54,1.,smoothstep(IRIS*.86,IRIS*1.12,r)),.98);
    let n=normalize((right*ray.x+below*ray.y)*steep+axis*sqrt(1.-steep*steep));
    // Look through the cornea to an iris that sits behind it.
    let view=normalize(f.eye_time.xyz-v.p);
    let slant=vec2f(dot(view,right),dot(view,below))/max(.42,dot(view,axis));
    let inside=1.-smoothstep(IRIS*.80,IRIS,r);
    let seen=q-slant*.105*inside*(1.-r*r/(IRIS*IRIS));
    let depth=length(seen);
    let pixel=max(length(du),length(dv))/GLOBE;
    var color=textureSampleGrad(albedo,tiles,centre+seen*GLOBE,du,dv).rgb;
    let value=dot(color,vec3f(.29,.59,.12));
    let iris=1.-smoothstep(IRIS-.022-pixel*.5,IRIS+.022+pixel*.5,r);
    // Off-white with a little warmth, shaded toward the lids and corners.
    let white=mix(vec3f(value),color,.55)*vec3f(1.,.94,.90)*(1.-.62*smoothstep(.40,.94,r));
    // Fibres run out from the pupil to a paler collarette and a dark limbus.
    let t=depth/IRIS;
    let angle=atan2(seen.y,seen.x);
    let fine=1.-smoothstep(.012,.05,pixel);
    let fibre=(sin(angle*37.+5.*sin(angle*5.)+t*3.)*.6+sin(angle*61.-t*7.)*.4)*fine;
    let rt=(t-.53)/.10;
    let ruff=exp(-rt*rt);
    // The brown plate is nearly pure red. Bring only that hue back to umber,
    // with a little amber at the ruff of every iris.
    let hue=vec3f(color.r,max(color.g,color.r*.47),max(color.b,color.r*.21));
    let pigment=mix(vec3f(value),hue,.74)*(1.02+.24*fibre+.40*ruff)
        +vec3f(.034,.0185,.0085)*(.45+.25*fibre+ruff);
    var stroma=pigment*(1.-.72*smoothstep(.74,1.02,t));
    // Keep light irises from glowing under the warm ballroom lamps.
    if v.intrinsic.z>=8. && v.intrinsic.z<f32(WEARER) {
        let value=dot(stroma,vec3f(.29,.59,.12));
        stroma=mix(stroma,vec3f(value),.28)*.83;
    }
    let open=.335+.05*(1.-f.weather.x);
    let pupil=1.-smoothstep(open-.035-pixel*.8,open+.035+pixel*.8,t);
    stroma=mix(stroma,vec3f(.0035,.003,.004),pupil);
    color=mix(white,stroma,iris);
    // The lids stand proud of the globe. The upper one and its lashes shade the
    // top half of it, and both close in at the corners.
    color*=(1.-.74*smoothstep(-.06,.46,-q.y))*(1.-.45*smoothstep(.34,.86,abs(q.x)))*(1.-.25*smoothstep(.30,.60,q.y));
    let mt=(q.y-.36)/.045;
    // Tears stay on the lid when the eye rolls up from it.
    let meniscus=exp(-mt*mt)*(1.-smoothstep(.42,.70,abs(q.x)))*(1.-smoothstep(.06,.24,axis.y));
    eye_info=EyeInfo(axis,right,below,seen/IRIS,iris*(1.-pupil),meniscus);
    // A pupil is a few pixels wide. Hold most of it out of the soft focus and
    // colour split that the film pass gives a face, until it is far enough
    // away for a sharp dark dot to look like a hole.
    return Eyeball(n,color,smoothstep(.09,.30,pixel));
}
// Where the tie lies in the atlas of each suit, and how many metres one unit
// of it covers there.
const TIES=array<vec4f,3>(vec4f(.840,.030,.945,.265),vec4f(.470,.180,.570,.310),vec4f(.805,.230,.960,.430));
const TIE_SIZE=array<f32,3>(1.25,1.65,.61);
// The scans came with ties of printed cotton, one with a paisley as large as
// the knot. Weave them again in dark silk with a small figure. The last value
// is one on the tie.
fn silk_tie(uv:vec2f,actor:u32,pixel:f32)->vec4f {
    let suits=array<u32,8>(3u,0u,2u,1u,1u,2u,0u,2u);
    let suit=suits[(actor&7u)/2u+select(0u,4u,actor>=8u)];
    if (actor&1u)==0u || suit>2u {return vec4f(0.);}
    let frame=TIES[suit];
    if any(uv<frame.xy) || any(uv>frame.zw) {return vec4f(0.);}
    let dyes=array<vec3f,6>(vec3f(.050,.007,.013),vec3f(.009,.014,.040),vec3f(.007,.025,.017),
        vec3f(.020,.009,.024),vec3f(.030,.031,.036),vec3f(.052,.026,.010));
    let dye=dyes[(actor*5u+actor/8u)%6u];
    // Small lozenges in staggered rows, on the bias like the cloth.
    let q=(uv-frame.xy)*TIE_SIZE[suit]/.0062;
    let turned=vec2f(q.x+q.y,q.y-q.x)*.7071;
    let row=floor(turned.y);
    let cell=vec2f(fract(turned.x+.5*(row-2.*floor(row*.5))),fract(turned.y))-.5;
    let edge=.7*pixel/.0062;
    let figure=1.-smoothstep(.17-edge,.17+edge+.02,abs(cell.x)*1.35+abs(cell.y));
    let pip=1.-smoothstep(.055-edge,.055+edge+.02,length(cell));
    let seen=1.-smoothstep(.25,.60,edge);
    let share=mix(.09,figure-.8*pip,seen);
    // The ribs of the silk catch the light one after the other.
    let rib=sin(6.2832*(q.x+.35*q.y)*8.);
    let twill=.14*rib*(1.-smoothstep(.00025,.0006,pixel));
    return vec4f(mix(dye,dye*2.6+vec3f(.030,.026,.020),share)*(1.+twill),1.);
}
// A few suits serve all the guests. Weave each man's in a cloth of his own. The
// dark parts of the atlas are the cloth, and the shirt is the only part both
// bright and pale.
fn suiting(actor:u32)->vec3f {
    let cloths=array<vec3f,8>(vec3f(.040,.041,.045),vec3f(.016,.022,.048),vec3f(.013,.012,.013),vec3f(.092,.092,.096),
        vec3f(.062,.040,.026),vec3f(.014,.032,.025),vec3f(.060,.013,.021),vec3f(.215,.185,.140));
    return cloths[(actor*3u+actor/8u)%8u];
}
fn guest_suit(photo:vec3f,cloth:vec3f)->vec3f {
    let peak=max(photo.r,max(photo.g,photo.b));
    let low=min(photo.r,min(photo.g,photo.b));
    let level=dot(photo,vec3f(.21,.72,.07));
    let own=cloth*(level/.037);
    let shirt=smoothstep(.26,.42,low);
    return mix(own,photo*mix(vec3f(1.),vec3f(1.04,1.,1.02),shirt),smoothstep(.095,.15,peak));
}
// Overcoats, scarves, hats and umbrellas, by the numbers of `Stuff` in
// outfit.rs. Charts are in metres. Returns the colour and how rough it is, and
// leaves a relief in `nap`.
var<private> nap:f32;
fn worn_street(uv:vec2f,stuff:u32,dye:vec3f,pixel:f32)->vec4f {
    nap=0.;
    let near=1.-smoothstep(.0005,.0016,pixel);
    let fleck=fibres(uv*310.)-.5;
    let blot=fibres(uv*vec2f(23.,19.)+7.)-.5;
    if stuff==0u {
        // Herringbone: a twill that turns every finger's width.
        let row=uv.x/.0115;
        let way=abs(fract(row*.5)-.5)*2.;
        let rib=sin(6.2832*(uv.y/.0026+way*2.1));
        let wale=1.-smoothstep(.0,.10,abs(way-.5)-.40);
        nap=near*(.00010*rib*(1.-.6*wale)+.00022*fleck);
        return vec4f(dye*(1.+near*(.20*rib*(1.-wale*.7)+.34*fleck)+.20*blot),.86);
    }
    if stuff==1u {return vec4f(dye*.16+vec3f(.006,.005,.006),.6);}
    if stuff==2u {return vec4f(mix(vec3f(.020,.013,.009),vec3f(.075,.044,.024),fibres(uv*260.)),.34);}
    if stuff==3u {
        nap=near*.00016*fleck;
        return vec4f(mix(dye*.55,vec3f(dot(dye,vec3f(.3,.5,.2)))*.5,.45)*(1.+.25*near*fleck+.22*blot),.92);
    }
    if stuff==4u {
        let rib=sin(6.2832*uv.y/.0011);
        return vec4f((dye*.14+vec3f(.007))*(1.+.35*rib*(1.-smoothstep(.0003,.0007,pixel))),.45);
    }
    if stuff==5u {return vec4f(dye*(.92+.16*near*fleck),.40);}
    if stuff==6u {return vec4f(vec3f(.30,.30,.31),.32);}
    if stuff==7u {return vec4f(mix(vec3f(.055,.022,.009),vec3f(.13,.058,.022),fibres(uv*vec2f(190.,23.))),.34);}
    // Ribs of knitted wool.
    let stitch=uv/vec2f(.0052,.0044);
    let wide=1.-smoothstep(.0009,.0026,pixel);
    let rib=cos(6.2832*stitch.x);
    let purl=cos(6.2832*(stitch.y+.5*abs(fract(stitch.x)-.5)*4.));
    nap=wide*(.0006*rib+.00028*purl+.0002*fleck);
    return vec4f(dye*(1.+wide*(.26*rib+.16*purl+.3*fleck)+.16*blot),.95);
}
// Seed depth only for fully opaque texels. Leave the entire fringe and
// its strand-dependent coverage to the original colour pass below.
fn solid_cloth(uv:vec2f)->bool {
    let hair=cloth.params.w==22.;
    return textureSample(albedo,tiles,select(uv,lock_uv(uv),hair)).a>=select(1.,LOCK_CORE,hair);
}
@fragment fn clothDepth(v:Varying){
    if !solid_cloth(v.uv) || clipped(v.p) || dissolved(v.clip,v.intrinsic.z) {discard;}
}
// Clip-only depth pass for opaque Finish::Solid actor parts in reflections.
@fragment fn clothDepthClipped(v:Varying){
    if clipped(v.p) || dissolved(v.clip,v.intrinsic.z) {discard;}
}
// The covered core of a lock is solid and writes depth. Its frayed edges are
// blended over the finished picture, so they stay soft at any distance.
const LOCK_CORE=.62;
@fragment fn solidClothPixel(v:Varying)->@location(0) vec4f {return dressed(v,false,true);}
@fragment fn clothPixel(v:Varying)->@location(0) vec4f {return dressed(v,false,false);}
@fragment fn wispPixel(v:Varying)->@location(0) vec4f {return dressed(v,true,false);}
fn dressed(skinned:Varying,wisp:bool,solid:bool)->vec4f {
    var v=skinned;
    let hair=!solid && cloth.params.w==22.;
    var tex=textureSample(albedo,tiles,select(v.uv,lock_uv(v.uv),hair));
    let bump=textureSample(detail,tiles,v.uv).xyz;
    let ocular=v.params.w==21.;
    let dp=dpdx(v.p); let dq=dpdy(v.p);
    let du=dpdx(v.uv); let dv=dpdy(v.uv);
    var soften=1.;
    if ocular {
        let eye=eyeball(v,dp,dq,du,dv);
        v.n=eye.normal;
        tex=vec4f(eye.color,1.);
        soften=eye.blur;
    }
    var n=select(perturb(normalize(v.n),dp,dq,du,dv,bump,.61),v.n,ocular);
    let actor=u32(round(v.intrinsic.z));
    if cloth.params.w==20. {
        // The opening is shortened where hair grows. Roots stain the skin.
        let stain=2.-2.*length(v.params.xyz);
        let generated=cloth.seams[1].w;
        let roots=short_hairs(smoothstep(.04,mix(.96,.74,generated),stain),v.local,v.tint.w,actor,max(length(dp),length(dq)));
        let teeth=v.uv.x<-.5;
        var skin:Skin;
        if teeth {skin=enamel(v.uv+vec2f(2.,0.));}
        else {skin=complexion(tex.rgb,v.uv,v.local,actor,v.satin,du,dv);}
        flesh=Flesh(normalize(v.params.xyz),max(v.params.w,.8*roots),normalize(v.n),skin.oil*(1.-roots));
        let photo=tex.rgb;
        tex=vec4f(skin.color,1.);
        if roots>0. {
            // The gaps between a few wide locks stand for hair, not for scalp.
            let depth=mix(.92,.60,locks_drawn(v.p));
            let base=cloth.seams[0].rgb*mix(depth,.85,generated);
            tex=vec4f(mix(tex.rgb,base,mix(.88,.99,generated)*roots),1.);
        }
        v.params=cloth.params;
        if !teeth && (f.scene.z!=1. || ultra_tier()) {n=pores(n,photo,v.uv,dp,dq,du,dv,skin.height);}
    }
    let tailoring=cloth.params.w==25. || cloth.params.w==29.;
    if tailoring || cloth.params.w==23. {
        cut=Cut(v.params.x,v.params.y,v.params.z,v.params.w);
        v.params=cloth.params;
    }
    var yarn=vec2f(.5,0.);
    var joined=0.;
    if tailoring {
        // From across the room a fold is narrower than a pixel.
        let near=1.-smoothstep(.004,.009,max(length(dp),length(dq)));
        // Between two joints a triangle may start on one limb's measure and end
        // on the other's. A real length cannot change faster than the cloth.
        let rate=abs(vec2f(dpdx(cut.along),dpdy(cut.along)))/max(vec2f(length(dp),length(dq)),vec2f(1e-6));
        cut.fold*=1.-smoothstep(1.2,1.7,max(rate.x,rate.y));
        var height=0.;
        if near>0. {
            yarn=yarns(v.uv,du,dv);
            let sewn=seams(v.local,v.uv,v.tint.w,v.satin,max(length(dp),length(dq)));
            joined=near*sewn.y;
            let fold=folds(v.local,v.uv,v.tint.w);
            height=near*(fold.x+sewn.x)+yarn.x*yarn.y*.00009;
            cut.closed=1.-(1.-cut.closed)*(1.-near*fold.y)*(1.-near*sewn.z);
        }
        v.satin=0.;
        n=relief(n,height,dp,dq);
    }
    let street=cloth.params.w==28.;
    var outer=vec4f(0.);
    if street {
        cut=Cut(0.,0.,0.,v.params.x);
        let stuff=u32(round(v.params.w*127.));
        let dye=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
        outer=worn_street(v.uv,stuff,dye,max(length(dp),length(dq)));
        v.params=vec4f(outer.w,select(0.,1.,stuff==6u),0.,28.);
        n=relief(n,nap,dp,dq);
        if dot(v.n,f.eye_time.xyz-v.p)<0. {n=-n; v.n=-v.n;}
    }
    if hair {
        // Coils turn too tightly to mirror a lamp as one band.
        let coiled=v.uv.x-8.*floor(v.uv.x*.125)>=6.;
        strand=Strand(normalize(v.params.xyz),v.params.w,tex.r,tex.g,v.uv.y,select(1.,.13,coiled));
        v.params=cloth.params;
        // Round the lock, and each bundle in it, so that they turn from the
        // light at both edges.
        let across=(fract(v.uv.x)-.5)*.6+(tex.b-.5)*1.6;
        let side=cross(strand.along,normalize(v.n));
        // A lock just past the horizon still faces the sky and not the floor.
        // Turn it as far as the edge of the head, never over.
        let toward=normalize(f.eye_time.xyz-v.p);
        let skin=normalize(v.n);
        n=normalize(skin-toward*min(0.,dot(skin,toward)-.05)+side*across*.55);
    }
    let cosmetic=!solid && (v.params.w==26. || v.params.w==27.);
    if v.params.w==26. && cloth.seams[1].w>0. {
        // Let skin show between fibres, especially at the inner ends.
        tex.a*=cloth.seams[2].z*mix(.72,1.,smoothstep(.007,.022,abs(v.local.x)));
    }
    let lock=v.local.x*546.+v.local.y*94.+v.local.z*310.;
    let fibre=sin(lock+2.4*sin(lock*.46)+12.*v.local.y);
    let ratio=v.local.y/v.tint.w;
    if !solid {
        if tex.a<select(select(.31,LOCK_CORE,hair),.02,wisp) || (wisp && hair && tex.a>=LOCK_CORE) || dot(f.clip,vec4f(v.p,1.))<.002 || dissolved(v.clip,v.intrinsic.z) {discard;}
    }
    let dye=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    var color=tex.rgb*dye;
    if actor>=8u && v.params.w==23. {
        // Recover fabric structure from dark crimson damask (1854), charcoal
        // jacquard (1613) and lighter floral cloth (1730) before dyeing so
        // non-red jewel tones never cancel against coloured ground fabric.
        let level=dot(tex.rgb,vec3f(.2126,.7152,.0722));
        let peak=max(tex.r,max(tex.g,tex.b));
        let floor_c=min(tex.r,min(tex.g,tex.b));
        let chroma=(peak-floor_c)/max(peak,.0001);
        let fabric_v=mix(level,peak,chroma*chroma*chroma);
        let cloth_v=min(1.,fabric_v*3.6/(1.+1.8*fabric_v));
        let peak_dye=max(dye.r,max(dye.g,dye.b));
        let dyed=mix(dye,vec3f(peak_dye),.28*smoothstep(.45,.88,cloth_v));
        color=cloth_v*dyed;
    }
    if hair {
        // Strands differ in melanin, whole locks differ a little more, and
        // hair is paler where the sun has reached the ends.
        let own=fract(floor(v.uv.x*.125)*.618);
        color=pow(max(v.tint.rgb,vec3f(.001)),vec3f(1.10-.14*strand.tip+.10*(own-.5)+.26*(strand.tone-.5)))
            *(.62+.76*strand.height);
    }
    if tailoring {
        // The groom's jacket is a scan with blotches in it. Give it the
        // plain ivory of its cloth and leave the marks to the weave.
        if actor==1u {
            let level=dot(color,vec3f(.3,.59,.11));
            let grey=saturate(1.-6.*(max(color.r,max(color.g,color.b))-min(color.r,min(color.g,color.b))));
            color=mix(color,vec3f(.62,.565,.495),smoothstep(.34,.55,level)*grey);
        }
        if actor>=8u && v.params.w==25. {color=guest_suit(tex.rgb,select(suiting(actor),dye,townsperson(actor)));}
        let tie=silk_tie(v.uv,actor,max(length(dp),length(dq)));
        color=mix(color,tie.rgb,tie.a);
        color*=(1.+(yarn.x-.5)*.26*yarn.y)*(1.-.30*joined);
    }
    if street {color=outer.rgb;}
    if v.params.w==29. {
        // Ada wears ink wool over a cream blouse. Retain the actual seam
        // and button shadows in the suit atlas.
        let level=dot(tex.rgb,vec3f(.3,.55,.15));
        let shirt=smoothstep(.40,.62,tex.g/max(tex.r,.001));
        color=mix(level*vec3f(.094,.19,.28),tex.rgb*vec3f(1.03,.91,.80),shirt);
    }
    if cosmetic {
        // Brows are a little darker than the hair and lashes darker still.
        let dye=cloth.seams[0].rgb;
        let brow=mix(.55*dye,.61*dye+vec3f(.020,.012,.008),cloth.seams[1].w);
        color=select(brow,.16*dye,v.params.w==27.)*(.8+.4*tex.g);
    }
    if v.satin>0. && v.local.x>.13 && abs(v.uv.x-.094)<.04 && v.uv.y>.82 {
        // A torn outer layer, a darker folded lining and short frayed
        // threads. Keep the underskirt opaque even as the dancer turns.
        let h=1.-v.uv.y;
        let seam=(v.uv.x-.094)*2.7+.071*h+.0027*sin(139.*h)+.00086*sin(915.*h);
        let span=saturate((.157*v.satin-h)/.157);
        let gap=span*(.008+.011*span+.003*sin(82.*h));
        let dist=abs(seam)-gap;
        let cut=(1.-smoothstep(-.0015,.0015,dist))*smoothstep(.0,.045,span);
        let thread=pow(.5+.5*cos(1160.*h+seam*44.+sin(h*230.)*2.3),13.);
        let fray=(1.-smoothstep(.0005,.0035+thread*.004,abs(dist)))*smoothstep(.0,.08,span);
        let lining=vec3f(.29,.18,.17)*(.28+.48*smoothstep(-.014,.016,seam)+.24*thread);
        color=mix(color,lining,cut);
        color=mix(color,vec3f(1.,.89,.73),fray*(.67+.31*thread));
    }
    // The alpha channel is an in-focus holdout in the film pass. Restrict
    // diffraction to the animated head; leave clothing and the room intact.
    // Its softness spans two millimetres of skin. A fixed number of pixels
    // wipes the eyes and mouth from everyone past arm's length. Measure it
    // here, where a face seen through a doorway still has its own distance.
    let portrait=smoothstep(.862,.900,ratio)*(1.-smoothstep(.99,1.03,ratio));
    let softness=saturate(.294*f.screen.z/max(.1,distance(f.eye_time.xyz,v.p)));
    color=weather_person_coat(v.p,v.local,n,u32(round(v.params.w)),color);
    var light=illuminate(v,n,color);
    if f.flux.x>0. && f.weather.x>0. && v.local.y>1.20 && !cosmetic && !ocular {
        // Subtle warm room-lit grazing shimmer on shoulders & hair during upheaval
        // (zero neon rainbow halo).
        let edge=1.-smoothstep(.04,select(.46,.72,hair),abs(dot(normalize(v.n),normalize(f.eye_time.xyz-v.p))));
        let room_catch=energy(volume_uv(v.p)).rgb*f.weather.x;
        let gain=smoothstep(1.20,1.42,v.local.y)*(1.-smoothstep(5.,11.,1./v.clip.w));
        light+=f.flux.x*upheaval(v.p,f.rewrite,f.scene.w)*gain*edge*edge*room_catch*.32;
    }
    if v.intrinsic.y>0. {light=mix(light,snagged(v,light,color),v.intrinsic.y);}
    let captured=wearerClock(actor).y;
    if captured>=0. {
        // Stasis: cool silver-plate stillness with crisp room-lit frosted-glass
        // grazing sheen — zero rainbow iridescence or sci-fi scanline.
        let view_dir=normalize(f.eye_time.xyz-v.p);
        let grazing=1.-saturate(abs(dot(normalize(v.n),view_dir)));
        let rim=grazing*grazing*grazing;
        let luma_val=dot(light,vec3f(.21,.72,.07));
        let chilled=mix(light,vec3f(luma_val)*vec3f(.78,.86,1.02),.46);
        let room_lamp=energy(volume_uv(v.p)).rgb*(.08+.92*f.weather.x);
        let frost_grain=.75+.50*fibres(v.local.xy*58.+v.local.z*41.);
        let glass_sheen=(room_lamp*.38+vec3f(.08,.11,.16)*f.weather.x)*rim*frost_grain;
        light=chilled*.92+glass_sheen;
    }
    if v.intrinsic.x>0. {light=scorch(v,light,wearerTime(actor));}
    if wisp {
        // Skin shows between the hairs of a brow. Shrinking the texture thins
        // the finest of them, so bring those back up.
        let fringe=select(saturate(.92*pow(max(tex.a,0.),.72)),.94*tex.a,v.params.w==27. || (cosmetic && cloth.seams[1].w>0.));
        let cover=select(fringe,min(1.,tex.a/LOCK_CORE),hair);
        return vec4f(light,cover);
    }
    // The film pass melts a head only while the dream itself is bending.
    let melt=saturate(3.*f.flux.x+2.*f.scene.w)*soften*softness;
    let holdout=1.-portrait*(.3+.7*melt);
    return vec4f(light,select(holdout,v.clip.w,f.scene.z==1.));
}
