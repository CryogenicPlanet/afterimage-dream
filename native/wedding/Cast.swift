import SceneKit
import simd

final class GuestModel {
  let node = SCNNode()
  private let movement:Movement
  private let face:Expression
  private let rig:BodyRig
  private let body,head:SCNNode
  private let arms:[Sleeve]
  private let legs:[Leg]
  private var samples:[(SCNNode,[SIMD4<Float>])] { rig.samples }

  func scatter(_ batch: inout PointField.Batch, time: Double) {
    guard let face = samples.first(where: { $0.0 === head }) else { return }
    let matrix = head.simdWorldTransform
    let drift = Float(0.8 + 0.2 * sin(time * 1.7 + phase))
    let t = Float(time * 2 + phase)
    for (i, local) in face.1.enumerated() {
      let world = matrix * local
      let k = Float(i)
      let band = sin(64 * world.y + t)
      let spread = 0.5 + 0.5 * sin(k * 7.73 + t)
      let dx = drift * (0.028 + 0.14 * spread * spread)
      let wave = 0.061 * sin(k * 17.1)
      let hue = k * 7.73 + world.y * 4
      let color =
        SIMD3(cos(hue), cos(hue + 2.094), cos(hue + 4.189)) * 0.48 + SIMD3<Float>(repeating: 0.5)
      let pos = SIMD4<Float>(
        world.x + dx * band, world.y + wave, world.z + 0.06 * cos(4 * k + t), 1)
      batch.xyz.append(pos)
      batch.rgba.append(SIMD4(color * color * (0.42 + 0.8 * spread), 0.005))
    }
  }
  func expose(_ pose: inout [SIMD3<Float>], time: Double) {
    let drift = Float(sin(time * 4 + phase)) * 0.026
    for (part, points) in samples {
      let matrix = part.simdWorldTransform
      for (k, v) in points.enumerated() {
        if part === head && k % 5 != 0 { continue }
        let p = matrix * v
        let scan = sin(floor(p.y * 90) * 43 + Float(time) * 5)
        pose.append(SIMD3(p.x + drift + scan * 0.014, p.y, p.z + scan * 0.012))
      }
    }
  }
  private var carried: (HandProps.Item,SCNNode)?
  var palms: [SIMD3<Float>] { arms.map { $0.contact } }
  var propInHand: HandProps.Item? { carried?.0 }
  private let index: Int
  private let phase: Double
  private var previousPosition: SIMD3<Float>?
  private var cycle = 0.0
  private var gait = 0.0, dance = 0.0, last = 0.0
  init(index i: Int, name: String) {
    index = i
    phase = Double(i) * 2.39
    node.name = name
    let rig=BodyRig(i)
    self.rig=rig
    movement=Movement(rig,i)
    face=Expression(rig)
    body=rig.root
    head=rig.head
    arms=[Sleeve(rig,"r",-1),Sleeve(rig,"l",1)]
    legs=[Leg(rig,"r",-1),Leg(rig,"l",1)]
    node.addChildNode(body)
    if i==0 { Cloth.veil(body) }
    if i==1 || i==5 {
      let pin=Floristry.spray(i,radius:0.032)
      pin.position=SCNVector3(0.105,0.14,0.136)
      pin.eulerAngles.x=1.06
      rig["spine_03"].addChildNode(pin)
    }
    let shadow = SCNPlane(width: 1.46, height: 2.08)
    let mat = SCNMaterial()
    mat.lightingModel = .constant
    mat.diffuse.contents = NSColor.black
    mat.writesToDepthBuffer = false
    mat.blendMode = .alpha
    mat.shaderModifiers = [
      .fragment: """
      #pragma transparent
      #pragma body
      float2 xy = (_surface.diffuseTexcoord - 0.5)*2.;
      _output.color.a = 0.86*(1.-smoothstep(0.03,0.92,dot(xy,xy)));
      """
    ]
    shadow.materials = [mat]
    let shadowNode = SCNNode(geometry: shadow)
    shadowNode.eulerAngles.x = -.pi / 2
    shadowNode.position = SCNVector3(0, 0.034, -0.15)
    shadowNode.renderingOrder = 22
    node.addChildNode(shadowNode)
  }

  private func prop(_ item: HandProps.Item?, _ point: SIMD3<Float>, _ tilt: Double = 0) {
    if item != carried?.0 {
      carried?.1.removeFromParentNode()
      carried = nil
      if let item {
        let n = HandProps.make(item)
        body.addChildNode(n)
        carried = (item,n)
      }
    }
    if let n = carried?.1 {
      n.simdPosition = point
      n.eulerAngles.x = tilt
    }
  }

