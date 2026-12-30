import SceneKit

extension Cloth {
  static func veil(_ body:SCNNode) {
    let tulle=Surface("Chantilly tulle",0xfff3e3,0,0.31)
    let beads=Surface("Seed pearls",0xffeed6,0.12,0.21,glow:0.24)
    for layer in 0...1 {
      let length=layer==0 ? 1.32 : 0.68
      func drape(_ u:Double,_ v:Double) -> SIMD3<Double> {
        let s=u*2-1
        let w=0.069+0.17*(1-exp(-v*6))+0.11*v
        let ripple=sin(61*u+sin(v*3)*2)+0.37*sin(107*u-v*4)
        let x=s*w+(0.004+0.01*v)*sin(23*u+v*5)
        let y=1.696-v*length*(1-0.18*pow(abs(s),5))-s*s*0.039
        let z = -0.031-0.16*(1-exp(-6*v))-0.18*v*v-Double(layer)*0.042+0.102*s*s+ripple*(0.008+0.018*v)
        return [x,y,z]
      }
      tulle.patch(110,24) { u,v in drape(u,v) }
      for j in 0...70 {
        let u=Double(j)/70
        beads.oval(drape(u,1),[0.0025,0.0026,0.0025])
        if layer==0 && j % 2 == 0 {
          beads.oval(drape(u,0),[0.0045,0.0045,0.0045])
        }
      }
    }
    tulle.material.transparency=0.24
    tulle.material.writesToDepthBuffer=false
    tulle.material.shaderModifiers=[.fragment:"""
      #pragma transparent
      #pragma body
      float3 p=(scn_frame.inverseViewTransform*float4(_surface.position,1.)).xyz;
      float3 n=normalize(float3(_surface.normal));
      float3 v=normalize(-float3(_surface.position));
      float2 id=floor(float2(p.x*.76+p.z*.65,p.y)*334.);
      float sparkle=fract(52.982*fract(dot(id,float2(.06711,.0058388))));
      float edge=pow(1.-abs(dot(n,v)),2.);
      float3 glint=.53+.47*cos(22.*p.y+5.*n.x+float3(0.,2.1,4.2));
      _output.color.rgb=float3(.42,.36,.34)+glint*edge*.75+smoothstep(.979,.998,sparkle)*3.1;
      _output.color.a=.16+.2*edge+smoothstep(.975,.998,sparkle)*.55;
      """]
    tulle.attach(to:body)
    body.childNodes.last?.renderingOrder=6
    beads.attach(to:body)
  }
}
