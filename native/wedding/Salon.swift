import SceneKit

// A velvet valance spanning an opening with silk tails tied back on the
// outside of each clear jamb. The folds are part of the geometry.
enum Salon {
  typealias V = SIMD3<Double>
  static let tau = Double.pi*2
  static func drapery(width: Double, height h: Double, sides: Bool = true) -> SCNNode {
    let cloth = Surface("Claret velvet",0x782037,0.02,0.67)
    let lining = Surface("Gold piping",0xdb9b4d,0.63,0.31,glow:0.12)
    let fringe = Surface("Silk tassels",0xd28346,0.4,0.42,glow:0.12)
    let w = width * 0.5
    cloth.material.shaderModifiers = [.fragment: """
      #pragma body
      float3 N = normalize(float3(_surface.normal));
      float3 V = normalize(-float3(_surface.position));
      float edge = pow(1.-abs(dot(N,V)),2.);
      float warp = pow(max(0.,dot(N,normalize(V+float3(-.48,.83,.28)))),6.);
      float3 p = (scn_frame.inverseViewTransform*float4(_surface.position,1.)).xyz;
      float light = clamp(float(scn_frame.ambientLightingColor.b)*4.,.02,1.);
      float up = exp(-abs(p.y-1.)*0.75);
      float3 bounce = float3(.55,.12,.038)*up*max(0.,dot(abs(N),float3(.65,.25,.16)));
      _output.color.rgb = _output.color.rgb*.77 + light*(bounce + float3(.37,.065,.048)*(.06+edge*.55+warp*.63));
      """]
    for side in [-1.0,1] {
      func swag(_ u: Double, _ v: Double) -> V {
        let a = u*Double.pi
        let depth = sin(a)
        let scallop = 0.12 + 0.106*w + 0.19*depth
        let y = h - v * (0.21+scallop*depth) - u * 0.14
        let z = (0.064+0.06*depth)*sin(5*tau*v + 1.9*u) + 0.21*depth
        return V(side*(u*(w+0.24)-0.125),y,z)
      }
      cloth.patch(69,42,swag)
      for j in 0..<54 {
        let a = swag(Double(j)/54,1)
        lining.rod(a,swag(Double(j+1)/54,1),0.011)
        fringe.rod(a,a-V(0,0.045+0.03*abs(sin(Double(j)*1.22)),0),0.006,0.003,steps:4)
      }
      guard sides else { continue }
      func fall(_ u: Double, _ v: Double) -> V {
        let waist = 1-exp(-pow((v-0.314)*9.5,2))
        let release = pow(v,3.2)
        let reach = 0.21 + 0.29*waist+release*w*0.72
        let fold = 7.1*tau*u + 0.43*sin(21*u+v*4) + 1.2*release
        let x = w+0.23-u*reach+0.17*sin(Double.pi*v)
        let y = 0.036+v*h+0.033*cos(fold*0.6)
        let z = 0.155 + 0.21*release+(0.036+0.067*waist)*cos(fold)+0.12*sin(u*Double.pi)
        return V(side*x,y,z)
      }
      cloth.patch(104,49,fall)
      for j in 0..<46 {
        lining.rod(fall(1,Double(j)/46),fall(1,Double(j+1)/46),0.011,steps:6)
      }
      let c = V(side*(w+0.26),h*0.314,0.17)
      for j in 0...2 {
        for k in 0..<28 {
          func tie(_ t: Double) -> V {
            c + V(cos(t)*0.205,0.017*Double(j)+0.047*sin(t),sin(t)*0.176)
          }
          lining.rod(tie(tau*Double(k)/28),tie(tau*Double(k+1)/28),0.012,steps:5)
        }
      }
      for k in 0..<2 {
        let end = c+V(-side*0.045*Double(k),-0.29-Double(k)*0.105,0.206)
        lining.rod(c+V(0,0,0.181),end,0.009)
        fringe.rod(end,end-V(0,0.152,0),0.016,0.041,steps:16)
        lining.oval(end,[0.029,0.038,0.029])
      }
    }
    let n = SCNNode()
    for s in [cloth,lining,fringe] { s.attach(to:n) }
    return n
  }

  static func frenchDoors() -> SCNNode {
    let n = SCNNode()
    let gilding = Surface("Portal leaf",0xeebb84,0.72,0.24,glow:0.16)
    let lacquer = Surface("Midnight lacquer",0x352130,0.17,0.33)
    let glass = Surface("Lunar glass",0x795176,0.41,0.14,glow:0.11)
    glass.material.transparency = 0.54
    glass.material.writesToDepthBuffer = false
    for side in [-1.0,1] {
      let x = side*3.18
      for dx in [-0.57,0,0.57] {
        lacquer.block([x+dx,2.31,0],[0.074,4.62,0.085])
        gilding.block([x+dx,2.31,0.049],[0.018,4.62,0.021])
      }
      for k in 0...5 {
        let y = 0.64+Double(k)*0.77
        lacquer.block([x,y,0],[1.16,0.043,0.081])
        gilding.block([x,y,0.047],[1.16,0.009,0.016])
      }
      lacquer.block([x,0.32,0],[1.124,0.64,0.08])
      glass.block([x,2.53,0],[1.12,3.82,0.008])
    }
    for j in 0...42 {
      let a = Double(j)*Double.pi/42
      let v = V(3.8*cos(a),4.46+1.56*sin(a),0)
      gilding.rod([0,4.46,0],v,0.011,steps:5)
    }
    for r in [0.29,0.45,0.87,0.96,1.0] {
      func arc(_ i:Int) -> V {
        let a = Double(i)*Double.pi/86
        return V(r*3.8*cos(a),4.46+r*1.56*sin(a),0)
      }
      for i in 0..<86 { gilding.rod(arc(i),arc(i+1), r == 1 ? 0.046 : 0.021,steps:6) }
    }
    lacquer.block([0,4.46,0],[7.74,0.15,0.17])
    gilding.block([0,4.48,0.1],[7.74,0.025,0.035])
    for s in [lacquer,gilding,glass] { s.attach(to:n) }
    return n
  }

  static func petals(_ seed: UInt32) -> SCNNode {
    var state = seed
    func rand() -> Double {
      state = state &* 1664525 &+ 1013904223
      return Double(state>>8)/16777216
    }
    let root = SCNNode()
    let colors = [0xfde2bf,0xedb2a1,0x973340,0xa63849,0xfff4dc]
    for color in colors {
      let cloth = Surface("Rose petals",color,0.012,0.65,glow:0.19)
      for _ in 0..<165 {
        let z = -7.7 + 16.25*rand()
        let bank = rand()
        let x = (rand() < 0.5 ? -1.0:1.0)*(2.12 + 0.17*cos(z*2.33) - 1.9*pow(bank,6)+0.22*rand())
        let angle = rand()*tau
        let w = 0.012+rand()*0.018
        let axis = V(cos(angle),0,sin(angle))
        let across = V(-sin(angle),0,cos(angle))
        let at = V(x,0.026,z)
        cloth.patch(3,3) { u,v in
          let t = (u-0.5)*1.6
          let d = sqrt(0.02+v)
          return at + across*(w*d*t) + axis*(w*1.7*v) + V(0,w*0.44*(t*t+v*v),0)
        }
      }
      cloth.attach(to:root)
    }
    return root
  }
}
