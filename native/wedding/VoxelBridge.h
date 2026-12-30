#pragma once
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
// Cell order is X fastest, then Y and Z. One float32x8 stream per mesh.
typedef struct {
    float position[3], normal[3], uv[2];
} SandVertex;
typedef struct {
    SandVertex *vertices;
    uint32_t *indices;
    size_t vertexCount, indexCount;
} SandMesh;
SandMesh sand_mesh(const uint8_t *cells, int width, int height, int depth, float pitch);
void sand_release(SandMesh mesh);
#ifdef __cplusplus
}
#endif
