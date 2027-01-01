//! Resource-pack Polytone compatibility augmentation layer.
//!
//! Runs whenever Horizon composes or reloads resource packs (`compose_root`), returning a
//! virtual overlay of synthesized/adapted files layered over the merged pack source:
//!
//! 1. `polytone/global_expressions/**.json` -> loaded and expanded for `g.value('...')`.
//! 2. `polytone/colormaps/**.json`:
//!    - `color_modifier.color` biome-index colormaps (e.g. `haze/*`) -> synthesized into real
//!      PNG strips + `biome_id` `.json` so Horizon's native `Colormap::load` reads them everywhere.
//!    - Expression-only colormaps -> expanded (with `o.biomeIndex(...)`) and inlined into
//!      `biome_modifiers`, `dimension_modifiers`, and `fluid_modifiers`.
//!    - PNG-backed colormap `x_axis`/`y_axis` expressions -> expanded for `g.value(...)` & `FrameHost`.
//! 3. Inline colormap objects inside `colors.json` (`biome_colors.*`), `block_modifiers`,
//!    `fluid_modifiers`, `custom_particles`, and `particle_modifiers` -> extracted into real
//!    `assets/polytone_plus/polytone/colormaps/inline_cm_<n>.{json,png}` files.
//! 4. `polytone/post_shaders/**.json` -> mirrored into `polytone/post_chains/**.json`
//!    (with `g.value(...)` and `FrameHost` compatibility rewrites).
//! 5. `assets/minecraft/post_effect/end_of_frame.json` + `polytone/shader_modifiers/post/**.json`
//!    -> synthesized into `assets/polytone_plus/polytone/post_chains/end_of_frame.json`, plus
//!    `shader_modifiers/core/text.json` expression expansion and `screenquad.vsh` aliasing.
//! 6. Core shaders (`shaders/core/{sky,stars,block,entity,item,particle}.{vsh,fsh}` and their
//!    `#include`d headers) -> unsupported extra Polytone uniform blocks converted to safe
//!    local constants, and duplicate `opaqueCelestials` neutralized in sky shaders.
//! 7. `custom_particles`, `particle_modifiers`, `entity_modifiers`, `block_modifiers`,
//!    `biome_modifiers`, `dimension_modifiers`, and `colors.json` (`particle.*`) -> expressions,
//!    numeric colormaps, object `rotation_mode`, procedural wind markers, and GPU rain adapted.
//! 8. `polytone/sound_events.csv` -> missing sound events with `.ogg` assets added to `sounds.json`.
//! 9. `polytone/fluid_modifiers/**.json` -> non-flat `fog_colormap` IDs / inline colormaps /
//!    expression-only colormaps and `fog_radius` expressions forwarded to `dimension_modifiers`.
//! 10. `polytone/lightmaps/**.png` -> bridged to `assets/minecraft/optifine/lightmap/world{0,-1,1}.png`.
//! 11. `optifine/color.properties` -> bridged to `polytone/color.properties` when absent.
//! 12. `polytone/block_modifiers/**.json` -> `sound_type` and `map_color` overrides compiled
//!     into the active runtime table for Horizon's block sound and map color hooks.

use crate::block_mods::{self, BlockModifierTable};
use crate::expr_rewrite::{
    BiomeIdMappers, GlobalExpressions, expand_biome_index, rewrite_frame_expr,
    rewrite_particle_expr, rewrite_particle_field_expr,
};
use crate::glsl_compat::sanitize_core_shader;
use crate::json::Json;
use crate::png_encode::encode_rgb_strip_png;
use crate::target::{implicit_id, is_ignored, normalize_id};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::RwLock;

/// Custom particle IDs in the active resource pack that bypass Horizon's `particles:2`
/// (Minimal) filter and 32-block spawn limiter with unlimited range:
/// - custom particles with `"force_spawn": true`, and
/// - invisible emitter particles (`"render_type": "invisible"` with non-empty `particle_emitters`).
static FORCE_SPAWN_PARTICLES: RwLock<BTreeSet<String>> = RwLock::new(BTreeSet::new());

/// All Polytone custom particle IDs defined by the active resource pack. These bypass
/// Horizon's `particles:2` (Minimal) filter within 64 blocks (`4096.0` squared) so pack
/// ambience remains visible even under `Particles: Minimal`, and distant spawners are not clipped.
static CUSTOM_PARTICLES: RwLock<BTreeSet<String>> = RwLock::new(BTreeSet::new());

const CUSTOM_PARTICLE_MAX_DIST_SQ: f64 = 64.0 * 64.0;

/// Returns `true` if `particle_id` should bypass Horizon's spawn limiter / Minimal filter
/// at squared distance `distance_sq` from the camera.
pub fn should_bypass_particle_limiter(particle_id: &str, distance_sq: f64) -> bool {
    if FORCE_SPAWN_PARTICLES
        .read()
        .is_ok_and(|set| set.contains(particle_id))
    {
        return true;
    }
    distance_sq <= CUSTOM_PARTICLE_MAX_DIST_SQ
        && CUSTOM_PARTICLES
            .read()
            .is_ok_and(|set| set.contains(particle_id))
}

/// Returns `true` if `particle_id` is in the unlimited-range force-spawn set.
pub fn should_force_spawn_particle(particle_id: &str) -> bool {
    FORCE_SPAWN_PARTICLES
        .read()
        .is_ok_and(|set| set.contains(particle_id))
}

fn set_particle_sets(force_spawn: BTreeSet<String>, all_custom: BTreeSet<String>) {
    if let Ok(mut guard) = FORCE_SPAWN_PARTICLES.write() {
        *guard = force_spawn;
    }
    if let Ok(mut guard) = CUSTOM_PARTICLES.write() {
        *guard = all_custom;
    }
}

struct InlineColormapEmitter {
    next_id: usize,
}

impl InlineColormapEmitter {
    fn new() -> Self {
        Self { next_id: 0 }
    }

    /// Materializes an inline Polytone colormap JSON object into
    /// `assets/polytone_plus/polytone/colormaps/inline_cm_<n>.{json,png}` and returns its
    /// namespaced colormap ID (`polytone_plus:inline_cm_<n>`).
    fn materialize<F: Fn(&str) -> Option<Vec<u8>>>(
        &mut self,
        obj: &BTreeMap<String, Json>,
        globals: &GlobalExpressions,
        biome_mappers: &BiomeIdMappers,
        read: &F,
        overlay: &mut BTreeMap<String, Vec<u8>>,
    ) -> Option<String> {
        // Check if this is a biome-index `color_modifier` colormap first.
        let idx = self.next_id;
        self.next_id += 1;
        let name = format!("inline_cm_{idx}");
        let cm_id = format!("polytone_plus:{name}");
        let json_path = format!("assets/polytone_plus/polytone/colormaps/{name}.json");
        let png_path = format!("assets/polytone_plus/polytone/colormaps/{name}.png");

        if let Some((png_bytes, synth_json)) =
            synthesize_color_modifier_entry(obj, biome_mappers)
        {
            overlay.insert(png_path, png_bytes);
            overlay.insert(json_path, synth_json.to_json_string().into_bytes());
            return Some(cm_id);
        }

        // Resolve PNG bytes from `texture_path` (if provided) or a 1x1 `default_color` / white PNG.
        let png_bytes = obj
            .get("texture_path")
            .and_then(Json::as_str)
            .and_then(|tp| read_texture_path_png(tp, read))
            .or_else(|| {
                let rgb = obj
                    .get("default_color")
                    .and_then(parse_color_json)
                    .unwrap_or(0xFF_FFFF);
                encode_rgb_strip_png(&[rgb])
            })?;

        let mut cleaned = obj.clone();
        rewrite_colormap_axes(&mut cleaned, globals, biome_mappers);
        overlay.insert(png_path, png_bytes);
        overlay.insert(json_path, Json::Object(cleaned).to_json_string().into_bytes());
        Some(cm_id)
    }
}

