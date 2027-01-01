// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The original's shaders, translated to WGSL by tools/glsl2wgsl.py. Don't edit.
pub const BLUR_FRAG: &str = r#"struct BlurParams {
    Step: vec2<f32>,
}

struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(1)
var Source_t: texture_2d<f32>;
@group(1) @binding(2)
var Source_s: sampler;
@group(0) @binding(0)
var<uniform> global: BlurParams;
var<private> uv_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn decodeHdr(encoded: vec3<f32>) -> vec3<f32> {
    var encoded_1: vec3<f32>;

    encoded_1 = encoded;
    let _e8 = encoded_1;
    return (pow(_e8, vec3(2.2f)) * 2f);
}

fn encodeHdr(linear: vec3<f32>) -> vec3<f32> {
    var linear_1: vec3<f32>;

    linear_1 = linear;
    let _e8 = linear_1;
    return pow(clamp((_e8 * 0.5f), vec3(0f), vec3(1f)), vec3(0.45454544f));
}

fn main_1() {
    var c: vec3<f32>;

    let _e6 = uv_1;
    let _e7 = textureSample(Source_t, Source_s, _e6);
    let _e9 = decodeHdr(_e7.xyz);
    c = (_e9 * 0.22702703f);
    let _e13 = c;
    let _e14 = uv_1;
    let _e15 = global.Step;
    let _e19 = textureSample(Source_t, Source_s, (_e14 + (_e15 * 1.3846154f)));
    let _e21 = decodeHdr(_e19.xyz);
    c = (_e13 + (_e21 * 0.31621623f));
    let _e25 = c;
    let _e26 = uv_1;
    let _e27 = global.Step;
    let _e31 = textureSample(Source_t, Source_s, (_e26 - (_e27 * 1.3846154f)));
    let _e33 = decodeHdr(_e31.xyz);
    c = (_e25 + (_e33 * 0.31621623f));
    let _e37 = c;
    let _e38 = uv_1;
    let _e39 = global.Step;
    let _e43 = textureSample(Source_t, Source_s, (_e38 + (_e39 * 3.2307692f)));
    let _e45 = decodeHdr(_e43.xyz);
    c = (_e37 + (_e45 * 0.07027027f));
    let _e49 = c;
    let _e50 = uv_1;
    let _e51 = global.Step;
    let _e55 = textureSample(Source_t, Source_s, (_e50 - (_e51 * 3.2307692f)));
    let _e57 = decodeHdr(_e55.xyz);
    c = (_e49 + (_e57 * 0.07027027f));
    let _e61 = c;
    let _e62 = encodeHdr(_e61);
    fragColor = vec4<f32>(_e62.x, _e62.y, _e62.z, 1f);
    return;
}

@fragment
fn main(@location(0) uv: vec2<f32>) -> FragmentOutput {
    uv_1 = uv;
    main_1();
    let _e13 = fragColor;
    return FragmentOutput(_e13);
}
"#;
pub const BRIGHT_FRAG: &str = r#"struct BrightParams {
    Threshold: f32,
}

struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(1)
var Source_t: texture_2d<f32>;
@group(1) @binding(2)
var Source_s: sampler;
@group(0) @binding(0)
var<uniform> global: BrightParams;
var<private> uv_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn decodeHdr(encoded: vec3<f32>) -> vec3<f32> {
    var encoded_1: vec3<f32>;

    encoded_1 = encoded;
    let _e8 = encoded_1;
    return (pow(_e8, vec3(2.2f)) * 2f);
}

fn encodeHdr(linear: vec3<f32>) -> vec3<f32> {
    var linear_1: vec3<f32>;

    linear_1 = linear;
    let _e8 = linear_1;
    return pow(clamp((_e8 * 0.5f), vec3(0f), vec3(1f)), vec3(0.45454544f));
}

fn main_1() {
    var texel: vec2<f32>;
    var c: vec3<f32>;
    var peak: f32;
    var local: f32;
    var keep: f32;

    let _e8 = textureDimensions(Source_t, 0i);
    texel = (vec2(1f) / vec2<f32>(vec2<i32>(_e8)));
    let _e14 = uv_1;
    let _e15 = texel;
    let _e23 = textureSample(Source_t, Source_s, (_e14 + (_e15 * vec2<f32>(-0.5f, -0.5f))));
    let _e25 = decodeHdr(_e23.xyz);
    let _e26 = uv_1;
    let _e27 = texel;
    let _e34 = textureSample(Source_t, Source_s, (_e26 + (_e27 * vec2<f32>(0.5f, -0.5f))));
    let _e36 = decodeHdr(_e34.xyz);
    let _e38 = uv_1;
    let _e39 = texel;
    let _e46 = textureSample(Source_t, Source_s, (_e38 + (_e39 * vec2<f32>(-0.5f, 0.5f))));
    let _e48 = decodeHdr(_e46.xyz);
    let _e50 = uv_1;
    let _e51 = texel;
    let _e57 = textureSample(Source_t, Source_s, (_e50 + (_e51 * vec2<f32>(0.5f, 0.5f))));
    let _e59 = decodeHdr(_e57.xyz);
    c = (((_e25 + _e36) + _e48) + _e59);
    let _e62 = c;
    c = (_e62 * 0.25f);
    let _e65 = c;
    let _e67 = c;
    let _e69 = c;
    peak = max(_e65.x, max(_e67.y, _e69.z));
    let _e74 = global.Threshold;
    if (_e74 <= 0f) {
        local = 1f;
    } else {
        let _e78 = global.Threshold;
        let _e79 = global.Threshold;
        let _e82 = peak;
        local = smoothstep(_e78, (_e79 + 0.6f), _e82);
    }
    let _e85 = local;
    keep = _e85;
    let _e87 = c;
    let _e88 = keep;
    let _e90 = encodeHdr((_e87 * _e88));
    fragColor = vec4<f32>(_e90.x, _e90.y, _e90.z, 1f);
    return;
}

@fragment
fn main(@location(0) uv: vec2<f32>) -> FragmentOutput {
    uv_1 = uv;
    main_1();
    let _e13 = fragColor;
    return FragmentOutput(_e13);
}
"#;
pub const COLORED_FRAG: &str = r#"struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

var<private> vertexColor_1: vec4<f32>;
var<private> fragColor: vec4<f32>;

fn main_1() {
    let _e2 = vertexColor_1;
    fragColor = _e2;
    return;
}

@fragment
fn main(@location(0) vertexColor: vec4<f32>) -> FragmentOutput {
    vertexColor_1 = vertexColor;
    main_1();
    let _e7 = fragColor;
    return FragmentOutput(_e7);
}
"#;
pub const COLORED_VERT: &str = r#"struct ColoredParams {
    Mvp: mat4x4<f32>,
}

struct VertexOutput {
    @location(0) vertexColor: vec4<f32>,
    @builtin(position) gl_Position: vec4<f32>,
}

var<private> Position_1: vec3<f32>;
var<private> Color_1: vec4<f32>;
@group(0) @binding(0)
var<uniform> global: ColoredParams;
var<private> vertexColor: vec4<f32>;
var<private> gl_Position: vec4<f32>;

fn main_1() {
    let _e6 = global.Mvp;
    let _e7 = Position_1;
    gl_Position = (_e6 * vec4<f32>(_e7.x, _e7.y, _e7.z, 1f));
    let _e14 = Color_1;
    vertexColor = _e14;
    let _e16 = gl_Position;
    gl_Position.y = -(_e16.y);
    return;
}

@vertex
fn main(@location(0) Position: vec3<f32>, @location(1) Color: vec4<f32>) -> VertexOutput {
    Position_1 = Position;
    Color_1 = Color;
    main_1();
    let _e13 = vertexColor;
    let _e15 = gl_Position;
    return VertexOutput(_e13, _e15);
}
"#;
pub const COMPOSITE_FRAG: &str = r#"struct CompositeParams {
    InvViewProj: mat4x4<f32>,
    ShadowMat: mat4x4<f32>,
    CameraPos: vec3<f32>,
    MoonDir: vec3<f32>,
    MoonColor: vec3<f32>,
    RoomMin: vec3<f32>,
    RoomMax: vec3<f32>,
    FxTime: f32,
    Focus: f32,
    Exposure: f32,
    ShaftStrength: f32,
    HazeColor: vec3<f32>,
    HazeRange: vec2<f32>,
    HazeStrength: f32,
    BloomStrength: f32,
    Vignette: f32,
}

struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(1)
var SceneColor_t: texture_2d<f32>;
@group(1) @binding(2)
var SceneColor_s: sampler;
@group(1) @binding(3)
var SceneDepth_t: texture_2d<f32>;
@group(1) @binding(4)
var SceneDepth_s: sampler;
@group(1) @binding(5)
var ShadowMap_t: texture_2d<f32>;
@group(1) @binding(6)
var ShadowMap_s: sampler;
@group(1) @binding(7)
var BloomNear_t: texture_2d<f32>;
@group(1) @binding(8)
var BloomNear_s: sampler;
@group(1) @binding(9)
var BloomFar_t: texture_2d<f32>;
@group(1) @binding(10)
var BloomFar_s: sampler;
@group(0) @binding(0)
var<uniform> global: CompositeParams;
var<private> uv_1: vec2<f32>;
var<private> fragColor: vec4<f32>;
var<private> gl_FragCoord_1: vec4<f32>;

fn forward_depth(clip: vec4<f32>) -> f32 {
    var clip_1: vec4<f32>;

    clip_1 = clip;
    let _e13 = clip_1;
    let _e15 = clip_1;
    return (1f - (_e13.z / _e15.w));
}

fn forward_stored(stored: f32) -> f32 {
    var stored_1: f32;

    stored_1 = stored;
    let _e13 = stored_1;
    return (1f - _e13);
}

fn decodeHdr(encoded: vec3<f32>) -> vec3<f32> {
    var encoded_1: vec3<f32>;

    encoded_1 = encoded;
    let _e46 = encoded_1;
    return (pow(_e46, vec3(2.2f)) * 2f);
}

fn noise(p: vec2<f32>) -> f32 {
    var p_1: vec2<f32>;

    p_1 = p;
    let _e47 = p_1;
    return fract((52.982918f * fract(dot(_e47, vec2<f32>(0.06711056f, 0.00583715f)))));
}

fn boxHit(origin: vec3<f32>, dir: vec3<f32>) -> vec2<f32> {
    var origin_1: vec3<f32>;
    var dir_1: vec3<f32>;
    var inv: vec3<f32>;
    var t0_: vec3<f32>;
    var t1_: vec3<f32>;
    var tMin: vec3<f32>;
    var tMax: vec3<f32>;

    origin_1 = origin;
    dir_1 = dir;
    let _e49 = dir_1;
    inv = (vec3(1f) / _e49);
    let _e53 = global.RoomMin;
    let _e54 = origin_1;
    let _e56 = inv;
    t0_ = ((_e53 - _e54) * _e56);
    let _e59 = global.RoomMax;
    let _e60 = origin_1;
    let _e62 = inv;
    t1_ = ((_e59 - _e60) * _e62);
    let _e65 = t0_;
    let _e66 = t1_;
    tMin = min(_e65, _e66);
    let _e69 = t0_;
    let _e70 = t1_;
    tMax = max(_e69, _e70);
    let _e73 = tMin;
    let _e75 = tMin;
    let _e78 = tMin;
    let _e81 = tMax;
    let _e83 = tMax;
    let _e86 = tMax;
    return vec2<f32>(max(max(_e73.x, _e75.y), _e78.z), min(min(_e81.x, _e83.y), _e86.z));
}

