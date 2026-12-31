// The laid floors. Each returns its surface in metres, before weather and light.
struct Paving {
    pigment:vec3f,
    slope:vec2f,  // of the height field, along x and z
    rough:f32,
    metal:f32,
    film:f32,     // standing water, wine or wax, level and glossy
    recess:f32,   // joints lie below the mirror plane
}

fn within(d:f32,aa:f32)->f32 {return saturate(.5-d/(2.*aa));}
// Stains and wear have no edges to keep sharp, so they take one read from a mip
// chosen here. A directional filter costs up to sixteen. wide is the width of a
// pixel in the units of at.
fn slow(at:vec2f,wide:f32)->vec4f {
    return textureSampleLevel(surfaces,tiles,at,1,log2(max(1.,wide*700.)));
}
// Everyday scratches at two sizes, for as long as a pixel can show them.
fn abrasion(p:vec2f,aa:f32)->vec2f {
    let seen=1.-smoothstep(.0015,.004,aa);
    if seen<=0. {return vec2f(0.);}
    let turned=mat2x2f(.8,.6,-.6,.8)*p;
    let broad=textureSampleLevel(reliefs,tiles,p*.83,1,log2(max(1.,aa*1160.))).xy;
    let fine=textureSampleLevel(reliefs,tiles,turned*2.3,1,log2(max(1.,aa*3200.))).xy;
    return (broad+fine-1.)*seen;
}

