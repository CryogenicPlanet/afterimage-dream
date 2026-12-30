import SceneKit

enum HandProps {
  enum Item: CaseIterable { case bouquet, flute, camera, key, tickets, photo, recorder }
  private static var masters = [Item:SCNNode]()
  static func make(_ item: Item) -> SCNNode {
    if let node = masters[item] { return node.clone() }
    let n = SCNNode()
    let black = Surface("Leather",0x171626,0.08,0.44)
    let edge = Surface("Nickel",0xb3b0ae,0.78,0.2,glow:0.13)
    let brass = Surface("Gold",0xf2b554,0.68,0.22,glow:0.32)
    let white = Surface("Ivory",0xfff6e6,0,0.58,glow:0.18)
    let light = Surface("Signal",0xfe4d22,0,0.24,glow:3.2)
    switch item {
    case .bouquet:
      let flowers = Floristry.spray(0,radius:0.16)
      flowers.eulerAngles.x = 0.89
      flowers.position = SCNVector3(0,0.08,0.035)
      n.addChildNode(flowers)
      white.lathe(.zero,[(-0.12,0.015),(-0.105,0.018),(0.07,0.021),(0.106,0.04)])
      for s in [-1.0,1] {
        white.patch(3,15) { u,v in
          SIMD3(s*(0.007+0.039*v+0.015*sin(v*6))+(u-0.5)*0.021,0.04-0.234*v,0.018+0.016*sin(8*v-u*2))
        }
      }
    case .flute:
      let crystal = Surface("Cut crystal",0xf8f2e9,0.13,0.055,glow:0.1)
      crystal.lathe(.zero,[(-0.071,0.001),(-0.071,0.035),(-0.068,0.034),(-0.064,0.012),(-0.061,0.003),
                           (0.015,0.003),(0.027,0.006),(0.041,0.019),(0.071,0.027),(0.126,0.022),(0.13,0.023)])
      crystal.material.transparency = 0.46
      crystal.material.writesToDepthBuffer = false
      crystal.material.shaderModifiers = [.fragment:"""
        #pragma transparent
        #pragma body
        float r = 1.-abs(dot(normalize(float3(_surface.normal)),normalize(float3(_surface.position))));
        _output.color.rgb += float3(1.,.92,.75)*(.2+pow(r,3.)*1.85);
        _output.color.a = .24+.66*r;
        """]
      crystal.attach(to:n)
      brass.lathe(.zero,[(0.034,0.009),(0.045,0.02),(0.069,0.025),(0.094,0.023),(0.094,0.001)])
      edge.lathe(.zero,[(0.128,0.022),(0.13,0.023),(0.131,0.022)])
    case .camera:
      black.block(.zero,[0.145,0.091,0.064])
      black.block([0.059,0,0.029],[0.031,0.082,0.039])
      edge.block([0,0.043,0],[0.144,0.009,0.061])
      black.block([0,0.054,-0.011],[0.057,0.023,0.04])
      white.block([0,0.065,0.012],[0.048,0.021,0.014])
      black.rod([0,0,0.025],[0,0,0.123],0.038,0.044,steps:28)
      for k in 0...9 {
        let z = 0.054+Double(k)*0.006
        edge.rod([0,0,z],[0,0,z+0.001],0.041+Double(k)*0.0004,steps:26)
      }
      let lens = Surface("Lens",0x293657,0.81,0.09,glow:0.18)
      lens.oval([0,0,0.119],[0.041,0.041,0.009])
      lens.attach(to:n)
      light.block([-0.055,0.026,0.034],[0.008,0.004,0.004])
    case .key:
      for j in 0..<24 {
        func p(_ i:Int) -> SIMD3<Double> {
          let a = Double(i)*Double.pi/12
          return [cos(a)*0.025, sin(a)*0.025,0]
        }
        brass.rod(p(j),p(j+1),0.003)
      }
      brass.block([0,-0.065,0],[0.012,0.084,0.008])
      for y in [-0.077,-0.096] { brass.block([0.009,y,0],[0.016,0.011,0.008]) }
      white.block([-0.027,-0.052,-0.008],[0.038,0.092,0.005],rotation:0.33)
    case .tickets, .photo:
      white.block(.zero,[0.139,0.093,0.004])
      if item == .photo {
        black.block([0,0,-0.0021],[0.124,0.078,0.001])
        edge.oval([-0.01,0.008,-0.004],[0.014,0.023,0.001])
      } else {
        for y in [-0.026,-0.014,0.006,0.026] {
          black.block([0,y,0.002],[0.105,0.002,0.001])
        }
      }
    case .recorder:
      black.block(.zero,[0.064,0.12,0.026])
      for i in 0..<6 {
        edge.block([0,0.018+Double(i)*0.006,0.014],[0.048,0.002,0.001])
      }
      light.block([0,-0.018,0.014],[0.012,0.012,0.004])
    }
    for piece in [black,edge,brass,white,light] { piece.attach(to:n) }
    masters[item] = n
    return n.clone()
  }
}
