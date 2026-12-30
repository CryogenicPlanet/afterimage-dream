import Metal
import SceneKit

// Time warmed GPU work without AppKit snapshots or CPU image readback.
func profile(_ game: Game) {
  guard let device = game.device, let queue = device.makeCommandQueue() else { return }
  let renderer = SCNRenderer(device: device, options: nil)
  renderer.scene = game.scene
  renderer.pointOfView = game.cameraNode
  let rect = CGRect(x: 0, y: 0, width: 1920, height: 1200)
  func attachment(_ format: MTLPixelFormat) -> MTLTexture {
    let t = MTLTextureDescriptor.texture2DDescriptor(
      pixelFormat: format, width: Int(rect.width), height: Int(rect.height), mipmapped: false)
    t.storageMode = .private
    t.usage = [.renderTarget, .shaderRead]
    return device.makeTexture(descriptor: t)!
  }
  let pass = MTLRenderPassDescriptor()
  pass.colorAttachments[0].texture = attachment(.bgra8Unorm_srgb)
  pass.colorAttachments[0].loadAction = .clear
  pass.colorAttachments[0].storeAction = .store
  pass.depthAttachment.texture = attachment(.depth32Float_stencil8)
  pass.depthAttachment.loadAction = .clear
  pass.stencilAttachment.texture = pass.depthAttachment.texture
  pass.stencilAttachment.loadAction = .clear
  let scaleBefore = game.hall.mirror.reflectionResolutionScaleFactor
  defer { game.hall.mirror.reflectionResolutionScaleFactor = scaleBefore }
  let amount = game.hall.mirror.reflectivity
  for scale: CGFloat in [0, 0.25, 0.35] {
    game.hall.mirror.reflectionResolutionScaleFactor = max(scale, 0.25)
    game.hall.mirror.reflectivity = scale == 0 ? 0 : amount
    var samples = [Double]()
    for i in 0..<40 {
      let cb = queue.makeCommandBuffer()!
      renderer.render(
        atTime: Double(i) / 60, viewport: rect, commandBuffer: cb, passDescriptor: pass)
      cb.commit()
      cb.waitUntilCompleted()
      precondition(cb.status == .completed)
      if i >= 10 { samples.append((cb.gpuEndTime - cb.gpuStartTime) * 1000) }
    }
    print(device.name, "1920x1200 GPU ms, mirror scale", scale, samples.sorted()[15])
  }
}
