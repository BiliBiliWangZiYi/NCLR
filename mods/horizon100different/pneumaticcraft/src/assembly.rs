//! Slice 22: the assembly controller and its drill/laser platforms.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `heat.rs` slice 16's,
//! `vortex.rs` slice 17's, `thermal.rs` slice 18's, `refinery.rs` slice 19's,
//! `thermopneumatic.rs` slice 20's and `fluid_mixer.rs` slice 21's; each
//! slice's pure part is its own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @
//! `0206d00`, `AssemblyControllerBlockEntity`, `AbstractAssemblyRobotBlockEntity`,
//! `AssemblyDrillBlockEntity`, `AssemblyLaserBlockEntity`,
//! `AssemblyPlatformBlockEntity`, `AssemblyProgram`/`ProgramDrill`/`ProgramLaser`,
//! `PneumaticValues`, read 2026-12-23):
//!
//! * the controller is a 2,000 mL tier-one air handler (`VOLUME_ASSEMBLY_CONTROLLER`)
//!   that runs a program from its one program slot; it needs 3.5 bar
//!   (`MIN_PRESSURE_ASSEMBLY_CONTROLLER`) and spends 2 mL a tick
//!   (`USAGE_ASSEMBLING`) while the program executes a step;
//! * the program names the machines it needs: the platform plus the drill, or
//!   the platform plus the laser (upstream also requires the two IO units, which
//!   this port does not carry - recorded in `notes.md`);
//! * the machines are discovered horizontally from the controller, and no type
//!   may appear twice;
//! * a `drill` program drills a platform-held stack that matches a drill recipe;
//!   a `laser` program lasered one that matches a laser recipe; the robot arm
//!   moves through its steps and the platform's stack is replaced by the
//!   recipe's output when the head reaches it.
//!
//! The arm angles and the step machines are upstream's; the renderer that draws
//! them is the client half and is not carried.

/// One of the six block sides, the pure module's own direction type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Side {
    /// The horizontal sides, in upstream's `Direction.Plane.HORIZONTAL` order.
    pub const HORIZONTAL: [Side; 4] = [Side::South, Side::West, Side::North, Side::East];

    /// `Direction.toYRot()`: the yaw a block facing this side has (south 0, west 90,
    /// north 180, east -90 as upstream's canonical angle keeps it).
    #[must_use]
    pub fn yaw(self) -> f32 {
        match self {
            Side::South => 0.0,
            Side::West => 90.0,
            Side::North => 180.0,
            Side::East => -90.0,
            Side::Down | Side::Up => 0.0,
        }
    }

    /// The opposite side.
    #[must_use]
    pub fn opposite(self) -> Side {
        match self {
            Side::Down => Side::Up,
            Side::Up => Side::Down,
            Side::North => Side::South,
            Side::South => Side::North,
            Side::West => Side::East,
            Side::East => Side::West,
        }
    }

    /// The side a horizontal offset lies on; `None` for a vertical or zero one.
    #[must_use]
    pub fn of_offset(offset: [i32; 3]) -> Option<Side> {
        match offset {
            [1, 0, 0] => Some(Side::East),
            [-1, 0, 0] => Some(Side::West),
            [0, 0, 1] => Some(Side::South),
            [0, 0, -1] => Some(Side::North),
            _ => None,
        }
    }
}

/// The assembly machines a program can drive (upstream's `EnumMachine`, minus the
/// two IO units this port does not carry and the controller, which is the seeker).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Machine {
    Platform,
    Drill,
    Laser,
}

impl Machine {
    /// The machine's name in the readout.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Machine::Platform => "platform",
            Machine::Drill => "drill",
            Machine::Laser => "laser",
        }
    }
}

/// The assembly program items (`AssemblyProgramType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Drill,
    Laser,
}

impl Program {
    /// Both programs, in the jar's item order.
    pub const ALL: [Program; 2] = [Program::Drill, Program::Laser];

