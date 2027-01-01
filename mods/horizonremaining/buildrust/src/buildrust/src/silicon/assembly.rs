//! The assembly table (`TileAssemblyTable`) and the advanced workbench (`TileAssemblyAdvancedWorkbench`).
//! The glue keeps the slots and applies what `tick` returns; the domain never touches a world.
//! What can be made is `super::recipes`.

use super::recipes::{FACADES, FACADE_MJ, FACADE_PIPES, RECIPES};
use rekkit_core::inventory::Inventory;
use serde::{Deserialize, Serialize};

/// The structure pipe a facade takes `FACADE_PIPES` of (`ItemFacade.addFacade`).
const STRUCTURE_PIPE: &str = "buildrust:pipe_structure_cobblestone";
/// The item a facade stack is (`ItemFacade`).
const FACADE_ITEM: &str = "buildrust:pipe_facade";
/// The table's input slots (`TileAssemblyTable.items`, `new ur[12]`).
pub const SLOTS: usize = 12;
/// The ticks the energy ring keeps (`recentEnergy`, `new float[20]`).
const RECENT: usize = 20;
/// The energy one workbench craft takes (`TileAssemblyAdvancedWorkbench.getRequiredEnergy`, `500.0F`).
pub const CRAFT_MJ: f32 = 500.0;

/// The energy ledger both machines keep: what is stored, the ring of recent energy, and where the ring is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ledger {
    /// MJ stored (`energyStored`).
    pub stored: f32,
    /// MJ received in each of the last 20 ticks (`recentEnergy`).
    pub recent: [f32; RECENT],
    /// The slot of `recent` being filled (`tick`).
    pub tick: usize,
}

impl Ledger {
    /// The ring moves on and its new slot starts empty (the top of `g`).
    fn advance(&mut self) {
        self.tick = (self.tick + 1) % RECENT;
        self.recent[self.tick] = 0.0;
    }

    /// Adds laser power to the store and to this tick, with no cap (`receiveLaserEnergy`).
    fn receive(&mut self, mj: f32) {
        self.stored += mj;
        self.recent[self.tick] += mj;
    }

    /// Recent MJ a tick in hundredths, as the screen gets it (`sendGUINetworkData`, which divides by one less than the ring).
    pub fn average(&self) -> i32 {
        let share = |mj: &f32| (f64::from(*mj) * 100.0 / (RECENT - 1) as f64) as i32;
        self.recent.iter().map(share).sum()
    }
}

/// What the table can make: an entry of `RECIPES` by index, or facades of a block by its id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Output {
    Recipe(usize),
    Facade(String),
}

/// What a finished craft puts out: `count` of `item`, which is a facade of `block` when `block` is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Product {
    pub item: String,
    pub count: u32,
    pub block: Option<String>,
}

/// What the glue does for a finished craft: take `(slot, count)` from the input slots in order, then put `product` out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Craft {
    pub takes: Vec<(usize, u32)>,
    pub product: Product,
}

/// The inputs, product and cost of one output, as `canBeDone` and `tick` read them.
struct Shape<'a> {
    /// `(item id, count needed)` per input entry.
    inputs: Vec<(&'a str, u32)>,
    item: &'a str,
    count: u32,
    mj: f32,
    block: Option<&'a str>,
}

fn shape(output: &Output) -> Option<Shape<'_>> {
    match output {
        Output::Recipe(i) => {
            let recipe = RECIPES.get(*i)?;
            Some(Shape {
                // recipes.rs lists one item per input, so each needs a count of 1.
                inputs: recipe.inputs.iter().map(|id| (*id, 1)).collect(),
                item: recipe.out,
                count: recipe.count,
                mj: recipe.mj,
                block: None,
            })
        }
        Output::Facade(block) => Some(Shape {
            inputs: vec![(STRUCTURE_PIPE, FACADE_PIPES), (block.as_str(), 1)],
            item: FACADE_ITEM,
            count: FACADES,
            mj: FACADE_MJ,
            block: Some(block.as_str()),
        }),
    }
}

/// How many of `id` the slots hold, all stacks together.
fn held(slots: &Inventory, id: &str) -> u32 {
    slots
        .slots
        .iter()
        .flatten()
        .filter(|s| s.item_id == id)
        .map(|s| s.count)
        .sum()
}

/// Whether the slots hold every input of `output` (`AssemblyRecipe.canBeDone`).
pub fn can_make(slots: &Inventory, output: &Output) -> bool {
    shape(output).is_some_and(|s| s.inputs.iter().all(|&(id, need)| held(slots, id) >= need))
}

/// The outputs the slots can make now (`getPotentialOutputs`): every recipe, and a facade of each block in `facade_blocks`.
pub fn potential_outputs(slots: &Inventory, facade_blocks: &[&str]) -> Vec<Output> {
    (0..RECIPES.len())
        .map(Output::Recipe)
        .chain(
            facade_blocks
                .iter()
                .map(|b| Output::Facade((*b).to_string())),
        )
        .filter(|o| can_make(slots, o))
        .collect()
}

/// The `(slot, count)` takes for each input of `shape`, in the original's order: per input, from the first slot on (`g`).
fn take_list(slots: &Inventory, shape: &Shape<'_>) -> Vec<(usize, u32)> {
    let mut left: Vec<u32> = slots
        .slots
        .iter()
        .map(|s| s.as_ref().map_or(0, |s| s.count))
        .collect();
    let mut takes = Vec::new();
    for &(id, need) in &shape.inputs {
        let mut found = 0;
        for (i, slot) in slots.slots.iter().enumerate() {
            if found >= need {
                break;
            }
            if slot.as_ref().is_some_and(|s| s.item_id == id) {
                let take = left[i].min(need - found);
                left[i] -= take;
                found += take;
                if take > 0 {
                    takes.push((i, take));
                }
            }
        }
    }
    takes
}

