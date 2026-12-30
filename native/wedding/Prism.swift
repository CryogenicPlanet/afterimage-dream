import Metal
import SceneKit

// World-space stipple: on every face project onto the two dominant axes.
// Filter the lattice back to its mean radiance when it falls below a pixel.
enum Prism {
  // Integrate anisotropic Gaussian light volumes up to the first opaque surface.
  // A sigmoid approximates the Gaussian CDF at each endpoint.
  static let shafts = """
    float3 eye = scn_frame.inverseViewTransform[3].xyz;
    float3 ray = (scn_frame.inverseViewTransform*float4(_surface.position,0.)).xyz;
    float3 haze = float3(0.);
    for (int k=0;k<4;k++) {
      float side = (k%2==0)?-1.:1.;
      float3 origin = float3(side*(k<2?4.7:7.4),3.,k<2?-3.7:4.1);
      float3 q = eye-origin;
      float3 v = ray;
      q.x -= q.y*side*.56;
      v.x -= v.y*side*.56;
      q *= float3(1.15,.34,1.9);
      v *= float3(1.15,.34,1.9);
      float len = max(.0001,length(v));
      v /= len;
      float u = -dot(q,v);
      float3 delta = q+u*v;
      // Saturate the integral in the tails. Large negative arguments can
      // overflow fast half-precision math on distant, grazing fragments.
      float coverage = .5*(tanh(clamp(1.2*(len-u),-5.,5.))+tanh(clamp(1.2*u,-5.,5.)));
      float3 tint = side<0?float3(.045,.32,.52):float3(.67,.081,.028);
      haze += tint * exp(-min(24.,dot(delta,delta))) * coverage * min(3.,length(ray)/len);
    }
    if (all(isfinite(haze))) _output.color.rgb += haze*.32*min(1.,float(scn_frame.ambientLightingColor.b)*3.5);
    """
  static let structure = """
    #pragma body
    float3 wp=(scn_frame.inverseViewTransform*float4(_surface.position,1.0)).xyz;
    float3 wn=abs((scn_frame.inverseViewTransform*float4(_surface.normal,0.0)).xyz);
    float2 plane=wn.y>max(wn.x,wn.z)? wp.xz : (wn.z>wn.x ? wp.xy:wp.zy);
    float2 coord=plane*25.0;
    float2 cell=floor(coord);
    float2 fracCell=fract(coord)-0.5;
    float3 rand3=fract(float3(cell.xyx)*float3(0.1031,0.1030,0.0973));
    rand3+=dot(rand3,rand3.yzx+33.33);
    float grain=fract((rand3.x+rand3.y)*rand3.z);
    float aa=min(0.34,length(fwidth(coord))*0.28);
    float stipple=1.-smoothstep(0.21-aa,0.31+aa,length(fracCell));
    stipple=mix(stipple,0.23,smoothstep(0.48,1.6,length(fwidth(coord))));
    float scan=wp.x*0.71+wp.z*0.23+wp.y*0.32+sin(wp.z*1.24)*0.22;
    float3 hue=0.51+0.49*cos(scan+float3(0.22,2.32,4.42));
    hue=hue*hue*hue;
    hue+=float3(0.19,0.005,0.06);
    float dist=length(_surface.position);
    float fade=1.-smoothstep(12.,38.,dist);
    float beam=pow(0.5+0.5*sin(1.53*wp.x+0.23*wp.z),5.);
    float band=pow(0.5+0.5*cos(wp.z*1.49+0.12*wp.x),8.);
    float floorMask=1.-smoothstep(0.025,0.12,abs(wp.y));
    float brightness=(0.15+0.85*grain)*(0.14+stipple*2.9);
    float3 lit=float3(_output.color.rgb);
    float power=min(1.,float(scn_frame.ambientLightingColor.b)*3.5+0.08);
    float3 energy=hue*brightness*(0.022+0.19*beam+0.085*band);
    float3 path=hue*(0.012+beam*0.34+band*0.09)*(0.38+grain*0.84+stipple*0.72);
    float3 result=lit*float3(0.47,0.41,0.54)+mix(energy,path,floorMask)*power;
    _output.color.rgb=float3(result*fade+float3(0.008,0.002,0.018)*(1.-fade));
    """ + "\n" + shafts
  static let cast = """
    #pragma body
    float3 normal=normalize(float3(_surface.normal));
    float3 view=normalize(-float3(_surface.position));
    float edge=pow(1.-abs(dot(normal,view)),2.2);
    float3 rim=mix(float3(0.02,0.85,1.0),float3(1.4,0.055,0.32),smoothstep(-0.25,0.25,normal.x));
    float3 c=float3(_output.color.rgb);
    _output.color.rgb=float3(c+rim*edge*(0.064+0.32*max(c.r,c.b)));
    """ + "\n" + shafts
  static func camera(_ c: SCNCamera) {
    c.wantsHDR = true
    c.colorGrading.contents = Finish.grade
    c.wantsExposureAdaptation = false
    c.exposureOffset = 0
    c.bloomThreshold = 0.74
    c.bloomIntensity = 1.16
    c.bloomBlurRadius = 14
    c.vignettingIntensity = 0.92
    c.vignettingPower = 1.2
  }
  static func program() -> SCNProgram? {
    guard let device = MTLCreateSystemDefaultDevice(),
      let url = Bundle.main.url(forResource: "Prism", withExtension: "metallib"),
      let lib = try? device.makeLibrary(URL: url)
    else { return nil }
    let pr = SCNProgram()
    pr.library = lib
    pr.vertexFunctionName = "prismVertex"
    pr.fragmentFunctionName = "prismFragment"
    pr.isOpaque = false
    return pr
  }
  static func vault() -> SCNNode {
    let root = SCNNode()
    guard let pr = program() else { return root }
    root.name = "PointField"
    for batch in PointField.build() { root.addChildNode(batch.node(pr)) }
    return root
  }
}

extension PointField.Batch {
  func node(_ program: SCNProgram) -> SCNNode {
    let coords = SCNGeometrySource(
      data: xyz.withUnsafeBytes { Data($0) }, semantic: .vertex, vectorCount: xyz.count,
      usesFloatComponents: true, componentsPerVector: 3, bytesPerComponent: 4, dataOffset: 0,
      dataStride: 16)
    let colors = SCNGeometrySource(
      data: rgba.withUnsafeBytes { Data($0) }, semantic: .color, vectorCount: rgba.count,
      usesFloatComponents: true, componentsPerVector: 4, bytesPerComponent: 4, dataOffset: 0,
      dataStride: 16)
    let el = SCNGeometryElement(
      indices: Array(Int32(0)..<Int32(xyz.count)), primitiveType: .point)
    let g = SCNGeometry(sources: [coords, colors], elements: [el])
    let mat = SCNMaterial()
    mat.program = program
    mat.blendMode = .add
    mat.writesToDepthBuffer = false
    mat.readsFromDepthBuffer = true
    g.materials = [mat]
    let n = SCNNode(geometry: g)
    n.renderingOrder = 20
    return n
  }
}
