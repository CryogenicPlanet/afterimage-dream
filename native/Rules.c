// A fresh realm per evaluation. No JS std/os modules, native callbacks or file loader.
#include "quickjs.h"
#include <time.h>
#include <string.h>
static int interrupt(JSContext *rt, void *opaque) {
    return clock_gettime_nsec_np(CLOCK_MONOTONIC) > *(uint64_t *)opaque;
}
int station_eval(const char *code, char *out, int size) {
    JSRuntime *rt=JS_NewRuntime();
    if (!rt) return 0;
    JS_SetMemoryLimit(rt, 4*1024*1024);
    JS_SetMaxStackSize(rt, 192*1024);
    uint64_t until=clock_gettime_nsec_np(CLOCK_MONOTONIC)+5000000;
    JS_SetInterruptHandler(rt,interrupt,&until);
    JSContext *ctx=JS_NewContext(rt);
    int ok=0;
    if(ctx){
        JSValue v=JS_Eval(ctx,code,strlen(code),"dream",JS_EVAL_TYPE_GLOBAL | JS_EVAL_FLAG_STRICT);
        if(JS_IsString(v)){
            size_t len=0;
            const char *text=JS_ToCStringLen(ctx,&len,v);
            if(text && len<size){memcpy(out,text,len+1);ok=1;}
            if(text)JS_FreeCString(ctx,text);
        }
        JS_FreeValue(ctx,v);
        JS_FreeContext(ctx);
    }
    JS_FreeRuntime(rt);
    return ok;
}
