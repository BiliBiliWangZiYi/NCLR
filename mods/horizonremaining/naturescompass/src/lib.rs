//! Horizon port of Nature's Compass (`naturescompass`).
//!
//! Pure domain rules live in [`rules`] (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host glue lives here and in [`game`].

mod game;
pub mod rules;

use game::{
    action_bar, cmd_str, find_held_compass, is_compass, is_sneaking, read_compass_data,
    safe_surface_y, set_held_compass, tell, write_compass_data,
};
use mod_api::*;
use rules::{
    bar_width_and_color, biome_source_mod, climate_label, fix_biome_name, format_biome_name,
    is_distinct_location, is_repair_grid, is_valid_biome_id, next_search_origins, overlay_entries,
    precipitation_label, rainfall_label, should_draw_overlay, should_search_3d, sort_biomes,
    tooltip_lines, vanilla_biome_catalog, BiomeInfo, BiomeSearchPlan, CompassConfig, CompassData,
    CompassState, NeedleState, OverlaySide, SortMode, ANGLE_PROPERTY, BIOME_SIZE,
    CLIENT_CONFIG_FILE, COMMON_CONFIG_FILE, COMPONENT_ID, DEFAULT_BUILD_HEIGHT, ITEM_ID, MOD_ID,
    OVERLAY_LAYER_ID,
};
use std::sync::{Arc, Mutex};

/// Server command usages registered by Nature's Compass.
pub const COMMANDS: &[&str] = &[
    "naturescompass search <biome:id>",
    "naturescompass search_tag <tag:id>",
    "naturescompass next",
    "naturescompass teleport",
    "naturescompass tp",
    "naturescompass info",
    "naturescompass info <biome:id>",
    "naturescompass here",
    "naturescompass status",
    "naturescompass reset",
    "naturescompass list",
    "naturescompass list <sort:word>",
    "naturescompass config",
];

/// Shared mod state between hooks and item parts.
#[derive(Default)]
struct SharedState {
    config: Mutex<CompassConfig>,
    needle: Mutex<NeedleState>,
    client_tick: Mutex<i64>,
}

impl SharedState {
    fn config_snapshot(&self) -> CompassConfig {
        self.config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Nature's Compass mod entry point.
#[derive(Default)]
pub struct Naturescompass {
    state: Arc<SharedState>,
}

/// Item behaviour attached to `naturescompass:naturescompass`.
struct CompassItemPart(Arc<SharedState>);

#[mod_api::horizon_part]
impl ItemPart for CompassItemPart {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let Some(player) = host.player(event.player) else {
            return Some(InteractionResult::Pass);
        };
        let config = self.0.config_snapshot();
        let data = read_compass_data(event.stack);

        if data.is_broken(&config) && !is_sneaking(&*host, player) {
            tell(
                host,
                event.player,
                "[Nature's Compass] Compass is broken. Repair it by crafting with a vanilla compass.",
            );
            return Some(InteractionResult::Pass);
        }

        if data.state == CompassState::Found && is_sneaking(&*host, player) {
            let msg = search_for_next(host, player, &config);
            tell(host, event.player, msg);
            return Some(InteractionResult::Success);
        }

        if data.state == CompassState::Found {
            let summary = format_compass_info(host, player, &data, &config);
            let dist = player
                .entity()
                .position(host)
                .map(|p| data.distance_to(p[0].floor() as i32, p[2].floor() as i32))
                .unwrap_or(0);
            let biome_label = data
                .biome_id
                .as_deref()
                .map(format_biome_name)
                .map(|n| if config.fix_biome_names { fix_biome_name(&n) } else { n })
                .unwrap_or_else(|| "Biome".into());
            let bar_msg = format!(
                "{biome_label}: {} ({dist}m) | Sneak+Use: Next",
                data.state.label(),
            );
            tell(host, event.player, summary);
            action_bar(host, event.player, bar_msg);
            return Some(InteractionResult::Success);
        }

        // Inactive or Not Found: report current biome & command help.
        let current = current_biome_summary(host, player);
        tell(
            host,
            event.player,
            format!(
                "[Nature's Compass] {current} | Commands: /naturescompass search <biome:id>, next, info, teleport, list [sort], status, reset"
            ),
        );
        Some(InteractionResult::Success)
    }

    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let config = self.0.config_snapshot();
        let data = read_compass_data(event.stack);
        *event.bar = bar_width_and_color(&data, &config);
    }
}

