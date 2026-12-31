// The town after dark. Every face is charted in metres by town_chart() below,
// so a dormer, a side wall and a five-bay front share one size of brick, bar and slate.
// Lamps, moon and sky light the carved normal. Pigment and normal also serve daylight.
struct Town { lit:vec3f, albedo:vec3f, normal:vec3f }
// Return this straight after a discard. Metal drops the fronts behind the hole
// when the rest of the program runs on for a fragment that is already dead.
const NOTHING=Town(vec3f(0.),vec3f(0.),vec3f(0.,1.,0.));

// Runs in the vertex stage. Walls get the width of the face and the height of
// one storey, roofs their two plan lengths and everything else a flat chart.
// A thin slab is a front hung on another building and returns a negative width.
struct Chart { uv:vec2f, span:f32, tall:f32 }
fn town_chart(pos:vec3f,normal:vec3f,uv:vec2f,finish:vec4f,c0:vec3f,c1:vec3f,c2:vec3f)->Chart {
    let size=vec3f(length(c0),length(c1),length(c2));
    let end=abs(normal.x)>abs(normal.z);
    let wide=select(size.x,size.z,end);
    if finish.w==61. || finish.y>0. {
        if fract(finish.y)>.25 {return Chart(uv,6.2831853*size.x,size.y/floor(finish.y));}
        let deep=select(size.z,size.x,end);
        return Chart(uv,select(wide,-wide,deep<.5),size.y/max(1.,floor(finish.y)));
    }
    let along=select(pos.x*size.x,-pos.z*size.z,end);
    if finish.y==0. && finish.x>=1. && finish.x<1.5 {
        let run=length(vec2f(size.y,select(.47*size.z,.228*size.x,end)));
        return Chart(vec2f(along,(pos.y+.5)*run),size.x,size.z);
    }
    let flat=abs(normal.y)>.65 && abs(normal.y)>max(abs(normal.x),abs(normal.z));
    return Chart(vec2f(select(along,pos.x*size.x,flat),select((pos.y+.5)*size.y,pos.z*size.z,flat)),
        select(wide,size.x,flat),select(size.y,size.z,flat));
}

fn gas_hue()->vec3f {
    let c=pow(max(f.lamps.rgb,vec3f(0.)),vec3f(2.2));
    return mix(c,vec3f(dot(c,vec3f(.4,.5,.1))),.18);
}
// Colour of the lamplight on this fragment: every lantern and shop sign adds
// its own. Set by street_lamps(), read wherever a surface is lit.
var<private> lamp_hue:vec3f;
const LAMP_REACH=196.;
// Half the length of a neon sign, in metres.
const TUBE=.8;
fn lamp_colour(packed:f32)->vec3f {
    let c=vec3f((vec3u(u32(abs(packed)))>>vec3u(16u,8u,0u))&vec3u(255u))/255.;
    return mix(c*c,vec3f(dot(c*c,vec3f(.4,.5,.1))),.18);
}
fn brightest(c:vec3f)->f32 {return max(c.r,max(c.g,c.b));}
// The street lanterns within reach, and those of a road that a dream lays
// through the town. field is their irradiance as one vector: its length is the
// light on a surface that faces the source, so a relief normal can be lit from
// the actual side without visiting the lamps again.
// shine is the lanterns mirrored in a wet or polished surface. A low lamp
// draws a rough one out into a streak towards the eye.
struct Lamps { field:vec3f, shine:vec3f }
fn street_lamps(v:Varying,n:vec3f,eye:vec3f,rough:f32,metal:f32,polished:bool)->Lamps {
    let p=v.intrinsic;
    lamp_hue=gas_hue();
    if any(abs(p.xz)>vec2f(127.9)) || f.air.x>.99 {return Lamps(vec3f(0.),vec3f(0.));}
    let q=vec2u((p.xz+128.)*.25);
    let tile=(q.y*64u+q.x)*8u;
    let nv=max(.02,dot(n,eye));
    var sum=vec3f(0.);
    var hue=vec3f(0.);
    var shine=vec3f(0.);
    let last=select(32u,48u,f.boulevard[0].w>0.);
    for(var slot=0u;slot<last;slot++) {
        var at=vec3f(0.);
        var c=lamp_hue;
        var tube=0.;
        if slot<32u {
            // The near lamps come first. A negative one only reaches the river.
            let j=u32(max(0.,quay.bins[tile+slot/4u][slot%4u]));
            if j==0u {slot=31u;continue;}
            let l=quay.lights[2u*j-2u];
            at=landmarkMotion(l.xyz,quay.lights[2u*j-1u],true);
            c=lamp_colour(l.w);
            tube=select(0.,TUBE,l.w<0.);
        } else {
            let lamp=f.boulevard[slot-32u];
            if lamp.w<=0. {break;}
            at=lamp.xyz;
        }
        // A neon sign lights what is near it from its nearest end.
        let low=clamp(p.y-at.y,-tube,tube);
        let to=at+vec3f(0.,low,0.)-p;
        let r2=dot(to,to);
        if r2>=LAMP_REACH {continue;}
        let reach=1.-r2/LAMP_REACH;
        c*=reach*reach/(.8+r2);
        sum+=to*(brightest(c)*inverseSqrt(max(r2,1e-6)));
        hue+=c;
        if !polished {continue;}
        // It is mirrored over its whole length: take the point that the
        // reflected sightline passes closest.
        if tube>0. {
            let r=reflect(-eye,n);
            let d=bendPoint(at)-v.p;
            let along=bendDirection(vec3f(0.,1.,0.),at);
            let rise=dot(r,along);
            at.y+=clamp((rise*dot(d,r)-dot(d,along))/max(.05,1.-rise*rise),-tube,tube);
        }
        let ray=bendPoint(at)-v.p;
        let d2=max(.02,dot(ray,ray));
        let li=ray*inverseSqrt(d2);
        let nl=dot(n,li);
        if nl<=0. {continue;}
        let hv=li+eye;
        let h=hv*inverseSqrt(max(1e-8,dot(hv,hv)));
        // The lantern is a hand wide: spread the lobe by what it subtends.
        let a=rough+.055*inverseSqrt(d2);
        let a2=a*a;
        let nh=saturate(dot(n,h));
        let t=nh*nh*(a2-1.)+1.;
        let shade=.5/(nl*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(nl*nl*(1.-a2)+a2));
        let fresnel=metal+(1.-metal)*pow(1.-saturate(dot(h,li)),5.);
        shine+=min(c*(a2/(3.1416*t*t)*shade*fresnel*nl*36.),vec3f(5.));
    }
    lamp_hue=hue/max(brightest(hue),1.e-6);
    return Lamps(bendDirection(sum,p),shine);
}
fn lantern_field(v:Varying)->vec3f {
    return street_lamps(v,vec3f(0.),vec3f(0.),1.,0.,false).field;
}
// Light arriving on a unit normal. Sky is deep blue overhead and paler in the
// quarter of the moon. Streets without a lamp keep only that.
fn town_light(field:vec3f,n:vec3f,up:vec3f,visible:f32,open:f32)->vec3f {
    let day=f.air.x;
    let lift=.5+.5*dot(n,up);
    let quarter=.5+.5*dot(n,normalize(vec3f(f.moon.x,.2,f.moon.z)));
    let moon=saturate(dot(n,f.moon.xyz))*visible;
    let sky=mix(vec3f(.009,.011,.022),vec3f(.062,.096,.195),lift*lift)+vec3f(.022,.019,.034)*quarter*quarter;
    let night=sky*open+vec3f(.40,.56,.86)*moon*saturate(f.moon.w*55.);
    let lamps=lamp_hue*(saturate(dot(n,field))+.10*length(field))*8.6;
    if day<=0. {return night+lamps;}
    // Cool sky shadow fill above, warm sunlit stone bounce from below, and
    // true solar colour so golden hour and noon both carve crisp relief.
    let cool_sky=mix(vec3f(.14,.21,.36),vec3f(.26,.42,.72),lift)*open;
    let street_bounce=vec3f(.26,.22,.17)*(1.-lift)*(.40+.60*open)+vec3f(.18,.15,.11)*quarter*quarter*open;
    let noon=cool_sky+street_bounce+key_colour()*1.08*moon;
    return mix(night,noon,day)+lamps*(1.-day)*(1.-day);
}
// Tilt the normal by a height in metres. Screen derivatives already filter
// it, so callers only have to round their steps over one pixel.
fn carve(n:vec3f,dx:vec3f,dy:vec3f,hx:f32,hy:f32,limit:f32)->vec3f {
    let a=cross(dy,n);
    let b=cross(n,dx);
    let det=dot(dx,a);
    let grad=(a*hx+b*hy)*sign(det)/max(abs(det),1.e-10);
    return normalize(n-grad*min(1.,limit/max(length(grad),.0001)));
}
// Box-filter a narrow line, including when it occupies less than one pixel.
fn facade_line(d:f32,r:f32,aa:f32)->f32 {
    return saturate(min(2.*r,r+aa-abs(d))/(2.*aa));
}
// One inside the edge, falling to zero across the arris.
fn proud(d:f32,aa:f32)->f32 {return 1.-smoothstep(-.014-aa,aa,d);}
fn boxed(q:vec2f,half:vec2f)->f32 {return max(abs(q.x)-half.x,abs(q.y)-half.y);}
// The grain of stone, plaster and mortar, p in metres. It has two scales and
// is turned off the courses, or it would show its own grid up close.
fn gritty(p:vec2f,pixel:f32)->f32 {
    let far=smoothstep(.010,.040,pixel);
    if far>=1. {return .5;}
    let q=mat2x2f(.82,.57,-.57,.82)*p;
    let near=1.-smoothstep(.003,.010,pixel);
    return mix(mix(fibres(q*37.),fibres(q.yx*121.),.5*near),.5,far);
}

// Preserve the original room IDs across edits, reflections and level of detail.
fn bay_id(v:Varying,cell:vec2f,side:bool)->vec2f {
    let face=select(v.local.z,v.local.x,side);
    return cell+v.params.z*vec2f(198.,46.)+select(3.2,88.4,side)+sign(face)*31.;
}

// What the panes mirror: the same skyline as the landscape, once per fragment.
fn window_sky(r:vec3f)->vec3f {
    let az=atan2(r.x,-r.z)*.159154943+.5+f.clouds.z;
    let height=clamp((r.y/max(.032,f.sky_tint.w)+.32)/1.48,.001,.499);
    let ridge=ridge_sample(vec2f(az,height));
    let glow=exp(-1.9*distance(r,f.moon.xyz))*saturate(f.moon.w*55.);
    let night=mix(vec3f(.165,.108,.190),vec3f(.045,.065,.160),smoothstep(0.,.38,r.y))+vec3f(.30,.24,.32)*glow;
    let flat=smoothstep(-.024,.023,r.y);
    let open=mix(flat,ridge.a,smoothstep(0.,.034,f.sky_tint.w));
    if f.air.x>0. {
        let day_sky=heavens(normalize(vec3f(r.x,max(.015,r.y),r.z)))*.95+key_colour()*.25*glow;
        let sky=mix(night,day_sky,f.air.x);
        let street=mix(vec3f(.030,.029,.052),vec3f(.16,.20,.26),f.air.x);
        return mix(street,sky,open);
    }
    let sky=mix(night,vec3f(.52,.72,.96),f.air.x);
    return mix(mix(vec3f(.030,.029,.052),vec3f(.20,.26,.34),f.air.x),sky,open);
}

