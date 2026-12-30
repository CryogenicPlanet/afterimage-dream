import SceneKit

enum Finish {
  static func paving(garden: Bool) -> SCNMaterial {
    let material = SCNMaterial()
    material.lightingModel = .physicallyBased
    let key = garden ? "stone_wall" : "marble"
    for (map, suffix) in [
      (material.diffuse, "albedo"), (material.normal, "normal"), (material.roughness, "rough"),
    ] {
      let file = "maker_" + key + "_" + suffix
      map.contents = Bundle.main.url(forResource: file, withExtension: "png")!
      map.wrapS = .repeat
      map.wrapT = .repeat
      map.contentsTransform = SCNMatrix4MakeScale(garden ? 12 : 4, garden ? 2.25 : 5, 1)
      map.mipFilter = .linear
      map.maxAnisotropy = 8
    }
    material.normal.intensity = garden ? 0.31 : 0.48
    material.diffuse.intensity = garden ? 0.62 : 0.38
    return material
  }

  static func deck() -> SCNMaterial {
    let m = SCNMaterial()
    m.lightingModel = .physicallyBased
    for (map, key) in [(m.diffuse, "diff"), (m.normal, "nor_gl"), (m.roughness, "rough")] {
      map.contents = Bundle.main.url(forResource: "deck_" + key, withExtension: "jpg")
      map.wrapS = .repeat
      map.wrapT = .repeat
      map.contentsTransform = SCNMatrix4MakeScale(2, 2, 1)
    }
    return m
  }
  // Tileable limestone, with the same veins driving albedo, roughness and relief.
  static func image(_ w: Int, _ h: Int, _ pixel: (Int, Int) -> SIMD3<Double>) -> CGImage {
    var bytes = [UInt8]()
    bytes.reserveCapacity(w * h * 4)
    for y in 0..<h {
      for x in 0..<w {
        let c = pixel(x, y)
        for v in [c.x, c.y, c.z] { bytes.append(UInt8(clamping: Int(v * 255 + 0.5))) }
        bytes.append(255)
      }
    }
    return CGImage(
      width: w, height: h, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: w * 4,
      space: CGColorSpace(name: CGColorSpace.sRGB)!,
      bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
      provider: CGDataProvider(data: Data(bytes) as CFData)!, decode: nil, shouldInterpolate: true,
      intent: .defaultIntent)!
  }
  static let n = 256
  static let stone: [Double] = (0..<n * n).map { i in
    let x = Double(i % n) * 2 * Double.pi / Double(n)
    let y = Double(i / n) * 2 * Double.pi / Double(n)
    let bend = 0.7 * sin(3 * y + x) + 0.24 * sin(7 * x - 5 * y) + 0.09 * cos(14 * y + 10 * x)
    let a = sin(x * 2 + y + bend + 0.035 * sin(51 * x + 27 * y))
    let grain = sin(Double(i) * 127.1) * 43758.5453
    return 0.47 + 0.16 * a + 0.28 * exp(-abs(a) * 28) + 0.09 * (grain - floor(grain))
  }
  static func height(_ x: Int, _ y: Int) -> Double { stone[((y + n) % n) * n + (x + n) % n] }
  static let relief = image(n, n) { x, y in
    SIMD3(
      0.5 + (height(x - 1, y) - height(x + 1, y)) * 0.27,
      0.5 + (height(x, y - 1) - height(x, y + 1)) * 0.27, 1)
  }
  static let rough = image(n, n) { x, y in SIMD3(repeating: 0.77 - 0.46 * height(x, y)) }
  static func stoneMaterial(_ color: Int, polished: Bool = false) -> SCNMaterial {
    let m = SCNMaterial()
    let tint = SIMD3(Double(color >> 16), Double(color >> 8 & 255), Double(color & 255)) / 255
    m.lightingModel = .physicallyBased
    m.diffuse.contents = image(n, n) { x, y in tint * (0.48 + 0.91 * height(x, y)) }
    m.normal.contents = relief
    m.normal.intensity = polished ? 0.24 : 0.75
    m.roughness.contents = rough
    m.roughness.intensity = polished ? 0.55 : 0.94
    m.metalness.contents = polished ? 0.28 : 0.04
    for channel in [m.diffuse, m.normal, m.roughness] {
      channel.wrapS = .repeat
      channel.wrapT = .repeat
      channel.mipFilter = .linear
      channel.maxAnisotropy = 4
      if polished { channel.contentsTransform = SCNMatrix4MakeScale(0.24, 0.24, 1) }
    }
    return m
  }

  // Blue shadows and warm highlights. Layout is a horizontal strip of B slices.
  static let grade = image(32 * 32, 32) { x, y in
    let c = SIMD3(Double(x % 32), Double(y), Double(x / 32)) / 31
    let l = c.x * 0.21 + c.y * 0.72 + c.z * 0.07
    let toned = c + (c - SIMD3(repeating: l)) * (-0.095)
    let shadows = SIMD3(0.0, 0.012, 0.034) * (1 - l) * (1 - l)
    return toned + shadows + SIMD3(0.037, 0.009, -0.044) * l * l
  }
}

extension Finish {
  // A Jacquard border stays at a fixed world scale on every carpet length.
  static let velvet: SCNMaterial = {
    let m = SCNMaterial()
    m.lightingModel = .physicallyBased
    m.diffuse.contents = rgb(0x86324a)
    m.roughness.contents = 0.76
    m.metalness.contents = 0.04
    m.shaderModifiers = [.fragment:"""
      #pragma body
      float3 p=(scn_frame.inverseViewTransform*float4(_surface.position,1.)).xyz;
      float edge=2.375-abs(p.x);
      float z = p.z;
      float aa = max(.002,fwidth(edge));
      float gold = 1.-smoothstep(.006,.011+aa, min(abs(edge-.046),abs(edge-.34)));
      gold += .38*(1.-smoothstep(.001,.004+aa,min(abs(edge-.077),abs(edge-.303))));
      float2 tile=float2((edge-.19)*10.,(fract(z*2.95+.5)-.5)*2.);
      float line=abs(abs(tile.x)+abs(tile.y)-.94);
      gold += .86*(1.-smoothstep(.035,.052+aa*11.,line));
      gold += .54*(1.-smoothstep(.095,.12+aa*9.,length(tile)));
      float2 fibre = floor(p.xz*530.);
      float dye = fract(52.982*fract(dot(fibre,float2(.06711,.0058388))));
      float threadCoverage = 1.-smoothstep(.91,1.72,length(fwidth(p.xz*430.)));
      float glint = mix(1.,.6+.8*dye,threadCoverage);
      float3 V = normalize(-float3(_surface.position));
      float grazing = pow(1.-abs(dot(normalize(float3(_surface.normal)),V)),3.);
      float pile = cos(p.x*3.+p.z+.31*cos(p.z*2.3))+sin(p.x*19.)*.26;
      float power = min(1.,float(scn_frame.ambientLightingColor.b)*5.);
      float3 dyeColor = float3(_output.color.rgb)*(.41+.08*pile) + power*float3(.056,.006,.018)*(.31+.6*grazing);
      float glow = .42+.34*pow(.5+.5*cos(p.z*2.1),4.)+.22*grazing;
      float3 brocade = float3(.86,.411,.13)*power*glow*glint;
      _output.color.rgb = mix(dyeColor*glint,brocade,.88*clamp(gold,0.,1.));
      """ + "\n" + Prism.shafts]
    return m
  }()
}
