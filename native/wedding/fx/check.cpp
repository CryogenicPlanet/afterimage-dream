#include "../FXBridge.h"
#include <cassert>
#include <cmath>
#include <cstdio>
#include <algorithm>
int main(int argc,char**argv) {
    float buf[1024*8+1]{};
    assert(!vows_fx_reset(nullptr));
    for (int fire=0;fire<2;fire++){
        assert(vows_fx_reset(argv[1]));
        vows_fx_burst(1,2,3,fire);
        int peak=0, total=0;
        for(int i=0;i<120;i++) {
            int n=vows_fx_step(1.f/60,buf,1024);
            assert(n>=0 && n<=1024);
            assert(buf[1024*8]==0);
            for(int j=0;j<n*8;j++) assert(std::isfinite(buf[j]));
            peak=std::max(peak,n);
            total+=n;
            if (i==119) assert(n==0);
        }
        printf("Effekseer %s peak %d, accumulated %d\n",fire?"fire":"stone",peak,total);
        assert(peak>5);
        for(int i=0;i<50;i++)vows_fx_burst(0,0,0,fire);
        buf[8]=42;
        assert(vows_fx_step(.1f,buf,1)==1 && buf[8]==42);
    }
    vows_fx_shutdown();
}
