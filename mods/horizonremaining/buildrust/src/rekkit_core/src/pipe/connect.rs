//! Which neighbours a pipe joins. Rules from the connection table in planning/mods/buildrust.parts/part06.md,
//! checked against `PipeTransport*#isPipeConnected` and `PipeLogic*#isPipeConnected`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Items,
    Liquids,
    Power,
    Structure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    Wood,
    Cobblestone,
    Stone,
    Iron,
    Gold,
    Diamond,
    Obsidian,
    Emerald,
    Void,
    Sandstone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pipe {
    pub family: Family,
    pub material: Material,
}

/// Every pipe block of the port: id, family, material.
const PIPES: [(&str, Family, Material); 22] = [
    ("buildrust:pipe_items_wood", Family::Items, Material::Wood),
    (
        "buildrust:pipe_items_cobblestone",
        Family::Items,
        Material::Cobblestone,
    ),
    ("buildrust:pipe_items_stone", Family::Items, Material::Stone),
    ("buildrust:pipe_items_iron", Family::Items, Material::Iron),
    ("buildrust:pipe_items_gold", Family::Items, Material::Gold),
    (
        "buildrust:pipe_items_diamond",
        Family::Items,
        Material::Diamond,
    ),
    (
        "buildrust:pipe_items_obsidian",
        Family::Items,
        Material::Obsidian,
    ),
    (
        "buildrust:pipe_items_emerald",
        Family::Items,
        Material::Emerald,
    ),
    ("buildrust:pipe_items_void", Family::Items, Material::Void),
    (
        "buildrust:pipe_items_sandstone",
        Family::Items,
        Material::Sandstone,
    ),
    (
        "buildrust:pipe_liquids_wood",
        Family::Liquids,
        Material::Wood,
    ),
    (
        "buildrust:pipe_liquids_cobblestone",
        Family::Liquids,
        Material::Cobblestone,
    ),
    (
        "buildrust:pipe_liquids_stone",
        Family::Liquids,
        Material::Stone,
    ),
    (
        "buildrust:pipe_liquids_iron",
        Family::Liquids,
        Material::Iron,
    ),
    (
        "buildrust:pipe_liquids_gold",
        Family::Liquids,
        Material::Gold,
    ),
    (
        "buildrust:pipe_liquids_emerald",
        Family::Liquids,
        Material::Emerald,
    ),
    (
        "buildrust:pipe_liquids_void",
        Family::Liquids,
        Material::Void,
    ),
    (
        "buildrust:pipe_liquids_sandstone",
        Family::Liquids,
        Material::Sandstone,
    ),
    ("buildrust:pipe_power_wood", Family::Power, Material::Wood),
    ("buildrust:pipe_power_stone", Family::Power, Material::Stone),
    ("buildrust:pipe_power_gold", Family::Power, Material::Gold),
    (
        "buildrust:pipe_structure_cobblestone",
        Family::Structure,
        Material::Cobblestone,
    ),
];

/// What sits on the far side of a pipe face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neighbour {
    Pipe(Pipe),
    /// Another mod's pipe carrying this family: joined like a pipe, never pulled from.
    Conduit(Family),
    /// An inventory with slots (`ISpecialInventory`, or an `IInventory` with size above 0).
    Inventory,
    /// An `ITankContainer` with at least one tank.
    Tank,
    /// An `IMachine`, with whether it takes solids and liquids.
    Machine {
        solids: bool,
        liquids: bool,
    },
    /// An `IPowerReceptor`; engines are too.
    PowerReceiver,
    /// Nothing a pipe joins.
    Other,
}

impl Pipe {
    pub fn from_id(id: &str) -> Option<Self> {
        PIPES.iter().find(|entry| entry.0 == id).map(|entry| Self {
            family: entry.1,
            material: entry.2,
        })
    }

    /// The block id; a pair the port does not have falls back to the pipe block.
    pub fn id(self) -> &'static str {
        PIPES
            .iter()
            .find(|entry| entry.1 == self.family && entry.2 == self.material)
            .map_or("buildrust:pipe", |entry| entry.0)
    }

    /// Whether this pipe's logic refuses a pipe of `other` material (`PipeLogic*#isPipeConnected`).
    fn refuses(self, other: Material) -> bool {
        match self.material {
            Material::Wood | Material::Emerald => {
                matches!(other, Material::Wood | Material::Emerald)
            }
            Material::Cobblestone => other == Material::Stone,
            Material::Stone => other == Material::Cobblestone,
            Material::Obsidian => other == Material::Obsidian,
            _ => false,
        }
    }

    /// Whether this pipe joins `other` (`TileGenericPipe:369-387`, `PipeLogic*#isPipeConnected`).
    /// `always` is alwaysConnectPipes: it lifts the refusals between pipes, not the family check.
    pub fn joins(self, other: Neighbour, always: bool) -> bool {
        match other {
            Neighbour::Pipe(pipe) => {
                pipe.family == self.family
                    && (always || !(self.refuses(pipe.material) || pipe.refuses(self.material)))
            }
            Neighbour::Conduit(family) => family == self.family || self.family == Family::Structure,
            // PipeLogicSandstone#isPipeConnected: pipes only.
            _ if self.material == Material::Sandstone => false,
            Neighbour::Other => false,
            // PipeTransport#isPipeConnected: a structure pipe joins every block entity.
            _ if self.family == Family::Structure => true,
            Neighbour::Inventory => self.family == Family::Items,
            Neighbour::Machine { solids, liquids } => match self.family {
                Family::Items => solids,
                Family::Liquids => liquids,
                _ => true,
            },
            Neighbour::Tank => self.family == Family::Liquids,
            Neighbour::PowerReceiver => self.family == Family::Power,
        }
    }
}
