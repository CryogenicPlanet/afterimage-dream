// Finishes of the hotel's fixed interior: 13 polished wood, 14 painted
// panelling, 15 silk, 16 ceiling plaster, 17 scagliola, 18 brass and gilding,
// 19 glazed brick.
// building() hands each piece its own metres, with x along the longest side,
// so grain and polish follow the work. uv.x<0 marks a moulding, whose uv.y runs
// from an exposed edge at 0 to a dirty hollow at 1. On a plain board uv holds
// half the section. satin is a fixed number for every separate piece.
struct Coat { pigment:vec3f, n:vec3f, rough:f32, metal:f32 }

// One slab, from the marble map: broad seams, hairlines, drift and crystal.
// A dark stone is healed with pale calcite and a pale one with grey clay.
fn veined(stone_base:vec3f,s:vec4f)->vec3f {
    let pale=smoothstep(.08,.30,dot(stone_base,vec3f(.25,.6,.15)));
    let body=stone_base*(.62+.76*s.b)*(.90+.20*s.a);
    let calcite=mix(body,vec3f(.50,.41,.32),saturate(.62*s.r+.20*s.g));
    let clay=body*mix(vec3f(1.),vec3f(.40,.41,.45),saturate(.86*s.r+.36*s.g));
    return mix(calcite,clay,pale);
}

