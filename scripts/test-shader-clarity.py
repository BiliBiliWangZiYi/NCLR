"""Offscreen check of both Java pack output orientations. Python wgpu 0.33."""
import ast
import math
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
    for width in (64, 80, 96, 112, 128, 130, 132, 144, 192, 256, 384):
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


def terrain(read, mode, width, *, mag=None, af=1, levels=1, atlas_data=None, functions=None):
    frag = device.create_shader_module(label="fragment", code="""#version 450
layout(set=0,binding=0) uniform texture2D atlas;
layout(set=0,binding=2) uniform sampler filt;
layout(location=0) in vec2 uv;
layout(location=0) out vec4 color;
""" + (functions or helper) + "void main() { color = " + read + "; }")
    pipeline = device.create_render_pipeline(layout="auto",
        vertex=dict(module=vertex_module, entry_point="main"),
        fragment=dict(module=frag, entry_point="main", targets=[dict(format="rgba8unorm")]))
    src, dst = texture(128, levels), texture(width)
    pixels = atlas_data or bytes(c for y in range(64) for x in range(128)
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

# Pan along the *compressed* axis. Measure the full temporal excursion
# of a fixed screen sample, not just differences between adjacent frames.
for factor in (3, 4, 6, 8):
    excursions = []
    for bias in (0, -1, -2):
        values = []
        for step in range(17):
            coord = (f"(uv - vec2(0.5)) * vec2(1.0, {factor}.0)"
                     f" + vec2(0.5, 0.5 + {step}.0/512.0)")
            call = f"hz_terrainRead(atlas, filt, {coord}, {bias}.0)"
            image = terrain(call, "linear", 256, af=2, levels=7)
            values.append(image[64*1024+513])
        excursions.append(max(values) - min(values))
    print("compressed Y", factor, excursions)
    assert max(excursions) <= excursions[0] + 2

# Reuse the fixture's sampler slot for the actual engine FXAA entry points.
fx = (Path(sys.argv[1]) / "crates/horizon-client-render/src/world_post.wgsl").read_text()
fx = fx.split("// Contrast-adaptive sharpening")[0].replace("@binding(1) var world_sampler",
                                                           "@binding(2) var world_sampler")
module = device.create_shader_module(code=fx)
src = texture(128)
pixels = bytes(c for y in range(64) for x in range(128)
               for c in [255*((x + 2*y)//3 % 2)]*3 + [255])
device.queue.write_texture(dict(texture=src), pixels, dict(bytes_per_row=512), src.size)


def fxaa(entry, width):
    pipeline = device.create_render_pipeline(layout="auto",
        vertex=dict(module=module, entry_point="vs_post"),
        fragment=dict(module=module, entry_point=entry, targets=[dict(format="rgba8unorm")]))
    image = draw_quad(pipeline, src, texture(width), sampler)
    assert image[3::4] == bytes([255]) * (width * width // 2)
    return image


old, new = (contrast(fxaa(entry, 128)[512*30:], 128) for entry in ("fs_fxaa", "fs_pack_fxaa"))
print("FXAA diagonal contrast", old, new)
assert old < new < 127.5
# At 80%, below the FXAA cutoff, reconstruction must agree with the ordinary pack output.
copy_module = device.create_shader_module(code=code)
pipeline = device.create_render_pipeline(layout="auto",
    vertex=dict(module=copy_module, entry_point="vs_screen"),
    fragment=dict(module=copy_module, entry_point="fs_copy", targets=[dict(format="rgba8unorm")]))
plain = draw_quad(pipeline, src, texture(160), sampler)
faded = fxaa("fs_pack_fxaa", 160)
assert max(abs(a-b) for a,b in zip(plain, faded)) <= 2


# Synthetic LabPBR page: only the first 16x16 tile is resident. Implicit
# near reads and explicit LOD must remain exact. Never blend material IDs.
source = (Path(sys.argv[1]) / "crates/horizon-shaders/src/translate/rewrite.rs").read_text()
paged = source.split('const PAGED_READ: &str = ', 1)[1].split('";', 1)[0]
def raw_glsl(name):
    return source.split(f'const {name}: &str = r#"', 1)[1].split('"#;', 1)[0]


material = ast.literal_eval(paged + '"') + raw_glsl("PAGED_ADDRESS") + raw_glsl("TERRAIN_MATERIAL")
ordinary = raw_glsl("ATLAS_ADDRESS") + raw_glsl("TERRAIN_MATERIAL")
page = bytearray(128*64*4)
page[:12] = bytes([32, 0, 16, 0, 11, 22, 33, 44, 1, 0, 0, 0])
for y in range(16, 32):
    for x in range(16):
        pos = (128*y + x)*4
        page[pos:pos+4] = bytes([255*(x%2), 7 if x < 8 else 10+x, 45+x, 80+y])


def material_read(fn, scale):
    coord = f"(uv * vec2({scale}.0, 1.0))"
    call = f"{fn}(atlas, filt, {coord})"
    return terrain(call, "nearest", 128, atlas_data=page, functions=material)


for fn in ("hz_terrainNormal", "hz_terrainSpecular"):
    assert material_read(fn, 1) == material_read("hz_pagedRead", 1)
    far = material_read(fn, 8)
    exact = material_read("hz_pagedRead", 8)
    assert all(126 <= r <= 129 for r in far[:16:4])
    assert far[2::4] == exact[2::4] and far[3::4] == exact[3::4]
    assert far[32:64] == bytes([11, 22, 33, 44])*8
    if fn == "hz_terrainSpecular":
        assert far[16:32] == exact[16:32]
print("LabPBR page, fallback and material channels OK")


# Keep the sampled texel fixed while crossing the X/Y footprint boundary.
def material_centre(fn, sx, sy, x=2.5):
    coord = (f"(uv - vec2(64.5/128.0, 32.5/64.0)) * vec2({sx}, {sy}) * 4.0"
             f" + vec2({x}/32.0, 2.5/16.0)")
    image = terrain(f"{fn}(atlas, filt, {coord})", "nearest", 128,
                    atlas_data=page, functions=material)
    offset = (32*128+64)*4
    return image[offset:offset+4]


for fn in ("hz_terrainNormal", "hz_terrainSpecular"):
    samples = [material_centre(fn, 2.0, y) for y in (1.999, 2.0, 2.001)]
    print("PBR axis", fn, [p[0] for p in samples])
    assert all(abs(a-b) <= 1 for a, b in zip(samples[0], samples[-1]))
    assert 126 <= samples[1][0] <= 129

# A two-texel-wide stripe survives a single pair. Check the wider grazing filter.
for y in range(16, 32):
    for x in range(16):
        page[(128*y+x)*4] = 255*((x//2) % 2)
wide = [material_centre("hz_terrainSpecular", 4.0, 0.5, x+0.5)[0] for x in range(8)]
print("wide PBR", wide)
assert all(126 <= v <= 129 for v in wide)

# Preserve the original sheared UV cases as regression tests.
for degrees in (0, 30, 45, 60):
    c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    for major in (1.25, 1.5, 2.0):
        transform = f"mat2({c},{-s*major*2},{s},{c*major*2})"
        values = []
        for bias in (0, -2):
            row = []
            for step in range(9):
                coord = (f"{transform} * (uv-vec2(128.5/256.0,64.5/128.0))"
                         f" + vec2(0.5, 0.5+{step}.0/256.0)")
                call = f"hz_terrainRead(atlas, filt, {coord}, {bias}.0)"
                row.append(terrain(call, "linear", 256, af=2, levels=7)[64*1024+513])
            values.append(row)
        print("sheared", degrees, major, [max(r)-min(r) for r in values])
        assert max(abs(a-b) for a,b in zip(*values)) <= 2

# Below the cutoff, pack FXAA must agree with the regular copy.
for width in (152, 158):
    plain = draw_quad(pipeline, src, texture(width), sampler)
    faded = fxaa("fs_pack_fxaa", width)
    assert max(abs(a-b) for a,b in zip(plain, faded)) <= 2


# Identical 16x16 ramps in a regular atlas and the first resident page.
# Move one texel per frame across the old 4-texel boundaries.
for is_paged in (False, True):
    functions = material if is_paged else ordinary
    data = bytearray(page) if is_paged else bytearray([255] * (128*64*4))
    offset = 16 if is_paged else 0
    for y in range(16):
        for x in range(16):
            at = ((offset+y)*128+x)*4
            data[at:at+4] = bytes([16*x, 7, 23+x, 201])
    size = "vec2(32.0,16.0)" if is_paged else "vec2(128.0,64.0)"

    def tap(fn, x, scale):
        coord = (f"((uv-vec2(64.5/128.0,32.5/64.0))*vec2({scale}*128.0,32.0)"
                 f"+vec2({x+0.5},2.5))/{size}")
        image = terrain(f"{fn}(atlas, filt, {coord})", "nearest", 128,
                        atlas_data=data, functions=functions)
        return image[16640:16644]

    for fn in ("hz_terrainNormal", "hz_terrainSpecular"):
        ramp = [tap(fn, x, 4.0) for x in range(16)]
        assert all(v[1:] == bytes([7, 23+x, 201]) for x,v in enumerate(ramp))
        assert max(abs(a[0]-b[0]) for a,b in zip(ramp,ramp[1:])) <= 17
        assert tap(fn, 7, 0.5) == bytes([112, 7, 30, 201])
        print("PBR ramp", is_paged, fn, [v[0] for v in ramp])
    if is_paged:
        # Force the constant-page flag to verify the single-read path.
        data[11] = 254
        assert tap("hz_terrainNormal", 5, 4.0)[0] == 80

# Pan the full-screen UV by 1/8 texel and bound the maximum edge jump.
for width, limit in ((130, 35), (132, 35), (144, 39), (152, 42)):
    frames = []
    for step in range(9):
        shader = code.replace("1.0), uv);", f"1.0), uv + vec2({step}.0/1024.0, 0.0));")
        assert shader != code
        frames.append(render(shader, "vs_screen", width)[8:4*width-8:4])
    peak = max(abs(a-b) for f,g in zip(frames,frames[1:]) for a,b in zip(f,g))
    print("scaled pan", width, peak)
    assert 0 < peak <= limit


# In pixel coordinates the UV transform is Dsrc * M * inverse(Ddst).
# Compensate for the 2:1 aspect ratio on both sides of the rotation.
for degrees in (30, 45, 60):
    c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    for major in (1.25, 1.5, 2.0):
        transform = f"mat2({c},{-s*major*4},{s*0.5},{c*major*2})"
        rows = []
        for bias in (0, -2):
            row = []
            for step in range(9):
                coord = (f"{transform} * (uv-vec2(128.5/256.0,64.5/128.0))"
                         f" + vec2(0.5, 0.5+{step}.0/256.0)")
                call = f"hz_terrainRead(atlas, filt, {coord}, {bias}.0)"
                image = terrain(call, "linear", 256, af=2, levels=7)
                row.append(image[64*1024+513])
            rows.append(row)
        print("rotated", degrees, major, [max(r)-min(r) for r in rows])
        assert max(abs(a-b) for a,b in zip(*rows)) <= 2
