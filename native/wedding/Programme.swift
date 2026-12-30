import Foundation

// Mission files bind roles and places to reusable actions. A cue is a request
// to assemble. Only a physically present cast can perform it.
enum Gesture: String, Codable {
  case watch, pose, toast, cheers, camera, duet, applause, tickets, key, print, recorder

  var activity: String {
    switch self {
    case .watch: return "Watching the gathering"
    case .pose: return "Posing for a photograph"
    case .toast: return "Giving a toast"
    case .cheers: return "Raising a glass"
    case .camera: return "Taking a photograph"
    case .duet: return "Dancing with a partner"
    case .applause: return "Applauding the couple"
    case .tickets: return "Checking valet tickets"
    case .key: return "Checking a brass key"
    case .print: return "Examining a photograph"
    case .recorder: return "Switching off a recorder"
    }
  }
}
struct Opportunity: Codable {
  let during, place, seen: String
  let after: Double
  let action: Gesture
}

struct Occasion: Decodable {
  enum Layout: String, Decodable { case circle, arc, rows, queue }
  struct Part: Decodable {
    let role: String
    let action: Gesture
    let x, z: Double
    var offset: Point { Point(x, z) }
  }
  let title, place, call, live: String
  let seconds, lead: Double
  let guests: Int
  let tempo: Double?
  let needsLight, opensBalcony: Bool?
  let audience: Layout
  let parts: [Part]

  func positions() -> [(Point, Gesture)] {
    switch audience {
    case .circle, .arc:
      // Leave sightlines through the entry and a way onto the floor.
      var seats = [(Point, Gesture)]()
      for row in 0..<3 {
        let radius = (audience == .circle ? 2.95 : 3.35) + Double(row) * 0.94
        let count = Int(radius * (audience == .circle ? 6.0 : 3.0))
        for k in 0..<count {
          let angle = (Double(k) + Double(row % 2) * 0.5) / Double(count - 1)
          let a = audience == .circle ? 0.48 + angle * 5.32 : -1.26 + angle * 2.52
          let r = radius + 0.13 * sin(Double(k * 72 + row))
          seats.append((Point(sin(a), cos(a)) * r, audience == .circle ?
                        (k % 3 == 0 ? .applause : .watch) : .cheers))
        }
      }
      return seats
    case .rows:
      var seats = [(Point, Gesture)]()
      for row in 0..<4 {
        for k in -4...4 where row > 0 || abs(k) > 1 {
          seats.append((Point(Double(k) * 0.79 + (row % 2 == 0 ? 0 : 0.395), -Double(row) * 0.87), .pose))
        }
      }
      return seats
    case .queue:
      return (0..<28).map { i in
        let row = Double(i / 4)
        return (Point(Double(i % 4) * 1.05 - 3.3, -0.52 - row * 0.87), .watch)
      }
    }
  }
}

struct Programme: Decodable {
  struct Cue: Decodable {
    var at: Double
    let id: String
    var place: String?
    var event: Occasion { Catalogue.book.events[id]! }
    var location: String { place ?? event.place }
    var callAt: Double { at - event.lead }
  }
  let seconds: Int
  let cues: [Cue]
}

struct Catalogue: Decodable {
  let programs: [String: Programme]
  let events: [String: Occasion]
  static let book: Catalogue = {
    let url = Bundle.main.url(forResource: "situations", withExtension: "json")!
    let book = try! JSONDecoder().decode(Self.self, from: Data(contentsOf: url))
    precondition(book.valid, "Invalid event, role binding, timing or venue in situations.json")
    return book
  }()
  var valid: Bool {
    for event in events.values {
      let roles = event.parts.map { $0.role }
      let dancers = event.parts.filter { $0.action == .duet }
      guard !roles.isEmpty, Set(roles).count == roles.count,
        roles.allSatisfy({ roleIDs[$0] != nil }), places[event.place] != nil,
        (0...32).contains(event.guests), (1...180).contains(event.seconds),
        (0...60).contains(event.lead), (40...180).contains(event.tempo ?? 90),
        dancers.isEmpty || (dancers.count == 2 &&
          (0.8...1).contains(distance(dancers[0].offset, dancers[1].offset))) else { return false }
    }
    for program in programs.values {
      guard (10...3600).contains(program.seconds) else { return false }
      var prior = -1.0
      for cue in program.cues {
        guard let event = events[cue.id], places[cue.place ?? event.place] != nil,
          cue.at > prior, cue.at < Double(program.seconds) else { return false }
        prior = cue.at
      }
    }
    return true
  }
}

let roleIDs = Dictionary(uniqueKeysWithValues: jobs.enumerated().map { ($1.lowercased(), $0) })

struct Mark {
  let point: Point
  let action: Gesture
  let required: Bool
}

final class Performance {
  enum State: String { case waiting, assembling, live }
  let cue: Programme.Cue
  var state = State.waiting
  var center: Point = .zero
  var marks = [Int: Mark]()
  var clock = 0.0, retry = 0.0, checkAt = 0.0
  var reason = ""
  var nextFlash = 2.5
  var opportunityStarted = false
  var opportunityTime = 0.0
  var sight = 0.0
  var dancers = [Int]()
  var event: Occasion { cue.event }
  var beat: Double { clock * (event.tempo ?? 90) * .pi / 30 }
  init(_ cue: Programme.Cue) {
    self.cue = cue
    dancers = cue.event.parts.filter { $0.action == .duet }.map { roleIDs[$0.role]! }
  }
}

struct Director {
  var pending: [Programme.Cue] = []
  var current: Performance?
  var flashUntil = -1.0

  var status: String {
    guard let run = current else { return "Reception" }
    switch run.state {
    case .waiting: return "On hold"
    case .assembling: return run.event.call
    case .live: return run.event.title
    }
  }
  var summary: String {
    guard let run = current else { return status }
    let title = run.event.title + " at " + run.cue.location
    switch run.state {
    case .waiting: return title + " on hold. " + run.reason
    case .assembling: return "Preparing " + title + ". The performance hasn't begun."
    case .live: return title + " in progress. " + run.event.live
    }
  }
  func owns(_ i: Int) -> Bool { current?.marks[i] != nil }
}

extension Performance {
  func facing(_ mark: Mark) -> Double {
    if mark.action == .toast { return 0 }
    if mark.action == .key { return .pi * 0.42 }
    if mark.action == .print { return .pi * 0.5 }
    if mark.action == .tickets { return .pi }
    let target = mark.action == .pose ? marks.values.first { $0.action == .camera }?.point ?? center : center
    let delta = target - mark.point
    return atan2(delta.x, delta.y)
  }

  func pairPose(_ i: Int) -> (Point,Double) {
    let a = marks[dancers[0]]!.point, b = marks[dancers[1]]!.point
    let start = atan2(b.x-a.x, b.y-a.y)
    let angle = start + beat / 16 - 0.042 * sin(beat)
    let forward = Point(sin(angle),cos(angle))
    let across = Point(forward.y,-forward.x)
    let mid = (a+b)*0.5 + across * (0.115 * sin(beat / 2)) + forward * (0.032 * sin(beat))
    let first = i == dancers[0]
    return (mid + forward * (distance(a,b) * (first ? -0.5 : 0.5)), angle + (first ? 0 : .pi))
  }
}
