import SceneKit
import simd

/// One shared banquet station, facing either side of the aisle. All heights above the floor.
enum Buffet {
  static func make() -> SCNNode { master.clone() }

  private static let master: SCNNode = {
    let root = SCNNode()
    func finish(_ hex: Int, metal: Double = 0, rough: Double = 0.54, fill: Double = 0.18)
      -> SCNMaterial
    {
      let m = SCNMaterial()
      let color = NSColor(
        srgbRed: CGFloat(hex >> 16) / 255, green: CGFloat(hex >> 8 & 255) / 255,
        blue: CGFloat(hex & 255) / 255, alpha: 1)
      m.lightingModel = .physicallyBased
      m.diffuse.contents = color
      m.metalness.contents = metal
      m.roughness.contents = rough
      m.emission.contents = color
      m.emission.intensity = fill
      m.isDoubleSided = true
      return m
    }
    let ivory = finish(0xffedd6, rough: 0.8, fill: 0.11)
    let porcelain = finish(0xe4eaf1, rough: 0.2)
    let silver = finish(0xc6ced8, metal: 0.69, rough: 0.21, fill: 0.10)
    let brass = finish(0xe7af55, metal: 0.62, rough: 0.27, fill: 0.32)
    let dark = finish(0x352333)
    let berry = finish(0xc11730, rough: 0.24, fill: 0.42)
    let blush = finish(0xf18177)
    let leaf = finish(0x6a972f, fill: 0.32)
    let bread = finish(0xe88a35, fill: 0.31)
    let tau = Double.pi * 2
    @discardableResult func put(
      _ g: SCNGeometry, _ x: Double, _ y: Double, _ z: Double, _ m: SCNMaterial
    ) -> SCNNode {
      let n = SCNNode(geometry: g)
      g.materials = [m]
      n.position = SCNVector3(x, y, z)
      root.addChildNode(n)
      return n
    }
    func rod(_ a: SIMD3<Double>, _ b: SIMD3<Double>, _ radius: Double, _ m: SCNMaterial) {
      let p = (a + b) / 2
      let g = SCNCylinder(radius: radius, height: simd_length(b - a))
      g.radialSegmentCount = 8
      let n = put(g, p.x, p.y, p.z, m)
      n.simdOrientation = simd_quatf(
        from: SIMD3<Float>(0, 1, 0), to: SIMD3<Float>(simd_normalize(b - a)))
    }
    @discardableResult func oval(
      _ x: Double, _ y: Double, _ z: Double, _ a: Double, _ b: Double, _ c: Double, _ m: SCNMaterial
    ) -> SCNNode {
      let g = SCNSphere(radius: 1)
      g.segmentCount = 10
      let n = put(g, x, y, z, m)
      n.scale = SCNVector3(a, b, c)
      return n
    }
    // Lathe the actual profiles so rolled rims catch a narrow highlight at grazing angles.
    func turned(
      _ x: Double, _ y: Double, _ z: Double, _ section: [(Double, Double)], _ m: SCNMaterial,
      _ aspect: Double = 1
    ) {
      // Sweep the profile around the spindle.
      var vertices = [SCNVector3]()
      var normals = [SCNVector3]()
      var faces = [Int32]()
      let segments = 40
      for (j, p) in section.enumerated() {
        let a = section[max(0, j - 1)]
        let b = section[min(section.count - 1, j + 1)]
        for i in 0..<segments {
          let angle = Double(i) * tau / Double(segments)
          let u = cos(angle)
          let v = sin(angle)
          vertices.append(SCNVector3(p.0 * u, p.1, p.0 * v * aspect))
          let norm = simd_normalize(
            SIMD3<Double>((b.1 - a.1) * u, a.0 - b.0, (b.1 - a.1) * v / aspect))
          normals.append(SCNVector3(norm.x, norm.y, norm.z))
          if j > 0 {
            let k = Int32(j * segments + i)
            let l = Int32(j * segments + (i + 1) % segments)
            let s = Int32(segments)
            faces += [k - s, k, l, l, l - s, k - s]
          }
        }
      }
      let mesh = SCNGeometry(
        sources: [.init(vertices: vertices), .init(normals: normals)],
        elements: [.init(indices: faces, primitiveType: .triangles)])
      put(mesh, x, y, z, m)
    }
    let table = SCNBox(width: 5.94, height: 0.065, length: 1.54, chamferRadius: 0.023)
    put(table, 0, 0.9275, 0, ivory)
    // Pleats deepen toward the hem, with scalloped swags on the two long sides.
    for side in [-1.0, 1.0] {
      for long in [true, false] {
        let w = long ? 5.94 : 1.54
        let count = long ? 360 : 96
        var vertices = [SCNVector3]()
        var faces = [Int32]()
        for i in 0...count {
          let t = Double(i) / Double(count)
          let x = (t - 0.5) * w
          let fold = sin(t * tau * (long ? 48 : 13))
          let wave = pow(sin(t * Double.pi * (long ? 5 : 1)), 2)
          for row in 0...4 {
            let q = Double(row) / 4
            let y = 0.935 - q * 0.899 + 0.012 * fold * q
            let d = side * ((long ? 0.764 : 2.964) + q * (0.01 + 0.024 * fold))
            vertices.append(long ? SCNVector3(x, y, d) : SCNVector3(d, y, x))
            if i > 0 && row > 0 {
              let k = Int32(vertices.count - 1)
              if (long && side > 0) || (!long && side < 0) {
                faces += [k - 6, k - 5, k, k, k - 1, k - 6]
              } else {
                faces += [k - 6, k - 1, k, k, k - 5, k - 6]
              }
            }
          }
          if long && i % 3 == 0 && i > 0 {
            let q = (t - 3 / Double(count))
            let height = 0.875 - 0.202 * wave
            let prior = 0.875 - 0.202 * pow(sin(q * Double.pi * 5), 2)
            rod([(q - 0.5) * w, prior, side * 0.783], [x, height, side * 0.783], 0.009, brass)
          }
        }
        var sums = [SIMD3<Float>](repeating: .zero, count: vertices.count)
        for start in stride(from: 0, to: faces.count, by: 3) {
          let a = Int(faces[start])
          let b = Int(faces[start + 1])
          let c = Int(faces[start + 2])
          let p = SIMD3<Float>(vertices[a])
          let n = simd_cross(SIMD3<Float>(vertices[b]) - p, SIMD3<Float>(vertices[c]) - p)
          sums[a] += n
          sums[b] += n
          sums[c] += n
        }
        let normals = sums.map { SCNVector3(simd_normalize($0)) }
        let cloth = SCNGeometry(
          sources: [.init(vertices: vertices), .init(normals: normals)],
          elements: [.init(indices: faces, primitiveType: .triangles)])
        put(cloth, 0, 0, 0, ivory)
      }
    }
    func plate(_ x: Double, _ y: Double, _ z: Double, _ radius: Double, _ aspect: Double = 1) {
      turned(
        x, y, z,
        [
          (0, 0), (radius * 0.63, 0), (radius, 0.022), (radius, 0.028), (radius * 0.91, 0.029),
          (radius * 0.63, 0.01), (0, 0.01),
        ], porcelain, aspect)
    }
    for s in [-1.0, 1.0] {
      let x = s * 1.02
      // Twin silver chafers with a burner, brass handles and a rolled lip.
      for dx in [-0.26, 0.26] {
        for z in [-0.19, 0.19] {
          rod([x + dx, 0.96, z], [x + dx * 0.86, 1.16, z * 0.88], 0.018, brass)
        }
      }
      turned(x, 0.96, 0, [(0, 0), (0.12, 0), (0.12, 0.068), (0.092, 0.076), (0, 0.076)], dark)
      turned(
        x, 1.083, 0,
        [
          (0, 0), (0.235, 0), (0.3, 0.024), (0.37, 0.116), (0.375, 0.14), (0.368, 0.152),
          (0.345, 0.16), (0, 0.16),
        ], silver, 0.83)
      turned(x, 1.22, 0, [(0.366, 0), (0.392, 0.004), (0.392, 0.021), (0.36, 0.027)], brass, 0.83)
      turned(
        x, 1.246, 0,
        [
          (0.363, 0), (0.362, 0.03), (0.34, 0.10), (0.29, 0.166), (0.22, 0.211), (0.123, 0.24),
          (0, 0.251),
        ], silver, 0.83)
      for d in [-1.0, 1.0] {
        rod([x + 0.064 * d, 1.48, 0], [x + 0.064 * d, 1.551, 0], 0.014, brass)
        for dz in [-0.073, 0.073] {
          rod([x + d * 0.35, 1.205, dz], [x + d * 0.43, 1.205, dz], 0.011, brass)
        }
        rod([x + d * 0.43, 1.205, -0.073], [x + d * 0.43, 1.205, 0.073], 0.014, brass)
      }
      rod([x - 0.074, 1.551, 0], [x + 0.074, 1.551, 0], 0.018, brass)
      for z in [-0.43, 0.43] {
        for i in 0..<(z * s > 0 ? 10 : 6) { plate(2.69 * s, 0.961 + Double(i) * 0.016, z, 0.16) }
        plate(1.995 * s, 0.961, z, 0.414, 0.61)
        for i in 0..<9 {
          let a = Double(i) * 2.4
          let r = 0.098 * sqrt(Double(i))
          let u = 1.995 * s + cos(a) * r
          let v = z + sin(a) * r * 0.58
          let pastry = z * s > 0
          oval(u, 1.035, v, 0.091, 0.053, 0.065, pastry ? bread : leaf).eulerAngles.y = a
          if !pastry { oval(u, 1.086, v, 0.037, 0.036, 0.037, berry) }
        }
        for dx in [-0.1, 0.0, 0.1] {
          rod([x + dx, 0.984, z * 1.10], [x + dx, 0.984, z * 1.56], 0.008, silver)
          oval(x + dx, 0.984, z * 1.09, 0.029, 0.01, 0.049, silver)
        }
      }
    }
    turned(
      0, 0.96, 0,
      [
        (0, 0), (0.25, 0), (0.245, 0.03), (0.07, 0.074), (0.06, 0.14), (0.38, 0.17), (0.38, 0.19),
        (0, 0.19),
      ], brass)
    for i in 0...2 {
      let r = 0.318 - Double(i) * 0.076
      let y = 1.15 + 0.192 * Double(i)
      turned(
        0, y, 0, [(r, 0), (r, 0.174), (r - 0.007, 0.19), (r - 0.025, 0.192), (0, 0.192)], porcelain)
      turned(0, y, 0, [(r + 0.002, 0.012), (r + 0.002, 0.032)], brass)
      for j in 0..<12 {
        let a = Double(j) * tau / 12 + Double(i)
        let x = cos(a) * (r - 0.03)
        let z = sin(a) * (r - 0.03)
        oval(x, y + 0.206, z, 0.028, 0.024, 0.028, j % 3 == 0 ? blush : berry)
      }
    }
    for j in 0..<8 {
      let a = Double(j) * 2.4
      let r = 0.034 * sqrt(Double(j))
      oval(cos(a) * r, 1.814 - r, sin(a) * r, 0.054, 0.068, 0.053, j % 2 == 0 ? berry : blush)
    }
    return root.flattenedClone()
  }()
}
