import SceneKit

struct Mission: Codable {
  let title, question, intro, lead, secret, witness: String
  let witnessIndex: Int
  let clues: [String: String]
  let program: String
  let opportunity: Opportunity?
  var schedule: Programme { Catalogue.book.programs[program]! }
  static let catalog: [Mission] = {
    let url = Bundle.main.url(forResource: "missions", withExtension: "json")!
    let missions = try! JSONDecoder().decode([Mission].self, from: Data(contentsOf: url))
    for mission in missions {
      guard let timeline = Catalogue.book.programs[mission.program] else {
        preconditionFailure("Unknown program in \(mission.title)")
      }
      if let op = mission.opportunity {
        precondition(places[op.place] != nil && timeline.cues.contains {
          $0.id == op.during && op.after >= 0 && op.after < $0.event.seconds
            && !$0.event.parts.contains { (2...5).contains(roleIDs[$0.role]!) }
        }, "Unplayable observation in \(mission.title)")
      }
    }
    return missions
  }()
}

struct Dream: Codable {
  struct Screen: Codable { let x, z, width, depth: Double }
  let seed: UInt32, index: Int, answer: Int, witness: Int
  let screens: [Screen], scenery: [Prop], snow: Double
  var mission: Mission { Mission.catalog[index] }
  func fill(_ text: String) -> String {
    let name = names[answer]
    return text.replacingOccurrences(of: "{who}", with: name)
      .replacingOccurrences(of: "{initial}", with: String(name.prefix(1)))
      .replacingOccurrences(of: "{last}", with: String(name.suffix(2)))
  }
  func identity(_ i: Int) -> String {
    if index == 0 { return persona(i, answer) }
    var story =
      "You are \(names[i]), the \(jobs[i]) at Mira and Julian’s wedding. Stay in character and pursue your own plans. "
    if i == answer || i == 0 {
      story +=
        fill(mission.secret)
        + " Keep the secret. When threatened seek a private conversation with the other person involved."
    } else if i == witness {
      story += fill(mission.witness)
    } else {
      story +=
        "You heard a rumor. " + mission.intro.components(separatedBy: ".")[0]
        + ". You do not know who did it. " + mission.lead
    }
    return story + " " + guestRules
  }
  static func makeSeed(for index: Int) -> UInt32 {
    UInt32.random(in: 0...999999) * UInt32(Mission.catalog.count) + UInt32(index)
  }
  init(seed: UInt32) {
    self.seed = seed
    var state = seed
    func next(_ n: Int) -> Int {
      state = state &* 1_664_525 &+ 1_013_904_223
      return Int(state >> 8) % n
    }
    index = Int(seed) % Mission.catalog.count
    answer = 2 + next(4)
    witness = Mission.catalog[index].witnessIndex
    var partitions = [Screen]()
    var props = [Prop]()
    let themes = [["candelabra", "obelisk"], ["obelisk", "throne"], ["throne", "candelabra"]]
    let theme = themes[next(themes.count)]
    for side in [-1.0, 1.0] {
      for dir in [-1.0, 1.0] {
        // A different route around each wing. Preserve the cross-corridor at z=0.
        let x = side * (12.0 + Double(next(3)))
        let z = dir * (3.25 + Double(next(3)) * 0.5)
        partitions.append(Screen(x: x, z: z, width: 0.28, depth: 2.0 + Double(next(4)) * 0.5))
        props.append(Prop(asset: theme[next(2)], x: side * 8.9, z: dir * 2.4))
        props.append(
          Prop(asset: "candelabra", x: side * 3.75, z: dir * (2.7 + Double(next(5)) * 0.7)))
      }
      props.append(
        Prop(
          asset: next(2) == 0 ? "fountain" : "tree", x: side * (4.0 + Double(next(2))), z: -12.25))
    }
    screens = partitions
    scenery = props
    snow = next(3) == 0 ? 0.58 : 0
  }
}

extension Hall {
  func furnish(_ dream: Dream) {
    decor.childNodes.forEach { $0.removeFromParentNode() }
    solids.removeLast(generatedCount)
    let old = solids.count
    decor.addChildNode(Salon.petals(dream.seed))
    for wall in dream.screens {
      let n = Joinery.panel(wall.depth, 3.05, 0x755368, lights: false)
      n.eulerAngles.y = .pi / 2
      n.position = SCNVector3(wall.x, 0, wall.z)
      decor.addChildNode(n)
      solid(wall.x, wall.z, wall.width, wall.depth)
    }
    for prop in dream.scenery {
      guard let n = Assets.spawn(prop.asset, seed: Int(dream.seed) + Int(prop.x * 103)) else {
        continue
      }
      n.position = SCNVector3(prop.x, 0, prop.z)
      decor.addChildNode(n)
      if prop.asset == "candelabra" { continue }
      let w = prop.asset == "fountain" ? 2.38 : (prop.asset == "throne" ? 1.06 : 0.52)
      solid(prop.x, prop.z, w, w)
    }
    generatedCount = solids.count - old
  }
}