    /// The program item's id (`AssemblyProgramType.getRegistryName`).
    #[must_use]
    pub fn item(self) -> &'static str {
        match self {
            Program::Drill => "pneumaticcraft:assembly_program_drill",
            Program::Laser => "pneumaticcraft:assembly_program_laser",
        }
    }

    /// The program's name in the readout.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Program::Drill => "drill",
            Program::Laser => "laser",
        }
    }

    /// The program a held item is, or `None` for anything else
    /// (`AssemblyProgramItem.getProgram`).
    #[must_use]
    pub fn of_item(item: &str) -> Option<Program> {
        Program::ALL
            .into_iter()
            .find(|program| program.item() == item)
    }

    /// `getRequiredMachines`, without the IO units (not carried): the platform and
    /// the program's own robot.
    #[must_use]
    pub fn required(self) -> &'static [Machine] {
        match self {
            Program::Drill => &[Machine::Platform, Machine::Drill],
            Program::Laser => &[Machine::Platform, Machine::Laser],
        }
    }

    /// The recipes of this program's type.
    #[must_use]
    pub fn recipes(self) -> &'static [Recipe] {
        match self {
            Program::Drill => &DRILL_RECIPES,
            Program::Laser => &LASER_RECIPES,
        }
    }
}

/// An item ingredient: an exact id, or a tag with the members the pack carries for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemInput {
    /// An exact item id.
    Id(&'static str),
    /// A tag and its carried members (`#c:dusts/redstone` -> `minecraft:redstone`).
    Tag(&'static str, &'static [&'static str]),
}

impl ItemInput {
    /// Whether the item is this ingredient (`SizedIngredient.test`).
    #[must_use]
    pub fn matches(self, item: &str) -> bool {
        match self {
            ItemInput::Id(id) => id == item,
            ItemInput::Tag(_, members) => members.contains(&item),
        }
    }
}

/// One carried assembly recipe (`data/pneumaticcraft/recipe/assembly/*.json`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    /// The recipe's id, `pneumaticcraft:assembly/<name>`.
    pub id: &'static str,
    /// The input ingredient.
    pub input: ItemInput,
    /// How many input items one operation takes (`SizedIngredient.count`).
    pub input_count: u32,
    /// The output: item id and count.
    pub output: (&'static str, u32),
    /// The program the recipe belongs to.
    pub program: Program,
}

impl Recipe {
    /// `AssemblyRecipeImpl.matches`: the ingredient tests the stack and the stack
    /// holds at least the recipe's count.
    #[must_use]
    pub fn matches(&self, item: &str, count: u32) -> bool {
        self.input.matches(item) && count >= self.input_count
    }
}

/// The four `assembly_drill` recipes in the pack jar, in resource-path order.
pub const DRILL_RECIPES: [Recipe; 4] = [
    Recipe {
        id: "pneumaticcraft:assembly/netherite_drill_bit",
        input: ItemInput::Id("pneumaticcraft:unassembled_netherite_drill_bit"),
        input_count: 1,
        output: ("pneumaticcraft:drill_bit_netherite", 1),
        program: Program::Drill,
    },
    Recipe {
        id: "pneumaticcraft:assembly/pressure_chamber_valve",
        input: ItemInput::Id("pneumaticcraft:compressed_iron_block"),
        input_count: 1,
        output: ("pneumaticcraft:pressure_chamber_valve", 20),
        program: Program::Drill,
    },
    Recipe {
        id: "pneumaticcraft:assembly/red_dye",
        input: ItemInput::Tag("c:dusts/redstone", &["minecraft:redstone"]),
        input_count: 1,
        output: ("minecraft:red_dye", 2),
        program: Program::Drill,
    },
    Recipe {
        id: "pneumaticcraft:assembly/solar_cell",
        input: ItemInput::Id("pneumaticcraft:solar_wafer"),
        input_count: 1,
        output: ("pneumaticcraft:solar_cell", 1),
        program: Program::Drill,
    },
];

/// The four `assembly_laser` recipes in the pack jar, in resource-path order.
pub const LASER_RECIPES: [Recipe; 4] = [
    Recipe {
        id: "pneumaticcraft:assembly/advanced_pressure_tube",
        input: ItemInput::Id("pneumaticcraft:pressure_chamber_valve"),
        input_count: 20,
        output: ("pneumaticcraft:advanced_pressure_tube", 8),
        program: Program::Laser,
    },
    Recipe {
        id: "pneumaticcraft:assembly/aphorism_tile",
        input: ItemInput::Id("minecraft:quartz_block"),
        input_count: 1,
        output: ("pneumaticcraft:aphorism_tile", 4),
        program: Program::Laser,
    },
    Recipe {
        id: "pneumaticcraft:assembly/reinforced_pressure_chamber_valve",
        input: ItemInput::Id("pneumaticcraft:unassembled_reinforced_pressure_chamber_valve"),
        input_count: 1,
        output: ("pneumaticcraft:reinforced_pressure_chamber_valve", 1),
        program: Program::Laser,
    },
    Recipe {
        id: "pneumaticcraft:assembly/unassembled_pcb",
        input: ItemInput::Id("pneumaticcraft:empty_pcb"),
        input_count: 1,
        output: ("pneumaticcraft:unassembled_pcb", 1),
        program: Program::Laser,
    },
];

/// The first recipe of `program` a platform-held stack matches
/// (`getDrilledOutputForItem` / `getLaseredOutputForItem`).
#[must_use]
pub fn find_recipe(program: Program, item: &str, count: u32) -> Option<&'static Recipe> {
    program
        .recipes()
        .iter()
        .find(|recipe| recipe.matches(item, count))
}

// ---------------------------------------------------------------------------
// The controller
// ---------------------------------------------------------------------------

/// `PneumaticValues.VOLUME_ASSEMBLY_CONTROLLER`: the controller's air handler.
pub const CONTROLLER_VOLUME: i32 = 2_000;
/// `PneumaticValues.MIN_PRESSURE_ASSEMBLY_CONTROLLER`: the pressure a program runs at.
pub const MIN_PRESSURE: f32 = 3.5;
/// `PneumaticValues.USAGE_ASSEMBLING`: the air one executing tick spends.
pub const USAGE: i32 = 2;
/// `PressureTier.TIER_ONE`'s danger pressure (the controller's handler).
pub const DANGER_PRESSURE: f32 = 5.0;
/// `PressureTier.TIER_ONE`'s critical pressure.
pub const CRITICAL_PRESSURE: f32 = 7.0;

/// The machines found beside one controller (`AssemblySystem.machines`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct System {
    /// Whether a platform was found.
    pub platform: bool,
    /// Whether a drill was found.
    pub drill: bool,
    /// Whether a laser was found.
    pub laser: bool,
}

