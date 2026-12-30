import SceneKit

/// A 6 x 3 x 0.4 metre sandstone screen. All edit and collision coordinates are local.
final class VoxelPartition {
  let node = SCNNode(), signs = SCNNode()
  private let width = 60, height = 30, depth = 4
  private let finish = SCNNode()
  private var cells = [UInt8]()

  init() {
    node.name = "Sandstone screen"
    node.addChildNode(finish)
    node.addChildNode(signs)
    restore()
  }

  func restore() {
    cells = Array(repeating: 1, count: width * height * depth)
    rebuild()
  }

  @discardableResult
  func carve(_ x: Double, _ y: Double, _ z: Double, _ radius: Double) -> Int {
    guard radius.isFinite, radius > 0, x.isFinite, y.isFinite, z.isFinite else { return 0 }
    var removed = 0
    for i in cells.indices where cells[i] != 0 {
      let dx = (Double(i % width) + 0.5) / 10 - 3 - x
      let dy = (Double(i / width % height) + 0.5) / 10 - y
      let dz = (Double(i / (width * height)) + 0.5) / 10 - 0.2 - z
      if dx * dx + dy * dy + dz * dz < radius * radius {
        cells[i] = 0
        removed += 1
      }
    }
    if removed > 0 { rebuild() }
    return removed
  }

  // Horizontal collision strips projected through the wall, shared by walking and Jolt.
  private var strips = [(Double, Double, Double, Double)]()
  func spans() -> [(Double, Double, Double, Double)] { strips }

  func blocks(_ x: Double, _ z: Double) -> Bool {
    guard abs(x) < 3.22, abs(z) < 0.42 else { return false }
    let dz = max(0, abs(z) - 0.2)
    return strips.contains { cx, cy, w, h in
      guard cy - h / 2 < 1.77 else { return false }
      let dx = max(0, abs(x - cx) - w / 2)
      return dx * dx + dz * dz < 0.22 * 0.22
    }
  }

  private func rebuild() {
    strips.removeAll(keepingCapacity: true)
    for row in 0..<height {
      var start = 0
      for col in 0...width {
        if col < width
          && (0..<depth).contains(where: { cells[($0 * height + row) * width + col] != 0 })
        {
          continue
        }
        if col > start {
          strips.append(
            (Double(start + col) / 20 - 3, (Double(row) + 0.5) / 10, Double(col - start) / 10, 0.1))
        }
        start = col + 1
      }
    }
    signs.isHidden = !(-24...24).contains { !blocks(Double($0) / 10, 0) }
    finish.childNodes.forEach { $0.removeFromParentNode() }
    let mesh = sand_mesh(cells, Int32(width), Int32(height), Int32(depth), 0.1)
    defer { sand_release(mesh) }
    guard let vertices = mesh.vertices, let indices = mesh.indices else {
      node.geometry = nil
      return
    }
    let stride = MemoryLayout<SandVertex>.stride
    let bytes = Data(bytes: vertices, count: mesh.vertexCount * stride)
    func source(_ semantic: SCNGeometrySource.Semantic, _ offset: Int, _ size: Int)
      -> SCNGeometrySource
    {
      SCNGeometrySource(
        data: bytes, semantic: semantic, vectorCount: mesh.vertexCount,
        usesFloatComponents: true, componentsPerVector: size, bytesPerComponent: 4,
        dataOffset: offset, dataStride: stride)
    }
    let faces = SCNGeometryElement(
      data: Data(bytes: indices, count: mesh.indexCount * 4),
      primitiveType: .triangles, primitiveCount: mesh.indexCount / 3, bytesPerIndex: 4)
    let g = SCNGeometry(
      sources: [source(.vertex, 0, 3), source(.normal, 12, 3), source(.texcoord, 24, 2)],
      elements: [faces])
    g.materials = [Self.honed]
    node.geometry = g
    fitPanels()
  }
}