// A room, traced from the pane. q is where the sightline crosses the glass, in
// metres from the middle of the room, and s its run per metre of depth.
// kind: 0 home, 1 café, 2 books, 3 bakery, 4 flowers, 5 shut for the night.
struct Room { colour:vec3f, mean:vec3f }
fn room_light(q:vec2f,s:vec2f,half:f32,base_y:f32,head_y:f32,id:vec2f,kind:u32,pixel:f32)->Room {
    let day=f.air.x;
    let a=grain(id);
    let b=grain(id+7.72);
    let c=grain(id+vec2f(67.4,5.3));
    let e=grain(id+vec2f(13.1,41.7));
    let dye=clamp(pow(max(f.lamps.rgb,vec3f(0.)),vec3f(2.2))/vec3f(1.,.45,.112),vec3f(0.),vec3f(2.6));
    let shop=kind>0u;
    // Candle to cold kitchen tube, most of it tungsten.
    var hue=mix(vec3f(1.,.53,.23),vec3f(1.,.70,.42),smoothstep(.0,.55,b));
    hue=mix(hue,vec3f(.94,.90,.80),smoothstep(.72,.97,b));
    if shop {hue=mix(vec3f(1.,.70,.42),vec3f(1.,.83,.62),b);}
    let screen=!shop && a>.80 && a<.86;
    if screen {
        let beat=fibres(vec2f(f.eye_time.w*2.3+id.x*3.1,id.y));
        let cut=grain(vec2f(floor(f.eye_time.w*.61+id.x),id.y));
        hue=mix(vec3f(.30,.48,1.),vec3f(.62,.58,.88),cut)*(.45+.75*beat);
    }
    hue*=dye;
    let awake=select(a>.52,kind<5u,shop);
    var level=select(.18+1.05*c*c*c+.42*smoothstep(.93,1.,c),.36+.30*c,shop);
    let day_off=select(1.-.93*day,1.-smoothstep(.25,.82,day),day>0.);
    level=select(level,.34,screen)*day_off;
    let depth=select(3.1+1.3*e,4.6,shop);
    let still=.012+.020*c;

    let ahead=select(vec2f(-1.),vec2f(1.),s>=vec2f(0.));
    let run=(vec2f(ahead.x*half,select(base_y,head_y,s.y>0.))-q)/select(s,ahead*.0001,abs(s)<vec2f(.0001));
    let t=min(depth,min(run.x,run.y));
    let hit=q+s*t;
    let across=run.x<min(run.y,depth);
    let level_face=run.y<min(run.x,depth);
    let depth_face=!across && !level_face;
    // One lamp: a pendant, a standard lamp in a corner or a light by the window.
    let place=select(select(vec3f((b-.5)*1.1*half,head_y-.62,depth*.48),
        vec3f(sign(b-.5)*.62*half,base_y+1.42,depth*.70),e>.42),
        vec3f(sign(c-.5)*.80*half,base_y+1.25,.62),e>.82);
    // Shops hang a row of them, a pace and a half apart.
    let lamp=select(place,vec3f((floor(hit.x/2.3)+.5)*2.3,head_y-.62,1.7),shop);
    let to=lamp-vec3f(hit,t);
    let r2=dot(to,to);
    let facing=select(select(-to.z,-ahead.x*to.x,across),-ahead.y*to.y,level_face);
    let cosine=max(0.,facing)*inverseSqrt(max(r2,1e-6));
    var glow=select(.11,.05,shop)+1.55*cosine/(.55+r2);

    var paper=mix(vec3f(.62,.52,.38),vec3f(.38,.42,.34),smoothstep(.2,.7,e));
    paper=mix(paper,vec3f(.42,.17,.13),step(.84,e));
    let fine=1.-smoothstep(.022,.075,pixel);
    let wall_x=select(hit.x,t,across);
    var skin=paper;
    if level_face {
        let boards=.8+.2*step(.06,fract(hit.x*6.+.5))*fine+.1*b;
        skin=vec3f(.23,.115,.055)*boards;
        if kind==1u || kind==3u {
            // Chequered tiles, worn to a mean before they can alias.
            let tile=floor(vec2f(hit.x,t)*3.1);
            skin=mix(vec3f(.27,.25,.22),mix(vec3f(.045),vec3f(.56,.52,.44),abs(fract(.5*(tile.x+tile.y))*2.)),fine);
        }
        if s.y>0. {skin=vec3f(.68,.63,.55);}
        glow=select(glow,glow+.10,s.y>0.);
    } else if fine>0. {
        let aa=clamp(pixel*.62,.001,.2);
        let stripe=1.+.09*sin(wall_x*21.)*fine;
        let dado=smoothstep(-aa,aa,hit.y-base_y-.92);
        let crown=1.-smoothstep(-aa,aa,head_y-.13-hit.y);
        skin=mix(paper*.48,paper*stripe,dado);
        skin=mix(skin,vec3f(.66,.60,.50),max(crown,.7*facade_line(hit.y-base_y-.92,.025,aa)));
        if depth_face && !shop {
            // Something hangs or stands against the far wall in every home.
            let side_x=hit.x-(c-.5)*half;
            if b<.38 {
                let frame=boxed(vec2f(side_x,hit.y-base_y-1.62),vec2f(.31+.2*a,.25+.12*c));
                let gilt=proud(frame,aa)-proud(frame+.055,aa);
                skin=mix(skin,vec3f(.055,.050,.045)+.10*c,proud(frame,aa));
                skin=mix(skin,vec3f(.58,.38,.14),gilt);
            } else if b<.62 {
                let shelf=boxed(vec2f(side_x,hit.y-base_y-1.05),vec2f(.64,1.05));
                let row=(hit.y-base_y)*3.05;
                let book=vec2f(floor(side_x*24.),floor(row));
                let spine=mix(vec3f(.30,.075,.045),vec3f(.08,.12,.13),grain(book+id))*(.5+grain(book));
                let gap=step(fract(row),.62+.3*grain(book+9.));
                skin=mix(skin,mix(vec3f(.030,.020,.013),spine,gap*fine),proud(shelf,aa));
            } else if b<.82 {
                let door=boxed(vec2f(side_x,hit.y-base_y-1.04),vec2f(.43,1.04));
                let panels=boxed(vec2f(abs(side_x)-.19,abs(hit.y-base_y-1.05)-.46),vec2f(.125,.34));
                skin=mix(skin,vec3f(.50,.45,.36)*(1.-.35*facade_line(panels,.016,aa)),proud(door,aa));
            }
        } else if shop && depth_face {
            // Shelves the length of the shop, dressed for the trade.
            let row=(hit.y-base_y)*2.7;
            let item=vec2f(floor(hit.x*select(17.,6.5,kind==3u)),floor(row));
            let r=grain(item+id*3.);
            let stock=select(select(vec3f(.42,.22,.09)*(.6+.6*r),mix(vec3f(.28,.07,.05),vec3f(.07,.15,.13),r),kind==2u),
                mix(vec3f(.05,.16,.07),vec3f(.46,.13,.20),step(.7,r)),kind==4u);
            let filled=step(fract(row),.40+.45*r)*step(.12,fract(row))*step(row,6.);
            skin=mix(skin*.55,stock,filled*fine);
        }
    }
    var colour=skin*glow;
    let mean=vec3f(.20,.17,.135);

    if fine>0. {
        let aa=clamp(pixel*.6,.0008,.12);
        // A piece of furniture stands between the far wall and the glass.
        let z=select(depth*.55,1.35,shop);
        let o=q+s*z;
        let seen=step(z,t)*fine;
        if !shop && seen>0. {
            let x=o.x-(a*7.-floor(a*7.)-.5)*half;
            let y=o.y-base_y;
            let couch=min(boxed(vec2f(x,y-.36),vec2f(.78,.24)),boxed(vec2f(x,y-.66),vec2f(.72,.24)));
            let table=min(boxed(vec2f(x,y-.74),vec2f(.62,.028)),boxed(vec2f(abs(x)-.54,y-.37),vec2f(.025,.37)));
            let chair=min(boxed(vec2f(x-.95,y-.72),vec2f(.21,.26)),boxed(vec2f(abs(x-.95)-.18,y-.3),vec2f(.018,.3)));
            let stick=select(couch,min(table,chair),c>.5);
            colour=mix(colour,mix(vec3f(.055,.022,.018),vec3f(.035,.042,.038),b)*(.4+glow),proud(stick,aa)*seen);
        }
        if kind==1u && seen>0. {
            // Round tables, bentwood backs and a few late guests.
            let g=vec2f(o.x+id.x*.7,o.y-base_y);
            let seat=floor(g.x/.92);
            let x=(fract(g.x/.92)-.5)*.92;
            let r=grain(vec2f(seat,id.y+4.));
            let top=min(boxed(vec2f(x,g.y-.75),vec2f(.29,.018)),boxed(vec2f(x,g.y-.38),vec2f(.02,.38)));
            let sway=.02*sin(f.eye_time.w*(.5+r)+r*31.);
            // Shoulders slope to the neck, one hand is at the glass.
            let at=vec2f(x-.25+.6*sway,g.y);
            let coat=.045+(.075+.05*smoothstep(.62,.93,g.y))*(1.-smoothstep(.93,1.07,g.y));
            let torso=max(abs(at.x)-coat,max(.50-g.y,g.y-1.13));
            let arm=min(capsule(at,vec2f(-.12,.93),vec2f(-.17,.74),.040),capsule(at,vec2f(-.17,.74),vec2f(-.30,.83),.030));
            let body=select(1.,min(torso,arm),r>.42);
            let head=select(1.,length(vec2f(at.x+.4*sway+.015,(g.y-1.21)*.80))-.082,r>.42);
            let hair=max(head-.010,max(.080-length(vec2f(at.x+.4*sway+.055,(g.y-1.165)*.80)),1.15-g.y));
            let cloth=mix(vec3f(.026,.021,.022),mix(vec3f(.075,.014,.014),vec3f(.022,.030,.045),step(.72,r)),step(.56,r));
            colour=mix(colour,cloth*(.5+2.*glow),proud(body,aa)*seen);
            colour=mix(colour,vec3f(.23,.13,.085)*(.3+1.1*glow),proud(head,aa)*seen);
            colour=mix(colour,vec3f(.020,.013,.010)*(.5+2.*glow),proud(hair,aa)*seen);
            colour=mix(colour,vec3f(.030,.022,.019)*(.5+2.*glow),proud(top,aa)*seen);
            let candle=vec2f(x+.08,g.y-.83);
            colour+=seen*vec3f(1.,.52,.17)*exp(-1100.*dot(candle,candle)/(1.+900.*aa*aa))/(1.+900.*aa*aa)*2.4;
        }
        if kind>1u && kind<5u {
            // Goods on a step right behind the glass, lit from above.
            let g=q+s*.30-vec2f(0.,base_y+.34);
            let pitch=select(.25,.19,kind==2u);
            let slot=floor(g.x/pitch);
            let x=(fract(g.x/pitch)-.5)*pitch;
            let r=grain(vec2f(slot,id.x));
            let w=grain(vec2f(slot,id.x+8.));
            var form=1.;
            var dye_in=vec3f(0.);
            if kind==2u {
                form=boxed(vec2f(x,g.y-.13-.03*r),vec2f(.075,.13+.03*r));
                dye_in=mix(mix(vec3f(.42,.07,.05),vec3f(.06,.17,.24),step(.4,w)),vec3f(.62,.52,.33),step(.75,w))*(.7+.5*r);
                dye_in=mix(dye_in,vec3f(.75,.66,.46),proud(boxed(vec2f(x,g.y-.17),vec2f(.045,.018)),aa));
            } else if kind==3u {
                // Round loaves and long ones, slashed, floured and partly sold.
                let upper=g.y>.22;
                let tier=select(g.y,g.y-.245,upper);
                let bake=grain(vec2f(slot,id.x+select(17.,29.,upper)));
                let lying=vec2f((x-.02*(bake-.5))/mix(.062,.092,bake),(tier-.004)/mix(.115,.066,bake));
                form=select((length(lying)-1.)*.07,1.,bake>.84 || tier<0.);
                let slash=facade_line(fract(x*mix(9.,23.,bake)+tier*5.)-.5,.10,aa*20.)*(1.-smoothstep(.35,.75,abs(lying.x)))*step(.35,lying.y);
                dye_in=mix(vec3f(.20,.075,.022),vec3f(.46,.22,.075),smoothstep(.1,.95,lying.y)*(.45+.55*w));
                dye_in=mix(dye_in,vec3f(.62,.44,.24),.65*slash)*(.86+.28*fibres(g*83.));
                let tray=boxed(vec2f(x,g.y-.235),vec2f(.2,.010));
                dye_in=select(dye_in,vec3f(.17,.13,.09),tray<form);
                form=min(form,tray);
            } else {
                let head=length(vec2f(x*.9,g.y-.30-.10*r))-.095-.045*(fibres(g*31.)-.5)*fine;
                form=min(head,boxed(vec2f(x,g.y-.085),vec2f(.050-.1*(.085-g.y)*.2,.085)));
                let bloom=mix(mix(vec3f(.62,.10,.16),vec3f(.72,.56,.20),step(.36,w)),vec3f(.66,.60,.62),step(.72,w));
                dye_in=select(vec3f(.20,.24,.26),mix(vec3f(.06,.15,.04),bloom,step(.42,fibres(g*47.+slot))),head<.03);
            }
            let shelf=proud(g.y,aa);
            colour=mix(colour,dye_in*(.42+1.5*smoothstep(-.1,.5,g.y)),proud(form,aa)*step(0.,g.y)*fine);
            colour=mix(colour,vec3f(.10,.055,.030)*(.5+2.*smoothstep(-.10,0.,g.y)),shelf*fine);
        }
        // The lamp itself: a paper cone, a globe or a glass bell on its flex.
        var l=q+s*lamp.z-lamp.xy;
        if shop {l.x=(fract((q.x+s.x*lamp.z)/2.3)-.5)*2.3;}
        let shown=step(lamp.z,t)*fine*select(0.,1.,awake && !screen);
        if shown>0. {
            let size=select(.15,.105,shop);
            let shade=max(abs(l.x)-size+.38*l.y,abs(l.y)-size*.62);
            let globe=length(l)-size*.72;
            let form=select(shade,globe,e<.20 || kind==1u);
            let flex=facade_line(l.x,.005,aa)*step(size*.5,l.y)*step(e,.42);
            colour*=1.-.8*flex*shown;
            colour=mix(colour,vec3f(1.7,1.55,1.35)*(1.-.35*saturate(l.y/size)),proud(form,aa)*shown);
            colour+=shown*.20*exp(-9.*dot(l,l));
        }
    }
    colour=mix(mean*(.45+glow),colour,fine);
    if awake || screen {return Room(colour*hue*level*5.2,mean*hue*level*5.2);}
    // An empty room still has the door to the landing ajar, or the street.
    let ajar=hue*.030*step(.72,c);
    return Room(colour*(vec3f(.05,.07,.13)*still*8.+ajar),mean*(vec3f(.05,.07,.13)*still*8.+ajar));
}

// Glass, bars and whatever hangs behind them. q is metres on the pane.
struct Sash { half:f32, lo:f32, hi:f32, rise:f32 }
fn sash_edge(p:vec2f,o:Sash)->f32 {
    let r=(o.half*o.half+o.rise*o.rise)/(2.*o.rise);
    let crown=length(vec2f(p.x,max(0.,p.y-o.hi+r)))-r;
    return max(max(abs(p.x)-o.half,o.lo-p.y),crown);
}

// Wrought iron seen face on: a top rail, bars and one scroll in every panel.
// The pattern doubles its pitch before it can alias.
fn ironwork(q:vec2f,high:f32,seed:f32,pixel:f32)->f32 {
    let step_up=exp2(floor(max(0.,log2(max(pixel,.0001)*8.5/.118))));
    let pitch=.118*step_up;
    let aa=max(.0009,pixel*.62);
    let r=max(.0072*step_up,pixel*.42);
    let x=(fract(q.x/pitch)-.5)*pitch;
    var iron=facade_line(x,r,aa)*step(0.,q.y)*step(q.y,high);
    let rails=min(min(abs(q.y-high)-.021,abs(q.y-.055)-.012),abs(q.y-high+.13)-.009);
    iron=max(iron,1.-smoothstep(-aa,aa,rails));
    if step_up<1.5 {
        let wide=pitch*3.;
        let u=vec2f((fract(q.x/wide)-.5)*wide,q.y-.46*high);
        let ring=abs(length(u*vec2f(1.,.62))-.098)-.0078;
        let eye=abs(length(vec2f(abs(u.x)-.052,abs(u.y)-.205))-.043)-.0064;
        let bud=length(u*vec2f(1.7,1.))-.030;
        let form=select(min(ring,eye),min(bud,eye),seed>.5);
        iron=max(iron,1.-smoothstep(-aa,aa,form));
    }
    return iron;
}

