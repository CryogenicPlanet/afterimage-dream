import SceneKit

// State is sampled into the replay. Optional additions preserve older recordings.
extension Effects {
  var powered: Bool { power ?? true }
  var backup: Bool { !powered && emergency == true }
  var covered: Bool { roof ?? true }
  var looping: Bool { self.repeat == true }
  var rainfall: Double { rain ?? 0 }
  var angle: Double { (tilt ?? 0) * .pi / 180 }
  var vertical: Double { gravity * cos(angle) }
  var sideways: Double { gravity * sin(angle) }
  var departure: Int32 {
    cancelled == true ? -1 : held == true ? -2 : 5400 + Int32(delay.rounded()) * 1800
  }
  func risk(from old: Effects) -> (Int32, String) {
    if looping != old.looping { return (32, "The platform changed shape") }
    if angle != old.angle || gravity != old.gravity { return (28, "Gravity shifted") }
    if covered != old.covered { return (22, "The roof changed") }
    if rate != old.rate || speed != old.speed { return (15, "Time or movement distorted") }
    if objects != old.objects {
      return (Int32(min(24, 8 + abs(objects.count - old.objects.count))), "Objects shifted")
    }
    if powered != old.powered { return (rainfall > 0 || snow > 0 ? 3 : 6, "Station power changed") }
    if abs(light - old.light) > 0.6 || sky != old.sky { return (5, "Lighting changed abruptly") }
    if abs(rainfall - old.rainfall) > 0.6 || abs(snow - old.snow) > 0.6 || abs(fog - old.fog) > 0.6
    {
      return (3, "Weather changed abruptly")
    }
    return (0, "Routine change")
  }
  var leakSite: Int? { !covered ? nil : leak == "lockers" ? 0 : leak == "platform" ? 1 : nil }
  var leakDescription: String {
    guard let site = leakSite else { return "" }
    return site == 0
      ? "Water is dripping through a small hole above left luggage and running into the locker vents."
      : "Water drips through a small hole in the roof near the waiting area."
  }
  var conditions: String {
    let sky = rainfall > 0 ? "Rain" : snow > 0 ? "Snow" : "Dry weather"
    let lights =
      powered
      ? (light == 0 ? "The lamps are off." : "The station has power.")
      : "The main lights and board are off. The PA has battery backup."
        + (backup ? " Emergency strips are glowing." : "")
    return sky + (covered ? " outside. The platform is sheltered. " : " on the exposed platform. ")
      + lights + " " + leakDescription
  }
}

// Emit a single triangle mesh for an entire precipitation field. Positions depend
// on simulation time, so replay seeks can render any frame independently.
final class Atmosphere {
  let drip = SCNNode()
  let field = SCNNode(), wet = SCNNode(), strips = SCNNode()
  var count = 0
  private var stamp = [Double]()
  private let water = SCNMaterial()
  func attach(_ w: Station) {
    for _ in 0..<26 {
      w.block(0, 0, 0, 0.016, 0.082, 0.016, 0x8acafa, drip, 0, true)
    }
    for n in [field, wet, strips, drip] { w.scene.rootNode.addChildNode(n) }
    for x in stride(from: -10.0, through: 10, by: 2) {
      w.block(x, 0.024, -2.43, 1.65, 0.015, 0.055, 0xff6134, strips, 0, true)
      w.block(x, 0.024, 7.9, 1.65, 0.015, 0.055, 0xff6134, strips, 0, true)
    }
    for x in [-7.0, 0.0, 7.0] {
      let n = SCNNode()
      let lamp = SCNLight()
      lamp.type = .omni
      lamp.color = color(0xff6237)
      lamp.intensity = 170
      lamp.attenuationEndDistance = 5
      n.light = lamp
      n.position = SCNVector3(x, 0.45, -2.4)
      strips.addChildNode(n)
    }
    // Short broken reflections of the carriage windows on the exposed strip.
    for i in -7...7 where i != 5 {
      for j in 0..<9 {
        let offset = sin(Double(i * 31 + j * 57))
        let glint = w.block(
          Double(i) * 1.53 + offset * 0.19, 0.018, -3.62 + Double(j) * 0.12, 0.57 + offset * 0.33,
          0.003, 0.048, 0xffc487, wet, 0, true)
        glint.opacity = 0.19 - Double(j) * 0.014
      }
      let x = Double(i) * 1.53
      for j in 0..<6 {
        let h = 0.07 + 0.045 * Double((i * i + j * 3) % 6)
        let n = w.block(
          x - 0.49 + Double(j) * 0.19, 2.39 - h / 2, -3.75, 0.012, h, 0.008, 0xb8deff, wet, 0, true)
        n.opacity = 0.55
      }
    }
    let sheet = wet.flattenedClone()
    wet.childNodes.forEach { $0.removeFromParentNode() }
    wet.addChildNode(sheet)
    water.lightingModel = .constant
    water.isDoubleSided = true
    water.writesToDepthBuffer = false
  }
  func render(_ w: Station, _ f: Effects, _ t: Double) {
    if field.parent == nil { attach(w) }
    for (i, n) in w.patches.enumerated() { n.isHidden = f.leakSite == i }
    drip.isHidden = f.leakSite == nil
    if let site = f.leakSite {
      drip.position = site == 0 ? SCNVector3(-5.1, 0, -1.08) : SCNVector3(1, 0, 1.6)
      for (i, n) in drip.childNodes.enumerated() {
        let k = Double(i)
        let phase = (t * 0.88 + k * 0.618).truncatingRemainder(dividingBy: 1)
        n.position = SCNVector3(0.09 * sin(k * 13), 6.05 * (1 - phase * phase), 0.05 * cos(k * 7))
        n.scale.y = 0.5 + phase
      }
    }
    strips.isHidden = !f.backup
    wet.isHidden = f.rainfall == 0
    let key = [t, f.rainfall, f.snow, f.wind, f.vertical, f.covered ? 1.0 : 0.0]
    if stamp == key { return }
    stamp = key
    let rain = f.rainfall > 0
    count = Int(rain ? 1400 * f.rainfall : 440 * f.snow)
    field.isHidden = count == 0
    guard count > 0 else { return }
    var points = [SCNVector3]()
    points.reserveCapacity(count * 3)
    let speed = rain ? 10.5 : 1.1
    for i in 0..<count {
      let k = Double(i)
      let z =
        -3.69 + (k * 0.754877666).truncatingRemainder(dividingBy: 1) * (f.covered ? 1.17 : 12.2)
      let x = -11 + (k * 7.2391).truncatingRemainder(dividingBy: 22)
      let phase = (k * 1.731 + t * speed * (1 + 0.15 * sin(k))).truncatingRemainder(dividingBy: 9)
      let y = f.vertical < 0 ? phase : 9 - phase
      let width = rain ? 0.009 : 0.032
      let h = rain ? 0.29 : 0.059
      let drift = (rain ? 0.026 : 0) + h * f.wind / speed
      let u = x - y * drift / h
      points.append(SCNVector3(u - width, y, z))
      points.append(SCNVector3(u + width, y, z))
      points.append(SCNVector3(u - drift, y + h, z))
    }
    let element = SCNGeometryElement(
      indices: Array(Int32(0)..<Int32(points.count)), primitiveType: .triangles)
    let mesh = SCNGeometry(sources: [SCNGeometrySource(vertices: points)], elements: [element])
    water.diffuse.contents = color(rain ? 0xa7d8ff : 0xffffff)
    water.transparency = rain ? 0.56 : 0.93
    mesh.materials = [water]
    field.geometry = mesh
  }
}
