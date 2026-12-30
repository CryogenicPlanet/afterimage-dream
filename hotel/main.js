import * as T from 'three'
import {mergeGeometries} from 'three/addons/utils/BufferGeometryUtils.js'
const $=s=>document.querySelector(s), game=$('#game'),canvas=document.createElement('canvas'),gl=canvas.getContext('webgl2',{antialias:true})
if(!gl){$('#msg').textContent='Open the HTML file in a browser with WebGL enabled.';throw new Error('WebGL unavailable')}
const view=new T.WebGLRenderer({canvas,context:gl})
game.append(view.domElement)
const scene=new T.Scene(), camera=new T.PerspectiveCamera(73,1,.045,85)
camera.rotation.order='YXZ'
function resize(){
 const w=game.clientWidth,h=game.clientHeight
 view.setPixelRatio(Math.min(devicePixelRatio,1.55));view.setSize(w,h,false)
 camera.aspect=w/h;camera.updateProjectionMatrix()
}
new ResizeObserver(resize).observe(game);resize()
if(window===window.top)game.focus()
if(window===window.top)Object.assign(game.style,{position:'fixed',inset:'0',height:'auto'})
scene.background=new T.Color(0x15213f)
scene.fog=new T.FogExp2(0x1a1424,.021)
const light=new T.HemisphereLight(0xffe6ca,0x988095,1.6),sun=new T.DirectionalLight(0xffe5cb,1.75)
sun.position.set(3,7,4);scene.add(light,sun)
const group=(parent=scene)=>{const g=new T.Group();parent.add(g);return g}
const cube=new T.BoxGeometry(),ball=new T.SphereGeometry(1,12,10),column=new T.CylinderGeometry(1,1,1,12)
const materials=new Map()
function mesh(g,shape,col,x,y,z,w,h,d){
 if(!materials.has(col))materials.set(col,new T.MeshLambertMaterial({color:col}))
 const m=new T.Mesh(shape,materials.get(col));m.position.set(x,y,z);m.scale.set(w,h,d);g.add(m);return m
}
const box=(g,col,...a)=>mesh(g,cube,col,...a)
const rod=(g,col,x,y,z,r,h)=>mesh(g,column,col,x,y,z,r,h,r)
const gold=0xd49a50,oak=0x482027,dark=0x221726,cream=0xffedaf,wall=0x754043
// Batch the stationary architecture once per room.
function bake(g){
 const parts=[]
 for(const m of [...g.children]){
  if(!m.isMesh||m.material.map)continue
  m.updateMatrix()
  const geo=m.geometry.clone().applyMatrix4(m.matrix),n=geo.attributes.position.count
  const a=new Float32Array(n*3)
  for(let i=0;i<n;i++)m.material.color.toArray(a,i*3)
  geo.setAttribute('color',new T.BufferAttribute(a,3));parts.push(geo);g.remove(m)
 }
 const merged=mergeGeometries(parts)
 g.add(new T.Mesh(merged,new T.MeshLambertMaterial({vertexColors:true})))
}
function texture(w,h,paint){
 const el=document.createElement('canvas');el.width=w;el.height=h;paint(el.getContext('2d'),w,h)
 const map=new T.CanvasTexture(el);map.colorSpace=T.SRGBColorSpace;return map
}
const glow=texture(128,128,c=>{
 const g=c.createRadialGradient(64,64,0,64,64,64)
 g.addColorStop(0,'#fffbd4');g.addColorStop(.13,'#ffb54499');g.addColorStop(.48,'#ff8a2325');g.addColorStop(1,'#ff702000')
 c.fillStyle=g;c.fillRect(0,0,128,128)
})
const haloMat=new T.SpriteMaterial({map:glow,blending:T.AdditiveBlending,depthWrite:false,opacity:.83})
function halo(g,x,y,z,size){
 const s=new T.Sprite(haloMat);s.scale.setScalar(size);s.position.set(x,y,z);g.add(s)
}
const carpet=texture(512,512,c=>{
 c.fillStyle='#83132b';c.fillRect(0,0,512,512)
 for(let i=0;i<512;i+=64)for(let j=0;j<512;j+=64){
 c.save();c.translate(i+32,j+32);c.rotate(.785);c.strokeStyle='#b4443f';c.strokeRect(-22,-22,44,44)
 c.fillStyle='#d88b51';c.fillRect(-3,-3,6,6);c.restore()
 }
 for(let i of [12,19,38,474,493,500]){c.fillStyle='#efb75d';c.fillRect(i,0,3,512)}
})
carpet.wrapT=T.RepeatWrapping;carpet.repeat.y=3;carpet.anisotropy=8
function rug(g,len){
 const m=new T.Mesh(new T.PlaneGeometry(3.5,len),new T.MeshBasicMaterial({map:carpet}))
 m.rotation.x=-Math.PI/2;m.position.y=.018;g.add(m)
}
function lamp(g,x,y,z){
 rod(g,gold,x,y,z,.105,.83);rod(g,cream,x,y,z,.12,.62);halo(g,x,y,z,2.6)
}
function chandelier(g,y){
 rod(g,gold,0,y+.8,0,.04,1.6)
 for(let i=0;i<3;i++){
 const r=1.22-i*.37,h=y-i*.32
 rod(g,gold,0,h,0,r,.09)
 for(let j=0;j<24;j++){
 const a=j*Math.PI/12
 rod(g,j%2?cream:gold,r*Math.cos(a),h-.2,r*Math.sin(a),.045,.38)
 }}
 halo(g,0,y-.75,0,5)
}
function buildLobby(){
 const g=group()
 for(let i=-8;i<8;i++)for(let j=-7;j<7;j++)box(g,(i+j)%2?0x4a3742:0xb09881,i+.5,-.06,j+.5,1,.12,1)
 rug(g,14)
 box(g,dark,0,6.2,0,16,.4,14)
 for(let i=-7;i<=7;i+=2)box(g,oak,i,5.97,0,.15,.2,14)
 for(let s of [-1,1]){
  box(g,0x142446,s*8,3,0,.1,6,14)
  for(let i=0;i<280;i++)box(g,i%4?0x476694:0xffca75,s*7.93,.2+Math.random()**2*3.8,Math.random()*14-7,.025,.07,.085)
  for(let j=-7;j<=7;j+=2)box(g,dark,s*7.8,3,j,.28,6,.13)
  for(let h of [.5,3.8,5.4])box(g,gold,s*7.78,h,0,.32,.05,14)
  for(let u of [-1,1]){
   box(g,wall,s*5.5,3,u*7,5,6,.23)
   box(g,oak,s*5.5,1,u*6.86,5,2,.1)
   for(let h of [.16,1.94,4.7,5.6])box(g,gold,s*5.5,h,u*6.75,5,.07,.16)
   lamp(g,s*5.5,3,u*6.55)
   const a=s*3.57,b=u*5.55
   rod(g,dark,a,3,b,.45,6)
   for(let h of [.2,.56,4.84,5.4,5.65])rod(g,gold,a,h,b,.54,.12)
   for(let k=0;k<12;k++)rod(g,0x926043,a+.45*Math.sin(k*.524),2.7,b+.45*Math.cos(k*.524),.025,4.2)
   box(g,0x174043,s*6.3,.37,u*3,1.5,.72,2.9)
   box(g,0x205154,s*6.94,.89,u*3,.32,.88,2.9)
   for(let j of [-1,1])box(g,0x163338,s*6.3,.75,u*3+j*1.36,1.5,.48,.25)
  }
  box(g,oak,0,5.12,s*7,6,1.76,.3)
  for(let y of [4.3,4.6,5.8])box(g,gold,0,y,s*6.82,6,.06,.06)
  for(let i=-6;i<=6;i++)box(g,gold,i*.24,4.99,s*6.8,.08,.6-Math.abs(i)*.07,.05)
 }
 // A clock hangs over each lobby, marking the exit.
 const face=texture(512,512,c=>{
  c.translate(256,256);c.fillStyle='#ffdc91';c.beginPath();c.arc(0,0,248,0,Math.PI*2);c.fill()
  c.strokeStyle='#422235';c.lineWidth=10;c.stroke()
  c.fillStyle='#391531'
  for(let j=0;j<60;j++){c.rotate(Math.PI/30);c.fillRect(-4,-232,8,j%5?12:39)}
  c.rotate(-.55);c.fillRect(-9,-198,18,211);c.rotate(2.4);c.fillRect(-13,-132,26,145)
 })
 for(const s of [-1,1]){
 const m=new T.Mesh(new T.PlaneGeometry(2.6,2.6),new T.MeshBasicMaterial({map:face,transparent:true,alphaTest:.5}))
 m.position.set(0,3.35,s*.12);m.rotation.y=s===1?0:Math.PI;g.add(m)
 }
 chandelier(g,5.5);bake(g);return g
}
function buildBay(){
 const g=group()
 box(g,0x725144,0,-.09,0,6,.18,6);rug(g,6)
 box(g,0x452731,0,4.35,0,6,.2,6)
 for(let s of [-1,1]){
  box(g,wall,s*3,2.1,0,.1,4.3,6)
  box(g,oak,s*2.94,.6,0,.1,1.2,6)
  for(let h of [.14,1.2,3.82,4.14])box(g,gold,s*2.84,h,0,.16,.055,6)
  box(g,dark,s*2.85,1.49,0,.19,2.98,1.84)
  box(g,0x602b26,s*2.73,1.42,0,.1,2.84,1.55)
  for(let j of [-1,1])box(g,gold,s*2.66,1.43,j*.7,.03,2.76,.035)
  for(let h of [.1,1.1,2.8])box(g,gold,s*2.65,h,0,.03,.04,1.4)
  box(g,gold,s*2.57,1.05,.51,.2,.1,.1)
  lamp(g,s*2.6,2.36,-2)
  box(g,oak,s*2.83,2.1,2.87,.35,4.2,.22)
 }
 box(g,oak,0,4.05,2.87,6,.36,.25);box(g,gold,0,3.85,2.87,6,.04,.28)
 rod(g,gold,0,4,0,.5,.21);rod(g,cream,0,3.85,0,.45,.13);halo(g,0,3.73,0,2)
 bake(g);return g
}
const lobby=buildLobby(),bay=buildBay(),span=50
const rooms=[]
for(let i=-2;i<=2;i++){
 const room=i===0?lobby:lobby.clone();scene.add(room);rooms.push([room,i*span,false])
 for(let j=0;j<6;j++){
 const hall=i===0&&j===0?bay:bay.clone();scene.add(hall);rooms.push([hall,i*span+10+j*6,true])
 }}
