//! TerraForged terrain nodes for Horizon's public native mod SDK.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use mod_api::{
    ClientHost, DensityFunction, DensityFunctionType, Flow, Hooks, PresetSpawnCenter,
    RegisterPresetEditorsEvent, Registrar, RegistrationContext, ScreenClosingEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenRenderPostEvent,
};
use mod_api::serde_json::Value;
use crate::{
    noise_registry::NoiseRegistry,
    preset_input::CellPresetInput,
    preset_editor::{self, apply_overrides},
    spawn,
};
use crate::{
    cell::Cell,
    density_primitives::{CellField, clamp_to_nearest_unit},
    graph::{GraphError, Noise},
    heightmap::Heightmap,
    kernel_sampler::{KernelSampler, SamplerOptions},
    preset::KernelPreset,
};

const PRESET: &str = include!("data/preset.rs");
const NOISES: &str = include!("data/noise-registry.rs");

#[path = "classic_source.rs"]
mod classic_source;
#[path = "customize.rs"]
mod customize;
#[path = "features.rs"]
mod features;

struct Terrain {
    preset: KernelPreset,
    ground: Noise,
    edge: Noise,
    samplers: Mutex<HashMap<i32, Weak<KernelSampler>>>,
}

impl Terrain {
    fn build_sampler(&self, seed: i32) -> Result<KernelSampler, String> {
        KernelSampler::new(
            &self.preset,
            seed,
            self.ground.clone(),
            self.edge.clone(),
            SamplerOptions::for_preset(&self.preset),
        )
        .map_err(|err| err.to_string())
    }

    /// Nodes with identical settings and seed share one tile cache. A closed
    /// graph can still be finishing a stronghold search while another opens.
    /// The catalog never owns the samplers past the last user of each seed.
    fn sampler(&self, seed: i64) -> Arc<KernelSampler> {
        let seed = seed as i32;
        let mut samplers = self.samplers.lock().expect("TerraForged sampler registry");
        if let Some(sampler) = samplers.get(&seed).and_then(Weak::upgrade) {
            return sampler;
        }
        samplers.retain(|_, sampler| sampler.strong_count() != 0);
        let sampler = Arc::new(
            self.build_sampler(seed)
                .expect("validated TerraForged preset"),
        );
        samplers.insert(seed, Arc::downgrade(&sampler));
        sampler
    }

    fn bind(self: Arc<Self>) -> BoundTerrain {
        BoundTerrain {
            shared: self,
            active: Mutex::default(),
        }
    }
}

// Each decoded node keeps only its last seed alive. Looking up another
// world's seed must not discard work still in use by this node.
struct BoundTerrain {
    shared: Arc<Terrain>,
    active: Mutex<Option<(i32, Arc<KernelSampler>)>>,
}

impl BoundTerrain {
    fn sampler(&self, seed: i64) -> Arc<KernelSampler> {
        // The TerraForged kernel uses the low 32 bits of the world seed.
        let mut active = self.active.lock().expect("TerraForged node sampler");
        if let Some((active_seed, sampler)) = active.as_ref()
            && *active_seed == seed as i32
        {
            return Arc::clone(sampler);
        }
        let sampler = self.shared.sampler(seed);
        *active = Some((seed as i32, Arc::clone(&sampler)));
        sampler
    }
}

struct TerrainCatalog {
    defaults: Value,
    bundled: Arc<Terrain>,
    configured: Mutex<Vec<(Value, Weak<Terrain>)>>,
}

impl TerrainCatalog {
    fn bundled() -> Result<Self, String> {
        let input = CellPresetInput::from_json(PRESET).map_err(|err| err.to_string())?;
        let noises = NoiseRegistry::from_json(NOISES).map_err(|err| err.to_string())?;
        let noise = |id| noises.get(id).map_err(|err| err.to_string());
        let bundled = Arc::new(Terrain {
            preset: input.kernel,
            ground: noise("reterraforged:terrain/ground")?,
            edge: noise("reterraforged:climate/biome_edge_shape")?,
            samplers: Mutex::default(),
        });
        Ok(Self {
            defaults: input.original,
            bundled,
            configured: Mutex::default(),
        })
    }