// Book-matched slabs in a border of pale stone, with a brass fillet and a
// red cabochon where the borders cross.
fn ballroom_floor(p:vec2f,base:vec3f,rough:f32,dx:vec2f,dy:vec2f,aa:f32)->Paving {
    const cell=1.25;
    let grid=(p+vec2f(0.,.5))/cell;
    let tile=floor(grid);
    let q=(grid-tile-.5)*cell;
    // Four neighbours are leaves of one block, opened about both joints.
    let block=floor(tile*.5);
    let flip=1.-2.*(tile-2.*block);
    let seed=vec2f(grain(block),grain(block+37.23));
    let leaf=vec2f(grain(tile+5.1),grain(tile+71.7));
    let s=textureSampleGrad(surfaces,tiles,q*flip*.36+seed,0,dx*flip*.36,dy*flip*.36);
    let age=slow(p*.117,aa*.234);
    let near=slow(p*.61,aa*1.22);

    let edge=.5*cell-abs(q);
    let line=min(edge.x,edge.y);
    let corner=edge.x+edge.y;
    let border=within(line-.055,aa);
    let bezel=within(corner-.150,1.42*aa);
    let fillet=max(facade_line(line-.058,.0032,aa)*(1.-bezel),facade_line(corner-.150,.0055,1.42*aa));
    // Blocks alternate between two beds of one quarry. Now and then the masons
    // ran short and sent a green.
    let brown=abs(block.x+block.y-2.*floor(.5*(block.x+block.y)));
    var body=base*mix(vec3f(1.),vec3f(.62,.53,.45),brown);
    body=mix(body,base*vec3f(.44,.56,.47),step(.88,seed.y));
    // Broad clouds, then one crisp seam of calcite with iron along its edge.
    let seam=smoothstep(.30,.78,s.r);
    let hair=smoothstep(.45,.85,s.g);
    var slab=body*(.38+1.15*s.b)*(.84+.32*s.a)*(1.+.42*(leaf.x-.5));
    slab=mix(slab,vec3f(.17,.095,.048),.50*smoothstep(.12,.42,s.r)*(1.-seam)*smoothstep(.35,.65,s.b));
    slab=mix(slab,vec3f(.50,.45,.38),saturate(.74*seam*(.35+.65*s.a)));
    slab*=1.-.52*hair*(1.-seam);
    var c=slab;
    if border+bezel>0. {
        let rail=textureSampleGrad(surfaces,tiles,p*.53+.31,0,dx*.53,dy*.53);
        let pale=veined(vec3f(.40,.335,.25)*(.86+.28*grain(tile+vec2f(step(edge.x,edge.y),19.))),rail);
        c=mix(mix(c,pale,border),veined(vec3f(.115,.022,.020),rail),bezel);
    }
    let joint=facade_line(line,.0017,aa)*(1.-bezel);
    c=mix(c,vec3f(.030,.025,.020),joint);

    // Feet take the same way in from every door and circle the tables. The
    // polish survives under the walls.
    let aisle=max(exp(-p.y*p.y*.42),exp(-(p.x*p.x)*.09));
    let ring=length(abs(p-vec2f(0.,.375))-vec2f(6.55,5.225));
    let tread=saturate(max(aisle,exp(-3.1*(ring-2.05)*(ring-2.05)))*(.55+.9*(age.g-.25)));
    let etched=smoothstep(.60,.78,near.b*.6+.4*age.b);
    let scratch=abrasion(p,aa);
    let brass=fillet*(1.-.45*smoothstep(.5,.7,near.g));
    var r=clamp(rough*(.60+.56*tread+.34*(near.g-.5)+.55*(leaf.y-.5))+.16*etched*tread,.10,.7);
    r=mix(r,.30+.22*near.b,fillet);
    c*=1.-.17*tread*near.b;
    // The mop leaves arcs, and dust gathers where it never reaches.
    let sweep=.5+.5*sin(length(p-(floor(p/3.1)+vec2f(.2,1.1))*3.1)*17.+3.*near.g);
    r+=.07*sweep*smoothstep(.45,.70,age.b)*(1.-smoothstep(.02,.08,aa));
    let wall_gap=min(10.-abs(p.x),min(p.y+8.,9.-p.y));
    let grey=exp(-9.*max(wall_gap-.05,0.))*(.35+.65*near.b);
    c=mix(c,vec3f(.105,.090,.072),.55*grey);
    r=mix(r,.78,.75*grey);

    // Wine left to dry beside the tables. Its rim stains, its middle is tacky.
    let spot=floor(p/1.9);
    var wine=0.;
    if ring<3.1 && grain(spot+17.9)>.76 {
        let pour=vec2f(grain(spot+3.7),grain(spot+91.3));
        let away=(p-(spot+.25+.5*pour)*1.9)*vec2f(1.,.72+.5*pour.y);
        let puddle=length(away)-(.05+.13*pour.y)+.11*(near.g-.5)+.03*(near.b-.5);
        let spilt=smoothstep(3.1,1.6,ring);
        wine=spilt*within(puddle,max(aa,.003));
        let tide=spilt*facade_line(puddle,.004,max(aa,.0015));
        c*=mix(vec3f(1.),vec3f(.74,.60,.42),.55*wine+.42*tide);
        r=mix(r,.09,.85*wine);
    }
    let settle=(1.-.8*wine)*(1.-smoothstep(.02,.07,aa));
    let tilt=scratch*(.052+.075*tread)*settle+(leaf-.5)*.0052;
    return Paving(mix(c,vec3f(.42,.235,.085),brass),tilt,r,.86*brass,wine*.55,max(.34*fillet,joint));
}

