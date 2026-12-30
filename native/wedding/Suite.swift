import SceneKit

extension Hall {
  // Local +Z points into the corridor. Keep all fittings inside the jamb footprint.
  private static let suiteFrame: SCNNode = {
    let root = SCNNode()
    func finish(_ hex: Int, _ metal: Double = 0) -> SCNMaterial {
      let color = NSColor(
        srgbRed: CGFloat(hex >> 16) / 255, green: CGFloat(hex >> 8 & 255) / 255,
        blue: CGFloat(hex & 255) / 255, alpha: 1)
      let m = SCNMaterial()
      m.lightingModel = .physicallyBased
      m.diffuse.contents = color
      m.emission.contents = color
      m.emission.intensity = metal > 0 ? 0.38 : 0.22
      m.metalness.contents = metal
      m.roughness.contents = metal > 0 ? 0.31 : 0.56
      return m
    }
    let oak = finish(0x8a503b)
    let trim = finish(0x532d2a)
    let recess = finish(0x25161e)
    let brass = finish(0xe1b374, 0.7)
    let panel = finish(0x70382a)
    func piece(
      _ x: Double, _ y: Double, _ z: Double, _ w: Double, _ h: Double, _ d: Double, _ m: SCNMaterial
    ) {
      let g = SCNBox(width: w, height: h, length: d, chamferRadius: min(0.009, min(w, h, d) * 0.3))
      g.materials = [m]
      let n = SCNNode(geometry: g)
      n.position = SCNVector3(x, y, z)
      root.addChildNode(n)
    }
    piece(0, 1.27, 0, 1.54, 2.54, 0.15, recess)
    piece(0, 1.24, 0.069, 1.19, 2.43, 0.05, oak)
    for side in [-1.0, 1.0] {
      piece(side * 0.692, 1.29, 0.09, 0.152, 2.58, 0.12, trim)
      piece(side * 0.688, 1.29, 0.14, 0.074, 2.58, 0.04, oak)
      piece(side * 0.639, 1.29, 0.153, 0.014, 2.58, 0.014, brass)
      piece(side * 0.69, 0.124, 0.117, 0.19, 0.248, 0.1, trim)
    }
    for (y, w, h, m) in [
      (2.55, 1.57, 0.15, oak), (2.64, 1.68, 0.07, trim), (2.59, 1.62, 0.017, brass),
      (0.11, 1.13, 0.116, brass),
    ] {
      piece(0, y, 0.116, w, h, 0.06, m)
    }
    for (y, h) in [(0.545, 0.647), (1.68, 1.35)] {
      piece(0, y, 0.098, 0.986, h, 0.014, recess)
      piece(0, y, 0.106, 0.95, h - 0.036, 0.02, brass)
      piece(0, y, 0.117, 0.93, h - 0.056, 0.016, trim)
      piece(0, y, 0.126, 0.856, h - 0.13, 0.033, panel)
    }
    piece(0.508, 1.035, 0.13, 0.083, 0.285, 0.064, brass)
    piece(0.508, 1.103, 0.165, 0.061, 0.091, 0.013, recess)
    piece(0.508, 1.013, 0.18, 0.042, 0.045, 0.065, brass)
    piece(0.432, 1.013, 0.208, 0.19, 0.032, 0.035, brass)
    piece(0, 1.823, 0.153, 0.65, 0.13, 0.027, brass)
    piece(0, 2.935, 0.1, 0.186, 0.43, 0.144, trim)
    for y in [2.772, 3.098] { piece(0, y, 0.16, 0.19, 0.039, 0.125, brass) }
    return root.flattenedClone()
  }()

  func suite(_ number: Int, at z: Double) {
    let door = Self.suiteFrame.clone()
    door.position = SCNVector3(23.81, 0, z)
    door.eulerAngles.y = -.pi / 2
    scene.rootNode.addChildNode(door)
    solid(23.71, z, 0.27, 1.58)
    sign("SUITE  \(number)", 23.641, 1.823, z, -.pi / 2, 0.61)
    box(23.623, 2.935, z, 0.079, 0.296, 0.145, 0xffd999, electric, true)
  }
}
