// Rules apply only to the current physical scene. The native boundary checks
// depth, actors and the clock before applying any of the returned operations.
let train, picture, lamp;
function holdTrain(){ train={op:"hold"} }
function delayTrain(seconds){ train=seconds===undefined?{op:"hold"}:{op:"delay",seconds} }
function departTrain(seconds=15){ train={op:"depart",seconds} }
function safelight(on){ lamp=on }
function portrait(method="timer"){
  const choice={timer:"Timer",mirror:"Reflection",porter:"StandIn"}[method];
  if(!choice) throw new Error("Use timer, mirror or porter.");
  picture=choice;
}

// Store a body, never a copy of w. The engine re-evaluates it in a fresh
// realm against the live layer once the requested cue actually happens.
function hem(torn=true){ edits.push({kind:"hem",torn}) }
let deferred;
function schedule(when, code){
  if (deferred || typeof code !== "string" || !code.trim()) throw new Error("Schedule one rule body at a time.");
  deferred={when,code};
}
function after(id, code){ schedule({finish:id}, code) }
function onAssemble(id, code){ schedule({assemble:id}, code) }
function onStart(id, code){ schedule({start:id}, code) }
function inSeconds(seconds, code){ schedule({seconds}, code) }
