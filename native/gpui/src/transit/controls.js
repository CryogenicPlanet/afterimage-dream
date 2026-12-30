// Route points are [x,z] or [x,y,z]. Parts and joints are ordinary
// declarative values. Native simulation evaluates motion at 60 Hz.
function joint(parts,options={}) {
  if (!Array.isArray(parts)) parts=[parts]
  return {articulation:{...options,parts:parts.flat(4)}}
}
function checkWireSolid(source,options){
  if(Array.isArray(source?.vertices) && Object.hasOwn(options,"solid") && options.solid!==false)
    throw Error("A projected wire is light. Omit solid or use solid:false.")
}
function motionBody(source){
  if(Array.isArray(source?.vertices))return {body:source,joints:[],solid:false}
  if(typeof source==="string")return {body:source.toLowerCase(),joints:[]}
  if(!Array.isArray(source))source=[source]
  const all=source.flat(5)
  return {body:all.filter(p=>!p.articulation),joints:all.filter(p=>p.articulation).map(p=>p.articulation)}
}
function motionRoute(route,options) {
  if(typeof route==="string"){
    route=route.toLowerCase()
    if(!["street","aisle","bridge"].includes(route))throw Error("Use street, bridge, aisle or an array of points.")
    return route
  }
  if(!Array.isArray(route))throw Error("Use [x,z], [x,y,z], a path of points or a road name.")
  if(typeof route[0]==="number")route=[route]
  const path=route.map(p=>{
    if(!Array.isArray(p)||p.length<2||p.length>3||!p.every(Number.isFinite))throw Error("Points are [x,z] or [x,y,z].")
    return p.length===2?[p[0],0,p[1]]:p
  })
  if(path.length===1){
    const [x,y,z]=path[0]
    path.push([x,y,z+.02])
    options.speed=0
  }
  return path
}
function motionIndex(name){
  if(typeof name!=="string"||!name.trim())throw Error("Motion needs a name.")
  return (w.environment.motion??[]).findIndex(a=>a.name.toLowerCase()===name.trim().toLowerCase())
}
function motion(name){
  const i=motionIndex(name)
  if(i<0)throw Error("Unknown motion "+name+". Create it with animate first.")
  return w.environment.motion[i]
}
function animate(name,source,route="aisle",options={}){
  const i=motionIndex(name)
  if(!options||typeof options!=="object"||Array.isArray(options))throw Error("Motion options must be an object.")
  const settings={...options}
  route=motionRoute(route,settings)
  checkWireSolid(source,settings)
  const parts=motionBody(source)
  const outside=route==="street"||route==="bridge"
  const trainBody=parts.body==="train"
  const track=trainBody&&(outside||Array.isArray(route))
  const see=settings.watch??(outside && i<0)
  delete settings.watch
  const next={
    scale:outside && trainBody ? .72 : 1,
    speed:outside?trainBody?7:4:1.25,travel:outside||route==="aisle"?"shuttle":"once",
    rails:track,...settings,...parts,name:name.trim(),route
  }
  if(!w.environment.motion)w.environment.motion=[]
  w.environment.motion[i<0?w.environment.motion.length:i]=next
  if(see&&!edits.some(e=>e.kind==="roam"))watch(name)
}
function retime(name,patch) {
  const m=motion(name)
  if(typeof patch==="number")patch={speed:patch}
  if(!patch||typeof patch!=="object"||Array.isArray(patch))throw Error("Use retime(name,{speed:2})")
  const update={...patch}
  checkWireSolid(update.parts??update.body??m.body,update)
  const see=update.watch
  delete update.watch
  if(update.route!==undefined)update.route=motionRoute(update.route,update)
  if(update.parts!==undefined){Object.assign(update,motionBody(update.parts));delete update.parts}
  if(update.name!==undefined)throw Error("Keep the same motion name.")
  Object.assign(m,update)
  if(see)watch(name)
}
function reshapeMotion(name,fn){
  const m=motion(name)
  if(!Array.isArray(m.body))throw Error("To change a kit object provide new parts with retime(name,{parts:...}).")
  const parts=fn(m.body,m.joints??[])
  if(parts!==undefined)m.body=parts.flat(4)
}
function eraseMotion(name){ motion(name);w.environment.motion.splice(motionIndex(name),1) }
function clearMotion(){w.environment.motion=[]}
function watch(name){roam("watch/"+motion(name).name)}

