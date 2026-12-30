import SceneKit

struct Prop: Codable, Equatable {
  var asset: String
  var x, y, z, scale, rotation: Double
  var color: Int
}
struct Effects: Codable {
  var cars, heat: Bool?
  var leak: String?
  var held, cancelled: Bool?
  var rain, tilt: Double?
  var power, emergency, roof, `repeat`: Bool?
  var snow = 0.0, gravity = 1.0, speed = 1.0, wind = 0.0, sky = 0xffbd83, delay = 0.0, board = "",
    announcement = "", fog = 0.0, light = 1.0, rate = 1.0
  var objects = [Prop]()
}
let catalog =
  try! JSONSerialization.jsonObject(
    with: Data(
      contentsOf: Bundle.main.url(
        forResource: "catalog", withExtension: "json", subdirectory: "assets")!))
  as! [String: [[Any]]]
let assetNames = Array(catalog.keys).sorted() + ["orb", "cube"]
final class Rules {
  let prelude = try! String(
    contentsOf: Bundle.main.url(forResource: "rules", withExtension: "js")!, encoding: .utf8)
  var risk: (Int32, String) = (0, "")
  var observed = ""
  var scripts = [(String, Double)]()
  var fx = Effects()
  var time = 0.0
  func evaluate(_ source: [(String, Double)], _ now: Double, _ player: station_Walker) -> Effects? {
    if source.isEmpty { return Effects() }
    var body = prelude + "\nconst player={x:\(player.x),z:\(player.z)};\n"
    for (js, start) in source {
      body += "applyEdit((t)=>{const station=stationAt(t);\n" + js + "\n},\(now-start));\n"
    }
    body += "JSON.stringify(w)"
    var data = [CChar](repeating: 0, count: 32768)
    guard station_eval(body, &data, 32768) == 1,
      var result = try? JSONDecoder().decode(
        Effects.self, from: Data(bytes: data, count: strlen(data))),
      result.safe,
      result.announcement.count <= 170
    else { return nil }
    if result.rainfall > 0 { result.snow = 0 }
    result.gravity = min(4, max(-4, result.gravity))
    result.wind = max(-8, min(8, result.wind))
    result.speed = max(0.1, min(5, result.speed))
    result.light = max(0, min(3, result.light))
    result.rate = max(0.05, min(4, result.rate))
    result.delay = max(0, min(1440, result.delay))
    result.fog = max(0, min(1, result.fog))
    return result
  }
  func install(_ js: String, _ player: station_Walker) -> Bool {
    guard js.utf8.count <= 4096, !js.isEmpty, !js.utf8.contains(0) else { return false }
    var next = scripts
    if js == "RESET" {
      next = []
    } else if js == "UNDO" {
      if next.isEmpty { return false }
      next.removeLast()
    } else {
      next.append((js, time))
    }
    guard next.count <= 24, let first = evaluate(next, time, player),
      let after = evaluate(next, time + 3, player)
    else { return false }
    let baseline = evaluate(scripts, time + 3, player) ?? fx
    let immediate = first.changes(from: fx)
    let future = after.changes(from: baseline)
    observed = immediate.isEmpty ? future : immediate
    if observed.isEmpty && js != "RESET" && js != "UNDO" { return false }
    if observed.isEmpty { observed = "The platform settles." }

    scripts = next
    fx = first
    return true
  }
  func advance(_ dt: Double, _ player: station_Walker) -> Bool {
    time += dt
    if let value = evaluate(scripts, time, player) {
      fx = value
      return true
    }
    if !scripts.isEmpty { scripts.removeLast() }
    fx = evaluate(scripts, time, player) ?? Effects()
    return false
  }
}
final class Scenery {
  let atmosphere = Atmosphere()
  var props = [SCNNode](), names = [String](), bags = [SCNNode]()
  var oldBoard = "", oldSky = -1
  func make(_ item: Prop, _ world: Station) -> SCNNode {
    let n = SCNNode()
    if let parts = catalog[item.asset] {
      for p in parts {
        let a = p.prefix(6).map { ($0 as! NSNumber).doubleValue }
        let c = Int(p[6] as! String, radix: 16)!
        world.block(a[0], a[1], a[2], a[3], a[4], a[5], c, n, 0.005, item.asset == "lantern")
      }
    } else {
      n.geometry =
        item.asset == "orb"
        ? SCNSphere(radius: 0.5) : SCNBox(width: 1, height: 1, length: 1, chamferRadius: 0.02)
      n.geometry?.materials = [world.material(item.color, true)]
    }
    world.scene.rootNode.addChildNode(n)
    return n
  }
  func update(_ w: Station, _ fx: Effects, _ t: Double, _ dream: station_Dream, _ elevation: Double)
  {
    w.eye.position.y += elevation
    let display =
      fx.cancelled == true
      ? "CANCELLED"
      : fx.held == true
        ? "DELAYED   TIME UNKNOWN"
        : fx.board.isEmpty
          ? (fx.delay > 0 ? "DELAYED   +\(Int(fx.delay)) MIN" : notices[Int(dream.notice)])
          : fx.board
    if oldBoard != display || w.lastNotice != dream.notice {
      w.board.geometry = w.label(display, 4.64, 0.5, 0xfbc26e, 0x14222e)
      oldBoard = display
    }
    let sky = fx.rainfall > 0 && fx.sky == 0xffbd83 ? 0x546778 : fx.sky
    if sky != oldSky {
      oldSky = sky
      w.scene.background.contents = color(sky)
      w.scene.fogColor = color(fx.rainfall > 0 ? 0x697f93 : 0xe99b79)
    }
    w.board.isHidden = !fx.powered
    w.canopy.isHidden = !fx.covered
    w.ends.isHidden = fx.looping
    w.neighbors.isHidden = !fx.looping
    for n in w.lamps { n.isHidden = !fx.powered || fx.light == 0 }
    w.fill.intensity = (fx.powered ? 620 : 165) * fx.light
    w.sun.intensity = (fx.powered ? 1040 : 205) * fx.light * (1 - 0.65 * fx.rainfall)
    w.fill.color = color(fx.rainfall > 0 ? 0xadc9ef : 0xdee2ff)
    w.eye.eulerAngles.z = -fx.angle
    atmosphere.render(w, fx, t)
    if fx.fog > 0 {
      w.scene.fogStartDistance = 1
      w.scene.fogEndDistance = 36 - 31 * fx.fog
    }
    if bags.isEmpty {
      for i in 0..<4 {
        bags.append(make(Prop(asset: "case", x: 0, y: 0, z: 0, scale: 1, rotation: 0, color: 0), w))
        bags[i].position = SCNVector3([1.4, 2.3, -8.9, 5.4][i], 0.25, -1)
      }
    }
    for (i, n) in bags.enumerated() {
      n.position.y = 0.25 + elevation
      n.eulerAngles.z = elevation * 0.64 * Double(i + 1)
    }
    while props.count > fx.objects.count {
      props.removeLast().removeFromParentNode()
      names.removeLast()
    }
    for (i, item) in fx.objects.enumerated() {
      let name = item.asset + String(item.color)
      if i >= props.count {
        props.append(make(item, w))
        names.append(name)
      } else if names[i] != name {
        props[i].removeFromParentNode()
        props[i] = make(item, w)
        names[i] = name
      }
      let n = props[i]
      n.position = SCNVector3(item.x, item.y, item.z)
      n.scale = SCNVector3(item.scale, item.scale, item.scale)
      n.eulerAngles.y = item.rotation
    }

  }
}

