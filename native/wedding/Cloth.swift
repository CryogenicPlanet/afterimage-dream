import SceneKit

enum Cloth {
  private static var textures=[String:NSImage]()
  private static func texture(_ source:String) -> NSImage {
    if let old=textures[source] { return old }
    let image=NSImage(contentsOf:Anatomy.folder.appendingPathComponent(source))!
    textures[source]=image
    return image
  }
  static func material(_ part:Anatomy.Part,_ id:Int) -> SCNMaterial {
    let m=SCNMaterial()
    m.name=part.kind
    m.lightingModel = .physicallyBased
    m.roughness.contents=0.65
    m.diffuse.mipFilter = .linear
    m.diffuse.maxAnisotropy=4
    if !part.albedo.isEmpty { m.diffuse.contents=texture(part.albedo) }
    if let n=part.normal {
      m.normal.contents=texture(n)
      m.normal.intensity=0.68
      m.normal.mipFilter = .linear
    }
    var fragment=Prism.cast
    switch part.kind {
    case "skin":
      m.roughness.contents=0.58
      fragment += """
        
        float3 tissue=float3(_surface.diffuse.rgb);
        float3 wrapped=tissue*float3(.23,.15,.135);
        float strength=saturate(float(scn_frame.ambientLightingColor.b)*5.);
        _output.color.rgb+=wrapped*(.55+.45*max(normal.y,0.))*strength;
        _output.color.rgb+=float3(.135,.025,.013)*edge*strength;
        """
    case "eye":
      m.roughness.contents=0.26
    case "hair","brow","lash":
      m.roughness.contents=0.55
      m.isDoubleSided=true
      m.transparencyMode = .aOne
      m.blendMode = .replace
      if part.kind=="hair" {
        let tone = [0x522a16,0x51322a,0x2c1a21,0x2c2022,0x9c552f,0x241920,0x462d29,0x3a272b,
                    0x342326,0xa99d8c,0x2f1e22,0x211a22,0x9e663e,0x271924,0x76512f,0x653d2b][id%16]
        m.multiply.contents=rgb(tone)
        m.multiply.intensity=0.76
      }
      fragment += """
        
        if (_surface.diffuse.a < .33) discard_fragment();
        _output.color.a = 1.;
        _output.color.rgb += float3(.074,.041,.019)*pow(1.-abs(normal.x),6.)*smoothstep(.0,.8,normal.y);
        """
    case "bridal","dress":
      m.isDoubleSided=true
      if part.kind=="bridal" {
        m.diffuse.contents=rgb(0xf2e5d2)
        m.roughness.contents=0.29
      } else {
        m.roughness.contents=0.44
        m.multiply.contents=rgb([0xb47184,0x5facab,0x846699,0xd09759,0x7d96c5][id/2%5])
      }
      fragment += """

        float3 lamp=normalize(float3(-.47,.77,.42));
        float3 wo=normalize(lamp+view);
        float lobe=pow(saturate(dot(normal,wo)),32.);
        float silkEdge=pow(1.-abs(dot(normal,view)),3.);
        float3 baseColor=float3(_surface.diffuse.rgb);
        float sunlit=saturate(float(scn_frame.ambientLightingColor.b)*5.);
        _output.color.rgb+=sunlit*sqrt(baseColor)*(.17*silkEdge+.28*lobe);
        """
    case "shoe": m.roughness.contents=0.31
    default:
      m.roughness.contents=0.59
      if id==2 { m.multiply.contents=rgb(0x4d685f) }
      if id==11 || id==15 { m.multiply.contents=rgb(id==11 ? 0xc7796d : 0x78a781) }
      fragment += """

        float3 tint=float3(_surface.diffuse.rgb);
        _output.color.rgb+=sqrt(tint)*(.043+.085*edge)*saturate(float(scn_frame.ambientLightingColor.b)*5.);
        """
    }
    m.shaderModifiers=[.fragment:fragment]
    return m
  }
}