fn facade(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let rows=floor(v.params.y);
    let turret=fract(v.params.y)>.25;
    let applied=v.tint.a<0.;
    let span=abs(v.tint.a);
    let tall=v.satin;
    let seed=v.params.z;
    let manner=u32(seed*4.999);
    let side=!turret && abs(v.local.x)>abs(v.local.z);
    // Zero has no street side. A quarter faces +Z, a half faces -Z.
    let street=fract(v.params.x);
    let front=turret || applied || (!side && street>0. && (street<.4)==(v.local.z>0.));
    let cols=select(floor(v.params.x),max(1.,round(span/2.05)),side && !applied);
    let pitch=vec2f(span/cols,tall);
    let bay=v.uv*vec2f(cols,rows);
    let cell=min(floor(bay),vec2f(cols,rows)-1.);
    let p=(bay-cell-.5)*pitch;
    let id=bay_id(v,cell,side);
    let unit=grain(id);
    let whim=grain(id+vec2f(5.1,77.3));
    let house=vec2f(floor(seed*7919.),sign(v.local.x+v.local.z)*3.+select(0.,11.,side));

    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let lateral=cross(up,n);
    let tangent=lateral*inverseSqrt(max(.00001,dot(lateral,lateral)));
    let rise_axis=cross(n,tangent);
    let view=normalize(v.p-f.eye_time.xyz);
    let cosine=saturate(-dot(view,n));
    let slope=vec2f(dot(view,tangent),dot(view,rise_axis))/max(.09,cosine);
    // Lit panes are far brighter than the wall. A pixel that nears the width of
    // a bar needs a wider edge, or a slow step turns it on and off.
    let far=smoothstep(.045,.105,pixel);
    let aa=clamp(pixel*mix(.62,1.05,far),.0011,.28);
    let nearby=1.-smoothstep(.055,.17,pixel);

    let attic=tall<2.2;
    let rooflight=attic && dot(n,up)>.35;
    let ground=cell.y<.5 && !attic && !applied;
    let shop=front && ground && cols>2. && !turret;
    let noble=front && cell.y==1. && rows>2. && !attic && !applied;
    let crown_floor=cell.y>=rows-1. && rows>3. && !applied;

    // Party walls stay blind, with the odd stair or closet window.
    let party=grain(house+31.);
    var blind=false;
    if !front {
        blind=whim<select(.34,.90,side && party<.62) || (ground && whim<.6);
        if attic && !applied {blind=whim<.58;}
    }

    var o=Sash(.44,-.80,.86,.015);
    if manner==0u {o=Sash(.47,-.86,.90,.015);}
    if manner==1u {o=Sash(.42,-1.00,.92,.10);}
    if manner==2u {o=Sash(.40,-.84,.90,.40);}
    if manner==3u {o=Sash(.41,-.76,.80,.02);}
    if manner==4u {o=Sash(.45,-1.02,.84,.05);}
    if noble {o.lo=-1.24;o.hi+=.05;}
    if crown_floor {o.lo=max(o.lo,-.74);o.hi-=.12;}
    if !front && !attic {o=Sash(o.half*.88,-.60,o.hi-.06,min(o.rise,.1));}
    if attic {o=Sash(.5*pitch.x-.27,-.5*tall+.24,.5*tall-.17,select(.02,.5*pitch.x-.28,whim>.6 && !rooflight));}
    if shop {o=Sash(.376*pitch.x,-.948,.886,.012);}
    let bound=select(sash_edge(p,o),1.,blind);
    let opening=1.-smoothstep(-aa,aa,bound);

    // Distances in metres from the lines that organise the front.
    let edge=.5*span-abs((v.uv.x-.5)*span);
    let joint_x=.5*pitch.x-abs(p.x);
    let from_floor=p.y+.5*tall;
    let to_floor=.5*tall-p.y;
    let height=v.uv.y*rows*tall;
    let ashlar=manner==0u || manner==2u;
    let rustic=ground && !shop || (ground && ashlar);

    // Everything that stands proud of the wall, as one height in metres.
    var h=0.;
    let string_low=proud(from_floor-.105,aa)*step(.5,cell.y);
    let string_high=proud(to_floor-.066,aa)*step(cell.y,rows-1.5);
    let string_course=select(max(string_low,string_high),0.,attic || applied);
    h=max(h,.075*string_course+.022*proud(abs(to_floor-.02)-.028,aa)*string_course);
    let plinth=select(0.,proud(height-.46,aa),ground);
    h=max(h,.055*plinth);
    var pilaster=0.;
    if manner==2u && front && !ground && !attic {
        let d=joint_x-.145;
        let cap=proud(abs(to_floor-.20)-.085,aa);
        pilaster=max(proud(d,aa),cap*proud(d-.045,aa));
        h=max(h,.052*pilaster+.03*cap*pilaster-.018*proud(joint_x-.075,aa)*proud(abs(p.y)-.93,aa));
    }
    let surround_w=select(select(.125,.155,noble),.07,shop || attic);
    let surround=select(proud(bound-surround_w,aa),0.,blind || rooflight);
    h=max(h,(.050+.022*proud(abs(bound-surround_w+.022)-.020,aa)-.016*proud(abs(bound-.045)-.016,aa))*surround);
    // Sill, hood and pediment.
    let sill_d=max(abs(p.x)-o.half-surround_w-.045,abs(p.y-o.lo+.062)-.062);
    let sill=select(proud(sill_d,aa),0.,blind || shop || rooflight || attic);
    h=max(h,.115*sill);
    let hood_on=!blind && !shop && !attic && front && (noble || manner==0u || manner==4u);
    let crown_y=p.y-o.hi-surround_w-.055;
    var hood=0.;
    if hood_on {
        let wide=o.half+surround_w+.06;
        hood=proud(max(abs(p.x)-wide,abs(crown_y)-.050),aa);
        if noble && manner!=1u {
            // Gables and segments take turns along the principal floor.
            let bow=.23*(1.-(p.x*p.x)/(wide*wide));
            let gable=.25*(1.-abs(p.x)/wide);
            let line=crown_y-select(gable,bow,fract(cell.x*.5)<.25);
            hood=max(hood,proud(max(abs(p.x)-wide-.02,abs(line-.02)-.036),aa));
        }
        h=max(h,.13*hood);
    }
    let quoin_row=floor(height/.36);
    let quoin_w=select(.25,.42,fract(quoin_row*.5)<.25);
    var quoin=0.;
    if !attic && !turret && !applied && manner!=2u {
        quoin=proud(edge-quoin_w,aa)*smoothstep(.004,.020+aa,.18-abs(fract(height/.36)*.36-.18));
        h=max(h,.026*quoin);
    }
    // Channelled ashlar below, fine joints above, trowelled plaster elsewhere.
    let course=select(.355,.47,rustic);
    let row=floor(height/course);
    let block_w=select(.82,1.18,rustic);
    let along=(v.uv.x-.5)*span/block_w+fract(row*.5);
    let stone_id=vec2f(floor(along),row);
    let bed_y=(.5-abs(fract(height/course)-.5))*course;
    let bed_x=(.5-abs(fract(along)-.5))*block_w;
    let joint=min(bed_y,bed_x);
    let tone=grain(stone_id+house);
    let coursed=select(0.,1.,ashlar || rustic || plinth>.5);
    let cut=select(.0045,.020,rustic);
    let groove=coursed*(1.-smoothstep(cut*.4,cut+aa,joint));
    let wall=1.-max(max(surround,string_course),max(sill,max(hood,pilaster)));
    h-=groove*select(.004,.024,rustic)*wall;

    // Weather. Rain runs from every ledge, soot gathers where it cannot reach,
    // and damp climbs from the pavement.
    let grit=gritty(vec2f((v.uv.x-.5)*span,height)+house*.08,pixel);
    let cloud=fibres(vec2f((v.uv.x-.5)*span*.9,height*.62)+house*7.7);
    let wash=fibres(vec2f((v.uv.x-.5)*span*7.3+house.x,height*.45));
    let runs=smoothstep(.46,.86,wash)*mix(.5,fibres(vec2f((v.uv.x-.5)*span*19.,height*.8)+house),nearby);
    let under_string=exp(-max(0.,to_floor-.066)*3.1)*(1.-string_course);
    let under_sill=select(exp(-max(0.,o.lo-.12-p.y)*2.3)*(1.-smoothstep(.0,.16,abs(p.x)-o.half-.10))*step(p.y,o.lo-.10),0.,blind || shop || attic);
    let corner_run=under_sill*smoothstep(.12,.0,abs(abs(p.x)-o.half-.09));
    let damp=select(0.,exp(-height*2.2)*(.6+.8*cloud),ground);
    var pigment=base*(.80+.40*cloud);
    pigment*=mix(vec3f(1.),vec3f(.80+.40*tone),coursed*nearby*wall);
    pigment*=1.-.36*runs*(.35+.65*max(under_string,under_sill))-.30*corner_run;
    pigment*=1.-.26*under_string*(1.-.5*wash);
    pigment=mix(pigment,pigment*vec3f(.42,.50,.42),saturate(damp));
    pigment*=1.+.24*(grit-.5)*nearby;
    pigment*=1.-.55*groove*nearby;

    if !ashlar && !rustic && !attic && !applied {
        // Old render: soft trowel marks, newer patches and brick where it fell.
        let q=vec2f((v.uv.x-.5)*span,height);
        h+=.006*(fibres(q*2.7+house)-.5)*nearby+.0022*(grit-.5);
        let scar=fibres(q*.62+house*1.7)+.30*(fibres(q*3.7)-.5)+.16*(fibres(q*11.3)-.5)-.16*fract(seed*331.);
        let lost=smoothstep(.78,.79+aa*.7,scar)*wall*(1.-string_course);
        let mended=smoothstep(.72,.73+aa*.7,scar+.02)*(1.-lost)*wall;
        pigment=mix(pigment,pigment*1.22+vec3f(.02),.5*mended);
        if lost>0. {
            let brow=floor(q.y/.075);
            let bx=q.x/.23+fract(brow*.5);
            let clay=mix(vec3f(.21,.085,.050),vec3f(.33,.155,.090),grain(vec2f(floor(bx),brow)));
            let mortar=min((.5-abs(fract(bx)-.5))*.23,(.5-abs(fract(q.y/.075)-.5))*.075);
            let brick=mix(clay,vec3f(.30,.27,.22),(1.-smoothstep(.003,.007+aa,mortar))*nearby);
            pigment=mix(pigment,brick*(.7+.5*grit),lost);
            h-=lost*.017;
        }
        if manner==4u && front && !ground {
            // Glazed tile between granite dressings.
            let tile=q/.145;
            let k=abs(fract(tile)-.5);
            let motif=abs(length(k)-.36)-.055;
            let star=abs(k.x-k.y)-.045;
            let glaze=1.-smoothstep(-.02,.02+pixel*4.5,min(motif,star));
            let grout=1.-smoothstep(.006,.016+pixel*4.,(.5-max(k.x,k.y)));
            let cobalt=mix(pigment*vec3f(.52,.68,.96),pigment*vec3f(1.10,1.09,1.06),1.-glaze);
            pigment=mix(pigment,cobalt*(1.-.45*grout*nearby),wall*(1.-smoothstep(.03,.09,pixel)*.5));
        }
    }
    let dressing=max(max(surround,string_course),max(max(sill,hood),max(quoin,pilaster)));
    let granite=select(vec3f(.66,.54,.41),vec3f(.40,.39,.37),manner==4u);
    let trim=mix(granite,base,.30)*(.80+.34*cloud)*(1.+.22*(grit-.5)*nearby)*(1.-.24*runs);
    pigment=mix(pigment,trim,dressing);

    // Louvred shutters: folded back at their own angles, ajar or closed.
    var shutter=0.;
    var closed=0.;
    if (manner==1u || manner==3u) && !attic && !ground && !blind && !applied {
        let hand=step(0.,p.x);
        let mood=grain(id+vec2f(hand*17.,3.9));
        let shut_tight=mood>.86 && unit<.6;
        let lean=select(mix(.10,.42,mood),1.15,mood>.68 && mood<.86);
        let leaf_w=o.half*cos(lean);
        let q=select(vec2f((abs(p.x)-o.half-.035)/leaf_w,p.y),vec2f(abs(p.x)/o.half,p.y),shut_tight);
        let top=o.hi-select(0.,.5*o.rise,q.x>.3);
        let d=max(max((q.x-1.)*leaf_w,-q.x*leaf_w),max(q.y-top,o.lo+.01-q.y));
        let leaf=proud(d,aa);
        shutter=select(leaf,0.,shut_tight);
        closed=select(0.,leaf,shut_tight);
        let paint=mix(mix(vec3f(.045,.105,.115),vec3f(.052,.080,.047),step(.35,fract(seed*37.))),
            mix(vec3f(.15,.045,.030),vec3f(.24,.25,.24),step(.8,fract(seed*37.))),step(.62,fract(seed*37.)));
        let stile=min(min(q.x,1.-q.x)*leaf_w,min(top-q.y,q.y-o.lo))-.052;
        let rail=min(stile,abs(q.y-.5*(o.hi+o.lo))-.045);
        let slat=q.y/.048;
        let louvre=smoothstep(0.,.012+aa,rail);
        let blade=fract(slat);
        let fine=1.-smoothstep(.010,.030,pixel);
        let chalk=paint*(.72+.5*grit)*(.86+.28*cloud);
        let any_leaf=max(shutter,closed);
        pigment=mix(pigment,chalk*mix(1.,.62+.5*blade*fine,louvre),any_leaf);
        h=mix(h,.030+select(.0,.25*q.x*sin(lean)*o.half,!shut_tight)-.014*louvre*(1.-blade*fine),any_leaf);
    }

    // Lead down-pipe near one party line, with a bracket on every storey.
    let pipe_x=(v.uv.x-.5)*span-select(-1.,1.,fract(seed*61.)>.5)*(.5*span-.62*select(1.,.3,ashlar));
    var pipe=0.;
    if !attic && !turret && !applied && !shop && span>3. && grain(house+3.)>.25 {
        let collar=proud(abs(from_floor-.62)-.030,aa);
        let r=.047+.012*collar;
        pipe=proud(abs(pipe_x)-r,aa);
        h=max(h,(.045+sqrt(max(0.,r*r-pipe_x*pipe_x)))*pipe);
        pigment=mix(pigment,vec3f(.105,.112,.118)*(.7+.6*wash),pipe);
    }
    // Creeper on a few walls: a mass near the corner that thins as it climbs.
    var leafy=0.;
    if !attic && !applied && fract(seed*173.)>.74 && !shop {
        let q=vec2f((v.uv.x-.5)*span,height);
        let climb=edge*.55+height*.16-1.35*fibres(q*vec2f(.9,.55)+house)-.55*fibres(q*3.1);
        let ragged=climb+.22*(fibres(q*11.)-.5)*nearby;
        leafy=(1.-smoothstep(-.03,.03+aa,ragged))*step(.03,bound+.06*fibres(q*5.));
        let leaf=fibres(q*vec2f(21.,17.)+3.);
        let green=mix(vec3f(.016,.040,.018),vec3f(.060,.105,.034),leaf)*(.6+.8*fibres(q*5.3));
        pigment=mix(pigment,mix(green,vec3f(.028,.055,.024),1.-nearby),leafy);
        h=mix(h,.10+.07*leaf*nearby,leafy);
    }

    let dx=dpdx(v.p);
    let dy=dpdy(v.p);
    let keep=1.-smoothstep(.035,.13,pixel);
    let relief=carve(n,dx,dy,dpdx(h)*keep,dpdy(h)*keep,1.35);

    // Lamps throw the shadow of a ledge upwards, the sky throws it down.
    let source=vec3f(dot(field,tangent),dot(field,rise_axis),max(.0001,dot(field,n)));
    let climb=clamp(-source.y/source.z,-3.,3.);
    let above=from_floor-.105;
    let cast_up=select(0.,(1.-smoothstep(.55,1.05,above/max(.02,.10*climb)))*step(0.,above),climb>0. && cell.y>.5 && !attic);
    let sill_up=select(0.,(1.-smoothstep(.4,1.,(p.y-o.lo)/max(.02,.12*climb)))*(1.-smoothstep(-.02,.05,sill_d)),climb>0. && !blind);
    let hood_up=select(0.,(1.-smoothstep(.4,1.,(crown_y-.05)/max(.02,.14*climb)))*step(.05,crown_y)
        *(1.-smoothstep(0.,.05,abs(p.x)-o.half-surround_w-.06)),climb>0. && hood_on);
    let lamp_shade=(1.-.72*max(cast_up,max(sill_up,hood_up))*(1.-dressing));
    let eave=select(0.,exp(-max(0.,rows*tall-height)*1.5),cell.y>=rows-1. && !attic);
    let nook=1.-.55*saturate(1.-max(0.,bound-surround_w)*9.)*(1.-surround)*select(1.,0.,blind);
    let open=(1.-.52*under_string)*(1.-.60*eave)*nook*(1.-.35*under_sill);
    var lit=pigment*town_light(field*lamp_shade,relief,up,visible,open);

    // Lit rooms warm the stone round them.
    let grouped=vec2f(floor((cell.x+floor(3.*grain(vec2f(cell.y,house.x))))*.5),cell.y);
    let suite=select(bay_id(v,grouped,side)+19.,id,attic || applied || turret);
    var result=Town(lit,pigment,relief);
    if opening<=0. && closed<=0. && !noble {return result;}

    // Step back through the reveal to the plane of the glass.
    let inset=select(select(.17,.055,shop),.035,attic);
    let q=p+slope*inset;
    let inner=sash_edge(q,o);
    var kind=0u;
    if shop {kind=1u+u32(4.999*fract(seed*41.7));}
    // Two windows often share one room.
    let twin=!shop && !attic && !applied && !turret && fract(suite.x*3.7)>.3;
    let first=grouped.x*2.-floor(3.*grain(vec2f(cell.y,house.x)));
    let shift=select(0.,(cell.x-first-.5)*pitch.x,twin);
    let half_room=select(.5*pitch.x,pitch.x,twin)-.06;
    let address=select(id,suite,twin);
    let floor_y=select(-.5*tall+.07,-1.02,shop);
    var room=Room(vec3f(0.),vec3f(0.));
    if attic {
        room=room_light(q-vec2f(0.,-.12),slope,.95,-1.05,1.05,id,0u,pixel);
    } else if shop {
        room=room_light(q+vec2f((cell.x-.5*cols)*pitch.x,0.),slope,.5*span,floor_y,1.18,vec2f(floor(seed*733.),4.),kind,pixel);
    } else {
        room=room_light(q+vec2f(shift,0.),slope,half_room,floor_y,.5*tall-.10,address,0u,pixel);
    }

    // The window dressing belongs to the pane, not to the room.
    let drape=grain(id+vec2f(3.7,9.1));
    let fine=1.-smoothstep(.014,.050,pixel);
    if !shop && !rooflight {
        let c=q+slope*.075;
        // Each side is drawn as far as somebody left it. Some are held back by
        // a band at the sill, some hang on one side only, and a net on a rod
        // covers just the lower half.
        let pull=vec2f(grain(id+vec2f(11.,2.)),grain(id+vec2f(23.,5.)));
        let left_side=c.x<0.;
        let knot=(c.y-o.lo-.95)/.42;
        let band=step(.5,fract(drape*23.))*exp(-knot*knot);
        let shut=o.half*(1.05-.95*select(pull.y,pull.x,left_side));
        let parted=mix(shut,o.half*.86,band*.85);
        let gather=(o.half-parted)/o.half;
        let fold=.80+.22*sin(c.x*mix(74.,44.,gather)+3.*sin(c.y*2.1+drape*9.))*fine;
        let dye=fract(drape*5.);
        let cloth=mix(mix(mix(vec3f(.62,.54,.42),vec3f(.40,.10,.075),step(.52,dye)),vec3f(.13,.20,.17),step(.70,dye)),vec3f(.50,.52,.46),step(.82,dye));
        let hung=step(.24,select(fract(drape*31.),fract(drape*43.),left_side));
        let drawn=smoothstep(parted-aa,parted+aa+.012,abs(c.x))*hung;
        let rod=mix(o.lo,o.hi,.52);
        let cafe=step(.68,drape)*step(drape,.80);
        let net=cafe*(1.-smoothstep(rod-aa,rod+aa,c.y));
        let sheer=max(.62*step(.26,drape)*step(drape,.60),.78*net);
        let blind_y=mix(o.lo,o.hi,fract(drape*17.));
        let roller=select(0.,smoothstep(blind_y-aa,blind_y+aa,c.y),drape>.80);
        // Light through the cloth from the room, and light from the street on
        // the side we see. The second is all a dark window has.
        let back=dot(room.mean,vec3f(.35,.5,.15))*vec3f(1.)*.35+room.mean*.75;
        room.colour=town_window_walker(room.colour,room.mean,q,slope,o.half,o.lo,id,aa,pixel,front);
        let outside=town_light(field,n,up,visible,.55)*.62;
        let fabric=cloth*fold*(back*1.7+outside);
        var dressed=mix(room.colour,room.mean*vec3f(1.,.98,.92)*(1.05+.22*(fold-.8)*3.),sheer);
        dressed+=sheer*vec3f(.58,.57,.54)*fold*outside;
        dressed=mix(dressed,fabric,drawn*step(drape,.68));
        dressed=mix(dressed,vec3f(.09,.06,.03),cafe*facade_line(c.y-rod,.008,aa)*fine);
        dressed=mix(dressed,(room.mean*vec3f(1.16,1.02,.82)+vec3f(.55,.50,.40)*outside)*(1.-.35*fract(c.y*9.)*fine*step(.92,drape)),roller*.92);
        room.colour=dressed;
        // Now and then somebody stands at the window.
        if front && whim>.955 && unit>.5 && fine>0. {
            let m=q+slope*.42+vec2f((unit-.75)*.5*o.half+.02*sin(f.eye_time.w*.43+unit*40.),0.);
            let base_y=o.lo-.25;
            let head=length((m-vec2f(.015*sin(f.eye_time.w*.31),base_y+1.38))*vec2f(1.12,1.))-.105;
            let body=length(vec2f(m.x*1.02,max(0.,abs(m.y-base_y-.62)-.42)))-.21;
            let neck=boxed(m-vec2f(0.,base_y+1.2),vec2f(.045,.1));
            room.colour=mix(room.colour,room.colour*.10+room.mean*.05,proud(min(head,min(body,neck)),aa*1.4)*fine);
        }
    }

    // Each leaf hangs a little differently, so the skyline breaks across them.
    let leaf_id=id+vec2f(step(0.,q.x)*3.,floor((q.y-o.lo)/.62));
    let bend=(vec2f(grain(leaf_id+61.),grain(leaf_id+83.))-.5)*vec2f(.055,.042)
        +(vec2f(fibres(q*3.1+leaf_id),fibres(q*2.7-leaf_id))-.5)*.030*nearby;
    var r=reflect(view,normalize(n+tangent*bend.x+rise_axis*bend.y));
    let rain=f.fabric.y*nearby*(fibres(q*vec2f(58.,5.)+vec2f(seed*17.,f.eye_time.w*.67))-.5);
    r.y+=.05*rain;
    let image=window_sky(r);
    let fresnel=.11+.80*pow(saturate(1.-cosine),4.);
    let moonlit=pow(saturate(dot(r,f.moon.xyz)),420.)*saturate(f.moon.w*52.)*visible;
    var pane=room.colour*(1.-fresnel)+image*fresnel*2.1+vec3f(1.6,1.45,1.2)*moonlit;
    if pixel<.05 {pane+=min(street_lamps(v,normalize(n+tangent*bend.x*.6+rise_axis*bend.y*.6),-view,.006,.05,true).shine,vec3f(1.7));}

    // Joinery. Bars go dark against a lit room and pick up the lamps from outside.
    let m=q;
    var bar=max(facade_line(inner+.028,.034,aa),0.);
    if shop {
        bar=max(bar,facade_line(m.y-.42,.024,aa));
        bar=max(bar,facade_line(abs(m.x)-.36*o.half,.016,aa)*step(.42,m.y));
    } else if rooflight {
        bar=max(bar,facade_line(m.x,.022,aa));
    } else {
        bar=max(bar,facade_line(m.x,.034,aa));
        let transom=select(o.hi-.44,o.hi-o.rise,manner==2u);
        if !attic {bar=max(bar,facade_line(m.y-transom,.030,aa));}
        let panes=select(3.,2.,manner==4u || attic);
        let ladder=(fract((m.y-o.lo)/(transom-o.lo)*panes)-.5)*(transom-o.lo)/panes;
        let glazing=.5*(transom-o.lo)/panes-abs(ladder);
        if manner!=0u {bar=max(bar,facade_line(glazing,.011,aa)*step(m.y,transom));}
        if manner==2u {
            let fan=m-vec2f(0.,transom);
            bar=max(bar,facade_line(abs(fan.x)*.707-fan.y*.707,.010,aa)*step(0.,fan.y));
        }
        if noble || manner==4u {
            // French windows have a solid kicking panel.
            let kick=proud(m.y-o.lo-.34,aa);
            bar=max(bar,kick*(.93+.07*facade_line(abs(m.x)-.5*o.half,.10,aa)));
        }
    }
    if shop && kind==5u {
        // A shop that has closed pulls down its iron blind.
        let slat=fract(q.y/.082);
        let ribs=mix(1.,.55+.75*slat,1.-smoothstep(.012,.045,pixel));
        let rust=smoothstep(.62,.9,fibres(vec2f(q.x*2.3+seed*50.,q.y*.9)));
        let iron=mix(vec3f(.115,.125,.120),vec3f(.17,.080,.042),.6*rust)*ribs*(.8+.35*cloud);
        pane=iron*town_light(field,normalize(n+rise_axis*(slat-.5)*.9),up,visible,.6);
    }
    // Too thin to draw, the bars dim the whole pane by the share they cover.
    bar=mix(bar,select(.27,.12,shop),far);
    let joinery=select(mix(vec3f(.46,.43,.37),vec3f(.16,.17,.16),step(.55,fract(seed*23.))),vec3f(.045,.050,.046),shop || rooflight);
    let timber=joinery*(.8+.3*grit)*town_light(field,n,up,visible,.55);
    pane=mix(pane,timber,bar);
    pane*=.62+.38*smoothstep(0.,.13,-inner);

    // Between the wall and the glass: the reveal, lit by both.
    let top_side=q.y>o.hi-o.rise && abs(q.x)<o.half+.02;
    let wall_side=abs(q.x)>o.half && !top_side;
    let jamb_n=select(select(rise_axis,-rise_axis,top_side),-sign(q.x)*tangent,wall_side);
    let jamb=trim*(town_light(field,normalize(jamb_n+n*.12),up,visible,.45)+room.mean*.55);
    let reveal=mix(pane,jamb,smoothstep(-aa,aa,inner));
    if closed>0. {
        // A closed leaf leaks the room through its slats.
        let blades=facade_line((fract(q.y/.048)-.5)*.048+.012,.005,aa)*fine;
        lit=lit+room.mean*(.05+.45*blades)*step(.05,abs(p.x))*closed;
        result.lit=mix(lit,reveal,opening*(1.-closed));
    } else {
        result.lit=mix(lit+room.mean*.05*exp(-max(0.,bound)*7.)*(1.-shutter),reveal,opening);
    }
    result.albedo=mix(pigment,vec3f(.03),opening*(1.-closed));

    // Iron guards stand proud of the sill, in front of glass and frame alike.
    let railed=!shop && !attic && !blind && !applied && !turret && (noble || ((manner==0u || manner==4u) && front && !ground));
    if railed {
        let g=p-slope*.085;
        let reach=o.half+.055;
        let high=select(.62,.96,noble || manner==4u);
        let box=max(abs(g.x)-reach,abs(g.y-o.lo-.5*high-.03)-.5*high-.02);
        if box<aa {
            var iron=ironwork(vec2f(g.x+.059,g.y-o.lo-.03),high,fract(seed*83.),pixel);
            iron=max(iron,1.-smoothstep(-aa,aa,abs(abs(g.x)-reach)-.012))*(1.-smoothstep(-aa,aa,box));
            let metal=vec3f(.030,.031,.034);
            let shine=metal*town_light(field,normalize(n+rise_axis*.35),up,visible,1.)*2.4+vec3f(.004,.005,.009);
            result.lit=mix(result.lit,shine,iron);
            result.albedo=mix(result.albedo,metal,iron);
        }
    }
    return result;
}

