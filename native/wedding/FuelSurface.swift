import Foundation

// Cell centres are 12.5 cm apart. Heat and fuel are independent, so a cooled
// patch stays damaged and a burnt-out cell cannot restart the front.
final class FuelSurface {
  static let pitch = 0.125
  struct Cell {
    var heat: Float = 0, fuel: Float = 1, moisture: Float = 0
    var power: Float {
      guard fuel > 0, heat >= 1, moisture == 0 else { return 0 }
      return min(1, 0.27 + (heat - 1) * 1.8) * min(1, fuel * 4)
    }
  }
  let center: FireSite, cols: Int, rows: Int, name: String
  let low: Point
  private(set) var cells: [Cell]
  private var next: [Cell]
  private let valid: [Bool], grain: [Float]
  private(set) var active = false
  init(_ name: String, _ center: FireSite, width: Double, depth: Double, round: Bool = false) {
    self.name = name
    self.center = center
    let w = Int((width / Self.pitch).rounded())
    let h = Int((depth / Self.pitch).rounded())
    cols = w
    rows = h
    low = Point(center.x - Double(w) * Self.pitch / 2, center.z - Double(h) * Self.pitch / 2)
    cells = Array(repeating: Cell(), count: w * h)
    next = cells
    valid = (0..<(w * h)).map { i in
      !round
        || hypot((Double(i % w) + 0.5) / Double(w) - 0.5, (Double(i / w) + 0.5) / Double(h) - 0.5)
          < 0.5
    }
    grain = (0..<(w * h)).map { i in
      let n = sin(Double(i) * 73.15 + 9.723) * 3412.59
      return Float(n - floor(n))
    }
  }
  func reset() {
    cells = Array(repeating: Cell(), count: cells.count)
    active = false
  }
  func position(_ i: Int) -> Point {
    low + Point(Double(i % cols) + 0.5, Double(i / cols) + 0.5) * Self.pitch
  }
  func index(_ p: Point) -> Int? {
    let f = (p - low) / Self.pitch
    guard f.x >= 0, f.y >= 0, f.x < Double(cols), f.y < Double(rows) else { return nil }
    let i = Int(f.y) * cols + Int(f.x)
    return valid[i] ? i : nil
  }
  @discardableResult func heat(at p: Point, energy: Float) -> Bool {
    guard let i = index(p), cells[i].fuel > 0, cells[i].moisture == 0 else { return false }
    cells[i].heat = min(1.5, cells[i].heat + energy)
    active = true
    return true
  }
  func quench(around p: Point? = nil, radius: Double = 0) {
    for i in cells.indices where valid[i] {
      if let p, distance(position(i), p) > radius { continue }
      cells[i].heat = 0
      if p != nil { cells[i].moisture = 1 }
    }
    active = true
  }
  // Fixed 50 ms step; only the previous frame can heat a neighbour.
  func step(wind: Float) {
    guard active else { return }
    active = false
    for i in cells.indices where valid[i] {
      var c = cells[i]
      let power = c.power
      if c.moisture > 0 {
        c.moisture = max(0, c.moisture - 0.001)
      } else if power > 0 {
        c.fuel = max(0, c.fuel - 0.05 / (3.9 + 3.7 * grain[i]))
        c.heat = min(1.5, c.heat + 0.095)
      } else {
        var transfer: Float = 0
        if c.fuel > 0 {
          if i % cols > 0 { transfer += cells[i - 1].power * (1 + wind) }
          if i % cols + 1 < cols { transfer += cells[i + 1].power * (1 - wind) }
          if i >= cols { transfer += cells[i - cols].power }
          if i + cols < cells.count { transfer += cells[i + cols].power }
          if i % cols > 0 {
            if i >= cols { transfer += 0.32 * cells[i - cols - 1].power }
            if i + cols < cells.count { transfer += 0.32 * cells[i + cols - 1].power }
          }
          if i % cols + 1 < cols {
            if i >= cols { transfer += 0.32 * cells[i - cols + 1].power }
            if i + cols < cells.count { transfer += 0.32 * cells[i + cols + 1].power }
          }
        }
        c.heat = max(0, c.heat * 0.98 - 0.004 + transfer * (0.04 + 0.055 * grain[i]))
      }
      next[i] = c
      if c.heat > 0 || c.moisture > 0 { active = true }
    }
    swap(&cells, &next)
  }
}
