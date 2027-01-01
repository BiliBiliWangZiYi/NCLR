//! Die Programme für die Grafikkarte (WGSL).
pub const WGSL: &str = r#"
struct U {
  vp: mat4x4f, inv: mat4x4f, mvp: mat4x4f,
  auge: vec4f,      // Ort, Zeit
  gr: vec4f,        // Breite, Höhe und Kehrwerte
  feuer: vec4f,     // Ort, Größe der Lichtquelle
  feuerf: vec4f,    // Farbe, Reichweite
  mond: vec4f,      // Richtung zum Licht, Weichheit
  mondf: vec4f,     // Farbe, halbe Breite des Schattenbilds
  ambient: vec4f,   // Farbe, Stärke der Verdeckung
  nebel: vec4f,     // Farbe, Dichte
  misc: vec4f,      // Himmel (0 Nacht, 1 Höhle, 2 Schacht), Belichtung, Bloom, Lichtstrahlen
  misc2: vec4f,     // Atlas ist sRGB, Lampenzahl, Schein aus der Tiefe, Überblendung
  lampen: array<vec4f, 32>,
}
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var nah: sampler;
@group(0) @binding(3) var lin: sampler;
@group(0) @binding(4) var wuerfel: texture_depth_cube;
@group(0) @binding(5) var mondbild: texture_depth_2d;
@group(0) @binding(6) var vergl: sampler_comparison;
@group(0) @binding(7) var t0: texture_2d<f32>;
@group(0) @binding(8) var t1: texture_2d<f32>;
@group(0) @binding(9) var t2: texture_2d<f32>;
@group(0) @binding(10) var tiefe: texture_depth_2d;
@group(0) @binding(11) var<uniform> sicht: mat4x4f;

struct Ein {
  @location(0) p: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f,
  @location(3) rect: vec4f, @location(4) farbe: vec4f, @location(5) stoff: vec4f,
}
struct Aus {
  @builtin(position) pos: vec4f,
  @location(0) p: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f,
  @location(3) @interpolate(flat) rect: vec4f, @location(4) farbe: vec4f, @location(5) @interpolate(flat) stoff: vec4f,
}
@vertex fn vs(e: Ein) -> Aus {
  return Aus(u.vp * vec4f(e.p, 1.0), e.p, e.n, e.uv, e.rect, e.farbe, e.stoff);
}

fn zuf(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }
fn zuf3(p: vec3f) -> f32 { return fract(sin(dot(p, vec3f(127.1, 311.7, 74.7))) * 43758.5453); }
fn rausch(p: vec2f) -> f32 {
  let i = floor(p); let f = fract(p); let s = f * f * (3.0 - 2.0 * f);
  return mix(mix(zuf(i), zuf(i + vec2f(1.0, 0.0)), s.x), mix(zuf(i + vec2f(0.0, 1.0)), zuf(i + vec2f(1.0, 1.0)), s.x), s.y);
}
fn fbm(p: vec2f) -> f32 {
  return rausch(p) * 0.5 + rausch(p * 2.03 + 7.1) * 0.27 + rausch(p * 4.1 + 3.7) * 0.15 + rausch(p * 8.3 + 1.9) * 0.08;
}
fn linear(c: vec3f) -> vec3f { return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045)); }
fn hell(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
// Ein gleichmäßiges Rauschen je Bildpunkt, das kaum Muster zeigt.
fn korn(p: vec2f) -> f32 { return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))); }

fn probe1(uv: vec2f, rect: vec4f) -> vec4f {
  let a = clamp(uv, vec2f(0.002), vec2f(0.998));
  var c = textureSampleLevel(atlas, nah, mix(rect.xy, rect.zw, a), 0.0);
  if (u.misc2.x < 0.5) { c = vec4f(linear(c.rgb), c.a); }
  return c;
}
// Weit weg fallen viele Texel in einen Bildpunkt: dann über mehrere mitteln, sonst flimmert es.
fn probe(uv: vec2f, rect: vec4f, dx: vec2f, dy: vec2f) -> vec4f {
  let n = (rect.zw - rect.xy) * vec2f(textureDimensions(atlas));
  let fuss = max(length(dx * n), length(dy * n));
  if (fuss < 1.1) { return probe1(uv, rect); }
  var s = vec4f(0.0);
  for (var i = 0; i < 4; i++) { for (var j = 0; j < 4; j++) {
    let o = (vec2f(f32(i), f32(j)) - 1.5) / 4.0;
    let c = probe1(uv + dx * o.x + dy * o.y, rect);
    s += vec4f(c.rgb * c.a, c.a);
  } }
  return vec4f(s.rgb / max(s.a, 0.001), s.a / 16.0);
}