fn moonlitFog(rayDir: vec3<f32>, rayLength: f32) -> f32 {
    var rayDir_1: vec3<f32>;
    var rayLength_1: f32;
    var hit: vec2<f32>;
    var start: f32;
    var end: f32;
    var STEPS: i32 = 20i;
    var stepLength: f32;
    var jitter: f32;
    var lit: f32 = 0f;
    var i: i32 = 0i;
    var p_2: vec3<f32>;
    var clip_2: vec4<f32>;
    var s: vec3<f32>;
    var local: f32;
    var g: f32 = 0.55f;
    var mu: f32;
    var phase: f32;

    rayDir_1 = rayDir;
    rayLength_1 = rayLength;
    let _e48 = global.CameraPos;
    let _e49 = rayDir_1;
    let _e50 = boxHit(_e48, _e49);
    hit = _e50;
    let _e52 = hit;
    start = max(_e52.x, 0f);
    let _e57 = hit;
    let _e59 = rayLength_1;
    end = min(_e57.y, _e59);
    let _e62 = end;
    let _e63 = start;
    if (_e62 <= _e63) {
        {
            return 0f;
        }
    }
    let _e68 = end;
    let _e69 = start;
    let _e71 = STEPS;
    stepLength = ((_e68 - _e69) / f32(_e71));
    let _e76 = gl_FragCoord_1;
    let _e78 = global.FxTime;
    let _e83 = noise((_e76.xy + vec2((_e78 * 37f))));
    jitter = _e83;
    loop {
        let _e89 = i;
        let _e90 = STEPS;
        if !((_e89 < _e90)) {
            break;
        }
        {
            let _e96 = global.CameraPos;
            let _e97 = rayDir_1;
            let _e98 = start;
            let _e99 = i;
            let _e101 = jitter;
            let _e103 = stepLength;
            p_2 = (_e96 + (_e97 * (_e98 + ((f32(_e99) + _e101) * _e103))));
            let _e109 = global.ShadowMat;
            let _e110 = p_2;
            clip_2 = (_e109 * vec4<f32>(_e110.x, _e110.y, _e110.z, 1f));
            let _e118 = clip_2;
            let _e120 = clip_2;
            let _e128 = (((_e118.xy / vec2(_e120.w)) * 0.5f) + vec2(0.5f));
            let _e129 = clip_2;
            let _e130 = forward_depth(_e129);
            s = vec3<f32>(_e128.x, _e128.y, _e130);
            let _e135 = lit;
            let _e136 = s;
            let _e140 = s;
            let _e142 = textureSample(ShadowMap_t, ShadowMap_s, _e140.xy);
            let _e144 = forward_stored(_e142.x);
            if ((_e136.z - 0.0015f) <= _e144) {
                local = 1f;
            } else {
                local = 0f;
            }
            let _e149 = local;
            lit = (_e135 + _e149);
        }
        continuing {
            let _e93 = i;
            i = (_e93 + 1i);
        }
    }
    let _e153 = rayDir_1;
    let _e154 = global.MoonDir;
    mu = dot(_e153, _e154);
    let _e158 = g;
    let _e159 = g;
    let _e163 = g;
    let _e164 = g;
    let _e168 = g;
    let _e170 = mu;
    phase = ((1f - (_e158 * _e159)) / pow(((1f + (_e163 * _e164)) - ((2f * _e168) * _e170)), 1.5f));
    let _e177 = lit;
    let _e178 = stepLength;
    let _e182 = phase;
    return ((_e177 * _e178) * (0.018f + (0.014f * _e182)));
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    var x_1: vec3<f32>;

    x_1 = x;
    let _e47 = x_1;
    let _e49 = x_1;
    let _e55 = x_1;
    let _e57 = x_1;
    return clamp(((_e47 * ((2.51f * _e49) + vec3(0.03f))) / ((_e55 * ((2.43f * _e57) + vec3(0.59f))) + vec3(0.14f))), vec3(0f), vec3(1f));
}

fn main_1() {
    var color: vec3<f32>;
    var depth: f32;
    var world: vec4<f32>;
    var ray: vec3<f32>;
    var rayLength_2: f32;
    var look: f32;
    var bloom: vec3<f32>;
    var graded: vec3<f32>;
    var luma: f32;
    var q: vec2<f32>;
    var plain: vec3<f32>;
    var result: vec3<f32>;

    let _e45 = uv_1;
    let _e46 = textureSample(SceneColor_t, SceneColor_s, _e45);
    let _e48 = decodeHdr(_e46.xyz);
    color = _e48;
    let _e50 = uv_1;
    let _e51 = textureSample(SceneDepth_t, SceneDepth_s, _e50);
    let _e53 = forward_stored(_e51.x);
    depth = _e53;
    let _e55 = global.InvViewProj;
    let _e56 = uv_1;
    let _e61 = ((_e56 * 2f) - vec2(1f));
    let _e62 = depth;
    world = (_e55 * vec4<f32>(_e61.x, _e61.y, ((_e62 * 2f) - 1f), 1f));
    let _e73 = world;
    let _e74 = world;
    world = (_e73 / vec4(_e74.w));
    let _e78 = world;
    let _e80 = global.CameraPos;
    ray = (_e78.xyz - _e80);
    let _e83 = ray;
    rayLength_2 = length(_e83);
    let _e87 = global.Focus;
    look = (1f - _e87);
    let _e90 = global.ShaftStrength;
    let _e93 = global.MoonColor;
    let _e94 = global.MoonColor;
    if ((_e90 > 0f) && (dot(_e93, _e94) > 0f)) {
        {
            let _e99 = color;
            let _e100 = global.MoonColor;
            let _e101 = ray;
            let _e102 = rayLength_2;
            let _e105 = rayLength_2;
            let _e108 = moonlitFog((_e101 / vec3(_e102)), min(_e105, 40f));
            let _e110 = look;
            let _e112 = global.ShaftStrength;
            color = (_e99 + (((_e100 * _e108) * _e110) * _e112));
        }
    }
    let _e115 = global.HazeRange;
    let _e119 = depth;
    if ((_e115.y > 0f) && (_e119 < 1f)) {
        {
            let _e123 = color;
            let _e124 = global.HazeColor;
            let _e125 = global.HazeRange;
            let _e127 = global.HazeRange;
            let _e129 = rayLength_2;
            let _e131 = global.HazeStrength;
            color = mix(_e123, _e124, vec3((smoothstep(_e125.x, _e127.y, _e129) * _e131)));
        }
    }
    let _e135 = uv_1;
    let _e136 = textureSample(BloomNear_t, BloomNear_s, _e135);
    let _e138 = decodeHdr(_e136.xyz);
    let _e141 = uv_1;
    let _e142 = textureSample(BloomFar_t, BloomFar_s, _e141);
    let _e144 = decodeHdr(_e142.xyz);
    bloom = ((_e138 * 0.55f) + (_e144 * 0.85f));
    let _e149 = color;
    let _e150 = bloom;
    let _e153 = look;
    let _e156 = global.BloomStrength;
    color = (_e149 + ((_e150 * mix(0.12f, 0.75f, _e153)) * _e156));
    let _e159 = color;
    let _e160 = global.Exposure;
    let _e162 = aces((_e159 * _e160));
    graded = _e162;
    let _e164 = graded;
    graded = pow(_e164, vec3(0.45454544f));
    let _e170 = graded;
    luma = dot(_e170, vec3<f32>(0.2126f, 0.7152f, 0.0722f));
    let _e177 = luma;
    let _e179 = graded;
    graded = mix(vec3(_e177), _e179, vec3(1.12f));
    let _e183 = graded;
    let _e194 = luma;
    graded = (_e183 * mix(vec3<f32>(0.96f, 0.98f, 1.05f), vec3<f32>(1.03f, 1f, 0.95f), vec3(smoothstep(0.1f, 0.8f, _e194))));
    let _e199 = uv_1;
    q = (_e199 - vec2(0.5f));
    let _e204 = graded;
    let _e206 = q;
    let _e207 = q;
    let _e209 = global.Vignette;
    graded = (_e204 * (1f - (dot(_e206, _e207) * _e209)));
    let _e213 = color;
    plain = pow(clamp(_e213, vec3(0f), vec3(1f)), vec3(0.45454544f));
    let _e225 = graded;
    let _e226 = plain;
    let _e227 = global.Focus;
    result = mix(_e225, _e226, vec3((_e227 * 0.92f)));
    let _e233 = result;
    let _e234 = gl_FragCoord_1;
    let _e236 = noise(_e234.xy);
    result = (_e233 + vec3(((_e236 - 0.5f) / 255f)));
    let _e243 = result;
    fragColor = vec4<f32>(_e243.x, _e243.y, _e243.z, 1f);
    return;
}

@fragment
fn main(@location(0) uv: vec2<f32>, @builtin(position) gl_FragCoord: vec4<f32>) -> FragmentOutput {
    uv_1 = uv;
    gl_FragCoord_1 = gl_FragCoord;
    main_1();
    let _e61 = fragColor;
    return FragmentOutput(_e61);
}
"#;
pub const COPY_FRAG: &str = r#"struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(0)
var Source_t: texture_2d<f32>;
@group(1) @binding(1)
var Source_s: sampler;
var<private> uv_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn main_1() {
    let _e4 = uv_1;
    let _e5 = textureSample(Source_t, Source_s, _e4);
    fragColor = _e5;
    return;
}

@fragment
fn main(@location(0) uv: vec2<f32>) -> FragmentOutput {
    uv_1 = uv;
    main_1();
    let _e11 = fragColor;
    return FragmentOutput(_e11);
}
"#;
pub const DIM_FRAG: &str = r#"struct DimParams {
    Amount: f32,
}

struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(0) @binding(0)
var<uniform> global: DimParams;
var<private> fragColor: vec4<f32>;

fn main_1() {
    let _e6 = global.Amount;
    fragColor = vec4<f32>(0f, 0f, 0f, _e6);
    return;
}

@fragment
fn main() -> FragmentOutput {
    main_1();
    let _e5 = fragColor;
    return FragmentOutput(_e5);
}
"#;
pub const FULLSCREEN_VERT: &str = r#"struct VertexOutput {
    @location(0) uv: vec2<f32>,
    @builtin(position) gl_Position: vec4<f32>,
}

var<private> uv: vec2<f32>;
var<private> gl_VertexIndex_1: u32;
var<private> gl_Position: vec4<f32>;

fn main_1() {
    var corner: vec2<f32>;

    let _e2 = gl_VertexIndex_1;
    let _e9 = gl_VertexIndex_1;
    corner = vec2<f32>(f32(((_e2 << 1u) & 2u)), f32((_e9 & 2u)));
    let _e18 = corner;
    let _e23 = ((_e18 * 2f) - vec2(1f));
    gl_Position = vec4<f32>(_e23.x, _e23.y, 0f, 1f);
    let _e29 = corner;
    uv = _e29;
    let _e31 = gl_Position;
    gl_Position.y = -(_e31.y);
    return;
}

@vertex
fn main(@builtin(vertex_index) gl_VertexIndex: u32) -> VertexOutput {
    gl_VertexIndex_1 = gl_VertexIndex;
    main_1();
    let _e5 = uv;
    let _e7 = gl_Position;
    return VertexOutput(_e5, _e7);
}
"#;
pub const GRADIENT_FRAG: &str = r#"struct GradientParams {
    Top: vec4<f32>,
    Bottom: vec4<f32>,
}

struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(0) @binding(0)
var<uniform> global: GradientParams;
var<private> uv_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn main_1() {
    let _e6 = global.Bottom;
    let _e7 = global.Top;
    let _e8 = uv_1;
    fragColor = mix(_e6, _e7, vec4(_e8.y));
    return;
}

@fragment
fn main(@location(0) uv: vec2<f32>) -> FragmentOutput {
    uv_1 = uv;
    main_1();
    let _e11 = fragColor;
    return FragmentOutput(_e11);
}
"#;
pub const PRESENT_VERT: &str = r#"struct VertexOutput {
    @location(0) uv: vec2<f32>,
    @builtin(position) gl_Position: vec4<f32>,
}

var<private> uv: vec2<f32>;
var<private> gl_VertexIndex_1: u32;
var<private> gl_Position: vec4<f32>;

fn main_1() {
    var corner: vec2<f32>;

    let _e2 = gl_VertexIndex_1;
    let _e9 = gl_VertexIndex_1;
    corner = vec2<f32>(f32(((_e2 << 1u) & 2u)), f32((_e9 & 2u)));
    let _e18 = corner;
    let _e23 = ((_e18 * 2f) - vec2(1f));
    gl_Position = vec4<f32>(_e23.x, _e23.y, 0f, 1f);
    let _e29 = corner;
    uv = _e29;
    return;
}

@vertex
fn main(@builtin(vertex_index) gl_VertexIndex: u32) -> VertexOutput {
    gl_VertexIndex_1 = gl_VertexIndex;
    main_1();
    let _e5 = uv;
    let _e7 = gl_Position;
    return VertexOutput(_e5, _e7);
}
"#;
pub const SCENE_VERT: &str = r#"struct SceneParams {
    ModelViewMat: mat4x4<f32>,
    ProjMat: mat4x4<f32>,
    ShadowMat: mat4x4<f32>,
    MoonDir: vec3<f32>,
    MoonColor: vec3<f32>,
    AmbientColor: vec3<f32>,
    BlockLightColor: vec3<f32>,
    LightPos0_: vec4<f32>,
    LightPos1_: vec4<f32>,
    LightPos2_: vec4<f32>,
    LightPos3_: vec4<f32>,
    LightPos4_: vec4<f32>,
    LightPos5_: vec4<f32>,
    LightPos6_: vec4<f32>,
    LightPos7_: vec4<f32>,
    LightPos8_: vec4<f32>,
    LightPos9_: vec4<f32>,
    LightPos10_: vec4<f32>,
    LightPos11_: vec4<f32>,
    LightCol0_: vec4<f32>,
    LightCol1_: vec4<f32>,
    LightCol2_: vec4<f32>,
    LightCol3_: vec4<f32>,
    LightCol4_: vec4<f32>,
    LightCol5_: vec4<f32>,
    LightCol6_: vec4<f32>,
    LightCol7_: vec4<f32>,
    LightCol8_: vec4<f32>,
    LightCol9_: vec4<f32>,
    LightCol10_: vec4<f32>,
    LightCol11_: vec4<f32>,
}

struct VertexOutput {
    @location(0) vertexColor: vec4<f32>,
    @location(1) texCoord0_: vec2<f32>,
    @location(2) worldPos: vec3<f32>,
    @location(3) worldNormal: vec3<f32>,
    @location(4) lightLevels: vec2<f32>,
    @builtin(position) gl_Position: vec4<f32>,
}

var<private> Position_1: vec3<f32>;
var<private> Color_1: vec4<f32>;
var<private> UV0_1: vec2<f32>;
var<private> UV2_1: vec2<i32>;
var<private> Normal_1: vec3<f32>;
@group(0) @binding(0)
var<uniform> global: SceneParams;
var<private> vertexColor: vec4<f32>;
var<private> texCoord0_: vec2<f32>;
var<private> worldPos: vec3<f32>;
var<private> worldNormal: vec3<f32>;
var<private> lightLevels: vec2<f32>;
var<private> gl_Position: vec4<f32>;

fn main_1() {
    let _e73 = global.ProjMat;
    let _e74 = global.ModelViewMat;
    let _e76 = Position_1;
    gl_Position = ((_e73 * _e74) * vec4<f32>(_e76.x, _e76.y, _e76.z, 1f));
    let _e83 = Color_1;
    vertexColor = _e83;
    let _e84 = UV0_1;
    texCoord0_ = _e84;
    let _e85 = Position_1;
    worldPos = _e85;
    let _e86 = Normal_1;
    worldNormal = _e86;
    let _e87 = UV2_1;
    lightLevels = clamp((vec2<f32>(_e87) / vec2(240f)), vec2(0f), vec2(1f));
    let _e98 = gl_Position;
    gl_Position.y = -(_e98.y);
    return;
}

@vertex
fn main(@location(0) Position: vec3<f32>, @location(1) Color: vec4<f32>, @location(2) UV0_: vec2<f32>, @location(3) UV2_: vec2<i32>, @location(4) Normal: vec3<f32>) -> VertexOutput {
    Position_1 = Position;
    Color_1 = Color;
    UV0_1 = UV0_;
    UV2_1 = UV2_;
    Normal_1 = Normal;
    main_1();
    let _e93 = vertexColor;
    let _e95 = texCoord0_;
    let _e97 = worldPos;
    let _e99 = worldNormal;
    let _e101 = lightLevels;
    let _e103 = gl_Position;
    return VertexOutput(_e93, _e95, _e97, _e99, _e101, _e103);
}
"#;
pub const SCENE_CUTOUT_FRAG: &str = r#"struct SceneParams {
    ModelViewMat: mat4x4<f32>,
    ProjMat: mat4x4<f32>,
    ShadowMat: mat4x4<f32>,
    MoonDir: vec3<f32>,
    MoonColor: vec3<f32>,
    AmbientColor: vec3<f32>,
    BlockLightColor: vec3<f32>,
    LightPos0_: vec4<f32>,
    LightPos1_: vec4<f32>,
    LightPos2_: vec4<f32>,
    LightPos3_: vec4<f32>,
    LightPos4_: vec4<f32>,
    LightPos5_: vec4<f32>,
    LightPos6_: vec4<f32>,
    LightPos7_: vec4<f32>,
    LightPos8_: vec4<f32>,
    LightPos9_: vec4<f32>,
    LightPos10_: vec4<f32>,
    LightPos11_: vec4<f32>,
    LightCol0_: vec4<f32>,
    LightCol1_: vec4<f32>,
    LightCol2_: vec4<f32>,
    LightCol3_: vec4<f32>,
    LightCol4_: vec4<f32>,
    LightCol5_: vec4<f32>,
    LightCol6_: vec4<f32>,
    LightCol7_: vec4<f32>,
    LightCol8_: vec4<f32>,
    LightCol9_: vec4<f32>,
    LightCol10_: vec4<f32>,
    LightCol11_: vec4<f32>,
}

struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(1)
var Sampler0_t: texture_2d<f32>;
@group(1) @binding(2)
var Sampler0_s: sampler;
@group(1) @binding(3)
var ShadowMap_t: texture_2d<f32>;
@group(1) @binding(4)
var ShadowMap_s: sampler;
@group(0) @binding(0)
var<uniform> global: SceneParams;
var<private> vertexColor_1: vec4<f32>;
var<private> texCoord0_1: vec2<f32>;
var<private> worldPos_1: vec3<f32>;
var<private> worldNormal_1: vec3<f32>;
var<private> lightLevels_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn forward_depth(clip: vec4<f32>) -> f32 {
    var clip_1: vec4<f32>;

    clip_1 = clip;
    let _e69 = clip_1;
    let _e71 = clip_1;
    return (1f - (_e69.z / _e71.w));
}

fn forward_stored(stored: f32) -> f32 {
    var stored_1: f32;

    stored_1 = stored;
    let _e69 = stored_1;
    return (1f - _e69);
}

fn encodeHdr(linear: vec3<f32>) -> vec3<f32> {
    var linear_1: vec3<f32>;

    linear_1 = linear;
    let _e74 = linear_1;
    return pow(clamp((_e74 * 0.5f), vec3(0f), vec3(1f)), vec3(0.45454544f));
}

fn moonShadow(n: vec3<f32>, ndl: f32) -> f32 {
    var n_1: vec3<f32>;
    var ndl_1: f32;
    var clip_2: vec4<f32>;
    var p: vec3<f32>;
    var bias: f32;
    var texel: vec2<f32>;
    var lit: f32 = 0f;
    var x: i32 = -1i;
    var y: i32;
    var stored_2: f32;
    var local: f32;

    n_1 = n;
    ndl_1 = ndl;
    let _e76 = global.ShadowMat;
    let _e77 = worldPos_1;
    let _e78 = n_1;
    let _e81 = (_e77 + (_e78 * 0.03f));
    clip_2 = (_e76 * vec4<f32>(_e81.x, _e81.y, _e81.z, 1f));
    let _e89 = clip_2;
    let _e91 = clip_2;
    let _e99 = (((_e89.xy / vec2(_e91.w)) * 0.5f) + vec2(0.5f));
    let _e100 = clip_2;
    let _e101 = forward_depth(_e100);
    p = vec3<f32>(_e99.x, _e99.y, _e101);
    let _e106 = p;
    let _e110 = p;
    let _e115 = p;
    let _e120 = p;
    let _e125 = p;
    if (((((_e106.x <= 0f) || (_e110.x >= 1f)) || (_e115.y <= 0f)) || (_e120.y >= 1f)) || (_e125.z >= 1f)) {
        {
            return 1f;
        }
    }
    let _e134 = ndl_1;
    bias = (0.0004f + (0.0012f * (1f - _e134)));
    let _e141 = textureDimensions(ShadowMap_t, 0i);
    texel = (vec2(1f) / vec2<f32>(vec2<i32>(_e141)));
    loop {
        let _e152 = x;
        if !((_e152 <= 1i)) {
            break;
        }
        {
            y = -1i;
            loop {
                let _e162 = y;
                if !((_e162 <= 1i)) {
                    break;
                }
                {
                    let _e169 = p;
                    let _e171 = x;
                    let _e172 = y;
                    let _e176 = texel;
                    let _e181 = textureSample(ShadowMap_t, ShadowMap_s, (_e169.xy + ((vec2<f32>(f32(_e171), f32(_e172)) * _e176) * 1.25f)));
                    let _e183 = forward_stored(_e181.x);
                    stored_2 = _e183;
                    let _e185 = lit;
                    let _e186 = p;
                    let _e188 = bias;
                    let _e190 = stored_2;
                    if ((_e186.z - _e188) <= _e190) {
                        local = 1f;
                    } else {
                        local = 0f;
                    }
                    let _e195 = local;
                    lit = (_e185 + _e195);
                }
                continuing {
                    let _e166 = y;
                    y = (_e166 + 1i);
                }
            }
        }
        continuing {
            let _e156 = x;
            x = (_e156 + 1i);
        }
    }
    let _e197 = lit;
    return (_e197 / 9f);
}

