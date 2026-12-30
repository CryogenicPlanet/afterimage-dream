import SceneKit

// Only projections participate. Each swing commits before contact, so the
// player can dodge it. Recheck the room after a mid-swing Architect edit.
struct Pursuit {
  struct Hunter {
    var routeAt = 0.0, ready = 0.0
    var swing: Double?
  }
  var hunters = [Int: Hunter]()
  var hits = 0, immuneUntil = 0.0
}

extension Game {
  func recruit() {
    guard r.tension >= 75 else { return }
    let count = r.tension == 100 ? 7 : 3
    guard pursuit.hunters.count < count else { return }
    if pursuit.hunters.isEmpty {
      if let run = director.current { hold(run, "The crowd has turned.") }
      say("The guests turn on you. Run!", 3)
      record("Subconscious", "Pursuit began at \(r.tension)%")
    }
    let nearest = people.indices.filter { $0 >= 8 && pursuit.hunters[$0] == nil }
      .sorted { distance(people[$0].pos, p) < distance(people[$1].pos, p) }
    for i in nearest.prefix(count - pursuit.hunters.count) {
      pursuit.hunters[i] = Pursuit.Hunter()
      let a = people[i]
      a.escape = nil
      a.dancing = false
      a.follow = nil
      a.activity = "Pursuing the dreamer"
    }
  }

  func pursue(_ i: Int) -> Double {
    guard var h = pursuit.hunters[i] else { return 0 }
    defer { pursuit.hunters[i] = h }
    let a = people[i]
    let delta = p - a.pos
    let dist = distance(p, a.pos)
    let close =
      dist < 1.24
      && (1...12).allSatisfy { k in
        let q = a.pos + delta * (Double(k) / 12)
        return hall.clear(q.x, q.y)
      }
    if close && elapsed >= h.ready && h.swing == nil {
      h.swing = elapsed
      h.ready = elapsed + 1.9
    }
    if let start = h.swing {
      a.route = []
      let t = elapsed - start
      if t >= 0.48 {
        h.swing = nil
        h.routeAt = elapsed + 0.35
        if close && feet < 1.05 && elapsed >= pursuit.immuneUntil {
          pursuit.hits += 1
          pursuit.immuneUntil = elapsed + 1.7
          walk(delta * (0.76 / max(0.01, dist)))
          record("Subconscious", "Guest \(i) struck you · \(pursuit.hits)/3")
          if pursuit.hits >= 3 {
            step(-1)
          } else {
            say(
              pursuit.hits == 1 ? "They hit you. Keep moving." : "One more hit and you wake up.",
              1.6)
          }
        }
      }
      return t < 0.3 ? -t : min(1, (t - 0.30) / 0.16)
    }
    if close {
      a.route = []
    } else if elapsed >= h.routeAt {
      a.route = routes.path(a.pos, p)
      h.routeAt = elapsed + 0.35 + Double(i % 5) * 0.035
    }
    return max(0, 1 - (elapsed - (h.ready - 1.42)) / 0.25)
  }
}
