//! Pipe gates (`Gate`, `GateVanilla`): the kinds, the triggers and actions they offer, and `resolveActions`.

use super::connect::Family;
use super::pulser::{EnergyPulser, Pulse};
use super::wire::WireColor;
use rekkit_core::side::Direction;
use serde::{Deserialize, Serialize};

/// Rows per pipe: `Pipe.activatedTriggers` and `activatedActions` are `new ...[8]`, the same for every kind.
pub const ROWS: usize = 8;

/// `Gate.GateKind` without `None`; the item meta 0..=6 maps to it (`getKindFromDamage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GateKind {
    Single,
    And2,
    Or2,
    And3,
    Or3,
    And4,
    Or4,
}

/// `Gate.GateConditional`: how rows that share an action combine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conditional {
    None,
    And,
    Or,
}

impl GateKind {
    /// `getKindFromDamage`: meta 0 is the plain gate, 1..=6 the iron, gold and diamond AND/OR; other metas are no gate.
    pub fn from_meta(meta: u32) -> Option<Self> {
        match meta {
            0 => Some(GateKind::Single),
            1 => Some(GateKind::And2),
            2 => Some(GateKind::Or2),
            3 => Some(GateKind::And3),
            4 => Some(GateKind::Or3),
            5 => Some(GateKind::And4),
            6 => Some(GateKind::Or4),
            _ => None,
        }
    }

    /// The inputs the kind takes: 1 for Single, then 2, 3, 4 for each AND/OR tier.
    pub const fn inputs(self) -> u8 {
        match self {
            GateKind::Single => 1,
            GateKind::And2 | GateKind::Or2 => 2,
            GateKind::And3 | GateKind::Or3 => 3,
            GateKind::And4 | GateKind::Or4 => 4,
        }
    }

    /// `GateVanilla#getConditional`: AND for the AND kinds, OR for the OR kinds, none for Single.
    pub const fn conditional(self) -> Conditional {
        match self {
            GateKind::Single => Conditional::None,
            GateKind::And2 | GateKind::And3 | GateKind::And4 => Conditional::And,
            GateKind::Or2 | GateKind::Or3 | GateKind::Or4 => Conditional::Or,
        }
    }

    /// Whether the kind offers a wire: red from AND_2 up, blue from AND_3, green and yellow from AND_4 (`addActions`, `addTrigger`).
    pub const fn takes_wire(self, color: WireColor) -> bool {
        let min = match color {
            WireColor::Red => 2,
            WireColor::Blue => 3,
            WireColor::Green | WireColor::Yellow => 4,
        };
        self.inputs() >= min
    }

    /// The gate the item `id` puts on a pipe, and whether it is autarchic.
    pub fn from_item(id: &str) -> Option<(Self, bool)> {
        let kinds = (0..7).filter_map(Self::from_meta);
        let all = kinds.flat_map(|kind| [(kind, false), (kind, true)]);
        all.into_iter()
            .find(|(kind, autarchic)| kind.item_id(*autarchic) == id)
    }

    /// `GateVanilla#getTexture`: its sprite in the sheet `blocks`.
    pub const fn sprite(self, autarchic: bool, active: bool) -> u8 {
        let row = if autarchic { 144 } else { 128 };
        let first = match (self, autarchic) {
            (GateKind::Single, _) => row + 12,
            (GateKind::And2, false) => 103,
            (GateKind::And2, true) => 144,
            (GateKind::Or2, false) => 105,
            (GateKind::Or2, true) => 146,
            (GateKind::And3, _) => row + 4,
            (GateKind::Or3, _) => row + 6,
            (GateKind::And4, _) => row + 8,
            (GateKind::Or4, _) => row + 10,
        };
        first + active as u8
    }