fn interior(v:Varying,style:u32,paint:vec3f,face:vec3f,dp:vec3f,dq:vec3f,room:vec2f,ru:vec2f,rv:vec2f,pixel:f32)->Coat {
    let q=v.local;
    let su=dpdx(q);let sv=dpdy(q);
    let moulded=v.uv.x<0.;
    // Around the section, y+z changes on every long face of a board.
    let at=vec2f(q.x,q.y+q.z)+vec2f(3.7,1.9)*v.satin;
    let du=vec2f(su.x,su.y+su.z);let dv=vec2f(sv.x,sv.y+sv.z);
    let height=v.p.y;
    let rim=max(v.uv.x-abs(q.y),v.uv.y-abs(q.z));
    let bare=select(1.-smoothstep(.0,.013,rim),saturate(1.-2.*v.uv.y),moulded);
    let nook=select(0.,saturate(2.*v.uv.y-1.),moulded);
    // Age belongs to the room. It carries across neighbouring pieces.
    let age=textureSampleGrad(wall,tiles,room*.37,ru*.37,rv*.37);
    let touch=height-1.12;
    let hands=exp(-14.*touch*touch)*smoothstep(.40,.68,age.g);
    let dust=smoothstep(.62,.95,face.y)*(.45+.55*age.b);
    let close=1.-smoothstep(.0015,.006,pixel);
    var c=Coat(paint,face,v.params.x,v.params.y);
    if style==13u {
        // Growth rings are contours of a slow field drawn out along the board.
        let scale=vec2f(.45,1.6);
        let fibre=textureSampleGrad(wall,tiles,at*scale,du*scale,dv*scale);
        let ring=.5+.5*cos(6.2832*(fibre.g*3.4+at.y*5.));
        let figure=mix(.5,ring,1.-smoothstep(.004,.022,pixel))*.38+.62*fibre.a;
        let pore=smoothstep(.60,.80,fibre.a)*close;
        c.pigment=paint*mix(vec3f(.52,.44,.38),vec3f(1.62,1.46,1.30),figure)*(1.-.42*pore);
        let worn=bare*smoothstep(.40,.66,age.b+.22*hands);
        c.pigment=mix(c.pigment,vec3f(.36,.205,.10)*(.6+.7*figure),.52*worn);
        c.pigment*=1.-.62*nook;
        // French polish is deepest where nobody touches it.
        c.rough=clamp(v.params.x*mix(.58,1.10,age.g)+.10*worn+.20*nook-.05*hands,.14,.9);
        let mark=textureSampleGrad(wall_n,tiles,at*1.7,du*1.7,dv*1.7).rgb;
        c.n=perturb(face,dp,dq,du,dv,mark,.16);
    }else if style==14u {
        // Brushed oil paint, rubbed back on the arrises with umber left in
        // the quirks. Hands darken and polish it at the height of a rail.
        let scale=vec2f(.8,2.7);
        let brush=textureSampleGrad(wall,tiles,at*scale,du*scale,dv*scale);
        let crackle=textureSampleGrad(stone,tiles,at*1.31,du*1.31,dv*1.31).g*close;
        c.pigment=paint*(.86+.20*brush.a+.16*(age.g-.5))*(1.-.30*crackle);
        let chip=smoothstep(.62,.70,.52*brush.b+.44*bare+.10*age.g);
        c.pigment=mix(c.pigment,vec3f(.46,.38,.28),.72*chip*bare);
        let scuff=smoothstep(.62,.80,textureSampleGrad(wall,tiles,room*vec2f(.7,2.3),ru*vec2f(.7,2.3),rv*vec2f(.7,2.3)).a);
        c.pigment*=1.-.46*scuff*(1.-smoothstep(.10,.42,height));
        c.pigment*=mix(vec3f(1.),vec3f(.40,.31,.22),.80*nook);
        c.pigment*=mix(vec3f(1.),vec3f(.80,.74,.66),.55*hands);
        // Lamp smoke settles on the upper wall.
        c.pigment*=1.-.13*smoothstep(2.6,5.2,height)*age.b;
        c.rough=clamp(v.params.x*(.72+.34*brush.a+.26*(age.g-.5))-.12*hands+.24*nook+.2*chip,.16,.9);
        let mark=textureSampleGrad(wall_n,tiles,at*1.3,du*1.3,dv*1.3).rgb;
        c.n=perturb(face,dp,dq,du,dv,mark,.13);
    }else if style==15u {
        // Silk damask over wadding. uv holds half the panel and local its
        // plane. The satin figure floats warp, the ground is ribbed by weft.
        let hang=room*vec2f(1.52,-1.013);
        let hu=ru*vec2f(1.52,-1.013);let hv=rv*vec2f(1.52,-1.013);
        let cloth_at=textureSampleGrad(wall,tiles,hang,hu,hv);
        let slub=textureSampleGrad(wall,tiles,room.yx*vec2f(.9,5.3),ru.yx*vec2f(.9,5.3),rv.yx*vec2f(.9,5.3)).a;
        let figure=cloth_at.r;
        let view=normalize(f.eye_time.xyz-v.p);
        // Face on, the satin is the paler field. Along the wall it goes dark
        // and the ribbed ground catches the light instead.
        let across=length(cross(view,face));
        let turn=mix(1.,-.55,smoothstep(.25,.97,across));
        let tone=1.+(figure-.42)*.74*turn;
        c.pigment=paint*tone*(.80+.40*slub)*(.90+.24*(age.g-.5));
        let thread=cos(6.2832*room*vec2f(710.,620.));
        let seen=1.-smoothstep(.00025,.0009,pixel);
        c.pigment*=1.+.13*seen*mix(thread.y,thread.x,figure);
        // The wadding falls away to the frame, and dust settles into the fold.
        let edge=v.uv-abs(q.xy);
        let roll=(1.-smoothstep(vec2f(0.),vec2f(.075),edge))*sign(q.xy);
        let side=abs(vec3f(face.z,0.,face.x));
        c.n=normalize(face+(side*roll.x+vec3f(0.,roll.y,0.))*.34+vec3f(0.,(slub-.5)*.09,0.)*(1.-figure));
        c.pigment*=1.-.34*max(abs(roll.x),abs(roll.y));
        c.pigment*=mix(vec3f(1.),vec3f(.82,.76,.70),.5*hands);
        c.rough=mix(.66,.40,figure)+.10*(slub-.5);
        c.metal=0.;
    }else if style==16u {
        // Distemper on lath and plaster, with settlement cracks and one old leak.
        let trowel=textureSampleGrad(wall,tiles,room*.83,ru*.83,rv*.83);
        let crack=textureSampleGrad(stone,tiles,room*.29,ru*.29,rv*.29).g*(1.-smoothstep(.006,.024,pixel));
        let stain=abs(age.g-.60);
        c.pigment=paint*(.84+.30*trowel.b*trowel.g+.18*(age.g-.5))*(1.-.42*crack);
        c.pigment*=mix(vec3f(1.),vec3f(.79,.67,.50),.6*smoothstep(.030,.0,stain)*smoothstep(.5,.7,trowel.g));
        c.pigment*=1.-.5*nook;
        if abs(face.y)<.5 {
            // On a wall, soot runs down from the pipes and the limewash
            // flakes to the green coat below it.
            let run=textureSampleGrad(wall,tiles,room.yx*vec2f(.21,1.3),ru.yx*vec2f(.21,1.3),rv.yx*vec2f(.21,1.3)).a;
            c.pigment*=mix(vec3f(1.),vec3f(.50,.43,.35),.75*smoothstep(.52,.82,run)*smoothstep(1.4,5.2,height));
            // It starts in one damp corner. The kitchen is repainted each spring.
            let damp=textureSampleGrad(wall,tiles,room*.071+.4,ru*.071,rv*.071).g;
            let flake=.30*trowel.g+.25*age.b+.85*damp-select(1.06,.95,v.p.z>9.);
            let lost=smoothstep(0.,.012+pixel,flake);
            c.pigment=mix(c.pigment,vec3f(.105,.135,.105)*(.7+.6*trowel.b),.85*lost);
            c.pigment*=1.-.45*smoothstep(.016,.0,abs(flake))*(1.-smoothstep(.004,.02,pixel));
        }
        c.rough=.74+.16*trowel.b;
        let lay=textureSampleGrad(stone_n,tiles,room*.61,ru*.61,rv*.61).rgb;
        c.n=perturb(face,dp,dq,ru,rv,lay,.075);
    }else if style==17u {
        // Polished column stone. The seams climb the shaft at a slant.
        let turn=vec2f(at.y*.34+q.x*.11,q.x*.30);
        let tu=vec2f(du.y*.34+su.x*.11,su.x*.30);let tv=vec2f(dv.y*.34+sv.x*.11,sv.x*.30);
        c.pigment=veined(paint,textureSampleGrad(stone,tiles,turn,tu,tv))*(1.-.5*nook);
        let mark=textureSampleGrad(wall_n,tiles,at*1.1,du*1.1,dv*1.1).rgb;
        c.n=perturb(face,dp,dq,du,dv,mark,.10);
        c.rough=clamp(v.params.x*(.75+.5*age.g)+.12*hands,.12,.8);
    }else if style==19u {
        // Glazed brick in stretcher bond, crazed and never quite in plane.
        const brick=vec2f(.200,.075);
        let row=floor(room.y/brick.y);
        let g=vec2f(room.x/brick.x+.5*(row-2.*floor(row*.5)),room.y/brick.y);
        let id=floor(g);
        let b=(g-id-.5)*brick;
        let seed=vec2f(grain(id+.5),grain(id+61.3));
        let h=.5*brick-abs(b);
        let aa=max(pixel*.5,.0003);
        let seen=1.-smoothstep(.006,.024,aa);
        let edge=min(h.x,h.y);
        let joint=mix(.075,saturate((.0022-edge)/(2.*aa)+.5),seen);
        let craze=textureSampleGrad(stone,tiles,room*2.7+seed,ru*2.7,rv*2.7).g*close;
        let grease=smoothstep(.50,.72,.6*age.g+.4*age.b);
        c.pigment=paint*(1.+(.34*(seed.x-.5)+.12*smoothstep(.03,.0,h.y))*seen)*(1.-.35*craze);
        c.pigment*=mix(vec3f(1.),vec3f(.83,.74,.58),.55*grease+.35*hands);
        c.pigment=mix(c.pigment,vec3f(.12,.105,.085),.85*joint);
        let pillow=select(vec2f(0.,sign(b.y)),vec2f(sign(b.x),0.),h.x<h.y)*(1.-smoothstep(.002,.012,edge));
        let lean=((seed-.5)*.05+pillow*.42)*seen;
        let across=select(select(vec3f(0.,0.,1.),vec3f(1.,0.,0.),abs(face.z)>abs(face.x)),vec3f(1.,0.,0.),abs(face.y)>.65);
        let up=select(vec3f(0.,1.,0.),vec3f(0.,0.,1.),abs(face.y)>.65);
        c.n=normalize(face+across*lean.x+up*lean.y);
        c.rough=clamp(v.params.x+.10*(age.b-.5)+.20*grease+.5*joint,.09,.9);
    }else {
        // Rubbed bright on every edge a duster or a hand can reach, brown in
        // the hollows, and dull with fingerprints in between.
        let brush=textureSampleGrad(wall,tiles,at*vec2f(1.4,6.1),du*vec2f(1.4,6.1),dv*vec2f(1.4,6.1));
        let mark=textureSampleGrad(wall_n,tiles,at*2.3,du*2.3,dv*2.3).rgb;
        let tarnish=saturate(.75*nook+.62*smoothstep(.52,.80,.6*age.g+.4*brush.b)*(1.-bare));
        c.pigment=paint*mix(vec3f(.92,.90,.86),vec3f(1.16,1.12,1.02),bare)*(.90+.20*brush.a);
        c.pigment=mix(c.pigment,paint*vec3f(.34,.25,.17)+vec3f(.010,.013,.009),tarnish);
        let print=smoothstep(.55,.75,brush.b)*exp(-5.*touch*touch);
        c.rough=clamp(v.params.x*(.72+.44*brush.a)+.30*tarnish+.13*print-.05*bare,.13,.9);
        c.metal=v.params.y*(1.-.48*tarnish);
        c.n=perturb(face,dp,dq,du,dv,mark,.24);
    }
    if moulded {
        // A bead thinner than a pixel is a soft line, never a row of sparks.
        c.rough=mix(c.rough,max(c.rough,.62),smoothstep(.003,.014,pixel));
    }
    c.pigment=mix(c.pigment,vec3f(.21,.19,.165),.36*dust);
    c.rough=mix(c.rough,.86,.55*dust);
    c.metal*=1.-.5*dust;
    return c;
}