const people=[]
function guest(x,z,angle,i){
 const g=group(),coat=i===5?0xffae12:[0x172330,0x39574f,0x472033,0x252033,0x693633][i%5],skin=[0xab7053,0xd9a585,0x815140][i%3]
 const body=group(g)
 box(body,coat,0,1.1,0,.44,.68,.26)
 box(body,0xffefcf,0,1.34,.14,.15,.24,.025);box(body,dark,0,1.32,.16,.05,.22,.03)
 rod(body,skin,0,1.49,0,.081,.15)
 mesh(body,ball,skin,0,1.64,0,.142,.185,.15)
 mesh(body,ball,0x201825,0,1.73,-.03,.155,.14,.165)
 box(body,skin,0,1.61,.142,.045,.07,.043)
 for(let s of [-1,1])box(body,0x170e17,s*.058,1.657,.14,.046,.018,.02)
 if(i%2){rod(body,dark,0,1.79,0,.228,.037);rod(body,dark,0,1.85,0,.153,.15)}
 bake(body)
 const limbs=[]
 for(let s of [-1,1]){
 const leg=group(g);leg.position.set(.113*s,.84,0)
 box(leg,dark,0,-.4,0,.17,.78,.2);box(leg,0x180e19,0,-.79,.045,.18,.11,.29)
 const arm=group(g);arm.position.set(.27*s,1.39,0)
 box(arm,coat,0,-.265,0,.135,.6,.175);box(arm,skin,0,-.609,0,.104,.142,.13)
 bake(leg);bake(arm);limbs.push([s,leg,arm])
 }
 const shadow=mesh(g,column,0x241727,0,.022,0,.35,.004,.22)
 const eyes=new T.Sprite(new T.SpriteMaterial({map:glow,color:0xff2111,blending:T.AdditiveBlending,depthWrite:false}))
 eyes.position.set(0,1.65,.18);eyes.scale.set(.78,.4,1);eyes.visible=false;g.add(eyes)
 people.push({home:{x,z,angle},x,z,angle,g,body,limbs,eyes,alert:0,i,pace:0})
}
function populate(){
 for(const p of people)scene.remove(p.g)
 people.length=0
 ;[[-2.4,-3,.5],[2.25,-5,2.9],[-4,2,1.2],[4.1,1,-1.45],[1.3,6,3.1],[0,-6,0],[1,-24,3.14],[-1,18,0],[1.5,9,0]].forEach((a,i)=>guest(...a,i))
}
const keys=new Set(),pad=$('#pad'),msg=$('#msg')
let px=0,pz=-.6,yaw=0,pitch=0,paused=false,clock=0,walk=0,alarm=0,grace=0,messageUntil=8,flash=0,stickX=0,stickY=0
const wrap=z=>z-span*Math.floor((z+25)/span)
const clamp=(v,a,b)=>Math.min(b,Math.max(a,v))
const say=(s,d=2.6)=>{msg.textContent=s;messageUntil=clock+d}
function clear(){keys.clear();stickX=stickY=0;$('#stick').style.transform=''}
window.addEventListener('blur',()=>{edge=0;clear()})
game.onkeydown=e=>{
 if(['Space','ArrowLeft','ArrowRight','ArrowUp','ArrowDown','KeyE','KeyW','KeyA','KeyS','KeyD'].includes(e.code))e.preventDefault()
 if(e.code==='Escape'&&!e.repeat&&phase!=='won'){if(paused){resume();return}edge=0;clear();paused=true;$('#pause').hidden=false;return}
 if(paused)return
 keys.add(e.code)
 if(e.repeat)return
 if(e.code==='KeyR')restart()
 if(e.code==='KeyE')interact()
}
window.onkeyup=e=>keys.delete(e.code)
game.onpointerdown=e=>{if(!e.target.closest('button'))game.focus({preventScroll:true})}
function drag(el,down,move,up){
 let id
 el.onpointerdown=e=>{if(id!=null)return;id=e.pointerId;el.setPointerCapture(id);down(e)}
 el.onpointermove=e=>{if(id===e.pointerId)move(e)}
 el.onlostpointercapture=e=>{if(id===e.pointerId){id=null;up()}}
}
let lastX,lastY,travel=0,edge=0
const look=(x,y,sensitivity)=>{
 yaw-=x*sensitivity
 pitch=clamp(pitch-y*sensitivity,-1.22,1.22)
}
function resume(){paused=false;$('#pause').hidden=true;game.focus()}
$('#pause').onclick=resume
canvas.addEventListener('pointerdown',e=>{
 if(e.button!==0)return
 lastX=e.clientX;lastY=e.clientY;travel=0
 canvas.setPointerCapture(e.pointerId)
})
canvas.addEventListener('pointerenter',e=>{
 if(e.pointerType==='mouse'){lastX=e.clientX;lastY=e.clientY}
})
canvas.addEventListener('pointerleave',()=>{edge=0})
canvas.addEventListener('pointermove',e=>{
 if(paused||phase==='won')return
 if(e.pointerType==='mouse'&&!canvas.hasPointerCapture(e.pointerId)){
  const r=canvas.getBoundingClientRect(),x=(e.clientX-r.left)/r.width
  edge=x<.07?-1:x>.93?1:0
  look(e.clientX-lastX,e.clientY-lastY,.003)
  lastX=e.clientX;lastY=e.clientY
  return
 }
 if(!canvas.hasPointerCapture(e.pointerId))return
 const dx=e.clientX-lastX,dy=e.clientY-lastY
 travel+=Math.hypot(dx,dy)
 look(dx,dy,.005);lastX=e.clientX;lastY=e.clientY
})
canvas.addEventListener('pointerup',e=>{
 if(!canvas.hasPointerCapture(e.pointerId)||travel>7)return
 const r=canvas.getBoundingClientRect()
 interact(2*(e.clientX-r.left)/r.width-1,1-2*(e.clientY-r.top)/r.height)
})
function steer(e){
 const r=pad.getBoundingClientRect(),x=e.clientX-r.left-48,y=e.clientY-r.top-48,l=Math.max(32,Math.hypot(x,y))
 stickX=x/l;stickY=y/l;$('#stick').style.transform='translate('+stickX*30+'px,'+stickY*30+'px)'
}
drag(pad,steer,steer,()=>{stickX=stickY=0;$('#stick').style.transform=''})
$('#dive').onclick=()=>interact(0,0,true)
$('#menu').onclick=()=>{paused=true;edge=0;clear();$('#pause').hidden=false}
$('#full').onclick=async()=>{try{if(document.fullscreenElement)await document.exitFullscreen();else await game.requestFullscreen()}catch{say('Open the standalone game for full screen.')}game.focus()}
for(const b of game.querySelectorAll('button'))b.onfocus=()=>game.focus({preventScroll:true})
const gap=z=>wrap(z-pz)
function range(p){return Math.hypot(p.x-px,gap(p.z))}
function onTarget(x=0,y=0){
 const p=courier()
 const pt=new T.Vector3(p.x,1.38,gap(p.z)).project(camera)
 return pt.z<1&&Math.hypot((pt.x-x)*camera.aspect,pt.y-y)<.34
}
function inReach(){return range(door)<3.2&&line(door)}
function interact(x=0,y=0,direct=false){
 if(paused)return
 if(phase==='won'){restart();return}
 if(phase==='bait'){
  const p=courier()
  if(!line(p)||range(p)>14||!direct&&!onTarget(x,y)&&!onTarget())return
  phase='tail';started=clock;step(260,.12);flash=.32
  messageUntil=0
 }else if(phase==='open'&&inReach())steal()

}
function valid(x,z){
 const a=Math.abs(x),b=Math.abs(wrap(z))
 return a<7.46&&(b<6.52||a<2.31)&&!(a>5.18&&b>1.17&&b<4.85)&&Math.hypot(a-3.57,b-5.55)>.72
}
function shift(p,x,z){
 if(valid(p.x+x,p.z))p.x+=x
 if(valid(p.x,p.z+z))p.z=wrap(p.z+z)
}
function line(p){
 const dz=wrap(p.z-pz)
 for(let j=1;j<16;j++)if(!valid(px+(p.x-px)*j/16,pz+dz*j/16))return false
 return true
}
let audio
function step(freq,v){
 if(!audio||audio.state!=='running')return
 const tone=audio.createOscillator(),gain=audio.createGain(),t=audio.currentTime
 tone.frequency.setValueAtTime(freq,t);tone.frequency.exponentialRampToValueAtTime(34,t+.11)
 gain.gain.setValueAtTime(v,t);gain.gain.exponentialRampToValueAtTime(.0001,t+.15)
 tone.connect(gain);gain.connect(audio.destination);tone.start();tone.stop(t+.16)
}
function sound(){if(window.AudioContext){audio??=new AudioContext();if(audio.state==='suspended')audio.resume()}}
game.addEventListener('pointerdown',sound);game.addEventListener('keydown',sound)
// The courier knows the door. The player only sees it once he opens it.
let phase,door,started,checking,code,finished
const safe=group(),file=group(safe)
box(safe,dark,0,1.35,0,.72,.86,.34)
box(safe,gold,0,1.35,.18,.66,.76,.06)
box(safe,0x271629,0,1.35,.22,.55,.65,.05)
box(file,cream,0,1.32,.33,.42,.28,.12)
box(file,0xa31b20,0,1.32,.4,.065,.065,.03)
halo(file,0,1.35,.5,1.65)

