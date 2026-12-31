// The laid floors. Each returns its surface in metres, before weather and light.
struct Paving {
    pigment:vec3f,
    slope:vec2f,  // of the height field, along x and z
    rough:f32,
    metal:f32,
    film:f32,     // standing water, wine or wax, level and glossy
    recess:f32,   // joints lie below the mirror plane
}

// Share of a pixel that lies within `half` of a line at signed distance d.
fn ruled(d:f32,half:f32,aa:f32)->f32 {
    return saturate((min(d+aa,half)-max(d-aa,-half))/(2.*aa));
}
fn within(d:f32,aa:f32)->f32 {return saturate(.5-d/(2.*aa));}
// Everyday scratches at two sizes. The map's own mips fade them out.
fn abrasion(p:vec2f,dx:vec2f,dy:vec2f)->vec2f {
    let broad=textureSampleGrad(wall_n,tiles,p*.83,dx*.83,dy*.83).xy;
    let turned=mat2x2f(.8,.6,-.6,.8);
    let fine=textureSampleGrad(wall_n,tiles,turned*p*2.3,turned*dx*2.3,turned*dy*2.3).xy;
    return broad+fine-1.;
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
    let s=textureSampleGrad(stone,tiles,q*flip*.36+seed,dx*flip*.36,dy*flip*.36);
    let age=textureSampleGrad(wall,tiles,p*.117,dx*.117,dy*.117);
    let near=textureSampleGrad(wall,tiles,p*.61,dx*.61,dy*.61);

    let edge=.5*cell-abs(q);
    let line=min(edge.x,edge.y);
    let corner=edge.x+edge.y;
    let border=within(line-.055,aa);
    let bezel=within(corner-.150,1.42*aa);
    let fillet=max(ruled(line-.058,.0032,aa)*(1.-bezel),ruled(corner-.150,.0055,1.42*aa));
    // Blocks alternate between the black quarry and the brown one. Now and
    // then the masons ran short and sent a green.
    let brown=abs(block.x+block.y-2.*floor(.5*(block.x+block.y)));
    var body=mix(base,base*vec3f(3.1,2.05,1.55),brown);
    body=mix(body,base*vec3f(.80,1.75,1.35),step(.86,seed.y));
    // Broad clouds, then one crisp seam of calcite with iron along its edge.
    let seam=smoothstep(.30,.78,s.r);
    let hair=smoothstep(.45,.85,s.g);
    var slab=body*(.45+1.25*s.b*s.b)*(.82+.36*s.a)*(1.+.7*(leaf.x-.5));
    slab=mix(slab,vec3f(.30,.155,.062),.62*smoothstep(.12,.42,s.r)*(1.-seam)*smoothstep(.35,.65,s.b));
    slab=mix(slab,vec3f(.56,.50,.42),saturate(.80*seam*(.35+.65*s.a)+.42*hair*s.b));
    let rail=textureSampleGrad(stone,tiles,p*.53+.31,dx*.53,dy*.53);
    let pale=veined(vec3f(.40,.335,.25)*(.86+.28*grain(tile+vec2f(step(edge.x,edge.y),19.))),rail);
    let dark=veined(vec3f(.115,.022,.020),rail);
    var c=mix(mix(slab,pale,border),dark,bezel);

    // Feet take the same way in from every door and circle the tables. The
    // polish survives under the walls.
    let aisle=max(exp(-p.y*p.y*.42),exp(-(p.x*p.x)*.09));
    let ring=length(abs(p-vec2f(0.,.375))-vec2f(6.55,5.225));
    let tread=saturate(max(aisle,exp(-3.1*(ring-2.05)*(ring-2.05)))*(.55+.9*(age.g-.25)));
    let etched=smoothstep(.60,.78,near.b*.6+.4*age.b);
    let scratch=abrasion(p,dx,dy);
    let brass=fillet*(1.-.45*smoothstep(.5,.7,near.g));
    var r=clamp(rough*(.60+.56*tread+.34*(near.g-.5)+.16*(leaf.y-.5))+.13*etched*tread,.10,.7);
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
    let pour=vec2f(grain(spot+3.7),grain(spot+91.3));
    let away=(p-(spot+.25+.5*pour)*1.9)*vec2f(1.,.72+.5*pour.y);
    let puddle=length(away)-(.05+.13*pour.y)+.11*(near.g-.5)+.03*(near.b-.5);
    let spilt=step(.76,grain(spot+17.9))*smoothstep(3.1,1.6,ring);
    let wine=spilt*within(puddle,max(aa,.003));
    let tide=spilt*ruled(puddle,.004,max(aa,.0015));
    c*=mix(vec3f(1.),vec3f(.74,.60,.42),.55*wine+.42*tide);
    r=mix(r,.09,.85*wine);
    let settle=(1.-.8*wine)*(1.-smoothstep(.02,.07,aa));
    let tilt=scratch*(.052+.075*tread)*settle+(leaf-.5)*.0016;
    return Paving(mix(c,vec3f(.42,.235,.085),brass),tilt,r,.86*brass,wine*.55,.34*fillet);
}

