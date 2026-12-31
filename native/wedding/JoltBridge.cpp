#include "JoltBridge.h"
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <Jolt/Jolt.h>
#include <Jolt/Core/Factory.h>
#include <Jolt/Core/JobSystemSingleThreaded.h>
#include <Jolt/Core/TempAllocator.h>
#include <Jolt/Physics/PhysicsSystem.h>
#include <Jolt/Physics/Body/BodyCreationSettings.h>
#include <Jolt/Physics/Body/BodyLock.h>
#include <Jolt/Physics/Collision/BroadPhase/BroadPhaseLayerInterfaceTable.h>
#include <Jolt/Physics/Collision/BroadPhase/ObjectVsBroadPhaseLayerFilterTable.h>
#include <Jolt/Physics/Collision/ContactListener.h>
#include <Jolt/Physics/Collision/EstimateCollisionResponse.h>
#include <Jolt/Physics/Collision/ObjectLayerPairFilterTable.h>
#include <Jolt/Physics/Collision/Shape/BoxShape.h>
#include <Jolt/Physics/Collision/Shape/CapsuleShape.h>
#include <Jolt/Physics/Collision/Shape/ConvexHullShape.h>
#include <Jolt/Physics/Collision/Shape/CylinderShape.h>
#include <Jolt/Physics/Collision/Shape/RotatedTranslatedShape.h>
#include <Jolt/Physics/Collision/Shape/SphereShape.h>
#include <Jolt/Physics/Collision/Shape/StaticCompoundShape.h>
#include <Jolt/RegisterTypes.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <cfloat>
#include <cmath>
#include <cstddef>
#include <initializer_list>
#include <memory>
#include <mutex>
#include <type_traits>
#include <unordered_map>

