import AppKit
import SceneKit

struct ReplayFrame: Codable {
  let depth, targetZ: Int32?
  let goal: String?
  let pickupPrompt: Bool?
  let talking: Bool?
  let personalSuspicion: Int?
  let at: Double
  let x, z, yaw, pitch, elevation: Double
  let fx: Effects
  let ticks, position, destination, suspicion, access, notice, dark, action: Int32
  let subtitle: String
  init(_ game: Platform, at: Double) {
    goal = game.routine.goal.rawValue
    depth = game.dream.depth
    targetZ = game.dream.targetZ
    pickupPrompt = game.canTake && !game.paused && game.role == nil
    talking = game.talking
    personalSuspicion = game.personalSuspicion
    self.at = at
    x = game.player.x
    z = game.player.z
    yaw = game.yaw
    pitch = game.pitch
    elevation = game.lift.y
    fx = game.rules.fx
    let d = game.dream
    ticks = d.ticks
    position = d.position
    destination = d.destination
    suspicion = d.suspicion
    access = d.access
    notice = d.notice
    dark = d.dark
    action = d.action
    subtitle = game.speech.isHidden ? "" : game.speech.stringValue
  }
  func render(_ world: Station, _ scenery: Scenery) {
    var d = dream_start(0)
    d.ticks = ticks
    d.depth = depth ?? 0
    d.targetZ = targetZ ?? 0
    d.position = position
    d.destination = destination
    d.suspicion = suspicion
    d.access = access
    d.notice = notice
    d.dark = dark
    d.action = action
    world.update(
      d, station_Walker(x: x, z: z), yaw, pitch, suspicion: personalSuspicion ?? 0,
      talking: talking ?? false, fx: fx, elapsed: at)
    scenery.update(world, fx, at, d, elevation)
  }
}
final class Journal {
  static let root = FileManager.default.urls(
    for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent(
      "Night Service/Runs")
  let diagnostics: FileHandle
  var heartbeat = -1.0
  func trace(_ kind: String, _ data: [String: Any] = [:]) {
    guard !finished else { return }
    var row = data
    row["event"] = kind
    row["unix"] = Date().timeIntervalSince1970
    row["pid"] = ProcessInfo.processInfo.processIdentifier
    do {
      try diagnostics.write(contentsOf: JSONSerialization.data(withJSONObject: row) + Data([10]))
    } catch { failed = true }
  }
  static func reconcile(_ root: URL) {
    let fm = FileManager.default
    let reports = fm.homeDirectoryForCurrentUser.appendingPathComponent(
      "Library/Logs/DiagnosticReports")
    let paths =
      (try? fm.contentsOfDirectory(at: reports, includingPropertiesForKeys: nil))?.filter {
        $0.lastPathComponent.hasPrefix("NightService-") && $0.pathExtension == "ips"
      } ?? []
    for dir in (try? fm.contentsOfDirectory(at: root, includingPropertiesForKeys: nil)) ?? [] {
      let marker = dir.appendingPathComponent("Running.json")
      guard let data = try? Data(contentsOf: marker),
        let record = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
        let pid = record["pid"] as? Int32, let start = record["unix"] as? Double, kill(pid, 0) != 0,
        errno == ESRCH
      else { continue }
      var reason = "Unclean exit. No matching macOS crash report was available."
      for file in paths {
        guard let data = try? Data(contentsOf: file), let nl = data.firstIndex(of: 10),
          let body = try? JSONSerialization.jsonObject(with: data[(nl + 1)...]) as? [String: Any],
          body["pid"] as? Int32 == pid, let end = body["captureTime"] as? String
        else { continue }
        let fmt = DateFormatter()
        fmt.locale = Locale(identifier: "en_US_POSIX")
        fmt.dateFormat = "yyyy-MM-dd HH:mm:ss.SSSS Z"
        guard let date = fmt.date(from: end), date.timeIntervalSince1970 >= start - 2 else {
          continue
        }
        let sig = (body["exception"] as? [String: Any])?["signal"] as? String ?? "crash"
        reason = "macOS recorded \(sig) at \(end). See \(file.path)."
        break
      }
      let message =
        "Process \(pid) · " + reason
        + "\nThe transcript, diagnostic events and replay up to the last complete frame are preserved."
      do {
        try message.write(
          to: dir.appendingPathComponent("Interrupted.txt"), atomically: true, encoding: .utf8)
        try fm.removeItem(at: marker)
      } catch { continue }
    }
  }
  let folder: URL
  let events, frames, transcript: FileHandle
  var last = -1.0, failed = false, finished = false
  init(_ name: String, root: URL = Journal.root) throws {
    let fmt = DateFormatter()
    fmt.dateFormat = "yyyy-MM-dd HH.mm.ss"
    folder = root.appendingPathComponent(
      fmt.string(from: Date()) + " - " + name + " - " + UUID().uuidString.prefix(5))
    try FileManager.default.createDirectory(
      at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    func create(_ base: URL, _ filename: String) throws -> FileHandle {
      let u = base.appendingPathComponent(filename)
      FileManager.default.createFile(
        atPath: u.path, contents: nil, attributes: [.posixPermissions: 0o600])
      return try FileHandle(forWritingTo: u)
    }
    diagnostics = try create(folder, "Diagnostics.jsonl")
    events = try create(folder, "Events.jsonl")
    frames = try create(folder, "Replay.jsonl")
    transcript = try create(folder, "Transcript.md")
    let meta: [String: Any] = [
      "pid": ProcessInfo.processInfo.processIdentifier, "unix": Date().timeIntervalSince1970,
      "build": Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "dev", "format": 1,
    ]
    try JSONSerialization.data(withJSONObject: meta).write(
      to: folder.appendingPathComponent("Running.json"), options: .atomic)
    trace("launch", meta)
    try transcript.write(
      contentsOf: Data(
        "# Night Service · \(name)\n\n\(fmt.string(from:Date())) · local time\n\n".utf8))
  }
  func log(_ at: Double, _ actor: String, _ message: String, detail: String = "") {
    guard !finished else { return }
    do {
      let obj: [String: Any] = ["time": at, "actor": actor, "text": message, "detail": detail]
      try events.write(contentsOf: JSONSerialization.data(withJSONObject: obj) + Data([10]))
      let stamp = String(format: "%02d:%02d", Int(at) / 60, Int(at) % 60)
      let content = message.replacingOccurrences(of: "\n", with: " ").replacingOccurrences(
        of: "<", with: "&lt;")
      try transcript.write(contentsOf: Data("**\(stamp) · \(actor)**  \n\(content)\n\n".utf8))
    } catch { failed = true }
  }
  func sample(_ game: Platform, force: Bool = false) {
    let at = game.rules.time
    guard !finished, force || at - last >= 0.08 else { return }
    last = at
    if at - heartbeat >= 1 {
      trace(
        "heartbeat",
        [
          "elapsed": at, "tick": game.dream.ticks, "suspicion": game.dream.suspicion,
          "rules": game.rules.scripts.count, "pending": game.pending?.rawValue ?? "none",
          "frame": game.dream.revision,
        ])
      heartbeat = at
    }
    do {
      try frames.write(contentsOf: JSONEncoder().encode(ReplayFrame(game, at: at)) + Data([10]))
    } catch { failed = true }
  }
  func finish(_ game: Platform, _ reason: String) {
    if finished { return }
    sample(game, force: true)
    log(game.rules.time, "End", reason)
    trace("finish", ["reason": reason])
    try? FileManager.default.removeItem(at: folder.appendingPathComponent("Running.json"))
    finished = true
    for f in [transcript, frames, events, diagnostics] { try? f.close() }
  }
}

final class Playback: NSWindowController, NSWindowDelegate {
  let world = Station(), scenery = Scenery(), view = SCNView(), slider = NSSlider(),
    subtitle = label(16, paper)
  let button = NSButton(title: "Pause", target: nil, action: nil)
  var frameList = [ReplayFrame](), timer: Timer?, playing = true, index = 0
  init(_ url: URL) throws {
    let records = try Data(contentsOf: url).split(separator: 10)
    let decoder = JSONDecoder()
    let decoded: [ReplayFrame] = records.compactMap {
      try? decoder.decode(ReplayFrame.self, from: $0)
    }
    let frames = decoded.filter { (f: ReplayFrame) -> Bool in
      guard f.fx.safe && notices.indices.contains(Int(f.notice)) else { return false }
      guard abs(f.x) <= 100 && abs(f.z) <= 100 && abs(f.yaw) < 1e8 && abs(f.pitch) < 10 else {
        return false
      }
      return (0.0...86400.0).contains(f.at) && (0.0...4.0).contains(f.elevation)
        && (0...2000).contains(f.position) && f.subtitle.count < 4096
    }
    guard let end = frames.last else { throw CocoaError(.fileReadCorruptFile) }
    let win = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 960, height: 600),
      styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
    super.init(window: win)
    frameList = frames
    win.delegate = self
    win.title = "Replay · " + url.deletingLastPathComponent().lastPathComponent
    win.contentView = view
    view.scene = world.scene
    view.pointOfView = world.eye
    subtitle.frame = NSRect(x: 100, y: 60, width: 760, height: 48)
    slider.frame = NSRect(x: 115, y: 15, width: 800, height: 25)
    slider.minValue = 0
    slider.maxValue = max(0.1, end.at)
    slider.isContinuous = true
    button.frame = NSRect(x: 12, y: 12, width: 92, height: 30)
    button.target = self
    button.action = #selector(toggle)
    slider.target = self
    slider.action = #selector(seek)
    for v in [button, slider, subtitle] { view.addSubview(v) }
    win.center()
    showWindow(nil)
    seek()
    timer = Timer.scheduledTimer(withTimeInterval: 1 / 30, repeats: true) { [weak self] _ in
      guard let self, self.playing else { return }
      self.slider.doubleValue += 1 / 30.0
      self.seek()
      if self.slider.doubleValue >= end.at { self.toggle() }
    }
  }
  required init?(coder: NSCoder) { fatalError() }
  @objc func toggle() {
    if slider.doubleValue >= slider.maxValue && !playing { slider.doubleValue = 0 }
    playing.toggle()
    button.title = playing ? "Pause" : "Play"
  }
  @objc func seek() {
    while index > 0 && frameList[index].at > slider.doubleValue { index -= 1 }
    while index + 1 < frameList.count && frameList[index + 1].at <= slider.doubleValue {
      index += 1
    }
    let f = frameList[index]
    f.render(world, scenery)
    subtitle.isHidden = f.subtitle.isEmpty
    subtitle.stringValue = f.subtitle
  }
  func windowWillClose(_ n: Notification) {
    timer?.invalidate()
    timer = nil
  }
}
