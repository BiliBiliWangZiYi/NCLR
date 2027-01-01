//! `mixin/MinecraftMixin.onUpdateTargetedEntityComplete`: what happens each time `Minecraft.pick`
//! returns. The game is behind [`Client`] so the rules can be tested alone.
//!
//! Two lookups of the Java class never succeed on 26.3, so their branches are not here:
//! `getBlockActivateMethodName` (no public `Block` method takes those six parameters; `useItemOn`
//! takes seven and is protected) and `doesItemHaveOverriddenUseMethod` (no item declares a five
//! parameter `use`). Its mouse movement test never passes either: `currentMouseRatio` stays null.

/// A `BlockHitResult` of type BLOCK.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub pos: [i32; 3],
    /// `getDirection` as its normal.
    pub face: [i32; 3],
    pub point: [f64; 3],
    pub inside: bool,
}

/// What `isItemAllowed` and the block checks ask about a held stack.
#[derive(Clone, Copy, Debug, Default)]
pub struct Item {
    /// `instanceof BlockItem`
    pub block_item: bool,
    /// `has(DataComponents.BLOCK_TRANSFORMER)` or `instanceof FlintAndSteelItem`
    pub tool: bool,
    pub bucket: bool,
    pub armor_stand: bool,
    pub item_frame: bool,
    pub spawn_egg: bool,
    /// `instanceof ScaffoldingBlockItem`
    pub scaffolding: bool,
    /// `has(DataComponents.COMPOSTABLE)`
    pub compostable: bool,
    /// `instanceof BoneMealItem`
    pub bone_meal: bool,
}

/// What the checks ask about the block that is looked at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Target {
    pub base_entity_block: bool,
    pub bed: bool,
    pub scaffolding: bool,
    pub composter: bool,
    pub bonemealable: bool,
}

/// The item groups the settings turn on.
#[derive(Clone, Copy, Debug)]
pub struct Allowed {
    pub tools: bool,
    pub bucket: bool,
    pub armor_stand: bool,
    pub item_frame: bool,
    pub spawn_eggs: bool,
}

impl Allowed {
    fn item(self, item: &Item) -> bool {
        item.block_item
            || self.tools && item.tool
            || self.bucket && item.bucket
            || self.armor_stand && item.armor_stand
            || self.item_frame && item.item_frame
            || self.spawn_eggs && item.spawn_egg
    }
}

/// The parts of `Minecraft` the mixin reads and calls.
pub trait Client {
    /// `hitResult` when it is a block.
    fn block_hit(&mut self) -> Option<Hit>;
    /// `options.keyUse.clickCount > 0`
    fn use_pressed(&self) -> bool;
    /// `options.keyUse.consumeClick()`
    fn consume_use_click(&mut self) -> bool;
    /// `options.keyUse.isDown()`
    fn use_down(&self) -> bool;
    fn using_item(&self) -> bool;
    /// The stack in the main or the off hand, `None` when empty.
    fn item(&self, off_hand: bool) -> Option<Item>;
    fn target(&self, pos: [i32; 3]) -> Target;
    /// `BlockState.getBlock()`, as something to compare.
    fn block_at(&self, pos: [i32; 3]) -> String;
    /// `new BlockPlaceContext(...).getClickedPos()`
    fn clicked_pos(&mut self, hit: &Hit, off_hand: bool) -> [i32; 3];
    fn position(&self) -> [f64; 3];
    /// `rightClickDelay`
    fn cooldown(&self) -> u32;
    /// `startUseItem()`, with `hitResult` set to `at` for the call.
    fn start_use_item(&mut self, at: Option<Hit>);
}

/// The mixin's fields.
#[derive(Debug)]
pub struct State {
    last_seen: Option<[i32; 3]>,
    last_placed: Option<[i32; 3]>,
    last_player: Option<[f64; 3]>,
    waiting_on_cooldown: bool,
    backfill: Vec<Hit>,
}

impl Default for State {
    fn default() -> Self {
        State { last_seen: None, last_placed: None, last_player: None, waiting_on_cooldown: true, backfill: Vec::new() }
    }
}

impl State {
    pub const fn new() -> Self {
        State { last_seen: None, last_placed: None, last_player: None, waiting_on_cooldown: true, backfill: Vec::new() }
    }

    fn reset(&mut self) {
        *self = State::new();
    }

