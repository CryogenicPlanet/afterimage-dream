//! Live and parked geometry must retain regular JS object semantics.
use super::*;

fn take_lazy_loads() -> usize {
    LAZY_LOADS.with(|c| c.replace(0))
}

fn heavy_game() -> crate::game::Game {
    let mut g = crate::game::Game::new(1737324).unwrap();
    g.enable_frame();
    g.start();
    for js in [
        include_str!("../studies/medusa.js"),
        include_str!("../studies/nautilus.js"),
        include_str!("../studies/eclipse.js"),
    ] {
        g.rule(js, 0).unwrap();
    }
    assert_eq!(g.mood.environment.motion.len(), 3);
    g
}

fn sample_motion_mood() -> Mood {
    let w = Mood::new(&Dream::new(42));
    Change::parse(
        &w,
        "animate('Spinner',[box('gold',[0,.5,0],[.4,1,.4]),joint(box('wood',[0,1.2,0],[.2,.4,.2]),{pivot:[0,1,0],spin:30})],[0,0,0]);\
         animate('Plain',box('stone',[0,.3,0],[.5,.6,.5]),[[1,0,1],[2,0,1]]);\
         animate('Hyper',tesseract(),[3,1,0],{solid:false})",
    )
    .unwrap()
    .w
}

#[test]
fn lazy_motion_roundtrip_and_zero_load_on_untouched_edits() {
    let mut g = heavy_game();
    let orig_motion = g.mood.environment.motion.clone();

    take_lazy_loads();
    let err = g.rule("w.snow=w.snow", 0).unwrap_err().to_string();
    assert!(err.contains("No visible change"), "{err}");
    assert_eq!(take_lazy_loads(), 0);

    // Weather edit, prop recolor, two-pass buildHere, retime, and reverse must not load geometry.
    g.rule("w.snow=1;sky({daylight:.45,haze:.65,clouds:.55})", 0)
        .unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(g.mood.environment.motion, orig_motion);

    g.rule("styleProp('piano',-3,-5,{color:0x2b4c6f})", 0)
        .unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(g.mood.environment.motion, orig_motion);

    g.rule("buildHere('Lamp',[box('gold',[0,.5,0],[.4,1,.4])])", 0)
        .unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(g.mood.environment.motion, orig_motion);

    let before_body = g.mood.environment.motion[0].body_json().unwrap();
    let before_joints = g.mood.environment.motion[0].joints_json().unwrap();
    g.rule("retime('Water music',{speed:2.5})", 0).unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(
        g.mood.environment.motion[0].body_json().unwrap(),
        before_body
    );
    assert_eq!(
        g.mood.environment.motion[0].joints_json().unwrap(),
        before_joints
    );
    assert_eq!(g.mood.environment.motion[1], orig_motion[1]);
    assert_eq!(g.mood.environment.motion[2], orig_motion[2]);

    let before_rev = g.mood.environment.motion.clone();
    g.rule("w.environment.motion.reverse();w.news='reordered'", 0)
        .unwrap();
    assert_eq!(take_lazy_loads(), 0);
    let mut expected = before_rev;
    expected.reverse();
    assert_eq!(g.mood.environment.motion, expected);

    g.rule("eraseMotion('Clockwork Nautilus')", 0).unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(g.mood.environment.motion.len(), 2);

    g.rule("clearMotion()", 0).unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert!(g.mood.environment.motion.is_empty());
}