// ---- Schatten ----
struct SAus { @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) @interpolate(flat) rect: vec4f, @location(2) @interpolate(flat) stoff: vec4f }
@vertex fn vs_schatten(e: Ein) -> SAus { return SAus(sicht * vec4f(e.p, 1.0), e.uv, e.rect, e.stoff); }
@fragment fn fs_schatten(e: SAus) {
  if (e.stoff.w > 1.5) { discard; }
  if (e.stoff.z > 0.5 && e.stoff.z < 1.5 && e.rect.z > 0.0) {
    if (textureSampleLevel(atlas, nah, mix(e.rect.xy, e.rect.zw, clamp(e.uv, vec2f(0.002), vec2f(0.998))), 0.0).a < 0.5) { discard; }
  }
}

// ---- Oberflächen: Farbe, Leuchten, Normale, Rauheit ----
struct GAus { @location(0) farbe: vec4f, @location(1) normale: vec4f }
@fragment fn fs_flaeche(e: Aus) -> GAus {
  let dx = dpdx(e.uv); let dy = dpdy(e.uv);
  let px = dpdx(e.p); let py = dpdy(e.p);
  var n = normalize(e.n);
  var c = vec4f(1.0);
  var h = 0.5;
  let art = e.stoff.z;
  if (e.rect.z > 0.0) {
    c = probe(e.uv, e.rect, dx, dy);
    if (art > 3.5 && art < 4.5) {
      // Laub: in den Lücken sieht man dunkles Inneres, nicht den Himmel.
      c = vec4f(mix(vec3f(0.10, 0.13, 0.10), c.rgb, smoothstep(0.15, 0.7, c.a)), 1.0);
    }
    if (c.a < 0.5) { discard; }
    // Normalkarte aus der Helligkeit der Textur: helle Texel stehen vor, dunkle liegen tiefer.
    let gr = (e.rect.zw - e.rect.xy) * vec2f(textureDimensions(atlas));
    let fern = 1.0 - smoothstep(0.35, 1.1, max(length(dx * gr), length(dy * gr)));
    h = sqrt(hell(c.rgb));
    if (fern > 0.01) {
      let s = 1.0 / gr;
      let hx = sqrt(hell(probe1(e.uv + vec2f(s.x, 0.0), e.rect).rgb)) - sqrt(hell(probe1(e.uv - vec2f(s.x, 0.0), e.rect).rgb));
      let hy = sqrt(hell(probe1(e.uv + vec2f(0.0, s.y), e.rect).rgb)) - sqrt(hell(probe1(e.uv - vec2f(0.0, s.y), e.rect).rgb));
      let q = dx.x * dy.y - dx.y * dy.x;
      if (abs(q) > 1e-12) {
        let t = normalize((px * dy.y - py * dx.y) / q);
        let b = normalize((py * dx.x - px * dy.x) / q);
        n = normalize(n - (t * hx + b * hy) * 1.15 * fern * e.farbe.a);
      }
    }
  } else if (art < 6.5) {
    // Ohne Textur: ein eigenes Pixelmuster, damit nichts nach Plastik aussieht.
    let z = floor(e.uv * 16.0);
    h = 0.35 + 0.4 * zuf(z + e.farbe.rg * 91.0);
    c = vec4f(vec3f(0.80 + 0.34 * (h - 0.35) / 0.4), 1.0);
    let hx = zuf(z + vec2f(1.0, 0.0) + e.farbe.rg * 91.0) - zuf(z - vec2f(1.0, 0.0) + e.farbe.rg * 91.0);
    let hy = zuf(z + vec2f(0.0, 1.0) + e.farbe.rg * 91.0) - zuf(z - vec2f(0.0, 1.0) + e.farbe.rg * 91.0);
    let q = dx.x * dy.y - dx.y * dy.x;
    if (abs(q) > 1e-12) { n = normalize(n - (normalize((px * dy.y - py * dx.y) / q) * hx + normalize((py * dx.x - px * dy.x) / q) * hy) * 0.10); }
  }
  let alb = c.rgb * linear(e.farbe.rgb);
  // Rauheitskarte: helle Stellen sind etwas glatter.
  let rau = clamp(e.stoff.y + (0.5 - h) * 0.35 * smoothstep(0.02, 0.4, e.stoff.y), 0.04, 1.0);
  var glut = e.stoff.x;
  if (e.rect.z > 0.0 && art < 6.5) { glut *= smoothstep(0.10, 0.75, h) * (0.4 + h); }
  return GAus(vec4f(alb, glut), vec4f(n, rau));
}