fn pointLight(pos: vec4<f32>, col: vec4<f32>, n_2: vec3<f32>, occlusion: f32) -> vec3<f32> {
    var pos_1: vec4<f32>;
    var col_1: vec4<f32>;
    var n_3: vec3<f32>;
    var occlusion_1: f32;
    var d: vec3<f32>;
    var dist2_: f32;
    var attenuation: f32;
    var ndl_2: f32;

    pos_1 = pos;
    col_1 = col;
    n_3 = n_2;
    occlusion_1 = occlusion;
    let _e80 = pos_1;
    if (_e80.w <= 0f) {
        {
            return vec3(0f);
        }
    }
    let _e86 = pos_1;
    let _e88 = worldPos_1;
    d = (_e86.xyz - _e88);
    let _e91 = d;
    let _e92 = d;
    dist2_ = dot(_e91, _e92);
    let _e95 = pos_1;
    let _e98 = dist2_;
    let _e99 = col_1;
    attenuation = (_e95.w / (1f + (_e98 * _e99.w)));
    let _e105 = n_3;
    let _e106 = d;
    let _e107 = dist2_;
    ndl_2 = max(dot(_e105, (_e106 * inverseSqrt(max(_e107, 0.0001f)))), 0f);
    let _e116 = col_1;
    let _e118 = attenuation;
    let _e122 = ndl_2;
    let _e126 = occlusion_1;
    return (((_e116.xyz * _e118) * (0.2f + (0.8f * _e122))) * _e126);
}

fn main_1() {
    var tex: vec4<f32>;
    var albedo: vec3<f32>;
    var n_4: vec3<f32>;
    var block: f32;
    var light: vec3<f32>;
    var occlusion_2: f32;
    var ndm: f32;

    let _e72 = texCoord0_1;
    let _e73 = textureSample(Sampler0_t, Sampler0_s, _e72);
    tex = _e73;
    let _e75 = tex;
    if (_e75.w < 0.1f) {
        {
            discard;
        }
    }
    let _e79 = tex;
    let _e81 = vertexColor_1;
    albedo = pow((_e79.xyz * _e81.xyz), vec3(2.2f));
    let _e88 = lightLevels_1;
    if (_e88.y > 0.9f) {
        {
            let _e92 = albedo;
            let _e95 = encodeHdr((_e92 * 2.6f));
            let _e96 = tex;
            let _e98 = vertexColor_1;
            fragColor = vec4<f32>(_e95.x, _e95.y, _e95.z, (_e96.w * _e98.w));
            return;
        }
    }
    let _e105 = worldNormal_1;
    n_4 = normalize(_e105);
    let _e108 = lightLevels_1;
    block = _e108.x;
    let _e111 = global.AmbientColor;
    let _e114 = n_4;
    light = (_e111 * (0.75f + (0.25f * _e114.y)));
    let _e120 = light;
    let _e121 = global.BlockLightColor;
    let _e122 = block;
    light = (_e120 + ((_e121 * pow(_e122, 3f)) * 1.5f));
    let _e131 = block;
    occlusion_2 = smoothstep(0.08f, 0.5f, _e131);
    let _e134 = light;
    let _e135 = global.LightPos0_;
    let _e136 = global.LightCol0_;
    let _e137 = n_4;
    let _e138 = occlusion_2;
    let _e139 = pointLight(_e135, _e136, _e137, _e138);
    light = (_e134 + _e139);
    let _e141 = light;
    let _e142 = global.LightPos1_;
    let _e143 = global.LightCol1_;
    let _e144 = n_4;
    let _e145 = occlusion_2;
    let _e146 = pointLight(_e142, _e143, _e144, _e145);
    light = (_e141 + _e146);
    let _e148 = light;
    let _e149 = global.LightPos2_;
    let _e150 = global.LightCol2_;
    let _e151 = n_4;
    let _e152 = occlusion_2;
    let _e153 = pointLight(_e149, _e150, _e151, _e152);
    light = (_e148 + _e153);
    let _e155 = light;
    let _e156 = global.LightPos3_;
    let _e157 = global.LightCol3_;
    let _e158 = n_4;
    let _e159 = occlusion_2;
    let _e160 = pointLight(_e156, _e157, _e158, _e159);
    light = (_e155 + _e160);
    let _e162 = light;
    let _e163 = global.LightPos4_;
    let _e164 = global.LightCol4_;
    let _e165 = n_4;
    let _e166 = occlusion_2;
    let _e167 = pointLight(_e163, _e164, _e165, _e166);
    light = (_e162 + _e167);
    let _e169 = light;
    let _e170 = global.LightPos5_;
    let _e171 = global.LightCol5_;
    let _e172 = n_4;
    let _e173 = occlusion_2;
    let _e174 = pointLight(_e170, _e171, _e172, _e173);
    light = (_e169 + _e174);
    let _e176 = light;
    let _e177 = global.LightPos6_;
    let _e178 = global.LightCol6_;
    let _e179 = n_4;
    let _e180 = occlusion_2;
    let _e181 = pointLight(_e177, _e178, _e179, _e180);
    light = (_e176 + _e181);
    let _e183 = light;
    let _e184 = global.LightPos7_;
    let _e185 = global.LightCol7_;
    let _e186 = n_4;
    let _e187 = occlusion_2;
    let _e188 = pointLight(_e184, _e185, _e186, _e187);
    light = (_e183 + _e188);
    let _e190 = light;
    let _e191 = global.LightPos8_;
    let _e192 = global.LightCol8_;
    let _e193 = n_4;
    let _e194 = occlusion_2;
    let _e195 = pointLight(_e191, _e192, _e193, _e194);
    light = (_e190 + _e195);
    let _e197 = light;
    let _e198 = global.LightPos9_;
    let _e199 = global.LightCol9_;
    let _e200 = n_4;
    let _e201 = occlusion_2;
    let _e202 = pointLight(_e198, _e199, _e200, _e201);
    light = (_e197 + _e202);
    let _e204 = light;
    let _e205 = global.LightPos10_;
    let _e206 = global.LightCol10_;
    let _e207 = n_4;
    let _e208 = occlusion_2;
    let _e209 = pointLight(_e205, _e206, _e207, _e208);
    light = (_e204 + _e209);
    let _e211 = light;
    let _e212 = global.LightPos11_;
    let _e213 = global.LightCol11_;
    let _e214 = n_4;
    let _e215 = occlusion_2;
    let _e216 = pointLight(_e212, _e213, _e214, _e215);
    light = (_e211 + _e216);
    let _e218 = n_4;
    let _e219 = global.MoonDir;
    ndm = dot(_e218, _e219);
    let _e222 = ndm;
    let _e225 = global.MoonColor;
    let _e226 = global.MoonColor;
    if ((_e222 > 0f) && (dot(_e225, _e226) > 0f)) {
        {
            let _e231 = light;
            let _e232 = global.MoonColor;
            let _e233 = ndm;
            let _e235 = n_4;
            let _e236 = ndm;
            let _e237 = moonShadow(_e235, _e236);
            light = (_e231 + ((_e232 * _e233) * _e237));
        }
    }
    let _e240 = albedo;
    let _e241 = light;
    let _e243 = encodeHdr((_e240 * _e241));
    let _e244 = tex;
    let _e246 = vertexColor_1;
    fragColor = vec4<f32>(_e243.x, _e243.y, _e243.z, (_e244.w * _e246.w));
    return;
}

@fragment
fn main(@location(0) vertexColor: vec4<f32>, @location(1) texCoord0_: vec2<f32>, @location(2) worldPos: vec3<f32>, @location(3) worldNormal: vec3<f32>, @location(4) lightLevels: vec2<f32>) -> FragmentOutput {
    vertexColor_1 = vertexColor;
    texCoord0_1 = texCoord0_;
    worldPos_1 = worldPos;
    worldNormal_1 = worldNormal;
    lightLevels_1 = lightLevels;
    main_1();
    let _e93 = fragColor;
    return FragmentOutput(_e93);
}
"#;
pub const SCENE_SOLID_FRAG: &str = r#"struct SceneParams {
    ModelViewMat: mat4x4<f32>,
    ProjMat: mat4x4<f32>,
    ShadowMat: mat4x4<f32>,
    MoonDir: vec3<f32>,
    MoonColor: vec3<f32>,
    AmbientColor: vec3<f32>,
    BlockLightColor: vec3<f32>,
    LightPos0_: vec4<f32>,
    LightPos1_: vec4<f32>,
    LightPos2_: vec4<f32>,
    LightPos3_: vec4<f32>,
    LightPos4_: vec4<f32>,
    LightPos5_: vec4<f32>,
    LightPos6_: vec4<f32>,
    LightPos7_: vec4<f32>,
    LightPos8_: vec4<f32>,
    LightPos9_: vec4<f32>,
    LightPos10_: vec4<f32>,
    LightPos11_: vec4<f32>,
    LightCol0_: vec4<f32>,
    LightCol1_: vec4<f32>,
    LightCol2_: vec4<f32>,
    LightCol3_: vec4<f32>,
    LightCol4_: vec4<f32>,
    LightCol5_: vec4<f32>,
    LightCol6_: vec4<f32>,
    LightCol7_: vec4<f32>,
    LightCol8_: vec4<f32>,
    LightCol9_: vec4<f32>,
    LightCol10_: vec4<f32>,
    LightCol11_: vec4<f32>,
}

struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(1)
var Sampler0_t: texture_2d<f32>;
@group(1) @binding(2)
var Sampler0_s: sampler;
@group(1) @binding(3)
var ShadowMap_t: texture_2d<f32>;
@group(1) @binding(4)
var ShadowMap_s: sampler;
@group(0) @binding(0)
var<uniform> global: SceneParams;
var<private> vertexColor_1: vec4<f32>;
var<private> texCoord0_1: vec2<f32>;
var<private> worldPos_1: vec3<f32>;
var<private> worldNormal_1: vec3<f32>;
var<private> lightLevels_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn forward_depth(clip: vec4<f32>) -> f32 {
    var clip_1: vec4<f32>;

    clip_1 = clip;
    let _e69 = clip_1;
    let _e71 = clip_1;
    return (1f - (_e69.z / _e71.w));
}

fn forward_stored(stored: f32) -> f32 {
    var stored_1: f32;

    stored_1 = stored;
    let _e69 = stored_1;
    return (1f - _e69);
}

fn encodeHdr(linear: vec3<f32>) -> vec3<f32> {
    var linear_1: vec3<f32>;

    linear_1 = linear;
    let _e74 = linear_1;
    return pow(clamp((_e74 * 0.5f), vec3(0f), vec3(1f)), vec3(0.45454544f));
}

fn moonShadow(n: vec3<f32>, ndl: f32) -> f32 {
    var n_1: vec3<f32>;
    var ndl_1: f32;
    var clip_2: vec4<f32>;
    var p: vec3<f32>;
    var bias: f32;
    var texel: vec2<f32>;
    var lit: f32 = 0f;
    var x: i32 = -1i;
    var y: i32;
    var stored_2: f32;
    var local: f32;

    n_1 = n;
    ndl_1 = ndl;
    let _e76 = global.ShadowMat;
    let _e77 = worldPos_1;
    let _e78 = n_1;
    let _e81 = (_e77 + (_e78 * 0.03f));
    clip_2 = (_e76 * vec4<f32>(_e81.x, _e81.y, _e81.z, 1f));
    let _e89 = clip_2;
    let _e91 = clip_2;
    let _e99 = (((_e89.xy / vec2(_e91.w)) * 0.5f) + vec2(0.5f));
    let _e100 = clip_2;
    let _e101 = forward_depth(_e100);
    p = vec3<f32>(_e99.x, _e99.y, _e101);
    let _e106 = p;
    let _e110 = p;
    let _e115 = p;
    let _e120 = p;
    let _e125 = p;
    if (((((_e106.x <= 0f) || (_e110.x >= 1f)) || (_e115.y <= 0f)) || (_e120.y >= 1f)) || (_e125.z >= 1f)) {
        {
            return 1f;
        }
    }
    let _e134 = ndl_1;
    bias = (0.0004f + (0.0012f * (1f - _e134)));
    let _e141 = textureDimensions(ShadowMap_t, 0i);
    texel = (vec2(1f) / vec2<f32>(vec2<i32>(_e141)));
    loop {
        let _e152 = x;
        if !((_e152 <= 1i)) {
            break;
        }
        {
            y = -1i;
            loop {
                let _e162 = y;
                if !((_e162 <= 1i)) {
                    break;
                }
                {
                    let _e169 = p;
                    let _e171 = x;
                    let _e172 = y;
                    let _e176 = texel;
                    let _e181 = textureSample(ShadowMap_t, ShadowMap_s, (_e169.xy + ((vec2<f32>(f32(_e171), f32(_e172)) * _e176) * 1.25f)));
                    let _e183 = forward_stored(_e181.x);
                    stored_2 = _e183;
                    let _e185 = lit;
                    let _e186 = p;
                    let _e188 = bias;
                    let _e190 = stored_2;
                    if ((_e186.z - _e188) <= _e190) {
                        local = 1f;
                    } else {
                        local = 0f;
                    }
                    let _e195 = local;
                    lit = (_e185 + _e195);
                }
                continuing {
                    let _e166 = y;
                    y = (_e166 + 1i);
                }
            }
        }
        continuing {
            let _e156 = x;
            x = (_e156 + 1i);
        }
    }
    let _e197 = lit;
    return (_e197 / 9f);
}

