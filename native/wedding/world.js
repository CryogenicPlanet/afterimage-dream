const w=INITIAL;
const moves=[], edits=[];
let direction;
function stage(id,place){direction={op:"stage",id,place}}
function postpone(id,seconds){direction={op:"postpone",id,seconds}}
function cancel(id){direction={op:"cancel",id}}
function gather(who,where){moves.push({who,where})}
function announce(text){w.news=text}
function create(asset,x,z){const p={asset,x,z};w.props.push(p);return p}
function clearProps(){w.props=w.props.filter(p=>p.house)}
function carve(x=0,y=1,radius=1.15){w.cuts.push({x,y,radius})}
function restoreWall(){w.cuts=[]}
function findProp(asset,x,z,best=null){
  let distance=best?(best.x-x)**2+(best.z-z)**2:Infinity
  for(const p of w.props)if(p.asset===asset || p.design?.name===asset){
    const at=typeof positionOf==="function"?positionOf(p):p
    const d=(at.x-x)**2+(at.z-z)**2
    if(d<distance){best=p;distance=d}
  }
  return best
}
function removeProp(asset,x,z){
  const best=w.props.indexOf(findProp(asset,x,z))
  if(best>=0){
    w.removed.push(w.props.splice(best,1)[0])
    if(w.removed.length>60)w.removed.shift()
  }
}
function undoRemoval(){
  if(!w.removed.length)return
  const p=w.removed.pop()
  w.props.push(p)
  if(p.parked){
    (w.environment.motion??=[]).push(...p.parked)
    delete p.parked
  }
}

function fallCandle(x,z){ edits.push({kind:"tip",x,z}) }
function soak(x,z,radius=1){ edits.push({kind:"soak",x,z,radius}) }
function ignite(x,z,y=0.018){ edits.push({kind:"ignite",x,z,y}) }
function extinguish(){ edits.push({kind:"extinguish"}) }
function restoreCandles(){ edits.push({kind:"restoreCandles"}) }