// Ein einziger ungültiger Bildpunkt würde sich über den Bloom ins ganze Bild fressen.
// Geprüft werden die Bits, weil Treiber `x != x` wegkürzen dürfen.
fn heil1(x: f32) -> f32 { if ((bitcast<u32>(x) & 0x7f800000u) == 0x7f800000u) { return 0.0; } return clamp(x, 0.0, 500.0); }
fn heil(c: vec3f) -> vec3f { return vec3f(heil1(c.r), heil1(c.g), heil1(c.b)); }
// ---- Vollbild ----
struct Voll { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn vs_voll(@builtin(vertex_index) i: u32) -> Voll {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Voll(vec4f(p * 2.0 - 1.0, 0.0, 1.0), vec2f(p.x, 1.0 - p.y));
}
fn ort(uv: vec2f, d: f32) -> vec3f {
  let q = u.inv * vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
  return q.xyz / q.w;
}

// ---- Umgebungsverdeckung: wie viel vom Himmel über einem Punkt frei ist ----
@fragment fn fs_ao(e: Voll) -> @location(0) vec4f {
  let gr = vec2f(textureDimensions(tiefe));
  let c = vec2i(e.uv * gr);
  let d = textureLoad(tiefe, c, 0);
  if (d >= 1.0) { return vec4f(1.0); }
  let p = ort(e.uv, d);
  let n = textureLoad(t1, c, 0).xyz;
  let zu = u.auge.xyz - p;
  let weit = length(zu);
  let r = 0.75;
  let dreh = korn(e.pos.xy) * 6.2832;
  var s = 0.0;
  let bild = r * u.gr.w * 0.5 * u.gr.z / max(weit, 0.4);
  const N = 20;
  for (var i = 0; i < N; i++) {
    let f = (f32(i) + 0.5) / f32(N);
    let w = dreh + f * 6.2832 * 5.0;
    let q = e.uv + vec2f(cos(w), sin(w)) * f * r * abs(u.misc2.z) * vec2f(u.gr.w / u.gr.z, 1.0) / max(weit, 0.4);
    if (any(q < vec2f(0.0)) || any(q > vec2f(1.0))) { continue; }
    let dq = textureLoad(tiefe, vec2i(q * gr), 0);
    if (dq >= 1.0) { continue; }
    let v = ort(q, dq) - p;
    let l = length(v);
    s += max(dot(n, v / max(l, 0.001)) - 0.12, 0.0) * smoothstep(r * 1.6, r * 0.2, l);
  }
  return vec4f(vec3f(clamp(1.0 - s * 2.6 / f32(N), 0.0, 1.0)), 1.0);
}
fn ao_weich(uv: vec2f, d: f32) -> f32 {
  let gr = vec2f(textureDimensions(t2));
  let c = vec2i(uv * gr);
  let lz = 1.0 / max(1.0 - d, 1e-5);
  var s = 0.0; var g = 0.0;
  for (var i = -2; i < 3; i++) { for (var j = -2; j < 3; j++) {
    let q = clamp(c + vec2i(i, j), vec2i(0), vec2i(gr) - 1);
    let dq = textureLoad(tiefe, vec2i((vec2f(q) + 0.5) / gr * vec2f(textureDimensions(tiefe))), 0);
    let w = exp(-abs(1.0 / max(1.0 - dq, 1e-5) - lz) / lz * 60.0) + 0.001;
    s += textureLoad(t2, q, 0).r * w; g += w;
  } }
  return s / g;
}

// ---- Licht ----
fn spirale(i: i32, n: i32, dreh: f32) -> vec2f {
  let r = sqrt((f32(i) + 0.5) / f32(n)); let w = f32(i) * 2.39996 + dreh;
  return vec2f(cos(w), sin(w)) * r;
}
const NAHE = 0.06; const WEITE = 40.0;
fn wtiefe(d: vec3f) -> f32 {
  let m = max(max(abs(d.x), abs(d.y)), abs(d.z));
  return WEITE / (WEITE - NAHE) - WEITE * NAHE / (WEITE - NAHE) / m;
}
// Schatten des Feuers. Erst suchen, wie weit der Gegenstand davor weg ist: je weiter, desto weicher.
fn feuerschatten(p: vec3f, n: vec3f, dreh: f32) -> f32 {
  let v = p + n * 0.045 - u.feuer.xyz;
  let l = length(v);
  if (l > WEITE) { return 1.0; }
  let r = v / l;
  let a = normalize(cross(r, select(vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), abs(r.y) > 0.9)));
  let b = cross(r, a);
  let soll = wtiefe(v);
  var davor = 0.0; var zahl = 0.0;
  for (var i = 0; i < 10; i++) {
    let o = spirale(i, 10, dreh) * 0.10;
    let q = textureSampleLevel(wuerfel, nah, r + a * o.x + b * o.y, 0);
    if (q < soll - 0.0004) {
      davor += WEITE * NAHE / (WEITE - NAHE) / (WEITE / (WEITE - NAHE) - q); zahl += 1.0;
    }
  }
  if (zahl < 0.5) { return 1.0; }
  let halb = clamp((l - davor / zahl) / max(l, 0.1) * u.feuer.w / max(davor / zahl, 0.2), 0.006, 0.16);
  var s = 0.0;
  for (var i = 0; i < 24; i++) {
    let o = spirale(i, 24, dreh) * halb;
    s += textureSampleCompareLevel(wuerfel, vergl, r + a * o.x + b * o.y, soll - 0.0003);
  }
  return s / 24.0;
}
fn mondschatten(p: vec3f, n: vec3f, dreh: f32, zahl: i32) -> f32 {
  let q = u.mvp * vec4f(p + n * 0.07, 1.0);
  let uv = vec2f(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
  if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) || q.z > 1.0) { return 1.0; }
  var s = 0.0;
  for (var i = 0; i < zahl; i++) {
    s += textureSampleCompareLevel(mondbild, vergl, uv + spirale(i, zahl, dreh) * u.mond.w / u.mondf.w, q.z - 0.0009);
  }
  return s / f32(zahl);
}
// Cook-Torrance mit GGX: Streulicht und Glanz nach Rauheit.
fn brdf(alb: vec3f, n: vec3f, v: vec3f, l: vec3f, rau: f32) -> vec3f {
  let nl = max(dot(n, l), 0.0);
  if (nl <= 0.0) { return vec3f(0.0); }
  let h = normalize(v + l);
  let nv = max(dot(n, v), 0.001); let nh = max(dot(n, h), 0.0);
  let a = max(rau * rau, 0.004); let a2 = a * a;
  let q = nh * nh * (a2 - 1.0) + 1.0;
  let d = a2 / (3.14159 * q * q);
  let k = (rau + 1.0) * (rau + 1.0) / 8.0;
  let g = 1.0 / ((nv * (1.0 - k) + k) * (nl * (1.0 - k) + k)) * 0.25;
  let f = 0.04 + 0.96 * pow(1.0 - saturate(dot(h, v)), 5.0);
  return (alb / 3.14159 * (1.0 - f) + min(d * g * f, 40.0)) * nl;
}

