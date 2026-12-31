// Portable surface response. Input color is linear. p is in asset-local metres.
fn grain(p:vec2f) -> f32 {
    var k=fract(vec3f(p.xyx)*vec3f(.1031,.1099,.1371));
    k+=dot(k,k.yzx+33.33);
    return fract((k.x+k.y)*k.z);
}
fn fibres(p:vec2f)->f32{
    let i=floor(p);let f=fract(p);let t=f*f*(3.-2.*f);
    return mix(mix(grain(i),grain(i+vec2f(1,0)),t.x),mix(grain(i+vec2f(0,1)),grain(i+1.),t.x),t.y);
}
fn embroidery(d:f32,width:f32)->f32{
    return 1.-smoothstep(width*.61,width+.0015,abs(d));
}
fn medallion(p:vec2f)->vec3f{
    let a=atan2(p.x,p.y);
    let r=length(p);
    let wave=cos(8.*a);
    let leaf=abs(cos(a*4.));
    let edge=.735+.114*wave+.025*cos(24.*a);
    let petal=abs(r-.391)-.18*pow(leaf,3.);
    let outline=max(embroidery(petal,.013),embroidery(r-edge,.016));
    let ring=max(embroidery(r-.16-.028*wave,.017),embroidery(r-edge-.067,.008));
    let bud=embroidery(length(vec2f(r-.39,sin(a*4.)*.21))-.059,.018);
    let gold=max(max(outline,ring),max(bud,embroidery(r-.055,.034)));
    return vec3f(1.-smoothstep(edge-.014,edge+.014,r),1.-smoothstep(-.014,.014,petal),gold);
}
fn weave(uv:vec2f,base:vec3f,aisle:bool)->vec3f{
    let ratio=select(1.5,17./4.75,aisle);
    let q=(uv-.5)*vec2f(2.,2.*ratio);
    let a=abs(q);
    let d=min(1.-a.x,ratio-a.y);
    let braid=select(q.y,q.x,1.-a.x>ratio-a.y);
    // Vegetable dyes a century on. Every colour has sunk towards the wool.
    let indigo=select(vec3f(.030,.041,.062),vec3f(.014,.019,.030),aisle);
    let gold=vec3f(.215,.128,.052);
    let copper=vec3f(.165,.050,.030);
    let ivory=vec3f(.245,.180,.105);
    var ink:vec3f;
    if d<.224 {
        let wave=sin(braid*31.4);
        let stem=embroidery(d-.126-.029*wave,.004);
        let leaf=medallion(vec2f(fract(braid*5.+.5)-.5,(d-.12)*4.)*2.95);
        ink=mix(indigo,base*.66,leaf.x);
        ink=mix(ink,copper,leaf.y);
        ink=mix(ink,ivory,max(stem*.56,leaf.z));
    }else {
        let grid=q*vec2f(6.,6.);
        let vine=abs(sin(3.14159*grid.x)*sin(3.14159*grid.y));
        let detail=embroidery(vine-.58,.11);
        let row=round(grid.y*.5);
        let lobe=fract(grid*.5+vec2f(.5+.5*row,.5))-.5;
        let flourish=medallion(lobe*3.1);
        ink=mix(base,base*.62,flourish.x);
        ink=mix(ink,copper,flourish.z*.35+.13*detail);
        let k=select(q.y,fract(q.y*0.7+.5)*1.42857-.714285,aisle);
        let motif=medallion(vec2f(q.x,k)/select(.68,.63,aisle));
        // Down the aisle the rosettes stay close to the ground colour, dark
        // enough to count from the far door.
        ink=mix(ink,select(indigo,base*.20+.55*indigo,aisle),select(.80,.66,aisle)*motif.x);
        ink=mix(ink,base*1.22,select(.8,.58,aisle)*motif.y);
        ink=mix(ink,gold,motif.z*select(.72,.30,aisle));
        let corner=a-vec2f(.76,ratio-.24);
        if !aisle && length(corner)<.32 {
            let sprays=medallion(corner*3.37);
            ink=mix(ink,indigo,sprays.x);
            ink=mix(ink,copper,sprays.y);
            ink=mix(ink,ivory,sprays.z);
        }
    }
    let rails=max(embroidery(d-.214,.006),embroidery(d-.04,.008));
    let knot=max(embroidery(d-.183-.005*sin(braid*168.),.0035),embroidery(d-.064-.005*sin(braid*168.),.0035));
    ink=mix(ink,gold,max(rails,knot));
    ink=mix(ink,ivory,max(embroidery(d-.025,.003),embroidery(d-.234,.003)));
    let n=grain(floor(q*vec2f(500.,790.)));
    return ink*(.79+.28*n+.11*fibres(q*80.))*(.87+.15*pow(abs(cos(q.y*64.)),2.));
}
// Thin living tissue. Charts follow scenery/src/flora.rs: U crosses the petal
// or blade, V runs from the sheltered base to the lit lip or tip.
struct Tissue {
    pigment:vec3f,
    // Height of the relief in units of the vein depth.
    height:f32,
    // Light a vein or a fold keeps from passing through.
    clear:f32,
    rough:f32,
}
// A ridge at each whole phase. It fades out before it is finer than a pixel.
fn vein_line(phase:f32,sharp:f32)->f32 {
    let line=pow(.5+.5*cos(6.2831853*phase),sharp);
    return line*(1.-smoothstep(.09,.28,fwidth(phase)));
}
fn petal_tissue(uv:vec2f,base:vec3f,outer:bool)->Tissue {
    // The whole part of U numbers the petal. No two in a flower match.
    let petal=floor(uv.x);
    let own=vec3f(grain(vec2f(petal,3.)),grain(vec2f(petal,17.)),grain(vec2f(petal,41.)));
    let x=(uv.x-petal-.02)/.96;
    let reach=saturate(uv.y);
    let s=2.*x-1.;
    let at=vec2f(x,uv.y)+own.xy*9.;
    // Veins are only a trace in the silk. Broad pleats run from claw to lip.
    let vein=vein_line(x*41.+1.7*fibres(at*vec2f(7.,3.)),3.)*(.2+.8*fibres(at*vec2f(11.,2.)));
    let pleat=fibres(at*vec2f(5.,1.1))+.45*fibres(at*vec2f(13.,2.3))-.72;
    let cloud=fibres(at*vec2f(5.,3.))-.5;
    // Pigment gathers toward the heart, where light bounces between petals
    // and comes back warmer and more saturated.
    let tone=base*(1.+.18*(own.x-.6))*mix(vec3f(1.),vec3f(1.04,.95,.91),own.y);
    let peak=max(tone.r,max(tone.g,tone.b));
    let hue=tone/max(peak,.001);
    let deep=pow(max(hue,vec3f(0.)),vec3f(2.1))*peak*vec3f(1.02,.80,.70);
    let shelter=smoothstep(0.,.62,reach);
    var body=mix(deep,tone,smoothstep(.12,.86,reach));
    // Pale tissue throws the light on, so its heart stays bright.
    let shade=.13+.87*shelter;
    body*=shade/(1.-min(tone,vec3f(.88))*(1.-shade))*(1.+.20*cloud);
    body=mix(body,body*hue*vec3f(.94,.88,.89),.10*vein);
    // Toward the margin the tissue thins to a cell or two and lets the light
    // through, unevenly. On a few petals it dries first.
    let frayed=.16*(fibres(at*vec2f(17.,2.))-.5);
    let margin=max(smoothstep(.72,1.,reach+frayed),smoothstep(.78,1.,abs(s)+frayed)*reach);
    let dry=smoothstep(.93,1.,margin)*smoothstep(.60,.84,fibres(at*vec2f(19.,3.)))*step(.62,own.z);
    body=mix(body,mix(vec3f(peak),tone,.7),.16*margin);
    body=mix(body,vec3f(.30,.185,.09)*(.3+peak),.45*dry);
    if outer {body=mix(body,vec3f(dot(body,vec3f(.3,.59,.11)))*vec3f(1.02,1.05,.92),.22);}
    return Tissue(body,4.6*pleat-.22*vein,shelter*(1.-.15*vein)*(1.+1.3*margin),.56);
}
fn leaf_tissue(uv:vec2f,base:vec3f,under:bool)->Tissue {
    let s=abs(2.*uv.x-1.);
    let spread=max(fwidth(uv.x)*2.,.0001);
    let rib=1.-smoothstep(.025,.07+spread,s);
    // Paired side veins lean toward the tip and arch before the margin.
    let phase=uv.y*8.5-.95*s+.28*s*s;
    let vein=vein_line(phase,9.)*smoothstep(.02,.1,s)*(1.-.6*s);
    let mesh=vein_line(fibres(uv*vec2f(26.,33.))*2.3,3.);
    let cloud=fibres(uv*vec2f(4.,3.)+base.rg*43.);
    let age=fibres(uv*vec2f(1.7,2.9)+base.gb*91.);
    var body=base*(.74+.42*cloud);
    // Older tissue turns yellow between the veins and dries at the margin.
    body*=mix(vec3f(.90,1.,1.06),vec3f(1.28,1.09,.72),smoothstep(.45,.85,age));
    body=mix(body,body*vec3f(1.42,1.34,1.05)+vec3f(.010,.014,.004),max(.8*rib,.20*vein));
    body*=1.-.12*mesh;
    let margin=smoothstep(.90,1.,s)*smoothstep(.55,.8,fibres(uv.yx*vec2f(21.,3.)));
    body=mix(body,vec3f(.13,.075,.024),.5*margin);
    if under {body=mix(body,vec3f(dot(body,vec3f(.3,.59,.11))),.42)*1.24+vec3f(.007,.010,.006);}
    let puff=.5+.5*cos(6.2831853*phase);
    return Tissue(body,-max(1.3*rib,.8*vein)-.35*puff*(1.-s),
        1.-max(.80*rib,max(.42*vein,.20*mesh)),select(.33+.2*cloud,.66,under));
}
struct Worn { pigment:vec3f, height:f32, rough:f32, metal:f32 }
// Cast stone and terracotta that stood outside for years. p is in metres from
// the foot, so the damp climbs from the paving it stands on.
fn weathered_stone(p:vec3f,base:vec3f)->Worn {
    let broad=fleck(p*7.+3.).w;
    let mottle=fleck(p*31.).w;
    let grit=fleck(p*170.).w;
    // Turn the lattice of the noise away from the axis of the vessel.
    let q=vec3f(.80*p.x+.36*p.y+.48*p.z,.86*p.y-.45*p.x+.24*p.z,.79*p.z-.37*p.y-.49*p.x);
    let pits=smoothstep(.25,.38,fleck(q*71.+9.).w);
    let around=atan2(p.x,p.z);
    var body=base*(.86+.52*broad+.34*mottle+.20*grit)*(1.-.42*pits);
    // Rain washes salts down from the rim and leaves dark tracks beside them.
    let drift=around+.05*fleck(vec3f(p.x*8.,p.y*11.,p.z*8.)).w;
    let run=fibres(vec2f(drift*13.,p.y*1.9))*.55+fibres(vec2f(drift*37.,p.y*4.1))*.45;
    let salt=smoothstep(.52,.95,run)*smoothstep(.04,.34,p.y)*(.55+1.2*(grit+mottle));
    let soot=smoothstep(.55,.95,fibres(vec2f(drift*19.+70.,p.y*1.3)))*smoothstep(.0,.5,p.y);
    body=mix(body,vec3f(.60,.575,.50)*(.72+.6*mottle),saturate(.38*salt));
    body*=1.-.26*soot;
    // Damp rises unevenly, with a pale tidemark and algae along it.
    let tide=.10+.13*fleck(vec3f(p.x*9.,0.,p.z*9.)).w+.05*mottle;
    let damp=1.-smoothstep(tide-.05,tide+.045,p.y);
    let my=(p.y-tide-.05)*46.;
    let mark=exp(-my*my);
    let algae=smoothstep(-.12,.26,fleck(p*19.+31.).w+.32*fleck(p*67.).w)*damp;
    body=mix(body,vec3f(.52,.50,.44),.22*mark);
    body*=1.-.36*damp;
    body=mix(body,vec3f(.075,.098,.031)*(1.+1.4*mottle),.62*algae);
    let height=.0022*mottle+.0011*grit-.0016*pits+.0012*algae;
    return Worn(max(body,vec3f(.002)),height,mix(.88,.56,damp*(1.-algae)),0.);
}
// Potting soil, and moss wherever the pigment is green.
fn planted_earth(p:vec3f,base:vec3f)->Worn {
    let clods=fleck(p*52.).w;
    let crumbs=fleck(p*148.+5.).w;
    let dust=fleck(p*390.).w;
    let moss=step(base.r*1.04,base.g);
    var body=base*(1.+1.1*clods+.9*crumbs+.5*dust);
    // Flecks of perlite and bark in the soil, pale growing tips on moss.
    let fleckle=smoothstep(.25,.31,fleck(p*211.+17.).w);
    body=mix(body,mix(vec3f(.42,.39,.33),base*2.6,moss),fleckle*mix(.55,.4,moss));
    return Worn(max(body,vec3f(.002)),.006*clods+.0028*crumbs+.0008*dust,.95,0.);
}
// Painted iron. Rust starts where the paint is knocked off and at the ground.
fn wrought_iron(p:vec3f,up:f32,base:vec3f)->Worn {
    let hammer=fleck(p*vec3f(61.,47.,61.)).w;
    let coat=fleck(p*230.).w;
    let wear=fleck(p*23.+7.).w+.46*fleck(p*97.).w;
    let low=exp(-max(p.y,0.)*9.);
    let bare=smoothstep(.27,.33,wear+.20*low);
    let edge=smoothstep(.20,.27,wear+.20*low)-bare;
    let rust=mix(vec3f(.155,.058,.020),vec3f(.27,.115,.038),saturate(.5+1.7*coat));
    var body=base*(1.+.45*hammer+.22*coat);
    body=mix(body,rust,bare);
    body=mix(body,rust*.55,.6*edge);
    // Dust rests on whatever faces the sky.
    body=mix(body,vec3f(.21,.19,.165),.24*smoothstep(.55,.95,up)*(.6+coat));
    return Worn(max(body,vec3f(.002)),.0013*hammer+.0004*coat-.0005*bare,
        mix(.44+.24*coat,.90,bare),mix(.32,.04,bare));
}
// Wax scatters light far inside. The bloom of the surface is left out where
// it is liquid.
fn candle_wax(p:vec3f,uv:vec2f,base:vec3f)->Worn {
    let cloud=fleck(p*63.).w;
    let grain=fleck(p*310.).w;
    // Dust and soot settle on the older wax near the foot.
    let old=(1.-smoothstep(.0,.55,uv.y))*smoothstep(.05,.3,cloud+.2);
    let body=base*(1.+.10*cloud+.05*grain)*mix(vec3f(1.),vec3f(.80,.72,.60),.4*old);
    return Worn(body,.00035*cloud+.00007*grain,.46+.2*grain,0.);
}
// How much of a pixel the threads of bridal tulle cover, with a lace hem on
// three sides. uv spans the cloth, V=0 at the comb.
fn tulle_cover(uv:vec2f)->f32 {
    let p=uv*vec2f(.741,1.121);
    let pixel=max(length(fwidth(p)),1.e-6);
    // Hexagonal holes of two millimetres.
    let r=vec2f(1.,1.7320508);
    let q=p/.0021;
    let a=(fract(q/r)-.5)*r;
    let b=(fract((q-.5*r)/r)-.5)*r;
    let g=abs(select(b,a,dot(a,a)<dot(b,b)));
    let edge=.5-max(g.x,dot(g,vec2f(.5,.8660254)));
    let blur=pixel/.0021;
    let thread=1.-smoothstep(.045,.075+blur,edge);
    let net=mix(thread*.86,.20,smoothstep(.22,.7,blur));
    // Distance in from the hem, and the way along it.
    let side=min(p.x,.741-p.x);
    let foot=1.121-p.y;
    let d=min(side,foot);
    let s=select(p.y,p.x,foot<side)/.0262;
    let cell=fract(s)-.5;
    let scallop=.0062*(1.-sqrt(max(0.,1.-3.6*cell*cell)));
    let soft=max(pixel,.0002);
    let outside=1.-smoothstep(-soft,soft,d-scallop);
    let cord=1.-smoothstep(.0008,.0008+soft,abs(d-scallop-.0011));
    // One flower a scallop, joined by a stitched line.
    let f=vec2f(cell*.0262,d-.0165);
    let turn=atan2(f.x,f.y);
    let reach=.0074*(.58+.42*abs(cos(2.5*turn)));
    let flower=(1.-smoothstep(-soft,soft,length(f)-reach))*smoothstep(-soft,soft,length(f)-.0016);
    let leaf=vec2f(abs(cell)-.5,1.)*vec2f(.0262,1.);
    let bud=1.-smoothstep(-soft,soft,length(vec2f(leaf.x,(d-.0135)*.55))-.0036);
    let line=1.-smoothstep(.0007,.0007+soft,abs(d-.0302-.0012*cos(6.2831853*s)));
    let lace=max(max(cord,line),max(flower,bud)*.92);
    return max(net,lace*.95)*(1.-outside);
}
// Rag paper: long fibres, a few flecks, handled corners.
fn letter_paper(p:vec3f,base:vec3f)->Worn {
    let fibre=fleck(vec3f(p.x*260.,p.y*90.,p.z*1900.)).w+fleck(vec3f(p.x*1500.,p.y*90.,p.z*310.)).w;
    let cloud=fleck(p*24.).w;
    let speck=smoothstep(.36,.42,fleck(p*430.).w);
    let handled=smoothstep(.02,.34,fleck(p*13.+4.).w);
    let body=base*(1.+.10*fibre+.10*cloud-.10*speck)*mix(vec3f(1.),vec3f(.90,.82,.68),.3*handled);
    return Worn(body,.00006*fibre+.0004*cloud,.86,0.);
}
// U from 2 up is the skin of a loaf, and V how brown it baked. The rest is
// torn crumb, open where the gas was.
fn baked_dough(p:vec3f,uv:vec2f,base:vec3f)->Worn {
    let broad=fleck(p*110.).w;
    let fine=fleck(p*510.).w;
    if uv.x>=2. {
        let bake=saturate(uv.y+.7*broad);
        let blister=smoothstep(.16,.34,fleck(p*260.+4.).w);
        let body=base*mix(vec3f(1.65,1.95,2.3),vec3f(.66,.48,.36),bake)*(1.+.30*fine-.25*blister);
        return Worn(body,.0005*broad+.00016*fine+.00025*blister,mix(.80,.46,bake),0.);
    }
    let hole=max(smoothstep(.06,.26,fleck(p*300.+3.*broad).w),.6*smoothstep(.10,.28,fleck(p*730.).w));
    let body=base*(1.+.22*broad+.16*fine)*mix(vec3f(1.),vec3f(.74,.60,.43),hole);
    return Worn(body,.0010*broad+.0003*fine-.0010*hole,.95,0.);
}
// Distance to a stroke `half` wide that stands between two heights and ends in
// thin serifs.
fn type_stem(p:vec2f,half:f32,low:f32,high:f32)->f32 {
    let stem=max(abs(p.x)-half,max(low-p.y,p.y-high));
    let serif=max(abs(p.x)-.095,min(abs(p.y-low-.011),abs(p.y-high+.011))-.011);
    return min(stem,serif);
}
// Distance to a straight stroke.
fn type_pen(p:vec2f,a:vec2f,b:vec2f,half:f32)->f32 {
    let q=p-a; let d=b-a;
    return length(q-d*saturate(dot(q,d)/dot(d,d)))-half;
}
// Book type. Letters are put together from a round bowl, stems and a bar the
// way a punch cutter would. U is the character, V crosses the line.
fn print_cover(uv:vec2f,aa:f32)->f32 {
    let i=floor(uv.x);
    let p=vec2f((uv.x-i-.5)*.42,uv.y);
    const base=.26; const mid=.66; const tall=.96;
    // Thick at the sides and thin at the top and bottom, like a broad pen.
    let c=(p-vec2f(0.,.5*(base+mid)))/vec2f(.128,.205);
    let r=length(c);
    let bowl=(abs(r-.86)-mix(.09,.20,abs(c.x)/max(r,.01)))*.150;
    let arch=max(bowl,.55-p.y);
    let left=p+vec2f(.09,0.); let right=p-vec2f(.09,0.);
    // The bowls that lean on a stem at their left or right.
    let from_left=max(bowl,-p.x-.03); let from_right=max(bowl,p.x-.03);
    // Two slanted strokes and the serifs they hang from.
    let slant=min(min(type_pen(p,vec2f(-.115,.64),vec2f(0.,.275),.022),type_pen(p,vec2f(.115,.64),vec2f(0.,.275),.011)),
        max(abs(abs(p.x)-.112)-.043,abs(p.y-mid+.011)-.011));
    var d=1.;
    switch u32(i)-1000u {
        case 44u: {d=min(length(p-vec2f(0.,.30))-.034,type_pen(p,vec2f(.018,.29),vec2f(-.022,.19),.011));}
        case 97u: {d=min(from_right,type_stem(right,.022,base,mid));}
        case 98u: {d=min(from_left,type_stem(left,.022,base,tall));}
        case 99u: {d=max(bowl,-max(abs(p.y-.455)-.085,-p.x));}
        case 100u: {d=min(from_right,type_stem(right,.022,base,tall));}
        case 101u: {
            d=max(bowl,-max(abs(p.y-.40)-.035,-p.x));
            d=min(d,max(abs(p.y-.475)-.011,abs(p.x)-.11));
        }
        case 102u: {
            d=min(type_pen(p,vec2f(-.025,.28),vec2f(-.025,.84),.023),type_pen(p,vec2f(-.022,.85),vec2f(.075,.925),.019));
            d=min(d,max(abs(p.y-.645)-.013,abs(p.x)-.10));
        }
        case 103u: {
            d=min(from_right,type_pen(p,vec2f(.09,.64),vec2f(.09,.11),.022));
            d=min(d,type_pen(p,vec2f(.085,.10),vec2f(-.09,.065),.018));
        }
        case 104u: {d=min(min(type_stem(left,.022,base,tall),type_stem(right,.022,base,.56)),arch);}
        case 105u: {d=min(type_stem(p,.024,base,mid),length(p-vec2f(0.,.82))-.038);}
        case 106u: {
            d=min(type_pen(p,vec2f(.01,.64),vec2f(.01,.12),.022),type_pen(p,vec2f(.008,.11),vec2f(-.075,.065),.018));
            d=min(d,length(p-vec2f(.01,.82))-.038);
        }
        case 107u: {
            d=min(type_stem(left,.022,base,tall),type_pen(p,vec2f(-.07,.43),vec2f(.12,.64),.012));
            d=min(d,type_pen(p,vec2f(-.015,.49),vec2f(.14,.28),.022));
        }
        case 108u: {d=type_stem(p,.024,base,tall);}
        case 109u: {
            d=max(abs(length(vec2f(abs(p.x)-.075,.85*(p.y-.55)))-.078)-.015,.55-p.y);
            d=min(d,max(min(abs(p.x),abs(abs(p.x)-.15))-.021,abs(p.y-.42)-.16));
            d=min(d,max(min(abs(p.x),abs(abs(p.x)-.15))-.05,abs(p.y-base-.011)-.011));
        }
        case 110u: {d=min(min(type_stem(left,.022,base,mid),type_stem(right,.022,base,.56)),arch);}
        case 111u: {d=bowl;}
        case 112u: {d=min(from_left,type_stem(left,.022,.03,mid));}
        case 114u: {
            d=type_stem(p+vec2f(.03,0.),.022,base,mid);
            d=min(d,max(max(abs(length(p-vec2f(.055,.55))-.083)-.015,.55-p.y),p.x-.09));
            d=min(d,length(p-vec2f(.088,.60))-.030);
        }
        case 115u: {
            d=max(abs(length(p-vec2f(0.,.555))-.086)-.018,-max(-p.x,p.y-.555));
            d=min(d,max(abs(length(p-vec2f(0.,.37))-.092)-.020,-max(p.x,.37-p.y)));
        }
        case 116u: {d=min(type_stem(p,.023,base,.80),max(abs(p.y-.645)-.013,abs(p.x)-.10));}
        case 117u: {
            d=min(type_pen(left,vec2f(0.,.38),vec2f(0.,.64),.022),type_stem(right,.022,base,mid));
            d=min(d,max(bowl,p.y-.37));
        }
        case 118u: {d=slant;}
        case 119u: {
            let q=vec2f(abs(p.x)-.095,p.y);
            d=min(type_pen(q,vec2f(.08,.64),vec2f(0.,.275),.018),type_pen(q,vec2f(-.09,.64),vec2f(0.,.275),.013));
            d=min(d,max(abs(abs(p.x)-.16)-.04,abs(p.y-mid+.011)-.011));
        }
        case 121u: {d=min(slant,type_pen(p,vec2f(0.,.275),vec2f(-.07,.08),.013));}
        default: {}
    }
    let ink=1.-smoothstep(-.5*aa,.5*aa,d);
    return mix(ink,.34*(1.-smoothstep(.20,.32,abs(uv.y-.47))),smoothstep(.10,.34,aa));
}
// Joined-up writing. Each letter is one stroke up and down that ends at the
// height of an m, an l or a g. U counts letters, V crosses the line.
fn script_cover(uv:vec2f)->f32 {
    let aa=max(length(vec2f(fwidth(uv.x)*.42,fwidth(uv.y))),.004);
    if uv.x>=1000. {return print_cover(uv,aa);}
    // No hand spaces its letters evenly.
    let x=uv.x-.55*(uv.y-.4)+.21*sin(uv.x*2.3)+.12*sin(uv.x*5.1);
    let i=floor(x);
    let pick=grain(vec2f(i,3.7));
    let high=select(select(.56,.95,pick>.74),.50,pick<.2);
    let low=select(.31,.05,grain(vec2f(i,8.1))>.84);
    let a=6.2831853*(x-i);
    let mid=.5*(high+low); let half=.5*(high-low);
    // Doubling the wave closes some letters into loops.
    let bow=.16*sin(2.*a+6.*pick);
    let y=mid-half*cos(a+bow);
    let steep=half*sin(a+bow)*6.2831853/.42;
    let away=abs(uv.y-y)/sqrt(1.+steep*steep);
    let pen=.030+.022*(.5+.5*sin(a));
    let line=(1.-smoothstep(pen-.5*aa,pen+aa,away))*smoothstep(0.,.03,uv.y)*(1.-smoothstep(.97,1.,uv.y));
    return mix(line,.20*(1.-smoothstep(.28,.5,abs(uv.y-.44))),smoothstep(.10,.40,aa));
}
// Heavy pressed hotel damask tablecloth: fine woven linen threads aligned to
// the tabletop in XZ and hanging vertically down the draped skirt (seam-free
// cylindrical-safe triplanar blend so the skirt never smears diagonally), plus
// one subtle centre cross-fold on the tabletop only (no repeating 42 cm grid).
fn table_linen(p:vec3f,base:vec3f)->Worn {
    let top=smoothstep(.70,.77,p.y);
    let r2=max(dot(p.xz,p.xz),1e-6);
    let rad=sqrt(r2);
    let w=p.xz*p.xz/r2;
    let fw=max(length(dpdx(p)),length(dpdy(p)));
    let fine=1.-smoothstep(.0009,.0034,fw);
    let mid=1.-smoothstep(.0028,.0115,fw);
    // Crisp woven linen warp/weft (~3.6 mm damask twill + 1.8 mm thread) and flax slubs.
    let top_w=(sin(p.x*1750.)*sin(p.z*1750.)+.55*sin(p.x*3400.)*sin(p.z*3400.))*fine;
    let sk_x=(sin(p.z*1750.)*sin(p.y*1750.)+.55*sin(p.z*3400.)*sin(p.y*3400.))*fine;
    let sk_z=(sin(p.x*1750.)*sin(p.y*1750.)+.55*sin(p.x*3400.)*sin(p.y*3400.))*fine;
    let weave_t=mix(sk_x*w.x+sk_z*w.y,top_w,top);
    let top_slub=(fibres(p.xz*vec2f(175.,36.)+vec2f(1.3,4.7))+fibres(p.xz*vec2f(36.,175.)+vec2f(7.1,2.9))-1.)*mid;
    let sk_slub_x=(fibres(vec2f(p.z,p.y)*vec2f(175.,36.)+vec2f(2.1,5.3))+fibres(vec2f(p.z,p.y)*vec2f(36.,175.)+vec2f(6.4,1.9))-1.)*mid;
    let sk_slub_z=(fibres(vec2f(p.x,p.y)*vec2f(175.,36.)+vec2f(4.2,3.1))+fibres(vec2f(p.x,p.y)*vec2f(36.,175.)+vec2f(8.3,2.7))-1.)*mid;
    let slub=mix(sk_slub_x*w.x+sk_slub_z*w.y,top_slub,top);
    let drape_var=fleck(p*4.8+vec3f(2.1,0.,5.3)).w;
    // One faint pressed quarter-fold across the centre of the tabletop only.
    let stray=.007*fleck(p*6.5).w;
    let cx=abs(p.x+stray);
    let cz=abs(p.z+stray);
    let mask=top*(1.-smoothstep(.48,.82,rad));
    let fold_x=exp(-cx*cx/.00024)*mask;
    let fold_z=exp(-cz*cz/.00024)*mask;
    let ripple=fleck(vec3f(p.x*5.2+p.z*2.7,p.y*2.4,p.z*9.4-p.x*3.6)).w;
    let height=.00034*(fold_x-fold_z)+.0014*ripple+.000095*weave_t+.00014*slub+.00005*fleck(p*480.).w*fine;
    let tone=(1.+.032*weave_t+.054*slub+.032*drape_var)*(1.-.016*max(fold_x,fold_z));
    return Worn(base*tone,height,.84,0.);
}
fn grass_tissue(uv:vec2f,base:vec3f)->Tissue {
    let s=abs(2.*uv.x-1.);
    let ribs=vein_line(uv.x*7.,3.);
    let tip=smoothstep(.72,1.,uv.y+.16*fibres(uv*vec2f(2.,5.)+base.rg*51.));
    var body=base*mix(.34,1.22,smoothstep(0.,.7,uv.y))*(1.-.16*ribs);
    body=mix(body,vec3f(.33,.235,.095),.72*tip);
    return Tissue(body,-ribs-1.4*(1.-smoothstep(.0,.25,s)),smoothstep(.0,.45,uv.y)*(1.-.35*ribs),.52);
}
fn surface_tint(id:u32,p:vec3f,uv:vec2f,base:vec3f)->vec3f{
    let xz=p.xz+vec2f(p.y*.34,p.y*.79);
    let n=grain(floor(xz*811.));
    switch id {
        case 1u: {
            let q=vec2f(p.x+p.z*0.43,p.y);
            let bends=fibres(q*vec2f(10,2.2))*0.4+fibres(q*vec2f(31,4))*0.07;
            let growth=sin(q.x*292.+19.*bends);
            let lines=fibres(q*vec2f(330.,5.)+bends);
            return base*(0.78+0.23*lines+0.081*growth+0.29*bends+0.083*n);
        }
        case 2u,3u:{
            let weave=sin((xz.x+xz.y)*999.)*sin((xz.x-xz.y)*1040.);
            return base*(.9+.14*n+.034*weave+.07*fibres(xz*44.));
        }
        case 4u: {return candle_wax(p,uv,base).pigment;}
        case 6u: {return base*(0.875+.11*n+.18*fibres(xz*23.));}
        case 7u,8u:{return weave(uv,base,id==8u);}
        case 10u:{return base*(.85+.19*n);}
        case 11u:{
            let s=fibres(xz*3.)+.36*fibres(xz*13.);
            return base*(0.65+.4*s+.19*n) + 0.035*pow(abs(sin(12.*s)),22.);
        }
        case 12u: {
            let x=atan2(p.x,p.z);
            let growth=sin(x*17.+fibres(p.xz*32.+p.y*2.)*6.);
            return base*(.83+.18*growth+.24*n);
        }
        case 13u:{return leaf_tissue(uv,base,false).pigment;}
        case 14u:{return petal_tissue(uv,base,false).pigment;}
        case 46u:{return weathered_stone(p,base).pigment;}
        case 47u:{return planted_earth(p,base).pigment;}
        case 48u:{return grass_tissue(uv,base).pigment;}
        case 52u:{return letter_paper(p,base).pigment;}
        case 49u:{return wrought_iron(p,0.,base).pigment;}
        case 60u:{return baked_dough(p,uv,base).pigment;}
        case 21u:{
            let pelt=fibres(xz*217.+fibres(xz*52.)*1.4);
            return base*(.69+.21*n+.35*pelt+.12*fibres(xz*12.));
        }
        case 24u,25u:{
            // The unexposed plates contain a landscape contact proof.
            // Hosts may project a real portrait onto these UVs instead.
            let ridge=uv.y-.36-fibres(vec2f(uv.x*3.+1.,1.2))*.28;
            let treeline=smoothstep(.031,.043,ridge-.05*fibres(uv*54.));
            let moon=1.-smoothstep(.057,.062,length((uv-vec2f(.68,.73))*vec2f(1.37,1.)));
            let light=.34*treeline+.085+.21*uv.y+.68*moon+.15*fibres(uv*7.)+.082*n;
            let density=select(light,1.05-light,id==24u);
            return base*density*density;
        }
        default: {return base;}
    }
}
// Long rectangular emitters reflected in the panel clearcoat or glass.
// r is a unit reflection vector and rough is perceptual surface roughness.
fn gallery_light(r:vec3f,rough:f32)->vec3f{
    let env=mix(vec3f(.051,.027,.039),vec3f(.15,.21,.37),smoothstep(-.3,.6,r.y));
    let bars=exp(-abs(r.y-.51+.16*r.x)*23./(.26+3.*rough))+
        .62*exp(-abs(r.y-.61+.16*r.x)*51./(.31+4.*rough));
    let strip=exp(-abs(r.y-.12-.18*r.z)*26./(.32+3.*rough));
    let windows=smoothstep(.1,.55,r.y)*(1.-smoothstep(.66,.9,r.y))*smoothstep(.32,.6,-r.z);
    return env+vec3f(1.,.84,.69)*bars*2.6+vec3f(.95,.52,.37)*strip*1.35+vec3f(.28,.58,1.)*windows;
}

