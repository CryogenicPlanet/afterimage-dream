#include <metal_stdlib>
using namespace metal;
#include <SceneKit/scn_metal>
struct Dust {
 float3 position [[attribute(SCNVertexSemanticPosition)]];
 float4 tint [[attribute(SCNVertexSemanticColor)]];
};
struct Beam {
 float4 position [[position]];
 float size [[point_size]];
 float3 color;
 float glow;
};
vertex Beam prismVertex(Dust v [[stage_in]],constant SCNSceneBuffer& scn_frame [[buffer(0)]]){
 float3 p=v.position;
 float r=v.tint.w;
 if (r<0) {
    float a=scn_frame.time*0.24f + p.x*3.7f+p.y;
    p.xy+=float2(sin(a),cos(a*1.4f))*0.085f;
    r = -r;
 }
 Beam o;
 o.position=scn_frame.viewProjectionTransform*float4(p,1);
 float depth=max(o.position.w,.04f);
 float px=r*scn_frame.projectionTransform[1][1]*(1.f/scn_frame.inverseResolution.y)*0.5f/depth;
 o.size=clamp(px,1.0f,480.0f);
 o.glow=step(.19f,r);
 o.color=v.tint.rgb * smoothstep(.18f,.85f,depth)*min(1.f,px*px);
 return o;
}
fragment half4 prismFragment(Beam f [[stage_in]],float2 uv [[point_coord]]){
 float2 v=uv*2-1;
 float d=dot(v,v);
 float strength=mix((1.f-smoothstep(0.04f,1.f,d)),exp(-d*6.f)*.44f+exp(-d*36.f)*.56f,f.glow);
 return half4(half3(f.color*strength),1.h);
}

struct FountainNode { float4x4 modelViewProjectionTransform; };
// Attached particle batches inherit the animated parent joint.
vertex Beam attachedVertex(Dust v [[stage_in]], constant SCNSceneBuffer& scn_frame [[buffer(0)]],
                           constant FountainNode& scn_node [[buffer(1)]]) {
    Beam o;
    o.position=scn_node.modelViewProjectionTransform*float4(v.position,1.f);
    float depth=max(o.position.w,.04f);
    float px=v.tint.w*scn_frame.projectionTransform[1][1]*.5f/(scn_frame.inverseResolution.y*depth);
    o.size=clamp(px,1.f,32.f);
    o.glow=0.f;
    o.color=v.tint.rgb*smoothstep(.18f,.85f,depth)*min(1.f,px*px);
    return o;
}
// Each point stores its own launch angle, phase, trajectory family and jitter.
// A shared clock locks flight and breakup to the shallow-water simulation.
vertex Beam fountainVertex(Dust v [[stage_in]], constant SCNSceneBuffer& scn_frame [[buffer(0)]],
                           constant FountainNode& scn_node [[buffer(1)]], constant float2& flow [[buffer(2)]]) {
    float a=v.position.x, seed=v.position.y, kind=v.position.z;
    float jitter=v.tint.x, skew=v.tint.y, j=v.tint.z;
    bool mist=kind>2.5, outer=kind>1.5 && !mist;
    float travel=mist?.85f:(outer?.98f:.44f);
    float t=fract(seed+flow.x/(travel*(.94f+.12f*j)));
    float range=mist?.18f:(outer?1.021f:.239f);
    float span=t*(1-t);
    float base=mist||outer?1.98f:1.048f+.72f*kind;
    float fall=mist?.212f:(outer?1.652f:.72f);
    float lift=mist?2.46f+jitter*.9f:(outer?2.26f+skew*.22f:.235f+jitter*.08f);
    float r=(mist||outer?.025f:.782f-.37f*kind)+range*t;
    r+=skew*(.007f+.06f*span+.025f*t);
    a+=jitter*(.01f+.095f*span+.026f*t);
    float y=base-fall*t*t+lift*span*(1.f+flow.y);
    float3 p=float3(r*cos(a),y,r*sin(a));
    float spectrum=3.f*a+14.f*t+skew*2.1f+flow.x*.75f;
    float3 dye=.5f+.5f*cos(spectrum+float3(0,2.1f,4.2f));
    float3 tint=mix(float3(1.f,.18f,.39f),dye*dye,.68f);
    float glint=pow(saturate(sin(seed*56.f+flow.x*8.f)),24.f);
    Beam o;
    o.position=scn_node.modelViewProjectionTransform*float4(p,1);
    float depth=max(.04f,o.position.w);
    float px=v.tint.w*scn_frame.projectionTransform[1][1]*.5f/(depth*scn_frame.inverseResolution.y);
    o.glow=step(.987f,j)*glint;
    o.color=(tint+.09f+glint*1.2f)*(.32f+3.3f*j*j)*(kind<1.5f?1.4f:2.5f)*min(1.f,px*px)*smoothstep(.1f,.56f,depth);
    o.size=clamp(px*(1.14f+18.f*o.glow),1.f,120.f);
    return o;
}
fragment half4 fountainFragment(Beam f [[stage_in]],float2 uv [[point_coord]]) {
    float2 v=abs(uv*2-1);
    float d=dot(v,v);
    float core=exp(-d*(3.f+180.f*f.glow));
    float star=exp(-min(v.x,v.y)*62.f)*saturate(1.f-length(v))*f.glow;
    return half4(half3(f.color*(core+star)),1.h);
}

