#include "NavBridge.h"
#include <DetourNavMeshBuilder.h>
#include <DetourNavMeshQuery.h>
#include <cstddef>
#include <cstdlib>
#include <initializer_list>
#include <memory>
#include <vector>

// The venue already supplies a clearance-expanded occupancy map. Emit one
// Detour tile directly, so editing a doorway needs no geometry rasterization.
struct VowsNav {
    dtNavMesh mesh;
    dtNavMeshQuery query;
    int w, h;
    dtPolyRef base;
    std::vector<unsigned short> polygon;
    std::vector<int> cell;
    std::vector<dtPolyRef> corridor;

    int index(int x, int z) const {
        return x>=0 && x<w && z>=0 && z<h ? polygon[static_cast<size_t>(z*w+x)] : 0xffff;
    }

    // Follow the centers of traversable cells. The ordinary Detour funnel can
    // pass through an exact corner, shaving off our collision padding.
    bool clear(int a, int b) const {
        int x=a%w, z=a/w;
        int dx=std::abs(b%w-x), dz=std::abs(b/w-z);
        int sx=x<b%w?1:-1, sz=z<b/w?1:-1;
        for(int i=0,j=0;i<dx || j<dz;) {
            int d=(1+2*i)*dz-(1+2*j)*dx;
            if(d==0 && (index(x+sx,z)==0xffff || index(x,z+sz)==0xffff)) return false;
            if(d<=0) {x+=sx; i++;}
            if(d>=0) {z+=sz; j++;}
            if(index(x,z)==0xffff) return false;
        }
        return true;
    }
};

VowsNav *vows_nav_create(const uint8_t *open, int32_t w, int32_t h) {
    if(!open || w<1 || h<1 || w>256 || h>256 || w*h>16384) return nullptr;
    auto nav=std::make_unique<VowsNav>();
    nav->w=w; nav->h=h;
    nav->polygon.resize(static_cast<size_t>(w*h),0xffff);
    for(int i=0;i<w*h;++i) if(open[i]) {
        nav->polygon[static_cast<size_t>(i)]=static_cast<unsigned short>(nav->cell.size());
        nav->cell.push_back(i);
    }
    int count=static_cast<int>(nav->cell.size());
    if(!count) return nullptr;
    std::vector<unsigned short> verts, polys, flags(static_cast<size_t>(count),1);
    std::vector<unsigned char> areas(static_cast<size_t>(count),0);
    for(int z=0;z<=h;z++) for(int x=0;x<=w;x++){
        verts.push_back(static_cast<unsigned short>(x));
        verts.push_back(0);
        verts.push_back(static_cast<unsigned short>(z));
    }
    for(int i : nav->cell) {
        int x=i%w, z=i/w, v=z*(w+1)+x;
        for(int k:{v,v+w+1,v+w+2,v+1,nav->index(x-1,z),nav->index(x,z+1),
                   nav->index(x+1,z),nav->index(x,z-1)}) {
            polys.push_back(static_cast<unsigned short>(k));
        }
    }
    dtNavMeshCreateParams p{};
    p.verts=verts.data(); p.vertCount=static_cast<int>(verts.size()/3);
    p.polys=polys.data(); p.polyCount=count; p.nvp=4;
    p.polyFlags=flags.data(); p.polyAreas=areas.data();
    p.cs=0.5f; p.ch=0.1f; p.walkableHeight=1.8f; p.walkableRadius=0.22f;
    p.bmax[0]=static_cast<float>(w)*p.cs; p.bmax[1]=2.0f; p.bmax[2]=static_cast<float>(h)*p.cs;
    unsigned char *data=nullptr;
    int size=0;
    if(!dtCreateNavMeshData(&p,&data,&size)) return nullptr;
    if(dtStatusFailed(nav->mesh.init(data,size,DT_TILE_FREE_DATA))) {
        dtFree(data);
        return nullptr;
    }
    if(dtStatusFailed(nav->query.init(&nav->mesh,count < 16 ? 16 : count))) return nullptr;
    const dtNavMesh &mesh=nav->mesh;
    nav->base=mesh.getPolyRefBase(mesh.getTile(0));
    nav->corridor.resize(static_cast<size_t>(count));
    return nav.release();
}

void vows_nav_free(VowsNav *nav) { delete nav; }

int32_t vows_nav_path(VowsNav *nav,int32_t a,int32_t b,int32_t *path,int32_t capacity) {
    if(!nav || !path || capacity<1) return -1;
    int w=nav->w;
    auto ref=[&](int i)->dtPolyRef {
        if(i<0 || i>=w*nav->h || nav->polygon[i]==0xffff) return 0;
        return nav->base | nav->polygon[i];
    };
    if(!ref(a) || !ref(b)) return -1;
    if(a==b) return 0;
    float start[]={(a%w+.5f)*.5f,0,(a/w+.5f)*.5f};
    float end[]={(b%w+.5f)*.5f,0,(b/w+.5f)*.5f};
    dtQueryFilter filter;
    int n=0;
    auto &route=nav->corridor;
    dtStatus status=nav->query.findPath(ref(a),ref(b),start,end,&filter,route.data(),&n,static_cast<int>(route.size()));
    if(dtStatusFailed(status) || n<2 || route[n-1]!=ref(b)) return -1;
    auto at=[&](int i){return nav->cell[nav->mesh.decodePolyIdPoly(route[i])];};
    int used=0;
    for(int i=0;i<n-1;) {
        int j=i+1;
        while(j+1<n && nav->clear(at(i),at(j+1))) j++;
        if(used>=capacity) return -1;
        path[used++]=at(j);
        i=j;
    }
    return used;
}
