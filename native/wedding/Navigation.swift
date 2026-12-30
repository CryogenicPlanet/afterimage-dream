final class Navigation {
  private static let width = 97, height = 69
  private let mesh: OpaquePointer?
  private var cells = [Int32](repeating: 0, count: width * height)

  init(open: Set<Int>) {
    var mask = [UInt8](repeating: 0, count: Self.width * Self.height)
    for i in open where mask.indices.contains(i) { mask[i] = 1 }
    mesh = vows_nav_create(mask, Int32(Self.width), Int32(Self.height))
  }

  deinit { vows_nav_free(mesh) }

  func path(_ from: Point, _ to: Point) -> [Point]? {
    func index(_ p: Point) -> Int32? {
      let x = (p.x * 2).rounded() + 48
      let z = (p.y * 2).rounded() + 34
      guard x >= 0, x < Double(Self.width), z >= 0, z < Double(Self.height) else { return nil }
      return Int32(z) * Int32(Self.width) + Int32(x)
    }
    guard let mesh, let a = index(from), let b = index(to) else { return nil }
    let capacity = Int32(cells.count)
    let n = vows_nav_path(mesh, a, b, &cells, capacity)
    guard n >= 0 else { return nil }
    return cells.prefix(Int(n)).reversed().map {
      Point(Double(Int($0) % Self.width) / 2 - 24, Double(Int($0) / Self.width) / 2 - 17)
    }
  }
}