// The simulation supplies fuel loss, heat and moisture. Noise only breaks up
// the edge of the material. It never chooses which patch catches fire.
struct BurnPixel {
    float4 position [[position]];
    float4 field;
    float3 world;
};
float ashHash(float2 p) {
    float3 a=fract(p.xyx*float3(.1031,.11369,.13787));
    a+=dot(a,a.yzx+19.19);
    return fract((a.x+a.y)*a.z);
}
float eddy(float2 p) {
    float2 i=floor(p),f=fract(p);
    f=f*f*(3.f-2.f*f);
    return mix(mix(ashHash(i),ashHash(i+float2(1,0)),f.x),
               mix(ashHash(i+float2(0,1)),ashHash(i+1.f),f.x),f.y);
}
vertex BurnPixel charVertex(Dust v [[stage_in]],constant SCNSceneBuffer& scn_frame [[buffer(0)]]) {
    return {scn_frame.viewProjectionTransform*float4(v.position,1),v.tint,v.position};
}
fragment half4 charFragment(BurnPixel f [[stage_in]]) {
    float2 q=f.world.xz;
    float grain=eddy(q*29.f)*.55f+eddy(q*86.f)*.45f;
    float charred=smoothstep(.01f,.18f,f.field.x*(.5f+grain));
    float warmth=smoothstep(.1f,1.45f,f.field.y);
    float damp=smoothstep(0.f,.3f,f.field.z);
    float3 tint=mix(float3(.012,.015,.035),float3(.005,.002,.006)+grain*grain*.033f,charred);
    float embers=pow(saturate(grain+.11f),7.f)*warmth;
    tint+=float3(.87,.083,.003)*(embers+.14f*warmth);
    float opacity=max(max(.96f*charred,.51f*damp),.74f*warmth);
    return half4(half3(tint*opacity),half(opacity));
}
vertex BurnPixel flameVertex(Dust v [[stage_in]],constant SCNSceneBuffer& scn_frame [[buffer(0)]]) {
    float t=scn_frame.time, seed=v.tint.y, power=v.tint.x;
    float2 uv=v.tint.zw;
    float3 right=scn_frame.inverseViewTransform[0].xyz;
    float pulse=sin(t*7.f+seed*43.f)+.4f*sin(t*17.f+seed*12.f);
    float plume=eddy(v.position.xz*2.5f+t*.73f);
    float height=(.27f+.55f*seed+.125f*pulse+.46f*plume)*power;
    float3 p=v.position+right*uv.x*(.084f+.089f*seed);
    p.xz+=float2(ashHash(v.position.zx*84.f),ashHash(v.position.xz*18.f))*.144f-.072f;
    p.y+=uv.y*height;
    p.xz+=uv.y*uv.y*float2(.094f*sin(4.f*t+v.position.z*4.f)+.052f,.055f*cos(t*6.f+v.position.x*3.f));
    return {scn_frame.viewProjectionTransform*float4(p,1),v.tint,p};
}
fragment half4 flameFragment(BurnPixel f [[stage_in]],constant SCNSceneBuffer& scn_frame [[buffer(0)]]) {
    float t=scn_frame.time, y=f.field.w;
    float2 q=float2(f.field.z*1.3f+f.field.y*312.f,y*3.7f-t*4.9f);
    float curl=eddy(q*float2(.67f,.78f))-.5f;
    float detail=eddy(q*2.8f+curl*2.3f);
    float u=abs(f.field.z+curl*(.32f+1.22f*y));
    float body=1.f-u*1.37f-y+.82f*curl+.54f*(detail-.5f);
    float alpha=smoothstep(.01f,.46f,body)*(.79f-.40f*y)*f.field.x*smoothstep(0.f,.125f,y);
    alpha*=(1.f-smoothstep(.77f,1.f,abs(f.field.z)))*(1.f-smoothstep(.7f,1.f,y));
    float3 tint=mix(float3(.51,.022,.004),float3(1.23,.185,.009),smoothstep(.02f,.64f,body));
    tint=mix(tint,float3(1.82f,.91,.21),smoothstep(.61f,1.1f,body));
    return half4(half3(tint*alpha),half(alpha));
}