// Coursed flagstones of random length, split rather than sawn. No two share a
// tint, a slope or a cut of the relief map.
fn terrace_floor(p_in:vec2f,base:vec3f,dx:vec2f,dy:vec2f,aa:f32,rain:f32)->Paving {
    let land=slow(p_in*.071,aa*.142);
    let soil=slow(p_in*.43,aa*.86);
    let p=p_in+.030*(vec2f(soil.g,land.b)-.5);
    // Three course heights repeat, their lengths do not.
    const lift=vec3f(.62,.44,.78);
    let turn=floor(p.y/1.84);
    let y=p.y-turn*1.84;
    let band=select(select(2.,1.,y<1.06),0.,y<.62);
    let course=turn*3.+band;
    let low=select(select(1.06,.62,band<1.5),0.,band<.5);
    let tall=lift[u32(band)];
    let step_x=.92+.36*grain(vec2f(course,7.7));
    let x=p.x/step_x+grain(vec2f(course,1.3));
    // The joint nearest to x lies between the two candidates beside it.
    let i=floor(x);
    let a=i+.30*(grain(vec2f(i,course))-.5);
    let b=i+1.+.30*(grain(vec2f(i+1.,course))-.5);
    let id=select(select(i,i+1.,x>b),i-1.,x<a);
    let left=id+.30*(grain(vec2f(id,course))-.5);
    let right=id+1.+.30*(grain(vec2f(id+1.,course))-.5);
    let size=vec2f((right-left)*step_x,tall);
    let q=vec2f((x-left)*step_x,y-low)-.5*size;
    let seed=vec2f(grain(vec2f(id+.7,course)),grain(vec2f(course+31.,id)));
    let kind=fract(seed*vec2f(7.3,13.1));

    // Quarter turns and mirrors of the map, from anywhere in it.
    let flip=step(vec2f(.5),kind)*2.-1.;
    let swap=seed.x>.5;
    let uv=select(q,q.yx,swap)*flip*.62+seed;
    let du=select(dx,dx.yx,swap)*flip*.62;let dv=select(dy,dy.yx,swap)*flip*.62;
    let s=textureSampleGrad(surfaces,tiles,uv,0,du,dv);
    var cut=(textureSampleGrad(reliefs,tiles,uv,0,du,dv).xy-.5)*flip;
    cut=select(cut,cut.yx,swap);
    // Up close the split face has a finer tooth of its own.
    let tooth=1.-smoothstep(.0012,.0035,aa);
    if tooth>0. {cut+=tooth*.7*(textureSampleLevel(reliefs,tiles,p_in*2.3+seed,0,log2(max(1.,aa*3200.))).xy-.5);}

    // Rounded, broken arrises. A bite is missing from some of the corners.
    let gap=.0065+.007*soil.b;
    let h=.5*size-abs(q);
    let bite=(.10+.09*kind.x)*step(.66,grain(vec2f(id,course)+sign(q)*.31));
    let chamfer=(h.x+h.y-bite+.055*(soil.g-.5))*.7071;
    let edge=min(min(h.x,h.y),chamfer)-.016*(s.a-.5);
    let wide=max(aa,.0008);
    let joint=within(edge-gap,wide);
    let slump=(1.-smoothstep(gap,gap+.030,edge))*(1.-smoothstep(.010,.035,aa));
    let out=select(select(vec2f(0.,1.),vec2f(1.,0.),h.x<h.y),vec2f(.7071),chamfer<min(h.x,h.y))*sign(q);

    // Three quarries, then a century of lichen, soot and leaf stain.
    var hue=mix(vec3f(1.),vec3f(1.30,1.10,.78),smoothstep(.55,.80,kind.x));
    hue=mix(hue,vec3f(.70,.80,.96),smoothstep(.72,.90,kind.y));
    var c=base*hue*(.80+.62*seed.y)*(.55+.62*s.b)*(.76+.48*s.a);
    c=mix(c,c*1.7+.02,.32*s.r);
    let bloom=smoothstep(.60,.70,.55*soil.b+.45*s.b)*smoothstep(.44,.60,land.g);
    c=mix(c,vec3f(.36,.37,.28)*(.7+.6*s.a),.40*bloom);
    c*=1.-.34*smoothstep(.52,.74,land.b*.5+soil.g*.5);
    let shade=smoothstep(-14.6,-16.4,p.y);
    let growth=saturate(smoothstep(.50,.66,.5*land.g+.35*soil.b+.30*shade));
    // Where three stones meet the gap is wide enough for earth, gravel and
    // moss, which stand nearly as high as the stones.
    let deep=smoothstep(0.,-.020,edge-gap)*(1.-smoothstep(.010,.035,aa));
    let creep=1.-smoothstep(gap,gap+.012+.045*growth*soil.b,edge);
    var loose=vec2f(0.);
    if max(joint,creep)>0. {
        let crumb=mix(.5,.55*fibres(p*61.)+.45*fibres(p*149.),1.-smoothstep(.004,.016,aa));
        let lush=saturate(growth+.62*deep*smoothstep(.34,.52,soil.b+.25*crumb));
        var grit=mix(vec3f(.062,.050,.036)*(.45+1.2*crumb),vec3f(.052,.086,.021)*(.35+1.3*crumb),lush);
        if deep>0. {
            let pebble=smoothstep(.60,.74,fibres(p*37.+soil.bg*3.))*deep;
            grit=mix(grit,vec3f(.19,.175,.15)*(.5+.8*crumb),pebble*(1.-.7*lush));
            loose=vec2f(fibres(p*61.+7.),fibres(p*61.+19.))-.5;
        }
        c=mix(c,grit*1.25,max(joint,.72*creep*growth*smoothstep(.45,.62,s.a+.25*creep)));
    }
    c*=1.-.38*slump*(1.-joint);

    // Water gathers where the ground has sunk, and stands higher in rain.
    let bed=.70*land.g+.20*soil.g+.10*s.b+.05*joint-.11*rain;
    let damp=1.-smoothstep(.355,.47,bed+.05*(soil.b-.5));
    // The edge of a puddle is a thin skin that breaks up on the grain.
    let film=1.-smoothstep(.306,.362,bed+.035*(s.a-.5));
    let wet=max(damp,rain*.8);
    c*=mix(vec3f(1.),vec3f(.44,.46,.50),wet);
    let rough=mix(mix(.79+.12*s.a+.06*growth,.40,.75*wet),.07,film);
    let tilt=((cut*.62+out*slump*.52+(seed-.5)*.026)*(1.-.5*joint)+.75*deep*loose)*(1.-film);
    return Paving(c,tilt,rough,0.,film,joint*(1.-film)*(1.-.75*deep));
}

