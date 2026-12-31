// All inputs are in world metres and linear radiance. Keep the city separate
// from the indoor light grid: clamping an indoor lamp to the edge of a world
// casts an infinite stripe over the land and water.
fn evening(base:vec3f,n:vec3f)->vec3f{
    let moon=f.moon.xyz;
    let warm=max(0.,dot(n,normalize(vec3f(-.48,.23,.94))));
    return base*(vec3f(.084,.11,.26)+vec3f(.21,.39,.58)*max(0.,dot(n,moon))
      +vec3f(.21,.075,.04)*warm)+vec3f(.0015,.002,.005);
}
// The frontage is laid out in 1.78 m bays on a 2.84 m storey. Use the
// same cut at both ends of the reveal, including at a folded street corner.
fn bay_cut(p:vec2f,width:f32,arched:bool,shop:bool)->f32 {
    if shop {return max(abs(p.x)-.669,abs(p.y+.031)-.917);}
    let head=length(vec2f(p.x,max(0.,p.y-.42)))-width;
    let lintel=max(abs(p.x)-width,p.y-.807);
    return max(select(lintel,head,arched),-p.y-.798);
}

// Preserve the original room IDs across edits, reflections and level of detail.
fn bay_id(v:Varying,cell:vec2f,side:bool)->vec2f {
    let face=select(v.local.z,v.local.x,side);
    return cell+v.params.z*vec2f(198.,46.)+select(3.2,88.4,side)+sign(face)*31.;
}

