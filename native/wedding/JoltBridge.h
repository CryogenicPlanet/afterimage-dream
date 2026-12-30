#pragma once
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef struct VowsWorld VowsWorld;

// Isolated physics worlds. Distinct worlds may run concurrently on separate
// threads; each world handle is accessed by one thread at a time.
VowsWorld *vows_world_create(void);
void vows_world_destroy(VowsWorld *world);
int32_t vows_world_box(
    VowsWorld *world,
    float x, float y, float z,
    float halfX, float halfY, float halfZ,
    int32_t dynamicBody);
int32_t vows_world_cylinder(
    VowsWorld *world,
    float x, float y, float z,
    float halfHeight, float radius);
// Validate a bounded convex hull and return its positive volume (m^3), or < 0 on error.
float vows_hull_volume(const float *pointsXyz, int32_t count, float maxConvexRadius);
// Validate a bounded convex hull; writes positive volume (m^3) and minimum
// face-plane thickness (m). Returns 1 on success, 0 on error.
int32_t vows_hull_metrics(
    const float *pointsXyz,
    int32_t count,
    float maxConvexRadius,
    float *outVolume,
    float *outThickness);
// Create a dynamic convex-hull body with pose7 (px,py,pz,qx,qy,qz,qw) and vel6 (vx,vy,vz,wx,wy,wz).
// If mass == 0, computes mass = clamp(hullVolume * autoDensity, minMass, maxMass) and writes it to outMass.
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
    float *outMass);
// Create a dynamic sphere body with pose7 (px,py,pz,qx,qy,qz,qw) and vel6 (vx,vy,vz,wx,wy,wz).
int32_t vows_world_sphere(
    VowsWorld *world,
    float radius,
    const float *pose7,
    const float *vel6,
    float mass,
    float friction,
    float restitution,
    float linearDamping,
    float angularDamping);
int32_t vows_world_topple(VowsWorld *world, float x, float z, float dx, float dz);
int32_t vows_world_detach(
    VowsWorld *world,
    int32_t parent,
    float x, float y, float z,
    float radius, float halfHeight);
int32_t vows_world_impulse(
    VowsWorld *world,
    int32_t handle,
    float ix, float iy, float iz,
    float px, float py, float pz);
void vows_world_remove(VowsWorld *world, int32_t handle);
void vows_world_gravity(VowsWorld *world, float scale);
typedef struct VowsCharacterProxy {
    int32_t id;
    uint8_t kind;     // 0 = upright (1 or 2 vertical cylinders), 1 = downed/collapsing (1 or 2 capsules)
    uint8_t teleport; // non-zero = snap pose with zero velocity
    uint16_t pad;
    float pos[3];
    float rot[4];     // quaternion xyzw
    float part0[4];   // kind 0: [radius, y_min, y_max, z_off]; kind 1: [ax, ay, az, r0]
    float part1[4];   // kind 0: [radius, y_min, y_max, z_off] (radius<=0 omits); kind 1: [bx, by, bz, r1] (r1<=0 single capsule a->b)
    float part2[4];   // kind 1: [cx, cy, cz, 0] (seg2 b->c when r1>0)
} VowsCharacterProxy;

void vows_world_sync_characters(
    VowsWorld *world,
    float dt,
    const VowsCharacterProxy *proxies,
    int32_t count);
int32_t vows_world_character_count(VowsWorld *world);
int32_t vows_world_active_character_count(VowsWorld *world);
void vows_world_step(VowsWorld *world, float dt, float playerX, float playerZ, float feetY);
void vows_world_step_ex(
    VowsWorld *world,
    float dt,
    float playerX,
    float playerZ,
    float feetY,
    float playerHeight,
    int32_t playerTeleport);
// Writes position xyz followed by quaternion xyzw. Returns 0 for stale handles.
int32_t vows_world_pose(VowsWorld *world, int32_t handle, float *out7);
// Writes linear velocity xyz followed by angular velocity xyz. Returns 0 for stale handles.
int32_t vows_world_velocity(VowsWorld *world, int32_t handle, float *out6);
// Wake a dynamic prop and change its linear/angular velocities without moving it through contacts.
int32_t vows_world_nudge(VowsWorld *world, int32_t handle, const float *delta6);
// Moves a dynamic body to pose7 (px,py,pz,qx,qy,qz,qw) with vel6 (vx,vy,vz,wx,wy,wz) and wakes it.
int32_t vows_world_teleport(VowsWorld *world, int32_t handle, const float *pose7, const float *vel6);

typedef struct VowsContact {
    int32_t handleA;
    int32_t handleB;
    uint8_t kindB;     // 0 = fixed, 1 = loose custom, 2 = other dynamic prop, 3 = player/npc
    uint8_t persisted; // 0 = OnContactAdded, 1 = OnContactPersisted
    uint16_t pad;
    float pos[3];
    float normalSpeed;
    float impulse;
} VowsContact;

// Drains real contact impacts for custom loose bodies from the most recent step.
int32_t vows_world_take_contacts(VowsWorld *world, VowsContact *out, int32_t capacity);
void vows_world_clear_contacts(VowsWorld *world);

// Legacy single-game-thread API (preserved for the wedding Swift app).
// Single game thread, metres, Y up. Reset invalidates all handles.
void vows_reset(void);
// Select or create one of three independent simulations on the game thread.
int vows_layer(int depth);
void vows_shutdown(void);
int32_t vows_box(float x, float y, float z, float halfX, float halfY, float halfZ, int32_t dynamicBody);
// Release a fixture and split off a child with its parent's current point velocity.
int32_t vows_topple(float x, float z, float dx, float dz);
int32_t vows_detach(int32_t parent, float x, float y, float z, float radius, float halfHeight);
// A finite, off-centre impulse on an existing dynamic body. No new handle.
int32_t vows_impulse(int32_t handle, float ix, float iy, float iz, float px, float py, float pz);
void vows_remove(int32_t handle);
void vows_gravity(float scale);
void vows_step(float dt, float playerX, float playerZ, float feetY);
// Writes position xyz followed by quaternion xyzw. Returns 0 for stale handles.
int32_t vows_pose(int32_t handle, float *out7);

#ifdef __cplusplus
}
#endif
