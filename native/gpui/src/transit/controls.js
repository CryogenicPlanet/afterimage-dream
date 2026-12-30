// Route points are [x,z] or [x,y,z]. Parts and joints are ordinary
// declarative values. Native simulation evaluates motion at 60 Hz.
function joint(parts,options={}) {
  if (!Array.isArray(parts)) parts=[parts]
  return {articulation:{...options,parts:parts.flat(4)}}
}
// Build at the origin of a hinge without re-adding its offset to each part.
function socket(pivot,parts,options={}) {
  if(!projectionPoint(pivot,3))throw Error("Use socket([x,y,z],parts,motion).")
  return joint(parts,{mounted:true,...options,pivot,local:true})
}
function checkWireSolid(source,options){
  if(Array.isArray(source?.vertices) && Object.hasOwn(options,"solid") && options.solid!==false)
    throw Error("A projected wire is light. Omit solid or use solid:false.")
}
function motionBody(source){
  if(Array.isArray(source?.vertices))return {body:source,joints:[],solid:false}
  if(typeof source==="string")return {body:source.toLowerCase(),joints:[]}
  if(!Array.isArray(source))source=[source]
  const all=source.flat(5), linked=all.filter(p=>p.articulation)
  return {body:all.filter(p=>!p.articulation),joints:linked.map(({articulation:a},i)=>{
    if(a.parent==null||typeof a.parent==="number")return a
    // Copy, so one set of joints can be animated more than once.
    const parent=linked.indexOf(a.parent)
    if(parent<0||parent>=i)throw Error("Put each parent joint before its child in the same parts array. For copies of a linked group, build every group with its own joints in a loop.")
    return {...a,parent}
  })}
}
// Keep existing motion geometry on the Rust side until a rule reads or mutates it.
// Runs before mounts and priorMotion so they capture proxy object identity.
(() => {
  const { create, keys: ownEnumKeys, hasOwn } = Object;
  const {
    apply,
    get: rGet,
    set: rSet,
    setPrototypeOf: rSetProto,
    deleteProperty: rDel,
    defineProperty: rDef,
    getOwnPropertyDescriptor: rDesc,
    ownKeys: rKeys,
    preventExtensions: rPrevent,
  } = Reflect;
  const { isArray } = Array, { stringify, parse } = JSON, { isFinite: finite } = Number;
  const _Proxy = Proxy, _Error = Error;
  const wmGet = WeakMap.prototype.get, wmSet = WeakMap.prototype.set, setEach = Set.prototype.forEach;
  const _poseBuilds = poseBuilds, _buildSite = buildSite, _propOrigins = propOrigins;

  const loadMotion = globalThis.__vowsLoadMotion;
  const lazySpecs = globalThis.__vowsLazySpecs;
  const originJson = globalThis.__vowsOriginJson;
  const originSpecs = globalThis.__vowsOriginSpecs;
  delete globalThis.__vowsLoadMotion;
  delete globalThis.__vowsLazySpecs;
  delete globalThis.__vowsOriginJson;
  delete globalThis.__vowsOriginSpecs;

  const proxies = new WeakMap(), targets = new WeakMap();
  let trackedCount = 0;

  const UNDEF_DESC = create(null);
  UNDEF_DESC.value = undefined;
  UNDEF_DESC.writable = UNDEF_DESC.enumerable = UNDEF_DESC.configurable = false;

  function def(obj, key, value) {
    const d = create(null);
    d.value = value;
    d.writable = d.enumerable = d.configurable = true;
    rDef(obj, key, d);
  }
  function safeArr() {
    const a = [];
    rDef(a, "toJSON", UNDEF_DESC);
    return a;
  }
  function materialize(st, prop) {
    const val = loadMotion(st.id, prop === "body" ? 0 : 1);
    def(st.target, prop, val);
    st[prop] = false;
    return val;
  }

  function ensureLoaded(t, p) {
    if (p === "body" || p === "joints") {
      const st = apply(wmGet, targets, [t]);
      if (st?.[p]) materialize(st, p);
    }
  }

  const handler = create(null);
  handler.get = (t, p, r) => (ensureLoaded(t, p), rGet(t, p, r));
  handler.getOwnPropertyDescriptor = (t, p) => (ensureLoaded(t, p), rDesc(t, p));
  handler.set = (t, p, v, r) => {
    const st = apply(wmGet, targets, [t]);
    if (st && r === st.proxy) {
      if ((p === "body" || p === "joints") && st[p]) {
        const ok = rSet(t, p, v, t);
        if (ok) st[p] = false;
        return ok;
      }
      const d = rDesc(t, p);
      if (d !== undefined && hasOwn(d, "value")) return rSet(t, p, v, t);
    }
    return rSet(t, p, v, r);
  };
  handler.deleteProperty = (t, p) => {
    const ok = rDel(t, p);
    if (ok && (p === "body" || p === "joints")) {
      const st = apply(wmGet, targets, [t]);
      if (st) st[p] = false;
    }
    return ok;
  };
  handler.defineProperty = (t, p, d) => {
    // Forward only the descriptor fields actually passed to the proxy.
    rSetProto(d, null);
    if (p === "body" || p === "joints") {
      const st = apply(wmGet, targets, [t]);
      if (st?.[p]) {
        if (hasOwn(d, "value") || hasOwn(d, "get") || hasOwn(d, "set")) {
          const ok = rDef(t, p, d);
          if (ok) st[p] = false;
          return ok;
        }
        materialize(st, p);
      }
    }
    return rDef(t, p, d);
  };
  handler.preventExtensions = (t) => {
    const st = apply(wmGet, targets, [t]);
    if (st) {
      if (st.body) materialize(st, "body");
      if (st.joints) materialize(st, "joints");
    }
    return rPrevent(t);
  };

  function wrapLazy(target, id, lazyBody, lazyJoints) {
    if (!loadMotion || target === null || typeof target !== "object") return target;
    const st = create(null);
    st.target = target;
    st.id = id;
    st.body = lazyBody;
    st.joints = lazyJoints;
    const proxy = new _Proxy(target, handler);
    st.proxy = proxy;
    apply(wmSet, targets, [target, st]);
    apply(wmSet, proxies, [proxy, st]);
    trackedCount++;
    return proxy;
  }

  function wrapList(list, meta) {
    if (!meta || !isArray(list)) return;
    for (let i = 0; i < meta.length && i < list.length; i++) {
      const id = meta[i][0], hasJoints = meta[i][1];
      def(list, i, wrapLazy(list[i], id, true, hasJoints === 1));
    }
  }

  if (lazySpecs) {
    wrapList(w.environment?.motion, lazySpecs.m);
    for (const [arr, entries] of [[w.removed, lazySpecs.r], [w.props, lazySpecs.p]]) {
      if (entries && isArray(arr)) {
        for (let i = 0; i < entries.length; i++) {
          wrapList(arr[entries[i][0]]?.parked, entries[i][1]);
        }
      }
    }
  }

  globalThis.resetLens = function resetLens() { w.environment.lens = parse(originJson).lens; };
  globalThis.resetEnvironment = function resetEnvironment() {
    const env = parse(originJson);
    wrapList(env?.motion, originSpecs);
    w.environment = env;
  };

  function hasJoints(m) {
    const st = m !== null && typeof m === "object" ? apply(wmGet, proxies, [m]) : undefined;
    if (st?.joints) return true;
    return !!(m.joints?.length);
  }

  globalThis.servo = function servo(name, fraction, seconds = .6) {
    const m = motion(name);
    if (!m.pinned || !hasJoints(m))
      throw Error("Use servo() on a pinned single-point motion with at least one joint.");
    if (typeof fraction !== "number" || !Number.isFinite(fraction) || fraction < 0 || fraction > 1)
      throw Error("Use a servo fraction from 0 to 1.");
    if (typeof seconds !== "number" || !Number.isFinite(seconds) || seconds < 0 || seconds > 30)
      throw Error("Use 0–30 dream seconds for servo().");
    const unchanged = m.pose === fraction && (!priorMotion.has(m) || priorMotion.get(m) === fraction);
    if (unchanged && !(m.poseSeconds > 0)) return;
    if (unchanged && m.rate === 0 && priorMotion.has(m) && dream?.pendingServos && !dream.pendingServos.includes(m.name)) return;
    if (!priorMotion.has(m)) {
      if (m.poseFrom === undefined && typeof m.pose === "number" && m.pose !== fraction) m.poseFrom = m.pose;
      else if (m.poseFrom === fraction) {
        delete m.poseFrom;
        delete m.poseSeconds;
        m.pose = fraction;
        return;
      }
    } else if (m.pose !== fraction) {
      delete m.poseFrom;
    }
    m.pose = fraction;
    m.poseSeconds = seconds;
    if (seconds > 0 && m.rate === 0) m.rate = 1;
  };

  function checkFinite(key, value) {
    if (typeof value === "number" && !finite(value)) {
      throw _Error("Expected a finite number for " + key + ".");
    }
    return value;
  }

  function shallowCopy(obj, transform) {
    if (obj === null || typeof obj !== "object" || isArray(obj) || typeof obj.toJSON === "function") return obj;
    const out = create(null), keys = ownEnumKeys(obj);
    for (let i = 0; i < keys.length; i++) {
      const k = keys[i], v = obj[k];
      // toJSON has already been consulted. A getter may have changed
      // it to a callable during traversal. Never let that run a second
      // serialization hook after we've recorded the geometry indices.
      if (k !== "toJSON" || typeof v !== "function") out[k] = transform(k, v);
    }
    return out;
  }

  function mapArr(list, fn) {
    if (!isArray(list) || typeof list.toJSON === "function") return list;
    const out = safeArr();
    for (let i = 0; i < list.length; i++) def(out, i, fn(list[i], i));
    return out;
  }

  function stripSpec(m, targetKind, remIdx, specIdx, kept, forSnapshot) {
    if (m === null || typeof m !== "object") return m;
    const st = apply(wmGet, proxies, [m]);
    if (st === undefined || (!st.body && !st.joints)) return m;
    if (typeof m.toJSON === "function") return m;
    const target = st.target;
    const keys = rKeys(target);
    const copy = create(null);
    let keepBody = false, keepJoints = false;
    for (let i = 0; i < keys.length; i++) {
      const k = keys[i];
      if (typeof k !== "string") continue;
      if (k === "body" && st.body) {
        keepBody = true;
        copy.body = forSnapshot ? null : safeArr();
        continue;
      }
      if (k === "joints" && st.joints) {
        keepJoints = true;
        if (forSnapshot) copy.joints = null;
        continue;
      }
      const d = rDesc(target, k);
      if (d === undefined || !d.enumerable) continue;
      const value = rGet(target, k, m);
      if (k !== "toJSON" || typeof value !== "function") copy[k] = value;
    }
    if (keepBody || keepJoints) {
      const rec = [targetKind, remIdx, specIdx, st.id, keepBody ? 1 : 0, keepJoints ? 1 : 0];
      rDef(rec, "toJSON", UNDEF_DESC);
      def(kept, kept.length, rec);
    }
    return copy;
  }

  function stripWorld(rootW, kept, forSnapshot) {
    return shallowCopy(rootW, (k, v) =>
      k === "environment"
        ? shallowCopy(v, (ek, ev) =>
            ek === "motion" ? mapArr(ev, (m, i) => stripSpec(m, 0, -1, i, kept, forSnapshot)) : ev)
        : k === "removed"
        ? mapArr(v, (prop, r) =>
            prop !== null && typeof prop === "object" && hasOwn(prop, "parked")
              ? shallowCopy(prop, (pk, pv) =>
                  pk === "parked" ? mapArr(pv, (m, i) => stripSpec(m, 1, r, i, kept, forSnapshot)) : pv)
              : prop)
        : v
    );
  }

  function makeFinish(mountsFinish) {
    return function finish() {
      _poseBuilds();
      mountsFinish();
      if (lotRequests.size) {
        const reqs = safeArr();
        apply(setEach, lotRequests, [v => { def(reqs, reqs.length, v); }]);
        return stringify([reqs, w.environment.landscape], checkFinite);
      }
      const plots = safeArr();
      for (let i = 0; i < localBuilds.length; i++) {
        def(plots, plots.length, _buildSite(localBuilds[i]));
      }
      const change = create(null);
      change.w = w;
      change.moves = moves;
      change.edits = edits;
      change.direction = direction;
      change.train = train;
      change.picture = picture;
      change.lamp = lamp;
      change.deferred = deferred;
      const payload = create(null);
      payload.change = change;
      payload.origins = _propOrigins();
      payload.castSnow = castSnow;
      payload.plots = plots;
      if (trackedCount > 0) {
        const kept = safeArr();
        change.w = stripWorld(w, kept, false);
        if (kept.length > 0) payload.keptMotion = kept;
      }
      return stringify(payload, checkFinite);
    };
  }

  function snapshot() {
    if (trackedCount === 0) return { json: stringify(w), kept: null };
    const kept = safeArr();
    const json = stringify(stripWorld(w, kept, true));
    return { json, kept: kept.length ? kept : null };
  }

  function restore(snap) {
    const next = parse(snap.json);
    const kept = snap.kept;
    if (kept) {
      for (let i = 0; i < kept.length; i++) {
        const e = kept[i];
        const list = e[0] === 0 ? next.environment?.motion : next.removed?.[e[1]]?.parked;
        if (isArray(list) && e[2] < list.length) {
          def(list, e[2], wrapLazy(list[e[2]], e[3], e[4] === 1, e[5] === 1));
        }
      }
    }
    return next;
  }

  globalThis.__vowsInit = (mountsFinish) => [makeFinish(mountsFinish), snapshot, restore];
})();

