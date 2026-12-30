import SceneKit
import simd

// Solve in the parent's coordinate system, relative to the imported A-pose.
// The lower bone's rotation is relative to the upper bone, never a world angle.
struct Chain {
  typealias V = SIMD3<Float>
  let upper, lower: SCNNode
  let first, second: V
  let a,b: Float

  init(_ upper:SCNNode,_ lower:SCNNode,_ end:V) {
    self.upper=upper
    self.lower=lower
    first=lower.simdPosition
    second=end
    a=simd_length(first)
    b=simd_length(end)
  }

  @discardableResult
  func reach(_ delta:V,_ pole:V) -> simd_quatf {
    let distance=simd_length(delta)
    guard distance>0.0001 else { return simd_quatf(angle:0,axis:[0,1,0]) }
    let dir=delta/distance
    let d=min(a+b-0.00015,max(abs(a-b)+0.001,distance))
    let k=(d*d+a*a-b*b)/(2*d)
    let n=pole-dir*simd_dot(pole,dir)
    let axis=simd_length_squared(n)>0.000001 ? simd_normalize(n) : V(0,0,1)
    let joint=dir*k+axis*sqrt(max(0,a*a-k*k))
    let u=simd_quatf(from:first/a,to:simd_normalize(joint))
    let l=simd_quatf(from:second/b,to:simd_normalize(dir*d-joint))
    upper.simdOrientation=u
    lower.simdOrientation=u.inverse*l
    return l
  }
}

final class Sleeve {
  typealias V = SIMD3<Float>
  let arm:Chain
  let wrist:SCNNode, fingers:[SCNNode]
  let palm:V
  unowned let body:SCNNode
  var contact:V { wrist.simdConvertPosition(palm,to:nil) }
  private let sign:Float

  init(_ rig:BodyRig,_ side:String,_ sign:Float) {
    self.sign=sign
    body=rig.root
    wrist=rig["hand_"+side]
    fingers=(1...3).map { rig["middle_0"+String($0)+"_"+side] }
    palm=fingers[0].simdPosition*0.73
    arm=Chain(rig["upperarm_"+side],rig["lowerarm_"+side],wrist.simdPosition+palm)
  }
  func relaxed(_ angle:Double,_ out:Double,_ bend:Double) {
    let pitch=simd_quatf(angle:Float(angle),axis:[1,0,0])
    let roll=simd_quatf(angle:Float(out),axis:[0,0,1])
    let upper=roll.act(pitch.act(V(0,-arm.a,0)))
    let lower=roll.act(simd_quatf(angle:Float(angle-bend),axis:[1,0,0]).act(V(0,-arm.b,0)))
    arm.upper.simdOrientation=simd_quatf(from:arm.first/arm.a,to:upper/arm.a)
    arm.lower.simdOrientation=arm.upper.simdOrientation.inverse*simd_quatf(from:arm.second/arm.b,to:lower/arm.b)
    curl(0.21)
  }
  func reach(_ target:V,grip:Float=0.64) {
    wrist.simdOrientation=simd_quatf(angle:0,axis:[0,1,0])
    let origin=arm.upper.simdConvertPosition(.zero,to:body)
    let delta=body.simdConvertVector(target-origin,to:arm.upper.parent)
    arm.reach(delta,V(sign*0.72,-1,-0.35))
    curl(grip)
  }
  func curl(_ weight:Float) {
    let axis=simd_normalize(simd_cross(simd_normalize(palm),V(-sign,0,0)))
    for (i,finger) in fingers.enumerated() {
      finger.simdOrientation=simd_quatf(angle:(i==2 ? 0.66 : 1)*weight,axis:axis)
    }
  }
}

struct Leg {
  let chain:Chain
  let foot:SCNNode
  let side:Float
  private let rest:SIMD3<Float>
  init(_ rig:BodyRig,_ suffix:String,_ sign:Float) {
    side=sign
    foot=rig["foot_"+suffix]
    chain=Chain(rig["thigh_"+suffix],rig["calf_"+suffix],foot.simdPosition)
    rest=chain.first+chain.second
  }
  func place(_ dx:Double,_ lift:Double,_ forward:Double,_ toe:Double) {
    let offset=SIMD3(side*0.018+Float(dx),rest.y+Float(lift),rest.z+Float(forward))
    let lower=chain.reach(offset, [side*0.17,0,1])
    let pitch=simd_quatf(angle:Float(toe),axis:[1,0,0])
    let yaw=simd_quatf(angle:-side*0.04,axis:[0,1,0])
    foot.simdOrientation=lower.inverse*yaw*pitch
  }
}
