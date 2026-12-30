import SceneKit

extension Game {
  // Prefer a visible anchor, trying progressively wider angles if facing a wall.
  func aerialAnchor() -> Point? {
    for offset in [0.0, 0.35, -0.35, 0.75, -0.75, 1.57, -1.57, Double.pi] {
      let forward = Point(-sin(yaw + offset), -cos(yaw + offset))
      for range in [6.0, 5, 4, 3] {
        let at = p + forward * range
        if abs(at.x) > 21 || abs(at.y) > 14 { continue }
        if mood.props.contains(where: {
          $0.asset == "dragon" && distance(at, Point($0.x, $0.z)) < 7
        }) {
          continue
        }
        if (1...24).allSatisfy({ k in
          let q = p + forward * (range * Double(k) / 24)
          return hall.clear(q.x, q.y)
        }) {
          return at
        }
      }
    }
    return nil
  }

  func quickEffect(_ request: String) -> Bool {
    let text = request.lowercased().trimmingCharacters(
      in: .punctuationCharacters.union(.whitespacesAndNewlines))
    let rule: String
    if ["start the first dance", "start the dance", "first dance", "have the couple dance", "make the bride and groom dance"].contains(text) {
      rule = "stage('dance')"
    } else if ["take a group photo", "start the group photo", "gather everyone for a photo"].contains(text) {
      rule = "stage('portrait')"
    } else if ["start the toast", "make a toast"].contains(text) {
      rule = "stage('toast')"
    } else if text.range(
      of:
        #"^(?:please )?(?:(?:summon|spawn|create|bring in|make|add) )?(?:a |the )?dragon(?: appears?| shows up)?(?: here| in front of me| at the wedding)?$"#,
      options: .regularExpression) != nil
    {
      guard let q = aerialAnchor() else {
        say("Look toward an open space for the dragon.")
        return true
      }
      rule = "create('dragon',\(q.x),\(q.y))"
    } else if [
      "the candle falls down and the carpet catches fire", "knock over the candle",
      "tip the candle over", "the candle falls over", "knock over the candelabra",
      "the candle should fall and light the carpet on fire", "tip a candle onto the carpet",
      "knock a candle onto the carpet",
    ].contains(text) {
      rule = "fallCandle()"
    } else if ["put out the fire", "extinguish the fire", "extinguish"].contains(text) {
      rule = "extinguish()"
    } else if ["restore the candles", "restore the candelabra", "put the candles back"].contains(
      text)
    {
      rule = "restoreCandles()"
    } else if ["soak the carpet", "wet the carpet", "soak the runner"].contains(text) {
      rule = "soak(0,0.5,9)"
    } else {
      return false
    }
    record("You → Architect", request)
    record("Rule", rule)
    guard let change = evaluate(rule, mood) else {
      say("The dream can't hold another one here.")
      return true
    }
    let result = setWorld(change, rule.hasPrefix("create") ? 4 : change.direction == nil ? 2 : 0)
    if !result.ok { say(result.message) }
    return true
  }
}