    /// `getName`, from the language file.
    pub const fn name(self) -> &'static str {
        match self {
            GateKind::Single => "Gate",
            GateKind::And2 => "Iron AND Gate",
            GateKind::Or2 => "Iron OR Gate",
            GateKind::And3 => "Gold AND Gate",
            GateKind::Or3 => "Gold OR Gate",
            GateKind::And4 => "Diamond AND Gate",
            GateKind::Or4 => "Diamond OR Gate",
        }
    }

    /// The rows its screen shows (`GuiGateInterface.nbEntries`).
    pub const fn rows(self) -> usize {
        match self {
            GateKind::Single => 1,
            GateKind::And2 | GateKind::Or2 => 2,
            GateKind::And3 | GateKind::Or3 => 4,
            GateKind::And4 | GateKind::Or4 => 8,
        }
    }

    /// Where row `row` has its trigger, its action and, on the two larger kinds, its filter.
    pub fn cells(self, row: usize) -> ([f32; 2], [f32; 2], Option<[f32; 2]>) {
        let down = |row: usize| 36.0 + 18.0 * row as f32;
        match self.rows() {
            1 => ([65.0, 54.0], [99.0, 54.0], None),
            2 => ([65.0, down(row) + 10.0], [99.0, down(row) + 10.0], None),
            4 => (
                [60.0, down(row)],
                [112.0, down(row)],
                Some([78.0, down(row)]),
            ),
            _ => {
                let (left, y) = (92.0 * (row % 2) as f32, down(row / 2));
                ([8.0 + left, y], [60.0 + left, y], Some([26.0 + left, y]))
            }
        }
    }

    /// The item id; the names after `pipe_gate` are the port's, one for each meta.
    pub const fn item_id(self, autarchic: bool) -> &'static str {
        match (self, autarchic) {
            (GateKind::Single, false) => "buildrust:pipe_gate",
            (GateKind::Single, true) => "buildrust:pipe_gate_autarchic",
            (GateKind::And2, false) => "buildrust:pipe_gate_iron_and",
            (GateKind::And2, true) => "buildrust:pipe_gate_autarchic_iron_and",
            (GateKind::Or2, false) => "buildrust:pipe_gate_iron_or",
            (GateKind::Or2, true) => "buildrust:pipe_gate_autarchic_iron_or",
            (GateKind::And3, false) => "buildrust:pipe_gate_gold_and",
            (GateKind::And3, true) => "buildrust:pipe_gate_autarchic_gold_and",
            (GateKind::Or3, false) => "buildrust:pipe_gate_gold_or",
            (GateKind::Or3, true) => "buildrust:pipe_gate_autarchic_gold_or",
            (GateKind::And4, false) => "buildrust:pipe_gate_diamond_and",
            (GateKind::And4, true) => "buildrust:pipe_gate_autarchic_diamond_and",
            (GateKind::Or4, false) => "buildrust:pipe_gate_diamond_or",
            (GateKind::Or4, true) => "buildrust:pipe_gate_autarchic_diamond_or",
        }
    }
}

/// `Engine.EnergyStage` as the heat triggers name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Heat {
    Blue,
    Green,
    Yellow,
    Red,
}

/// `TriggerInventory` / `TriggerLiquid` state: empty, holds an item or liquid, has space, full.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fill {
    Empty,
    Contains,
    Space,
    Full,
}

/// `TriggerPipeContents` kind: what the pipe holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Contents {
    Empty,
    Items,
    Liquids,
    Energy,
}

/// A row's trigger (`ITrigger`): what the gate waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    /// The pipe's own redstone input (`triggerRedstoneActive` / `Inactive`).
    Redstone { active: bool },
    /// A machine beside the pipe is active or not (`triggerMachineActive` / `Inactive`).
    Machine { active: bool },
    /// An inventory beside the pipe (`triggerEmptyInventory` and the three others).
    Inventory(Fill),
    /// A tank beside the pipe (`triggerEmptyLiquid` and the three others).
    Liquid(Fill),
    /// What the pipe holds (`triggerPipeEmpty`, `Items`, `Liquids`, `Energy`).
    Contents(Contents),
    /// A wire of `color` is (in)active on the pipe (`triggerRedSignalActive` and the rest).
    Signal { color: WireColor, active: bool },
    /// An engine beside the pipe is at this heat (`triggerBlueEngineHeat` and the rest).
    EngineHeat(Heat),
}