// An open floor of desks: panels in the ceiling, a column here and there and
// screens that nobody switched off. q and s are those of room_light().
fn office_light(q:vec2f,s:vec2f,base_y:f32,head_y:f32,id:vec2f,pixel:f32)->vec3f {
    let a=grain(id+5.);
    let b=grain(id+23.);
    let aa=clamp(pixel*.62,.001,.2);
    let fine=1.-smoothstep(.03,.11,pixel);
    let depth=5.+3.5*b;
    let above=s.y>0.;
    let run=(select(base_y,head_y,above)-q.y)/select(s.y,select(-.0001,.0001,above),abs(s.y)<.0001);
    let t=min(run,depth);
    let hit=q+s*t;
    // The far end of the floor is lit by fewer panels.
    let glow=.45+.55/(1.+.05*t*t);
    var colour=vec3f(0.);
    if t<depth && above {
        let g=(fract(vec2f(hit.x/1.5,t/1.9))-.5)*vec2f(1.5,1.9);
        colour=vec3f(.30)+2.5*mix(.126,proud(boxed(g,vec2f(.15,.60)),aa*(1.+.3*t)),fine);
    } else if t<depth {
        colour=vec3f(.060,.056,.060)*(.8+.4*step(.5,fract(hit.x*.5)))*fine+vec3f(.056)*(1.-fine);
    } else {
        let h=hit.y-base_y;
        colour=mix(vec3f(.26,.235,.21),vec3f(.17,.21,.225),step(.5,a))*(.55+.20*h);
        let x=(fract(hit.x/3.1+b)-.5)*3.1;
        let kind=grain(vec2f(floor(hit.x/3.1+b),id.y));
        let board=boxed(vec2f(x,h-1.55),vec2f(.85,.48));
        let door=boxed(vec2f(x,h-1.05),vec2f(.46,1.05));
        colour=mix(colour,vec3f(.42),proud(board,aa)*step(.62,kind)*fine);
        colour=mix(colour,vec3f(.085,.055,.035),proud(door,aa)*step(kind,.34)*fine);
    }
    colour*=glow;
    if fine<=0. {return colour;}
    let post=q.x+s.x*2.3;
    colour=mix(colour,vec3f(.20,.195,.19),facade_line((fract(post/6.2+a)-.5)*6.2,.17,aa)*step(2.3,t)*fine);
    for(var k=0;k<2;k++) {
        let z=3.6-2.5*f32(k);
        if t<z {continue;}
        let o=q+s*z;
        let y=o.y-base_y;
        let u=o.x/1.75+f32(k)*.37+a;
        let r=grain(vec2f(floor(u)+f32(k)*31.,id.x+id.y));
        let x=(fract(u)-.5)*1.75;
        let desk=min(boxed(vec2f(x,y-.73),vec2f(.74,.022)),boxed(vec2f(abs(x)-.66,y-.36),vec2f(.02,.36)));
        let chair=length(max(abs(vec2f(x+.1,y-.74))-vec2f(.13,.24),vec2f(0.)))-.07;
        colour=mix(colour,vec3f(.045,.042,.045),proud(min(desk,chair),aa)*fine);
        let screen=proud(boxed(vec2f(x-.32,y-1.0),vec2f(.27,.165)),aa)*fine;
        colour=mix(colour,select(vec3f(.018),vec3f(.24,.36,.55)*(.7+.6*fibres(vec2f(x,y)*19.+r*7.)),r>.55),screen);
        if r<.10 {
            let leaf=length(vec2f(x*1.2,y-1.15))-.30-.16*(fibres(o*13.)-.5);
            colour=mix(colour,vec3f(.035,.075,.028),proud(leaf,aa)*fine);
        } else if r>.93 {
            let sway=.03*sin(f.eye_time.w*(.3+r)+r*40.);
            let trunk=max(abs(vec2f(x+.45+.5*sway,y-1.02))-vec2f(.13-.10*abs(y-1.02),.30),vec2f(0.));
            let legs=boxed(vec2f(abs(x+.45)-.09,y-.40),vec2f(.07,.40));
            let body=min(min(length(vec2f((x+.45+sway)*1.15,y-1.60))-.10,length(trunk)-.09),legs);
            colour=mix(colour,vec3f(.028,.026,.030),proud(body,aa)*fine);
        }
    }
    return colour;
}

// Curtain wall of a modern block. A room is three panes wide. Some blocks are
// offices that light whole floors at once, others are flats, and there are
// shops along the pavement.
fn glazed_tower(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let dims=v.params.xy;
    let pitch=vec2f(abs(v.tint.a)/dims.x,v.satin);
    let bay=v.uv*dims;
    let cell=floor(bay);
    let p=(fract(bay)-.5)*pitch;
    let side=abs(v.local.x)>abs(v.local.z);
    let id=bay_id(v,cell,side);
    let bays=floor(cell.x/3.);
    let suite=bay_id(v,vec2f(bays,cell.y),side);
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let lateral=cross(up,n);
    let tangent=lateral*inverseSqrt(max(.00001,dot(lateral,lateral)));
    let view=normalize(v.p-f.eye_time.xyz);
    let cosine=saturate(-dot(view,n));
    let s=vec2f(dot(view,tangent),dot(view,cross(n,tangent)))/max(.09,cosine);
    let aa=clamp(pixel*.62,.0011,.28);
    let fine=1.-smoothstep(.04,.12,pixel);
    let q=vec2f((bay.x-3.*bays-1.5)*pitch.x,p.y);
    let low=-.5*pitch.y+.1;
    let head=.5*pitch.y-.35;
    let lobby=dims.y<1.5;
    var pane=vec3f(0.);
    var hue=vec3f(1.,.80,.58);
    var lit=false;
    if lobby || fract(v.params.z*29.3)>.55 {
        let trade=select(0u,1u+u32(4.999*grain(suite+2.)),lobby);
        let room=room_light(q,s,1.5*pitch.x,low,head,suite,trade,pixel);
        pane=room.colour;
        hue=room.mean;
        lit=!lobby;
    } else {
        let busy=grain(vec2f(floor(v.params.z*997.),cell.y))>.60;
        lit=grain(suite+11.)>select(.91,.20,busy);
        hue=mix(mix(vec3f(1.,.74,.46),vec3f(1.,.88,.72),step(.3,fract(v.params.z*61.))),vec3f(.76,.90,1.),step(.68,fract(v.params.z*61.)));
        hue*=(.55+.55*grain(suite+4.))*select(1.-.93*f.air.x,1.-smoothstep(.25,.82,f.air.x),f.air.x>0.);
        if lit {pane=office_light(q,s,low,head,suite,pixel)*hue;}
        else {pane=vec3f(.005,.006,.010);}
        hue*=.24*f32(lit);
    }
    // Blinds, let down as far as each desk liked it.
    let drop=mix(-.5,.5,grain(id+9.))*pitch.y;
    let shaded=smoothstep(drop-aa,drop+aa,p.y)*step(.70,grain(id+17.))*select(0.,.80,lit);
    pane=mix(pane,hue*(.75+.35*sin(p.y*92.)*fine),shaded);
    let tilt=vec2f(grain(id+3.),grain(id+8.))-.5;
    let r=reflect(view,normalize(n+tangent*tilt.x*.02+up*tilt.y*.02));
    let fresnel=.10+.75*pow(saturate(1.-cosine),3.4);
    let sun=pow(saturate(dot(r,f.moon.xyz)),420.)*saturate(f.moon.w*52.)*visible;
    pane=pane*(1.-fresnel)+window_sky(r)*fresnel*1.2+vec3f(1.6,1.45,1.2)*sun;
    let edge=min(.5*pitch.x-abs(p.x)-.035,.5*pitch.y-abs(p.y)-.12);
    let metal=base*town_light(field,normalize(n+up*.2),up,visible,.9)*1.2;
    let glass=smoothstep(-aa,aa,edge);
    return Town(mix(metal,pane,glass),mix(base,vec3f(.03),glass),n);
}

// A panelled leaf under a transom light. The brass is separate geometry.
fn entrance(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let q=(v.uv-.5)*vec2f(abs(v.tint.a),v.satin);
    let aa=clamp(pixel*.62,.0011,.2);
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let fine=1.-smoothstep(.01,.04,pixel);
    let seed=v.params.z;
    let double=fract(seed*31.)>.4;
    let x=select(q.x,abs(q.x)-.25,double);
    let wide=select(.40,.19,double);
    let light=boxed(vec2f(x,q.y-.13),vec2f(wide-.05,.42));
    let low=boxed(vec2f(x,q.y+.70),vec2f(wide-.05,.27));
    let mid=boxed(vec2f(x,q.y+.355),vec2f(wide-.05,.032));
    let fan=boxed(q-vec2f(0.,.885),vec2f(.47,.165));
    let panel=min(low,mid);
    let sunk=proud(panel,aa)-proud(panel+.045,aa);
    let seam=select(0.,facade_line(q.x,.005,aa),double);
    let h=-.016*sunk-.012*seam+.010*proud(panel+.06,aa);
    let relief=carve(n,dpdx(v.p),dpdy(v.p),dpdx(h),dpdy(h),1.2);
    let timber=base*(.66+.5*fibres(q*vec2f(53.,6.)))*(1.-.6*seam);
    let hall=vec3f(1.,.62,.30)*pow(max(f.lamps.rgb,vec3f(.02)),vec3f(.3))*(.34+.42*fract(seed*17.))*select(1.-.93*f.air.x,1.-smoothstep(.25,.82,f.air.x),f.air.x>0.);
    let view=normalize(v.p-f.eye_time.xyz);
    let bars=max(facade_line(fract((q.x+q.y)*7.)-.5,.045,aa*7.),facade_line(fract((q.x-q.y)*7.)-.5,.045,aa*7.))*fine;
    let gleam=window_sky(reflect(view,n))*(.05+.7*pow(1.-saturate(-dot(view,n)),4.));
    let deep=hall*(.55+.75*exp(-7.*dot(q-vec2f(.05,.42),q-vec2f(.05,.42))));
    let glazed=max(proud(light,aa),proud(fan,aa));
    let lead=max(bars*proud(fan,aa),facade_line(q.y-.13,.012,aa)*proud(light,aa));
    let open=timber*town_light(field,relief,up,visible,.6);
    return Town(mix(open,mix(deep+gleam,timber*.2,lead),glazed),mix(timber,vec3f(.03),glazed),relief);
}