// design::Material shares some IDs with the permanent furniture. Compare
// the integer percentages in the recipe, never the author's choice of RGB.
fn crafted_finish(id:u32,rm:vec2f)->bool {
    let pair=vec2u(round(rm*100.));
    switch id {
        case 0u: {return all(pair==vec2u(22,0)) || all(pair==vec2u(74,1));} // porcelain, ink
        case 1u: {return all(pair==vec2u(39,4));}  // walnut
        case 3u: {return pair.y==0u && (pair.x==73u || pair.x==72u);}  // canvas, denim
        case 2u: {return all(pair==vec2u(68,0));}  // velvet
        case 6u: {return all(pair==vec2u(25,81)) || all(pair==vec2u(23,79));}
        case 11u: {return all(pair==vec2u(48,11));} // stone
        case 13u: {return all(pair==vec2u(61,0));} // leaf
        case 21u: {return all(pair==vec2u(48,3));} // leather
        case 26u: {return all(pair==vec2u(9,6));}  // blown glass
        case 31u: {return all(pair==vec2u(82,0));}  // sand
        default: {return false;}
    }
}

// The gap between nearby pores produces both the narrow seams in a hide
// and a faint network of hairlines under the glaze of fired porcelain.
fn pore_gap(q:vec2f)->f32 {
    let cell=floor(q);
    let f=fract(q);
    var d=vec2f(9.);
    for(var y=-1;y<=1;y++) {
        for(var x=-1;x<=1;x++) {
            let b=vec2f(f32(x),f32(y));
            let j=vec2f(grain(cell+b),grain(cell+b+vec2f(42.,13.)));
            let p=b+.12+.76*j-f;
            let r=dot(p,p);
            d=vec2f(min(d.x,r),min(d.y,max(d.x,r)));
        }
    }
    return sqrt(d.y)-sqrt(d.x);
}

