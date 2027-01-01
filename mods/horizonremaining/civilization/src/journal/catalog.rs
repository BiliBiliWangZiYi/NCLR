//! An index over gameplay rules. No hidden recipes are injected into the world.
use crate::{forage, hearth, knapping, rubble::HAMMERSTONES, tinder, tools};

use crate::paleo::{self, haft, lighting};
use crate::wildlife::hunt::{self, fishing};
use std::sync::OnceLock;

// Display order only. Unqualified paths belong to this mod.
const ITEMS: &str = "
    minecraft:flint basalt_chunk quartzite_pebble obsidian_shard limestone_chunk sandstone_chunk pyrite
    flint_flake basalt_flake obsidian_flake limestone_flake flint_blade obsidian_blade
    flint_spearhead obsidian_spearhead flint_axe_head basalt_axe_head obsidian_axe_head
    plant_fiber fiber_cord minecraft:stick flint_knife obsidian_knife flint_spear obsidian_spear bone_harpoon
    flint_crude_axe basalt_crude_axe obsidian_crude_axe digging_stick hardened_digging_stick
    firewood firewood_bundle hearth fireboard fire_bow tinder_nest cattail_head cattail_fluff
    tinder_fungus fungus_flesh amadou punkwood birch_bark wood_ash
    blackberry wild_strawberry lingonberry cranberry wild_fig prickly_pear cattail_rhizome
    wild_yam wild_taro river_clam wood_mushroom wood_grub hazelnut pine_cone
    roasting_spit griddle roasted_cattail_rhizome roasted_wild_yam roasted_wild_taro roasted_clam
    clam_shell roasted_mushroom roasted_grub hazelnut_kernel roasted_hazelnut pine_nuts empty_pine_cone burnt_food
    minecraft:porkchop minecraft:cooked_porkchop minecraft:beef minecraft:cooked_beef
    minecraft:mutton minecraft:cooked_mutton minecraft:chicken minecraft:cooked_chicken
    minecraft:rabbit minecraft:cooked_rabbit minecraft:cod minecraft:cooked_cod minecraft:salmon minecraft:cooked_salmon
";

pub struct Entry {
    pub id: String,
    pub name: &'static str,
}
pub fn entries() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| {
        [ITEMS, paleo::MATERIALS, paleo::HUNTING, paleo::CAMP]
            .into_iter()
            .flat_map(str::split_whitespace)
            .map(|path| {
                let (ns, name) = path.split_once(':').unwrap_or(("civilization", path));
                Entry {
                    id: format!("{ns}:{name}"),
                    name,
                }
            })
            .collect()
    })
}
pub fn index(id: &str) -> Option<usize> {
    entries().iter().position(|e| e.id == id)
}
pub fn known(id: &str) -> bool {
    index(id).is_some()
}

pub struct Slot {
    pub ids: Vec<String>,
    pub count: u32,
}
impl Slot {
    pub fn has(&self, id: &str) -> bool {
        self.ids.iter().any(|s| s == id)
    }
    fn one(id: &str) -> Self {
        Self::choice(&[id])
    }
    fn choice(ids: &[&str]) -> Self {
        Self {
            ids: ids.iter().map(|s| s.to_string()).collect(),
            count: 1,
        }
    }
    fn stack(id: &str, count: u32) -> Self {
        Self {
            count,
            ..Self::one(id)
        }
    }
}
pub struct Method {
    pub inputs: Vec<Slot>,
    pub outputs: Vec<Slot>,
    pub action: &'static str,
    pub amount: u32,
}
impl Method {
    pub fn cooking(&self) -> bool {
        matches!(self.action, "ash" | "spit" | "plate")
    }
    pub fn hearth_demo(&self) -> bool {
        self.cooking() || self.action == "harden"
    }
    pub fn crafting(&self) -> bool {
        matches!(
            self.action,
            "craft" | "bond" | "crush" | "cut" | "pack" | "unpack"
        )
    }

    // (input group, count in this cell). Vanilla shapeless ingredients
    // occupy separate cells. Bundling requires an intact stack per slot.
    pub fn grid(&self) -> [Option<(usize, u32)>; 4] {
        let mut slots = [None; 4];
        let mut next = slots.iter_mut();
        for (i, input) in self.inputs.iter().enumerate() {
            let cells = if self.action == "pack" {
                1
            } else {
                input.count
            };
            for _ in 0..cells {
                *next.next().expect("recipe exceeds inventory grid") =
                    Some((i, input.count / cells));
            }
        }
        slots
    }
    pub fn related(&self, id: &str, uses: bool) -> bool {
        (if uses { &self.inputs } else { &self.outputs })
            .iter()
            .any(|slot| slot.has(id))
    }
}

