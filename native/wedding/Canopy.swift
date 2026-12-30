import SceneKit
import simd

/// A small ornamental cherry. Each order of branching grows from its parent's
/// actual centreline. Bark, foliage and lights each share one draw batch.
enum Canopy {
  private typealias V = SIMD3<Float>
  private static let up = V(0, 1, 0)
  private static func radial(_ a: Float) -> V { V(cos(a), 0, sin(a)) }
  static func make(_ seed: Int) -> SCNNode { Tree(seed).build() }

  private final class Mesh {
    var pos = [SIMD3<Float>](), normal = [SIMD3<Float>](), color = [SIMD3<Float>]()
    var faces = [Int32]()
    var start: Int32 { Int32(pos.count) }
    func add(_ p: V, _ n: V, _ c: V) {
      pos.append(p)
      normal.append(n)
      color.append(c)
    }
    func quad(_ a: Int32, _ b: Int32, _ c: Int32, _ d: Int32) {
      faces += [a, b, c, c, d, a]
    }
    func node(_ label: String) -> SCNNode {
      func source(_ v: [V], _ s: SCNGeometrySource.Semantic) -> SCNGeometrySource {
        v.withUnsafeBytes {
          SCNGeometrySource(
            data: Data($0), semantic: s, vectorCount: v.count, usesFloatComponents: true,
            componentsPerVector: 3, bytesPerComponent: 4, dataOffset: 0,
            dataStride: MemoryLayout<V>.stride)
        }
      }
      let g = SCNGeometry(
        sources: [source(pos, .vertex), source(normal, .normal), source(color, .color)],
        elements: [SCNGeometryElement(indices: faces, primitiveType: .triangles)])
      let m = SCNMaterial()
      m.diffuse.contents = NSColor.white
      m.isDoubleSided = true
      m.lightingModel = .lambert
      m.shaderModifiers = [
        .geometry: """
        #pragma body
        float3 twig = _geometry.position.xyz;
        float flex = smoothstep(1.4,4.2,twig.y);
        float gust = sin(scn_frame.time*1.27+twig.z*1.9)+.3*sin(scn_frame.time*2.1+twig.x*2.9);
        _geometry.position.xz += float2(.035,.017)*flex*gust;
        """,
        .fragment: """
        #pragma body
        float3 pigment = float3(_surface.diffuse.rgb);
        float sky = .1+.21*min(1.,float(scn_frame.ambientLightingColor.b)*3.5);
        _output.color.rgb += pigment*sky;
        """,
      ]
      if label == "Lights" {
        m.lightingModel = .constant
        m.emission.contents = NSColor(srgbRed: 1, green: 0.68, blue: 0.32, alpha: 1)
        m.emission.intensity = 2.8
      }
      g.materials = [m]
      let result = SCNNode(geometry: g)
      result.name = label
      return result
    }
  }

  private final class Tree {
    let wood = Mesh(), leaves = Mesh(), lights = Mesh()
    var state: UInt64
    init(_ seed: Int) { state = UInt64(truncatingIfNeeded: seed) &+ 31337 }
    func random(_ a: Float = 0, _ b: Float = 1) -> Float {
      state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
      return a + (b - a) * Float(state >> 40) / 16_777_216
    }
    func vector() -> V { simd_normalize(V(random(-1, 1), random(-1, 1), random(-1, 1))) }