// Sample a continuous field in object metres. The analytic slope in xyz
// keeps the polish smooth under magnification, including on the back of a
// spindle where planar projections stretch. Value in w is centred at zero.
fn fleck_corners(seed:vec4u)->vec4f {
    let v=(seed^(seed>>vec4u(16)))*0x7feb352du;
    let w=(v^(v>>vec4u(15)))*0x846ca68bu;
    return vec4f(w>>vec4u(8))*(1./16777216.)-.5;
}
fn fleck(p:vec3f)->vec4f {
    let i=bitcast<vec3u>(vec3i(floor(p)));
    let pitch=vec3u(1,1777,79231);
    let cell=dot(i,pitch)+vec4u(0,pitch.x,pitch.y,pitch.x+pitch.y);
    let a=fleck_corners(cell);
    let b=fleck_corners(cell+pitch.z);
    let f=fract(p);
    let s=f*f*(3.-2.*f);
    let z=mix(a,b,s.z);
    let x=mix(z.xz,z.yw,s.x);
    let dz=mix((b-a).xz,(b-a).yw,s.x);
    let grad=vec3f(mix(z.y-z.x,z.w-z.z,s.y),x.y-x.x,mix(dz.x,dz.y,s.y));
    return vec4f(grad*(6.*f*(1.-f)),mix(x.x,x.y,s.y));
}

