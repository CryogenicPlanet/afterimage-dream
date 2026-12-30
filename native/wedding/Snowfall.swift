import SceneKit

/// World-space flurries and a thin layer of windblown snow on exposed paving.
/// The point batch depth-tests against the scene, so flakes behind the windows,
/// guests and masonry disappear without turning the effect into a screen overlay.
final class Snowfall {
  private struct Flake {
    var p: SIMD3<Float>
    let phase, size, fall: Float
  }
  private let program = Prism.program()
  private let airborne = SCNNode()
  private let drift = SCNNode(geometry: SCNPlane(width: 47.86, height: 8.72))
  private let frost = SCNMaterial()
  private var flakes = [Flake]()
  private var seed: UInt64 = 69223
  private var time: Float = 0
  private var cover: Float = 0
  private var remainder = 0.0
  private var previousRoof = false
  private static let limit = 5700

  init(_ root: SCNNode) {
    airborne.name = "Terrace snow"
    drift.name = "Settled snow"
    drift.position = SCNVector3(0, 0.015, -12.53)
    drift.eulerAngles.x = -.pi / 2
    drift.renderingOrder = 5
    frost.lightingModel = .lambert
    frost.writesToDepthBuffer = false
    frost.diffuse.contents = NSColor(srgbRed: 0.83, green: 0.89, blue: 1, alpha: 1)
    frost.shaderModifiers = [
      .fragment: """
      #pragma arguments
      float snowDepth;
      float roof;
      #pragma transparent
      #pragma body
      float2 world = (scn_frame.inverseViewTransform * float4(_surface.position,1.)).xz;
      float2 p = world * float2(1.7,4.2);
      float2 bend = sin(p.yx*.7)+sin(p*1.43)*.44;
      float dune = .46+.14*sin(p.x+bend.y)+.13*cos(p.y+bend.x)+.08*cos(dot(p,float2(2.4,1.4)));
      float grit = fract(sin(dot(floor(world*140.),float2(12.989,78.233)))*43758.54);
      float edge = smoothstep(14.7,16.8,-world.y)+smoothstep(22.,23.9,abs(world.x));
      float outside = max(abs(world.x-8.),abs(world.y+12.));
      float exposed = mix(1.,smoothstep(3.2,3.44,outside),roof);
      float density = smoothstep(dune-.19,dune+.19,snowDepth*(.86+.45*edge)+.13*(grit-.5));
      _output.color.rgb = float3(_output.color.rgb)*(.74+.31*grit)+float3(.055,.072,.115);
      _output.color.a = min(1.,snowDepth*8.)*density*exposed*.89;
      """
    ]
    drift.geometry?.materials = [frost]
    root.addChildNode(drift)
    root.addChildNode(airborne)
    reset()
  }
  func reset() {
    flakes.removeAll(keepingCapacity: true)
    airborne.geometry = nil
    drift.isHidden = true
    seed = 69223
    time = 0
    cover = 0
    remainder = 0
    previousRoof = false
    frost.setValue(NSNumber(value: 0.0), forKey: "snowDepth")
    frost.setValue(NSNumber(value: 0.0), forKey: "roof")
  }
  private func random() -> Float {
    seed = seed &* 6_364_136_223_846_793_005 &+ 1
    return Float(seed >> 40) / 16_777_216
  }
  private func spawn(_ fill: Bool) -> Flake {
    let r = random()
    let pos = SIMD3<Float>(
      random() * 47.8 - 23.9, fill ? 0.04 + random() * 8.9 : 8.94, -8.16 - random() * 8.7)
    return Flake(
      p: pos, phase: random() * 6.283, size: 0.006 + 0.024 * r * r,
      fall: 0.59 + random() * 0.56 + 0.33 * r)
  }
  func update(_ dt: Double, _ intensity: Double, _ gravity: Double, _ balcony: Bool) {
    guard let program else { return }
    let count = Int(min(1, max(0, intensity)) * Double(Self.limit))
    let changed = count != flakes.count || balcony != previousRoof
    if count == 0 && flakes.isEmpty && cover == 0 { return }
    remainder += min(0.10, max(0, dt))
    if !changed && remainder < 1.0 / 40 { return }
    let delta = Float(remainder)
    remainder = 0
    time += delta
    previousRoof = balcony
    if count < flakes.count { flakes.removeLast(flakes.count - count) }
    while flakes.count < count { flakes.append(spawn(true)) }
    let fallScale = Float(sqrt(min(4, max(0, gravity))))
    let gust = vows_wind(0, -13, time * 0.53)
    var batch = PointField.Batch()
    batch.xyz.reserveCapacity(count)
    batch.rgba.reserveCapacity(count)
    var impacts = 0
    for i in flakes.indices {
      let f = flakes[i]
      var p = f.p
      let flutter = f.phase + time * 1.86 + p.y * 0.64
      p.x += delta * (0.29 + 0.66 * gust + 0.24 * sin(flutter) + 0.24 * sin(p.z + time))
      p.z += delta * (0.19 * cos(flutter) + 0.17 * cos(time * 0.65 + p.x * 0.5))
      p.y -= delta * fallScale * f.fall
      let covered = balcony && abs(p.x - 8) < 3.22 && abs(p.z + 12) < 3.22
      let hit = p.y < (covered ? 4.11 : 0.032)
      if hit || abs(p.x) > 23.9 || p.z < -16.9 || p.z > -8.15 {
        if hit && !covered { impacts += 1 }
        flakes[i] = spawn(false)
        continue
      }
      flakes[i].p = p
      let warm = max(0, 1 - abs(p.z + 8.2) * 0.42) * max(0, 1 - abs(p.y - 2.1) * 0.43)
      let pulse = 0.57 + 0.22 * sin(flutter * 2.4) + 0.2 * sin(p.x * 0.93 + f.phase)
      let color = SIMD3<Float>(0.69 + warm, 0.81 + warm * 0.25, 1.0 - warm * 0.39) * pulse
      batch.xyz.append(SIMD4(p, 1))
      batch.rgba.append(SIMD4(color, f.size))
      if p.y < 0.18 {
        batch.xyz.append(SIMD4(p.x, 0.023, p.z, 1))
        batch.rgba.append(SIMD4(color * 0.36, f.size * 1.7))
      }
    }
    airborne.geometry = batch.xyz.isEmpty ? nil : batch.node(program).geometry
    airborne.renderingOrder = 20
    // Snow remains after a flurry, and stops collecting at zero gravity.
    cover = min(1, max(0, cover + Float(impacts) / 32000 - (count == 0 ? delta / 32 : 0)))
    drift.isHidden = cover <= 0.001
    frost.setValue(NSNumber(value: cover), forKey: "snowDepth")
    frost.setValue(NSNumber(value: balcony ? Float(1) : Float(0)), forKey: "roof")
  }
}
