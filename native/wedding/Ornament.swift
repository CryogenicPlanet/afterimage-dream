import SceneKit

enum Ornament {
  // Build one master per repeated object. Instances share its geometry and textures.
  static func place(
    _ parent: SCNNode, _ master: SCNNode, _ x: Double, _ y: Double, _ z: Double, _ angle: Double = 0
  ) {
    let n = master.clone()
    n.position = SCNVector3(x, y, z)
    n.eulerAngles.y = angle
    parent.addChildNode(n)
  }
  static let gold: SCNMaterial = {
    let m = SCNMaterial()
    m.lightingModel = .physicallyBased
    m.metalness.contents = 0.88
    m.roughness.contents = Finish.rough
    m.normal.contents = Finish.relief
    m.normal.intensity = 0.23
    m.diffuse.contents = Finish.image(256, 256) { x, y in
      let p = max(0, min(1, (Finish.height(x, y) - 0.55) * 5))
      return SIMD3(0.86, 0.59, 0.24) * (1 - p) + SIMD3(0.15, 0.36, 0.31) * p
    }
    m.shaderModifiers = [
      .fragment: """
      #pragma body
      float edge=1.-abs(dot(normalize(_surface.normal),normalize(_surface.position)));
      _output.color.rgb+=float3(.46,.24,.06)*pow(clamp(edge,0.,1.),3.);
      """
    ]
    return m
  }()
  static func gallery() -> SCNNode {
    let root = SCNNode()
    let column = SCNNode()
    let shaft = SCNCylinder(radius: 0.356, height: 5.25)
    shaft.radialSegmentCount = 96
    shaft.materials = [Finish.stoneMaterial(0x725462)]
    place(column, SCNNode(geometry: shaft), 0, 2.625, 0)
    let rib = SCNCylinder(radius: 0.021, height: 4.36)
    rib.radialSegmentCount = 12
    rib.materials = [gold]
    for j in 0..<28 {
      let a = Double(j) * Double.pi / 14
      place(column, SCNNode(geometry: rib), 0.353 * sin(a), 2.62, 0.353 * cos(a))
    }
    for (y, r) in [
      (0.12, 0.435), (0.22, 0.41), (0.3, 0.386), (0.41, 0.369), (4.83, 0.37), (4.91, 0.39),
      (5.02, 0.43), (5.16, 0.46),
    ] {
      let ring = SCNTorus(ringRadius: r, pipeRadius: 0.042)
      ring.ringSegmentCount = 80
      ring.pipeSegmentCount = 12
      ring.materials = [gold]
      place(column, SCNNode(geometry: ring), 0, y, 0)
    }
    let pillar = column.flattenedClone()
    for s in [-1.0, 1.0] {
      for z in [-8.0, -4.1, 4.1, 9.0] { place(root, pillar, s * 10, 0, z) }
    }
    // Metallic inner mouldings between the flowers and the opening.
    for radius in [3.36, 3.45, 3.52] {
      let bead = SCNCapsule(capRadius: 0.024, height: 0.14)
      bead.radialSegmentCount = 12
      bead.materials = [gold]
      let arc = SCNNode()
      for i in 0...120 {
        let a = Double(i) * Double.pi / 120
        let n = SCNNode(geometry: bead)
        n.position = SCNVector3(radius * cos(a), 4.67 + (radius - 2.33) * sin(a), -7.48)
        n.eulerAngles.z = atan2(radius * sin(a), (radius - 2.33) * cos(a))
        arc.addChildNode(n)
      }
      root.addChildNode(arc.flattenedClone())
    }
    return root
  }
  static func crystals() -> SCNNode {
    let root = SCNNode()
    let fixture = SCNNode()
    let crystal = SCNMaterial()
    crystal.lightingModel = .physicallyBased
    crystal.metalness.contents = 0.48
    crystal.roughness.contents = 0.085
    crystal.diffuse.contents = rgb(0xffddc5)
    crystal.emission.contents = rgb(0x935032)
    let drop = SCNSphere(radius: 0.018)
    drop.segmentCount = 10
    drop.materials = [crystal]
    let master = SCNNode(geometry: drop)
    master.scale.y = 2.4
    for j in 0..<3 {
      let r = 0.53 + Double(j) * 0.36
      let count = 44 + j * 22
      for i in 0..<count {
        let a = Double(i) * 2 * Double.pi / Double(count)
        let y = 4.01 + Double(j) * 0.38
        for k in 0...2 {
          let sag = (0.16 + 0.08 * sin(11 * a)) * Double(k) / 2
          place(fixture, master, r * sin(a), y - sag, r * cos(a))
        }
      }
    }
    let masterFixture = fixture.flattenedClone()
    for z in [-4.0, 2.1] { place(root, masterFixture, 0, 0, z) }
    return root
  }
}
