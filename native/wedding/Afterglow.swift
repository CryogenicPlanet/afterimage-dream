import SceneKit

// Sample articulated surfaces in world space. Old poses stay where they were
// even when a guest turns, the camera moves or the guest stops walking.
final class Afterglow {
  let root = SCNNode()
  private let program = Prism.program()
  private var last = -1.0
  private var history = [[SIMD3<Float>]]()
  private let colors: [SIMD3<Float>] = [
    [1.4, 0.03, 0.1], [1, 0.28, 0.03], [0.72, 0.84, 0.04], [0.02, 1, 0.34],
    [0.01, 0.57, 1], [0.35, 0.05, 1], [0.96, 0.04, 0.68], [0.37, 0.09, 0.88],
  ]
  func reset() {
    history.removeAll()
    last = -1
    root.childNodes.forEach { $0.removeFromParentNode() }
  }
  func capture(_ people: [Person], _ camera: Point, _ time: Double, _ tension: Int32) {
    guard let program, time - last >= 0.046 else { return }
    last = time
    var pose = [SIMD3<Float>]()
    for (i, guest) in people.enumerated() where distance(guest.pos, camera) < 13 {
      if !guest.route.isEmpty || guest.dancing || i == 0 || guest.anxiety >= 60 || tension >= 75 {
        guest.model.expose(&pose, time: time)
      }
    }
    history.insert(pose, at: 0)
    if history.count > colors.count { history.removeLast() }
    var batch = PointField.Batch()
    let gain = 0.52 + Float(tension) * 0.005
    for guest in people where distance(guest.pos,camera) < 8 {
      guest.model.scatter(&batch,time:time)
    }
    for (i, frame) in history.enumerated() {
      let tint = colors[i] * gain * pow(0.82, Float(i))
      for p in frame {
        batch.xyz.append(SIMD4(p, 1))
        batch.rgba.append(SIMD4(tint, 0.011))
      }
    }
    root.childNodes.first?.removeFromParentNode()
    if !batch.xyz.isEmpty { root.addChildNode(batch.node(program)) }
  }
}