// Reconstruct the cotangent frame from actual positions. The determinant
// accounts for mirrored instances, arbitrary rotation and nonuniform scale.
fn relief_normal(n:vec3f,dx:vec3f,dy:vec3f,slope:vec2f)->vec3f {
    let a=cross(dy,n);
    let b=cross(n,dx);
    let det=dot(dx,a);
    let grad=(a*slope.x+b*slope.y)*sign(det)/max(abs(det),1.e-10);
    return normalize(n-grad*min(1.,.13/max(length(grad),.0001)));
}

// Vertical panes complement the high bands of gallery_light. The reflected
// direction is in world space. Filter each bar over the geometric pixel cone
// before the smaller surface relief perturbs the reflection.
fn pane_light(r:vec3f,rough:f32,cone:f32)->vec3f {
    let blur=min(.54,cone+rough*rough*.37);
    let q=vec2f(.87*r.x+.49*r.z,.87*r.z-.49*r.x);
    let d=abs(q+vec2f(.076,.034)*r.y);
    let high=1.-smoothstep(.32,.87,abs(r.y-.12));
    let broad=exp2(-d*d*vec2f(12.,21.));
    let width=vec2f(.042,.022)+blur;
    let strip=exp2(-d*d/(width*width))*vec2f(.042,.022)/width;
    let edge=abs(d.x-.114);
    let tie=.011+blur;
    let line=.011/tie*exp2(-edge*edge/(tie*tie));
    let top=.29+.14*q.y;
    let beam=.045+blur;
    let lamp=.045/beam*exp2(-(r.y-top)*(r.y-top)/(beam*beam));
    let sky=vec3f(.53,.71,1.)*(.67*broad.x+3.69*strip.x+2.63*line);
    let gold=vec3f(1.,.65,.37)*(.58*broad.y+4.97*strip.y);
    let windows=sky*(.51+.49*smoothstep(-.54,-.08,r.y))+gold;
    let trim=.75+.25*smoothstep(.019,.048+blur,abs(r.y-.12));
    let edge_light=vec3f(.89,.74,.59)*lamp*(.17+.51*broad.y);
    let horizon=abs(r.y+.234-.14*q.x);
    let rail=.022+blur;
    let brass=exp2(-horizon*horizon/(rail*rail))*.022/rail;
    return windows*(high*trim+2.04*lamp)+edge_light+
        vec3f(1.,.58,.26)*(.56*brass+.098*saturate(-r.y));
}

