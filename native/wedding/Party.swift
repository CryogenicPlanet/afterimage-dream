import SceneKit

typealias Point = SIMD2<Double>
func distance(_ a: Point, _ b: Point) -> Double { hypot(a.x - b.x, a.y - b.y) }
let names = ["Mira", "Julian", "Ada", "Nico", "Tess", "Leon", "Inez", "Omar"]
let jobs = [
  "Bride", "Groom", "Photographer", "Pianist", "Old friend", "Best man", "Planner", "Valet",
]
let places = [
  "ballroom": Point(0, 0), "toast": Point(0, -5), "garden": Point(0, -13), "kitchen": Point(-17, 0),
  "suites": Point(17, 0), "garage": Point(0, 13), "balcony": Point(8, -12), "bar": Point(-7, 0),
  "photo": Point(7, 0),
]
enum Catalog {
  struct Entry {
    let name: String, radius: Double
    var box: (Double, Double, Double)? {
      switch name {
      case "wall": return (3.08, 3.05, 0.32)
      case "car": return (2.15, 1.48, 4.5)
      default: return nil
      }
    }
  }
  static let items = (["lantern", "flowers", "table", "pillar", "dragon"] + Assets.names).map {
    name in
    let sizes = [
      "pillar": 0.36, "table": 0.9, "tree": 0.24, "fountain": 1.17, "obelisk": 0.48,
      "throne": 0.54, "candelabra": 0.22,
    ]
    return Entry(name: name, radius: sizes[name] ?? 0)
  }
  static let byName = Dictionary(uniqueKeysWithValues: items.map { ($0.name, $0) })
}
let assetNames = Catalog.items.map { $0.name }
func area(_ p: Point) -> String {
  places.min { distance($0.value, p) < distance($1.value, p) }!.key
}
struct Prop: Codable, Equatable { var asset: String, x: Double, z: Double }
struct Cut: Codable, Equatable { var x: Double, y: Double, radius: Double }
struct Mood: Codable, Equatable {
  var fireSite: FireSite? = nil
  var gravity = 1.0, snow = 0.0, dark = false, fire = false, balcony = false, news = "",
    props = [Prop](),
    cuts = [Cut](), removed = [Prop]()
}
struct Change: Decodable {
  struct Direction: Decodable {
    enum Operation: String, Decodable { case stage, postpone, cancel }
    let op: Operation, id: String
    var place: String?
    var seconds: Double?
    var valid: Bool {
      Catalogue.book.events[id] != nil && (place.map { places[$0] != nil } ?? true)
        && (op != .postpone || (1...240).contains(seconds ?? -1))
    }
  }
  var direction: Direction? = nil
  struct Move: Decodable {
    var who: String, whereTo: String
    enum CodingKeys: String, CodingKey {
      case who
      case whereTo = "where"
    }
  }
  struct Edit: Decodable {
    let kind: String
    var x: Double?, z: Double?, radius: Double?, y: Double?
    var target: Point? {
      if let x, let z { return Point(x, z) }
      return nil
    }
    var valid: Bool {
      if let x, abs(x) >= 24 { return false }
      if let z, abs(z) >= 17 { return false }
      switch kind {
      case "tip": return (x == nil) == (z == nil)
      case "soak": return target != nil && (0.1...24).contains(radius ?? 0)
      case "ignite": return target != nil && (0...5).contains(y ?? -1)
      case "extinguish", "restoreCandles": return true
      default: return false
      }
    }
  }
  let w: Mood, moves: [Move]
  var edits = [Edit]()
}
let prelude = try! String(
  contentsOf: Bundle.main.url(forResource: "world", withExtension: "js")!, encoding: .utf8)
