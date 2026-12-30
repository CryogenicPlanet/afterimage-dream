function rehearse(actions, snapshotWorld, restoreWorld) {
    const initial=snapshotWorld(), cast=JSON.stringify(dream)
    const subject=dream.guests.find(g=>g.alive)
    const person=subject&&{kind:"guest",who:subject.name,x:subject.x,y:subject.y+1.3,z:subject.z}
    const floor={kind:"room",who:null,x:player.x,y:0,z:player.z}
    const surface=p=>p&&({...floor,x:p.x,z:p.z,aimedProp:{name:p.design?.name??p.asset,x:p.x,z:p.z}})
    const samples=[person,surface(w.props[0]),floor,{...floor,kind:"air"}].filter(Boolean)
    const seen=new Set()
    const nested=(name,kind,code,slot=null)=>{
        // Follow actions that create other actions (e.g. click -> launch ->
        // impact). Do not recurse unboundedly if a tool replaces itself.
        if(typeof code!=="string" || seen.has(kind+":"+code) || seen.size>=16)return
        seen.add(kind+":"+code)
        actions.push({name,kind,code,slot,world:slot===null?initial:snapshotWorld()})
    }
    for(const {name,kind,code,slot,world=initial} of actions) {
        // A dynamic function has the realm's API but no access to locals
        // of either the original author or this rehearsal.
        const fixed=slot!==null, timed=kind==="event"
        const body='"use strict";'+"\n"+code
        const run=fixed?Function("self","hit",body):timed?Function(body):
            Function("hit","uses",'"use strict";return (()=>{\n'+code+"\n})()")
        for(const target of fixed||timed?[floor]:samples) for(const uses of timed?[0]:[0,1]) {
            // Removing the switch in one trial must not suppress its other
            // controls. Restore serializable state before every contact.
            Object.assign(w,restoreWorld(world))
            const fresh=JSON.parse(cast)
            Object.assign(player,fresh.player)
            Object.assign(dream,fresh,{player})
            moves.length=edits.length=localBuilds.length=0
            deferred=direction=undefined
            const before=new Set(w.props.map(p=>p.mechanism))
            const hit={...(fixed?surface(w.props[slot]):target),contact:target.kind!=="air",uses,
                direction:{x:0,y:0,z:-1},normal:{x:0,y:1,z:0}}
            if(fixed)hit.action=kind
            if(kind==="swing")hit.swing={...hit.direction}
            if(kind==="impact")hit.seconds=.35
            try {
                if(fixed)run(controlAt(slot),hit)
                else if(timed)run()
                else run(hit,uses)
            } catch(e) {
                // A specific target may be unsuitable, absent or already in
                // the requested state. Only missing bindings are conclusive.
                if(e instanceof ReferenceError)throw Error(name+" "+kind+" failed on a test contact. "+e.message+
                    ". Actions run later in a fresh world. Use API names and embed local values in the action string.")
                if(e?.soundValidation)throw Error(name+" "+kind+" failed on a test contact. "+e.message)
                continue
            }
            for(const e of edits) {
                if(e.kind==="launch")nested(name,"impact",e.payload.onImpact)
                if(e.kind==="wield"){
                    const {design,onUse}=e.blueprint
                    if(onUse?.stroke)nested(design.name,"swing",onUse.stroke.action)
                    else nested(design.name,"click",onUse)
                }
            }
            for(const event of deferred??[])nested(name,"event",event.code)
            w.props.forEach((p,i)=>{
                if(!p.mechanism||before.has(p.mechanism))return
                nested(name,"use",p.mechanism.onUse,i)
                nested(name,"shot",p.mechanism.onHit,i)
            })
        }
    }
}