// One grain per cell, with a random facet in xyz and its shade in w.
fn grain_cell(p:vec3f)->vec4f {
    let i=bitcast<vec3u>(vec3i(floor(p)));
    let cell=dot(i,vec3u(1,1777,79231));
    let v=fleck_corners(cell+vec4u(0,40503,9176,61211));
    return vec4f(2.*v.xyz,v.w+.5);
}

struct Coating {
    pigment:vec3f,
    normal:vec3f,
    finish:vec2f,
    reflection:vec3f,
    // Share of the room's local lamplight a matte body scatters back.
    soft:f32,
}
// Tinted glass as a solid casting. Blending has one opacity for all three
// channels, so hide what the most absorbed channel loses and return the
// colour of the others as body light. Opacity stays 0 for any other finish.
struct Casting { body:vec3f, opacity:f32, shine:vec3f }
var<private> casting:Casting;

// A soft-cornered lamp in a given direction. Once it is smaller than a pixel
// it widens and dims, so a far bead keeps a steady glint.
fn casement(ray:vec3f,toward:vec3f,size:f32,cone:f32)->f32 {
    let across=normalize(vec3f(toward.z,0.,-toward.x));
    let q=vec2f(dot(ray,across),1.4*dot(ray,cross(toward,across)));
    let q2=q*q;
    let blur=.35*size+cone;
    let lamp=1.-smoothstep(size-.5*blur,size+blur,sqrt(sqrt(dot(q2,q2))));
    return step(0.,dot(ray,toward))*lamp*size/(size+.5*cone);
}
fn cast_glass(base:vec3f,n:vec3f,view:vec3f,cone:f32,bend:f32,front:bool)->Casting {
    let facing=saturate(dot(n,view));
    // Follow the ray through a ball of this curvature and out the far side.
    let inside=refract(-view,n,.667);
    let chord=-dot(n,inside);
    let leave=refract(inside,-(n+2.*chord*inside),1.5);
    // Flat sheets and wide domes are thin. Small round pieces are solid.
    let solid=smoothstep(1.,11.,bend);
    let hue=max(base/max(.004,max(base.r,max(base.g,base.b))),vec3f(.02));
    let through=pow(hue,vec3f(mix(.19,1.15,solid)*chord));
    let least=min(through.r,min(through.g,through.b));
    let fresnel=.04+.96*pow(1.-facing,5.);
    // Rays near the rim bend too far to reach the scene behind. The dark band
    // they leave gives even colourless crystal an outline and some weight.
    let band=solid*(1.-smoothstep(.42,.74,facing))*smoothstep(.02,.30,facing);
    let opacity=max(clamp(1.-least,mix(.30,.16,solid),.89),.52*band);
    // The far side shows the lit table where the ray leaves downwards and
    // the dark room elsewhere. This turns the picture upside down.
    let scene=mix(.45,.46+.56*smoothstep(-.35,.80,-leave.y),solid)*(1.-.50*band);
    let key=normalize(vec3f(-.46,.78,.42));
    let warm=normalize(vec3f(.74,.47,-.48));
    let low=normalize(vec3f(.36,.30,.88));
    let ray=reflect(-view,n);
    let mirror=vec3f(.86,.94,1.)*casement(ray,key,.17,cone)
        +vec3f(1.,.74,.46)*.8*casement(ray,warm,.13,cone)
        +vec3f(.92,.93,1.)*.5*casement(ray,low,.10,cone);
    // The same lamps gathered by the body, in its own colour.
    let focus=casement(leave,key,.27,cone)+.8*casement(leave,warm,.24,cone);
    let glow=through*focus*solid;
    let shine=(mirror*(2.4+9.*fresnel)+glow)/opacity;
    if !front {return Casting(through*scene*.8,.34*opacity,shine*.12);}
    return Casting((through-least*.8)/opacity*scene,opacity,shine);
}
// Balanced 1x1 plain-weave canvas on one metric plane (local metres), filtered
// per axis against its screen-space footprint across close thread and mid slub
// scales. Returns (weave_tone, slub_tone, slope_u, slope_v), all zero-mean.
fn canvas_weave(q:vec2f,fw:vec2f)->vec4f {
    // Skip frequency bands once both axes have dropped below a pixel.
    let narrow=min(fw.x,fw.y);
    if narrow>=.014 {return vec4f(0.);}
    var weave_tone=0.;
    var slope=vec2f(0.);
    if narrow<.0013 {
        let a=fract(q*380.)*6.2831853;
        let fade=vec2f(1.)-smoothstep(vec2f(.18),vec2f(.46),fw*380.);
        let c=cos(a)*fade;
        weave_tone=.11*(.5*(c.x+c.y)-.25*c.x*c.y);
        slope=-.09*sin(a)*(.5-.25*c.yx)*fade;
    }
    var slub=0.;
    if narrow<.005 {
        let fine_f=vec2f(220.,62.);
        let fine_u=(fibres(q*fine_f+vec2f(1.7,3.1))-.5)*(1.-smoothstep(.30,1.,length(fw*fine_f)));
        let fine_v=(fibres(q.yx*fine_f+vec2f(5.3,2.9))-.5)*(1.-smoothstep(.30,1.,length(fw.yx*fine_f)));
        slub=.09*(fine_u+fine_v);
    }
    let mid_f=vec2f(74.,22.);
    let mid_u=(fibres(q*mid_f+vec2f(8.1,4.3))-.5)*(1.-smoothstep(.30,1.,length(fw*mid_f)));
    let mid_v=(fibres(q.yx*mid_f+vec2f(2.7,9.5))-.5)*(1.-smoothstep(.30,1.,length(fw.yx*mid_f)));
    return vec4f(weave_tone,slub+.085*(mid_u+mid_v),slope);
}
fn worked_surface(id:u32,local:vec3f,chart:vec2f,p:vec3f,normal:vec3f,view:vec3f,base:vec3f,rm:vec2f,beam:f32,time:f32,dx:vec3f,dy:vec3f,du:vec3f,dv:vec3f)->Coating {
    // Fade each octave over its footprint before it can alias at distance.
    let pixel=max(length(du),length(dv));
    let fine=1.-smoothstep(.00055,.00245,pixel);
    let thread=1.-smoothstep(.0011,.0042,pixel);
    let near=1.-smoothstep(.002,.011,pixel);
    let side=select(-1.,1.,dot(normal,view)>=0.);
    let n=normal*side;
    // Signed change of the normal per metre marks convex, worn edges.
    let k=max(dot(dpdx(n),dx)/max(1.e-9,dot(dx,dx)),
        dot(dpdy(n),dy)/max(1.e-9,dot(dy,dy)));
    let edge=smoothstep(6.,39.,k);
    let facing=saturate(dot(n,view));
    let rim=pow(1.-facing,3.);
    let uv=local.xy+vec2f(.7,-.63)*local.z;
    let wash=.5+fleck(local*11.).w;
    if id==26u {
        // Filter the glass with the projected beam diameter. Evaluate this
        // analytically so the result is independent of neighbouring layers.
        let cone=clamp(beam*(5.2+3.8*rim)/max(.29,facing),.001,.14);
        // The longer optical path saturates the rim. Concentrate a thin
        // dispersed caustic around the secondary, internal reflection.
        let ray=reflect(-view,n);
        let back=reflect(refract(-view,n,.667),n);
        let caustic=pane_light(back,.11,cone);
        let bend=.61*back.x-.72*back.y+.11*back.z+.047*(wash-.5);
        let width=.013+.38*cone;
        // A dense tint swallows the dispersed line inside it.
        let pale=min(base.r,min(base.g,base.b))/max(.001,max(base.r,max(base.g,base.b)));
        let fire=.013/width*exp2(-bend*bend/(width*width))*smoothstep(.06,.42,pale);
        let band=spectral_order(.5+5.1*bend);
        let ripple=.5+.5*sin(73.*local.y+11.*wash+3.*back.x);
        let tint=base*(1.59-1.17*facing);
        let inner=tint*(.112+.09*ripple+1.07*caustic+fire*(1.8+1.53*band));
        let curve=max(length(dpdx(normal))/max(1.e-7,length(dx)),length(dpdy(normal))/max(1.e-7,length(dy)));
        casting=cast_glass(base,n,view,cone,curve,side>0.);
        let reflection=pane_light(ray,.098,cone)+.64*gallery_light(ray,.133);
        let iridescence=spectral_order(.5+.87*ray.y+.32*wash);
        let flash=(.136+.54*rim)*reflection*(1.+.52*iridescence);
        return Coating(tint,normal,rm,inner+flash+fire*.37*band,0.);
    }
    let cone=.46*length(fwidth(reflect(-view,n)));
    let patina=fleck(local*131.+wash);
    let mark=fleck(local*419.);
    let dust=near*patina.w;
    let tooth=fine*mark.w;
    var slope=vec3f(0.);
    var relief=vec2f(0.);
    var rough=rm.x;
    var metal=rm.y;
    var body=base;
    var specular=vec3f(.055);
    var scatter=0.;
    var polish=vec3f(0.);
    var soft=0.;
    if id==1u {
        // Slightly skewed log axis. Growth layers continue through the
        // board, its end grain and every rounded edge without UV seams.
        let along=local.x-.24*local.z;
        let plane=vec2f(local.y+.043*along,local.z+.137*local.x);
        let wave=fibres(vec2f(along*2.4,plane.x*12.+plane.y*5.));
        let r=length(plane+vec2f(-.18,.209)+.032*wave+.004*wash);
        let curl=fibres(vec2f(along*7.,r*66.));
        let radial=r+.0043*curl+.0012*fibres(vec2f(along*14.,r*188.));
        let phase=radial*1096.+5.1*wave+1.4*curl;
        let growth=.5+.5*cos(phase);
        let ring=(1.-smoothstep(.76,3.14,fwidth(phase)))*(.26-pow(growth,4.));
        let ribbon=sin(r*116.+wave*3.4+curl*1.6);
        let strand=fibres(vec2f(along*9.,radial*523.))-.5;
        // Thin open vessels interrupt the smoother bands of figure.
        let pore=fibres(vec2f(along*83.,radial*861.+.37*curl));
        let vessel=fine*smoothstep(.71,.90,pore);
        let ray=fibres(vec2f(along*4.5,r*384.+wave*2.1))-.5;
        let fibre=.41*strand+.29*ray;
        let figure=.079*ribbon+.27*(curl-.5)+.19*ring+thread*fibre+
            .373*fine*(pore-.5)-.227*vessel;
        body=base*max(vec3f(.18),1.+figure*vec3f(.9,1.23,1.46));
        // Figured timber flashes across the fibres as the eye moves.
        // Follow a line of constant growth radius in the tangent plane.
        let axis=dx*dpdy(r)-dy*dpdx(r);
        let tangent=axis*inverseSqrt(max(1.e-19,dot(axis,axis)));
        let h=normalize(view+vec3f(.29,.69,.65));
        let along_light=dot(tangent,h);
        let silk=exp2(-22.*along_light*along_light);
        polish=sqrt(base)*vec3f(.134,.076,.033)*silk*(.44+.32*ribbon+thread*fibre-.27*vessel);
        let vein=.000082*fibre-.000032*pore;
        relief=vec2f(dpdx(vein),dpdy(vein))*thread;
        slope=.008*fine*mark.xyz;
        rough=.235-.077*figure+.043*vessel;
        specular=vec3f(.054,.043,.034);
        scatter=.109+.046*ribbon;
    } else if id==21u {
        let fold=abs(fibres(uv*vec2f(28.,48.)+wash*1.9)-.48);
        let cells=pore_gap(uv*307.+vec2f(1.39*wash,1.08*patina.w));
        let grain_depth=.31+.65*smoothstep(.17,.88,wash+.54*patina.w);
        let seam=(1.-smoothstep(.014,.235,cells))*thread*grain_depth;
        let crease=near*(1.-smoothstep(.0,.068,fold));
        let hide=1.01+.36*(wash-.5)+.27*dust+.295*tooth-.22*seam-.15*crease+.34*edge;
        body=base*hide;
        let pebble=.00039*fold+.000093*smoothstep(.0,.38,cells)*grain_depth;
        relief=vec2f(dpdx(pebble),dpdy(pebble))*thread;
        slope=.037*near*patina.xyz+.041*fine*mark.xyz;
        let burnish=pow(saturate(dot(n,normalize(view+vec3f(.23,.63,.75)))),7.);
        polish=vec3f(.045,.033,.025)*burnish*saturate(.54+.6*dust-.5*seam-.33*crease);
        rough=.49+.15*seam-.19*edge-.108*wash;
        specular=vec3f(.059,.047,.042)*(.86+.7*edge-.57*seam);
        scatter=.101+.17*rim;
    } else if id==6u {
        // A saturated steel tint suggests paint. Neutral steel and gilt
        // retain coloured conducting highlights.
        let peak=max(base.r,max(base.g,base.b));
        let chroma=(peak-min(base.r,min(base.g,base.b)))/max(.005,peak);
        let paint=select(0.,smoothstep(.27,.74,chroma),rm.x>.24);
        let rake=fibres(vec2f(local.x+.58*local.z,local.y-.12*local.x)*vec2f(29.,438.));
        let cut=fine*smoothstep(.68,.91,rake);
        let wear=.383*wash+.344*dust+.32*tooth+.15*edge+.163*cut;
        let chips=smoothstep(.48,.565,wear);
        let oxide=smoothstep(.365,.49,wear)*(1.-chips);
        let exposed=mix(base,vec3f(.46,.309,.209),paint*chips);
        metal=mix(.92,.104,paint*(1.-chips));
        body=exposed*(1.-.40*metal+.12*(wash-.5)+.143*dust-.26*oxide-.124*cut);
        slope=(.010*near*patina.xyz+.014*fine*mark.xyz)*(.67+.45*paint+1.4*oxide);
        rough=.127+.121*wash+.22*oxide+.11*cut;
        specular=mix(vec3f(.069),.81*exposed+.043,metal)*(1.-.66*oxide);
        scatter=.021+.112*paint;
    } else if id==2u {
        // Cut pile. Handling leaves broad patches leaning different ways,
        // so the same cloth is dark face on and bright along its edges.
        let lean=fleck(local*vec3f(7.3,3.4,7.3)+.7*wash);
        let nap=fibres(uv*vec2f(1090.,173.))-.5;
        // Soft vertical creases, wider than the pile, survive at a distance.
        let fall=fibres(vec2f(uv.x*17.+.9*lean.w,uv.y*1.7));
        let pile=saturate(.5+.46*lean.w+.62*(fall-.5)+.34*dust+fine*(.42*nap+.3*mark.w));
        body=base*(.43+.82*pile);
        slope=.085*lean.xyz+.026*near*patina.xyz+.052*fine*mark.xyz;
        let graze=1.-facing;
        polish=sqrt(base)*(.008+.27*graze*graze)*(.3+1.1*pile);
        rough=.71;
        specular=vec3f(.031);
        scatter=.016+.11*pile*graze;
        soft=.64;
    } else if id==13u {
        // A waxy skin over wet tissue. The pigment drifts from blue-green
        // to yellow-green and thin edges pass light.
        let field=fleck(local*vec3f(5.1,2.3,5.1)+.31);
        let age=saturate(.5+.72*field.w+.55*(wash-.5)+.25*dust);
        let q=uv*vec2f(39.,13.)+.8*wash;
        let ridge=abs(fibres(q)+.31*fibres(q*vec2f(2.7,3.1))-.655);
        let vein=near*(1.-smoothstep(.012,.075,ridge));
        body=base*mix(vec3f(.60,.76,1.10),vec3f(1.39,1.03,.58),age)*(1.+.24*dust+.21*tooth);
        body=mix(body,sqrt(base)*.61,.17*vein);
        slope=.10*field.xyz+.052*near*patina.xyz+.034*fine*mark.xyz;
        rough=.37+.13*(1.-age)+.12*dust-.06*vein;
        specular=vec3f(.047,.052,.044);
        scatter=.006;
        polish=base*vec3f(1.52,1.16,.42)*(.29*rim+.012);
        soft=.62;
    } else if id==11u {
        body=surface_tint(id,local,vec2f(0.),base)*(1.+.27*dust+.24*tooth);
        slope=.05*near*patina.xyz+.062*fine*mark.xyz;
        rough=.45-.13*wash+.16*dust;
        specular=vec3f(.047);
        scatter=.027;
        soft=.52;
    } else if id==31u {
        // Loose grains. Sizes run from one to several pixels so the surface
        // stays granular at any distance without crawling. Contrast falls as
        // more real grains share each cell.
        let size=max(.00042,1.15*pixel);
        let octave=log2(size/.00042);
        let whole=floor(octave);
        // A thread in flight carries its grains along with it.
        let flying=chart.x>=60.;
        // A cut surface brings its own shelter, darker down in a pit.
        let open=select(1.,saturate(chart.y),abs(chart.x-32.)<1.);
        let q=select(local,vec3f(chart.x*.004,chart.y-1.1*time,.0),flying);
        let pitch=1./(.00042*exp2(whole));
        let one=grain_cell(q*pitch);
        let two=grain_cell(q*pitch*.5+7.3);
        let cell=mix(one,two,octave-whole);
        let strength=inverseSqrt(1.+.55*octave);
        // Pale quartz, honey and a scatter of dark mineral.
        let pale=smoothstep(.55,.95,cell.w);
        let dark=1.-smoothstep(.03,.13,cell.w);
        let clump=.5+.42*patina.w+.34*fleck(local*47.).w;
        body=base*(.93+.20*(clump-.5)+strength*(.34*(cell.w-.5)-.30*dark));
        body=mix(body,sqrt(base)*.92,.30*strength*pale);
        // Each grain is a small tilted facet, which breaks up the light.
        slope=strength*.55*cell.xyz+.05*near*patina.xyz;
        rough=.82;
        specular=vec3f(.03);
        // Light entering between grains comes back out warmer at an edge.
        let level=saturate(n.y);
        body*=open;
        scatter=.21-.05*level;
        polish=base*vec3f(1.1,.86,.56)*(.11-.05*level+.17*rim)*open;
        let h=normalize(view+vec3f(-.41,1.,.28)*.93);
        let facet=cell.xyz+n*.35;
        let mirror=saturate(dot(facet*inverseSqrt(max(dot(facet,facet),1e-6)),h));
        polish+=vec3f(1.,.93,.80)*strength*strength*pow(mirror,42.)*step(.62,cell.w)*1.3;
        soft=.95-.25*level;
    } else if id==0u && rm.x>.5 {
        // Rubber retains its finish for every colour, even a bright tyre.
        body=base*(1.+.3*tooth)+vec3f(.0021);
        slope=.021*near*patina.xyz+.071*fine*mark.xyz;
        rough=.53+.11*(wash-.5)+.12*tooth-.1*edge;
        specular=vec3f(.049);
        soft=.5;
    } else if id==3u && rm.x<.725 {
        // Denim: diagonal twill, warp streaks, worn rolled hem and ochre
        // topstitching. Filter the twill from local derivatives as worn edges.
        let bolt=fleck(local*vec3f(3.1,1.4,3.1)+2.7);
        let phase=(uv.x+.57*uv.y)*2417.;
        let axis=vec3f(1.,.57,.7-.63*.57)*2417.;
        let footprint=abs(dot(du,axis))+abs(dot(dv,axis));
        let wale=cos(phase)*(1.-smoothstep(.9,2.8,footprint));
        let slub=fibres(uv*vec2f(811.,31.))+fibres(uv.yx*vec2f(727.,37.))-1.;
        let thread_tone=.16*wale+.38*thread*slub;
        // Uneven yarn leaves long warp streaks that remain visible across
        // the room after the individual wales have been filtered away.
        let lane=vec2f(uv.x*61.,uv.y*1.9);
        let warp=(fibres(lane)+.6*fibres(lane*vec2f(3.7,1.6)+9.)-.8)*(1.-smoothstep(.004,.02,pixel));
        let wear=saturate(.41*edge+.42*max(0.,bolt.w)+.3*max(0.,warp)+.33*max(0.,dust));
        let cloth=base*(.86+.24*bolt.w+.33*warp+.2*(wash-.5)+.24*dust+thread_tone)
            +sqrt(base)*.105*wear*(1.+thread_tone);
        // Two rows of ochre topstitching inside a worn, rolled hem.
        // Use chart coordinates on both sides of the cloth. Filter
        // both rows and thread dashes over the screen pixel footprint.
        let rim_distance=min(chart,1.-chart);
        let border=min(rim_distance.x,rim_distance.y);
        let co=select(chart.x,chart.y,rim_distance.x<rim_distance.y);
        let step_uv=max(abs(dpdx(chart))+abs(dpdy(chart)),vec2f(.00001));
        let across=select(step_uv.y,step_uv.x,rim_distance.x<rim_distance.y);
        let along=select(step_uv.x,step_uv.y,rim_distance.x<rim_distance.y);
        let folded=1.-smoothstep(.043-across,.048+across,border);
        let ridge=1.-smoothstep(.0005,.005+across,abs(border-.041));
        let stitch_width=.0019;
        let dist=min(abs(border-.017),abs(border-.033));
        let thread_edge=(1.-smoothstep(stitch_width*.45,stitch_width+across*.85,dist))
            *min(1.,stitch_width*1.6/across);
        let thread_dash=.75+.25*cos(co*1256.637)*(1.-smoothstep(.001,.004,along));
        let cord=thread_edge*thread_dash*(1.-smoothstep(.017,.065,across));
        let fold_line=fleck(local*vec3f(2.4,5.8,3.7)+.83);
        let bleach=saturate(.45+2.1*fold_line.w+.25*bolt.w);
        body=cloth*(.91-.3*folded+.31*ridge+.33*bleach)
             +vec3f(.049,.073,.091)*(.41*wear+.7*bleach*rim+.35*ridge);
        body=mix(body,vec3f(.64,.349,.13)*(.94+.15*warp),.84*cord);
        slope=.055*bolt.xyz+.06*near*patina.xyz+.045*fine*mark.xyz
            +.094*fold_line.xyz+.02*patina.xyz;
        rough=.76-.15*folded-.14*cord;
        specular=vec3f(.034);
        scatter=.05;
        polish=sqrt(base)*.068*rim*(1.+thread_tone)+vec3f(.059,.032,.011)*cord;
        soft=.78;
    } else if id==3u {
        // Canvas: balanced plain weave and cross-slub across smooth local-space
        // triplanar planes so curved cloth avoids planar wood-grain arches.
        let inv_px=1./max(pixel,1.e-6);
        // Normalize the charts independently so a miniature doesn't lose its
        // local fabric orientation when the world-space derivative shrinks.
        let inv_world=1./max(max(length(dx),length(dy)),1.e-7);
        let dx0=dx*inv_world;
        let dy0=dy*inv_world;
        let du0=du*inv_px;
        let dv0=dv*inv_px;
        let gw=cross(dx0,dy0);
        let gl=cross(du0,dv0);
        let gw2=dot(gw,gw);
        let gl2=dot(gl,gl);
        let valid=gw2>1.e-10 && gl2>1.e-10;
        let inv_gw=inverseSqrt(max(gw2,1.e-10));
        let inv_gl=inverseSqrt(max(gl2,1.e-10));
        let gwn=gw*inv_gw;
        let gln=gl*inv_gl;
        let scale=sqrt(inv_gl/inv_gw);
        let raw_ln=dot(gwn,n)*gln+scale*(
            dot(cross(n,dy0),gwn)*inv_gw*du0+
            dot(cross(dx0,n),gwn)*inv_gw*dv0);
        let ln=select(abs(n),abs(raw_ln*inverseSqrt(max(dot(raw_ln,raw_ln),1.e-12))),valid);
        let w2=ln*ln;
        let w4=w2*w2;
        let tw=w4/max(w4.x+w4.y+w4.z,1.e-6);
        let fw3=sqrt(du*du+dv*dv);
        var weave_tone=0.;
        var slub_tone=0.;
        var weave_slope=vec3f(0.);
        if tw.z>.005 {
            let pz=canvas_weave(local.xy,fw3.xy);
            weave_tone+=tw.z*pz.x;
            slub_tone+=tw.z*pz.y;
            weave_slope+=tw.z*vec3f(pz.z,pz.w,0.);
        }
        if tw.x>.005 {
            let px=canvas_weave(local.zy,fw3.zy);
            weave_tone+=tw.x*px.x;
            slub_tone+=tw.x*px.y;
            weave_slope+=tw.x*vec3f(0.,px.w,px.z);
        }
        if tw.y>.005 {
            let py=canvas_weave(local.xz,fw3.xz);
            weave_tone+=tw.y*py.x;
            slub_tone+=tw.y*py.y;
            weave_slope+=tw.y*vec3f(py.z,0.,py.w);
        }
        let bolt=fleck(local*2.2+2.7);
        let cloth_grain=weave_tone+slub_tone;
        let wear=saturate(.35*edge+.28*max(0.,bolt.w)+.22*max(0.,dust));
        let cloth=base*(.89+.12*bolt.w+.10*(wash-.5)+.14*dust+cloth_grain)
            +sqrt(base)*.075*wear*(1.+.5*cloth_grain);
        body=max(cloth,.3*base);
        slope=.032*bolt.xyz+.048*near*patina.xyz+.035*fine*mark.xyz+weave_slope;
        rough=clamp(.80-.05*weave_tone+.04*(wash-.5),.68,.90);
        specular=vec3f(.028);
        scatter=.048;
        polish=sqrt(base)*.062*rim*(1.+.5*cloth_grain);
        soft=.74;
    } else if id==0u {
        let seam=pore_gap(uv*48.+vec2f(wash*1.16,patina.w*.267));
        let web=(1.-smoothstep(.003,.071,seam))*near*smoothstep(.30,.76,wash+.24*dust);
        body=base*(1.+.056*(wash-.5)+.033*dust-.127*web);
        slope=.0042*near*patina.xyz+.0036*fine*mark.xyz;
        rough=.101+.031*wash;
        specular=vec3f(.128)*(1.-.32*web);
        scatter=.007;
    }
    let tilt=vec2f(dot(slope,du),dot(slope,dv));
    let bump=relief_normal(n,dx,dy,tilt+relief);
    let ray=reflect(-view,bump);
    let fresnel=specular+rim*(1.-specular)*(.34-.29*rough);
    let sheen=pane_light(ray,rough,cone)*fresnel*(1.-rough);
    let facing_key=saturate(.5+.5*dot(bump,vec3f(-.79,.48,.38)));
    let bounce=vec3f(.8,.87,1.)*max(.0,.022+.225*facing_key+.063*bump.y);
    let light=body*(scatter+bounce*(1.-.8*metal));
    return Coating(body,bump*side,vec2f(rough,metal),sheen+light+max(polish,vec3f(0.)),soft);
}

