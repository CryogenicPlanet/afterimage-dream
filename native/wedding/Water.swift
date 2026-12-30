import SceneKit
import simd

// Shared fountain geometry. UVs hold atlas coordinates on the pools,
// flight time on the jets and a per-droplet launch phase on the spray.
enum Water {
  typealias V = SIMD3<Float>
  struct Batch {
    var p = [SCNVector3](), n = [SCNVector3](), uv = [CGPoint](), indices = [Int32]()
    mutating func grid(_ w: Int, _ h: Int, _ sample: (Float, Float) -> (V, V, Float, Float)) {
      let base = Int32(p.count)
      for j in 0...h {
        for i in 0...w {
          let (point, normal, u, v) = sample(Float(i) / Float(w), Float(j) / Float(h))
          p.append(SCNVector3(point.x, point.y, point.z))
          n.append(SCNVector3(normal.x, normal.y, normal.z))
          uv.append(CGPoint(x: CGFloat(u), y: CGFloat(v)))
          if i < w && j < h {
            let a = base + Int32(j * (w + 1) + i)
            let b = a + Int32(w + 1)
            indices += [a, a + 1, b, b, a + 1, b + 1]
          }
        }
      }
    }
    func attach(_ root: SCNNode, _ m: SCNMaterial, _ order: Int) {
      let g = SCNGeometry(
        sources: [.init(vertices: p), .init(normals: n), .init(textureCoordinates: uv)],
        elements: [.init(indices: indices, primitiveType: .triangles)])
      g.materials = [m]
      let node = SCNNode(geometry: g)
      node.boundingBox = (SCNVector3(-1.3, 0, -1.3), SCNVector3(1.3, 3.5, 1.3))
      node.renderingOrder = order
      root.addChildNode(node)
    }
  }

  private static let basin = Basin()
  private static var plume: SCNMaterial?
  private static func plumeNode() -> SCNNode? {
    guard let program = Prism.program() else { return nil }
    program.vertexFunctionName = "fountainVertex"
    program.fragmentFunctionName = "fountainFragment"
    var batch = PointField.Batch()
    var state: UInt64 = 68475
    func random() -> Float {
      state = state &* 6_364_136_223_846_793_005 &+ 1
      return Float(state >> 40) / 16_777_216
    }
    for i in 0..<18000 {
      let kind = i % 4
      let angle = (kind == 3 ? random() : Float((i / 4) % 12) / 12) * 2 * Float.pi
      batch.xyz.append(SIMD4(angle, random(), Float(kind), 1))
      batch.rgba.append(
        SIMD4(random() * 2 - 1, random() * 2 - 1, random(), 0.004 + random() * 0.010))
    }
    let n = batch.node(program)
    n.boundingBox = (SCNVector3(-1.3, 0, -1.3), SCNVector3(1.3, 6, 1.3))
    plume = n.geometry?.firstMaterial
    return n
  }
  private static let surface = SCNMaterial(), stream = SCNMaterial(), spray = SCNMaterial()
  static func update(_ dt: Double, gravity: Double) {
    guard plume != nil || surface.emission.contents != nil else { return }
    guard basin.advance(dt, gravity: gravity) else { return }
    surface.emission.contents = basin.slopes()
    var flow = SIMD2<Float>(Float(basin.travel), Float(min(2.5, 1 / max(0.16, gravity) - 1)))
    plume?.setValue(withUnsafeBytes(of: &flow) { Data($0) }, forKey: "flow")
    let t = NSNumber(value: Float(basin.travel))
    stream.setValue(t, forKey: "flowTime")
    spray.setValue(t, forKey: "flowTime")
    stream.setValue(NSNumber(value: Float(1 / max(0.16, gravity) - 1)), forKey: "arcLift")
  }

