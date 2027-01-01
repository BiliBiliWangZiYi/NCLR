//! Core shader uniform-block compatibility sanitizer.
//!
//! Horizon's `core/sky` pipeline binds only vanilla's 4 uniform blocks (`Globals`, `Projection`,
//! `DynamicTransforms`, `Fog`), and `core/entity` / `core/item` bind those 4 plus `Lighting`.
//! Resource packs built for Polytone often declare extra `layout(std140) uniform ...` blocks
//! (such as `VfxHazeDay` or `SolarFillWeather`) inside `shaders/core/*.{vsh,fsh}`, causing
//! wgpu pipeline validation to reject the entire shader.
//!
//! This module replaces unsupported extra uniform blocks in those core shaders with clean
//! zero/identity-initialized local GLSL constants so the shaders compile and render cleanly.

/// Vanilla uniform blocks always bound by Horizon's core pipelines.
const BASE_CORE_BLOCKS: &[&str] = &["Globals", "Projection", "DynamicTransforms", "Fog"];

/// Additional block bound by Horizon's `core/entity` and `core/item` pipelines.
const MODEL_EXTRA_BLOCKS: &[&str] = &["Lighting"];

/// Rewrites unsupported non-vanilla `layout(std140) uniform ...` blocks in a core shader.
///
/// Returns `Some(rewritten)` only when at least one unsupported block was replaced or
/// duplicate sky celestials were neutralized.
pub fn sanitize_core_shader(src: &str, allow_lighting: bool) -> Option<String> {
    let mut out = String::with_capacity(src.len());
    let mut pos = 0usize;
    let mut changed = false;

    for decl in find_uniform_blocks(src) {
        let is_allowed = BASE_CORE_BLOCKS.contains(&decl.block_name.as_str())
            || (allow_lighting && MODEL_EXTRA_BLOCKS.contains(&decl.block_name.as_str()));
        if is_allowed {
            continue;
        }
        out.push_str(&src[pos..decl.start]);
        out.push_str(&emit_fallback(&decl));
        pos = decl.end;
        changed = true;
    }

    if changed {
        out.push_str(&src[pos..]);
    } else {
        out.push_str(src);
    }

    // Horizon draws the moving sun and moon natively without running a pack's
    // `position_tex.fsh` discard pass. Always neutralize `opaqueCelestials(...)` in core
    // sky headers so a second sun/moon is never drawn on top of Horizon's celestials.
    if !allow_lighting && out.contains("vec3 opaqueCelestials(") {
        let neutralized = neutralize_duplicate_sky_celestials(&out);
        if neutralized != out {
            out = neutralized;
            changed = true;
        }
    }

    changed.then_some(out)
}

/// Replaces the body of `vec3 opaqueCelestials(vec3 <bg>, ...)` with `return <bg>;`
/// when `PolyGlobals` is not bound by the sky pipeline.
fn neutralize_duplicate_sky_celestials(src: &str) -> String {
    let Some(fn_pos) = src.find("vec3 opaqueCelestials(") else {
        return src.to_owned();
    };
    let rest = &src[fn_pos..];
    let Some(open_rel) = rest.find('{') else {
        return src.to_owned();
    };
    let sig = &rest[..open_rel];
    // Extract first parameter name (`vec3 background`).
    let first_param = sig
        .split('(')
        .nth(1)
        .and_then(|p| p.split(',').next())
        .and_then(|p| p.split_whitespace().last())
        .unwrap_or("background");

    let open = fn_pos + open_rel;
    let bytes = src.as_bytes();
    let mut cur = open + 1;
    let mut depth = 1i32;
    while cur < bytes.len() && depth > 0 {
        if bytes[cur] == b'{' {
            depth += 1;
        } else if bytes[cur] == b'}' {
            depth -= 1;
        }
        cur += 1;
    }
    if depth != 0 {
        return src.to_owned();
    }
    let mut out = String::with_capacity(src.len());
    out.push_str(&src[..open]);
    out.push_str("{ return ");
    out.push_str(first_param);
    out.push_str("; }");
    out.push_str(&src[cur..]);
    out
}