// The brightness of the open night, without the skyline, for wet slate and zinc.
fn roof_sky(r:vec3f,up:vec3f)->vec3f {
    let h=saturate(dot(r,up));
    let glow=exp(-1.9*distance(r,f.moon.xyz))*saturate(f.moon.w*55.);
    let night=mix(vec3f(.155,.105,.170),vec3f(.020,.034,.098),smoothstep(0.,.62,h))+vec3f(.42,.42,.52)*glow;
    if f.air.x>0. {
        let day_sky=mix(vec3f(.58,.74,.92),vec3f(.16,.38,.82),smoothstep(0.,.62,h))+key_colour()*.22*glow;
        return mix(night,day_sky,f.air.x);
    }
    return mix(night,vec3f(.46,.63,.84),f.air.x);
}

// Roof coverings in metres: courses run up from the eave in uv.y.
// kind: 1 to 1.25 a hip in slate, zinc or clay, 2 a slope of slate, 3 of zinc.
fn roofing(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let hip=v.params.x<1.5;
    let zinc=select(v.params.x>2.5,v.params.x==1.125,hip);
    let clay=v.params.x==1.25;
    let seed=v.params.z;
    let q=v.uv;
    let aa=clamp(pixel*.62,.0011,.25);
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let lateral=cross(up,n);
    let tangent=lateral*inverseSqrt(max(.00001,dot(lateral,lateral)));
    let fall=cross(n,tangent);
    let fine=1.-smoothstep(.030,.105,pixel);
    let cloud=fibres(q*vec2f(.9,.55)+seed*37.);
    let runs=fibres(vec2f(q.x*6.3+seed*91.,q.y*.55));
    var h=0.;
    var tone=1.;
    var cant=vec2f(0.);
    var gloss=.5;
    var pigment=base;
    if zinc {
        // Batten rolls every 65 cm, drips every two metres and sheets that
        // never lie quite flat.
        let pitch=.65;
        let sheet=vec2f(floor(q.x/pitch),floor(q.y/1.95+.5*fract(floor(q.x/pitch)*.5)));
        let roll=(fract(q.x/pitch)-.5)*pitch;
        let batten=proud(abs(abs(roll)-.5*pitch)-.020,aa);
        let drip=(fract(q.y/1.95+.5*fract(sheet.x*.5))-.5)*1.95;
        let lap=facade_line(abs(drip)-.975,.014,aa);
        h=.030*batten+.008*lap+.006*fibres(q*vec2f(3.1,1.7)+sheet*5.);
        tone=(.76+.40*grain(sheet+seed*300.))*(1.-.35*lap*fine);
        cant=(vec2f(grain(sheet+7.),grain(sheet+19.))-.5)*vec2f(.050,.035);
        pigment=mix(base,vec3f(.25,.285,.315),.72)*tone*(.72+.42*cloud);
        // White carbonate runs and the brown of old gutters.
        pigment=mix(pigment,vec3f(.40,.43,.45),.42*smoothstep(.55,.9,runs));
        pigment=mix(pigment,vec3f(.13,.085,.06),.5*smoothstep(.72,.95,fibres(q*vec2f(2.1,.8)+3.)));
        gloss=.92;
    } else if clay {
        // Canal tiles: barrels in runs, each lapped over the one below.
        let size=vec2f(.205,.355);
        let column=floor(q.x/size.x);
        let row=floor(q.y/size.y+.13*grain(vec2f(column,2.)));
        let x=(q.x/size.x-column-.5)*2.;
        let y=fract(q.y/size.y+.13*grain(vec2f(column,2.)));
        let one=grain(vec2f(column,row)+floor(seed*719.));
        let two=grain(vec2f(row,column)+floor(seed*311.));
        let crest=sqrt(max(0.,1.-x*x*.96));
        h=.062*crest+.014*(1.-y);
        let shadow=1.-smoothstep(0.,.05+aa,(1.-y)*size.y);
        tone=mix(.80,(.55+.60*one)*(.42+.62*crest)*(1.-.5*shadow),fine);
        pigment=mix(vec3f(.235,.092,.046),vec3f(.300,.165,.090),two)*tone*(.72+.5*cloud);
        pigment=mix(pigment,vec3f(.085,.068,.056),.55*smoothstep(.45,.85,cloud*.6+two*.4));
        let moss=smoothstep(.64,.86,fibres(q*1.1+seed*23.)+.2*(1.-crest));
        pigment=mix(pigment,vec3f(.060,.078,.030),.75*moss);
        cant=(vec2f(two,one)-.5)*.07*fine;
        gloss=.34;
    } else {
        let size=vec2f(.235,.195);
        let row=floor(q.y/size.y);
        let column=floor(q.x/size.x+.5*fract(row*.5)*2.);
        let tile=vec2f(column,row);
        let uv=vec2f(fract(q.x/size.x+.5*fract(row*.5)*2.)-.5,fract(q.y/size.y));
        let one=grain(tile+floor(seed*719.));
        let two=grain(tile+floor(seed*311.)+7.);
        let gap=facade_line((abs(uv.x)-.5)*size.x,.0035,aa);
        let slip=step(.985,one);
        // Every slate rides on the one below: thick at its tail, thin at its head.
        h=.014*(1.-uv.y)+.008*one-.010*gap;
        let shadow=1.-smoothstep(.0,.030+aa,(1.-uv.y)*size.y);
        tone=mix(1.,(.62+.62*one)*(1.-.55*shadow)*(1.-.45*gap)*(1.-.5*slip),fine);
        cant=(vec2f(two,one)-.5)*vec2f(.075,.095)*fine;
        pigment=mix(base,vec3f(.150,.172,.215),.62)*tone*(.78+.44*cloud);
        pigment=mix(pigment,pigment*vec3f(1.35,.98,.74),smoothstep(.70,.95,two)*.55*fine);
        // Moss sits in the laps where the slope stays damp.
        let damp=fibres(q*1.3+seed*17.)+.35*(fibres(q*9.)-.5)-.18*q.y;
        let moss=smoothstep(.62,.84,damp)*(.55+.45*shadow);
        pigment=mix(pigment,vec3f(.050,.072,.026)*(.6+.8*fibres(q*23.)),moss*.85);
        h+=.010*moss;
        gloss=mix(.70,.10,moss);
    }
    pigment*=1.-.30*smoothstep(.5,.85,runs)*f32(!zinc);
    if hip {
        // Lead rolls on the four hips and round the crown.
        let unit=.5-abs(v.local.xz)-vec2f(.228,.47)*(v.local.y+.5);
        let metres=unit*vec2f(abs(v.tint.a),v.satin);
        let along_x=abs(dot(n,bendDirection(vec3f(1.,0.,0.),v.intrinsic)))>abs(dot(n,bendDirection(vec3f(0.,0.,1.),v.intrinsic)));
        let own=select(metres.x,metres.y,along_x);
        let roll=proud(own-.075,aa);
        h=max(h,.032*roll*(1.-pow(saturate(own/.085),2.)));
        pigment=mix(pigment,vec3f(.155,.170,.190)*(.75+.5*runs),roll);
        gloss=mix(gloss,.42,roll);
    }
    let relief=carve(normalize(n+tangent*cant.x+fall*cant.y),dpdx(v.p),dpdy(v.p),dpdx(h)*fine,dpdy(h)*fine,1.1);
    let eye=normalize(f.eye_time.xyz-v.p);
    let wet=.45+.55*f.fabric.y;
    let r=reflect(-eye,relief);
    let edge=pow(1.-saturate(dot(relief,eye)),4.);
    let mirror=min(roof_sky(r,up)*(.045+.75*edge)*gloss*(.65+.5*wet)*(1.7-.7*tone),vec3f(.16,.18,.24));
    // Rough metal spreads the moon into a broad silver sheet.
    let hm=eye+f.moon.xyz;
    let half_way=hm*inverseSqrt(max(1e-8,dot(hm,hm)));
    let lobe=saturate(dot(relief,half_way));
    let moon=(pow(lobe,22.)*.13+pow(lobe,110.)*.30*wet)*gloss*tone*visible*saturate(f.moon.w*55.);
    let open=smoothstep(-.3,.45,dot(n,up));
    var lit=pigment*town_light(field,relief,up,visible,.55+.45*open);
    let spec_tint=select(vec3f(.62,.76,1.),mix(vec3f(.62,.76,1.),key_colour()*.68,f.air.x),f.air.x>0.);
    lit+=mirror*select(1.-.5*f.air.x,mix(1.,.82,f.air.x),f.air.x>0.)+spec_tint*moon*(.4+.6*open);
    // Snow slides off what is steep and melts first over the warm rooms.
    if f.weather.y>0. {
        let drift=.6*fibres(v.intrinsic.xz*.9+seed*31.)+.4*fibres(q*vec2f(3.7,2.3));
        let snow=.94*f.weather.y*smoothstep(.44,.74,.75*dot(n,up)+.5*drift-.25*(1.-tone));
        lit=mix(lit,vec3f(.57,.63,.87)*town_light(field,normalize(n+(relief-n)*.35),up,visible,1.),snow);
        pigment=mix(pigment,vec3f(.6),snow);
    }
    return Town(lit,pigment,relief);
}

// Cast and wrought metal: lamp posts, rails and straps.
fn metalwork(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let eye=normalize(f.eye_time.xyz-v.p);
    let edge=pow(1.-saturate(abs(dot(n,eye))),3.);
    let q=vec2f(v.uv.x*4.3,v.uv.y*3.1);
    let wear=.72+.5*fibres(q*3.3+v.params.z*13.);
    let rust=smoothstep(.66,.9,fibres(q+v.params.z*41.))*(1.-smoothstep(.02,.08,pixel));
    let paint=mix(base*wear,vec3f(.16,.062,.026),rust*.6);
    let r=reflect(-eye,n);
    let toward=field/max(.0001,length(field));
    let glint=pow(saturate(dot(r,toward)),24.)*length(field)*5.5+edge*length(field)*1.3;
    let lit=paint*town_light(field,n,up,visible,1.)+roof_sky(r,up)*(.05+.5*edge)*(.25+base)
        +gas_hue()*glint*(.10+1.2*base);
    return Town(lit,paint,n);
}

// Moulded stone, painted timber and render, with the arrises rounded over.
fn moulding(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let kind=v.params.x;
    let q=v.uv;
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let lateral=cross(up,n);
    let flat=dot(lateral,lateral)<.2;
    let tangent=select(normalize(lateral+vec3f(.00001,0.,0.)),bendDirection(vec3f(1.,0.,0.),v.intrinsic),flat);
    let rise_axis=cross(n,tangent);
    let aa=clamp(pixel*.62,.0011,.2);
    let span=abs(v.tint.a);
    let tall=v.satin;
    let y=select(q.y,q.y+.5*tall,flat);
    let side=.5*span-abs(q.x);
    var pigment=base;
    var h=0.;
    let grit=gritty(q+v.params.z*.2,pixel);
    let cloud=fibres(vec2f(q.x*1.1,y*1.7)+v.intrinsic.xz*.37+v.params.z*19.);
    let runs=fibres(vec2f(q.x*7.7+v.params.z*61.,y*.9));
    if kind==4. && !flat {
        // A run of dentils between the bed mould and the corona.
        let tooth=(fract(q.x/.155)-.5)*.155;
        let teeth=boxed(vec2f(tooth,y-.40*tall),vec2f(.047,.26*tall));
        let near=1.-smoothstep(.030,.085,pixel);
        let gap=(1.-proud(teeth,aa))*proud(abs(y-.40*tall)-.26*tall,aa);
        h=.055*proud(abs(y-.86*tall)-.12*tall,aa)-.045*gap*near;
        pigment*=1.-mix(.28,.72*gap,near)*proud(abs(y-.40*tall)-.27*tall,aa);
    } else if kind==8. {
        // Stock brick for the stacks, blackened towards the flues.
        let row=floor(y/.075);
        let bx=q.x/.225+fract(row*.5);
        let mortar=min((.5-abs(fract(bx)-.5))*.225,(.5-abs(fract(y/.075)-.5))*.075);
        let joint=1.-smoothstep(.003,.008+aa,mortar);
        let near=1.-smoothstep(.016,.060,pixel);
        let one=grain(vec2f(floor(bx),row)+v.params.z*97.);
        pigment=base*mix(1.,(.62+.7*one),near);
        pigment=mix(pigment,vec3f(.27,.245,.205),joint*near*.8);
        pigment*=1.-.62*smoothstep(tall-1.1,tall,y+.5*(cloud-.5));
        h=-.007*joint*near;
    }
    pigment*=(.76+.42*cloud)*(1.+.26*(grit-.5))*(1.-.26*smoothstep(.55,.88,runs)*f32(!flat));
    // Round every edge over a centimetre, wider than a pixel or not at all.
    let round=max(.011,min(.05*min(span,tall),pixel*.9));
    let ex=1.-smoothstep(0.,round,side);
    let low=1.-smoothstep(0.,round,y);
    let high=1.-smoothstep(0.,round,tall-y);
    let near=1.-smoothstep(.030,.085,pixel);
    var relief=normalize(n+near*(tangent*sign(q.x)*ex*.75+rise_axis*(high-low)*.75));
    relief=carve(relief,dpdx(v.p),dpdy(v.p),dpdx(h)*near,dpdy(h)*near,1.2);
    let chip=near*max(ex,max(low,high))*smoothstep(.35,.75,cloud);
    pigment*=1.+.30*chip;
    let snow=f.weather.y*smoothstep(.55,.9,dot(n,up));
    pigment=mix(pigment,vec3f(.62,.66,.76),snow);
    let eye=normalize(f.eye_time.xyz-v.p);
    let wet=.06*pow(1.-saturate(dot(relief,eye)),4.)*saturate(dot(n,up)*2.);
    let shade=select(1.,.55,dot(n,up)<-.5);
    return Town(pigment*town_light(field,relief,up,visible,shade)+roof_sky(reflect(-eye,relief),up)*wet*4.,pigment,relief);
}

// The flat roof of a block: worn asphalt that ponds a little after rain.
fn leads(v:Varying,base:vec3f,n:vec3f,visible:f32,field:vec3f)->Town {
    let p=v.intrinsic.xz;
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let cloud=fibres(p*.9)*.6+fibres(p*3.7)*.4;
    let pond=smoothstep(.56,.66,cloud)*(.4+.6*f.fabric.y);
    let pigment=mix(mix(vec3f(.085,.088,.10),base,.25)*(.6+.8*cloud),vec3f(.6),.8*f.weather.y);
    let eye=normalize(f.eye_time.xyz-v.p);
    let mirror=.03+.9*pow(1.-saturate(dot(n,eye)),5.);
    return Town(pigment*town_light(field,n,up,visible,.9)+roof_sky(reflect(-eye,n),up)*mirror*mix(.2,1.,pond),pigment,n);
}

