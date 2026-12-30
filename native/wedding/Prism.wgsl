// Six vertices per instance. Both input streams have a stride of 16 bytes.
struct Camera {
  viewProjection: mat4x4f,
  viewport: vec2f,
  projectionY: f32,
  time: f32,
}
@group(0) @binding(0) var<uniform> camera: Camera;
struct Beam {
  @builtin(position) clip: vec4f,
  @location(0) uv: vec2f,
  @location(1) color: vec3f,
  @location(2) glow: f32,
}
@vertex fn vertexMain(@builtin(vertex_index) id: u32,
    @location(0) position: vec4f, @location(1) tint: vec4f) -> Beam {
  let corners = array<vec2f,6>(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),
                              vec2f(-1,1),vec2f(1,-1),vec2f(1,1));
  var p = position;
  if tint.w < 0.0 {
    let a = camera.time * 0.24 + p.x * 3.7 + p.y;
    p += vec4f(sin(a),cos(a*1.4),0,0)*0.085;
  }
  let r = abs(tint.w);
  let clip = camera.viewProjection * p;
  let depth = max(clip.w,0.04);
  let px = r * camera.projectionY * camera.viewport.y * 0.5 / depth;
  let offset = corners[id] * clamp(px,1.0,480.0) * clip.w / camera.viewport;
  let color = tint.rgb * smoothstep(0.18,0.85,depth) * min(1.0,px*px);
  return Beam(clip + vec4f(offset,0,0),corners[id],color,step(0.19,r));
}
@fragment fn fragmentMain(f: Beam) -> @location(0) vec4f {
  let d = dot(f.uv,f.uv);
  let power = mix(1.0-smoothstep(0.04,1.0,d),exp(-6*d)*0.44+exp(-36*d)*0.56,f.glow);
  return vec4f(f.color*power,1);
}