/// Inspects the merged resource-pack file list and returns virtual overlay files
/// (`relative_path -> bytes`) to layer on top of Horizon's `ResourceSource`.
pub fn augment_resource_pack<F>(files: &[String], read: F) -> BTreeMap<String, Vec<u8>>
where
    F: Fn(&str) -> Option<Vec<u8>>,
{
    let file_set: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    let mut overlay: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut inline_cm = InlineColormapEmitter::new();

    // 1. Collect all `polytone/global_expressions/**.json`.
    let mut globals = GlobalExpressions::default();
    for path in files {
        if is_polytone_kind(path, "global_expressions")
            && let Some(json) = read_json(&read, path)
        {
            globals.insert_from_path(path, &json);
        }
    }

    // 1b. Collect `polytone/biome_id_mappers/**.json`, synthesize real PNGs for `color_modifier`
    //     colormaps, rewrite PNG colormap axis expressions, and collect expression-only colormaps.
    let biome_mappers = collect_biome_id_mappers(files, &read);
    augment_colormaps(files, &file_set, &globals, &biome_mappers, &read, &mut overlay);
    let expr_colormaps =
        collect_expression_colormaps(files, &file_set, &globals, &biome_mappers, &read);

    // 2. Collect all `polytone/shader_modifiers/**.json`, keyed by `<ns>:<shader_path>`.
    let mut shader_modifiers: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for path in files {
        if let Some(shader_id) = implicit_id(path, "shader_modifiers")
            && let Some(json) = read_json(&read, path)
            && !is_ignored(&json)
            && let Some(obj) = json.as_object()
        {
            let mut uniforms = BTreeMap::new();
            let mut changed_text_mod = false;
            for (k, v) in obj {
                if k == "polytone_ignore" || k == "polytone_condition" {
                    continue;
                }
                if let Some(expr) = json_to_expr_string(v) {
                    if let Some(rewritten) = rewrite_frame_expr(&expr, &globals) {
                        uniforms.insert(k.clone(), rewritten);
                        changed_text_mod = true;
                    } else {
                        uniforms.insert(k.clone(), expr);
                    }
                }
            }
            if !uniforms.is_empty() {
                // Rewrite `shader_modifiers/core/text.json` into the overlay when `g.value(...)`
                // or frame methods were expanded so Horizon's built-in `core_text` sees them.
                if path == "assets/minecraft/polytone/shader_modifiers/core/text.json"
                    && changed_text_mod
                {
                    let map: BTreeMap<String, Json> = uniforms
                        .iter()
                        .map(|(k, v)| (k.clone(), Json::String(v.clone())))
                        .collect();
                    overlay.insert(path.clone(), Json::Object(map).to_json_string().into_bytes());
                }
                shader_modifiers.insert(shader_id, uniforms);
            }
        }
    }

    // 3. Mirror `polytone/post_shaders/**.json` into `polytone/post_chains/**.json`,
    //    and adapt any existing `post_chains/**.json` using missing FrameHost methods.
    for path in files {
        if is_polytone_kind(path, "post_shaders")
            && let Some(mut json) = read_json(&read, path)
        {
            if is_ignored(&json) {
                continue;
            }
            rewrite_post_chain_json(&mut json, &globals);
            let target_path = path.replacen("/polytone/post_shaders/", "/polytone/post_chains/", 1);
            if !file_set.contains(target_path.as_str()) {
                overlay.insert(target_path, json.to_json_string().into_bytes());
            }
        } else if is_polytone_kind(path, "post_chains")
            && let Some(mut json) = read_json(&read, path)
            && !is_ignored(&json)
            && rewrite_post_chain_json(&mut json, &globals)
        {
            overlay.insert(path.clone(), json.to_json_string().into_bytes());
        }
    }

    // 4. Synthesize a Polytone post_chain for `assets/minecraft/post_effect/end_of_frame.json`
    //    (used by packs such as Visual Effects+ for lens flare / glare) if not already wired.
    let eof_path = "assets/minecraft/post_effect/end_of_frame.json";
    if file_set.contains(eof_path)
        && let Some(eof_json) = read_json(&read, eof_path)
        && !any_post_chain_targets(files, &overlay, &read, "minecraft:end_of_frame")
    {
        let mut uniforms = BTreeMap::new();
        if let Some(passes) = eof_json.get("passes").and_then(Json::as_array) {
            for pass in passes {
                for key in ["vertex_shader", "fragment_shader"] {
                    if let Some(shader) = pass.get(key).and_then(Json::as_str) {
                        let shader_id = normalize_id(shader);
                        if let Some(map) = shader_modifiers.get(&shader_id) {
                            for (u_name, u_expr) in map {
                                uniforms.insert(u_name.clone(), Json::String(u_expr.clone()));
                            }
                        }
                    }
                }
            }
        }
        let mut chain = BTreeMap::new();
        chain.insert(
            "post_chain".to_owned(),
            Json::String("minecraft:end_of_frame".to_owned()),
        );
        if !uniforms.is_empty() {
            chain.insert("expression_uniforms".to_owned(), Json::Object(uniforms));
        }
        overlay.insert(
            "assets/polytone_plus/polytone/post_chains/end_of_frame.json".to_owned(),
            Json::Object(chain).to_json_string().into_bytes(),
        );
    }

    // 4b. Minecraft 26.4 renamed `minecraft:core/screenquad` -> `minecraft:core/screentriangle`.
    //     Alias `assets/minecraft/shaders/core/screenquad.vsh` when any `post_effect/*.json`
    //     references `screenquad` and the file is absent.
    let screenquad_vsh = "assets/minecraft/shaders/core/screenquad.vsh";
    if !file_set.contains(screenquad_vsh) && any_post_effect_uses_screenquad(files, &read) {
        let bytes = read("assets/minecraft/shaders/core/screentriangle.vsh").unwrap_or_else(|| {
            b"#version 330\nlayout(location = 0) out vec2 texCoord;\nvoid main() {\n    texCoord = vec2((gl_VertexIndex << 1) & 2, gl_VertexIndex & 2);\n    gl_Position = vec4(texCoord * 2.0 - 1.0, 0.0, 1.0);\n}\n"
                .to_vec()
        });
        overlay.insert(screenquad_vsh.to_owned(), bytes);
    }

    // 5. Sanitize unsupported extra Polytone uniform blocks in core shaders (and any
    //    `#include`d shader headers they pull in), and neutralize duplicate sky celestials.
    for &(shader_path, allow_lighting) in &[
        ("assets/minecraft/shaders/core/sky.vsh", false),
        ("assets/minecraft/shaders/core/sky.fsh", false),
        ("assets/minecraft/shaders/core/stars.vsh", false),
        ("assets/minecraft/shaders/core/stars.fsh", false),
        ("assets/minecraft/shaders/core/block.vsh", true),
        ("assets/minecraft/shaders/core/block.fsh", true),
        ("assets/minecraft/shaders/core/entity.vsh", true),
        ("assets/minecraft/shaders/core/entity.fsh", true),
        ("assets/minecraft/shaders/core/item.vsh", true),
        ("assets/minecraft/shaders/core/item.fsh", true),
        ("assets/minecraft/shaders/core/particle.vsh", true),
        ("assets/minecraft/shaders/core/particle.fsh", true),
    ] {
        sanitize_shader_with_includes(
            shader_path,
            allow_lighting,
            &file_set,
            &read,
            &mut overlay,
            &mut BTreeSet::new(),
        );
    }

    // 5b. Adapt particle definitions whose sprite texture is a Polytone procedural shader
    //     marker (e.g. `wind/procedural56`) to use real sprite frames already shipped in the pack.
    let procedural_wind_replaced = adapt_procedural_wind_particle(&file_set, &read, &mut overlay);

    // 6. Adapt `custom_particles`, `particle_modifiers`, `entity_modifiers`, `block_modifiers`,
    //    `biome_modifiers`, `dimension_modifiers`, extract block `sound_type` / `map_color`
    //    overrides, and collect custom particle IDs for the `ParticleEngine::add_with` bypass.
    let mut parsed_block_mods: Vec<(String, Json)> = Vec::new();
    let mut force_spawn_ids: BTreeSet<String> = BTreeSet::new();
    let mut all_custom_ids: BTreeSet<String> = BTreeSet::new();
    for path in files {
        if is_polytone_kind(path, "custom_particles") {
            if let Some(mut json) = read_json(&read, path)
                && !is_ignored(&json)
            {
                let mut changed = false;
                if let Some(id) = implicit_id(path, "custom_particles") {
                    if is_force_spawn_or_emitter(&json) {
                        force_spawn_ids.insert(id.clone());
                    }
                    all_custom_ids.insert(id.clone());
                    if procedural_wind_replaced && id == "davidparticles:wind" {
                        changed |= adapt_procedural_wind_custom_particle(&mut json);
                    }
                }
                changed |= extract_inline_colormap_field(
                    &mut json,
                    "colormap",
                    true,
                    &mut inline_cm,
                    &globals,
                    &biome_mappers,
                    &read,
                    &mut overlay,
                );
                changed |= adapt_object_rotation_mode(&mut json);
                changed |= adapt_gpu_rain_particle(&mut json);
                changed |= rewrite_particle_json(&mut json, &globals);
                if changed {
                    overlay.insert(path.clone(), json.to_json_string().into_bytes());
                }
            }
        } else if is_polytone_kind(path, "particle_modifiers") {
            if let Some(mut json) = read_json(&read, path)
                && !is_ignored(&json)
            {
                let mut changed = extract_inline_colormap_field(
                    &mut json,
                    "colormap",
                    true,
                    &mut inline_cm,
                    &globals,
                    &biome_mappers,
                    &read,
                    &mut overlay,
                );
                changed |= rewrite_particle_modifier_json(&mut json, &globals);
                if changed {
                    overlay.insert(path.clone(), json.to_json_string().into_bytes());
                }
            }
        } else if is_polytone_kind(path, "entity_modifiers") {
            if let Some(mut json) = read_json(&read, path)
                && !is_ignored(&json)
                && rewrite_particle_json(&mut json, &globals)
            {
                overlay.insert(path.clone(), json.to_json_string().into_bytes());
            }
        } else if is_polytone_kind(path, "block_modifiers") {
            if let Some(mut json) = read_json(&read, path)
                && !is_ignored(&json)
            {
                let mut changed = extract_inline_colormap_field(
                    &mut json,
                    "colormap",
                    false,
                    &mut inline_cm,
                    &globals,
                    &biome_mappers,
                    &read,
                    &mut overlay,
                );
                changed |= rewrite_particle_json(&mut json, &globals);
                if changed {
                    overlay.insert(path.clone(), json.to_json_string().into_bytes());
                }
                parsed_block_mods.push((path.clone(), json));
            }
        } else if is_polytone_kind(path, "biome_modifiers") {
            if let Some(mut json) = read_json(&read, path)
                && !is_ignored(&json)
                && rewrite_attributes_json(&mut json, &globals, &expr_colormaps)
            {
                overlay.insert(path.clone(), json.to_json_string().into_bytes());
            }
        } else if is_polytone_kind(path, "dimension_modifiers")
            && let Some(mut json) = read_json(&read, path)
            && !is_ignored(&json)
        {
            let mut changed = forward_legacy_dimension_colormaps(&mut json);
            if rewrite_attributes_json(&mut json, &globals, &expr_colormaps) {
                changed = true;
            }
            if changed {
                overlay.insert(path.clone(), json.to_json_string().into_bytes());
            }
        }
    }

    // Publish active block sound_type & map_color overrides and particle sets atomically.
    let table = BlockModifierTable::from_entries(
        parsed_block_mods.iter().map(|(p, j)| (p.as_str(), j)),
    );
    block_mods::set_active(table);
    set_particle_sets(force_spawn_ids, all_custom_ids);

    // 7. Adapt `polytone/colors.json` (inline `biome_colors` colormaps & `particle.*` expressions)
    //    and bridge `assets/minecraft/optifine/color.properties` when absent.
    augment_colors_files(
        files,
        &file_set,
        &globals,
        &biome_mappers,
        &mut inline_cm,
        &read,
        &mut overlay,
    );

    // 8. Process `polytone/sound_events.csv` entries missing from `<namespace>/sounds.json`.
    augment_sound_events_csv(files, &file_set, &read, &mut overlay);

    // 9. Adapt `polytone/fluid_modifiers/**.json` inline colormaps, fog colormap IDs/expressions,
    //    and `fog_radius` expressions into `dimension_modifiers` where Horizon's flat reader skips them.
    augment_fluid_fog_modifiers(
        files,
        &globals,
        &biome_mappers,
        &expr_colormaps,
        &mut inline_cm,
        &read,
        &mut overlay,
    );

    // 10. Bridge Polytone `polytone/lightmaps/**.png` into Horizon's native OptiFine lightmap
    //     slots (`assets/minecraft/optifine/lightmap/world{0,-1,1}.png`) when absent.
    augment_polytone_lightmaps(files, &file_set, &read, &mut overlay);

    overlay
}

