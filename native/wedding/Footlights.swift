import SceneKit

// One shadow map follows the people on stage. Stationary fill comes from the
// windows and the two banks of votives, leaving the spectators in silhouette.
final class Footlights {
  private let key = SCNNode(), edge = SCNNode(), flash = SCNNode()
  private var wash = [SCNNode]()
  private var aim = Point(0,3.3)
  private var last = -1.0
  init(_ root: SCNNode) {
    func light(_ node: SCNNode, _ color: Int, _ start: Double, _ end: Double) -> SCNLight {
      let l = SCNLight()
      l.type = .omni
      l.color = rgb(color)
      l.attenuationStartDistance = start
      l.attenuationEndDistance = end
      l.attenuationFalloffExponent = 2
      node.light = l
      root.addChildNode(node)
      return l
    }
    let spot = light(key,0xffd2a0,3.6,8.5)
    spot.type = .spot
    spot.spotInnerAngle = 25
    spot.spotOuterAngle = 58
    spot.castsShadow = true
    spot.shadowMapSize = CGSize(width:1536,height:1536)
    spot.shadowColor = rgb(0x170f28).withAlphaComponent(0.84)
    spot.shadowRadius = 5
    spot.shadowSampleCount = 12
    spot.shadowBias = 0.006
    spot.zNear = 0.44
    spot.zFar = 11
    let rim = light(edge,0x88c5ff,1,5)
    rim.type = .spot
    rim.spotInnerAngle = 23
    rim.spotOuterAngle = 67
    _ = light(flash,0xf4f3ff,2.2,7)
    for s in [-1.0,1] {
      let node = SCNNode()
      _ = light(node,s < 0 ? 0xff8b42 : 0xffbb70,0.8,5.15)
      node.position = SCNVector3(s*3.18,1.61,-6.32)
      wash.append(node)
    }
  }

  func update(_ t: Double, _ dark: Bool, _ director: Director, _ people: [Person]) {
    let run = director.current
    let active = run?.state == .live
    let goal = run.flatMap { $0.state == .waiting ? nil : $0.center } ?? Point(0,3.3)
    let dt = t <= 0 || last < 0 ? 10 : max(0,t-last)
    if goal != aim {
      let delta = goal-aim
      aim += delta * (1-exp(-2.4*dt))
    }
    last = t
    let dancing = active && run?.dancers.count == 2
    let height = aim.y > 9 || abs(aim.x) > 10 ? 4.4 : 5.05
    let target = SCNVector3(aim.x,1.0,aim.y)
    key.position = SCNVector3(aim.x-1.97,height,aim.y+1.98)
    key.look(at:target)
    key.light?.intensity = dark ? 0 : dancing ? 89 : active ? 84 : 68
    edge.position = SCNVector3(aim.x+1.9,3.3,aim.y-2.2)
    edge.look(at:target)
    edge.light?.intensity = dark ? 0 : dancing ? 73 : 49
    for n in wash { n.light?.intensity = dark ? 0 : 7 }
    if !dark, t < director.flashUntil, let run,
      let i = run.marks.first(where: { $0.value.action == .camera })?.key {
      let q = people[i].pos
      flash.position = SCNVector3(q.x,1.66,q.y-0.18)
      flash.light?.intensity = 580*min(1,(director.flashUntil-t)*10)
    } else { flash.light?.intensity = 0 }
  }
}
