import SceneKit
import simd

// Offline-fitted MakeHuman meshes. A dress, a sleeve and the body inside it
// share one skinner. Only the rig and its pose are per-instance.
enum Anatomy {
  struct Part: Decodable {
    let kind, albedo: String
    let normal: String?
    let indices: Int
  }
  struct Actor: Decodable {
    let file: String
    let height: Float
    let vertices: Int
    let parts: [Part]
    let joints: [SIMD3<Float>]
  }
  struct Catalogue: Decodable {
    let version: Int
    let names: [String]
    let parents: [Int]
    let actors: [Actor]
  }
  static let folder = Bundle.main.resourceURL!.appendingPathComponent("Wardrobe")
  static let catalogue: Catalogue = {
    let bytes = try! Data(contentsOf:folder.appendingPathComponent("index.json"))
    let index = try! JSONDecoder().decode(Catalogue.self,from:bytes)
    precondition(index.version == 1 && index.actors.count > 8)
    return index
  }()
  private static var cache = [Int:Model]()
  static func actor(_ index:Int) -> Model {
    let id = index < 8 ? index : 8 + (index-8) % (catalogue.actors.count-8)
    if let old=cache[id] { return old }
    let model=Model(catalogue.actors[id],id)
    cache[id]=model
    return model
  }
  final class Model {
    let actor: Actor
    let geometry: SCNGeometry
    let matrices: [NSValue]
    let weights, indices: SCNGeometrySource
    let samples: [[SIMD4<Float>]]
    init(_ actor:Actor,_ id:Int) {
      self.actor=actor
      let data = try! Data(contentsOf:folder.appendingPathComponent(actor.file),options:.mappedIfSafe)
      var cursor=actor.vertices*56
      func source(_ semantic:SCNGeometrySource.Semantic,_ offset:Int,_ size:Int) -> SCNGeometrySource {
        SCNGeometrySource(data:data,semantic:semantic,vectorCount:actor.vertices,
                          usesFloatComponents:semantic != .boneIndices,componentsPerVector:size,
                          bytesPerComponent:semantic == .boneIndices ? 2 : 4,dataOffset:offset,dataStride:56)
      }
      func stream(_ semantic: SCNGeometrySource.Semantic, _ offset:Int, _ width:Int) -> SCNGeometrySource {
        var packed = Data(count:width*actor.vertices)
        packed.withUnsafeMutableBytes { out in
          data.withUnsafeBytes { src in
            for i in 0..<actor.vertices {
              out.baseAddress!.advanced(by:i*width).copyMemory(from:src.baseAddress!.advanced(by:i*56+offset),byteCount:width)
            }
          }
        }
        return SCNGeometrySource(data:packed,semantic:semantic,vectorCount:actor.vertices,
                usesFloatComponents:semantic == .boneWeights,componentsPerVector:4,bytesPerComponent:width/4,dataOffset:0,dataStride:width)
      }
      weights=stream(.boneWeights,32,16)
      indices=stream(.boneIndices,48,8)
      let elements=actor.parts.map { part -> SCNGeometryElement in
        let end=cursor+part.indices*2
        defer { cursor=end }
        return SCNGeometryElement(data:data[cursor..<end],primitiveType:.triangles,
                                  primitiveCount:part.indices/3,bytesPerIndex:2)
      }
      precondition(cursor == data.count)
      geometry=SCNGeometry(sources:[source(.vertex,0,3),source(.normal,12,3),source(.texcoord,24,2)],elements:elements)
      geometry.materials=actor.parts.map { Cloth.material($0,id) }
      matrices=actor.joints.map { q in
        NSValue(scnMatrix4:SCNMatrix4MakeTranslation(-CGFloat(q.x),-CGFloat(q.y),-CGFloat(q.z)))
      }
      // A small set of skin and garment points in dominant joint space for
      // the delayed exposures. No CPU readback of the GPU's deformed buffer.
      var clouds=[[SIMD4<Float>]](repeating:[],count:actor.joints.count)
      data.withUnsafeBytes { (buffer:UnsafeRawBufferPointer) in
        for j in stride(from:0,to:actor.vertices,by:17) {
          let i=j*56
          let joint=Int(buffer.load(fromByteOffset:i+48,as:UInt16.self))
          let xyz=buffer.loadUnaligned(fromByteOffset:i,as:SIMD4<Float>.self)
          let q=SIMD3(xyz.x,xyz.y,xyz.z)-actor.joints[joint]
          if catalogue.names[joint]=="head" && (q.z < 0.04 || q.y > 0.065 || q.y < -0.084) { continue }
          clouds[joint].append(SIMD4(q,1))
        }
      }
      samples=clouds
    }
  }
}

final class BodyRig {
  let root=SCNNode()
  let model:Anatomy.Model
  let bones:[SCNNode]
  let samples:[(SCNNode,[SIMD4<Float>])]
  let head:SCNNode
  subscript(_ key:String) -> SCNNode { bones[Anatomy.catalogue.names.firstIndex(of:key)!] }

  init(_ index:Int) {
    let m=Anatomy.actor(index)
    model=m
    let layout=Anatomy.catalogue
    let nodes=layout.names.map { name -> SCNNode in
      let bone=SCNNode()
      bone.name=name
      return bone
    }
    bones=nodes
    for (i,p) in layout.parents.enumerated() where p >= 0 {
      nodes[i].simdPosition=m.actor.joints[i]-m.actor.joints[p]
      nodes[p].addChildNode(nodes[i])
    }
    head=nodes[layout.names.firstIndex(of:"head")!]
    samples=zip(nodes,m.samples).filter { !$0.1.isEmpty }
    root.addChildNode(nodes[0])
    let skinNode=SCNNode(geometry:m.geometry)
    root.addChildNode(skinNode)
    let skin=SCNSkinner(baseGeometry:m.geometry,bones:nodes,boneInverseBindTransforms:m.matrices,
                        boneWeights:m.weights,boneIndices:m.indices)
    skin.skeleton=nodes[0]
    skinNode.skinner=skin
    skinNode.boundingBox=(SCNVector3(-1,-0.18,-1),SCNVector3(1,2.4,1))
  }
}