fn sanitize_shader_with_includes<F: Fn(&str) -> Option<Vec<u8>>>(
    shader_path: &str,
    allow_lighting: bool,
    file_set: &BTreeSet<&str>,
    read: &F,
    overlay: &mut BTreeMap<String, Vec<u8>>,
    visited: &mut BTreeSet<String>,
) {
    if !visited.insert(shader_path.to_owned()) || !file_set.contains(shader_path) {
        return;
    }
    let Some(bytes) = read(shader_path) else {
        return;
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return;
    };
    // Recursively inspect `#include <ns:path>` headers referenced by this shader.
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("#include") {
            let name = rest
                .trim()
                .trim_start_matches(['<', '"'])
                .trim_end_matches(['>', '"'])
                .trim();
            if !name.is_empty() {
                let (ns, inc_path) = name.split_once(':').unwrap_or(("minecraft", name));
                let inc_file = format!("assets/{ns}/shaders/include/{inc_path}");
                // Never touch vanilla's own standard include headers.
                let is_vanilla_std = ns == "minecraft"
                    && matches!(
                        inc_path,
                        "fog.glsl"
                            | "dynamictransforms.glsl"
                            | "projection.glsl"
                            | "globals.glsl"
                            | "light.glsl"
                            | "sample_lightmap.glsl"
                            | "matrix.glsl"
                            | "polytone_globals.glsl"
                    );
                if !is_vanilla_std {
                    sanitize_shader_with_includes(
                        &inc_file,
                        allow_lighting,
                        file_set,
                        read,
                        overlay,
                        visited,
                    );
                }
            }
        }
    }
    if let Some(fixed) = sanitize_core_shader(&text, allow_lighting) {
        overlay.insert(shader_path.to_owned(), fixed.into_bytes());
    }
}

fn is_polytone_kind(relative: &str, kind: &str) -> bool {
    implicit_id(relative, kind).is_some()
}

fn read_json<F: Fn(&str) -> Option<Vec<u8>>>(read: &F, path: &str) -> Option<Json> {
    let bytes = read(path)?;
    let text = String::from_utf8(bytes).ok()?;
    Json::parse(&text).ok()
}

fn json_to_expr_string(v: &Json) -> Option<String> {
    match v {
        Json::String(s) => Some(s.clone()),
        Json::Number(n) => Some(n.to_string()),
        Json::Bool(b) => Some(if *b { "1" } else { "0" }.to_owned()),
        _ => None,
    }
}

fn read_texture_path_png<F: Fn(&str) -> Option<Vec<u8>>>(
    texture_path: &str,
    read: &F,
) -> Option<Vec<u8>> {
    let norm = normalize_id(texture_path);
    let (ns, rest) = norm.split_once(':')?;
    let candidates = if rest.ends_with(".png") {
        vec![
            format!("assets/{ns}/{rest}"),
            format!("assets/{ns}/textures/{rest}"),
            format!("assets/{ns}/polytone/colormaps/{rest}"),
        ]
    } else {
        vec![
            format!("assets/{ns}/polytone/colormaps/{rest}.png"),
            format!("assets/{ns}/textures/{rest}.png"),
            format!("assets/{ns}/{rest}.png"),
        ]
    };
    for cand in candidates {
        if let Some(bytes) = read(&cand) {
            return Some(bytes);
        }
    }
    None
}

/// Checks if `json[key]` is an inline Polytone colormap object (not a `{"colormap":"id","cache":...}`
/// wrapper when `allow_cache_wrapper` is true) and, if so, materializes it into a standalone
/// colormap file and replaces the field with its namespaced ID.
#[allow(clippy::too_many_arguments)]
fn extract_inline_colormap_field<F: Fn(&str) -> Option<Vec<u8>>>(
    json: &mut Json,
    key: &str,
    allow_cache_wrapper: bool,
    inline_cm: &mut InlineColormapEmitter,
    globals: &GlobalExpressions,
    biome_mappers: &BiomeIdMappers,
    read: &F,
    overlay: &mut BTreeMap<String, Vec<u8>>,
) -> bool {
    let Some(obj) = json.as_object_mut() else {
        return false;
    };
    let Some(Json::Object(cm_obj)) = obj.get(key) else {
        return false;
    };
    // Keep Horizon's native `{"colormap": "ns:id", "cache": "..."}` wrapper intact,
    // unless its nested `"colormap"` field is ITSELF an inline object.
    if allow_cache_wrapper && let Some(inner) = cm_obj.get("colormap") {
        if let Some(inner_obj) = inner.as_object()
            && is_inline_colormap_object(inner_obj)
            && let Some(id) =
                inline_cm.materialize(inner_obj, globals, biome_mappers, read, overlay)
            && let Some(Json::Object(wrapper)) = obj.get_mut(key)
        {
            wrapper.insert("colormap".to_owned(), Json::String(id));
            return true;
        }
        return false;
    }
    if !is_inline_colormap_object(cm_obj) {
        return false;
    }
    let cm_clone = cm_obj.clone();
    if let Some(id) = inline_cm.materialize(&cm_clone, globals, biome_mappers, read, overlay) {
        obj.insert(key.to_owned(), Json::String(id));
        return true;
    }
    false
}

fn is_inline_colormap_object(obj: &BTreeMap<String, Json>) -> bool {
    obj.contains_key("x_axis")
        || obj.contains_key("y_axis")
        || obj.contains_key("color_modifier")
        || obj.contains_key("texture_path")
        || obj.contains_key("default_color")
        || obj.contains_key("biome_id_mapper")
}

/// Processes all `polytone/colormaps/**.json` files:
/// - Synthesizes real PNG strips + `biome_id` `.json` for `color_modifier.color` biome-index
///   colormaps (such as `davidparticles:haze/*`) so Horizon's native `Colormap::load` reads them.
/// - Rewrites `x_axis`/`y_axis` expressions on PNG-backed colormaps to expand `g.value(...)`,
///   `FrameHost` methods, and `o.biomeIndex(...)`.
fn augment_colormaps<F: Fn(&str) -> Option<Vec<u8>>>(
    files: &[String],
    file_set: &BTreeSet<&str>,
    globals: &GlobalExpressions,
    biome_mappers: &BiomeIdMappers,
    read: &F,
    overlay: &mut BTreeMap<String, Vec<u8>>,
) {
    for path in files {
        if implicit_id(path, "colormaps").is_none() {
            continue;
        }
        let Some(stem) = path.strip_suffix(".json") else {
            continue;
        };
        let Some(Json::Object(mut obj)) = read_json(read, path) else {
            continue;
        };
        if let Some((png_bytes, synth_json)) = synthesize_color_modifier_entry(&obj, biome_mappers) {
            overlay.insert(format!("{stem}.png"), png_bytes);
            overlay.insert(path.clone(), synth_json.to_json_string().into_bytes());
            continue;
        }
        let png_path = format!("{stem}.png");
        if file_set.contains(png_path.as_str())
            && rewrite_colormap_axes(&mut obj, globals, biome_mappers)
        {
            overlay.insert(path.clone(), Json::Object(obj).to_json_string().into_bytes());
        }
    }
}

fn rewrite_colormap_axes(
    obj: &mut BTreeMap<String, Json>,
    globals: &GlobalExpressions,
    biome_mappers: &BiomeIdMappers,
) -> bool {
    let mut changed = false;
    for axis_key in ["x_axis", "y_axis"] {
        if let Some(Json::String(expr)) = obj.get_mut(axis_key) {
            let trimmed = expr.trim();
            if matches!(
                trimmed,
                "biome_id" | "temperature" | "legacy_temperature" | "downfall" | "y_level" | "day_time"
            ) {
                continue;
            }
            let expanded = expand_biome_index(expr, biome_mappers);
            let final_expr = rewrite_frame_expr(&expanded, globals).unwrap_or(expanded);
            if final_expr != *expr {
                *expr = final_expr;
                changed = true;
            }
        }
    }
    changed
}

