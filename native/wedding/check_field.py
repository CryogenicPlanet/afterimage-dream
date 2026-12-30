"""Render the native fixture with wgpu-native. Run after wedding/build.sh --test --bench."""
from pathlib import Path
from struct import pack
import wgpu

root = Path(__file__).resolve().parent
data = (root.parent / ".scratch/points.bin").read_bytes()
assert len(data) > 0 and len(data) % 32 == 0
count = len(data) // 32
adapter = wgpu.gpu.request_adapter_sync()
device = adapter.request_device_sync()
shader = device.create_shader_module(code=(root / "Prism.wgsl").read_text())
width, height = 1024, 640
fmt = "rgba8unorm"
blend = dict(src_factor="one", dst_factor="one", operation="add")
pipeline = device.create_render_pipeline(
    layout="auto",
    vertex=dict(module=shader, entry_point="vertexMain", buffers=[
        dict(array_stride=16, step_mode="instance", attributes=[
            dict(format="float32x4", offset=0, shader_location=i)]) for i in range(2)]),
    fragment=dict(module=shader, entry_point="fragmentMain", targets=[
        dict(format=fmt, blend=dict(color=blend, alpha=blend))]))
# Perspective, right handed, camera at (0, 1.63, 7.5), infinite far.
f = 1.428
camera = pack("<20f", f*height/width,0,0,0, 0,f,0,0, 0,0,-1,-1,
              0,-1.63*f,7.45,7.5, width,height,f,0)
uniform = device.create_buffer_with_data(data=camera, usage=wgpu.BufferUsage.UNIFORM)
group = device.create_bind_group(layout=pipeline.get_bind_group_layout(0),
    entries=[dict(binding=0, resource=dict(buffer=uniform))])
points = device.create_buffer_with_data(data=data, usage=wgpu.BufferUsage.VERTEX)
size = (width,height,1)
texture = device.create_texture(size=size, format=fmt,
    usage=wgpu.TextureUsage.RENDER_ATTACHMENT | wgpu.TextureUsage.COPY_SRC)
encoder = device.create_command_encoder()
render = encoder.begin_render_pass(color_attachments=[
    dict(view=texture.create_view(), load_op="clear", store_op="store", clear_value=(0,0,0,0))])
render.set_pipeline(pipeline)
render.set_bind_group(0,group)
for i in range(2):
    render.set_vertex_buffer(i,points,i*16*count,16*count)
render.draw(6,count)
render.end()
device.queue.submit([encoder.finish()])
pixels = bytes(device.queue.read_texture(dict(texture=texture),dict(bytes_per_row=4*width),size))
lit = sum(max(pixels[i:i+3])>12 for i in range(0,len(pixels),4))
assert 1000 < lit < width * height * 0.9, lit
print(adapter.info["backend_type"], count, "points,", lit, "lit pixels")
