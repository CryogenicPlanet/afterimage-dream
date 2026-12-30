import SceneKit
import simd

/// A parked car, built in metres with the nose toward -Z. Geometry is batched by finish.
enum Motor {
  private typealias V = SIMD3<Double>
  private static let tau = Double.pi * 2

  static func make(_ seed: Int) -> SCNNode {
    let n = seed.magnitude
    let car = Coach(style: Int(n % 3), color: Int(n % 7))
    return car.build()
  }

  private final class Coach {
    let style: Int
    let paint: Surface
    let glass = Surface("Smoked glass", 0x192b39, 0.48, 0.085)
    let trim = Surface("Graphite", 0x14161a, 0.24, 0.38)
    let chrome = Surface("Brushed alloy", 0xc6c8cc, 0.86, 0.2)
    let rubber = Surface("Tire", 0x202022, 0.0, 0.79)
    let steel = Surface("Rotor", 0x5b5b61, 0.68, 0.4)
    let led = Surface("Running lights", 0xdcf2ff, 0.25, 0.14, glow: 0.83)
    let red = Surface("Tail lights", 0xf41d17, 0.25, 0.18, glow: 0.55)
    let axle: Double
    let belt: Double
    let roof: Double
    let rear: Double
    let rearTop: Double
    let frontTop: Double
    let half = 2.22

    init(style: Int, color: Int) {
      self.style = style
      // Fastback, executive saloon, and shooting brake.
      axle = [1.32, 1.37, 1.39][style]
      belt = [0.885, 0.95, 1.01][style]
      roof = [1.29, 1.44, 1.56][style]
      rear = [1.67, 1.47, 1.96][style]
      rearTop = [0.64, 0.83, 1.55][style]
      frontTop = [-0.22, -0.33, -0.44][style]
      let colors = [0x822233, 0x294762, 0xeee7d8, 0x214e46, 0x3b3d46, 0x95634b, 0xaeb5be]
      paint = Surface("Lacquer", colors[color], 0.52, 0.205)
    }

    func width(_ z: Double) -> Double {
      let flare = (abs(z) - axle) / 0.5
      let corner = pow(max(0, (abs(z) - 1.8) / 0.42), 2)
      return 0.914 + 0.052 * exp(-flare * flare) - 0.109 * corner
    }

    func shoulder(_ z: Double) -> Double {
      let hood = max(0, (-z - 0.93) / 1.29)
      return belt + 0.02 * z - 0.142 * hood * hood - 0.05 * pow(max(0, z - 1.6) / 0.62, 2)
    }

    func depth(_ z: Double, _ u: Double) -> Double {
      let end = max(0, (abs(z) - 1.8) / 0.42)
      return z - (z > 0 ? 0.14 : -0.17) * u * u * end * end
    }

    func deck(_ z: Double, _ u: Double) -> V {
      let ridge = exp(-pow((abs(u) - 0.83) / 0.14, 2))
      let y = shoulder(z) + 0.036 * (1 - u * u) + 0.026 * ridge - 0.055 * pow(u, 12)
      return V(u * width(z), y, depth(z, u))
    }

    func sill(_ z: Double) -> Double {
      let d = abs(abs(z) - axle)
      if d > 0.398 { return 0.16 }
      return 0.354 + sqrt(max(0, 0.398 * 0.398 - d * d))
    }

    func side(_ sign: Double, _ z: Double, _ t: Double) -> V {
      let top = deck(z, sign)
      let inset = 0.049 * pow(1 - t, 4) + 0.013 * sin(2 * Double.pi * t)
      let y = sill(z) * (1 - t) + top.y * t
      return V(sign * (width(z) - inset), y, top.z)
    }

