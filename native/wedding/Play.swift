import AppKit
import SceneKit

extension Game {
  func record(_ speaker: String, _ message: String) {
    let t = Int(elapsed)
    let row = String(format: "**%02d:%02d · %@**  \n%@\n\n", t / 60, t % 60, speaker, message)
    try? transcript?.write(contentsOf: Data(row.utf8))
  }
  func logFrame() {
    guard elapsed - lastSample >= 0.15 else { return }
    lastSample = elapsed
    let state: [String: Any] = [
      "hits": pursuit.hits, "hunters": Array(pursuit.hunters.keys), "gravity": mood.gravity,
      "feetY": feet, "verticalSpeed": verticalSpeed,
      "burning": hall.ignition.burning,
      "burnedSquareMetres": hall.ignition.burnedArea, "burningCells": hall.ignition.hot.count,
      "fallen": hall.ignition.stands.filter { !$0.upright }.map {
        [$0.node.position.x, $0.node.position.y, $0.node.position.z, Double($0.pieces.count)]
      },
      "firePosition": hall.ignition.site.map { [$0.x, $0.y, $0.z] } ?? [],
      "time": elapsed, "player": [p.x, p.y, yaw, pitch], "phase": director.current.flatMap { run in dream.mission.schedule.cues.firstIndex { $0.id == run.cue.id }.map { $0 + 1 } } ?? 0,
      "occasion": director.current?.cue.id ?? "", "progress": director.current?.state.rawValue ?? "idle",
      "performanceTime": director.current?.clock ?? 0, "situation": situationTitle,
      "actions": people.prefix(8).map { $0.activity }, "tension": r.tension,
      "distrust": people.prefix(8).map { $0.anxiety },
      "guests": people.map { [$0.pos.x, $0.pos.y, $0.yaw] },
      "looseObjects": physics.positions, "cuts": mood.cuts.count,
      "weather": [mood.snow, mood.dark, mood.fire, mood.balcony],
      "subtitle": speech.isHidden ? "" : speech.stringValue,
    ]
    if let data = try? JSONSerialization.data(withJSONObject: state) {
      try? frames?.write(contentsOf: data + Data([10]))
    }
  }
  func journal() {
    let base = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(
      checking ? ".cache/vowChecks" : "Library/Application Support/After the Vows/Runs")
    let f = DateFormatter()
    f.dateFormat = "yyyy-MM-dd HH.mm.ss"
    let dir = base.appendingPathComponent(
      f.string(from: Date()) + " " + UUID().uuidString.prefix(5))
    do {
      try FileManager.default.createDirectory(
        at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
      func create(_ name: String) throws -> FileHandle {
        let url = dir.appendingPathComponent(name)
        FileManager.default.createFile(
          atPath: url.path, contents: nil, attributes: [.posixPermissions: 0o600])
        return try FileHandle(forWritingTo: url)
      }
      transcript = try create("Transcript.md")
      frames = try create("Gameplay.jsonl")
      record("Arrival", dream.mission.title + " · Seed " + String(dream.seed))
      let encoder = JSONEncoder()
      encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
      try encoder.encode(dream).write(
        to: dir.appendingPathComponent("Dream.json"), options: .atomic)
    } catch { say("Recording unavailable") }
  }
  func go(_ i: Int, _ target: Point, _ activity: String, _ duration: Double = 18) {
    let a = people[i]
    a.epoch += 1
    a.escape = nil
    a.route = routes.path(a.pos, target)
    a.next = elapsed + duration
    a.follow = nil
    a.activity = activity
    a.dancing = false
    if i < 8 { record(names[i], activity + " → " + area(target)) }
  }
  func spread(_ i: Int, _ base: Point, _ radius: Double) -> Point {
    let theta = Double(i) * 2.4
    return base + Point(cos(theta), sin(theta)) * (radius * (0.38 + Double(i % 7) * 0.1))
  }
  func gather(_ who: String, _ location: String) {
    guard let dest = places[location.lowercased()] else { return }
    for i in people.indices
    where who == "everyone" || (who == "crowd" && i >= 8) || (who == "couple" && i < 2)
      || (i < 8 && names[i] == who)
    {
      if pursuit.hunters[i] != nil { continue }
      releasePart(i, until: elapsed + 18)
      go(
        i, spread(i, dest, who == "everyone" || who == "crowd" ? 4 : 1.5), "Joining the gathering",
        22)
    }
  }
  func step(_ event: Int32) {
    guard r.outcome == 0 else { return }
    var copy = r
    r = reception_step(&copy, event)
    if r.outcome != 0 {
      let msg =
        [
          "", "Extracted    /    ", "The dream collapsed    /    ",
          "Time ran out    /    ",
        ][Int(r.outcome)] + names[Int(r.partner)]
      record("End", msg)
      say(msg, 1000)
      closeChat()
      release()
      stop()
      return
    }
    recruit()
  }
  func setWorld(_ change: Change, _ weight: Int) -> (ok: Bool, message: String) {
    let dragons = change.w.props.filter { $0.asset == "dragon" }
    for (index, d) in dragons.enumerated() {
      if dragons.prefix(index).contains(where: { distance(Point(d.x, d.z), Point($0.x, $0.z)) < 7 })
      {
        return (false, "Give the dragons at least seven metres of separation.")
      }
    }
    var origins = hall.ignition.stands.filter { !$0.summoned }.map { $0.origin }
    for prop in change.w.props where prop.asset == "candelabra" {
      let at = Point(prop.x, prop.z)
      if origins.contains(where: { distance($0, at) < 0.6 })
        || (!mood.props.contains(prop) && (!standFits(at) || !hall.clear(prop.x, prop.z)))
      {
        return (false, "The candelabra needs a clear base.")
      }
      origins.append(at)
    }
    let old = mood
    for prop in change.w.props where !old.props.contains(prop) {
      if let (w, _, d) = Catalog.byName[prop.asset]?.box {
        func inside(_ q: Point) -> Bool {
          abs(prop.x - q.x) < w / 2 + 0.22 && abs(prop.z - q.y) < d / 2 + 0.22
        }
        if inside(p) || people.contains(where: { inside($0.pos) }) {
          return (false, "Someone is standing there. Choose a clear spot.")
        }
      }
      if let radius = Catalog.byName[prop.asset]?.radius, radius > 0,
        distance(p, Point(prop.x, prop.z)) < radius + 0.24
      {
        return (false, "That would trap the player. Choose a spot a few metres ahead.")
      }
    }
    mood = change.w
    var facts = [String]()
    if old.cuts != mood.cuts {
      if mood.cuts.isEmpty && abs(p.x) < 3.22 && abs(p.y - 9) < 0.42 {
        mood = old
        return (false, "Move out of the opening before rebuilding.")
      }
      hall.partition.restore()
      for cut in mood.cuts { hall.partition.carve(cut.x, cut.y, 0, cut.radius) }
      if hall.partition.blocks(p.x, p.y - 9)
        || people.contains(where: { hall.partition.blocks($0.pos.x, $0.pos.y - 9) })
      {
        hall.partition.restore()
        for cut in old.cuts { hall.partition.carve(cut.x, cut.y, 0, cut.radius) }
        mood = old
        return (false, "The opening is occupied. Wait for it to clear.")
      }
      physics.rebuildWall(hall)
      if let cut = mood.cuts.last {
        hall.air.burst(hall.scene.rootNode, at: SCNVector3(cut.x, cut.y, 8.74), stone: true)
        facts.append(
          hall.partition.blocks(cut.x, 0)
            ? "A hole opens in the garage partition." : "A passage opens to the garage.")
      } else {
        facts.append("The garage partition reforms.")
      }
    }
    if old.gravity != mood.gravity {
      vows_gravity(Float(mood.gravity))
      facts.append(String(format: "Gravity is now %.3g%%.", mood.gravity * 100))
    }
    if old.props != mood.props { props(old.props) }
    if old.props != mood.props || old.cuts != mood.cuts {
      replan()
    }
    let fire = hall.ignition
    let wasBurning = fire.burning
    var skipped = [String]()
    for edit in change.edits {
      switch edit.kind {
      case "tip":
        if tipStand(near: edit.target ?? p) {
          facts.append("The candelabra topples.")
        } else {
          skipped.append("No upright candelabra is available.")
        }
      case "soak":
        if let q = edit.target, let radius = edit.radius, fire.soak(q, radius) {
          facts.append("The fabric is soaked.")
        } else {
          skipped.append("There is no fabric there.")
        }
      case "extinguish":
        if fire.burning || fire.stands.contains(where: { $0.lit }) {
          fire.extinguish()
          facts.append("The fire is out.")
        } else {
          skipped.append("There is no fire to extinguish.")
        }
      case "ignite":
        guard let q = edit.target, let y = edit.y else { continue }
        if fire.light(FireSite(x: q.x, z: q.y, y: y)) {
          facts.append("Fire breaks out in the " + area(q) + ".")
        } else {
          skipped.append("The surface won't catch.")
        }
      case "restoreCandles":
        if restoreStands() {
          facts.append("The fallen candelabra reassemble.")
        } else {
          skipped.append("No fallen stand has room to reassemble.")
        }
      default: break
      }
    }
    if fire.burning != wasBurning { fireResponse() }
    mood.fireSite = fire.site
    if mood.dark != old.dark {
      facts.append(mood.dark ? "The power cuts out." : "The lights return.")
    }
    if mood.balcony != old.balcony {
      facts.append(mood.balcony ? "A private balcony opens." : "The balcony closes.")
    }
    if mood.snow != old.snow {
      facts.append(mood.snow > 0 ? "Snow is falling outside." : "Snow stops.")
    }
    if mood.news != old.news { facts.append("Announcement — " + mood.news) }
    if let direction = change.direction {
      if let fact = direct(direction) { facts.append(fact) }
      else { skipped.append("That event isn't scheduled in the time left.") }
    }
    for m in change.moves {
      gather(m.who, m.whereTo)
      facts.append(m.who + " called to " + m.whereTo + ".")
    }
    if old.props != mood.props {
      var removed = old.props
      var added = [Prop]()
      for item in mood.props {
        if let i = removed.firstIndex(of: item) {
          removed.remove(at: i)
        } else {
          added.append(item)
        }
      }
      for (verb, list) in [("Appeared", added), ("Disappeared", removed)] where !list.isEmpty {
        facts.append(verb + ": " + list.suffix(6).map { $0.asset }.joined(separator: ", "))
      }
    }
    guard !facts.isEmpty else { return (false, skipped.first ?? "No visible change.") }
    let event = facts.joined(separator: " ")
    record("World", event)
    say(event)
    let summoned =
      mood.props.filter { $0.asset == "dragon" }.count
      > old.props.filter { $0.asset == "dragon" }.count
    let level = summoned ? 4 : max(0, min(4, weight))
    if Int.random(in: 0..<100) < [0, 25, 50, 85, 100][level] {
      step(Int32([0, 4, 11, 23, 42][level]))
    }
    if r.outcome == 0 {
      for i in Set([0, Int(r.partner)]) {
        people[i].pendingObservation = event
      }
      signal(event)
    }
    return (true, ([event] + skipped).joined(separator: " "))
  }
  func signal(_ event: String) {
    latest = event
    for i in Set([0, Int(r.partner)]) {
      people[i].epoch += 1
      people[i].next = elapsed + Double.random(in: 0.2...1.6)
    }
  }
  func props(_ previous: [Prop]) {
    let append = mood.props.starts(with: previous)
    var retained = [Prop]()
    if !append {
      retained = physics.reconcile(mood.props)
      hall.ignition.stands.removeAll { stand in
        guard stand.summoned else { return false }
        let key = Prop(asset: "candelabra", x: stand.origin.x, z: stand.origin.y)
        if mood.props.contains(key) {
          retained.append(key)
          return false
        }
        stand.remove()
        return true
      }
      hall.obstacles.removeAll()
      hall.rectangles.removeAll()
      for n in propRoot.childNodes where n.name == "summoned" { n.removeFromParentNode() }
    }
    for item in mood.props.dropFirst(append ? previous.count : 0) {
      if let i = retained.firstIndex(of: item) {
        retained.remove(at: i)
        continue
      }
      if item.asset == "candelabra", let node = Assets.spawn(item.asset) {
        node.position = SCNVector3(item.x, 0, item.z)
        propRoot.addChildNode(node)
        hall.ignition.stands.append(CandleStand(node, summoned: true))
        continue
      }
      if let radius = Catalog.byName[item.asset]?.radius, radius > 0 {
        hall.obstacles.append((item.x, item.z, radius))
        physics.block(item.x, item.z, radius, item.asset == "table" ? 0.86 : 2.4)
      }
      if let (w, h, d) = Catalog.byName[item.asset]?.box {
        hall.rectangles.append((item.x, item.z, w / 2 + 0.22, d / 2 + 0.22))
        physics.fixed(item.x, item.z, w, h, d)
      }
      let seed = Int(dream.seed) + Int(item.x * 103) + Int(item.z * 73)
      if let asset = Assets.spawn(item.asset, seed: seed) {
        if item.asset == "gift" || item.asset == "case" {
          physics.drop(asset, propRoot, item.x, item.z)
        } else {
          asset.name = "summoned"
          asset.position = SCNVector3(item.x, 0, item.z)
          propRoot.addChildNode(asset)
        }
        continue
      }
      let shape: SCNGeometry
      let c: Int
      let h: Double
      switch item.asset {
      case "dragon":
        let dragon = Dragon()
        dragon.name = "summoned"
        dragon.eulerAngles.y = atan2(p.x - item.x, p.y - item.z)
        dragon.position = SCNVector3(item.x, 0, item.z)
        propRoot.addChildNode(dragon)
        continue
      case "pillar":
        shape = SCNCylinder(radius: 0.36, height: 5)
        h = 2.5
        c = 0xffebcc
      case "table":
        shape = SCNCylinder(radius: 0.9, height: 0.86)
        h = 0.43
        c = 0xb77f5a
      case "flowers":
        let bouquet = Floristry.spray(seed,radius:0.32)
        bouquet.name = "summoned"
        bouquet.position = SCNVector3(item.x,0.17,item.z)
        propRoot.addChildNode(bouquet)
        continue
      case "lantern":
        shape = SCNCylinder(radius: 0.17, height: 0.46)
        h = 1.8
        c = 0xffbe5c
      default: preconditionFailure("Missing catalog builder")
      }
      let m = SCNMaterial()
      m.diffuse.contents = rgb(c)
      if item.asset == "lantern" { m.lightingModel = .constant }
      shape.materials = [m]
      let n = SCNNode(geometry: shape)
      n.name = "summoned"
      n.position = SCNVector3(item.x, h, item.z)
      propRoot.addChildNode(n)
    }
  }
  func session(_ i: Int) throws -> Session {
    if let session = sessions[i], !session.stopped { return session }
    let s = try Session(
      i < 0 ? .architect : .passenger, model: i < 0 ? "gpt-6-luna" : "gpt-6.1-terra", identity: "",
      locker: 0, brief: i < 0 ? architectBrief : dream.identity(i))
    sessions[i] = s
    s.diagnostic = { [weak self] m in self?.record(i < 0 ? "Architect" : names[i], m) }
    return s
  }
  func assess(_ i: Int, _ level: Int, auto: Bool) {
    guard !auto, level > 0 else { return }
    let a = people[i]
    a.anxiety = min(100, a.anxiety + [0, 3, 10, 24, 45][min(4, level)])
    record(names[i], "Distrust rose to \(a.anxiety)% after an interaction.")
    if a.anxiety >= 60 && a.follow == -1 {
      go(i, a.pos, "Keeping my distance")
    }
  }
  func decide(_ i: Int, _ action: String, _ target: String, _ activity: String, invitedByPlayer: Bool = false) -> Bool {
    if hall.ignition.burning || pursuit.hunters[i] != nil { return action == "stay" }
    if director.owns(i) || people[i].directedUntil > elapsed {
      if action == "stay" { return true }
      guard invitedByPlayer else { return false }
    }
    let person = people[i]
    let other = names.firstIndex { $0.lowercased() == target.lowercased() }
    let dest =
      other.map { people[$0].pos }
      ?? (target.lowercased() == "player" ? p : places[target.lowercased()])
    let label = String(activity.prefix(55))
    switch action {
    case "visit", "follow":
      guard let dest, person.anxiety < 60 || target.lowercased() != "player" else { return false }
      if invitedByPlayer { releasePart(i, until: elapsed + 18) }
      go(i, spread(i, dest, 1.1), label)
      if action == "follow" {
        person.follow = other ?? (target.lowercased() == "player" ? -1 : nil)
      }
    case "invite":
      guard let j = other, j != i, !director.owns(j), people[j].directedUntil <= elapsed else { return false }
      go(j, spread(j, person.pos, 1.4), "Accepting an invitation from " + names[i])
      person.activity = label
    case "avoid":
      guard let dest else { return false }
      if invitedByPlayer { releasePart(i, until: elapsed + 18) }
      go(i, places.values.max { distance($0, dest) < distance($1, dest) }!, label)
    case "dance", "stay":
      if invitedByPlayer { releasePart(i, until: elapsed + 18) }
      go(i, person.pos, label)
      person.dancing = action == "dance"
    default: return false
    }
    person.next = elapsed + Double.random(in: 16...29)
    return true
  }
  func ask(_ i: Int, _ text: String, auto: Bool = false) {
    guard r.outcome == 0 else { return }
    let architect = i < 0
    let title = architect ? "Architect" : names[i]
    // Common voice commands take effect in the same frame, even offline.
    if architect && quickEffect(text) { return }
    if architect, let scale = gravityCommand(text) {
      record("You → " + title, text)
      if scale == mood.gravity {
        say(String(format: "Gravity is already %.3g%%.", scale * 100))
      } else {
        var world = mood
        world.gravity = scale
        record("Rule", "w.gravity=\(scale)")
        _ = setWorld(Change(w: world, moves: []), scale == 1 ? 1 : 3)
      }
      return
    }
    guard let client = try? session(i) else {
      say("Could not reach " + title)
      return
    }
    if client.event != nil {
      if !auto {
        queued[i] = text
        say(title + "  …")
      }
      return
    }
    let a = architect ? nil : people[i]
    if !auto {
      record("You → " + title, text)
      say(title + "  …")
      a?.epoch += 1
    }
    let observation = auto ? a?.pendingObservation : nil
    let epoch = a?.epoch
    let state = names.indices.map { names[$0] + " at " + area(people[$0].pos) }.joined(
      separator: ", ")
    let recent = "Now: " + director.summary + ". " + state + ". Latest event: " + latest + "."
      + (director.owns(i) ? " You are taking part. Use stay to acknowledge an observation without abandoning your part." : "")
    let observed =
      observation.map {
        " You just noticed: " + $0
          + " Only raise suspicion if you have reason to connect the stranger to it."
      } ?? ""
    let trust =
      " Your distrust of the guest speaking to you is \(a?.anxiety ?? 0)/100. At 60+ keep your distance, refuse to follow them, protect private information and consider seeking a friend. "
    let fixtures = hall.ignition.stands.map { stand in
      String(
        format: "(%.2f, %.2f) %@", stand.origin.x, stand.origin.y,
        stand.upright ? "standing" : "fallen")
    }.joined(separator: ", ")
    let prompt =
      architect
      ? "Player x=\(p.x) z=\(p.y), facing x=\(-sin(yaw)) z=\(-cos(yaw)). Current world: "
        + String(decoding: try! JSONEncoder().encode(mood), as: UTF8.self) + ". "
        + director.summary + ". " + state + ". Candelabra x,z: " + fixtures + ". Private request: " + text
      : recent + observed + trust + " You are " + (a?.activity ?? "") + ". "
        + (auto
          ? "Private decision. Decide your own next action. Use act. " + text
          : "If their words make you suspect this guest personally, use act (stay is fine) with suspicion 1-4. Otherwise 0. A guest says: "
            + text)
    var response = ""
    var used = false
    client.send(prompt) { [weak self, weak client] msg in
      guard let self, let client, self.sessions[i] === client else { return }
      let stale = auto && (a?.epoch != epoch || self.queued[i] != nil || self.paused)
      if let action = msg["action"] as? String {
        var ok = false
        var result = "No change. Retry with a valid target."
        if !used && !stale {
          if architect, let js = msg["code"] as? String, let change = evaluate(js, self.mood) {
            self.record("Rule", js)
            var physical = change.w
            physical.news = self.mood.news
            let speechOnly = physical == self.mood && change.moves.isEmpty && change.edits.isEmpty && change.direction == nil
            let wantsSpeech =
              text.range(
                of:
                  #"(?i)\b(announce|say|tell|broadcast|rumor|rumour|invite|announcement|warn|whisper|shout|ask|pretend)\b"#,
                options: .regularExpression) != nil
            if speechOnly && !wantsSpeech {
              result =
                "An announcement alone cannot change the scene. Use a supported physical operation or explain the limitation."
            } else {
              (ok, result) = self.setWorld(change, msg["weight"] as? Int ?? 1)
            }
          } else if a != nil {
            ok = self.decide(
              i, action, msg["target"] as? String ?? "", msg["activity"] as? String ?? action, invitedByPlayer: !auto)
            if ok {
              self.assess(i, msg["suspicion"] as? Int ?? 0, auto: auto && observation == nil)
              if observation != nil { a?.pendingObservation = nil }
              result = "Action accepted."
            }
          }
        }
        used = ok || used
        if !ok && !stale { self.record("Rejected " + title, result) }
        client.write(["ok": ok, "result": result])
      }
      if let delta = msg["delta"] as? String, !stale {
        response += delta
        if !auto, let a { a.speakingUntil=self.elapsed+min(4.8,0.6+Double(response.count)*0.037) }
        if !auto { self.say(title + "    " + String(response.suffix(165))) }
      }
      if msg["done"] != nil || msg["error"] != nil {
        if !response.isEmpty { self.record(title, response) }
        if msg["error"] != nil && !auto { self.say(title + " is unavailable. Try again.") }
        if let next = self.queued.removeValue(forKey: i) { self.ask(i, next) }
      }
    }
  }
  func movePeople(_ dt: Double) {
    runSchedule(dt)
    for (i, a) in people.enumerated() {
      if let escape = a.escape, distance(a.pos, escape) < 0.4 { a.escape = nil }
      let hunting = pursuit.hunters[i] != nil
      let swing = pursue(i)
      if r.outcome != 0 { return }
      if let j = a.follow, a.route.isEmpty {
        let dest = j < 0 ? p : people[j].pos
        if distance(a.pos, dest) > 2 { a.route = routes.path(a.pos, spread(i, dest, 1.4)) }
      }
      let observing = i < 8 && a.pendingObservation != nil
      if !hunting && ((!hall.ignition.burning && !director.owns(i) && a.directedUntil <= elapsed) || observing)
        && a.next <= elapsed && channel != i
        && !checking
      {
        a.next = elapsed + Double.random(in: 18...35)
        if observing || i == 0 || i == Int(r.partner) || (i < 8 && Int.random(in: 0..<4) == 0) {
          if sessions[i]?.event == nil {
            ask(i, "You can act on what just happened or initiate something new.", auto: true)
          }
        } else if a.route.isEmpty {
          let dest = places.values.randomElement()!
          go(i, spread(i, dest, 3.5), "Mingling", Double.random(in: 13...38))
          a.dancing = false
        }
      }
      let watching = i < 8 ? a.anxiety >= 60 : r.tension >= 75
      let before = a.pos
      let walking = !a.route.isEmpty && channel != i
      if let run = director.current, run.state == .live, run.dancers.contains(i) {
        let pose = run.pairPose(i)
        a.pos = pose.0
        a.yaw = pose.1
      } else if walking, let target = a.route.last {
        let d = target - a.pos
        let l = max(0.001, distance(target, a.pos))
        let speed = hunting ? 3.65 : (hall.ignition.burning ? 2.7 : 1.55)
        var proposed = a.pos + d * min(1, dt * speed / l)
        if distance(proposed,p) < min(a.clearance, distance(a.pos,p)) {
          // Use the tangent to the player's collision circle. A perpendicular
          // to the desired route can still point into the player's body.
          let outward = (a.pos-p)/max(0.001,distance(a.pos,p))
          let tangent = Point(-outward.y,outward.x)
          let move = tangent * (dt*speed*(simd_dot(d,tangent) < 0 ? -1.0 : 1.0))
          proposed = distance(target,p) >= a.clearance ? a.pos + move : a.pos
          if !routes.clear(proposed) { proposed = a.pos - move }
          if distance(target,p) < a.clearance && a.route.count > 1 {
            a.route.removeLast()
          }
        }
        if hunting {
          for j in pursuit.hunters.keys where i != j {
            let offset = proposed - people[j].pos
            let gap = max(0.001, hypot(offset.x, offset.y))
            if gap < 0.58 { proposed += offset * (min(dt * 1.8, 0.58 - gap) / gap) }
          }
          if distance(proposed, p) < min(a.clearance, distance(a.pos, p)) { proposed = a.pos }
        }
        if routes.clear(proposed) || (!routes.clear(before) && hall.clear(proposed.x, proposed.y)) {
          a.pos = proposed
          // Finish the corner before turning, even at low frame rates.
          if distance(a.pos, target) < 0.0001 { a.route.removeLast() }
        } else {
          let replacement = routes.path(a.pos, a.destination)
          // Never retry the exact same blocked segment every frame.
          a.route = replacement.last == target ? [] : replacement
        }
        let step = a.pos - before
        if step != .zero {
          let turn = atan2(step.x, step.y) - a.yaw
          a.yaw += atan2(sin(turn), cos(turn)) * min(1, dt * 12)
        }
      } else if let run = director.current, let mark = run.marks[i], channel != i {
        let turn = run.facing(mark) - a.yaw
        a.yaw += atan2(sin(turn),cos(turn)) * min(1,dt * 8)
      } else if channel == i || watching || (a.speakingUntil>elapsed && distance(a.pos,p)<3.5) {
        let turn=atan2(p.x-a.pos.x,p.y-a.pos.y)-a.yaw
        a.yaw += atan2(sin(turn),cos(turn))*min(1,dt*10)
      } else if a.dancing {
        a.yaw += dt * 0.7
      }
      a.model.node.position = SCNVector3(a.pos.x, 0, a.pos.y)
      a.model.node.eulerAngles.y = a.yaw
      let run = director.current
      let action: Gesture? = run?.state == .live && !walking ? run?.marks[i]?.action : nil
      a.model.animate(
        time: elapsed, moving: walking && a.pos != before, dancing: !walking && a.dancing,
        watching: watching, swing: swing, run: run, action: action,
        social: a.speakingUntil>elapsed || (i >= 8 && !walking && i%3 != 2 && !hall.ignition.burning))
    }
  }
}