// Granite setts in stretcher bond, polished by tyres and black with oil under
// the engines.
fn garage_floor(p:vec2f,base:vec3f,dx:vec2f,dy:vec2f,aa:f32)->Paving {
    let soil=slow(p*.19,aa*.38);
    let close=slow(p*.77,aa*1.54);
    const sett=vec2f(.215,.138);
    let row=floor(p.y/sett.y);
    let g=vec2f(p.x/sett.x+.5*(row-2.*floor(row*.5))+.10*grain(vec2f(row,2.)),p.y/sett.y);
    let id=floor(g);
    let q=(g-id-.5)*sett;
    let seed=vec2f(grain(id),grain(id+19.7));
    let s=textureSampleGrad(surfaces,tiles,p*1.27+seed,0,dx*1.27,dy*1.27);
    let cut=textureSampleGrad(reliefs,tiles,p*2.1+seed,0,dx*2.1,dy*2.1).xy-.5;
    let h=.5*sett-abs(q);
    let edge=min(min(h.x,h.y),(h.x+h.y-.016)*.7071)-.005*(close.b-.5);
    let seen=1.-smoothstep(.018,.07,aa);
    let joint=mix(.16,within(edge-.0055,max(aa,.0008)),seen);
    let crown=smoothstep(.030,.006,edge)*seen;
    let out=select(vec2f(0.,1.),vec2f(1.,0.),h.x<h.y)*sign(q);
    let tint=mix(vec3f(1.12,1.0,.90),vec3f(.80,.88,1.0),seed.x);
    var c=base*mix(vec3f(.96),tint*(.62+.76*seed.y),seen)*(.52+.40*s.b+.50*s.a);
    c=mix(c,vec3f(.022,.020,.019),.9*joint);

    // Bays stand six metres apart; cars sit at z = 13.5 facing -Z (engine near z = 12.2).
    let bay_id=round(p.x/6.);
    let bay=p.x-6.*bay_id;
    let in_bay=step(3.,abs(p.x));
    let track=abs(abs(bay)-.79)+.05*(close.g-.5);
    let tyre=smoothstep(.16,.07,track)*smoothstep(.30,.62,.5*close.a+.5*soil.b)*(1.-smoothstep(16.2,16.6,p.y))*in_bay;
    // Every driver swings in from the aisle the same way, a little differently.
    let hand=1.-2.*fract(.5*bay_id)*2.;
    let swing=abs(abs(length(vec2f(hand*bay-3.2,p.y-12.6))-3.2)-.74)+.09*(soil.g-.5);
    let skid=smoothstep(.13,.05,swing)*smoothstep(.34,.60,close.a)*smoothstep(12.7,12.4,p.y)*smoothstep(2.9,2.2,abs(bay))*in_bay;
    let rubber=max(tyre,skid);
    c*=1.-.76*rubber;
    // Washing water leaves its dirt along the gutter.
    let gutter=max(abs(p.y-10.62)-.10,0.);
    let silt=exp(-5.5*gutter)*(.30+.70*smoothstep(.35,.70,.6*soil.b+.4*close.g));
    c*=mix(vec3f(1.),vec3f(.44,.36,.27),silt);
    // Oil spots under the engine sump (z ~ 12.2), rear bay (z ~ 14.7), and beside the front flank.
    let bay_seed=grain(vec2f(bay_id,4.1));
    let sump_r=length((vec2f(bay,p.y-14.7+.5*(bay_seed-.5)))*vec2f(1.5,1.))+.62*(soil.g-.5)+.24*(close.g-.5);
    let sump_f=length((vec2f(bay-.14*(bay_seed-.5),p.y-12.15+.25*(bay_seed-.5)))*vec2f(1.25,1.))+.48*(soil.g-.5)+.20*(close.g-.5);
    let side_x=bay+sign(p.x)*1.18+.18*(bay_seed-.5);
    let side_y=p.y-11.55-.35*(grain(vec2f(bay_id,9.7))-.5);
    let spot_b=length(vec2f(side_x*1.45,side_y*1.25))+.28*(soil.b-.5)+.16*(close.g-.5);
    let oil=max(smoothstep(.42,.20,sump_r),max(smoothstep(.48,.20,sump_f),smoothstep(.32,.13,spot_b)*.92))*in_bay;
    let drip=smoothstep(.60,.74,close.b*.68+.32*soil.b)*smoothstep(1.0,.26,min(sump_r,min(sump_f,spot_b)))*in_bay;
    let black=max(max(oil,.72*drip),.75*smoothstep(.55,.80,silt)*smoothstep(.42,.62,close.b));
    // Wet wash-water spill spreading organically from the sudsy car-wash bucket at (3.55, 12.2).
    let bucket_d=length((p-vec2f(3.55,12.2))*vec2f(.92,1.15))+.28*(soil.g-.5)+.14*(close.b-.5);
    let wash=smoothstep(.76,.32,bucket_d);
    c*=mix(1.,.52,wash);
    c*=1.-.88*black;
    let rough=mix(clamp(.60+.22*s.a-.26*rubber-.50*black+.2*joint,.08,1.),.06,wash);
    let tilt=(cut*.46*seen*(1.-.78*black)+out*crown*.42+(seed-.5)*.035*seen)*(1.-.82*wash);
    let film=max(.86*black,.88*wash)*(1.-joint*(1.-.5*wash));
    return Paving(c,tilt,rough,0.,film,joint*(1.-.5*wash));
}

