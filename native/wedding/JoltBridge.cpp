#include "JoltBridge.h"
#include <Jolt/Jolt.h>
#include <Jolt/Core/Factory.h>
#include <Jolt/Core/JobSystemSingleThreaded.h>
#include <Jolt/Core/TempAllocator.h>
#include <Jolt/Physics/PhysicsSystem.h>
#include <Jolt/Physics/Body/BodyCreationSettings.h>
#include <Jolt/Physics/Collision/BroadPhase/BroadPhaseLayerInterfaceTable.h>
#include <Jolt/Physics/Collision/BroadPhase/ObjectVsBroadPhaseLayerFilterTable.h>
#include <Jolt/Physics/Collision/ObjectLayerPairFilterTable.h>
#include <Jolt/Physics/Collision/Shape/BoxShape.h>
#include <Jolt/Physics/Collision/Shape/CapsuleShape.h>
#include <Jolt/Physics/Collision/Shape/CylinderShape.h>
#include <Jolt/Physics/Collision/Shape/StaticCompoundShape.h>
#include <Jolt/RegisterTypes.h>
#include <unordered_map>
#include <array>

namespace {
using namespace JPH;
constexpr ObjectLayer fixedLayer = 0, propLayer = 1, playerLayer = 2;

struct World {
    BroadPhaseLayerInterfaceTable layers{3, 2};
    ObjectLayerPairFilterTable pairs{3};
    std::unique_ptr<ObjectVsBroadPhaseLayerFilterTable> filter;
    TempAllocatorImplWithMallocFallback temp{4 * 1024 * 1024};
    JobSystemSingleThreaded jobs{cMaxPhysicsJobs};
    PhysicsSystem physics;
    BodyID player;
    std::unordered_map<int32_t, BodyID> boxes;

    World() {
        layers.MapObjectToBroadPhaseLayer(fixedLayer, BroadPhaseLayer(0));
        layers.MapObjectToBroadPhaseLayer(propLayer, BroadPhaseLayer(1));
        layers.MapObjectToBroadPhaseLayer(playerLayer, BroadPhaseLayer(1));
        pairs.EnableCollision(propLayer, fixedLayer);
        pairs.EnableCollision(propLayer, propLayer);
        pairs.EnableCollision(propLayer, playerLayer);
        filter = std::make_unique<ObjectVsBroadPhaseLayerFilterTable>(layers, 2, pairs, 3);
        physics.Init(4098, 0, 16384, 8192, layers, *filter, pairs);
        BodyCreationSettings floor(new BoxShape(Vec3(100,.5f,100)), RVec3(0,-.5f,0),
                                   Quat::sIdentity(), EMotionType::Static, fixedLayer);
        physics.GetBodyInterface().CreateAndAddBody(floor, EActivation::DontActivate);
    }
};
std::unique_ptr<World> world;
// One shared Jolt factory. Suspended layers own their full PhysicsSystem,
// including contact manifolds, sleeping bodies, velocities and fixture IDs.
std::array<std::unique_ptr<World>, 3> asleep;
int activeDepth = 0;
uint32_t nextHandle = 0;
}

int vows_layer(int depth) {
    if (!world || depth < 0 || depth >= static_cast<int>(asleep.size())) return 0;
    if (depth == activeDepth) return 1;
    if (!asleep[depth]) asleep[depth] = std::make_unique<World>();
    asleep[activeDepth] = std::move(world);
    world = std::move(asleep[depth]);
    activeDepth = depth;
    return 1;
}

void vows_reset() {
    if (!world) {
        RegisterDefaultAllocator();
        Factory::sInstance = new Factory();
        RegisterTypes();
    }
    for (auto& scene : asleep) scene.reset();
    activeDepth = 0;
    world = std::make_unique<World>();
}

void vows_shutdown() {
    if (!world) return;
    world.reset();
    for (auto& scene : asleep) scene.reset();
    UnregisterTypes();
    delete Factory::sInstance;
    Factory::sInstance = nullptr;
}

static int32_t addBody(const BodyCreationSettings &settings) {
    if (world->boxes.size() >= 4096) return -1;
    auto id = world->physics.GetBodyInterface().CreateAndAddBody(settings,
        settings.mMotionType == EMotionType::Dynamic ? EActivation::Activate : EActivation::DontActivate);
    if (id.IsInvalid()) return -1;
    int32_t handle;
    do { handle = nextHandle++ & 0x7fffffff; } while (!world->boxes.emplace(handle,id).second);
    return handle;
}

int32_t vows_box(float x,float y,float z,float hx,float hy,float hz,int32_t dynamicBody) {
    if (!world || world->boxes.size() >= 4096 || !(hx > 0 && hy > 0 && hz > 0) ||
        !std::isfinite(x+y+z+hx+hy+hz)) return -1;
    float bevel = std::min({0.025f, hx*.25f, hy*.25f, hz*.25f});
    BodyCreationSettings settings(new BoxShape(Vec3(hx,hy,hz),bevel),RVec3(x,y,z),
        Quat::sIdentity(), dynamicBody ? EMotionType::Dynamic : EMotionType::Static,
        dynamicBody ? propLayer : fixedLayer);
    settings.mFriction = .55f;
    settings.mRestitution = .16f;
    if (dynamicBody) settings.mMotionQuality = EMotionQuality::LinearCast;
    return addBody(settings);
}

