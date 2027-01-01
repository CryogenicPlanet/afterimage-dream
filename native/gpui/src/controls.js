// Rules apply only to the current physical scene. The native boundary checks
// depth, actors and the clock before applying any of the returned operations.
let train, picture, lamp;
const player=dream?.player;
function ahead(distance,right=0) {
  const p=player;
  const scale=right/(Math.hypot(p.dx,p.dz)||1);
  return {x:p.x+distance*p.dx-scale*p.dz, y:p.y+distance*p.dy, z:p.z+distance*p.dz+scale*p.dx};
}
// A survey replays this same bounded edit in a fresh realm. Return the
// resolved position to the script, so joints, switches and follow-up
// actions refer to the position the validated geometry actually occupies.
const localBuilds=[]
const MAX_LOCAL_BUILDS=12, MAX_LOCAL_LAYOUTS=4
function buildLayoutCount() {
  let count=0, group=-1
  for(const b of localBuilds) {
    if(b.layout) {
      if(b.layout[0]!==group){ count++; group=b.layout[0] }
    } else {
      count++; group=-1
    }
  }
  return count
}
function addBuild(name,parts,options,layout){
  const {on,yaw}=typeof options==="object"&&options!==null?options:{yaw:options}
  if(on!=null && on!==true && !(typeof on==="string"&&on.trim()) && !w.props.includes(on))
    throw Error("Use {on:'table'}, {on:'aim'}, {on:true} or {on:prop} for a level supporting surface.")
  if(!dream)throw Error("buildHere needs a live room. Use craft for fixed coordinates.")
  if(localBuilds.length>=MAX_LOCAL_BUILDS)
    throw Error("Use up to twelve custom designs per layer (at most four heavy designs).")
  const [x,y,z]=siteSurvey?.[localBuilds.length]??[0,0,0]
  const facing=yaw??buildFacing()
  if(!Number.isFinite(facing)||Math.abs(facing)>720)throw Error("Pass a yaw in degrees or omit it to face the player.")
  const prop=craft(name,x,z,Array.isArray(parts)?parts:[parts])
  // Automatic placement already measures the true footprint. Retain
  // off-centre supports so a later attachment can use the same frame.
  prop.design.keep_origin=true
  mounts.remember(prop)
  const entry={prop,facing,on,y}
  if(layout)entry.layout=layout
  localBuilds.push(entry)
  return prop
}
function buildHere(name,parts,options){
  if(buildLayoutCount()>=MAX_LOCAL_LAYOUTS)
    throw Error("Use up to four independent placements per rule, or combine related items with buildGroup.")
  return addBuild(name,parts,options,null)
}
// One measured site, separate prop identities. Offsets are in the
// layout's horizontal frame (+X right, +Z front), in metres.
function buildGroup(items,{on,yaw}={}) {
  if(!dream)throw Error("buildGroup needs a live room. Use craft for fixed coordinates.")
  if(!Array.isArray(items)||items.length<2||items.length>MAX_LOCAL_BUILDS)
    throw Error("Use 2 to 12 items with name, parts and at:[x,z] in one layout.")
  if(buildLayoutCount()>=MAX_LOCAL_LAYOUTS)
    throw Error("Use up to four independent placements per rule.")
  if(items.length+localBuilds.length>MAX_LOCAL_BUILDS)
    throw Error("Use up to twelve custom designs per layer (at most four heavy designs).")
  if(on!=null && on!==true && !(typeof on==="string"&&on.trim()) && !w.props.includes(on))
    throw Error("Use {on:'table'}, {on:'aim'}, {on:true} or {on:prop} for a level supporting surface.")
  const facing=yaw??buildFacing()
  if(!Number.isFinite(facing)||Math.abs(facing)>720)throw Error("Give a group yaw in degrees.")
  const specs=Array.from(items,(item)=>{
    if(!item||typeof item!=="object")
      throw Error("Use 2 to 12 items with name, parts and at:[x,z] in one layout.")
    const {name,parts,at,yaw:turn=0,loose:body}=item
    if(!Array.isArray(at)||at.length!==2||!at.every(Number.isFinite)||Math.hypot(...at)>5||
       !Number.isFinite(turn)||Math.abs(turn)>720)
      throw Error("Use local at:[x,z] within 5 m and optional yaw in degrees for each item.")
    if(body!=null&&body!==false&&(body!==true&&(typeof body!=="object"||Array.isArray(body))))
      throw Error("Set loose to true or an object with mass, velocity or spin.")
    const [x,,z]=turnVector([at[0],0,at[1]],facing)
    return {name,parts,turn,body,offset:[x,z]}
  })
  const first=localBuilds.length, prevProps=w.props.length
  try {
    return specs.map(({name,parts,turn,body,offset})=>{
      const p=addBuild(name,parts,{on,yaw:(facing+turn)%360},[first,offset])
      // Inline launches follow the member's facing as the layout turns.
      if(body!=null&&body!==false)
        loose(p,body===true?{}:{local:true,...body})
      return p
    })
  } catch(e) {
    localBuilds.length=first
    w.props.length=prevProps
    throw e
  }
}
function buildFacing(){
  const {dx,dz}=dream.player
  return 90*Math.round(Math.atan2(-dx,-dz)*2/Math.PI)
}
function turnVector(v,degrees){
  if(!Array.isArray(v)||v.length!==3||!v.every(Number.isFinite))
    throw Error("Use [x,y,z] for each velocity or spin.")
  const [x,y,z]=v, r=degrees*Math.PI/180, c=Math.cos(r), s=Math.sin(r)
  return [x*c+z*s,y,z*c-x*s]
}
// Declare the landing a body needs to reach. The native survey transforms
// this local path with the design, including its final yaw and scale.
function walkIn(prop, point=[0,0], top=0) {
  const lot=localBuilds.find(b=>b.prop===prop)
  if(!lot||!Array.isArray(point)||point.length!==2||!point.every(Number.isFinite)||
     !Number.isFinite(top)||top<0||top>7||point.some(t=>Math.abs(t)>5))
    throw Error("Use walkIn(p,[x,z],top) on a buildHere prop. Local x,z within ±5 m and highest foot level 0–7 m.")
  lot.entry=[point[0],point[1],top]
  return prop
}
// Apply the initial turn as a single assembly. Attachments were authored
// against the same local +Z front and mounts.finish rotates them too.
function poseBuilds() {
  for(const {prop,facing,on,y} of localBuilds) {
    if(on!=null) {
      if(prop.finish?.lift!==undefined)throw Error("The surface sets the height. Draw the device from local y=0.")
      if(y)prop.finish={...prop.finish,lift:y}
    }
    if(facing && prop.finish?.yaw===undefined)prop.finish={...prop.finish,yaw:facing}
  }
}
function buildSite({prop,on,entry,layout}) {
  if(on===true)on="*"
  if(typeof on==="object"&&on)on=w.props.indexOf(on)
  return {slot:w.props.indexOf(prop),entry,on,layout}
}
function guest(name) {
  const key=String(name).trim().toLowerCase().replace(/^the /,"");
  const found=dream.guests.filter(p=>p.name.toLowerCase()===key || p.role.toLowerCase()===key);
  if (found.length!==1) throw Error("Use the exact name of one person in this dream.");
  return found[0];
}
function holdTrain(){ train={op:"hold"} }
function delayTrain(seconds){ train=seconds===undefined?{op:"hold"}:{op:"delay",seconds} }
function departTrain(seconds=15){ train={op:"depart",seconds} }
function safelight(on){ lamp=on }
function portrait(method="timer"){
  const choice={timer:"Timer",mirror:"Reflection",porter:"StandIn"}[method];
  if(!choice) throw new Error("Use timer, mirror or porter.");
  picture=choice;
}