// White octagons and small black dots, set by hand and scrubbed every night.
fn kitchen_floor(p:vec2f,base:vec3f,dx:vec2f,dy:vec2f,aa:f32)->Paving {
    const cell=.152;
    let soil=slow(p*.27,aa*.54);
    let close=slow(p*1.31,aa*2.62);
    let g=p/cell;
    let tile=floor(g);
    let q=(g-tile-.5)*cell;
    let h=.5*cell-abs(q);
    let corner=(h.x+h.y)*.7071-.0315;
    let dot_id=round(g);
    let is_dot=corner<0.;
    let seed=select(vec2f(grain(tile),grain(tile+11.9)),vec2f(grain(dot_id+.5),grain(dot_id+43.1)),is_dot);
    let edge=min(min(h.x,h.y)+select(0.,1.,is_dot),abs(corner));
    let seen=1.-smoothstep(.012,.05,aa);
    let joint=mix(.05,within(edge-.0014,max(aa,.0005)),seen);
    let black=mix(.17,within(corner,aa*1.42),seen);
    let s=textureSampleGrad(surfaces,tiles,p*.9+seed,0,dx*.9,dy*.9);
    var c=mix(base*vec3f(2.5,2.3,2.0)*(.90+.22*seed.x*seen),vec3f(.020,.022,.026),black);
    c*=.86+.22*s.b;
    // Some are crazed, one or two have been replaced with a yellower batch.
    c*=mix(vec3f(1.),vec3f(1.02,.90,.70),step(.93,seed.y)*seen*(1.-black));
    c*=1.-.30*s.g*seen;
    // Grease dulls the floor wherever anybody stands to work.
    let work=smoothstep(.40,.62,soil.g);
    c*=1.-.22*work*close.b;
    c=mix(c,vec3f(.060,.052,.044),joint*.86);
    // Wet water spills beside the rinse bucket, butcher's block and kitchen sinks.
    let warp=.22*(soil.g-.5)+.10*(close.b-.5);
    let spill=max(
        smoothstep(.68,.26,length((p-vec2f(-18.78,2.14))*vec2f(.95,1.12))+warp),
        max(
            smoothstep(.54,.20,length(p-vec2f(-20.32,.92))+warp),
            smoothstep(.72,.28,length((p-vec2f(-15.45,-6.92))*vec2f(.85,1.25))+warp)
        )
    );
    let wet=max(smoothstep(.66,.72,.6*soil.b+.4*close.g),spill);
    c*=mix(1.,.74,spill);
    let rough=mix(clamp(.25+.37*work+.16*(close.g-.5)+.30*joint,.12,.8),.06,wet);
    let cushion=(1.-smoothstep(.001,.007,edge))*seen;
    let out=select(select(vec2f(0.,1.),vec2f(1.,0.),h.x<h.y),vec2f(.7071)*select(1.,-1.,is_dot),abs(corner)<min(h.x,h.y)||is_dot)*sign(q);
    let tilt=((seed-.5)*.017*seen+out*cushion*.20)*(1.-.8*wet)+abrasion(p,aa)*.045;
    return Paving(c,tilt,rough,0.,.8*wet*(1.-.7*joint),joint*(1.-.6*wet));
}