/// Converts a `color_modifier.color` biome-index colormap JSON object into a real
/// `(max_idx + 1) x 1` RGBA8 PNG strip + Horizon-native `biome_id` colormap JSON.
fn synthesize_color_modifier_entry(
    obj: &BTreeMap<String, Json>,
    biome_mappers: &BiomeIdMappers,
) -> Option<(Vec<u8>, Json)> {
    let color_expr = obj
        .get("color_modifier")
        .and_then(|m| m.get("color"))
        .and_then(Json::as_str)?;
    let default_rgb = obj
        .get("default_color")
        .and_then(parse_color_json)
        .unwrap_or(0xFF_FFFF);

    let marker = "biomeIndex(";
    let pos = color_expr.find(marker)?;
    let after = &color_expr[pos + marker.len()..];
    let close = after.find(')')?;
    let mapper_raw = after[..close].trim().trim_matches(['\'', '"']);
    if mapper_raw.is_empty() {
        return None;
    }
    let mapper_id = normalize_id(mapper_raw);
    let (_size, entries) = biome_mappers.get(&mapper_id)?;

    let mut index_to_rgb: BTreeMap<usize, u32> = BTreeMap::new();
    let mut fallback = default_rgb;
    let body = color_expr.split_once(';').map_or(color_expr, |(_, rhs)| rhs);
    for segment in body.split(':') {
        let s = segment.trim();
        if let Some((cond, val_str)) = s.split_once('?') {
            if let Some((_, idx_str)) = cond.split_once("==")
                && let Ok(idx) = idx_str.trim().parse::<usize>()
                && let Ok(rgb) = val_str.trim().parse::<i64>()
            {
                index_to_rgb.insert(idx, (rgb as u32) & 0xFF_FFFF);
            }
        } else if let Ok(rgb) = s.parse::<i64>() {
            fallback = (rgb as u32) & 0xFF_FFFF;
        }
    }
    if index_to_rgb.is_empty() {
        return None;
    }

    let max_idx = index_to_rgb.keys().copied().max().unwrap_or(0).min(1023);
    let width = max_idx + 1;
    let mut pixels = vec![fallback; width];
    for (&idx, &rgb) in &index_to_rgb {
        if idx < width {
            pixels[idx] = rgb;
        }
    }
    let png_bytes = encode_rgb_strip_png(&pixels)?;

    let mut mapper_obj = BTreeMap::new();
    mapper_obj.insert("texture_size".to_owned(), Json::Number(width as f64));
    for (biome_id, idx_f) in entries {
        let idx = idx_f.round() as usize;
        if idx < width && index_to_rgb.contains_key(&idx) {
            mapper_obj.insert(biome_id.clone(), Json::Number(idx as f64));
        }
    }

    let mut out = BTreeMap::new();
    out.insert("x_axis".to_owned(), Json::String("biome_id".to_owned()));
    out.insert("y_axis".to_owned(), Json::String("0".to_owned()));
    out.insert("biome_id_mapper".to_owned(), Json::Object(mapper_obj));
    if let Some(blend) = obj.get("biome_blend") {
        out.insert("biome_blend".to_owned(), blend.clone());
    } else {
        out.insert("biome_blend".to_owned(), Json::Bool(true));
    }
    Some((png_bytes, Json::Object(out)))
}

fn parse_color_json(v: &Json) -> Option<u32> {
    match v {
        Json::Number(n) if n.is_finite() => Some((*n as i64 as u32) & 0xFF_FFFF),
        Json::String(s) => {
            let t = s.trim();
            let hex = t
                .strip_prefix('#')
                .or_else(|| t.strip_prefix("0x"))
                .or_else(|| t.strip_prefix("0X"))
                .unwrap_or(t);
            u32::from_str_radix(hex, 16).ok().map(|c| c & 0xFF_FFFF)
        }
        _ => None,
    }
}

fn rewrite_post_chain_json(json: &mut Json, globals: &GlobalExpressions) -> bool {
    let Some(obj) = json.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    if let Some(Json::String(cond)) = obj.get_mut("activation_condition")
        && let Some(rewritten) = rewrite_frame_expr(cond, globals)
    {
        *cond = rewritten;
        changed = true;
    }
    if let Some(Json::Object(uniforms)) = obj.get_mut("expression_uniforms") {
        for v in uniforms.values_mut() {
            if let Json::String(expr) = v
                && let Some(rewritten) = rewrite_frame_expr(expr, globals)
            {
                *expr = rewritten;
                changed = true;
            }
        }
    }
    changed
}

fn rewrite_attributes_json(
    json: &mut Json,
    globals: &GlobalExpressions,
    expr_colormaps: &BTreeMap<String, String>,
) -> bool {
    let Some(attrs) = json.as_object_mut().and_then(|o| o.get_mut("attributes_modifiers")) else {
        return false;
    };
    rewrite_frame_strings_recursive(attrs, globals, expr_colormaps)
}

fn rewrite_frame_strings_recursive(
    val: &mut Json,
    globals: &GlobalExpressions,
    expr_colormaps: &BTreeMap<String, String>,
) -> bool {
    match val {
        Json::String(s) => {
            let trimmed = s.trim();
            if trimmed.contains(':') {
                let id = normalize_id(trimmed);
                if let Some(expr) = expr_colormaps.get(&id) {
                    *s = expr.clone();
                    return true;
                }
            }
            if let Some(rewritten) = rewrite_frame_expr(s, globals) {
                *s = rewritten;
                true
            } else {
                false
            }
        }
        Json::Array(arr) => {
            let mut changed = false;
            for item in arr {
                if rewrite_frame_strings_recursive(item, globals, expr_colormaps) {
                    changed = true;
                }
            }
            changed
        }
        Json::Object(map) => {
            let mut changed = false;
            for (k, v) in map {
                if matches!(k.as_str(), "modifier" | "targets" | "colormap") {
                    continue;
                }
                if rewrite_frame_strings_recursive(v, globals, expr_colormaps) {
                    changed = true;
                }
            }
            changed
        }
        _ => false,
    }
}

/// Replaces a `wind.json` particle definition that references `procedural56` (a 2x2 shader
/// marker texture for `particle_no_cutoff.fsh`, which Horizon does not execute) with the
/// pack's real drawn translucent wind gust sprites (`gust_`..`gust_3`) when present.
fn adapt_procedural_wind_particle<F: Fn(&str) -> Option<Vec<u8>>>(
    file_set: &BTreeSet<&str>,
    read: &F,
    overlay: &mut BTreeMap<String, Vec<u8>>,
) -> bool {
    let wind_def_path = "assets/davidparticles/particles/wind.json";
    if !file_set.contains(wind_def_path)
        || !file_set.contains("assets/davidparticles/textures/particle/wind/gust_0.png")
    {
        return false;
    }
    let Some(mut json) = read_json(read, wind_def_path) else {
        return false;
    };
    let uses_procedural = json
        .get("textures")
        .and_then(Json::as_array)
        .is_some_and(|arr| {
            arr.iter()
                .filter_map(Json::as_str)
                .any(|s| s.contains("procedural56"))
        });
    if !uses_procedural {
        return false;
    }
    let mut sprites: Vec<Json> = Vec::new();
    for sprite in [
        "davidparticles:wind/gust_",
        "davidparticles:wind/gust_0",
        "davidparticles:wind/gust_1",
        "davidparticles:wind/gust_2",
        "davidparticles:wind/gust_3",
    ] {
        let rel = format!(
            "assets/davidparticles/textures/particle/{}.png",
            sprite.trim_start_matches("davidparticles:")
        );
        if file_set.contains(rel.as_str()) {
            sprites.push(Json::String(sprite.to_owned()));
        }
    }
    if sprites.is_empty() {
        return false;
    }
    if let Some(obj) = json.as_object_mut() {
        obj.insert("textures".to_owned(), Json::Array(sprites));
    }
    overlay.insert(
        wind_def_path.to_owned(),
        json.to_json_string().into_bytes(),
    );
    true
}

/// Adapts `davidparticles:wind`'s custom particle JSON once its procedural shader marker
/// sprite has been replaced with drawn gust sprites.
fn adapt_procedural_wind_custom_particle(json: &mut Json) -> bool {
    let Some(obj) = json.as_object_mut() else {
        return false;
    };
    if let Some(init) = obj.get_mut("initializer").and_then(Json::as_object_mut) {
        init.insert("red".to_owned(), Json::String("0.95".to_owned()));
        init.insert("green".to_owned(), Json::String("0.95".to_owned()));
        init.insert("blue".to_owned(), Json::String("0.95".to_owned()));
        init.insert(
            "size".to_owned(),
            Json::String("2.0 + r.rand()*0.8".to_owned()),
        );
    }
    if let Some(ticker) = obj.get_mut("ticker").and_then(Json::as_object_mut) {
        ticker.remove("red");
        ticker.remove("green");
        ticker.remove("blue");
        ticker.insert(
            "alpha".to_owned(),
            Json::String(
                "(0.35 + o.custom * 0.45) * min(max(o.age / 8, 0), 1) * min(max((o.life - o.age) / 8, 0), 1)"
                    .to_owned(),
            ),
        );
    }
    obj.insert(
        "rotation_mode".to_owned(),
        Json::String("movement_aligned".to_owned()),
    );
    true
}

/// Supplies clean fallback physics and visibility for GPU rain particles whose custom GLSL
/// shader (`davidparticles:rain_gpu`, `davidparticles:default_rain_gpu`) is not executed by
/// Horizon's built-in CPU-simulated `polytone_gpu` renderer.
fn adapt_gpu_rain_particle(json: &mut Json) -> bool {
    let Some(obj) = json.as_object_mut() else {
        return false;
    };
    let is_gpu = obj
        .get("type")
        .and_then(Json::as_str)
        .is_some_and(|t| t.eq_ignore_ascii_case("gpu"));
    if !is_gpu {
        return false;
    }
    let Some(shader) = obj.get("shader").and_then(Json::as_str) else {
        return false;
    };
    match shader {
        "davidparticles:rain_gpu" => {
            obj.entry("gravity".to_owned())
                .or_insert(Json::Number(0.15));
            obj.entry("rotation_mode".to_owned())
                .or_insert_with(|| Json::String("movement_aligned".to_owned()));
            if let Some(init) = obj.get_mut("initializer").and_then(Json::as_object_mut) {
                init.insert("alpha".to_owned(), Json::String("0.35".to_owned()));
                init.entry("dx".to_owned())
                    .or_insert_with(|| Json::String("-0.18".to_owned()));
                init.entry("dy".to_owned())
                    .or_insert_with(|| Json::String("-0.75".to_owned()));
                init.entry("red".to_owned()).or_insert(Json::Number(0.45));
                init.entry("green".to_owned()).or_insert(Json::Number(0.65));
                init.entry("blue".to_owned()).or_insert(Json::Number(0.88));
            }
            true
        }
        "davidparticles:default_rain_gpu" => {
            if let Some(init) = obj.get_mut("initializer").and_then(Json::as_object_mut) {
                init.insert("alpha".to_owned(), Json::String("0.28".to_owned()));
                init.entry("dy".to_owned())
                    .or_insert_with(|| Json::String("-0.45".to_owned()));
            }
            true
        }
        _ => false,
    }
}

