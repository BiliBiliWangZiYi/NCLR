//! Personal evidence, shared by the index, field notes, technology tree and demonstrations.
//! A question is never evidence for another question. Only the server adds evidence.
use super::{Book, catalog::*};
use crate::{forage, hearth::cooking, rubble::HAMMERSTONES, tinder, tools};

pub(super) const HEARTH: &str = "civilization:hearth";
const PYRITE: &str = "civilization:pyrite";
const BOARD: &str = "civilization:fireboard";
const BOW: &str = "civilization:fire_bow";
const WOOD: &str = "civilization:firewood";
const FIBER: &str = "civilization:plant_fiber";
const CORD: &str = "civilization:fiber_cord";
const STICK: &str = "minecraft:stick";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Skill {
    Stone,
    Cord,
    Carve,
    Haft,
    Hearth,
    Fire,
    Keep,
    Cook,
    Light,
    Hunt,
    Butcher,
    Fish,
    Bind,
    Gear,
    Sew,
}
impl Skill {
    // Index order only. A skill's position is never evidence for a connection.
    pub const ALL: [Self; 15] = [
        Self::Stone,
        Self::Cord,
        Self::Carve,
        Self::Haft,
        Self::Hearth,
        Self::Fire,
        Self::Keep,
        Self::Cook,
        Self::Light,
        Self::Hunt,
        Self::Butcher,
        Self::Fish,
        Self::Bind,
        Self::Gear,
        Self::Sew,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Stone => "skill.stone",
            Self::Cord => "skill.cord",
            Self::Carve => "skill.carve",
            Self::Haft => "skill.haft",
            Self::Hearth => "skill.hearth",
            Self::Fire => "skill.fire",
            Self::Keep => "skill.keep",
            Self::Cook => "skill.cook",
            Self::Light => "skill.light",
            Self::Hunt => "skill.hunt",
            Self::Butcher => "skill.butcher",
            Self::Fish => "skill.fish",
            Self::Bind => "skill.bind",
            Self::Gear => "skill.gear",
            Self::Sew => "skill.sew",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Guide {
    pub topic: &'static str,
    pub method: Option<usize>,
    pub skill: Option<Skill>,
    pub done: bool,
    pub ready: bool,
}
impl Guide {
    pub fn recipe(self) -> Option<&'static Method> {
        self.method.map(|i| &methods()[i])
    }
    pub fn related(self, id: &str) -> bool {
        if let Some(m) = self.recipe() {
            return m.related(id, true) || m.related(id, false);
        }
        match self.topic {
            "carry" | "borrow" => matches!(id, HEARTH | tinder::AMADOU | tinder::PUNK),
            "bank" | "food" => id == HEARTH,
            "wood" => {
                matches!(id, STICK | WOOD)
                    || tools::FLAKE_IDS.contains(&id)
                    || tools::KNIFE_IDS.contains(&id)
            }
            _ => false,
        }
    }

    /// What this proven method can contribute to another visible method.
    /// Only match a real input, except for field steps between recipes
    /// (cutting grass, driving the drill, lighting and using a hearth).
    pub fn contributes_to(self, next: Guide) -> Option<&'static str> {
        use Skill::*;
        if !self.done {
            return None;
        }
        let output = self.recipe().map(|m| m.outputs[0].ids[0].as_str());
        let supplies =
            || output.is_some_and(|id| next.recipe().is_some_and(|m| m.related(id, true)));
        Some(match (self.skill?, next.skill?) {
            (Stone, Cord) if output.is_some_and(|id| tools::FLAKE_IDS.contains(&id)) => "cut_grass",
            (Stone, Carve) if supplies() => "cut_wood",
            (Stone, Haft) if supplies() => "head",
            (Carve, Haft | Bind) if supplies() => "handle",
            (Carve, Hunt | Fish | Light) if supplies() => "stick",
            (Cord, Haft) if supplies() => "tie",
            (Cord, Fire) if next.topic == "drill" => "spin",
            (Cord, Hunt) if next.topic == "snare" => "snare",
            (Cord, Hunt) if supplies() => "tackle",
            (Cord, Fish) if supplies() => "line",
            (Cord, Gear) if next.topic == "shelter" => "frame",
            (Cord, Gear) if matches!(next.topic, "sleep" | "hide_mat") => "mat",
            (Cord, Gear) if supplies() => "weave",
            (Cord, Light) if supplies() => "bundle",
            (Hearth, Fire) => "fuel",
            (Fire, Keep) => "ember",
            (Fire, Cook) => "heat",
            (Fire, Light) if next.topic != "coat" => "flame",
            (Fire, Bind) if next.topic == "process" => "process",
            (Haft, Hunt) if next.topic == "hunt" && supplies() => "spear",
            (Haft, Fish) if next.topic == "spearfish" && supplies() => "spear",
            (Haft, Butcher) if supplies() => "dress",
            (Haft, Bind) if next.topic == "bond" && next.recipe()?.outputs[0].has(output?) => {
                "joint"
            }
            (Haft, Bind) if next.topic == "scrape" && supplies() => "scrape",
            (Haft, Bind | Sew | Fish) if supplies() => "knife",
            (Hunt, Butcher) if supplies() => "game",
            (Butcher, Bind | Sew | Gear | Light | Fish) if supplies() => match output? {
                "civilization:animal_fat" => "fat",
                "civilization:bone" | "civilization:antler" => "bone",
                "civilization:sinew" => "sinew",
                _ => "hide",
            },
            _ => return None,
        })
    }
}

