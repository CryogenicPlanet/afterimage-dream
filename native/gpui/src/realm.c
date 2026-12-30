// A separate bounded QuickJS realm per edit. No host modules or file bindings.
#include "quickjs.h"
#include "wedding.h"
#include <stdint.h>
#include <string.h>
#include <time.h>

typedef struct {
    uint64_t elapsed, work;
} Budget;

static uint64_t now_ns(clockid_t clock) {
    struct timespec now;
    if (clock_gettime(clock, &now) != 0) return 0;
    return (uint64_t) now.tv_sec * 1000000000ull + now.tv_nsec;
}

static int interrupt(JSContext *ctx, void *opaque) {
    (void) ctx;
    const Budget *budget = opaque;
    return now_ns(CLOCK_MONOTONIC) >= budget->elapsed ||
           now_ns(CLOCK_THREAD_CPUTIME_ID) >= budget->work;
}

int dream_eval(const char *script, size_t length, char *out, size_t capacity) {
    JSRuntime *rt = JS_NewRuntime();
    if (!rt) return -1;
    JS_SetMemoryLimit(rt, 12*1024*1024);
    JS_SetMaxStackSize(rt, 192*1024);
    JSContext *ctx = JS_NewContext(rt);
    int written = -1;
    Budget deadline;
    if (ctx) {
        // A busy GPU driver or a background compilation can deschedule the
        // game for a frame. Charge the rule for CPU time on this thread
        // and retain a separate wall-clock ceiling for stalled executions.
        deadline.elapsed = now_ns(CLOCK_MONOTONIC) + 100000000;
        deadline.work = now_ns(CLOCK_THREAD_CPUTIME_ID) + 20000000;
        JS_SetInterruptHandler(rt, interrupt, &deadline);
        JSValue result = JS_Eval(ctx,script,length,"dream",JS_EVAL_TYPE_GLOBAL | JS_EVAL_FLAG_STRICT);
        if (JS_IsException(result)) {
            // Return a short diagnostic to the rule author. Keep the same
            // interrupt handler and heap limit while converting exceptions.
            JSValue exception = JS_GetException(ctx);
            size_t n = 0;
            const char *reason = JS_ToCStringLen(ctx, &n, exception);
            if (reason && n && capacity > 0) {
                if (n > 320) n = 320;
                if (n > capacity) n = capacity;
                memcpy(out, reason, n);
                written = -1 - (int) n;
            }
            if (reason) JS_FreeCString(ctx, reason);
            JS_FreeValue(ctx, exception);
        } else if (JS_IsString(result)) {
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
