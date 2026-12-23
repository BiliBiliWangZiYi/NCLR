"""Render the actual HUD shader offscreen. Requires Python wgpu 0.33."""
import sys, struct
from pathlib import Path
import wgpu as w
device=w.gpu.request_adapter_sync().request_device_sync()
shader=device.create_shader_module(code=Path(sys.argv[1]).read_text(encoding='utf8'))
attrs=[dict(format=fmt,offset=off,shader_location=i) for i,(fmt,off) in enumerate([
    ('float32x2',0),('float32x2',8),('unorm8x4',16),('float32',20),('float32x2',24),('uint32',32)])]
pipeline=device.create_render_pipeline(layout='auto',
    vertex=dict(module=shader,entry_point='vs_main',buffers=[dict(array_stride=40,attributes=attrs)]),
    fragment=dict(module=shader,entry_point='fs_main',targets=[dict(format='rgba8unorm')]))
size=(128,32,1)
def texture(sz):
    return device.create_texture(size=sz,format='rgba8unorm',usage=w.TextureUsage.TEXTURE_BINDING|w.TextureUsage.COPY_SRC|w.TextureUsage.COPY_DST|w.TextureUsage.RENDER_ATTACHMENT)
target=texture(size)
src=texture(size)
atlas=texture((1,1,1)).create_view()
sampler=device.create_sampler(mag_filter='linear',min_filter='linear')
uniform=device.create_buffer_with_data(data=struct.pack('16f',128,32,1,0,*([0]*12)),usage=w.BufferUsage.UNIFORM)
group=device.create_bind_group(layout=pipeline.get_bind_group_layout(0),
    entries=[dict(binding=i,resource=res) for i,res in enumerate([dict(buffer=uniform),atlas,sampler,atlas,sampler,sampler,atlas,src.create_view()])])
def render(kind,color):
    device.queue.write_texture(dict(texture=src),bytes(color)*4096,dict(bytes_per_row=512),size)
    data=b''.join(struct.pack('4fI3fII',x,y,-64,kind + 8*7 + 256*9,0xffffffff,0,x-64,y-16,128|(32<<16),0)
        for x,y in [(0,0),(128,0),(128,32),(0,0),(128,32),(0,32)])
    v=device.create_buffer_with_data(data=data,usage=w.BufferUsage.VERTEX)
    encoder=device.create_command_encoder()
    p=encoder.begin_render_pass(color_attachments=[dict(view=target.create_view(),load_op='clear',store_op='store',clear_value=(0,0,0,0))])
    p.set_pipeline(pipeline)
    p.set_bind_group(0,group)
    p.set_vertex_buffer(0,v)
    p.draw(6)
    p.end()
    device.queue.submit([encoder.finish()])
    data=bytes(device.queue.read_texture(dict(texture=target),dict(bytes_per_row=512),size))
    assert data[3]==0
    return data[8448:8452]
blue=(30,80,166,255)
plain=render(0,blue)
assert plain[3]>200 and plain[2]>plain[0]
assert render(0,(180,50,20,255))[0]>plain[0]
assert render(1,blue)[1]>plain[1]>render(2,blue)[1]
assert render(5,blue)[3]==0
print('GPU pass: corner, background, focus, disabled, selection')