// Wool pile with metal-wrapped thread along the borders. uv spans the carpet.
fn pile(v:Varying,dye:vec3f,face:vec3f,aisle:bool,pixel:f32)->Coat {
    let p=v.p.xz;
    let dx=dpdx(p);let dy=dpdy(p);
    let brushed=textureSampleGrad(wall,tiles,p*.57,dx*.57,dy*.57);
    let tuft=textureSampleGrad(wall,tiles,p*3.1,dx*3.1,dy*3.1);
    let view=normalize(f.eye_time.xyz-v.p);
    // The nap was laid in one direction. Vacuums and shoes push it both ways,
    // and it looks deep from one side and pale from the other.
    let turn=2.6*(brushed.g-.5)+.9*(brushed.b-.5);
    var lay=vec2f(sin(turn),-cos(turn))*smoothstep(.0,.08,abs(brushed.g-.47));
    let side=abs(2.*v.uv.x-1.);
    if aisle {
        // Two people, one going out and one coming back.
        for(var i=0;i<2;i++) {
            let way=f32(1-2*i);
            let walk=vec2f((p.x-.62*way+.14*sin(p.y*.7+way))*way,p.y*way/.74);
            let n=floor(walk.y);
            let foot=n-2.*floor(n*.5);
            let q=vec2f(walk.x+.11*(2.*foot-1.),(walk.y-n-.5)*.74);
            let sole=length(q/vec2f(.050,.085)-vec2f(0.,.55));
            let heel=length(q/vec2f(.034,.040)+vec2f(0.,2.1));
            let print=1.-smoothstep(.85,1.05,min(sole,heel));
            lay=mix(lay,vec2f(0.,way),.8*print*step(.3,grain(vec2f(n,f32(i)))));
        }
    }
    let sight=dot(view.xz,lay);
    let trodden=select(0.,(1.-smoothstep(.10,.62,side))*smoothstep(.36,.62,brushed.g),aisle);
    // Each new lot of wool took the dye a little differently.
    let lot=.93+.14*fibres(vec2f(p.y*3.3,4.7));
    let close=1.-smoothstep(.0009,.0045,pixel);
    let knot=v.uv*vec2f(select(620.,1240.,aisle),select(930.,4440.,aisle));
    let id=floor(knot);
    let yarn=grain(id)-.5;
    let gap=length(fract(knot)-.5);
    var c=Coat(dye*lot*(1.+.30*sight)*(.86+.28*tuft.b),face,.93,0.);
    c.pigment=mix(c.pigment,c.pigment*.82+.035,.55*trodden);
    c.pigment*=1.+close*(.34*yarn-.42*smoothstep(.30,.62,gap));
    c.n=normalize(face+vec3f(lay.x,0.,lay.y)*.13+close*vec3f(yarn,0.,grain(id+7.7)-.5)*.42);
    // Gold thread shows as warm, bright ink in the woven border.
    let gilt=smoothstep(.16,.30,dye.g)*smoothstep(.10,.24,dye.r-dye.b);
    let ply=vec2f(grain(id*vec2f(1.,.5)),grain(id+31.))-.5;
    let strand=normalize(face+vec3f(ply.x,0.,ply.y)*mix(.34,.75,close));
    let spark=pow(saturate(dot(strand,normalize(view+vec3f(.18,1.05,-.22)))),36.);
    let dream=saturate(1.4*f.focus.w-.25+6.*abs(f.bend.z));
    let order=mix(vec3f(1.,.74,.40),.5+.5*cos(6.2832*(v.uv.y*9.+dot(view,vec3f(1.7,.6,.9)))+vec3f(0.,2.1,4.2)),dream);
    c.pigment=mix(c.pigment,dye*vec3f(1.10,.92,.70),gilt)+gilt*order*spark*(.55+1.5*dream)*f.weather.x*close;
    c.n=normalize(mix(c.n,strand,gilt*.7));
    c.rough=mix(c.rough,.42,gilt);
    c.metal=.66*gilt;
    return c;
}