fn sternhimmel(r: vec3f, zeit: f32) -> vec3f {
  let q = r * 95.0; let i = floor(q); let z = zuf3(i);
  if (z < 0.985) { return vec3f(0.0); }
  let m = fract(q) - 0.5;
  let a = smoothstep(0.30, 0.0, length(m)) * (z - 0.985) * 66.0;
  return vec3f(0.85, 0.92, 1.0) * a * (0.7 + 0.3 * sin(zeit * (1.0 + 3.0 * zuf3(i + 5.0)) + z * 900.0)) * 1.3;
}
fn nordlicht(r: vec3f, zeit: f32) -> vec3f {
  if (r.y < 0.02) { return vec3f(0.0); }
  var s = vec3f(0.0);
  // Durch die Vorhänge hindurchgehen, von unten grün nach oben violett.
  for (var i = 0; i < 22; i++) {
    let h = 1.0 + f32(i) * 0.075;
    let p = r.xz / (r.y + 0.16) * h;
    let w = vec2f(p.x * 0.55 + zeit * 0.012, p.y * 0.9 + sin(p.x * 0.9 + zeit * 0.05) * 0.55);
    let band = pow(1.0 - abs(rausch(w * 1.15) * 2.0 - 1.0), 9.0) * (0.35 + rausch(vec2f(p.x * 5.0 + zeit * 0.11, p.y * 0.6)) * 0.9);
    let f = f32(i) / 21.0;
    s += mix(mix(vec3f(0.08, 1.0, 0.45), vec3f(0.05, 0.65, 0.85), smoothstep(0.1, 0.5, f)), vec3f(0.55, 0.16, 0.95), smoothstep(0.45, 1.0, f)) * band * exp(-f * 2.1);
  }
  return s * 0.075 * smoothstep(0.02, 0.22, r.y);
}
fn himmel(r: vec3f, scharf: bool) -> vec3f {
  let zeit = u.auge.w;
  if (u.misc.x > 1.5) {
    let t = pow(max(-r.y, 0.0), 3.0);
    return u.nebel.rgb * 0.6 + vec3f(1.0, 0.86, 0.58) * t * u.misc2.w * 6.0;
  }
  if (u.misc.x > 0.5) { return u.nebel.rgb * (0.7 + 0.5 * r.y); }
  let y = max(r.y, 0.0);
  var c = mix(vec3f(0.030, 0.052, 0.135), vec3f(0.0035, 0.006, 0.022), pow(min(y * 1.7, 1.0), 0.55));
  if (scharf) { c += sternhimmel(r, zeit) * smoothstep(0.03, 0.25, y); }
  c += nordlicht(r, zeit);
  let m = dot(r, u.mond.xyz);
  c += vec3f(0.62, 0.72, 1.0) * (pow(max(m, 0.0), 900.0) * 0.5 + pow(max(m, 0.0), 24.0) * 0.045);
  if (scharf) { c += vec3f(0.95, 0.97, 1.0) * smoothstep(0.99915, 0.99935, m) * (2.2 - 0.9 * rausch(r.xz * 80.0)); }
  // Ferne Bergkette.
  let w = atan2(r.x, r.z);
  for (var i = 0; i < 2; i++) {
    let b = 0.035 + f32(1 - i) * 0.035 + 0.075 * fbm(vec2f(w * (3.0 + f32(i) * 2.0) + f32(i) * 9.0, 0.5));
    let kante = smoothstep(b + 0.002, b - 0.002, r.y);
    let schnee = smoothstep(b - 0.05, b, r.y + 0.03 * rausch(vec2f(w * 60.0, r.y * 90.0)));
    c = mix(c, mix(vec3f(0.012, 0.022, 0.055), vec3f(0.050, 0.075, 0.150), schnee) * (1.0 - f32(i) * 0.35), kante);
  }
  return c;
}

