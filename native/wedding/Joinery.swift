import SceneKit

// All dimensions in metres. Build locally, then orient the whole assembly.
// The same profile wraps both faces, including the ends of free-standing screens.
enum Joinery {
  static var cache = [String: SCNNode]()
  static func panel(_ width: Double, _ height: Double, _ color: Int, lights: Bool = true) -> SCNNode
  {
    let key = "\(width):\(height):\(color):\(lights)"
    if let master = cache[key] { return master.clone() }
    let root = SCNNode()
    let count = max(1, Int((width / 1.55).rounded()))
    let step = width / Double(count)
    let wood = SCNMaterial()
    let gold = SCNMaterial()
    let enamel = SCNMaterial()
    for (m, c, metal) in [(wood, 0x603932, 0.0), (gold, 0xce995c, 0.58), (enamel, color, 0.13)] {
      m.lightingModel = .physicallyBased
      m.diffuse.contents = NSColor(
        srgbRed: CGFloat(c >> 16) / 255, green: CGFloat(c >> 8 & 255) / 255,
        blue: CGFloat(c & 255) / 255, alpha: 1)
      m.metalness.contents = metal
      m.roughness.contents = 0.45
    }
    // The pool follows the spacing of the actual fixtures on this run.
    enamel.shaderModifiers = [
      .fragment: """
      #pragma body
      float2 uv = float2(_surface.diffuseTexcoord);
      float2 q = (uv-.5)*float2(\(width),\(height));
      float u = uv.x*\(Double(count));
      float dx = (fract((u+.5)*.5)*2.-1.)*\(step);
      float dy = q.y+\(height/2)-2.12;
      float3 base = float3(_output.color.rgb);
      float wash = exp(-dx*dx/(.08+.25*dy*dy)-1.25*dy*dy)*\(lights ? "1." : "0.");
      float grain = fract(sin(dot(floor(q*340.),float2(12.9898,78.233)))*43758.545);
      float edge = abs(fract(u)-.5)*\(step);
      float darken = 1.-.56*smoothstep(\(step/2-0.16),\(step/2),edge);
      float level = min(1.,float(scn_frame.ambientLightingColor.b)*3.5);
      float3 lacquer = float3(.028,.042,.061)*(.72+grain*.38);
      float3 pearl = float3(.10,.036,.058)*pow(.5+.5*cos(q.x*2.3+q.y*.64),4.);
      _output.color.rgb = darken*(base*.78+level*(lacquer+pearl+float3(.66,.29,.09)*wash));
      """
    ]
    func strip(_ x: Double, _ y: Double, _ w: Double, _ h: Double, _ d: Double, _ mat: SCNMaterial)
    {
      let g = SCNBox(width: w, height: h, length: d, chamferRadius: 0)
      g.materials = [mat]
      let n = SCNNode(geometry: g)
      n.position = SCNVector3(x, y, 0)
      root.addChildNode(n)
    }
    strip(0, height / 2, width, height, 0.24, enamel)
    for (y, h, d) in [(0.12, 0.24, 0.31), (0.94, 0.085, 0.285), (height - 0.13, 0.26, 0.3)] {
      strip(0, y, width, h, d, wood)
      strip(0, y + h * 0.32, width, 0.021, d + 0.012, gold)
    }
    for i in 0...count {
      let x = Double(i) * step - width / 2
      strip(x, height / 2, 0.082, height, 0.278, wood)
      strip(x, height / 2, 0.016, height, 0.292, gold)
      if i == count { break }
      for sign in [-1.0, 1.0] {
        strip(
          x + step / 2 + sign * (step / 2 - 0.115), height / 2 + 0.35, 0.014, height - 1.51, 0.25,
          gold)
        strip(
          x + step / 2, height / 2 + 0.35 + sign * (height - 1.51) / 2, step - 0.22, 0.014, 0.25,
          gold)
      }
    }
    let master = root.flattenedClone()
    cache[key] = master
    return master.clone()
  }
}