// Furniture that has been used for years. pigment has the grain or weave of
// its own finish already. This adds what hands, polish and dust did to it.
fn handled(v:Varying,id:u32,pigment:vec3f,face:vec3f,dp:vec3f,dq:vec3f,pixel:f32)->Coat {
    var c=Coat(pigment,face,v.params.x,v.params.y);
    let fade=1.-smoothstep(.004,.02,pixel);
    if fade<=0. && id!=11u {return c;}
    let q=v.local;
    let at=vec2f(q.x+.61*q.z,q.y+.43*q.z);
    let du=dpdx(at);let dv=dpdy(at);
    let wear=textureSampleGrad(wall,tiles,at*1.9,du*1.9,dv*1.9);
    let grime=(wear.g-.5)*fade;
    if id==2u {
        // Velvet keeps the last stroke of a hand, pale one way, dark the other.
        let view=normalize(f.eye_time.xyz-v.p);
        let nap=smoothstep(.34,.66,wear.g)*2.-1.;
        let edge=1.-saturate(dot(view,face));
        c.pigment*=1.+fade*nap*(.09+.24*edge)+.22*edge*edge;
        c.rough=clamp(c.rough+.10*nap*fade,.2,1.);
        return c;
    }
    let mark=textureSampleGrad(wall_n,tiles,at*2.9,du*2.9,dv*2.9).rgb;
    if id==11u {
        // Cut and polished, so it shows the same veins as the floors.
        c.pigment=veined(pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2)),textureSampleGrad(stone,tiles,at*.62,du*.62,dv*.62));
        c.rough=clamp(c.rough*(1.+.8*grime),.1,.6);
        c.n=perturb(face,dp,dq,du,dv,mark,.08*fade);
        return c;
    }
    if id==21u {
        // Creased where it bends and rubbed pale along the creases.
        let crease=textureSampleGrad(stone,tiles,at*2.3,du*2.3,dv*2.3).g*fade;
        c.pigment*=(1.+.7*grime)*(1.-.45*crease);
        c.rough=clamp(c.rough*(1.+.6*grime)+.16*crease,.12,.95);
        c.n=perturb(face,dp,dq,du,dv,mark,.20*fade);
        return c;
    }
    let print=smoothstep(.55,.78,wear.b)*fade;
    c.rough=clamp(c.rough*(1.+.9*grime)+.10*print,.08,.95);
    c.n=perturb(face,dp,dq,du,dv,mark,select(.10,.20,id==6u)*fade);
    if id==6u {
        let tarnish=smoothstep(.10,.32,grime+.35*(wear.a-.5));
        c.pigment*=mix(vec3f(1.04,1.02,1.),vec3f(.58,.50,.40),tarnish);
        c.metal*=1.-.30*tarnish;
        c.rough=min(c.rough+.14*tarnish,.95);
    }else {
        c.pigment*=1.+.42*grime;
    }
    return c;
}
