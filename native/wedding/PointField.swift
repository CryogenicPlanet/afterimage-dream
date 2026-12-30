import Foundation

enum PointField {
  // Two float4 streams per volume. Point diameter travels in the fourth
  // colour component. Negative diameters are airborne and drift on the GPU.
  struct Batch {
    var xyz = [SIMD4<Float>](), rgba = [SIMD4<Float>]()
    mutating func dot(
      _ x: Double, _ y: Double, _ z: Double, _ color: SIMD3<Float>, _ radius: Double
    ) {
      xyz.append(SIMD4(Float(x), Float(y), Float(z), 1))
      rgba.append(SIMD4(color, Float(radius)))
    }
  }
  static func build() -> [Batch] {
    var seed: UInt64 = 7301
    func rand() -> Double {
      seed = seed &* 6_364_136_223_846_793_005 &+ 1
      return Double(seed >> 40) / 16_777_216
    }
    let colors: [SIMD3<Float>] = [
      [1, 0.018, 0.095], [1, 0.15, 0.018], [1, 0.57, 0.055], [0.05, 0.93, 0.41], [0.016, 0.56, 1],
      [0.42, 0.034, 1], [1, 0.014, 0.52],
    ]
    func tint(_ x: Double) -> SIMD3<Float> {
      let f = (x + 2100).truncatingRemainder(dividingBy: 7)
      let i = Int(f)
      return colors[i] + (colors[(i + 1) % 7] - colors[i]) * Float(f - Double(i))
    }
    var arches = Batch()
    var dust = Batch()
    for j in 0...38 {
      let z = 8.4 - Double(j) * 0.432
      let major = j % 9 == 0 || j == 38
      for i in 0...540 {
        let a = Double(i) * Double.pi / 540
        let x = 9.85 * cos(a)
        let y = 3.08 + 3.8 * sin(a)
        let c = tint(Double(j) * 0.082 + a * 1.7)
        let gain = Float(major ? 1.7 : 0.28)
        arches.dot(x, y, z, c * gain * Float(rand() + 0.15), major ? 0.041 : 0.024)
        if major { arches.dot(x, y - 0.11, z, c * 0.53, 0.027) }
      }
    }
    for side in [-1.0, 1.0] {
      for j in 0...8 {
        let z = 8.2 - Double(j) * 2
        let c = tint(Double(j) * 0.71 + (side < 0 ? 2.9 : 0.4))
        let x = side * 9.62
        for row in 0..<115 {
          for col in 0..<12 {
            let a = Double(col) * Double.pi / 6
            arches.dot(
              x + cos(a) * 0.15, Double(row) * 0.034, z + sin(a) * 0.15, c * Float(0.15 + rand()),
              0.025)
          }
        }
        for i in 0...155 {
          let a = Double(i) * Double.pi / 155
          arches.dot(x, 3.9 + sin(a) * 1.35, z + cos(a), c * 1.3, 0.038)
        }
        for h in [0.22, 3.8] {
          arches.dot(x, h, z, c * 2.8, 0.105)
          dust.dot(x, h, z, c * 0.48, 2.2)
        }
        for _ in 0..<840 {
          let u = rand()
          dust.dot(
            x - side * u * 3.2, rand() * 5.6, z + (rand() - 0.5) * (0.28 + u * 1.3),
            c * Float(rand() * 0.57), -0.021)
        }
      }
      for i in 0..<450 {
        let z = 8.9 - Double(i) * 0.038
        let c = tint(z * 0.22 + side * 1.4)
        for k in 0..<4 {
          arches.dot(
            side * (2.04 + Double(k) * 0.041), 0.03, z, c * Float(0.3 + rand() * 1.5), 0.024)
        }
      }
    }
    for j in 0..<5 {
      let z = Double(j) * 3.9 - 7.6
      for k in -12...12 {
        let x = Double(k) * 0.78
        let y = 4.98 + 0.018 * x * x
        let c = tint(x * 0.42 + z * 0.16 + 0.3)
        dust.dot(x, y, z, c * 0.58, 1.95)
        for _ in 0..<60 {
          dust.dot(
            x + (rand() - 0.5) * 0.55, rand() * y, z + (rand() - 0.5) * 0.55,
            c * Float(rand()) * 0.6, -0.016)
        }
        for _ in 0..<130 {
          arches.dot(
            x + (rand() - 0.5) * 0.42, 0.028, z + (rand() - 0.5) * 4.6, c * Float(rand() * 0.74),
            0.024)
        }
      }
    }
    for _ in 0..<27000 {
      let x = rand() * 40 - 20
      let y = rand() * 8
      let z = rand() * 32 - 16
      dust.dot(x, y, z, tint(x * 0.3 + z * 0.21) * Float(rand() * 0.7), -0.013)
    }
    // A spectral caustic runs around the cornice and crosses the aisle.
    for j in 0..<4 {
      let z = -6.2 + Double(j) * 3.8
      for row in 0..<25 {
        let f = Double(row) / 24
        for k in 0...450 {
          let x = Double(k) * 0.042 - 9.45
          let y = 5.14 + 0.014 * x * x + 0.57 * f
          let hue = tint(5.9 * f + 0.3 * sin(x * 0.65) + Double(j) * 0.4)
          let c = hue * Float(0.24 + rand() * 0.85)
          arches.dot(x, y, z + f * 0.51, c, 0.022)
          if k % 12 == 0 && row % 6 == 0 {
            dust.dot(x, y, z + f * 0.51, hue * 0.135, 0.83)
          }
          if j == 3 || j == 1 {
            arches.dot(x, 0.026, z + f * 1.76 + 0.21 * cos(x * 0.7), c * 0.64, 0.023)
          }
        }
      }
    }
    return [arches, dust]
  }
}