  static func install(_ root: SCNNode) {
    if let n = plumeNode() { root.addChildNode(n) }
    surface.emission.contents = basin.slopes()
    var pools = Batch()
    var jets = Batch()
    var drops = Batch()
    let tau: Float = 2 * .pi
    for tier in 0...2 {
      let y: Float = 0.328 + Float(tier) * 0.72
      let r: Float = 1.18 - Float(tier) * 0.37
      pools.grid(96, 1) { u, v in
        let a = u * tau
        let rad = 0.059 + v * (r - 0.085)
        let x = rad * cos(a)
        let z = rad * sin(a)
        return (V(x, y, z), [0, 1, 0], 0.5 + x / (2 * r), (Float(tier) + 0.5 + z / (2 * r)) / 3)
      }
      let crown = tier == 2
      let startR: Float = crown ? 0.025 : r - 0.398
      let impact: Float = crown ? 0.265 : r - 0.159
      let lift: Float = crown ? 0.84 : 0.235
      let fall: Float = crown ? 0.235 : 0.72
      for j in 0..<12 {
        let a = Float(j) * tau / 12
        let out = V(cos(a), 0, sin(a))
        let side = V(-sin(a), 0, cos(a))
        let phase = Float(j) * 1.73 + Float(tier) * 3.4
        jets.grid(9, 30) { u, t in
          let h = y + fall * (1 - t * t) + lift * t * (1 - t)
          let center = out * (startR + (impact - startR) * t) + V(0, h, 0)
          let tilt = lift - 2 * (fall + lift) * t
          let up = simd_normalize(V(0, impact - startR, 0) - out * tilt)
          let normal = side * cos(u * tau) + up * sin(u * tau)
          let radius: Float = (crown ? 0.009 : 0.022) * (1 - 0.6 * t)
          return (center + normal * radius, normal, t + (crown ? 2 : 0), phase + u * tau)
        }
        for k in 0..<17 {
          let seed = phase + Float(k) * 2.39996
          let p = out * impact + V(0, y, 0)
          let size: Float = 0.0025 + 0.003 * (1 + sin(seed * 17))
          drops.grid(4, 2) { u, v in
            let phi = (v - 0.5) * Float.pi
            let normal = V(cos(phi) * cos(u * tau), sin(phi), cos(phi) * sin(u * tau))
            return (p + normal * V(size, size * 1.55, size), normal, seed, Float(k) * 0.618 + phase)
          }
        }
      }
    }
    for _ in 0..<16 { update(0.1, gravity: 1) }
    surface.lightingModel = .physicallyBased
    surface.diffuse.contents = NSColor(srgbRed: 0.035, green: 0.17, blue: 0.21, alpha: 1)
    surface.roughness.contents = 0.095
    surface.metalness.contents = 0.53
    surface.shaderModifiers = [
      .surface: """
      #pragma body
      float2 uv = float2(_surface.diffuseTexcoord);
      float2 q = (float2(uv.x,fract(uv.y*3.))-.5)*2.*(1.18-.37*floor(uv.y*3.));
      float clock = scn_frame.time;
      float h = (scn_frame.inverseViewTransform*float4(_surface.position,1.)).y;
      float r = h>1.5 ? .265 : (h>.7 ? .651 : 1.021);
      float a = round(atan2(q.y,q.x)*1.909859)*.5235988;
      float2 delta = q-r*float2(cos(a),sin(a));
      float d = length(delta);
      float2 slope = (float2(_surface.emission.rg)-.502)*.65;
      float2 warped = q + .024*sin(q.yx*23.+clock*1.7) + .015*cos(q*38.-clock*1.4);
      slope += .038*sin(warped*float2(53.,77.)+q.yx*18.+clock*float2(2.,-3.));
      slope += .024*sin(warped.yx*123.-clock*4.+q*27.);
      float3 wn = normalize(float3(slope.x,1.,slope.y));
      _surface.normal = (scn_frame.viewTransform*float4(wn,0.)).xyz;
      float3 view = normalize((scn_frame.inverseViewTransform*float4(-_surface.position,0.)).xyz);
      float3 ray = reflect(-view,wn);
      float gleam = pow(max(0.,1.-abs(ray.y-.26)*3.),5.);
      float3 hue = .5+.5*cos(ray.x*9.+ray.z*3.+float3(0.,2.,4.));
      float foam = exp(-d*d*440.)*(.68+.32*sin(d*142.-clock*17.));
      _surface.emission.rgb = float3(.003,.022,.028)+gleam*(float3(.09,.04,.12)+.88*hue*hue)+foam*float3(.58,.8,.88);
      """
    ]
    pools.attach(root, surface, 0)

    stream.lightingModel = .constant
    stream.isDoubleSided = true
    stream.writesToDepthBuffer = false
    stream.shaderModifiers = [
      .geometry: """
      #pragma arguments
      float arcLift;
      #pragma body
      float flight = float(_geometry.texcoords[0].x);
      float lift = flight > 1.5 ? .84 : .235;
      if (flight>1.5) flight-=2.;
      _geometry.position.y += arcLift*lift*flight*(1.-flight);
      """,
      .fragment: """
      #pragma arguments
      float flowTime;
      #pragma transparent
      #pragma body
      float2 q = float2(_surface.diffuseTexcoord);
      float t = q.x*39.-flowTime*25.;
      float ed = 1.-abs(dot(normalize(float3(_surface.normal)),normalize(-float3(_surface.position))));
      float curl = sin(t+sin(q.y*3.+t*.42)*1.7)+.5*sin(t*2.7+q.y*7.);
      float f = smoothstep(.73,1.41,curl);
      float g = .045+.23*ed+.54*f;
      _output.color = float4(mix(float3(.04,.18,.24),float3(.99,.67,.92),g),min(.89,g));
      """,
    ]
    jets.attach(root, stream, 12)

    spray.lightingModel = .constant
    spray.isDoubleSided = true
    spray.diffuse.contents = NSColor(srgbRed: 0.82, green: 0.93, blue: 1, alpha: 1)
    spray.shaderModifiers = [
      .geometry: """
      #pragma arguments
      float flowTime;
      #pragma body
      float2 q = float2(_geometry.texcoords[0]);
      float duration = .21+.13*(.5+.5*sin(q.x*14.));
      float age = fract(q.y+flowTime/duration);
      _geometry.position.y += 4.905*duration*duration*age*(1.-age);
      _geometry.position.xz += float2(cos(q.x),sin(q.x))*age*.134;
      """
    ]
    drops.attach(root, spray, 13)
  }
}