@fragment fn fs_licht(e: Voll) -> @location(0) vec4f {
  let c = vec2i(e.pos.xy);
  let d = textureLoad(tiefe, c, 0);
  let p = ort(e.uv, d);
  let zu = u.auge.xyz - p;
  let v = normalize(zu);
  if (d >= 1.0) { return vec4f(himmel(-v, true), 1.0); }
  let g0 = textureLoad(t0, c, 0); let g1 = textureLoad(t1, c, 0);
  let alb = g0.rgb; let n = normalize(g1.xyz); let rau = g1.w;
  let ao = pow(ao_weich(e.uv, d), u.ambient.w);
  let dreh = korn(e.pos.xy) * 6.2832;
  var s = vec3f(0.0);

  let f = u.feuer.xyz - p; let fl = length(f);
  let kraft = 1.0 / (1.1 + fl * fl) * pow(saturate(1.0 - pow(fl / u.feuerf.w, 4.0)), 2.0);
  if (hell(u.feuerf.rgb) > 0.0) {
    s += brdf(alb, n, v, f / fl, max(rau, 0.12)) * u.feuerf.rgb * kraft * feuerschatten(p, n, dreh);
    // Was vom Boden und den Wänden zurückgeworfen wird.
    s += alb * u.feuerf.rgb * kraft * 0.030 * ao;
  }
  if (hell(u.mondf.rgb) > 0.0) {
    s += brdf(alb, n, v, u.mond.xyz, max(rau, 0.08)) * u.mondf.rgb * mondschatten(p, n, dreh, 14);
  }
  for (var i = 0; i < i32(u.misc2.y); i++) {
    let o = u.lampen[i * 2]; let q = o.xyz - p; let l = length(q);
    let a = pow(saturate(1.0 - pow(l / o.w, 4.0)), 2.0) / (0.25 + l * l);
    if (a > 0.0005) { s += (brdf(alb, n, v, q / l, max(rau, 0.15)) + alb * 0.03) * u.lampen[i * 2 + 1].rgb * a * mix(ao, 1.0, 0.3); }
  }
  let oben = 0.5 + 0.5 * n.y;
  s += alb * u.ambient.rgb * mix(0.45, 1.0, oben) * ao;
  s += alb * g0.a * 3.2;
  return vec4f(heil(s), 1.0);
}