  func animate(time: Double, moving: Bool, dancing: Bool, watching: Bool, swing: Double = 0,
               run: Performance? = nil, action: Gesture? = nil, social:Bool=false) {
    let dt = max(0, min(0.12, time - last))
    if time < last { gait = 0; dance = 0; cycle = 0 }
    last = time
    let pos = node.simdPosition
    let travel = Double(simd_distance(pos, previousPosition ?? pos))
    previousPosition = pos
    let paired = action == .duet
    face.play(time,dt,phase,speaking:social && !moving,alarm:watching,action:action)
    let stepped = moving && dt > 0 && travel > 0.00001 && travel <= dt * 4.1
    if stepped { cycle = (cycle + travel / movement.stride).truncatingRemainder(dividingBy: 1) }
    gait += ((stepped ? 1.0 : 0.0) - gait) * min(1, dt * 14)
    dance += ((dancing && !moving && !watching && !paired ? 1.0 : 0.0) - dance) * min(1, dt * 8)
    let clock = run?.clock ?? 0
    let beat = paired ? run!.beat : time * 5.35 + phase
    let breath = sin(time*1.8+phase)
    let idle = (action == nil && !watching ? (1-gait)*(1-dance) : 0)
    let weight = 0.48 * sin(time*0.89 + phase) + 0.52 * sin(time*0.476 + phase)
    let first = run?.dancers.first == index
    let step = beat * 0.5 + (first ? 0 : .pi)
    let gesture = 0.5 + 0.5*sin(0.85*time + phase)
    let root=movement.pose(time,dt,cycle,gait,social && action==nil && !watching,action == .applause,paired)
    body.simdPosition=root
    body.position.y += paired ? -0.008+0.011*cos(beat*2) : 0.009*dance*(1+sin(beat*2))
    body.eulerAngles=SCNVector3(0,paired ? 0.055*sin(step) : 0.18*dance*cos(beat),0)
    head.eulerAngles.y += paired ? 0.06*sin(step) : 0.14*weight*idle
    head.eulerAngles.x += paired ? (first ? -0.13 : 0.115)+0.024*breath : 0.024*breath+0.045*dance*sin(beat)
    head.eulerAngles.z += 0.021*weight*(paired ? 0.95 : idle)
    for j in 0..<2 {
      let side: Double = j == 0 ? -1 : 1
      if paired || dance>0.05 {
        let lift=0.032*pow(max(0,side*cos(step)),2)
        let forward=side*0.074*sin(beat)
        let across=0.056*sin(step)*(0.4+0.6*side*cos(step))
        legs[j].place(across,lift-body.position.y,forward,0)
      }
      if swing>0 || dance>0.05 {
        arms[j].relaxed(0.11-0.28*dance-(j==1 ? swing*1.58 : 0),
          side*(0.111+0.036*gesture+0.16*dance*(1+sin(beat+side))),0.225+0.06*gesture)
      } else { arms[j].curl(0.24) }
    }
    let left = arms[0], right = arms[1]
    typealias V = SIMD3<Float>
    let sway = Float(0.008 * breath)
    switch action {
    case .duet:
      prop(nil,.zero)
      guard let run else { return }
      // Same two world-space contact points for both partners, opposite hands.
      let (a,angle) = run.pairPose(run.dancers[0])
      let b = run.pairPose(run.dancers[1]).0
      let perp = Point(cos(angle),-sin(angle))
      for k in 0...1 {
        let side: Double = k == 0 ? -1 : 1
        let q = (a+b)*0.5 + perp*(side*(0.326+0.028*sin(step*2)))
        let y = 1.238 + side * 0.089 + 0.037*sin(beat*0.5) + 0.018*cos(beat)
        let world = V(Float(q.x),Float(y),Float(q.y))
        arms[first ? k : 1-k].reach(body.simdConvertPosition(world,from:nil))
      }
    case .cheers, .toast:
      let delay = action == .toast ? 0 : 0.95 + Double(index%7)*0.19
      let t = (clock-delay).truncatingRemainder(dividingBy: 9.6)
      let raise = Float(max(0,min(1,t*1.7,(4.9-t)*1.1)))
      let hand = V(0.208+raise*0.074,1.17+sway+raise*0.34,0.284+raise*0.132)
      right.reach(hand)
      prop(.flute, hand)
      if action == .toast {
        left.reach(V(-0.155-Float(gesture)*0.185,1.031+sway,0.244),grip:0.22)
        head.eulerAngles.y = 0.44*sin(clock*0.93)
      }
    case .applause:
      prop(nil,.zero)
    case .camera:
      let lift = Float(min(1,clock*1.6))
      let q = V(-0.018,1.16 + 0.438*lift,0.237 - 0.079*lift)
      prop(.camera,q)
      left.reach(q + V(-0.044,-0.046,0.062))
      right.reach(q + V(0.079,0,0.02))
    case .tickets, .key, .print, .recorder:
      head.eulerAngles.x = 0.33 + 0.045*breath
      let q = V(0.052,1.209+sway,0.325 + 0.023 * Float(weight))
      prop(action == .key ? .key : action == .recorder ? .recorder : action == .print ? .photo : .tickets,q,-0.36)
      right.reach(q+V(action == .key ? 0.025 : 0.056,0,0))
      left.reach(q+V(-0.079,-0.015,sway))
    default:
      if index == 0 {
        let q = V(0,1.049+sway,0.292)
        prop(.bouquet,q)
        left.reach(q + V(-0.029,-0.021,0))
        right.reach(q + V(0.029,0.025,0))
      } else if index == 2 {
        let q = V(-0.044,1.094+sway,0.237)
        prop(.camera,q,0.43)
        left.reach(q + V(-0.065,-0.021,0.02))
        right.reach(q + V(0.079,0.021,-0.025))
      } else if !watching && swing == 0 && !moving && !dancing && index % 4 == 3 && action != .pose {
        let q = V(0.114,1.097+sway,0.255)
        prop(.flute,q)
        right.reach(q)
      } else {
        prop(nil,.zero)
        if !moving && !watching && !dancing && index%3 == 0 && swing == 0 {
          right.reach([0.041,0.962+sway,0.174])
          left.reach([-0.014,0.987+sway,0.195])
        }
      }
    }
  }
}
