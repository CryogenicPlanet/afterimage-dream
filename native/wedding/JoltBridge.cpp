#include "JoltBridge.h"
#include <Jolt/Jolt.h>
#include <Jolt/Core/Factory.h>
#include <Jolt/Core/JobSystemSingleThreaded.h>
#include <Jolt/Core/TempAllocator.h>
#include <Jolt/Physics/PhysicsSystem.h>
#include <Jolt/Physics/Body/BodyCreationSettings.h>
#include <Jolt/Physics/Body/BodyLock.h>
#include <Jolt/Physics/Collision/BroadPhase/BroadPhaseLayerInterfaceTable.h>
#include <Jolt/Physics/Collision/BroadPhase/ObjectVsBroadPhaseLayerFilterTable.h>
#include <Jolt/Physics/Collision/ObjectLayerPairFilterTable.h>
#include <Jolt/Physics/Collision/Shape/BoxShape.h>
#include <Jolt/Physics/Collision/Shape/CapsuleShape.h>
#include <Jolt/Physics/Collision/Shape/ConvexHullShape.h>
#include <Jolt/Physics/Collision/Shape/CylinderShape.h>
#include <Jolt/Physics/Collision/Shape/SphereShape.h>
#include <Jolt/Physics/Collision/Shape/StaticCompoundShape.h>
#include <Jolt/RegisterTypes.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <memory>
#include <mutex>
#include <unordered_map>

namespace {
using namespace JPH;
constexpr ObjectLayer fixedLayer = 0, propLayer = 1, playerLayer = 2;

// Shared Jolt registration is reference-counted across all live VowsWorld
// instances (including any active legacy Swift layers). Only registration and
// final teardown hold this mutex; all PhysicsSystem construction, simulation
// and destruction execute outside the lock.
std::mutex &runtimeMutex() {
    static auto *mutex = new std::mutex();
    return *mutex;
}
size_t runtimeUsers = 0;

void retainRuntime() {
    std::lock_guard<std::mutex> lock(runtimeMutex());
    if (runtimeUsers == 0) {
        RegisterDefaultAllocator();
        Factory::sInstance = new Factory();
        RegisterTypes();
    }
    ++runtimeUsers;
}

void releaseRuntime() {
    std::lock_guard<std::mutex> lock(runtimeMutex());
    if (runtimeUsers == 0) return;
    if (--runtimeUsers == 0) {
        UnregisterTypes();
        delete Factory::sInstance;
        Factory::sInstance = nullptr;
    }
}

// Monotonic across worlds, layers and resets so handles from another world,
// another layer or a destroyed simulation never alias a live body.
std::atomic<uint32_t> nextHandle{0};
}

struct VowsWorld {
    struct RuntimeLease {
        RuntimeLease() { retainRuntime(); }
        ~RuntimeLease() { releaseRuntime(); }
        RuntimeLease(const RuntimeLease &) = delete;
        RuntimeLease &operator=(const RuntimeLease &) = delete;
    };

    // Constructed first (retains shared Jolt runtime) and destroyed last
    // (after PhysicsSystem and TempAllocator tear down outside the lock).
    RuntimeLease runtime;
    JPH::BroadPhaseLayerInterfaceTable layers{3, 2};
    JPH::ObjectLayerPairFilterTable pairs{3};
    std::unique_ptr<JPH::ObjectVsBroadPhaseLayerFilterTable> filter;
    JPH::TempAllocatorImplWithMallocFallback temp{4 * 1024 * 1024};
    JPH::JobSystemSingleThreaded jobs{JPH::cMaxPhysicsJobs};
    JPH::PhysicsSystem physics;
    JPH::BodyID player;
    std::unordered_map<int32_t, JPH::BodyID> boxes;