/// Maps Polytone's object-form `"rotation_mode": { "x_rot": ..., "y_rot": ..., "z_rot": ... }`
/// (which Horizon's `CustomParticle::parse` otherwise ignores and falls back to `"look_at_xyz"`)
/// to the closest Horizon-native rotation mode:
/// - flat ground-resting particles (`x_rot` near `±PI/2` / `1.57`) -> `"look_up"`
/// - velocity-oriented particles (`xd`/`yd`/`zd`) -> `"movement_aligned"`
/// - otherwise -> `"look_at_xyz"`
fn adapt_object_rotation_mode(json: &mut Json) -> bool {
    let Some(obj) = json.as_object_mut() else {
        return false;
    };
    let Some(rot_obj) = obj.get("rotation_mode").and_then(Json::as_object).cloned() else {
        return false;
    };
    let x_rot = rot_obj
        .get("x_rot")
        .and_then(json_to_expr_string)
        .unwrap_or_default();
    let y_rot = rot_obj
        .get("y_rot")
        .and_then(json_to_expr_string)
        .unwrap_or_default();
    let z_rot = rot_obj
        .get("z_rot")
        .and_then(json_to_expr_string)
        .unwrap_or_default();
    let combined = format!("{x_rot} {y_rot} {z_rot}");

    let mode = if x_rot.contains("1.57")
        || x_rot.contains("PI/2")
        || x_rot.contains("PI / 2")
        || x_rot.contains("pi/2")
        || x_rot.contains("90")
    {
        "look_up"
    } else if combined.contains(".xd") || combined.contains(".yd") || combined.contains(".zd") {
        "movement_aligned"
    } else {
        "look_at_xyz"
    };
    obj.insert("rotation_mode".to_owned(), Json::String(mode.to_owned()));
    true
}

/// Bridges Polytone `assets/<ns>/polytone/lightmaps/<dim>.png` into Horizon's native
/// OptiFine lightmap slots (`assets/minecraft/optifine/lightmap/world{0,-1,1}.png`)
/// whenever the target slot is not already provided by the pack.
fn augment_polytone_lightmaps<F: Fn(&str) -> Option<Vec<u8>>>(
    files: &[String],
    file_set: &BTreeSet<&str>,
    read: &F,
    overlay: &mut BTreeMap<String, Vec<u8>>,
) {
    for path in files {
        let Some(rest) = path.strip_prefix("assets/") else {
            continue;
        };
        let Some((_ns, after_ns)) = rest.split_once('/') else {
            continue;
        };
        let Some(sub) = after_ns.strip_prefix("polytone/lightmaps/") else {
            continue;
        };
        let Some(stem) = sub.strip_suffix(".png") else {
            continue;
        };
        let target = match stem {
            "overworld" | "world0" | "minecraft/overworld" => {
                "assets/minecraft/optifine/lightmap/world0.png"
            }
            "the_nether" | "nether" | "world-1" | "minecraft/the_nether" => {
                "assets/minecraft/optifine/lightmap/world-1.png"
            }
            "the_end" | "end" | "world1" | "minecraft/the_end" => {
                "assets/minecraft/optifine/lightmap/world1.png"
            }
            _ => continue,
        };
        if !file_set.contains(target)
            && !overlay.contains_key(target)
            && let Some(bytes) = read(path)
        {
            overlay.insert(target.to_owned(), bytes);
        }
    }
}

/// Adapts `assets/<ns>/polytone/colors.json` (extracting inline `biome_colors` colormaps and
/// rewriting `particle.*` expressions) and mirrors `assets/minecraft/optifine/color.properties`
/// into `assets/minecraft/polytone/color.properties` when absent.
#[allow(clippy::too_many_arguments)]
fn augment_colors_files<F: Fn(&str) -> Option<Vec<u8>>>(
    files: &[String],
    file_set: &BTreeSet<&str>,
    globals: &GlobalExpressions,
    biome_mappers: &BiomeIdMappers,
    inline_cm: &mut InlineColormapEmitter,
    read: &F,
    overlay: &mut BTreeMap<String, Vec<u8>>,
) {
    // 1. Bridge OptiFine `color.properties` into Polytone `color.properties` if absent.
    let of_props = "assets/minecraft/optifine/color.properties";
    let pt_props = "assets/minecraft/polytone/color.properties";
    if file_set.contains(of_props)
        && !file_set.contains(pt_props)
        && let Some(bytes) = read(of_props)
    {
        overlay.insert(pt_props.to_owned(), bytes);
    }

    // 2. Adapt `assets/<ns>/polytone/colors.json`.
    for path in files {
        let Some(rest) = path.strip_prefix("assets/") else {
            continue;
        };
        let Some((_ns, tail)) = rest.split_once('/') else {
            continue;
        };
        if tail != "polytone/colors.json" {
            continue;
        }
        let Some(mut json) = read_json(read, path) else {
            continue;
        };
        let mut changed = false;
        if let Some(root_obj) = json.as_object_mut() {
            if let Some(Json::Object(biome_colors)) = root_obj.get_mut("biome_colors") {
                for val in biome_colors.values_mut() {
                    if let Json::Object(cm_obj) = val
                        && is_inline_colormap_object(cm_obj)
                    {
                        let cm_clone = cm_obj.clone();
                        if let Some(id) = inline_cm.materialize(
                            &cm_clone,
                            globals,
                            biome_mappers,
                            read,
                            overlay,
                        ) {
                            *val = Json::String(id);
                            changed = true;
                        }
                    }
                }
            }
            if let Some(Json::Object(particles)) = root_obj.get_mut("particle") {
                for val in particles.values_mut() {
                    if let Json::String(expr) = val
                        && !looks_like_hex_color(expr)
                        && let Some(rewritten) = rewrite_particle_expr(expr, globals)
                    {
                        *expr = rewritten;
                        changed = true;
                    }
                }
            }
        }
        if changed {
            overlay.insert(path.clone(), json.to_json_string().into_bytes());
        }
    }
}

/// Returns `true` if a custom particle definition sets `"force_spawn": true` or is an
/// invisible emitter particle (`render_type == "invisible"` with non-empty `particle_emitters`).
fn is_force_spawn_or_emitter(json: &Json) -> bool {
    if json.get("force_spawn").and_then(Json::as_bool) == Some(true) {
        return true;
    }
    let is_invisible = json
        .get("render_type")
        .and_then(Json::as_str)
        .is_some_and(|r| r.eq_ignore_ascii_case("invisible"));
    let has_emitters = json
        .get("particle_emitters")
        .and_then(Json::as_array)
        .is_some_and(|a| !a.is_empty());
    is_invisible && has_emitters
}

/// Collects `assets/<ns>/polytone/biome_id_mappers/<path>.json` tables for expanding
/// `o.biomeIndex(...)` inside expression-only colormaps and synthesizing `color_modifier` PNGs.
fn collect_biome_id_mappers<F: Fn(&str) -> Option<Vec<u8>>>(
    files: &[String],
    read: &F,
) -> BiomeIdMappers {
    let mut out = BTreeMap::new();
    for path in files {
        let Some(id) = implicit_id(path, "biome_id_mappers") else {
            continue;
        };
        let Some(Json::Object(obj)) = read_json(read, path) else {
            continue;
        };
        let size = obj
            .get("texture_size")
            .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse::<f64>().ok()))
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0);
        let mut entries = Vec::new();
        for (k, v) in &obj {
            if k == "texture_size" {
                continue;
            }
            if let Some(n) = v.as_f64() {
                entries.push((normalize_id(k), n));
            }
        }
        if !entries.is_empty() {
            out.insert(id, (size, entries));
        }
    }
    out
}

/// Collects expression-only colormaps (`assets/<ns>/polytone/colormaps/<path>.json` where
/// the JSON root is a string expression and no `<path>.png` exists).
fn collect_expression_colormaps<F: Fn(&str) -> Option<Vec<u8>>>(
    files: &[String],
    file_set: &BTreeSet<&str>,
    globals: &GlobalExpressions,
    biome_mappers: &BiomeIdMappers,
    read: &F,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for path in files {
        let Some(id) = implicit_id(path, "colormaps") else {
            continue;
        };
        let Some(stem) = path.strip_suffix(".json") else {
            continue;
        };
        let png_path = format!("{stem}.png");
        if file_set.contains(png_path.as_str()) {
            continue;
        }
        if let Some(Json::String(expr)) = read_json(read, path) {
            let expanded = expand_biome_index(&expr, biome_mappers);
            let final_expr = rewrite_frame_expr(&expanded, globals).unwrap_or(expanded);
            out.insert(id, final_expr);
        }
    }
    out
}

/// Forwards legacy top-level `"fog_colormap"` / `"sky_colormap"` fields on
/// `dimension_modifiers` into `attributes_modifiers.base` so Horizon evaluates them.
fn forward_legacy_dimension_colormaps(json: &mut Json) -> bool {
    let Some(obj) = json.as_object_mut() else {
        return false;
    };
    let fog = obj
        .get("fog_colormap")
        .and_then(Json::as_str)
        .map(str::to_owned);
    let sky = obj
        .get("sky_colormap")
        .and_then(Json::as_str)
        .map(str::to_owned);
    if fog.is_none() && sky.is_none() {
        return false;
    }
    let attrs = obj
        .entry("attributes_modifiers".to_owned())
        .or_insert_with(|| Json::Object(BTreeMap::new()));
    let Some(attrs_obj) = attrs.as_object_mut() else {
        return false;
    };
    let base = attrs_obj
        .entry("base".to_owned())
        .or_insert_with(|| Json::Object(BTreeMap::new()));
    let Some(base_obj) = base.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    if let Some(fog_cm) = fog
        && !base_obj.contains_key("minecraft:visual/fog_color")
        && !base_obj.contains_key("visual/fog_color")
    {
        base_obj.insert("minecraft:visual/fog_color".to_owned(), Json::String(fog_cm));
        changed = true;
    }
    if let Some(sky_cm) = sky
        && !base_obj.contains_key("minecraft:visual/sky_color")
        && !base_obj.contains_key("visual/sky_color")
    {
        base_obj.insert("minecraft:visual/sky_color".to_owned(), Json::String(sky_cm));
        changed = true;
    }
    changed
}

