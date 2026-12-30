import SceneKit

// Roses, anemones, eucalyptus and fine waxflower. Share the same small
// library of sprays across garlands, dinner tables and the bridal bouquet.
enum Floristry {
  private typealias V = SIMD3<Double>
  private static let variants = (0..<4).map(make)
  static func spray(_ seed: Int, radius: Double = 0.175) -> SCNNode {
    let n = variants[Int(seed.magnitude % 4)].clone()
    let s = radius / 0.175
    n.scale = SCNVector3(s,s,s)
    n.eulerAngles.y = Double(seed) * 2.39
    return n
  }

  private static func make(_ seed: Int) -> SCNNode {
    let green = Surface("Eucalyptus",0x32554b,0.03,0.51,glow:0.09)
    let pale = Surface("Olive tips",0x809664,0.01,0.56,glow:0.11)
    let petals = [0xfff3dd,0xf2ab9e,0xb73752,0xffdbce].map {
      Surface("Silk petal",$0,0,0.59,glow:0.13)
    }
    let pollen = Surface("Pollen",0xe3ad60,0.14,0.44,glow:0.32)
    let up = V(0,1,0)
    let tau = 2 * Double.pi
    var state = UInt32(63+seed)
    func rand() -> Double {
      state = state &* 1664525 &+ 1013904223
      return Double(state>>8) / 16777216
    }
    for i in 0..<32 {
      let a = Double(i) * 2.4
      let f = V(cos(a),0,sin(a))
      let x = V(-f.z,0,f.x)
      let top = f * (0.123 + 0.103 * rand()) + up * (0.134 * rand() - 0.075)
      green.rod([0,-0.076,0],top,0.0017,0.0006,steps:4)
      let phase = rand()
      for j in 0...4 {
        let origin = top * (0.49 + Double(j)*0.12)
        let side = j % 2 == 0 ? x : -x
        let stem = f * 0.024 + side * 0.036 + up * (0.008 + 0.023 * rand())
        let leaf = rand() < 0.72 ? green : pale
        leaf.patch(3,4) { u,v in
          let r = (u-0.5) * sin(v * .pi)
          let curl = up * (0.012*sin(v * .pi) - 0.014*v*v + 0.009*abs(r))
          return origin + stem * v + (f-side+up*(phase-0.5)) * (0.024*r) + curl
        }
      }
    }
    for i in 0..<24 {
      let a = Double(i)*2.4 + 0.32*rand()
      let d = sqrt(Double(i)/24)
      let radial = V(sin(a),0,cos(a))
      let n = simd_normalize(up * (1.15 - d) + radial*d)
      let x = V(cos(a),0,-sin(a))
      let z = simd_cross(n,x)
      let center = radial * (0.141*d) + up * (0.109 - 0.128*d*d + rand()*0.027)
      let size = 0.029 + 0.019 * rand()
      let color = petals[(i*7+seed+(i/3))%4]
      green.rod([0,-0.09,0],center,size*0.048,steps:5)
      for j in 0..<13 {
        let k = Double(j)/12
        let angle = Double(j)*2.4
        let flare = 0.22 + 0.81*k
        let bend = 0.78 - 0.55*k
        color.patch(4,3) { (u: Double, v: Double) -> V in
          let t: Double = u - 0.5
          let az: Double = angle + t * (1.6 + 0.56*v)
          let out: V = x * cos(az) + z * sin(az)
          let r: Double = flare * (0.22 + v*v*0.86 + 0.15*cos(3.14*t)*v)
          let curl: Double = 0.32*v - t*t*0.6
          let h: Double = bend * sin(2.1*v) + curl + k*0.089*sin(11*u)
          return center + out*(r*size) + n*(h*size)
        }
      }
      if i % 2 == 0 {
        pollen.rod(center + n*0.019,center + n*0.033,0.0045,0.0025,steps:6)
      }
    }
    for i in 0..<50 {
      let a = Double(i)*2.4
      let v = V(cos(a),0,sin(a)) * (0.112+0.068*rand()) + up * (0.005+rand()*0.136)
      green.rod(v*0.65,v,0.0012,0.0004,steps:3)
      for k in 0..<4 {
        let t = Double(k)*tau/4
        petals[0].rod(v,v+V(cos(t),0.75,sin(t))*0.008,0.0008,0.0035,steps:4)
      }
    }
    let root = SCNNode()
    for m in [green,pale,pollen]+petals {
      // Thin edges transmit warm backlight; petal cups shade their interiors.
      if m !== pollen {
        m.material.shaderModifiers = [.fragment: """
          #pragma body
          float3 normal = normalize(float3(_surface.normal));
          float through = pow(1.-abs(dot(normal,normalize(-float3(_surface.position)))),2.);
          _output.color.rgb += float3(_surface.diffuse.rgb) * through * float3(.23,.11,.085);
          """]
      }
      m.attach(to:root)
    }
    return root
  }
}