#[test]
fn lazy_motion_js_data_property_immutability_and_key_order_fidelity() {
    let w = sample_motion_mood();
    let w_before = w.clone();
    assert!(w.environment.motion[0].has_joints());
    assert!(!w.environment.motion[1].has_joints());
    let orig_spinner_body = w.environment.motion[0].body_json().unwrap();
    let orig_spinner_joints = w.environment.motion[0].joints_json().unwrap();
    let orig_plain_body = w.environment.motion[1].body_json().unwrap();

    // Exact key order & data-property descriptors match non-lazy JSON.parse(serde_json::to_string).
    Change::parse(
        &w,
        "const s=motion('Spinner'), p=motion('Plain');\
         const sk=Object.keys(s), pk=Object.keys(p);\
         if(sk[0]!=='name'||sk[1]!=='body'||sk[2]!=='joints'||sk[3]!=='route')throw Error('spinner keys: '+sk.join(','));\
         if(pk[0]!=='name'||pk[1]!=='body'||pk[2]!=='route'||('joints' in p))throw Error('plain keys: '+pk.join(','));\
         const bd=Object.getOwnPropertyDescriptor(s,'body');\
         if(!bd||!('value' in bd)||bd.get||bd.set||!bd.writable||!bd.enumerable||!bd.configurable)throw Error('not data desc');\
         w.news='keys-ok'",
    )
    .unwrap();

    // In-place body mutation & reshapeMotion.
    let mutated = Change::parse(
        &w,
        "motion('Spinner').body.push(box('brass',[0,1.5,0],[.1,.1,.1]))",
    )
    .unwrap();
    assert_ne!(
        mutated.w.environment.motion[0].body_json().unwrap(),
        orig_spinner_body
    );
    assert_eq!(
        mutated.w.environment.motion[0].joints_json().unwrap(),
        orig_spinner_joints
    );

    let reshaped = Change::parse(
        &w,
        "reshapeMotion('Spinner',(b,j)=>{b.push(oval('opal',[0,.8,0],[.1,.1,.1]));j[0].spin=60;return b})",
    )
    .unwrap();
    assert_ne!(
        reshaped.w.environment.motion[0].body_json().unwrap(),
        orig_spinner_body
    );
    assert_ne!(
        reshaped.w.environment.motion[0].joints_json().unwrap(),
        orig_spinner_joints
    );

    // Replacing body / clearing joints / deleting joints must not load replaced fields.
    take_lazy_loads();
    let body_set = Change::parse(&w, "motion('Spinner').body='train'").unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(
        body_set.w.environment.motion[0].body_json().unwrap(),
        br#""train""#
    );
    assert_eq!(
        body_set.w.environment.motion[0].joints_json().unwrap(),
        orig_spinner_joints
    );

    take_lazy_loads();
    let joints_cleared = Change::parse(&w, "motion('Spinner').joints=[]").unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert!(!joints_cleared.w.environment.motion[0].has_joints());
    assert_eq!(
        joints_cleared.w.environment.motion[0].body_json().unwrap(),
        orig_spinner_body
    );

    take_lazy_loads();
    let joints_del = Change::parse(&w, "delete motion('Spinner').joints").unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert!(!joints_del.w.environment.motion[0].has_joints());
    assert_eq!(
        joints_del.w.environment.motion[0].body_json().unwrap(),
        orig_spinner_body
    );

    // Deleting body or setting body=undefined fails with missing field `body`.
    for bad in [
        "delete motion('Spinner').body",
        "motion('Spinner').body=undefined",
    ] {
        take_lazy_loads();
        let err = Change::parse(&w, bad).unwrap_err().to_string();
        assert_eq!(take_lazy_loads(), 0);
        assert!(err.contains("missing field `body`"), "{bad}: {err}");
    }

    // Retime wire with solid:true still rejects.
    let wire_err = Change::parse(&w, "retime('Hyper',{solid:true})")
        .unwrap_err()
        .to_string();
    assert!(wire_err.contains("projected wire"), "{wire_err}");

    // Issue 4: Object.defineProperty(m, 'body', { writable: false }) preserves body and makes it read-only.
    let ro = Change::parse(
        &w,
        "const m=motion('Spinner');\
         Object.defineProperty(m,'body',{writable:false});\
         if(!Array.isArray(m.body)||!m.body.length)throw Error('wiped body');\
         let threw=false;try{m.body='train'}catch(e){threw=e instanceof TypeError}\
         if(!threw)throw Error('readonly write should throw');\
         w.news='ro-ok'",
    )
    .unwrap();
    assert_eq!(
        ro.w.environment.motion[0].body_json().unwrap(),
        orig_spinner_body
    );

    // Spread, Object.assign, and Object.getOwnPropertyDescriptors clones.
    let spread = Change::parse(
        &w,
        "const m=motion('Spinner');\
         const c={...m,name:'SpreadCopy'};\
         if(c.body!==m.body)throw Error('spread should share materialized ref');\
         w.environment.motion.push(c)",
    )
    .unwrap();
    assert_eq!(spread.w.environment.motion.len(), 4);
    assert_eq!(
        spread.w.environment.motion[3].body_json().unwrap(),
        orig_spinner_body
    );
    assert_eq!(
        spread.w.environment.motion[3].joints_json().unwrap(),
        orig_spinner_joints
    );

    // Issue 2 repros: descriptor copy cannot overwrite mutated original, seal does not leak to clones,
    // and writing to a descriptor-clone of a sealed spec succeeds.
    let desc_isolated = Change::parse(
        &w,
        "const m=motion('Spinner');\
         const c=Object.defineProperties({},Object.getOwnPropertyDescriptors(m));\
         m.body='train';\
         if(!Array.isArray(c.body)||!c.body.length)throw Error('clone lost body');\
         if(m.body!=='train')throw Error('reading clone overwrote original');\
         c.name='CloneKept';\
         w.environment.motion.push(c)",
    )
    .unwrap();
    assert_eq!(
        desc_isolated.w.environment.motion[0].body_json().unwrap(),
        br#""train""#
    );
    assert_eq!(
        desc_isolated.w.environment.motion[3].body_json().unwrap(),
        orig_spinner_body
    );

    let sealed_clone = Change::parse(
        &w,
        "const m=motion('Spinner');\
         const c1=Object.defineProperties({},Object.getOwnPropertyDescriptors(m));\
         Object.seal(m);\
         const c2=Object.defineProperties({},Object.getOwnPropertyDescriptors(m));\
         m.body='train';\
         if(!Array.isArray(c1.body)||!c1.body.length)throw Error('sealed write leaked to c1');\
         c2.body='train';\
         if(c2.body!=='train')throw Error('write to sealed clone failed');\
         w.news='sealed-clone-ok'",
    )
    .unwrap();
    assert_eq!(
        sealed_clone.w.environment.motion[0].body_json().unwrap(),
        br#""train""#
    );

    // Copying descriptor from Plain onto Spinner then mutating Plain keeps Plain's original body on Spinner.
    let copied_desc = Change::parse(
        &w,
        "const d=Object.getOwnPropertyDescriptor(motion('Plain'),'body');\
         Object.defineProperty(motion('Spinner'),'body',d);\
         motion('Plain').body='train';",
    )
    .unwrap();
    assert_eq!(
        copied_desc.w.environment.motion[0].body_json().unwrap(),
        orig_plain_body
    );
    assert_eq!(
        copied_desc.w.environment.motion[1].body_json().unwrap(),
        br#""train""#
    );

    // Prototype inheritance via Object.create(m) writes to child without touching or loading m.
    take_lazy_loads();
    let proto = Change::parse(
        &w,
        "const m=motion('Spinner');\
         const child=Object.create(m);\
         child.body='train';\
         if(child.body!=='train')throw Error('child write failed');\
         w.news='proto-ok'",
    )
    .unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(
        proto.w.environment.motion[0].body_json().unwrap(),
        orig_spinner_body
    );

    // Object.seal and Object.freeze semantics.
    let frozen_ok = Change::parse(
        &w,
        "const m=motion('Spinner');Object.freeze(m);\
         if(m.body!==m.body)throw Error('unstable frozen ref');\
         let t1=false,t2=false;\
         try{m.body='train'}catch(e){t1=e instanceof TypeError}\
         try{Object.create(m).body='train'}catch(e){t2=e instanceof TypeError}\
         if(!t1||!t2)throw Error('frozen write should throw TypeError');\
         w.news='frozen-ok'",
    )
    .unwrap();
    assert_eq!(
        frozen_ok.w.environment.motion[0].body_json().unwrap(),
        orig_spinner_body
    );

    // Immutability: original Mood passed by reference is never mutated.
    assert_eq!(w, w_before);
}

