// A folding run of any length from its hinge points. Each part is drawn from
// its own hinge at [0,0,0] to the next one at `to`.
const count=4, span=.6, y=1.1;
const track=Array.from({length:count+1},(_,i)=>[(i-count/2)*span,y,0]);
const p=craft("Winch",0,3.3,[
  box("wood",[0,.55,0],[.22,1.1,.23]),
  box("brass",[0,1.2,0],[.38,.24,.28])
]);
animate("Partition",[
  box("metal",[0,2.2,0],[count*span+.2,.08,.12]),
  chain(track,(to,i)=>[
    box(i%2?"metal":"glass",[to[0]/2,0,0],[span-.03,2,.04]),
    rod("brass",[[0,-.9,0],[0,.9,0]],.018)
  ],{axis:[0,1,0],fold:80,solid:true})
],[2.6,0,1.4],{ground:false,face:false,solid:true,pose:0});
interact(p,{label:"Fold",onUse:"self.state^=1;servo('Partition',self.state,.8)"});
