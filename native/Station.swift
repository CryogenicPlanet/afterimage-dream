import AppKit
import SceneKit

final class Station {
  let taxiSign = SCNNode()
  var lastCars: Bool?
  var arms = [[SCNNode]]()
  var crowdLegs = [[SCNNode]]()
  let patches = [SCNNode(), SCNNode()], envelope = SCNNode()
  let ends = SCNNode(), canopy = SCNNode(), neighbors = SCNNode()
  let scene = SCNScene(), eye = SCNNode(), passenger = SCNNode(), architecture = SCNNode()
  let fill = SCNLight(), sun = SCNLight(), board = SCNNode()
  var doors = [SCNNode](), legs = [SCNNode](), lamps = [SCNNode](), watchers = [SCNNode]()
  var lastNotice = -1, lastAccess: Int32 = -1
  let bronze = 0xc18a4a, navy = 0x17212c, teal = 0x235058
  func material(_ rgb: Int, _ glow: Bool = false) -> SCNMaterial {
    let m = SCNMaterial()
    m.diffuse.contents = color(rgb)
    if glow { m.lightingModel = .constant }
    return m
  }
  @discardableResult func block(
    _ x: Double, _ y: Double, _ z: Double, _ w: Double, _ h: Double, _ d: Double, _ c: Int,
    _ parent: SCNNode? = nil, _ r: Double = 0, _ lit: Bool = false
  ) -> SCNNode {
    let g = SCNBox(width: w, height: h, length: d, chamferRadius: r)
    g.materials = [material(c, lit)]
    let n = SCNNode(geometry: g)
    n.position = SCNVector3(x, y, z)
    (parent ?? architecture).addChildNode(n)
    return n
  }
  func label(_ s: String, _ width: Double, _ height: Double, _ fg: Int, _ bg: Int) -> SCNPlane {
    let size = NSSize(width: width * 180, height: height * 180)
    let img = NSImage(size: size)
    img.lockFocus()
    color(bg).setFill()
    NSRect(origin: .zero, size: size).fill()
    let font = NSFont.monospacedSystemFont(
      ofSize: min(size.height * 0.66, size.width / (0.68 * Double(s.count))), weight: .bold)
    let a: [NSAttributedString.Key: Any] = [.foregroundColor: color(fg), .font: font]
    let b = s.size(withAttributes: a)
    s.draw(
      at: NSPoint(x: (size.width - b.width) / 2, y: (size.height - b.height) / 2), withAttributes: a
    )
    img.unlockFocus()
    let plane = SCNPlane(width: width, height: height)
    let mat = SCNMaterial()
    mat.lightingModel = .constant
    mat.diffuse.contents = img
    plane.materials = [mat]
    return plane
  }
  func sign(
    _ s: String, _ x: Double, _ y: Double, _ z: Double, _ w: Double, _ h: Double,
    _ fg: Int = 0xffde9b, _ bg: Int = 0x14222e
  ) {
    let node = SCNNode(geometry: label(s, w, h, fg, bg))
    node.position = SCNVector3(x, y, z)
    architecture.addChildNode(node)
  }
  func person(_ root: SCNNode, _ coat: Int) {
    scene.rootNode.addChildNode(root)
    let shadow = block(0, 0.01, 0, 0.65, 0.01, 0.45, 0x11131c, root, 0.005)
    shadow.opacity = 0.45
    var sleeves = [SCNNode]()
    var pair = [SCNNode]()
    for s in [-1.0, 1.0] {
      let leg = SCNNode()
      root.addChildNode(leg)
      leg.position = SCNVector3(s * 0.106, 0.8, 0)
      pair.append(leg)
      let shin = SCNNode()
      shin.position.y = -0.38
      leg.addChildNode(shin)
      block(0, -0.19, 0, 0.156, 0.4, 0.2, navy, leg, 0.04)
      block(0, -0.19, 0, 0.156, 0.4, 0.2, navy, shin, 0.04)
      block(0, -0.36, 0.045, 0.17, 0.11, 0.29, 0x251d22, shin, 0.034)
      if root === passenger { legs.append(leg) }
      let shoulder = SCNNode()
      shoulder.position = SCNVector3(s * 0.262, 1.35, 0)
      root.addChildNode(shoulder)
      sleeves.append(shoulder)
      block(0, -0.285, 0, 0.132, 0.62, 0.2, coat, shoulder, 0.055)
      block(0, -0.60, 0, 0.112, 0.155, 0.13, 0x87472f, shoulder, 0.04)
    }
    arms.append(sleeves)
    if root !== passenger { crowdLegs.append(pair) }
    block(0, 1.03, 0, 0.47, 0.82, 0.34, coat, root, 0.09)
    block(0, 1.58, 0, 0.302, 0.39, 0.3, 0xc78259, root, 0.105)
    block(0, 1.706, -0.04, 0.327, 0.203, 0.3, 0x251924, root, 0.075)
    block(0, 1.739, 0, 0.48, 0.032, 0.46, navy, root, 0.015)
    block(0, 1.82, 0, 0.34, 0.16, 0.33, navy, root, 0.065)
    block(0, 1.777, 0, 0.345, 0.038, 0.337, coat, root, 0.017)
    for s in [-1.0, 1.0] { block(s * 0.067, 1.605, 0.15, 0.039, 0.026, 0.015, navy, root) }
    block(0, 1.553, 0.16, 0.044, 0.066, 0.037, 0xaa6746, root, 0.014)
    block(0, 1.49, 0.146, 0.071, 0.011, 0.014, 0x5b2d2a, root)
    block(0, 1.42, 0, 0.396, 0.125, 0.403, 0xa1372b, root, 0.046)
    block(-0.105, 1.22, 0.18, 0.105, 0.41, 0.045, 0xa1372b, root, 0.02)
    for i in 0...3 { block(0.04, 1.3 - Double(i) * 0.16, 0.174, 0.026, 0.026, 0.019, navy, root) }
  }
  init() {
    let root = scene.rootNode
    root.addChildNode(architecture)
    root.addChildNode(eye)
    eye.camera = SCNCamera()
    eye.camera?.fieldOfView = 68
    eye.camera?.zNear = 0.035
    scene.background.contents = color(0xffbd83)
    scene.fogColor = color(0xe99b79)
    scene.fogStartDistance = 17
    scene.fogEndDistance = 52
    let a = SCNNode()
    fill.type = .ambient
    fill.color = color(0xdee2ff)
    a.light = fill
    root.addChildNode(a)
    let b = SCNNode()
    sun.type = .directional
    sun.color = color(0xffe1b0)
    b.light = sun
    b.eulerAngles = SCNVector3(-0.93, 0.42, 0)
    root.addChildNode(b)
    for i in -11..<11 {
      for j in -4..<9 {
        block(
          Double(i) + 0.5, -0.06, Double(j) + 0.5, 0.997, 0.12, 0.997,
          (i + j) % 2 == 0 ? 0x555460 : 0x686474)
      }
    }
    for node in [ends, canopy, neighbors] { root.addChildNode(node) }
    // Removable panels above left luggage and the waiting area.
    for (i, center) in [-5.1, 1.0].enumerated() {
      let z = i == 0 ? -1.08 : 1.6
      let lo = i == 0 ? -11.0 : -2.0
      let hi = i == 0 ? -2.0 : 11.0
      func panel(_ x1: Double, _ x2: Double, _ z1: Double, _ z2: Double, _ parent: SCNNode) {
        block((x1 + x2) / 2, 6.12, (z1 + z2) / 2, x2 - x1, 0.14, z2 - z1, navy, parent)
      }
      canopy.addChildNode(patches[i])
      panel(lo, center - 0.17, -2.5, 9, canopy)
      panel(center + 0.17, hi, -2.5, 9, canopy)
      panel(center - 0.17, center + 0.17, -2.5, z - 0.17, canopy)
      panel(center - 0.17, center + 0.17, z + 0.17, 9, canopy)
      panel(center - 0.17, center + 0.17, z - 0.17, z + 0.17, patches[i])
    }
    for s in [-1.0, 1.0] {
      block(s * 11, 3, 2, 0.2, 6, 14, teal, ends)
      for i in 0...8 { block(s * 10.84, 2.8, Double(i) * 1.6 - 3.6, 0.2, 5.6, 0.17, bronze, ends) }
    }
    block(0, 3, 9, 22, 6, 0.2, teal)
    for i in -5...5 { block(Double(i) * 2, 2.8, 8.8, 0.15, 5.6, 0.2, bronze) }
    for y in [0.25, 1.25, 4.8] { block(0, y, 8.75, 22, 0.085, 0.12, bronze) }
    for i in -6...6 {
      let x = Double(i) * 2
      block(x, 5.85, 2, 0.16, 0.29, 15, navy)
      block(x, 4.75, -4, 0.09, 2.5, 0.1, navy)
    }
    for i in 0...4 {
      let z = Double(i) * 3 - 4
      block(0, 5.55, z, 22, 0.18, 0.19, navy)
      for x in [-8.0, -4, 0, 4, 8] {
        block(x, 5.12, z, 0.035, 0.85, 0.035, navy)
        block(x, 4.67, z, 1.1, 0.1, 0.5, bronze)
        let bulb = block(x, 4.59, z, 0.98, 0.064, 0.42, 0xffebb2, root, 0.02, true)
        lamps.append(bulb)
      }
    }
    for i in -12...12 {
      let h = Double((i + 17) * 79 % 9) + 5
      block(Double(i) * 2.6, h / 2, -21, 2.4, h, 2, 0x634456)
    }
    block(0, 1.52, -5.64, 26, 3.32, 3.5, 0x224653, nil, 0.18)
    block(0, 0.86, -3.85, 25, 0.16, 0.07, bronze)
    block(0, 2.72, -3.85, 25, 0.1, 0.07, bronze)
    for i in -7...7 where i != 5 {
      let x = Double(i) * 1.53
      block(x, 1.87, -3.845, 1.34, 1.19, 0.09, navy, nil, 0.044)
      block(x, 1.87, -3.78, 1.22, 1.04, 0.045, 0xffc687, nil, 0.02, true)
      block(x, 1.87, -3.74, 0.045, 1.04, 0.04, navy)
    }
    block(7.7, 1.31, -3.74, 1.57, 2.62, 0.1, 0xffe7b7, nil, 0, true)
    block(0, 0.012, -3.15, 22, 0.012, 0.14, 0xf1bb57)
    block(-1.275, 2.8, -1.3, 0.6, 5.6, 0.6, navy)
    for y in [0.2, 0.5, 3.3, 4.9] { block(-1.275, y, -1.3, 0.69, 0.08, 0.69, bronze) }
    block(5, 0.34, 3.5, 2.26, 0.68, 0.81, 0x683c32, nil, 0.06)
    block(5, 0.87, 3.82, 2.26, 0.67, 0.17, 0x683c32, nil, 0.05)
    for i in 1...6 {
      let x = Double(110 + i * 61 - 620) / 60
      block(x, 1.23, -1.69, 1, 2.46, 1, navy)
      let hinge = SCNNode()
      hinge.position = SCNVector3(x - 0.475, 0, -1.15)
      root.addChildNode(hinge)
      doors.append(hinge)
      block(0.475, 1.23, 0, 0.95, 2.35, 0.1, teal, hinge, 0.026)
      let number = SCNNode(geometry: label("0\(i)", 0.5, 0.31, gold, navy))
      number.position = SCNVector3(0.475, 1.82, 0.069)
      hinge.addChildNode(number)
      for j in 0...3 {
        block(0.475, 1.36 + Double(j) * 0.068, 0.07, 0.46, 0.024, 0.036, navy, hinge)
      }
      block(0.765, 1.03, 0.092, 0.098, 0.18, 0.06, bronze, hinge)
      block(x + 0.25, 1.17, -1.174, 0.34, 0.23, 0.02, 0xffefc7)
      block(x + 0.25, 1.17, -1.16, 0.055, 0.055, 0.014, 0xce4b25)
    }
    root.addChildNode(envelope)
    block(0, 1.38, 0, 0.59, 0.38, 0.016, 0xffedb4, envelope, 0.004, true)
    block(0, 1.38, 0.012, 0.59, 0.048, 0.01, 0xae4731, envelope, 0, true)
    sign("NOTICE    /    ROOF LEAK ABOVE LOCKERS", -4.97, 3.13, -1.26, 5.95, 0.38, navy, gold)
    sign("LEFT  LUGGAGE", -4.97, 2.69, -1.32, 5.95, 0.45)
    sign("07    NORTHBOUND    23:40", 1.7, 3.7, -1.24, 4.64, 0.48)
    board.position = SCNVector3(1.7, 3.18, -1.24)
    root.addChildNode(board)
    sign("7", 6.95, 3.54, -2, 0.97, 0.97, navy, gold)
    block(8.2, 1.6, 8.67, 2.8, 3.2, 0.15, navy)
    for x in [7.55, 8.85] { block(x, 1.5, 8.55, 1.23, 3, 0.12, teal) }
    taxiSign.position = SCNVector3(8.2, 3.55, 8.4)
    taxiSign.eulerAngles.y = .pi
    root.addChildNode(taxiSign)
    sign("TAXIS  /  EXIT  →", 7.65, 2.65, -1.98, 3.5, 0.43)
    person(passenger, 0xf2b239)
    for x in [-9.6, 3.4, 6.35] {
      let n = SCNNode()
      person(n, 0x344358)
      watchers.append(n)
      n.position = SCNVector3(x, 0, -0.42)
    }
    let baked = architecture.flattenedClone()
    architecture.removeFromParentNode()
    root.addChildNode(baked)
    for offset in [-22.0, 22.0] {
      let next = baked.clone()
      next.position.x = offset
      neighbors.addChildNode(next)
    }
  }
  func update(
    _ d: station_Dream, _ p: station_Walker, _ yaw: Double, _ pitch: Double, suspicion: Int = 0,
    talking: Bool = false, fx: Effects = Effects(), elapsed: Double = 0
  ) {
    eye.position = SCNVector3(p.x, 1.59, p.z)
    eye.eulerAngles = SCNVector3(pitch, yaw, 0)
    let x = Double(d.position - 620) / 60
    if lastCars != fx.carsAvailable {
      taxiSign.geometry = label(
        fx.carsAvailable ? "TAXIS  /  AVAILABLE" : "TAXIS  /  NO CARS LEFT", 4, 0.52,
        fx.carsAvailable ? 0xffdb86 : 0xff8362, navy)
      lastCars = fx.carsAvailable
    }
    let moving = d.walking
    let time = Double(d.ticks) / 30
    passenger.position = SCNVector3(x, d.seated ? -0.09 : 0, d.z)
    let facing = atan2(p.x - x, p.z - d.z)
    let attentive = suspicion >= 65 || (talking && hypot(p.x - x, p.z - d.z) < 3)
    let idle = 2.45 + 0.32 * sin(time * 0.45)
    let walkingYaw: Double =
      d.depth > 0 && d.position != d.destination
      ? .pi
      : d.position != d.destination
        ? (d.destination > d.position ? 1.57 : -1.57) : d.targetZ > d.depth ? 0 : .pi
    passenger.eulerAngles.y =
      moving
      ? walkingYaw
      : d.seated
        ? .pi
        : d.action == 10
          ? .pi
          : attentive ? facing : d.action == 17 || d.action == 18 ? 0 : d.action == 14 ? .pi : idle
    passenger.eulerAngles.z = fx.chilly && !moving ? 0.012 * sin(elapsed * 24) : 0
    envelope.isHidden = d.access == 0
    envelope.position = SCNVector3(Double(61 * d.access - 510) / 60, 0, -1.166)
    for (i, l) in legs.enumerated() {
      l.eulerAngles.x = d.seated ? -.pi / 2 : moving ? sin(time * 10) * (i == 0 ? 0.48 : -0.48) : 0
      l.childNodes.first?.eulerAngles.x = d.seated ? .pi / 2 : 0
      let lookingForRide = d.action == 17 && !moving && i == 1
      arms[0][i].eulerAngles.x =
        moving
        ? -l.eulerAngles.x * 0.65
        : lookingForRide ? -1.55 : d.seated ? -0.68 : fx.chilly ? -0.45 : 0
    }
    for (i, w) in watchers.enumerated() {
      // Independent walks with dwell time at each end. Evaluate from replay time.
      let period = [19.0, 26.0, 23.0][i]
      let phase = (elapsed + Double(i) * 4).truncatingRemainder(dividingBy: period)
      let span = [6.2, 5.3, 5.0][i]
      let returning = phase >= period / 2
      let segment = phase.truncatingRemainder(dividingBy: period / 2)
      let fraction = min(1, segment / span)
      let u = returning ? 1 - fraction : fraction
      let start = [(-9.55, 0.1), (1.6, 1.35), (9.6, -1.8)][i]
      let end = [(-9.55, 7.4), (-4.4, 1.35), (9.6, 4.7)][i]
      let dx = end.0 - start.0
      let dz = end.1 - start.1
      w.position = SCNVector3(start.0 + u * dx, 0, start.1 + u * dz)
      let walking = segment < span
      let heading = atan2(dx, dz) + (returning ? Double.pi : 0)
      let rest = [1.57, 3.1, -1.57][i] + 0.18 * sin(elapsed + Double(i))
      w.eulerAngles.y =
        d.suspicion >= 65 ? atan2(p.x - w.position.x, p.z - w.position.z) : walking ? heading : rest
      for (j, leg) in crowdLegs[i].enumerated() {
        let gesture = i == 0 ? -1.2 : i == 1 ? -0.45 : -2.1
        arms[i + 1][j].eulerAngles.x =
          walking
          ? sin(elapsed * 7 + Double(i)) * (j == 0 ? -0.26 : 0.26)
          : j == 1 && segment < span + 2.5 ? gesture : 0
        leg.eulerAngles.x = walking ? sin(elapsed * 7 + Double(i)) * (j == 0 ? 0.32 : -0.32) : 0
      }
      w.eulerAngles.z = fx.chilly && !walking ? 0.017 * sin(elapsed * 19 + Double(i)) : 0
    }
    if lastNotice != d.notice {
      board.geometry = label(notices[Int(d.notice)], 4.64, 0.5, 0xfbc26e, 0x14222e)
      lastNotice = Int(d.notice)
    }
    if lastAccess != d.access {
      for (i, n) in doors.enumerated() {
        n.removeAllActions()
        if i + 1 == Int(d.access) {
          n.runAction(.rotateTo(x: 0, y: -0.96, z: 0, duration: 0.38))
        } else {
          n.eulerAngles.y = 0
        }
      }
      lastAccess = d.access
    }
    fill.intensity = d.dark == 1 ? 125 : 620
    sun.intensity = d.dark == 1 ? 45 : 1040
    for n in lamps { n.isHidden = d.dark == 1 }
    scene.fogStartDistance = d.notice == 5 ? 0 : 17
    scene.fogEndDistance = d.notice == 5 ? 12 : 52
  }
}