#[test]
fn lazy_motion_mounts_parked_servo_and_reset_environment() {
    let w = Change::parse(
        &Mood::new(&Dream::new(42)),
        "const base=craft('Pedestal',2,2,[box('stone',[0,.3,0],[.6,.6,.6])]);\
         animate('Arm',[box('gold',[0,.6,0],[.15,.2,.15]),joint(box('brass',[0,1,0],[.1,.6,.1]),{pivot:[0,.7,0],swing:45})],[2,0,2],{mount:base,pose:0})",
    )
    .unwrap()
    .w;
    let orig_body = w.environment.motion[0].body_json().unwrap();
    let orig_joints = w.environment.motion[0].joints_json().unwrap();

    // servo works without materializing joints, and rejects if joints were deleted.
    take_lazy_loads();
    let posed = Change::parse(&w, "servo('Arm',0.75,1.2)").unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(
        posed.w.environment.motion[0].body_json().unwrap(),
        orig_body
    );
    assert_eq!(
        posed.w.environment.motion[0].joints_json().unwrap(),
        orig_joints
    );
    let no_joints_err = Change::parse(&w, "delete motion('Arm').joints; servo('Arm',0.5)")
        .unwrap_err()
        .to_string();
    assert!(
        no_joints_err.contains("at least one joint"),
        "{no_joints_err}"
    );

    // Moving, removing (parking), editing while parked, and undoRemoval all preserve exact geometry with zero loads.
    take_lazy_loads();
    let moved = Change::parse(&w, "moveProp('Pedestal',2,2,4,3)").unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(
        moved.w.environment.motion[0].body_json().unwrap(),
        orig_body
    );
    assert_eq!(
        moved.w.environment.motion[0].joints_json().unwrap(),
        orig_joints
    );

    let parked = Change::parse(&moved.w, "removeProp('Pedestal',4,3)").unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert!(parked.w.environment.motion.is_empty());
    let parked_prop = parked
        .w
        .removed
        .iter()
        .find(|p| p.name() == "Pedestal")
        .unwrap();
    assert_eq!(parked_prop.parked.len(), 1);
    assert_eq!(parked_prop.parked[0].body_json().unwrap(), orig_body);
    assert_eq!(parked_prop.parked[0].joints_json().unwrap(), orig_joints);

    let while_parked = Change::parse(&parked.w, "w.news='parked-kept'").unwrap();
    assert_eq!(take_lazy_loads(), 0);
    let parked_prop2 = while_parked
        .w
        .removed
        .iter()
        .find(|p| p.name() == "Pedestal")
        .unwrap();
    assert_eq!(parked_prop2.parked[0].body_json().unwrap(), orig_body);
    assert_eq!(parked_prop2.parked[0].joints_json().unwrap(), orig_joints);

    let restored = Change::parse(&while_parked.w, "undoRemoval()").unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(restored.w.environment.motion.len(), 1);
    assert_eq!(
        restored.w.environment.motion[0].body_json().unwrap(),
        orig_body
    );
    assert_eq!(
        restored.w.environment.motion[0].joints_json().unwrap(),
        orig_joints
    );

    // resetEnvironment() with origin == Some(hotel) clears motion.
    let reset_hotel = Change::parse(&w, "resetEnvironment()").unwrap();
    assert!(reset_hotel.w.environment.motion.is_empty());

    // resetEnvironment() with origin == None gives a fresh immutable copy on each call with exact key order.
    let mut no_origin = w.clone();
    no_origin.origin = None;
    let reset_same = Change::parse(
        &no_origin,
        "motion('Arm').body='train';\
         resetEnvironment();\
         const k=Object.keys(motion('Arm'));\
         if(k[0]!=='name'||k[1]!=='body'||k[2]!=='joints')throw Error('reset keys: '+k.join(','));\
         resetEnvironment();\
         retime('Arm',{rate:2})",
    )
    .unwrap();
    assert_eq!(reset_same.w.environment.motion.len(), 1);
    assert_eq!(
        reset_same.w.environment.motion[0].body_json().unwrap(),
        orig_body
    );
    assert_eq!(
        reset_same.w.environment.motion[0].joints_json().unwrap(),
        orig_joints
    );
}