#[derive(Debug)]
struct UniformBlockDecl {
    start: usize,
    end: usize,
    block_name: String,
    fields: Vec<(String, String)>, // (type, name)
    instance_name: Option<String>,
}

fn emit_fallback(decl: &UniformBlockDecl) -> String {
    if let Some(inst) = &decl.instance_name {
        let struct_name = format!("hz_pp_{}", decl.block_name);
        let mut s = format!("struct {struct_name} {{ ");
        let mut args = Vec::with_capacity(decl.fields.len());
        for (ty, name) in &decl.fields {
            s.push_str(ty);
            s.push(' ');
            s.push_str(name);
            s.push_str("; ");
            args.push(default_glsl_value(ty));
        }
        s.push_str("};\nconst ");
        s.push_str(&struct_name);
        s.push(' ');
        s.push_str(inst);
        s.push_str(" = ");
        s.push_str(&struct_name);
        s.push('(');
        s.push_str(&args.join(", "));
        s.push_str(");");
        s
    } else {
        let mut lines = Vec::with_capacity(decl.fields.len());
        for (ty, name) in &decl.fields {
            lines.push(format!(
                "const {ty} {name} = {};",
                default_glsl_value(ty)
            ));
        }
        lines.join("\n")
    }
}

fn default_glsl_value(ty: &str) -> &'static str {
    match ty {
        "float" => "0.0",
        "int" => "0",
        "uint" => "0u",
        "bool" => "false",
        "vec2" => "vec2(0.0)",
        "vec3" => "vec3(0.0)",
        "vec4" => "vec4(0.0)",
        "ivec2" => "ivec2(0)",
        "ivec3" => "ivec3(0)",
        "ivec4" => "ivec4(0)",
        "uvec2" => "uvec2(0u)",
        "uvec3" => "uvec3(0u)",
        "uvec4" => "uvec4(0u)",
        "mat2" => "mat2(1.0)",
        "mat3" => "mat3(1.0)",
        "mat4" => "mat4(1.0)",
        _ => "0.0",
    }
}

fn find_uniform_blocks(src: &str) -> Vec<UniformBlockDecl> {
    let plain = blank_comments(src);
    let b = plain.as_bytes();
    let mut out = Vec::new();
    let mut at = 0usize;

    while let Some(found) = plain[at..].find("uniform") {
        let u_start = at + found;
        at = u_start + 7;
        if (u_start > 0 && is_ident(b[u_start - 1]))
            || b.get(u_start + 7).is_some_and(|c| is_ident(*c))
        {
            continue;
        }
        let Some((name_s, name_e)) = next_word(&plain, u_start + 7) else {
            continue;
        };
        let block_name = plain[name_s..name_e].to_owned();
        if block_name.starts_with("sampler") || block_name.starts_with("isampler") || block_name.starts_with("usampler") {
            continue;
        }
        let mut cur = skip_ws(b, name_e);
        if b.get(cur) != Some(&b'{') {
            continue;
        }
        let body_start = cur + 1;
        cur += 1;
        let mut depth = 1i32;
        while cur < b.len() && depth > 0 {
            if b[cur] == b'{' {
                depth += 1;
            } else if b[cur] == b'}' {
                depth -= 1;
            }
            cur += 1;
        }
        if depth != 0 {
            continue;
        }
        let body_end = cur - 1;
        let body = &plain[body_start..body_end];

        // Optional instance name before `;`.
        let after_brace = skip_ws(b, cur);
        let (instance_name, semi_pos) = if b.get(after_brace) == Some(&b';') {
            (None, after_brace)
        } else if let Some((is, ie)) = next_word(&plain, after_brace) {
            let semi = skip_ws(b, ie);
            if b.get(semi) != Some(&b';') {
                continue;
            }
            (Some(plain[is..ie].to_owned()), semi)
        } else {
            continue;
        };

        // Include any preceding `layout(...)` qualifier.
        let before = plain[..u_start].trim_end();
        let decl_start = before
            .ends_with(')')
            .then(|| before.rfind("layout"))
            .flatten()
            .filter(|&l| {
                before[l + 6..].trim_start().starts_with('(') && !before[l..].contains(';')
            })
            .unwrap_or(u_start);

        let fields = parse_block_fields(body);
        if fields.is_empty() {
            continue;
        }
        out.push(UniformBlockDecl {
            start: decl_start,
            end: semi_pos + 1,
            block_name,
            fields,
            instance_name,
        });
        at = semi_pos + 1;
    }

    out
}