// ---- Lichtstrahlen: das Licht, das die Luft selbst streut ----
@fragment fn fs_strahlen(e: Voll) -> @location(0) vec4f {
  let gr = vec2f(textureDimensions(tiefe));
  let d = textureLoad(tiefe, vec2i(e.uv * gr), 0);
  let p = ort(e.uv, d);
  let a = u.auge.xyz; let v = p - a;
  let l = min(length(v), 30.0); let r = normalize(v);
  const N = 36;
  let schritt = l / f32(N);
  var t = schritt * korn(e.pos.xy + 3.0);
  var s = vec3f(0.0); var durch = 1.0;
  for (var i = 0; i < N; i++) {
    let q = a + r * t;
    let dichte = u.nebel.a * exp(-max(q.y, 0.0) * select(0.16, 0.0, u.misc.x > 0.5)) * (0.65 + 0.7 * rausch(q.xz * 0.5 + vec2f(u.auge.w * 0.12, q.y * 0.7)));
    var licht = u.nebel.rgb * 0.7;
    let f = u.feuer.xyz - q; let fl = length(f);
    if (hell(u.feuerf.rgb) > 0.0) {
      let c = dot(r, f / fl);
      let ph = 0.079 * (1.0 - 0.16) / pow(1.16 - 0.8 * c, 1.5) + 0.03;
      let sch = textureSampleCompareLevel(wuerfel, vergl, -f / fl, wtiefe(-f) - 0.0004);
      licht += u.feuerf.rgb * ph * sch / (0.6 + fl * fl);
    }
    if (hell(u.mondf.rgb) > 0.0) {
      let m = u.mvp * vec4f(q, 1.0);
      let uv = vec2f(m.x * 0.5 + 0.5, 0.5 - m.y * 0.5);
      var sch = 1.0;
      if (all(uv > vec2f(0.0)) && all(uv < vec2f(1.0)) && m.z < 1.0) { sch = textureSampleCompareLevel(mondbild, vergl, uv, m.z - 0.001); }
      let c = dot(r, u.mond.xyz);
      licht += u.mondf.rgb * sch * (0.05 + 0.079 * (1.0 - 0.36) / pow(1.36 - 1.2 * c, 1.5));
    }
    for (var j = 0; j < i32(u.misc2.y); j++) {
      let o = u.lampen[j * 2].xyz - q; let ll = dot(o, o);
      licht += u.lampen[j * 2 + 1].rgb * 0.045 / (0.5 + ll) * step(ll, u.lampen[j * 2].w * u.lampen[j * 2].w);
    }
    let ab = exp(-dichte * schritt);
    s += durch * licht * (1.0 - ab) * u.misc.w;
    durch *= ab;
    t += schritt;
  }
  return vec4f(heil(s), heil1(durch));
}