extension VoxelPartition {
  // The greedy mesh UVs use 0.56 repeats per metre. Keep the grain continuous
  // across merged quads and give cut faces the same mineral texture.
  fileprivate static let honed: SCNMaterial = {
    let m = SCNMaterial()
    m.lightingModel = .physicallyBased
    m.roughness.contents = 0.67
    m.diffuse.contents = Finish.image(512, 512) { x, y in
      let seed = sin(Double(x) * 73.37 + Double(y) * 119.11) * 31337.0
      let grain = seed - floor(seed)
      let strata = sin(Double(y) * Double.pi / 16) * 0.016
      return SIMD3(0.63, 0.5, 0.39) * (0.91 + grain * 0.16 + strata)
    }
    m.diffuse.wrapS = .repeat
    m.diffuse.wrapT = .repeat
    m.diffuse.mipFilter = .linear
    m.shaderModifiers = [
      .fragment: """
      #pragma body
      float2 panelUV = float2(_surface.diffuseTexcoord)/0.56;
      float px = abs(fract(panelUV.x)-0.5);
      float py = panelUV.y;
      float frame = min(0.42-px,min(py-0.24,2.77-py));
      float inset = smoothstep(-0.005,0.009,frame);
      float shade = 0.46+0.54*smoothstep(0.,0.078,abs(frame));
      float groove = 1.-smoothstep(0.002,0.006,abs(px-0.36));
      float3 panelColor = float3(_output.color.rgb);
      panelColor *= mix(float3(0.33,0.33,0.45),float3(0.86,0.94,1.0),inset);
      panelColor *= shade * (1.-0.4*groove*inset)*(0.42+0.58*smoothstep(0.,0.5,py));
      float light = exp(-8.*px*px-1.65*(py-2.53)*(py-2.53));
      float power = min(1.,float(scn_frame.ambientLightingColor.b)*3.5);
      _output.color.rgb = panelColor + float3(.18,.085,.032)*power*light*inset;
      """ + "\n" + Prism.shafts
    ]
    return m
  }()

  fileprivate static let bronze: SCNMaterial = {
    let m = SCNMaterial()
    m.lightingModel = .physicallyBased
    m.diffuse.contents = NSColor(srgbRed: 0.34, green: 0.23, blue: 0.17, alpha: 1)
    m.metalness.contents = 0.55
    m.roughness.contents = 0.35
    return m
  }()

  // Clip the profile of each moulding to the exact surviving footprint of
  // the original front and back skins. A crater can strip one side only.
  fileprivate func fitPanels() {
    let work = SCNNode()
    for side in [-1.0, 1.0] {
      let layer = side < 0 ? 0 : depth - 1
      func rail(
        _ vertical: Bool, _ axis: Double, _ lo: Double, _ hi: Double,
        _ thickness: Double, _ projection: Double, _ material: SCNMaterial
      ) {
        let cross = axis + (vertical ? 3 : 0)
        let a = max(0, Int(floor((cross - thickness / 2) * 10 + 0.00001)))
        let b = min(vertical ? width : height, Int(ceil((cross + thickness / 2) * 10 - 0.00001)))
        let offset = vertical ? 0.0 : 3.0
        let first = Int(floor((lo + offset) * 10 + 0.00001))
        let last = Int(ceil((hi + offset) * 10 - 0.00001))
        var start = first
        for i in first...last {
          if i < last
            && (a..<b).allSatisfy({ j in
              let col = vertical ? j : i
              let row = vertical ? i : j
              return cells[(layer * height + row) * width + col] != 0
            })
          {
            continue
          }
          if start < i {
            let lower = max(lo, Double(start) / 10 - offset)
            let upper = min(hi, Double(i) / 10 - offset)
            let length = upper - lower
            let mid = (lower + upper) / 2
            let box = SCNBox(
              width: vertical ? thickness : length, height: vertical ? length : thickness,
              length: projection,
              chamferRadius: min(0.009, min(thickness, length) * 0.23, projection * 0.3))
            box.chamferSegmentCount = 2
            box.materials = [material]
            let part = SCNNode(geometry: box)
            part.position = SCNVector3(
              vertical ? axis : mid, vertical ? mid : axis, side * (0.199 + projection / 2))
            work.addChildNode(part)
          }
          start = i + 1
        }
      }
      let bronze = Self.bronze
      let gilt = Ornament.gold
      for y in [0.09, 2.91] {
        rail(false, y, -3, 3, 0.18, 0.059, bronze)
        rail(false, y, -3, 3, 0.019, 0.066, gilt)
      }
      for y in [0.195, 2.805] { rail(false, y, -3, 3, 0.029, 0.044, gilt) }
      for k in -3...3 {
        let x = Double(k) * 0.988
        rail(true, x, 0.21, 2.79, 0.071, 0.043, bronze)
        rail(true, x, 0.21, 2.79, 0.014, 0.052, gilt)
      }
      for k in -3..<3 {
        let x = Double(k) + 0.5
        for s in [-1.0, 1.0] {
          rail(true, x + s * 0.419, 0.24, 2.77, 0.017, 0.022, gilt)
          rail(true, x + s * 0.362, 0.30, 2.71, 0.009, 0.013, bronze)
        }
        for y in [0.24, 2.77] { rail(false, y, x - 0.419, x + 0.419, 0.017, 0.022, gilt) }
        for y in [0.30, 2.71] { rail(false, y, x - 0.362, x + 0.362, 0.009, 0.013, bronze) }
        for j in -2...2 {
          let length = 0.29 - 0.08 * Double(abs(j))
          rail(true, x + Double(j) * 0.038, 2.71 - length, 2.71, 0.015, 0.024, gilt)
        }
      }
    }
    if !work.childNodes.isEmpty { finish.addChildNode(work.flattenedClone()) }
  }
}
