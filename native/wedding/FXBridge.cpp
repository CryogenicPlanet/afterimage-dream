#include "FXBridge.h"
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <Effekseer.h>
#include <algorithm>
#include <cmath>
#include <fstream>
#include <iterator>
#include <memory>
#include <string>
#include <vector>

namespace {
// Reuse the MIT sample's timed sprite spray. Ignore the laser's line, sound,
// texture and ribbon layers. The native point pass supplies the soft kernel.
struct Spray {
    Effekseer::Handle handle;
    float x, y, z;
    bool fire;
    float side, scale;
    float age = 0;
    float drop = 0;
    float speed = 0;
};

struct Collector : Effekseer::SpriteRenderer {
    float* buffer = nullptr;
    int count = 0;
    int capacity = 0;
    Spray spray{};
    void Rendering(const NodeParameter&, const InstanceParameter& p, void*) override {
        if (count >= capacity || !p.AllColor.A) return;
        auto pos = p.SRTMatrix43.GetTranslation();
        float u = pos.GetX(), v = pos.GetY();
        float depth = std::abs(pos.GetZ());
        float radius = std::hypot(u,v);
        if (radius < .015f || depth > 17) return;
        float alpha = p.AllColor.A / 255.f * (1 - depth / 17);
        float size = std::clamp(p.SRTMatrix43.GetScale().GetX(), .08f, 1.f);
        float* point = buffer + 8 * count;
        if (spray.fire) {
            point[0] = spray.x + .21f*u + .13f*std::sin(depth*.6f);
            point[1] = spray.y + .135f*depth;
            point[2] = spray.z + .21f*v;
            point[4] = 1.85f*alpha; point[5] = (1.48f-.08f*depth)*alpha; point[6] = .14f*alpha;
            point[7] = .006f + .017f*size;
        } else {
            // Wood and foil leave the lip of the opening on the near face.
            point[0] = spray.x + .37f*u*spray.scale;
            point[1] = spray.y + (.37f*v + .05f*depth)*spray.scale - spray.drop;
            point[2] = spray.z + spray.side*.066f*depth*spray.scale;
            if (point[1] < .03f) return;
            point[4] = 1.58f*alpha; point[5] = 1.14f*alpha; point[6] = .75f*alpha;
            point[7] = (.012f + .039f*size)*spray.scale;
        }
        point[3] = 1;
        ++count;
    }
};

struct Engine {
    Effekseer::ManagerRef manager = Effekseer::Manager::Create(4096);
    Effekseer::RefPtr<Collector> collector = Effekseer::MakeRefPtr<Collector>();
    Effekseer::EffectRef effect;
    std::vector<Spray> sprays;
    int32_t serial = 0;
};
std::unique_ptr<Engine> engine;
}

void vows_fx_shutdown() { engine.reset(); }

int32_t vows_fx_reset(const char* path) {
    vows_fx_shutdown();
    if (!path) return 0;
    std::ifstream file(path,std::ios::binary);
    std::string bytes((std::istreambuf_iterator<char>(file)),{});
    if (bytes.empty() || bytes.size()>1024*1024) return 0;
    engine.reset(static_cast<Engine*>(vows_fx_create(reinterpret_cast<const uint8_t*>(bytes.data()), static_cast<int32_t>(bytes.size()))));
    return engine ? 1 : 0;
}

void* vows_fx_create(const uint8_t* data, int32_t length) {
    if (!data || length <= 0 || length > 1024*1024) return nullptr;
    auto candidate = std::make_unique<Engine>();
    if (!candidate->manager) return nullptr;
    candidate->manager->SetSpriteRenderer(candidate->collector);
    candidate->effect = Effekseer::Effect::Create(candidate->manager, data, length);
    if (!candidate->effect) return nullptr;
    candidate->sprays.reserve(12);
    return candidate.release();
}

void vows_fx_destroy(void* world) {
    delete static_cast<Engine*>(world);
}

void vows_fx_burst(float x,float y,float z,int32_t fire) {
    vows_fx_emit(engine.get(), x,y,z,fire,-1.f,1.f);
}

void vows_fx_emit(void* world, float x, float y, float z, int32_t fire, float side, float scale) {
    if (!world || !std::isfinite(x+y+z+side+scale)) return;
    auto& e = *static_cast<Engine*>(world);
    if (e.sprays.size()>=12) return;
    auto h = e.manager->Play(e.effect,0,0,0);
    if (h < 0) return;
    e.manager->SetRandomSeed(h, 8719 + (e.serial++ % 1296) * 41);
    e.manager->SetSpeed(h, fire ? 1.35f : 2.2f);
    e.sprays.push_back({h,x,y,z,fire!=0,side > 0 ? 1.f : -1.f, std::clamp(scale,.1f,1.5f)});
}

int32_t vows_fx_step(float dt,float* out,int32_t capacity) {
    return vows_fx_advance(engine.get(), dt, 1.f, out, capacity);
}

int32_t vows_fx_advance(void* world, float dt, float gravity, float* out, int32_t capacity) {
    if (!world || !out || capacity<=0 || !std::isfinite(dt+gravity)) return 0;
    auto& e = *static_cast<Engine*>(world);
    if (e.sprays.empty()) return 0;
    dt = std::clamp(dt,0.f,.1f);
    e.manager->Update(dt*60);
    auto& collector = *e.collector.Get();
    collector.count = 0;
    collector.capacity = capacity;
    collector.buffer = out;
    auto it = e.sprays.begin();
    while (it != e.sprays.end()) {
        it->age += dt;
        it->speed += 9.81f * gravity * dt;
        it->drop += it->speed * dt;
        if (!e.manager->Exists(it->handle) || it->age > (it->fire ? 1.2f : .65f)) {
            e.manager->StopEffect(it->handle);
            it = e.sprays.erase(it);
        } else {
            collector.spray = *it++;
            e.manager->DrawHandle(collector.spray.handle);
        }
    }
    collector.buffer = nullptr;
    return collector.count;
}