// ---- Spiegelungen auf Eis, dann die Lichtstrahlen darüber ----
@fragment fn fs_spiegel(e: Voll) -> @location(0) vec4f {
  let c = vec2i(e.pos.xy);
  var farbe = textureLoad(t0, c, 0).rgb;
  let d = textureLoad(tiefe, c, 0);
  let g1 = textureLoad(t1, c, 0);
  if (d < 1.0 && g1.w < 0.42) {
    let p = ort(e.uv, d);
    let n = normalize(g1.xyz); let v = normalize(p - u.auge.xyz);
    let r = normalize(reflect(v, n));
    let fr = 0.05 + 0.95 * pow(1.0 - saturate(dot(-v, n)), 5.0);
    var bild = himmel(normalize(vec3f(r.x, abs(r.y), r.z)), false);
    var schritt = 0.10; var t = schritt * (0.5 + korn(e.pos.xy));
    for (var i = 0; i < 40; i++) {
      let q = p + n * 0.02 + r * t;
      let s = u.vp * vec4f(q, 1.0);
      if (s.w < 0.06) { break; }
      let uv = vec2f(s.x / s.w * 0.5 + 0.5, 0.5 - s.y / s.w * 0.5);
      if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0))) { break; }
      let dq = textureLoad(tiefe, vec2i(uv * u.gr.xy), 0);
      if (dq < 1.0) {
        let hin = length(ort(uv, dq) - u.auge.xyz); let ich = length(q - u.auge.xyz);
        if (ich > hin && ich - hin < 0.35 + schritt) {
          let rand = smoothstep(0.0, 0.08, min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y)));
          bild = mix(bild, min(textureSampleLevel(t0, lin, uv, 0.0).rgb, vec3f(6.0)), rand);
          break;
        }
      }
      schritt *= 1.10; t += schritt;
    }
    farbe += bild * fr * smoothstep(0.42, 0.12, g1.w);
  }
  var st = vec4f(0.0);
  let hp = 1.0 / vec2f(textureDimensions(t2));
  for (var i = 0; i < 4; i++) { for (var j = 0; j < 4; j++) {
    st += textureSampleLevel(t2, lin, e.uv + (vec2f(f32(i), f32(j)) - 1.5) * hp, 0.0);
  } }
  st /= 16.0;
  return vec4f(heil(farbe * st.a + st.rgb), 1.0);
}

// ---- Flammen, Schein, Schnee: durchsichtig, vorher sortiert ----
@fragment fn fs_durch(e: Aus) -> @location(0) vec4f {
  let art = e.stoff.z; let zeit = u.auge.w;
  let f = linear(e.farbe.rgb);
  if (art < 2.5) {
    // Flamme: Rauschen, das nach oben zieht, in kleinen Pixeln wie im Spiel.
    let q = floor(e.uv * vec2f(22.0, 30.0)) / vec2f(22.0, 30.0);
    let x = q.x * 2.0 - 1.0; let y = 1.0 - q.y;
    let same = e.stoff.w * 17.0;
    let wind = (fbm(vec2f(y * 2.2 - zeit * 1.9, same)) - 0.5) * 0.75 * y;
    let zunge = fbm(vec2f((x + wind) * 2.6 + same, y * 2.6 - zeit * 2.6));
    let form = 1.0 - pow(abs(x + wind) / (0.80 * pow(1.0 - y * 0.92, 0.62) + 0.02), 2.0);
    let k = form * 0.95 + zunge * 1.15 - 0.62 - y * 0.62;
    if (k < 0.02 || e.uv.y > 0.985) { discard; }
    let s = floor(saturate(k * 1.5) * 6.0) / 6.0;
    var c = mix(vec3f(0.95, 0.07, 0.010), vec3f(1.0, 0.30, 0.030), smoothstep(0.0, 0.35, s));
    c = mix(c, vec3f(1.0, 0.62, 0.14), smoothstep(0.30, 0.68, s));
    c = mix(c, vec3f(1.0, 0.90, 0.55), smoothstep(0.66, 1.0, s));
    return vec4f(c * (0.75 + 2.6 * s * s) * e.stoff.x, 0.80) * e.farbe.a;
  }
  if (art < 3.5) {
    let r = length(e.uv * 2.0 - 1.0);
    let a = pow(saturate(1.0 - r), 2.2) * e.farbe.a;
    return vec4f(f * a * e.stoff.x, 0.0);
  }
  if (art < 5.5) {
    // Portal: ruhig fließendes Licht.
    let q = e.uv * 2.0 - 1.0;
    let w = fbm(e.uv * 3.0 + vec2f(zeit * 0.10, -zeit * 0.16)) + 0.5 * fbm(e.uv * 7.0 - vec2f(zeit * 0.2, zeit * 0.1));
    let rand = smoothstep(0.55, 1.0, max(abs(q.x), abs(q.y)));
    let a = (0.30 + 0.45 * w * w + 0.9 * rand) * e.farbe.a;
    return vec4f(f * a * e.stoff.x, 0.35 * e.farbe.a);
  }
  if (art < 6.5) {
    // Rauch.
    let r = length(e.uv * 2.0 - 1.0);
    let a = saturate(1.0 - r) * (0.4 + 0.9 * fbm(e.uv * 4.0 + e.stoff.w * 9.0)) * e.farbe.a;
    return vec4f(f * a * e.stoff.x, a);
  }
  return vec4f(f * e.stoff.x * e.farbe.a, e.farbe.a);
}