// Local origin is the base of the fixture. Keep the centre of mass calculated
// by Jolt, so an obstruction changes the fall and the release velocities.
int32_t vows_topple(float x, float z, float dx, float dz) {
    if (!world || !std::isfinite(x+z+dx+dz)) return -1;
    StaticCompoundShapeSettings frame;
    const auto identity = Quat::sIdentity();
    frame.AddShape(Vec3(0,.035f,0),identity,new CylinderShape(.035f,.235f,.007f));
    frame.AddShape(Vec3(0,.636f,0),identity,new CylinderShape(.60f,.049f,.006f));
    frame.AddShape(Vec3(0,1.018f,0),identity,new BoxShape(Vec3(.45f,.029f,.033f),.005f));
    for (int j=-2; j<=2; ++j) {
        const float xOff = .225f*j, top = 1.39f-std::abs(xOff)*.48f;
        frame.AddShape(Vec3(xOff,(top+1.04f)*.5f,0),identity,
            new CylinderShape((top-1.04f)*.5f,.052f,.006f));
    }
    auto shape=frame.Create();
    if (shape.HasError()) return -1;
    BodyCreationSettings settings(shape.Get(),RVec3(x,.004f,z),identity,EMotionType::Dynamic,propLayer);
    settings.mMotionQuality=EMotionQuality::LinearCast;
    settings.mFriction=.68f;
    settings.mLinearVelocity=Vec3(1.24f*dx,0,1.24f*dz);
    settings.mAngularVelocity=Vec3(2.65f*dz,0,-2.65f*dx);
    return addBody(settings);
}

int32_t vows_detach(int32_t parent,float x,float y,float z,float radius,float halfHeight) {
    if (!world || !std::isfinite(x+y+z+radius+halfHeight) || radius < .01f || halfHeight < .01f) return -1;
    const auto it=world->boxes.find(parent);
    if (it==world->boxes.end()) return -1;
    auto &bodies=world->physics.GetBodyInterface();
    const RVec3 p(x,y,z);
    BodyCreationSettings settings(new CylinderShape(halfHeight,radius,.004f),p,
        bodies.GetRotation(it->second),EMotionType::Dynamic,propLayer);
    settings.mLinearVelocity=bodies.GetPointVelocity(it->second,p);
    settings.mAngularVelocity=bodies.GetAngularVelocity(it->second);
    settings.mMotionQuality=EMotionQuality::LinearCast;
    settings.mFriction=.62f;
    settings.mAngularDamping=1.25f;
    settings.mRestitution=.08f;
    return addBody(settings);
}

int32_t vows_impulse(int32_t handle,float ix,float iy,float iz,float px,float py,float pz) {
    if (!world || !std::isfinite(ix+iy+iz+px+py+pz)) return 0;
    const auto it=world->boxes.find(handle);
    if (it==world->boxes.end()) return 0;
    auto &bodies=world->physics.GetBodyInterface();
    if (bodies.GetMotionType(it->second)!=EMotionType::Dynamic) return 0;
    bodies.AddImpulse(it->second,Vec3(ix,iy,iz),RVec3(px,py,pz));
    return 1;
}

void vows_remove(int32_t handle) {
    if (!world) return;
    auto entry = world->boxes.find(handle);
    if (entry == world->boxes.end()) return;
    auto &bodies = world->physics.GetBodyInterface();
    bodies.RemoveBody(entry->second);
    bodies.DestroyBody(entry->second);
    world->boxes.erase(entry);
}

void vows_gravity(float scale) {
    if (!world || !(scale >= 0 && scale <= 4)) return;
    world->physics.SetGravity(Vec3(0,-9.81f * scale,0));
    auto &bodies = world->physics.GetBodyInterface();
    for (auto [handle, id] : world->boxes)
        if (bodies.GetMotionType(id) == EMotionType::Dynamic) bodies.ActivateBody(id);
}

void vows_step(float dt,float x,float z,float feetY) {
    if (!world || !(dt > 0) || !std::isfinite(dt+x+z+feetY)) return;
    auto &bodies = world->physics.GetBodyInterface();
    dt = std::min(dt,0.1f);
    const RVec3 target(x,.9f+feetY,z);
    if (world->player.IsInvalid()) {
        BodyCreationSettings player(new CapsuleShape(.62f,.27f),target,Quat::sIdentity(),
                                    EMotionType::Kinematic,playerLayer);
        world->player = bodies.CreateAndAddBody(player,EActivation::Activate);
    } else {
        // Do not launch props across the hall when the player teleports.
        if ((bodies.GetPosition(world->player)-target).Length() > 12*dt)
            bodies.SetPosition(world->player,target,EActivation::Activate);
        bodies.MoveKinematic(world->player,target,Quat::sIdentity(),dt);
    }
    world->physics.Update(dt, std::max(1,int(std::ceil(dt*60 - .0001f))), &world->temp, &world->jobs);
}

int32_t vows_pose(int32_t handle,float *out) {
    if (!world || !out) return 0;
    auto entry = world->boxes.find(handle);
    if (entry == world->boxes.end()) return 0;
    RVec3 p;
    Quat q;
    world->physics.GetBodyInterface().GetPositionAndRotation(entry->second,p,q);
    out[0]=p.GetX(); out[1]=p.GetY(); out[2]=p.GetZ();
    out[3]=q.GetX(); out[4]=q.GetY(); out[5]=q.GetZ(); out[6]=q.GetW();
    return 1;
}