    /// `disabled` sets `AccurateBlockPlacementMod.disableNormalItemUse`.
    pub fn pick(&mut self, client: &mut dyn Client, enabled: bool, allowed: Allowed, disabled: &dyn Fn(bool)) {
        if !enabled {
            disabled(false);
            self.reset();
            return;
        }
        // will be set to true only if needed
        disabled(false);
        let fresh_press = client.use_pressed();
        // getItemInUse: the first hand holding an allowed item.
        let Some((off_hand, item)) = [false, true]
            .into_iter()
            .find_map(|off| client.item(off).filter(|i| allowed.item(i)).map(|i| (off, i)))
        else {
            return;
        };
        if fresh_press {
            self.reset();
        }
        if client.using_item() {
            return;
        }
        let Some(hit) = client.block_hit() else { return };
        let target = client.target(hit.pos);
        // a storage container or bed while blocks are being placed
        if (target.base_entity_block || target.bed) && !fresh_press && client.use_down() {
            return;
        }
        if item.scaffolding && target.scaffolding {
            return;
        }
        if target.composter && item.compostable {
            return;
        }
        if client.item(false).is_some_and(|i| i.bone_meal) && target.bonemealable {
            return;
        }
        if !(fresh_press || client.use_down()) {
            return;
        }
        disabled(true);
        let clicked = client.clicked_pos(&hit, off_hand);
        // remember what was there before
        let old_block = client.block_at(clicked);

        let fresh_target = (self.last_seen != Some(hit.pos) && self.last_placed != Some(hit.pos))
            || match (self.last_placed, self.last_player) {
                (Some(placed), Some(last_player)) if placed == hit.pos => {
                    let axis = axis(hit.face);
                    let here = client.position()[axis];
                    let before = last_player[axis];
                    // getting the correct side pos of a west or north face
                    let block = f64::from(placed[axis]) + if matches!(hit.face, [-1, 0, 0] | [0, 0, -1]) { 1.0 } else { 0.0 };
                    (before - here).abs() >= 0.99 && (before - block).abs() < (here - block).abs()
                }
                _ => false,
            };
        let on_cooldown = self.waiting_on_cooldown && client.cooldown() > 0;

        if fresh_press || (fresh_target && !on_cooldown) {
            // update if we are repeating
            if self.waiting_on_cooldown && !fresh_press {
                self.waiting_on_cooldown = false;
                // try to place the backlog
                for previous in std::mem::take(&mut self.backfill) {
                    client.start_use_item(Some(previous));
                }
            }
            let mut run_once = !fresh_press;
            while run_once || client.consume_use_click() {
                client.start_use_item(None);
                if old_block != client.block_at(clicked) {
                    self.last_placed = Some(clicked);
                    let position = client.position();
                    self.last_player = Some(match self.last_player {
                        None => position,
                        // prevent slow rounding error from eventually moving the player out of range
                        Some(last) => {
                            let axis = axis(hit.face);
                            let mut next = position;
                            next[axis] = last[axis] + f64::from(hit.face[axis]);
                            next
                        }
                    });
                }
                run_once = false;
            }
        } else if fresh_target {
            self.backfill.push(hit);
        }
        self.last_seen = Some(hit.pos);
    }
}