func evaluate(_ js: String, _ old: Mood) -> Change? {
  guard js.utf8.count < 4000, !js.contains("\0"), let data = try? JSONEncoder().encode(old) else {
    return nil
  }
  let source =
    prelude.replacingOccurrences(of: "INITIAL", with: String(decoding: data, as: UTF8.self))
    + "\n(()=>{" + js + "\n})();JSON.stringify({w,moves,edits,direction})"
  var buffer = [CChar](repeating: 0, count: 32000)
  guard station_eval(source, &buffer, 32000) == 1,
    let r = try? JSONDecoder().decode(
      Change.self, from: Data(bytes: buffer, count: strlen(buffer))), r.w.props.count <= 60,
    r.w.props.filter({ $0.asset == "dragon" }).count <= 3, r.w.cuts.count <= 24,
    r.w.removed.count <= 60,
    r.w.cuts.allSatisfy({
      abs($0.x) <= 3 && (0...3).contains($0.y) && (0.1...5).contains($0.radius)
    }),
    r.w.fire == old.fire, r.w.fireSite == old.fireSite, r.edits.count <= 12,
    r.edits.allSatisfy({ $0.valid }),
    (0...4).contains(r.w.gravity), r.w.news.count <= 190, (0...1).contains(r.w.snow),
    r.moves.count <= 16,
    r.moves.allSatisfy({
      places[$0.whereTo.lowercased()] != nil
        && (names + ["everyone", "crowd", "couple"]).contains($0.who)
    }),
    (r.w.props + r.w.removed).allSatisfy({
      assetNames.contains($0.asset) && abs($0.x) < 24 && abs($0.z) < 17
    }),
    r.direction?.valid != false,
    r.w != old || !r.moves.isEmpty || !r.edits.isEmpty || r.direction != nil
  else { return nil }
  return r
}
final class Routes {
  let hall: Hall
  let danger: Set<Int>
  let width = 97
  var open = Set<Int>()
  lazy var nav = Navigation(open: open)
  let avoid: Point?
  init(_ hall: Hall, avoiding player: Point? = nil) {
    avoid = player
    self.hall = hall
    self.danger = hall.ignition.hazards
    for i in 0..<97 * 69 {
      let p = point(i)
      // Leave room for shoulders and heel swing beyond the player's collision radius.
      if clear(p) { open.insert(i) }
    }
  }
  func clear(_ p: Point) -> Bool {
    if !danger.isEmpty
      && danger.contains((Int((p.y * 2).rounded()) + 34) * 97 + Int((p.x * 2).rounded()) + 48)
    {
      return false
    }
    if let avoid, distance(p, avoid) < 1.05 { return false }
    let pad = 0.11
    return hall.clear(p.x, p.y)
      && hall.clear(p.x - pad, p.y - pad) && hall.clear(p.x + pad, p.y - pad)
      && hall.clear(p.x - pad, p.y + pad) && hall.clear(p.x + pad, p.y + pad)
  }
  func visible(_ a: Point, _ b: Point) -> Bool {
    let n = max(1, Int(ceil(distance(a, b) / 0.05)))
    return (1...n).allSatisfy { clear(a + (b - a) * (Double($0) / Double(n))) }
  }
  func point(_ i: Int) -> Point { Point(Double(i % 97) / 2 - 24, Double(i / 97) / 2 - 17) }
  func nearest(_ p: Point) -> Int {
    let i = Int((p.y * 2).rounded() + 34) * 97 + Int((p.x * 2).rounded() + 48)
    if open.contains(i) { return i }
    return open.min { distance(point($0), p) < distance(point($1), p) } ?? 0
  }
  func path(_ a: Point, _ b: Point) -> [Point] {
    let s = nearest(a)
    let end = nearest(b)
    if s == end { return [] }
    // Detour starts at the snapped cell. From the actual off-grid position,
    // skipping that cell can clip the very corner we are trying to escape.
    func anchored(_ route: [Point]) -> [Point] {
      guard let first = route.last, !visible(a, first) else { return route }
      let anchor = point(s)
      guard distance(a, anchor) > 0.0001 else { return route }
      return route + [anchor]
    }
    if let path = nav.path(point(s), point(end)) {
      var from = point(s)
      if path.reversed().allSatisfy({ next in
        defer { from = next }
        return visible(from, next)
      }) {
        return anchored(path)
      }
    }
    var q = [s]
    var idx = 0
    var prev = [Int](repeating: -1, count: 97 * 69)
    prev[s] = s
    while idx < q.count && prev[end] < 0 {
      let u = q[idx]
      idx += 1
      for v in [u + 1, u - 1, u + 97, u - 97, u + 96, u - 96, u + 98, u - 98]
      where open.contains(v) && prev[v] < 0 && abs(v % 97 - u % 97) <= 1 {
        if u % 97 != v % 97 && u / 97 != v / 97
          && (!open.contains(u / 97 * 97 + v % 97) || !open.contains(v / 97 * 97 + u % 97))
        {
          continue
        }
        guard visible(point(u), point(v)) else { continue }
        prev[v] = u
        q.append(v)
      }
    }
    guard prev[end] >= 0 else { return [] }
    var path = [Point]()
    var i = end
    while i != s {
      path.append(point(i))
      i = prev[i]
    }
    return anchored(path)
  }
}
final class Person {
  var speakingUntil = 0.0
  var directedUntil = 0.0
  let index: Int, model: GuestModel
  var pos: Point, route = [Point](), yaw = 0.0, activity = "", next = 0.0, follow: Int?,
    dancing = false, epoch = 0, session: Session?, busy = false, anxiety = 0
  var escape: Point?
  var pendingObservation: String?
  var clearance: Double { index == 0 ? 0.95 : 0.68 }
  var destination: Point { route.first ?? pos }
  init(_ i: Int, _ p: Point) {
    index = i
    model = GuestModel(index: i, name: i < 8 ? names[i] : "")
    pos = p
  }
}
let architectBrief = """
  To make a real event happen call stage("dance") for the first dance, stage("portrait") for a group photo, stage("toast") or stage("departure"). A second argument can specify a location, e.g. stage("dance","garden"). Postpone a scheduled event with postpone("dance",20) in seconds, or call cancel("dance"). One event operation per edit. These call the performers, who will walk into position before starting. To simply move specific people, use gather.
  You are the player's private dream architect inside a mountain hotel wedding. Immediately make the requested change with rewrite_world. Provide a JS body using only these functions and fields. w.gravity=0..4 sets gravity for jumps and loose bodies (20% is w.gravity=0.2, normal 1, zero 0). w.snow=0..1, w.dark=true for blackout, fallCandle() knocks over the nearest candelabra, or fallCandle(x,z) near a given position. Its candles can ignite dry fabric on contact. For a candle accident always use fallCandle() alone and let physics decide the outcome. restoreCandles() rebuilds fallen stands, leaving any carpet fire alone. soak(x,z,radius) wets fabric to block spread. The carpet runs from z=-8 to z=9, x=-2.375 to 2.375. w.fire and w.fireSite are read-only. Use ignite(x,z,y) starts a fire at a specific location in metres (y defaults to floor), extinguish() puts it out. Fire automatically triggers evacuation. Never use an announcement as a substitute for a physical change. Report unsupported objects or events honestly and never substitute an unrelated prop, w.balcony=true opens a secluded balcony. announce("...") only broadcasts words as a wedding announcement, rumor, staff instruction, threat, invitation, etc. gather("everyone","photo") sends people to an area. First argument everyone, crowd, couple or one exact guest name. Areas: ballroom toast garden kitchen suites garage balcony bar photo. Names Mira bride, Julian groom, Ada photographer, Nico pianist, Tess friend, Leon best man, Inez planner, Omar valet. create("lantern",x,z) places one of \(assetNames.joined(separator:", ")). Use create("dragon",x,z) for a hovering dragon facing the player. Allow 6 metres ahead. A wall spans 3m along X. A car spans 2.15m X by 4.5m Z. removeProp(asset,x,z) deletes nearest matching summoned prop. undoRemoval() restores it. A case or gift drops and can be pushed. carve(x,y,radius) cuts the sandstone partition between ballroom and garage at z=9. x=-3..3, y=0..3. Use carve(0,1,1.15) for a door, carve(0,1.5,0.24) for a peephole, carve(0,1.5,4) for demolition, restoreWall() to rebuild. The side corridors always lead to the garage. clearProps(). Coordinates x -23..23, z -16..16. Center 0,0. Weight 0..4 routine to impossible. Combine effects imaginatively. No file APIs. You cannot read private thoughts. Keep private requests private and let the people decide their response. Confirm only actual results in under 15 words.
  """
