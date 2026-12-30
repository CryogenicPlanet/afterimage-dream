import SceneKit

final class Dynamics {
  private var wall = [Int32]()
  private var loose = [Int32: SCNNode]()
  private var dropped = [Int32: Prop]()
  private var summoned = [Int32]()
  private var pose = [Float](repeating: 0, count: 7)
  func reset(_ hall: Hall, _ root: SCNNode) {
    vows_reset()
    for node in hall.decor.childNodes where node.name == "candelabra" {
      hall.ignition.stands.append(CandleStand(node, summoned: false))
    }
    _ = vows_box(0, 0.003, 0.5, 2.375, 0.010, 8.5, 0)
    wall.removeAll()
    loose.removeAll()
    dropped.removeAll()
    summoned.removeAll()
    for (x, z, w, d) in hall.solids {
      let h: Float = w > 1.8 && d > 1.8 ? 0.46 : 1.55
      _ = vows_box(Float(x), h, Float(z), Float(w - 0.22), h, Float(d - 0.22), 0)
    }
    _ = vows_box(0, 4.15, 9, 3.06, 1.15, 0.16, 0)
    rebuildWall(hall)
    for (x, z) in [(2.75, 5.45), (3.4, 5.58), (3.05, 5.55)] {
      drop(Assets.spawn("gift")!, root, x, z, permanent: true)
    }
  }
  func rebuildWall(_ hall: Hall) {
    wall.forEach { vows_remove($0) }
    wall = hall.partition.spans().map { x, y, w, h in
      vows_box(Float(x), Float(y), 9, Float(w / 2), Float(h / 2), 0.2, 0)
    }
  }
  // Rebuild static colliders, preserving the pose and velocity of surviving bodies.
  func reconcile(_ props: [Prop]) -> [Prop] {
    var retained = [Prop]()
    var pending = props
    for id in dropped.keys.sorted() {
      if let item = dropped[id], let i = pending.firstIndex(of: item) {
        retained.append(pending.remove(at: i))
      } else {
        vows_remove(id)
        loose.removeValue(forKey: id)?.removeFromParentNode()
        dropped.removeValue(forKey: id)
      }
    }
    for id in summoned {
      vows_remove(id)
    }
    summoned.removeAll()
    return retained
  }
  func fixed(_ x: Double, _ z: Double, _ w: Double, _ h: Double, _ d: Double) {
    summoned.append(
      vows_box(Float(x), Float(h / 2), Float(z), Float(w / 2), Float(h / 2), Float(d / 2), 0))
  }
  func block(_ x: Double, _ z: Double, _ r: Double, _ height: Double) {
    summoned.append(
      vows_box(Float(x), Float(height / 2), Float(z), Float(r), Float(height / 2), Float(r), 0))
  }
  func drop(_ item: SCNNode, _ root: SCNNode, _ x: Double, _ z: Double, permanent: Bool = false) {
    let gift = item.name == "gift"
    let carrier = SCNNode()
    carrier.addChildNode(item)
    item.position.y = gift ? -0.25 : -0.39
    let y: Float = permanent ? (x == 3.05 ? 0.79 : 0.26) : 1.45
    carrier.position = SCNVector3(x, Double(y), z)
    root.addChildNode(carrier)
    let id = vows_box(
      Float(x), y, Float(z), gift ? 0.31 : 0.25, gift ? 0.25 : 0.39, gift ? 0.29 : 0.15, 1)
    loose[id] = carrier
    if !permanent { dropped[id] = Prop(asset: gift ? "gift" : "case", x: x, z: z) }
  }
  func advance(_ dt: Double, _ player: Point, feet: Double = 0) {
    vows_step(Float(dt), Float(player.x), Float(player.y), Float(feet))
    for (id, n) in loose where vows_pose(id, &pose) == 1 {
      n.simdPosition = SIMD3(pose[0], pose[1], pose[2])
      n.simdOrientation = simd_quatf(ix: pose[3], iy: pose[4], iz: pose[5], r: pose[6])
    }
  }
  var positions: [[Float]] {
    loose.keys.sorted().map {
      let p = loose[$0]!.simdPosition
      return [p.x, p.y, p.z]
    }
  }
}