// Coursed flagstones of random length, split rather than sawn. No two share a
// tint, a slope or a cut of the relief map.
fn terrace_floor(p_in:vec2f,base:vec3f,dx:vec2f,dy:vec2f,aa:f32,rain:f32)->Paving {
    let land=textureSampleGrad(wall,tiles,p_in*.071,dx*.071,dy*.071);
    let soil=textureSampleGrad(wall,tiles,p_in*.43,dx*.43,dy*.43);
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
    let s=textureSampleGrad(stone,tiles,uv,du,dv);
    var cut=(textureSampleGrad(stone_n,tiles,uv,du,dv).xy-.5)*flip;
    cut=select(cut,cut.yx,swap);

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
    let grit=mix(vec3f(.030,.026,.021),vec3f(.052,.079,.022)*(.55+.9*soil.b),growth);
    let creep=1.-smoothstep(gap,gap+.012+.045*growth*soil.b,edge);
    c=mix(c,grit*1.25,max(joint,.72*creep*growth*smoothstep(.45,.62,s.a+.25*creep)));
    c*=1.-.38*slump*(1.-joint);

    // Water gathers where the ground has sunk, and stands higher in rain.
    let bed=.70*land.g+.20*soil.g+.10*s.b+.05*joint-.11*rain;
    let damp=1.-smoothstep(.355,.47,bed+.05*(soil.b-.5));
    let film=saturate(1.-smoothstep(.335,.350,bed));
    let wet=max(damp,rain*.8);
    c*=mix(vec3f(1.),vec3f(.44,.46,.50),wet);
    let rough=mix(mix(.72+.16*s.a+.08*growth,.40,.75*wet),.07,film);
    let tilt=(cut*.62+out*slump*.52+(seed-.5)*.026)*(1.-film)*(1.-.5*joint);
    return Paving(c,tilt,rough,0.,film,joint*(1.-film));
}