impl System {
    /// Whether the system holds this machine.
    #[must_use]
    pub fn has(self, machine: Machine) -> bool {
        match machine {
            Machine::Platform => self.platform,
            Machine::Drill => self.drill,
            Machine::Laser => self.laser,
        }
    }

    /// How many machines it holds.
    #[must_use]
    pub fn count(self) -> usize {
        usize::from(self.platform) + usize::from(self.drill) + usize::from(self.laser)
    }
}

/// `checkForMissingMachine`: the first required machine the system lacks.
#[must_use]
pub fn missing(program: Program, system: System) -> Option<Machine> {
    program
        .required()
        .iter()
        .copied()
        .find(|machine| !system.has(*machine))
}

/// What the controller's status line says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Standby,
    Running,
    Resetting,
}

impl Status {
    /// The text upstream puts on the controller's display.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Status::Standby => "Standby",
            Status::Running => "Running...",
            Status::Resetting => "Resetting...",
        }
    }
}

/// One controller tick's decision.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControllerTick {
    /// The status the display shows.
    pub status: Status,
    /// Whether the tick spends [`USAGE`] mL of air.
    pub uses_air: bool,
    /// The first required machine that is missing.
    pub missing: Option<Machine>,
    /// `hasProblem`: the display's warning state.
    pub has_problem: bool,
}

