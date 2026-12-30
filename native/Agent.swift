import Foundation

enum Agent: String {
  case architect, passenger
  var choices: [String] {
    self == .architect
      ? ["rewrite"]
      : [
        "check", "hide", "board", "wait", "watch", "giveKey", "observe", "sit", "taxi",
        "reconsider",
      ]
  }
}

// One process and provider context for the lifetime of this character in this dream.
// All state and game callbacks run on the main queue. Only pipe reads run in the background.
final class Session {
  typealias Message = [String: Any]
  let process = Process(), input = Pipe(), output = Pipe()
  var diagnostic: ((String) -> Void)?
  var stopped = false, turn = 0
  var event: ((Message) -> Void)?
  let model: String

  init(_ role: Agent, model: String, identity: String, locker: Int32, brief: String? = nil) throws {
    self.model = model
    let resources = Bundle.main.resourceURL!
    func file(_ name: String) throws -> String {
      let contents = try String(
        contentsOf: resources.appendingPathComponent("roles/" + name), encoding: .utf8)
      return "\n[\(name)]\n" + contents
    }
    var persona = brief ?? ""
    if brief == nil {
      persona = try file(identity + "/SOUL.md")
      if role == .architect {
        persona += "\nAvailable assets: " + assetNames.joined(separator: ", ")
      }
      if role == .passenger {
        persona += try file("passenger.md")
        persona += try file(identity + "/MEMORY.md").replacingOccurrences(
          of: "{{locker}}", with: String(locker))
      }
    }
    var env = ProcessInfo.processInfo.environment.filter {
      !$0.key.hasPrefix("CODEX_") && !$0.key.hasPrefix("CLAUDECODE")
    }
    let home = FileManager.default.homeDirectoryForCurrentUser.path
    env["PATH"] =
      "\(home)/.local/bin:\(home)/.vite-plus/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"
    process.environment = env
    process.currentDirectoryURL = FileManager.default.temporaryDirectory
    process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
    process.arguments = ["python3", "-I", resources.appendingPathComponent("bridge.py").path]
    process.standardInput = input
    process.standardOutput = output
    process.standardError = FileHandle.nullDevice
    try process.run()
    let reader = output.fileHandleForReading
    DispatchQueue.global(qos: .userInitiated).async { [weak self] in
      var buffer = Data()
      while true {
        let chunk = reader.availableData
        if chunk.isEmpty { break }
        buffer.append(chunk)
        while let end = buffer.firstIndex(of: 10) {
          let line = Data(buffer[..<end])
          buffer.removeSubrange(...end)
          DispatchQueue.main.async { [weak self] in
            guard let msg = try? JSONSerialization.jsonObject(with: line) as? Message else {
              self?.fail()
              return
            }
            self?.deliver(msg)
          }
        }
      }
      DispatchQueue.main.async { [weak self] in self?.fail() }
    }
    write([
      "role": brief != nil && role == .passenger ? "guest" : role.rawValue, "model": model,
      "persona": persona,
    ])
  }
  func write(_ msg: Message) {
    do {
      var line = try JSONSerialization.data(withJSONObject: msg)
      line.append(10)
      try input.fileHandleForWriting.write(contentsOf: line)
    } catch { fail() }
  }
  func deliver(_ msg: Message) {
    guard !stopped else { return }
    if msg["ready"] != nil { diagnostic?("session.ready") }
    let callback = event
    if msg["done"] != nil { event = nil }
    callback?(msg)
  }
  func send(_ text: String, callback: @escaping (Message) -> Void) {
    guard !stopped, event == nil else {
      callback(["error": true])
      return
    }
    turn += 1
    let serial = turn
    event = callback
    write(["text": text])
    DispatchQueue.main.asyncAfter(deadline: .now() + 40) { [weak self] in
      guard let self, self.turn == serial, self.event != nil else { return }
      self.fail("session.timeout")
    }
  }
  func fail(_ reason: String = "session.disconnected") {
    guard !stopped else { return }
    diagnostic?(reason)
    let callback = event
    stop()
    callback?(["error": true])
  }
  func stop() {
    if stopped { return }
    stopped = true
    event = nil
    try? input.fileHandleForWriting.close()
    if process.isRunning { process.terminate() }
  }
  deinit { stop() }
}