fn parse_block_fields(body: &str) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    for stmt in body.split(';') {
        let tokens: Vec<&str> = stmt.split_whitespace().collect();
        if tokens.len() >= 2 {
            // Skip precision qualifiers if present.
            let (ty, name) = if matches!(tokens[0], "highp" | "mediump" | "lowp") && tokens.len() >= 3 {
                (tokens[1], tokens[2])
            } else {
                (tokens[0], tokens[1])
            };
            // Skip array declarations we don't synthesize.
            if !name.contains('[') {
                fields.push((ty.to_owned(), name.to_owned()));
            }
        }
    }
    fields
}

fn next_word(src: &str, from: usize) -> Option<(usize, usize)> {
    let b = src.as_bytes();
    let s = skip_ws(b, from);
    let mut e = s;
    while e < b.len() && is_ident(b[e]) {
        e += 1;
    }
    (e > s).then_some((s, e))
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn blank_comments(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                out[i] = b' ';
                i += 1;
            }
        } else if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
            while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                if b[i] != b'\n' {
                    out[i] = b' ';
                }
                i += 1;
            }
            for slot in out.iter_mut().take((i + 2).min(b.len())).skip(i) {
                *slot = b' ';
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_extra_sky_uniform_blocks_and_keeps_vanilla() {
        let glsl = r#"
#version 330
#include <minecraft:fog.glsl>
layout(std140) uniform DynamicTransforms { vec4 ColorModulator; };
layout(std140) uniform VfxHazeDay { float value; } hazeDay;
layout(std140) uniform VfxHazeEnabled { float value; } hazeEnabled;
void main() { if (hazeEnabled.value > 0.5) {} }
"#;
        let out = sanitize_core_shader(glsl, false).unwrap();
        assert!(out.contains("layout(std140) uniform DynamicTransforms"));
        assert!(!out.contains("uniform VfxHazeDay"));
        assert!(out.contains("const hz_pp_VfxHazeDay hazeDay = hz_pp_VfxHazeDay(0.0);"));
        assert!(out.contains("const hz_pp_VfxHazeEnabled hazeEnabled = hz_pp_VfxHazeEnabled(0.0);"));
    }

    #[test]
    fn rewrites_anonymous_polyglobals_on_entity_shader() {
        let glsl = r#"
layout(std140) uniform Lighting { vec3 Light0_Direction; vec3 Light1_Direction; };
layout(std140) uniform PolyGlobals { mat4 PolyProjMat; float PolySunAngle; };
layout(std140) uniform SolarFillWeather { float rain; } solarWeather;
"#;
        let out = sanitize_core_shader(glsl, true).unwrap();
        assert!(out.contains("layout(std140) uniform Lighting"));
        assert!(!out.contains("uniform PolyGlobals"));
        assert!(out.contains("const mat4 PolyProjMat = mat4(1.0);"));
        assert!(out.contains("const float PolySunAngle = 0.0;"));
        assert!(out.contains("const hz_pp_SolarFillWeather solarWeather = hz_pp_SolarFillWeather(0.0);"));
    }
}