/// `AssemblyControllerBlockEntity.tickServer`'s decision for one tick.
///
/// `duplicate` is the system's duplicate-machine answer (the glue's discovery counts
/// them); `running` is whether the installed program executed a step this tick.
#[must_use]
pub fn controller_tick(
    pressure: f32,
    program: Option<Program>,
    system: System,
    duplicate: bool,
    running: bool,
) -> ControllerTick {
    let missing = program.and_then(|program| missing(program, system));
    let mut status = Status::Standby;
    let mut uses_air = false;
    if pressure >= MIN_PRESSURE && program.is_some() && missing.is_none() && !duplicate && running {
        uses_air = true;
        status = Status::Running;
    }
    ControllerTick {
        status,
        uses_air,
        missing,
        has_problem: missing.is_some() || duplicate || pressure < MIN_PRESSURE || program.is_none(),
    }
}

// ---------------------------------------------------------------------------
// The robot arms
// ---------------------------------------------------------------------------

/// The five arm joints, upstream's `EnumAngles` order.
pub const JOINTS: usize = 5;
/// The turn joint's index (upstream's `EnumAngles.TURN`).
pub const TURN: usize = 0;
/// The base joint's index.
pub const BASE: usize = 1;
/// The middle joint's index.
pub const MIDDLE: usize = 2;
/// The tail joint's index.
pub const TAIL: usize = 3;
/// The head joint's index.
pub const HEAD: usize = 4;
/// `BlockEntityConstants.ASSEMBLY_IO_UNIT_ARM_SPEED`: degrees a tick at speed 1.
pub const ARM_SPEED: f32 = 1.0;
/// `BlockEntityConstants.ASSEMBLY_DRILL_ACCELERATION`.
pub const DRILL_ACCELERATION: f32 = 1.0;
/// `BlockEntityConstants.ASSEMBLY_DRILL_MAX_SPEED`.
pub const DRILL_MAX_SPEED: f32 = 100.0;

/// `AbstractAssemblyRobotBlockEntity.canonicalAngle`: wrap into `(-180, 180]`.
#[must_use]
pub fn canonical_angle(angle: f32) -> f32 {
    let mut angle = angle;
    while angle <= -180.0 {
        angle += 360.0;
    }
    while angle > 180.0 {
        angle -= 360.0;
    }
    angle
}

/// The five arm angles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Angles(pub [f32; JOINTS]);

impl Angles {
    /// The home pose: the turn joint at the block's own yaw, the middle and tail at
    /// their home offsets (upstream's `EnumAngles` home angles).
    #[must_use]
    pub fn home(facing: Side) -> Angles {
        Angles([canonical_angle(facing.yaw()), 0.0, 55.0, 35.0, 0.0])
    }

    /// The pose reaching a horizontal neighbour (`gotoNeighbour`, not diagonal).
    #[must_use]
    pub fn goto(primary: Side) -> Angles {
        let (turn, head) = match primary {
            Side::South => (0.0, 90.0),
            Side::East => (-90.0, 0.0),
            Side::North => (180.0, 90.0),
            Side::West => (90.0, 0.0),
            Side::Down | Side::Up => (0.0, 0.0),
        };
        Angles([turn, 100.0, -10.0, 0.0, head])
    }

    /// The pose hovering above a horizontal neighbour (`hoverOverNeighbour`).
    #[must_use]
    pub fn hover(primary: Side) -> Angles {
        let mut angles = Angles::goto(primary);
        angles.0[MIDDLE] = -20.0;
        angles.0[TAIL] = 10.0;
        angles
    }
}

/// The arm's motion: upstream's per-joint shortest-path move at `ARM_SPEED`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Robot {
    /// Where the joints are.
    pub angles: Angles,
    /// Where they are going.
    pub target: Angles,
    /// `slowMode`: fine adjustment, a tenth of the speed.
    pub slow: bool,
    /// The controller's speed multiplier (1.0 with no upgrades).
    pub speed: f32,
}

impl Robot {
    /// A robot at its home pose for a block facing `facing`.
    #[must_use]
    pub fn new(facing: Side) -> Robot {
        let home = Angles::home(facing);
        Robot {
            angles: home,
            target: home,
            slow: false,
            speed: 1.0,
        }
    }