fn pointLight(pos: vec4<f32>, col: vec4<f32>, n_2: vec3<f32>, occlusion: f32) -> vec3<f32> {
    var pos_1: vec4<f32>;
    var col_1: vec4<f32>;
    var n_3: vec3<f32>;
    var occlusion_1: f32;
    var d: vec3<f32>;
    var dist2_: f32;
    var attenuation: f32;
    var ndl_2: f32;

    pos_1 = pos;
    col_1 = col;
    n_3 = n_2;
    occlusion_1 = occlusion;
    let _e80 = pos_1;
    if (_e80.w <= 0f) {
        {
            return vec3(0f);
        }
    }
    let _e86 = pos_1;
    let _e88 = worldPos_1;
    d = (_e86.xyz - _e88);
    let _e91 = d;
    let _e92 = d;
    dist2_ = dot(_e91, _e92);
    let _e95 = pos_1;
    let _e98 = dist2_;
    let _e99 = col_1;
    attenuation = (_e95.w / (1f + (_e98 * _e99.w)));
    let _e105 = n_3;
    let _e106 = d;
    let _e107 = dist2_;
    ndl_2 = max(dot(_e105, (_e106 * inverseSqrt(max(_e107, 0.0001f)))), 0f);
    let _e116 = col_1;
    let _e118 = attenuation;
    let _e122 = ndl_2;
    let _e126 = occlusion_1;
    return (((_e116.xyz * _e118) * (0.2f + (0.8f * _e122))) * _e126);
}

fn main_1() {
    var tex: vec4<f32>;
    var albedo: vec3<f32>;
    var n_4: vec3<f32>;
    var block: f32;
    var light: vec3<f32>;
    var occlusion_2: f32;
    var ndm: f32;

    let _e72 = texCoord0_1;
    let _e73 = textureSample(Sampler0_t, Sampler0_s, _e72);
    tex = _e73;
    let _e75 = tex;
    if (_e75.w < -1f) {
        {
            discard;
        }
    }
    let _e80 = tex;
    let _e82 = vertexColor_1;
    albedo = pow((_e80.xyz * _e82.xyz), vec3(2.2f));
    let _e89 = lightLevels_1;
    if (_e89.y > 0.9f) {
        {
            let _e93 = albedo;
            let _e96 = encodeHdr((_e93 * 2.6f));
            let _e97 = tex;
            let _e99 = vertexColor_1;
            fragColor = vec4<f32>(_e96.x, _e96.y, _e96.z, (_e97.w * _e99.w));
            return;
        }
    }
    let _e106 = worldNormal_1;
    n_4 = normalize(_e106);
    let _e109 = lightLevels_1;
    block = _e109.x;
    let _e112 = global.AmbientColor;
    let _e115 = n_4;
    light = (_e112 * (0.75f + (0.25f * _e115.y)));
    let _e121 = light;
    let _e122 = global.BlockLightColor;
    let _e123 = block;
    light = (_e121 + ((_e122 * pow(_e123, 3f)) * 1.5f));
    let _e132 = block;
    occlusion_2 = smoothstep(0.08f, 0.5f, _e132);
    let _e135 = light;
    let _e136 = global.LightPos0_;
    let _e137 = global.LightCol0_;
    let _e138 = n_4;
    let _e139 = occlusion_2;
    let _e140 = pointLight(_e136, _e137, _e138, _e139);
    light = (_e135 + _e140);
    let _e142 = light;
    let _e143 = global.LightPos1_;
    let _e144 = global.LightCol1_;
    let _e145 = n_4;
    let _e146 = occlusion_2;
    let _e147 = pointLight(_e143, _e144, _e145, _e146);
    light = (_e142 + _e147);
    let _e149 = light;
    let _e150 = global.LightPos2_;
    let _e151 = global.LightCol2_;
    let _e152 = n_4;
    let _e153 = occlusion_2;
    let _e154 = pointLight(_e150, _e151, _e152, _e153);
    light = (_e149 + _e154);
    let _e156 = light;
    let _e157 = global.LightPos3_;
    let _e158 = global.LightCol3_;
    let _e159 = n_4;
    let _e160 = occlusion_2;
    let _e161 = pointLight(_e157, _e158, _e159, _e160);
    light = (_e156 + _e161);
    let _e163 = light;
    let _e164 = global.LightPos4_;
    let _e165 = global.LightCol4_;
    let _e166 = n_4;
    let _e167 = occlusion_2;
    let _e168 = pointLight(_e164, _e165, _e166, _e167);
    light = (_e163 + _e168);
    let _e170 = light;
    let _e171 = global.LightPos5_;
    let _e172 = global.LightCol5_;
    let _e173 = n_4;
    let _e174 = occlusion_2;
    let _e175 = pointLight(_e171, _e172, _e173, _e174);
    light = (_e170 + _e175);
    let _e177 = light;
    let _e178 = global.LightPos6_;
    let _e179 = global.LightCol6_;
    let _e180 = n_4;
    let _e181 = occlusion_2;
    let _e182 = pointLight(_e178, _e179, _e180, _e181);
    light = (_e177 + _e182);
    let _e184 = light;
    let _e185 = global.LightPos7_;
    let _e186 = global.LightCol7_;
    let _e187 = n_4;
    let _e188 = occlusion_2;
    let _e189 = pointLight(_e185, _e186, _e187, _e188);
    light = (_e184 + _e189);
    let _e191 = light;
    let _e192 = global.LightPos8_;
    let _e193 = global.LightCol8_;
    let _e194 = n_4;
    let _e195 = occlusion_2;
    let _e196 = pointLight(_e192, _e193, _e194, _e195);
    light = (_e191 + _e196);
    let _e198 = light;
    let _e199 = global.LightPos9_;
    let _e200 = global.LightCol9_;
    let _e201 = n_4;
    let _e202 = occlusion_2;
    let _e203 = pointLight(_e199, _e200, _e201, _e202);
    light = (_e198 + _e203);
    let _e205 = light;
    let _e206 = global.LightPos10_;
    let _e207 = global.LightCol10_;
    let _e208 = n_4;
    let _e209 = occlusion_2;
    let _e210 = pointLight(_e206, _e207, _e208, _e209);
    light = (_e205 + _e210);
    let _e212 = light;
    let _e213 = global.LightPos11_;
    let _e214 = global.LightCol11_;
    let _e215 = n_4;
    let _e216 = occlusion_2;
    let _e217 = pointLight(_e213, _e214, _e215, _e216);
    light = (_e212 + _e217);
    let _e219 = n_4;
    let _e220 = global.MoonDir;
    ndm = dot(_e219, _e220);
    let _e223 = ndm;
    let _e226 = global.MoonColor;
    let _e227 = global.MoonColor;
    if ((_e223 > 0f) && (dot(_e226, _e227) > 0f)) {
        {
            let _e232 = light;
            let _e233 = global.MoonColor;
            let _e234 = ndm;
            let _e236 = n_4;
            let _e237 = ndm;
            let _e238 = moonShadow(_e236, _e237);
            light = (_e232 + ((_e233 * _e234) * _e238));
        }
    }
    let _e241 = albedo;
    let _e242 = light;
    let _e244 = encodeHdr((_e241 * _e242));
    let _e245 = tex;
    let _e247 = vertexColor_1;
    fragColor = vec4<f32>(_e244.x, _e244.y, _e244.z, (_e245.w * _e247.w));
    return;
}

@fragment
fn main(@location(0) vertexColor: vec4<f32>, @location(1) texCoord0_: vec2<f32>, @location(2) worldPos: vec3<f32>, @location(3) worldNormal: vec3<f32>, @location(4) lightLevels: vec2<f32>) -> FragmentOutput {
    vertexColor_1 = vertexColor;
    texCoord0_1 = texCoord0_;
    worldPos_1 = worldPos;
    worldNormal_1 = worldNormal;
    lightLevels_1 = lightLevels;
    main_1();
    let _e93 = fragColor;
    return FragmentOutput(_e93);
}
"#;
pub const SCENE_TRANSLUCENT_FRAG: &str = r#"struct SceneParams {
    ModelViewMat: mat4x4<f32>,
    ProjMat: mat4x4<f32>,
    ShadowMat: mat4x4<f32>,
    MoonDir: vec3<f32>,
    MoonColor: vec3<f32>,
    AmbientColor: vec3<f32>,
    BlockLightColor: vec3<f32>,
    LightPos0_: vec4<f32>,
    LightPos1_: vec4<f32>,
    LightPos2_: vec4<f32>,
    LightPos3_: vec4<f32>,
    LightPos4_: vec4<f32>,
    LightPos5_: vec4<f32>,
    LightPos6_: vec4<f32>,
    LightPos7_: vec4<f32>,
    LightPos8_: vec4<f32>,
    LightPos9_: vec4<f32>,
    LightPos10_: vec4<f32>,
    LightPos11_: vec4<f32>,
    LightCol0_: vec4<f32>,
    LightCol1_: vec4<f32>,
    LightCol2_: vec4<f32>,
    LightCol3_: vec4<f32>,
    LightCol4_: vec4<f32>,
    LightCol5_: vec4<f32>,
    LightCol6_: vec4<f32>,
    LightCol7_: vec4<f32>,
    LightCol8_: vec4<f32>,
    LightCol9_: vec4<f32>,
    LightCol10_: vec4<f32>,
    LightCol11_: vec4<f32>,
}

struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(1)
var Sampler0_t: texture_2d<f32>;
@group(1) @binding(2)
var Sampler0_s: sampler;
@group(1) @binding(3)
var ShadowMap_t: texture_2d<f32>;
@group(1) @binding(4)
var ShadowMap_s: sampler;
@group(0) @binding(0)
var<uniform> global: SceneParams;
var<private> vertexColor_1: vec4<f32>;
var<private> texCoord0_1: vec2<f32>;
var<private> worldPos_1: vec3<f32>;
var<private> worldNormal_1: vec3<f32>;
var<private> lightLevels_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn forward_depth(clip: vec4<f32>) -> f32 {
    var clip_1: vec4<f32>;

    clip_1 = clip;
    let _e69 = clip_1;
    let _e71 = clip_1;
    return (1f - (_e69.z / _e71.w));
}

fn forward_stored(stored: f32) -> f32 {
    var stored_1: f32;

    stored_1 = stored;
    let _e69 = stored_1;
    return (1f - _e69);
}