const courier=()=>people[5]
const exitMap=texture(512,160,c=>{
 c.fillStyle='#064534';c.fillRect(0,0,512,160)
 c.strokeStyle='#a4ffde';c.lineWidth=9;c.strokeRect(6,6,500,148)
 c.fillStyle='#dcfff7';c.font='bold 108px sans-serif';c.textAlign='center';c.fillText('EXIT',256,120)
})
const exits=[]
for(const [room,z,hall] of rooms){
 if(hall)continue
 const gate=group(room)
 const sign=new T.Sprite(new T.SpriteMaterial({map:exitMap,fog:false}))
 sign.position.y=2.7;sign.scale.set(3.45,1.08,1);gate.add(sign)
 for(const x of [-1.64,1.64]){
 const strip=box(gate,gold,x,1.12,0,.07,2.24,.07)
 strip.material=new T.MeshBasicMaterial({color:0x93ffcd})
 }
 exits.push(gate)
}
function restart(){
 px=0;pz=-.6;yaw=0;pitch=0;alarm=0;walk=0;clear()
 for(const p of people)Object.assign(p,p.home,{alert:0})
 phase='bait';started=null;checking=0;grace=0;messageUntil=0;flash=0
 door={x:Math.random()<.5?-2.12:2.12,z:Math.random()<.5?-16:-22}
 code=Math.floor(1000+Math.random()*9000)
 safe.visible=false;file.visible=true
}
function steal(){
 phase='escape';grace=clock+1.8;flash=.24;file.visible=false;step(330,.12)
 messageUntil=0
 for(const p of people){
  // The pursuit starts behind the player, leaving the escape route clear.
  if(range(p)<15&&gap(p.z)*Math.cos(yaw)+(p.x-px)*Math.sin(yaw)>0)p.alert=10
 }
}
function updateCourier(p,dt,d){
 if(phase==='bait'){
  p.angle=Math.atan2(px-p.x,-gap(p.z))
 }
 if(phase!=='tail')return 0
 const dx=door.x-p.x,dz=door.z-p.z,left=Math.hypot(dx,dz)
 if(left>.06){
  p.angle=Math.atan2(dx,dz)
  const stride=Math.min(left,dt*2.8)
  shift(p,dx/left*stride,dz/left*stride)
  return 2.8
 }
 p.angle=Math.sign(door.x)*Math.PI/2
 checking+=dt
 if(checking>.6){
  phase='open';safe.visible=true;step(215,.12)

 }
 return 0
}
function missionHUD(){
 const target=courier(),dist=range(target)
 safe.position.set(Math.sign(door.x)*2.44,0,gap(door.z))
 safe.rotation.y=-Math.sign(door.x)*Math.PI/2
 const bubble=$('#dive')
 const thought=new T.Vector3(target.x,2.25,gap(target.z)).project(camera)
 bubble.hidden=!(phase==='bait'||phase==='tail'&&clock-started<2.1)||thought.z>1||Math.abs(thought.x)>1||dist>14||!line(target)
 bubble.style.left=clamp(50+thought.x*50,26,74)+'%'
 bubble.style.top=clamp(50-thought.y*50,22,75)+'%'
 bubble.textContent=phase==='bait'?'“What if someone opened my safe?”':'“I have to check.”'
 bubble.style.pointerEvents=phase==='bait'?'auto':'none'
 $('#objective').textContent=phase==='bait'?'Steal the vault code':phase==='won'?'Code '+code+' extracted in '+finished+'s':''
 $('#dot').classList.toggle('ready',phase==='bait'&&onTarget())
 if(phase==='open'&&inReach())steal()
 for(const gate of exits)gate.visible=phase==='escape'||phase==='won'
 if(clock>messageUntil)msg.textContent=phase==='won'?'Play again':''
}