impl Trigger {
    /// Whether the row takes an item filter (`hasParameter`).
    pub fn takes_filter(self) -> bool {
        matches!(
            self,
            Trigger::Inventory(Fill::Contains | Fill::Space)
                | Trigger::Liquid(Fill::Contains | Fill::Space)
                | Trigger::Contents(Contents::Items | Contents::Liquids)
        )
    }

    /// Its number in the sheet `triggers` and what it is called (`getIndexInTexture`, `getDescription`).
    pub const fn icon(self) -> (u8, &'static str) {
        match self {
            Trigger::Redstone { active: true } => (0, "Redstone Signal On"),
            Trigger::Redstone { active: false } => (1, "Redstone Signal Off"),
            Trigger::Machine { active: true } => (64, "Work Scheduled"),
            Trigger::Machine { active: false } => (65, "Work Done"),
            Trigger::Inventory(Fill::Empty) => (36, "Inventory Empty"),
            Trigger::Inventory(Fill::Contains) => (37, "Items in Inventory"),
            Trigger::Inventory(Fill::Space) => (38, "Space in Inventory"),
            Trigger::Inventory(Fill::Full) => (39, "Inventory Full"),
            Trigger::Liquid(Fill::Empty) => (32, "Tank Empty"),
            Trigger::Liquid(Fill::Contains) => (33, "Liquid in Tank"),
            Trigger::Liquid(Fill::Space) => (34, "Space for Liquid"),
            Trigger::Liquid(Fill::Full) => (35, "Tank Full"),
            Trigger::Contents(Contents::Empty) => (48, "Pipe Empty"),
            Trigger::Contents(Contents::Items) => (49, "Items Traversing"),
            Trigger::Contents(Contents::Liquids) => (50, "Liquid Traversing"),
            Trigger::Contents(Contents::Energy) => (51, "Power Traversing"),
            Trigger::EngineHeat(Heat::Blue) => (16, "Engine Blue"),
            Trigger::EngineHeat(Heat::Green) => (17, "Engine Green"),
            Trigger::EngineHeat(Heat::Yellow) => (18, "Engine Yellow"),
            Trigger::EngineHeat(Heat::Red) => (19, "Engine Red"),
            Trigger::Signal { color, active } => match (color, active) {
                (WireColor::Red, false) => (2, "Red Pipe Signal Off"),
                (WireColor::Red, true) => (3, "Red Pipe Signal On"),
                (WireColor::Blue, false) => (4, "Blue Pipe Signal Off"),
                (WireColor::Blue, true) => (5, "Blue Pipe Signal On"),
                (WireColor::Green, false) => (6, "Green Pipe Signal Off"),
                (WireColor::Green, true) => (7, "Green Pipe Signal On"),
                (WireColor::Yellow, false) => (8, "Yellow Pipe Signal Off"),
                (WireColor::Yellow, true) => (9, "Yellow Pipe Signal On"),
            },
        }
    }
}

/// A row's action (`IAction`): what the gate does when its trigger is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// A redstone output from the pipe (`actionRedstone`).
    Redstone,
    /// A wire signal out on `color` (`actionRedSignal` and the rest).
    Signal(WireColor),
    /// Switch a machine beside the pipe (`actionOn`, `actionOff`, `actionLoop`).
    Machine(Control),
    /// The energy pulser fires (`actionEnergyPulser`).
    Pulser,
}

impl Action {
    /// As [`Trigger::icon`].
    pub const fn icon(self) -> (u8, &'static str) {
        match self {
            Action::Redstone => (0, "Redstone Signal"),
            Action::Signal(WireColor::Red) => (3, "Red Pipe Signal"),
            Action::Signal(WireColor::Blue) => (5, "Blue Pipe Signal"),
            Action::Signal(WireColor::Green) => (7, "Green Pipe Signal"),
            Action::Signal(WireColor::Yellow) => (9, "Yellow Pipe Signal"),
            Action::Machine(Control::On) => (66, "On"),
            Action::Machine(Control::Off) => (67, "Off"),
            Action::Machine(Control::Loop) => (68, "Loop"),
            Action::Pulser => (64, "Energy Pulser"),
        }
    }
}

