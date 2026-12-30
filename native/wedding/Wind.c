// FastNoiseLite 785f37a9ad76e283586a379675085f2063ae03f7
#define FNL_IMPL
#include "vendor/FastNoiseLite.h"
float vows_wind(float x,float z,float t) {
    fnl_state wind = fnlCreateState();
    wind.frequency = .31f;
    return fnlGetNoise3D(&wind,x,z,t);
}