// Granite setts in stretcher bond, polished by tyres and black with oil under
// the engines.
fn garage_floor(p:vec2f,base:vec3f,dx:vec2f,dy:vec2f,aa:f32)->Paving {
    let soil=textureSampleGrad(wall,tiles,p*.19,dx*.19,dy*.19);
    let close=textureSampleGrad(wall,tiles,p*.77,dx*.77,dy*.77);
    const sett=vec2f(.215,.138);
    let row=floor(p.y/sett.y);
    let g=vec2f(p.x/sett.x+.5*(row-2.*floor(row*.5))+.10*grain(vec2f(row,2.)),p.y/sett.y);
    let id=floor(g);
    let q=(g-id-.5)*sett;
    let seed=vec2f(grain(id),grain(id+19.7));
    let s=textureSampleGrad(stone,tiles,p*1.27+seed,dx*1.27,dy*1.27);
    let cut=textureSampleGrad(stone_n,tiles,p*2.1+seed,dx*2.1,dy*2.1).xy-.5;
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
    // Curved approach tyre tracks swing into each bay from the z = 9.5..11.5 aisle,
    // and glossy oil spots gather under the front sump and beside the nose.
    let bay_id=round(p.x/6.);
    let bay=p.x-6.*bay_id;
    let in_bay=step(3.,abs(p.x));
    let turn=max(0.,11.8-p.y);
    let swing=bay-sign(p.x)*.24*turn*turn;
    let track=abs(abs(swing)-.82)+.045*(close.g-.5);
    let tyre=smoothstep(.20,.06,track)*smoothstep(.22,.60,.5*close.a+.5*soil.b)
        *(1.-smoothstep(15.6,16.4,p.y))*smoothstep(9.2,9.8,p.y)*in_bay;
    // Slight turning scuff beside the front-left wheel where cars park and pull out.
    let scuff_d=abs(abs(bay+.18*max(0.,12.3-p.y))-.88);
    let scuff=smoothstep(.15,.04,scuff_d)*smoothstep(9.8,11.0,p.y)*(1.-smoothstep(12.2,13.6,p.y))
        *smoothstep(.28,.64,close.b*.6+.4*soil.g)*in_bay;
    let rubber=max(tyre,.82*scuff);
    c*=1.-.78*rubber;
    let bay_seed=grain(vec2f(bay_id,4.1));
    let sump_a=length((vec2f(bay-.14*(bay_seed-.5),p.y-12.15+.25*(bay_seed-.5)))*vec2f(1.25,1.))
        +.48*(soil.g-.5)+.20*(close.g-.5);
    // Secondary stray drip spot visible right beside / ahead of the front bumper & flank.
    let side_x=bay+sign(p.x)*1.18+.18*(bay_seed-.5);
    let side_y=p.y-11.55-.35*(grain(vec2f(bay_id,9.7))-.5);
    let spot_b=length(vec2f(side_x*1.45,side_y*1.25))+.28*(soil.b-.5)+.16*(close.g-.5);
    let oil=max(smoothstep(.52,.22,sump_a),smoothstep(.34,.14,spot_b)*.92)*in_bay;
    let drip=smoothstep(.60,.74,close.b*.68+.32*soil.b)*smoothstep(1.05,.25,min(sump_a,spot_b))*in_bay;
    let black=max(oil,.72*drip);
    c*=1.-.88*black;
    let rough=clamp(.60+.22*s.a-.28*rubber-.50*black+.2*joint,.08,1.);
    let tilt=cut*.46*seen*(1.-.8*black)+out*crown*.42+(seed-.5)*.035*seen;
    return Paving(c,tilt,rough,0.,.88*black*(1.-joint),joint);
}