    fn terrain(&self, settings: Option<&Value>) -> Result<Arc<Terrain>, String> {
        let Some(settings) = settings else {
            return Ok(self.bundled.clone());
        };
        let overrides = settings
            .as_object()
            .ok_or("TerraForged preset settings must be an object")?;
        if overrides.is_empty() {
            return Ok(self.bundled.clone());
        }

        // Cache only live graph owners. This also shares a sampler between nodes of one preset.
        let mut configured = self.configured.lock().map_err(|err| err.to_string())?;
        configured.retain(|(_, terrain)| terrain.strong_count() != 0);
        if let Some(terrain) = configured
            .iter()
            .find(|(key, _)| key == settings)
            .and_then(|(_, terrain)| terrain.upgrade())
        {
            return Ok(terrain);
        }
        let preset = apply_overrides(&self.defaults, overrides)?;
        let terrain = Arc::new(Terrain {
            preset: CellPresetInput::from_value(preset)
                .map_err(|err| err.to_string())?
                .kernel,
            ground: self.bundled.ground.clone(),
            edge: self.bundled.edge.clone(),
            samplers: Mutex::default(),
        });
        // Kernel construction validates parameter relationships independently of the seed.
        terrain.build_sampler(0)?;
        if configured.len() < 16 {
            configured.push((settings.clone(), Arc::downgrade(&terrain)));
        }
        Ok(terrain)
    }
}

struct DensityType(Arc<TerrainCatalog>);

struct SpawnCenter(Arc<TerrainCatalog>);

impl PresetSpawnCenter for SpawnCenter {
    fn center(&self, seed: i64, overworld: &mod_api::Compound) -> Option<[i32; 2]> {
        // The editor checks that all density nodes agree.
        let mut dimensions = mod_api::Compound::from([(
            "minecraft:overworld".into(),
            mod_api::Tag::Compound(overworld.clone()),
        )]);
        let (settings, _) = customize::read_overrides(&mut dimensions)?;
        let terrain = self.0.terrain(Some(&Value::Object(settings))).ok()?;
        let sampler = terrain.sampler(seed);
        let map = sampler.heightmap();
        // Both presets fix spawnType. The continent geometry belongs to this world.
        let center = spawn::search_center(&self.0.defaults, map).ok()?;
        let world = &terrain.preset.world;
        if world.properties.spawn_type != "CONTINENT_CENTER" {
            return Some(center);
        }
        land_search_center(map, world.continent.continent_scale, center).ok()
    }
}

// A skipped continent reports (0, 0). A warped center can also be in the
// ocean. Preserve the configured center if its search area looks usable.
// Only Horizon sees the final blocks and can check clearance and fluids.
fn land_search_center(
    map: &Heightmap,
    scale: i32,
    center: [i32; 2],
) -> Result<[i32; 2], GraphError> {
    let near_land = |[x, z]: [i32; 2]| -> Result<bool, GraphError> {
        // Probe within the host's five-chunk radius without generating tiles.
        for (dx, dz) in [(0, 0), (64, 0), (-64, 0), (0, 64), (0, -64)] {
            let mut cell = Cell::default();
            map.apply_terrain(&mut cell, x as f32 + dx as f32, z as f32 + dz as f32)?;
            if cell.height >= map.levels.ground(1) {
                return Ok(true);
            }
        }
        Ok(false)
    };
    if near_land(center)? {
        return Ok(center);
    }

    // Sample one tectonic cell width in each direction. Several probes
    // can resolve to the same continent. Prefer the nearest to world origin.
    let mut candidates = std::collections::BTreeSet::new();
    for dz in -4..=4 {
        for dx in -4..=4 {
            let (x, z) = map
                .continent
                .nearest_center((dx * scale) as f32, (dz * scale) as f32)?;
            let distance = u64::from(x.unsigned_abs()).pow(2) + u64::from(z.unsigned_abs()).pow(2);
            candidates.insert((distance, [x, z]));
        }
    }
    for (_, candidate @ [x, z]) in candidates {
        if candidate != center
            && map.continent.edge_value(x as f32, z as f32)? >= map.control_points.inland
            && near_land(candidate)?
        {
            return Ok(candidate);
        }
    }
    Ok(center)
}