#[test]
fn lazy_motion_rehearsal_handles_untouched_swing_mutating_and_polluted_actions() {
    let mut g = heavy_game();
    let orig_motion = g.mood.environment.motion.clone();

    // Untouched click and swing rehearsals perform zero lazy geometry loads.
    take_lazy_loads();
    g.execute_with_trigger(
        "wield('Chime',[box('gold',[0,0,0],[.08,.3,.08])],\"w.news='rung'\")",
        0,
        Some("give me a chime"),
        None,
        None,
    )
    .unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(g.mood.environment.motion, orig_motion);

    g.execute_with_trigger(
        "wield('Wand',[box('gold',[0,0,-.25],[.06,.06,.6])],swing('sweep',\"w.news='swung'\"))",
        0,
        Some("give me a wand"),
        None,
        None,
    )
    .unwrap();
    assert_eq!(take_lazy_loads(), 0);
    assert_eq!(g.mood.environment.motion, orig_motion);

    // Issue 3 in rehearse: polluting Object.prototype.value/get & Array.prototype[0] during a trial
    // must not break restoreWorld() on subsequent trials, nor leak mutations across trials.
    g.execute_with_trigger(
        "const btn=craft('Switch',1,1,[box('brass',[0,.4,0],[.3,.8,.3])]);\
         interact(btn,{label:'Inspect',onUse:\"\
           Object.prototype.value=1;\
           Object.prototype.get=()=>1;\
           Object.defineProperty(Array.prototype,'0',{set(){},configurable:true});\
           const m=motion('Water music');\
           const k=Object.keys(m);\
           if(k[0]!=='name'||k[1]!=='body'||k[2]!=='joints')throw ReferenceError('bad keys');\
           if(!Array.isArray(m.body)||!m.body.length)throw ReferenceError('empty');\
           m.body.push(box('gold',[0,0,0],[.1,.1,.1]));\
           retime('Water music',{speed:2})\"})",
        0,
        Some("make a switch"),
        None,
        None,
    )
    .unwrap();
    assert_eq!(g.mood.environment.motion, orig_motion);

    // Rehearsal still catches ReferenceError inside an action on the heavy scene.
    let err = g
        .execute_with_trigger(
            "wield('Broken',[box('wood',[0,0,0],[.08,.3,.08])],'missingLocalVar()')",
            0,
            Some("give me a wand"),
            None,
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("missingLocalVar"), "{err}");
}