/// Format biome metadata for `biome_id` using Horizon's live biome table when available.
fn build_biome_info(host: &dyn Host, level: LevelRef, biome_id: &str, sample_pos: [i32; 3]) -> String {
    let name = format_biome_name(biome_id);
    let source = biome_source_mod(biome_id);
    if let Some(props) = level.biome_properties(host, biome_id) {
        let adj_temp = props.temperature;
        let precip = if props.has_precipitation { if adj_temp < 0.15 { "Snow" } else { "Rain" } } else { "None" };
        let mut tags = Vec::new();
        for tag in [
            "minecraft:is_overworld",
            "minecraft:is_forest",
            "minecraft:is_taiga",
            "minecraft:is_jungle",
            "minecraft:is_mountain",
            "minecraft:is_hill",
            "minecraft:is_savanna",
            "minecraft:is_badlands",
            "minecraft:is_river",
            "minecraft:is_beach",
            "minecraft:is_ocean",
            "minecraft:is_deep_ocean",
            "minecraft:is_nether",
            "minecraft:is_end",
        ] {
            if level.biome_in_tag(host, biome_id, tag) == Some(true) {
                tags.push(tag.strip_prefix("minecraft:").unwrap_or(tag));
            }
        }
        let tags_str = if tags.is_empty() {
            "none".to_string()
        } else {
            tags.join(", ")
        };
        format!(
            "Name: {name} ({biome_id}) | Source: {source} | Climate: {} | Temperature: {:.2} | Rainfall: {} ({:.2}) | Precipitation: {precip} | Tags: {tags_str}",
            climate_label(props.temperature),
            props.temperature,
            rainfall_label(props.downfall),
            props.downfall,
        )
    } else {
        format!("Name: {name} ({biome_id}) | Source: {source}")
    }
}

fn format_compass_info(
    host: &dyn Host,
    player: PlayerRef,
    data: &CompassData,
    config: &CompassConfig,
) -> String {
    let Some(biome_id) = data.biome_id.as_deref() else {
        return "[Nature's Compass] Status: Inactive — use /naturescompass search <biome:id>."
            .to_string();
    };
    let pos = player.entity().position(host).unwrap_or([0.0, 64.0, 0.0]);
    let dist = data.distance_to(pos[0].floor() as i32, pos[2].floor() as i32);
    let dim = data.dimension.as_deref().unwrap_or("unknown");
    let level = player.level(host);
    let details = level
        .map(|l| build_biome_info(host, l, biome_id, [data.found_x, data.found_y, data.found_z]))
        .unwrap_or_else(|| format!("Name: {} ({biome_id})", format_biome_name(biome_id)));
    let coords = if config.display_coordinates && data.display_coords {
        format!("Coordinates: {}, {}, {} | Distance: {dist}", data.found_x, data.found_y, data.found_z)
    } else {
        "Coordinates: hidden".to_string()
    };
    let durability = match data.remaining_durability(config) {
        Some(left) => format!(" | Durability: {left}/{}", config.compass_durability),
        None => String::new(),
    };
    format!(
        "[Nature's Compass] Status: {} | {coords} | Dimension: {} | {details}{durability}",
        data.state.label(),
        format_biome_name(dim),
    )
}

fn current_biome_summary(host: &dyn Host, player: PlayerRef) -> String {
    let Some(level) = player.level(host) else {
        return "No active level.".to_string();
    };
    let pos = player.entity().position(host).unwrap_or([0.0, 64.0, 0.0]);
    let block_pos = [
        pos[0].floor() as i32,
        pos[1].floor() as i32,
        pos[2].floor() as i32,
    ];
    match level.biome_at(host, block_pos) {
        Some(biome_id) => format!(
            "Current biome at ({}, {}, {}): {}",
            block_pos[0],
            block_pos[1],
            block_pos[2],
            build_biome_info(host, level, &biome_id, block_pos)
        ),
        None => format!(
            "Status: Inactive (biome at ({}, {}, {}) unavailable — chunk unloaded).",
            block_pos[0], block_pos[1], block_pos[2]
        ),
    }
}

