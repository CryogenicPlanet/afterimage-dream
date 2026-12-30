import AppKit
import SceneKit

let models = ["gpt-6-luna", "gpt-6.1-terra", "sonnet"]
let labels = ["Luna · Fast", "Terra · Fast", "Sonnet"]
let notices = ["ON TIME", "", "", "FINAL CALL", "LOCKER INSPECTION", "FIRE ALARM", "DELAYED"]
let test = CommandLine.arguments.contains("--test")
let snapshotOnly = CommandLine.arguments.contains("--snapshot")
func color(_ rgb: Int, _ alpha: Double = 1) -> NSColor {
  NSColor(
    srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat(rgb >> 8 & 255) / 255,
    blue: CGFloat(rgb & 255) / 255, alpha: alpha)
}
let ink = 0x101c29
let gold = 0xffcf79
let paper = 0xffefd3
func label(_ size: CGFloat, _ tint: Int) -> NSTextField {
  let field = NSTextField(labelWithString: "")
  field.font = .systemFont(ofSize: size, weight: .medium)
  field.textColor = color(tint)
  field.alignment = .center
  field.backgroundColor = color(ink, 0.84)
  field.drawsBackground = true
  field.maximumNumberOfLines = 2
  field.lineBreakMode = .byWordWrapping
  return field
}
final class Platform: SCNView, NSTextFieldDelegate {
  var journal: Journal?, playback: Playback?
  var rules = Rules(), scenery = Scenery(), lift = station_Lift(y: 0, velocity: 0)
  var sampleClock = 0.0
  @objc func showRuns() {
    releaseMouse()
    NSWorkspace.shared.open(Journal.root)
  }
  @objc func replay() {
    releaseMouse()
    let panel = NSOpenPanel()
    panel.directoryURL = Journal.root
    panel.title = "Choose Replay.jsonl"
    guard panel.runModal() == .OK, let u = panel.url else { return }
    do {
      playback?.close()
      playback = try Playback(u)
    } catch { say("Choose a saved Replay.jsonl.") }
  }
  func log(_ name: String, _ text: String, _ detail: String = "") {
    journal?.log(rules.time, name, text, detail: detail)
  }
  let world = Station(), input = NSTextField()
  let status = label(14, paper), hint = label(15, gold), speech = label(18, paper),
    channel = label(14, gold), reticle = label(19, paper)
  var dream = dream_start(1), player = station_Walker(x: 0, z: 5.3)
  var yaw = 0.0, pitch = 0.0, keys = Set<UInt16>(), captured = false, skip = false, paused = false
  var recapture = false
  var role: Agent?, pending: Agent?, run = 0, story = 0, modelsUsed = [0, 1]
  var last = CACurrentMediaTime(), acc = 0.0, until = 0.0, started = false
  var who: String { story == 0 ? "Vera" : "Lin" }
  var px: Double { Double(dream.position - 620) / 60 }
  var routine = Routine()
  var near: Bool { hypot(player.x - px, player.z - dream.z) < 2.65 }
  var canTake: Bool {
    guard dream.access > 0 && dream.outcome == 0 else { return false }
    let dx = Double(61 * dream.access - 510) / 60 - player.x
    let dz = -1.16 - player.z
    let distance = hypot(dx, dz)
    return (abs(dx) < 0.82 && player.z >= -0.66 && player.z < 2.1)
      || (distance < 4.2 && (-sin(yaw) * dx - cos(yaw) * dz) > distance * 0.89)
  }
  var locker: Int? {
    if canTake { return Int(dream.access) }
    guard player.z >= -0.66 && player.z < 1.12 else { return nil }
    let i = Int(((player.x * 60 + 510) / 61).rounded())
    guard (1...6).contains(i), abs(player.x - Double(61 * i - 510) / 60) < 0.53 else { return nil }
    return i
  }
  override var acceptsFirstResponder: Bool { true }
  func setup() {
    scene = world.scene
    pointOfView = world.eye
    preferredFramesPerSecond = 60
    isPlaying = true
    for f in [status, hint, speech, channel, reticle, input] { addSubview(f) }
    input.font = .systemFont(ofSize: 18)
    input.focusRingType = .none
    input.delegate = self
    input.isHidden = true
    channel.isHidden = true
    reticle.drawsBackground = false
    reticle.stringValue = "·"
    needsLayout = true
    layoutSubtreeIfNeeded()
    restart()
  }
  override func layout() {
    super.layout()
    let x = bounds.midX
    let y = bounds.midY
    let w = min(740, bounds.width - 48)
    status.frame = NSRect(x: 20, y: bounds.height - 47, width: 555, height: 24)
    speech.frame = NSRect(x: x - w / 2, y: 120, width: w, height: 53)
    hint.frame = NSRect(x: x - 208, y: 24, width: 416, height: 26)
    reticle.frame = NSRect(x: x - 115, y: y - 40, width: 230, height: 52)
    channel.frame = NSRect(x: x - w / 2, y: 77, width: w, height: 26)
    input.frame = NSRect(x: x - w / 2, y: 34, width: w, height: 43)
  }
  func restart() {
    journal?.finish(self, "New dream")
    journal = nil
    routine = Routine()
    reaction = nil
    talkUntil = 0
    directConversation = false
    personalSuspicion = 0
    riskUntil = 0
    lateralVelocity = 0
    rules = Rules()
    lift = station_Lift(y: 0, velocity: 0)
    sampleClock = 0
    run += 1
    story = (run - 1) % 2
    let practice = run == 1 && CommandLine.arguments.contains("--pickup")
    dream = dream_start(practice ? 5 : Int32.random(in: 1...6))
    player = station_Walker(x: 0, z: 5.3)
    yaw = 0
    pitch = 0
    acc = 0
    started = false
    pending = nil
    keys.removeAll()
    stopSessions()
    recall.removeAll()
    if !snapshotOnly && !CommandLine.arguments.contains("--input-test") {
      _ = try? session(.architect)
      _ = try? session(.passenger)
    }
    paused = false
    endChat()
    until = 0
    if practice { setupPickup() }
    sync()
    if !snapshotOnly && !CommandLine.arguments.contains("--input-test") {
      do {
        journal = try Journal(
          who, root: test ? URL(fileURLWithPath: ".scratch/testRuns") : Journal.root)
        log("Start", "Night Service · " + who + (practice ? " · Locker practice" : ""))
        journal?.sample(self, force: true)
      } catch { say("Unable to save this dream.") }
    }
  }
  func setupPickup() {
    player = station_Walker(x: Double(61 * dream.locker - 510) / 60, z: 1.55)
    yaw = 0
    pitch = -0.08
    _ = rules.install("weather.leak('lockers');weather.rain();station.service.delay(90)", player)
    applyWorld()
    step(10)
    for _ in 0..<140 { step(0) }
    routine.goal = .protect
    routine.wasDisrupted = true
  }
  func step(_ e: Int32) {
    let suspicionBefore = dream.suspicion
    let previous = dream.access
    var state = dream
    let next = dream_step(&state, e)
    let trap = blood_last_trap_code()
    guard trap == 0 else {
      journal?.trace("simulation_trap", ["code": trap, "input": e, "tick": dream.ticks])
      log("Station", "Simulation paused after an error.")
      paused = true
      keys.removeAll()
      releaseMouse()
      say("Simulation paused. ⌘R starts a new dream.")
      return
    }
    dream = next
    if previous != dream.access { log("Station", "Locker 0" + String(dream.access) + " unlocked") }
    if e >= 21 {
      log("You", "Tried locker 0\(e-20) · suspicion \(dream.suspicion)%")
    } else if e == 7 {
      let increase = dream.suspicion - suspicionBefore
      log("Subconscious", "\(rules.risk.1) · +\(increase)% suspicion (\(dream.suspicion)%)")
      if increase > 0 {
        riskHint = " +\(increase)% · " + rules.risk.1
        riskUntil = CACurrentMediaTime() + 3
      }
    }
    if dream.outcome != 0 {
      recapture = false
      endChat()
      releaseMouse()
      sync()
      journal?.finish(self, speech.stringValue)
    }
  }
  var talking: Bool {
    role == .passenger || (pending == .passenger && directConversation)
      || CACurrentMediaTime() < talkUntil
  }
  var directConversation = false, talkUntil = 0.0
  var personalSuspicion = 0
  var reaction: (() -> Void)?
  func react(_ before: Effects, _ weight: Int, roll: Int = Int.random(in: 0..<100)) {
    let risk = rules.fx.risk(from: before)
    let floor = risk.0 >= 28 ? 4 : risk.0 >= 22 ? 3 : risk.0 >= 8 ? 2 : 0
    let severity = min(4, max(floor, weight))
    let chance = [0, 25, 55, 85, 100][severity]
    let points = [0, 4, 12, 25, 43][severity]
    let amount = roll < chance ? points + roll * points / (2 * max(1, chance)) : 0
    let reason = risk.0 > 0 ? risk.1 : (weight == 0 ? "Routine change" : "Unusual event")
    rules.risk = (Int32(amount), reason)
    dream.anomaly = Int32(amount)
    journal?.trace(
      "subconscious.roll",
      ["weight": weight, "severity": severity, "chance": chance, "roll": roll, "points": amount])
    step(7)
  }
  func assess(_ level: Int) {
    let before = personalSuspicion
    personalSuspicion = min(100, before + [0, 3, 10, 25, 50][max(0, min(4, level))])
    journal?.trace("passenger.assessment", ["level": level, "total": personalSuspicion])
    log(who + " · suspicion", "+\(personalSuspicion-before)% (\(personalSuspicion)%)")
  }
  var riskHint = "", riskUntil = 0.0
  var lateralVelocity = 0.0
  func applyWorld() {
    if !rules.fx.looping { player.x = max(-10.6, min(10.6, player.x)) }
    dream.departure = rules.fx.departure

    dream.dark = rules.fx.powered && rules.fx.light > 0 ? 0 : 1
    if abs(rules.fx.sideways) < 0.0001 { lateralVelocity = 0 }
  }
  func move(_ dt: Double) {
    func k(_ n: UInt16) -> Double { keys.contains(n) ? 1 : 0 }
    yaw += (k(123) - k(124)) * dt * 2.3
    let f = k(13) + k(126) - k(1) - k(125)
    let side = k(2) - k(0)
    lateralVelocity = max(-10, min(10, lateralVelocity + 9.81 * rules.fx.sideways * dt))
    if f == 0 && side == 0 && rules.fx.wind == 0 && lateralVelocity == 0 { return }
    let amount =
      dt * rules.fx.speed * (NSEvent.modifierFlags.contains(.shift) ? 5.1 : 3.15)
      / max(1, hypot(f, side))
    let dx = (side * cos(yaw) - f * sin(yaw)) * amount + dt * (rules.fx.wind + lateralVelocity)
    let dz = (-f * cos(yaw) - side * sin(yaw)) * amount
    var copy = player
    let steps = max(1, Int(ceil(max(abs(dx), abs(dz)) / 0.15)))
    for _ in 0..<steps {
      let next = dream_traverse(
        &copy, dx / Double(steps), dz / Double(steps), 999, rules.fx.looping ? 1 : 0)
      let oldDistance = hypot(copy.x - px, copy.z - dream.z)
      let newDistance = hypot(next.x - px, next.z - dream.z)
      if (newDistance >= 0.6 || newDistance > oldDistance)
        && !world.watchers.contains(where: {
          hypot($0.position.x - next.x, $0.position.z - next.z)
            < min(0.48, hypot($0.position.x - copy.x, $0.position.z - copy.z))
        })
      {
        player = next
        copy = next
      } else {
        break
      }
    }
  }
  func tick() {
    let now = CACurrentMediaTime()
    if now - last > 0.25 && window?.isKeyWindow == true && !paused {
      journal?.trace("slow_frame", ["seconds": now - last])
    }
    let dt = min(0.055, now - last)
    last = now
    guard !paused && dream.outcome == 0 && (test || window?.isKeyWindow == true) else { return }
    sampleClock += dt
    if sampleClock >= 1 / 30.0 {
      let hadBackup = rules.fx.backup
      if !rules.advance(sampleClock, player) {
        log("Station", "Unstable rule rolled back")
        say("The last change unraveled.")
      }
      if hadBackup != rules.fx.backup {
        log(
          "Station", rules.fx.backup ? "Emergency strips came on." : "Emergency strips went dark.")
      }
      sampleClock = 0
    }
    applyWorld()
    reaction?()
    lift = dream_lift(&lift, rules.fx.vertical, dt)
    move(dt)
    if started || rules.time > 8 {
      acc += dt * rules.fx.rate
      while acc >= 1 / 30.0 && !paused && dream.outcome == 0 {
        if !started { dream.heldTicks += 1 }
        if reaction == nil { think() }
        if dream.outcome == 0 { step(0) }
        acc -= 1 / 30.0
      }
    }

    sync()
    journal?.sample(self)
  }
  func sync() {
    world.update(
      dream, player, yaw, pitch, suspicion: personalSuspicion, talking: talking, fx: rules.fx,
      elapsed: rules.time)
    scenery.update(world, rules.fx, rules.time, dream, lift.y)
    let remaining = max(0, Int(dream.departure - (dream.ticks - dream.heldTicks)) + 29) / 30
    let clock =
      rules.fx.held == true
      ? "Delayed"
      : dream.departure < 0
        ? "Cancelled" : String(format: "%02d:%02d", remaining / 60, remaining % 60)
    let objective =
      dream.access != 0
      ? "Take the statement from the open locker"
      : dream.action == 10
        ? "Follow " + who
        : routine.goal == .taxi
          ? who + " is checking the taxi rank"
          : routine.goal == .stranded
            ? who + " is waiting for a ride" : "Find the statement in left luggage"
    let detail = CACurrentMediaTime() < riskUntil ? riskHint : objective
    status.stringValue =
      "\(clock)    Dream \(dream.suspicion)%    \(who) \(personalSuspicion)%    \(detail)"
    if journal?.failed == true { status.stringValue = "Recording failed" }
    speech.isHidden = CACurrentMediaTime() > until
    let pickup = canTake && !paused && role == nil
    reticle.stringValue = pickup ? "•\nE   Take statement" : "·"
    reticle.drawsBackground = pickup
    reticle.textColor = pickup ? color(gold) : color(paper)
    hint.isHidden = role != nil
    if dream.outcome != 0 {
      hint.stringValue = "Return  ·  New dream"
      speech.isHidden = false
      speech.stringValue =
        [
          "", "Statement recovered", "The train departed", "The passenger left",
          "The dream collapsed",
        ][Int(dream.outcome)] + (dream.outcome == 1 ? "   /   Locker 0\(dream.locker)" : "")
    } else if paused {
      hint.stringValue = "Paused   ·   Click to resume"
    } else if pickup {
      hint.stringValue = "E   Take statement    ·    Locker 0" + String(dream.access)
    } else if let p = pending {
      hint.stringValue = p == .architect ? "Architect  …" : "\(who)  …"
    } else if let i = locker {
      hint.stringValue =
        (Int(dream.access) != i ? "Locked" : "E   Take statement") + (near ? "      F   Talk" : "")
    } else if near {
      hint.stringValue = "E   Talk to \(who)       Tab   Architect"
    } else {
      hint.stringValue =
        captured ? "Tab   Architect" : "WASD   Walk      Click   Look      Tab   Architect"
    }
  }
  func say(_ s: String) {
    speech.stringValue = s
    until = CACurrentMediaTime() + 7
    speech.isHidden = false
  }
  func releaseMouse() {
    keys.removeAll()
    if captured {
      CGAssociateMouseAndMouseCursorPosition(1)
      NSCursor.unhide()
      captured = false
    }
  }
  func takeMouse() {
    guard !test && !snapshotOnly && !captured && window?.isKeyWindow == true else { return }
    if CGAssociateMouseAndMouseCursorPosition(0) == .success {
      captured = true
      skip = true
      NSCursor.hide()
    }
  }
  override func mouseDown(with event: NSEvent) {
    guard role == nil && dream.outcome == 0 else { return }
    paused = false
    window?.makeFirstResponder(self)
    takeMouse()
  }
  override func mouseMoved(with e: NSEvent) {
    guard captured && !paused && role == nil else { return }
    if skip {
      skip = false
      return
    }
    yaw -= Double(e.deltaX) * 0.0032
    pitch = min(1.2, max(-1.2, pitch - Double(e.deltaY) * 0.0032))
  }
  override func mouseDragged(with e: NSEvent) { mouseMoved(with: e) }
  override func keyUp(with e: NSEvent) { keys.remove(e.keyCode) }
  override func keyDown(with e: NSEvent) {
    if e.isARepeat { return }
    if dream.outcome != 0 {
      if e.keyCode == 36 { restart() }
      return
    }
    if e.keyCode == 53 {
      paused.toggle()
      journal?.trace(paused ? "pause" : "resume")
      releaseMouse()
      sync()
      return
    }
    if paused { return }
    switch e.keyCode {
    case 48: chat(.architect)
    case 14, 3:
      if let i = locker, e.keyCode == 14 {
        if dream.access == 0 {
          let clue =
            story == 0
            ? "Vera only has one copy for the inquiry. What would make her check it’s safe?"
            : "Lin expects a courier. The old signal box was painted lilac."
          say(clue)
          log("Lead", clue)
          return
        }
        step(Int32(20 + i))
        if dream.outcome == 0 { say("Locked.") }
      } else if near {
        chat(.passenger)
      }
    default: keys.insert(e.keyCode)
    }
  }
  func chat(_ person: Agent) {
    guard pending == nil else {
      say("Waiting for a reply…")
      return
    }
    recapture = captured
    releaseMouse()
    role = person
    input.isHidden = false
    channel.isHidden = false
    hint.isHidden = true
    channel.stringValue =
      person == .architect ? "PRIVATE    /    ARCHITECT" : "SPEAKING TO    /    " + who.uppercased()
    input.placeholderString = person == .architect ? "Change the station…" : "Say something…"
    window?.makeFirstResponder(input)
  }
  func endChat() {
    input.isHidden = true
    input.stringValue = ""
    channel.isHidden = true
    role = nil
    window?.makeFirstResponder(self)
    if recapture {
      recapture = false
      takeMouse()
    }
  }
  func control(_ control: NSControl, textView: NSTextView, doCommandBy command: Selector) -> Bool {
    if command == #selector(NSResponder.cancelOperation(_:)) {
      endChat()
      return true
    }
    if command == #selector(NSResponder.insertNewline(_:)) {
      send()
      return true
    }
    return command == #selector(NSResponder.insertTab(_:))
  }
  func send() {
    guard let person = role, pending == nil else { return }
    let s = String(input.stringValue.trimmingCharacters(in: .whitespacesAndNewlines).prefix(500))
    if s.isEmpty { return }
    endChat()
    started = true
    ask(person, person == .architect ? "Private request: " + s : "The stranger says: " + s)
  }
  var sessions = [Agent: Session]()
  var recall = [Agent: [String]]()
  func stopSessions() {
    for session in sessions.values { session.stop() }
    sessions.removeAll()
  }
  func session(_ person: Agent) throws -> Session {
    let model = models[modelsUsed[person == .architect ? 0 : 1]]
    if let existing = sessions[person], existing.model == model, !existing.stopped {
      return existing
    }
    sessions[person]?.stop()
    let session = try Session(
      person, model: model, identity: person == .architect ? "architect" : who.lowercased(),
      locker: dream.locker)
    session.diagnostic = { [weak self] message in
      self?.journal?.trace(message, ["model": model, "role": person.rawValue])
    }
    sessions[person] = session
    return session
  }
  func ask(_ person: Agent, _ message: String) {
    guard dream.outcome == 0 else { return }
    guard let client = try? session(person) else {
      say("Couldn’t start the agent.")
      return
    }
    journal?.trace(
      "turn.start", ["role": person.rawValue, "model": client.model, "turn": client.turn + 1])
    let generation = run
    let start = CACurrentMediaTime()
    var text = ""
    var madeChange: String?
    var used = false
    directConversation = person == .passenger && !message.hasPrefix("Station event:")
    pending = person
    let context =
      person == .architect
      ? "Current conditions: \(rules.fx.conditions) Board: \(scenery.oldBoard). Active rules: \(rules.scripts.map{$0.0}.joined(separator:"; ").suffix(1800))."
      : "Your current personal suspicion is \(personalSuspicion)/100. Current observations (supersede older memories): \(rules.fx.conditions) \(rules.fx.powered ? scenery.oldBoard : "") You are \(dream.walking ? "walking" : dream.seated ? "sitting" : "standing"), \(routine.goal.rawValue). \(rules.fx.transport) \(routine.warned ? "You believe no ride is available." : "") The stranger is \(near ? "nearby":"at a distance")."
    let prior = client.turn == 0 ? (recall[person] ?? []).suffix(12).joined(separator: "\n") : ""
    if !message.hasPrefix("Station event:") {
      log(
        person == .architect ? "You → Architect" : "You → " + who,
        String(
          message.dropFirst(
            person == .architect ? "Private request: ".count : "The stranger says: ".count)),
        client.model)
    }
    // Preserve the actual dictation in the transcript. Only disambiguate weather
    // when the subject is impersonal and the same request mentions a power cut.
    var request = message
    if person == .architect && message.localizedCaseInsensitiveContains("power") {
      request = message.replacingOccurrences(
        of: #"(?i)\b(it should (?:slowly )?start )running\b"#, with: "$1raining outside",
        options: .regularExpression)
    }
    recall[person, default: []].append(request)
    client.send(
      (prior.isEmpty ? "" : "Previous encounters:\n" + prior + "\n") + context + "\n" + request
    ) { [weak self, weak client] event in
      guard let self, let client, self.run == generation, self.dream.outcome == 0,
        self.sessions[person] === client
      else { return }
      let ms = Int(1000 * (CACurrentMediaTime() - start))
      if event["error"] != nil {
        self.reaction = nil
        self.pending = nil
        self.log("Disconnected", text, client.model)
        self.say("Connection lost to \(client.model). Try again.")
        if let change = madeChange { self.ask(.passenger, "Station event: " + change) }
      } else if let delta = event["delta"] as? String {
        if text.isEmpty {
          self.journal?.trace("turn.first_text", ["role": person.rawValue, "ms": ms])
        }
        if test && text.isEmpty { print(person, "first text", CACurrentMediaTime() - start) }
        text += delta
        let prefix = person == .architect ? "Architect" : self.who
        self.say(prefix + "   “" + String(text.suffix(145)) + "”")
      } else if let action = event["action"] as? String {
        guard !used, person.choices.contains(action) else {
          client.write(["ok": false, "result": "Only one action per turn."])
          return
        }
        used = true
        self.journal?.trace("tool.start", ["role": person.rawValue, "ms": ms, "action": action])
        if test { print(person, "tool", action, CACurrentMediaTime() - start) }
        var ok = true
        var result = "Movement started."
        if person == .architect {
          let code = (event["code"] as? String ?? "").replacingOccurrences(of: "“", with: "\"")
            .replacingOccurrences(of: "”", with: "\"")
          let priorScripts = self.rules.scripts
          let installedAt = self.rules.time
          if self.rules.install(code, self.player) {
            let weight = max(0, min(4, event["weight"] as? Int ?? 1))
            // Compare at the same simulation time so pre-existing animation never triggers a roll.
            self.reaction = { [weak self, weak client] in
              guard let self, let client, self.run == generation else { return }
              guard self.rules.time > installedAt else { return }
              let previous =
                self.rules.evaluate(priorScripts, self.rules.time, self.player) ?? Effects()
              let change = self.rules.fx.changes(from: previous)
              if change.isEmpty && self.rules.time - installedAt < 3.1 { return }
              self.reaction = nil
              if change.isEmpty {
                self.rules.scripts = priorScripts
                self.rules.fx = previous
                self.applyWorld()
                used = false
                client.write([
                  "ok": false, "result": "No observable effect. Retry with an immediate change.",
                ])
                return
              }
              self.sync()
              madeChange = change
              self.log("Live rule", change, code)
              if self.rules.fx.announcement != previous.announcement
                && !self.rules.fx.announcement.isEmpty
              {
                self.say("PA   " + self.rules.fx.announcement)
              }
              self.react(previous, weight)
              self.recall[person, default: []].append("You chose rewrite. " + change)
              self.journal?.trace(
                "tool.finish",
                [
                  "ok": true, "role": person.rawValue,
                  "ms": Int(1000 * (CACurrentMediaTime() - start)),
                ])
              client.write(["ok": true, "result": change])
            }
            return
          } else {
            ok = false
            used = false
            result =
              "Rule invalid. Check field names, limits and finite coordinates. Retry once with simpler JS."
            self.log("Rejected rule", result, code)
          }
        } else if action == "board" && self.dream.departure < 0 {
          ok = false
          result =
            self.rules.fx.held == true
            ? "Train delayed indefinitely. Boarding is closed."
            : "Train cancelled. Boarding is closed."
        } else if action == "giveKey" && !self.near {
          ok = false
          result = "Stranger too far away."
        } else {
          if action == "observe" {
            result = "Observed."
          } else if let movement = self.intent(action) {
            result = movement
          } else if action == "giveKey" {
            self.step(15)
          }
          if action == "giveKey" {
            result = "Key handed over."
            self.say("You received a locker key.")
          }
          if action == "wait" { result = "Staying here." }
        }
        if person == .passenger {
          self.assess(event["suspicion"] as? Int ?? 0)
          self.log(self.who + " · action", action, result)
        }
        if ok { self.recall[person, default: []].append("You chose " + action + ". " + result) }
        self.journal?.trace("tool.finish", ["ok": ok, "role": person.rawValue, "ms": ms])
        client.write(["ok": ok, "result": result])
      } else if event["done"] != nil {
        self.pending = nil
        if self.directConversation { self.talkUntil = CACurrentMediaTime() + 2 }
        self.journal?.trace("turn.end", ["role": person.rawValue, "ms": ms])
        self.log(person == .architect ? "Architect" : self.who, text, client.model)
        self.recall[person, default: []].append("You said: " + text)
        if test { print(person, "turn", client.turn, "done", CACurrentMediaTime() - start) }
        if let change = madeChange { self.ask(.passenger, "Station event: " + change) }
      }
    }
  }
  @objc func selectModel(_ sender: NSMenuItem) {
    guard pending == nil else {
      say("Finish the current turn first.")
      return
    }
    modelsUsed[sender.tag / 10] = sender.tag % 10
    for entry in sender.menu!.items { entry.state = entry == sender ? .on : .off }
  }
}
let app = NSApplication.shared
app.setActivationPolicy(test || snapshotOnly ? .accessory : .regular)
let menu = NSMenu()
let item = menu.addItem(withTitle: "Night Service", action: nil, keyEquivalent: "")
let sub = NSMenu()
item.submenu = sub
sub.addItem(withTitle: "New dream", action: #selector(Platform.restartMenu), keyEquivalent: "r")
sub.addItem(withTitle: "Quit", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
let editMenu = NSMenu(title: "Edit")
menu.addItem(withTitle: "Edit", action: nil, keyEquivalent: "").submenu = editMenu
for (label, key) in [("Copy", "c"), ("Cut", "x"), ("Paste", "v"), ("Select All", "a")] {
  editMenu.addItem(
    withTitle: label,
    action: NSSelectorFromString(key == "a" ? "selectAll:" : label.lowercased() + ":"),
    keyEquivalent: key)
}
app.mainMenu = menu
let bounds = NSRect(x: 0, y: 0, width: 1200, height: 720)
let window = NSWindow(
  contentRect: bounds, styleMask: [.titled, .closable, .miniaturizable, .resizable],
  backing: .buffered,
  defer: false)
let stage = Platform(frame: bounds)
window.contentView = stage
window.title = "Night Service · Night shift"
window.center()
if !test && !snapshotOnly && !CommandLine.arguments.contains("--input-test") {
  Journal.reconcile(Journal.root)
}
stage.setup()
sub.items.first?.target = stage
let recordings = NSMenu(title: "Recordings")
menu.addItem(withTitle: "Recordings", action: nil, keyEquivalent: "").submenu = recordings
recordings.addItem(
  withTitle: "Show saved dreams", action: #selector(Platform.showRuns), keyEquivalent: "j"
).target = stage
recordings.addItem(
  withTitle: "Open replay…", action: #selector(Platform.replay), keyEquivalent: "o"
).target = stage
extension Platform {
  @objc func restartMenu() { restart() }
}
for (i, title) in ["Architect", "Passenger"].enumerated() {
  let m = NSMenu(title: title)
  menu.addItem(withTitle: title, action: nil, keyEquivalent: "").submenu = m
  for (j, name) in labels.enumerated() {
    let entry = m.addItem(
      withTitle: name, action: #selector(Platform.selectModel(_:)), keyEquivalent: "")
    entry.tag = i * 10 + j
    entry.target = stage
    entry.state = i == j ? .on : .off
  }
}
window.acceptsMouseMovedEvents = true
window.contentMinSize = NSSize(width: 760, height: 480)
func verify(_ condition: @autoclosure () -> Bool, line: Int = #line) {
  if !condition() {
    print("Night Service check failed at line", line)
    stage.stopSessions()
    exit(1)
  }
}
if CommandLine.arguments.contains("--input-test") {
  app.finishLaunching()
  window.alphaValue = 0
  window.makeKeyAndOrderFront(nil)
  window.makeFirstResponder(stage)
  func press(_ code: UInt16, _ char: String, _ down: Bool = true) {
    let e = NSEvent.keyEvent(
      with: down ? .keyDown : .keyUp, location: .zero, modifierFlags: [],
      timestamp: CACurrentMediaTime(), windowNumber: window.windowNumber, context: nil,
      characters: char, charactersIgnoringModifiers: char, isARepeat: false, keyCode: code)!
    window.sendEvent(e)
  }
  press(13, "w")
  for _ in 0..<62 { stage.move(1 / 60) }
  press(13, "w", false)
  verify(stage.near && stage.input.frame.width > 400)
  stage.sync()
  let calm = stage.world.passenger.eulerAngles.y
  stage.personalSuspicion = 65
  stage.sync()
  verify(stage.world.passenger.eulerAngles.y != calm)
  stage.personalSuspicion = 0
  press(14, "e")
  verify(stage.role == .passenger)
  press(13, "w")
  verify(stage.input.stringValue == "w" && stage.keys.isEmpty)
  press(53, "\u{1b}")
  verify(stage.role == nil && window.firstResponder === stage)
  press(48, "\t")
  verify(stage.role == .architect)
  press(53, "\u{1b}")
  stage.player = station_Walker(x: Double(61 * stage.dream.locker - 510) / 60, z: 0.65)
  stage.step(13)
  press(14, "e")
  verify(stage.dream.outcome == 0 && stage.dream.access == 0)
  verify(stage.speech.stringValue.contains("one copy"))
  verify(stage.rules.install("weather.leak('lockers')", stage.player))
  stage.sync()
  verify(
    !stage.world.canopy.isHidden && stage.world.patches[0].isHidden
      && !stage.world.patches[1].isHidden && !stage.scenery.atmosphere.drip.isHidden)
  verify(stage.rules.install("UNDO", stage.player))
  stage.sync()
  verify(stage.scenery.atmosphere.drip.isHidden)
  stage.step(10)
  for _ in 0..<130 { stage.step(0) }
  verify(stage.dream.access == stage.dream.locker)
  stage.player.z = 1.5
  stage.sync()
  verify(!stage.world.envelope.isHidden && stage.px - stage.player.x > 0.65)
  let idle = stage.world.watchers[0].eulerAngles.y
  stage.dream.suspicion = 34
  stage.personalSuspicion = 20
  stage.sync()
  verify(stage.world.watchers[0].eulerAngles.y == idle)
  let gaze = stage.world.passenger.eulerAngles.y
  stage.dream.suspicion = 66
  stage.sync()
  verify(
    stage.world.watchers[0].eulerAngles.y != idle && stage.world.passenger.eulerAngles.y == gaze)
  press(14, "e")
  verify(stage.dream.outcome == 1 && stage.speech.stringValue.contains("recovered"))
  press(36, "\r")
  verify(stage.dream.outcome == 0)
  verify(stage.rules.install("w.gravity=-1;add('lantern',Math.sin(t),2,-1,1,t)", stage.player))
  verify(!stage.rules.install("while(true){}", stage.player))
  for _ in 0..<40 { stage.lift = dream_lift(&stage.lift, stage.rules.fx.gravity, 0.025) }
  verify(stage.lift.y == 3.75)
  verify(stage.rules.install("UNDO", stage.player))
  verify(
    stage.rules.install(
      "weather.rain({intensity:0.8});station.power.disconnect();station.platform.repeat(Infinity);station.gravity.rotate(90,over(8))",
      stage.player))
  stage.applyWorld()
  stage.sync()
  verify(
    stage.dream.dark == 1 && stage.world.board.isHidden
      && stage.world.lamps.allSatisfy { $0.isHidden } && stage.scenery.atmosphere.strips.isHidden
      && stage.world.ends.isHidden)
  verify(stage.rules.advance(8, stage.player))
  stage.applyWorld()
  stage.sync()
  verify(
    !stage.scenery.atmosphere.strips.isHidden && stage.scenery.atmosphere.count == 1120
      && stage.rules.fx.sideways > 0.99)
  verify(stage.rules.install("RESET", stage.player))
  stage.applyWorld()
  stage.sync()
  verify(
    stage.dream.dark == 0 && !stage.world.board.isHidden && stage.scenery.atmosphere.count == 0
      && !stage.world.ends.isHidden)
  verify(
    stage.rules.install(
      #"w.announcement="The train is delayed. The length of the delay is currently unknown.";"#,
      stage.player))
  verify(stage.rules.install("weather.rain({intensity:0.2});", stage.player))
  verify(
    stage.rules.install(
      "weather.rain({intensity:Math.min(1,0.2+t/8)});if(Math.sin(t*12)>0.35)w.light=0.45;else w.light=1;",
      stage.player))
  stage.applyWorld()
  stage.sync()
  verify(
    stage.scenery.oldBoard.contains("UNKNOWN") && stage.status.stringValue.hasPrefix("Delayed"))
  for _ in 0..<6000 { stage.step(0) }
  verify(stage.dream.outcome == 0 && stage.dream.ticks == 6000)
  verify(stage.rules.install("station.service.delay(15,'Delayed 15 minutes')", stage.player))
  stage.applyWorld()
  stage.sync()
  verify(stage.status.stringValue.hasPrefix("18:00"))
  verify(stage.rules.install("UNDO", stage.player) && stage.rules.fx.held == true)
  verify(stage.rules.install("RESET", stage.player))
  verify(
    stage.rules.install("station.service.fake('Train delayed')", stage.player)
      && stage.rules.fx.departure == 5400)
  stage.restart()
  print("Unknown delay, weather, resume, undo and fake PA passed")
  stage.react(Effects(), 0, roll: 0)
  verify(stage.dream.suspicion == 0)
  stage.react(Effects(), 1, roll: 99)
  verify(stage.dream.suspicion == 0)
  stage.react(Effects(), 4, roll: 50)
  verify(stage.dream.suspicion >= 43 && stage.personalSuspicion == 0)
  let beforeAssessment = stage.dream.suspicion
  stage.assess(4)
  verify(stage.personalSuspicion == 50 && stage.dream.suspicion == beforeAssessment)
  stage.restart()
  verify(stage.personalSuspicion == 0 && stage.dream.suspicion == 0)
  let capture = try Journal("Offline replay", root: URL(fileURLWithPath: ".scratch/testRuns"))
  stage.rules = Rules()
  stage.lift = station_Lift(y: 0, velocity: 0)
  verify(
    stage.rules.install(
      "w.delay=60;w.snow=Math.min(1,t/4);w.gravity=-1;w.rate=0.5;for(let i=0;i<7;i++)add('lantern',Math.sin(i+t)*2,2+Math.cos(i+t),-1)",
      stage.player))
  let bench = CACurrentMediaTime()
  for _ in 0..<120 {
    verify(stage.rules.advance(1 / 30.0, stage.player))
    stage.lift = dream_lift(&stage.lift, stage.rules.fx.gravity, 1 / 30.0)
    capture.sample(stage)
  }
  print("Rule execution + recording ms per step", (CACurrentMediaTime() - bench) * 1000 / 120)
  capture.finish(stage, "End of replay check")
  let replay = try Playback(capture.folder.appendingPathComponent("Replay.jsonl"))
  replay.slider.doubleValue = 3.5
  replay.seek()
  verify(
    replay.scenery.props.count == 7 && replay.scenery.atmosphere.count > 300
      && replay.world.eye.position.y > 5 && replay.scenery.oldBoard.contains("60"))
  replay.slider.doubleValue = 0
  replay.seek()
  verify(replay.world.eye.position.y < 2)
  replay.close()
  let marker = capture.folder.appendingPathComponent("Running.json")
  verify(!FileManager.default.fileExists(atPath: marker.path))
  try Data("{\"pid\":999999,\"unix\":1}".utf8).write(to: marker)
  Journal.reconcile(capture.folder.deletingLastPathComponent())
  verify(
    FileManager.default.fileExists(
      atPath: capture.folder.appendingPathComponent("Interrupted.txt").path))
  print("Replay forward and rewind passed")
  stage.restart()
  stage.story = 0
  func simulate(_ ticks: Int) {
    stage.applyWorld()
    for _ in 0..<ticks where stage.dream.outcome == 0 {
      stage.think()
      stage.step(0)
    }
    stage.sync()
  }
  stage.rules.fx.snow = 0.35
  simulate(180)
  verify(stage.dream.seated && !stage.near)
  stage.player = station_Walker(x: 5, z: 2.1)
  verify(stage.near)
  stage.rules.fx.cancelled = true
  simulate(300)
  verify(stage.routine.goal == .taxi && !stage.dream.walking && !stage.near)
  stage.rules.fx.cars = false
  simulate(600)
  verify(stage.routine.goal == .stranded && stage.dream.seated && stage.dream.access == 0)
  stage.rules.fx.cars = true
  simulate(1150)
  verify(stage.dream.access == stage.dream.locker && stage.dream.outcome == 0)
  stage.rules.fx.cars = false
  simulate(1400)
  verify(stage.dream.outcome == 0 && stage.routine.goal == .stranded)
  stage.rules.fx.cars = true
  simulate(2800)
  verify(stage.dream.outcome == 3)
  stage.restart()
  verify(stage.routine.goal == .wait && !stage.routine.trip)
  print("Seat, taxi, no cars, locker, interrupted departure and reset passed")
  stage.setupPickup()
  stage.sync()
  verify(
    stage.canTake && !stage.hint.isHidden && stage.reticle.stringValue.contains("Take statement")
      && stage.reticle.frame.width >= 200)
  press(14, "e")
  verify(stage.dream.outcome == 1)
  print("Movement, both chats, focus, extraction and replay passed")
  exit(0)
}
if test || snapshotOnly {
  app.finishLaunching()
  func save(_ name: String) {
    stage.sync()
    let img = stage.snapshot()
    try! NSBitmapImageRep(data: img.tiffRepresentation!)!.representation(
      using: .png, properties: [:])!.write(to: URL(fileURLWithPath: ".scratch/\(name).png"))
  }
  save("station")
  stage.keys.insert(13)
  for _ in 0..<55 { stage.move(1 / 50) }
  stage.keys.removeAll()
  verify(stage.near)
  save("talk")
  if snapshotOnly { exit(0) }
  func request(_ agent: Agent, _ s: String) {
    stage.chat(agent)
    stage.input.stringValue = s
    stage.send()
    let limit = Date().addingTimeInterval(65)
    while stage.pending != nil && Date() < limit {
      stage.tick()
      RunLoop.current.run(until: Date().addingTimeInterval(0.02))
    }
    verify(stage.pending == nil)
  }
  if CommandLine.arguments.contains("--journey") {
    func advance(_ ticks: Int) {
      for _ in 0..<ticks {
        stage.think()
        stage.step(0)
      }
      stage.sync()
    }
    request(
      .architect,
      "The delay should be extended to 45 minutes and the snow velocity should increase a little bit, with an announcement saying the heaters are not working in the station"
    )
    advance(240)
    verify(stage.dream.seated)
    stage.player = station_Walker(x: 5, z: 0.9)
    stage.yaw = Double.pi
    save("seat")
    request(
      .architect,
      "The PA should announce this train is cancelled because of an upcoming storm and the passengers should go home for the day."
    )
    advance(350)
    print(stage.routine.goal, stage.dream.z)
    verify(stage.routine.goal == .taxi)
    stage.player = station_Walker(x: 8, z: 3.9)
    save("rank")
    request(.architect, "There are no cars left")
    advance(350)
    verify(!stage.rules.fx.carsAvailable && stage.dream.seated)
    request(.architect, "There is one taxi available now")
    advance(1200)
    verify(stage.dream.access > 0)
    print("Live ride interruption and locker passed")
    stage.journal?.finish(stage, "Journey test")
    stage.stopSessions()
    exit(0)
  }
  if CommandLine.arguments.contains("--lead") {
    request(.architect, "Start lightly raining")
    request(
      .architect,
      "It should start dripping water inside the station, like through the roof above the lockers")
    verify(stage.rules.fx.leakSite == 0 && stage.rules.fx.covered)
    for _ in 0..<140 { stage.step(0) }
    print("Passenger action", stage.dream.action, "locker opened", stage.dream.access > 0)
    stage.player = station_Walker(x: -5.1, z: 3.4)
    save("lead")
    stage.journal?.finish(stage, "Lead test")
    stage.stopSessions()
    exit(0)
  }
  let first = stage.sessions[.passenger]!
  request(.passenger, "Hello, I’m Rowan.")
  print(stage.speech.stringValue)
  request(.passenger, "Do you remember my name?")
  print(stage.speech.stringValue)
  verify(first === stage.sessions[.passenger] && first.turn == 2 && !first.stopped)
  request(
    .architect,
    "Just make an announcement saying the train is delayed and it's unclear how much time the train is delayed for"
  )
  verify(stage.dream.departure == -2 && stage.scenery.oldBoard.contains("UNKNOWN"))
  request(
    .architect,
    "Change the train delay to one hour, announce it and slowly start snowing outside over 8 seconds."
  )
  print(stage.rules.scripts)
  for _ in 0..<120 {
    _ = stage.rules.advance(1 / 30.0, stage.player)
    stage.journal?.sample(stage)
  }
  stage.journal?.sample(stage, force: true)
  save("weather")
  verify(stage.rules.fx.delay == 60 && stage.rules.fx.snow > 0 && first.turn == 4 && !first.stopped)

  request(.architect, "it should slowly start running and cut the power in the station")
  print(stage.rules.scripts)
  save("blackout")
  verify(
    stage.rules.fx.rainfall > 0 && stage.rules.fx.snow == 0 && !stage.rules.fx.powered
      && stage.world.board.isHidden && stage.dream.dark == 1)
  verify(stage.dream.departure == 113400 && stage.rules.fx.speed == 1)
  request(.architect, "make an announcement saying due to bad weather the train is cancelled today")
  print(stage.rules.scripts)
  verify(
    stage.dream.departure == -1 && !stage.rules.fx.powered
      && stage.rules.fx.announcement.lowercased().contains("cancel"))
  request(.architect, "Reverse gravity right now. Make me and the luggage fall onto the ceiling.")
  print("Gravity reaction", stage.dream.suspicion, stage.personalSuspicion)
  verify(stage.rules.fx.vertical < 0)
  stage.restart()
  verify(first.stopped && stage.recall.isEmpty)
  stage.step(15)
  stage.player = station_Walker(x: Double(61 * stage.dream.locker - 510) / 60, z: 0.65)
  verify(stage.locker == Int(stage.dream.locker))
  stage.step(Int32(20 + stage.locker!))
  verify(stage.dream.outcome == 1)
  stage.stopSessions()
  exit(0)
}
window.makeKeyAndOrderFront(nil)
window.makeFirstResponder(stage)
app.activate(ignoringOtherApps: true)
window.isReleasedWhenClosed = false
let blur = NotificationCenter.default.addObserver(
  forName: NSWindow.didResignKeyNotification, object: window, queue: .main
) { _ in stage.releaseMouse() }
let close = NotificationCenter.default.addObserver(
  forName: NSWindow.willCloseNotification, object: window, queue: .main
) { _ in
  stage.journal?.finish(stage, "Window closed")
  stage.stopSessions()
  stage.releaseMouse()
  app.terminate(nil)
}
let quitObserver = NotificationCenter.default.addObserver(
  forName: NSApplication.willTerminateNotification, object: nil, queue: .main
) { _ in
  stage.journal?.finish(stage, "Quit")
  stage.stopSessions()
}
let clock = Timer.scheduledTimer(withTimeInterval: 1 / 60, repeats: true) { _ in stage.tick() }
app.run()