    func limb(_ path: [V], _ radius: Float, _ end: Float, _ count: Int) {
      var basis = V(1, 0, 0)
      for i in path.indices {
        let tangent = simd_normalize(path[min(i + 1, path.count - 1)] - path[max(i - 1, 0)])
        if abs(simd_dot(basis, tangent)) > 0.97 { basis = V(0, 0, 1) }
        let cross = simd_normalize(simd_cross(tangent, basis))
        basis = simd_cross(cross, tangent)
        let t = Float(i) / Float(path.count - 1)
        let size = end + (radius - end) * pow(1 - t, 1.2)
        let base = wood.start
        for j in 0..<count {
          let a = Float(j) * 6.283185 / Float(count)
          let dir = basis * cos(a) + cross * sin(a)
          let ridge = cos(a * 7 + t)
          let p = path[i] + dir * size * (1 + 0.065 * ridge)
          let bark = V(0.145, 0.057, 0.044) * (0.9 + 0.28 * ridge) * random(0.7, 1.16)
          wood.add(p, dir, bark)
          if i > 0 {
            let u = base + Int32(j)
            let v = base + Int32((j + 1) % count)
            let d = Int32(count)
            wood.quad(u - d, v - d, v, u)
          }
        }
      }
    }
    func light(_ p: V) {
      let k = lights.start
      let r = random(0.012, 0.021)
      for i in 0..<4 {
        let v = radial(Float(i) * 1.570796)
        lights.add(p + v * r, v, V(1, 0.54, 0.16))
        let a = k + Int32(i)
        let b = k + Int32((i + 1) % 4)
        lights.faces += [a, k + 4, b, b, k + 5, a]
      }
      for s: Float in [-1, 1] { lights.add(p + up * r * s, up * s, V(1, 0.64, 0.23)) }
    }
    func flower(_ p: V) {
      let axis = vector()
      let u = simd_normalize(simd_cross(axis, up))
      let v = simd_cross(axis, u)
      let size = random(0.025, 0.049)
      let tint = V(1, random(0.36, 0.74), random(0.54, 0.78)) * random(0.59, 1.1)
      let k = leaves.start
      leaves.add(p, axis, V(0.88, 0.14, 0.23))
      for j in 0..<5 {
        let a = Float(j) * 1.256637
        let delta = u * cos(a) + v * sin(a)
        let side = (v * cos(a) - u * sin(a)) * size * 0.39
        let offset = p + delta * size * 0.73 + axis * size * 0.26
        let n = simd_normalize(axis - delta * 0.44)
        let m = leaves.start
        leaves.add(offset - side, n, tint)
        leaves.add(offset + delta * size * 0.3 + axis * size * 0.14, n, tint * 1.15)
        leaves.add(offset + side, n, tint)
        leaves.quad(k, m, m + 1, m + 2)
      }
    }
    func tuft(_ a: V, _ b: V) {
      let shade = random(0.57, 1.43)
      let blossoms = random() < 0.57
      for j in 0..<24 {
        let t = Float(j) / 24
        let axis = radial(Float(j) * 2.4 + random(-0.4, 0.4))
        let dir = simd_normalize(axis + up * random(-1.27, 0.87))
        let len = random(0.092, 0.215) * (1 - 0.21 * t)
        let side = simd_normalize(simd_cross(up, dir)) * len * random(0.17, 0.26)
        let p = a + (b - a) * t
        let center = p + dir * len * 0.48
        let normal = simd_normalize(simd_cross(dir, side) + axis * 0.45)
        let c = V(random(0.046, 0.16), random(0.146, 0.32), random(0.067, 0.17)) * shade
        let k = leaves.start
        leaves.add(p, normal, c * 0.46)
        leaves.add(center - side, normal, c)
        leaves.add(p + dir * len - up * 0.026, normal, c * 1.36)
        leaves.add(center + side, normal, c * 0.84)
        leaves.add(center + up * 0.019, normal, c * 1.2)
        leaves.quad(k, k + 1, k + 4, k + 3)
        leaves.quad(k + 1, k + 2, k + 3, k + 4)
        if blossoms && j > 9 && j % 2 == 0 { flower(center + dir * len * 0.34) }
      }
    }
    func build() -> SCNNode {
      let root = SCNNode()
      let trunk: [V] = [
        .zero, V(0, 0.15, 0), V(0.066, 0.49, 0.01), V(0.054, 0.89, 0.06), V(-0.087, 1.28, 0.11),
        V(-0.13, 1.69, 0.13), V(0.06, 2.1, 0.1), V(0.16, 2.49, 0.22), V(0.27, 2.94, 0.15),
        V(0.21, 3.43, 0.1),
      ]
      limb(trunk, 0.22, 0.03, 19)
      for j in 0..<7 {
        let axis = radial(Float(j) * 0.8976)
        limb(
          [trunk[2], axis * 0.14 + up * 0.12, axis * 0.29 + up * 0.02, axis * 0.41 - up * 0.015],
          0.102, 0.012, 8)
      }
      let offset = random(0, 6.28)
      for i in 0..<12 {
        let base = trunk[3 + i / 2]
        let dir = radial(offset + Float(i) * 2.4 + random(-0.28, 0.28))
        let side = simd_cross(dir, up)
        let reach = random(1.05, 1.41) * (1 - Float(i) * 0.052)
        let lift = random(0.79, 1.34) - Float(i) * 0.034
        var spine = [base]
        for j in 1...6 {
          let t = Float(j) / 6
          let rise = lift * t + sin(t * 3.14) * 0.22
          let p = base + dir * reach * t + up * rise
          spine.append(p + side * (sin(t * 4.6) * 0.17) + vector() * 0.056)
        }
        limb(spine, 0.097 - Float(i) * 0.005, 0.012, 10)
        for j in 0..<6 {
          let a = spine[1 + j % 5]
          let sideStep = side * (j % 2 == 0 ? 1 : -1) * random(0.21, 0.52)
          let b = a + sideStep + dir * random(0.15, 0.47) + up * random(0.08, 0.49)
          let mid = (a + b) * 0.5 + vector() * 0.098
          limb([a, mid, b], 0.032, 0.009, 6)
          if random() < 0.51 { light(mid) }
          for k in 0..<5 {
            let start = mid + (b - mid) * (Float(k) / 4)
            let shoot = radial(random(0, 6.28)) * random(0.14, 0.36)
            let tip = start + shoot + up * random(-0.28, 0.32)
            let bend = (start + tip) * 0.5 + up * 0.084
            limb([start, bend, tip], 0.011, 0.003, 4)
            tuft(bend, tip)
          }
        }
      }
      root.addChildNode(wood.node("Bark"))
      root.addChildNode(leaves.node("Blossom"))
      root.addChildNode(lights.node("Lights"))
      return root
    }
  }
}