// ---- Bloom ----
@fragment fn fs_schwelle(e: Voll) -> @location(0) vec4f {
  let p = 1.0 / vec2f(textureDimensions(t0));
  var s = vec3f(0.0); var g = 0.0;
  for (var i = 0; i < 4; i++) {
    let o = vec2f(f32(i % 2) * 2.0 - 1.0, f32(i / 2) * 2.0 - 1.0) * p;
    let c = heil(textureSampleLevel(t0, lin, e.uv + o, 0.0).rgb);
    let w = 1.0 / (1.0 + hell(c)); s += c * w; g += w;
  }
  let c = s / g; let h = max(max(c.r, c.g), c.b);
  return vec4f(c * max(h - 0.55, 0.0) / max(h, 0.0001), 1.0);
}
@fragment fn fs_runter(e: Voll) -> @location(0) vec4f {
  let p = 1.0 / vec2f(textureDimensions(t0));
  var s = textureSampleLevel(t0, lin, e.uv, 0.0).rgb * 4.0;
  for (var i = 0; i < 4; i++) { s += textureSampleLevel(t0, lin, e.uv + vec2f(f32(i % 2) * 2.0 - 1.0, f32(i / 2) * 2.0 - 1.0) * p, 0.0).rgb; }
  return vec4f(s / 8.0, 1.0);
}
@fragment fn fs_hoch(e: Voll) -> @location(0) vec4f {
  let p = 1.0 / vec2f(textureDimensions(t0));
  var s = vec3f(0.0);
  for (var i = -1; i < 2; i++) { for (var j = -1; j < 2; j++) {
    s += textureSampleLevel(t0, lin, e.uv + vec2f(f32(i), f32(j)) * p, 0.0).rgb * f32((2 - abs(i)) * (2 - abs(j)));
  } }
  return vec4f(s / 16.0, 1.0);
}

// ---- Entwicklung: Belichtung, ACES, Randabdunkelung ----
fn aces(x: vec3f) -> vec3f {
  let a = mat3x3f(vec3f(0.59719, 0.07600, 0.02840), vec3f(0.35458, 0.90834, 0.13383), vec3f(0.04823, 0.01566, 0.83777)) * x;
  let b = (a * (a + 0.0245786) - 0.000090537) / (a * (0.983729 * a + 0.4329510) + 0.238081);
  return saturate(mat3x3f(vec3f(1.60475, -0.10208, -0.00327), vec3f(-0.53108, 1.10813, -0.07276), vec3f(-0.07367, -0.00605, 1.07602)) * b);
}
fn entwickle(uv: vec2f) -> vec3f {
  let c = heil(textureSampleLevel(t0, lin, uv, 0.0).rgb);
  let b = textureSampleLevel(t1, lin, uv, 0.0).rgb;
  let q = uv * 2.0 - 1.0;
  return aces((c + b * u.misc.z) * u.misc.y * (1.0 - 0.22 * pow(dot(q, q) * 0.5, 1.4)));
}
@fragment fn fs_fertig(e: Voll) -> @location(0) vec4f {
  // Jedes Teilbild einzeln entwickeln: so bleiben auch grelle Kanten glatt.
  let p = 0.25 / u.lampen[31].xy;
  var s = vec3f(0.0);
  for (var i = 0; i < 4; i++) { s += entwickle(e.uv + vec2f(f32(i % 2) * 2.0 - 1.0, f32(i / 2) * 2.0 - 1.0) * p); }
  s /= 4.0;
  s = select(1.055 * pow(s, vec3f(1.0 / 2.4)) - 0.055, s * 12.92, s <= vec3f(0.0031308));
  return vec4f(s + (korn(e.pos.xy) - 0.5) / 255.0, 1.0);
}
"#;
