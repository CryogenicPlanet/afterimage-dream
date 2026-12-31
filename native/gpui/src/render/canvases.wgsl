// What hangs on the walls. The whole part of uv.x names the picture and ten
// more makes a photograph of it. Everything is drawn in the picture's own
// frame, y up, and softens to the width of a pixel.
fn dab(d:f32,soft:f32)->f32 {return 1.-smoothstep(-soft,soft,d);}
fn strokes(p:vec2f)->f32 {
    return .55*fibres(p)+.29*fibres(p*2.13+7.1)+.16*fibres(p*4.41+3.7);
}
// A ball lit from the upper left. Returns its shade, or -1 outside.
fn ball(q:vec2f,c:vec2f,r:vec2f)->f32 {
    let d=(q-c)/r;
    let h=1.-dot(d,d);
    if h<=0. {return -1.;}
    return saturate(.10+.95*dot(vec3f(d,sqrt(h)),vec3f(-.53,.56,.64)));
}
fn lake(q:vec2f,soft:f32)->vec3f {
    let shore=.36;
    let water=q.y<shore;
    let ripple=.010*(strokes(vec2f(q.x*9.,q.y*90.))-.5);
    let p=vec2f(q.x+select(0.,ripple*2.,water),select(q.y,2.*shore-q.y+ripple,water));
    let cloud=smoothstep(.46,.74,strokes(vec2f(p.x*3.1+1.3*p.y,p.y*8.)));
    var c=mix(vec3f(.72,.47,.24),vec3f(.17,.26,.35),smoothstep(.40,.92,p.y+.10*p.x));
    c=mix(c,vec3f(.80,.62,.42),.72*cloud);
    let far=.66+.17*exp(-18.*(p.x-.62)*(p.x-.62))+.11*(strokes(vec2f(p.x*8.,2.))-.5)+.03*fibres(vec2f(p.x*51.,1.));
    let crag=strokes(vec2f(p.x*19.+p.y*23.,p.y*11.-p.x*9.));
    let snow=smoothstep(.42,.62,crag+1.6*(p.y-.68));
    c=mix(c,mix(vec3f(.13,.15,.20),vec3f(.74,.62,.52),snow),dab(p.y-far,soft));
    let hill=.45+.10*strokes(vec2f(p.x*4.+3.,5.))+.05*fibres(vec2f(p.x*23.,8.));
    c=mix(c,vec3f(.055,.075,.052)*(.6+1.3*strokes(p*31.)),dab(p.y-hill,soft));
    if water {c=c*vec3f(.60,.66,.68)+.05*smoothstep(.62,.78,strokes(vec2f(q.x*5.,q.y*120.)));}
    // Two firs and a boat close to the painter.
    for(var i=0;i<3;i++) {
        let x=array<f32,3>(.09,.18,.94)[i];
        let tall=array<f32,3>(.90,.70,.62)[i];
        let taper=(tall-q.y)*.16*(.62+.6*fibres(vec2f(q.x*30.,q.y*44.)));
        if q.y<tall {c=mix(c,vec3f(.022,.028,.018)*(.6+1.2*strokes(q*47.)),dab(abs(q.x-x)-taper,soft+.004));}
    }
    let bank=.13+.05*strokes(vec2f(q.x*7.,3.))-.09*q.x;
    c=mix(c,vec3f(.060,.045,.022)*(.5+1.5*strokes(q*vec2f(40.,70.))),dab(q.y-bank,soft+.003));
    let hull=max(abs(q.x-.60)-.052+.5*max(.27-q.y,0.),abs(q.y-.262)-.012);
    return mix(c,vec3f(.09,.035,.018),dab(hull,soft));
}
// Only what one lamp caught, a brow, a cheek and a collar. The rest went down
// into the varnish long ago.
fn founder(q_in:vec2f,soft:f32)->vec3f {
    let q=vec2f((q_in.x-.5)*.77,q_in.y);
    let touch=strokes(q*vec2f(46.,31.)+vec2f(q.y,-q.x)*19.);
    let glow=q-vec2f(.13,.66);
    var c=vec3f(.022,.014,.009)*(.5+1.1*strokes(q*9.))+vec3f(.052,.031,.016)*exp(-8.*dot(glow,glow));
    let shoulder=.45-1.05*q.x*q.x-.30*smoothstep(.25,.42,abs(q.x));
    c=mix(c,vec3f(.0085,.0075,.009)*(.7+.9*touch),.92*dab(q.y-shoulder,soft+.022));
    let collar=max(abs(q.x+.008)-.010-.17*(q.y-.24),abs(q.y-.40)-.075);
    c=mix(c,vec3f(.27,.215,.150)*(.45+.75*smoothstep(.05,-.07,q.x))*(.6+.6*touch),dab(collar,soft+.012));
    let d=(q-vec2f(0.,.625))/vec2f(.104,.150);
    let far=dot(d,d);
    if far<1.5 {
        let n=normalize(vec3f(d,sqrt(max(.02,1.-far))));
        // The light is high on the left and most of the face is out of it.
        let light=smoothstep(.34,1.02,dot(n,vec3f(-.62,.44,.65))+.16*(touch-.5));
        var skin=mix(vec3f(.020,.011,.007),vec3f(.35,.190,.105),light);
        skin+=vec3f(.045,.006,.002)*exp(-9.*dot(d-vec2f(-.40,-.18),d-vec2f(-.40,-.18)));
        // One shadow under the brow serves for both eyes.
        let socket=vec2f(d.x+.05,(d.y-.12-.05*d.x)/.17);
        skin*=1.-.74*exp(-socket.y*socket.y)*smoothstep(.95,.2,abs(d.x))*(1.-.45*exp(-60.*(d.x+.02)*(d.x+.02)));
        let ridge=(d-vec2f(-.03,-.10))/vec2f(.055,.20);
        skin+=vec3f(.11,.062,.034)*exp(-dot(ridge,ridge));
        let cheek=(d-vec2f(.11,-.13))/vec2f(.10,.17);
        skin*=1.-.45*exp(-dot(cheek,cheek));
        // Whiskers and hair are the same grey scumble.
        let beard=smoothstep(-.26,-.52,d.y+.22*d.x*d.x-.10*touch);
        let crown=smoothstep(.56,.76,d.y+.42*d.x*d.x-.08*d.x);
        let grey=vec3f(.110,.092,.074)*(.12+1.1*light)*(.45+1.1*touch);
        skin=mix(skin,grey,max(.85*beard,.9*crown));
        c=mix(c,skin,1.-smoothstep(.72,1.18,far+.22*(touch-.5)+.30*smoothstep(-.2,.9,d.x)));
    }
    return c;
}
fn herbarium(q:vec2f,soft:f32,kind:f32)->vec3f {
    var c=vec3f(.70,.60,.43)*(.93+.12*strokes(q*5.));
    let bend=.5+.05*sin(q.y*4.2+kind);
    if q.y>.17 && q.y<.68 {c=mix(c,vec3f(.13,.19,.075),dab(abs(q.x-bend)-.007,soft));}
    for(var i=0;i<5;i++) {
        let k=f32(i);let s=select(-1.,1.,i%2==0);
        let root=vec2f(.5+.05*sin((.24+.085*k)*4.2+kind),.24+.085*k);
        let turn=.55+.12*k;
        let d=(q-root)*vec2f(s*.78,1.);
        let along=(d.x*cos(turn)+d.y*sin(turn))/(.27-.026*k);
        let across=(-d.x*sin(turn)+d.y*cos(turn))/(.27-.026*k);
        let edge=abs(across)-.17*sin(3.14*saturate(along))*(1.+.12*sin(along*39.));
        let rib=dab(abs(across)-.008,soft*4.)+.4*dab(abs(fract(along*7.-abs(across)*4.)-.5)-.06,.10);
        let leaf=mix(vec3f(.105,.20,.085),vec3f(.24,.33,.14),along)*(1.-.34*rib);
        if along>0. && along<1. {c=mix(c,leaf,dab(edge,soft*4.));}
    }
    // Overlapping petals, the back ring first.
    let center=vec2f(.5+.05*sin(2.9+kind),.735);
    let d=(q-center)*vec2f(.78,1.);
    let r=length(d);let a=atan2(d.x,d.y);
    let ink=select(vec3f(.56,.085,.075),vec3f(.30,.17,.44),kind>4.);
    for(var i=0;i<3;i++) {
        let reach=.185-.045*f32(i);
        let lobes=5.+f32(i);
        let lobe=abs(sin(.5*lobes*(a+.7*f32(i)+kind)));
        let edge=r-reach*(.62+.38*sqrt(lobe));
        let shade=(.62+.62*r/reach)*(.80+.28*lobe)*(.86+.24*fibres(vec2f(a*40.,r*30.)));
        c=mix(c,mix(ink,vec3f(.76,.50,.42),.10*f32(i)+.35*smoothstep(.5,1.,r/reach))*shade,dab(edge,soft));
    }
    c=mix(c,vec3f(.50,.31,.05)*(.6+.7*fibres(q*160.)),dab(r-.026,soft));
    let line=min(abs(q.y-.088)-.006,abs(q.y-.060)-.003);
    let word=step(.38,fibres(vec2f(q.x*90.,3.)))*step(abs(q.x-.5),.19);
    return mix(c,vec3f(.09,.06,.04),.8*word*dab(line,soft));
}
fn clipper(q:vec2f,soft:f32)->vec3f {
    let gap=exp(-9.*dot(q-vec2f(.33,.66),q-vec2f(.33,.66)));
    let sky=strokes(vec2f(q.x*3.+q.y*2.,q.y*5.-q.x));
    var c=mix(vec3f(.060,.072,.078),vec3f(.36,.33,.27),smoothstep(.34,.74,sky));
    c+=vec3f(.55,.33,.12)*gap*(.4+.8*sky);
    let deck=vec2f((q.x-.56)*cos(.10)+(q.y-.33)*sin(.10),(q.y-.33)*cos(.10)-(q.x-.56)*sin(.10));
    for(var m=0;m<3;m++) {
        let x=-.135+.13*f32(m);
        let tall=array<f32,3>(.40,.47,.36)[m];
        if deck.y>0. && deck.y<tall {c=mix(c,vec3f(.030,.020,.013),dab(abs(deck.x-x)-.003,soft));}
        for(var i=0;i<3;i++) {
            let low=.055+.123*f32(i);
            if low+.10>tall {continue;}
            let u=(deck.y-low)/.108;
            let half=.062-.012*f32(i)-.008*u;
            let belly=deck.x-x+.030*sin(3.14*saturate(u));
            let light=.42+.55*smoothstep(.07,-.06,belly)+.25*(strokes(deck*70.)-.5);
            if u>0. && u<1. {c=mix(c,vec3f(.69,.57,.41)*light,dab(abs(belly)-half,soft));}
        }
    }
    let hull=max(abs(deck.x)-.205-.35*deck.y,max(-deck.y-.075,deck.y-.018-.30*deck.x*deck.x));
    c=mix(c,vec3f(.026,.018,.014),dab(hull,soft));
    c=mix(c,vec3f(.44,.32,.16),dab(max(abs(deck.y+.006)-.004,abs(deck.x)-.20),soft));
    // Seas pile up towards the viewer.
    for(var i=0;i<5;i++) {
        let k=f32(i);
        let top=.29-.060*k+(.020+.011*k)*sin(q.x*(17.-2.2*k)+k*2.1)+.035*(strokes(vec2f(q.x*(12.-k),k*3.))-.5);
        let depth=(top-q.y)/.09;
        let foam=dab(depth*.09-.007-.018*fibres(vec2f(q.x*60.,k)),soft);
        let sea=mix(vec3f(.075,.115,.105),vec3f(.015,.030,.034),saturate(depth))*(.6+.9*strokes(vec2f(q.x*30.,q.y*70.)));
        c=mix(c,mix(sea,vec3f(.52,.50,.43),foam*.75),dab(q.y-top,soft));
    }
    return c;
}
fn elevation(q:vec2f,soft:f32)->vec3f {
    let paper=vec3f(.64,.55,.40)*(.92+.13*strokes(q*4.));
    let p=vec2f(abs(q.x-.5),q.y);
    var ink=0.;
    let hair=.0016;
    // Ground, storeys, cornice and the slope of the mansard.
    for(var i=0;i<5;i++) {
        let y=array<f32,5>(.16,.31,.44,.56,.64)[i];
        ink=max(ink,dab(abs(q.y-y)-hair,soft)*step(p.x,.40));
    }
    let roof=.40-.36*(q.y-.64);
    let body=q.y>.16 && q.y<.64;
    if body {ink=max(ink,dab(abs(p.x-.40)-hair,soft));}
    if q.y>.64 && q.y<.77 {
        ink=max(ink,max(dab(abs(p.x-roof)-hair,soft),.40*step(p.x,roof)));
    }
    ink=max(ink,dab(abs(q.y-.77)-hair,soft)*step(p.x,.353));
    if p.x<.385 && body {
        let bay=vec2f((fract(p.x*13.+.5)-.5)/13.,0.);
        let floor_y=select(select(select(.495,.375,q.y<.44),.235,q.y<.31),.60,q.y>.56);
        let tall=select(select(.036,.044,q.y<.44),.050,q.y<.31)*select(1.,.45,q.y>.56);
        let win=max(abs(bay.x)-.013,abs(q.y-floor_y)-tall);
        ink=max(ink,max(dab(abs(win)-hair,soft),.62*dab(win+.003,soft)));
    }
    // Centre pavilion with its dome and flag.
    if p.x<.075 && q.y<.79 && q.y>.16 {
        ink=max(ink,max(dab(abs(p.x-.074)-hair*1.4,soft),.16));
        ink=max(ink,.85*dab(max(p.x-.022,q.y-.27),soft));
    }
    let dome=length(vec2f(p.x,(q.y-.77)*.72))-.076;
    if q.y>.77 {ink=max(ink,max(dab(abs(dome)-hair,soft),.55*dab(dome,soft)));}
    if q.y>.87 && q.y<.95 {ink=max(ink,dab(p.x-.0014,soft));}
    // Dimension lines and the draughtsman's lettering.
    ink=max(ink,.7*dab(abs(q.y-.10)-.0009,soft)*step(p.x,.40));
    let word=step(.42,fibres(vec2f(q.x*120.,9.)))*step(p.x,.16);
    ink=max(ink,.75*word*dab(abs(q.y-.055)-.010,soft));
    let wash=vec3f(.80,.70,.62)*step(p.x,.40)*f32(body)+vec3f(1.)*(1.-step(p.x,.40)*f32(body));
    return mix(paper*mix(vec3f(1.),wash,.35),vec3f(.055,.042,.040),.88*ink);
}
fn larder(q:vec2f,soft:f32)->vec3f {
    let cloth=.33+.012*sin(q.x*9.);
    var c=vec3f(.040,.026,.017)*(.5+1.2*strokes(q*7.))+vec3f(.10,.058,.026)*saturate(.7-q.x)*q.y;
    let fold=strokes(vec2f(q.x*13.+q.y*5.,q.y*4.));
    c=mix(c,mix(vec3f(.14,.11,.085),vec3f(.62,.54,.43),smoothstep(.30,.72,fold+.25*(.5-q.x))),dab(q.y-cloth,soft+.003));
    // Decanter behind, then fruit from back to front.
    let d=q-vec2f(.72,.30);
    let dw=d.y/.19-.55;
    let wide=select(.085*sqrt(max(0.,1.-dw*dw)),.020+.012*smoothstep(.36,.42,d.y),d.y>.24);
    let glass=.35+.65*smoothstep(.05,-.06,d.x);
    if d.y>.0 && d.y<.42 {
        c=mix(c,mix(vec3f(.062,.010,.010),vec3f(.10,.075,.055)*glass,smoothstep(.15,.17,d.y)),dab(abs(d.x)-wide,soft));
        let glint=(d-vec2f(-.045,.11))/vec2f(.009,.05);
        c+=vec3f(.70,.62,.50)*exp(-dot(glint,glint));
    }
    for(var i=0;i<18;i++) {
        let k=f32(i);
        var at=vec4f(.40,.40,.080,.082);
        var hue=vec3f(.52,.115,.045);
        if i==1 {at=vec4f(.265,.375,.074,.070);hue=vec3f(.62,.40,.055);}
        if i==2 {at=vec4f(.165,.300,.082,.056);hue=vec3f(.66,.47,.070);}
        if i>2 {
            let row=floor((k-3.)/4.);
            at=vec4f(.455+.047*(k-3.-4.*row)+.016*row,.345-.040*row+.012*sin(k*5.),.028,.029);
            hue=vec3f(.115,.030,.085);
        }
        let b=ball(q,at.xy,at.zw);
        if b>=0. {
            let shine=pow(b,22.);
            c=mix(hue*.10,hue,b)*(.82+.3*strokes(q*44.))+shine*vec3f(.55,.48,.38);
        }
    }
    return c;
}
fn painting(uv:vec2f,pixel:f32)->vec3f {
    let subject=u32(max(uv.x,0.));
    let kind=subject%10u;
    let soft=max(.0012,1.4*pixel);
    // The brush drags every edge a little.
    let drag=.007*(vec2f(fibres(uv*vec2f(71.,23.)),fibres(uv*vec2f(19.,83.)))-.5);
    let q=vec2f(fract(uv.x),uv.y)+drag*select(1.,.12,kind==2u||kind==8u||kind==6u);
    var c:vec3f;
    switch kind {
        case 0u: {c=lake(q,soft);}
        case 1u: {c=founder(q,soft);}
        case 2u,8u: {c=herbarium(q,soft,f32(kind));}
        case 5u: {c=clipper(q,soft);}
        case 6u: {c=elevation(q,soft);}
        default: {c=larder(q,soft);}
    }
    if subject>=10u {
        let grey=pow(max(dot(c,vec3f(.30,.59,.11)),0.),.82);
        let fade=.62+.5*smoothstep(0.,.10,min(min(q.x,1.-q.x),min(q.y,1.-q.y)));
        return mix(vec3f(.045,.028,.018),vec3f(.78,.63,.44),saturate(grey*1.35))*fade;
    }
    // A century of varnish and candle smoke. It has browned the oils more than
    // the prints under their glass, and settled into the corners.
    let oil=kind!=2u && kind!=8u && kind!=6u;
    let smoke=strokes(q*3.+f32(subject));
    let middle=q-vec2f(.5,.54);
    let corner=select(0.,smoothstep(.10,.46,dot(middle,middle)),oil);
    let brown=mix(vec3f(1.),select(vec3f(.93,.76,.50),vec3f(.80,.57,.31),oil),.35+.35*smoke);
    return c*brown*(1.-.55*corner)*(.92+.16*fibres(q*vec2f(210.,190.)));
}