impl Book {
    pub fn has(&self, id: &str) -> bool {
        self.records.contains_key(id)
    }
    fn made(&self, id: &str) -> bool {
        self.records.get(id) == Some(&2)
    }
    pub fn count(&self) -> usize {
        self.records.keys().filter(|id| known(id)).count()
    }
    fn any(&self, ids: &[&str]) -> bool {
        ids.iter().any(|id| self.has(id))
    }
    pub fn stone(&self) -> bool {
        methods()
            .iter()
            .any(|m| m.action == "hits" && self.has(&m.inputs[0].ids[0]))
    }
    pub fn can_knap(&self) -> bool {
        self.stone() && self.any(&HAMMERSTONES)
    }
    pub fn can_drill(&self) -> bool {
        (self.has(BOARD) && self.has(BOW)) || self.practice.contains("drill")
    }
    fn spark(&self) -> bool {
        self.practice.contains("spark/civilization:pyrite") || self.made(PYRITE)
    }
    fn heat(&self) -> bool {
        self.spark()
            || ["heat", "borrow", "bank", "carry"]
                .iter()
                .any(|k| self.practice.contains(*k))
            || self
                .practice
                .iter()
                .any(|k| k.starts_with("ash/") || k.starts_with("plate/") || k.starts_with("spit/"))
    }
    pub fn can_demo(&self, m: &Method) -> bool {
        let raw = &m.inputs[0].ids[0];
        if !self.has(raw) {
            return false;
        }
        match m.action {
            "ash" | "harden" => self.heat(),
            "spit" | "plate" => self.has(&m.inputs[2].ids[0]) || self.completed(m),
            _ => false,
        }
    }
    // Old item ranks are conclusive for a knapped piece or cord. The old bow
    // rank also meant "used a bow", and a cooked item never identified a rack.
    pub fn completed(&self, m: &Method) -> bool {
        let product = &m.outputs[0].ids[0];
        match m.action {
            "spark" => self.spark(),
            "drill" | "strip" | "cool" | "eat" | "unpack" => self.practice.contains(m.action),
            "hunt" => self.practice.contains("hunt"),
            "butcher" => self.practice.contains("butcher") && self.has(product),
            "bond" | "scrape" | "process" | "ash" | "plate" | "spit" | "split" | "angle"
            | "spearfish" => self.practice.contains(&format!("{}/{product}", m.action)),
            "craft" if product == crate::paleo::lighting::TORCH && m.inputs[0].has(product) => {
                self.practice.contains("coat")
            }
            "craft" if product == BOW => self.practice.contains(&format!("craft/{BOW}")),
            "grass" | "dig" => false, // Gathering an item alone doesn't prove how it was obtained.
            _ => self.made(product),
        }
    }
    pub fn inputs_seen(&self, m: &Method) -> bool {
        m.inputs
            .iter()
            .all(|slot| slot.ids.iter().any(|id| self.has(id)))
    }
    pub fn published(&self, m: &Method) -> bool {
        // Every icon in a browseable recipe must already be known. A scoped
        // answer can supply missing materials without adding links to them.
        self.inputs_seen(m)
            && m.outputs
                .iter()
                .all(|g| g.ids.iter().any(|id| self.has(id)))
            && (self.completed(m) || matches!(m.action, "grass" | "dig"))
    }

