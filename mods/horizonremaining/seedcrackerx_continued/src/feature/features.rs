// kaptainwutax.seedcrackerX.Features: the features of one version. What the version does not have is left out, and its finder
// then finds nothing.
use super::scx_feature::{Decorator, DecoratorClass, Feature, Structure, StructureClass};
use super::scx_version::MCVersion;
use std::sync::Arc;

pub struct Features {
    pub buried_treasure: Option<Arc<Feature>>,
    pub desert_pyramid: Option<Arc<Feature>>,
    pub end_city: Option<Arc<Feature>>,
    pub jungle_pyramid: Option<Arc<Feature>>,
    pub monument: Option<Arc<Feature>>,
    pub shipwreck: Option<Arc<Feature>>,
    pub swamp_hut: Option<Arc<Feature>>,
    pub pillager_outpost: Option<Arc<Feature>>,
    pub igloo: Option<Arc<Feature>>,
    pub trial_chambers: Option<Arc<Feature>>,
    pub dungeon: Option<Arc<Feature>>,
    pub deep_dungeon: Option<Arc<Feature>>,
}

impl Features {
    pub fn new(version: MCVersion) -> Features {
        let structure = |class| Structure::new(class, version).map(|s| Arc::new(Feature::Structure(s)));
        let decorator = |class| Decorator::new(class, version).map(|d| Arc::new(Feature::Decorator(d)));
        Features {
            buried_treasure: structure(StructureClass::BuriedTreasure),
            desert_pyramid: structure(StructureClass::DesertPyramid),
            end_city: structure(StructureClass::EndCity),
            jungle_pyramid: structure(StructureClass::JunglePyramid),
            monument: structure(StructureClass::Monument),
            shipwreck: structure(StructureClass::Shipwreck),
            swamp_hut: structure(StructureClass::SwampHut),
            pillager_outpost: structure(StructureClass::PillagerOutpost),
            igloo: structure(StructureClass::Igloo),
            trial_chambers: structure(StructureClass::TrialChambers),
            dungeon: decorator(DecoratorClass::Dungeon),
            deep_dungeon: decorator(DecoratorClass::DeepDungeon),
        }
    }

    /// The structures, for reading a saved file.
    pub fn structures(&self) -> impl Iterator<Item = &Arc<Feature>> {
        [
            &self.buried_treasure,
            &self.desert_pyramid,
            &self.end_city,
            &self.jungle_pyramid,
            &self.monument,
            &self.shipwreck,
            &self.swamp_hut,
            &self.pillager_outpost,
            &self.igloo,
            &self.trial_chambers,
        ]
        .into_iter()
        .flatten()
    }
}