pub fn methods() -> &'static [Method] {
    static INDEX: OnceLock<Vec<Method>> = OnceLock::new();
    INDEX.get_or_init(build)
}

fn build() -> Vec<Method> {
    let mut pages = Vec::new();
    let mut add = |inputs, outputs, action, amount| {
        pages.push(Method {
            inputs,
            outputs,
            action,
            amount,
        })
    };
    let one = Slot::one;
    let choice = Slot::choice;
    let hearth = || one("civilization:hearth");
    let cutters = || choice(&[tools::FLAKE_IDS, tools::KNIFE_IDS].concat());
    knapping::journal(|raw, result, n| {
        add(
            vec![one(raw), choice(&HAMMERSTONES)],
            vec![one(result)],
            "hits",
            n,
        )
    });
    hearth::cooking::journal(|raw, result, tool, action, n| {
        let mut inputs = vec![one(raw), hearth()];
        if let Some(tool) = tool {
            inputs.push(one(tool))
        }
        let mut outputs = vec![one(result)];
        if raw == "civilization:pine_cone" {
            outputs.push(one(hearth::cooking::CONE))
        }
        add(inputs, outputs, action, n)
    });
    for (input, output) in tinder::processing::CRUSHING {
        add(
            vec![one(input), choice(&HAMMERSTONES)],
            vec![one(output)],
            "crush",
            0,
        )
    }
    let bundle = || one("civilization:firewood_bundle");
    let batch = || Slot::stack("civilization:firewood", hearth::bundling::STACK);
    add(
        vec![
            choice(&[tools::FIBER_CORD_ID, "civilization:firewood_bundle"]),
            batch(),
        ],
        vec![bundle()],
        "pack",
        hearth::bundling::MAX.into(),
    );
    add(vec![bundle()], vec![batch()], "unpack", 0);
    add(
        vec![one(forage::STICK), hearth()],
        vec![one(forage::HARD)],
        "harden",
        0,
    );
    for (head, result) in haft::HEADS {
        let bare = || vec![one(head), choice(&haft::HANDLES), choice(&haft::BINDINGS)];
        add(bare(), vec![one(result)], "craft", 0);
        let mut bonded = bare();
        bonded.push(choice(&haft::GLUES));
        add(bonded, vec![one(result)], "bond", 0);
    }
    for (item, sneak) in [
        ("minecraft:stick", false),
        ("minecraft:stick", true),
        ("civilization:raw_hide", false),
        ("civilization:bone", false),
        ("civilization:birch_bark", false),
    ] {
        let ingredient = if item == "civilization:raw_hide" {
            choice(&[item, "civilization:rawhide_strip"])
        } else {
            one(item)
        };
        add(
            vec![ingredient, hearth()],
            vec![one(paleo::heat(item, sneak).unwrap())],
            "process",
            0,
        );
    }
    add(
        vec![choice(tools::KNIFE_IDS)],
        vec![one("civilization:resin")],
        "scrape",
        0,
    );
    let game = || one("civilization:carcass");
    add(vec![choice(&hunt::SPEARS)], vec![game()], "hunt", 0);
    for fish in fishing::CATCH {
        add(
            vec![choice(&[hunt::HARPOON, hunt::SPEARS[0], hunt::SPEARS[1]])],
            vec![one(fish)],
            "spearfish",
            0,
        );
        add(
            vec![one(fishing::ROD), choice(&fishing::BAIT)],
            vec![one(fish)],
            "angle",
            0,
        );
    }
    for material in [
        "raw_hide",
        "sinew",
        "bone",
        "animal_fat",
        "antler",
        "thick_fur",
        "fang",
        "claw",
    ] {
        add(
            vec![game(), choice(tools::KNIFE_IDS)],
            vec![one(&format!("civilization:{material}"))],
            "butcher",
            0,
        );
    }
    // Each of the three slots can independently use a stick or firewood.
    let wood = || choice(&lighting::WOOD);
    add(
        vec![wood(), wood(), wood(), one(tools::FIBER_CORD_ID)],
        vec![one(lighting::TORCH)],
        "craft",
        0,
    );
    add(
        vec![one(lighting::TORCH), choice(&lighting::COATINGS)],
        vec![one(lighting::TORCH)],
        "craft",
        0,
    );
    add(
        vec![
            choice(&lighting::STONES),
            choice(&HAMMERSTONES),
            one("civilization:animal_fat"),
            one("civilization:plant_fiber"),
        ],
        vec![one(lighting::LAMP)],
        "craft",
        0,
    );
    for &(result, count, ingredients) in CRAFTING {
        let mut inputs: Vec<Slot> = vec![];
        let mut action = "craft";
        for &id in ingredients {
            if id == "#civilization:cutting_tools" {
                inputs.push(cutters());
                if matches!(
                    result,
                    "minecraft:stick"
                        | "civilization:digging_stick"
                        | "civilization:roasting_spit"
                        | "civilization:fungus_flesh"
                ) {
                    action = "cut";
                }
            } else if let Some((_, options)) = TAGS.iter().find(|(tag, _)| *tag == id) {
                inputs.push(choice(options));
            } else if let Some(slot) = inputs.iter_mut().find(|s| s.has(id)) {
                slot.count += 1
            } else {
                inputs.push(one(id))
            }
        }
        add(inputs, vec![Slot::stack(result, count)], action, 0)
    }
    add(
        vec![cutters()],
        vec![one("civilization:plant_fiber")],
        "grass",
        0,
    );
    add(
        vec![choice(tools::KNIFE_IDS)],
        vec![one("civilization:birch_bark")],
        "strip",
        0,
    );
    add(
        vec![choice(&[
            "civilization:basalt_crude_axe",
            "civilization:flint_crude_axe",
            "civilization:obsidian_crude_axe",
        ])],
        vec![Slot::stack("civilization:firewood", 4)],
        "split",
        0,
    );
    for root in ["cattail_rhizome", "wild_yam", "wild_taro", "river_clam"] {
        add(
            vec![choice(&[forage::STICK, forage::HARD])],
            vec![one(&format!("civilization:{root}"))],
            "dig",
            0,
        )
    }
    add(
        vec![one("civilization:roasted_clam")],
        vec![one("civilization:clam_shell")],
        "eat",
        0,
    );
    add(
        vec![hearth()],
        vec![one("civilization:wood_ash")],
        "cool",
        0,
    );
    // A lit hearth is a state of the existing block, not a crafted item.
    add(
        vec![
            one("civilization:pyrite"),
            one("minecraft:flint"),
            choice(&[tinder::PUNK, tinder::FLUFF, tinder::AMADOU]),
        ],
        vec![hearth()],
        "spark",
        0,
    );
    add(
        vec![
            one("civilization:fireboard"),
            one("civilization:fire_bow"),
            choice(&[tinder::FLUFF, "civilization:tinder_nest"]),
        ],
        vec![hearth()],
        "drill",
        0,
    );
    pages
}

