import SceneKit

enum Luggage {
  static func make(_ seed: Int) -> SCNNode {
    let root = SCNNode()
    func finish(_ c: Int, _ metal: Double, _ rough: Double) -> SCNMaterial {
      let m = SCNMaterial()
      m.lightingModel = .physicallyBased
      m.diffuse.contents = NSColor(
        srgbRed: CGFloat(c >> 16) / 255, green: CGFloat(c >> 8 & 255) / 255,
        blue: CGFloat(c & 255) / 255, alpha: 1)
      m.metalness.contents = metal
      m.roughness.contents = rough
      return m
    }
    let shell = finish([0x962943, 0xe3bc83, 0x45848e, 0x8d94ae][seed % 4], 0.38, 0.29)
    let dark = finish(0x211c29, 0.06, 0.7)
    let chrome = finish(0xc6bba7, 0.72, 0.22)
    let leather = finish(0xac5429, 0.05, 0.51)
    @discardableResult func box(
      _ x: Double, _ y: Double, _ z: Double, _ w: Double, _ h: Double, _ d: Double, _ r: Double,
      _ m: SCNMaterial
    ) -> SCNNode {
      let g = SCNBox(width: w, height: h, length: d, chamferRadius: r)
      g.chamferSegmentCount = r > 0.02 ? 7 : 3
      g.materials = [m]
      let n = SCNNode(geometry: g)
      n.position = SCNVector3(x, y, z)
      root.addChildNode(n)
      return n
    }
    let ribs = 3 + seed % 3
    for s in [-1.0, 1.0] {
      box(0, 0.428, s * 0.076, 0.5, 0.7, 0.145, 0.051, shell)
      for j in -ribs...ribs {
        let x = Double(j) * 0.193 / Double(ribs)
        box(x, 0.428, s * 0.146, 0.029, 0.608 - abs(x) * 0.13, 0.022, 0.011, shell)
      }
      box(s * 0.091, 0.836, 0.09, 0.018, 0.41, 0.023, 0.006, chrome)
      box(s * 0.091, 0.777, 0.09, 0.032, 0.035, 0.037, 0.009, dark)
      for k in [-1.0, 1.0] {
        box(s * 0.185, 0.079, k * 0.095, 0.067, 0.056, 0.054, 0.014, dark)
        for t in [-1.0, 1.0] {
          for (r, m) in [(0.034, dark), (0.017, chrome)] {
            let g = SCNCylinder(radius: r, height: r > 0.02 ? 0.018 : 0.021)
            g.radialSegmentCount = 18
            g.materials = [m]
            let n = SCNNode(geometry: g)
            n.position = SCNVector3(s * 0.185 + t * 0.016, 0.034, k * 0.095)
            n.eulerAngles.z = .pi / 2
            root.addChildNode(n)
          }
        }
      }
    }
    box(0, 0.428, 0, 0.497, 0.696, 0.075, 0.036, dark)
    box(0, 0.428, 0, 0.499, 0.697, 0.008, 0.004, chrome)
    box(0, 1.034, 0.09, 0.213, 0.036, 0.04, 0.015, dark)
    box(0, 0.794, 0, 0.168, 0.03, 0.032, 0.01, leather)
    box(0, 0.625, -0.16, 0.084, 0.03, 0.007, 0.003, chrome)
    box(0.128, 0.727, -0.164, 0.009, 0.17, 0.01, 0.003, leather).eulerAngles.z = 0.4
    box(0.144, 0.633, -0.17, 0.077, 0.132, 0.012, 0.006, leather).eulerAngles.z = 0.19
    box(0.144, 0.633, -0.178, 0.055, 0.093, 0.005, 0.002, chrome).eulerAngles.z = 0.19
    return root.flattenedClone()
  }
}