// During an edit keep the actual JS parent, even if another prop is moved,
// removed or given the same name. Persist only its slot in this snapshot.
// A parked assembly travels with undoRemoval, outside the active fleet.
const mounts = (() => {
  const links=new Map()
  const before=new Set([...w.props,...w.removed])
  const prior=new Set(w.environment.motion??[])
  const start=new WeakMap()
  const lifted=new WeakSet()
  function remember(p) {
    if(!before.has(p)&&!start.has(p))
      start.set(p,{p,x:p.x,z:p.z,...settings(p)})
  }
  // Preserve the old pivot even if the restoring edit also moves the prop.
  for(const p of w.removed) for(const m of p.parked??[])
    links.set(m,{p,x:p.x,z:p.z,...settings(p)})
  function link(m,p) {
    if(!w.props.includes(p) || p.asset!=="custom" || p.loose || !m.pinned)
      throw Error("Mount a single-point motion on a stationary craft prop.")
    if(links.get(m)?.p===p)return
    links.set(m,{p,x:p.x,z:p.z,...settings(p)})
  }
  function unlink(m) { links.delete(m) }
  function markLift(m) { lifted.add(m) }
  function settings(p) {
    return {yaw:p.finish?.yaw??0,scale:p.finish?.scale??1,lift:p.finish?.lift??0}
  }
  for(const m of w.environment.motion??[]) if(m.mount!=null) link(m,w.props[m.mount])
  function finish() {
    if(!w.environment.motion)return
    w.environment.motion=w.environment.motion.filter(m=>{
      let parent=links.get(m)
      if(!parent&&!prior.has(m)&&m.pinned&&m.attach!==false) {
        // A second, non-colliding assembly authored exactly at a fresh
        // craft's pivot belongs to that craft, even when created first.
        const [x,,z]=m.route[0]
        const same=w.props.filter(p=>!before.has(p)&&p.asset==="custom"&&!p.loose&&(
          (p.x===x&&p.z===z)||(start.get(p)?.x===x&&start.get(p)?.z===z)))
        if(same.length===1&&m.solid===false){
          const p=same[0], origin=start.get(p)
          parent=origin?.x===x&&origin?.z===z ? origin : {p,x,z,...settings(p)}
        }
      }
      if(m.poseFrom==null)delete m.poseEdge
      else if(!priorMotion.has(m)){
        const original=Array.from(priorMotion.keys()).find(o=>o.name.toLowerCase()===m.name.toLowerCase())
        if(original?.poseFrom!=null&&!original.poseEdge)m.poseEdge=true
        else delete m.poseEdge
      }
      delete m.attach
      delete m.mount
      if(!m.pinned||!parent)return true
      const {p}=parent
      // An asymmetrical base and its moving parts share an authored origin.
      // Leave existing world props in place when adding a new drive.
      if(!before.has(p) && p.design)p.design.keep_origin=true
      const end=settings(p), scale=end.scale/parent.scale
      const yaw=end.yaw-parent.yaw, angle=yaw*Math.PI/180
      if(p.x!==parent.x||p.z!==parent.z||yaw!==0||scale!==1||end.lift!==parent.lift){
        const [x,y,z]=m.route[0], dx=x-parent.x, dz=z-parent.z
        const u=p.x+scale*(Math.cos(angle)*dx+Math.sin(angle)*dz)
        const v=p.z+scale*(Math.cos(angle)*dz-Math.sin(angle)*dx)
        const h=end.lift+(y-parent.lift)*scale
        m.route=[[u,h,v],[u,h,v+.02]]
        m.scale=(m.scale??1)*scale
        m.yaw=(m.yaw??0)+yaw
        if(scale!==1&&m.lift){
          m.lift*=scale
          if(!lifted.has(m))delete m.seconds
        }
      }
      const slot=w.props.indexOf(p)
      if(slot<0){
        if(w.removed.includes(p))(p.parked??=[]).push(m)
        return false
      }
      m.mount=slot
      return true
    })
  }
  return {link,unlink,markLift,remember,finish}
})()
function motionRoute(route,options) {
  options.pinned=false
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
    options.pinned=true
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
  if(settings.mount===false) next.attach=false
  else if(settings.mount!=null) mounts.link(next,settings.mount)
  delete next.mount
  if(!w.environment.motion)w.environment.motion=[]
  w.environment.motion[i<0?w.environment.motion.length:i]=next
  if(see&&!edits.some(e=>e.kind==="roam"))watch(name)
}
const priorMotion=new Map([...(w.environment.motion??[]),...(w.removed??[]).flatMap(p=>p.parked??[])].map(m=>[m,m.pose]))
function retime(name,patch) {
  const m=motion(name)
  if(typeof patch==="number")patch={speed:patch}
  if(!patch||typeof patch!=="object"||Array.isArray(patch))throw Error("Use retime(name,{speed:2})")
  const update={...patch}
  if(Object.hasOwn(update,"solid")&&update.solid!==false)
    checkWireSolid(update.parts??update.body??m.body,update)
  const see=update.watch
  delete update.watch
  const hasMount=Object.hasOwn(update,"mount")
  const mount=update.mount
  delete update.mount
  if(update.route!==undefined)update.route=motionRoute(update.route,update)
  if(m.pinned&&update.route===undefined&&update.lift!==undefined){
    update.seconds??=Math.min(1.5,Math.max(.16,Math.abs(update.lift-(m.lift??0))*.38))
  }
  if(m.pinned&&update.route===undefined&&update.speed!==undefined) {
    update.rate=update.speed
    delete update.speed
  }
  if(update.parts!==undefined){Object.assign(update,motionBody(update.parts));delete update.parts}
  if(update.name!==undefined)throw Error("Keep the same motion name.")
  const hasPose=update.pose!==undefined
  if(Object.hasOwn(update,"poseSeconds")&&update.poseSeconds===undefined)delete update.poseSeconds
  if(Object.hasOwn(update,"poseFrom")&&update.poseFrom===undefined)delete update.poseFrom
  if(Object.hasOwn(update,"pose")){
    if(update.pose===undefined){
      delete update.pose
    }else if(update.pose===null){
      delete m.pose
      delete m.poseFrom
      delete m.poseSeconds
      delete update.pose
    }else{
      const sameSettled=m.pose===update.pose&&!(m.poseSeconds>0)&&update.poseSeconds===undefined
      if(!priorMotion.has(m)){
        if(m.poseFrom===undefined&&typeof m.pose==="number"&&m.pose!==update.pose)m.poseFrom=m.pose
        else if(m.poseFrom===update.pose)delete m.poseFrom
      }else if(m.pose!==update.pose){
        delete m.poseFrom
      }
      if(update.poseSeconds===undefined){
        if(sameSettled){
          if(update.lift===undefined)delete update.seconds
        }else if(update.seconds!==undefined){
          update.poseSeconds=update.seconds
          if(update.lift===undefined)delete update.seconds
        }else if(m.pose!==update.pose){
          update.poseSeconds=.6
        }
      }
    }
  }
  if(update.lift!==undefined||update.seconds!==undefined)mounts.markLift(m)
  // poseFrom describes the first stroke of a newly animated assembly.
  // A shape edit on an existing actuator should keep the live pose.
  if(priorMotion.has(m)&&(update.body!==undefined||update.joints!==undefined||update.seed!==undefined))delete m.poseFrom
  Object.assign(m,update)
  if(update.route!==undefined&&!m.pinned){
    mounts.unlink(m)
    if(!hasPose){delete m.pose;delete m.poseFrom;delete m.poseSeconds}
  }
  if(Object.hasOwn(patch,"parts")&&!(m.joints?.length)&&!hasPose){
    delete m.pose
    delete m.poseFrom
    delete m.poseSeconds
  }
  if(hasMount){
    if(mount===false||mount===null){
      mounts.unlink(m)
      m.attach=false
    }else if(mount!==undefined){
      mounts.link(m,mount)
      delete m.attach
    }
  }
  if(see)watch(name)
}
function reshapeMotion(name,fn){
  const m=motion(name)
  if(!Array.isArray(m.body))throw Error("To change a kit object provide new parts with retime(name,{parts:...}).")
  if(priorMotion.has(m))delete m.poseFrom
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

// Links that carry one another. Part i is drawn from its hinge at [0,0,0] to
// the next hinge at `to`. A fold turns alternate links to either side, so
// equal spans keep every second hinge on the original line.
function chain(points,build,motion={}) {
    if(!Array.isArray(points)||points.length<2||points.length>17||
        ![...points].every(p=>projectionPoint(p,3))||typeof build!=="function")
        throw Error("Use chain([[x,y,z],...],(to,i)=>parts,{axis,fold}) with 2–17 hinge points in the body frame.");
    const links=[];
    for(let i=0;i<points.length-1;i++){
        const cfg=typeof motion==="function"?motion(i):motion;
        if(!cfg||typeof cfg!=="object"||Array.isArray(cfg))
            throw Error("Use a motion object for each link.");
        const {fold,stagger=0,...own}=cfg;
        if(!Number.isFinite(stagger)||(own.phase!==undefined&&!Number.isFinite(own.phase))||
            !Number.isFinite((own.phase??0)+stagger*i))
            throw Error("Use finite phase and stagger angles for each link.");
        if(fold!==undefined){
            if(!Number.isFinite(fold)||Math.abs(fold)>90||own.swing!==undefined)
                throw Error("Use fold within ±90° in place of swing.");
            own.swing=i?(i%2?-2:2)*fold:fold;
        }
        if(stagger)own.phase=(own.phase??0)+stagger*i;
        if(i)own.parent=links[i-1];
        links.push(socket(points[i],build(points[i+1].map((v,k)=>v-points[i][k]),i),own));
    }
    return links;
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

// Both sides share +X. With +Z forward the tread moves back at the floor.
function rollingWheel(finish,pivot,r,{axis=[1,0,0],solid=true,mounted=true,...style}={}) {
    return joint(wheel(finish,pivot,r,{...style,axis}),{pivot,axis,roll:r,solid,mounted});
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
(() => {
  const init = globalThis.__vowsInit;
  delete globalThis.__vowsInit;
  return init(mounts.finish);
})();