// The native compiler stages src/ alone. The tests compare this index with every
// bundled shapeless recipe, including stack counts and the cutting tools tag.
const CRAFTING: &[(&str, u32, &[&str])] = &[
    (
        "civilization:antler_sleeve",
        1,
        &["civilization:antler", "#civilization:cutting_tools"],
    ),
    (
        "civilization:atlatl",
        1,
        &["#civilization:hooks", "minecraft:stick"],
    ),
    (
        "civilization:bark_poncho",
        1,
        &[
            "civilization:birch_bark",
            "civilization:fiber_cord",
            "civilization:tinder_nest",
        ],
    ),
    (
        hunt::HARPOON,
        1,
        &[
            "#civilization:bone_or_antler",
            "minecraft:stick",
            "#civilization:fishing_lines",
            "#civilization:cutting_tools",
        ],
    ),
    (
        "civilization:bone_hook",
        1,
        &[
            "civilization:bone",
            "civilization:sinew",
            "#civilization:cutting_tools",
        ],
    ),
    (
        "civilization:bone_needle",
        1,
        &["civilization:bone", "#civilization:cutting_tools"],
    ),
    (
        "civilization:bone_sleeve",
        1,
        &[
            "civilization:bone",
            "civilization:bone",
            "#civilization:cutting_tools",
        ],
    ),
    (
        "civilization:cattail_fluff",
        1,
        &["civilization:cattail_head"],
    ),
    (
        "civilization:digging_stick",
        1,
        &["minecraft:stick", "#civilization:cutting_tools"],
    ),
    (
        "civilization:fiber_cord",
        1,
        &["civilization:plant_fiber", "civilization:plant_fiber"],
    ),
    (
        "civilization:fire_bow",
        1,
        &[
            "minecraft:stick",
            "minecraft:stick",
            "civilization:fiber_cord",
        ],
    ),
    (
        "civilization:fireboard",
        1,
        &["civilization:firewood", "civilization:firewood"],
    ),
    (
        "civilization:fish_gorge",
        1,
        &[
            "#civilization:bone_or_antler",
            "civilization:plant_fiber",
            "#civilization:cutting_tools",
        ],
    ),
    (
        "civilization:fungus_flesh",
        1,
        &["civilization:tinder_fungus", "#civilization:cutting_tools"],
    ),
    (
        "civilization:fur_coat",
        1,
        &[
            "civilization:thick_fur",
            "civilization:thick_fur",
            "civilization:bone_needle",
            "civilization:sinew",
        ],
    ),
    (
        "civilization:gathering_basket",
        1,
        &[
            "civilization:fiber_cord",
            "civilization:plant_fiber",
            "civilization:plant_fiber",
            "civilization:plant_fiber",
        ],
    ),
    (
        "civilization:grass_cloak",
        1,
        &[
            "civilization:tinder_nest",
            "civilization:fiber_cord",
            "civilization:plant_fiber",
        ],
    ),
    (
        "civilization:griddle",
        1,
        &[
            "civilization:basalt_chunk",
            "civilization:basalt_chunk",
            "civilization:basalt_chunk",
        ],
    ),
    (
        "civilization:hearth",
        1,
        &[
            "civilization:firewood",
            "civilization:firewood",
            "civilization:firewood",
            "civilization:firewood",
        ],
    ),
    (
        "civilization:hide_bracers",
        1,
        &[
            "civilization:rawhide_strip",
            "civilization:bone_needle",
            "civilization:sinew",
        ],
    ),
    (
        "civilization:hide_leggings",
        1,
        &[
            "civilization:raw_hide",
            "civilization:bone_needle",
            "civilization:sinew",
        ],
    ),
    (
        "civilization:hide_pouch",
        1,
        &[
            "civilization:tanned_hide",
            "civilization:bone_needle",
            "civilization:sinew",
        ],
    ),
    (
        "civilization:hide_robe",
        1,
        &[
            "civilization:raw_hide",
            "civilization:raw_hide",
            "civilization:bone_needle",
            "civilization:sinew",
        ],
    ),
    (
        fishing::ROD,
        1,
        &[
            "#civilization:fishing_hooks",
            "#civilization:fishing_lines",
            "minecraft:stick",
        ],
    ),
    (
        "civilization:rawhide_strip",
        4,
        &["civilization:raw_hide", "#civilization:knives"],
    ),
    (
        "civilization:resin_glue",
        1,
        &["civilization:resin", "civilization:wood_ash"],
    ),
    (
        "civilization:roasting_spit",
        2,
        &[
            "minecraft:stick",
            "minecraft:stick",
            "#civilization:cutting_tools",
        ],
    ),
    (
        "civilization:shell_hook",
        1,
        &["civilization:clam_shell", "#civilization:cutting_tools"],
    ),
    (
        "civilization:shelter",
        1,
        &[
            "civilization:firewood",
            "civilization:firewood",
            "civilization:fiber_cord",
            "#civilization:thatch",
        ],
    ),
    (
        "civilization:sleeved_handle",
        1,
        &["civilization:hardened_handle", "#civilization:sleeves"],
    ),
    (
        "civilization:snare",
        1,
        &["minecraft:stick", "civilization:fiber_cord"],
    ),
    (
        "civilization:spear_bag",
        1,
        &[
            "civilization:tanned_hide",
            "civilization:rawhide_strip",
            "civilization:bone_needle",
            "civilization:sinew",
        ],
    ),
    (
        "civilization:hide_mat",
        1,
        &[
            "civilization:raw_hide",
            "civilization:tinder_nest",
            "civilization:fiber_cord",
        ],
    ),
    (
        "civilization:straw_mat",
        1,
        &[
            "civilization:tinder_nest",
            "civilization:tinder_nest",
            "civilization:fiber_cord",
        ],
    ),
    (
        "civilization:tanned_hide",
        1,
        &[
            "civilization:raw_hide",
            "civilization:animal_fat",
            "#civilization:knives",
        ],
    ),
    (
        "civilization:tinder_nest",
        1,
        &[
            "civilization:plant_fiber",
            "civilization:plant_fiber",
            "civilization:plant_fiber",
        ],
    ),
    (
        "civilization:waterproof_glue",
        1,
        &["#civilization:animal_glues", "civilization:animal_fat"],
    ),
    (
        "minecraft:stick",
        1,
        &["civilization:firewood", "#civilization:cutting_tools"],
    ),
    (
        "civilization:wooden_hook",
        1,
        &[
            "civilization:hardened_handle",
            "#civilization:cutting_tools",
        ],
    ),
];
const TAGS: &[(&str, &[&str])] = &[
    (
        "#civilization:bone_or_antler",
        &["civilization:bone", "civilization:antler"],
    ),
    (
        "#civilization:fishing_hooks",
        &[
            "civilization:fish_gorge",
            "civilization:bone_hook",
            "civilization:shell_hook",
        ],
    ),
    (
        "#civilization:fishing_lines",
        &[tools::FIBER_CORD_ID, "civilization:sinew"],
    ),
    (
        "#civilization:knives",
        &["civilization:flint_knife", "civilization:obsidian_knife"],
    ),
    (
        "#civilization:animal_glues",
        &["civilization:bone_glue", "civilization:hide_glue"],
    ),
    (
        "#civilization:sleeves",
        &["civilization:antler_sleeve", "civilization:bone_sleeve"],
    ),
    (
        "#civilization:hooks",
        &["civilization:bone_hook", "civilization:wooden_hook"],
    ),
    (
        "#civilization:thatch",
        &["civilization:tinder_nest", "civilization:raw_hide"],
    ),
];
#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{self, Value, json};
    use std::{collections::BTreeSet, fs};
    fn read(path: impl AsRef<std::path::Path>) -> Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }
    #[test]
    fn index_covers_every_declared_item() {
        let mut items = vec![];
        crate::declare_items(&mut mod_api::ItemsEvent { items: &mut items });
        let declared = items
            .into_iter()
            .map(|item| item.id)
            .collect::<BTreeSet<_>>();
        let pages = entries()
            .iter()
            .filter(|entry| entry.id.starts_with("civilization:"))
            .map(|entry| entry.id.clone())
            .collect::<BTreeSet<_>>();
        assert_eq!(declared, pages);
    }

    #[test]
    fn every_item_and_link_has_a_page_in_both_languages() {
        let mut names = BTreeSet::new();
        for e in entries() {
            assert!(names.insert(e.id.as_str()), "duplicate {}", e.id)
        }
        for path in fs::read_dir("assets/civilization/items").unwrap() {
            let file = path.unwrap().path();
            if file.extension().is_some_and(|ext| ext == "json") {
                let id = format!(
                    "civilization:{}",
                    file.file_stem().unwrap().to_str().unwrap()
                );
                assert!(known(&id), "missing {id}");
            }
        }
        for lang in ["zh_cn", "en_us"] {
            let text = read(format!("assets/civilization/lang/{lang}.json"));
            let check = |key: &str| {
                assert!(
                    text[format!("journal.civilization.{key}")]
                        .as_str()
                        .is_some_and(|s| !s.is_empty()),
                    "{lang} missing {key}"
                )
            };
            for e in entries() {
                if e.id.starts_with("civilization:") {
                    assert!(
                        std::path::Path::new(&format!("assets/civilization/items/{}.json", e.name))
                            .is_file()
                    );
                }
                check(&format!("note.{}", e.name));
                if lang == "zh_cn" {
                    check(&format!("pinyin.{}", e.name));
                }
            }
            for lesson in ["knap", "drill"] {
                for step in 0..4 {
                    check(&format!("demo.{lesson}.{step}"));
                }
            }
            for m in methods() {
                check(m.action);
                check(&format!("do.{}", m.action));
                assert!(m.inputs.len() <= 4 && m.outputs.len() <= 2);
                if m.crafting() {
                    let _ = m.grid();
                }
                for g in m.inputs.iter().chain(&m.outputs) {
                    assert!(g.count >= 1 && !g.ids.is_empty());
                    for id in &g.ids {
                        assert!(known(id), "broken link {id}")
                    }
                }
            }
        }
    }
    #[test]
    fn hunting_and_equipment_have_a_route_without_birch() {
        // Start with basic supplies, independent of the order of the journal.
        let mut available = BTreeSet::from([
            "minecraft:flint",
            "minecraft:stick",
            "civilization:quartzite_pebble",
            "civilization:sandstone_chunk",
            "civilization:plant_fiber",
            "civilization:firewood",
            "civilization:hearth",
            "civilization:cattail_fluff",
        ]);
        loop {
            let count = available.len();
            for method in methods() {
                if matches!(method.action, "strip" | "scrape") {
                    continue;
                }
                if method
                    .inputs
                    .iter()
                    .all(|slot| slot.ids.iter().any(|id| available.contains(id.as_str())))
                {
                    for slot in &method.outputs {
                        available.extend(slot.ids.iter().map(String::as_str));
                    }
                }
            }
            if available.len() == count {
                break;
            }
        }
        assert!(available.contains(hunt::HARPOON));
        for name in [paleo::MATERIALS, paleo::HUNTING, paleo::CAMP]
            .into_iter()
            .flat_map(str::split_whitespace)
        {
            let id = format!("civilization:{name}");
            match name {
                "bark_poncho" | "bitumen" | "birch_tar" | "resin" | "resin_glue" => {
                    assert!(!available.contains(id.as_str()))
                }
                _ => assert!(available.contains(id.as_str()), "no route to {id}"),
            }
        }
        for (head, tool) in haft::HEADS {
            for (action, n) in [("craft", 3), ("bond", 4)] {
                let m = methods()
                    .iter()
                    .find(|m| m.action == action && m.related(tool, false))
                    .unwrap();
                assert_eq!(m.grid().into_iter().flatten().count(), n);
                assert!(m.inputs[0].has(head));
                assert_eq!(m.inputs[1].ids, haft::HANDLES);
                assert_eq!(m.inputs[2].ids, haft::BINDINGS);
                if n == 4 {
                    assert_eq!(m.inputs[3].ids, haft::GLUES);
                }
            }
        }
    }

    #[test]
    fn index_matches_packaged_recipes() {
        let mut found = 0;
        for path in fs::read_dir("data/civilization/recipe").unwrap() {
            let file = path.unwrap().path();
            if file.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let r = read(&file);
            if r["type"] != "minecraft:crafting_shapeless" {
                continue;
            }
            if file.file_stem().unwrap() == "unbundle_firewood" {
                assert_eq!(r["result"]["count"], hearth::bundling::STACK);
                continue;
            }
            let (_, count, ids) = CRAFTING
                .iter()
                .find(|(id, _, _)| *id == r["result"]["id"])
                .unwrap_or_else(|| panic!("missing {file:?}"));
            assert_eq!(
                r["result"]["count"].as_u64().unwrap_or(1),
                u64::from(*count)
            );
            assert_eq!(r["ingredients"], json!(ids));
            found += 1;
        }
        assert_eq!(found, CRAFTING.len());
        for (tag, options) in TAGS {
            let name = tag.strip_prefix("#civilization:").unwrap();
            assert_eq!(
                read(format!("data/civilization/tags/item/{name}.json"))["values"],
                json!(options)
            );
        }
        for (_, result) in haft::HEADS {
            let name = result.strip_prefix("civilization:").unwrap();
            assert_eq!(
                read(format!("data/civilization/recipe/{name}.json"))["type"],
                result
            );
        }
        assert_eq!(
            read("data/civilization/tags/item/cutting_tools.json")["values"],
            json!([tools::FLAKE_IDS, tools::KNIFE_IDS].concat())
        );
    }
    #[test]
    fn all_special_methods_can_be_looked_up() {
        let count = |a: &[&str]| methods().iter().filter(|m| a.contains(&m.action)).count();
        assert_eq!(count(&["hits"]), 11);
        assert_eq!(count(&["crush", "cut", "pack", "unpack", "harden"]), 9);
        assert_eq!(
            methods()
                .iter()
                .filter(|m| m.cooking() && m.related("civilization:hearth", true))
                .count(),
            27
        );
        let cone = methods()
            .iter()
            .find(|m| m.related("civilization:pine_cone", true))
            .unwrap();
        assert!(
            cone.outputs[0].has("civilization:pine_nuts")
                && cone.outputs[1].has(hearth::cooking::CONE)
        );
        let axe = methods()
            .iter()
            .find(|m| m.related("civilization:flint_axe_head", false))
            .unwrap();
        assert_eq!(axe.amount, 4);
        assert_eq!(axe.inputs[1].ids, HAMMERSTONES);
    }
}