// Box-filter a narrow line, including when it occupies less than one pixel.
fn facade_line(d:f32,r:f32,aa:f32)->f32 {
    return saturate(min(2.*r,r+aa-abs(d))/(2.*aa));
}
// One opaque pane per bay. Intersect the view ray with a shallow room so
// the reveals, fittings and hanging lamps separate as the camera walks by.
fn office(v:Varying,base:vec3f,n:vec3f,pixel:f32)->vec3f {
    let dims=v.params.xy;
    let local=abs(v.local);
    let side=local.x>local.z;
    let door=v.params.w>60. && dims.x<1.5;
    let modern=v.params.w>60. && !door;
    if local.y>max(local.x,local.z) || (door && side) {return evening(base,n);}
    let bay=v.uv*dims;
    let cell=floor(bay);
    let face_q=fract(bay)-.5;
    let shop=!modern && !door && !side && cell.y<.5 && dims.x>2.;
    let lobby=modern && dims.y<1.5;
    let id=bay_id(v,cell,side);
    let unit=grain(id);
    let shade=grain(id+7.72);
    let suite=grain(vec2f(floor(id.x*.43),id.y));
    let aa=clamp(pixel*.29,.0007,.093);
    let detail=1.-smoothstep(.043,.11,pixel);
    let view=normalize(v.p-f.eye_time.xyz);
    let cosine=saturate(abs(dot(view,n)));
    // The window head follows the local street normal through the fold.
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let across=cross(up,n);
    let tangent=across*inverseSqrt(max(.00001,dot(across,across)));
    let size=select(select(vec2f(1.78,2.84),vec2f(1.37,3.15),modern),vec2f(1.08,2.28),door);
    let slope=vec2f(dot(view,tangent),dot(view,cross(n,tangent)))/(max(.075,cosine)*size);
    let house=!modern && !door;
    let arched=v.params.z>.36;
    let inset=select(0.,select(.111,.032,shop),house);
    let q=face_q+slope*inset;
    let edge_cut=bay_cut(q*size,.355+.074*v.params.z,arched,shop);
    let penumbra=clamp(pixel*.64,.001,.18);
    let jamb=evening(mix(base,vec3f(.59,.412,.26),.36),n)
        *(.25+.43*smoothstep(0.,.16,edge_cut));
    if house && edge_cut>penumbra {return jamb;}
    let depth=select(1.56+.78*shade,2.85,modern);
    let edge=(.5-sign(slope)*q)/max(abs(slope),vec2f(.0001));
    let t=min(depth,min(edge.x,edge.y));
    let hit=q+t*slope;
    let sidewall=edge.x<min(edge.y,depth);
    let horizontal=edge.y<min(edge.x,depth);
    let wall=vec2f(select(hit.x,t/depth-.5,sidewall),hit.y);
    let source=vec2f((shade-.5)*.33,.069+.099*unit);

    let lights=pow(f.lamps.rgb,vec3f(2.2));
    let amber=mix(lights*vec3f(1.,.78,.73),vec3f(1.,.74,.5),.05+.52*shade);
    let fluorescent=mix(vec3f(1.,.52,.23),vec3f(.39,.75,1.),suite);
    let tint=select(select(amber,vec3f(.25,.59,.89),unit>.927 && !shop),fluorescent,modern);
    let occupied=select(unit>.52,suite>.46 && unit>.15,modern);
    let life=grain(id+vec2f(67.4,5.3));
    // A few bright rooms surrounded by dimmer neighbours. Keep their
    // luminosity at street scale, even when curtains and bulbs fade out.
    let hot=smoothstep(.83,.99,life);
    let intensity=select(.54+1.29*life+1.12*hot,.67+.87*life+.72*hot,shop || modern || door);
    let lights_on=occupied || shop || lobby || door;
    let level=select(.038+.048*life,intensity,lights_on)*(1.-.925*f.air.x);
    let pool=max(0.,1.-1.54*length(wall-source));
    let wainscot=smoothstep(-.18-aa,-.16+aa,wall.y);
    var room=tint*(.227+.65*pool)*(.32+.68*wainscot)*select(1.,.69,sidewall);
    if horizontal {
        room=tint*select(.107,.419,hit.y>0.)*(.74+.26*t/depth);
    }

    if detail>0. {
        // A second plane inside the glass. Stop it where a side wall,
        // floor or ceiling is nearer than the display.
        let distance_in=select(.51+.21*unit,1.04,modern);
        let lamp=q+distance_in*slope-source;
        let visible=smoothstep(distance_in-.05,distance_in+.02,t)*detail
            *select(1.,.08,house && !shop && life<.33);
        let canopy=select(max(abs(lamp.x)+lamp.y*.69-.081,abs(lamp.y)-.036),
            max(abs(lamp.x)-.26,abs(lamp.y)-.013),modern);
        let shade_mask=1.-smoothstep(-aa,aa,canopy);
        let cable=facade_line(lamp.x,.0023,aa)*step(.03,lamp.y);
        let halo=exp(-31.*dot(lamp,lamp));
        let filament=lamp+vec2f(0.,.031);
        let focus=1./(1.+1250.*aa*aa);
        let bulb=focus*exp(-890.*focus*dot(filament,filament));
        room*=1.-.78*cable*visible;
        let hem=facade_line(lamp.y+.028,.003,aa);
        let glow=.31*halo+(.93-.58*hem)*shade_mask+(4.4+3.2*life)*bulb;
        room+=tint*visible*select(-.09*shade_mask,glow,lights_on);

        if shop || lobby {
            // A counter and a changing display of books or bottles. Their
            // widths and heights are fixed in the bay, including in mirrors.
            let shelf=q+slope*.238;
            let x=(shelf.x+.5)*13.;
            let item=grain(id+vec2f(1.77,3.29)*floor(x)+17.);
            let y=shelf.y+.171;
            let height=.057+.088*item;
            let bottle=v.params.z>.49;
            let width=select(.034,.028-.018*smoothstep(.52,.74,y/height),bottle);
            let u=(fract(x)-.5)/13.;
            let profile=max(abs(u)-width,abs(y-.5*height)-.5*height);
            let object=(1.-smoothstep(-aa,aa,profile))*step(.11,item);
            let label=facade_line(y-(.34+.15*item)*height,.007+.009*item,aa);
            let foil=facade_line(y-.78*height,.0026,aa)+facade_line(y-.115*height,.0026,aa);
            let leather=mix(vec3f(.014,.065,.058),vec3f(.21,.05,.02),item);
            let gloss=facade_line(u+.018,.003,aa);
            let paint=leather*(.86-.42*clamp(u/width,-1.,1.))+tint*(.077*gloss+.21*foil+.16*label);
            let cover=smoothstep(.21,.26,t)*detail;
            room=mix(room,paint,cover*object);
            let counter=1.-smoothstep(-aa,aa,y);
            let lip=facade_line(y+.009,.007,aa)+.49*facade_line(y+.026,.003,aa);
            room=mix(room,tint*(.073+.26*lip),counter*cover);
        } else if !door {
            // A raised blind, parted drapes or a clear view of the room.
            // The hems sit behind the mullions.
            let panel=q+slope*.081;
            let gap=.035+.143*life+.037*cos(9.*panel.y);
            let curtain=smoothstep(gap-aa,gap+.013+aa,abs(panel.x+.067*(shade-.5)));
            let drop=select(.28-.39*life,.51-.51*shade,modern);
            let blind=smoothstep(drop-aa,drop+aa,panel.y);
            let fine=1.-smoothstep(.014,.045,pixel);
            let pleat=cos(126.*panel.x+sin(panel.y*6.3+life*16.))*fine;
            let slat=cos(panel.y*153.)*fine;
            let screen=modern || shade<.26;
            let fabric=select(.237+.126*pleat,.279+.112*slat,screen);
            let veil=select(select(0.,curtain,shade<.84),blind,screen);
            let opacity=veil*detail*smoothstep(.075,.093,t);
            room=mix(room,tint*fabric*(1.2-.84*abs(panel.y)),opacity*.84);

            // A plant on the inside sill, between the curtains and glass.
            if house && life<.314 {
                let sill=(q+slope*.036+vec2f(select(.117,-.117,shade>.5),.274))*size;
                let pot=max(abs(sill.x)-.062-.15*sill.y,abs(sill.y-.069)-.069);
                let stem=sill-vec2f(0.,.107);
                let fan=vec2f(abs(stem.x+.41*(shade-.5)*stem.y),stem.y+.91*stem.x*(shade-.54));
                let leaf=length(vec2f(fan.x,(fan.y-.123)*.339))-.043;
                let bough=length(vec2f((fan.x+fan.y-.145)*.231,fan.x-.87*fan.y))-.034;
                let plant=min(pot,min(leaf,bough));
                let profile=1.-smoothstep(-penumbra,penumbra,plant);
                let rim=facade_line(sill.y-.118,.012,penumbra);
                room=mix(room,room*.094+tint*(.023+.13*rim),profile*detail);
            }
        }
    }

    // Sample the same skyline as the landscape, once per pane fragment.
    // The small difference in tilt belongs to the sheet, not the camera.
    let r=reflect(view,n);
    var elevation=r.y+.018*(shade-.5);
    if f.fabric.y>0. && detail>0. {
        let rivulet=fibres(q*vec2f(72.,6.)+vec2f(v.params.z*17.,f.eye_time.w*.67));
        elevation+=.055*(rivulet-.5)*detail*f.fabric.y;
    }
    let az=atan2(r.x,-r.z)*.159154943+.5+f.clouds.z;
    let height=clamp((elevation/max(.032,f.sky_tint.w)+.32)/1.48,.001,.499);
    let ridge=ridge_sample(vec2f(az,height));
    let sky=mix(vec3f(.19,.054,.135),vec3f(.52,.72,.96),f.air.x);
    let flat=smoothstep(-.024,.023,elevation);
    let open=mix(flat,ridge.a,smoothstep(0.,.034,f.sky_tint.w));
    let image=mix(ridge.rgb+vec3f(.009,.013,.035),sky,open);
    let grey=dot(image,vec3f(.26,.59,.15));
    let glass=mix(vec3f(.028,.061,.126)+.58*grey,image,select(.32,.9,modern));
    let sun=pow(saturate(dot(r,f.moon.xyz)),227.)*saturate(f.moon.w*52.);
    let fresnel=select(.11,.143,modern)+.68*pow(1.-cosine,3.);
    let reflected=glass*fresnel+vec3f(.92,.72,.51)*sun;
    var pane=room*level*(1.-.63*fresnel)+reflected+base*select(.019,.114,modern);

    var wood=evening(base,n);
    var rail:f32;
    if modern {
        rail=min(.476-abs(q.x),.419-abs(q.y));
        wood=wood*.74+reflected*.25;
    } else if door {
        // Tempered upper glass, leaded transom and routed lower panels.
        let graininess=fibres(v.uv*vec2f(53.,6.));
        let panel=max(abs(abs(q.x)-.188)-.134,abs(q.y+.293)-.101);
        let bevel=1.-smoothstep(.002,.01+aa,abs(panel));
        wood=wood*(.76+.49*graininess+.73*bevel)+lights*(.021+.079*bevel);
        let window=max(abs(q.x)-.285,abs(q.y-.044)-.181);
        let fanlight=max(abs(q.x)-.398,abs(q.y-.344)-.077);
        let lead=abs(fract((q.x+vec2f(2.11,-2.11)*q.y)*5.)-.5);
        let grille=1.-smoothstep(.009,.041+aa*3.,min(lead.x,lead.y));
        let frost=tint*(.55+.63*graininess)*(.94-.63*grille)*(1.-.86*f.air.x);
        pane=mix(pane,frost,step(.25,q.y));
        rail=-min(window,fanlight);
    } else {
        if shop {
            rail=min(abs(q.y-.171)-.009,max(.171-q.y,abs(abs(q.x)-.132)-.011));
        } else {
            // A fanlight above the impost. Secondary glazing bars vary
            // between frontages but keep the same rhythm down a stack.
            rail=min(abs(q.x)-.013,abs(q.y-.148)-.011);
            let muntin=abs(q.y+.074)-.0046;
            let spoke=abs(abs(q.x)*.627-(q.y-.148))*.707-.0038;
            if arched {rail=min(rail,max(.148-q.y,spoke));}
            if v.params.z<.78 {rail=min(rail,muntin);}
        }
        rail=min(rail,-edge_cut*.35-.011);
        wood=wood*.19+vec3f(.008,.005,.004);
        pane*=.68+.32*smoothstep(0.,.1,-edge_cut);
    }
    let bead=facade_line(rail,.0038,aa);
    let casing=wood+vec3f(.061,.039,.023)*bead*detail;
    let window=mix(casing,pane,smoothstep(-aa,aa,rail));
    return mix(window,jamb,select(0.,smoothstep(-penumbra,penumbra,edge_cut),house));
}
// The unit hip tapers by .228 on the ends and .47 on the long slopes.
// Keep its chart on the moving roof, even on the far side of the fold.
fn slate_roof(v:Varying,lit:vec3f,n:vec3f,pixel:f32)->vec3f {
    let rise=v.local.y+.5;
    let hip=.5-abs(v.local.xz)-vec2f(.228,.47)*rise;
    let end=hip.x<hip.y;
    // The same mesh covers a room or a dormer. Compare footprint areas
    // before bending; perspective and foreshortening cancel in the ratio.
    let metres=cross(dpdx(v.intrinsic),dpdy(v.intrinsic));
    let unit=cross(dpdx(v.local),dpdy(v.local));
    let scale=select(.225,1.,dot(metres,metres)>25.*dot(unit,unit));
    let span=select(v.local.x*6.88,v.local.z*6.14,end)*scale;
    let run=rise*select(3.47,2.62,end)*scale;
    let aa=max(.001,pixel*.58);
    let seed=v.params.z;
    let wash=fibres(vec2f(span*2.7,run*.64)+seed*37.);
    let fine=1.-smoothstep(.04,.145,pixel);
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let exposed=smoothstep(.22,.7,dot(n,up));
    let ray=reflect(normalize(v.p-f.eye_time.xyz),n);
    let sky=vec3f(.024,.034,.057)*(.27+.73*exposed);
    let sheen=smoothstep(-.12,.86,ray.y)*(.37+.71*f.fabric.y);
    var surface=(lit*1.09+sky*(.54+sheen))*(.74+.55*wash);
    if fine>0. {
        // Slate overlaps in staggered courses. Other roofs carry longer
        // standing-seam sheets, with a narrow highlight along each roll.
        let zinc=seed>.61;
        let size=select(vec2f(.291,.218),vec2f(.536,1.27),zinc);
        let course=run/size.y;
        let tile=vec2f(span/size.x+select(fract(floor(course)*.5),0.,zinc),course);
        let seam=(.5-abs(fract(tile)-.5))*size;
        let mineral=grain(floor(tile)+floor(seed*719.));
        let lap=facade_line(seam.y,.012,aa);
        let join=facade_line(seam.x,select(.007,.017,zinc),aa);
        let bevel=facade_line(select(seam.y-.021,seam.x-.022,zinc),.007,aa);
        let relief=(.783+.423*mineral)*(1.-.54*lap-.45*join+.46*bevel);
        surface*=mix(1.,relief,fine);
        surface+=sky*(.43+sheen)*bevel*fine;
    }
    let cap=min(6.*max(hip.x,hip.y),(1.-rise)*3.)*scale;
    let flashing=1.-smoothstep(.043-aa,.062+aa,cap);
    let metal=sky*(1.23+.74*wash+sheen)+lit*.78;
    return mix(surface,metal,flashing)+exposed*f.weather.y*vec3f(.19,.21,.29);
}
fn township(v:Varying,base:vec3f,n:vec3f,pixel:f32)->vec3f {
    var lit=evening(base,n);
    let dims=v.params.xy;
    let seed=v.params.z;
    if dims.y<0. {
        let view=normalize(v.p-f.eye_time.xyz);
        let gloss=reflect(view,n);
        let sky=vec3f(.29,.37,.71)*pow(saturate(gloss.y),2.);
        let edge=pow(1.-saturate(abs(dot(n,view))),2.7);
        let lacquer=pow(saturate(dot(gloss,normalize(vec3f(.15,.56,.8)))),34.);
        let key=pow(f.lamps.rgb,vec3f(2.2))*(1.-f.air.x*.87);
        var pool=saturate(seed);
        var brush=v.local.xz*6.7+v.local.y*vec2f(2.1,3.7);
        var lip=0.;
        if dims.x>0. {
            let station=seed+v.local.z*dims.x;
            let gap=station-round(station/dims.y)*dims.y;
            pool=1./(1.+.44*gap*gap);
            brush=vec2f(station*4.3,v.local.x*13.2+v.local.y*6.4);
            lip=smoothstep(.39,.496,min(abs(v.local.x),abs(v.local.y)));
        }
        let patina=.78+.36*fibres(brush);
        let highlight=(.069+.75*edge+lacquer+lip*.46)*key*(.33+.67*pool);
        return (lit+base*(sky+highlight)+highlight*.097)*patina;
    }
    if dims.y>0. && abs(v.local.y)<max(abs(v.local.x),abs(v.local.z)) {
        let bay=v.uv*dims;
        let side=abs(v.local.x)>abs(v.local.z);
        let shop=!side && bay.y<1. && dims.x>2.;
        let p=(fract(bay)-.5)*vec2f(1.78,2.84);
        let width=.355+.074*seed;
        let arched=seed>.36;
        let bound=bay_cut(p,width,arched,shop);
        let aa=clamp(pixel*.62,.001,.28);
        let nearby=1.-smoothstep(.055,.18,pixel);
        let opening=1.-smoothstep(-aa,aa,bound);

        var pane=vec3f(0.);
        if opening>0. {
            pane=office(v,base,n,pixel)*(.66+.34*smoothstep(.0,.077,-bound));
            if opening==1. {return pane;}
        }
        // Rain drags soot from the drip course. The lower courses hold
        // moisture; the stone directly under projecting work stays darker.
        let stains=fibres(bay*vec2f(5.9,1.7)+seed*23.);
        let under=1.-smoothstep(.04,.53,1.42-p.y);
        let damp=1.-smoothstep(.08,.37,bay.y+.09*stains);
        let sill=select(.876,.997,shop);
        let reach=select(width+.209,.772,shop);
        let sill_x=abs(p.x)-reach;
        let sill_y=p.y+sill;
        let drip=(1.-smoothstep(.01,.12+aa,abs(sill_x+.053)))*smoothstep(.05,.21,-sill_y);
        let shade=(1.-smoothstep(.02,.23,sill_x))*(1.-smoothstep(.06,.37,-sill_y))*smoothstep(.04,.072,-sill_y);
        lit*=(.82+.37*stains)*(1.-.47*under-.26*damp-.39*shade-.25*drip*nearby);

        var trim=evening(mix(vec3f(.718,.514,.354),base,.17),n);
        if nearby>0. {
            // Eight courses per storey. Wide rustication at street level,
            // fine joints above it, with a chipped lit edge on each bed.
            let row=floor(8.*bay.y);
            let block=vec2f(bay.x*2.+fract(.5*row),8.*bay.y);
            let gaps=(.5-abs(fract(block)-.5))*vec2f(.89,.355);
            let cut=select(.005,.011,bay.y<1.);
            let grit=(fibres(bay*vec2f(47.,71.)+seed*53.)-.5)*(1.-smoothstep(.014,.052,pixel));
            let fleck=(grain(floor(bay*vec2f(185.,297.)))-.5)*(1.-smoothstep(.002,.009,pixel));
            trim*=1.+.21*grit+.14*fleck;
            let bed=facade_line(min(gaps.x,gaps.y),cut,aa);
            let lip=facade_line(.355*fract(-block.y)-cut-.009,.008,aa);
            let stone=grain(floor(block)+floor(seed*991.));
            let graininess=.905+.19*stone+.26*grit+.21*fleck;
            lit*=mix(1.,graininess*(1.-.47*bed+.35*lip),nearby);

            if !arched && !shop {
                // Painted louvres in a rebated timber frame.
                let slat=vec2f(abs(p.x)-width-.251,p.y);
                let edge=max(abs(slat.x)-.137,abs(slat.y)-.79);
                let shutter=1.-smoothstep(-aa,aa,edge);
                let recess=(1.-smoothstep(-.043-aa,-.043+aa,edge))*smoothstep(.025,.04,abs(slat.y));
                let blades=cos(slat.y*88.)*(1.-smoothstep(.017,.047,pixel));
                let wood=evening(mix(vec3f(.061,.12,.15),base,.22),n);
                let wear=.97+.32*grit+.67*facade_line(edge+.012,.009,aa);
                let slats=wood*wear*mix(1.,.58+.31*blades,recess);
                lit=mix(lit,slats,shutter*nearby);
            }
        }

        // Projecting limestone, with a narrow shadow between the two
        // mouldings. A wider key locks the crown of a round-headed arch.
        let outer=select(.133,.075,shop);
        let distance_to_trim=bound-outer;
        lit*=.53+.47*smoothstep(.0,.095+aa,distance_to_trim);
        let surround=1.-smoothstep(-aa,aa,distance_to_trim);
        let bead=facade_line(bound-.092,.012,aa);
        let cove=facade_line(bound-.063,.014,aa);
        let reveal=1.-smoothstep(.009-aa,.044+aa,bound);
        let rim=clamp(.8*(p.y-.27)+.53*p.x,-.63,.65);
        let raised=trim*(.91+.65*bead-.36*cove-.62*reveal)*(.86+.29*stains+rim*.28);
        lit=mix(lit,raised,surround);
        if !shop {
            let crown=select(.807,.42+width,arched);
            let key=max(abs(p.x)-select(width+.175,.094+.18*(p.y-crown),arched),
                abs(p.y-crown-.103)-.082);
            let wedge=(1.-smoothstep(-aa,aa,key))*nearby;
            let bevel=.84+.29*smoothstep(.056,.13,p.y-crown)+.38*facade_line(key+.015,.008,aa);
            lit=mix(lit,trim*bevel,wedge);
            let ledge=max(sill_x,abs(sill_y)-.069);
            let course=1.-smoothstep(-aa,aa,ledge);
            let step_face=.62+.51*smoothstep(-.037-aa,-.017+aa,sill_y);
            let drip_edge=facade_line(sill_y-.049,.016,aa);
            let snow=vec3f(.29,.32,.41)*f.weather.y*drip_edge;
            lit=mix(lit,trim*(step_face+.76*drip_edge)+snow,course);
        }
        // The lit room catches the underside of the arch and the sill.
        let unit=grain(bay_id(v,floor(bay),side));
        let occupied=unit>.52 || shop;
        let lamps=pow(f.lamps.rgb,vec3f(2.2));
        let tint=select(lamps,vec3f(.25,.59,.89),unit>.927 && !shop);
        let spill=(1.-smoothstep(.01,.19+aa,bound))*(.028+.065*abs(p.y));
        lit+=(lamps*.104*exp(-1.88*bay.y)+tint*select(0.,spill,occupied))*(1.-.91*f.air.x);
        return mix(lit,pane,opening);
    } else if dims.x>0. && dims.y==0. {
        lit=slate_roof(v,lit,n,pixel);
    }
    return lit;
}
fn masonry(p:vec2f,base:vec3f,n:vec3f,pixel:f32)->vec3f{
    var tile=p*vec2f(1.22,2.6);
    tile.x+=floor(tile.y)*.5;
    let dx=abs(fract(tile)-.5);
    let joint=min((.5-dx.x)*.82,(.5-dx.y)*.38);
    let aa=max(.001,pixel*.41);
    let bond=smoothstep(.004-aa,.012+aa,joint);
    let bevel=bond*(1.-smoothstep(.012,.024+aa,joint));
    let fleck=fibres(p*43.);
    let marbling=fibres(p*3.3+grain(floor(tile))*.97);
    let variance=.54+.24*grain(floor(tile))+.36*marbling+.26*fleck;
    let patina=variance*(.28+.72*bond)+.32*bevel;
    return evening(base,n)*mix(patina,.92,smoothstep(.042,.21,pixel));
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
    let path=(1.-smoothstep(5.69,6.85,v.uv.x+.31*turf))*smoothstep(.24,.99,v.uv.x)*smoothstep(0.,.2,v.params.x);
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
    let stand=(.66+.44*hummock)*(1.-.5*bare);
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
    let open=bare*(1.-.75*(blades+bunches)*smoothstep(.7,1.4,tone));
    let grass=mix(root,mix(green,soil*(1.-.38*damp),open),moss);
    let ground=mix(grass,vec3f(.54,.52,.68),frost);
    // Only displace the visible soil. A horizontal height-field
    // derivative rotates the normal in proportion to its up component.
    slope=(slope+open*moss*gravel_slope)*(1.-.6*frost)*max(0.,vertical);
    let normal=normalize(n-(east*slope.x+south*slope.y)*(1.-path));

    let sand=vec3f(.59,.42,.32);
    let earth=evening(mix(ground*1.3,ground,frost),normal);
    let lamp=max(0.,v.uv.y);
    let trim=(1.-smoothstep(.048,.113+pixel,abs(v.uv.x-1.11)))*path;
    let bounce=mix(.13,.47,path)+trim*.19;
    let lamp_light=pow(f.lamps.rgb,vec3f(2.2))*(1.-.96*f.air.x)*lamp*(bounce+.093*detail);
    var lit=mix(earth,masonry(xz,sand,n,pixel),path*.88);
    lit+=trim*vec3f(.109,.084,.05);
    let contact=clamp(v.uv.y,-1.,0.);
    lit=lit*(1.+.64*contact)*(1.-wet*.26)+lamp_light;
    return Land(lit,mix(ground*(1.+.4*contact),base,path),normal);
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
    let slope=fade*(swell.xy+short*f.flow.y*(1.+water.z*.5)/sqrt(w*w+(1.-w)*(1.-w))+.18*ripple);
    let normal=normalize(bendNormal(vec3f(-slope.x,1.,-slope.y),v.intrinsic));
    let ray=reflect(-view,normal);
    let incident=saturate(dot(normal,view));
    let fresnel=.046+.88*pow(1.-incident,4.02)+min(.067,wakePower*.43);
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
    let transmittance=riverBed(v,normal,n,view,base,depth,pixel,visibility,tide);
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
    let auric=vec3f(1.,.69,.49);
    let sparkle=(auric*spec+vec3f(1.,.91,.83)*hot*facets*(10.+31.*facets))*
        saturate(f.moon.w*52.)*visibility*smoothstep(-.01,.13,nl)*(.13+.87*f.air.x);
    let lights=pow(f.lamps.rgb,vec3f(2.2))*max(v.uv.y,0.)*.025;
    var lamps=vec3f(0.);
    if f.scene.z<.5 && pixel<.26 {
        lamps=quayLights(v,normal,view,n,pixel)*(1.-smoothstep(.14,.26,pixel));
    }
    let caustic=vec3f(.42,.58,.66)*(.08*foam+.64*froth+water.z*water.z*.58*smoothstep(.5,1.41,-swellPeak.w))*(.43+capillary);
    let sheen=mix(transmittance,image,min(1.,fresnel))*(1.-.42*shore);
    return sheen+lamps+sparkle+lights+caustic;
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
    let pitch=v.params.y;
    let gap=p.y-round(p.y/pitch)*pitch;
    let across=vec2f(1.56)+vec2f(p.x,-p.x);
    let falloff=1./(1.+.37*(across*across+gap*gap));
    let pool=dot(falloff,falloff);
    let lamp=pow(f.lamps.rgb,vec3f(2.2))*(1.-.94*f.air.x);
    let wet=fibres(p*vec2f(9.3,2.16));
    // Intersect the reflected viewing ray with the height of the glass.
    // Clamp to the five real lamp pairs so the approaches have no ghosts.
    let ray=p-v.uv;
    let delta=vec2f(abs(ray.x)-1.56,ray.y-clamp(round(ray.y/pitch),-2.,2.)*pitch);
    let streak=exp(-dot(delta*delta,vec2f(3.3,.61)));
    let eye=normalize(f.eye_time.xyz-v.p);
    let edge=pow(1.-saturate(dot(eye,n)),3.);
    let polished=(.14+.86*wet*wet)*(1.-smoothstep(.04,.18,pixel));
    let shine=streak*lamp*(.66+.64*edge)+edge*vec3f(.043,.068,.114);
    return evening(albedo,n)+albedo*lamp*pool*.84+polished*shine;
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
    let luster=dome(reflect(-eye,n))*(.035+.21*rim)*light;
    let reflected=vec3f(.31,.062,.19)*smoothstep(.48,1.,abs(p.x))*(.42+.58*whorl);
    return evening(base,n)*light+luster+reflected*.51;
}

