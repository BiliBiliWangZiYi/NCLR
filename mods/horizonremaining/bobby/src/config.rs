//! `BobbyConfig`, in `config/bobby.conf` as Configurate's HOCON loader writes it.

use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub dynamic_multi_world: bool,
    pub no_block_entities: bool,
    pub taint_fake_chunks: bool,
    pub unload_delay_secs: i32,
    pub delete_unused_regions_after_days: i32,
    pub max_render_distance: i32,
    pub view_distance_overwrite: i32,
}

/// `BobbyConfig.DEFAULT`
pub const DEFAULT: Config = Config {
    enabled: true,
    dynamic_multi_world: false,
    no_block_entities: true,
    taint_fake_chunks: false,
    unload_delay_secs: 60,
    delete_unused_regions_after_days: -1,
    max_render_distance: 32,
    view_distance_overwrite: 0,
};

static CONFIG: Mutex<Config> = Mutex::new(DEFAULT);

pub fn get() -> Config {
    *CONFIG.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set(config: Config) {
    *CONFIG.lock().unwrap_or_else(|e| e.into_inner()) = config;
}

const DELETE: &str = "Delete regions from the cache when they have not been loaded for X days.\n\nThe cache for a given world is cleaned up whenever you disconnect from the server.\nEntire worlds are cleaned up when the game starts and you have not visited them for X days.\n\nSet to -1 to disabled.\nSet to 0 to clean up everything after every disconnect.";
const DYNAMIC: &str = "Enables support for servers with multiple identically-named worlds.\n\nWhen enabled, a new local cache is started on each world change. If there are enough chunks with similar content in two caches, they will automatically be merged.\nThis does mean that you may need to walk around a little before Bobby loads in cached chunks if there is little identifying information in your world (e.g. flat worlds).\n\nYou may need to delete your existing cache if it is comprised of multiple worlds to prevent Bobby from merging into it.\nRequires a `/bobby upgrade` after enabling with existing cache.";
const MAX_DISTANCE: &str = "Changes the maximum value configurable for Render Distance.\n\nRequires Sodium.";
const NO_BLOCK_ENTITIES: &str = "Do not load block entities (e.g. chests) in fake chunks.\nThese need updating every tick which can add up.\n\nEnabled by default because the render distance for block entities is usually smaller than the server-view distance anyway.";
const TAINT: &str = "Reduces the light levels in fake chunks so you can tell the difference from real ones.";
const UNLOAD: &str = "Delays the unloading of chunks which are outside your view distance.\nSaves you from having to reload all chunks when leaving the area for a short moment (e.g. cut scenes).\nDoes not work across dimensions.";
const OVERWRITE: &str = "Overwrites the view-distance of the integrated server.\nThis allows Bobby to be useful in Singleplayer.\n\nDisabled when at 0.\nBobby is active in singleplayer only if this is enabled.\nRequires re-log to en-/disable.";

/// The file as the loader renders it: keys in order, each after its comment.
pub fn render(c: &Config) -> String {
    let entries: [(&str, Option<&str>, String); 8] = [
        ("delete-unused-regions-after-days", Some(DELETE), c.delete_unused_regions_after_days.to_string()),
        ("dynamic-multi-world", Some(DYNAMIC), c.dynamic_multi_world.to_string()),
        ("enabled", None, c.enabled.to_string()),
        ("max-render-distance", Some(MAX_DISTANCE), c.max_render_distance.to_string()),
        ("no-block-entities", Some(NO_BLOCK_ENTITIES), c.no_block_entities.to_string()),
        ("taint-fake-chunks", Some(TAINT), c.taint_fake_chunks.to_string()),
        ("unload-delay-secs", Some(UNLOAD), c.unload_delay_secs.to_string()),
        ("view-distance-overwrite", Some(OVERWRITE), c.view_distance_overwrite.to_string()),
    ];
    let mut out = String::new();
    for (key, comment, value) in entries {
        for line in comment.into_iter().flat_map(|c| c.split('\n')) {
            out.push_str("# ");
            out.push_str(line);
            out.push('\n');
        }
        out.push_str(&format!("{key}={value}\n"));
    }
    out
}

/// `key=value`, `key: value` lines; anything missing or unreadable keeps its default.
pub fn parse(text: &str) -> Config {
    let mut c = DEFAULT;
    for line in text.lines().map(str::trim) {
        if line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let Some((key, value)) = line.split_once(['=', ':']) else { continue };
        let key = key.trim().trim_matches('"');
        let value = value.trim().trim_end_matches(',').trim().trim_matches('"');
        let flag = |old: bool| match value {
            "true" | "yes" | "on" => true,
            "false" | "no" | "off" => false,
            _ => old,
        };
        let number = |old: i32| value.parse().unwrap_or(old);
        match key {
            "enabled" => c.enabled = flag(c.enabled),
            "dynamic-multi-world" => c.dynamic_multi_world = flag(c.dynamic_multi_world),
            "no-block-entities" => c.no_block_entities = flag(c.no_block_entities),
            "taint-fake-chunks" => c.taint_fake_chunks = flag(c.taint_fake_chunks),
            "unload-delay-secs" => c.unload_delay_secs = number(c.unload_delay_secs),
            "delete-unused-regions-after-days" => c.delete_unused_regions_after_days = number(c.delete_unused_regions_after_days),
            "max-render-distance" => c.max_render_distance = number(c.max_render_distance),
            "view-distance-overwrite" => c.view_distance_overwrite = number(c.view_distance_overwrite),
            _ => {}
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_what_it_reads() {
        let c = Config { enabled: false, unload_delay_secs: 5, ..DEFAULT };
        let text = render(&c);
        assert_eq!(parse(&text), c);
        assert!(text.contains("# Set to 0 to clean up everything after every disconnect.\ndelete-unused-regions-after-days=-1\n# Enables"));
        assert!(text.contains("\n# \n# Set to -1"));
        assert!(text.contains("\ndynamic-multi-world=false\nenabled=false\n# Changes"));
        assert!(text.ends_with("view-distance-overwrite=0\n"));
    }
}