    func body() {
      paint.patch(40, 112, flip: true) { u, v in self.deck((2 * v - 1) * self.half, 2 * u - 1) }
      for sign in [-1.0, 1.0] {
        // Sample the wheel opening at equal angles and carry the folded lip into the well.
        var zs = [-half]
        for a in [-axle, axle] {
          let start = zs.last!
          for i in 1...18 { zs.append(start + (a - 0.399 - start) * Double(i) / 18) }
          for i in 0...36 { zs.append(a - 0.398 * cos(Double(i) * Double.pi / 36)) }
          zs.append(a + 0.399)
        }
        let last = zs.last!
        for i in 1...18 { zs.append(last + (half - last) * Double(i) / 18) }
        let count = zs.count - 1
        paint.patch(count, 14, flip: sign > 0) { u, v in
          self.side(sign, zs[Int((u * Double(count)).rounded())], v)
        }
        trim.patch(count, 1) { u, v in
          let p = self.side(sign, zs[Int((u * Double(count)).rounded())], 0)
          return V(p.x * (1 - v * 0.42), p.y, p.z)
        }
        // A dark liner closes the wheelhouse behind the tire. A rolled edge
        // around the cut-out catches a thin highlight above the sidewall.
        for a in [-axle, axle] {
          trim.patch(40, 1, flip: sign > 0) { u, v in
            let z = a - 0.398 * cos(Double.pi * u)
            return V(sign * 0.543, 0.16 + (self.sill(z) - 0.16) * v, z)
          }
          paint.patch(40, 4, flip: sign > 0) { u, v in
            let z = a - 0.398 * cos(Double.pi * u)
            let p = self.side(sign, z, v * 0.18)
            return p + V(sign * 0.009 * sin(v * Double.pi), 0, 0)
          }
        }
        for t in [0.08, 0.81] {
          let finish = t < 0.5 ? chrome : paint
          let span = axle - 0.42
          finish.patch(32, 1, flip: sign > 0) { u, v in
            self.side(sign, (2 * u - 1) * span, t + v * 0.018) + V(sign * 0.003, 0, 0)
          }
        }
        for z in style == 0 ? [-0.85, 0.59] : [-0.85, 0.15, 0.89] {
          trim.patch(1, 18, flip: sign > 0) { u, v in
            let seam = z + (u - 0.5) * 0.008 + 0.055 * (1 - v) * (z > 0 ? -1 : 1)
            return self.side(sign, seam, 0.105 + v * 0.895) + V(sign * 0.002, 0, 0)
          }
          if z > 0 {
            let p = side(sign, z - 0.14, 0.75)
            trim.oval(p, V(0.015, 0.023, 0.105))
            chrome.oval(p + V(sign * 0.012, 0.004, 0), V(0.015, 0.012, 0.089))
          }
        }
        fascia(sign)
        cabinSide(sign)
        for z in [-axle, axle] { wheel(sign, z) }
      }
      trim.patch(1, 1) { u, v in V((u - 0.5) * 1.52, 0.161, (v - 0.5) * 4.23) }
    }

    func nose(_ sign: Double, _ u: Double, _ t: Double, _ offset: Double = 0) -> V {
      let top = deck(half * sign, u)
      let edge = side(1, half * sign, t)
      let roll = 0.021 * sin(t * Double.pi * 2)
      return V(u * edge.x, 0.16 + (top.y - 0.16) * t, top.z + sign * (offset + roll * (1 - u * u)))
    }

    func fascia(_ sign: Double) {
      let front = sign < 0
      paint.patch(40, 16, flip: front) { u, t in self.nose(sign, 2 * u - 1, t) }
      trim.patch(32, 5, flip: front) { u, t in
        self.nose(sign, (2 * u - 1) * (0.91 - 0.09 * t), t * 0.26, 0.007)
      }
      if front {
        trim.patch(26, 6, flip: true) { u, t in
          self.nose(sign, (2 * u - 1) * (0.36 + 0.11 * t), 0.18 + 0.6 * t, 0.012)
        }
        for i in 0...6 {
          chrome.patch(18, 1, flip: true) { u, v in
            let t = Double(i) / 6
            return self.nose(
              sign, (2 * u - 1) * (0.356 + 0.106 * t), 0.19 + 0.57 * t + v * 0.012, 0.016)
          }
        }
      } else {
        chrome.patch(10, 2) { u, t in self.nose(1, (2 * u - 1) * 0.28, 0.34 + t * 0.16, 0.01) }
        for s in [-1.0, 1.0] {
          let p = nose(1, s * 0.69, 0.107, 0.029)
          chrome.oval(p, V(0.092, 0.044, 0.025))
          trim.oval(p + V(0, 0, 0.012), V(0.083, 0.035, 0.021))
        }
      }
      for s in [-1.0, 1.0] {
        func lamp(_ u: Double, _ v: Double, _ depth: Double) -> V {
          let x = front ? 0.48 + 0.49 * u : 0.34 + 0.635 * u
          let t = 0.642 + 0.135 * u + v * (0.21 - 0.09 * u)
          return nose(sign, s * x, t, depth)
        }
        trim.patch(16, 4, flip: sign * s < 0) { u, v in lamp(u, v, 0.013) }
        for h in [0.12, 0.69] {
          (front ? led : red).patch(14, 2, flip: sign * s < 0) { u, v in
            lamp(0.045 + 0.91 * u, h + 0.18 * v, 0.018)
          }
        }
        if front {
          trim.patch(30, 1, flip: s < 0) { u, v in
            self.deck(-2.205 + u * 1.2, s * (0.47 + u * 0.24 + v * 0.008)) + V(0, 0.002, 0)
          }
        }
      }
    }

    // The roof shares its four boundary curves with the windows.
    func window(_ s: Double, _ u: Double, _ v: Double) -> V {
      let bottomZ = -1.025 + (rear + 1.025) * u
      let topZ = frontTop + (rearTop - frontTop) * u
      let base = deck(bottomZ, s * 0.93)
      let crown = roof - 0.062 - 0.047 * pow(2 * u - 1, 2)
      let x = base.x * (1 - v) + s * (0.68 - 0.032 * pow(2 * u - 1, 2)) * v
      return V(
        x + s * 0.024 * sin(v * Double.pi), base.y * (1 - v) + crown * v,
        bottomZ * (1 - v) + topZ * v)
    }