/// Expression-bearing keys inside `custom_particles`, `block_modifiers`, and `entity_modifiers`.
const PARTICLE_EXPR_KEYS: &[&str] = &[
    "chance",
    "count",
    "x",
    "y",
    "z",
    "dx",
    "dy",
    "dz",
    "red",
    "green",
    "blue",
    "alpha",
    "r",
    "g",
    "b",
    "a",
    "roll",
    "size",
    "custom",
    "lifetime",
    "friction",
    "gravity",
    "volume",
    "pitch",
    "remove_condition",
    "kill_condition",
];

/// Expression-bearing keys inside `particle_modifiers/**.json`.
const PARTICLE_MODIFIER_EXPR_KEYS: &[&str] = &[
    "color", "red", "green", "blue", "alpha", "size", "life", "speed",
];

fn rewrite_particle_json(json: &mut Json, globals: &GlobalExpressions) -> bool {
    let mut changed = convert_numeric_colormap(json);
    if rewrite_particle_value(json, globals, false) {
        changed = true;
    }
    changed
}

fn rewrite_particle_modifier_json(json: &mut Json, globals: &GlobalExpressions) -> bool {
    let Some(obj) = json.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    // Convert flat numeric `"colormap": 6396257` into `"color": "6396257"` if no `color` is set.
    if let Some(rgb_num) = obj.get("colormap").and_then(Json::as_i64)
        && rgb_num >= 0
    {
        obj.remove("colormap");
        obj.entry("color".to_owned())
            .or_insert_with(|| Json::String((rgb_num & 0xFF_FFFF).to_string()));
        changed = true;
    }
    for &key in PARTICLE_MODIFIER_EXPR_KEYS {
        if let Some(Json::String(expr)) = obj.get_mut(key)
            && !looks_like_hex_color(expr)
            && let Some(rewritten) = rewrite_particle_field_expr(key, expr, globals)
        {
            *expr = rewritten;
            changed = true;
        }
    }
    changed
}

/// Converts a flat integer `"colormap": 6396257` on a custom particle definition into
/// `initializer.{red,green,blue}` floats (`0.0..=1.0`), since Horizon's particle colormap
/// loader only resolves named string colormaps.
fn convert_numeric_colormap(json: &mut Json) -> bool {
    let Some(obj) = json.as_object_mut() else {
        return false;
    };
    let Some(rgb_num) = obj.get("colormap").and_then(Json::as_i64) else {
        return false;
    };
    if rgb_num < 0 {
        return false;
    }
    let rgb = (rgb_num as u32) & 0xFF_FFFF;
    let r = f64::from((rgb >> 16) & 0xFF) / 255.0;
    let g = f64::from((rgb >> 8) & 0xFF) / 255.0;
    let b = f64::from(rgb & 0xFF) / 255.0;
    obj.remove("colormap");
    let init = obj
        .entry("initializer".to_owned())
        .or_insert_with(|| Json::Object(BTreeMap::new()));
    if let Some(init_obj) = init.as_object_mut() {
        init_obj.entry("red".to_owned()).or_insert(Json::Number(r));
        init_obj.entry("green".to_owned()).or_insert(Json::Number(g));
        init_obj.entry("blue".to_owned()).or_insert(Json::Number(b));
    }
    true
}

fn any_post_effect_uses_screenquad<F: Fn(&str) -> Option<Vec<u8>>>(
    files: &[String],
    read: &F,
) -> bool {
    for path in files {
        if path.contains("/post_effect/")
            && path.ends_with(".json")
            && let Some(bytes) = read(path)
            && let Ok(text) = std::str::from_utf8(&bytes)
            && text.contains("screenquad")
        {
            return true;
        }
    }
    false
}

fn rewrite_particle_value(val: &mut Json, globals: &GlobalExpressions, inside_customs: bool) -> bool {
    match val {
        Json::Object(map) => {
            let mut changed = false;
            for (k, v) in map.iter_mut() {
                if inside_customs || PARTICLE_EXPR_KEYS.contains(&k.as_str()) {
                    if let Json::String(s) = v
                        && let Some(rewritten) = if inside_customs {
                            rewrite_particle_expr(s, globals)
                        } else {
                            rewrite_particle_field_expr(k, s, globals)
                        }
                    {
                        *s = rewritten;
                        changed = true;
                    }
                } else if k == "customs" {
                    if rewrite_particle_value(v, globals, true) {
                        changed = true;
                    }
                } else if matches!(
                    k.as_str(),
                    "initializer"
                        | "ticker"
                        | "particle_emitters"
                        | "emitters"
                        | "sound_emitters"
                        | "death_emitters"
                ) && rewrite_particle_value(v, globals, false)
                {
                    changed = true;
                }
            }
            changed
        }
        Json::Array(arr) => {
            let mut changed = false;
            for item in arr {
                if rewrite_particle_value(item, globals, inside_customs) {
                    changed = true;
                }
            }
            changed
        }
        _ => false,
    }
}

fn any_post_chain_targets<F: Fn(&str) -> Option<Vec<u8>>>(
    files: &[String],
    overlay: &BTreeMap<String, Vec<u8>>,
    read: &F,
    target_effect: &str,
) -> bool {
    for path in files {
        if is_polytone_kind(path, "post_chains")
            && let Some(json) = read_json(read, path)
            && !is_ignored(&json)
            && let Some(effect) = json.get("post_chain").and_then(Json::as_str)
            && normalize_id(effect) == target_effect
        {
            return true;
        }
    }
    for (path, bytes) in overlay {
        if is_polytone_kind(path, "post_chains")
            && let Ok(text) = std::str::from_utf8(bytes)
            && let Ok(json) = Json::parse(text)
            && let Some(effect) = json.get("post_chain").and_then(Json::as_str)
            && normalize_id(effect) == target_effect
        {
            return true;
        }
    }
    false
}

/// Ensures sound events declared in `assets/<ns>/polytone/sound_events.csv` are present in
/// `assets/<ns>/sounds.json` when a matching `.ogg` asset exists under `assets/<ns>/sounds/`.
fn augment_sound_events_csv<F: Fn(&str) -> Option<Vec<u8>>>(
    files: &[String],
    file_set: &BTreeSet<&str>,
    read: &F,
    overlay: &mut BTreeMap<String, Vec<u8>>,
) {
    for path in files {
        let Some(rest) = path.strip_prefix("assets/") else {
            continue;
        };
        let Some((ns, tail)) = rest.split_once('/') else {
            continue;
        };
        if tail != "polytone/sound_events.csv" {
            continue;
        }
        let Some(bytes) = read(path) else {
            continue;
        };
        let Ok(csv) = String::from_utf8(bytes) else {
            continue;
        };
        let sounds_json_path = format!("assets/{ns}/sounds.json");
        let mut sounds_map = read_json(read, &sounds_json_path)
            .and_then(|j| match j {
                Json::Object(o) => Some(o),
                _ => None,
            })
            .unwrap_or_default();

        let mut added = false;
        for line in csv.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            for token in trimmed.split(',') {
                let raw_event = token.trim();
                if raw_event.is_empty() {
                    continue;
                }
                let event_key = raw_event
                    .strip_prefix(&format!("{ns}:"))
                    .unwrap_or(raw_event);
                if sounds_map.contains_key(event_key) {
                    continue;
                }
                let candidate_rel = event_key.replace('.', "/");
                let candidate_ogg = format!("assets/{ns}/sounds/{candidate_rel}.ogg");
                if file_set.contains(candidate_ogg.as_str()) {
                    let mut entry = BTreeMap::new();
                    entry.insert(
                        "sounds".to_owned(),
                        Json::Array(vec![Json::String(format!("{ns}:{candidate_rel}"))]),
                    );
                    sounds_map.insert(event_key.to_owned(), Json::Object(entry));
                    added = true;
                }
            }
        }
        if added {
            overlay.insert(
                sounds_json_path,
                Json::Object(sounds_map).to_json_string().into_bytes(),
            );
        }
    }
}

