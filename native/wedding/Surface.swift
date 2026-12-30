import SceneKit
import simd

/// Indexed parametric patches, batched by physical finish in local metres.
final class Surface {
  typealias V = SIMD3<Double>
  private let tau = Double.pi * 2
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

extension Surface {
  func lathe(_ center: V, _ rings: [(y: Double, radius: Double)], sides: Int = 32) {
    patch(sides, rings.count - 1, flip: true) { u,v in
      let ring = rings[Int((v * Double(rings.count-1)).rounded())]
      return center + V(cos(tau*u)*ring.radius,ring.y,sin(tau*u)*ring.radius)
    }
  }

  func block(_ center: V, _ size: V, rotation: Double = 0) {
    for axis in 0..<3 {
      for sign in [-1.0, 1] {
        patch(1, 1, flip: sign < 0) { u,v in
          var d = V.zero
          d[axis] = sign * 0.5
          d[(axis+1)%3] = u-0.5
          d[(axis+2)%3] = v-0.5
          d *= size
          return center + V(d.x*cos(rotation) + d.z*sin(rotation),d.y,d.z*cos(rotation) - d.x*sin(rotation))
        }
      }
    }
  }
}