// White octagons and small black dots, set by hand and scrubbed every night.
fn kitchen_floor(p:vec2f,base:vec3f,dx:vec2f,dy:vec2f,aa:f32)->Paving {
    const cell=.152;
    let soil=textureSampleGrad(wall,tiles,p*.27,dx*.27,dy*.27);
    let close=textureSampleGrad(wall,tiles,p*1.31,dx*1.31,dy*1.31);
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
    let s=textureSampleGrad(stone,tiles,p*.9+seed,dx*.9,dy*.9);
    var c=mix(base*vec3f(2.5,2.3,2.0)*(.90+.22*seed.x*seen),vec3f(.020,.022,.026),black);
    c*=.86+.22*s.b;
    // Some are crazed, one or two have been replaced with a yellower batch.
    c*=mix(vec3f(1.),vec3f(1.02,.90,.70),step(.93,seed.y)*seen*(1.-black));
    c*=1.-.30*s.g*seen;
    let work=smoothstep(.46,.66,soil.g);
    c*=1.-.22*work*close.b;
    c=mix(c,vec3f(.060,.052,.044),joint*.86);
    let wet=smoothstep(.66,.72,.6*soil.b+.4*close.g);
    let rough=mix(clamp(.24+.24*work+.16*(close.g-.5)+.30*joint,.12,.8),.08,wet);
    let cushion=(1.-smoothstep(.001,.007,edge))*seen;
    let out=select(select(vec2f(0.,1.),vec2f(1.,0.),h.x<h.y),vec2f(.7071)*select(1.,-1.,is_dot),abs(corner)<min(h.x,h.y)||is_dot)*sign(q);
    let tilt=((seed-.5)*.017*seen+out*cushion*.20)*(1.-.8*wet)+abrasion(p,dx,dy)*.045;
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
    let fibre=textureSampleGrad(wall,tiles,q*scale+seed,gu*scale,gv*scale);
    let soil=textureSampleGrad(wall,tiles,p*.21,dx*.21,dy*.21);
    let ring=.5+.5*cos(6.2832*(fibre.g*6.+q.y*(16.+40.*seed.x)+seed.y));
    let figure=mix(.5,ring,1.-smoothstep(.003,.016,aa))*.45+.55*fibre.a;
    let toned=base*vec3f(1.9,1.35,.86);
    var c=toned*mix(vec3f(.92),mix(vec3f(.62,.56,.50),vec3f(1.34,1.26,1.16),seed.x),seen)*(.62+.78*figure);
    let joint=within(edge-.0009,max(aa,.0004))*seen;
    c=mix(c,vec3f(.018,.011,.008),.85*joint);
    let worn=exp(-p.y*p.y*.6)*smoothstep(.32,.62,soil.g);
    c=mix(c,c*vec3f(1.22,1.20,1.16),.6*worn);
    c*=1.-.28*smoothstep(.60,.76,soil.b*.5+fibre.b*.5);
    let rough=clamp(.27+.22*worn+.14*(fibre.g-.5)+.12*(seed.y-.5)*seen+.3*joint,.14,.8);
    let round_off=(1.-smoothstep(.0008,.0055,edge))*seen;
    let out=select(across*sign(q.y-.5*size.y),along*sign(q.x-.5*size.x),h.x<h.y);
    let tilt=((seed-.5)*.016+out*round_off*.16+across*(fibre.a-.5)*.030)*seen+abrasion(p,dx,dy)*.040;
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
    let s=textureSampleGrad(stone,tiles,uv,dx*flip*.48,dy*flip*.48);
    let age=textureSampleGrad(wall,tiles,p*.23,dx*.23,dy*.23);
    let h=.5*cell-abs(q);
    let edge=min(h.x,h.y);
    let joint=ruled(edge,.003,aa);
    let corner=h.x+h.y;
    let bezel=within(corner-.039,1.42*aa)*(1.-smoothstep(.024,.09,2.*aa));
    let rim=ruled(corner-.035,.0025,1.42*aa);
    let brass=setting*mix(.82*joint,rim,bezel);
    var c=veined(base*(1.02+.36*(seed.y-.5)),s)*(1.-.62*max(joint,bezel*setting));
    c*=1.-.2*age.g;
    let bevel=(1.-smoothstep(vec2f(.002),vec2f(.009),h))*(1.-smoothstep(.002,.011,aa));
    let cut=(textureSampleGrad(stone_n,tiles,uv,dx*flip*.48,dy*flip*.48).xy-.5)*flip;
    let tilt=cut*mix(.34,.03,setting)+abrasion(p,dx,dy)*.05+.0026*(seed-.5)+.027*sign(q)*bevel;
    let r=clamp(rough*(.78+.44*age.g)+.1*(seed.x-.5)+.26*joint,.10,1.);
    return Paving(mix(c,vec3f(.39,.20,.061),brass),tilt,mix(r,.34,brass),.81*brass,0.,max(joint,bezel*setting));
}

fn paving(v:Varying,base:vec3f,dx:vec2f,dy:vec2f,rain:f32)->Paving {
    let p=v.p.xz;
    let aa=max(.5*max(max(abs(dx.x)+abs(dy.x),abs(dx.y)+abs(dy.y)),.0002),.0001);
    if f.scene.x==0. && abs(p.x)<24.5 && p.y>-17.5 && p.y<17.5 {
        if p.y<-8. {return terrace_floor(p,base,dx,dy,aa,rain);}
        if p.y>9. {return garage_floor(p,base,dx,dy,aa);}
        if p.x<-10. {return kitchen_floor(p,base,dx,dy,aa);}
        if p.x>10. {return suite_floor(p,base,dx,dy,aa);}
        return ballroom_floor(p,base,v.params.x,dx,dy,aa);
    }
    var floor=slab_floor(p,base,v.params.x,smoothstep(.045,.17,v.params.y),dx,dy,aa);
    let pool=rain*(.22+.78*smoothstep(.52,.44,textureSampleGrad(wall,tiles,p*.13,dx*.13,dy*.13).g));
    floor.film=pool;
    floor.slope*=1.-.9*pool;
    floor.rough=mix(floor.rough,.108,pool);
    floor.recess*=1.-pool;
    return floor;
}
