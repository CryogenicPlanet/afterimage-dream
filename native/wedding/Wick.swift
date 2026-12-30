import SceneKit

/// Origin is the top of the wax. Clones share geometry and materials.
/// Keep the node's transform intact so the flame can bend around its own wick.
enum Wick {
  static func make() -> SCNNode { master.clone() }

  private static let master: SCNNode = {
    let root = SCNNode()
    let thread = SCNCylinder(radius: 0.0016, height: 0.016)
    thread.radialSegmentCount = 7
    let char = SCNMaterial()
    char.lightingModel = .constant
    char.diffuse.contents = NSColor(srgbRed: 0.18, green: 0.045, blue: 0.016, alpha: 1)
    thread.materials = [char]
    let wick = SCNNode(geometry: thread)
    wick.position = SCNVector3(0.001, 0.007, 0)
    wick.eulerAngles.z = -0.14
    root.addChildNode(wick)

    // A thin luminous envelope with a wide lower combustion zone and a long tip.
    let sides = 12
    let rings = 18
    var vertices = [SCNVector3]()
    var normals = [SCNVector3]()
    var uv = [CGPoint]()
    var indices = [Int32]()
    for j in 0...rings {
      let t = Double(j) / Double(rings)
      let radius = 0.026 * sqrt(t) * pow(1 - t, 1.5)
      for i in 0..<sides {
        let angle = Double(i) * 2 * .pi / Double(sides)
        let x = cos(angle)
        let z = sin(angle)
        vertices.append(SCNVector3(radius * x, 0.005 + 0.08 * t, radius * z))
        normals.append(SCNVector3(x, 0, z))
        uv.append(CGPoint(x: 0, y: t))
        if j < rings {
          let a = Int32(j * sides + i)
          let b = Int32(j * sides + (i + 1) % sides)
          let step = Int32(sides)
          indices += [a, a + step, b, b, a + step, b + step]
        }
      }
    }
    let shell = SCNGeometry(
      sources: [.init(vertices: vertices), .init(normals: normals), .init(textureCoordinates: uv)],
      elements: [.init(indices: indices, primitiveType: .triangles)])
    let fire = SCNMaterial()
    fire.lightingModel = .constant
    fire.writesToDepthBuffer = false
    fire.blendMode = .alpha
    fire.shaderModifiers = [
      .geometry: """
      #pragma body
      float h = _geometry.texcoords[0].y;
      float phase = dot(scn_node.modelTransform[3].xyz, float3(15.21,4.8,21.47));
      float clockTime = scn_frame.time;
      float flutter = sin(clockTime*11.4+phase-h*1.8) + .43*sin(clockTime*22.3-phase+h*2.6);
      float draft = sin(clockTime*3.6+phase*.21-h);
      _geometry.position.x += h*h*(.007*draft+.004*flutter);
      _geometry.position.z += .005*h*h*sin(clockTime*8.2+phase-h*3.2);
      _geometry.position.y += .006*h*h*flutter;
      """,
      .fragment: """
      #pragma transparent
      #pragma body
      float heightFrac = float(_surface.diffuseTexcoord.y);
      float facing = saturate(dot(normalize(float3(_surface.normal)),normalize(-float3(_surface.position))));
      float foot = smoothstep(.045,.25,heightFrac);
      float core = smoothstep(.25,.96,facing)*(1.-smoothstep(.36,.85,heightFrac));
      float3 outer = mix(float3(.12,.32,1.1),float3(1.36,.255,.016),foot);
      float3 glow = mix(outer,float3(2.1,1.24,.51),core*foot);
      float veil = .24+.70*foot;
      _output.color.rgb = glow;
      _output.color.a = veil*(.52+.48*facing)*(1.-smoothstep(.77,1.,heightFrac));
      """,
    ]
    shell.materials = [fire]
    let flame = SCNNode(geometry: shell)
    flame.boundingBox = (SCNVector3(-0.02, 0, -0.02), SCNVector3(0.02, 0.1, 0.02))
    flame.renderingOrder = 12
    root.addChildNode(flame)
    return root
  }()
}