// Apply in both the color and the shadow pass. Surface motion remains in
// local space, including while the owner is being moved or turned.
fn scenery_motion(id:u32,p:vec3f,uv:vec2f,t:f32)->vec3f {
    var q=p;
    if id==13u || id==14u || id==12u {
        let w=smoothstep(.67,3.3,p.y);
        let gust=sin(1.8*t+.87*p.x)+.37*sin(3.1*t+2.6*p.z);
        q.x+=w*gust*.042;
        q.z+=w*.019*cos(p.y+t*.74);
        if id==13u {q.y+=w*uv.y*.014*sin(t*4.1+p.z*11.);}
    } else if id==48u {
        // Grass is rooted at V=0 and gives way more toward the tip.
        let gust=sin(1.9*t+5.*p.x)+.45*sin(3.7*t+7.*p.z);
        let give=uv.y*uv.y;
        q+=vec3f(.052*gust,-.014*abs(gust),.028*cos(2.3*t+4.*p.x))*give;
    } else if id==18u {
        q=candle_flame_motion(p,q,uv,t);
    } else if id==20u {
        let phase=uv.x*6.283;
        q += vec3f(sin(t+phase),cos(.7*t+phase),sin(.88*t-phase))*.05*uv.y;
    } else if id==17u {
        let phase=uv.x;
        let wave=fract(phase+t*(2.4+phase*1.63));
        let h=4.*wave*(1.-wave);
        q.y+=h*uv.y*(.075+.88*pow(max(phase,0.),3.));
        q.x+=sin(phase*31.52)*uv.y*.42*wave;
        q.z+=cos(phase*31.52)*uv.y*.53*wave;
    } else if id==15u {
        let tick=(t-uv.y)*20.;
        q.x+=sin(tick+p.x*7.)*.006*smoothstep(.05,.7,uv.y);
        q.z+=.003*cos(p.x*31.+tick*.79);
    } else if id==16u {
        let r=abs(uv.y);
        q.y+=.0048*sin(r*81.-t*9.9+1.5*sin(uv.x*18.))*exp(-3.1*r);
        q.y+=.0029*sin(p.x*26.+t*4.6)*sin(p.z*28.-t*3.2);
    }
    return q;
}