// Canvas over a shop front. The lamps behind it come through the cloth.
fn awning(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let q=v.uv;
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let aa=clamp(pixel*.62,.0011,.2);
    let valance=v.params.x>5.5;
    let band=(fract(q.x/.44)-.5)*.44;
    let stripe=select(0.,1.-smoothstep(.11-aa,.11+aa,abs(band)),fract(v.params.z*29.)>.46);
    if valance {
        let scallop=(fract(q.x/.22)-.5)*.22;
        if q.y<.045+scallop*scallop*4.5-.012 {discard; return NOTHING;}
    }
    let weave=mix(.5,fibres(q*vec2f(140.,140.)),1.-smoothstep(.003,.012,pixel));
    let sag=.02*cos(q.x*7.+v.params.z*9.);
    var cloth=mix(base,vec3f(.62,.55,.42),stripe)*(.80+.25*fibres(q*vec2f(2.3,.8)+v.params.z*7.)+.15*weave);
    cloth*=1.-.35*smoothstep(.55,.9,fibres(vec2f(q.x*5.,q.y*.7)));
    let hem=facade_line(q.y-.055,.006,aa)*f32(valance);
    let relief=normalize(n+bendDirection(vec3f(1.,0.,0.),v.intrinsic)*sag*3.);
    let under=saturate(-dot(n,up));
    let shopfront=gas_hue()*(1.-.95*f.air.x)*vec3f(1.,.95,.9);
    let through=cloth*shopfront*(.22+.55*under);
    return Town(cloth*(1.-.4*hem)*town_light(field,relief,up,visible,.9)+through,cloth,relief);
}

// A guard rail or window grille on one flat panel. The gaps are cut away.
fn grille(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let q=vec2f(v.uv.x+.059,v.uv.y);
    let iron=ironwork(q,v.satin-.018,fract(v.params.z*83.),pixel);
    if iron<.5 {discard; return NOTHING;}
    return metalwork(v,base,n,pixel,visible,field);
}

// A tall spire. The cone keeps eight sides: ribs on the arrises, copper or
// slate between them, and green runs below every nail.
fn steeple(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let turn=atan2(v.local.x,v.local.z)*1.27323954+.5;
    let face=floor(turn);
    let u=fract(turn)-.5;
    let y=(v.local.y+.5)*v.satin;
    let radius=length(v.local.xz)*abs(v.tint.a);
    let x=u*radius*.7853982;
    let half=.5*radius*.7853982;
    let aa=clamp(pixel*.62,.0011,.2);
    let fine=1.-smoothstep(.030,.110,pixel);
    // Turn the smooth normal back to the middle of its facet.
    let east=bendDirection(vec3f(1.,0.,0.),v.intrinsic);
    let south=bendDirection(vec3f(0.,0.,1.),v.intrinsic);
    let angle=(face)*.7853982;
    let out=east*sin(angle)+south*cos(angle);
    let flat=normalize(out*max(.05,length(n-up*dot(n,up)))+up*dot(n,up));
    let across=normalize(cross(up,flat));
    let copper=v.params.x<11.5;
    // Far ribs are thinner than a pixel. At full strength they break into beads.
    let rib=proud(half-abs(x)-.055-.02*fine,aa)*mix(.35,1.,fine);
    var h=.050*rib;
    var pigment=base;
    var cant=vec2f(0.);
    let runs=fibres(vec2f(x*8.+face*17.,y*.42));
    let cloud=fibres(vec2f(x*1.6+face*5.,y*.8));
    if copper {
        let sheet=floor(y/.92+.5*fract(face*.5)*2.);
        let lap=abs(fract(y/.92+.5*fract(face*.5)*2.)-.5)*.92;
        let seam=facade_line(x,.013,aa);
        h+=.020*seam+.010*facade_line(.46-lap,.012,aa);
        // Brown metal, then black, then verdigris where the rain lies longest.
        let age=.55*cloud+.50*runs+.18*grain(vec2f(sheet,face))-.10;
        let brown=vec3f(.120,.058,.030);
        let green=vec3f(.125,.255,.205);
        pigment=mix(brown,green,smoothstep(.34,.66,age))*(.72+.5*grain(vec2f(sheet+3.,face)));
        pigment=mix(pigment,vec3f(.27,.43,.36),.55*smoothstep(.62,.92,runs));
        pigment=mix(pigment,base,.18);
        cant=(vec2f(grain(vec2f(sheet,face+3.)),grain(vec2f(sheet,face+9.)))-.5)*.06;
    } else {
        let row=floor(y/.17);
        let sx=x/.19+fract(row*.5);
        let one=grain(vec2f(floor(sx)+face*31.,row));
        let shadow=1.-smoothstep(0.,.03+aa,(1.-fract(y/.17))*.17);
        h+=.012*(1.-fract(y/.17))*fine;
        // Bands of fish-scale in a second colour, as on the old town churches.
        let band=step(.5,fract(y/1.9))*step(fract(y/1.9),.78);
        pigment=mix(vec3f(.078,.088,.112),vec3f(.19,.085,.060),band*.75)*mix(1.,(.62+.7*one)*(1.-.5*shadow),fine);
        cant=(vec2f(one,grain(vec2f(row,floor(sx)+3.)))-.5)*.08*fine;
    }
    pigment=mix(pigment,vec3f(.17,.19,.205)*(.7+.6*runs),rib*.85);
    let relief=carve(normalize(flat+across*(cant.x+rib*sign(x)*.35)+up*cant.y),dpdx(v.p),dpdy(v.p),dpdx(h)*fine,dpdy(h)*fine,1.1);
    let eye=normalize(f.eye_time.xyz-v.p);
    let r=reflect(-eye,relief);
    let edge=pow(1.-saturate(dot(relief,eye)),4.);
    let hm=eye+f.moon.xyz;
    let lobe=saturate(dot(relief,hm*inverseSqrt(max(1e-8,dot(hm,hm)))));
    var lit=pigment*town_light(field,relief,up,visible,1.)+roof_sky(r,up)*(.05+.6*edge);
    let spire_tint=select(vec3f(.62,.76,1.),mix(vec3f(.62,.76,1.),key_colour()*.68,f.air.x),f.air.x>0.);
    lit+=spire_tint*(pow(lobe,22.)*.22+pow(lobe,140.)*mix(.2,.8,fine))*visible*saturate(f.moon.w*55.);
    // The church is floodlit from the gallery at its foot.
    let flood=step(6.,v.satin)*exp(-y*.62)*(.35+.65*abs(dot(flat,east)))*(1.-.97*f.air.x);
    lit+=pigment*gas_hue()*flood*1.15;
    return Town(lit,pigment,relief);
}

// A letter in strokes, thick on the verticals and thin across, as a sign
// painter would rule it. q runs from 0 to 1 over the width and the height.
const STROKES=array<vec4f,18>(
    vec4f(0.,1.,1.,1.),vec4f(0.,.52,.9,.52),vec4f(0.,0.,1.,0.),vec4f(0.,0.,0.,1.),vec4f(1.,.52,1.,1.),vec4f(1.,0.,1.,.52),
    vec4f(0.,.52,0.,1.),vec4f(0.,0.,0.,.52),vec4f(.5,0.,.5,1.),vec4f(0.,0.,.5,1.),vec4f(1.,0.,.5,1.),vec4f(0.,1.,.5,0.),
    vec4f(1.,1.,.5,0.),vec4f(0.,1.,1.,0.),vec4f(.4,.52,1.,0.),vec4f(.2,.34,.8,.34),vec4f(0.,1.,.5,.35),vec4f(1.,1.,.5,.35));
// A B C D E F I L M N O P R S T U V H, one bit to a stroke.
const LETTERS=array<u32,19>(0u,0x8600u,0x3fu,0xdu,0x3du,0xfu,0xbu,0x100u,0xcu,0x30038u,0x2038u,0x3du,0x1bu,0x401bu,0x67u,0x101u,0x3cu,0x1800u,0x3au);
// Six letters to a word, five bits each: CAFE LIVRES PAIN FLEURS TABAC,
// then BAR PAPIER BONBON VINS MODES.
const WORDS=array<vec2u,10>(
    vec2u(4u,0x29823u),vec2u(6u,0x1c56c4e8u),vec2u(4u,0x51c2cu),vec2u(6u,0x1cd81506u),vec2u(5u,0x30882fu),
    vec2u(3u,0x3422u),vec2u(6u,0x1a53b02cu),vec2u(6u,0x14b12962u),vec2u(4u,0x728f1u),vec2u(5u,0xe29169u));
fn lettering(p:vec2f,word:vec2u,cap:f32,aa:f32)->f32 {
    let step_x=.92*cap;
    let count=f32(word.x);
    let x=p.x/step_x+.5*count;
    if x<0. || x>=count {return 0.;}
    let glyph=LETTERS[(word.y>>(5u*u32(x)))&31u];
    let q=vec2f((fract(x)-.5)*step_x+.29*cap,p.y+.5*cap);
    let size=vec2f(.58,1.)*cap;
    var ink=0.;
    for(var i=0u;i<18u;i++) {
        if (glyph>>i&1u)==0u {continue;}
        let s=STROKES[i];
        let a=s.xy*size;
        let run=s.zw*size-a;
        let t=saturate(dot(q-a,run)/dot(run,run));
        let weight=cap*mix(.040,.078,smoothstep(.2,.8,abs(run.y)/length(run)));
        ink=max(ink,facade_line(length(q-a-run*t),weight,aa));
    }
    return ink;
}
fn signboard(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let board=moulding(v,base*.8,n,pixel,visible,field);
    let end=abs(v.local.x)>abs(v.local.z);
    let span=abs(v.tint.a);
    let tall=v.satin;
    if span<.12 || abs(v.local.y)>.4999 {return board;}
    let p=vec2f(v.uv.x*sign(select(v.local.z,v.local.x,end)),v.uv.y-.5*tall);
    let aa=clamp(pixel*.62,.0008,.1);
    let trade=u32(4.999*fract(v.params.z*41.7));
    // Behind a closed shutter any trade will do.
    let word=WORDS[select(trade+select(0u,5u,fract(v.params.z*97.)>.5),u32(9.999*fract(v.params.z*173.)),trade==4u)];
    let cap=min(.50*tall,.88*span/(f32(word.x)*.92));
    let fine=1.-smoothstep(.10,.26,pixel/cap);
    var gilt=0.;
    if fine>0. {gilt=lettering(p,word,cap,aa);}
    let edge=min(.5*span-abs(p.x),.5*tall-abs(p.y));
    gilt=max(gilt*fine,facade_line(edge-.035,.006,aa)*fine)+.16*(1.-fine)*step(abs(p.x),.45*span);
    // Leaf gold keeps its shine where the painted ground has gone matt.
    let gold=vec3f(.70,.44,.15);
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let light=town_light(field,n,up,visible,.8);
    let wash=gas_hue()*(1.-.96*f.air.x)*(.10+.42*saturate(.5+p.y/tall));
    let ground=board.lit+board.albedo*wash;
    let leaf=gold*(light*1.1+wash*1.6)+gold*length(field)*.9;
    return Town(mix(ground,leaf,gilt),mix(board.albedo,gold,gilt),n);
}

// A blade sign in glass tube on a painted box, its letters one above the other.
// In a dream there is always one that stutters.
fn neon(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let ground=metalwork(v,vec3f(.030,.028,.036),n,pixel,visible,field);
    let span=abs(v.tint.a);
    if abs(v.local.y)>.4999 {return ground;}
    let gas=max(base,vec3f(.004));
    let lit=1.-.8*f.air.x;
    // One bare tube runs down the edge that faces the street.
    if span<.2 {
        let edge=abs(select(v.local.z,v.local.x,abs(v.local.x)<abs(v.local.z)))*span;
        let core=facade_line(edge,.013,clamp(pixel*.62,.0008,.1));
        return Town(ground.lit+lit*(mix(gas,vec3f(1.),.45)*core*5.5+gas*(.9*exp(-edge*30.)+.10)),ground.albedo,n);
    }
    // HOTEL, CINEMA or BAR, down from the top.
    let word=array<vec2u,3>(vec2u(5u,0x82bd72u),vec2u(6u,0x292a8e3u),vec2u(3u,0x3422u))[u32(2.999*fract(v.params.z*71.3))];
    let end=abs(v.local.x)>abs(v.local.z);
    let p=vec2f(v.uv.x*sign(select(v.local.z,v.local.x,end)),v.satin-.10-v.uv.y);
    let cell=(v.satin-.20)/f32(word.x);
    let slot=clamp(floor(p.y/cell),0.,f32(word.x)-1.);
    let size=vec2f(.52*span,.70*cell);
    let q=vec2f(p.x+.5*size.x,(slot+.5)*cell-p.y+.5*size.y);
    let glyph=LETTERS[(word.y>>(5u*u32(slot)))&31u];
    var d=.5*v.satin;
    for(var i=0u;i<18u;i++) {
        if (glyph>>i&1u)==0u {continue;}
        let s=STROKES[i];
        d=min(d,capsule(q,s.xy*size,s.zw*size,0.));
    }
    d=min(d,abs(min(.5*span-abs(p.x),.5*v.satin-abs(v.uv.y-.5*v.satin))-.045));
    let aa=clamp(pixel*.62,.0008,.1);
    let tube=facade_line(d,.011,aa);
    let beat=floor(f.eye_time.w*13.);
    let tired=slot==floor(fract(v.params.z*19.)*f32(word.x)) && grain(vec2f(floor(beat*.11),slot+3.))>.6;
    let on=select(1.,step(.45,grain(vec2f(beat,slot))),tired)*lit;
    return Town(ground.lit+on*(mix(gas,vec3f(1.),.45)*tube*5.5+gas*(1.1*exp(-d*26.)+.10)),ground.albedo,n);
}
// Bills pasted round an advertising column, torn, layered and lit from the
// crown above. Two rows of them, none quite straight.
fn bills(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let around=atan2(v.local.x,v.local.z)*.159154943*5.;
    let aa=clamp(pixel*.62,.0008,.1);
    let row=floor(v.uv.y/(.5*v.satin));
    let id=vec2f(floor(around+.5*row),row)+v.params.z*41.;
    let paper=vec2f((fract(around+.5*row)-.5)*.62,(fract(v.uv.y/(.5*v.satin))-.5)*.5*v.satin);
    let a=grain(id);
    let b=grain(id+17.);
    let q=paper+vec2f(paper.y,-paper.x)*(a-.5)*.05;
    let edge=boxed(q,vec2f(.27,.235*v.satin))+.02*(fibres(q*21.+id)-.5);
    let sheet=proud(edge,aa);
    // Flat colour and two sizes of type: a dancer before the moon, a mountain
    // railway's peak against a rising sun, or a bottle of something bitter.
    let ground=mix(mix(vec3f(.36,.045,.035),vec3f(.030,.075,.13),step(.3,a)),mix(vec3f(.46,.33,.13),vec3f(.045,.10,.065),step(.8,a)),step(.55,a));
    let cream=vec3f(.62,.54,.40);
    let dark=vec3f(.022,.016,.020);
    let orange=vec3f(.55,.20,.07);
    let subject=grain(id+29.);
    let d=q-vec2f(.10*(b-.5),0.);
    var ink=ground*mix(.62,1.15,saturate(.5+q.y));
    if subject<.36 {
        ink=mix(ink,mix(cream,orange,step(.5,b)),proud(length(q-vec2f(.05*(b-.5),.05))-.19,aa));
        let lean=.10*(a-.5);
        let head=length(d-vec2f(lean,.165))-.034;
        let body=capsule(d,vec2f(lean,.13),vec2f(0.,-.02),.030);
        let arm=min(capsule(d,vec2f(lean,.10),vec2f(.15,.21),.011),capsule(d,vec2f(lean,.10),vec2f(-.13,.03),.011));
        let skirt=max(abs(d.x+.05*sin(d.y*19.))-.03-.52*max(0.,-d.y),abs(d.y+.125)-.125);
        let leg=capsule(d,vec2f(.02,-.24),vec2f(.05-lean,-.34),.013);
        ink=mix(ink,mix(dark,cream*1.05,step(.6,b)*step(.3,a)),proud(min(min(head,body),min(min(arm,leg),skirt)),aa));
    } else if subject<.68 {
        let sun=d-vec2f(-.09,.12);
        let ray=abs(fract(atan2(sun.y,sun.x)*2.228)-.5)*length(sun)*.449;
        ink=mix(ink,mix(orange,cream,.35),mix(proud(.11*length(sun)-ray,aa)*.6,1.,proud(length(sun)-.085,aa)));
        let peak=max((abs(d.x-.05)*1.15+d.y-.19)*.66,-.33-d.y);
        let snow=max(peak,.04+.045*abs(fract(d.x*9.)-.5)*2.-d.y);
        ink=mix(mix(ink,ground*.22+dark,proud(peak,aa)),cream*1.1,proud(snow,aa));
    } else {
        ink=mix(ink,mix(orange,cream,step(.5,b)),proud((abs(q.x*.8-q.y+.03)-.13)*.78,aa));
        let bottle=min(capsule(d,vec2f(-.04,-.24),vec2f(-.04,.02),.066),capsule(d,vec2f(-.04,.05),vec2f(-.04,.24),.021));
        let stem=min(boxed(d-vec2f(.125,-.24),vec2f(.006,.07)),boxed(d-vec2f(.125,-.305),vec2f(.045,.008)));
        let bowl=max(length(d-vec2f(.125,-.12))-.058,d.y+.10);
        ink=mix(ink,dark+ground*.12,proud(min(bottle,min(stem,bowl)),aa));
        ink=mix(ink,cream*1.05,proud(boxed(d-vec2f(-.04,-.13),vec2f(.064,.055)),aa));
    }
    let near=1.-smoothstep(.010,.035,pixel);
    if near>0. {
        ink=mix(ink,cream,lettering(q-vec2f(0.,.42),WORDS[u32(a*9.999)],.085,aa)*near);
        let line=abs(fract(q.y*28.)-.5)*.0357;
        let run=step(abs(q.x),.13+.09*grain(vec2f(floor(q.y*28.),a*31.)))*step(q.y,-.39)*step(-.51,q.y);
        ink=mix(ink,cream*.8,run*facade_line(line,.0052,aa)*near);
    }
    let glue=vec3f(.20,.18,.14)*(.6+.7*fibres(v.uv*7.));
    let pigment=mix(glue,ink*(.75+.4*fibres(q*vec2f(4.,1.3)+id)),sheet);
    let glow=gas_hue()*(1.-.96*f.air.x)*(.10+1.15*pow(saturate(v.uv.y/v.satin),2.5));
    return Town(pigment*(town_light(field,n,up,visible,.8)+glow),pigment,n);
}