// Air settles in the valley. A thin even haze reaches every height, a denser
// layer lies over the water, and banks of mist drift across the river plain.
fn valley_air(v:Varying,lit:vec3f,delta:vec3f,d:f32)->vec3f {
    let haze=(f.air.y*(.30+.70*f.air.y)+.04)*(1.-.45*f.air.x);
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
    let ray=delta/max(d,.001);
    let through=exp(-vec3f(.86,1.,1.24)*depth);
    return lit*through+air_light(ray)*f.sky_tint.rgb*(1.-through);
}
// Which slopes carry forest. outskirts.rs plants the trees on the skyline by
// the same rule.
fn woods(p:vec2f,h:f32)->f32 {
    let n=.55*fibres(p*.0113+12.)+.30*fibres(p*.034+5.)+.15*fibres(p*.11+71.);
    let edge=.66-.34*f.foothills.w;
    let line=h+40.*(fibres(p*.021+33.)-.5);
    return smoothstep(edge-.018,edge+.018,n)*smoothstep(1.5,3.5,h)*(1.-smoothstep(58.,84.,line));
}
// Follow the view ray down through a stand of conifers. The plot is the square
// of the ground plane: angles are kept, and trees shrink with their distance
// from the hotel, so that a few hundred metres of hillside read as miles.
// Returns cover, the side of the crown, height on the tree and its own tint.
fn canopy(p:vec2f,grade:vec2f,view:vec3f,pixel:f32,stand:f32)->vec4f {
    let r=length(p);
    let turn=p/r;
    let scale=r/504.;               // plots in a metre
    let o=vec2f(p.x*p.x-p.y*p.y,2.*p.x*p.y)/1008.;
    let level=max(.02,length(view.xz));
    let back=-view.xz/level;        // from the ground towards the eye
    let e=vec2f(turn.x*back.x-turn.y*back.y,turn.x*back.y+turn.y*back.x);
    let climb=max(.07,-view.y/level-dot(grade,back));
    let aa=clamp(pixel*scale*.6,.02,.6);
    var s=min(8.,2.3/climb);
    var cell=floor(o+e*s);
    let ahead=-e;
    let inv=1./max(abs(ahead),vec2f(.0001));
    var next=select(o+e*s-cell,1.-(o+e*s)+cell,ahead>=vec2f(0.))*inv;
    var clear=1.;
    var seen=vec3f(0.);
    for(var i=0;i<11;i++) {
        let seed=grain(cell+.5);
        if seed<stand {
            let more=fract(vec3f(seed)*vec3f(317.7,911.3,533.9)/max(stand,.05));
            let axis=cell+.22+.56*more.xy-o;
            let at=dot(axis,e);
            let off=e.x*axis.y-e.y*axis.x;
            let tall=1.25+1.05*more.z;
            let up=climb*at/tall;
            // Tiers of branches step in towards the leader.
            let tier=1.-.24*fract(up*5.+seed*9.);
            let reach=(.52+.12*more.x)*(1.-up)*tier;
            let hit=smoothstep(aa,-aa,abs(off)-reach)*step(-.03,up)*step(up,1.);
            seen+=clear*hit*vec3f(off/max(reach,.03),up,more.y);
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
    let above=overhead()*mix(5.4,3.,f.air.x);
    let turned=saturate(.42-.58*dot(n.xz,normalize(view.xz)));
    let back=heavens(normalize(vec3f(-view.x,.10,-view.z)))*turned*(1.-.75*f.air.x);
    return (above*(.45+.75*n.y)+back*.85)*(1.9-.9*f.air.x);
}
// Pasture, forest, rock and lanes beyond the last walkable street.
fn country_light(v:Varying,base:vec3f,n:vec3f,pixel:f32,delta:vec3f,d:f32)->vec3f {
    let p=v.intrinsic.xz;
    let h=v.intrinsic.y-f.channel.z;
    let view=delta/max(d,.001);
    let r=length(p);
    let size=140./max(140.,r);      // the same perspective as the trees
    let broad=fibres(p*.021+40.);
    let patchy=fibres(p*.083/size+3.);
    let fine=mix(.5,fibres(p*.61/size),1.-smoothstep(.5,1.6,pixel/size));
    let steep=1.-n.y;

    // Hay meadows in strips of different ages, divided by lanes.
    let field=mat2x2f(.88,.47,-.47,.88)*p*vec2f(.030,.052)/size+1.3*vec2f(broad,patchy);
    let strip=grain(floor(field));
    let hay=mix(vec3f(.040,.064,.019),vec3f(.118,.112,.040),.55*strip+.45*patchy);
    let pasture=mix(hay,base,.25)*(.62+.5*fine);
    let lane=smoothstep(.016,.006,abs(broad-.5))*smoothstep(.45,.2,steep);
    let strata=fibres(vec2f(v.intrinsic.y*.62/size+2.*patchy,.02*(p.x+p.y)));
    // Ribs and chimneys run down the rock, too fine for the mesh.
    // Most faces in view fall towards the town, so its bearing runs across them.
    let turn=p/max(r,1.);
    let across=140.*atan2(p.x,select(-p.y,1.,r<1.));
    let rib=(fibres(vec2f(across*.23,v.intrinsic.y*.03/size))-.5)+.6*(fibres(vec2f(across*.61,v.intrinsic.y*.09/size+9.))-.5)
        *(1.-smoothstep(1.,3.,pixel/size));
    let stone=mix(vec3f(.070,.066,.070),vec3f(.215,.200,.185),.45*strata+.30*fine+.5*rib+.12);
    let crag=smoothstep(.20,.36,steep+.16*(strata-.5)+.0016*max(0.,h-46.));
    var ground=mix(mix(pasture,vec3f(.17,.145,.115),.5*lane),stone,crag);
    var normal=normalize(n+vec3f(patchy-.5,0.,fine-.5)*.30+vec3f(-turn.y,0.,turn.x)*rib*2.3*crag
        +vec3f(0.,(strata-.5)*.9*crag,0.));

    let wood=woods(p,h)*smoothstep(.38,.26,steep)*(1.-lane);
    var shade=1.;
    if wood>0. {
        let grade=-n.xz/max(.2,n.y);
        let tree=canopy(p,grade,view,pixel,.86*wood);
        let right=normalize(vec3f(-view.z,0.,view.x));
        let toward=normalize(vec3f(-view.x,0.,-view.z));
        let crown=normalize(-right*tree.x*.85+toward*.55+vec3f(0.,.42,0.));
        let green=mix(vec3f(.012,.026,.019),vec3f(.034,.052,.026),tree.z)*(.45+1.05*tree.y);
        // Under one pixel the trees become the average of the same stand.
        let lod=smoothstep(.55,1.3,pixel*r/504.);
        let cover=mix(tree.w,.93*wood,lod);
        shade=mix(1.,.34,wood);
        ground=mix(ground*shade,mix(green,vec3f(.016,.028,.017),lod),cover);
        normal=normalize(mix(normal,mix(crown,normal,lod),cover));
    }
    // Snow on the highest crests.
    let snow=smoothstep(104.,128.,h+44.*(patchy-.5)-70.*steep+f.weather.y*110.);
    ground=mix(ground,vec3f(.66,.73,.84),snow);

    let sky=v.params.y;
    let key=key_colour()*min(v.params.z,sunlit(v.p,n))*max(0.,dot(normal,f.moon.xyz));
    return ground*(country_sky(normal,view)*sky*sky+key*1.25)*f.sky_tint.rgb;
}
// The fringe of trees that outskirts.rs plants on each crest, in the light and
// colours of the forest below it.
fn spruce_light(v:Varying,n:vec3f,view:vec3f)->vec3f {
    let green=mix(vec3f(.012,.026,.019),vec3f(.034,.052,.026),v.params.z)*(.45+1.05*v.uv.y);
    let key=key_colour()*(.35+.65*max(0.,dot(n,f.moon.xyz)));
    return green*(country_sky(n,view)+key)*f.sky_tint.rgb;
}

fn vista_light(v:Varying,style:u32,base:vec3f,n:vec3f,pixel:f32,screen_uv:vec2f,metric:mat2x2f)->vec3f {
    let delta=v.p-f.eye_time.xyz;
    let d=length(delta);
    if style==37u && v.params.y==5. {
        return valley_air(v,spruce_light(v,n,delta/max(d,.001)),delta,d);
    }
    var lit=vec3f(0.);
    var albedo=base;
    var relief=n;
    switch style {
        case 95u: {lit=redwood(v,base,n,pixel);}
        case 33u: {lit=township(v,base,n,pixel);}
        case 61u: {lit=office(v,base,n,pixel);}
        case 35u: {
            let land=land_light(v,base,n,pixel);
            lit=land.lit;
            // Daylight below has to see the same grass and earth.
            albedo=land.albedo;
            relief=land.normal;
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
                let gold=min(base.b,max(0.,base.g-base.r));
                let hue=base*vec3f(.96,.78,.82)+vec3f(.65,.08,-.53)*gold*fresh;
                let tuft_light=.27*tuft+.32*needle+.59*detail;
                let mottling=.24+1.68*tuft_light*tuft_light;
                let leaves=hue*mottling*(.62+.35*tips+.04*sun);
                albedo=mix(leaves,vec3f(.61,.67,.78),frost);
                let through=pow(saturate(dot(normalize(delta),f.moon.xyz)),4.);
                let scatter=(.18+.67*through)*(.28+.72*edge)*(.29+.71*tips)+.096*(1.-sun)*tips;
                lit=evening(albedo,n)*(.64+.42*tips+.34*detail)
                    +albedo*vec3f(1.46,1.,.58)*scatter;
            }
        }
        case 38u: {
            if v.params.y==0. {
                let planar=select(v.p.xy,v.p.zy,abs(n.x)>.5);
                let paving=select(planar,v.p.xz,abs(n.y)>.5);
                lit=masonry(paving,base,n,pixel);
            } else if v.local.y<0. {
                lit=masonry(v.uv,base,n,pixel*abs(v.local.y));
            } else {
                let footprint=pixel*v.local.y;
                albedo=bridge_finish(v,base,footprint);
                lit=bridge_light(v,albedo,n,footprint);
            }
        }
        case 60u: {
            let view=normalize(delta);
            let r=reflect(view,n);
            let sheen=pow(1.-saturate(abs(dot(view,n))),3.);
            let spec=pow(saturate(dot(r,f.moon.xyz)),mix(120.,12.,v.params.x));
            let metal=v.params.y;
            let glass=dome(r)*mix(vec3f(1.),base,.72*metal);
            let diffuse=evening(base,n)*(.9+.22*fibres(v.p.xz+v.p.y));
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
    let day=f.air.x;
    if style!=36u {
        if style==39u {lit*=1.-day*.93;}
        else {
            let terrain=style==35u;
            let sky=select(1.,v.params.y,terrain);
            let visible=min(sunlit(v.p,n),select(1.,v.params.z,terrain));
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
            let shine=select(sun,sun*.16,style==33u && v.params.y>0. && max(lit.r,lit.b)<.037);
            lit+=day*(indirect*shine*vec3f(1.18,1.12,1.)+vec3f(.008,.015,.023));
            lit*=mix(vec3f(1.),f.sky_tint.rgb,.73);
        }
    }
    let extent=max(abs(v.intrinsic.x),abs(v.intrinsic.z));
    let plain=smoothstep(96.,150.,extent);
    if style==35u && plain>0. {lit=mix(lit,country_light(v,base,n,pixel,delta,d),plain);}
    let fogged=valley_air(v,lit,delta,d);
    // The rim of the mesh lies on the valley floor behind the last hills. The
    // tail of a folded map can pass directly over the origin, even when it is
    // beyond the last tile.
    let folded=smoothstep(.001,.012,abs(f.bend.z));
    let far=mix(smoothstep(610.,690.,extent),smoothstep(105.,151.,extent),folded);
    if far<=0. {return fogged;}
    return mix(fogged,beyond(normalize(delta)),far);
}
