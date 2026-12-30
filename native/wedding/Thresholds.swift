import SceneKit

extension Hall {
  /// The ballroom has four public portals. The outer two service corridors
  /// link the wings to the garage and the garden without crossing the party.
  func thresholds() {
    let gilt = 0xc89053
    let wood = 0x382137
    let plum = 0x48233c
    let green = 0x14403e
    let blue = 0x202f4e

    // Panelled walls. Geometry and route exclusions use the same span.
    func panel(
      _ x: Double, _ z: Double, _ width: Double, _ height: Double,
      _ color: Int, acrossX: Bool = true
    ) {
      solid(x, z, acrossX ? width : 0.32, acrossX ? 0.32 : width)
      let wall = Joinery.panel(width, height, color)
      wall.position = SCNVector3(x, 0, z)
      if !acrossX { wall.eulerAngles.y = -.pi / 2 }
      scene.rootNode.addChildNode(wall)
      let count = max(1, Int((width / 1.55).rounded()))
      let step = width / Double(count)
      // Staggered wall lights on both faces.
      for i in stride(from: 0, to: count, by: 2) {
        let u = (Double(i) + 0.5) * step - width / 2
        for side in [-1.0, 1.0] {
          let lx = acrossX ? x + u : x + side * 0.21
          let lz = acrossX ? z + side * 0.21 : z + u
          box(lx, 2.12, lz, 0.12, 0.49, 0.12, 0xffc576, electric, true)
          for y in [1.86, 2.38] { box(lx, y, lz, 0.18, 0.07, 0.18, gilt) }
        }
      }
    }

    // Raised brass ribs frame the openings. The span faces either axis.
    func arch(
      _ x: Double, _ z: Double, _ radius: Double, _ spring: Double, _ rise: Double,
      acrossX: Bool = true
    ) {
      for side in [-1.0, 1.0] {
        let px = acrossX ? x + side * radius : x
        let pz = acrossX ? z : z + side * radius
        solid(px, pz, 0.36, 0.36)
        box(px, spring / 2, pz, 0.28, spring, 0.28, wood)
        solid(px, pz, 0.34, 0.34)
        for y in [0.17, spring - 0.12] { box(px, y, pz, 0.36, 0.22, 0.36, gilt) }
      }
      for i in 0..<24 {
        let a = Double(i) * Double.pi / 24
        let b = Double(i + 1) * Double.pi / 24
        let dx = radius * (cos(b) - cos(a))
        let dy = rise * (sin(b) - sin(a))
        let u = radius * (cos(a) + cos(b)) * 0.5
        let y = spring + rise * (sin(a) + sin(b)) * 0.5
        let length = hypot(dx, dy) + 0.015
        if acrossX {
          box(x + u, y, z, length, 0.11, 0.28, gilt).eulerAngles.z = atan2(dy, dx)
        } else {
          box(x, y, z + u, 0.28, 0.11, length, gilt).eulerAngles.x = -atan2(dy, dx)
        }
      }
    }

    for side in [-1.0, 1.0] {
      let wing = side < 0 ? green : plum
      let label = side < 0 ? "KITCHEN" : "SUITES"
      panel(10 * side, -5.1, 5.8, 5.3, wing, acrossX: false)
      panel(10 * side, 5.6, 6.8, 5.3, wing, acrossX: false)
      arch(10 * side, 0, 2.2, 2.70, 0.79, acrossX: false)
      box(10 * side, 4.82, 0, 0.26, 0.96, 4.4, wood)
      sign("BALLROOM", 10.31 * side, 3.85, 0, side * Double.pi / 2)

      // Large center opening at the garden retains the floral arch silhouette.
      panel(6.93 * side, -8, 6.14, 4.5, green)
      panel(6.53 * side, 9, 6.94, 5.3, blue)
      for z in [-8.0, 9.0] {
        let north = z < 0
        panel(14.6 * side, z, 9.2, 3.32, wing)
        panel(23.4 * side, z, 1.2, 3.32, wing)
        arch(21 * side, z, 1.8, 2.4, 0.79)
        sign(
          north ? "GARDEN" : "GARAGE", 21 * side, 3.72, z + (north ? 0.3 : -0.3), north ? 0 : .pi,
          2.75)
        sign(label, 21 * side, 3.72, z + (north ? -0.3 : 0.3), north ? .pi : 0, 2.75)
      }
      // A low runner joins the public doors to the outer halls.
      for offset in [-1.45, 1.45] {
        box(side * 15.5, 0.018, offset, 11, 0.012, 0.065, gilt)
      }
    }
    // The editable wall meets a fixed lintel. Only a traversable cut gets signs.
    let header = Joinery.panel(6.12, 2.30, blue, lights: false)
    header.position = SCNVector3(0, 3, 9)
    scene.rootNode.addChildNode(header)
    for x in [-3.05, 3.05] {
      solid(x, 9, 0.2, 0.44)
      box(x, 1.5, 9, 0.2, 3, 0.44, wood)
      box(x, 1.5, 9, 0.035, 3, 0.452, gilt)
    }
    sign("G A R A G E", 0, 3.48, -0.17, .pi, 2.65, parent: partition.signs)
    sign("BALLROOM", 0, 3.48, 0.17, 0, 2.65, parent: partition.signs)
    sign("BALLROOM", 0, 4.64, -8.28, .pi)
    box(0, 5.32, 13, 48, 0.23, 8.05, blue)
    for x in [-21.0, -12.0, -3.0, 3.0, 12.0, 21.0] {
      box(x, 5.13, 13, 0.15, 0.12, 6.7, 0xffdb9c, nil, true)
    }
  }
}
