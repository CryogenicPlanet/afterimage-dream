// A separate bounded QuickJS realm per edit. No host modules or file bindings.
#include "quickjs.h"
#include "wedding.h"
#include <stdint.h>
#include <string.h>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#else
#include <time.h>
#endif

typedef struct {
    uint64_t elapsed, work;
#ifdef _WIN32
    uint64_t min_wall;
#endif
} Budget;

#ifdef _WIN32
static uint64_t monotonic_ns(void) {
    LARGE_INTEGER freq, count;
    if (!QueryPerformanceFrequency(&freq) || freq.QuadPart <= 0) return 0;
    if (!QueryPerformanceCounter(&count) || count.QuadPart < 0) return 0;
    uint64_t ticks = (uint64_t) count.QuadPart;
    uint64_t hz = (uint64_t) freq.QuadPart;
    uint64_t secs = ticks / hz;
    uint64_t rem = ticks % hz;
    return secs * 1000000000ull + (rem * 1000000000ull) / hz;
}

static uint64_t thread_cpu_ns(void) {
    FILETIME created, exited, kernel, user;
    if (!GetThreadTimes(GetCurrentThread(), &created, &exited, &kernel, &user)) return 0;
    uint64_t k = ((uint64_t) kernel.dwHighDateTime << 32) | (uint64_t) kernel.dwLowDateTime;
    uint64_t u = ((uint64_t) user.dwHighDateTime << 32) | (uint64_t) user.dwLowDateTime;
    return (k + u) * 100ull;
}
#else
static uint64_t now_ns(clockid_t clock) {
    struct timespec now;
    if (clock_gettime(clock, &now) != 0) return 0;
    return (uint64_t) now.tv_sec * 1000000000ull + (uint64_t) now.tv_nsec;
}

static uint64_t monotonic_ns(void) {
    return now_ns(CLOCK_MONOTONIC);
}

static uint64_t thread_cpu_ns(void) {
    return now_ns(CLOCK_THREAD_CPUTIME_ID);
}
#endif

static int interrupt(JSContext *ctx, void *opaque) {
    (void) ctx;
    const Budget *budget = opaque;
    uint64_t now = monotonic_ns();
    if (now >= budget->elapsed) return 1;
#ifdef _WIN32
    // Windows GetThreadTimes() updates in coarse ~15.625 ms OS clock quanta
    // (independently for kernel and user time), so a short call straddling a
    // tick boundary can report +15.6..31.25 ms after <2 ms of real work. A
    // single thread can never consume more CPU time than elapsed wall time.
    if (now < budget->min_wall) return 0;
#endif
    return thread_cpu_ns() >= budget->work;
}

enum { EVAL_STRICT = JS_EVAL_TYPE_GLOBAL | JS_EVAL_FLAG_STRICT };

// This compiles only the application's immutable built-in library. Nothing
// from a request, a world snapshot or a file ever enters this byte buffer.
size_t vows_compile_library(const char *source, size_t len, uint8_t *out, size_t cap) {
    JSRuntime *rt = JS_NewRuntime();
    if (!rt) return 0;
    JSContext *ctx = JS_NewContext(rt);
    size_t written = 0;
    if (ctx) {
        JSValue program = JS_Eval(ctx, source, len, "library", EVAL_STRICT | JS_EVAL_FLAG_COMPILE_ONLY);
        if (!JS_IsException(program)) {
            size_t n = 0;
            uint8_t *bytes = JS_WriteObject(ctx, &n, program, JS_WRITE_OBJ_BYTECODE |
                JS_WRITE_OBJ_STRIP_SOURCE | JS_WRITE_OBJ_STRIP_DEBUG);
            if (bytes) {
                if (n <= cap) memcpy(out, bytes, n);
                written = n;
            }
            js_free(ctx, bytes);
        }
        JS_FreeValue(ctx, program);
        JS_FreeContext(ctx);
    }
    JS_FreeRuntime(rt);
    return written;
}

typedef const char *(*VowsMotionLoader)(
    const void *userdata,
    uint32_t handle,
    int kind,
    size_t *out_len
);

typedef struct {
    VowsMotionLoader loader;
    const void *userdata;
} MotionLoader;

static JSValue js_load_motion(JSContext *ctx, JSValueConst this_val,
                              int argc, JSValueConst *argv) {
    (void) this_val;
    const MotionLoader *ml = JS_GetContextOpaque(ctx);
    if (!ml || !ml->loader || argc < 2)
        return JS_ThrowInternalError(ctx, "Missing motion loader");
    uint32_t handle = 0;
    int32_t kind = 0;
    if (JS_ToUint32(ctx, &handle, argv[0]) < 0 || JS_ToInt32(ctx, &kind, argv[1]) < 0)
        return JS_EXCEPTION;
    if (kind != 0 && kind != 1)
        return JS_ThrowRangeError(ctx, "Invalid motion field");
    size_t len = 0;
    const char *json = ml->loader(ml->userdata, handle, kind, &len);
    if (!json)
        return JS_ThrowRangeError(ctx, "Unknown motion handle");
    return JS_ParseJSON(ctx, json, len, "<motion>");
}

static void delete_global(JSContext *ctx, JSValueConst global, const char *name) {
    JSAtom atom = JS_NewAtom(ctx, name);
    if (atom != JS_ATOM_NULL) {
        JS_DeleteProperty(ctx, global, atom, 0);
        JS_FreeAtom(ctx, atom);
    }
}