let previous=performance.now()
const key=k=>Number(keys.has(k))
function tick(now){
 const dt=Math.min(.05,(now-previous)/1000);previous=now;clock+=dt
 if(paused||phase==='won'){clock-=dt;requestAnimationFrame(tick);return}
 yaw+=(key('ArrowLeft')-key('ArrowRight')-edge)*dt*2.15
 const forward=key('KeyW')+key('ArrowUp')-key('KeyS')-key('ArrowDown')-stickY,side=key('KeyD')-key('KeyA')+stickX
 const length=Math.hypot(forward,side),speed=dt*(phase==='escape'||keys.has('ShiftLeft')||keys.has('ShiftRight')?6.9:3.7)/Math.max(1,length)
 const player={x:px,z:pz}
 shift(player,(side*Math.cos(yaw)-forward*Math.sin(yaw))*speed,(-forward*Math.cos(yaw)-side*Math.sin(yaw))*speed)
 px=player.x;pz=player.z
 const old=walk
 walk+=length*speed*2.55
 if(Math.floor(old/Math.PI)!==Math.floor(walk/Math.PI))step(106,.055)
 for(const [room,z] of rooms){
 room.position.z=z-pz
 room.visible=Math.abs(room.position.z)<68
 }
 let count=0,caught=false
 for(const p of people){
 const dz=-gap(p.z),dx=px-p.x,d=Math.max(.01,Math.hypot(dx,dz))
 if(p.alert&&d>20)p.alert=0
 if(p.alert){
 p.alert=Math.max(0,p.alert-dt);count++
 if(d<.88&&line(p)&&p.alert<8.55&&clock>grace)caught=true
 }
 const chase=p.alert>0&&p.alert<8.6
 let move=p.alert?(chase?3.25:0):.82
 if(p===courier()&&phase!=='escape'){
 move=updateCourier(p,dt,d)
 if(phase==='open'){p.angle=Math.PI;move=2;shift(p,0,-move*dt)}
 }else{
 if(p.alert&&d>20)p.alert=0
 if(p.alert){
 const bend=Math.abs(p.z)<7&&Math.abs(p.x)>2.28&&Math.abs(pz)>7
 const aim=bend?Math.atan2(-p.x,-p.z):Math.atan2(dx,dz)
 p.angle+=Math.atan2(Math.sin(aim-p.angle),Math.cos(aim-p.angle))*Math.min(1,dt*9)
 }else if(Math.abs(p.z)<6)p.angle+=dt*.22*Math.sin(clock+p.i)
 const ox=p.x,oz=p.z
 shift(p,Math.sin(p.angle)*dt*move,Math.cos(p.angle)*dt*move)
 if(move&&p.x===ox&&p.z===oz&&!p.alert)p.angle+=2.22
 if(!p.alert&&Math.abs(p.z)<7&&Math.abs(p.x)>2.25&&Math.abs(p.z)>6.38)p.angle=Math.atan2(-p.x,-p.z)
 }
 p.g.position.set(p.x,0,gap(p.z));p.g.rotation.y=p.angle
 const prev=p.pace;p.pace+=dt*move*(chase?3.6:5.4)
 if(chase&&d<9&&Math.floor(prev/Math.PI)!==Math.floor(p.pace/Math.PI))step(154,.22/(1+d))
 p.body.position.y=.024*Math.sin(p.pace*2);p.eyes.visible=!!p.alert
 for(const [s,l,a] of p.limbs){l.rotation.x=s*Math.sin(p.pace)*(chase?.66:.36);a.rotation.x=chase?-1.3:-l.rotation.x*.65}

 }
 alarm+=(Number(count>0)-alarm)*dt*6
 if(phase==='escape'&&Math.hypot(px,pz)<3.1){
 phase='won';finished=(clock-started).toFixed(1);messageUntil=0;clear();step(460,.1)
 }else if(caught){restart();say('They caught you. The dream reset.')}
 $('#status').textContent=phase==='escape'?'◆ '+code:''
 $('#status').style.color='#ffe0a5'
 flash=Math.max(0,flash-dt*1.65)
 $('#veil').style.boxShadow='inset 0 0 100px rgba(255,40,12,'+alarm*.5+')'
 $('#veil').style.backgroundColor='rgba(250,224,192,'+flash+')'
 camera.position.set(px,1.61+Math.sin(walk*2)*.016,0)
 camera.rotation.set(pitch,yaw,0,'YXZ')
 camera.fov=78;camera.updateProjectionMatrix()
 camera.updateMatrixWorld();missionHUD()
 view.render(scene,camera);requestAnimationFrame(tick)
}
populate();restart();requestAnimationFrame(tick)