// Herringbone oak, waxed for so long that the arrises have gone round.
fn suite_floor(p:vec2f,base:vec3f,dx:vec2f,dy:vec2f,aa:f32)->Paving {
    const wide=.094;
    const count=6.;
    let axis=mat2x2f(.70711,-.70711,.70711,.70711);
    let r=axis*p/wide;
    let i=floor(r);
    // Which way a block lies, and how far along it this square is, repeats
    // every twelve squares along the diagonal.
    let k=i.x-i.y-2.*count*floor((i.x-i.y)/(2.*count));
    let lying=k<count;
    let root=select(vec2f(i.x,i.y-(2.*count-1.-k)),vec2f(i.x-k,i.y),lying);
    let past=r-root;
    let q=select(past.yx,past,lying)*wide;
    let along=select(vec2f(axis[0].y,axis[1].y),vec2f(axis[0].x,axis[1].x),lying);
    let across=select(vec2f(axis[0].x,axis[1].x),vec2f(axis[0].y,axis[1].y),lying);
    let seed=vec2f(grain(root+.5),grain(root+23.3));
    let size=vec2f(count,1.)*wide;
    let h=min(q,size-q);
    let edge=min(h.x,h.y);
    let seen=1.-smoothstep(.010,.045,aa);
    let gu=vec2f(dot(dx,along),dot(dx,across));let gv=vec2f(dot(dy,along),dot(dy,across));
    let scale=vec2f(.62,2.1);
    let fibre=textureSampleGrad(surfaces,tiles,q*scale+seed,1,gu*scale,gv*scale);
    let soil=slow(p*.21,aa*.42);
    let ring=.5+.5*cos(6.2832*(fibre.g*6.+q.y*(16.+40.*seed.x)+seed.y));
    let figure=mix(.5,ring,1.-smoothstep(.003,.016,aa))*.45+.55*fibre.a;
    let toned=base*vec3f(1.9,1.35,.86);
    var c=toned*mix(vec3f(.92),mix(vec3f(.62,.56,.50),vec3f(1.34,1.26,1.16),seed.x),seen)*(.62+.78*figure);
    let joint=within(edge-.0009,max(aa,.0004))*seen;
    c=mix(c,vec3f(.018,.011,.008),.85*joint);
    let worn=exp(-p.y*p.y*.6)*smoothstep(.32,.62,soil.g);
    c=mix(c,c*vec3f(1.22,1.20,1.16),.6*worn);
    c*=1.-.28*smoothstep(.60,.76,soil.b*.5+fibre.b*.5);
    let rough=clamp(.34+.30*max(worn,smoothstep(.46,.68,soil.g))+.14*(fibre.g-.5)+.12*(seed.y-.5)*seen+.3*joint,.14,.8);
    let round_off=(1.-smoothstep(.0008,.0055,edge))*seen;
    let out=select(across*sign(q.y-.5*size.y),along*sign(q.x-.5*size.x),h.x<h.y);
    let tilt=((seed-.5)*.016+out*round_off*.16+across*(fibre.a-.5)*.030)*seen+abrasion(p,aa)*.040;
    return Paving(c,tilt,rough,0.,0.,joint*.7);
}