    func cabinSide(_ s: Double) {
      glass.patch(40, 12, flip: s > 0) { u, v in self.window(s, u, v) }
      for start in [0.0, 0.905] {
        paint.patch(6, 12, flip: s > 0) { u, v in
          let width = start == 0 ? 0.043 : 0.095
          return self.window(s, start + u * width, v) + V(s * 0.004, 0, 0)
        }
      }
      let pillar = style == 0 ? 0.61 : 0.451
      trim.patch(3, 12, flip: s > 0) { u, v in
        self.window(s, pillar + u * 0.04, v) + V(s * 0.005, 0, 0)
      }
      for t in [0.0, 0.963] {
        chrome.patch(40, 1, flip: s > 0) { u, v in
          self.window(s, u, t + v * 0.037) + V(s * 0.009, 0.002, 0)
        }
      }
      let p = window(s, 0.09, 0.09)
      let mirror = p + V(s * 0.139, 0.063, 0.055)
      trim.rod(p, mirror, 0.031, 0.022)
      paint.oval(mirror, V(0.106, 0.052, 0.079))
      chrome.oval(mirror + V(0, 0, 0.055), V(0.084, 0.042, 0.025))

      let edge = s < 0 ? 0.0 : 1.0
      func screen(_ u: Double, _ v: Double) -> V {
        let p = window(1, edge, v)
        let base = deck(p.z, 0.93 * u).y - deck(p.z, 0.93).y
        let lift = (1 - v) * base + v * 0.062 * (1 - u * u)
        return V(u * p.x, p.y + lift, p.z + s * 0.079 * sin(Double.pi * v) * (1 - u * u))
      }
      glass.patch(28, 12, flip: s < 0) { u, v in screen(2 * u - 1, v) }
      for t in [0.0, 0.971] {
        trim.patch(28, 1, flip: s < 0) { u, v in
          screen(2 * u - 1, t + 0.029 * v) + V(0, 0.002, s * 0.002)
        }
      }
    }

    func wheel(_ s: Double, _ z: Double) {
      let center = V(0, 0.353, z)
      func polar(_ a: Double, _ r: Double, _ x: Double) -> V {
        center + V(s * x, r * cos(a), r * sin(a))
      }
      func ring(_ finish: Surface, _ x1: Double, _ r1: Double, _ x2: Double, _ r2: Double) {
        let flip = finish === rubber || r2 == r1 ? s < 0 : s * (r2 - r1) > 0
        finish.patch(52, 1, flip: flip) { u, v in
          polar(u * tau, r1 + (r2 - r1) * v, x1 + (x2 - x1) * v)
        }
      }
      let profile: [(Double, Double)] = [
        (0.682, 0.236), (0.682, 0.303), (0.691, 0.331), (0.709, 0.348), (0.729, 0.353),
        (0.757, 0.353), (0.76, 0.347), (0.765, 0.353), (0.816, 0.353), (0.82, 0.347),
        (0.824, 0.353), (0.869, 0.353), (0.873, 0.347), (0.877, 0.353), (0.899, 0.353),
        (0.919, 0.346), (0.932, 0.326), (0.94, 0.292), (0.941, 0.275), (0.936, 0.25),
        (0.929, 0.236),
      ]
      for (a, b) in zip(profile, profile.dropFirst()) { ring(rubber, a.0, a.1, b.0, b.1) }
      ring(trim, 0.834, 0.001, 0.834, 0.247)
      ring(trim, 0.682, 0.236, 0.93, 0.236)
      ring(steel, 0.859, 0.017, 0.859, 0.195)
      ring(chrome, 0.933, 0.248, 0.94, 0.226)
      ring(chrome, 0.94, 0.226, 0.91, 0.218)
      ring(steel, 0.898, 0.059, 0.944, 0.061)
      ring(chrome, 0.944, 0.001, 0.944, 0.061)
      ring(trim, 0.947, 0.001, 0.947, 0.028)
      let spokes = [5, 10, 7][style]
      for i in 0..<spokes {
        let a = Double(i) * tau / Double(spokes)
        let hub = polar(a, 0.032, 0.916)
        let joint = polar(a + 0.075, 0.132, 0.898)
        chrome.rod(hub, joint, 0.029, 0.021)
        for split in [-0.108, 0.108] {
          chrome.rod(joint, polar(a + split + 0.088, 0.235, 0.927), 0.018, 0.012)
        }
      }
      for i in 0..<5 {
        trim.oval(polar(Double(i) * tau / 5, 0.043, 0.944), V(0.006, 0.008, 0.008))
      }
    }

    func build() -> SCNNode {
      let root = SCNNode()
      root.name = ["Fastback", "Saloon", "Shooting brake"][style]
      body()
      paint.patch(24, 24, flip: true) { u, v in
        let p = self.window(1, v, 1)
        let x = 2 * u - 1
        return V(x * p.x, p.y + 0.062 * (1 - x * x), p.z)
      }
      for batch in [paint, glass, trim, chrome, rubber, steel, led, red] { batch.attach(to: root) }
      return root
    }
  }
}
