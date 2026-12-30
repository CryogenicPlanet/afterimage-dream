import SceneKit

final class Air {
  private let field = SCNNode()
  private let program = Prism.program()
  private var points = [Float](repeating: 0, count: 4096 * 8)
  private var fireClock = 0.0
  private(set) var count = 0
  let snowfall: Snowfall
  func reset() {
    snowfall.reset()
    fireClock = 0
    count = 0
    field.childNodes.forEach { $0.removeFromParentNode() }
    for system in [smoke, sparks] { system.reset() }
    guard let path = Bundle.main.path(forResource: "Burst", ofType: "efkefc"),
      vows_fx_reset(path) == 1
    else {
      NSLog("Effekseer burst unavailable")
      return
    }
  }
  func advance(_ dt: Double, _ site: FireSite?) {
    guard let program else { return }
    fireClock -= dt
    if let site, fireClock <= 0 {
      vows_fx_burst(Float(site.x), Float(site.y + 0.08), Float(site.z), 1)
      fireClock = 0.48
    }
    count = Int(vows_fx_step(Float(dt), &points, 4096))
    field.childNodes.first?.removeFromParentNode()
    if count == 0 { return }
    var batch = PointField.Batch()
    for i in stride(from: 0, to: count * 8, by: 8) {
      batch.xyz.append(SIMD4(points[i], points[i + 1], points[i + 2], 1))
      batch.rgba.append(SIMD4(points[i + 4], points[i + 5], points[i + 6], points[i + 7]))
    }
    field.addChildNode(batch.node(program))
  }
  let emitter = SCNNode()
  let smoke = SCNParticleSystem(), sparks = SCNParticleSystem()
  static let sprite = Finish.image(64, 64) { x, y in
    let r = hypot(Double(x) - 31.5, Double(y) - 31.5) / 32
    return SIMD3(repeating: exp(-r * r * 5))
  }
  init(_ root: SCNNode) {
    snowfall = Snowfall(root)
    root.addChildNode(field)
    root.addChildNode(emitter)
    for system in [smoke, sparks] {
      let node = SCNNode()
      let ember = system === sparks
      node.position = SCNVector3(0, 0.08, 0)
      system.birthRate = 0
      system.emitterShape = SCNCylinder(radius: 0.14, height: 0.1)
      system.birthDirection = .constant
      system.emittingDirection = SCNVector3(0, 1, 0)
      system.spreadingAngle = 22
      system.particleVelocity = ember ? 2.9 : 1.25
      system.particleVelocityVariation = 0.48
      system.particleLifeSpan = (ember ? 1.1 : 2.3)
      system.particleSize = (ember ? 0.014 : 0.49)
      system.particleSizeVariation = system.particleSize * 0.48
      system.particleImage = Air.sprite
      system.blendMode = .additive
      system.particleColor = (ember ? rgb(0xffb558) : rgb(0x421105))
      system.loops = true
      system.isLightingEnabled = false
      node.addParticleSystem(system)
      emitter.addChildNode(node)
    }
  }
  func update(_ t: Double, _ site: FireSite?) {
    let fire = site != nil
    if let site { emitter.position = SCNVector3(site.x, site.y, site.z) }
    let time = Float(t)
    let draft = Double(vows_wind(emitter.simdPosition.x, emitter.simdPosition.z, time)) * 1.8
    sparks.acceleration = SCNVector3(draft, -1.2, 0.18)
    smoke.acceleration = SCNVector3(draft, 0.3, 0.18)
    sparks.birthRate = fire ? 24 : 0
    smoke.birthRate = fire ? 7 : 0
  }
  func burst(_ root: SCNNode, at point: SCNVector3, stone: Bool) {
    if stone { vows_fx_burst(Float(point.x), Float(point.y), Float(point.z), 0) }
    let system = SCNParticleSystem()
    system.loops = false
    system.emissionDuration = 0.08
    system.birthRate = stone ? 1400 : 135
    system.emittingDirection = SCNVector3(0, 1, 0)
    system.birthDirection = .constant
    system.spreadingAngle = 95
    system.particleVelocity = stone ? 2.4 : 0.37
    system.particleLifeSpan = stone ? 0.68 : 0.32
    system.particleSize = stone ? 0.046 : 0.018
    system.particleColor = stone ? rgb(0xc38959) : rgb(0xcbdafc)
    system.acceleration = SCNVector3(0, stone ? -8 : -1.8, 0)
    let n = SCNNode()
    n.position = point
    root.addChildNode(n)
    n.addParticleSystem(system)
    n.runAction(.sequence([.wait(duration: 1), .removeFromParentNode()]))
  }
}