/// The assembly table's state (`TileAssemblyTable`): the plan, the output running and the energy.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Assembly {
    /// What is planned, in order (`plannedOutput`).
    pub planned: Vec<Output>,
    /// The output running now (`currentRecipe`).
    pub current: Option<Output>,
    pub ledger: Ledger,
}

impl Shape<'_> {
    fn product(&self) -> Product {
        Product {
            item: self.item.to_string(),
            count: self.count,
            block: self.block.map(str::to_string),
        }
    }
}

impl Output {
    /// What it makes; None for a recipe that is not in the list any more.
    pub fn product(&self) -> Option<Product> {
        shape(self).map(|shape| shape.product())
    }
}

impl Assembly {
    /// `planOutput`: adds `output` to the plan, and makes it the running one when nothing runs or the running one is not planned.
    pub fn plan(&mut self, output: Output) {
        if self.is_planned(&output) {
            return;
        }
        let running = self.current.as_ref().is_some_and(|c| self.is_planned(c));
        if !running {
            self.current = Some(output.clone());
        }
        self.planned.push(output);
    }

    /// `cancelPlanOutput`: drops `output` from the plan, stops it if it runs, and starts the plan's first output if any is left.
    pub fn unplan(&mut self, output: &Output) {
        if self.is_assembling(output) {
            self.current = None;
        }
        self.planned.retain(|o| o != output);
        if let Some(first) = self.planned.first() {
            self.current = Some(first.clone());
        }
    }

    /// A click on an output slot: plans it, or cancels it when it is planned already. (`handleSelectionMessage`, whose `select` the screen flips.)
    pub fn click(&mut self, output: Output) {
        if self.is_planned(&output) {
            self.unplan(&output);
        } else {
            self.plan(output);
        }
    }

    /// `isPlanned`.
    pub fn is_planned(&self, output: &Output) -> bool {
        self.planned.contains(output)
    }

    /// `isAssembling`: this output is the one running.
    pub fn is_assembling(&self, output: &Output) -> bool {
        self.current.as_ref() == Some(output)
    }

    /// `setNextCurrentRecipe`: the first planned output after the running one that the slots can make, else the first planned one they can make, else none.
    pub fn set_next(&mut self, slots: &Inventory) {
        let start = self
            .current
            .as_ref()
            .and_then(|c| self.planned.iter().position(|o| o == c))
            .map_or(0, |p| p + 1);
        self.current = self.planned[start..]
            .iter()
            .chain(self.planned.iter())
            .find(|o| can_make(slots, o))
            .cloned();
    }

    /// Whether the table takes laser power now: a craft runs and the store is short of its cost (`hasCurrentWork`, `needs` the required energy).
    pub fn needs_laser(&self) -> bool {
        self.current
            .as_ref()
            .and_then(shape)
            .is_some_and(|s| self.ledger.stored < s.mj)
    }

    /// `receiveLaserEnergy`.
    pub fn receive_laser(&mut self, mj: f32) {
        self.ledger.receive(mj);
    }

    /// The bar's length (`getCompletionRatio`): `width` when the store covers the craft, else the share of it.
    pub fn completion(&self, width: f32) -> f32 {
        match self.current.as_ref().and_then(shape).map(|s| s.mj) {
            None => 0.0,
            Some(mj) if self.ledger.stored >= mj => width,
            Some(mj) => self.ledger.stored / mj * width,
        }
    }

    /// One tick (`g`). The ring moves on; a running output the slots no longer make is swapped for the next one they make. When the store covers the running output's cost, the whole store is spent (the original zeroes it, so the surplus is lost), and the craft comes back for the glue. The next output is chosen from the slots as they are after the takes.
    pub fn tick(&mut self, slots: &Inventory) -> Option<Craft> {
        self.ledger.advance();
        if self.current.as_ref().is_some_and(|c| !can_make(slots, c)) {
            self.set_next(slots);
        }
        let output = self.current.clone()?;
        let done = shape(&output)?;
        if self.ledger.stored < done.mj {
            return None;
        }
        self.ledger.stored = 0.0;
        let takes = take_list(slots, &done);
        let product = done.product();
        let mut after = slots.clone();
        for &(i, n) in &takes {
            if let Some(Some(stack)) = after.slots.get_mut(i) {
                stack.count = stack.count.saturating_sub(n);
            }
        }
        self.set_next(&after);
        Some(Craft { takes, product })
    }
}

/// The advanced workbench's energy (`TileAssemblyAdvancedWorkbench`). The glue matches the grid and says whether it can craft.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Workbench {
    pub ledger: Ledger,
}

impl Workbench {
    /// Whether the workbench takes laser power now: a craft matches and the store is short of `CRAFT_MJ` (`hasCurrentWork`, `getRequiredEnergy`).
    pub fn needs_laser(&self, can_craft: bool) -> bool {
        can_craft && self.ledger.stored < CRAFT_MJ
    }

    /// `receiveLaserEnergy`.
    pub fn receive_laser(&mut self, mj: f32) {
        self.ledger.receive(mj);
    }

    /// One tick (`g`). The ring moves on. Returns true when the glue should craft now: the grid matches and the store covers `CRAFT_MJ`, which is then spent. One craft per tick, where the original may loop more than once.
    pub fn tick(&mut self, can_craft: bool) -> bool {
        self.ledger.advance();
        if can_craft && self.ledger.stored >= CRAFT_MJ {
            self.ledger.stored -= CRAFT_MJ;
            true
        } else {
            false
        }
    }
}
