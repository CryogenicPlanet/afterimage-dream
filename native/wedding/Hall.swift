import AppKit
import SceneKit

final class Hall {
  let ignition = Ignition()
  let scene = SCNScene()
  lazy var footlights = Footlights(scene.rootNode)
  let partition = VoxelPartition()
  var rectangles = [(Double, Double, Double, Double)]()
  var obstacles = [(Double, Double, Double)]()
  let built = SCNNode(), electric = SCNNode(), terrace = SCNNode(), blaze = SCNNode()
  private let ambient = SCNLight(), sun = SCNLight(), flame = SCNLight()
  private var materialCache = [Int: SCNMaterial]()
  lazy var air = Air(scene.rootNode)
  let decor = SCNNode()
  var generatedCount = 0
  var solids = [(Double, Double, Double, Double)]()
  private let timber = 0x522f32, brass = 0xc69153, rug = 0x8d2d43, linen = 0xffecd4,
    jade = 0x164249, ink = 0x142434
  private func paint(_ c: Int) -> NSColor {
    NSColor(
      srgbRed: CGFloat((c >> 16) & 255) / 255, green: CGFloat((c >> 8) & 255) / 255,
      blue: CGFloat(c & 255) / 255, alpha: 1)
  }
  private func mat(_ c: Int, _ glow: Bool = false) -> SCNMaterial {
    let key = c + (glow ? 0x1000000 : 0)
    if let m = materialCache[key] { return m }
    if c == brass && !glow { return Ornament.gold }
    let stone =
      !glow
      && [
        0x382137, 0x48233c, 0x14403e, 0x202f4e, 0x356257, 0x495064, 0x65787a, 0x75333e, timber, ink,
        jade,
      ].contains(c)
    let m = stone ? Finish.stoneMaterial(c) : SCNMaterial()
    if !stone {
      m.diffuse.contents = paint(c)
      m.lightingModel = glow ? .constant : .lambert
    }
    if !glow { m.shaderModifiers = [.fragment: Prism.structure] }
    m.isDoubleSided = true
    materialCache[key] = m
    return m
  }
  @discardableResult private func node(
    _ g: SCNGeometry, _ x: Double, _ y: Double, _ z: Double, _ c: Int, _ parent: SCNNode? = nil,
    _ lit: Bool = false
  ) -> SCNNode {
    g.materials = [mat(c, lit)]
    let n = SCNNode(geometry: g)
    n.position = SCNVector3(x, y, z)
    (parent ?? built).addChildNode(n)
    return n
  }
  @discardableResult func box(
    _ x: Double, _ y: Double, _ z: Double, _ w: Double, _ h: Double, _ d: Double, _ c: Int,
    _ parent: SCNNode? = nil, _ lit: Bool = false
  ) -> SCNNode {
    let structural = max(w, h, d) >= 3 && parent == nil && !lit
    let n = node(
      SCNBox(width: w, height: h, length: d, chamferRadius: 0), x, y, z, c,
      structural ? scene.rootNode : parent, lit)
    return n
  }
  private func disc(_ x: Double, _ y: Double, _ z: Double, _ r: Double, _ h: Double, _ c: Int) {
    let g = SCNCylinder(radius: r, height: h)
    g.radialSegmentCount = 24
    node(g, x, y, z, c)
  }
  @discardableResult private func gem(
    _ x: Double, _ y: Double, _ z: Double, _ r: Double, _ c: Int, _ parent: SCNNode? = nil,
    _ lit: Bool = false
  ) -> SCNNode {
    let g = SCNSphere(radius: r)
    g.segmentCount = 7
    return node(g, x, y, z, c, parent, lit)
  }
  func solid(_ x: Double, _ z: Double, _ w: Double, _ d: Double) {
    solids.append((x, z, w / 2 + 0.22, d / 2 + 0.22))
  }
  func clear(_ x: Double, _ z: Double) -> Bool {
    !ignition.stands.contains {
      $0.upright && abs(x - $0.origin.x) < 0.48 && abs(z - $0.origin.y) < 0.48
    } && !partition.blocks(x, z - 9)
      && !obstacles.contains { hypot($0.0 - x, $0.1 - z) < $0.2 + 0.22 }
      && abs(x) < 23.75 && abs(z) < 16.7
      && !rectangles.contains { abs(x - $0.0) < $0.2 && abs(z - $0.1) < $0.3 }
      && !solids.contains { abs(x - $0.0) < $0.2 && abs(z - $0.1) < $0.3 }
  }
  func sign(
    _ text: String, _ x: Double, _ y: Double, _ z: Double, _ angle: Double = 0,
    _ width: Double = 3.5, parent: SCNNode? = nil
  ) {
    let img = NSImage(size: NSSize(width: 840, height: 122))
    img.lockFocus()
    paint(ink).setFill()
    NSRect(x: 0, y: 0, width: 840, height: 122).fill()
    paint(brass).setStroke()
    NSBezierPath(rect: NSRect(x: 6, y: 6, width: 828, height: 110)).stroke()
    let attr: [NSAttributedString.Key: Any] = [
      .font: NSFont(name: "Baskerville-SemiBold", size: 51) ?? NSFont.systemFont(ofSize: 48),
      .foregroundColor: paint(linen), .kern: 5,
    ]
    let size = text.size(withAttributes: attr)
    text.draw(
      at: NSPoint(x: (840 - size.width) / 2, y: (122 - size.height) / 2), withAttributes: attr)
    img.unlockFocus()
    let g = SCNPlane(width: width, height: width * 122 / 840)
    let m = SCNMaterial()
    m.lightingModel = .constant
    m.diffuse.contents = img
    g.materials = [m]
    let n = SCNNode(geometry: g)
    n.position = SCNVector3(x, y, z)
    n.eulerAngles.y = angle
    (parent ?? built).addChildNode(n)
  }
  private func flowers(_ x: Double, _ y: Double, _ z: Double, _ r: Double) {
    let spray = Floristry.spray(Int(x*317+y*41+z*11),radius:r)
    spray.position = SCNVector3(x,y,z)
    if y > 2 { spray.eulerAngles.x = 1.12 }
    scene.rootNode.addChildNode(spray)
  }
  private func banquet(_ x: Double, _ z: Double) {
    solid(x, z, 3.45, 3.45)
    ignition.surfaces.append(
      FuelSurface(
        "tablecloth", FireSite(x: x, z: z, y: 0.94), width: 2.375, depth: 2.375, round: true))
    disc(x, 0.48, z, 1.19, 0.91, linen)
    disc(x, 0.88, z, 1.205, 0.08, brass)
    disc(x, 1.09, z, 0.17, 0.32, brass)
    flowers(x, 1.35, z, 0.24)
    for i in 0..<8 {
      let a = Double(i) * Double.pi / 4
      let u = sin(a)
      let v = cos(a)
      disc(x + 0.89 * u, 0.95, z + 0.89 * v, 0.20, 0.03, brass)
      disc(x + 0.89 * u, 0.97, z + 0.89 * v, 0.17, 0.025, linen)
      box(x + 1.51 * u, 0.32, z + 1.51 * v, 0.48, 0.62, 0.51, timber).eulerAngles.y = a
      box(x + 1.7 * u, 0.85, z + 1.7 * v, 0.47, 0.62, 0.08, rug).eulerAngles.y = a
      disc(x + 0.48 * u, 1.07, z + 0.48 * v, 0.043, 0.26, linen)
      let wick = Wick.make()
      wick.position = SCNVector3(x + 0.48 * u, 1.2, z + 0.48 * v)
      scene.rootNode.addChildNode(wick)
    }
  }
  let mirror = SCNFloor()
  private func ballroom() {
    mirror.width = 20
    mirror.length = 17
    mirror.reflectionResolutionScaleFactor = 0.25
    mirror.reflectivity = 0.44
    mirror.reflectionFalloffStart = 1.4
    mirror.reflectionFalloffEnd = 8.5
    mirror.reflectionCategoryBitMask = 2
    mirror.firstMaterial!.diffuse.contents = paint(0x554462)
    let floor = SCNNode(geometry: mirror)
    floor.position = SCNVector3(0, 0.004, 0.5)
    scene.rootNode.addChildNode(floor)

    let runner = FuelSurface(
      "aisle carpet", FireSite(x: 0, z: 0.5, y: 0.025), width: 4.75, depth: 17)
    ignition.surfaces.append(runner)
    box(
      0, 0.007, runner.center.z, Double(runner.cols) * FuelSurface.pitch, 0.012,
      Double(runner.rows) * FuelSurface.pitch, rug).geometry?.materials = [Finish.velvet]
    for s in [-1.0, 1.0] {
      for z in [-4.85, 5.6] { banquet(s * 6.55, z) }
      for z in [-8.0, -4.1, 4.1, 9.0] {
        solid(s * 10, z, 0.52, 0.52)
        box(s * 10, 3.85, z, 0.52, 7.7, 0.52, timber)
        for y in [0.2, 0.85, 3.4, 5.9, 7.15] { box(s * 10, y, z, 0.64, 0.15, 0.64, brass) }
      }
      for z in [-7.5, 8.5] {
        box(s * 3.65, 2.5, z, 0.28, 5, 0.28, brass)
        solid(s * 3.65, z, 0.28, 0.28)
        for j in 0..<6 { flowers(s * 3.65, 0.19 + Double(j) * 0.73, z, 0.32) }
      }
    }
    box(0, 7.8, 0.5, 20.7, 0.3, 17.5, 0x342433)
    for z in [-7.6, -3.7, 0.2, 4.1, 8.0] {
      box(0, 7.3, z, 20.6, 0.66, 0.35, timber)
      box(0, 6.99, z, 20.6, 0.045, 0.38, brass)
      for i in -25...25 where abs(i) > 12 {
        let x = Double(i) * 0.39
        let y = 5.05 + 0.018 * x * x
        box(x, y, z, 0.404, 0.025, 0.024, timber).eulerAngles.z = 0.036 * x
        gem(x, y - 0.068, z, 0.032, 0xffdaae, electric, true)
      }
    }
    for z in [-4.0, 2.1] {
      disc(0, 6, z, 0.05, 3.5, brass)
      for j in 0..<3 {
        let y = 4.01 + Double(j) * 0.38
        let r = 0.53 + Double(j) * 0.36
        let g = SCNTorus(ringRadius: r, pipeRadius: 0.019)
        g.ringSegmentCount = 32
        g.pipeSegmentCount = 6
        node(g, 0, y, z, brass)
        for i in 0..<22 {
          let a = Double(i) * Double.pi / 11
          gem(sin(a) * r, y - 0.15, z + cos(a) * r, 0.022, 0xffdbaf, electric, true).scale.y = 2.9
        }
      }
    }
    let entry = Salon.frenchDoors()
    entry.position = SCNVector3(0,0,-7.93)
    scene.rootNode.addChildNode(entry)
    for side in [-1.0, 1] { solid(side*3.18,-7.93,1.22,0.19) }
    let drape = Salon.drapery(width: 7.48, height: 6.62)
    drape.position = SCNVector3(0,0,-7.79)
    scene.rootNode.addChildNode(drape)
    let wing = Salon.drapery(width: 4.55, height: 5.65)
    for s in [-1.0,1] {
      Ornament.place(scene.rootNode,wing,s*9.83,0,0,-s*Double.pi/2)
      for j in 0..<18 {
        let a = Double(j) * 0.067
        flowers(s*(3.62*cos(a)),4.41+1.54*sin(a),-7.42,0.247+0.058*cos(12*a))
      }
    }
    sign("G A R D E N", 0, 4.39, -7.37, 0,2.18)
    sign("K I T C H E N", -9.9, 3.85, 0, .pi / 2)
    sign("S U I T E S", 9.9, 3.85, 0, -.pi / 2)
  }
  private func wings() {
    box(0, 0.001, -12.5, 48, 0.015, 9, 0x356257).geometry?.materials = [
      Finish.paving(garden: true)
    ]
    box(0, 0.001, 13, 48, 0.015, 8, 0x495064).geometry?.materials = [Finish.paving(garden: true)]
    for s in [-1.0, 1.0] {
      box(17 * s, 0.001, 0.5, 14, 0.015, 17, s < 0 ? 0x65787a : 0x75333e).geometry?.materials = [
        Finish.paving(garden: false)
      ]
      let end = Joinery.panel(8, 5.3, ink, lights: false)
      end.position = SCNVector3(24 * s, 0, 13)
      end.eulerAngles.y = .pi / 2
      scene.rootNode.addChildNode(end)
      box(17 * s, 5.3, 0.5, 14, 0.26, 17, timber)
      solid(24 * s, 0.5, 0.36, 17)
      let outer = Joinery.panel(17, 5.3, s < 0 ? jade : 0x40515f, lights: false)
      outer.eulerAngles.y = -.pi / 2
      outer.position = SCNVector3(23.965 * s, 0, 0.5)
      scene.rootNode.addChildNode(outer)
      for z in [-8.0, 8.98] {
        let lintel = Joinery.panel(14, 2, timber, lights: false)
        lintel.position = SCNVector3(17 * s, 3.32, z)
        scene.rootNode.addChildNode(lintel)
        for dx in [11.0, 15.0, 19.0, 23.0] {
          box(dx * s, 1.65, z, 0.32, 3.3, 0.36, brass)
          solid(dx * s, z, 0.32, 0.36)
        }
      }
      if s < 0 {
        for z in [-5.4, 5.4] {
          solid(-16, z, 6, 1.6)
          let station = Buffet.make()
          station.position = SCNVector3(-16, 0, z)
          scene.rootNode.addChildNode(station)
          for x in [-18.0, -16, -14] {
            disc(x, 4.1, z, 0.014, 2.2, timber)
            disc(x, 3.02, z, 0.08, 0.11, brass)
            let shade = SCNCone(topRadius: 0.09, bottomRadius: 0.32, height: 0.23)
            shade.radialSegmentCount = 40
            node(shade, x, 2.86, z, brass)
            disc(x, 2.74, z, 0.33, 0.035, brass)
            node(SCNCylinder(radius: 0.296, height: 0.018), x, 2.72, z, 0xffdfac, electric, true)
            gem(x, 2.71, z, 0.076, 0xffdfac, electric, true)
          }
        }
      }
      let back = Joinery.panel(24, 5.6, ink, lights: false)
      back.position = SCNVector3(12 * s, 0, 17)
      scene.rootNode.addChildNode(back)
      let pool = SCNNode()
      let light = SCNLight()
      light.type = .omni
      light.intensity = 210
      light.color = paint(0xffe2bf)
      light.attenuationStartDistance = 2
      light.attenuationEndDistance = 10
      pool.light = light
      pool.position = SCNVector3(6 * s, 4.4, 11)
      scene.rootNode.addChildNode(pool)
      garageLights.append(light)
      for i in 0..<3 {
        let x = s * (6.0 + Double(i) * 6)
        solid(x, 13.5, 2.15, 4.5)
        let car = Assets.spawn("car", seed: i + (s > 0 ? 3 : 0))!
        car.position = SCNVector3(x, 0, 13.5)
        scene.rootNode.addChildNode(car)
        contact(x, 13.5, 2.75, 5.32)
        box(x + 2.3, 0.01, 13, 0.08, 0.01, 7, linen)
      }
    }
    for j in 0..<4 { suite(301 + j, at: -5.75 + Double(j) * 4) }
    for x in [-21.0, -15, -9, -4, 4, 9, 15, 21] {
      disc(x, 0.36, -15.9, 0.45, 0.76, brass)
      flowers(x, 0.98, -15.9, 0.44)
      solid(x, -15.9, 0.92, 0.92)
    }
    // Generate a continuous open chain. The endpoints meet the hotel walls.
    let edge = [Point(-23.94, -8), Point(-23.94, -16.94), Point(23.94, -16.94), Point(23.94, -8)]
    for (a, b) in zip(edge, edge.dropFirst()) {
      let mid = (a + b) / 2
      let dx = abs(a.x - b.x)
      let dz = abs(a.y - b.y)
      let count = Int(ceil(distance(a, b) / 0.81))
      solid(mid.x, mid.y, dx + 0.14, dz + 0.14)
      for y in [0.14, 0.86, 1.08] {
        let w = y == 1.08 ? 0.13 : 0.046
        box(mid.x, y, mid.y, dx + w, w * 0.72, dz + w, y == 1.08 ? timber : brass)
      }
      for i in 0..<count {
        let t = Double(i) / Double(count)
        let v = a + (b - a) * t
        box(v.x, 0.57, v.y, 0.085, 1.14, 0.085, brass)
        gem(v.x, 1.2, v.y, 0.085, 0xffcd81, electric, true)
        for j in 1...3 {
          let q = v + (b - a) * (Double(j) / (4 * Double(count)))
          box(q.x, 0.5, q.y, 0.026, 0.72, 0.026, brass)
        }
      }
    }
    box(8, 0.013, -12, 6, 0.024, 6, 0xa06745, terrace).geometry?.materials = [Finish.deck()]
    for x in [5.0, 11.0] {
      box(x, 2, -14.6, 0.12, 4, 0.12, brass, terrace)
      box(x, 2, -9.4, 0.12, 4, 0.12, brass, terrace)
    }
    box(8, 4, -12, 6.4, 0.18, 6.4, rug, terrace)
  }
  func contact(_ x: Double, _ z: Double, _ w: Double, _ d: Double) {
    let g = SCNPlane(width: w, height: d)
    let m = SCNMaterial()
    m.lightingModel = .constant
    m.diffuse.contents = NSColor.black
    m.writesToDepthBuffer = false
    m.shaderModifiers = [
      .fragment: """
      #pragma transparent
      #pragma body
      float2 q = abs(float2(_surface.diffuseTexcoord)-.5)*2.;
      _output.color.a = .86*(1.-smoothstep(.49,1.,max(q.x,q.y)));
      """
    ]
    g.materials = [m]
    let shadow = SCNNode(geometry: g)
    shadow.eulerAngles.x = -.pi / 2
    shadow.position = SCNVector3(x, 0.014, z)
    scene.rootNode.addChildNode(shadow)
  }
  private var garageLights = [SCNLight]()
  init() {
    partition.node.position = SCNVector3(0, 0, 9)
    scene.rootNode.addChildNode(partition.node)
    scene.rootNode.addChildNode(decor)
    Evening.install(scene)
    scene.rootNode.addChildNode(Ornament.gallery())
    ballroom()
    wings()
    thresholds()
    scene.rootNode.addChildNode(built.flattenedClone())
    for n in built.childNodes { n.removeFromParentNode() }
    let bulbs = electric.flattenedClone()
    for n in electric.childNodes { n.removeFromParentNode() }
    electric.addChildNode(bulbs)
    electric.addChildNode(Prism.vault())
    electric.addChildNode(Ornament.crystals())
    electric.enumerateChildNodes { n, _ in n.categoryBitMask = 2 }
    for n in [electric, terrace, blaze] { scene.rootNode.addChildNode(n) }
    ambient.type = .ambient
    ambient.color = paint(0x919de5)
    sun.type = .directional
    sun.color = paint(0xffac82)
    for light in [ambient, sun] {
      let n = SCNNode()
      n.light = light
      n.eulerAngles = SCNVector3(-0.97, -0.42, 0)
      scene.rootNode.addChildNode(n)
    }
    let torch = SCNNode()
    flame.type = .omni
    flame.color = paint(0xff6020)
    flame.attenuationEndDistance = 4.2
    torch.position = SCNVector3(0, 0.69, 0)
    torch.light = flame
    blaze.addChildNode(torch)
    scene.rootNode.addChildNode(ignition.flames.root)
    update(0, false, false)
  }
  func update(_ t: Double, _ dark: Bool, _ balcony: Bool) {
    ambient.intensity = dark ? 52 : 215
    sun.intensity = dark ? 64 : 448
    garageLights.forEach { $0.intensity = dark ? 0 : 210 }
    electric.isHidden = dark
    terrace.isHidden = !balcony
    blaze.isHidden = !ignition.burning
    if let site = ignition.site {
      blaze.position = SCNVector3(site.x, site.y, site.z)
      let size = min(1, 0.15 + ignition.age * 0.75)

      flame.intensity = size * (32 + 5 * sin(14 * t) + 4 * sin(24.3 * t))
    } else {
      flame.intensity = 0
    }
    air.update(t, ignition.site)
  }
}
