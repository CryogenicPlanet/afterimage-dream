import SceneKit

// Use the same camera, lighting and skinning path as a player walking up to
// someone. A valid transform on a bone is not proof that the mesh followed it.
func checkCast(_ game:Game,_ shot:(String)->Void) {
  for p in game.people { p.model.node.isHidden=true }
  game.echoes.reset()
  game.p=Point(0,5.65)
  game.pitch = -0.28
  game.yaw=0
  for i in [0,1,2,4,5,6,7,9] {
    let model=game.people[i].model
    model.node.isHidden=false
    model.node.eulerAngles.y=0.22
    model.node.position=SCNVector3(0,0,3.3)
    model.animate(time:0,moving:false,dancing:false,watching:false)
    for n in 1...32 {
      model.animate(time:Double(n)/30,moving:false,dancing:false,watching:false,social:i==7)
    }
    shot("person-\(i)")
    if i==0 || i==1 || i==7 {
      game.p=Point(0,4.4)
      game.pitch = -0.08
      shot("face-\(i)")
      game.p=Point(0,5.65)
      game.pitch = -0.28
    }
    if i==1 || i==4 {
      model.node.eulerAngles.y = .pi/2
      for n in 0...30 {
        let x=Double(n-15)*0.04
        model.node.position.x=x
        model.animate(time:1.2+Double(n)/30,moving:true,dancing:false,watching:false)
        if [9,16,24].contains(n) { shot("stride-\(i)-\(n)") }
      }
    }
    model.node.isHidden=true
  }
  game.people.forEach { $0.model.node.isHidden=false }
}