    /// One tick of motion (`tickCommonPre`): every joint moves toward its target by at
    /// most the arm speed, in the shorter direction.
    pub fn tick(&mut self) {
        let step = ARM_SPEED * if self.slow { 0.1 } else { 1.0 } * self.speed;
        for joint in 0..JOINTS {
            let delta = canonical_angle(self.target.0[joint] - self.angles.0[joint]);
            let adjust = delta.abs().min(step) * delta.signum();
            self.angles.0[joint] += adjust;
        }
    }

    /// Whether every joint has reached its target (`isDoneMoving`).
    #[must_use]
    pub fn done(&self) -> bool {
        (0..JOINTS).all(|joint| {
            (canonical_angle(self.angles.0[joint]) - canonical_angle(self.target.0[joint])).abs()
                < 1e-4
        })
    }
}

// ---------------------------------------------------------------------------
// The drill
// ---------------------------------------------------------------------------

/// What one drill tick did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrillOutcome {
    /// Nothing to report.
    Nothing,
    /// The platform's stack matched a recipe and the drill reached it: the glue
    /// replaces the platform's stack with the recipe's output.
    Transform(&'static str),
}

/// The drill robot's server state (`AssemblyDrillBlockEntity`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drill {
    /// The arm.
    pub robot: Robot,
    /// The block's facing, its home turn angle.
    pub facing: Side,
    /// Upstream's `drillStep`: 0 idle, 1-6 the cycle.
    pub step: u8,
    /// The spinning head's speed.
    pub speed: f32,
    /// `isDrillOn`.
    pub spinning: bool,
}

impl Drill {
    /// A drill at rest facing `facing`.
    #[must_use]
    pub fn new(facing: Side) -> Drill {
        Drill {
            robot: Robot::new(facing),
            facing,
            step: 0,
            speed: 0.0,
            spinning: false,
        }
    }

    /// `goDrilling`: start the cycle when idle.
    pub fn go(&mut self) {
        if self.step == 0 {
            self.step = 1;
        }
    }

    /// `isIdle`: no cycle and the arm at rest.
    #[must_use]
    pub fn idle(&self) -> bool {
        self.step == 0 && self.robot.done()
    }

    /// One server tick of the arm and the cycle. `platform` is the platform's held
    /// item, `(id, count)`, on `side`.
    pub fn tick(&mut self, side: Side, platform: Option<(&str, u32)>) -> DrillOutcome {
        self.robot.tick();
        if self.spinning {
            self.speed = (self.speed + DRILL_ACCELERATION * self.robot.speed).min(DRILL_MAX_SPEED);
        } else {
            self.speed = (self.speed - DRILL_ACCELERATION * self.robot.speed).max(0.0);
        }
        let mut outcome = DrillOutcome::Nothing;
        if self.step == 0 {
            return outcome;
        }
        match self.step {
            1 | 6 => {
                self.robot.slow = false;
                self.robot.target = Angles::home(self.facing);
            }
            2 => {
                self.robot.target = Angles::hover(side);
            }
            3 => {
                self.spinning = true;
            }
            4 => {
                self.robot.slow = true;
                self.robot.target = Angles::goto(side);
            }
            5 => {
                self.robot.target = Angles::hover(side);
                self.spinning = false;
                if self.robot.done()
                    && let Some((item, count)) = platform
                    && let Some(recipe) = find_recipe(Program::Drill, item, count)
                {
                    outcome = DrillOutcome::Transform(recipe.output.0);
                }
            }
            _ => {}
        }
        if self.done_internal() {
            self.step += 1;
            if self.step > 6 {
                self.step = 0;
            }
        }
        outcome
    }

    /// `isDoneInternal`: the arm is at its target and the head is at rest or at full
    /// speed.
    #[must_use]
    fn done_internal(&self) -> bool {
        if !self.robot.done() {
            return false;
        }
        if self.spinning {
            self.speed > DRILL_MAX_SPEED - 1.0
        } else {
            self.speed < f32::EPSILON
        }
    }
}

// ---------------------------------------------------------------------------
// The laser
// ---------------------------------------------------------------------------