extension Effects {
  var safe: Bool {
    ["", "lockers", "platform"].contains(leak ?? "") && (0...1).contains(rainfall)
      && abs(tilt ?? 0) <= 3600 && (0...1).contains(snow)
      && (0...1440).contains(delay) && (0...1).contains(fog)
      && (0...3).contains(light) && (0...0xffffff).contains(sky) && board.count <= 46
      && objects.count <= 100
      && objects.allSatisfy {
        assetNames.contains($0.asset) && abs($0.x) <= 100 && abs($0.z) <= 100 && abs($0.y) <= 100
          && $0.scale > 0 && $0.scale <= 30 && abs($0.rotation) < 1e7
          && (0...0xffffff).contains($0.color)
      }
  }
  func changes(from old: Effects) -> String {
    var items = [String]()
    if carsAvailable != old.carsAvailable {
      items.append(
        carsAvailable
          ? "Cars are available at the taxi rank again." : "The taxi rank reads NO CARS LEFT.")
    }
    if heated != old.heated {
      items.append(
        heated ? "The heaters start up." : "The heaters stop. The platform is getting cold.")
    }
    if leakSite != old.leakSite {
      items.append(leakSite == nil ? "The ceiling stops dripping." : leakDescription)
    }
    if powered != old.powered || backup != old.backup || covered != old.covered
      || rainfall != old.rainfall
    {
      items.append(conditions)
    }
    if looping != old.looping {
      items.append(
        looping ? "The platform repeats in both directions." : "The platform ends return.")
    }
    if angle != old.angle {
      items.append(
        vertical < -0.95
          ? "The stranger and luggage rise to the ceiling."
          : "The stranger tilts as gravity turns sideways.")
    }
    if departure != old.departure {
      if held == true {
        items.append("The train is delayed until further notice.")
      } else if cancelled == true {
        items.append("The train is cancelled.")
      } else if delay > 0 {
        items.append("The train delay is now \(Int(delay)) minutes.")
      } else {
        items.append("Service resumes on schedule.")
      }
    }
    if powered && !board.isEmpty && board != old.board {
      items.append("The departure board reads ‘\(board)’.")
    }
    if announcement != old.announcement && !announcement.isEmpty {
      items.append((powered ? "Station PA" : "Battery PA") + ": ‘\(announcement)’.")
    }
    if snow != old.snow && rainfall == 0 {
      items.append(snow > old.snow ? "Snow starts to fall." : "Snowfall eases.")
    }
    if fog != old.fog {
      items.append(fog > old.fog ? "Haze spreads across the platform." : "The air clears.")
    }
    if light != old.light {
      items.append(light < old.light ? "The lights dim." : "The lights brighten.")
    }
    if sky != old.sky { items.append("The sky changes color.") }
    if gravity != old.gravity {
      items.append(
        gravity < 0 ? "The stranger and luggage rise toward the roof." : "Gravity shifts.")
    }
    if wind != old.wind { items.append("The wind changes.") }
    if rate != old.rate || speed != old.speed { items.append("Movement changes speed.") }
    if objects != old.objects {
      let assets = Set(objects.map { $0.asset }).sorted().joined(separator: ", ")
      items.append(
        objects.isEmpty ? "Objects disappear." : "Objects shift on the platform: " + assets + ".")
    }
    return items.joined(separator: " ")
  }
}
