import AppKit
import SceneKit

let checking = CommandLine.arguments.contains("--test")
func rgb(_ n: Int) -> NSColor {
  NSColor(
    srgbRed: CGFloat(n >> 16 & 255) / 255, green: CGFloat(n >> 8 & 255) / 255,
    blue: CGFloat(n & 255) / 255, alpha: 1)
}
func label(_ size: Double, _ gold: Bool = false) -> NSTextField {
  let f = NSTextField(labelWithString: "")
  f.font = NSFont.systemFont(ofSize: size, weight: .medium)
  f.textColor = rgb(gold ? 0xffdc92 : 0xfff4dc)
  f.backgroundColor = rgb(0x17111c).withAlphaComponent(0.86)
  f.drawsBackground = true
  f.alignment = .center
  f.maximumNumberOfLines = 8
  f.lineBreakMode = .byWordWrapping
  return f
}
final class Game: SCNView, NSTextFieldDelegate {
  let hall = Hall(), cameraNode = SCNNode(), propRoot = SCNNode()
  lazy var routes = Routes(hall)
  var dream = Dream(seed: 0)
  var nextHeatRoute = 0.0
  var guessAt = 0.0
  var pursuit = Pursuit()
  var director = Director()
  let physics = Dynamics()
  let echoes = Afterglow()
  var feet = 0.0, verticalSpeed = 0.0
  var pace = 0.0, stridePhase = 0.0, velocity = Point.zero
  let status = label(14, true), objective = label(16), speech = label(18), hint = label(15, true),
    nameplate = label(15), dot = label(15), book = label(18), input = NSTextField()
  var p = Point(0, 7.5), pitch = -0.06, yaw = 0.0, keys = Set<UInt16>(), paused = false,
    captured = false, skip = false, recapture = false
  var r = reception_start(2, 9000), people = [Person](), mood = Mood(),
    latest = "The reception is beginning.", elapsed = 0.0, acc = 0.0, last = CACurrentMediaTime(),
    until = 0.0, lastSample = -1.0
  var transcript: FileHandle?, frames: FileHandle?, sessions = [Int: Session](),
    queued = [Int: String](), channel: Int?, selection: Int?, focus: Int?, notes = [String](),
    opened = Set<String>(), started = false
  override var acceptsFirstResponder: Bool { true }
  func setup() {
    scene = hall.scene
    hall.scene.rootNode.addChildNode(echoes.root)
    cameraNode.camera = SCNCamera()
    Prism.camera(cameraNode.camera!)
    cameraNode.camera?.fieldOfView = 59
    cameraNode.camera?.zNear = 0.05
    cameraNode.camera?.zFar = 160
    hall.scene.rootNode.addChildNode(cameraNode)
    hall.scene.rootNode.addChildNode(propRoot)
    pointOfView = cameraNode
    preferredFramesPerSecond = 60
    isPlaying = true
    for v in [status, objective, speech, hint, nameplate, dot, input, book] { addSubview(v) }
    dot.stringValue = "·"
    dot.drawsBackground = false
    input.isHidden = true
    input.font = NSFont.systemFont(ofSize: 19)
    input.delegate = self
    for i in 0..<40 {
      let a = Person(i, .zero)
      if i < 8 { a.model.node.enumerateChildNodes { n, _ in n.categoryBitMask = 2 } }
      people.append(a)
      hall.scene.rootNode.addChildNode(a.model.node)
    }
    func evidence(
      _ x: Double, _ y: Double, _ z: Double, _ w: Double, _ h: Double, _ depth: Double, _ shade: Int
    ) {
      let shape = SCNBox(width: w, height: h, length: depth, chamferRadius: min(0.04, h / 4))
      let mat = SCNMaterial()
      mat.diffuse.contents = rgb(shade)
      shape.materials = [mat]
      let node = SCNNode(geometry: shape)
      node.position = SCNVector3(x, y, z)
      hall.scene.rootNode.addChildNode(node)
    }
    for (index, x) in [1.2, 2.05].enumerated() {
      let bag = Assets.spawn("case", seed: index)!
      bag.position = SCNVector3(x, 0, 13)
      bag.eulerAngles.y = index == 0 ? 0.18 : -0.32
      hall.scene.rootNode.addChildNode(bag)
      hall.solid(x, 13, 0.55, 0.43)
      hall.contact(x, 13, 0.87, 0.63)
    }
    evidence(0.8, 0.055, -13, 0.72, 0.065, 0.53, 0xfff4df)
    evidence(1.08, 0.13, -12.79, 0.24, 0.13, 0.09, 0xefad56)
    evidence(23.54, 0.018, -1.75, 0.36, 0.008, 0.245, 0xffecbc)
    let override = ProcessInfo.processInfo.environment["DREAM_SEED"].flatMap(UInt32.init)
    restart(override ?? (checking ? 42 : Dream.makeSeed(for: 0)))
  }
  override func layout() {
    super.layout()
    let w = bounds.width
    let h = bounds.height
    let c = w / 2
    let b = min(w - 60, 760)
    status.frame = NSRect(x: 20, y: h - 44, width: 435, height: 25)
    objective.frame = NSRect(x: 20, y: h - 73, width: 435, height: 28)
    dot.frame = NSRect(x: c - 8, y: h / 2 - 10, width: 16, height: 20)
    nameplate.frame = NSRect(x: c - 158, y: h / 2 + 44, width: 316, height: 25)
    speech.frame = NSRect(x: c - b / 2, y: 97, width: b, height: 64)
    hint.frame = NSRect(x: c - 305, y: 26, width: 610, height: 26)
    input.frame = NSRect(x: c - b / 2, y: 55, width: b, height: 36)
    book.frame = NSRect(x: c - 345, y: h / 2 - 172, width: 690, height: 344)
  }
  func stop() {
    for s in sessions.values { s.stop() }
    sessions.removeAll()
    queued.removeAll()
    try? transcript?.close()
    try? frames?.close()
  }
  func restart(_ seed: UInt32? = nil) {
    stop()
    release()
    closeChat()
    selection = nil
    paused = false
    started = false
    elapsed = 0
    lastSample = -1
    acc = 0
    until = 0
    p = Point(0, 7.5)
    pitch = -0.06
    yaw = 0
    let key =
      seed ?? (checking ? 42 : Dream.makeSeed(for: (dream.index + 1) % Mission.catalog.count))
    dream = Dream(seed: key)
    director = Director(pending: dream.mission.schedule.cues)
    r = reception_start(Int32(dream.answer), Int32(dream.mission.schedule.seconds * 30))
    nextHeatRoute = 0
    guessAt = 0
    pursuit = Pursuit()
    hall.ignition.reset()
    hall.furnish(dream)
    feet = 0
    verticalSpeed = 0
    mood = Mood()
    mood.snow = dream.snow
    velocity = .zero
    stridePhase = 0
    pace = 0
    hall.partition.restore()
    hall.obstacles = []
    hall.rectangles = []
    propRoot.childNodes.forEach { $0.removeFromParentNode() }
    echoes.reset()
    hall.air.reset()
    physics.reset(hall, propRoot)
    routes = Routes(hall)
    guard playable() else {
      if key != 42 {
        restart(42)
        return
      }
      fatalError("Default venue unreachable")
    }
    notes = []
    opened = []
    latest = "Guests are arriving."
    journal()
    var state = key
    func roll(_ n: Int) -> Int {
      state = state &* 22_695_477 &+ 1
      return Int(state >> 8) % n
    }
    var occupied = Set<Int>()
    for (i, a) in people.enumerated() {
      let starts = [
        Point(0, 3.3), Point(-1.6, 2.4), Point(5, 0), Point(-5, 0), Point(2.5, 1.5), Point(-3, -3),
        Point(-8, 1), Point(1, 12),
      ]
      var id = routes.nearest(
        i < 8 ? starts[i] : Point(Double(roll(37) - 18) * 0.5, Double(roll(29) - 14) * 0.5))
      while occupied.contains(id)
        || (i >= 8 && abs(routes.point(id).x) < 2 && routes.point(id).y > 1)
      { id = routes.nearest(Point(Double(roll(37) - 18) * 0.5, Double(roll(29) - 14) * 0.5)) }
      occupied.insert(id)
      a.pos = routes.point(id)
      a.route = []
      a.anxiety = 0
      a.escape = nil
      a.pendingObservation = nil
      a.directedUntil = 0
      a.epoch += 1
      a.follow = nil
      a.activity = "Greeting guests"
      a.speakingUntil = 0
      a.dancing = false
      a.yaw = i == 0 ? 0 : atan2(-a.pos.x, -a.pos.y) + (Double(roll(160)) * 0.01 - 0.8)
      a.next = i == 0 ? 13 : i < 8 ? Double.random(in: 14...34) : Double.random(in: 2...16)
    }
    if !checking {
      _ = try? session(-1)
      _ = try? session(0)
    }
    say(dream.mission.intro + "\n" + dream.mission.lead, 12)
    movePeople(0)
    echoes.capture(people, p, 0, 0)
    sync()
  }
  func say(_ s: String, _ duration: Double = 7) {
    speech.stringValue = s
    until = elapsed + duration
    speech.isHidden = false
  }
  func playable() -> Bool {
    guard dream.witness != dream.answer, dream.identity(dream.witness).contains(names[dream.answer])
    else { return false }
    return places.values.allSatisfy { dest in
      let goal = routes.point(routes.nearest(dest))
      return distance(goal, dest) < 1.6 && routes.nav.path(p, goal) != nil
    }
  }
  func clue() {
    for (place, line) in dream.mission.clues
    where !opened.contains(place)
      && distance(p, place == "suites" ? Point(23.54, -1.75) : places[place]!) < 3.7
    {
      let text = dream.fill(line)
      opened.insert(place)
      notes.append(text)
      record("Evidence", text)
      say(text, 9)
    }
  }
  func sync() {
    cameraNode.position = SCNVector3(p.x, 1.63 + feet + 0.018 * pace * sin(stridePhase * 2), p.y)
    cameraNode.eulerAngles = SCNVector3(
      pitch, yaw, 0.075 * max(0, (pursuit.immuneUntil - elapsed - 1.43) / 0.27))
    hall.update(elapsed, mood.dark, mood.balcony)
    hall.footlights.update(elapsed, mood.dark, director, people)
    for case let dragon as Dragon in propRoot.childNodes { dragon.animate(elapsed) }
    let seconds = max(0, Int(r.deadline - r.ticks + 29) / 30)
    status.stringValue = String(
      format: "%02d:%02d    %@     Dream %d%%     Mira %d%%", seconds / 60, seconds % 60,
      situationTitle,
      r.tension, people[0].anxiety)
    if !pursuit.hunters.isEmpty {
      status.stringValue = String(
        format: "%02d:%02d     Hunted     Hits %d/3     Dream %d%%", seconds / 60, seconds % 60,
        pursuit.hits, r.tension)
    }
    objective.stringValue = dream.mission.question + "     N  ·  Notes & answer"
    var best = 100.0
    focus = nil
    for i in 0..<8 {
      let v = people[i].pos - p
      let l = hypot(v.x, v.y)
      let aim = (-sin(yaw) * v.x - cos(yaw) * v.y) / max(0.001, l)
      guard l < 6, aim > 0.72,
        (1..<30).allSatisfy({ k in
          let at = p + v * (Double(k) / 30)
          return hall.clear(at.x, at.y)
        })
      else { continue }
      let score = l + 9 * (1 - aim)
      if score < best {
        best = score
        focus = i
      }
    }
    nameplate.isHidden = focus == nil || channel != nil || selection != nil
    if let i = focus {
      nameplate.stringValue =
        names[i] + "    /    " + jobs[i] + (distance(p, people[i].pos) < 3.5 ? "     E  Talk" : "")
    }
    speech.isHidden = elapsed > until
    book.isHidden = selection == nil
    if let choice = selection {
      let clues =
        notes.isEmpty
        ? dream.mission.lead
        : notes.suffix(3).joined(separator: "\n")
      let action =
        elapsed < guessAt
        ? "Resume for \(Int(ceil(guessAt-elapsed)))s to guess again."
        : (choice < 2
          ? "Choose a number. A wrong guess costs 35%." : "Return   ·   Name " + names[choice])
      book.stringValue =
        "\n" + dream.mission.title + "    ·    " + String(dream.seed) + "\n\n" + clues
        + "\n\n" + dream.mission.question
        + "\n\n1   Ada       2   Nico       3   Tess       4   Leon\n\n"
        + action
        + "\n\nEsc    Back"
    }
    if r.outcome != 0 {
      hint.stringValue = "Return   ·   New dream"
      nameplate.isHidden = true
      book.isHidden = true
    } else if let channel {
      hint.stringValue = channel < 0 ? "Architect    ·    Private" : "Speaking to " + names[channel]
    } else if paused {
      hint.stringValue =
        "Paused    ·    Space  Jump    Shift  Sprint    Click  Resume    R  New dream"
    } else {
      hint.stringValue =
        captured
        ? "E   Talk       Tab   Architect       N   Notes"
        : "WASD   Walk      Click   Look      E   Talk      Tab   Architect      N   Notes"
    }
  }
  // Keep the camera outside the bride's train, the guest silhouettes and thin scenery.
  func walk(_ displacement: Point) {
    let count = max(1, Int(ceil(hypot(displacement.x, displacement.y) / 0.045)))
    let step = displacement / Double(count)
    func free(_ q: Point) -> Bool {
      feet <= headroom(q) && hall.clear(q.x, q.y)
        && !people.contains {
          let d = distance($0.pos, q)
          return d < $0.clearance && d < distance($0.pos, p)
        }
    }
    for _ in 0..<count {
      if free(Point(p.x + step.x, p.y)) { p.x += step.x }
      if free(Point(p.x, p.y + step.y)) { p.y += step.y }
    }
  }
  func tick() {
    let now = CACurrentMediaTime()
    let dt = min(0.065, now - last)
    last = now
    guard window?.isKeyWindow == true, !paused, selection == nil, r.outcome == 0 else { return }
    if started { elapsed += dt }
    if started {
      acc += dt
      while acc >= 1 / 30.0 {
        step(0)
        acc -= 1 / 30.0
      }
      if r.outcome != 0 {
        sync()
        return
      }
    }
    func k(_ key: UInt16) -> Double { keys.contains(key) ? 1 : 0 }
    yaw += (k(123) - k(124)) * dt * 2.2
    let f = k(13) + k(126) - k(1) - k(125)
    let s = k(2) - k(0)
    let amount = (NSEvent.modifierFlags.contains(.shift) ? 5.6 : 2.75) / max(1, hypot(f, s))
    let target = Point(s * cos(yaw) - f * sin(yaw), -f * cos(yaw) - s * sin(yaw)) * amount
    velocity += (target - velocity) * (1 - exp(-dt * 18))
    integrateJump(dt)
    bumpStand(dt)
    let before = p
    walk(velocity * dt)
    let travel = feet > 0 ? 0 : distance(before, p)
    let step = Int(stridePhase / .pi)
    stridePhase += travel * .pi / 0.93
    pace += (min(1, travel / max(0.001, dt * 2.75)) - pace) * min(1, dt * 12)
    if step != Int(stridePhase / .pi), p.y < -8, mood.snow > 0 {
      hall.air.burst(hall.scene.rootNode, at: SCNVector3(p.x, 0.08, p.y), stone: false)
    }
    physics.advance(dt, p, feet: feet)
    advanceFire(dt)
    hall.air.snowfall.update(dt, mood.snow, mood.gravity, mood.balcony)
    Water.update(dt, gravity: mood.gravity)
    if started {
      movePeople(dt)
      echoes.capture(people, p, elapsed, r.tension)
      clue()
    }
    sync()
    logFrame()
  }
  func release() {
    velocity = .zero
    keys.removeAll()
    if captured {
      CGAssociateMouseAndMouseCursorPosition(1)
      NSCursor.unhide()
      captured = false
    }
  }
  func grab() {
    guard !captured && !checking && window?.isKeyWindow == true else { return }
    if CGAssociateMouseAndMouseCursorPosition(0) == .success {
      NSCursor.hide()
      skip = true
      captured = true
    }
  }
  override func mouseDown(with event: NSEvent) {
    guard channel == nil, selection == nil, r.outcome == 0 else { return }
    paused = false
    started = true
    window?.makeFirstResponder(self)
    grab()
  }
  override func mouseMoved(with e: NSEvent) {
    guard captured else { return }
    if skip {
      skip = false
      return
    }
    yaw -= Double(e.deltaX) * 0.0032
    pitch = max(-1.35, min(1.35, pitch - Double(e.deltaY) * 0.0032))
  }
  override func mouseDragged(with e: NSEvent) { mouseMoved(with: e) }
  override func keyUp(with e: NSEvent) { keys.remove(e.keyCode) }
  override func keyDown(with e: NSEvent) {
    guard !e.isARepeat else { return }
    let k = e.keyCode
    if r.outcome != 0 {
      if k == 36 { restart() }
      return
    }
    if let choice = selection {
      if let index = [18, 19, 20, 21].firstIndex(of: Int(k)) { selection = index + 2 }
      if k == 36 && choice >= 2 && elapsed >= guessAt {
        guessAt = elapsed + 12
        record("Accusation", names[choice])
        selection = nil
        step(Int32(100 + choice))
        if r.outcome == 0 && pursuit.hunters.isEmpty { say("Wrong guest. The dream is watching.") }
      }
      if k == 53 || k == 45 { selection = nil }
      if selection == nil && recapture && r.outcome == 0 { grab() }
      sync()
      return
    }
    if k == 53 {
      paused.toggle()
      release()
      sync()
      return
    }
    if paused && k == 15 {
      restart()
      return
    }
    guard !paused else { return }
    started = true
    if k == 45 {
      recapture = captured
      release()
      selection = 0
      sync()
      return
    }
    if k == 48 || k == 14 {
      if k == 14 && (focus == nil || distance(p, people[focus!].pos) >= 3.5) {
        say("Walk closer and face a named guest.", 2)
        return
      }
      channel = k == 48 ? -1 : focus
      recapture = captured
      release()
      input.isHidden = false
      input.placeholderString = k == 48 ? "Change the wedding…" : "Say something…"
      window?.makeFirstResponder(input)
      sync()
      return
    }
    if k == 49 {
      if feet == 0 && verticalSpeed == 0 { verticalSpeed = 3.45 }
      return
    }
    keys.insert(k)
  }
  func closeChat() {
    channel = nil
    input.stringValue = ""
    input.isHidden = true
    window?.makeFirstResponder(self)
    if recapture && r.outcome == 0 { grab() }
    recapture = false
  }
  func control(_ control: NSControl, textView: NSTextView, doCommandBy command: Selector) -> Bool {
    if command == #selector(NSResponder.cancelOperation(_:)) {
      closeChat()
      return true
    }
    if command == #selector(NSResponder.insertNewline(_:)), let i = channel {
      let message = String(
        input.stringValue.trimmingCharacters(in: .whitespacesAndNewlines).prefix(550))
      closeChat()
      if !message.isEmpty { ask(i, message) }
      return true
    }
    return command == #selector(NSResponder.insertTab(_:))
  }
}
let app = NSApplication.shared
app.setActivationPolicy(checking ? .accessory : .regular)
let menu = NSMenu()
let sub = NSMenu()
let edit = NSMenu()
menu.addItem(withTitle: "Game", action: nil, keyEquivalent: "").submenu = sub
sub.addItem(withTitle: "Quit", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
menu.addItem(withTitle: "Edit", action: nil, keyEquivalent: "").submenu = edit
for (title, k) in [("Copy", "c"), ("Paste", "v"), ("Cut", "x"), ("Select All", "a")] {
  edit.addItem(
    withTitle: title,
    action: NSSelectorFromString(k == "a" ? "selectAll:" : title.lowercased() + ":"),
    keyEquivalent: k)
}
app.mainMenu = menu
let rect = NSRect(x: 0, y: 0, width: 1280, height: 800)
let window = NSWindow(
  contentRect: rect, styleMask: [.titled, .resizable, .miniaturizable, .closable],
  backing: .buffered, defer: false)
let game = Game(frame: rect)
window.contentView = game
window.title = "After the Vows  ·  The Grand Hotel"
window.acceptsMouseMovedEvents = true
window.contentMinSize = NSSize(width: 800, height: 530)
window.center()
game.setup()
if checking {
  app.finishLaunching()
  func verify(_ b: Bool, _ line: Int = #line) {
    if !b {
      print("Check failed", line)
      game.stop()
      exit(1)
    }
  }
  for (name, point) in places {
    let path = game.routes.path(game.p, point)
    print(name, path.count)
    verify(!path.isEmpty)
  }
  func shot(_ name: String) {
    game.sync()
    let pic = game.snapshot()
    try? NSBitmapImageRep(data: pic.tiffRepresentation!)?.representation(
      using: .png, properties: [:])?.write(to: URL(fileURLWithPath: ".scratch/" + name + ".png"))
  }
  shot("arrival")
  if CommandLine.arguments.contains("--people") {
    checkCast(game, shot)
    game.restart(1737324)
  }
  if CommandLine.arguments.contains("--situations") {
    checkSituations(game, shot)
    game.restart()
  }
  if CommandLine.arguments.contains("--world") {
    game.walk(Point(0, -6))
    let separation = distance(game.p, game.people[0].pos)
    print("Bride clearance", separation)
    verify(separation >= 0.95 && separation < 1.02)
    shot("bride-stop")
    verify(game.focus == 0)
    game.yaw = .pi
    game.walk(Point(0, 7))
    print("Garage stop", game.p.y)
    verify(game.p.y > 8.52 && game.p.y <= 8.58)
    verify(game.cameraNode.camera!.zNear < 8.8 - game.p.y)
    shot("garage-stop")
    game.p = Point(0, 7.5)
    game.yaw = 0
  }
  game.p = Point(0, 4.9)
  game.pitch = -0.17
  shot("portrait")
  game.pitch = -0.06
  game.p = Point(0, 7.5)
  if CommandLine.arguments.contains("--world") {
    game.p = Point(0, -9.25)
    game.pitch = -0.32
    shot("garden")
    game.p = Point(1.8701, -11.0098)
    game.yaw = 11.3984
    game.pitch = -0.3224
    shot("fountain")
    game.p = Point(0.2, -10.45)
    game.pitch = -0.05
    shot("plume")
    for _ in 0..<10 { Water.update(0.05, gravity: 0.2) }
    shot("fountain-low")
    Water.update(0.05, gravity: 1)
    let basin = Basin()
    for g in [1.0, 0.2, 4.0, 0.0, 1.0] {
      for _ in 0..<45 { _ = basin.advance(0.05, gravity: g) }
      verify(basin.energy.isFinite && basin.energy < 10000)
      if g > 0 { verify(basin.energy > 0) }
    }
    game.p = Point(-19.885, 0.01)
    game.yaw = 3.9008
    game.pitch = -0.0216
    shot("buffet")
    game.p = Point(-8.325, -10.262)
    game.yaw = 5.088
    game.pitch = -0.0248
    shot("tree")
    game.p = Point(-3.921, -0.4946)
    game.yaw = 12.4864
    game.pitch = -0.0888
    shot("wick")
    game.p = Point(-19.708, -12.792)
    game.yaw = -1.888
    game.pitch = -0.092
    shot("facade")
    for s in [-1.0, 1.0] {
      game.p = Point(15 * s, -12.5)
      game.yaw = -s * .pi / 2
      game.walk(Point(s * 12, 0))
      verify(abs(game.p.x) < 23.66)
      game.p = Point(15 * s, -12.5)
      shot(s < 0 ? "west-rail" : "east-rail")
    }
    game.p = Point(0, 4.6)
    game.yaw = .pi
    game.pitch = 0.02
    shot("screen")
    game.p = Point(18.9, -1.75)
    game.yaw = -.pi / 2
    game.pitch = -0.055
    shot("suites")
    game.p = Point(21.8, -1.75)
    shot("suite302")
    game.p = Point(2.7, 10.1)
    game.yaw = -2.37
    game.pitch = -0.23
    shot("cars")
    game.p = Point(1.65, 11.45)
    game.yaw = .pi
    game.pitch = -0.53
    shot("bags")
    game.pitch = -0.32
    game.p = Point(-12, 0)
    game.yaw = 1.57
    shot("kitchen")
    game.p = Point(0, 7.5)
    game.pitch = -0.06
    game.yaw = 0
    let start = game.people[0].pos
    game.go(0, start + Point(2.5, 0), "Crossing the aisle")
    for i in 0..<9 {
      game.movePeople(0.052)
      game.echoes.capture(game.people, game.p, Double(i) * 0.052, 0)
    }
    shot("echo")
    game.restart()
  }
  if CommandLine.arguments.contains("--gpu") { profile(game) }
  game.pitch = -0.34
  game.yaw = 0.76
  shot("floor")
  game.hall.mirror.reflectivity = 0
  shot("matte")
  game.hall.mirror.reflectivity = 0.44
  game.pitch = -0.06
  game.yaw = 0
  if CommandLine.arguments.contains("--bench") {
    let field = game.hall.scene.rootNode.childNode(withName: "PointField", recursively: true)!
    let reflect = game.hall.mirror.reflectivity
    for mode in 0...2 {
      let hidden = mode == 0
      game.hall.mirror.reflectivity = mode == 2 ? reflect : 0
      field.isHidden = hidden
      shot(["without", "with", "reflected"][mode])
      var times = [Double]()
      for _ in 0..<15 {
        let start = CACurrentMediaTime()
        _ = game.snapshot()
        times.append((CACurrentMediaTime() - start) * 1000)
      }
      print("snapshot ms", mode, times.sorted()[7])
    }
    let images = ["with", "without"].map {
      try! Data(contentsOf: URL(fileURLWithPath: ".scratch/" + $0 + ".png"))
    }
    verify(images[0] != images[1])
    var bytes = Data()
    let batches = PointField.build()
    for b in batches { b.xyz.withUnsafeBytes { bytes.append(contentsOf: $0) } }
    for b in batches { b.rgba.withUnsafeBytes { bytes.append(contentsOf: $0) } }
    try! bytes.write(to: URL(fileURLWithPath: ".scratch/points.bin"))
  }
  if CommandLine.arguments.contains("--world") {
    func change(_ js: String) {
      guard let d = evaluate(js, game.mood) else {
        verify(false)
        return
      }
      print("Architect", game.setWorld(d, 0))
    }
    let fire = game.hall.ignition
    func fireFrames(_ n: Int) {
      for _ in 0..<n {
        game.elapsed += 1.0 / 60
        game.physics.advance(1.0 / 60, game.p)
        game.advanceFire(1.0 / 60)
        game.movePeople(1.0 / 60)
      }
    }
    game.restart(1_737_324)
    game.p = Point(2.129, -6.769)
    game.yaw = 2.9888
    game.pitch = -0.2936
    game.ask(-1, "the candle falls down and the carpet catches fire")
    verify(fire.falling && !fire.burning)
    fireFrames(27)
    shot("tipping")
    fireFrames(93)
    print("Contact", fire.site as Any, fire.hot.count, fire.stands.map { $0.pieces.count })
    verify(
      fire.burning && abs(fire.site!.x) < 2.375 && fire.stands.contains { $0.pieces.count == 5 })
    shot("carpetFire")
    let areaBefore = fire.burnedArea
    fireFrames(420)
    print("Spread", areaBefore, fire.burnedArea, fire.hot.count)
    verify(fire.burnedArea > areaBefore + 0.5)
    print("Arrivals", game.people.filter { $0.pos.y < -8 }.count)
    shot("spread")
    game.p = Point(-1.42, -7.25)
    game.yaw = -2.62
    game.pitch = -0.33
    shot("front")
    fireFrames(340)
    shot("embers")
    change("extinguish()")
    verify(!fire.burning && fire.burnedArea > 0 && fire.stands.contains { !$0.upright })
    shot("scorch")
    game.p = Point(-0.773, -0.125)
    game.yaw = 0.896
    game.pitch = -0.0216
    change("ignite(-6.55,-4.85,0.96)")
    fireFrames(180)
    shot("tableFire")
    change("extinguish()")
    verify(!fire.burning)
    // No timed ignition. A wet runner, an obstacle or missing gravity can change the result.
    game.restart(1_737_324)
    game.p = Point(2.129, -6.769)
    change("soak(0,0.5,9);fallCandle()")
    fireFrames(180)
    verify(!fire.burning && fire.burnedArea == 0 && fire.stands.contains { $0.pieces.count == 5 })
    change("restoreCandles()")
    verify(fire.stands.allSatisfy { $0.upright })
    game.restart(1_737_324)
    game.p = Point(2.129, -6.769)
    change("w.gravity=0.20;fallCandle()")
    fireFrames(60)
    verify(!fire.burning)
    fireFrames(180)
    verify(fire.burning)
    game.restart(1_737_324)
    game.p = Point(2.129, -6.769)
    change("w.gravity=0;fallCandle()")
    fireFrames(180)
    print("Zero g", fire.hot.count)
    verify(!fire.burning)
    game.restart(1_737_324)
    game.p = Point(4.3, -3.4)
    game.velocity = Point(-5.4, 0)
    game.bumpStand(1.0 / 60)
    verify(fire.falling)
    fireFrames(180)
    verify(fire.burning)
    game.restart(1_737_324)
    change("create('candelabra',0,5);fallCandle(0,5)")
    change("create('candelabra',0,5)")
    verify(game.mood.props.count == 1)
    fireFrames(60)
    verify(fire.stands.contains { $0.summoned && !$0.upright })
    change("removeProp('candelabra',0,0)")
    verify(!fire.stands.contains { $0.summoned })
    change("undoRemoval()")
    verify(fire.stands.contains { $0.summoned && $0.upright })
    verify(evaluate("soak(0,0,-1)", game.mood) == nil && evaluate("w.fire=true", Mood()) == nil)
    let strip = FuelSurface("test", FireSite(x: 0, z: 0, y: 0), width: 4.75, depth: 1)
    strip.quench(around: .zero, radius: 0.62)
    verify(strip.heat(at: Point(-1.6, 0), energy: 1.5))
    for _ in 0..<480 { strip.step(wind: 0.2) }
    verify(
      strip.cells.enumerated().allSatisfy {
        strip.position($0.offset).x < 0 || $0.element.fuel == 1
      })
    verify(strip.cells.filter { $0.fuel == 0 }.count > 10 && !strip.cells.contains { $0.power > 0 })
    print("Soak, restoration, gravity, collision, summoned fixtures and burnout passed")
    game.restart()
    game.p = Point(-1.094, -16.161)
    game.yaw = -15.776
    game.pitch = -0.1048
    game.ask(-1, "a dragon appears")
    verify(game.propRoot.childNodes.contains { $0 is Dragon })
    shot("dragon")
    change("removeProp('dragon',0,0)")
    verify(!game.propRoot.childNodes.contains { $0 is Dragon })
    change("undoRemoval()")
    verify(game.propRoot.childNodes.contains { $0 is Dragon })
    game.restart()
    game.ask(-1, "summon a dragon")
    shot("dragonHall")
    let tensionBefore = game.r.tension
    change("create('dragon',0,1.5)")
    verify(game.r.tension == tensionBefore && game.mood.props.count == 1)
    game.restart()
    game.p = Point(-19.708, -12.792)
    game.yaw = -1.888
    game.pitch = -0.092
    for _ in 0..<240 { game.hall.air.snowfall.update(1.0 / 30, 1, 1, false) }
    shot("snow")
    game.restart()
    // A missed strike cannot hit after a dodge or through a new partition.
    game.p = Point(0, 7)
    game.people[8].pos = Point(0, 6)
    game.pursuit.hunters[8] = Pursuit.Hunter()
    _ = game.pursue(8)
    verify(game.pursuit.hunters[8]?.swing != nil)
    game.p.y = 8
    game.elapsed = 0.5
    _ = game.pursue(8)
    verify(game.pursuit.hits == 0)
    game.p.y = 7
    game.elapsed = 2
    _ = game.pursue(8)
    game.hall.rectangles.append((0, 6.5, 1.7, 0.38))
    game.elapsed = 2.5
    _ = game.pursue(8)
    verify(game.pursuit.hits == 0)
    game.restart()
    game.step(74)
    verify(game.pursuit.hunters.isEmpty)
    game.step(1)
    verify(game.pursuit.hunters.count == 3 && game.pursuit.hunters.keys.allSatisfy { $0 >= 8 })
    game.step(25)
    verify(game.r.outcome == 0 && game.pursuit.hunters.count == 7)
    for frame in 0..<600 {
      game.elapsed += 1.0 / 30
      game.movePeople(1.0 / 30)
      if frame == 33 { shot("pursuit") }
      if game.r.outcome != 0 { break }
    }
    print("Hunt", game.pursuit.hits, game.elapsed)
    verify(game.r.outcome == 2 && game.pursuit.hits == 3 && game.elapsed > 3.4)
    game.restart()
    verify(game.pursuit.hits == 0 && game.pursuit.hunters.isEmpty)
    let approach = Point(0, 7.5)
    let exit = Point(0, 11)
    verify(!game.hall.clear(0, 9))
    change("create('wall',-3,14)")
    verify(!game.hall.clear(-3, 14))
    let saved = game.mood.props
    change("removeProp('wall',-3,14)")
    verify(game.hall.clear(-3, 14))
    change("undoRemoval()")
    verify(!game.hall.clear(-3, 14) && game.mood.props == saved)
    change("clearProps()")
    verify(game.hall.clear(-3, 14))
    change("carve(0,1.5,0.24)")
    verify(!game.hall.clear(0, 9))
    verify(game.hall.partition.signs.isHidden)
    change("carve(0,1,1.15)")
    verify(!game.hall.partition.signs.isHidden)
    verify(game.hall.clear(0, 9))
    verify(game.routes.nav.path(approach, exit)?.count == 1)
    game.yaw = .pi
    for _ in 0..<8 { game.hall.air.advance(1.0 / 60, nil) }
    verify(game.hall.air.count > 0)
    print("Effekseer visible particles", game.hall.air.count)
    shot("passage")
    game.walk(Point(0, 3.0))
    verify(game.p.y > 9.5)
    game.p = approach
    game.yaw = 0
    change("restoreWall(); create('gift',0,5);create('case',1,5)")
    verify(!game.hall.clear(0, 9))
    for _ in 0..<120 { game.physics.advance(1.0 / 60, approach) }
    verify(
      game.physics.positions.count == 5
        && game.physics.positions.suffix(2).allSatisfy { $0[1] < 0.56 })
    verify(game.hall.partition.signs.isHidden)
    let rest = game.physics.positions
    change("create('wall',-3,14)")
    change("removeProp('wall',-3,14)")
    verify(game.physics.positions == rest)
    game.restart()
    verify(game.physics.positions.count == 3)
    game.people[7].pos = Point(4.70, 11.23)
    game.go(7, Point(9, 11), "Valet")
    for _ in 0..<240 {
      game.elapsed += 1.0 / 30
      game.movePeople(1.0 / 30)
      let pos = game.people[7].pos
      verify(game.hall.clear(pos.x, pos.y))
    }
    print("Omar cleared bumper", game.people[7].pos)
    verify(game.people[7].pos.x > 8.5)
    game.restart()
  }
  if CommandLine.arguments.contains("--seeds") {
    for i in 0..<48 {
      game.restart(UInt32(i))
      verify(game.dream.seed == UInt32(i) && game.playable())
      verify(
        game.dream.mission.clues.values.contains {
          game.dream.fill($0).contains(names[game.dream.answer])
        })
      game.p = game.people[game.dream.witness].pos
      verify(!game.routes.path(Point(0, 7.5), game.p).isEmpty)
    }
    print("48 seed checks passed")
    game.restart(42)
  }
  let tension = game.r.tension
  game.assess(0, 4, auto: true)
  verify(game.people[0].anxiety == 0)
  game.assess(0, 4, auto: false)
  game.assess(0, 3, auto: false)
  verify(game.people[0].anxiety >= 60 && game.r.tension == tension)
  verify(!game.decide(0, "follow", "player", "Follow"))
  game.people[0].anxiety = 0
  game.yaw = 1.24
  shot("aisle")
  game.yaw = 0
  game.sync()
  verify(game.people.count == 40 && game.focus == 0)
  func press(_ code: UInt16) {
    let e = NSEvent.keyEvent(
      with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
      windowNumber: window.windowNumber, context: nil, characters: "",
      charactersIgnoringModifiers: "", isARepeat: false, keyCode: code)!
    game.keyDown(with: e)
  }
  verify(gravityCommand("Set gravity to 20%") == 0.2)
  verify(gravityCommand("Set gravity to 20% and make it snow") == nil)
  verify(evaluate("w.gravity=5", game.mood) == nil)
  let original = game.mood
  func jumpAndDrop() -> (Double, Float) {
    press(49)
    let id = vows_box(0, 2, 6, 0.1, 0.1, 0.1, 1)
    defer { vows_remove(id) }
    for _ in 0..<21 {
      game.integrateJump(1.0 / 60)
      game.physics.advance(1.0 / 60, game.p, feet: game.feet)
    }
    let speed = game.verticalSpeed
    press(49)
    verify(game.verticalSpeed == speed)
    var pose = [Float](repeating: 0, count: 7)
    verify(vows_pose(id, &pose) == 1)
    for _ in 0..<84 { game.integrateJump(1.0 / 60) }
    return (game.feet, pose[1])
  }
  let earth = jumpAndDrop()
  _ = game.setWorld(evaluate("w.gravity=0.2", original)!, 0)
  let moon = jumpAndDrop()
  verify(earth.0 == 0 && moon.0 > 2.9 && moon.1 > earth.1 + 0.4)
  _ = game.setWorld(Change(w: original, moves: []), 0)
  for _ in 0..<60 { game.integrateJump(1.0 / 60) }
  verify(game.feet == 0 && game.verticalSpeed == 0)
  print("Jump and Jolt drop at 100% and 20%", earth, moon)
  game.p = Point(0, 5.5)
  game.sync()
  press(14)
  verify(game.channel == 0)
  game.closeChat()
  press(48)
  verify(game.channel == -1)
  game.closeChat()
  game.p = places["garage"]!
  game.clue()
  verify(game.notes.count == 1)
  if CommandLine.arguments.contains("--live") {
    game.ask(
      -1,
      "Make it snow, open a private balcony, cut a walkable doorway in the garage partition and call everyone for a group photo."
    )
    game.ask(0, "Julian just found your bags. What will you do?", auto: true)
    let limit = Date().addingTimeInterval(45)
    while game.sessions.values.contains(where: { $0.event != nil }) && Date() < limit {
      RunLoop.current.run(until: Date().addingTimeInterval(0.03))
    }
    print("Agents", game.mood, game.people[0].activity)
    verify(game.mood.snow > 0 && game.mood.balcony && !game.hall.partition.blocks(0, 0))
  }
  for _ in 0..<60 { game.movePeople(0.04) }
  game.p = Point(0, 6)
  shot("reception")
  press(45)
  verify(!game.book.isHidden)
  press(UInt16(16 + game.r.partner))
  press(36)
  verify(game.r.outcome == 1)
  vows_fx_shutdown()
  vows_shutdown()
  print("Wedding passed")
  exit(0)
}
window.isReleasedWhenClosed = false
window.makeKeyAndOrderFront(nil)
window.makeFirstResponder(game)
app.activate(ignoringOtherApps: true)
let blur = NotificationCenter.default.addObserver(
  forName: NSWindow.didResignKeyNotification, object: window, queue: .main
) { _ in game.release() }
let close = NotificationCenter.default.addObserver(
  forName: NSWindow.willCloseNotification, object: window, queue: .main
) { _ in
  game.stop()
  game.release()
  app.terminate(nil)
}
let quit = NotificationCenter.default.addObserver(
  forName: NSApplication.willTerminateNotification, object: nil, queue: .main
) { _ in
  game.stop()
  game.release()
  vows_fx_shutdown()
  vows_shutdown()
}
let clock = Timer.scheduledTimer(withTimeInterval: 1 / 60, repeats: true) { _ in game.tick() }
app.run()