fn refraction(d:vec3f)->vec3f{
    let beam=exp(-abs(d.y-.24)*14.);
    let moon=smoothstep(-.15,.72,d.y);
    let sky=mix(vec3f(.045,.075,.115),vec3f(.24,.34,.52),moon);
    let warm=vec3f(.86,.58,.30)*exp(-abs(d.y-.08)*12.)*smoothstep(-.2,.8,d.x);
    return gallery_light(d,.26)*.22+sky*(.55+.50*beam)+warm*.35;
}

// A narrow, dispersed reflection. The three caustics meet in the white
// highlight but separate before falling back into the unlit glass.
fn spectral_order(phase:f32)->vec3f {
    let delta=fract(phase)-.5+vec3f(-.166,0.,.166);
    return exp(-delta*delta*153.);
}

fn blown_glass(p:vec3f,uv:vec2f,base:vec3f,facing:f32,ray:vec3f,id:u32,
    irradiance:vec3f,reflection:vec3f)->vec3f {
    let opal=id==27u;
    let prism=id==30u;
    let rim=pow(1.-facing,3.);
    let path=inverseSqrt(.54+.46*facing*facing);
    let q=vec2f(p.x+.31*p.z,p.y-.26*p.z)*3.2;
    let curl=fibres(q+vec2f(1.4*path,0.));
    let wisps=fibres(q*vec2f(2.1,6.4)+vec2f(curl,2.6*curl));
    let flute=.5-.5*cos(6.283185*uv.x);
    let depth=4.7*path+2.7*curl+1.36*wisps+.83*flute;
    let strand=pow(.5+.5*cos(6.7*depth+.5*p.y),10.);
    let fire=spectral_order(depth*.47);
    let tint=base*base/max(.01,max(base.g,max(base.r,base.b)));
    let key=dot(irradiance,vec3f(.25,.56,.19));
    let body=tint*(.17+.92*wisps+.36*flute)*(.13+key);
    let sheen=fire*(.07+.39*strand+.17*rim)*select(1.,2.2,opal);
    let albedo=select(body,body*.46,prism);
    let coat=reflection*(.1+.5*rim+.23*strand);
    let pin=pow(abs(cos(3.141593*uv.x)),110.);
    let silver=select(0.,pin*(.28+1.7*strand),prism);
    let phase=uv.y*2.71+.36*ray.y+.13*ray.z+.051*flute+.12*wisps;
    let band=spectral_order(phase);
    let window=.5+.5*cos(4.6*ray.x+2.7*ray.z+2.4*ray.y+curl*1.15);
    let light=.55+1.11*key+.31*length(reflection);
    let strength=select(select(1.42,.93,opal),8.2,prism);
    let spark=pow(.5+.5*cos(ray.y*32.+ray.x*18.+3.2*wisps),23.);
    let glints=pow(.5+.5*cos(ray.z*62.+28.*ray.x+depth),7.)*spark;
    return albedo+coat+sheen*(.23+key)+silver*(.68*sqrt(base)+.42*fire)+light*strength*
        (band*(.004+pow(window,5.))*(.21+.87*flute)+glints*(.19+1.12*fire));
}

