import SceneKit

/// Original geometry. Cached masters share their buffers across all summons.
/// Each asset faces +Z with its ground contact at the local origin.
enum Assets {
  static let names = [
    "fountain", "candelabra", "gift", "tree", "obelisk", "throne", "arch", "car", "case", "wall",
  ]
  private static var cache = [String: SCNNode]()
  static func spawn(_ name: String, seed: Int = 0) -> SCNNode? {
    guard names.contains(name) else { return nil }
    let variant = ["case", "car", "wall", "tree"].contains(name) ? Int(seed.magnitude % 12) : 0
    let key = name + String(variant)
    if cache[key] == nil {
      switch name {
      case "tree": cache[key] = Canopy.make(variant)
      case "car": cache[key] = Motor.make(variant)
      case "case": cache[key] = Luggage.make(variant)
      case "wall":
        cache[key] = Joinery.panel(
          3, 3.05, [0x36505e, 0x733848, 0x14403e][variant % 3], lights: false)
      default: cache[key] = furnishing(name)
      }
    }
    let node = cache[key]!.clone()
    node.name = name
    return node
  }

  private typealias V = SIMD3<Float>
  private static let gold = 0xb97831, ivory = 0xd3ae84, ember = 0xff4b12
  private static let jade = 0x164856, dark = 0x14334b, wine = 0x581231
  private static let stone = 0x97838b, water = 0x54d6fa
  private final class Part {
    let node = SCNNode()
    private var materials = [Int: SCNMaterial]()
    func mat(_ c: Int) -> SCNMaterial {
      if let m = materials[c] { return m }
      let m = SCNMaterial()
      m.lightingModel = .physicallyBased
      let color = NSColor(
        srgbRed: CGFloat(c >> 16) / 255, green: CGFloat(c >> 8 & 255) / 255,
        blue: CGFloat(c & 255) / 255, alpha: 1)
      m.diffuse.contents = color
      m.metalness.contents = c == gold ? 0.78 : 0.16
      m.roughness.contents = c == gold ? 0.27 : 0.46
      m.isDoubleSided = true
      if c == ember || c == water {
        m.emission.contents = color
        m.emission.intensity = c == ember ? 3 : 0.55
      }
      materials[c] = m
      return m
    }
    @discardableResult func add(_ g: SCNGeometry, _ p: V, _ c: Int) -> SCNNode {
      g.materials = [mat(c)]
      let n = SCNNode(geometry: g)
      n.simdPosition = p
      node.addChildNode(n)
      return n
    }
    @discardableResult func oval(_ p: V, _ r: V, _ c: Int) -> SCNNode {
      let g = SCNSphere(radius: 1)
      g.segmentCount = 16
      let n = add(g, p, c)
      n.simdScale = r
      return n
    }
    func box(_ p: V, _ size: V, _ c: Int) {
      add(
        SCNBox(
          width: CGFloat(size.x), height: CGFloat(size.y), length: CGFloat(size.z),
          chamferRadius: 0.017), p, c)
    }
    func horn(_ a: V, _ b: V, _ r: Float, _ tip: Float, _ c: Int) {
      let g = SCNCone(
        topRadius: CGFloat(tip), bottomRadius: CGFloat(r), height: CGFloat(simd_length(b - a)))
      g.radialSegmentCount = 14
      add(g, (a + b) * 0.5, c).simdOrientation = simd_quatf(
        from: [0, 1, 0], to: simd_normalize(b - a))
    }
    func ring(_ y: Float, _ radius: Double, _ thickness: Double, _ c: Int) {
      let g = SCNTorus(ringRadius: radius, pipeRadius: thickness)
      g.pipeSegmentCount = 10
      g.ringSegmentCount = 48
      add(g, [0, y, 0], c)
    }
    func chain(_ p: [V], _ r: [Float], _ c: Int) {
      for i in 1..<p.count {
        horn(p[i - 1], p[i], r[i - 1], r[i], c)
        if i < p.count - 1 { oval(p[i], V(repeating: r[i]), c) }
      }
    }
  }
  private static func furnishing(_ name: String) -> SCNNode {
    let p = Part()
    switch name {
    case "gift":
      p.box([0, 0.24, 0], [0.59, 0.48, 0.54], wine)
      p.box([0, 0.45, 0], [0.61, 0.09, 0.56], wine)
      p.box([0, 0.25, 0], [0.072, 0.5, 0.58], gold)
      p.box([0, 0.25, 0], [0.62, 0.51, 0.072], gold)
      for s: Float in [-1, 1] {
        let bow = p.add(SCNTorus(ringRadius: 0.066, pipeRadius: 0.017), [s * 0.075, 0.54, 0], gold)
        bow.simdScale = [1.34, 1, 0.68]
        bow.eulerAngles.x = .pi / 2
      }
    case "obelisk":
      p.box([0, 0.14, 0], [0.84, 0.28, 0.84], stone)
      p.box([0, 0.31, 0], [0.72, 0.072, 0.72], gold)
      p.box([0, 1.48, 0], [0.52, 2.29, 0.52], dark)
      let cap = SCNPyramid(width: 0.52, height: 0.52, length: 0.52)
      p.add(cap, [0, 2.62, 0], gold)
      for j in 0..<9 {
        p.box([0, 0.64 + Float(j) * 0.2, 0.262], [j % 3 == 0 ? 0.22 : 0.11, 0.025, 0.015], water)
      }
    case "arch":
      var curve: [V] = [[-1.55, 0, 0]]
      for i in 0...40 {
        let a = Float(i) * Float.pi / 40
        let v = V(-1.55 * cos(a), 2.17 + sin(a) * 1.25, 0)
        curve.append(v)
        p.oval(v + [0, 0, 0.12], [0.073, 0.073, 0.073], i % 3 == 0 ? wine : ivory)
      }
      curve.append([1.55, 0, 0])
      p.chain(curve, [Float](repeating: 0.114, count: curve.count), gold)
    case "throne":
      p.box([0, 0.44, 0], [1.06, 0.22, 0.89], wine)
      p.box([0, 1.18, -0.39], [0.96, 1.47, 0.17], wine)
      for s: Float in [-1, 1] {
        for z: Float in [-0.4, 0.4] {
          let a = V(s * 0.49, 0, z)
          p.horn(a, a + V(0, z < 0 ? 2.04 : 0.79, 0), 0.058, 0.068, gold)
        }
        p.box([s * 0.49, 0.79, 0], [0.145, 0.095, 0.96], gold)
      }
      for j in -3...3 {
        let x = Float(j) * 0.145
        p.horn([x, 1.9, -0.39], [x, 2.29 - abs(x) * 0.6, -0.39], 0.084, 0, gold)
      }
    case "candelabra":
      p.horn(.zero, [0, 0.18, 0], 0.27, 0.053, gold)
      p.horn([0, 0.18, 0], [0, 1.22, 0], 0.054, 0.033, gold)
      for i in -2...2 {
        let x = Float(i) * 0.225
        let cup = V(x, 1.39 - abs(x) * 0.48, 0)
        p.chain([[0, 0.78, 0], [x, 1.04, 0], cup], [0.037, 0.026, 0.072], gold)
      }
      let stand = p.node.flattenedClone()
      for i in -2...2 {
        let x = Float(i) * 0.225
        let wax = SCNCylinder(radius: 0.042, height: 0.24)
        wax.materials = [p.mat(ivory)]
        let taper = SCNNode(geometry: wax)
        taper.name = i == 2 ? "rightTaper" : (i == -2 ? "leftTaper" : "taper")
        taper.simdPosition = V(x, 1.51 - abs(x) * 0.48, 0)
        let wick = Wick.make()
        wick.position.y = 0.12
        taper.addChildNode(wick)
        stand.addChildNode(taper)
      }
      return stand
    case "fountain":
      p.horn(.zero, [0, 1.98, 0], 0.25, 0.085, stone)
      for i in 0...2 {
        let y = 0.3 + Float(i) * 0.72
        let r = 1.18 - Float(i) * 0.37
        p.horn([0, y - 0.21, 0], [0, y, 0], r * 0.45, r, stone)
        p.ring(y, Double(r), 0.052, gold)
        p.ring(y - 0.068, Double(r) * 0.87, 0.016, gold)
      }
      let fountain = p.node.flattenedClone()
      Water.install(fountain)
      return fountain
    default: preconditionFailure("Missing furnishing recipe")
    }
    return p.node.flattenedClone()
  }
}