impl DensityFunctionType for DensityType {
    fn decode(&self, json: &str) -> Result<Arc<dyn DensityFunction>, String> {
        let node: Value = mod_api::serde_json::from_str(json).map_err(|err| err.to_string())?;
        let field = node["field"]
            .as_str()
            .ok_or("missing TerraForged cell field")?;
        let field = CellField::parse(field).map_err(|err| err.to_string())?;
        let quantize_height = match node.get("quantize_height") {
            None | Some(Value::Bool(false)) => false,
            Some(Value::Bool(true)) if field == CellField::Height => true,
            _ => {
                return Err(
                    "quantize_height must be a boolean and only height can be quantized".into(),
                );
            }
        };
        Ok(Arc::new(CellDensity {
            terrain: self.0.terrain(node.get("preset"))?.bind(),
            field,
            quantize_height,
        }))
    }
}

struct CellDensity {
    terrain: BoundTerrain,
    field: CellField,
    quantize_height: bool,
}

impl CellDensity {
    fn column(&self, sampler: &KernelSampler, x: i32, z: i32) -> f32 {
        let cell = sampler
            .sample(x, z)
            .expect("TerraForged tile generation failed");
        let heightmap = sampler.heightmap();
        let value = self
            .field
            .read(
                &cell,
                heightmap.levels,
                heightmap.control_points,
                &heightmap.terrains,
            )
            .expect("TerraForged cell field conversion failed");
        if self.quantize_height {
            clamp_to_nearest_unit(
                f64::from(value),
                self.terrain.shared.preset.world.properties.terrain_scaler(),
            ) as f32
        } else {
            value
        }
    }
}

impl DensityFunction for CellDensity {
    fn range(&self) -> [f32; 2] {
        // Use the SDK's largest conservative bounds rather than the Java metadata.
        [-1_000_000.0, 1_000_000.0]
    }

    fn varies_with_y(&self) -> bool {
        false
    }

    fn sample(&self, [x, _, z]: [i32; 3], seed: i64) -> f32 {
        self.column(&self.terrain.sampler(seed), x, z)
    }

    fn fill(
        &self,
        origin: [i32; 3],
        step: [i32; 3],
        count: [usize; 3],
        seed: i64,
        out: &mut [f32],
    ) {
        if count.contains(&0) {
            return;
        }
        let sampler = self.terrain.sampler(seed);
        let mut columns = out.chunks_exact_mut(count[1]);
        for z in 0..count[2] {
            let z = origin[2].wrapping_add((z as i32).wrapping_mul(step[2]));
            for x in 0..count[0] {
                let x = origin[0].wrapping_add((x as i32).wrapping_mul(step[0]));
                columns
                    .next()
                    .expect("Horizon volume buffer")
                    .fill(self.column(&sampler, x, z));
            }
        }
    }
}

#[derive(Default)]
struct TerraForged {
    customize: customize::Customize,
    ground: features::Ground,
}

