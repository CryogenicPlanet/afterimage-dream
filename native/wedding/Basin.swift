import SceneKit

// Linear shallow-water waves on three circular domains. Closed cells reflect
// the incident wave at the bronze lip and the central column.
final class Basin {
  private static let n = 96
  private var height = [Float](repeating: 0, count: n * n * 3)
  private var old = [Float](repeating: 0, count: n * n * 3)
  private var cells = [(Int, Int, Int, Int, Int)]()
  private var hits = [Int]()
  private var remainder = 0.0
  private(set) var travel = 0.0
  init() {
    let n = Self.n
    let mid = Float(n - 1) * 0.5
    for tier in 0..<3 {
      let base = tier * n * n
      let radius: Float = 1.18 - Float(tier) * 0.37
      let center: Float = [0.23, 0.17, 0.11][tier]
      func wet(_ x: Int, _ y: Int) -> Bool {
        let r = hypot(Float(x) - mid, Float(y) - mid)
        return r < mid - 0.8 && r > mid * center / radius
      }
      for y in 1..<(n - 1) {
        for x in 1..<(n - 1) where wet(x, y) {
          let i = base + y * n + x
          cells.append(
            (
              i, wet(x - 1, y) ? i - 1 : i, wet(x + 1, y) ? i + 1 : i, wet(x, y - 1) ? i - n : i,
              wet(x, y + 1) ? i + n : i
            ))
        }
      }
      let r = mid * (tier == 2 ? 0.265 : radius - 0.159) / radius
      for j in 0..<12 {
        let a = Float(j) * Float.pi / 6
        hits.append(
          base + Int((mid + r * sin(a)).rounded()) * n + Int((mid + r * cos(a)).rounded()))
      }
    }
  }
  func advance(_ dt: Double, gravity: Double) -> Bool {
    remainder += min(0.1, dt)
    guard remainder >= 1.0 / 30 else { return false }
    // Scale simulated time by sqrt(g) and use bounded substeps for the CFL limit.
    let scale = sqrt(gravity)
    let steps = max(1, Int(ceil(scale * 2)))
    let speed = Float(scale * 2 / Double(steps))
    let c2: Float = 0.32 * speed * speed
    while remainder >= 1.0 / 30 {
      remainder -= 1.0 / 30
      travel += scale / 30
      for _ in 0..<steps {
        for (i, l, r, u, d) in cells {
          let h = height[i]
          let lap = height[l] + height[r] + height[u] + height[d] - 4 * h
          old[i] = h + (h - old[i]) * (gravity == 0 ? 0 : 0.971) + c2 * lap
        }
        swap(&old, &height)
        for (j, i) in hits.enumerated() {
          let phase = Float(j) * 2.39996
          let t = Float(travel) * 27 + phase
          height[i] = speed * (0.27 * sin(t) + 0.13 * sin(2.3 * t + phase))
        }
      }
    }
    return true
  }
  // Pack signed normal slopes in a linear texture. SceneKit binds this through
  // the emission sampler, consumed and replaced by the surface modifier.
  func slopes() -> CGImage {
    let n = Self.n
    var bytes = [UInt8](repeating: 128, count: height.count * 4)
    for (i, l, r, u, d) in cells {
      bytes[i * 4] = UInt8(clamping: Int(128 + 260 * (height[l] - height[r])))
      bytes[i * 4 + 1] = UInt8(clamping: Int(128 + 260 * (height[u] - height[d])))
    }
    return CGImage(
      width: n, height: 3 * n, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: n * 4,
      space: CGColorSpace(name: CGColorSpace.linearSRGB)!,
      bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
      provider: CGDataProvider(data: Data(bytes) as CFData)!, decode: nil, shouldInterpolate: true,
      intent: .defaultIntent)!
  }
  var energy: Float { height.reduce(0) { $0 + $1 * $1 } }
}