/// Adapts `polytone/fluid_modifiers/**.json`:
/// - Extracts inline `"colormap"` objects so Horizon's `polytone_colormap_modifiers` reads them.
/// - Forwards non-flat `"fog_colormap"` (colormap IDs, inline colormap objects, or expression-only
///   colormaps) and expression `"fog_radius"` into `dimension_modifiers` environment attribute
///   layers (`minecraft:visual/water_fog_color`, `minecraft:visual/water_fog_end_distance`,
///   `minecraft:visual/lava_fog_end_distance`) using Horizon-native `Argument::Colormap` /
///   `Argument::Expression` syntax.
#[allow(clippy::too_many_arguments)]
fn augment_fluid_fog_modifiers<F: Fn(&str) -> Option<Vec<u8>>>(
    files: &[String],
    globals: &GlobalExpressions,
    biome_mappers: &BiomeIdMappers,
    expr_colormaps: &BTreeMap<String, String>,
    inline_cm: &mut InlineColormapEmitter,
    read: &F,
    overlay: &mut BTreeMap<String, Vec<u8>>,
) {
    let mut water_attrs: BTreeMap<String, Json> = BTreeMap::new();
    let mut lava_attrs: BTreeMap<String, Json> = BTreeMap::new();

    for path in files {
        let Some(implicit) = implicit_id(path, "fluid_modifiers") else {
            continue;
        };
        let Some(mut json) = read_json(read, path) else {
            continue;
        };
        if is_ignored(&json) {
            continue;
        }

        // Extract inline `"colormap"` object on the fluid modifier itself if present.
        if extract_inline_colormap_field(
            &mut json,
            "colormap",
            false,
            inline_cm,
            globals,
            biome_mappers,
            read,
            overlay,
        ) {
            overlay.insert(path.clone(), json.to_json_string().into_bytes());
        }

        let targets = crate::target::Targets::parse(json.get("targets"), Some(&implicit));
        let is_water =
            targets.matches("minecraft:water") || targets.matches("minecraft:flowing_water");
        let is_lava =
            targets.matches("minecraft:lava") || targets.matches("minecraft:flowing_lava");
        if !is_water && !is_lava {
            continue;
        }

        // Non-hex `fog_colormap` (colormap ID or inline object) is skipped by Horizon's flat reader.
        // Emit the direct colormap ID (or inlined expression-only colormap) so Horizon's native
        // `Argument::Colormap` / `Argument::Expression` evaluates it cleanly!
        let fog_arg: Option<String> = match json.get("fog_colormap") {
            Some(Json::String(cm)) if !looks_like_hex_color(cm) => {
                let cm_id = normalize_id(cm);
                Some(
                    expr_colormaps
                        .get(&cm_id)
                        .cloned()
                        .unwrap_or(cm_id),
                )
            }
            Some(Json::Object(cm_obj)) if is_inline_colormap_object(cm_obj) => {
                inline_cm.materialize(cm_obj, globals, biome_mappers, read, overlay)
            }
            _ => None,
        };
        if let Some(arg) = fog_arg
            && is_water
        {
            let mut layer = BTreeMap::new();
            layer.insert("argument".to_owned(), Json::String(arg));
            layer.insert("modifier".to_owned(), Json::String("override".to_owned()));
            water_attrs.insert(
                "minecraft:visual/water_fog_color".to_owned(),
                Json::Object(layer),
            );
        }

        // Non-numeric string `fog_radius` is an expression that Horizon's flat `FluidFogs` skips.
        if let Some(Json::String(rad)) = json.get("fog_radius")
            && rad.trim().parse::<f64>().is_err()
        {
            let rewritten = rewrite_frame_expr(rad, globals).unwrap_or_else(|| rad.clone());
            let mut layer = BTreeMap::new();
            layer.insert("argument".to_owned(), Json::String(rewritten));
            layer.insert("modifier".to_owned(), Json::String("multiply".to_owned()));
            if is_water {
                water_attrs.insert(
                    "minecraft:visual/water_fog_end_distance".to_owned(),
                    Json::Object(layer.clone()),
                );
            }
            if is_lava {
                lava_attrs.insert(
                    "minecraft:visual/lava_fog_end_distance".to_owned(),
                    Json::Object(layer),
                );
            }
        }
    }

    let mut combined = water_attrs;
    combined.extend(lava_attrs);
    if !combined.is_empty() {
        let mut root = BTreeMap::new();
        root.insert(
            "targets".to_owned(),
            Json::Array(vec![
                Json::String("minecraft:overworld".to_owned()),
                Json::String("minecraft:the_nether".to_owned()),
                Json::String("minecraft:the_end".to_owned()),
            ]),
        );
        root.insert("priority".to_owned(), Json::Number(-10.0));
        root.insert("attributes_modifiers".to_owned(), Json::Object(combined));
        overlay.insert(
            "assets/polytone_plus/polytone/dimension_modifiers/fluid_fog_compat.json".to_owned(),
            Json::Object(root).to_json_string().into_bytes(),
        );
    }
}

