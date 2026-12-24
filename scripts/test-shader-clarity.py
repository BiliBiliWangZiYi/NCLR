"""Offscreen check of both Java pack output orientations. Python wgpu 0.33."""
import sys
from pathlib import Path
import wgpu as w

device = w.gpu.request_adapter_sync().request_device_sync()
code = (Path(sys.argv[1]) / "crates/horizon-client-render/src/gfx/pack_post.wgsl").read_text()
start = code.index("{", code.index("fn fs_copy("))
end = code.index("\n}", start) + 1
reference = code[:start+1] + "return textureSample(source, linear, v.uv);" + code[end:]
sampler = device.create_sampler(min_filter="linear", mag_filter="linear")


def texture(width, levels=1):
    return device.create_texture(mip_level_count=levels, size=(width, width // 2, 1), format="rgba8unorm",
        usage=w.TextureUsage.COPY_SRC | w.TextureUsage.COPY_DST |
              w.TextureUsage.TEXTURE_BINDING | w.TextureUsage.RENDER_ATTACHMENT)


def render(shader, vertex, width):
    module = device.create_shader_module(code=shader)
    pipeline = device.create_render_pipeline(layout="auto",
        vertex=dict(module=module, entry_point=vertex),
        fragment=dict(module=module, entry_point="fs_copy", targets=[dict(format="rgba8unorm")]))
    src, dst = texture(128), texture(width)
    # Sharp single-texel bars and an asymmetric green ramp to catch flips.
    pixels = bytes(c for y in range(64) for x in range(128)
                   for c in (255 * (x % 2), y * 4, 97, 255))
    device.queue.write_texture(dict(texture=src), pixels, dict(bytes_per_row=512), src.size)
    return draw_quad(pipeline, src, dst, sampler)


def draw_quad(pipeline, src, dst, filter_sampler):
    width = dst.size[0]
    group = device.create_bind_group(layout=pipeline.get_bind_group_layout(0),
        entries=[dict(binding=0, resource=src.create_view()), dict(binding=2, resource=filter_sampler)])
    enc = device.create_command_encoder()
    draw = enc.begin_render_pass(color_attachments=[dict(view=dst.create_view(),
        load_op="clear", store_op="store", clear_value=(0, 0, 0, 0))])
    draw.set_pipeline(pipeline)
    draw.set_bind_group(0, group)
    draw.draw(3)
    draw.end()
    device.queue.submit([enc.finish()])
    return bytes(device.queue.read_texture(dict(texture=dst), dict(bytes_per_row=width*4), dst.size))


def contrast(data, width):
    return sum(abs(v-127.5) for v in data[8:4*width-8:4]) / (width-4)


for vertex in ("vs_screen", "vs_uv"):
    for width in (64, 80, 96, 112, 128, 192, 256, 384):
        old, new = (render(shader, vertex, width) for shader in (reference, code))
        assert old[2::4] == new[2::4] and old[3::4] == new[3::4]
        assert (new[1] < new[-3]) == (vertex == "vs_screen")
        if 64 < width < 128:
            assert contrast(new, width) < contrast(old, width)
        elif width <= 128:
            assert old == new
        else:
            assert contrast(new, width) > contrast(old, width)
            print(vertex, width/128, round(contrast(old, width), 2), round(contrast(new, width), 2))

# Exercise the translated GLSL independently of the final blit. Match a
# magnified block atlas, with and without a linear magnification sampler.
src = (Path(sys.argv[1]) / "crates/horizon-shaders/src/translate/rewrite.rs").read_text()
helper = src.split('const TERRAIN_READ: &str = r#"', 1)[1].split('"#;', 1)[0]
vertex_module = device.create_shader_module(label="vertex", code="""#version 450
layout(location=0) out vec2 v;
void main() {
    v = vec2(float((gl_VertexIndex << 1) & 2), float(gl_VertexIndex & 2));
    gl_Position = vec4(v.x*2.0-1.0, 1.0-v.y*2.0, 0.0, 1.0);
}
""")


def terrain(read, mode, width, *, mag=None, af=1, levels=1):
    frag = device.create_shader_module(label="fragment", code="""#version 450
layout(set=0,binding=0) uniform texture2D atlas;
layout(set=0,binding=2) uniform sampler filt;
layout(location=0) in vec2 uv;
layout(location=0) out vec4 color;
""" + helper + "void main() { color = " + read + "; }")
    pipeline = device.create_render_pipeline(layout="auto",
        vertex=dict(module=vertex_module, entry_point="main"),
        fragment=dict(module=frag, entry_point="main", targets=[dict(format="rgba8unorm")]))
    src, dst = texture(128, levels), texture(width)
    pixels = bytes(c for y in range(64) for x in range(128)
                   for c in (255*(x%2), 255*(y%2), 97, 255))
    device.queue.write_texture(dict(texture=src), pixels, dict(bytes_per_row=512), src.size)
    for i in range(1, levels):
        x, y = 128 >> i, 64 >> i
        device.queue.write_texture(dict(texture=src, mip_level=i), bytes([128, 128, 97, 255]) * (x*y),
                                   dict(bytes_per_row=x*4), (x, y, 1))
    return draw_quad(pipeline, src, dst, device.create_sampler(
        mag_filter=mag or mode, min_filter=mode, mipmap_filter="linear", max_anisotropy=af))


for mode in ("linear", "nearest"):
    for width in (64, 128, 256):
        old, new = (terrain(read, mode, width) for read in
                    ("texture(sampler2D(atlas, filt), uv)", "hz_terrainRead(atlas, filt, uv)"))
        if width == 256 and mode == "linear":
            assert contrast(new, width) > contrast(old, width)
        else:
            assert old == new
        print("terrain", mode, width, "OK")


# Pan 1/8 texel each frame. Compare the previous one-pixel transition
# against the new coverage ramp using the actual magnification filter.
legacy = helper.replace("    span *= 1.0 + 0.6 * (1.0 - span);", "")
assert legacy != helper
helper += legacy.replace("hz_terrainRead", "previousRead").replace("hz_terrainSample", "previousSample")
for mode, af in (("nearest", 1), ("linear", 4)):
    for width in (64, 128, 192, 256, 384):
        original = terrain("texture(sampler2D(atlas, filt), uv)", "linear", width, af=af)
        active = terrain("hz_terrainRead(atlas, filt, uv)", "linear", width, mag="linear", af=af)
        if width <= 128:
            assert original == active
            continue
        baseline = terrain("texture(sampler2D(atlas, filt), uv)", "linear", width)
        assert contrast(active, width) > contrast(baseline, width)
        def sweep(fn, mag):
            frames = []
            for step in range(9):
                call = f"{fn}(atlas, filt, uv + vec2({step}.0/1024.0, 0.0))"
                image = terrain(call, "linear" if fn == "hz_terrainRead" else mode, width, mag=mag, af=af)
                frames.append(image[8:width*4-8:4])
            return max(abs(a-b) for x,y in zip(frames,frames[1:]) for a,b in zip(x,y))
        before = sweep("previousRead", mode)
        after = sweep("hz_terrainRead", "linear")
        print("pan", mode, width / 128, before, after)
        assert after < before


# Cross LOD zero along Y without moving X. Track only the X stripe channel.
rust = (Path(sys.argv[1]) / "crates/horizon-client-render/src/gfx/pack_post.rs").read_text()
desc = rust.split('label: Some("Terrain edge coverage"),')[1].split('..atlas_sampler_descriptor')[0]
for name in ("mag_filter", "min_filter"):
    assert f"{name}: wgpu::FilterMode::Linear" in desc
for extra in ("", ", 0.0", ", dFdx(coord), dFdy(coord)"):
    def jump(mode):
        frames = []
        for scale in (1.99, 2.01):
            coord = f"(uv * vec2(1.0, {scale}) + vec2(0.0015625, 0.0))"
            call = f"hz_terrainRead(atlas, filt, coord{extra})".replace("coord", coord)
            frames.append(terrain(call, mode, 256, mag="linear", levels=7)[8:1016:4])
        return max(abs(a-b) for a, b in zip(*frames))
    before, after = jump("nearest"), jump("linear")
    print("LOD crossing", extra, before, after)
    assert after <= 3


# Keep physical texel coverage constant when a pack biases the mip level.
assert "anisotropy_clamp: 2" in desc
for af in (1, 2, 4):
    jumps = []
    for bias in (0, -1, -2):
        frames = []
        for step in range(9):
            call = f"hz_terrainRead(atlas, filt, uv + vec2({step}.0/1024.0, 0.0), {bias}.0)"
            frames.append(terrain(call, "linear", 256, af=af, levels=7)[8:1016:4])
        jumps.append(max(abs(a-b) for x, y in zip(frames, frames[1:]) for a, b in zip(x, y)))
    print("bias pan", af, jumps)
    assert max(jumps) <= jumps[0] + 2 and jumps[0] < 64

# Only Y minifies. The mip chain averages the one-texel X stripes to grey.
slope = "hz_terrainRead(atlas, filt, uv * vec2(1.0, 3.0))"
scores = [contrast(terrain(slope, "linear", 256, af=af, levels=7), 256) for af in (1, 2)]
print("slope contrast", scores)
assert scores[1] > scores[0]