#[mod_api::horizon_mod]
impl Hooks for TerraForged {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        #[cfg(target_arch = "wasm32")]
        let _ = registrar;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let terrain = Arc::new(TerrainCatalog::bundled().expect("bundled TerraForged inputs"));
            features::register(registrar, terrain.bundled.clone(), self.ground.clone());
            for preset in ["default", "classic"] {
                registrar.register_preset_spawn_center(preset, SpawnCenter(terrain.clone()));
            }
            registrar.register_biome_source(
                "classic",
                classic_source::ClassicSource(terrain.bundled.clone().bind()),
            );
            registrar.register_density_function_type("cell", DensityType(terrain));
        }
    }

    fn server_about_to_start(
        &self,
        host: &mut dyn mod_api::ServerHost,
        _: &mut mod_api::ServerAboutToStartEvent,
    ) {
        self.ground.resolve(host);
    }

    fn register_preset_editors(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterPresetEditorsEvent<'_>,
    ) {
        customize::register(event);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        self.customize.render(host, event);
    }

    fn screen_closing(&self, _: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        self.customize.close(event);
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        self.customize.key_pressed(host, event)
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        self.customize.mouse_pressed(host, event)
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        self.customize.mouse_released(host, event)
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        self.customize.mouse_dragged(host, event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_graphs_keep_their_samplers_until_the_last_owner_leaves() {
        let catalog = Arc::new(TerrainCatalog::bundled().unwrap());
        let decode = || {
            DensityType(catalog.clone())
                .decode(r#"{"field":"height"}"#)
                .unwrap()
        };
        let first = decode();
        let second = decode();
        let same_world = decode();
        let point = [6784, 81, 3808];
        let height = first.sample(point, 77);
        let original = Arc::downgrade(&catalog.bundled.sampler(77));
        assert_eq!(height, same_world.sample(point, 77 + (1_i64 << 32)));
        second.sample([6590, 82, 5810], i64::MIN + 41);
        // A previous world's ring search may still be sampling on another thread.
        let held = original.upgrade().expect("the first graph is still active");
        assert!(Arc::ptr_eq(&held, &catalog.bundled.sampler(77)));
        drop(held);
        drop(first);
        assert!(original.upgrade().is_some());
        drop(same_world);
        assert!(original.upgrade().is_none());
    }

    #[test]
    fn decoded_cell_matches_kernel_across_y_and_seed_switches() {
        let catalog = Arc::new(TerrainCatalog::bundled().unwrap());
        let terrain = catalog.bundled.clone();
        let density_type = DensityType(catalog);
        assert!(
            density_type
                .decode(r#"{"field":"height","quantize_height":8}"#)
                .is_err()
        );
        assert!(
            density_type
                .decode(r#"{"field":"erosion","quantize_height":true}"#)
                .is_err()
        );
        assert!(density_type.decode(r#"{"field":"undefined"}"#).is_err());
        let height = density_type.decode(r#"{"field":"height"}"#).unwrap();
        assert!(!height.varies_with_y());
        let quantized = density_type
            .decode(r#"{"field":"height","quantize_height":true}"#)
            .unwrap();
        let seeds = [8675309, i64::MIN + 41, 8675309];
        for seed in seeds {
            let sampler = terrain.sampler(seed);
            let expected = sampler.sample(-17, 21).unwrap().height;
            assert_eq!(
                height.sample([-17, 45, 21], seed).to_bits(),
                expected.to_bits()
            );
            let expected_quantized = clamp_to_nearest_unit(
                f64::from(expected),
                terrain.preset.world.properties.terrain_scaler(),
            ) as f32;
            assert_eq!(
                quantized.sample([-17, -5, 21], seed).to_bits(),
                expected_quantized.to_bits()
            );
            let mut actual = [f32::NAN; 12];
            height.fill([-17, -5, 21], [3, 2, -7], [3, 2, 2], seed, &mut actual);
            for (index, value) in actual.into_iter().enumerate() {
                let x = -17 + 3 * ((index / 2) % 3) as i32;
                let z = 21 - 7 * (index / 6) as i32;
                assert_eq!(
                    value.to_bits(),
                    sampler.sample(x, z).unwrap().height.to_bits()
                );
            }
        }
    }

    #[test]
    fn custom_presets_are_validated_and_distinct_for_the_same_seed() {
        let catalog = Arc::new(TerrainCatalog::bundled().unwrap());
        let density_type = DensityType(catalog.clone());
        for preset in [
            r#"null"#,
            r#"{"unknown":true}"#,
            r#"{"/world/continent/continentScale":200}"#,
            r#"{"/world/continent/continentScale":750.5}"#,
            r#"{"/miscellaneous/classicBiomeVariants":1}"#,
        ] {
            assert!(
                density_type
                    .decode(&format!(r#"{{"field":"height","preset":{preset}}}"#))
                    .is_err()
            );
        }
        let overrides = mod_api::serde_json::json!({"/world/continent/continentScale": 500});
        let edited = catalog.terrain(Some(&overrides)).unwrap();
        assert!(Arc::ptr_eq(
            &edited,
            &catalog.terrain(Some(&overrides)).unwrap()
        ));
        assert!(!Arc::ptr_eq(&edited, &catalog.terrain(None).unwrap()));
        let default = density_type.decode(r#"{"field":"continent"}"#).unwrap();
        let custom = density_type
            .decode(&format!(r#"{{"field":"continent","preset":{overrides}}}"#))
            .unwrap();
        let point = [341, 100, -590];
        let seed = 42;
        let expected = CellDensity {
            terrain: edited.clone().bind(),
            field: CellField::Continent,
            quantize_height: false,
        };
        assert_eq!(
            custom.sample(point, seed).to_bits(),
            expected
                .column(&edited.sampler(seed), point[0], point[2])
                .to_bits()
        );
        assert_ne!(
            default.sample(point, seed).to_bits(),
            custom.sample(point, seed).to_bits()
        );
    }

    fn spawn_stem(a: i64, b: i64) -> mod_api::Compound {
        use mod_api::Tag;
        let cell = |scale| {
            Tag::compound([
                ("type", Tag::String("terraforged:cell".into())),
                (
                    "preset",
                    Tag::compound([("/world/continent/continentScale", Tag::Long(scale))]),
                ),
            ])
        };
        mod_api::Compound::from([(
            "generator".into(),
            Tag::compound([("settings", Tag::List(vec![cell(a), cell(b)]))]),
        )])
    }

    #[test]
    fn spawn_follows_the_java_center_and_each_worlds_saved_continents() {
        let provider = SpawnCenter(Arc::new(TerrainCatalog::bundled().unwrap()));
        let bundled = spawn_stem(3000, 3000);
        for (seed, center) in [
            (0, [2511, 1777]),
            (1, [-6438, 1692]),
            (-1, [2297, -6410]),
            (8675309, [2298, -6656]),
            (4294967297, [-6438, 1692]),
        ] {
            assert_eq!(provider.center(seed, &bundled), Some(center));
        }
        let edited = provider.center(8675309, &spawn_stem(5300, 5300)).unwrap();
        assert_eq!(edited, [4060, -11758]);
        assert_eq!(provider.center(8675309, &bundled), Some([2298, -6656]));
        assert_eq!(provider.center(8675309, &spawn_stem(5300, 3000)), None);
        assert_eq!(provider.center(8675309, &spawn_stem(-1, -1)), None);
        assert_eq!(provider.center(8675309, &mod_api::Compound::new()), None);
    }

    #[test]
    fn skipped_continents_use_nearby_land_at_the_saved_scale() {
        let catalog = Arc::new(TerrainCatalog::bundled().unwrap());
        let provider = SpawnCenter(catalog.clone());
        let seed = i64::MIN + 41;
        let sampler = catalog.bundled.sampler(seed);
        // Java returns the empty cell's coordinates when it skips the
        // continent at the origin. Keep that reference calculation intact.
        assert_eq!(
            spawn::search_center(&catalog.defaults, sampler.heightmap()).unwrap(),
            [0, 0]
        );
        for (scale, expected) in [(3000, [6590, 5810]), (5300, [11643, 10265])] {
            let stem = spawn_stem(scale, scale);
            assert_eq!(provider.center(seed, &stem), Some(expected));
            assert_eq!(provider.center(41, &stem), Some(expected));
        }
    }
}