/// The first circle step (`AssemblyLaserBlockEntity`'s 4..=103).
pub const LASER_CIRCLE_START: u8 = 4;
/// The last circle step.
pub const LASER_CIRCLE_END: u8 = 103;
/// The step that transforms the held stack.
pub const LASER_TRANSFORM_STEP: u8 = 104;
/// The step that returns home.
pub const LASER_HOME_STEP: u8 = 105;

/// What one laser tick did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaserOutcome {
    /// Nothing to report.
    Nothing,
    /// The platform's stack matched a recipe and the laser reached it.
    Transform(&'static str),
}

/// The laser robot's server state (`AssemblyLaserBlockEntity`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laser {
    /// The arm.
    pub robot: Robot,
    /// The block's facing.
    pub facing: Side,
    /// Upstream's `laserStep`: 0 idle, 1-105 the cycle.
    pub step: u8,
    /// `isLaserOn`.
    pub firing: bool,
}

impl Laser {
    /// A laser at rest facing `facing`.
    #[must_use]
    pub fn new(facing: Side) -> Laser {
        Laser {
            robot: Robot::new(facing),
            facing,
            step: 0,
            firing: false,
        }
    }

    /// `startLasering`: start the cycle when idle.
    pub fn start(&mut self) {
        if self.step == 0 {
            self.step = 1;
        }
    }

    /// `isIdle`: no cycle and the arm at rest.
    #[must_use]
    pub fn idle(&self) -> bool {
        self.step == 0 && self.robot.done()
    }