static JSValue run(JSContext *ctx, const char *source, size_t len,
                   const uint8_t *library, size_t library_len,
                   const char *snapshot, size_t snapshot_len,
                   VowsMotionLoader loader, int mode) {
    JSValue hooks = JS_UNDEFINED;
    if (library) {
        // Read before the snapshot or native bindings intern any names so
        // QuickJS keeps is_rom_data=true and executes the immutable bytecode
        // directly. Rust keeps this buffer for the process lifetime.
        JSValue program = JS_ReadObject(ctx, library, library_len,
            JS_READ_OBJ_BYTECODE | JS_READ_OBJ_ROM_DATA);
        if (JS_IsException(program)) return program;
        if (loader) {
            JSValue global = JS_GetGlobalObject(ctx);
            JSValue fn = JS_NewCFunction(ctx, js_load_motion, "__vowsLoadMotion", 2);
            int ok = !JS_IsException(fn) &&
                     JS_SetPropertyStr(ctx, global, "__vowsLoadMotion", fn) >= 0;
            JS_FreeValue(ctx, global);
            if (!ok) {
                JS_FreeValue(ctx, program);
                return JS_EXCEPTION;
            }
        }
        JSValue init = JS_Eval(ctx, snapshot, snapshot_len, "snapshot", EVAL_STRICT);
        if (JS_IsException(init)) {
            JS_FreeValue(ctx, program);
            return init;
        }
        JS_FreeValue(ctx, init);
        hooks = JS_EvalFunction(ctx, program); // consumes program
        if (JS_IsException(hooks)) return hooks;
        JSValue global = JS_GetGlobalObject(ctx);
        delete_global(ctx, global, "__vowsLoadMotion");
        delete_global(ctx, global, "__vowsLazySpecs");
        delete_global(ctx, global, "__vowsOriginJson");
        delete_global(ctx, global, "__vowsOriginSpecs");
        delete_global(ctx, global, "__vowsInit");
        JS_FreeValue(ctx, global);
    }
    JSValue result = JS_Eval(ctx, source, len, "dream", EVAL_STRICT);
    if (JS_IsException(result) || !library || mode == 0) {
        JS_FreeValue(ctx, hooks);
        return result;
    }
    if (mode == 1) {
        JS_FreeValue(ctx, result);
        JSValue finish = JS_GetPropertyUint32(ctx, hooks, 0);
        JS_FreeValue(ctx, hooks);
        if (JS_IsException(finish)) return finish;
        JSValue out = JS_Call(ctx, finish, JS_UNDEFINED, 0, NULL);
        JS_FreeValue(ctx, finish);
        return out;
    }
    if (mode == 2) {
        JSValue args[2] = { JS_UNDEFINED, JS_UNDEFINED };
        args[0] = JS_GetPropertyUint32(ctx, hooks, 1);
        if (!JS_IsException(args[0]))
            args[1] = JS_GetPropertyUint32(ctx, hooks, 2);
        JS_FreeValue(ctx, hooks);
        if (JS_IsException(args[0]) || JS_IsException(args[1])) {
            JS_FreeValue(ctx, args[0]);
            JS_FreeValue(ctx, args[1]);
            JS_FreeValue(ctx, result);
            return JS_EXCEPTION;
        }
        JSValue out = JS_Call(ctx, result, JS_UNDEFINED, 2, args);
        JS_FreeValue(ctx, args[0]);
        JS_FreeValue(ctx, args[1]);
        JS_FreeValue(ctx, result);
        return out;
    }
    JS_FreeValue(ctx, hooks);
    return result;
}

int dream_eval(const char *script, size_t length, char *out, size_t capacity,
               const uint8_t *library, size_t library_len,
               const char *snapshot, size_t snapshot_len,
               VowsMotionLoader loader, const void *loader_ctx, int mode) {
    if (!script || !out || (!!library != !!snapshot) ||
        (!!library != !!library_len) || (!!snapshot != !!snapshot_len)) return -1;
    JSRuntime *rt = JS_NewRuntime();
    if (!rt) return -1;
    JS_SetMemoryLimit(rt, 12*1024*1024);
    JS_SetMaxStackSize(rt, 192*1024);
    JSContext *ctx = JS_NewContext(rt);
    int written = -1;
    Budget deadline;
    MotionLoader ml = { loader, loader_ctx };
    if (ctx) {
        // A busy GPU driver or a background compilation can deschedule the
        // game for a frame. Charge the rule for CPU time on this thread
        // and retain a separate wall-clock ceiling for stalled executions.
#ifdef __APPLE__
        deadline.elapsed = monotonic_ns() + 100000000ull;
        deadline.work = thread_cpu_ns() + 20000000ull;
#elif defined(_WIN32)
        // Windows MSVC compiles QuickJS without computed-goto dispatch
        // (DIRECT_DISPATCH=0) and GetThreadTimes() ticks in ~15.625 ms quanta,
        // so allow extra CPU/wall headroom while still aborting runaway scripts.
        uint64_t start_wall = monotonic_ns();
        const uint64_t work_budget_ns = 80000000ull;
        const uint64_t wall_budget_ns = 250000000ull;
        deadline.elapsed = start_wall + wall_budget_ns;
        deadline.work = thread_cpu_ns() + work_budget_ns;
        deadline.min_wall = start_wall + work_budget_ns;
#else
        // Non-Apple x86_64/arm64 hosts span wider single-thread IPC and
        // multi-core turbo variance; keep edits strictly bounded while giving
        // complex built-in drape/motion scripts reliable headroom.
        deadline.elapsed = monotonic_ns() + 200000000ull;
        deadline.work = thread_cpu_ns() + 60000000ull;
#endif
        JS_SetInterruptHandler(rt, interrupt, &deadline);
        JS_SetContextOpaque(ctx, &ml);
        JSValue result = run(ctx, script, length, library, library_len,
                             snapshot, snapshot_len, loader, mode);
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
        JS_SetContextOpaque(ctx, NULL);
        JS_FreeContext(ctx);
    }
    JS_FreeRuntime(rt);
    return written;
}