    VowsWorld() {
        using namespace JPH;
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

namespace {
// Legacy single-game-thread state for wedding/*.swift. Suspended layers own
// their full PhysicsSystem, including contact manifolds, sleeping bodies,
// velocities and fixture IDs.
using LegacyLayers = std::array<std::unique_ptr<VowsWorld>, 3>;
LegacyLayers &legacyLayers() {
    // Reset and shutdown release every world explicitly. The legacy holder
    // must not release Jolt types after the library's static materials die
    // if the client terminates without calling shutdown.
    static auto *layers = new LegacyLayers();
    return *layers;
}
int legacyDepth = 0;

VowsWorld *legacyActive() {
    if (legacyDepth < 0 || legacyDepth >= static_cast<int>(legacyLayers().size())) return nullptr;
    return legacyLayers()[legacyDepth].get();
}

void wakeNearBounds(VowsWorld *world, const JPH::AABox &bounds) {
    using namespace JPH;
    AABox box(bounds.mMin - Vec3(0.08f, 0.08f, 0.08f),
              bounds.mMax + Vec3(0.08f, 1.0f, 0.08f));
    SpecifiedBroadPhaseLayerFilter bpFilter(BroadPhaseLayer(1));
    SpecifiedObjectLayerFilter objFilter(propLayer);
    world->physics.GetBodyInterface().ActivateBodiesInAABox(box, bpFilter, objFilter);
}

int32_t addBody(VowsWorld *world, const JPH::BodyCreationSettings &settings) {
    using namespace JPH;
    if (!world || world->boxes.size() >= 4096) return -1;
    auto id = world->physics.GetBodyInterface().CreateAndAddBody(settings,
        settings.mMotionType == EMotionType::Dynamic ? EActivation::Activate : EActivation::DontActivate);
    if (id.IsInvalid()) return -1;
    if (settings.mMotionType == EMotionType::Static) {
        AABox bounds;
        bool hasBounds = false;
        {
            BodyLockRead lock(world->physics.GetBodyLockInterfaceNoLock(), id);
            if (lock.Succeeded()) {
                bounds = lock.GetBody().GetWorldSpaceBounds();
                hasBounds = true;
            }
        }
        if (hasBounds) wakeNearBounds(world, bounds);
    }
    int32_t handle;
    do {
        handle = static_cast<int32_t>(nextHandle.fetch_add(1, std::memory_order_relaxed) & 0x7fffffffu);
    } while (!world->boxes.emplace(handle, id).second);
    return handle;
}
}

VowsWorld *vows_world_create() {
    return new VowsWorld();
}

void vows_world_destroy(VowsWorld *world) {
    delete world;
}

int32_t vows_world_box(VowsWorld *world, float x, float y, float z, float hx, float hy, float hz, int32_t dynamicBody) {
    using namespace JPH;
    if (!world || world->boxes.size() >= 4096 || !(hx > 0 && hy > 0 && hz > 0) ||
        !std::isfinite(x+y+z+hx+hy+hz)) return -1;
    float bevel = std::min({0.025f, hx*.25f, hy*.25f, hz*.25f});
    BodyCreationSettings settings(new BoxShape(Vec3(hx,hy,hz),bevel),RVec3(x,y,z),
        Quat::sIdentity(), dynamicBody ? EMotionType::Dynamic : EMotionType::Static,
        dynamicBody ? propLayer : fixedLayer);
    settings.mFriction = .55f;
    settings.mRestitution = .16f;
    if (dynamicBody) settings.mMotionQuality = EMotionQuality::LinearCast;
    return addBody(world, settings);
}

int32_t vows_world_cylinder(VowsWorld *world, float x, float y, float z, float halfHeight, float radius) {
    using namespace JPH;
    if (!world || world->boxes.size() >= 4096 || !(halfHeight > 0 && radius > 0) ||
        !std::isfinite(x + y + z + halfHeight + radius)) return -1;
    float bevel = std::min({0.010f, halfHeight * 0.25f, radius * 0.25f});
    BodyCreationSettings settings(new CylinderShape(halfHeight, radius, bevel), RVec3(x, y, z),
        Quat::sIdentity(), EMotionType::Static, fixedLayer);
    settings.mFriction = .55f;
    settings.mRestitution = .16f;
    return addBody(world, settings);
}

namespace {
bool finiteArray(const float *values, int count) {
    if (!values) return false;
    for (int i = 0; i < count; ++i)
        if (!std::isfinite(values[i])) return false;
    return true;
}

float hullMinThickness(const JPH::ConvexHullShape &hull) {
    using namespace JPH;
    const auto &planes = hull.GetPlanes();
    uint n = hull.GetNumPoints();
    if (planes.empty() || n < 4) return 0.0f;
    float minSize = FLT_MAX;
    for (const Plane &plane : planes) {
        float maxDist = 0.0f;
        for (uint i = 0; i < n; ++i) {
            float dist = -plane.SignedDistance(hull.GetPoint(i));
            if (dist > maxDist) maxDist = dist;
        }
        if (maxDist < minSize) minSize = maxDist;
    }
    return minSize < FLT_MAX ? minSize : 0.0f;
}

JPH::RefConst<JPH::Shape> buildConvexHull(
    const float *pointsXyz,
    int32_t count,
    float maxConvexRadius,
    float *outThickness = nullptr) {
    using namespace JPH;
    if (!pointsXyz || count < 4 || count > ConvexHullShape::cMaxPointsInHull ||
        !(maxConvexRadius >= 0.0f && maxConvexRadius <= 0.05f)) {
        return nullptr;
    }
    Array<Vec3> pts;
    pts.reserve(static_cast<size_t>(count));
    for (int32_t i = 0; i < count; ++i) {
        float x = pointsXyz[i * 3 + 0];
        float y = pointsXyz[i * 3 + 1];
        float z = pointsXyz[i * 3 + 2];
        if (!std::isfinite(x) || !std::isfinite(y) || !std::isfinite(z) ||
            std::abs(x) > 4.0f || std::abs(y) > 4.0f || std::abs(z) > 4.0f) {
            return nullptr;
        }
        pts.push_back(Vec3(x, y, z));
    }
    auto make = [&](float radius) -> RefConst<Shape> {
        ConvexHullShapeSettings hull(pts, radius);
        hull.mHullTolerance = 1.0e-3f;
        hull.mMaxErrorConvexRadius = 0.01f;
        auto created = hull.Create();
        return created.HasError() ? nullptr : created.Get();
    };
    auto shape = make(maxConvexRadius);
    if (!shape) return nullptr;
    float vol = shape->GetVolume();
    if (!std::isfinite(vol) || vol <= 1.0e-6f) return nullptr;
    const auto *hullShape = static_cast<const ConvexHullShape *>(shape.GetPtr());
    float thickness = hullMinThickness(*hullShape);
    if (!std::isfinite(thickness) || thickness <= 1.0e-4f) return nullptr;
    float clampedRadius = std::min(maxConvexRadius, thickness * 0.2f);
    if (hullShape->GetConvexRadius() > clampedRadius + 1.0e-5f) {
        shape = make(clampedRadius);
        if (!shape) return nullptr;
        vol = shape->GetVolume();
        if (!std::isfinite(vol) || vol <= 1.0e-6f) return nullptr;
    }
    if (outThickness) *outThickness = thickness;
    return shape;
}

bool applyDynamicProps(
    JPH::BodyCreationSettings &settings,
    const float *vel6,
    float mass,
    float friction,
    float restitution,
    float linearDamping,
    float angularDamping) {
    using namespace JPH;
    if (!finiteArray(vel6, 6) ||
        !(mass >= 0.01f && mass <= 100.0f) ||
        !(friction >= 0.0f && friction <= 2.0f) ||
        !(restitution >= 0.0f && restitution <= 1.0f) ||
        !(linearDamping >= 0.0f && linearDamping <= 10.0f) ||
        !(angularDamping >= 0.0f && angularDamping <= 10.0f)) {
        return false;
    }
    settings.mMotionQuality = EMotionQuality::LinearCast;
    settings.mFriction = friction;
    settings.mRestitution = restitution;
    settings.mLinearDamping = linearDamping;
    settings.mAngularDamping = angularDamping;
    settings.mMaxAngularVelocity = 80.0f;
    Vec3 lin(vel6[0], vel6[1], vel6[2]);
    Vec3 ang(vel6[3], vel6[4], vel6[5]);
    if (!(lin.LengthSq() <= settings.mMaxLinearVelocity * settings.mMaxLinearVelocity) ||
        !(ang.LengthSq() <= settings.mMaxAngularVelocity * settings.mMaxAngularVelocity)) {
        return false;
    }
    settings.mOverrideMassProperties = EOverrideMassProperties::CalculateInertia;
    settings.mMassPropertiesOverride.mMass = mass;
    settings.mLinearVelocity = lin;
    settings.mAngularVelocity = ang;
    return true;
}

bool parsePose(const float *pose7, JPH::RVec3 &pos, JPH::Quat &rot) {
    if (!finiteArray(pose7, 7)) return false;
    JPH::Quat q(pose7[3], pose7[4], pose7[5], pose7[6]);
    float lenSq = q.LengthSq();
    if (!(lenSq > 1.0e-6f)) return false;
    pos = JPH::RVec3(pose7[0], pose7[1], pose7[2]);
    rot = q.Normalized();
    return true;
}
}

float vows_hull_volume(const float *pointsXyz, int32_t count, float maxConvexRadius) {
    VowsWorld::RuntimeLease lease;
    auto shape = buildConvexHull(pointsXyz, count, maxConvexRadius);
    return shape ? shape->GetVolume() : -1.0f;
}

int32_t vows_hull_metrics(
    const float *pointsXyz,
    int32_t count,
    float maxConvexRadius,
    float *outVolume,
    float *outThickness) {
    VowsWorld::RuntimeLease lease;
    float thickness = 0.0f;
    auto shape = buildConvexHull(pointsXyz, count, maxConvexRadius, &thickness);
    if (!shape) return 0;
    if (outVolume) *outVolume = shape->GetVolume();
    if (outThickness) *outThickness = thickness;
    return 1;
}

int32_t vows_world_hull(
    VowsWorld *world,
    const float *pointsXyz,
    int32_t count,
    float maxConvexRadius,
    const float *pose7,
    const float *vel6,
    float mass,
    float autoDensity,
    float minMass,
    float maxMass,
    float friction,
    float restitution,
    float linearDamping,
    float angularDamping,
    float *outMass) {
    using namespace JPH;
    if (!world || world->boxes.size() >= 4096) return -1;
    RVec3 pos;
    Quat rot;
    if (!parsePose(pose7, pos, rot)) return -1;
    auto shape = buildConvexHull(pointsXyz, count, maxConvexRadius);
    if (!shape) return -1;
    float resolvedMass = mass;
    if (mass == 0.0f) {
        if (!(autoDensity > 0.0f && autoDensity <= 100000.0f) ||
            !(minMass >= 0.01f && maxMass <= 100.0f && minMass <= maxMass)) {
            return -1;
        }
        resolvedMass = std::clamp(shape->GetVolume() * autoDensity, minMass, maxMass);
    } else if (!(mass >= 0.01f && mass <= 100.0f)) {
        return -1;
    }
    BodyCreationSettings settings(shape, pos, rot, EMotionType::Dynamic, propLayer);
    if (!applyDynamicProps(settings, vel6, resolvedMass, friction, restitution, linearDamping, angularDamping)) {
        return -1;
    }
    int32_t id = addBody(world, settings);
    if (id >= 0 && outMass) *outMass = resolvedMass;
    return id;
}

int32_t vows_world_sphere(
    VowsWorld *world,
    float radius,
    const float *pose7,
    const float *vel6,
    float mass,
    float friction,
    float restitution,
    float linearDamping,
    float angularDamping) {
    using namespace JPH;
    if (!world || world->boxes.size() >= 4096 ||
        !(radius >= 0.01f && radius <= 0.5f)) {
        return -1;
    }
    RVec3 pos;
    Quat rot;
    if (!parsePose(pose7, pos, rot)) return -1;
    BodyCreationSettings settings(new SphereShape(radius), pos, rot, EMotionType::Dynamic, propLayer);
    if (!applyDynamicProps(settings, vel6, mass, friction, restitution, linearDamping, angularDamping)) {
        return -1;
    }
    return addBody(world, settings);
}

// Local origin is the base of the fixture. Keep the centre of mass calculated
// by Jolt, so an obstruction changes the fall and the release velocities.
int32_t vows_world_topple(VowsWorld *world, float x, float z, float dx, float dz) {
    using namespace JPH;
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
    return addBody(world, settings);
}

int32_t vows_world_detach(VowsWorld *world, int32_t parent, float x, float y, float z, float radius, float halfHeight) {
    using namespace JPH;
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
    return addBody(world, settings);
}

int32_t vows_world_impulse(VowsWorld *world, int32_t handle, float ix, float iy, float iz, float px, float py, float pz) {
    using namespace JPH;
    if (!world || !std::isfinite(ix+iy+iz+px+py+pz)) return 0;
    const auto it=world->boxes.find(handle);
    if (it==world->boxes.end()) return 0;
    auto &bodies=world->physics.GetBodyInterface();
    if (bodies.GetMotionType(it->second)!=EMotionType::Dynamic) return 0;
    bodies.AddImpulse(it->second,Vec3(ix,iy,iz),RVec3(px,py,pz));
    return 1;
}

void vows_world_remove(VowsWorld *world, int32_t handle) {
    using namespace JPH;
    if (!world) return;
    auto entry = world->boxes.find(handle);
    if (entry == world->boxes.end()) return;
    AABox wakeBox;
    bool hasBounds = false;
    {
        BodyLockRead lock(world->physics.GetBodyLockInterfaceNoLock(), entry->second);
        if (lock.Succeeded()) {
            wakeBox = lock.GetBody().GetWorldSpaceBounds();
            hasBounds = true;
        }
    }
    auto &bodies = world->physics.GetBodyInterface();
    bodies.RemoveBody(entry->second);
    bodies.DestroyBody(entry->second);
    world->boxes.erase(entry);
    if (hasBounds) wakeNearBounds(world, wakeBox);
}

void vows_world_gravity(VowsWorld *world, float scale) {
    using namespace JPH;
    if (!world || !(scale >= 0 && scale <= 4)) return;
    world->physics.SetGravity(Vec3(0,-9.81f * scale,0));
    auto &bodies = world->physics.GetBodyInterface();
    for (auto [handle, id] : world->boxes)
        if (bodies.GetMotionType(id) == EMotionType::Dynamic) bodies.ActivateBody(id);
}

void vows_world_step(VowsWorld *world, float dt, float x, float z, float feetY) {
    using namespace JPH;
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

int32_t vows_world_pose(VowsWorld *world, int32_t handle, float *out) {
    using namespace JPH;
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

int32_t vows_world_velocity(VowsWorld *world, int32_t handle, float *out6) {
    using namespace JPH;
    if (!world || !out6) return 0;
    auto entry = world->boxes.find(handle);
    if (entry == world->boxes.end()) return 0;
    Vec3 lin, ang;
    world->physics.GetBodyInterface().GetLinearAndAngularVelocity(entry->second, lin, ang);
    out6[0] = lin.GetX(); out6[1] = lin.GetY(); out6[2] = lin.GetZ();
    out6[3] = ang.GetX(); out6[4] = ang.GetY(); out6[5] = ang.GetZ();
    return 1;
}

int32_t vows_world_teleport(VowsWorld *world, int32_t handle, const float *pose7, const float *vel6) {
    using namespace JPH;
    if (!world || !finiteArray(vel6, 6)) return 0;
    RVec3 pos;
    Quat rot;
    if (!parsePose(pose7, pos, rot)) return 0;
    if (std::abs(pose7[0]) > 512.0f || std::abs(pose7[1]) > 512.0f || std::abs(pose7[2]) > 512.0f) {
        return 0;
    }
    auto entry = world->boxes.find(handle);
    if (entry == world->boxes.end()) return 0;
    auto &bodies = world->physics.GetBodyInterface();
    if (bodies.GetMotionType(entry->second) != EMotionType::Dynamic) return 0;
    Vec3 lin(vel6[0], vel6[1], vel6[2]);
    Vec3 ang(vel6[3], vel6[4], vel6[5]);
    if (!(lin.LengthSq() <= 500.0f * 500.0f) || !(ang.LengthSq() <= 80.0f * 80.0f)) {
        return 0;
    }
    bodies.SetPositionAndRotation(entry->second, pos, rot, EActivation::Activate);
    bodies.SetLinearAndAngularVelocity(entry->second, lin, ang);
    return 1;
}

int vows_layer(int depth) {
    if (!legacyActive() || depth < 0 || depth >= static_cast<int>(legacyLayers().size())) return 0;
    if (depth == legacyDepth) return 1;
    if (!legacyLayers()[depth]) legacyLayers()[depth] = std::make_unique<VowsWorld>();
    legacyDepth = depth;
    return 1;
}

void vows_reset() {
    VowsWorld::RuntimeLease keepAlive;
    for (auto &scene : legacyLayers()) scene.reset();
    legacyDepth = 0;
    legacyLayers()[0] = std::make_unique<VowsWorld>();
}

void vows_shutdown() {
    for (auto &scene : legacyLayers()) scene.reset();
    legacyDepth = 0;
}

int32_t vows_box(float x, float y, float z, float hx, float hy, float hz, int32_t dynamicBody) {
    return vows_world_box(legacyActive(), x, y, z, hx, hy, hz, dynamicBody);
}

int32_t vows_topple(float x, float z, float dx, float dz) {
    return vows_world_topple(legacyActive(), x, z, dx, dz);
}

int32_t vows_detach(int32_t parent, float x, float y, float z, float radius, float halfHeight) {
    return vows_world_detach(legacyActive(), parent, x, y, z, radius, halfHeight);
}

int32_t vows_impulse(int32_t handle, float ix, float iy, float iz, float px, float py, float pz) {
    return vows_world_impulse(legacyActive(), handle, ix, iy, iz, px, py, pz);
}

void vows_remove(int32_t handle) {
    vows_world_remove(legacyActive(), handle);
}

void vows_gravity(float scale) {
    vows_world_gravity(legacyActive(), scale);
}

void vows_step(float dt, float x, float z, float feetY) {
    vows_world_step(legacyActive(), dt, x, z, feetY);
}

int32_t vows_pose(int32_t handle, float *out) {
    return vows_world_pose(legacyActive(), handle, out);
}
