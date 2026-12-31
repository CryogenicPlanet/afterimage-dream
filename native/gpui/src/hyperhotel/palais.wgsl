// A flower with two rings of satin stitch and a scroll between the blooms.
// Fade the thin cords at grazing angles before they collapse to one pixel.
fn palais_brocade(p:vec2f,px:f32)->vec3f{
    let q=abs(fract(p+.5)-.5);
    let r=length(q);
    let a=atan2(q.x,q.y+.0001);
    let leaf=.5+.5*cos(6.*a);
    let outer=.142+.092*leaf;
    let inner=.061+.046*(1.-leaf);
    let bud=length((q-.5)*vec2f(1.,.92));
    let vine=length((q-vec2f(.266,.273))*vec2f(1.,1.38));
    let ink=min(min(abs(r-outer),abs(r-inner)),min(abs(bud-.097),abs(vine-.061)));
    let line=1.-smoothstep(.004,.012+px,ink);
    let core=1.-smoothstep(.023,.042+px,min(r,bud*.77));
    let fill=1.-smoothstep(outer-.019,outer+.005+px,r);
    let thread=sin(a*36.-r*13.);
    let roll=1.-smoothstep(.019,.13,px);
    return vec3f(fill*(.43+.2*thread*roll),line*roll,core*roll);
}
// The cut velvet ground shows through the satin figure. Alternating rows
// of ogees form a half-drop repeat, with palm leaves on a curved stem.
fn palais_velvet(p:vec2f,px:f32)->f32{
    let t=p*vec2f(2.57,1.73);
    let q=fract(t+vec2f(.5*round(t.y),0.)+.5)-.5;
    let x=abs(q.x);
    let y=q.y;
    let edge=.242+.21*cos(6.28318*y);
    let stem=.184*(1.+sin(y*9.+.41))*.5;
    let width=.083+.013*sin(y*22.);
    let leaf=length(vec2f(x-stem,y+.009)*vec2f(1.,.37));
    let tip=abs(length(vec2f(x,y-.264)*vec2f(1.6,.94))-.094);
    let bud=length(vec2f(x-.226,y+.056)*vec2f(1.,.62));
    let shape=min(min(abs(x-edge),abs(leaf-width)),min(tip,abs(bud-.065)));
    let fine=1.-smoothstep(.007,.014+px*1.9,shape);
    let vein=.5+.5*cos(x*67.+y*33.);
    let silk=(1.-smoothstep(width-.01,width+.01,leaf))*(.48+.37*vein);
    let petal=(1.-smoothstep(.051,.071,bud))*.45;
    return (.51*fine+silk+petal)*(1.-smoothstep(.008,.05,px));
}
fn palais(v:Varying,base:vec3f,n:vec3f,pixel:f32,style:u32)->vec3f{
    // Repeated cells use the same pitch as Visit::origin. The nearest
    // bay is folded into one quadrant to light all four faces identically.
    let step=275941./16384.;
    let uv=(fract((v.p.xz-76.)/step+.5)-.5)*step;
    let q=abs(uv);
    let x=min(q.x,q.y);
    let z=max(q.x,q.y);
    let y=v.p.y-216.;
    let power=.074+.926*f.weather.x;
    let near_wall=vec2f(x-3.03,z-4.54);
    let sconce=1./(.38+dot(near_wall,near_wall)+.71*(y-2.12)*(y-2.12));
    let pool=vec2f(x-3.11,z-3.11);
    let overhead=exp(-.44*dot(pool,pool));
    let hall=vec2f(x,z-6.62);
    let doorway=exp(-.49*dot(hall,hall));
    let cab=exp(-1.69*x*x-1.7*(z-1.38)*(z-1.38));
    let local=vec3f(uv.x,y,uv.y);
    let grain_uv=select(select(local.zy,local.xy,abs(n.z)>abs(n.x)),uv,abs(n.y)>.65);
    let seed=grain(floor(grain_uv*vec2f(386.,295.)));
    let fibre=(seed-.5)*(1.-smoothstep(.009,.048,pixel));
    var out=vec3f(0.);
    if style==89u {
        let along=select(x,z,z>4.8);
        let outer=max(4.8-z,1.25-x);
        let edge=min(z-1.52,outer);
        let aa=clamp(.69*pixel,.0005,.036);
        let flower=palais_brocade(uv*(52./step),aa*2.83);
        let border=abs(edge-.31);
        let braid=sin(along*36.)*.032;
        let cord=min(abs(border-.095),abs(border-.118));
        let stitch=(1.-smoothstep(.002,.007+aa,min(cord,abs(border-abs(braid)))))*(1.-smoothstep(.01,.081,pixel));
        let silk=vec3f(.81,.44,.158)*(.088*flower.y+.29*flower.z+.37*stitch);
        let ground=base*(1.+.4*flower.x)*(.71+.42*fibres(uv*4.));
        let shadow=.18+.82*smoothstep(.0,.36,edge);
        let gloss=.34+1.08*overhead+.9*doorway+.81*cab+.78*sconce;
        let bottom=ground*select(1.,.38,border<.14)+silk;
        let line=dot(pool,vec2f(.34,.89))+.49;
        let hue=.5+.5*cos(vec3f(0.,2.09,4.18)+line*9.);
        let cut=exp(-7.*line*line)*overhead*.082*pow(seed,3.);
        out=bottom*gloss*shadow*(1.+.48*fibre)+hue*hue*cut;
    }else if style==90u {
        let fig=palais_velvet(grain_uv,pixel);
        let field=fibres(grain_uv*vec2f(8.,3.));
        let beaten=base*(.81+.24*field+fig*.49)+vec3f(.67,.35,.13)*(.029*fig);
        let shade=.18+.53*doorway+.23*overhead+.16*cab;
        let edge=.47+.53*smoothstep(1.08,1.61,y);
        let cone=1.+.32*sin(y*6.47)*exp(-abs(x-3.)*2.);
        let warm=vec3f(1.,.64,.46)*sconce*.93*cone;
        out=beaten*(shade+warm+v.params.z)*edge*(1.+.26*fibre);
        if v.params.z>.29{
            // Acid-etched reeded glass sits behind the scissor grille.
            let frost=.5+.5*cos(grain_uv.x*179.6+.36*field);
            let reed=pow(frost,6.)*(1.-smoothstep(.006,.024,pixel));
            let center=exp(-1.45*(y-2.09)*(y-2.09));
            let radial=exp(-3.*(x-.52)*(x-.52));
            let etch=.42+.16*frost+.27*reed+.23*fig+.14*field;
            out=base*etch*(.21+center*(.36+.57*radial))*(1.+.32*fibre);
        }
    }else{
        let eye=normalize(f.eye_time.xyz-v.p);
        let ray=reflect(-eye,n);
        let facing=saturate(abs(dot(n,eye)));
        let rim=pow(1.-facing,3.);
        let metal=v.params.y;
        let emit=v.params.z;
        let rough=v.params.x;
        let wall=vec3f(1.,.72,.49);
        let fall=.25+.57*doorway+.63*overhead+.58*cab+sconce*.82;
        let bounce=mix(vec3f(.19,.18,.24),wall,clamp(fall*.9,.17,.87));
        let lamp=gallery_light(ray,rough);
        let scratch=fibres(grain_uv*vec2f(28.,3.));
        let glint=pow(saturate(.5+.5*cos(ray.y*24.+ray.x*6.+ray.z*4.)),14.);
        let window=pow(saturate(.5+.5*cos(ray.x*8.5+ray.z*5.3+.75)),3.)*glint;
        let reflection=lamp*.69+wall*(window*1.53+.11+.21*rim);
        let angle=.52+.48*max(0.,dot(n,normalize(vec3f(-.5,1.,.38))));
        let occlusion=.54+.46*smoothstep(.0,.28,y);
        let bark=grain_uv*vec2f(61.,2.36)+vec2f(1.64*scratch,0.);
        let burl=.79+.37*fibres(bark);
        let wood=mix(burl,1.,metal);
        let paint=base*(.81+.34*scratch)*wood*angle*(bounce*fall+.17);
        let polish=mix(vec3f(.047),base,metal);
        let clearcoat=(1.-rough)*(1.-rough)*(.83+.71*metal+.38*rim);
        out=occlusion*(paint*(1.-.74*metal)+polish*reflection*clearcoat+base*emit);
        if style==92u{
            let facet=grain(floor(v.uv*vec2f(10.,6.)));
            let colour=.5+.5*cos(vec3f(0.,2.094,4.188)+dot(ray,vec3f(5.7,5.8,6.7))+facet*4.7);
            let prism=pow(facet,4.)*(.1+1.51*glint);
            out=base*(emit*(.61+.47*facing)+reflection*.49+facet*.12)+colour*colour*prism;
            if metal>.3{
                out=base*(.21+.82*rim+.43*facet)+reflection*metal*.52+colour*colour*prism*.41;
            }
        }
        out*=1.+fibre*.09;
    }
    let fog=1.-exp(-.02*max(0.,length(f.eye_time.xyz-v.p)-4.)*f.air.y);
    return mix(out,vec3f(.081,.042,.053),fog)*power+base*f.weather.w;
}
