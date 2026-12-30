import SceneKit

// A fixture owns all its pieces until the level or that fixture is removed.
// Each part starts at its rendered world transform, including the parent's spin.
final class CandleStand {
  let origin: Point
  let node: SCNNode
  let summoned: Bool
  private var handle: Int32
  private(set) var upright = true
  private(set) var pieces = [(id: Int32, node: SCNNode)]()
  private var pose = [Float](repeating: 0, count: 7)
  private var wickLife = 12.0
  init(_ node: SCNNode, summoned: Bool) {
    self.node = node
    self.summoned = summoned
    origin = Point(node.position.x, node.position.z)
    handle = vows_box(Float(origin.x), 0.71, Float(origin.y), 0.24, 0.71, 0.21, 0)
  }
  var lit: Bool { !upright && wickLife > 0 }
  func remove() {
    vows_remove(handle)
    node.removeFromParentNode()
    for piece in pieces {
      vows_remove(piece.id)
      piece.node.removeFromParentNode()
    }
  }
  func release(_ gravity: Double, toward direction: Point) -> Bool {
    guard upright else { return false }
    let impulse = direction * (gravity > 0 ? sqrt(gravity) : 1)
    let newID = vows_topple(Float(origin.x), Float(origin.y), Float(impulse.x), Float(impulse.y))
    guard newID >= 0 else { return false }
    vows_remove(handle)
    handle = newID
    upright = false
    return true
  }
  func snuff() {
    guard !upright else { return }
    wickLife = 0
    for taper in node.childNodes + pieces.map({ $0.node }) {
      taper.childNodes.first?.isHidden = true
    }
  }
  private func readPose(_ id: Int32, _ n: SCNNode) {
    guard vows_pose(id, &pose) == 1 else { return }
    n.simdPosition = SIMD3(pose[0], pose[1], pose[2])
    n.simdOrientation = simd_quatf(ix: pose[3], iy: pose[4], iz: pose[5], r: pose[6])
  }
  func advance(_ dt: Double, surfaces: [FuelSurface]) {
    guard !upright else { return }
    readPose(handle, node)
    // Shallow cups retain their tapers only until the frame tilts far enough.
    if node.simdTransform.columns.1.y < 0.68, let parent = node.parent {
      for taper in node.childNodes {
        guard let wax = taper.geometry as? SCNCylinder else { continue }
        let position = taper.simdWorldPosition
        let id = vows_detach(
          handle, position.x, position.y, position.z, Float(wax.radius), Float(wax.height / 2))
        guard id >= 0 else { continue }
        parent.addChildNode(taper)
        pieces.append((id, taper))
      }
    }
    if wickLife > 0 {
      wickLife -= dt
      if wickLife <= 0 { snuff() }
    }
    for (id, taper) in pieces {
      readPose(id, taper)
      guard wickLife > 0, let wick = taper.childNodes.first else { continue }
      wick.simdWorldOrientation = simd_quatf(angle: 0, axis: [0, 1, 0])
      let q = wick.worldPosition
      for surface in surfaces where abs(q.y - surface.center.y) < 0.063 {
        surface.heat(at: Point(q.x, q.z), energy: Float(dt) * 2.8)
      }
    }
  }
}