fn encodeHdr(linear: vec3<f32>) -> vec3<f32> {
    var linear_1: vec3<f32>;

    linear_1 = linear;
    let _e74 = linear_1;
    return pow(clamp((_e74 * 0.5f), vec3(0f), vec3(1f)), vec3(0.45454544f));
}

fn moonShadow(n: vec3<f32>, ndl: f32) -> f32 {
    var n_1: vec3<f32>;
    var ndl_1: f32;
    var clip_2: vec4<f32>;
    var p: vec3<f32>;
    var bias: f32;
    var texel: vec2<f32>;
    var lit: f32 = 0f;
    var x: i32 = -1i;
    var y: i32;
    var stored_2: f32;
    var local: f32;

    n_1 = n;
    ndl_1 = ndl;
    let _e76 = global.ShadowMat;
    let _e77 = worldPos_1;
    let _e78 = n_1;
    let _e81 = (_e77 + (_e78 * 0.03f));
    clip_2 = (_e76 * vec4<f32>(_e81.x, _e81.y, _e81.z, 1f));
    let _e89 = clip_2;
    let _e91 = clip_2;
    let _e99 = (((_e89.xy / vec2(_e91.w)) * 0.5f) + vec2(0.5f));
    let _e100 = clip_2;
    let _e101 = forward_depth(_e100);
    p = vec3<f32>(_e99.x, _e99.y, _e101);
    let _e106 = p;
    let _e110 = p;
    let _e115 = p;
    let _e120 = p;
    let _e125 = p;
    if (((((_e106.x <= 0f) || (_e110.x >= 1f)) || (_e115.y <= 0f)) || (_e120.y >= 1f)) || (_e125.z >= 1f)) {
        {
            return 1f;
        }
    }
    let _e134 = ndl_1;
    bias = (0.0004f + (0.0012f * (1f - _e134)));
    let _e141 = textureDimensions(ShadowMap_t, 0i);
    texel = (vec2(1f) / vec2<f32>(vec2<i32>(_e141)));
    loop {
        let _e152 = x;
        if !((_e152 <= 1i)) {
            break;
        }
        {
            y = -1i;
            loop {
                let _e162 = y;
                if !((_e162 <= 1i)) {
                    break;
                }
                {
                    let _e169 = p;
                    let _e171 = x;
                    let _e172 = y;
                    let _e176 = texel;
                    let _e181 = textureSample(ShadowMap_t, ShadowMap_s, (_e169.xy + ((vec2<f32>(f32(_e171), f32(_e172)) * _e176) * 1.25f)));
                    let _e183 = forward_stored(_e181.x);
                    stored_2 = _e183;
                    let _e185 = lit;
                    let _e186 = p;
                    let _e188 = bias;
                    let _e190 = stored_2;
                    if ((_e186.z - _e188) <= _e190) {
                        local = 1f;
                    } else {
                        local = 0f;
                    }
                    let _e195 = local;
                    lit = (_e185 + _e195);
                }
                continuing {
                    let _e166 = y;
                    y = (_e166 + 1i);
                }
            }
        }
        continuing {
            let _e156 = x;
            x = (_e156 + 1i);
        }
    }
    let _e197 = lit;
    return (_e197 / 9f);
}

fn pointLight(pos: vec4<f32>, col: vec4<f32>, n_2: vec3<f32>, occlusion: f32) -> vec3<f32> {
    var pos_1: vec4<f32>;
    var col_1: vec4<f32>;
    var n_3: vec3<f32>;
    var occlusion_1: f32;
    var d: vec3<f32>;
    var dist2_: f32;
    var attenuation: f32;
    var ndl_2: f32;

    pos_1 = pos;
    col_1 = col;
    n_3 = n_2;
    occlusion_1 = occlusion;
    let _e80 = pos_1;
    if (_e80.w <= 0f) {
        {
            return vec3(0f);
        }
    }
    let _e86 = pos_1;
    let _e88 = worldPos_1;
    d = (_e86.xyz - _e88);
    let _e91 = d;
    let _e92 = d;
    dist2_ = dot(_e91, _e92);
    let _e95 = pos_1;
    let _e98 = dist2_;
    let _e99 = col_1;
    attenuation = (_e95.w / (1f + (_e98 * _e99.w)));
    let _e105 = n_3;
    let _e106 = d;
    let _e107 = dist2_;
    ndl_2 = max(dot(_e105, (_e106 * inverseSqrt(max(_e107, 0.0001f)))), 0f);
    let _e116 = col_1;
    let _e118 = attenuation;
    let _e122 = ndl_2;
    let _e126 = occlusion_1;
    return (((_e116.xyz * _e118) * (0.2f + (0.8f * _e122))) * _e126);
}

fn main_1() {
    var tex: vec4<f32>;
    var albedo: vec3<f32>;
    var n_4: vec3<f32>;
    var block: f32;
    var light: vec3<f32>;
    var occlusion_2: f32;
    var ndm: f32;

    let _e72 = texCoord0_1;
    let _e73 = textureSample(Sampler0_t, Sampler0_s, _e72);
    tex = _e73;
    let _e75 = tex;
    if (_e75.w < 0.004f) {
        {
            discard;
        }
    }
    let _e79 = tex;
    let _e81 = vertexColor_1;
    albedo = pow((_e79.xyz * _e81.xyz), vec3(2.2f));
    let _e88 = lightLevels_1;
    if (_e88.y > 0.9f) {
        {
            let _e92 = albedo;
            let _e95 = encodeHdr((_e92 * 2.6f));
            let _e96 = tex;
            let _e98 = vertexColor_1;
            fragColor = vec4<f32>(_e95.x, _e95.y, _e95.z, (_e96.w * _e98.w));
            return;
        }
    }
    let _e105 = worldNormal_1;
    n_4 = normalize(_e105);
    let _e108 = lightLevels_1;
    block = _e108.x;
    let _e111 = global.AmbientColor;
    let _e114 = n_4;
    light = (_e111 * (0.75f + (0.25f * _e114.y)));
    let _e120 = light;
    let _e121 = global.BlockLightColor;
    let _e122 = block;
    light = (_e120 + ((_e121 * pow(_e122, 3f)) * 1.5f));
    let _e131 = block;
    occlusion_2 = smoothstep(0.08f, 0.5f, _e131);
    let _e134 = light;
    let _e135 = global.LightPos0_;
    let _e136 = global.LightCol0_;
    let _e137 = n_4;
    let _e138 = occlusion_2;
    let _e139 = pointLight(_e135, _e136, _e137, _e138);
    light = (_e134 + _e139);
    let _e141 = light;
    let _e142 = global.LightPos1_;
    let _e143 = global.LightCol1_;
    let _e144 = n_4;
    let _e145 = occlusion_2;
    let _e146 = pointLight(_e142, _e143, _e144, _e145);
    light = (_e141 + _e146);
    let _e148 = light;
    let _e149 = global.LightPos2_;
    let _e150 = global.LightCol2_;
    let _e151 = n_4;
    let _e152 = occlusion_2;
    let _e153 = pointLight(_e149, _e150, _e151, _e152);
    light = (_e148 + _e153);
    let _e155 = light;
    let _e156 = global.LightPos3_;
    let _e157 = global.LightCol3_;
    let _e158 = n_4;
    let _e159 = occlusion_2;
    let _e160 = pointLight(_e156, _e157, _e158, _e159);
    light = (_e155 + _e160);
    let _e162 = light;
    let _e163 = global.LightPos4_;
    let _e164 = global.LightCol4_;
    let _e165 = n_4;
    let _e166 = occlusion_2;
    let _e167 = pointLight(_e163, _e164, _e165, _e166);
    light = (_e162 + _e167);
    let _e169 = light;
    let _e170 = global.LightPos5_;
    let _e171 = global.LightCol5_;
    let _e172 = n_4;
    let _e173 = occlusion_2;
    let _e174 = pointLight(_e170, _e171, _e172, _e173);
    light = (_e169 + _e174);
    let _e176 = light;
    let _e177 = global.LightPos6_;
    let _e178 = global.LightCol6_;
    let _e179 = n_4;
    let _e180 = occlusion_2;
    let _e181 = pointLight(_e177, _e178, _e179, _e180);
    light = (_e176 + _e181);
    let _e183 = light;
    let _e184 = global.LightPos7_;
    let _e185 = global.LightCol7_;
    let _e186 = n_4;
    let _e187 = occlusion_2;
    let _e188 = pointLight(_e184, _e185, _e186, _e187);
    light = (_e183 + _e188);
    let _e190 = light;
    let _e191 = global.LightPos8_;
    let _e192 = global.LightCol8_;
    let _e193 = n_4;
    let _e194 = occlusion_2;
    let _e195 = pointLight(_e191, _e192, _e193, _e194);
    light = (_e190 + _e195);
    let _e197 = light;
    let _e198 = global.LightPos9_;
    let _e199 = global.LightCol9_;
    let _e200 = n_4;
    let _e201 = occlusion_2;
    let _e202 = pointLight(_e198, _e199, _e200, _e201);
    light = (_e197 + _e202);
    let _e204 = light;
    let _e205 = global.LightPos10_;
    let _e206 = global.LightCol10_;
    let _e207 = n_4;
    let _e208 = occlusion_2;
    let _e209 = pointLight(_e205, _e206, _e207, _e208);
    light = (_e204 + _e209);
    let _e211 = light;
    let _e212 = global.LightPos11_;
    let _e213 = global.LightCol11_;
    let _e214 = n_4;
    let _e215 = occlusion_2;
    let _e216 = pointLight(_e212, _e213, _e214, _e215);
    light = (_e211 + _e216);
    let _e218 = n_4;
    let _e219 = global.MoonDir;
    ndm = dot(_e218, _e219);
    let _e222 = ndm;
    let _e225 = global.MoonColor;
    let _e226 = global.MoonColor;
    if ((_e222 > 0f) && (dot(_e225, _e226) > 0f)) {
        {
            let _e231 = light;
            let _e232 = global.MoonColor;
            let _e233 = ndm;
            let _e235 = n_4;
            let _e236 = ndm;
            let _e237 = moonShadow(_e235, _e236);
            light = (_e231 + ((_e232 * _e233) * _e237));
        }
    }
    let _e240 = albedo;
    let _e241 = light;
    let _e243 = encodeHdr((_e240 * _e241));
    let _e244 = tex;
    let _e246 = vertexColor_1;
    fragColor = vec4<f32>(_e243.x, _e243.y, _e243.z, (_e244.w * _e246.w));
    return;
}

@fragment
fn main(@location(0) vertexColor: vec4<f32>, @location(1) texCoord0_: vec2<f32>, @location(2) worldPos: vec3<f32>, @location(3) worldNormal: vec3<f32>, @location(4) lightLevels: vec2<f32>) -> FragmentOutput {
    vertexColor_1 = vertexColor;
    texCoord0_1 = texCoord0_;
    worldPos_1 = worldPos;
    worldNormal_1 = worldNormal;
    lightLevels_1 = lightLevels;
    main_1();
    let _e93 = fragColor;
    return FragmentOutput(_e93);
}
"#;
pub const SCREEN_QUAD_FRAG: &str = r#"struct ScreenQuadParams {
    Mvp: mat4x4<f32>,
    Tint: vec4<f32>,
}

struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(1)
var Sampler0_t: texture_2d<f32>;
@group(1) @binding(2)
var Sampler0_s: sampler;
@group(0) @binding(0)
var<uniform> global: ScreenQuadParams;
var<private> texCoord0_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn main_1() {
    var color: vec4<f32>;

    let _e8 = texCoord0_1;
    let _e9 = textureSample(Sampler0_t, Sampler0_s, _e8);
    color = _e9;
    let _e11 = color;
    if (_e11.w == 0f) {
        {
            discard;
        }
    }
    let _e15 = color;
    let _e17 = global.Tint;
    let _e19 = (_e15.xyz * _e17.xyz);
    let _e20 = global.Tint;
    fragColor = vec4<f32>(_e19.x, _e19.y, _e19.z, _e20.w);
    return;
}

@fragment
fn main(@location(0) texCoord0_: vec2<f32>) -> FragmentOutput {
    texCoord0_1 = texCoord0_;
    main_1();
    let _e15 = fragColor;
    return FragmentOutput(_e15);
}
"#;
pub const SCREEN_QUAD_VERT: &str = r#"struct ScreenQuadParams {
    Mvp: mat4x4<f32>,
    Tint: vec4<f32>,
}

struct VertexOutput {
    @location(0) texCoord0_: vec2<f32>,
    @builtin(position) gl_Position: vec4<f32>,
}

var<private> Position_1: vec3<f32>;
var<private> UV0_1: vec2<f32>;
@group(0) @binding(0)
var<uniform> global: ScreenQuadParams;
var<private> texCoord0_: vec2<f32>;
var<private> gl_Position: vec4<f32>;

fn main_1() {
    let _e8 = global.Mvp;
    let _e9 = Position_1;
    gl_Position = (_e8 * vec4<f32>(_e9.x, _e9.y, _e9.z, 1f));
    let _e16 = UV0_1;
    texCoord0_ = _e16;
    let _e18 = gl_Position;
    gl_Position.y = -(_e18.y);
    return;
}

@vertex
fn main(@location(0) Position: vec3<f32>, @location(1) UV0_: vec2<f32>) -> VertexOutput {
    Position_1 = Position;
    UV0_1 = UV0_;
    main_1();
    let _e15 = texCoord0_;
    let _e17 = gl_Position;
    return VertexOutput(_e15, _e17);
}
"#;
pub const SHADOW_VERT: &str = r#"struct ShadowParams {
    ShadowMat: mat4x4<f32>,
}

struct VertexOutput {
    @location(0) texCoord0_: vec2<f32>,
    @builtin(position) gl_Position: vec4<f32>,
}

var<private> Position_1: vec3<f32>;
var<private> UV0_1: vec2<f32>;
@group(0) @binding(0)
var<uniform> global: ShadowParams;
var<private> texCoord0_: vec2<f32>;
var<private> gl_Position: vec4<f32>;

fn main_1() {
    let _e6 = global.ShadowMat;
    let _e7 = Position_1;
    gl_Position = (_e6 * vec4<f32>(_e7.x, _e7.y, _e7.z, 1f));
    let _e14 = UV0_1;
    texCoord0_ = _e14;
    let _e16 = gl_Position;
    gl_Position.y = -(_e16.y);
    return;
}

@vertex
fn main(@location(0) Position: vec3<f32>, @location(2) UV0_: vec2<f32>) -> VertexOutput {
    Position_1 = Position;
    UV0_1 = UV0_;
    main_1();
    let _e13 = texCoord0_;
    let _e15 = gl_Position;
    return VertexOutput(_e13, _e15);
}
"#;
pub const SHADOW_CUTOUT_FRAG: &str = r#"struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(0)
var Sampler0_t: texture_2d<f32>;
@group(1) @binding(1)
var Sampler0_s: sampler;
var<private> texCoord0_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn main_1() {
    let _e4 = texCoord0_1;
    let _e5 = textureSample(Sampler0_t, Sampler0_s, _e4);
    if (_e5.w < 0.1f) {
        {
            discard;
        }
    }
    fragColor = vec4(1f);
    return;
}

@fragment
fn main(@location(0) texCoord0_: vec2<f32>) -> FragmentOutput {
    texCoord0_1 = texCoord0_;
    main_1();
    let _e11 = fragColor;
    return FragmentOutput(_e11);
}
"#;
pub const SHADOW_SOLID_FRAG: &str = r#"struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(0)
var Sampler0_t: texture_2d<f32>;
@group(1) @binding(1)
var Sampler0_s: sampler;
var<private> texCoord0_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn main_1() {
    let _e4 = texCoord0_1;
    let _e5 = textureSample(Sampler0_t, Sampler0_s, _e4);
    if (_e5.w < -1f) {
        {
            discard;
        }
    }
    fragColor = vec4(1f);
    return;
}

@fragment
fn main(@location(0) texCoord0_: vec2<f32>) -> FragmentOutput {
    texCoord0_1 = texCoord0_;
    main_1();
    let _e11 = fragColor;
    return FragmentOutput(_e11);
}
"#;
pub const SHADOW_TRANSLUCENT_FRAG: &str = r#"struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(1) @binding(0)
var Sampler0_t: texture_2d<f32>;
@group(1) @binding(1)
var Sampler0_s: sampler;
var<private> texCoord0_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn main_1() {
    let _e4 = texCoord0_1;
    let _e5 = textureSample(Sampler0_t, Sampler0_s, _e4);
    if (_e5.w < 0.004f) {
        {
            discard;
        }
    }
    fragColor = vec4(1f);
    return;
}

@fragment
fn main(@location(0) texCoord0_: vec2<f32>) -> FragmentOutput {
    texCoord0_1 = texCoord0_;
    main_1();
    let _e11 = fragColor;
    return FragmentOutput(_e11);
}
"#;
pub const SKY_FRAG: &str = r#"struct SkyParams {
    InvViewProj: mat4x4<f32>,
    MoonDir: vec3<f32>,
    SkyTime: f32,
    Space: f32,
    HorizonColor: vec3<f32>,
    ZenithColor: vec3<f32>,
    DayAmount: f32,
    Aurora: f32,
    MoonVisible: f32,
}

struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

@group(0) @binding(0)
var<uniform> global: SkyParams;
var<private> uv_1: vec2<f32>;
var<private> fragColor: vec4<f32>;

fn encodeHdr(linear: vec3<f32>) -> vec3<f32> {
    var linear_1: vec3<f32>;

    linear_1 = linear;
    let _e22 = linear_1;
    return pow(clamp((_e22 * 0.5f), vec3(0f), vec3(1f)), vec3(0.45454544f));
}

fn hash(p: vec2<f32>) -> f32 {
    var p_1: vec2<f32>;

    p_1 = p;
    let _e22 = p_1;
    return fract((sin(dot(_e22, vec2<f32>(127.1f, 311.7f))) * 43758.547f));
}

fn valueNoise(p_2: vec2<f32>) -> f32 {
    var p_3: vec2<f32>;
    var i: vec2<f32>;
    var f: vec2<f32>;
    var a: f32;
    var b: f32;
    var c: f32;
    var d: f32;

    p_3 = p_2;
    let _e22 = p_3;
    i = floor(_e22);
    let _e25 = p_3;
    f = fract(_e25);
    let _e28 = f;
    let _e29 = f;
    let _e33 = f;
    f = ((_e28 * _e29) * (vec2(3f) - (2f * _e33)));
    let _e38 = i;
    let _e39 = hash(_e38);
    a = _e39;
    let _e41 = i;
    let _e46 = hash((_e41 + vec2<f32>(1f, 0f)));
    b = _e46;
    let _e48 = i;
    let _e53 = hash((_e48 + vec2<f32>(0f, 1f)));
    c = _e53;
    let _e55 = i;
    let _e60 = hash((_e55 + vec2<f32>(1f, 1f)));
    d = _e60;
    let _e62 = a;
    let _e63 = b;
    let _e64 = f;
    let _e67 = c;
    let _e68 = d;
    let _e69 = f;
    let _e72 = f;
    return mix(mix(_e62, _e63, _e64.x), mix(_e67, _e68, _e69.x), _e72.y);
}

fn fbm(p_4: vec2<f32>) -> f32 {
    var p_5: vec2<f32>;
    var value: f32 = 0f;
    var amplitude: f32 = 0.5f;
    var i_1: i32 = 0i;

    p_5 = p_4;
    loop {
        let _e28 = i_1;
        if !((_e28 < 4i)) {
            break;
        }
        {
            let _e35 = value;
            let _e36 = amplitude;
            let _e37 = p_5;
            let _e38 = valueNoise(_e37);
            value = (_e35 + (_e36 * _e38));
            let _e41 = p_5;
            p_5 = (_e41 * 2.03f);
            let _e44 = amplitude;
            amplitude = (_e44 * 0.5f);
        }
        continuing {
            let _e32 = i_1;
            i_1 = (_e32 + 1i);
        }
    }
    let _e47 = value;
    return _e47;
}

fn aurora(dir: vec3<f32>) -> vec3<f32> {
    var dir_1: vec3<f32>;
    var LAYERS: i32 = 22i;
    var sum: vec3<f32> = vec3(0f);
    var i_2: i32 = 0i;
    var f_1: f32;
    var h: f32;
    var p_6: vec2<f32>;
    var center: f32;
    var d_1: f32;
    var ribbon: f32;
    var d2_: f32;
    var rays: f32;
    var pulse: f32;
    var tint: vec3<f32>;
    var horizonFade: f32;

    dir_1 = dir;
    let _e22 = dir_1;
    if (_e22.y <= 0.015f) {
        {
            return vec3(0f);
        }
    }
    loop {
        let _e35 = i_2;
        let _e36 = LAYERS;
        if !((_e35 < _e36)) {
            break;
        }
        {
            let _e42 = i_2;
            let _e44 = LAYERS;
            f_1 = (f32(_e42) / f32((_e44 - 1i)));
            let _e51 = f_1;
            h = (1f + (_e51 * 1.6f));
            let _e56 = dir_1;
            let _e58 = h;
            let _e59 = dir_1;
            p_6 = (_e56.xz * (_e58 / _e59.y));
            let _e66 = p_6;
            let _e70 = global.SkyTime;
            let _e78 = p_6;
            let _e82 = global.SkyTime;
            let _e90 = p_6;
            let _e94 = global.SkyTime;
            let _e98 = fbm(vec2<f32>((_e90.x * 0.2f), (_e94 * 0.03f)));
            center = (((-4.2f + (sin(((_e66.x * 0.16f) + (_e70 * 0.06f))) * 1.4f)) + (sin(((_e78.x * 0.37f) - (_e82 * 0.045f))) * 0.6f)) + ((_e98 - 0.5f) * 1.6f));
            let _e105 = p_6;
            let _e107 = center;
            d_1 = (_e105.y - _e107);
            let _e110 = d_1;
            let _e112 = d_1;
            ribbon = exp(((-(_e110) * _e112) * 3f));
            let _e118 = p_6;
            let _e120 = center;
            let _e123 = p_6;
            let _e129 = global.SkyTime;
            d2_ = (_e118.y - ((_e120 - 3f) + (sin((((_e123.x * 0.23f) + 1.7f) + (_e129 * 0.05f))) * 0.9f)));
            let _e139 = ribbon;
            let _e141 = d2_;
            let _e143 = d2_;
            ribbon = (_e139 + (0.55f * exp(((-(_e141) * _e143) * 2.2f))));
            let _e150 = p_6;
            let _e154 = p_6;
            let _e159 = global.SkyTime;
            let _e163 = f_1;
            let _e167 = valueNoise(vec2<f32>((((_e150.x * 4f) + (_e154.y * 0.5f)) + (_e159 * 0.15f)), (_e163 * 0.2f)));
            rays = (pow(max(_e167, 0f), 2.2f) * 1.8f);
            let _e177 = global.SkyTime;
            let _e180 = p_6;
            pulse = (0.75f + (0.25f * sin(((_e177 * 0.4f) + (_e180.x * 0.3f)))));
            let _e199 = f_1;
            tint = mix(vec3<f32>(0.15f, 1f, 0.45f), vec3<f32>(0.55f, 0.25f, 0.95f), vec3(smoothstep(0.35f, 1f, _e199)));
            let _e204 = sum;
            let _e205 = tint;
            let _e206 = ribbon;
            let _e208 = rays;
            let _e210 = pulse;
            let _e213 = f_1;
            sum = (_e204 + ((((_e205 * _e206) * _e208) * _e210) * pow(max((1f - _e213), 0f), 1.4f)));
        }
        continuing {
            let _e39 = i_2;
            i_2 = (_e39 + 1i);
        }
    }
    let _e223 = dir_1;
    horizonFade = smoothstep(0.015f, 0.14f, _e223.y);
    let _e227 = sum;
    let _e229 = LAYERS;
    let _e233 = horizonFade;
    return ((_e227 * (4.5f / f32(_e229))) * _e233);
}