/// Machine control actions (`actionOn`, `actionOff`, `actionLoop`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    On,
    Off,
    Loop,
}

/// What a block beside a pipe offers a gate (`DefaultTriggerProvider`, `DefaultActionProvider`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Beside {
    /// An inventory with slots (`IInventory` with size above 0).
    pub inventory: bool,
    /// An `ITankContainer` with at least one tank.
    pub tank: bool,
    /// An `IMachine`.
    pub machine: bool,
    /// The machine allows on, off and loop (`allowActions`).
    pub machine_control: bool,
    /// An engine: its own heat triggers replace the defaults (`IOverrideDefaultTriggers`).
    pub engine: bool,
}

/// What the pipe asks of the things around it.
pub trait Around {
    /// What is on the far side of the face on `side`; `None` for nothing or a pipe (`tile != null && !(tile instanceof TileGenericPipe)`).
    fn beside(&self, side: Direction) -> Option<Beside>;
    /// `isNearbyTriggerActive`: whether `trigger` is active on this pipe or beside it, with the row's item filter.
    fn lit(&self, trigger: Trigger, filter: Option<&str>) -> bool;
}

/// What `resolve` decided for one tick.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Resolved {
    /// Every action whose rows came out on, in row order.
    pub active: Vec<Action>,
    /// `broadcastRedstone`: a redstone output is on.
    pub redstone: bool,
    /// `broadcastSignal` per colour (`WireColor::index`).
    pub wires: [bool; 4],
}

/// A gate on a pipe: its kind, the pulser when autarchic, and the eight rows (`GateVanilla`, `Pipe.activatedTriggers`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub kind: GateKind,
    /// Present for an autarchic gate (`GateVanilla.pulser`).
    pub pulser: Option<EnergyPulser>,
    /// The trigger of each row (`activatedTriggers`).
    pub triggers: [Option<Trigger>; ROWS],
    /// The item filter of each row (`triggerParameters`).
    pub filters: [Option<String>; ROWS],
    /// The action of each row (`activatedActions`).
    pub actions: [Option<Action>; ROWS],
}

fn push_new<T: PartialEq>(out: &mut Vec<T>, item: T) {
    if !out.contains(&item) {
        out.push(item);
    }
}

/// The triggers a gate of `kind` on a pipe of `family` offers, in the order a click goes through
/// them (`ContainerGateInterface`): its wires, the pipe's contents and redstone, and what sits beside it (`PipeTriggerProvider`, `TileGenericPipe`, `DefaultTriggerProvider`).
pub fn triggers(
    kind: GateKind,
    family: Family,
    wired: &[bool; 4],
    around: &impl Around,
) -> Vec<Trigger> {
    let mut out = Vec::new();
    for color in WireColor::ALL {
        if wired[color.index()] && kind.takes_wire(color) {
            out.push(Trigger::Signal {
                color,
                active: true,
            });
            out.push(Trigger::Signal {
                color,
                active: false,
            });
        }
    }
    match family {
        Family::Items => {
            out.push(Trigger::Contents(Contents::Empty));
            out.push(Trigger::Contents(Contents::Items));
        }
        Family::Power => {
            out.push(Trigger::Contents(Contents::Empty));
            out.push(Trigger::Contents(Contents::Energy));
        }
        Family::Liquids => {
            out.push(Trigger::Contents(Contents::Empty));
            out.push(Trigger::Contents(Contents::Liquids));
        }
        Family::Structure => {}
    }
    out.push(Trigger::Redstone { active: true });
    out.push(Trigger::Redstone { active: false });
    for side in Direction::ALL {
        let Some(beside) = around.beside(side) else {
            continue;
        };
        if beside.engine {
            for heat in [Heat::Blue, Heat::Green, Heat::Yellow, Heat::Red] {
                push_new(&mut out, Trigger::EngineHeat(heat));
            }
            continue;
        }
        if beside.inventory {
            for fill in [Fill::Empty, Fill::Contains, Fill::Space, Fill::Full] {
                push_new(&mut out, Trigger::Inventory(fill));
            }
        }
        if beside.tank {
            for fill in [Fill::Empty, Fill::Contains, Fill::Space, Fill::Full] {
                push_new(&mut out, Trigger::Liquid(fill));
            }
        }
        if beside.machine {
            push_new(&mut out, Trigger::Machine { active: true });
            push_new(&mut out, Trigger::Machine { active: false });
        }
    }
    out
}

