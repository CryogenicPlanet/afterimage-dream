import SceneKit

// The six controls are small offsets in head space. They deform the actual
// eyelids and mouth, including the lash/brow meshes. No per-frame mesh copies.
final class Expression {
  let outLid, inLid, brow, left, right, jaw: SCNNode
  private var voice = 0.0, mood = 0.0
  init(_ rig: BodyRig) {
    outLid=rig["lid_out"]
    inLid=rig["lid_in"]
    brow=rig["brow"]
    left=rig["cheek_l"]
    right=rig["cheek_r"]
    jaw=rig["jaw"]
  }
  func play(_ time:Double,_ dt:Double,_ phase:Double, speaking:Bool, alarm:Bool, action:Gesture?) {
    let wave=time+phase
    let period=3.7+0.92*sin(phase*7.3)
    let beat=(time+phase*1.72+1.05).truncatingRemainder(dividingBy:period)
    let lid=pow(max(0,1-abs(beat-0.102)/0.101),1.16)
    let lift=0.28+0.08*sin(wave*1.8)
    let smile:Double
    switch action {
    case .duet,.cheers,.applause,.pose: smile=0.72
    case .toast: smile=0.52
    case .key,.tickets,.recorder,.print: smile=0.04
    default: smile=lift+0.14*sin(phase*0.8)
    }
    let speed=dt==0 ? 1 : 1-exp(-dt*6.2)
    voice+=((speaking || action == .toast ? 1.0:0)-voice)*speed
    mood+=((alarm ? 0 : smile)-mood)*speed
    let vowel=(0.46+0.26*sin(wave*20.8)+0.22*sin(wave*31.5))*voice
    outLid.position=SCNVector3(0,-0.0186*lid,0.0075*lid)
    inLid.position=SCNVector3(0,-0.0186*lid,-0.0075*lid)
    brow.position.y=alarm ? 0.0035 : 0.0011+0.0017*voice*cos(wave*4.6)+0.001*mood
    left.position=SCNVector3(0.0061*mood,0.017*mood,-0.005*mood)
    right.position=SCNVector3(-0.0061*mood,0.016*mood,-0.005*mood)
    jaw.position=SCNVector3(0,-0.012*vowel,-0.007*vowel)
  }
}
