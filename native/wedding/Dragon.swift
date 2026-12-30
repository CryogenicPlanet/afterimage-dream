import SceneKit
import simd

/// Branches and flight surfaces share the same local skeleton. Units are metres.
final class Dragon: SCNNode {
  private typealias V = SIMD3<Double>
  private static let tau = Double.pi * 2

  private final class Surface {
    var positions = [SCNVector3]()
    var normals = [SCNVector3]()
    var indices = [Int32]()
    let material = SCNMaterial()

    init(_ name: String, _ hex: Int, _ metal: Double, _ rough: Double, glow: Double = 0) {
      material.name = name
      let color = NSColor(
        srgbRed: CGFloat(hex >> 16) / 255, green: CGFloat(hex >> 8 & 255) / 255,
        blue: CGFloat(hex & 255) / 255, alpha: 1)
      material.lightingModel = .physicallyBased
      material.diffuse.contents = color
      material.metalness.contents = metal
      material.roughness.contents = rough
      material.isDoubleSided = true
      if glow > 0 {
        material.emission.contents = color
        material.emission.intensity = glow
      }
    }

    // Share normals across a patch, keeping sharp creases at panel boundaries.
    func patch(_ w: Int, _ h: Int, flip: Bool = false, _ point: (Double, Double) -> V) {
      let base = Int32(positions.count)
      let stride = w + 1
      var grid = [V]()
      for j in 0...h {
        for i in 0...w {
          grid.append(point(Double(i) / Double(w), Double(j) / Double(h)))
        }
      }
      for j in 0...h {
        for i in 0...w {
          let k = i + stride * j
          let p = grid[k]
          let dx = grid[k + (i < w ? 1 : 0)] - grid[k - (i > 0 ? 1 : 0)]
          let dy = grid[k + (j < h ? stride : 0)] - grid[k - (j > 0 ? stride : 0)]
          let cross = simd_cross(dx, dy)
          let n = cross * ((flip ? -1.0 : 1.0) / max(simd_length(cross), 1e-12))
          positions.append(SCNVector3(p.x, p.y, p.z))
          normals.append(SCNVector3(n.x, n.y, n.z))
          if i < w && j < h {
            let a = base + Int32(k)
            let b = a + Int32(stride)
            indices += flip ? [a, b, a + 1, a + 1, b, b + 1] : [a, a + 1, b, a + 1, b + 1, b]
          }
        }
      }
    }

    func rod(_ a: V, _ b: V, _ r: Double, _ end: Double? = nil, steps: Int = 8) {
      let axis = simd_normalize(b - a)
      let up = abs(axis.y) > 0.9 ? V(1, 0, 0) : V(0, 1, 0)
      let x = simd_normalize(simd_cross(axis, up))
      let y = simd_cross(axis, x)
      patch(steps, 1) { u, v in
        let dir = x * cos(u * tau) + y * sin(u * tau)
        return a + (b - a) * v + dir * (r + ((end ?? r) - r) * v)
      }
    }

    func oval(_ center: V, _ radii: V) {
      patch(20, 10, flip: true) { u, v in
        let t = (v - 0.5) * 3.14
        return center + radii * V(cos(t) * cos(u * tau), sin(t), cos(t) * sin(u * tau))
      }
    }

    func attach(to root: SCNNode) {
      guard !indices.isEmpty else { return }
      let g = SCNGeometry(
        sources: [.init(vertices: positions), .init(normals: normals)],
        elements: [.init(indices: indices, primitiveType: .triangles)])
      g.materials = [material]
      let node = SCNNode(geometry: g)
      node.name = material.name
      root.addChildNode(node)
    }
  }

