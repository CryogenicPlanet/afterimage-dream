import Foundation
import SceneKit

enum Evening {
  static func install(_ scene: SCNScene) {
    scene.background.contents = panorama
    scene.lightingEnvironment.contents = panorama
    scene.lightingEnvironment.intensity = 0.72
  }

  // A single linear-radiance panorama serves the view and the specular probes.
  // Keep highlights above 1.0 until SceneKit's HDR camera performs its grading.
  private static let panorama: CGImage = {
    let width = 2048
    let height = width / 2
    let step = 2 * Double.pi / Double(width)
    let stride = width * MemoryLayout<SIMD4<Float>>.stride
    var pixels = Data(count: stride * height)
    let angles = (0..<width).map { (Double($0) + 0.5) * step - Double.pi }
    let alignment = angles.map { cos($0 - 0.10) }
    // Periodic harmonics avoid a visible cut where the panorama wraps.
    func ridge(_ a: Double) -> Double {
      let foothills = 0.043 * sin(a * 7) + 0.027 * sin(a * 15 + 1.6)
      let peaks = 0.021 * abs(sin(33 * a)) + 0.009 * sin(a * 69)
      let rock = 0.005 * sin(a * 165) + 0.002 * sin(a * 431)
      return foothills + peaks + rock
    }
    let distant = angles.map { 0.132 + ridge($0 - 0.29) }
    let middle = angles.map { 0.072 + 0.68 * ridge($0 + 0.84) }
    let near = angles.map { 0.024 + 0.48 * ridge($0 - 2.1) }
    let wisps = angles.map { 0.027 * sin(5 * $0) + 0.009 * sin(13 * $0) }
    let moon = 0.208
    let moonX = cos(moon)
    let moonY = sin(moon)
    pixels.withUnsafeMutableBytes { (bytes: UnsafeMutableRawBufferPointer) in
      let buffer = bytes.bindMemory(to: SIMD4<Float>.self)
      DispatchQueue.concurrentPerform(iterations: height) { row in
        let y = Double.pi * 0.5 - step * (Double(row) + 0.5)
        let horizon = exp(-abs(y - 0.062) * 6.2)
        let moonScale = moonX * cos(y)
        let moonOffset = moonY * sin(y)
        let stars = 0.0018 * max(0, cos(y))
        var seed = UInt32(row + 17) &* 2_654_435_761
        for x in 0..<width {
          let i = row * width + x
          if y < near[x] {
            buffer[i] = SIMD4(0.002, 0.003, 0.01, 1)
          } else if y < middle[x] {
            buffer[i] = SIMD4(0.011, 0.009, 0.029, 1)
          } else if y < distant[x] {
            let edge = distant[x] - y
            let slope = distant[(x + 1) % width] - distant[x]
            let snow = max(0, min(1, (y - 0.14 - edge * 0.8 + slope) * 19))
            buffer[i] = SIMD4(
              Float(0.053 + snow * 0.12), Float(0.025 + snow * 0.062),
              Float(0.076 + snow * 0.13), 1)
          } else {
            seed = 1_664_525 &* seed &+ 1_013_904_223
            let grain = Double(seed >> 8) / 16_777_216
            let star = grain < stars ? 1.9 * (1 - grain / stars) : 0
            let d = max(0, 2 * (1 - moonScale * alignment[x] - moonOffset))
            let disk = 8 * max(0, min(1, (0.00072 - d) / 0.00016))
            let glow = disk + 0.38 / (1 + 185 * d) + 0.64 / (1 + 3100 * d)
            let veil = y - wisps[x]
            let mist = 0.85 + 0.12 * sin(veil * 80) + 0.03 * sin(veil * 249)
            let rose = horizon * mist * (0.68 + 0.32 * alignment[x])
            let red = 0.004 + 0.78 * rose + glow + star
            let green = 0.007 + 0.09 * rose + 0.66 * glow + star
            let blue = 0.032 + 0.28 * horizon + 0.52 * glow + star
            buffer[i] = SIMD4(Float(red), Float(green), Float(blue), 1)
          }
        }
      }
    }
    let info: CGBitmapInfo = [
      .floatComponents, .byteOrder32Little,
      CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
    ]
    return CGImage(
      width: width, height: height, bitsPerComponent: 32, bitsPerPixel: 128,
      bytesPerRow: stride, space: CGColorSpace(name: CGColorSpace.extendedLinearSRGB)!,
      bitmapInfo: info, provider: CGDataProvider(data: pixels as CFData)!,
      decode: nil, shouldInterpolate: true, intent: .defaultIntent)!
  }()
}
