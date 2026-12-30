import Foundation

func gravityCommand(_ request: String) -> Double? {
  let text = request.lowercased().trimmingCharacters(
    in: .whitespacesAndNewlines.union(
      .punctuationCharacters.subtracting(CharacterSet(charactersIn: "%"))))
  if ["reset gravity", "normal gravity", "restore gravity", "set gravity to normal"].contains(text)
  {
    return 1
  }
  if ["no gravity", "zero gravity", "turn off gravity", "disable gravity", "set gravity to zero"]
    .contains(text)
  {
    return 0
  }
  let pattern =
    #"^(?:please\s+)?(?:(?:set|lower|reduce|change|make|increase)\s+)?(?:the\s+)?gravity\s*(?:to|=|at)?\s*(\d+(?:\.\d+)?)\s*(?:%|percent)$"#
  guard
    let match = try? NSRegularExpression(pattern: pattern).firstMatch(
      in: text, range: NSRange(text.startIndex..., in: text)),
    let range = Range(match.range(at: 1), in: text), let percent = Double(text[range]),
    (0...400).contains(percent)
  else { return nil }
  return percent / 100
}

extension Game {
  // Maximum rise above the floor, leaving clearance for the capsule under the arches.
  func headroom(_ q: Point) -> Double {
    let x = abs(q.x)
    if abs(q.y + 8) < 0.42 || abs(q.y - 9) < 0.42 { return x > 10 ? 0.58 : 1.2 }
    if abs(x - 10) < 0.42 && abs(q.y) < 2.5 { return 0.85 }
    if q.y < -8 { return 8 }
    if x > 10 || q.y > 9 { return 3.2 }
    return 5.4
  }

  func integrateJump(_ dt: Double) {
    guard feet > 0 || verticalSpeed != 0 else { return }
    let dv = 9.81 * mood.gravity * dt
    feet += (verticalSpeed - dv / 2) * dt
    verticalSpeed -= dv
    let limit = headroom(p)
    if feet >= limit {
      feet = limit
      verticalSpeed = mood.gravity == 0 ? -abs(verticalSpeed) : 0
    } else if feet <= 0 {
      feet = 0
      verticalSpeed = 0
    }
  }
}
