import SceneKit

struct FireSite: Codable, Equatable {
  var x: Double, z: Double, y: Double
  var valid: Bool { abs(x) < 24 && abs(z) < 17 && (0...5).contains(y) }
  var point: Point { Point(x, z) }
}

final class Ignition {
  let flames = Flames()
  var surfaces = [FuelSurface]()
  var stands = [CandleStand]()
  private var fixedCount = 0
  private var remainder = 0.0, clock = 0.0
  private(set) var age = 0.0
  private(set) var site: FireSite?
  private(set) var hot = [FireSite]()
  private(set) var hazards = Set<Int>()
  private(set) var material = ""
  var burning: Bool { site != nil }
  var falling: Bool { stands.contains { !$0.upright && $0.pieces.isEmpty } }
  var burnedArea: Double {
    Double(surfaces.reduce(0) { $0 + $1.cells.filter { $0.fuel < 1 }.count }) * FuelSurface.pitch
      * FuelSurface.pitch
  }
  func reset() {
    if fixedCount == 0 { fixedCount = surfaces.count }
    surfaces.removeLast(surfaces.count - fixedCount)
    for surface in surfaces { surface.reset() }
    for stand in stands { stand.remove() }
    stands = []
    remainder = 0
    clock = 0
    refresh()
  }
  func extinguish() {
    for stand in stands { stand.snuff() }
    for surface in surfaces { surface.quench() }
    refresh()
  }
  func light(_ target: FireSite) -> Bool {
    if let patch = surfaces.first(where: {
      abs(target.y - $0.center.y) < 0.12 && $0.index(target.point) != nil
    }) {
      guard patch.heat(at: target.point, energy: 1.5) else { return false }
    } else {
      // Explicit dream fire suspended over inert scenery has only its own fuel.
      surfaces.removeAll { $0.name == "dream flame" && !$0.active }
      guard surfaces.count - fixedCount < 12 else { return false }
      let patch = FuelSurface("dream flame", target, width: 0.625, depth: 0.625, round: true)
      patch.heat(at: target.point, energy: 1.5)
      surfaces.append(patch)
    }
    refresh()
    return true
  }
  func soak(_ p: Point, _ radius: Double) -> Bool {
    let touched = surfaces.filter { s in
      s.cells.indices.contains {
        distance(s.position($0), p) < radius && s.index(s.position($0)) != nil
      }
    }
    guard !touched.isEmpty else { return false }
    for surface in touched { surface.quench(around: p, radius: radius) }
    refresh()
    return true
  }
  func refresh() {
    hot.removeAll(keepingCapacity: true)
    hazards.removeAll(keepingCapacity: true)
    var strongest: Float = 0
    var peak: FireSite?
    var visible = [FuelSurface]()
    for surface in surfaces {
      var marked = false
      for (i, c) in surface.cells.enumerated() {
        if c.fuel < 1 || c.moisture > 0 || c.heat > 0 { marked = true }
        let power = c.power
        guard power > 0 else { continue }
        let q = surface.position(i)
        let point = FireSite(x: q.x, z: q.y, y: surface.center.y)
        hot.append(point)
        if power > strongest {
          peak = point
          strongest = power
          material = surface.name
        }
        let col = Int((q.x * 2).rounded()) + 48
        let row = Int((q.y * 2).rounded()) + 34
        for x in -1...1 { for z in -1...1 { hazards.insert((row + z) * 97 + col + x) } }
      }
      if marked { visible.append(surface) }
    }
    // Keep the main light on a live cell near the previous one.
    if let old = site, let current = hot.first(where: { distance(old.point, $0.point) < 0.01 }) {
      peak = current
    }
    site = peak
    if !burning { age = 0 }
    flames.draw(visible)
  }
  func advance(_ dt: Double) {
    for stand in stands where !stand.upright { stand.advance(dt, surfaces: surfaces) }
    if burning { age += dt }
    clock += dt
    remainder += dt
    while remainder >= 0.05 {
      remainder -= 0.05
      guard surfaces.contains(where: { $0.active }) else { continue }
      for surface in surfaces where surface.active {
        let c = surface.center
        surface.step(wind: 0.32 * vows_wind(Float(c.x), Float(c.z), Float(clock)))
      }
      refresh()
    }
  }
}

