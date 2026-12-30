#pragma once
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
// Each suspended world owns its handles and clock. The byte buffer is
// read during creation only. All calls are on the owning game thread.
void *vows_fx_create(const uint8_t *data, int32_t length);
void vows_fx_destroy(void *world);
void vows_fx_emit(void *world, float x, float y, float z, int32_t fire, float side, float scale);
int32_t vows_fx_advance(void *world, float dt, float gravity, float *out8, int32_t capacity);

// Call on the game thread. A failed reset leaves effects disabled.
int32_t vows_fx_reset(const char *absolutePath);
void vows_fx_burst(float x, float y, float z, int32_t fire);
// Capacity in points. Interleaved float4(position,1), float4(linearRGB,diameter).
int32_t vows_fx_step(float dt, float *out8, int32_t capacity);
void vows_fx_shutdown(void);
#ifdef __cplusplus
}
#endif