// Trailing plants in a trough. The outline is eaten away into leaves.
fn trailing(v:Varying,base:vec3f,n:vec3f,visible:f32,field:vec3f)->Town {
    let q=v.uv+v.params.z*vec2f(17.,5.);
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let e=vec3f(.5)-abs(v.local);
    let rim=min(e.x*abs(v.tint.a),e.y*v.satin);
    let leaf=fibres(q*vec2f(27.,24.));
    let bunch=fibres(q*vec2f(6.3,4.1));
    if rim<.05+.20*bunch*select(.7,1.,v.local.y<0.)+.07*leaf-.08 {discard; return NOTHING;}
    let blossom=step(.80,fibres(q*vec2f(19.,21.)+7.))*step(.42,bunch);
    let bloom=mix(vec3f(.42,.050,.060),vec3f(.62,.50,.46),step(.6,fract(v.params.z*53.)));
    let pigment=mix(base*(.35+1.7*leaf*bunch+.45*leaf),bloom,blossom);
    let relief=normalize(n+vec3f(leaf-.5,bunch-.3,fibres(q*31.)-.5)*.9);
    // Thin leaves pass on some of the light that falls on their far side.
    let through=lamp_hue*vec3f(.85,1.,.35)*length(field)*(.5+leaf);
    return Town(pigment*(town_light(field,relief,up,visible,.45+.55*bunch)+through*(1.-f.air.x)),pigment,relief);
}

// An opal clock face lit from behind, with iron hands that keep time.
fn dial(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let end=abs(v.local.x)>abs(v.local.z);
    let r=.5*v.satin;
    let p=vec2f(v.uv.x*sign(select(v.local.z,v.local.x,end)),v.uv.y-r);
    let d=length(p);
    let aa=clamp(pixel*.62,.0011,.2);
    if d>r || abs(v.tint.a)<.12 {discard; return NOTHING;}
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let hour=atan2(p.x,p.y)*.159154943+1.;
    let near=1.-smoothstep(.05,.18,pixel);
    let five=(fract(hour*12.+.5)-.5)/12.*6.2831853*d;
    let minute=(fract(hour*60.+.5)-.5)/60.*6.2831853*d;
    var ink=proud(max(abs(five)-.036,abs(d-.76*r)-.115*r),aa);
    ink=max(ink,proud(max(abs(minute)-.008,abs(d-.915*r)-.022*r),aa)*near);
    ink=max(ink,max(facade_line(d-.875*r,.010,aa),facade_line(d-.60*r,.007,aa))*near);
    // Eight minutes to midnight when the evening starts.
    let time=(712.+f.eye_time.w/60.)/60.;
    for(var i=0u;i<2u;i++) {
        let a=6.2831853*select(fract(time/12.),fract(time),i==1u);
        let axis=vec2f(sin(a),cos(a));
        let along=dot(p,axis);
        let off=abs(dot(p,vec2f(axis.y,-axis.x)));
        let reach=select(.50,.80,i==1u)*r;
        ink=max(ink,proud(max(off-mix(.048,.012,saturate(along/reach)),abs(along-.4*reach)-.6*reach),aa));
    }
    ink=max(ink,proud(d-.075,aa));
    let rim=proud(.945*r-d,aa);
    let glow=pow(max(base,vec3f(.02)),vec3f(.62))*(.95-.38*d/r+.08*(fibres(p*9.)-.5))*select(1.-.86*f.air.x,1.-smoothstep(.25,.85,f.air.x),f.air.x>0.);
    let light=town_light(field,n,up,visible,1.);
    let face=glow*1.25+vec3f(.55,.53,.48)*light;
    var lit=mix(face,vec3f(.018)*light+glow*.05,ink);
    let brass=vec3f(.34,.21,.085);
    lit=mix(lit,brass*(light*1.6+glow*.35),rim);
    return Town(lit,mix(vec3f(.5),brass,rim),n);
}

// A pointed opening filled with sloping boards. The ringing loft is lit.
fn louvres(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let span=abs(v.tint.a);
    let tall=v.satin;
    let p=vec2f(v.uv.x,v.uv.y);
    let aa=clamp(pixel*.62,.0011,.2);
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let half=.5*span;
    // Two arcs struck from the opposite springings meet at the head.
    let spring=tall-half*1.732;
    let shape=select(abs(p.x)-half,length(vec2f(abs(p.x)+half,p.y-spring))-span,p.y>spring);
    if shape>0. || span<.1 {discard; return NOTHING;}
    let inner=shape+.115*min(1.,span);
    let frame=proud(-inner,aa);
    let stone=base*(.8+.3*fibres(p*7.))*town_light(field,normalize(n+up*.3),up,visible,.8);
    let pitch=.155;
    let k=fract(p.y/pitch);
    let fine=1.-smoothstep(.04,.13,pixel);
    let light=gas_hue()*select(1.-.94*f.air.x,1.-smoothstep(.25,.82,f.air.x),f.air.x>0.)*(.55+.45*smoothstep(.0,.6*tall,p.y));
    let board=vec3f(.085,.070,.058)*(.7+.6*fibres(vec2f(p.x*3.,floor(p.y/pitch)*7.)))
        *(town_light(field,normalize(n+up*.8),up,visible,.7)+light*.55*(1.-k));
    let gap=mix(.30,1.-smoothstep(.26,.34+aa*4.,k),fine);
    var lit=mix(board,light*1.35,gap);
    lit*=.55+.45*smoothstep(0.,.14,-inner);
    return Town(mix(lit,stone,frame),mix(vec3f(.05),base,frame),n);
}

fn capsule(p:vec2f,a:vec2f,b:vec2f,r:f32)->f32 {
    let run=b-a;
    return length(p-a-run*saturate(dot(p-a,run)/dot(run,run)))-r;
}
// Seen square on a bicycle is a flat drawing, and it is as thin as one.
fn bicycle(v:Varying,base:vec3f,n:vec3f,pixel:f32,visible:f32,field:vec3f)->Town {
    let p=v.uv-vec2f(0.,.52);
    if abs(v.local.z)<abs(v.local.x) {discard; return NOTHING;}
    let hub=vec2f(sign(p.x)*.53,-.18);
    let w=p-hub;
    let d=length(w);
    let least=pixel*.45;
    let tyre=abs(d-.325)-max(.016,least);
    let turn=(fract(atan2(w.y,w.x)*2.5464791)-.5)/2.5464791*d;
    let spokes=max(abs(turn)-max(.0016,least*.35),d-.32);
    let a=vec2f(-.53,-.18);
    let c=vec2f(-.10,-.20);
    let seat=vec2f(-.22,.24);
    let head=vec2f(.36,.27);
    let tube=max(.014,least);
    var frame=min(capsule(p,c,seat+vec2f(-.025,.09),tube),capsule(p,c,head,tube));
    frame=min(frame,min(capsule(p,seat,head+vec2f(-.01,.03),tube),capsule(p,a,c,tube*.8)));
    frame=min(frame,min(capsule(p,a,seat,tube*.75),capsule(p,head+vec2f(-.02,.10),vec2f(.53,-.18),tube)));
    let black=min(min(tyre,length(p-c)-.075),min(capsule(p,vec2f(-.34,.35),vec2f(-.12,.36),.028),
        min(capsule(p,vec2f(.34,.40),vec2f(.20,.42),.015),abs(d-.375)-max(.007,least*.6)+step(p.y,-.1))));
    let steel=min(spokes,length(w)-.028);
    if min(frame,min(black,steel))>0. {discard; return NOTHING;}
    let paint=select(select(vec3f(.30),vec3f(.016),black<0.),base,frame<0.);
    return metalwork(v,paint,n,pixel,visible,field);
}

// Quays, lots, bridges and embankments. The turf beside the paving stays the
// same as in land_light, so the two programs meet without a seam.
fn quay_stone(v:Varying,pixel:f32)->vec3f {
    let n=normalize(v.n);
    let base=pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2));
    if v.params.w<36. {return paved_ground(v,base,n,pixel);}
    if v.params.y==0. {
        let q=v.intrinsic;
        let end=abs(v.local.x)>max(abs(v.local.y),abs(v.local.z));
        let top=abs(v.local.y)>max(abs(v.local.x),abs(v.local.z));
        return embankment(v,select(select(q.xy,q.zy,end),q.xz,top),base,n,pixel);
    }
    if v.local.y<0. {return embankment(v,v.uv,base,n,pixel*abs(v.local.y));}
    let footprint=pixel*v.local.y;
    return bridge_light(v,bridge_finish(v,base,footprint),n,footprint);
}
fn paved_ground(v:Varying,base:vec3f,n:vec3f,pixel:f32)->vec3f {
    let path=paved_share(v,loam(v.intrinsic.xz*.73).x);
    var land=Land(vec3f(0.),vec3f(0.),n);
    var wall_mask=0.;
    var wall_lit=vec3f(0.);
    if path<.999 {land=land_light(v,base,n,pixel);}
    if path>0. {
        // Setts on the level, coursed rubble where the bank is walled.
        let east=bendDirection(vec3f(1.,0.,0.),v.intrinsic);
        let south=bendDirection(vec3f(0.,0.,1.),v.intrinsic);
        let vertical=dot(n,bendDirection(vec3f(0.,1.,0.),v.intrinsic));
        let wall=max(1.-smoothstep(.82,.94,vertical),1.-smoothstep(.98,1.08,v.uv.x));
        var paved=Town(vec3f(0.),vec3f(0.),n);
        if wall<1. {paved=setts(v,n,pixel,vec2f(0.,1.),v.uv.x);}
        if wall>0. {
            let q=vec2f(select(v.intrinsic.x,v.intrinsic.z,abs(dot(n,east))>abs(dot(n,south))),v.intrinsic.y);
            let rubble=vec3f(.27,.245,.215);
            let emb=embankment(v,q,rubble,n,pixel);
            wall_lit=emb;
            wall_mask=wall*path;
            paved.lit=mix(paved.lit,emb*(1.-f.air.x),wall);
            paved.albedo=mix(paved.albedo,rubble,wall);
        }
        land=Land(mix(land.lit,paved.lit,path),mix(land.albedo,paved.albedo,path),normalize(mix(land.normal,paved.normal,path)));
    }
    var shaded=under_sky(v,35u,land.lit,land.albedo,land.normal,n);
    if f.air.x>0. && path>0. {
        let day=f.air.x;
        let street_mask=path-wall_mask;
        shaded+=wet_daylight(v,land.normal,n,pixel)*street_mask;
        if wall_mask>0. {
            // Keep the carved mossy rubble courses on the quay wall under daylight
            // instead of overwriting them with flat albedo in under_sky.
            shaded=mix(shaded,wall_lit,wall_mask*day);
        }
    }
    return countryside(v,shaded,base,n,pixel);
}

// What every piece of the town starts from.
struct Ground { base:vec3f, n:vec3f, pixel:f32, visible:f32, field:vec3f }
fn town_ground(v:Varying,footprint:f32)->Ground {
    let n=normalize(v.n);
    // Ripples hide the detail of what the river mirrors, so that pass goes without.
    let pixel=footprint*select(1.,2.4,f.scene.z==3.);
    return Ground(pow(max(v.tint.rgb,vec3f(0.)),vec3f(2.2)),n,pixel,sunlit(v.p,n),lantern_field(v));
}
fn house_front(v:Varying,pixel:f32)->Town {
    let g=town_ground(v,pixel);
    if abs(v.local.y)>=max(abs(v.local.x),abs(v.local.z)) && fract(v.params.y)<.2 {
        return leads(v,g.base,g.n,g.visible,g.field);
    }
    if v.params.w>60. {return glazed_tower(v,g.base,g.n,g.pixel,g.visible,g.field);}
    return facade(v,g.base,g.n,g.pixel,g.visible,g.field);
}
fn house_trim(v:Varying,pixel:f32)->Town {
    let g=town_ground(v,pixel);
    let kind=u32(v.params.x);
    if v.params.w>60. {
        if abs(v.local.z)>=abs(v.local.x) {return entrance(v,g.base,g.n,g.pixel,g.visible,g.field);}
    } else if v.params.y<0. {return metalwork(v,g.base,g.n,g.pixel,g.visible,g.field);}
    else if kind>0u && kind<4u {return roofing(v,g.base,g.n,g.pixel,g.visible,g.field);}
    else if kind==5u {return awning(v,g.base,g.n,g.pixel,g.visible,g.field);}
    else if kind==9u {return signboard(v,g.base,g.n,g.pixel,g.visible,g.field);}
    else if kind==17u {return neon(v,g.base,g.n,g.pixel,g.visible,g.field);}
    else if kind==18u {return bills(v,g.base,g.n,g.pixel,g.visible,g.field);}
    else if (kind==11u || kind==12u) && abs(v.local.y)<.4999 {
        return steeple(v,g.base,g.n,g.pixel,g.visible,g.field);
    }
    return moulding(v,g.base,g.n,g.pixel,g.visible,g.field);
}
fn pierced_work(v:Varying,pixel:f32)->Town {
    let g=town_ground(v,pixel);
    switch u32(v.params.x) {
        case 6u: {return awning(v,g.base,g.n,g.pixel,g.visible,g.field);}
        case 7u: {return grille(v,g.base,g.n,g.pixel,g.visible,g.field);}
        case 10u: {return trailing(v,g.base,g.n,g.visible,g.field);}
        case 13u: {return dial(v,g.base,g.n,g.pixel,g.visible,g.field);}
        case 14u: {return louvres(v,g.base,g.n,g.pixel,g.visible,g.field);}
        default: {return bicycle(v,g.base,g.n,g.pixel,g.visible,g.field);}
    }
}

// Coursed stone on foundations, embankments and piers. p is metres on the face.
fn embankment(v:Varying,p:vec2f,base:vec3f,n:vec3f,pixel:f32)->vec3f {
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let aa=clamp(pixel*.62,.0011,.25);
    let row=floor(p.y/.385);
    let bx=p.x/.82+fract(row*.5);
    let id=vec2f(floor(bx),row);
    let q=vec2f((fract(bx)-.5)*.82,(fract(p.y/.385)-.5)*.385);
    let margin=min(.41-abs(q.x),.1925-abs(q.y));
    let fine=1.-smoothstep(.035,.13,pixel);
    let joint=1.-smoothstep(.004,.013+aa,margin);
    let pillow=smoothstep(0.,.055,margin);
    let tone=grain(id);
    let cloud=fibres(p*1.35+id*.13);
    let grit=gritty(p,pixel);
    let runs=fibres(vec2f(p.x*6.7,p.y*.5));
    var pigment=base*(.62+.44*tone+.30*cloud)*(1.+.36*(grit-.5));
    pigment*=1.-.30*smoothstep(.5,.86,runs);
    let moss=smoothstep(.60,.86,fibres(p*.83+9.)+.30*joint);
    pigment=mix(pigment,vec3f(.050,.068,.028)*(.6+.8*grit),.7*moss*fine);
    pigment*=1.-.60*joint*fine;
    let h=(.022*pillow+.010*fibres(p*6.1+id*3.)+.004*grit-.012*joint)*fine;
    let relief=carve(n,dpdx(v.p),dpdy(v.p),dpdx(h),dpdy(h),1.1);
    let visible=sunlit(v.p,n);
    let eye=normalize(f.eye_time.xyz-v.p);
    let wet=pow(1.-saturate(dot(relief,eye)),4.)*.35;
    let lit=pigment*town_light(lantern_field(v),relief,up,visible,1.)+roof_sky(reflect(-eye,relief),up)*wet;
    return lit*mix(vec3f(1.),f.sky_tint.rgb,.73);
}