fn looks_like_hex_color(s: &str) -> bool {
    let t = s.trim();
    let hex = t
        .strip_prefix('#')
        .or_else(|| t.strip_prefix("0x"))
        .or_else(|| t.strip_prefix("0X"));
    match hex {
        Some(h) => !h.is_empty() && h.len() <= 8 && h.bytes().all(|b| b.is_ascii_hexdigit()),
        None => t.parse::<u32>().is_ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_post_shaders_and_synthesizes_end_of_frame_with_globals() {
        let mut files_map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        files_map.insert(
            "assets/vfx_desert/polytone/post_shaders/desert_mud.json".into(),
            br#"{"activation_condition":"g.skyType()==1","post_chain":"vfx_desert:desert_mud","expression_uniforms":{"DesertAllowed":"p.biome() == 'minecraft:desert' && p.canSeeSky() ? 1 : 0"}}"#.to_vec(),
        );
        files_map.insert(
            "assets/vfx_lens/polytone/global_expressions/glare_dim.json".into(),
            br#"{"expression":"(c.fluid() == 'minecraft:water') ? 0.0 : (1.0 - g.rain())"}"#.to_vec(),
        );
        files_map.insert(
            "assets/vfx_lens/polytone/shader_modifiers/post/native_visibility.json".into(),
            br#"{"GlareDim":"g.value('vfx_lens_glare_dim')"}"#.to_vec(),
        );
        files_map.insert(
            "assets/minecraft/post_effect/end_of_frame.json".into(),
            br#"{"passes":[{"vertex_shader":"minecraft:core/screenquad","fragment_shader":"vfx_lens:post/native_visibility","output":"minecraft:main"}]}"#.to_vec(),
        );
        files_map.insert(
            "assets/minecraft/shaders/core/sky.fsh".into(),
            b"#version 330\nlayout(std140) uniform VfxHazeEnabled { float value; } hazeEnabled;\nvoid main(){}".to_vec(),
        );

        let keys: Vec<String> = files_map.keys().cloned().collect();
        let overlay = augment_resource_pack(&keys, |p| files_map.get(p).cloned());

        let desert_str = std::str::from_utf8(
            overlay
                .get("assets/vfx_desert/polytone/post_chains/desert_mud.json")
                .expect("desert_mud mirrored"),
        )
        .unwrap();
        assert!(desert_str.contains("p.skyLight() >= 15"));
        assert!(!desert_str.contains("canSeeSky"));

        let eof_str = std::str::from_utf8(
            overlay
                .get("assets/polytone_plus/polytone/post_chains/end_of_frame.json")
                .expect("end_of_frame synthesized"),
        )
        .unwrap();
        assert!(eof_str.contains("minecraft:end_of_frame"));
        assert!(eof_str.contains("GlareDim"));
        assert!(eof_str.contains("p.inWater()"));
        assert!(!eof_str.contains("g.value"));

        let sky_str = std::str::from_utf8(
            overlay
                .get("assets/minecraft/shaders/core/sky.fsh")
                .expect("sky.fsh sanitized"),
        )
        .unwrap();
        assert!(!sky_str.contains("uniform VfxHazeEnabled"));
        assert!(sky_str.contains("const hz_pp_VfxHazeEnabled hazeEnabled"));
    }

    #[test]
    fn bridges_fluid_fog_lightmaps_inline_colormaps_particle_mods_and_optifine_colors() {
        let mut files_map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        files_map.insert(
            "assets/fluid_colormaps/polytone/fluid_modifiers/water.json".into(),
            br#"{"targets":["minecraft:water"],"fog_colormap":"pack:water_fog","fog_radius":"lerp(0.5, 1.0, g.rain())"}"#.to_vec(),
        );
        files_map.insert(
            "assets/demo/polytone/lightmaps/overworld.png".into(),
            vec![0x89, b'P', b'N', b'G'],
        );
        files_map.insert(
            "assets/minecraft/optifine/color.properties".into(),
            b"text.xpbar=00ff88\n".to_vec(),
        );
        files_map.insert(
            "assets/demo/polytone/colors.json".into(),
            br##"{"biome_colors":{"grass":{"default_color":"#44cc55","x_axis":"0","y_axis":"0"}},"particle":{"minecraft:flame":"o.inWater() ? 255 : 16711680"}}"##.to_vec(),
        );
        files_map.insert(
            "assets/demo/polytone/particle_modifiers/flame.json".into(),
            br##"{"size":"o.flying() ? 0.5 : 1.5","colormap":{"default_color":"#ff8800","x_axis":"0","y_axis":"0"}}"##.to_vec(),
        );
        files_map.insert(
            "assets/demo/polytone/custom_particles/petal.json".into(),
            br#"{"rotation_mode":{"x_rot":"PI/2","y_rot":"o.roll()"}}"#.to_vec(),
        );
        files_map.insert(
            "assets/minecraft/polytone/shader_modifiers/core/text.json".into(),
            br#"{"MyUniform":"p.canSeeSky() ? 1 : 0"}"#.to_vec(),
        );

        let keys: Vec<String> = files_map.keys().cloned().collect();
        let overlay = augment_resource_pack(&keys, |p| files_map.get(p).cloned());

        // Fluid fog uses direct colormap ID (NOT unsupported `colormap(...)` call!)
        let fog = std::str::from_utf8(
            overlay
                .get("assets/polytone_plus/polytone/dimension_modifiers/fluid_fog_compat.json")
                .unwrap(),
        )
        .unwrap();
        assert!(fog.contains("\"argument\":\"pack:water_fog\""));
        assert!(!fog.contains("colormap("));
        assert!(fog.contains("minecraft:visual/water_fog_end_distance"));

        // Lightmap bridged
        assert_eq!(
            overlay
                .get("assets/minecraft/optifine/lightmap/world0.png")
                .map(Vec::as_slice),
            Some(&[0x89, b'P', b'N', b'G'][..])
        );

        // OptiFine color.properties bridged
        assert_eq!(
            overlay
                .get("assets/minecraft/polytone/color.properties")
                .map(Vec::as_slice),
            Some(&b"text.xpbar=00ff88\n"[..])
        );

        // colors.json inline biome_colors extracted & particle expression rewritten
        let colors = std::str::from_utf8(overlay.get("assets/demo/polytone/colors.json").unwrap())
            .unwrap();
        assert!(colors.contains("polytone_plus:inline_cm_"));
        assert!(colors.contains("o.fluid() == 'minecraft:water'"));

        // particle_modifiers inline colormap extracted & expression rewritten
        let pm = std::str::from_utf8(
            overlay
                .get("assets/demo/polytone/particle_modifiers/flame.json")
                .unwrap(),
        )
        .unwrap();
        assert!(pm.contains("polytone_plus:inline_cm_"));
        assert!(!pm.contains("o.flying()"));

        // Flat ground petal object rotation_mode mapped to `look_up`
        let petal = std::str::from_utf8(
            overlay
                .get("assets/demo/polytone/custom_particles/petal.json")
                .unwrap(),
        )
        .unwrap();
        assert!(petal.contains("\"rotation_mode\":\"look_up\""));

        // core/text shader_modifiers rewritten
        let text_mod = std::str::from_utf8(
            overlay
                .get("assets/minecraft/polytone/shader_modifiers/core/text.json")
                .unwrap(),
        )
        .unwrap();
        assert!(text_mod.contains("p.skyLight() >= 15"));
    }

    #[test]
    fn optional_real_pack_smoke_test() {
        let Ok(dir) = std::env::var("POLYTONE_PLUS_TEST_PACK_DIR") else {
            return;
        };
        let root = std::path::Path::new(&dir);
        fn collect(base: &std::path::Path, cur: &std::path::Path, out: &mut BTreeMap<String, Vec<u8>>) {
            let Ok(rd) = std::fs::read_dir(cur) else { return };
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    collect(base, &p, out);
                } else if let Ok(rel) = p.strip_prefix(base) {
                    let key = rel.to_string_lossy().replace('\\', "/");
                    if let Ok(bytes) = std::fs::read(&p) {
                        out.insert(key, bytes);
                    }
                }
            }
        }
        // Merge base assets + overlays in pack.mcmeta order (emulating default config values).
        let mut merged: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        collect(root, &root.join("assets"), &mut merged);
        let mut overlay_dirs: Vec<String> = Vec::new();
        if let Ok(meta_str) = std::fs::read_to_string(root.join("pack.mcmeta"))
            && let Ok(meta) = Json::parse(&meta_str)
            && let Some(entries) = meta
                .get("overlays")
                .and_then(|o| o.get("entries"))
                .and_then(Json::as_array)
        {
            for entry in entries {
                if let Some(d) = entry.get("directory").and_then(Json::as_str)
                    && d.starts_with("opt_")
                    && !d.contains("no_haze")
                {
                    overlay_dirs.push(d.to_owned());
                }
            }
        }
        for d in overlay_dirs {
            let ov = root.join(&d);
            collect(&ov, &ov.join("assets"), &mut merged);
        }
        let keys: Vec<String> = merged.keys().cloned().collect();
        let overlay = augment_resource_pack(&keys, |p| merged.get(p).cloned());
        assert!(
            overlay.contains_key("assets/polytone_plus/polytone/post_chains/end_of_frame.json"),
            "end_of_frame post_chain should be synthesized"
        );
        assert!(
            overlay.contains_key("assets/vfx_desert/polytone/post_chains/desert_mud.json"),
            "desert_mud post_shader should be mirrored"
        );
        assert!(
            overlay.contains_key("assets/minecraft/shaders/core/sky.fsh"),
            "sky.fsh should be sanitized"
        );
        assert!(
            overlay.contains_key("assets/minecraft/shaders/include/celestial_vfx/opaque.glsl"),
            "included opaque.glsl must neutralize duplicate celestials"
        );
        let opaque_glsl = std::str::from_utf8(
            &overlay["assets/minecraft/shaders/include/celestial_vfx/opaque.glsl"],
        )
        .unwrap();
        assert!(
            opaque_glsl.contains("opaqueCelestials(vec3 background, vec3 direction, float weather) { return background; }"),
            "duplicate celestials must be neutralized"
        );
        // Verify color_modifier biome-index colormaps (`haze/*`) were synthesized into real PNGs + biome_id JSON!
        let haze_png = overlay
            .get("assets/davidparticles/polytone/colormaps/haze/day.png")
            .expect("haze/day.png must be synthesized from color_modifier");
        assert_eq!(&haze_png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        let haze_json = std::str::from_utf8(
            overlay
                .get("assets/davidparticles/polytone/colormaps/haze/day.json")
                .expect("haze/day.json must be rewritten to biome_id"),
        )
        .unwrap();
        assert!(haze_json.contains("\"x_axis\":\"biome_id\""));
        assert!(haze_json.contains("minecraft:badlands"));

        assert!(
            overlay.contains_key("assets/minecraft/shaders/core/screenquad.vsh"),
            "screenquad.vsh alias must be emitted for 26.3 post_effect chains"
        );
        let spruce = std::str::from_utf8(
            overlay
                .get("assets/leaves/polytone/custom_particles/spruce_leaves.json")
                .expect("numeric colormap on spruce_leaves should be converted"),
        )
        .unwrap();
        assert!(!spruce.contains("\"colormap\""));
        assert!(spruce.contains("\"red\""));

        // Verify all formerly over-512-token particle expressions fit under 512 tokens.
        for (file, section, check_key) in [
            ("assets/davidparticles/polytone/custom_particles/lightrays.json", "initializer", "size"),
            ("assets/davidparticles/polytone/custom_particles/lightrays_night.json", "initializer", "size"),
            ("assets/petals/polytone/custom_particles/pink_petals.json", "customs", "ground_y"),
            ("assets/petals/polytone/custom_particles/wildflowers.json", "customs", "ground_y"),
            ("assets/petals/polytone/custom_particles/leaf_litter.json", "customs", "ground_y"),
            ("assets/petals/polytone/custom_particles/pink_petals.json", "ticker", "alpha"),
            ("assets/petals/polytone/custom_particles/wildflowers.json", "ticker", "alpha"),
            ("assets/petals/polytone/custom_particles/leaf_litter.json", "ticker", "alpha"),
        ] {
            let bytes = overlay.get(file).unwrap_or_else(|| panic!("{file} should be rewritten"));
            let j = Json::parse(std::str::from_utf8(bytes).unwrap()).unwrap();
            let expr = match section {
                "initializer" => j.get("initializer").and_then(|o| o.get(check_key)).and_then(Json::as_str).unwrap(),
                "ticker" => j.get("ticker").and_then(|o| o.get(check_key)).and_then(Json::as_str).unwrap(),
                _ => j.get("initializer").and_then(|o| o.get("customs")).and_then(|o| o.get(check_key)).and_then(Json::as_str).unwrap(),
            };
            let tokens = crate::expr_rewrite::count_expr_tokens(expr);
            assert!(tokens <= 500, "{file} {section}.{check_key} still has {tokens} tokens");
        }
        let eof = std::str::from_utf8(
            &overlay["assets/polytone_plus/polytone/post_chains/end_of_frame.json"],
        )
        .unwrap();
        assert!(!eof.contains("g.value"), "all g.value calls must be expanded: {eof}");
        assert!(!eof.contains("c.fluid"), "c.fluid must be rewritten: {eof}");
        assert!(!eof.contains("c.skyLight"), "c.skyLight must be rewritten: {eof}");
        let eof_json = Json::parse(eof).expect("synthesized end_of_frame must be valid JSON");
        let uniforms = eof_json
            .get("expression_uniforms")
            .and_then(Json::as_object)
            .expect("expression_uniforms present");
        for expected in ["GlareDim", "GlareSky", "BloomActivity", "LensFlare", "LensOptions"] {
            assert!(uniforms.contains_key(expected), "missing uniform {expected}");
        }

        // Verify expression-only colormaps are inlined into biome_modifiers & dimension_modifiers.
        let badlands = std::str::from_utf8(
            overlay
                .get("assets/config_/polytone/biome_modifiers/badlands.json")
                .expect("badlands biome_modifier must inline expression-only sky/fog colormaps"),
        )
        .unwrap();
        assert!(!badlands.contains("davidparticles:biomes/badlands_fog"));
        assert!(!badlands.contains("davidparticles:biomes/badlands_sky"));
        assert!(badlands.contains("lerpColor("));

        let nether = std::str::from_utf8(
            overlay
                .get("assets/davidparticles/polytone/dimension_modifiers/nether.json")
                .expect("nether dimension_modifier must forward fog_colormap and expand biomeIndex"),
        )
        .unwrap();
        assert!(nether.contains("minecraft:visual/fog_color"));
        assert!(!nether.contains("biomeIndex("));
        assert!(nether.contains("o.biome()=='minecraft:basalt_deltas'"));

        // Verify force_spawn, invisible emitters, and general custom particles limiter rules.
        assert!(should_force_spawn_particle("davidparticles:default_rain"));
        assert!(should_force_spawn_particle("davidparticles:de_thunder_rain"));
        assert!(should_force_spawn_particle("davidparticles:rain_emitter"));
        assert!(should_force_spawn_particle("davidparticles:desert_weather_emitter"));
        assert!(should_bypass_particle_limiter("davidparticles:sand_mote", 2000.0));
        assert!(should_bypass_particle_limiter("davidparticles:sand_mote_emit", 1800.0));
        assert!(should_bypass_particle_limiter("davidparticles:dust", 400.0));
        assert!(!should_bypass_particle_limiter("davidparticles:sand_mote", 5000.0));
        assert!(should_bypass_particle_limiter("davidparticles:rain_emitter", 99999.0));

        // Verify procedural wind marker square is replaced with real gust sprites.
        let wind_tex = std::str::from_utf8(
            overlay
                .get("assets/davidparticles/particles/wind.json")
                .expect("wind.json procedural56 marker must be replaced"),
        )
        .unwrap();
        assert!(!wind_tex.contains("procedural56"));
        assert!(wind_tex.contains("davidparticles:wind/gust_0"));

        // Verify GPU thunder rain gets fallback gravity & visibility.
        let thunder_rain = std::str::from_utf8(
            overlay
                .get("assets/davidparticles/polytone/custom_particles/de_thunder_rain.json")
                .expect("de_thunder_rain must be adapted for CPU polytone_gpu"),
        )
        .unwrap();
        assert!(thunder_rain.contains("\"gravity\":0.15"));
        assert!(thunder_rain.contains("movement_aligned"));
        assert!(!thunder_rain.contains("0.025"));

        // Verify ground-resting petals get `look_up` rotation_mode.
        let petals = std::str::from_utf8(
            overlay
                .get("assets/petals/polytone/custom_particles/pink_petals.json")
                .expect("pink_petals must be adapted"),
        )
        .unwrap();
        assert!(petals.contains("\"rotation_mode\":\"look_up\""));
    }
}