/// The actions a gate of `kind` offers: the wire signals it has, the pulser when autarchic, and
/// redstone and machine control beside the pipe (`GateVanilla#addActions`, `DefaultActionProvider`).
pub fn actions(
    kind: GateKind,
    autarchic: bool,
    wired: &[bool; 4],
    around: &impl Around,
) -> Vec<Action> {
    let mut out = Vec::new();
    for color in WireColor::ALL {
        if wired[color.index()] && kind.takes_wire(color) {
            out.push(Action::Signal(color));
        }
    }
    if autarchic {
        out.push(Action::Pulser);
    }
    out.push(Action::Redstone);
    for side in Direction::ALL {
        if around
            .beside(side)
            .is_some_and(|beside| beside.machine_control)
        {
            for control in [Control::On, Control::Off, Control::Loop] {
                push_new(&mut out, Action::Machine(control));
            }
        }
    }
    out
}

/// What a click on a cell holding `now` puts there: the next of `all`, or the one before it.
/// Past the end the cell is empty, and an empty one starts over (`GuiGateInterface#a`).
pub fn turn<T: Copy + PartialEq>(all: &[T], now: Option<T>, back: bool) -> Option<T> {
    let at = now.map(|now| all.iter().position(|one| *one == now));
    match (at, back) {
        (None, false) => all.first().copied(),
        (None, true) => all.last().copied(),
        (Some(at), false) => all.get(at? + 1).copied(),
        (Some(at), true) => all.get(at?.checked_sub(1)?).copied(),
    }
}

impl Gate {
    /// A gate with no rows chosen; `autarchic` adds the pulser (`addEnergyPulser`).
    pub fn new(kind: GateKind, autarchic: bool) -> Self {
        Self {
            kind,
            pulser: autarchic.then(EnergyPulser::default),
            triggers: [None; ROWS],
            filters: Default::default(),
            actions: [None; ROWS],
        }
    }

    /// `resolveActions`: each action is on when its rows are. Rows that share an action combine with AND for the AND kinds,
    /// OR otherwise (`Gate.GateConditional`, the Java's `else` branch). The pulser is disabled, then enabled by its action.
    pub fn resolve(&mut self, around: &impl Around) -> Resolved {
        if let Some(pulser) = self.pulser.as_mut() {
            pulser.disable();
        }
        let mut rows: Vec<(Action, bool)> = Vec::new();
        for row in 0..ROWS {
            if let (Some(trigger), Some(action)) = (self.triggers[row], self.actions[row]) {
                let lit = around.lit(trigger, self.filters[row].as_deref());
                match rows.iter_mut().find(|(a, _)| *a == action) {
                    Some((_, on)) => {
                        *on = match self.kind.conditional() {
                            Conditional::And => *on && lit,
                            _ => *on || lit,
                        };
                    }
                    None => rows.push((action, lit)),
                }
            }
        }
        let mut out = Resolved::default();
        for (action, on) in rows {
            if !on {
                continue;
            }
            match action {
                Action::Redstone => out.redstone = true,
                Action::Signal(color) => out.wires[color.index()] = true,
                Action::Pulser => {
                    if let Some(pulser) = self.pulser.as_mut() {
                        pulser.enable();
                    }
                }
                Action::Machine(_) => {}
            }
            out.active.push(action);
        }
        out
    }

    /// `GateVanilla#update`, once per game tick: steps the pulser. `has_store` is whether the pipe has a power store.
    pub fn tick(&mut self, has_store: bool) -> Option<Pulse> {
        self.pulser
            .as_mut()
            .and_then(|pulser| pulser.update(has_store))
    }
}