fn axis(face: [i32; 3]) -> usize {
    face.iter().position(|v| *v != 0).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::HashMap;

    const ALL: Allowed = Allowed { tools: true, bucket: true, armor_stand: true, item_frame: true, spawn_eggs: true };

    /// A floor being bridged eastwards: each use fills the block beside the clicked one.
    #[derive(Default)]
    struct World {
        hit: Option<Hit>,
        presses: u32,
        down: bool,
        cooldown: u32,
        position: [f64; 3],
        item: Option<Item>,
        target: Target,
        placed: HashMap<[i32; 3], u32>,
        uses: Vec<Option<[i32; 3]>>,
    }

    impl Client for World {
        fn block_hit(&mut self) -> Option<Hit> {
            self.hit
        }
        fn use_pressed(&self) -> bool {
            self.presses > 0
        }
        fn consume_use_click(&mut self) -> bool {
            let any = self.presses > 0;
            self.presses = self.presses.saturating_sub(1);
            any
        }
        fn use_down(&self) -> bool {
            self.down
        }
        fn using_item(&self) -> bool {
            false
        }
        fn item(&self, off_hand: bool) -> Option<Item> {
            self.item.filter(|_| !off_hand)
        }
        fn target(&self, _: [i32; 3]) -> Target {
            self.target
        }
        fn block_at(&self, pos: [i32; 3]) -> String {
            if self.placed.contains_key(&pos) { "stone".into() } else { "air".into() }
        }
        fn clicked_pos(&mut self, hit: &Hit, _: bool) -> [i32; 3] {
            [hit.pos[0] + hit.face[0], hit.pos[1] + hit.face[1], hit.pos[2] + hit.face[2]]
        }
        fn position(&self) -> [f64; 3] {
            self.position
        }
        fn cooldown(&self) -> u32 {
            self.cooldown
        }
        fn start_use_item(&mut self, at: Option<Hit>) {
            self.uses.push(at.map(|h| h.pos));
            let hit = at.or(self.hit).unwrap();
            let pos = self.clicked_pos(&hit, false);
            self.placed.insert(pos, 1);
            self.cooldown = 4;
        }
    }

    fn block() -> Item {
        Item { block_item: true, ..Item::default() }
    }

    fn east(x: i32) -> Option<Hit> {
        Some(Hit { pos: [x, 0, 0], face: [1, 0, 0], point: [f64::from(x) + 1.0, 0.5, 0.5], inside: false })
    }

    fn run(state: &mut State, world: &mut World) -> bool {
        let disabled = Cell::new(false);
        state.pick(world, true, ALL, &|v| disabled.set(v));
        disabled.get()
    }

    #[test]
    fn a_press_places_once_and_takes_vanillas_use_away() {
        let (mut s, mut w) = (State::new(), World { hit: east(0), presses: 1, down: true, item: Some(block()), ..World::default() });
        assert!(run(&mut s, &mut w));
        assert_eq!((w.uses.len(), w.presses), (1, 0));
        // looking at the same block again places nothing
        assert!(run(&mut s, &mut w));
        assert_eq!(w.uses.len(), 1);
    }

    #[test]
    fn held_waits_for_the_first_delay_then_fills_the_backlog() {
        let (mut s, mut w) = (State::new(), World { hit: east(0), presses: 1, down: true, item: Some(block()), ..World::default() });
        run(&mut s, &mut w);
        // a new block while the delay runs is remembered
        w.hit = east(5);
        run(&mut s, &mut w);
        assert_eq!(w.uses.len(), 1);
        w.cooldown = 0;
        w.hit = east(9);
        run(&mut s, &mut w);
        assert_eq!(w.uses, vec![None, Some([5, 0, 0]), None]);
        // and from then on there is no delay between blocks
        w.hit = east(12);
        run(&mut s, &mut w);
        assert_eq!(w.uses.len(), 4);
    }

    #[test]
    fn placing_toward_yourself_continues_after_a_step_back() {
        let (mut s, mut w) = (State::new(), World { hit: east(0), presses: 1, down: true, item: Some(block()), position: [1.3, 1.0, 0.5], ..World::default() });
        run(&mut s, &mut w);
        w.cooldown = 0;
        // the crosshair rests on the block just placed: nothing until a whole block is walked
        w.hit = east(1);
        run(&mut s, &mut w);
        assert_eq!(w.uses.len(), 1);
        w.position[0] = 2.0;
        run(&mut s, &mut w);
        assert_eq!(w.uses.len(), 1);
        w.position[0] = 2.4;
        run(&mut s, &mut w);
        assert_eq!(w.uses.len(), 2);
    }

    #[test]
    fn leaves_vanilla_alone() {
        let mut s = State::new();
        // nothing allowed in hand
        let mut w = World { hit: east(0), presses: 1, down: true, ..World::default() };
        assert!(!run(&mut s, &mut w));
        // a chest under the crosshair while the button is held
        w.item = Some(block());
        w.presses = 0;
        w.target.base_entity_block = true;
        assert!(!run(&mut s, &mut w));
        // disabled
        w.target = Target::default();
        s.pick(&mut w, false, ALL, &|v| assert!(!v));
        assert!(w.uses.is_empty());
        // tools off
        w.item = Some(Item { tool: true, ..Item::default() });
        s.pick(&mut w, true, Allowed { tools: false, ..ALL }, &|v| assert!(!v));
        assert!(w.uses.is_empty());
    }

    #[test]
    fn composters_scaffolding_and_bone_meal_keep_vanilla() {
        let cases = [
            (Item { compostable: true, ..block() }, Target { composter: true, ..Target::default() }),
            (Item { scaffolding: true, ..block() }, Target { scaffolding: true, ..Target::default() }),
            (Item { bone_meal: true, ..block() }, Target { bonemealable: true, ..Target::default() }),
        ];
        for (item, target) in cases {
            let mut w = World { hit: east(0), presses: 1, down: true, item: Some(item), target, ..World::default() };
            assert!(!run(&mut State::new(), &mut w));
            assert!(w.uses.is_empty() && w.presses == 1);
        }
    }
}