// Any other polished floor: plain square slabs with a hairline joint.
fn slab_floor(p:vec2f,base:vec3f,rough:f32,setting:f32,dx:vec2f,dy:vec2f,aa:f32)->Paving {
    const cell=.5263;
    let grid=p/cell;
    let tile=floor(grid);
    let q=(grid-tile-.5)*cell;
    let seed=vec2f(grain(tile),grain(tile+37.23));
    let flip=step(vec2f(.5),seed)*2.-1.;
    let uv=q*flip*.48+seed;
    let s=textureSampleGrad(surfaces,tiles,uv,0,dx*flip*.48,dy*flip*.48);
    let age=slow(p*.23,aa*.46);
    let h=.5*cell-abs(q);
    let edge=min(h.x,h.y);
    let joint=facade_line(edge,.003,aa);
    let corner=h.x+h.y;
    let bezel=within(corner-.039,1.42*aa)*(1.-smoothstep(.024,.09,2.*aa));
    let rim=facade_line(corner-.035,.0025,1.42*aa);
    let brass=setting*mix(.82*joint,rim,bezel);
    var c=veined(base*(1.02+.36*(seed.y-.5)),s)*(1.-.62*max(joint,bezel*setting));
    c*=1.-.2*age.g;
    let bevel=(1.-smoothstep(vec2f(.002),vec2f(.009),h))*(1.-smoothstep(.002,.011,aa));
    let cut=(textureSampleGrad(reliefs,tiles,uv,0,dx*flip*.48,dy*flip*.48).xy-.5)*flip;
    let tilt=cut*mix(.34,.03,setting)+abrasion(p,aa)*.05+.0026*(seed-.5)+.027*sign(q)*bevel;
    let r=clamp(rough*(.78+.44*age.g)+.1*(seed.x-.5)+.26*joint,.10,1.);
    return Paving(mix(c,vec3f(.39,.20,.061),brass),tilt,mix(r,.34,brass),.81*brass,0.,max(joint,bezel*setting));
}

fn paving(v:Varying,base:vec3f,du:vec2f,dv:vec2f,rain:f32)->Paving {
    let p=v.p.xz;
    // At a low angle the sampler takes up to sixteen reads along the view, for
    // stone that the film then blurs. Widen the short side to need four.
    let a=dot(du,du);let b=dot(dv,dv);let short=max(a,b)/16.;
    let dx=du*sqrt(max(1.,short/max(a,1.e-12)));
    let dy=dv*sqrt(max(1.,short/max(b,1.e-12)));
    let aa=max(.5*max(max(abs(du.x)+abs(dv.x),abs(du.y)+abs(dv.y)),.0002),.0001);
    if f.scene.x==0. && abs(p.x)<24.5 && p.y>-17.5 && p.y<17.5 {
        if p.y<-8. {return terrace_floor(p,base,dx,dy,aa,rain);}
        if p.y>9. {return garage_floor(p,base,dx,dy,aa);}
        if p.x<-10. {return kitchen_floor(p,base,dx,dy,aa);}
        if p.x>10. {return suite_floor(p,base,dx,dy,aa);}
        return ballroom_floor(p,base,v.params.x,dx,dy,aa);
    }
    var floor=slab_floor(p,base,v.params.x,smoothstep(.045,.17,v.params.y),dx,dy,aa);
    let pool=rain*(.22+.78*smoothstep(.52,.44,slow(p*.13,aa*.26).g));
    floor.film=pool;
    floor.slope*=1.-.9*pool;
    floor.rough=mix(floor.rough,.108,pool);
    floor.recess*=1.-pool;
    return floor;
}