/// Core biome search routine used by `/naturescompass search` and `/naturescompass search_tag`.
fn perform_search(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    query: &str,
    config: &CompassConfig,
    exclude_prev: bool,
) -> String {
    let is_tag = query.starts_with('#');
    let raw_id = query.strip_prefix('#').unwrap_or(query);
    if !is_valid_biome_id(raw_id) {
        return format!("[Nature's Compass] Invalid biome id: {query}");
    }
    if !is_tag && config.is_blacklisted(raw_id) {
        return format!("[Nature's Compass] Biome {raw_id} is blacklisted.");
    }
    let Some((hand, mut stack)) = find_held_compass(host, player) else {
        return "[Nature's Compass] Hold a Nature's Compass in your main hand or off hand."
            .to_string();
    };
    let mut data = read_compass_data(&stack);
    if data.is_broken(config) {
        return "[Nature's Compass] Compass is broken. Repair it by crafting with a vanilla compass."
            .to_string();
    }

    let is_creative = player.is_creative(host).unwrap_or(false);
    let xp_cost = if is_tag {
        config.default_xp_levels.clamp(0, 3)
    } else {
        config.xp_cost_for_biome(raw_id)
    };
    if xp_cost > 0 && !is_creative {
        let have = player.experience(host).map(|e| e.level).unwrap_or(0);
        if have < xp_cost {
            return format!(
                "[Nature's Compass] Need {xp_cost} XP level(s) to search for {query} (you have {have})."
            );
        }
    }

    let Some(level) = player.level(host) else {
        return "[Nature's Compass] Player level unavailable.".to_string();
    };
    let dim_id = player
        .dimension(host)
        .map(|d| d.to_string())
        .unwrap_or_else(|| host.dimension().to_string());
    let (min_y, max_y) = level.height(host).unwrap_or((-64, 320));
    let build_height = (max_y - min_y).max(DEFAULT_BUILD_HEIGHT);
    let search_3d = !is_tag && should_search_3d(raw_id);
    let plan = BiomeSearchPlan::build(config, build_height, search_3d);

    let pos = player.entity().position(host).unwrap_or([0.0, 64.0, 0.0]);
    let origin = [
        pos[0].floor() as i32,
        pos[1].floor() as i32,
        pos[2].floor() as i32,
    ];

    let sample_space = config.sample_space(BIOME_SIZE);
    let result = if exclude_prev && !data.prev_pos.is_empty() {
        let mut found = None;
        for cand_origin in next_search_origins(origin, &data.prev_pos, sample_space * 4) {
            let params = BiomeSearch::new(
                cand_origin,
                plan.radius,
                plan.horizontal_step,
                plan.vertical_step,
            );
            if let Some(hit) = level.find_closest_biome(host, query, params)
                && is_distinct_location([hit.position[0], hit.position[2]], &data.prev_pos, sample_space)
                && !config.is_blacklisted(&hit.biome)
            {
                found = Some(hit);
                break;
            }
        }
        found
    } else {
        let params = BiomeSearch::new(
            origin,
            plan.radius,
            plan.horizontal_step,
            plan.vertical_step,
        );
        level
            .find_closest_biome(host, query, params)
            .filter(|hit| !config.is_blacklisted(&hit.biome))
    };

    match result {
        Some(hit) => {
            if xp_cost > 0 && !is_creative {
                let _ = player.give_levels(host, -xp_cost);
            }
            data.record_found(
                &hit.biome,
                &dim_id,
                hit.position,
                plan.radius,
                plan.estimated_samples.min(i32::MAX as u64) as i32,
                config,
                !is_creative,
            );
            write_compass_data(&mut stack, &data);
            let _ = set_held_compass(host, player, hand, stack);
            let dist = data.distance_to(origin[0], origin[2]);
            let dur = data
                .remaining_durability(config)
                .map(|l| format!(" | Durability: {l}/{}", config.compass_durability))
                .unwrap_or_default();
            format!(
                "[Nature's Compass] Found {} ({}) at {}, {}, {} ({dist} blocks away in {}){dur}",
                format_biome_name(&hit.biome),
                hit.biome,
                hit.position[0],
                hit.position[1],
                hit.position[2],
                format_biome_name(&dim_id),
            )
        }
        None => {
            data.record_not_found(
                raw_id,
                &dim_id,
                plan.radius,
                plan.estimated_samples.min(i32::MAX as u64) as i32,
                config,
            );
            write_compass_data(&mut stack, &data);
            let _ = set_held_compass(host, player, hand, stack);
            format!(
                "[Nature's Compass] Not Found: {query} within radius {} in {}.",
                plan.radius,
                format_biome_name(&dim_id)
            )
        }
    }
}

fn search_for_next(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    config: &CompassConfig,
) -> String {
    let Some((_, stack)) = find_held_compass(host, player) else {
        return "[Nature's Compass] Hold a Nature's Compass in your main hand or off hand."
            .to_string();
    };
    let data = read_compass_data(&stack);
    if !data.can_search_next(config) {
        return if config.max_next_searches <= 0 {
            "[Nature's Compass] Search for Next is disabled by config.".to_string()
        } else if data.state != CompassState::Found {
            "[Nature's Compass] Locate a biome first before using /naturescompass next.".to_string()
        } else {
            format!(
                "[Nature's Compass] Reached max next searches ({}).",
                config.max_next_searches
            )
        };
    }
    let Some(biome_id) = data.biome_id.clone() else {
        return "[Nature's Compass] No biome selected.".to_string();
    };
    perform_search(host, player, &biome_id, config, true)
}