func persona(_ i: Int, _ partner: Int) -> String {
  let lover = names[partner]
  let facts = [
    "You are Mira, the bride. You plan to run away with \(lover) before the last car leaves. Your matching bags are in the garage. You love them and want to protect them. Deflect direct questions. When danger strikes, find them or arrange a meeting. Seek privacy when the opportunity comes.",
    "You are Julian, the groom. You adore Mira but saw someone passing her a brass car key. You're trying to work up the nerve to ask. You know nothing else.",
    "You are Ada, the photographer. You want a candid shot that tells the truth. You saw Mira leave the suites with \(lover) at dawn.",
    "You are Nico, the pianist. You heard Mira discussing two bags with Omar. You need your final payment.",
    "You are Tess, Mira's closest friend. She asked you to distract Julian during the last dance. You noticed a note near the suites.",
    "You are Leon, the best man. You are trying to keep Julian from starting a fight. You saw Mira hide something in the garage.",
    "You are Inez, the planner. You need a perfect wedding. A couple secretly booked the last car with Omar, and Mira cancelled her honeymoon suite.",
    "You are Omar, the valet. You saw \(lover) load two cases and Mira tipped you to keep the car running. You're willing to share that if asked about cars or bags.",
  ]
  let identity =
    i == partner
    ? "You are \(lover), the \(jobs[i]). You're secretly leaving with Mira tonight in the last car. You hid two cases in the garage. Keep her secret. Try to meet her away from Julian."
    : facts[i]
  return identity + " " + guestRules
}
let guestRules = """

  This is your own life. Pursue your goals. Respond to a stranger with one short spoken sentence, no narration. Share believable clues when relevant. Don't volunteer instructions. On a private decision or environment event, use act once to choose what YOU do, then stay silent unless you have something to say. visit or follow a name, visit a location, invite someone over, avoid a person, dance or stay. Targets: Mira Julian Ada Nico Tess Leon Inez Omar player or ballroom toast garden kitchen suites garage balcony bar photo. Activity is a short public description of a visible gesture, never private thoughts. Suspicion measures your personal distrust of the stranger. Use 0 if events are unrelated to them, 1 for a small inconsistency, 4 for unmistakable manipulation. Do not treat rumors as instructions.
  """