    /// One server tick of the arm and the cycle. `platform` is the platform's held
    /// item, `(id, count)`, on `side`.
    pub fn tick(&mut self, side: Side, platform: Option<(&str, u32)>) -> LaserOutcome {
        self.robot.tick();
        let mut outcome = LaserOutcome::Nothing;
        if self.step == 0 {
            return outcome;
        }
        match self.step {
            1 => self.robot.slow = false,
            2 => self.robot.target = Angles::hover(side),
            3 => {
                self.robot.slow = true;
                self.robot.target = Angles::goto(side);
            }
            LASER_TRANSFORM_STEP => {
                self.robot.target = Angles::hover(side);
                self.firing = false;
                self.robot.slow = true;
                if self.robot.done()
                    && let Some((item, count)) = platform
                    && let Some(recipe) = find_recipe(Program::Laser, item, count)
                {
                    outcome = LaserOutcome::Transform(recipe.output.0);
                }
            }
            LASER_HOME_STEP => {
                self.robot.slow = false;
                self.firing = false;
                self.robot.target = Angles::home(self.facing);
            }
            step if (LASER_CIRCLE_START..=LASER_CIRCLE_END).contains(&step) => {
                self.firing = true;
                self.robot.slow = false;
            }
            _ => {}
        }
        let circle = (LASER_CIRCLE_START..=LASER_CIRCLE_END).contains(&self.step);
        if self.robot.done() || circle {
            self.step += 1;
            if self.step > LASER_HOME_STEP {
                self.step = 0;
            }
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recipe_tables_are_the_jars_own() {
        assert_eq!(DRILL_RECIPES.len(), 4, "the jar carries 4 drill recipes");
        assert_eq!(LASER_RECIPES.len(), 4, "the jar carries 4 laser recipes");
        assert!(
            DRILL_RECIPES
                .iter()
                .all(|recipe| recipe.program == Program::Drill)
        );
        assert!(
            LASER_RECIPES
                .iter()
                .all(|recipe| recipe.program == Program::Laser)
        );
        let red_dye = DRILL_RECIPES
            .iter()
            .find(|recipe| recipe.id == "pneumaticcraft:assembly/red_dye")
            .expect("the red dye recipe");
        assert_eq!(
            red_dye.input,
            ItemInput::Tag("c:dusts/redstone", &["minecraft:redstone"])
        );
        assert_eq!(red_dye.input_count, 1);
        assert_eq!(red_dye.output, ("minecraft:red_dye", 2));
        let valve = LASER_RECIPES
            .iter()
            .find(|recipe| recipe.id == "pneumaticcraft:assembly/advanced_pressure_tube")
            .expect("the advanced pressure tube recipe");
        assert_eq!(valve.input_count, 20, "20 valves make 8 tubes");
        assert_eq!(valve.output, ("pneumaticcraft:advanced_pressure_tube", 8));
    }

    #[test]
    fn a_recipe_matches_its_item_and_count() {
        let red_dye = find_recipe(Program::Drill, "minecraft:redstone", 1)
            .expect("redstone matches the red dye recipe");
        assert_eq!(red_dye.id, "pneumaticcraft:assembly/red_dye");
        assert!(
            find_recipe(Program::Drill, "minecraft:redstone", 0).is_none(),
            "no stack, no match"
        );
        assert!(
            find_recipe(Program::Drill, "minecraft:red_dye", 1).is_none(),
            "the output is not an input"
        );
        assert!(
            find_recipe(Program::Laser, "minecraft:redstone", 1).is_none(),
            "a laser does not drill"
        );
        assert!(
            find_recipe(Program::Laser, "minecraft:quartz_block", 1).is_some(),
            "the laser's aphorism recipe takes a quartz block"
        );
        let tube = find_recipe(Program::Laser, "pneumaticcraft:pressure_chamber_valve", 20)
            .expect("20 valves match");
        assert_eq!(tube.id, "pneumaticcraft:assembly/advanced_pressure_tube");
        assert!(
            find_recipe(Program::Laser, "pneumaticcraft:pressure_chamber_valve", 19).is_none(),
            "19 valves are short of the recipe's 20"
        );
    }

    #[test]
    fn the_program_items_are_upstreams() {
        assert_eq!(
            Program::of_item("pneumaticcraft:assembly_program_drill"),
            Some(Program::Drill)
        );
        assert_eq!(
            Program::of_item("pneumaticcraft:assembly_program_laser"),
            Some(Program::Laser)
        );
        assert_eq!(Program::of_item("minecraft:stick"), None);
        assert_eq!(
            Program::Drill.required(),
            &[Machine::Platform, Machine::Drill][..]
        );
        assert_eq!(
            Program::Laser.required(),
            &[Machine::Platform, Machine::Laser][..]
        );
    }

    #[test]
    fn a_missing_machine_is_the_first_required_one() {
        let empty = System::default();
        assert_eq!(
            missing(Program::Drill, empty),
            Some(Machine::Platform),
            "the platform is required first"
        );
        let platform = System {
            platform: true,
            ..System::default()
        };
        assert_eq!(missing(Program::Drill, platform), Some(Machine::Drill));
        assert_eq!(missing(Program::Laser, platform), Some(Machine::Laser));
        let both = System {
            platform: true,
            drill: true,
            laser: true,
        };
        assert_eq!(missing(Program::Drill, both), None);
        assert_eq!(missing(Program::Laser, both), None);
        assert_eq!(both.count(), 3);
    }

    #[test]
    fn the_controller_needs_pressure_and_a_program() {
        let system = System {
            platform: true,
            drill: true,
            laser: false,
        };
        let running = controller_tick(5.0, Some(Program::Drill), system, false, true);
        assert_eq!(running.status, Status::Running);
        assert!(running.uses_air, "a running program spends air");
        assert!(!running.has_problem);
        let low = controller_tick(3.4, Some(Program::Drill), system, false, true);
        assert_eq!(low.status, Status::Standby);
        assert!(!low.uses_air, "below 3.5 bar nothing runs");
        assert!(low.has_problem);
        let no_program = controller_tick(5.0, None, system, false, false);
        assert_eq!(no_program.status, Status::Standby);
        assert!(!no_program.uses_air);
        assert!(no_program.has_problem);
        let missing = controller_tick(5.0, Some(Program::Laser), system, false, false);
        assert_eq!(missing.missing, Some(Machine::Laser));
        assert!(missing.has_problem);
        let duplicate = controller_tick(5.0, Some(Program::Drill), system, true, true);
        assert!(!duplicate.uses_air, "a duplicate machine stops the system");
        assert!(duplicate.has_problem);
    }

    #[test]
    fn the_arm_reaches_its_pose_and_wraps() {
        assert_eq!(canonical_angle(-180.0), 180.0, "wrapped into (-180, 180]");
        assert_eq!(canonical_angle(190.0), -170.0);
        assert_eq!(canonical_angle(540.0), 180.0);
        let mut robot = Robot::new(Side::East);
        assert_eq!(robot.angles, Angles::home(Side::East));
        assert_eq!(robot.angles.0[TURN], -90.0);
        assert!(robot.done(), "a fresh robot is at its target");
        robot.target = Angles::hover(Side::South);
        let mut ticks = 0;
        while !robot.done() {
            robot.tick();
            ticks += 1;
            assert!(ticks < 1_000, "the arm must converge");
        }
        assert_eq!(robot.angles, Angles::hover(Side::South));
        assert_eq!(ticks, 100, "the longest joint delta (base 100) at 1 a tick");
    }

    #[test]
    fn slow_mode_moves_a_tenth_as_fast() {
        let mut robot = Robot::new(Side::East);
        robot.slow = true;
        robot.target = Angles::goto(Side::South);
        let mut ticks = 0;
        while !robot.done() {
            robot.tick();
            ticks += 1;
            assert!(ticks < 10_000, "the arm must converge");
        }
        // 0.1 accumulated in f32 takes 1001 ticks to cover 10 degrees (measured
        // hosted): the tolerance, not a round number, is what ends it.
        assert!(
            (990..=1_010).contains(&ticks),
            "a tenth of the speed: {ticks}"
        );
    }

    #[test]
    fn a_drill_runs_its_six_steps_and_transforms_the_platform_stack() {
        let mut drill = Drill::new(Side::East);
        assert!(drill.idle(), "a fresh drill is idle");
        drill.go();
        assert_eq!(drill.step, 1);
        let mut transformed = None;
        let mut ticks = 0;
        while drill.step != 0 {
            if let DrillOutcome::Transform(item) =
                drill.tick(Side::South, Some(("minecraft:redstone", 1)))
            {
                transformed = Some(item);
            }
            ticks += 1;
            assert!(ticks < 10_000, "the drill cycle must finish");
        }
        assert_eq!(transformed, Some("minecraft:red_dye"));
        assert!(drill.idle());
        assert_eq!(drill.speed, 0.0, "the head stopped");
        // The exact length is emergent from the angle table and the f32 motion (the
        // hosted run measured 506): the test pins that a whole cycle ran, not its
        // animation timing.
        assert!(
            (400..=700).contains(&ticks),
            "the arm-derived cycle: {ticks}"
        );
    }

    #[test]
    fn a_drill_keeps_an_item_with_no_recipe() {
        let mut drill = Drill::new(Side::East);
        drill.go();
        let mut ticks = 0;
        while drill.step != 0 {
            assert_eq!(
                drill.tick(Side::South, Some(("minecraft:stick", 1))),
                DrillOutcome::Nothing,
                "a stick is no drill recipe"
            );
            ticks += 1;
            assert!(ticks < 10_000);
        }
        assert!(drill.idle());
    }

    #[test]
    fn a_laser_runs_its_cycle_and_transforms_the_platform_stack() {
        let mut laser = Laser::new(Side::West);
        assert!(laser.idle(), "a fresh laser is idle");
        laser.start();
        assert_eq!(laser.step, 1);
        let mut transformed = None;
        let mut fired = 0;
        let mut ticks = 0;
        while laser.step != 0 {
            if let LaserOutcome::Transform(item) =
                laser.tick(Side::South, Some(("minecraft:quartz_block", 1)))
            {
                transformed = Some(item);
            }
            if laser.firing {
                fired += 1;
            }
            ticks += 1;
            assert!(ticks < 10_000, "the laser cycle must finish");
        }
        assert_eq!(transformed, Some("pneumaticcraft:aphorism_tile"));
        assert_eq!(fired, 100, "the circle fires on exactly 100 ticks");
        assert!(laser.idle());
        assert!(!laser.firing);
        // Emergent timing, as the drill's (the hosted run measured 505).
        assert!(
            (400..=700).contains(&ticks),
            "the arm-derived cycle: {ticks}"
        );
    }
}