fn main_1() {
    var ndc: vec2<f32>;
    var nearPoint: vec4<f32>;
    var farPoint: vec4<f32>;
    var dir_2: vec3<f32>;
    var base: vec3<f32>;
    var night: f32;
    var stars: vec3<f32> = vec3(0f);
    var sphere: vec2<f32>;
    var grid: vec2<f32>;
    var cell: vec2<f32>;
    var pick: f32;
    var offset: vec2<f32>;
    var d_2: f32;
    var twinkle: f32;
    var brightness: f32;
    var m: f32;
    var moon: vec3<f32> = vec3(0f);
    var sun: vec3<f32> = vec3(0f);
    var color: vec3<f32>;
    var cp: vec2<f32>;
    var cover: f32;
    var fade: f32;
    var cloud: vec3<f32>;
    var spaceColor: vec3<f32>;
    var grid2_: vec2<f32>;
    var cell2_: vec2<f32>;
    var pick2_: f32;
    var offset2_: vec2<f32>;
    var d2_1: f32;
    var tw: f32;
    var tint_1: vec3<f32>;
    var band: f32;
    var grain: f32;

    let _e20 = uv_1;
    ndc = ((_e20 * 2f) - vec2(1f));
    let _e27 = global.InvViewProj;
    let _e28 = ndc;
    nearPoint = (_e27 * vec4<f32>(_e28.x, _e28.y, -1f, 1f));
    let _e37 = global.InvViewProj;
    let _e38 = ndc;
    farPoint = (_e37 * vec4<f32>(_e38.x, _e38.y, 1f, 1f));
    let _e46 = farPoint;
    let _e48 = farPoint;
    let _e52 = nearPoint;
    let _e54 = nearPoint;
    dir_2 = normalize(((_e46.xyz / vec3(_e48.w)) - (_e52.xyz / vec3(_e54.w))));
    let _e61 = global.HorizonColor;
    let _e62 = global.ZenithColor;
    let _e66 = dir_2;
    base = mix(_e61, _e62, vec3(smoothstep(-0.15f, 0.65f, _e66.y)));
    let _e73 = global.DayAmount;
    night = (1f - _e73);
    let _e79 = dir_2;
    let _e81 = dir_2;
    let _e84 = dir_2;
    sphere = vec2<f32>(atan2(_e79.z, _e81.x), asin(clamp(_e84.y, -1f, 1f)));
    let _e93 = sphere;
    grid = (_e93 * 70f);
    let _e97 = grid;
    cell = floor(_e97);
    let _e100 = cell;
    let _e101 = hash(_e100);
    pick = _e101;
    let _e103 = pick;
    if (_e103 > 0.965f) {
        {
            let _e106 = cell;
            let _e110 = hash((_e106 + vec2(3.1f)));
            let _e111 = cell;
            let _e115 = hash((_e111 + vec2(7.7f)));
            offset = (vec2<f32>(_e110, _e115) - vec2(0.5f));
            let _e121 = grid;
            let _e126 = offset;
            d_2 = length(((fract(_e121) - vec2(0.5f)) - (_e126 * 0.6f)));
            let _e134 = global.SkyTime;
            let _e136 = pick;
            let _e141 = pick;
            twinkle = (0.65f + (0.35f * sin(((_e134 * (1.5f + (_e136 * 3f))) + (_e141 * 80f)))));
            let _e149 = pick;
            brightness = ((_e149 - 0.965f) * 28f);
            let _e155 = stars;
            let _e162 = d_2;
            let _e165 = twinkle;
            let _e167 = brightness;
            stars = (_e155 + (((vec3<f32>(0.85f, 0.9f, 1f) * smoothstep(0.09f, 0f, _e162)) * _e165) * _e167));
        }
    }
    let _e170 = dir_2;
    let _e171 = global.MoonDir;
    m = dot(_e170, _e171);
    let _e177 = moon;
    let _e184 = m;
    moon = (_e177 + ((vec3<f32>(0.95f, 0.97f, 1f) * smoothstep(0.99935f, 0.99955f, _e184)) * 2.4f));
    let _e190 = moon;
    let _e195 = m;
    moon = (_e190 + ((vec3<f32>(0.2f, 0.26f, 0.45f) * pow(max(_e195, 0f), 180f)) * 0.8f));
    let _e204 = moon;
    let _e209 = m;
    moon = (_e204 + ((vec3<f32>(0.05f, 0.07f, 0.14f) * pow(max(_e209, 0f), 12f)) * 0.5f));
    let _e221 = sun;
    let _e228 = m;
    sun = (_e221 + ((vec3<f32>(1f, 0.96f, 0.88f) * smoothstep(0.9993f, 0.9996f, _e228)) * 5f));
    let _e234 = sun;
    let _e239 = m;
    sun = (_e234 + ((vec3<f32>(1f, 0.86f, 0.62f) * pow(max(_e239, 0f), 90f)) * 0.55f));
    let _e248 = sun;
    let _e253 = m;
    sun = (_e248 + ((vec3<f32>(0.95f, 0.85f, 0.7f) * pow(max(_e253, 0f), 8f)) * 0.18f));
    let _e262 = base;
    let _e263 = stars;
    let _e264 = moon;
    let _e265 = global.MoonVisible;
    let _e268 = night;
    let _e271 = sun;
    let _e272 = global.DayAmount;
    color = ((_e262 + ((_e263 + (_e264 * _e265)) * _e268)) + (_e271 * _e272));
    let _e276 = global.Aurora;
    if (_e276 > 0f) {
        {
            let _e279 = color;
            let _e280 = dir_2;
            let _e281 = aurora(_e280);
            let _e282 = global.Aurora;
            let _e284 = night;
            color = (_e279 + ((_e281 * _e282) * _e284));
        }
    }
    let _e287 = global.DayAmount;
    let _e290 = dir_2;
    if ((_e287 > 0f) && (_e290.y > 0f)) {
        {
            let _e295 = dir_2;
            let _e297 = dir_2;
            let _e305 = global.SkyTime;
            let _e308 = global.SkyTime;
            cp = (((_e295.xz / vec2((_e297.y + 0.12f))) * 1.3f) + vec2<f32>((_e305 * 0.012f), (_e308 * 0.004f)));
            let _e316 = cp;
            let _e317 = fbm(_e316);
            cover = smoothstep(0.52f, 0.8f, _e317);
            let _e322 = dir_2;
            fade = smoothstep(0.02f, 0.28f, _e322.y);
            let _e334 = m;
            cloud = mix(vec3<f32>(0.8f, 0.85f, 0.92f), vec3<f32>(1f, 0.98f, 0.95f), vec3(clamp(((_e334 * 0.5f) + 0.5f), 0f, 1f)));
            let _e345 = color;
            let _e346 = cloud;
            let _e347 = cover;
            let _e348 = fade;
            let _e350 = global.DayAmount;
            color = mix(_e345, _e346, vec3((((_e347 * _e348) * _e350) * 0.85f)));
        }
    }
    let _e356 = global.Space;
    if (_e356 > 0f) {
        {
            let _e363 = stars;
            spaceColor = (vec3<f32>(0.006f, 0.006f, 0.018f) + (_e363 * 0.45f));
            let _e368 = sphere;
            grid2_ = (_e368 * 160f);
            let _e372 = grid2_;
            cell2_ = floor(_e372);
            let _e375 = cell2_;
            let _e379 = hash((_e375 + vec2(11f)));
            pick2_ = _e379;
            let _e381 = pick2_;
            if (_e381 > 0.955f) {
                {
                    let _e384 = cell2_;
                    let _e388 = hash((_e384 + vec2(5.3f)));
                    let _e389 = cell2_;
                    let _e393 = hash((_e389 + vec2(9.1f)));
                    offset2_ = (vec2<f32>(_e388, _e393) - vec2(0.5f));
                    let _e399 = grid2_;
                    let _e404 = offset2_;
                    d2_1 = length(((fract(_e399) - vec2(0.5f)) - (_e404 * 0.6f)));
                    let _e412 = global.SkyTime;
                    let _e414 = pick2_;
                    let _e419 = pick2_;
                    tw = (0.6f + (0.4f * sin(((_e412 * (1f + (_e414 * 4f))) + (_e419 * 50f)))));
                    let _e435 = cell2_;
                    let _e439 = hash((_e435 + vec2(2f)));
                    tint_1 = mix(vec3<f32>(0.75f, 0.85f, 1f), vec3<f32>(1f, 0.85f, 0.7f), vec3(_e439));
                    let _e443 = spaceColor;
                    let _e444 = tint_1;
                    let _e447 = d2_1;
                    let _e450 = tw;
                    let _e452 = pick2_;
                    spaceColor = (_e443 + ((((_e444 * smoothstep(0.12f, 0f, _e447)) * _e450) * (_e452 - 0.955f)) * 8f));
                }
            }
            let _e459 = dir_2;
            let _e463 = dir_2;
            let _e471 = dir_2;
            let _e475 = dir_2;
            band = (sin((((_e459.x * 2.3f) + (_e463.y * 3.1f)) + 0.6f)) * sin((((_e471.z * 2.7f) - (_e475.y * 1.3f)) + 1.7f)));
            let _e485 = sphere;
            let _e489 = hash(floor((_e485 * 9f)));
            grain = ((_e489 * 0.35f) + 0.65f);
            let _e495 = spaceColor;
            let _e502 = band;
            let _e505 = grain;
            spaceColor = (_e495 + ((vec3<f32>(0.1f, 0.03f, 0.16f) * smoothstep(0.15f, 0.95f, _e502)) * _e505));
            let _e508 = spaceColor;
            let _e515 = band;
            let _e519 = grain;
            spaceColor = (_e508 + ((vec3<f32>(0.02f, 0.07f, 0.14f) * smoothstep(0.25f, 0.95f, -(_e515))) * _e519));
            let _e522 = color;
            let _e523 = spaceColor;
            let _e524 = global.Space;
            color = mix(_e522, _e523, vec3(_e524));
        }
    }
    let _e527 = color;
    let _e528 = encodeHdr(_e527);
    fragColor = vec4<f32>(_e528.x, _e528.y, _e528.z, 1f);
    return;
}

@fragment
fn main(@location(0) uv: vec2<f32>) -> FragmentOutput {
    uv_1 = uv;
    main_1();
    let _e25 = fragColor;
    return FragmentOutput(_e25);
}
"#;