// A fine, lit thread within the sweep. Its wider lower envelope admits
// dispersed highlights. Filter the beads as their pitch approaches a pixel.
fn light_fibre(p:vec3f,uv:vec2f,base:vec3f,across:f32,time:f32)->vec3f {
    let phase=uv.y*9.3-time*.81+p.x*5.7+p.z*7.2;
    let index=uv.y*(140.-55.*uv.y)+p.x*1.43+p.z*1.7;
    let d=fract(index)-.5;
    let pulse=.5+.5*cos(8.43*floor(index)+phase*2.3);
    let tint=.5+.5*cos(vec3f(0.,2.1,4.19)+floor(index)*2.4+phase*1.37);
    let blur=min(.6,fwidth(index));
    let width2=1./(73.+165.*uv.y*uv.y);
    let coverage=width2+.12*blur*blur;
    let bead=sqrt(width2/coverage)*exp(-d*d/coverage);
    let hot=pow(pulse,11.);
    let wire=exp(-across*across*29.);
    let flare=spectral_order(across*.32+.5);
    let tail=.06+uv.y*uv.y;
    let core=exp(-across*across*(14.+128.*tail));
    let fire=2.4*sqrt(base)+.54;
    return base*(.012+wire*(.39+.24*cos(phase)))+bead*
        (core*(tint*tint*tint*tint*(.78+12.*pulse)+hot*fire*2.55)+
        flare*hot*tail*12.);
}

fn scenery_finish(id:u32,p:vec3f,uv:vec2f,n:vec3f,view:vec3f,t:f32,lit:vec4f)->vec4f{
    let facing=saturate(abs(dot(view,n)));
    if id==26u || id==27u || id==30u {
        let edge=pow(1.-facing,2.);
        // Thin bulbs use a low absorption finish. Keep the bright reflection
        // at grazing angles but leave a clear centre through both walls.
        if id==26u && lit.a<.12 {
            let reflection=smoothstep(.48,2.,max(lit.r,max(lit.g,lit.b)));
            let opacity=mix(lit.a+.21*reflection,.89,edge*sqrt(edge));
            return vec4f(lit.rgb,opacity*select(.28,1.,dot(view,n)>0.));
        }
        if casting.opacity>0. && lit.a<.99 {
            return vec4f(lit.rgb,mix(casting.opacity,.94,edge*edge*edge));
        }
        let alpha=mix(lit.a,.94,edge);
        return vec4f(lit.rgb,alpha*select(.59,1.,dot(view,n)>0.));
    }
    if id==29u {
        return vec4f(lit.rgb,.03+.83*smoothstep(.015,.56,max(lit.r,max(lit.g,lit.b))));
    }
    if id==18u {
        // One look through the flame crosses more of it where it faces us.
        let h=uv.y;
        let deep=facing*facing;
        // Wax vapour does not burn yet beside the wick, so it stays dark. Above
        // it soot glows yellow, and cools to orange where the flame ends.
        let soot=smoothstep(.20,.50,h+.13*(1.-facing));
        let hot=mix(vec3f(3.6,1.72,.38),vec3f(7.4,4.7,1.75),deep*smoothstep(.30,.52,h)*(1.-smoothstep(.62,.95,h)));
        let body=mix(hot,vec3f(2.5,.74,.075),smoothstep(.70,1.,h)*(1.-.5*deep))*soot;
        let blue=vec3f(.02,.065,.30)*(1.-smoothstep(.10,.34,h))*(1.2-facing);
        let vapour=vec3f(.55,.17,.035)*(1.-soot)*deep*smoothstep(.06,.2,h);
        let cover=mix(.16+.30*(1.-facing)*(1.-smoothstep(.12,.34,h)),.94,soot*smoothstep(.02,.55,facing));
        return vec4f(body+blue+vapour,cover*smoothstep(0.,.05,h)*(1.-.75*smoothstep(.88,1.,h))*step(0.,dot(view,n)));
    }
    if id==23u {
        let ray=reflect(-view,n);
        return vec4f(.34*lit.rgb+.62*gallery_light(ray,.15)+.12*refraction(ray),1.);
    }
    if id==22u {
        let ray=reflect(-view,n);
        let fire=vec3f(.48)+.47*cos(vec3f(1.8,3.9,6.)+9.*ray.x+5.*ray.z+uv.x*3.);
        let spark=pow(saturate(.5+.5*sin(ray.y*17.+ray.x*8.+uv.x*11.+.33*sin(t))),27.);
        let glow=gallery_light(ray,.09);
        return vec4f(.39*lit.rgb+glow*(fire+.47)+spark*(fire*2.4+1.25),clamp(.31+spark+.49*(1.-facing),.31,.96));
    }
    return lit;
}

// Lacquer with brass and mother-of-pearl inlay. Work in panel metres so
// a cut panel retains its original grain and lines on every surviving strip.
fn inlay_line(distance_m:f32, width:f32, aa:f32)->f32 {
    return 1.-smoothstep(width-aa,width+aa,abs(distance_m));
}
struct Lacquer {
    base:vec3f,
    normal_xy:vec2f,
    roughness:f32,
    metal:f32,
    glint:f32,
}
fn marquetry(p:vec2f, span:f32, wood:vec3f, aa:f32)->Lacquer {
    let x=abs(p.x);
    let width=span/max(round(span/.94),1.);
    let centre=(floor(x/width)+.5)*width;
    let a=vec2f(x-centre,p.y-1.5);
    let q=abs(a);
    let k=vec2f(.5*width,1.5)-q;
    let edge=min(k.x,k.y*.72);
    let inner=min(k.x-.103,k.y-.23);
    let step=smoothstep(.022,.049,edge)-smoothstep(.059,.094,edge);
    let stop=smoothstep(.002,.023,inner)-smoothstep(.023,.041,inner);
    let shade=.58+.37*smoothstep(.006,.029,edge)-.57*step+.30*stop;
    let edge_normal=select(vec2f(0.,sign(a.y)),vec2f(sign(a.x)*sign(p.x),0.),k.x<k.y*.72);
    let normal=edge_normal*((step*sign(edge-.06)-stop*.75)*.43);
    let stripe=inlay_line(edge-.035,.005,aa)+inlay_line(inner,.005,aa);
    let stem=inlay_line(inner-.023,.0024,aa);
    let box=vec2f(q.x/(width*.36),q.y/1.20);
    let corner=abs(box.x*.46+box.y-1.045);
    let band=inlay_line(corner*.45,.003,aa);
    let heart=abs(box.x*.64+box.y-.82);
    let ray=abs(box.x-.16-.67*box.y);
    let fern=1.-smoothstep(.005-aa,.012+aa,abs(fract(box.y*12.+box.x*.72)-.5)*.45);
    let leaf=(.3+.7*fern)*(1.-smoothstep(.0,.19,ray))*smoothstep(.17,.21,box.y)*(1.-smoothstep(.53,.59,box.y));
    let diamond=inlay_line(heart*.51,.004,aa)+inlay_line(heart*.51-.021,.0018,aa);
    let border=max(stripe,.56*stem)+smoothstep(.038,.049,inner)*(band+diamond+leaf*.86);
    let gem=1.-smoothstep(.096-aa,.102+aa,q.x+q.y*.44);
    let pin=inlay_line(q.x+q.y*.44-.134,.0026,aa);
    let seam=smoothstep(.005,.013,edge);
    let lacquer=mix(vec3f(.015,.011,.015),vec3f(.50,.54,.69)+wood*.79,seam)*shade;
    let g=grain(floor(p*vec2f(76.,214.)));
    let brass=vec3f(.96,.54,.171)*(.83+.25*g);
    let shell=vec3f(.27,.36,.26)+.18*cos(vec3f(.1,1.64,1.91)+p.x*12.+p.y*21.);
    let metallic=saturate(border+pin);
    let highlight=gem*(.27+.49*select(0.,1.,a.x>0.)+.14*sign(a.y));
    return Lacquer(mix(mix(lacquer,shell*highlight,gem),brass,metallic),
        normal,mix(.36,.226,metallic+gem),.096+.68*metallic,.154*metallic+.06*highlight);
}
