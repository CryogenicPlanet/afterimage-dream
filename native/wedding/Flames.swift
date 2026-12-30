import SceneKit

// Two draws regardless of how many cells are alight. The floor and the
// moving flame front read the same sample positions, including after a soak.
final class Flames {
  let root = SCNNode()
  private let residue = SCNNode(), plumes = SCNNode()
  private let ground = SCNMaterial(), fire = SCNMaterial()
  init() {
    for (node, mat, shader, order) in [(residue, ground, "char", 6), (plumes, fire, "flame", 10)] {
      if let program = Prism.program() {
        program.vertexFunctionName = shader + "Vertex"
        program.fragmentFunctionName = shader + "Fragment"
        mat.program = program
      }
      mat.isDoubleSided = true
      mat.blendMode = .alpha
      mat.writesToDepthBuffer = false
      node.renderingOrder = order
      root.addChildNode(node)
    }
  }
  struct Mesh {
    var p = [SCNVector3](), attributes = [SIMD4<Float>](), indices = [Int32]()
    mutating func quad(_ a: Int32, _ b: Int32, _ c: Int32, _ d: Int32) {
      indices += [a, b, c, c, b, d]
    }
    func geometry(_ m: SCNMaterial) -> SCNGeometry? {
      guard !indices.isEmpty, m.program != nil else { return nil }
      let color = SCNGeometrySource(
        data: attributes.withUnsafeBytes { Data($0) }, semantic: .color, vectorCount: p.count,
        usesFloatComponents: true, componentsPerVector: 4, bytesPerComponent: 4, dataOffset: 0,
        dataStride: 16)
      let g = SCNGeometry(
        sources: [.init(vertices: p), color],
        elements: [.init(indices: indices, primitiveType: .triangles)])
      g.materials = [m]
      return g
    }
  }
  func draw(_ surfaces: [FuelSurface]) {
    var ash = Mesh()
    var wisps = Mesh()
    for surface in surfaces {
      let offset = Int32(ash.p.count)
      let w = Int32(surface.cols)
      for (i, c) in surface.cells.enumerated() {
        let q = surface.position(i)
        let anchor = SCNVector3(q.x, surface.center.y, q.y)
        let j = offset + Int32(i)
        ash.p.append(anchor)
        ash.attributes.append([1 - c.fuel, c.heat, c.moisture, c.power])
        if i >= surface.cols && i % surface.cols != 0 {
          ash.quad(j - w - 1, j - w, j - 1, j)
        }
        let power = c.power * min(1, c.fuel * 1.48)
        guard power > 0 else { continue }
        let a = Int32(wisps.p.count)
        let seed = Float((i * i * 79 + i * 553 + 951) % 997) / 997
        for k in 0..<4 {
          wisps.p.append(anchor)
          wisps.attributes.append([power, seed, Float(k % 2) * 2 - 1, Float(k / 2)])
        }
        wisps.quad(a, a + 1, a + 2, a + 3)
      }
    }
    residue.geometry = ash.geometry(ground)
    plumes.geometry = wisps.geometry(fire)
    // Quad expansion occurs in the vertex stage.
    if let bounds = plumes.geometry?.boundingBox {
      plumes.boundingBox = (
        SCNVector3(bounds.min.x - 0.4, bounds.min.y, bounds.min.z - 0.4),
        SCNVector3(bounds.max.x + 0.4, bounds.max.y + 1.2, bounds.max.z + 0.4)
      )
    }
  }
}