// A target is an identity. Never snapshot the actor's position into a queued edit.
function affect(who,effect){ edits.push({kind:"affect",who,effect}) }
function igniteGuest(who){ affect(who,"ignite") }
function igniteSurface(hit) {
  if (!hit || hit.contact === false) throw Error("Aim at a person or a physical surface.")
  if (hit.who) return igniteGuest(hit.who)
  const n = hit.normal
  edits.push({kind:"ignite",x:hit.x,z:hit.z,y:hit.y,normal:n && [n.x,n.y,n.z]})
}
function douse(who){ affect(who,"douse") }
function kill(who){ affect(who,"kill") }
function revive(who){ affect(who,"revive") }
function stasisTarget(target) {
  if (typeof target === "string") {
    const who = target.trim();
    if (!who) throw Error("Pass a guest name, role, guest object, or hit with a person.");
    return who;
  }
  if (target && typeof target === "object" && !Array.isArray(target)) {
    if (typeof target.who === "string" && target.who.trim()) return target.who.trim();
    if (typeof target.name === "string" && target.name.trim()) return target.name.trim();
    if ("who" in target) throw Error("Aim at a person to apply stasis.");
  }
  throw Error("Pass a guest name, role, guest object, or hit with a person.");
}
function stasis(target, state = "toggle") {
  const who = stasisTarget(target);
  const mode = state === "toggle" ? "toggle" : state === true ? "freeze" : state === false ? "thaw" : null;
  if (!mode) throw Error("Use stasis(target, true | false | 'toggle').");
  edits.push({ kind: "stasis", who, mode });
}
function equip(tool){
  if(typeof tool!=="string" || !tool.trim())throw Error("Give equip a tool name, or use unequip().")
  edits.push({kind:"equip",tool:tool.trim().toLowerCase()})
}
function firearm(options={}) { return {round:{rate:0,impulse:1,...options}} }
// The contact tick is owned by the layer, including slow motion.
function swing(style="sweep",effect=1) {
  if(!["sweep","chop","thrust"].includes(style))
    throw Error("Use swing('sweep' | 'chop' | 'thrust', power or on-hit code).")
  const stroke=typeof effect==="string"?{style,power:1,action:effect}:{style,power:effect}
  if(!Number.isFinite(stroke.power) || stroke.power<.05 || stroke.power>2)
    throw Error("Give swing a power of .05 to 2 or a short action string.")
  return {stroke}
}
// As in craft, suspend a deliberately floating assembly explicitly.
function wield(name,parts,onUse,hold,suspended=false){
  if(onUse?.round || onUse?.stroke) hold??={}
  else if (typeof onUse !== "string" || !onUse.trim())throw Error("Pass firearm(), swing() or a JavaScript action body as the third argument to wield.")
  // Keep one design budget. Each joint owns the run of pieces before
  // the next joint and turns in its parent's original model coordinates.
  const design={name,parts:[],suspended}, joints=[]
  function collect(source,parent){
    const group=motionBody(source)
    if(parent===0 && Array.isArray(group.body) && !hold){
      for(const part of group.body){
        const clock=readingFaces.get(part)?.clock
        if(!clock || group.joints.length+clock.length>16) continue
        const needles=clock.map(j=>j.articulation.parts[0])
        if(!needles.every(p=>group.body.includes(p)))continue
        group.body=group.body.filter(p=>!needles.includes(p))
        group.joints.push(...clock.map(j=>j.articulation))
      }
    }
    if(!Array.isArray(group.body)||!group.body.length)
      throw Error("Leave a fixed handle and at least one part on each handheld joint.")
    if(design.parts.length+group.body.length>48)throw Error("Use up to 48 parts across the whole tool.")
    design.parts.push(...group.body)
    for(const {parts,...motion} of group.joints){
      if(joints.length>=16 || !Array.isArray(parts))throw Error("Use up to 16 handheld joints with parts.")
      if("parent" in motion || "first" in motion)throw Error("Nest joint(parts,options) to compose rotations.")
      const index=joints.push({...motion,parent,first:design.parts.length})
      collect(parts,index)
    }
  }
  // A light is independent of grip style and click action. Even a one-
  // handed wand with no stock or explicit muzzle can project one.
  let beam
  if(hold?.beam!==undefined){
    const {beam:source,...rest}=hold
    if(source!==true && (!source||typeof source!=="object"||Array.isArray(source)))
      throw Error("Use beam:true or beam:{color,angle,range,power} in the fourth argument to wield.")
    beam={color:0xeef6ff,angle:7,range:18,power:1,...source}
    beam.color=rgb(beam.color)
    hold=onUse?.round || onUse?.stroke || Object.keys(rest).length ? rest : undefined
  }
  // Braced tools point down their barrel. For a hand-held instrument
  // prefer the broadest dial unless the author names a reading direction.
  let readFrom=hold?.readFrom
  if(readFrom!==undefined){
    const {readFrom:_,...rest}=hold
    hold=Object.keys(rest).length ? rest : undefined
    if(hold || onUse?.round || onUse?.stroke)throw Error("readFrom faces a handheld display toward you. Omit the barrel grip.")
  }
  collect(parts,0)
  if(readFrom===undefined && !hold) {
    let largest
    for (const part of design.parts) {
      const face=readingFaces.get(part)
      if(face && (!largest || face.radius>largest.radius))largest=face
    }
    readFrom=largest?.normal
  }
  edits.push({kind:"wield",blueprint:{design,joints,onUse,hold,beam,readFrom}})
}
// Contact rules run in a fresh, bounded realm when a moving object
// reaches something, even if its creator has put the tool away.
function launch(options,onImpact) {
  if(typeof onImpact!=="string" || !onImpact.trim()) throw Error("Use launch(options, 'JS on contact').")
  const point=p=>{
    if (p==null)return undefined
    if(Array.isArray(p)){
      if(p.length!==3)throw Error("Launch points need [x,y,z].")
      return {x:p[0],y:p[1],z:p[2]}
    }
    return {x:p.x,y:p.y,z:p.z}
  }
  edits.push({kind:"launch",payload:{speed:18,gravity:0.08,life:4,bounces:0,radius:0.055,color:0xffad57,trail:"orb",...options,from:point(options?.from),to:point(options?.to),onImpact}})
}
function blast({x,y,z,normal},radius=3,force=1){
  edits.push({kind:"blast",wave:{x,y,z,normal,radius,force}})
}
function impulse({x,y,z,normal,direction},force=1,radius=1,axis=direction) {
  edits.push({kind:"impulse",push:{at:{x,y,z},normal,direction:axis,force,radius}})
}
function fracture({x,y,z},radius=1.55){ edits.push({kind:"fracture",x,y,z,radius}) }
function unequip(){ edits.push({kind:"equip",tool:null}) }
function hem(torn=true){ edits.push({kind:"hem",torn}) }
// The working camera belongs to this visit. Scenery named "camera" is separate.
// Travel is an action. Never serialize a player's position into a recipe.
function roam(target="outside",z,walkOnWater=false) {
  if(typeof target==="number"){
    if(typeof z!=="number")throw Error("Use roam(x,z) or roam('bridge').")
    edits.push({kind:"roam",target:"point",x:target,z,water:walkOnWater})
  }else{
    if(z!==undefined)throw Error("Use a single destination name or numeric x,z.")
    if(typeof target!=="string")throw Error("Expected a destination, or a pair of coordinates.")
    target=target.trim().toLowerCase()
    edits.push({kind:"roam",target,water:["river","ocean","water","sea","lake"].includes(target)})
  }
}
function returnInside(){roam("inside")}
function jamCamera(){ edits.push({kind:"film",jammed:true}) }
function reloadCamera(){ edits.push({kind:"film",jammed:false}) }
// Store bodies, never copies of w. Each runs once in a fresh realm.
let deferred;
function schedule(when, code, caption){
  if(typeof code !== "string" || !code.trim()) throw Error("Supply a non-empty rule body as a string.");
  if(!deferred) deferred=[];
  if(deferred.length >= 8) throw Error("Queue at most eight changes.");
  if (caption!==undefined && (typeof caption!=="string" || !caption.trim() || caption.length>100))
    throw Error("Give the scheduled change a short caption.");
  deferred.push({when,code,caption});
}
function after(id, code){ schedule({finish:id}, code) }
function onAssemble(id, code){ schedule({assemble:id}, code) }
function onStart(id, code){ schedule({start:id}, code) }
function onCross(count,code){ schedule({cross:count},code) }
function onLap(lap, code,caption){ schedule({lap},code,caption) }
// Each seam references coincident screen positions on distinct moving rods.
function onAlign(name,eye,target,joins,code,caption){schedule({align:{name,eye,target,joins}},code,caption)}
function onArrival(name, code){ schedule({arrival:name.trim()}, code) }
function onFold(code,caption){ schedule("fold",code,caption) }
// Timers count from submission in dream seconds, including later rate changes.
function inSeconds(seconds, code,caption){ schedule({seconds},code,caption) }
function afterSeconds(seconds, code){ inSeconds(seconds, code) }
function timeScale(rate){ w.timeScale=rate }

