#pragma once
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct VowsNav VowsNav;
VowsNav *vows_nav_create(const uint8_t *open, int32_t width, int32_t height);
void vows_nav_free(VowsNav *world);
int32_t vows_nav_path(VowsNav *world, int32_t start, int32_t end, int32_t *path, int32_t capacity);
#ifdef __cplusplus
}
#endif