// A mirrored ray in the unfolded map, kept just above the level of the street.
fn street_ray(ray:vec3f,at:vec3f)->vec3f {
    let up=dot(ray,bendDirection(vec3f(0.,1.,0.),at));
    return normalize(vec3f(dot(ray,bendDirection(vec3f(1.,0.,0.),at)),max(.02,up),dot(ray,bendDirection(vec3f(0.,0.,1.),at))));
}
// What a wet stone sees at street level: the fronts found in the column map,
// their lit shops and windows, or plain stone by day, then the sky. Good
// enough for a rough mirror.
// soft is 0 in standing water and 1 on stones that only are damp.
fn street_image(origin:vec3f,ray:vec3f,soft:f32)->vec3f {
    let sky=roof_sky(ray,vec3f(0.,1.,0.));
    let side=length(ray.xz);
    if side<.05 {return sky;}
    var run=.35;
    for(var i=0u;i<13u;i++) {
        run+=.42+.07*f32(i);
        var p=origin+ray*(run/side);
        if any(abs(p.xz)>vec2f(127.)) {break;}
        var c=waterCell(p.xz);
        if c.w!=2. || p.y>c.z {continue;}
        // Walk back to the near face, or the image breaks into steps.
        var far=run;
        var near=run-.42-.07*f32(i);
        for(var k=0u;k<5u;k++) {
            let t=.5*(near+far);
            let there=waterCell(origin.xz+ray.xz*(t/side));
            if there.w==2. {far=t;c=there;} else {near=t;}
        }
        p=origin+ray*(far/side);
        let h=p.y-origin.y;
        let along=p.x*.9+p.z*.45;
        // Shop lamps hang high behind the glass. The counters below stay dark.
        let shop=smoothstep(.45-.35*soft,1.9+.3*soft,h)*(1.-smoothstep(2.25-.5*soft,2.45+.5*soft,h));
        let bay=abs(fract(along*.52)-.5);
        let room=vec2f(floor(along*.52),floor(h/2.84)+floor(c.z*3.));
        let edge=.02+.10*soft;
        let lit=step(.66,grain(room))*(1.-smoothstep(.20-edge,.20+edge,bay))*step(2.84,h);
        let glow=gas_hue()*(shop*(.08+1.9*grain(room+3.)*grain(room+8.))*smoothstep(0.,.08+.30*soft,.5-bay)+lit*1.2);
        let day=vec3f(.27,.25,.22)*(.8+.4*grain(room.yy))*(1.-.6*(1.-smoothstep(.17,.23,bay))*step(2.84,h));
        return mix(mix(vec3f(.020,.021,.034)+glow,day,f.air.x),sky,smoothstep(8.,12.5,run));
    }
    return sky;
}

// Granite setts laid in segmental arches, never quite level, with water left
// standing in the low ones. They run along a street, and bank is the distance
// from the water, or what it would be if the kerb of that street were the
// quay's. Night light only: the caller adds the day.
var<private> puddled:f32;
fn setts(v:Varying,n:vec3f,pixel:f32,along:vec2f,bank:f32)->Town {
    let across=vec2f(along.y,-along.x);
    let p=vec2f(dot(v.intrinsic.xz,across),dot(v.intrinsic.xz,along));
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let east=bendDirection(vec3f(across.x,0.,across.y),v.intrinsic);
    let south=bendDirection(vec3f(along.x,0.,along.y),v.intrinsic);
    let aa=clamp(pixel*.62,.0011,.25);
    let arch=(fract(p.x/1.46)-.5)*2.;
    let sag=.34*(1.-arch*arch)+.03*(fibres(p*1.3)-.5);
    // Along the river a gutter and a granite kerb part the carriageway from
    // a pavement in small pale limestone.
    let promenade=smoothstep(3.27-aa,3.27+aa,bank)*(1.-step(6.5,bank));
    let kerb=proud(abs(bank-3.19)-.085,aa);
    let bc=(bank-2.98)/.13;
    let channel=exp(-bc*bc);
    let size=select(vec2f(.112,.108),vec2f(.071,.068),promenade>.5);
    // A stone needs four pixels, or the courses beat against the grid of the screen.
    let fine=1.-smoothstep(.15*size.y,.46*size.y,pixel);
    let row=floor((p.y+sag)/size.y);
    let sx=p.x/size.x+.5*fract(row*.5)*2.+.35*grain(vec2f(row,3.));
    let id=vec2f(floor(sx),row);
    let q=vec2f(fract(sx)-.5,fract((p.y+sag)/size.y)-.5);
    let a=grain(id);
    let b=grain(id+vec2f(41.,7.));
    let c=grain(id+vec2f(9.,83.));
    let round=.36+.10*c;
    let corner=length(max(abs(q)-vec2f(round-.12),vec2f(0.)))-.12;
    // Unresolved joints fade to the share of the paving that they cover.
    let gap=mix(.27,smoothstep(-.02,.05+aa*9.,corner),fine)*(1.-kerb);
    // Wheel ruts, settled trenches and one replaced patch in twenty.
    let settle=fibres(p*.41+5.)*.46+fibres(p*1.13+17.)*.36+fibres(p*3.1)*.18;
    let grit=gritty(p,pixel);
    var pigment=mix(vec3f(.090,.088,.095),vec3f(.205,.180,.155),a*a);
    pigment=mix(pigment,vec3f(.150,.092,.076),step(.88,b));
    pigment=mix(pigment,mix(vec3f(.215,.200,.175),vec3f(.30,.275,.235),a),promenade);
    pigment=mix(mix(vec3f(.120,.112,.108),vec3f(.235,.218,.190),promenade),pigment*(.72+.56*c)*(.8+.4*grit),fine);
    // Too small to draw, the stones still tell in bunches of a few along the arcs.
    let bunched=(1.-fine)*(1.-smoothstep(.8*size.y,2.4*size.y,pixel));
    var bunch=vec2f(0.);
    if bunched>0. {
        let arc=vec2f(sx*.37,(p.y+sag)/size.y*.67);
        let few=1.-smoothstep(.45*size.y,1.1*size.y,pixel);
        bunch=(vec2f(fibres(arc),fibres(arc+31.))-.5)*(1.-.6*few);
        bunch=(bunch+(vec2f(fibres(arc*2.4+7.),fibres(arc*2.4+53.))-.5)*few)*bunched;
        pigment*=1.+.28*bunch.x;
    }
    // A century of traffic: soot under the walls, spilt oil, chewed gum and a
    // trench or two that somebody closed with tar.
    let soil=fibres(p*.31+11.)*.6+fibres(p*1.9)*.4;
    pigment*=1.-.50*smoothstep(.44,.72,soil)-.35*smoothstep(0.,.8,-v.uv.y);
    let plot=floor(p/5.3);
    let trench=p-(plot+.5)*5.3-(vec2f(grain(plot+5.),grain(plot+19.))-.5)*2.6+.05*(vec2f(fibres(p*2.3),fibres(p*2.1+7.))-.5);
    let tar=proud(boxed(trench,vec2f(.35+.9*grain(plot+2.),.30+.55*grain(plot+31.))),aa)*step(.74,grain(plot+53.))*(1.-kerb);
    pigment=mix(pigment,vec3f(.040,.039,.043)*(.7+.6*grit),tar);
    if pixel<.03 {
        let spot=floor(p*2.7);
        let gum=length(fract(p*2.7)-.5-(vec2f(grain(spot),grain(spot+27.))-.5)*.7)/2.7-.022*grain(spot+61.);
        pigment*=1.-.45*proud(gum,aa)*step(.55,grain(spot+88.));
    }
    let joint=1.-smoothstep(.004,.012+aa,abs(fract(p.x/.94)-.5)*.94);
    pigment=mix(pigment,vec3f(.30,.285,.265)*(.75+.5*grit)*(1.-.6*joint*fine),kerb);
    pigment=mix(pigment,vec3f(.030,.027,.023),gap*.86*(1.-tar));
    let moss=gap*smoothstep(.55,.8,fibres(p*.57+31.));
    pigment=mix(pigment,vec3f(.040,.060,.022),moss*.7);
    let rain=f.storm[0].x;
    let sunny=f.air.x*(1.-rain);
    let level=mix(.36,.49,.55+.45*f.fabric.y)+.05*rain-.05*sunny;
    let stone_top=.10*(a-.5)*fine-.16*gap;
    var depth=level-settle-stone_top+.30*channel-.35*kerb-.10*promenade;
    // Cast covers over the drains, one to a stretch of street.
    let block=floor(p/8.7);
    let cover=p-(block+.5+.55*(vec2f(grain(block+3.),grain(block+71.))-.5))*8.7;
    let lid=select(1.,length(cover)-.31,grain(block)>.45 && bank>1.35 && pixel<.12);
    var stud=0.;
    if lid<.05 {
        let ring=proud(abs(lid)-.022,aa);
        let k=abs(fract(cover*13.)-.5);
        stud=max(ring,(1.-smoothstep(.20,.30+aa*13.,max(k.x,k.y)))*step(lid,-.045)*fine);
        pigment=mix(pigment,vec3f(.060,.052,.047)*(.7+.9*stud),proud(lid-.02,aa));
        depth=min(depth,-.02+.03*(1.-stud));
    }
    let puddle=smoothstep(-.004,.020+aa*.1,depth)*(1.-f.weather.y);
    let damp=max(puddle,smoothstep(-.20,0.,level-settle)*(1.-.55*sunny));
    pigment*=mix(1.,.55,damp)*mix(1.,.40,puddle)*(1.+.7*sunny);
    // Leaves blow into the corners and stick to the wet stone.
    let drift_in=smoothstep(.05,.7,-v.uv.y)+.55*channel;
    if pixel<.035 {
        if drift_in>.03 {
            let grid=p*4.1;
            let home=floor(grid);
            let s=grain(home+13.);
            let spin=vec2f(cos(s*6.28),sin(s*6.28));
            let o=(fract(grid)-.5-(vec2f(grain(home+42.),grain(home-9.))-.5)*.55)/4.1;
            let w=vec2f(dot(o,spin),dot(o,vec2f(spin.y,-spin.x)));
            // Longer than wide, with blunt lobes and one edge curled.
            let turn=atan2(w.y,w.x);
            let shape=length(w*vec2f(1.7,1.)+vec2f(9.*w.y*w.y,0.))-(.034+.004*cos(turn*7.))*(.6+.6*s);
            let leaf=proud(shape,aa)*step(1.-.62*drift_in,grain(home+5.));
            let hue=mix(vec3f(.24,.10,.035),vec3f(.40,.25,.075),grain(home+27.))*(.7+.5*grit);
            pigment=mix(pigment,hue*(1.-.5*facade_line(w.y,.002,aa)),leaf);
            depth=mix(depth,-.05,leaf);
        }
        // Here and there a flyer that the rain has glued to the stones.
        let post=floor(p*.41);
        let luck=grain(post+91.);
        if luck>.66 {
            let way=vec2f(cos(luck*71.),sin(luck*71.));
            let u=(fract(p*.41)-.5-(vec2f(grain(post+7.),grain(post+23.))-.5)*.8)/.41+.03*(vec2f(fibres(p*9.),fibres(p*9.+5.))-.5);
            let t=vec2f(dot(u,way),dot(u,vec2f(way.y,-way.x)));
            let flyer=proud(boxed(t,vec2f(.105,.148)),aa);
            let print=step(.55,fract(t.y*36.))*step(abs(t.x),.085)*step(abs(t.y+.03),.09)*fine;
            pigment=mix(pigment,mix(vec3f(.40,.37,.31),vec3f(.34,.13,.09),step(.88,luck))*(.62+.5*grit)*(1.-.6*print),flyer*.88);
            depth=mix(depth,-.04,flyer);
        }
    }
    // Whoever crosses leaves wet soles behind, or dents in the snow.
    let tread=trodden(v.intrinsic,pixel);
    let soaked=wet_print(tread,v.intrinsic,pixel);
    let dented=dent(tread,.012,pixel);
    let left=f.weather.y*unfilled(tread);
    pigment*=1.-.42*soaked;
    // Domed heads, each stone with its own tilt.
    let dome_n=q*smoothstep(.10,.46,max(abs(q.x),abs(q.y)))*1.15+(vec2f(b,c)-.5)*.17+(grit-.5)*.10;
    let drift=vec2f(fibres(p*7.+f.eye_time.w*.21),fibres(p*7.3-f.eye_time.w*.17+9.))-.5;
    var ripple=drift*.012;
    if rain>.001 && puddle>0. {ripple+=rain_ripples(v.intrinsic.xz,pixel).xy*(.3*rain);}
    let tilt=mix((dome_n*fine+bunch*.065)*(1.-.8*tar),ripple,puddle);
    let print=bendDirection(vec3f(dented.slope.x,0.,dented.slope.y),v.intrinsic)*(.5*left);
    let relief=normalize(n+east*tilt.x+south*tilt.y+print);
    let occluded=1.+.62*clamp(v.uv.y,-1.,0.);
    let film=max(mix(.55*damp+.20+.25*rain,1.,puddle),.9*soaked);
    puddled=film;
    let snow=f.weather.y*(.82-.3*gap)-.58*dented.floor*left;
    let day=f.air.x;
    if day>.99 {return Town(vec3f(0.),mix(pigment,vec3f(.6),snow),relief);}

    let eye=normalize(f.eye_time.xyz-v.p);
    // Unresolved stones widen the lobe instead of flickering.
    let rough=mix(mix(.34,.44,1.-fine),.075,puddle);
    let lamps=street_lamps(v,relief,eye,rough*rough,.03,true);
    // The hoods of the lanterns throw most of their light down here.
    var lit=(pigment*town_light(lamps.field*1.8,relief,up,0.,occluded*(1.-.45*gap))+lamps.shine*film)*(1.-day);
    let flat=normalize(mix(relief,up,.55*(1.-puddle)));
    let ray=reflect(-eye,flat);
    let grazing=.028+.90*pow(1.-saturate(dot(flat,eye)),5.);
    if pixel<.22 {
        lit+=street_image(v.intrinsic,street_ray(ray,v.intrinsic),1.-puddle)*grazing*film*mix(.62,1.,puddle)*(1.-day)*occluded;
    } else {lit+=roof_sky(ray,up)*grazing*.45*film*(1.-day);}
    return Town(mix(lit,vec3f(.19,.21,.29)*town_light(lamps.field,normalize(n+print),up,0.,1.)*3.*(1.-day),snow),mix(pigment,vec3f(.6),snow),relief);
}
// The sky and the sun in the film of water that setts() has just laid.
fn wet_daylight(v:Varying,relief:vec3f,n:vec3f,pixel:f32)->vec3f {
    let day=f.air.x;
    if day<=0. {return vec3f(0.);}
    let up=bendDirection(vec3f(0.,1.,0.),v.intrinsic);
    let eye=normalize(f.eye_time.xyz-v.p);
    let puddle=smoothstep(.75,1.,puddled);
    let flat=normalize(mix(relief,up,.55*(1.-puddle)));
    let grazing=.028+.88*pow(1.-saturate(dot(flat,eye)),5.);
    let ray=reflect(-eye,flat);
    var seen=vec3f(0.);
    if pixel<.22 {seen=street_image(v.intrinsic,street_ray(ray,v.intrinsic),1.-puddle);} else {seen=roof_sky(ray,up)*.45;}
    let sky=seen*grazing*mix(.22,.95,puddle)*(1.+.62*clamp(v.uv.y,-1.,0.));
    let hv=eye+f.moon.xyz;
    let lobe=saturate(dot(relief,hv*inverseSqrt(max(1e-8,dot(hv,hv)))));
    let sun=key_colour()*pow(lobe,mix(28.,220.,puddle))*sunlit(v.p,n)*.55;
    return (sky+sun)*puddled*puddled*day*mix(vec3f(1.),f.sky_tint.rgb,.73);
}