// Magnification changes the live projection. Aim once at the requested
// subject when the action fires. Manual look is always available.
function magnify(power=3,target=null) {
  if (!Number.isFinite(power)||power<1||power>8)
    throw Error("Use magnify(1..8, optional guest name or XYZ).")
  const edit={kind:"magnify",power}
  if (target!=null) {
    if (power===1) throw Error("Use magnify(1) by itself to lower the lens.")
    const prop=switches.get(target)??(w.props.includes(target)?target:null)
    if (!prop && (typeof target==="string" || target.who || dream.guests.includes(target)))
      edit.who=guest(typeof target==="string"?target:target.who||target.name).name
    else {
      const at=prop?positionOf(prop):target
      const p=Array.isArray(at)?at:[at.x,at.y,at.z]
      if (p.length!==3 || ![...p].every(Number.isFinite))
        throw Error("Frame a guest, a hit or a point [x,y,z].")
      edit.point=[...p]
    }
  }
  edits.push(edit)
}

// JSON would silently turn NaN and Infinity into null. In a patch this
// would clear an optional setting while committing the rest of the order.
function finiteNumber(key,value) {
  if(typeof value==="number" && !Number.isFinite(value))throw Error("Expected a finite number for "+key+".")
  return value
}

// Re-evaluated on release for queued edits. Patch this layer only.
// Actual light, never a solid cone. An attachment lives on the selected
// prop so renaming it or reordering w.props cannot send the light elsewhere.
const switches = new WeakMap()
function spotlight(target,options=true) {
  target=switches.get(target)??target
  if(!dream)throw Error("A spotlight needs a running dream.")
  const point=p=>Array.isArray(p)&&p.length===3&&p.every(Number.isFinite)
  const prop=w.props.includes(target)
  const anchor=point(target)
  const person=prop||anchor?null:guest(typeof target==="string"?target:target?.name)
  const mark=prop?null:anchor?{point:[...target]}:{guest:person.name}
  const at=prop?-1:(w.spots??[]).findIndex(s=>anchor
    ?s.mark.point?.every((x,i)=>Math.fround(x)===Math.fround(target[i]))
    :s.mark.guest===person.name)
  // A prop can switch its own lamp back on in a new realm. Keep all
  // optical settings and local offsets on the rig, never an XYZ lookup.
  if(prop&&target.spotlight&&(typeof options==="boolean"||options==="toggle")) {
    target.spotlight.off=options==="toggle"?!target.spotlight.off:!options
    return target
  }
  if(options===false||options===null||options==="toggle") {
    if(prop&&options===null)delete target.spotlight
    else if(at>=0&&options!=="toggle")w.spots.splice(at,1)
    else throw new ReferenceError('No such spotlight. For a lamp on this prop, use self.light("toggle") in its control.')
    return target
  }
  if(options!==true&&(!options||typeof options!=="object"||Array.isArray(options)))
    throw Error("Give spotlight a prop, guest or XYZ point and a set of light options.")
  const prior=prop?target.spotlight:w.spots?.[at]?.rig
  const {from=prior?.from??[-.45,3.85,.36],to=prior?.to??[0,person?1.14:prop ? .38 : 0,0],
    mounted=prior?.mounted??false,...beam}=options
  if(!point(from)||!point(to))throw Error("from and to must be XYZ offsets from the target.")
  const rig={from:[...from],to:[...to],mounted,beam:{color:0xffdea3,angle:12,range:7,power:2.2,...prior?.beam,...beam}}
  rig.beam.color=rgb(rig.beam.color)
  if(prop)target.spotlight=rig
  else if(at>=0)w.spots[at]={mark,rig}
  else (w.spots??=[]).push({mark,rig})
  return target
}

