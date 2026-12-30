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
void vows_world_step(VowsWorld *world, float dt, float playerX, float playerZ, float feetY);
// Writes position xyz followed by quaternion xyzw. Returns 0 for stale handles.
int32_t vows_world_pose(VowsWorld *world, int32_t handle, float *out7);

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