  private typealias Knot = (V, Double)
  private let spine = SCNNode(), head = SCNNode(), tail = SCNNode()
  private let wings = [SCNNode(), SCNNode()]
  private static func sweep(
    _ mesh: Surface, _ knots: [Knot], _ aspect: Double = 1, _ sides: Int = 12
  ) {
    let count = knots.count - 1
    var frames = [(V, V, V)]()
    let steps = count * 4
    var x = V(1, 0, 0)
    for k in 0...steps {
      let i = min(count - 1, k / 4)
      let t = Double(k - i * 4) * 0.25
      let a = knots[max(0, i - 1)].0
      let b = knots[i].0
      let c = knots[i + 1].0
      let d = knots[min(count, i + 2)].0
      let m = (c - a) * 0.5
      let n = (d - b) * 0.5
      let u = 3 * (c - b) - 2 * m - n
      let v = m + n - 2 * (c - b)
      let p = b + (m + (u + v * t) * t) * t
      let axis = simd_normalize(m + u * (2 * t) + v * (3 * t * t))
      if abs(simd_dot(axis, x)) > 0.99 { x = abs(axis.y) < 0.9 ? V(0, 1, 0) : V(0, 0, 1) }
      let y = simd_normalize(simd_cross(axis, x))
      x = simd_cross(y, axis)
      let radius = knots[i].1 * (1 - t) + knots[i + 1].1 * t
      frames.append((p, x * radius, y * (radius * aspect)))
    }
    mesh.patch(sides, steps) { s, t in
      let (p, x, y) = frames[Int((t * Double(steps)).rounded())]
      return p + x * cos(s * tau) + y * sin(s * tau)
    }
  }
  override init() {
    super.init()
    addChildNode(spine)
    spine.addChildNode(head)
    spine.addChildNode(tail)
    let hide = Surface("Obsidian", 0x352949, 0.43, 0.36, glow: 0.12)
    let plate = Surface("Petrol", 0x357380, 0.65, 0.29, glow: 0.37)
    let horn = Surface("Burnished ivory", 0xd49062, 0.57, 0.3, glow: 0.11)
    let scales = Surface("Amethyst", 0x754489, 0.58, 0.32, glow: 0.37)
    Self.sweep(
      hide,
      [
        (V(0, 0, -1), 0.19), (V(0, 0, -0.6), 0.36), (V(0, 0, 0), 0.39), (V(0, 0, 0.43), 0.45),
        (V(0, 0.14, 0.8), 0.29), (V(0, 0.36, 1.14), 0.22), (V(0, 0.41, 1.43), 0.2),
      ], 1.19, 28)
    for i in 0...17 {
      let z = -0.85 + Double(i) * 0.125
      let y = 0.48 + min(0, z + 0.4) * 0.36 + max(0, z - 0.55) * 0.25
      let h = 0.19 + 0.1 * cos(z * 4)
      Self.sweep(
        plate,
        [
          (V(0, y - 0.08, z), 0.083), (V(0, y + h * 0.55, z - 0.055), 0.04),
          (V(0, y + h, z - 0.19), 0.001),
        ], 1, 7)
      for side in [-1.0, 1.0] {
        let width = 0.39 + min(0, z + 0.45) * 0.26 - max(0, z - 0.46) * 0.21
        let base = y - width * 1.1
        for j in 0...5 {
          let a = Double(j) * 0.46 + 0.32
          let p = V(side * width * sin(a), base + width * 1.2 * cos(a), z)
          let edge = p + V(side * 0.045 * sin(a), 0.057 * cos(a), -0.16)
          (j % 2 == 0 ? scales : plate).rod(p, edge, width * 0.24, 0.012, steps: 7)
        }
      }
    }
    for side in [-1.0, 1.0] {
      for fore in [true, false] {
        let z = fore ? 0.55 : -0.61
        let x = side * (fore ? 0.41 : 0.45)
        let foot = V(x, -0.89, z - 0.13)
        Self.sweep(
          hide,
          [
            (V(side * 0.23, 0, z), fore ? 0.19 : 0.24),
            (V(x, -0.38, z + (fore ? -0.2 : 0.21)), 0.15), (V(x, -0.66, z - 0.25), 0.085),
            (foot, 0.088),
          ])
        for toe in -1...1 {
          let p = foot + V(Double(toe) * 0.088, -0.04, 0.12)
          Self.sweep(plate, [(foot, 0.054), (p, 0.044), (p + V(0, -0.09, 0.07), 0.023)], 1, 7)
          horn.rod(p + V(0, -0.09, 0.07), p + V(0, -0.18, 0.03), 0.026, 0.001)
        }
      }
    }
    for m in [hide, plate, horn, scales] { m.attach(to: spine) }
    tail.position = SCNVector3(0, 0, -0.87)
    let whip = Surface("Tail", 0x39294d, 0.38, 0.31, glow: 0.18)
    let barbs = Surface("Barbs", 0x308ca0, 0.5, 0.31, glow: 0.28)
    let path: [Knot] = [
      (V.zero, 0.235), (V(0.08, -0.1, -0.47), 0.15), (V(0.45, -0.48, -0.92), 0.11),
      (V(1.15, -0.67, -1.19), 0.074), (V(1.7, -0.44, -1.35), 0.046), (V(1.97, 0.08, -1.39), 0.003),
    ]
    Self.sweep(whip, path)
    for i in 0..<path.count - 1 {
      let (a, r) = path[i]
      let b = path[i + 1].0
      for j in 0...3 {
        let p = a + (b - a) * (Double(j) / 4)
        barbs.rod(p, p + (b - a) * 0.37 + V(0, r * 1.87, 0), r * 0.43, 0.001)
      }
    }
    whip.attach(to: tail)
    barbs.attach(to: tail)
    buildHead()
    for (i, wing) in wings.enumerated() {
      spine.addChildNode(wing)
      buildWing(wing, i == 0 ? -1 : 1)
    }
    animate(0)
  }
  required init?(coder: NSCoder) { return nil }
  private func buildHead() {
    head.position = SCNVector3(0, 0.39, 1.36)
    let face = Surface("Snout", 0x48304d, 0.44, 0.38, glow: 0.36)
    let crest = Surface("Crown", 0x468891, 0.65, 0.24, glow: 0.18)
    let ivory = Surface("Fangs", 0xe4ac76, 0.45, 0.32, glow: 0.25)
    let iris = Surface("Ember", 0xff8b29, 0, 0.25, glow: 4)
    let pupil = Surface("Slit", 0x0c0410, 0, 0.42)
    Self.sweep(
      face,
      [
        (V(0, 0, -0.1), 0.21), (V(0, 0, 0.16), 0.32), (V(0, -0.01, 0.42), 0.25),
        (V(0, -0.06, 0.68), 0.17), (V(0, -0.07, 0.81), 0.18), (V(0, -0.1, 0.86), 0.012),
      ], 0.74, 20)
    Self.sweep(
      face,
      [
        (V(0, -0.13, 0.14), 0.22), (V(0, -0.22, 0.46), 0.19), (V(0, -0.28, 0.74), 0.14),
        (V(0, -0.25, 0.81), 0.001),
      ], 0.4)
    for s in [-1.0, 1.0] {
      let eye = V(s * 0.202, 0.047, 0.439)
      iris.oval(eye, V(0.066, 0.036, 0.059))
      pupil.oval(eye + V(0.022 * s, 0, 0.049), V(0.008, 0.031, 0.009))
      pupil.oval(V(0.09 * s, 0.006, 0.791), V(0.038, 0.025, 0.045))
      Self.sweep(
        crest,
        [
          (V(0.078 * s, 0.053, 0.56), 0.019), (V(0.207 * s, 0.108, 0.41), 0.064),
          (V(0.32 * s, 0.17, 0.19), 0.074), (V(0.49 * s, 0.32, -0.15), 0.002),
        ])
      for i in 0...2 {
        let d = Double(i) * 0.14
        Self.sweep(
          crest,
          [
            (V(s * 0.18, 0.12 - d, 0.32), 0.107), (V(s * 0.315, 0.23 - d * 1.4, 0.02), 0.069),
            (V(s * (0.4 + d), 0.53 - d * 2, -0.39), 0.002),
          ])
      }
      Self.sweep(
        ivory,
        [
          (V(s * 0.14, 0.14, 0.19), 0.1), (V(s * 0.24, 0.43, -0.11), 0.056),
          (V(s * 0.21, 0.67, -0.28), 0.002),
        ])
      for i in 0...5 {
        let z = 0.42 + Double(i) * 0.066
        ivory.rod(
          V(s * (0.226 - z * 0.12), -0.107, z),
          V(s * (0.201 - z * 0.12), i == 4 ? -0.273 : -0.205, z - 0.018), 0.024, 0.001)
      }
    }
    for m in [face, crest, ivory, iris, pupil] { m.attach(to: head) }
  }
  private func buildWing(_ wing: SCNNode, _ s: Double) {
    wing.position = SCNVector3(s * 0.24, 0.17, 0.28)
    let bone = Surface("Spars", 0x47344c, 0.54, 0.29, glow: 0.19)
    let edge = Surface("Filigree", 0xe88969, 0.5, 0.26, glow: 0.47)
    let skin = Surface("Opal", 0x533868, 0.44, 0.34, glow: 0.21)
    skin.material.shaderModifiers = [
      .fragment: """
      #pragma body
      float3 p = float3(_surface.position);
      float f = abs(dot(normalize(p),float3(_surface.normal)));
      float t = f*10. + p.y*2. + p.x*.52;
      float3 spectrum = .5+.5*cos(float3(t,t+2.1,t+4.2));
      _output.color.rgb += (0.035 + 0.36 * pow(1.-min(1.,f),2.)) * spectrum;
      """
    ]
    var glints = PointField.Batch()
    let wrist = V(1.87 * s, 1.07, 0.48)
    Self.sweep(bone, [(V.zero, 0.176), (V(s * 0.82, 0.48, -0.21), 0.108), (wrist, 0.092)])
    Self.sweep(
      edge,
      [
        (wrist, 0.072), (wrist + V(s * 0.03, 0.155, 0.12), 0.037),
        (wrist + V(-s * 0.14, 0.24, 0.2), 0.001),
      ])
    let tips = [
      V(s * 3.8, -0.07, 0.03), V(s * 3.39, -0.48, -0.72), V(s * 2.65, -0.63, -1.28),
      V(s * 1.8, -0.61, -1.58), V(s * 0.92, -0.48, -1.52), V(0, -0.22, -1.09), V.zero,
    ]
    func rib(_ i: Int, _ t: Double) -> V {
      let bend = i == 6 ? V(-s * 0.12, -0.055, -0.7) : V(s * 0.115, 0.32, 0)
      return wrist + (tips[i] - wrist) * t + bend * (4 * t * (1 - t))
    }
    for i in 0..<tips.count - 1 {
      Self.sweep(
        bone, [(wrist, i == 0 ? 0.087 : 0.045), (rib(i, 0.5), 0.029), (tips[i], 0.002)], 1, 9)
      func web(_ u: Double, _ v: Double) -> V {
        let t = v * (1 - 0.17 * sin(.pi * u))
        let a = rib(i, t)
        let b = rib(i + 1, t)
        let fold = 0.094 * sin(.pi * u) + 0.008 * sin(9 * .pi * u)
        return a + (b - a) * u + V(0, fold * sin(2.6 * t), 0)
      }
      skin.patch(24, 18) { u, v in web(u, 0.008 + 0.992 * v) }
      // Sample the deforming wing itself, preserving the silhouette at every pose.
      for k in 0..<640 {
        let u = Double(k) / 640
        let scatter = sin(173.2 * Double(k) + Double(i))
        let v = 1 - 0.095 * pow(scatter, 6)
        let pt = web(u, v)
        let phase = Float((Double(i) + u) * 2.7 + scatter * 0.4)
        let color =
          SIMD3<Float>(cos(phase), cos(phase + 2.1), cos(phase + 4.2)) * 0.48
          + SIMD3<Float>(repeating: 0.54)
        glints.dot(
          pt.x, pt.y, pt.z + 0.018, color * Float(0.45 + 0.44 * scatter), 0.019 + 0.008 * scatter)
      }
      for k in 0..<16 {
        edge.rod(web(Double(k) / 16, 1), web(Double(k + 1) / 16, 1), 0.009, steps: 5)
      }
    }
    if let program = Prism.program() {
      program.vertexFunctionName = "attachedVertex"
      wing.addChildNode(glints.node(program))
    }
    for m in [skin, bone, edge] { m.attach(to: wing) }
  }
  func animate(_ time: Double) {
    let phase = time * 3.8
    spine.position.y = 2.56 - 0.13 * sin(phase - 0.65)
    spine.eulerAngles.x = 0.03 * sin(phase)
    head.eulerAngles = SCNVector3(
      0.21 + 0.043 * cos(phase), 0.18 * sin(time * 1.23), 0.034 * cos(time * 2))
    tail.eulerAngles.y = 0.36 * sin(time * 1.71)
    tail.eulerAngles.x = 0.135 * cos(phase - 1)
    for (i, wing) in wings.enumerated() {
      wing.eulerAngles.z = (i == 0 ? -1.0 : 1.0) * (0.063 + 0.27 * sin(phase))
      wing.eulerAngles.x = 0.12 * cos(phase)
    }
  }
}
