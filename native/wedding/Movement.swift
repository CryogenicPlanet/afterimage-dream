import SceneKit
import simd

// Local rotations retargeted to the wedding rig. Root travel belongs to
// navigation. Advancing one cycle per captured stride keeps the shoes planted.
final class Movement {
  private struct Clip:Decodable {
    let name:String, seconds,travel:Double, frames,offset:Int, bones:[String]
    func at(_ phase:Double) -> Frame {
      let x=(phase-floor(phase))*Double(frames-1)
      let stride=bones.count+1
      return Frame(base:offset+Int(x)*stride,next:offset+(Int(x)+1)*stride,blend:Float(x-floor(x)))
    }
  }
  private struct Frame {
    let base,next:Int,blend:Float
    func rotation(_ i:Int) -> simd_quatf {
      let p=simd_quatf(vector:values[base+i]), q=simd_quatf(vector:values[next+i])
      return simd_slerp(p,q,blend)
    }
    func translation(_ i:Int)->SIMD3<Float> {
      let p=values[base+i]+(values[next+i]-values[base+i])*blend
      return SIMD3(p.x,p.y,p.z)
    }
  }
  private static let clips:[[Clip]] = {
    let file=Anatomy.folder.appendingPathComponent("movement.json")
    return try! JSONDecoder().decode([[Clip]].self,from:Data(contentsOf:file))
  }()
  private static let values:[SIMD4<Float>] = {
    let file=Anatomy.folder.appendingPathComponent("movement.bin")
    return try! Data(contentsOf:file).withUnsafeBytes { Array($0.bindMemory(to:SIMD4<Float>.self)) }
  }()
  private let bones:[SCNNode]
  private let idle,walk,talk,laugh,clap:Clip
  private let index:Int
  private var conversation:Float=0
  private var applaud:Float=0
  let stride:Double

  init(_ rig:BodyRig,_ index:Int) {
    let clips=Self.clips[index%2]
    func clip(_ name:String) -> Clip { clips.first { $0.name==name }! }
    let step=clip("Walk")
    idle=clip("Idle")
    talk=clip("Talk")
    laugh=clip("Laugh")
    clap=clip("Clap")
    walk=step
    self.index=index
    stride=step.travel * Double(rig.model.actor.height) / (index%2==0 ? 1.70 : 1.83)
    bones=step.bones.map { rig[$0] }
  }

  func pose(_ time:Double,_ dt:Double,_ cycle:Double,_ gait:Double,
            _ social:Bool,_ applause:Bool,_ duet:Bool)->SIMD3<Float> {
    let phase=Double(index)*0.61803399
    let still=idle.at(time/idle.seconds+phase)
    let offbeat=index>7 && index%5==1
    let exchange=offbeat ? laugh : talk
    let speak=exchange.at(time/exchange.seconds+phase)
    let cheer=clap.at(time/clap.seconds+phase)
    let step=walk.at(cycle+phase)
    let speed=Float(gait)
    if dt==0 { conversation=0; applaud=0 }
    let blend=Float(1-exp(-dt*5))
    conversation+=((social ? 1:0)-conversation)*blend
    applaud+=((applause ? 1:0)-applaud)*blend
    for (i,bone) in bones.enumerated() {
      var q=still.rotation(i)
      if conversation>0.003 { q=simd_slerp(q,speak.rotation(i),conversation) }
      if applaud>0.003 { q=simd_slerp(q,cheer.rotation(i),applaud) }
      if speed>0.002 { q=simd_slerp(q,step.rotation(i),speed) }
      bone.simdOrientation=duet ? simd_quatf(angle:0,axis:[0,1,0]) : q
    }
    let rest=still.translation(bones.count)
    return duet ? .zero : rest+(step.translation(bones.count)-rest)*speed
  }
}