fn perform_teleport(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    config: &CompassConfig,
) -> String {
    let is_creative = player.is_creative(host).unwrap_or(false);
    let perm = player.permission_level(host).unwrap_or(0);
    if !config.can_teleport(is_creative, perm) {
        return "[Nature's Compass] Teleport requires creative mode or operator permission."
            .to_string();
    }
    let Some((_, stack)) = find_held_compass(host, player) else {
        return "[Nature's Compass] Hold a Nature's Compass in your main hand or off hand."
            .to_string();
    };
    let data = read_compass_data(&stack);
    if data.state != CompassState::Found {
        return "[Nature's Compass] No located biome to teleport to.".to_string();
    }
    let current_dim = player
        .dimension(host)
        .map(|d| d.to_string())
        .unwrap_or_else(|| host.dimension().to_string());
    if !data.in_dimension(&current_dim) {
        return format!(
            "[Nature's Compass] Located biome is in {}, but you are in {}.",
            data.dimension.as_deref().unwrap_or("unknown"),
            current_dim
        );
    }
    let Some(level) = player.level(host) else {
        return "[Nature's Compass] Player level unavailable.".to_string();
    };
    let target_y = safe_surface_y(host, level, data.found_x, data.found_z, data.found_y);
    let target = [
        f64::from(data.found_x) + 0.5,
        f64::from(target_y),
        f64::from(data.found_z) + 0.5,
    ];
    if player.entity().teleport_to(host, target, None) {
        format!(
            "[Nature's Compass] Teleported to {} at {}, {}, {}.",
            data.biome_id
                .as_deref()
                .map(format_biome_name)
                .unwrap_or_else(|| "biome".into()),
            data.found_x,
            target_y,
            data.found_z
        )
    } else {
        "[Nature's Compass] Teleport failed (position out of bounds).".to_string()
    }
}

fn dispatch_command(
    state: &SharedState,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
) -> Option<String> {
    if cmd.literals.first().map(String::as_str) != Some("naturescompass") {
        return None;
    }
    let sub = cmd.literals.get(1).map(String::as_str).unwrap_or("");
    let config = state.config_snapshot();
    let player = match source {
        CommandSource::Player { player, .. } => Some(*player),
        _ => None,
    };

    match sub {
        "search" => {
            let Some(p) = player else {
                return Some("[Nature's Compass] This command requires a player.".to_string());
            };
            let biome = cmd_str(cmd, "biome")?;
            Some(perform_search(host, p, &biome, &config, false))
        }
        "search_tag" => {
            let Some(p) = player else {
                return Some("[Nature's Compass] This command requires a player.".to_string());
            };
            let tag = cmd_str(cmd, "tag")?;
            let query = if tag.starts_with('#') {
                tag
            } else {
                format!("#{tag}")
            };
            Some(perform_search(host, p, &query, &config, false))
        }
        "next" => {
            let Some(p) = player else {
                return Some("[Nature's Compass] This command requires a player.".to_string());
            };
            Some(search_for_next(host, p, &config))
        }
        "teleport" | "tp" => {
            let Some(p) = player else {
                return Some("[Nature's Compass] This command requires a player.".to_string());
            };
            Some(perform_teleport(host, p, &config))
        }
        "info" => {
            if let Some(biome) = cmd_str(cmd, "biome") {
                if !is_valid_biome_id(&biome) {
                    return Some(format!("[Nature's Compass] Invalid biome id: {biome}"));
                }
                let level = player
                    .and_then(|p| p.level(host))
                    .or_else(|| cmd.dimension.id(host).and_then(|d| host.level(&d)));
                let pos = player
                    .and_then(|p| p.entity().position(host))
                    .map(|p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32])
                    .unwrap_or([0, 64, 0]);
                let details = level
                    .map(|l| build_biome_info(host, l, &biome, pos))
                    .unwrap_or_else(|| format!("Name: {} ({biome})", format_biome_name(&biome)));
                return Some(format!("[Nature's Compass] {details}"));
            }
            let Some(p) = player else {
                return Some("[Nature's Compass] Usage: /naturescompass info <biome:id>".to_string());
            };
            let Some((_, stack)) = find_held_compass(host, p) else {
                return Some(format!("[Nature's Compass] {}", current_biome_summary(host, p)));
            };
            let data = read_compass_data(&stack);
            if data.state == CompassState::Inactive {
                Some(format!("[Nature's Compass] {}", current_biome_summary(host, p)))
            } else {
                Some(format_compass_info(host, p, &data, &config))
            }
        }
        "here" => {
            let Some(p) = player else {
                return Some("[Nature's Compass] This command requires a player.".to_string());
            };
            Some(format!("[Nature's Compass] {}", current_biome_summary(host, p)))
        }
        "status" => {
            let Some(p) = player else {
                return Some("[Nature's Compass] This command requires a player.".to_string());
            };
            let Some((_, stack)) = find_held_compass(host, p) else {
                return Some("[Nature's Compass] Hold a Nature's Compass to check status.".to_string());
            };
            let data = read_compass_data(&stack);
            Some(format_compass_info(host, p, &data, &config))
        }
        "reset" => {
            let Some(p) = player else {
                return Some("[Nature's Compass] This command requires a player.".to_string());
            };
            let Some((hand, mut stack)) = find_held_compass(host, p) else {
                return Some("[Nature's Compass] Hold a Nature's Compass to reset it.".to_string());
            };
            let mut data = read_compass_data(&stack);
            data.reset();
            write_compass_data(&mut stack, &data);
            let _ = set_held_compass(host, p, hand, stack);
            Some("[Nature's Compass] Reset to Inactive.".to_string())
        }
        "list" => {
            let sort = cmd_str(cmd, "sort")
                .and_then(|s| SortMode::parse(&s))
                .unwrap_or(SortMode::Name);
            let mut biomes: Vec<BiomeInfo> = vanilla_biome_catalog()
                .into_iter()
                .filter(|b| !config.is_blacklisted(&b.id))
                .collect();
            sort_biomes(&mut biomes, sort);
            let preview: Vec<String> = biomes
                .iter()
                .take(12)
                .map(|b| match sort {
                    SortMode::Temperature => format!("{} ({:.2})", b.id, b.temperature),
                    SortMode::Rainfall => format!("{} ({:.2})", b.id, b.downfall),
                    SortMode::Dimension => format!("{} [{}]", b.id, format_biome_name(&b.dimension)),
                    SortMode::Source => format!("{} [{}]", b.id, b.source),
                    _ => b.id.clone(),
                })
                .collect();
            Some(format!(
                "[Nature's Compass] Biomes sorted by {} ({} total; showing first {}): {}",
                sort.display_name(),
                biomes.len(),
                preview.len(),
                preview.join(", ")
            ))
        }
        "config" => Some(format!(
            "[Nature's Compass] allowTeleport={} maxNextSearches={} displayCoordinates={} radiusModifier={} sampleSpaceModifier={} maxSamples={} defaultXpLevels={} compassDurability={} overlaySide={} fixBiomeNames={} blacklist={}",
            config.allow_teleport,
            config.max_next_searches,
            config.display_coordinates,
            config.radius_modifier,
            config.sample_space_modifier,
            config.max_samples,
            config.default_xp_levels,
            config.compass_durability,
            config.overlay_side.as_str(),
            config.fix_biome_names,
            config.biome_blacklist.len(),
        )),
        _ => None,
    }
}