namespace {
using namespace JPH;
constexpr ObjectLayer fixedLayer = 0, propLayer = 1, playerLayer = 2, npcLayer = 3;
constexpr uint8_t kKindFixed = 0, kKindLoose = 1, kKindProp = 2, kKindActor = 3;
constexpr int32_t kMaxStepContacts = 24;
constexpr float kMinAddedSpeed = 0.28f;
constexpr float kMinPersistedSpeed = 0.65f;
constexpr float kMinImpactImpulse = 0.012f;

inline uint64_t packUserData(uint8_t kind, int32_t handle) {
    uint32_t lo = handle >= 0 ? static_cast<uint32_t>(handle) + 1u : 0u;
    return (static_cast<uint64_t>(kind) << 32) | static_cast<uint64_t>(lo);
}

inline uint8_t unpackKind(uint64_t userData) {
    return static_cast<uint8_t>(userData >> 32);
}

inline int32_t unpackHandle(uint64_t userData) {
    uint32_t lo = static_cast<uint32_t>(userData & 0xffffffffu);
    return lo == 0u ? -1 : static_cast<int32_t>(lo - 1u);
}

// Shared Jolt registration is reference-counted across all live VowsWorld
// instances (including any active legacy Swift layers). Only registration and
// final teardown hold this mutex; all PhysicsSystem construction, simulation
// and destruction execute outside the lock.
std::mutex &runtimeMutex() {
    static auto *mutex = new std::mutex();
    return *mutex;
}
size_t runtimeUsers = 0;

struct StepScratch {
    JPH::TempAllocatorImplWithMallocFallback temp{4 * 1024 * 1024};
    JPH::JobSystemSingleThreaded jobs{JPH::cMaxPhysicsJobs};
    static_assert(
        std::is_same_v<decltype(jobs), JPH::JobSystemSingleThreaded>,
        "LooseContactListener::record mutates contacts unsynchronized and requires JobSystemSingleThreaded");
};

std::mutex &stepScratchMutex() {
    static auto *mutex = new std::mutex();
    return *mutex;
}
std::unique_ptr<StepScratch> sharedScratch;

void retainRuntime() {
    std::lock_guard<std::mutex> lock(runtimeMutex());
    if (runtimeUsers == 0) {
        RegisterDefaultAllocator();
        Factory::sInstance = new Factory();
        RegisterTypes();
        sharedScratch = std::make_unique<StepScratch>();
    }
    ++runtimeUsers;
}

void releaseRuntime() {
    std::lock_guard<std::mutex> lock(runtimeMutex());
    if (runtimeUsers == 0) return;
    if (--runtimeUsers == 0) {
        {
            std::lock_guard<std::mutex> stepLock(stepScratchMutex());
            sharedScratch.reset();
        }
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
    JPH::BroadPhaseLayerInterfaceTable layers{4, 2};
    JPH::ObjectLayerPairFilterTable pairs{4};
    std::unique_ptr<JPH::ObjectVsBroadPhaseLayerFilterTable> filter;
    JPH::PhysicsSystem physics;
    JPH::BodyID player;
    float playerHeight = 1.78f;
    bool playerMoving = false;
    struct CharacterProxy {
        JPH::BodyID body;
        uint8_t kind = 0;
        bool moving = false;
        uint64_t seenEpoch = 0;
        float part0[4] = {};
        float part1[4] = {};
        float part2[4] = {};
    };
    std::unordered_map<int32_t, CharacterProxy> characters;
    uint64_t characterEpoch = 0;
    bool charactersSyncedThisStep = false;
    std::unordered_map<int32_t, JPH::BodyID> boxes;
    std::array<VowsContact, kMaxStepContacts> contacts{};
    int32_t contactCount = 0;
    int32_t looseCount = 0;
    float stepDt = 1.0f / 60.0f;

    struct LooseContactListener final : public JPH::ContactListener {
        VowsWorld *world = nullptr;

        void record(
            const JPH::Body &inBody1,
            const JPH::Body &inBody2,
            const JPH::ContactManifold &inManifold,
            const JPH::ContactSettings &ioSettings,
            bool persisted) {
            using namespace JPH;
            if (!world || ioSettings.mIsSensor) return;
            const uint64_t u1 = inBody1.GetUserData();
            const uint64_t u2 = inBody2.GetUserData();
            const uint8_t kind1 = unpackKind(u1);
            const uint8_t kind2 = unpackKind(u2);
            if (kind1 != kKindLoose && kind2 != kKindLoose) return;

            const uint numPoints = static_cast<uint>(inManifold.mRelativeContactPointsOn1.size());
            if (numPoints == 0) return;

            const Vec3 normal = inManifold.mWorldSpaceNormal;
            float bestClosing = 0.0f;
            RVec3 bestPos = inManifold.GetWorldSpaceContactPointOn1(0);
            for (uint c = 0; c < numPoints; ++c) {
                const RVec3 p1 = inManifold.GetWorldSpaceContactPointOn1(c);
                const RVec3 p2 = inManifold.GetWorldSpaceContactPointOn2(c);
                const Vec3 v1 = inBody1.GetPointVelocity(p1);
                const Vec3 v2 = inBody2.GetPointVelocity(p2);
                const float closing = -(v2 - v1).Dot(normal);
                if (closing > bestClosing) {
                    bestClosing = closing;
                    bestPos = (p1 + p2) * Real(0.5);
                }
            }
            if (!std::isfinite(bestClosing)) return;
            // Filter speculative contacts that will not actually close during this substep.
            if (inManifold.mPenetrationDepth < 0.0f &&
                bestClosing * world->stepDt + inManifold.mPenetrationDepth < 0.0f) {
                return;
            }
            // Jolt runs JobApplyGravity before JobFindCollisions, so awake dynamic bodies
            // already include one substep of gravity velocity before contact resolution.
            const Vec3 g = world->physics.GetGravity();
            auto gravityDv = [&](const Body &b) -> Vec3 {
                if (b.GetMotionType() != EMotionType::Dynamic || !b.IsActive()) return Vec3::sZero();
                const MotionProperties *mp = b.GetMotionPropertiesUnchecked();
                const float damp = std::max(0.0f, 1.0f - mp->GetLinearDamping() * world->stepDt);
                return g * (mp->GetGravityFactor() * world->stepDt * damp);
            };
            const Vec3 gDv = gravityDv(inBody2) - gravityDv(inBody1);
            const float gClose = std::max(0.0f, -gDv.Dot(normal));
            const float netClosing = bestClosing - gClose;
            const float minSpeed = persisted ? kMinPersistedSpeed : kMinAddedSpeed;
            if (!(netClosing >= minSpeed)) return;

            CollisionEstimationResult est;
            EstimateCollisionResponse(inBody1, inBody2, inManifold, est, ioSettings, 1.0f, 2);
            float impulse = 0.0f;
            for (float j : est.mContactImpulse) {
                if (j > 0.0f && std::isfinite(j)) impulse += j;
            }
            const float netImpulse = bestClosing > 0.0f ? impulse * (netClosing / bestClosing) : 0.0f;
            if (!(netImpulse >= kMinImpactImpulse) || !std::isfinite(netImpulse)) return;

            const int32_t h1 = unpackHandle(u1);
            const int32_t h2 = unpackHandle(u2);
            int32_t handleA = -1;
            int32_t handleB = -1;
            uint8_t kindB = kKindFixed;
            if (kind1 == kKindLoose && kind2 == kKindLoose) {
                if (h1 <= h2) {
                    handleA = h1;
                    handleB = h2;
                } else {
                    handleA = h2;
                    handleB = h1;
                }
                kindB = kKindLoose;
            } else if (kind1 == kKindLoose) {
                handleA = h1;
                handleB = h2;
                kindB = kind2;
            } else {
                handleA = h2;
                handleB = h1;
                kindB = kind1;
            }
            if (handleA < 0) return;

            VowsContact entry{};
            entry.handleA = handleA;
            entry.handleB = handleB;
            entry.kindB = kindB;
            entry.persisted = persisted ? 1u : 0u;
            entry.pad = 0;
            entry.pos[0] = static_cast<float>(bestPos.GetX());
            entry.pos[1] = static_cast<float>(bestPos.GetY());
            entry.pos[2] = static_cast<float>(bestPos.GetZ());
            entry.normalSpeed = netClosing;
            entry.impulse = netImpulse;
            if (!std::isfinite(entry.pos[0] + entry.pos[1] + entry.pos[2])) return;

            for (int32_t i = 0; i < world->contactCount; ++i) {
                VowsContact &cur = world->contacts[static_cast<size_t>(i)];
                if (cur.handleA == entry.handleA &&
                    cur.handleB == entry.handleB &&
                    cur.kindB == entry.kindB) {
                    if (entry.normalSpeed > cur.normalSpeed) {
                        uint8_t mergedPersisted = (cur.persisted && entry.persisted) ? 1u : 0u;
                        cur = entry;
                        cur.persisted = mergedPersisted;
                    } else if (!entry.persisted) {
                        cur.persisted = 0;
                    }
                    return;
                }
            }
            if (world->contactCount < kMaxStepContacts) {
                world->contacts[static_cast<size_t>(world->contactCount++)] = entry;
                return;
            }
            int32_t weakest = 0;
            for (int32_t i = 1; i < kMaxStepContacts; ++i) {
                if (world->contacts[static_cast<size_t>(i)].impulse <
                    world->contacts[static_cast<size_t>(weakest)].impulse) {
                    weakest = i;
                }
            }
            if (entry.impulse > world->contacts[static_cast<size_t>(weakest)].impulse) {
                world->contacts[static_cast<size_t>(weakest)] = entry;
            }
        }

        void OnContactAdded(
            const JPH::Body &inBody1,
            const JPH::Body &inBody2,
            const JPH::ContactManifold &inManifold,
            JPH::ContactSettings &ioSettings) override {
            record(inBody1, inBody2, inManifold, ioSettings, false);
        }

        void OnContactPersisted(
            const JPH::Body &inBody1,
            const JPH::Body &inBody2,
            const JPH::ContactManifold &inManifold,
            JPH::ContactSettings &ioSettings) override {
            record(inBody1, inBody2, inManifold, ioSettings, true);
        }
    };
    LooseContactListener contactListener;

    VowsWorld() {
        using namespace JPH;
        contactListener.world = this;
        layers.MapObjectToBroadPhaseLayer(fixedLayer, BroadPhaseLayer(0));
        layers.MapObjectToBroadPhaseLayer(propLayer, BroadPhaseLayer(1));
        layers.MapObjectToBroadPhaseLayer(playerLayer, BroadPhaseLayer(1));
        layers.MapObjectToBroadPhaseLayer(npcLayer, BroadPhaseLayer(1));
        pairs.EnableCollision(propLayer, fixedLayer);
        pairs.EnableCollision(propLayer, propLayer);
        pairs.EnableCollision(propLayer, playerLayer);
        pairs.EnableCollision(propLayer, npcLayer);
        filter = std::make_unique<ObjectVsBroadPhaseLayerFilterTable>(layers, 2, pairs, 4);
        physics.Init(4352, 0, 8192, 4096, layers, *filter, pairs);
        BodyCreationSettings floor(new BoxShape(Vec3(100,.5f,100)), RVec3(0,-.5f,0),
                                   Quat::sIdentity(), EMotionType::Static, fixedLayer);
        physics.GetBodyInterface().CreateAndAddBody(floor, EActivation::DontActivate);
    }

    ~VowsWorld() {
        physics.SetContactListener(nullptr);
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

int32_t addBody(VowsWorld *world, const JPH::BodyCreationSettings &settings, uint8_t kind) {
    using namespace JPH;
    if (!world || world->boxes.size() >= 4096) return -1;
    auto &bodies = world->physics.GetBodyInterface();
    auto id = bodies.CreateAndAddBody(settings,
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
    bodies.SetUserData(id, packUserData(kind, handle));
    if (kind == kKindLoose && world->looseCount++ == 0) {
        world->physics.SetContactListener(&world->contactListener);
    }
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
    return addBody(world, settings, dynamicBody ? kKindProp : kKindFixed);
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
    return addBody(world, settings, kKindFixed);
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
    int32_t id = addBody(world, settings, kKindLoose);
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
    return addBody(world, settings, kKindLoose);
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
    return addBody(world, settings, kKindProp);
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
    return addBody(world, settings, kKindProp);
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
    bool wasLoose = unpackKind(bodies.GetUserData(entry->second)) == kKindLoose;
    bodies.RemoveBody(entry->second);
    bodies.DestroyBody(entry->second);
    world->boxes.erase(entry);
    if (wasLoose && world->looseCount > 0 && --world->looseCount == 0) {
        world->physics.SetContactListener(nullptr);
        world->contactCount = 0;
    }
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

namespace {
bool readBodyBounds(VowsWorld *world, JPH::BodyID id, JPH::AABox &outBounds) {
    using namespace JPH;
    BodyLockRead lock(world->physics.GetBodyLockInterfaceNoLock(), id);
    if (!lock.Succeeded()) return false;
    outBounds = lock.GetBody().GetWorldSpaceBounds();
    return true;
}

JPH::Quat quatFromY(JPH::Vec3 dir) {
    using namespace JPH;
    float len = dir.Length();
    if (!(len > 1.0e-5f)) return Quat::sIdentity();
    Vec3 u = dir / len;
    float dot = Vec3::sAxisY().Dot(u);
    if (dot > 0.99999f) return Quat::sIdentity();
    if (dot < -0.99999f) return Quat::sRotation(Vec3::sAxisX(), JPH_PI);
    return Quat::sFromTo(Vec3::sAxisY(), u).Normalized();
}

JPH::RefConst<JPH::Shape> makePlayerShape(float height) {
    using namespace JPH;
    float h = std::clamp(height, 0.50f, 2.20f);
    float halfH = h * 0.5f;
    float radius = 0.27f;
    float bevel = std::min({0.015f, halfH * 0.25f, radius * 0.25f});
    return new RotatedTranslatedShape(
        Vec3(0.0f, halfH, 0.0f),
        Quat::sIdentity(),
        new CylinderShape(halfH, radius, bevel));
}

bool validCylinderPart(const float *part) {
    float r = part[0], y0 = part[1], y1 = part[2], z = part[3];
    return std::isfinite(r + y0 + y1 + z) &&
           r >= 0.05f && r <= 1.0f &&
           y0 >= -0.25f && y1 <= 3.0f &&
           (y1 - y0) >= 0.04f &&
           std::abs(z) <= 1.0f;
}

bool validEndpoint(const float *p) {
    return std::isfinite(p[0] + p[1] + p[2]) &&
           std::abs(p[0]) <= 3.0f && std::abs(p[1]) <= 3.0f && std::abs(p[2]) <= 3.0f;
}

void makeSegmentShape(
    JPH::Vec3 a,
    JPH::Vec3 b,
    float radius,
    JPH::Vec3 &outMid,
    JPH::Quat &outRot,
    JPH::RefConst<JPH::Shape> &outShape) {
    using namespace JPH;
    Vec3 delta = b - a;
    float len = delta.Length();
    outMid = (a + b) * 0.5f;
    if (len < 0.02f) {
        outRot = Quat::sIdentity();
        outShape = new SphereShape(radius);
    } else {
        outRot = quatFromY(delta);
        outShape = new CapsuleShape(len * 0.5f, radius);
    }
}

JPH::RefConst<JPH::Shape> buildCharacterShape(
    uint8_t kind,
    const float *p0,
    const float *p1,
    const float *p2) {
    using namespace JPH;
    if (kind == 0) {
        if (!validCylinderPart(p0)) return nullptr;
        float h0 = (p0[2] - p0[1]) * 0.5f;
        float y0 = (p0[1] + p0[2]) * 0.5f;
        float b0 = std::min({0.012f, h0 * 0.25f, p0[0] * 0.25f});
        if (!std::isfinite(p1[0]) || p1[0] <= 0.0f) {
            return new RotatedTranslatedShape(
                Vec3(0.0f, y0, p0[3]),
                Quat::sIdentity(),
                new CylinderShape(h0, p0[0], b0));
        }
        if (!validCylinderPart(p1)) return nullptr;
        float h1 = (p1[2] - p1[1]) * 0.5f;
        float y1 = (p1[1] + p1[2]) * 0.5f;
        float b1 = std::min({0.015f, h1 * 0.25f, p1[0] * 0.25f});
        StaticCompoundShapeSettings compound;
        compound.AddShape(Vec3(0.0f, y0, p0[3]), Quat::sIdentity(), new CylinderShape(h0, p0[0], b0));
        compound.AddShape(Vec3(0.0f, y1, p1[3]), Quat::sIdentity(), new CylinderShape(h1, p1[0], b1));
        auto created = compound.Create();
        return created.HasError() ? nullptr : created.Get();
    }
    if (kind == 1) {
        if (!validEndpoint(p0) || !validEndpoint(p1) ||
            !std::isfinite(p0[3]) || !(p0[3] >= 0.04f && p0[3] <= 0.6f)) {
            return nullptr;
        }
        Vec3 a(p0[0], p0[1], p0[2]);
        Vec3 b(p1[0], p1[1], p1[2]);
        Vec3 mid0;
        Quat rot0;
        RefConst<Shape> seg0;
        makeSegmentShape(a, b, p0[3], mid0, rot0, seg0);
        if (!std::isfinite(p1[3]) || p1[3] <= 0.0f) {
            return new RotatedTranslatedShape(mid0, rot0, seg0.GetPtr());
        }
        if (!(p1[3] >= 0.04f && p1[3] <= 0.6f) || !validEndpoint(p2)) {
            return nullptr;
        }
        Vec3 c(p2[0], p2[1], p2[2]);
        Vec3 mid1;
        Quat rot1;
        RefConst<Shape> seg1;
        makeSegmentShape(b, c, p1[3], mid1, rot1, seg1);
        StaticCompoundShapeSettings compound;
        compound.AddShape(mid0, rot0, seg0.GetPtr());
        compound.AddShape(mid1, rot1, seg1.GetPtr());
        auto created = compound.Create();
        return created.HasError() ? nullptr : created.Get();
    }
    return nullptr;
}

bool partsDiffer(const float *a, const float *b, float eps) {
    for (int i = 0; i < 4; ++i) {
        if (std::abs(a[i] - b[i]) > eps) return true;
    }
    return false;
}

void copy4(float *dst, const float *src) {
    for (int i = 0; i < 4; ++i) dst[i] = src[i];
}
}

void vows_world_sync_characters(
    VowsWorld *world,
    float dt,
    const VowsCharacterProxy *proxies,
    int32_t count) {
    using namespace JPH;
    if (!world || !(dt > 0.0f) || !std::isfinite(dt)) return;
    if (count < 0 || (count > 0 && !proxies)) return;
    dt = std::min(dt, 0.1f);
    ++world->characterEpoch;
    world->charactersSyncedThisStep = true;
    auto &bodies = world->physics.GetBodyInterface();

    const int32_t limit = std::min(count, 64);
    for (int32_t i = 0; i < limit; ++i) {
        const VowsCharacterProxy &p = proxies[i];
        if (p.id < 0 || p.kind > 1) continue;
        if (!finiteArray(p.pos, 3) || !finiteArray(p.rot, 4)) continue;
        if (std::abs(p.pos[0]) > 512.0f || std::abs(p.pos[1]) > 512.0f || std::abs(p.pos[2]) > 512.0f) {
            continue;
        }
        Quat targetRot(p.rot[0], p.rot[1], p.rot[2], p.rot[3]);
        if (!(targetRot.LengthSq() > 1.0e-6f)) continue;
        targetRot = targetRot.Normalized();
        RVec3 targetPos(p.pos[0], p.pos[1], p.pos[2]);

        auto it = world->characters.find(p.id);
        if (it == world->characters.end()) {
            if (world->characters.size() >= 64) continue;
            auto shape = buildCharacterShape(p.kind, p.part0, p.part1, p.part2);
            if (!shape) continue;
            BodyCreationSettings settings(shape, targetPos, targetRot, EMotionType::Kinematic, npcLayer);
            settings.mFriction = 0.45f;
            settings.mRestitution = 0.12f;
            settings.mUserData = packUserData(kKindActor, -1);
            BodyID id = bodies.CreateAndAddBody(settings, EActivation::DontActivate);
            if (id.IsInvalid()) continue;
            AABox bounds;
            if (readBodyBounds(world, id, bounds)) wakeNearBounds(world, bounds);
            VowsWorld::CharacterProxy state;
            state.body = id;
            state.kind = p.kind;
            state.moving = false;
            state.seenEpoch = world->characterEpoch;
            copy4(state.part0, p.part0);
            copy4(state.part1, p.part1);
            copy4(state.part2, p.part2);
            world->characters.emplace(p.id, state);
            continue;
        }

        auto &state = it->second;
        state.seenEpoch = world->characterEpoch;
        bool kindChanged = (state.kind != p.kind);
        bool shapeChanged = kindChanged ||
            partsDiffer(state.part0, p.part0, 0.015f) ||
            partsDiffer(state.part1, p.part1, 0.015f) ||
            (p.kind == 1 && partsDiffer(state.part2, p.part2, 0.015f));
        if (shapeChanged) {
            auto shape = buildCharacterShape(p.kind, p.part0, p.part1, p.part2);
            if (shape) {
                AABox oldBounds;
                bool hadBounds = readBodyBounds(world, state.body, oldBounds);
                bodies.SetShape(state.body, shape, false, EActivation::DontActivate);
                state.kind = p.kind;
                copy4(state.part0, p.part0);
                copy4(state.part1, p.part1);
                copy4(state.part2, p.part2);
                if (hadBounds) wakeNearBounds(world, oldBounds);
                AABox newBounds;
                if (readBodyBounds(world, state.body, newBounds)) wakeNearBounds(world, newBounds);
            }
        }

        RVec3 curPos;
        Quat curRot;
        bodies.GetPositionAndRotation(state.body, curPos, curRot);
        if (curRot.Dot(targetRot) < 0.0f) targetRot = -targetRot;
        float posDistSq = Vec3(targetPos - curPos).LengthSq();
        float dot = std::clamp(curRot.Dot(targetRot), 0.0f, 1.0f);
        float angDelta = 2.0f * std::acos(dot);
        float maxStep = 5.5f * dt;
        bool snap = (p.teleport != 0) || kindChanged || dt < 1.0e-4f ||
                    posDistSq > maxStep * maxStep || angDelta > 10.0f * dt;
        if (snap) {
            if (posDistSq > 1.0e-8f || angDelta > 2.0e-3f || state.moving) {
                AABox oldBounds;
                bool hadBounds = readBodyBounds(world, state.body, oldBounds);
                bodies.SetPositionAndRotation(state.body, targetPos, targetRot, EActivation::DontActivate);
                bodies.SetLinearAndAngularVelocity(state.body, Vec3::sZero(), Vec3::sZero());
                bodies.DeactivateBody(state.body);
                state.moving = false;
                if (hadBounds) wakeNearBounds(world, oldBounds);
                AABox newBounds;
                if (readBodyBounds(world, state.body, newBounds)) wakeNearBounds(world, newBounds);
            }
        } else if (posDistSq > 1.0e-8f || angDelta > 2.0e-3f) {
            bodies.MoveKinematic(state.body, targetPos, targetRot, dt);
            state.moving = true;
        } else if (state.moving) {
            bodies.SetLinearAndAngularVelocity(state.body, Vec3::sZero(), Vec3::sZero());
            bodies.DeactivateBody(state.body);
            state.moving = false;
        }
    }

    for (auto it = world->characters.begin(); it != world->characters.end();) {
        if (it->second.seenEpoch == world->characterEpoch) {
            ++it;
            continue;
        }
        AABox wakeBox;
        bool hasBounds = readBodyBounds(world, it->second.body, wakeBox);
        bodies.RemoveBody(it->second.body);
        bodies.DestroyBody(it->second.body);
        it = world->characters.erase(it);
        if (hasBounds) wakeNearBounds(world, wakeBox);
    }
}

int32_t vows_world_character_count(VowsWorld *world) {
    if (!world) return 0;
    return static_cast<int32_t>(world->characters.size());
}

int32_t vows_world_active_character_count(VowsWorld *world) {
    if (!world) return 0;
    auto &bodies = world->physics.GetBodyInterface();
    int32_t active = 0;
    for (const auto &entry : world->characters) {
        if (bodies.IsActive(entry.second.body)) ++active;
    }
    return active;
}

void vows_world_step(VowsWorld *world, float dt, float x, float z, float feetY) {
    vows_world_step_ex(world, dt, x, z, feetY, 1.78f, 0);
}

void vows_world_step_ex(
    VowsWorld *world,
    float dt,
    float x,
    float z,
    float feetY,
    float playerHeight,
    int32_t playerTeleport) {
    using namespace JPH;
    if (!world || !(dt > 0) || !std::isfinite(dt + x + z + feetY + playerHeight)) return;
    auto &bodies = world->physics.GetBodyInterface();
    dt = std::min(dt, 0.1f);
    if (!world->charactersSyncedThisStep && !world->characters.empty()) {
        for (auto &entry : world->characters) {
            if (entry.second.moving) {
                bodies.SetLinearAndAngularVelocity(entry.second.body, Vec3::sZero(), Vec3::sZero());
                bodies.DeactivateBody(entry.second.body);
                entry.second.moving = false;
            }
        }
    }
    world->charactersSyncedThisStep = false;

    const float clampedH = std::clamp(playerHeight, 0.50f, 2.20f);
    const RVec3 target(x, feetY, z);
    if (world->player.IsInvalid()) {
        BodyCreationSettings player(makePlayerShape(clampedH), target, Quat::sIdentity(),
                                    EMotionType::Kinematic, playerLayer);
        player.mFriction = 0.45f;
        player.mRestitution = 0.12f;
        player.mUserData = packUserData(kKindActor, -1);
        world->player = bodies.CreateAndAddBody(player, EActivation::DontActivate);
        world->playerHeight = clampedH;
        world->playerMoving = false;
    } else {
        if (std::abs(clampedH - world->playerHeight) > 0.01f) {
            AABox oldBounds;
            bool hadBounds = readBodyBounds(world, world->player, oldBounds);
            bodies.SetShape(world->player, makePlayerShape(clampedH), false, EActivation::DontActivate);
            if (clampedH < world->playerHeight) {
                if (hadBounds) wakeNearBounds(world, oldBounds);
            } else {
                AABox newBounds;
                if (readBodyBounds(world, world->player, newBounds)) wakeNearBounds(world, newBounds);
            }
            world->playerHeight = clampedH;
        }
        RVec3 curPos = bodies.GetPosition(world->player);
        float distSq = Vec3(target - curPos).LengthSq();
        float maxStep = 12.0f * dt;
        // Do not launch props across the hall when the player teleports.
        if (playerTeleport != 0 || dt < 1.0e-4f || distSq > maxStep * maxStep) {
            if (distSq > 1.0e-8f || world->playerMoving) {
                AABox oldBounds;
                bool hadBounds = readBodyBounds(world, world->player, oldBounds);
                bodies.SetPositionAndRotation(world->player, target, Quat::sIdentity(), EActivation::DontActivate);
                bodies.SetLinearAndAngularVelocity(world->player, Vec3::sZero(), Vec3::sZero());
                bodies.DeactivateBody(world->player);
                world->playerMoving = false;
                if (hadBounds) wakeNearBounds(world, oldBounds);
                AABox newBounds;
                if (readBodyBounds(world, world->player, newBounds)) wakeNearBounds(world, newBounds);
            }
        } else if (distSq > 1.0e-8f) {
            bodies.MoveKinematic(world->player, target, Quat::sIdentity(), dt);
            world->playerMoving = true;
        } else if (world->playerMoving) {
            bodies.SetLinearAndAngularVelocity(world->player, Vec3::sZero(), Vec3::sZero());
            bodies.DeactivateBody(world->player);
            world->playerMoving = false;
        }
    }
    world->contactCount = 0;
    const int subSteps = std::max(1, int(std::ceil(dt * 60 - .0001f)));
    world->stepDt = dt / static_cast<float>(subSteps);
    std::lock_guard<std::mutex> stepLock(stepScratchMutex());
    world->physics.Update(dt, subSteps, &sharedScratch->temp, &sharedScratch->jobs);
}

int32_t vows_world_take_contacts(VowsWorld *world, VowsContact *out, int32_t capacity) {
    if (!world || world->contactCount <= 0) return 0;
    if (!out || capacity <= 0) {
        world->contactCount = 0;
        return 0;
    }
    const int32_t n = std::min(world->contactCount, capacity);
    for (int32_t i = 0; i < n; ++i) {
        out[i] = world->contacts[static_cast<size_t>(i)];
    }
    world->contactCount = 0;
    return n;
}

void vows_world_clear_contacts(VowsWorld *world) {
    if (world) world->contactCount = 0;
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

int32_t vows_world_nudge(VowsWorld *world, int32_t handle, const float *delta6) {
    using namespace JPH;
    if (!world || !finiteArray(delta6, 6)) return 0;
    auto entry = world->boxes.find(handle);
    if (entry == world->boxes.end()) return 0;
    auto &bodies = world->physics.GetBodyInterface();
    if (bodies.GetMotionType(entry->second) != EMotionType::Dynamic) return 0;
    Vec3 dv(delta6[0], delta6[1], delta6[2]);
    Vec3 dw(delta6[3], delta6[4], delta6[5]);
    if (dv.LengthSq() > 32.f * 32.f || dw.LengthSq() > 80.f * 80.f) return 0;
    bodies.AddLinearAndAngularVelocity(entry->second, dv, dw);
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