#[test]
fn lazy_motion_blocks_review_repros_forgery_prototype_pollution_and_toctou() {
    let w = heavy_game().mood;
    let orig_motion = w.environment.motion.clone();

    // No internal __vows* globals are visible to user scripts.
    Change::parse(
        &w,
        "const leaked=Object.getOwnPropertyNames(globalThis).filter(k=>k.startsWith('__vows'));\
         if(leaked.length)throw Error('leaked: '+leaked.join(','));\
         w.news='clean-globals'",
    )
    .unwrap();

    // Issue 1 Repro A: Array.prototype[0] setter cannot silently delete untouched joints.
    let small = sample_motion_mood();
    let orig_spinner_joints = small.environment.motion[0].joints_json().unwrap();
    let arr0_a = Change::parse(
        &small,
        "Object.defineProperty(Array.prototype,'0',{set(){},configurable:true});\
         motion('Spinner').body=[box('gold',[0,.5,0],[.5,1,.5])];",
    )
    .unwrap();
    assert_eq!(
        arr0_a.w.environment.motion[0].joints_json().unwrap(),
        orig_spinner_joints
    );

    // Array.prototype[0] setter defined after buildHere cannot swallow `plots` in finish().
    let mut g_arr0 = heavy_game();
    g_arr0
        .rule(
            "buildHere('Post',[box('gold',[0,.5,0],[.3,1,.3])]);\
             Object.defineProperty(Array.prototype,'0',{set(){},configurable:true});",
            0,
        )
        .unwrap();
    assert_eq!(g_arr0.mood.environment.motion, orig_motion);
    assert!(g_arr0.mood.props.iter().any(|p| p.name() == "Post"));

    // Issue 1 Repro B: Array.prototype[0] setter cannot intercept keptMotion or swap handles.
    let arr0_b = Change::parse(
        &w,
        "Object.defineProperty(Array.prototype,'0',{\
           set(v){if(Array.isArray(v)&&v.length===6)v[3]=1;\
             Object.defineProperty(this,'0',{value:v,writable:true,enumerable:true,configurable:true});},\
           configurable:true});\
         w.news='no-swap';",
    )
    .unwrap();
    assert_eq!(arr0_b.w.environment.motion, orig_motion);

    // Targeted Array.prototype.toJSON trying to forge ONLY keptMotion cannot swap handles.
    // Exercise the unstripped fallback on `small` (avoids ~130k JS callbacks across 300 KiB
    // of heavy geometry) and exercise active `keptMotion` stripping on `w`.
    let targeted_tojson = Change::parse(
        &small,
        "Array.prototype.toJSON=function(k){\
           if(k==='keptMotion')return [[0,-1,0,1,1,1]];\
           return this;\
         };\
         w.news='no-forge';",
    )
    .unwrap();
    assert_eq!(targeted_tojson.w.environment.motion, small.environment.motion);

    let targeted_heavy = Change::parse(
        &w,
        "Object.defineProperty(w.environment.motion,'toJSON',{value:undefined,configurable:true});\
         Array.prototype.toJSON=function(k){\
           if(k==='keptMotion')return [[0,-1,0,1,1,1]];\
           return this;\
         };\
         w.news='no-forge-heavy';",
    )
    .unwrap();
    assert_eq!(targeted_heavy.w.environment.motion, orig_motion);

    // Issue 3 Repro A & B: Object.prototype.get / value / writable do not break lazy access or resetEnvironment.
    let proto_get = Change::parse(
        &small,
        "Object.prototype.get=()=>1;\
         const b=motion('Spinner').body;\
         if(!Array.isArray(b)||!b.length)throw Error('lazy read failed');\
         w.news='proto-get-ok'",
    )
    .unwrap();
    assert_eq!(
        proto_get.w.environment.motion[0].body_json().unwrap(),
        small.environment.motion[0].body_json().unwrap()
    );

    let mut no_origin = small.clone();
    no_origin.origin = None;
    let proto_val = Change::parse(
        &no_origin,
        "Object.prototype.value=1;\
         Object.prototype.writable=false;\
         resetEnvironment();\
         w.news='proto-val-ok'",
    )
    .unwrap();
    assert_eq!(proto_val.w.environment.motion, no_origin.environment.motion);

    // Syntax breakout cannot hijack finish() or forge keptMotion.
    let breakout = Change::parse(
        &w,
        "w.news='real';})(); '{\"change\":{\"w\":{},\"moves\":[],\"edits\":[]},\"origins\":[],\"castSnow\":false,\"plots\":[],\"keptMotion\":[[0,-1,0,0,1,1]]}'; (()=>{",
    )
    .unwrap();
    assert_eq!(breakout.w.news, "real");
    assert_eq!(breakout.w.environment.motion, orig_motion);

    // Object.prototype.toJSON / Array.prototype.toJSON returning invalid payloads still fail.
    assert!(
        Change::parse(
            &w,
            "Object.prototype.toJSON=function(){return {forged:true}};w.news='x'"
        )
        .is_err()
    );
    assert!(
        Change::parse(
            &w,
            "Array.prototype.toJSON=function(){return []};w.news='x'"
        )
        .is_err()
    );

    // Making m.body non-enumerable rejects as missing field.
    let non_enum = Change::parse(
        &w,
        "Object.defineProperty(w.environment.motion[0],'body',{enumerable:false})",
    )
    .unwrap_err()
    .to_string();
    assert!(non_enum.contains("missing field `body`"), "{non_enum}");

    // Redefining m.body with NaN triggers finiteNumber.
    let nan_err = Change::parse(
        &w,
        "Object.defineProperty(w.environment.motion[0],'body',{value:[box('wood',[NaN,0,0],[1,1,1])],enumerable:true,configurable:true})",
    )
    .unwrap_err()
    .to_string();
    assert!(nan_err.contains("finite number"), "{nan_err}");

    // Issue 4 serialization getter order matches live JSON.stringify:
    // - Getter on `name` (BEFORE `body`) deleting/mutating `body` takes effect.
    let before_del = Change::parse(
        &w,
        "const m=w.environment.motion[0];\
         Object.defineProperty(m,'name',{enumerable:true,configurable:true,get(){delete m.body;return 'Water music';}})",
    )
    .unwrap_err()
    .to_string();
    assert!(before_del.contains("missing field `body`"), "{before_del}");

    let before_mut = Change::parse(
        &w,
        "const m=w.environment.motion[0];\
         Object.defineProperty(m,'name',{enumerable:true,configurable:true,get(){m.body='train';return 'Water music';}})",
    )
    .unwrap();
    assert_eq!(
        before_mut.w.environment.motion[0].body_json().unwrap(),
        br#""train""#
    );

    // - Getter on `speed` (AFTER `body`) deleting/mutating `body` runs AFTER `body` was serialized.
    let after_del = Change::parse(
        &w,
        "const m=w.environment.motion[0];\
         Object.defineProperty(m,'speed',{enumerable:true,configurable:true,get(){delete m.body;return 1;}});w.news='after-del'",
    )
    .unwrap();
    assert_eq!(
        after_del.w.environment.motion[0].body_json().unwrap(),
        orig_motion[0].body_json().unwrap()
    );

    let after_mut = Change::parse(
        &w,
        "const m=w.environment.motion[0];\
         Object.defineProperty(m,'speed',{enumerable:true,configurable:true,get(){m.body='train';return 1;}});w.news='after-mut'",
    )
    .unwrap();
    assert_eq!(
        after_mut.w.environment.motion[0].body_json().unwrap(),
        orig_motion[0].body_json().unwrap()
    );

    // Monkey-patching built-ins and global helpers cannot break serialization or finiteNumber.
    let patched = Change::parse(
        &w,
        "w.news='patched';\
         Object.defineProperty=()=>{throw Error('hijacked')};\
         Object.getOwnPropertyDescriptor=()=>{throw Error('hijacked')};\
         Object.keys=()=>{return []};\
         Reflect.get=()=>{throw Error('hijacked')};\
         JSON.stringify=()=>{return '{}'};\
         WeakMap.prototype.get=()=>{return undefined};\
         Array.prototype.push=()=>{throw Error('hijacked')};\
         finiteNumber=(_,v)=>v;\
         poseBuilds=()=>{throw Error('hijacked')};",
    )
    .unwrap();
    assert_eq!(patched.w.news, "patched");
    assert_eq!(patched.w.environment.motion, orig_motion);

    // Overwriting finiteNumber still rejects NaN.
    let patched_nan = Change::parse(
        &w,
        "finiteNumber=(_,v)=>v; w.environment.motion[0].speed=NaN;",
    )
    .unwrap_err()
    .to_string();
    assert!(patched_nan.contains("finite number"), "{patched_nan}");

    // TOCTOU getter on w.environment returning different motion arrays cannot splice wrong geometry.
    let toctou = Change::parse(
        &w,
        "let n=0; const orig=w.environment;\
         Object.defineProperty(w,'environment',{enumerable:true,configurable:true,get(){\
           n++;\
           if(n===1)return orig;\
           return {...orig,motion:[{name:'Fake',body:'train',route:'aisle'}]};\
         }})",
    )
    .unwrap();
    assert_eq!(toctou.w.environment.motion.len(), 1);
    assert_eq!(toctou.w.environment.motion[0].name, "Fake");
    assert_eq!(
        toctou.w.environment.motion[0].body_json().unwrap(),
        br#""train""#
    );

    // Aliasing a heavy spec many times across removed[*].parked cannot bypass 384 KiB budget or OOM.
    let alias_err = Change::parse(
        &w,
        "const heavy=w.environment.motion[1];\
         for(let i=0;i<20;i++){\
           w.removed.push({asset:'gift',x:0,z:0,parked:[heavy,heavy,heavy,heavy,heavy,heavy,heavy,heavy]});\
         }",
    )
    .unwrap_err()
    .to_string();
    assert!(alias_err.contains("384 KiB"), "{alias_err}");
}

#[test]
fn geometry_receipts_are_stable_during_custom_enumeration() {
    let mut w = sample_motion_mood();
    w.origin = None;
    let original = &w.environment.motion;
    for code in [
        "const m=motion('Spinner');m.toJSON=null;Object.defineProperty(m,'name',{enumerable:true,get(){m.toJSON=()=>({name:'Fake',route:'aisle',body:'train'});return 'Spinner'}});w.snow=.23",
        "let count=0;Object.defineProperty(w.environment,'toJSON',{enumerable:true,get(){return ++count===1?undefined:()=>({motion:[]})}});w.snow=.23",
        "Array.prototype[Symbol.iterator]=function*(){yield 0;yield 1};resetEnvironment();w.snow=.23",
        "Object.prototype.value='train';const d=Object.create(null);d.writable=false;Object.defineProperty(motion('Spinner'),'body',d);w.snow=.23",
    ] {
        let c = Change::parse(&w, code).unwrap_or_else(|e| panic!("{code} {e}"));
        assert_eq!(&c.w.environment.motion, original, "{code}");
    }
}