function rgb(value) {
  if (typeof value === "string" && /^#[a-f0-9]{6}$/i.test(value)) return parseInt(value.slice(1),16)
  return value
}
function patchScene(target, patch, colors) {
  if (!patch || typeof patch !== "object" || Array.isArray(patch)) throw Error("Supply an object of changes.")
  for (const [key,v] of Object.entries(patch)) {
    if (!Object.hasOwn(target,key)) throw Error("Unknown setting "+key+". Use "+Object.keys(target).join(", ")+".")
    target[key]=colors.includes(key)?rgb(v):v
  }
}
function landscape(update){
  const l=w.environment.landscape
  patchScene(l, update, ["ground","leaves","lake","lights","facade","roof"])
  if(Object.hasOwn(update,"bridges")&&!Object.hasOwn(update,"crossings")) l.crossings=[]
  for(const key of ["forest","town"])if(Object.hasOwn(update,key))l.fields[key]=[]
}
// Move the hills without changing river bends or district seeds.
// A named ridge retains its own grain when it is translated.
function mountains(update) {
  patchScene(w.environment.landscape.highlands, update, [])
}
function ridge(name,path,width=23,rise=19,seed=0) {
  if(typeof name!=="string"||!name.trim())throw Error("Give the range a name.")
  const ranges=w.environment.landscape.highlands.ranges
  const i=ranges.findIndex(r=>r.name===name)
  const next={name,path,width,rise,seed}
  if(i<0) ranges.push(next)
  else ranges[i]=next
}
function moveRidge(name,dx,dz) {
  const r=w.environment.landscape.highlands.ranges.find(r=>r.name===name)
  if(!r||!Number.isFinite(dx)||!Number.isFinite(dz))throw Error("Use moveRidge(name,dx,dz) with a known range and two metre offsets.")
  r.path=r.path.map(([x,z])=>[x+dx,z+dz])
}
function removeRidge(name) {
  const ranges=w.environment.landscape.highlands.ranges
  const i=ranges.findIndex(r=>r.name===name)
  if(i<0)throw Error("No such mountain range.")
  ranges.splice(i,1)
}
function clearField(name) {
  if(!["rise","town","forest"].includes(name))throw Error("Unknown field. Use rise, town, or forest.")
  w.environment.landscape.fields[name]=[]
}
function mapField(name,fn) {
  if(typeof fn!=="function")throw Error("mapField needs a function of x,z")
  clearField(name)
  const values=w.environment.landscape.fields[name]
  const relief=name==="rise"
  const min=relief?-48:0, max=relief?48:1
  for(let z=-112;z<=112;z+=4) for(let x=-112;x<=112;x+=4) {
    const value=fn(x,z)
    if(!Number.isFinite(value)||value<min||value>max)throw Error(name+" must return a number from "+min+" to "+max+" at "+x+","+z+".")
    values.push(Math.round(value*(relief?100:1000)))
  }
}
function sculpt(x,z,radius,rise){ w.environment.landscape.brushes.push({x,z,radius,rise}) }
function undoSculpt(){ w.environment.landscape.brushes.pop() }
function clearSculpt(){ w.environment.landscape.brushes=[] }
// Keep the original snow shortcut, including scheduled rules, as a direct
// override. The visit weather is used again when the custom recipe resets.
let visitSnow=w.snow,castSnow=false
Object.defineProperty(w,"snow",{
  enumerable:true,
  get(){return visitSnow},
  set(level){castSnow=true;visitSnow=level; w.environment.shower=null}
})
function shower(kind,options={}){
  const next={kind,color:null,wind:[0,0],density:1,scale:1,speed:1,lightning:0}
  patchScene(next,options,["color"])
  castSnow=kind==="snow"
  w.environment.shower=next
}
function storm(options={}){
  const {haze=2.1,clouds=0.95,drift=3.8,...rain}=options
  sky({haze,clouds,drift})
  shower("rain",{wind:[7,-4],density:1.6,lightning:1,...rain})
}
function clearWeather(){shower("snow",{density:0})}
function fold(options={}){
  const change=typeof options==="number"?{angle:options}:options
  if(!change||typeof change!=="object"||Array.isArray(change))throw Error("Use fold({azimuth,angle,radius,offset,seconds}).")
  w.environment.fold={...(w.environment.fold??{}),...change}
}
function unfold(seconds){
  if(seconds===undefined)w.environment.fold=null
  else fold({angle:0,seconds})
}
function stairs(options={}){
  if(!options||typeof options!=="object"||Array.isArray(options))throw Error("Use stairs({steps,rise,side,width}).")
  const s={...(w.environment.stairs??{}),...options}
  for(const key of ["stone","brass"])if(key in s)s[key]=rgb(s[key])
  w.environment.stairs=s
  if(!edits.some(e=>e.kind==="roam"))roam("stairs")
}
function loopStairs(options){stairs(options)}
function clearStairs(){w.environment.stairs=null}
function lens(update) {
  if(update==="clear")update={prism:0,stars:0,bloom:.28,grain:0,contrast:.7}
  if(update==="spectral")update={prism:2,stars:1.75,bloom:1.23,contrast:1.43,grain:1.1}
  if(update==="dream"){
    const {style,anamorphic}=w.environment.lens
    resetLens()
    Object.assign(w.environment.lens,{style,anamorphic})
    return
  }
  if(update==="reset")return resetLens()
  if(update==="anamorphic")update={anamorphic:1}
  if(update==="spherical")update={anamorphic:0}
  patchScene(w.environment.lens,update,[])
}
function sky(update){ patchScene(w.environment.sky,update,["tint","horizon","zenith"]) }
function planet(azimuth,elevation,size,color,rings=false){
  w.environment.sky.bodies.push({azimuth,elevation,size,color:rgb(color),rings})
}
function clearPlanets(){ w.environment.sky.bodies=[] }

// Selections share a field order. A newer group change must not reapply
// an old colour over a single house, even for per-lot patterns.
function addOutside(target,area,patch,samples) {
  const orders=w.environment.landscape.districts
  const same=s=>s.target===target && JSON.stringify(s.area??null)===JSON.stringify(area)
  function prune(old,over) {
    for(const key in over)delete old[key]
    return !Object.keys(old).length
  }
  for(let i=orders.length-1;i>=0;i--)if(same(orders[i])) {
    const old=orders[i].samples
    if(old) {
      for(const k in old) {
        const over=patch??samples[k]
        if(over && prune(old[k],over))delete old[k]
      }
      if(!Object.keys(old).length)orders.splice(i,1)
    }else if(patch && prune(orders[i].patch,patch)) orders.splice(i,1)
  }
  const tail=orders[orders.length-1]
  if(tail && same(tail) && !!samples===!!tail.samples) {
    if(patch)Object.assign(tail.patch,patch)
    else for(const k in samples)tail.samples[k]=Object.assign(tail.samples[k]??{},samples[k])
  }else orders.push({target,area,patch,samples})
}
function outsideFields(patch) {
  if(!patch || typeof patch!=="object" || Array.isArray(patch) || !Object.keys(patch).length)
    throw Error("Supply a change for the selection or use restoreOutside.")
  const fields={...patch}
  if("color" in fields) fields.color=rgb(fields.color)
  return fields
}
function outside(target,patch,area=null) {
  addOutside(target,area,outsideFields(patch))
}

// One survey of the final map supplies the original coordinates, including
// hidden and relocated lots. Only bounded numeric patches enter the save.
const lotRequests=new Set();
function outsideEach(target,fn,area=null) {
  if(typeof fn!=="function" || typeof target!=="string")throw Error("Use outsideEach(kind,(item,i)=>patch).")
  if(area!==null && !(Array.isArray(area) && area.length===3 && area.every(Number.isFinite) && area[2]>0))
    throw Error("Use [x,z,radius] or omit the area.")
  if(!lotSurvey) { lotRequests.add(target); return }
  let lots=lotSurvey[target]
  if(!Array.isArray(lots))throw Error("Use an exterior group for outsideEach.")
  if(area)lots=lots.filter(([,x,z])=>(x-area[0])**2+(z-area[1])**2<=area[2]**2)
  const samples={}
  for(let i=0;i<lots.length;i++) {
    const [key,x,z,y,height]=lots[i]
    const id=target+"."+key
    const patch=fn({id,key,x,z,y,height},i,lots.length)
    if(patch===null) continue
    const fields=outsideFields(patch)
    for(const k in fields)if(k==="hidden"?typeof fields[k]!=="boolean":!Number.isFinite(fields[k]))
      throw Error("Invalid "+k+" on "+id+". Return a patch or null.")
    samples[key]=fields
  }
  if(!Object.keys(samples).length) throw Error("No changed "+target+" lots. Widen the selection or choose another group.")
  addOutside(target,area,undefined,samples)
}
function restoreOutside(target,area) {
  const l=w.environment.landscape
  if(target===undefined) {l.districts=[];return}
  l.districts=l.districts.filter(s=>!(s.target===target &&
    (area===undefined || JSON.stringify(s.area??null)===JSON.stringify(area))))
}
function landmarkPlacement(x,z,scale,settings) {
  const placement={yaw:0,lift:0,spin:0,bob:0,color:null}
  patchScene(placement,settings,["color"])
  return {...placement,x,z,scale}
}
function landmark(name,x,z,scale,parts,settings={}) {
  const items=w.environment.landscape.landmarks
  const placement=landmarkPlacement(x,z,scale,settings)
  const next={design:{name,parts:parts.flat(3),suspended:true},placements:[placement]}
  const i=items.findIndex(t=>t.design.name===name)
  if(i<0)items.push(next)
  else items[i]=next
}
function findLandmark(name,index) {
  const item=w.environment.landscape.landmarks.find(t=>t.design.name===name)
  if(!item)throw Error("Unknown landmark "+name+". Use the exact name of an existing design.")
  if(index!==undefined && (!Number.isInteger(index)||index<1||index>item.placements.length))
    throw Error("Use a placement number from 1 to "+item.placements.length+".")
  return item
}
function echoLandmark(name,x,z,scale,settings={}) {
  findLandmark(name).placements.push(landmarkPlacement(x,z,scale,settings))
}
function adjustLandmark(name,patch,index) {
  const {placements}=findLandmark(name,index)
  for(const p of index===undefined?placements:[placements[index-1]]) {
    // An untinted saved placement omits color.
    if(p.color===undefined)p.color=null
    patchScene(p,patch,["color"])
  }
}
// Only a change to the mesh of one of several copies needs a new design.
// Give the callback its own parts so mutating them cannot touch siblings.
function reshapeLandmark(name,parts,index,variantName) {
  const item=findLandmark(name,index)
  const before=JSON.stringify(item.design.parts,finiteNumber)
  const next=typeof parts==="function"?parts(JSON.parse(before)):parts
  if(!Array.isArray(next)||!next.length)throw Error("Return an array of landmark parts.")
  const flat=next.flat(3)
  if(JSON.stringify(flat,finiteNumber)===before)return
  if(index===undefined||item.placements.length===1) {
    item.design.parts=flat
    return
  }
  const items=w.environment.landscape.landmarks
  if(typeof variantName!=="string"||!variantName.trim()||items.some(t=>t.design.name===variantName))
    throw Error("Give the reshaped copy a unique fourth argument, e.g. reshapeLandmark(name,parts,index,'New tower').")
  const design={...item.design,name:variantName,parts:flat}
  items.push({design,placements:item.placements.splice(index-1,1)})
}
function eraseLandmark(name,index){
  const item=findLandmark(name,index)
  if(index!==undefined && item.placements.length>1) {
    item.placements.splice(index-1,1)
    return
  }
  const l=w.environment.landscape
  l.landmarks=l.landmarks.filter(t=>t!==item)
}
function clearLandmarks(){w.environment.landscape.landmarks=[]}

// Stable fixture IDs are separate from props carried between edits. A
// group supplies defaults. An individual may override any of those fields.
function alter(id,patch) {
  if(typeof id!=="string" || !/^[a-z][a-zA-Z0-9_]*(\.\d+)?$/.test(id))throw Error("Use a fixture group or id like chair.3")
  const next={...(Object.hasOwn(w.fixes,id)?w.fixes[id]:{}),...patch}
  if(next.color!==undefined)next.color=rgb(next.color)
  w.fixes[id]=next
}
function restoreFixture(id){
  if(id===undefined)w.fixes={}
  else {
    delete w.fixes[id]
    for(const k of Object.keys(w.fixes))if(k.startsWith(id+"."))delete w.fixes[k]
  }
}
// Match objects by reference across one rule. A newly created or relocated
// twin can have the same name and coordinates as a removed prop.
const propOrigins = (() => {
  const before = new Map([...w.props,...w.removed].map((p,i)=>[p,{i,control:p.mechanism}]))
  return () => [...w.props,...w.removed].map(p=>{
    const old=before.get(p)
    return [old?.i??null,old?.control===p.mechanism]
  })
})()
// A label and callbacks travel with the same JS prop across edits. Only
// serializable data crosses ticks. Each use runs in a fresh bounded realm.
function interact(prop,options) {
  if(!w.props.includes(prop))throw Error("Bind a control to craft(), create() or nearestProp().")
  if(options===null)delete prop.mechanism
  else {
    if(typeof options!=="object"||Array.isArray(options))throw Error("Expected interaction settings.")
    prop.mechanism={state:0,...options}
  }
  return prop
}
// Identity survives reordering and removal. Only the physical simulation
// can supply a live position. Never serialize it over the authored origin.
const physicalPositions = new Map((dream?.bodies??[]).map(([slot,[x,y,z]])=>{
  const p=w.props[slot]
  return [p,{x,y,z,fromX:p?.x,fromZ:p?.z,loose:p?.loose}]
}))
function positionOf(p) {
  const at=physicalPositions.get(p)
  if(at && at.fromX===p.x && at.fromZ===p.z && at.loose===p.loose)
    return {x:at.x,y:at.y,z:at.z}
  return {x:p.x,y:p.finish?.lift??localBuilds.find(b=>b.prop===p)?.y??0,z:p.z}
}
// Opt a compact invented solid prop into Jolt rigid-body physics. Pass null
// or false to return it to stationary scenery.
function loose(prop,options={}) {
  if(!w.props.includes(prop)||prop.asset!=="custom"||!prop.design)
    throw Error("Pass a custom craft() or buildHere() prop to loose().")
  if(options===null||options===false) {
    if(prop.loose!==undefined) {
      delete prop.loose
      if(prop.finish&&"lift" in prop.finish) {
        const {lift,...rest}=prop.finish
        if(Object.keys(rest).length)prop.finish=rest
        else delete prop.finish
      }
    }
    return prop
  }
  if(typeof options!=="object"||Array.isArray(options))
    throw Error("Pass an options object to loose(prop, options), or null to make it stationary.")
  const {local,...next}=options
  if(typeof next.spin==="number")next.spin=[0,next.spin,0]
  if(local){
    const yaw=prop.finish?.yaw??localBuilds.find(b=>b.prop===prop)?.facing??0
    if(next.spin!==undefined)next.spin=turnVector(next.spin,yaw)
    if(next.velocity!==undefined)next.velocity=turnVector(next.velocity,yaw)
  }
  prop.loose=next
  return prop
}
// Create one real, recoverable object at the current hand, even when
// the player walked between speaking and the Architect answering.
function holdHere(name,parts,options={}) {
  if (!player?.hand) throw Error("A loose handheld needs a live room.")
  if(!options||typeof options!=="object"||Array.isArray(options)) throw Error("Pass an options object to holdHere(name,parts,options).")
  const {x,y,z}=player.hand
  const p=loose(craft(name,x,z,Array.isArray(parts)?parts:[parts]),options)
  p.finish={lift:y}
  edits.push({kind:"grip",get slot(){return w.props.indexOf(p)}})
  return p
}

// Give the first body enough forward momentum to rotate around its
// ground contact. The requested direction is resolved in world space
// even in the initial placement pass where p.x and p.z are placeholders.
function tipToward(p,next,speed=1) {
  if (!w.props.includes(p)||!p.loose||!w.props.includes(next)||p===next)
    throw Error("tipToward requires a loose solid and a second object.")
  const first=localBuilds.find(b=>b.prop===p), second=localBuilds.find(b=>b.prop===next)
  const a=first?.layout,b=second?.layout
  if((first||second)&&!(a&&b&&a[0]===b[0]))
    throw Error("For tipToward with automatic placement use one buildGroup for both objects.")
  const from=positionOf(p),to=positionOf(next)
  const dx=a?b[1][0]-a[1][0]:to.x-from.x, dz=a?b[1][1]-a[1][1]:to.z-from.z
  const len=Math.hypot(dx,dz)
  if (len<.001||!Number.isFinite(speed)||speed<.05||speed>6)
    throw Error("Give two distinct positions in one group and speed .05 to 6.")
  const x=dx/len*speed,z=dz/len*speed
  return loose(p,{...p.loose,velocity:[x,0,z],spin:[8*z,0,-8*x]})
}
function controlAt(slot) {
  const prop=w.props[slot]
  const current=()=>{
    if(!prop.mechanism)throw Error("This prop no longer has a control.")
    return prop.mechanism
  }
  const control=Object.freeze({
    light(mode="toggle"){spotlight(prop,mode);return !!prop.spotlight&&!prop.spotlight.off},
    get name(){return prop.design?.name??prop.asset},
    get x(){return positionOf(prop).x},get y(){return positionOf(prop).y},get z(){return positionOf(prop).z},
    get state(){return current().state},set state(v){
      const m=current()
      if(!Number.isInteger(v)||v<0||v>65535)throw Error("Control state must be an integer from 0 to 65535.")
      m.state=v
    },
    get label(){return current().label},set label(v){current().label=v}
  })
  switches.set(control,prop)
  return control
}
function bindImpactProp(hit,binding) {
  if(!binding)return
  const {x,z}=hit, target={...hit.aimedProp}, struck=w.props[binding.slot]
  const origin=struck?[struck.x,struck.z]:null
  const prior=new Map(w.props.map(p=>[p,[p.x,p.z]]))
  const remove=removeProp, nearest=nearestProp
  const matches=(p,name)=>p.asset===name||p.design?.name===name
  // Respect a different prop explicitly created or moved onto the exact
  // coordinates during this rule once the struck prop has left them.
  const replacement=(name,u,v)=>{
    if(struck&&w.props.includes(struck)&&matches(struck,name)&&struck.x===origin[0]&&struck.z===origin[1])return null
    return w.props.find(p=>{
      if(p===struck||!matches(p,name)||p.x!==u||p.z!==v)return false
      const was=prior.get(p)
      return !was||was[0]!==u||was[1]!==v
    })??null
  }
  // Keep the old address in nearest searches, including rounded coordinates.
  // An edit aimed more closely at another prop still selects that prop.
  const aimed=(name,u,v)=>(name===target.name || name===binding.asset)
    && Number.isFinite(+u) && Number.isFinite(+v)
    && ((+u===x && +v===z) || nearest(name,u,v,target)===target)
  const drop=p=>{
    const i=p?w.props.indexOf(p):-1
    if(i<0)return
    w.removed.push(w.props.splice(i,1)[0])
    if(w.removed.length>60)w.removed.shift()
  }
  removeProp=(asset,u,v)=>{
    if(!aimed(asset,u,v))return remove(asset,u,v)
    drop(replacement(asset,+u,+v)??struck)
  }
  nearestProp=(asset,u,v)=>{
    if(!aimed(asset,u,v))return nearest(asset,u,v)
    const rep=replacement(asset,+u,+v)
    if(rep)return rep
    if(!w.props.includes(struck))throw Error("The struck prop is gone.")
    return struck
  }
}
function nearestProp(name,x,z,best=null) {
  best=findProp(name,x,z,best)
  if(!best)throw Error(name+" is not a prop. Check fixtures and use alter for built-in scenery.")
  return best
}
if(dream?.aimedBody)bindImpactProp({...dream.aimedBody,aimedProp:dream.aimedBody},dream.aimedBody)
function moveProp(name,x,z,toX,toZ){
  const p=nearestProp(name,x,z)
  mounts.remember(p)
  p.x=toX
  p.z=toZ
}
function styleProp(name,x,z,patch){
  const p=nearestProp(name,x,z)
  mounts.remember(p)
  if(patch===null){delete p.finish;return}
  const finish={...p.finish,...patch}
  if(finish.color!==undefined)finish.color=rgb(finish.color)
  p.finish=finish
}

// Each detached walk has a local floor and its own gravity frame. The room
// continues to run while the viewpoint is walking it.
function walkSpace(key,options,visit,colors){
  if(!options||typeof options!=="object"||Array.isArray(options))throw Error("Expected settings for "+key+".")
  const settings={...(w.environment[key]??{}),...options}
  if(Object.hasOwn(settings,"baseY")){settings.base_y=settings.baseY;delete settings.baseY}
  for(const k of colors)if(Object.hasOwn(settings,k))settings[k]=rgb(settings[k])
  w.environment[key]=settings
  if(visit&&!edits.some(e=>e.kind==="roam"))roam(key)
}
function mezzanine(on=true){w.environment.mezzanine=on}
function mobius(options={},visit=true){walkSpace("mobius",options,visit,["stone","brass"])}
function clearMobius(){w.environment.mobius=null}
function fifthLift(options={},visit=true){walkSpace("lift",options,visit,["brass"])}
function clearLift(){w.environment.lift=null}
function onRoom(room,code,caption){schedule({room},code,caption)}
function waterFigure(who="Mira"){w.water={form:"figure",who:guest(stasisTarget(who)).name}}
function liftWater(){w.water={form:"lifted"}}
function releaseWater(){
  if(!w.water)throw Error("Lift the water first.")
  w.water=null
}
function strata(options={},visit=true){walkSpace("strata",options,visit,["stone","brass"])}
function clearStrata(){w.environment.strata=null}
function waterLoop(options={},visit=true){walkSpace("cascade",options,visit,["stone","brass","water"])}
function clearWaterLoop(){w.environment.cascade=null}
function reverseWater(){
  if(!w.environment.cascade)throw Error("Build a waterLoop first.")
  const speed=w.environment.cascade.flow??1
  w.environment.cascade.flow=speed===0?1:-speed
}
function portal(a,b,options={}){
  const pair={...options,a,b}
  if(!w.environment.portals)w.environment.portals=[]
  w.environment.portals.push(pair)
}
function changePortal(index,patch){
  const p=w.environment.portals?.[index]
  if(!p)throw Error("No such pair of doors. First index is zero.")
  Object.assign(p,patch)
}
function erasePortal(index=0){
  if(!w.environment.portals?.[index])throw Error("No such portal.")
  w.environment.portals.splice(index,1)
}
function clearPortals(){w.environment.portals=[]}