    pub fn guides(&self) -> Vec<Guide> {
        use Skill::*;
        let mut out = vec![];
        let has = |id| self.has(id);
        let hammer = self.any(&HAMMERSTONES);
        let stone = self.stone();
        let cutter = self.any(tools::FLAKE_IDS) || self.any(tools::KNIFE_IDS);
        let heat = self.heat();
        let hearth = has(HEARTH) || heat;
        let sparks = self.spark();
        let drilled = self.practice.contains("drill");
        let fire = sparks || drilled;
        let drill_cue = has(BOARD) || has(BOW) || (has(CORD) && has(WOOD) && has(STICK));
        let spark_cue = has(PYRITE);
        let knapped = methods()
            .iter()
            .any(|m| m.action == "hits" && self.completed(m));
        let mut extra = |topic, skill, ready, done| {
            out.push(Guide {
                topic,
                skill,
                ready,
                done,
                method: None,
            })
        };
        if !stone && !knapped {
            extra("start", Some(Stone), false, false);
        }
        if !has(WOOD) && !hearth && (cutter || has(STICK) || has(CORD)) {
            extra("wood", None, false, false);
        }
        if heat || self.practice.contains("bank") {
            extra("bank", Some(Keep), true, self.practice.contains("bank"));
        }
        if (heat && self.any(&[tinder::PUNK, tinder::AMADOU])) || self.practice.contains("carry") {
            extra("carry", Some(Keep), true, self.practice.contains("carry"));
        }
        if self.practice.contains("carry") || self.practice.contains("borrow") {
            extra("borrow", Some(Keep), true, self.practice.contains("borrow"));
        }
        if (heat || has(cooking::SPIT) || has(cooking::STONE))
            && !methods().iter().any(|m| m.cooking() && self.can_demo(m))
        {
            extra("food", Some(Cook), false, false);
        }

        for (i, m) in methods().iter().enumerate() {
            let raw = m.inputs[0].ids[0].as_str();
            let product = &m.outputs[0].ids[0];
            let name = product.split_once(':').unwrap().1;
            let done = self.completed(m);
            let ready = self.inputs_seen(m);
            let (topic, skill, offer) = match m.action {
                "hits" if name.ends_with("_flake") => {
                    (if hammer { "knap" } else { "edge" }, Some(Stone), has(raw))
                }
                "hits" => ("shape", Some(Stone), knapped && has(raw)),
                "grass" => ("grass", Some(Cord), cutter && !has(FIBER)),
                "split" => ("split", None, ready),
                "strip" => ("strip", None, ready),
                "dig" => (
                    match name {
                        "cattail_rhizome" => "dig",
                        "wild_yam" => "yam",
                        "wild_taro" => "taro",
                        _ => "clam",
                    },
                    None,
                    ready && !has(product),
                ),
                "eat" => ("eat", None, ready),
                "cool" => ("cool", None, heat),
                "harden" => ("harden", None, heat && has(forage::STICK)),
                "pack" => ("pack", None, has(WOOD) && has(CORD)),
                "unpack" => ("unpack", None, ready),
                "crush" if raw == "civilization:hazelnut" => ("nut", None, has(raw)),
                "crush" => ("pound", None, has(raw)),
                "cut" if product == STICK => ("whittle", Some(Carve), ready),
                "cut" if product == forage::STICK => ("digging", None, ready),
                "cut" if product == cooking::SPIT => (
                    "skewer",
                    None,
                    hearth && (ready || self.any(crate::forage::MEATS)),
                ),
                "cut" => ("slice", None, has(raw)),
                "hunt" => ("hunt", Some(Hunt), ready),
                "spearfish" | "angle" => {
                    // Give one lead per technique. The individual species only
                    // become browsable after a catch by that particular method.
                    let tried = crate::wildlife::hunt::fishing::CATCH
                        .iter()
                        .any(|id| self.practice.contains(&format!("{}/{id}", m.action)));
                    (
                        m.action,
                        Some(Fish),
                        !tried && (ready || (m.action == "angle" && has(raw))),
                    )
                }
                "butcher" => ("butcher", Some(Butcher), has(raw)),
                "bond" => (
                    "bond",
                    Some(Bind),
                    has(raw) && self.any(&crate::paleo::haft::GLUES),
                ),
                "scrape" => ("scrape", Some(Bind), ready),
                "process" if name == "burning_stick" => ("brand", Some(Light), heat && has(raw)),
                "process" => ("process", Some(Bind), heat && ready),
                "craft" => match name {
                    "bundle_torch" if raw == product => ("coat", Some(Light), ready),
                    "bundle_torch" => ("torch", Some(Light), ready),
                    "grease_lamp" => ("lamp", Some(Light), ready),
                    "straw_mat" => ("sleep", Some(Gear), ready || (has(CORD) && has(FIBER))),
                    "hide_mat" => ("hide_mat", Some(Gear), ready || (has(CORD) && has(raw))),
                    "shelter" => ("shelter", Some(Gear), has(CORD) && has(WOOD)),
                    "waterproof_glue" => ("seal", Some(Bind), has("civilization:animal_fat")),
                    "fiber_cord" => ("cord", Some(Cord), has(FIBER)),
                    "hearth" => ("hearth", Some(Hearth), has(WOOD)),
                    "griddle" => ("griddle", None, hearth && has(raw)),
                    "fire_bow" => (
                        "bow",
                        None,
                        (hearth || has(BOARD)) && has(STICK) && has(CORD),
                    ),
                    "fireboard" => (
                        "board",
                        None,
                        has(WOOD) && (has(BOW) || (has(CORD) && hearth)),
                    ),
                    "cattail_fluff" => ("fluff", None, has(raw)),
                    "tinder_nest" => ("nest", None, has(FIBER) && (has(BOW) || has(BOARD))),
                    n if n.ends_with("_knife")
                        || n.ends_with("_spear")
                        || n.ends_with("_crude_axe") =>
                    {
                        ("haft", Some(Haft), has(raw))
                    }
                    "snare" => ("snare", Some(Hunt), ready),
                    "fish_gorge" | "shell_hook" | "bone_harpoon" => (
                        name,
                        Some(Fish),
                        ready || (cutter && m.inputs[0].ids.iter().any(|id| has(id))),
                    ),
                    "primitive_fishing_rod" => {
                        ("rod", Some(Fish), m.inputs[0].ids.iter().any(|id| has(id)))
                    }
                    "atlatl" | "wooden_hook" | "bone_hook" => ("tackle", Some(Hunt), ready),
                    "rawhide_strip" | "tanned_hide" => ("leather", Some(Sew), ready),
                    "bone_needle" | "hide_bracers" | "hide_leggings" | "hide_robe"
                    | "hide_pouch" | "spear_bag" | "fur_coat" => ("sew", Some(Sew), ready),
                    _ if crate::paleo::MATERIALS
                        .split_whitespace()
                        .any(|id| id == name) =>
                    {
                        ("join", Some(Bind), ready)
                    }
                    _ => ("kit", Some(Gear), ready),
                },
                // A bare hearth gets one complete way forward. The second route
                // needs its own evidence, even after the first has been learned.
                "spark" => (
                    if spark_cue { "spark" } else { "ignite" },
                    Some(Fire),
                    spark_cue || (hearth && !fire && !drill_cue),
                ),
                "drill" => (
                    "drill",
                    Some(Fire),
                    drill_cue && (hearth || has(BOARD) || has(BOW)),
                ),
                "ash" | "plate" | "spit" => (m.action, Some(Cook), self.can_demo(m)),
                _ => continue,
            };
            if done || offer {
                // A single initial question per operation. Keep every proven
                // variant, and give each discovered food its own timing.
                if !done
                    && !m.cooking()
                    && !matches!(topic, "haft" | "edge" | "knap")
                    && out.iter().any(|g| {
                        !g.done
                            && g.topic == topic
                            && (!matches!(
                                topic,
                                "kit" | "sew" | "join" | "leather" | "tackle" | "process" | "bond"
                            ) || g.recipe().is_some_and(|other| other.inputs[0].has(raw)))
                    })
                {
                    continue;
                }
                out.push(Guide {
                    topic,
                    skill,
                    ready: ready || done,
                    done,
                    method: Some(i),
                });
            }
        }
        out
    }
}