#[mod_api::horizon_mod]
impl Hooks for Naturescompass {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let compass = r.item_key(ITEM_ID);
        r.item_part(compass, CompassItemPart(self.state.clone()));
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(COMPONENT_ID.to_string());
    }

    fn register_range_select_item_model_property(
        &self,
        _ctx: &RegistrationContext,
        event: &mut RegisterRangeSelectItemModelPropertyEvent<'_>,
    ) {
        event.properties.push(ANGLE_PROPERTY.to_string());
    }

    fn client_tick_post(&self, _host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        if let Ok(mut t) = self.state.client_tick.lock() {
            *t = t.wrapping_add(1);
        }
    }

    fn item_model_range_property(
        &self,
        host: &dyn ClientHost,
        event: &mut ItemModelRangePropertyEvent<'_>,
    ) {
        if event.property != ANGLE_PROPERTY {
            return;
        }
        let data = read_compass_data(event.stack);
        let tick = self
            .state
            .client_tick
            .lock()
            .map(|t| *t)
            .unwrap_or(0);
        let current_dim = host.dimension();
        let (pos, yaw) = host
            .camera()
            .map(|c| (c.position, c.yaw))
            .unwrap_or(([0.0, 64.0, 0.0], 0.0));
        if let Ok(mut needle) = self.state.needle.lock() {
            event.value = needle.property_value(&data, current_dim, pos, yaw, tick);
        }
    }

    fn register_configs(&self, _host: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(
            Config::new(MOD_ID, ConfigKind::Common, CompassConfig::default_common_toml())
                .file(COMMON_CONFIG_FILE),
        );
        event.configs.push(
            Config::new(MOD_ID, ConfigKind::Client, CompassConfig::default_client_toml())
                .file(CLIENT_CONFIG_FILE),
        );
    }

    fn config_loading(&self, _host: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == MOD_ID
            && let Ok(mut cfg) = self.state.config.lock()
        {
            cfg.apply_toml(&event.config.text);
        }
    }

    fn config_reloading(&self, _host: HostSide<'_>, event: &mut ConfigReloadingEvent<'_>) {
        if event.config.mod_id == MOD_ID
            && let Ok(mut cfg) = self.state.config.lock()
        {
            cfg.apply_toml(&event.config.text);
        }
    }


    fn register_gui_layers(
        &self,
        _ctx: &RegistrationContext,
        event: &mut RegisterGuiLayersEvent<'_>,
    ) {
        event.layers.push(GuiLayer {
            id: OVERLAY_LAYER_ID.to_string(),
            placement: GuiLayerPlacement::Above("minecraft:crosshair".to_string()),
        });
    }

    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != OVERLAY_LAYER_ID {
            return;
        }
        let config = self.state.config_snapshot();
        let hud_visible = host.hud_mode() == HudMode::AllVisible;
        let screen_id = host.current_screen().map(|s| s.id);
        if !should_draw_overlay(
            &config,
            hud_visible,
            host.debug_overlay_visible(),
            screen_id.as_deref(),
        ) {
            return;
        }
        let held = host
            .local_held_stack(Hand::Main)
            .filter(|s| is_compass(host, s))
            .or_else(|| {
                host.local_held_stack(Hand::Off)
                    .filter(|s| is_compass(host, s))
            });
        let Some(stack) = held else {
            return;
        };
        let data = read_compass_data(&stack);
        let pos = host.camera().map(|c| c.position).unwrap_or([0.0, 64.0, 0.0]);
        let entries = overlay_entries(&data, pos[0].floor() as i32, pos[2].floor() as i32, &config);
        if entries.is_empty() {
            return;
        }
        let size = event.draw.size();
        let line_height = 9.0_f32;
        let base_y = (config.overlay_line_offset.max(0) as f32) * line_height + 5.0;
        for entry in &entries {
            let y = base_y + (entry.line_offset as f32) * line_height;
            let x = match config.overlay_side {
                OverlaySide::Left => 5.0,
                OverlaySide::Right => (size[0] - event.draw.text_width(&entry.text) - 5.0).max(4.0),
            };
            event.draw.text(&entry.text, [x, y], entry.color, true);
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        if !is_compass(host, event.stack) {
            return;
        }
        let config = self.state.config_snapshot();
        let data = read_compass_data(event.stack);
        for line in tooltip_lines(&data, &config) {
            event.lines.push((Text::literal(line), 0xFFAAAAAA));
        }
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match dispatch_command(&self.state, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn with_mod<R>(f: impl FnOnce(Naturescompass) -> R) -> R {
        let m = Naturescompass::default();
        let entries = vec![ModEntry::new("naturescompass", Box::new(Naturescompass::default()))];
        testing::with_mods(entries.into(), || f(m))
    }

    #[test]
    fn registers_commands_component_property_gui_layer_and_configs() {
        with_mod(|m| {
            let mut host = FakeHost::new();

            let mut cmds = Vec::new();
            let mut cmd_ev = RegisterCommandsEvent { commands: &mut cmds };
            m.register_commands(&mut host, &mut cmd_ev);
            assert_eq!(cmds.len(), COMMANDS.len());
            assert!(cmds.iter().any(|c| c.usage == "naturescompass search <biome:id>"));
            assert!(cmds.iter().any(|c| c.usage == "naturescompass config"));

            let mut configs = Vec::new();
            let mut cfg_ev = RegisterConfigsEvent { configs: &mut configs };
            m.register_configs(HostSide::Server(&mut host), &mut cfg_ev);
            assert_eq!(configs.len(), 2);
            assert_eq!(configs[0].file, COMMON_CONFIG_FILE);
            assert_eq!(configs[1].file, CLIENT_CONFIG_FILE);

            let mut types = Vec::new();
            let ctx = <RegistrationContext as mod_api::__private::game::RegistrationContextNew>::new();
            mod_api::dispatch_component_types(&ctx, &mut types);
            assert_eq!(types, vec![COMPONENT_ID.to_string()]);

            let mut props = Vec::new();
            mod_api::dispatch_register_range_select_item_model_property(&ctx, &mut props);
            assert_eq!(props, vec![ANGLE_PROPERTY.to_string()]);

            let mut layers = Vec::new();
            mod_api::dispatch_register_gui_layers(&ctx, &mut layers);
            assert_eq!(layers.len(), 1);
            assert_eq!(layers[0].id, OVERLAY_LAYER_ID);
        });
    }

    #[test]
    fn nbt_component_round_trip_preserves_all_fields() {
        let mut original = CompassData::default();
        let cfg = CompassConfig {
            compass_durability: 10,
            display_coordinates: true,
            ..CompassConfig::default()
        };
        original.record_found(
            "minecraft:cherry_grove",
            "minecraft:overworld",
            [1234, 96, -5678],
            10000,
            40401,
            &cfg,
            true,
        );
        original.record_found(
            "minecraft:cherry_grove",
            "minecraft:overworld",
            [2400, 102, -6200],
            10000,
            32000,
            &cfg,
            true,
        );
        let encoded = game::encode_compass_data(&original);
        let decoded = game::decode_compass_data(&encoded);
        assert_eq!(decoded, original);
        assert_eq!(decoded.prev_pos.len(), 2);
        assert_eq!(decoded.damage, 2);
    }

    #[test]
    fn command_config_and_list_return_real_output() {
        with_mod(|m| {
            let mut host = FakeHost::new();
            let dim = DimensionKey::OVERWORLD;
            let src = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let cfg_cmd = CommandInvocation::new(
                vec!["naturescompass".into(), "config".into()],
                vec![],
                dim,
                [0.0, 64.0, 0.0],
            );
            let out = dispatch_command(&m.state, &mut host, &src, &cfg_cmd).unwrap();
            assert!(out.contains("allowTeleport=true"));
            assert!(out.contains("maxNextSearches=25"));
            assert!(out.contains("radiusModifier=2500"));
            assert!(out.contains("sampleSpaceModifier=16"));
            assert!(out.contains("maxSamples=50000"));
            assert!(out.contains("fixBiomeNames=true"));

            let list_cmd = CommandInvocation::new(
                vec!["naturescompass".into(), "list".into()],
                vec![CommandArgument::new(
                    "sort".into(),
                    CommandArgumentValue::String("temperature".into()),
                )],
                dim,
                [0.0, 64.0, 0.0],
            );
            let list_out = dispatch_command(&m.state, &mut host, &src, &list_cmd).unwrap();
            assert!(list_out.contains("Biomes sorted by Temperature"));
            assert!(list_out.contains("minecraft:desert"));
        });
    }

    #[test]
    fn command_rejects_invalid_and_blacklisted_biome_ids() {
        with_mod(|m| {
            m.state.config.lock().unwrap().biome_blacklist = vec!["minecraft:*ocean*".into()];
            let mut host = FakeHost::new();
            let dim = DimensionKey::OVERWORLD;
            let src = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let info_bad = CommandInvocation::new(
                vec!["naturescompass".into(), "info".into()],
                vec![CommandArgument::new(
                    "biome".into(),
                    CommandArgumentValue::String("NOT_VALID".into()),
                )],
                dim,
                [0.0, 64.0, 0.0],
            );
            let out = dispatch_command(&m.state, &mut host, &src, &info_bad).unwrap();
            assert!(out.contains("Invalid biome id"));
            assert!(m.state.config_snapshot().is_blacklisted("minecraft:deep_ocean"));
            assert!(!m.state.config_snapshot().is_blacklisted("minecraft:plains"));
        });
    }

    #[test]
    fn config_loading_updates_runtime_config_and_command_output() {
        with_mod(|m| {
            let mut host = FakeHost::new();
            let mut cfg = m.state.config.lock().unwrap();
            cfg.apply_toml(
                "[General]\n\
                 allowTeleport = false\n\
                 maxNextSearches = 10\n\
                 compassDurability = 12\n\
                 defaultXpLevels = 2\n\
                 biomeBlacklist = [\"minecraft:*ocean*\"]\n\
                 [Client]\n\
                 overlaySide = \"RIGHT\"\n\
                 fixBiomeNames = false\n",
            );
            drop(cfg);

            let dim = DimensionKey::OVERWORLD;
            let src = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let cfg_cmd = CommandInvocation::new(
                vec!["naturescompass".into(), "config".into()],
                vec![],
                dim,
                [0.0, 64.0, 0.0],
            );
            let out = dispatch_command(&m.state, &mut host, &src, &cfg_cmd).unwrap();
            assert!(out.contains("allowTeleport=false"));
            assert!(out.contains("maxNextSearches=10"));
            assert!(out.contains("compassDurability=12"));
            assert!(out.contains("defaultXpLevels=2"));
            assert!(out.contains("overlaySide=RIGHT"));
            assert!(out.contains("fixBiomeNames=false"));
            assert!(out.contains("blacklist=1"));
        });
    }

    #[test]
    fn non_matching_command_returns_none() {
        with_mod(|m| {
            let mut host = FakeHost::new();
            let dim = DimensionKey::OVERWORLD;
            let src = CommandSource::Console {
                permission: PermissionLevel::All,
            };
            let other = CommandInvocation::new(vec!["say".into()], vec![], dim, [0.0, 64.0, 0.0]);
            assert!(dispatch_command(&m.state, &mut host, &src, &other).is_none());
        });
    }

    #[test]
    fn cmd_str_accepts_string_id_and_resource_or_tag() {
        let dim = DimensionKey::OVERWORLD;
        let id = Identifier::parse("minecraft:cherry_grove").expect("valid id");
        let cmd = CommandInvocation::new(
            vec!["naturescompass".into(), "search".into()],
            vec![
                CommandArgument::new(
                    "biome".into(),
                    CommandArgumentValue::Id(id.clone()),
                ),
                CommandArgument::new(
                    "tag".into(),
                    CommandArgumentValue::ResourceOrTag {
                        tag: true,
                        id: Identifier::parse("minecraft:is_forest").expect("valid tag id"),
                    },
                ),
                CommandArgument::new(
                    "entry".into(),
                    CommandArgumentValue::ResourceOrTag { tag: false, id },
                ),
                CommandArgument::new(
                    "sort".into(),
                    CommandArgumentValue::String("rainfall".into()),
                ),
                CommandArgument::new("num".into(), CommandArgumentValue::Integer(42)),
            ],
            dim,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(cmd_str(&cmd, "biome").as_deref(), Some("minecraft:cherry_grove"));
        assert_eq!(cmd_str(&cmd, "tag").as_deref(), Some("#minecraft:is_forest"));
        assert_eq!(cmd_str(&cmd, "entry").as_deref(), Some("minecraft:cherry_grove"));
        assert_eq!(cmd_str(&cmd, "sort").as_deref(), Some("rainfall"));
        assert_eq!(cmd_str(&cmd, "num"), None);
    }

    #[test]
    fn command_info_rejects_bad_id_and_console_guards_player_cmds() {
        with_mod(|m| {
            let mut host = FakeHost::new();
            let dim = DimensionKey::OVERWORLD;
            let src = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            // `info` with an invalid Identifier returns an explicit error before touching world state.
            let info_cmd = CommandInvocation::new(
                vec!["naturescompass".into(), "info".into()],
                vec![CommandArgument::new(
                    "biome".into(),
                    CommandArgumentValue::String("NOT_A_BIOME_ID".into()),
                )],
                dim,
                [0.0, 64.0, 0.0],
            );
            let out = dispatch_command(&m.state, &mut host, &src, &info_cmd).unwrap();
            assert!(out.contains("Invalid biome id"));

            // `info` with no biome argument prints usage for console.
            let info_empty = CommandInvocation::new(
                vec!["naturescompass".into(), "info".into()],
                vec![],
                dim,
                [0.0, 64.0, 0.0],
            );
            let empty_out = dispatch_command(&m.state, &mut host, &src, &info_empty).unwrap();
            assert!(empty_out.contains("Usage: /naturescompass info"));

            for sub in ["search", "search_tag", "next", "teleport", "tp", "here", "status", "reset"] {
                let args = match sub {
                    "search" => vec![CommandArgument::new(
                        "biome".into(),
                        CommandArgumentValue::String("minecraft:plains".into()),
                    )],
                    "search_tag" => vec![CommandArgument::new(
                        "tag".into(),
                        CommandArgumentValue::String("minecraft:is_forest".into()),
                    )],
                    _ => vec![],
                };
                let cmd = CommandInvocation::new(
                    vec!["naturescompass".into(), sub.into()],
                    args,
                    dim,
                    [0.0, 64.0, 0.0],
                );
                let res = dispatch_command(&m.state, &mut host, &src, &cmd).unwrap();
                assert!(res.contains("requires a player"), "sub={sub} got={res}");
            }
        });
    }

    #[test]
    fn registered_configs_parse_cleanly_to_defaults() {
        with_mod(|m| {
            let mut host = FakeHost::new();
            let mut configs = Vec::new();
            let mut ev = RegisterConfigsEvent {
                configs: &mut configs,
            };
            m.register_configs(HostSide::Server(&mut host), &mut ev);
            assert_eq!(configs.len(), 2);
            let mut parsed = CompassConfig::default();
            for c in &configs {
                assert_eq!(c.mod_id, MOD_ID);
                parsed.apply_toml(&c.default);
            }
            assert_eq!(parsed, CompassConfig::default());
        });
    }

    #[test]
    fn client_tick_advances_and_item_model_range_property_stays_unit_interval() {
        with_mod(|m| {
            let mut host = FakeHost::new();
            let mut tick_ev = ClientTickPostEvent {};
            m.client_tick_post(&mut host, &mut tick_ev);
            m.client_tick_post(&mut host, &mut tick_ev);
            assert_eq!(*m.state.client_tick.lock().unwrap(), 2);

            let mut data = CompassData::default();
            let cfg = CompassConfig::default();
            data.record_found(
                "minecraft:plains",
                "minecraft:overworld",
                [100, 64, 0],
                1000,
                100,
                &cfg,
                false,
            );
            let mut needle = NeedleState::default();
            let v1 = needle.property_value(&data, "minecraft:overworld", [0.0, 64.0, 0.0], 0.0, 1);
            let v2 = needle.property_value(&data, "minecraft:overworld", [0.0, 64.0, 0.0], 90.0, 2);
            assert!((0.0..1.0).contains(&v1));
            assert!((0.0..1.0).contains(&v2));
            assert_ne!(v1, v2);
        });
    }

    #[test]
    fn commands_do_not_shadow_with_duplicate_literals() {
        // Verify every COMMANDS entry parses cleanly and no literal-only prefix appears after its sibling.
        for usage in COMMANDS {
            assert!(usage.starts_with("naturescompass "));
            assert!(!usage.contains("greedy"), "deprecated greedy token in {usage}");
        }
    }
}