// A moving fringe around any circular rim. The free ends can fan in or
// out. Their waves meet the rim at zero amplitude and zero slope.
function fringe(finish,radius,y,length,{count=15,gauge=.022,flare=.18,curl=28,flex=.19,frequency=.38,
    ribbons=/^light(#|$)/.test(finish)?Math.floor(count/3):0}={}) {
  if (!Number.isInteger(count) || count<3 || count>36 || radius<0 ||
      ![radius,y,length,flare,curl].every(Number.isFinite) || Math.abs(curl)>480 ||
      !Number.isInteger(ribbons) || ribbons<0 || ribbons>count ||
      !(gauge>=.004 && gauge<=.2) || Math.abs(length)<.06)
    throw Error("Use fringe(finish,radius,y,length,{count:3–36,gauge:.004–.2,curl:±480,ribbons:0–count}).");
  const groups=[[],[],[]];
  for(let i=0;i<count;i++){
    const angle=2*Math.PI*i/count;
    const blade=i*ribbons%count<ribbons;
    const coat=finish.replace(/^light(?=#|$)/,blade?"prism":"fibre");
    const spun=/^fibre(#|$)/.test(coat);
    const span=length*(.84+.16*Math.cos(2.4*i));
    const rows=samples(blade && count<=24 ? 18 : 13,t=>{
      const arch=Math.sin(t*Math.PI),wave=Math.sin(14*t+3*angle);
      const a=angle+t*curl*Math.PI/180+(blade ? .56 : .12)*arch*wave;
      const r=radius+t*t*flare+.024*span*t*Math.sin(6*t+3*angle)-(blade ? .46*radius*arch : 0);
      const roll=i*360/count+t*(blade?510:94);
      if(t===1)return [r*Math.sin(a),y-span*t,r*Math.cos(a),0,0,roll];
      // A broad twisting strip, fine thread, or a transparent optical
      // envelope wide enough for the coloured flare at the free end.
      const width=gauge*(spun ? .54+2.05*t*t : 1-.65*t);
      const side=blade ? width*(1+4.4*arch*(1+.39*wave)) : width;
      return [r*Math.sin(a),y-span*t,r*Math.cos(a),Math.max(.002,side),
        Math.max(.002,width*(blade ? .32 : 1)),roll];
    });
    // Stagger each triplet so every third strand doesn't share a phase.
    groups[(i+Math.floor(i/3))%3].push(sweep(coat,rows));
  }
  return groups.map((parts,i)=>joint(parts,{pivot:[0,y,0],frequency,phase:i*120,flex,solid:false}));
}

// Keep native pivots coincident with the points used to build the parts.
// Stagger is a phase offset in degrees per socket, not a delay in seconds.
function hinges(sockets,build,{stagger=0,phase=0,...motion}={}) {
    if(!Array.isArray(sockets)||!sockets.length||sockets.length>16||
        !Number.isFinite(stagger)||!Number.isFinite(phase)||typeof build!=="function")
        throw Error("Use 1–16 sockets, a part builder and a motion with optional phase stagger.");
    return Array.from(sockets,(p,i)=>{
        if(!projectionPoint(p,3))throw Error("Use XYZ sockets.");
        return joint(build(p,i),{mounted:true,...motion,pivot:p,phase:phase+stagger*i});
    });
}

// Plain numbers are serialized once.
// Vertices are XYZW, edges [i,j,rgb24], planes [axes,phaseDeg,degPerSecond].
function hyperwire(vertices,edges,planes=[],center=[0,1.63,0],scale=.5,radius=.02,distance=4) {
    if(!Array.isArray(vertices)||vertices.length>96||!Array.isArray(edges)||edges.length>48||
        !Array.isArray(planes)||planes.length>12)throw Error("Use up to 96 points, 48 edges and 12 planes.");
    return {vertices,edges,planes,center,scale,radius,distance};
}

function tesseract({center=[0,1.65,0],scale=.51,radius=.019,distance=3.5,
                    planes=[["xw",12,30],["yz",30,30],["zw",-14,0],["xz",25,0]],
                    colors=[0x53e3f4,0xff865f,0xffd579]}={}){
  const vertices=[],edges=[]
  for(let i=0;i<16;i++){
    vertices.push([1,2,4,8].map(m=>i&m?1:-1))
    for(const m of [1,2,4,8]) if(i&m)edges.push([i^m,i,rgb(colors[m===8?2:i&8?1:0])])
  }
  return hyperwire(vertices,edges,planes,center,scale,radius,distance)
}

// Shared module, one tooth facing a gap, equal and opposite pitch-line
// speeds. The native phase field only affects oscillations, not spin.
function gears(finish,a,b,{teeth=[18,12],spin=30,axis=[0,0,1],mounted=true,...style}={}) {
    if(!projectionPoint(a,3)||!projectionPoint(b,3)||!projectionPoint(teeth,2)||!Number.isFinite(spin))
        throw Error("Use two gear centres, a pair of tooth counts and spin in degrees per second.");
    const {normal,x,y}=gearPlane(axis),delta=b.map((v,k)=>v-a[k]);
    const dot=v=>v.reduce((s,c,k)=>s+c*delta[k],0);
    const [n,m]=teeth,step=Math.hypot(...delta)/(n+m);
    if(Math.abs(dot(normal))>.00001||!teeth.every(t=>Number.isInteger(t)&&t>=12&&t<=24)||
        Math.max(Math.abs(spin),Math.abs(spin*n/m))>1440)
        throw Error("Keep centres in one plane perpendicular to the axle, teeth 12–24 and both speeds within ±1440°/s.");
    const angle=Math.atan2(dot(y),dot(x))*180/Math.PI;
    return [a,b].map((pivot,i)=>joint(
        gear(finish,pivot,teeth[i]*step,teeth[i],{...style,axis:normal,angle:i?angle+180+180/m:angle}),
        {pivot,mounted,axis:normal,spin:i?-spin*n/m:spin}));
}