extension Game {
  func tipStand(near target: Point, toward direction: Point? = nil) -> Bool {
    let stands = hall.ignition.stands.filter { $0.upright }
    guard let stand = stands.min(by: { distance($0.origin, target) < distance($1.origin, target) }),
      stand.release(mood.gravity, toward: direction ?? Point(stand.origin.x < 0 ? 1 : -1, 0))
    else { return false }
    replan()
    return true
  }
  // Running into a fixture and an Architect shove release the same rig.
  func bumpStand(_ dt: Double) {
    let speed = simd_length(velocity)
    guard speed > 4, feet < 0.85 else { return }
    let aim = velocity / speed
    for stand in hall.ignition.stands where stand.upright {
      let v = stand.origin - p
      let along = simd_dot(aim, v)
      guard along > 0 && along <= 0.5 + speed * dt, simd_length(v - aim * along) < 0.36 else {
        continue
      }
      if tipStand(near: stand.origin, toward: aim) {
        record("Collision", "You knocked over a candelabra.")
        velocity *= 0.45
      }
      return
    }
  }
  func standFits(_ q: Point) -> Bool {
    func inside(_ v: Point) -> Bool { abs(v.x - q.x) < 0.48 && abs(v.y - q.y) < 0.48 }
    return !inside(p) && !people.contains(where: { inside($0.pos) })
  }
  func restoreStands() -> Bool {
    var changed = false
    let fire = hall.ignition
    for (i, stand) in fire.stands.enumerated() where !stand.upright {
      let q = stand.origin
      guard hall.clear(q.x, q.y), standFits(q),
        let parent = stand.node.parent, let fresh = Assets.spawn("candelabra")
      else { continue }
      stand.remove()
      fresh.position = SCNVector3(q.x, 0, q.y)
      parent.addChildNode(fresh)
      fire.stands[i] = CandleStand(fresh, summoned: stand.summoned)
      changed = true
    }
    if changed { replan() }
    return changed
  }
  func replan() {
    routes = Routes(hall, avoiding: hall.ignition.burning && pursuit.hunters.isEmpty ? p : nil)
    for guest in people where !guest.route.isEmpty || guest.escape != nil {
      guest.route = routes.path(guest.pos, guest.escape ?? guest.destination)
    }
  }
  func fireResponse() {
    let fire = hall.ignition
    nextHeatRoute = elapsed + 0.75
    if !fire.burning { for person in people { person.escape = nil } }
    mood.fire = fire.burning
    mood.fireSite = fire.site
    replan()
    if fire.burning {
      if let run = director.current { hold(run, "Guests are evacuating.") }
      // Each guest gets a separate safe spot. Projection pursuit takes priority.
      for i in people.indices where pursuit.hunters[i] == nil {
        let q = Point(Double(i % 10) * 1.2 - 5.4, -10.3 - Double(i / 10) * 1.6)
        let person = people[i]
        person.epoch += 1
        person.escape = q
        person.route = routes.path(person.pos, q)
        person.next = elapsed + 12
        person.follow = nil
        person.activity = "Evacuating to the garden"
        person.dancing = false
      }
    }
  }
  func advanceFire(_ dt: Double) {
    let fire = hall.ignition
    let wasBurning = fire.burning
    fire.advance(dt)
    if wasBurning != fire.burning {
      fireResponse()
      let event =
        fire.burning
        ? "The \(fire.material) catches fire. Guests head for the garden."
        : "The last flames die out."
      record("World", event)
      say(event)
      for i in Set([0, Int(r.partner)]) { people[i].pendingObservation = event }
      signal(event)
    } else if fire.burning && elapsed >= nextHeatRoute
      && (routes.danger != fire.hazards
        || (routes.avoid.map { distance($0, p) > 0.75 || !pursuit.hunters.isEmpty } ?? false))
    {
      nextHeatRoute = elapsed + 0.75
      replan()
    }
    mood.fireSite = fire.site
    hall.air.advance(dt, fire.hot.randomElement())
  }
}
