// A separate bounded QuickJS realm per edit. No host modules or file bindings.
#include "quickjs.h"
#include "wedding.h"
#include <stdint.h>
#include <string.h>
#include <time.h>

static uint64_t monotonic_ns(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (uint64_t) now.tv_sec * 1000000000ull + now.tv_nsec;
}

static int interrupt(JSContext *ctx, void *opaque) {
    (void) ctx;
    return monotonic_ns() >= *(uint64_t *) opaque;
}

int dream_eval(const char *script, size_t length, char *out, size_t capacity) {
    JSRuntime *rt = JS_NewRuntime();
    if (!rt) return -1;
    JS_SetMemoryLimit(rt, 4*1024*1024);
    JS_SetMaxStackSize(rt, 192*1024);
    JSContext *ctx = JS_NewContext(rt);
    int written = -1;
    uint64_t deadline;
    if (ctx) {
        // Give every rule the same 5ms, independent of fresh VM setup.
        deadline = monotonic_ns() + 5000000;
        JS_SetInterruptHandler(rt, interrupt, &deadline);
        JSValue result = JS_Eval(ctx,script,length,"dream",JS_EVAL_TYPE_GLOBAL | JS_EVAL_FLAG_STRICT);
        if (JS_IsString(result)) {
            size_t n = 0;
            const char *bytes = JS_ToCStringLen(ctx, &n, result);
            if (bytes && n < capacity) {
                memcpy(out, bytes, n);
                written = (int) n;
            }
            if (bytes) JS_FreeCString(ctx, bytes);
        }
        JS_FreeValue(ctx, result);
        JS_FreeContext(ctx);
    }
    JS_FreeRuntime(rt);
    return written;
}
