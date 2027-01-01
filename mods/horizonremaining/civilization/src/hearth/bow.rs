//! Bow drill. Only the tinder and its absolute expiry survive a cancelled use.
use super::*;
use std::sync::Mutex;

pub const BOARD: &str = "civilization:fireboard";
pub(super) const BOW: &str = "civilization:fire_bow";
pub(super) const TICKS: i32 = 15 * 20;
const COST: i32 = 8;
const DURABILITY: i32 = COST * 4;
const ASH_LAYER: i32 = 3;
pub const PULLING: &str = "civilization:item/fire_bow_pulling";
static MODEL: Mutex<Option<ModelRef>> = Mutex::new(None);
pub fn resolve_model(h: &dyn ClientHost) {
    let model = h
        .render_assets()
        .model(&Identifier::parse(PULLING).unwrap())
        .ok();
    *MODEL.lock().unwrap() = model;
}

pub fn items(e: &mut ItemsEvent) {
    let mut bow = Item::new(BOW, "minecraft:stick");
    bow.max_stack_size = Some(1);
    bow.components.extend([
        ("minecraft:cooking_fuel".into(), None),
        ("minecraft:max_damage".into(), Some(Tag::Int(DURABILITY))),
        ("minecraft:damage".into(), Some(Tag::Int(0))),
    ]);
    e.items.push(bow);
}

pub fn blocks(e: &mut BlocksEvent) {
    let mut b = Block::new(BOARD, "minecraft:moss_carpet").with_item(false);
    b.properties = BlockProperties {
        hardness: Some(0.35),
        occludes: Some(false),
        replaceable: Some(false),
        push_reaction: Some(PushReaction::Popped),
        ..Default::default()
    };
    let shape = BlockShapes {
        properties: vec![],
        values: Default::default(),
        default: Some(vec![[0.0625, 0., 0.25, 0.9375, 0.1875, 0.75]]),
    };
    b.shapes = Some(shape.clone());
    b.collision_shapes = Some(shape);
    e.blocks.push(b);
}

struct Bow;
#[mod_api::horizon_part]
impl ItemPart for Bow {
    fn use_duration(&self, _: &dyn Host, e: &mut UseDurationEvent) {
        // Release explicitly at the last paid tick, before vanilla finishes use.
        e.duration = TICKS + 2;
    }
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.item_key(BOW);
    r.item_part(key, Bow);
    let be = r.block_entity_type(BOARD).blocks(&[BOARD]).build();
    let _ = r.block_entity_part(&be, BoardPart);
}

#[derive(Default)]
struct Board {
    layer: i32,
    end: i64,
    dimension: String,
}
impl Board {
    fn read(nbt: &Compound) -> Self {
        let mut b = Self::default();
        for (k, v) in nbt {
            match (k.to_string_lossy().as_str(), v) {
                ("layer", Tag::Int(i)) => b.layer = *i,
                ("end", Tag::Long(t)) => b.end = *t,
                ("dimension", Tag::String(s)) => b.dimension = s.to_string_lossy(),
                _ => {}
            }
        }
        b
    }
    fn save(&self) -> Compound {
        let mut nbt = Compound::default();
        nbt.insert("layer".into(), Tag::Int(self.layer));
        nbt.insert("end".into(), Tag::Long(self.end));
        nbt.insert(
            "dimension".into(),
            Tag::String(self.dimension.as_str().into()),
        );
        nbt
    }
    fn expire(&mut self, now: i64) {
        if self.end > 0 && self.end <= now {
            self.layer = ASH_LAYER;
            self.end = 0;
        }
    }
    fn content(&self, k: &Keys) -> Option<ItemStack> {
        let key = match self.layer {
            1 | 2 => k.tinder[(self.layer - 1) as usize],
            ASH_LAYER => k.ash,
            _ => return None,
        };
        let stack = ItemStack::of(key);
        if self.end > 0 {
            ember::lit_stack(&stack, self.end)
        } else {
            Some(stack)
        }
    }
}

struct BoardPart;
#[mod_api::horizon_part]
impl BlockPart for BoardPart {}
#[mod_api::horizon_part]
impl BlockEntityPart for BoardPart {
    fn block_entity(&self, _: LevelSide, e: &mut BlockEntityEvent) -> Option<Compound> {
        (e.block == BOARD).then(|| Board::default().save())
    }
    fn block_entity_update_tag(&self, e: &mut BlockEntityUpdateTagEvent) -> Option<Compound> {
        Some(e.entity.nbt.clone())
    }
    fn block_entity_ticks(&self, _: &dyn Host, e: &mut BlockEntityTicksEvent) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, h: &mut dyn ServerHost, e: &mut BlockEntityTickEvent) {
        let mut b = Board::read(&e.entity.nbt);
        if b.end > 0
            && let Some(l) = h.level(&b.dimension)
            && let Some(now) = l.game_time(h)
        {
            b.expire(now);
            if b.end == 0 {
                e.entity.nbt = b.save();
                return;
            }
            if now % 5 == 0 {
                smoke(h, l, e.pos);
            }
        }
        *e.reply = BlockEntityTickReply::Unchanged;
    }
    fn pre_remove_side_effects(
        &self,
        _: &mut dyn LevelRandomHost,
        e: &mut PreRemoveSideEffectsEvent,
    ) {
        if let Some(k) = KEYS.get() {
            e.drops.push(ItemStack::of(k.board));
            if let Some(stack) = Board::read(&e.entity.nbt).content(k) {
                e.drops.push(stack);
            }
        }
    }
    fn block_entity_submit(&self, _: &dyn ClientHost, e: &mut BlockEntitySubmitEvent) {
        let Some(k) = KEYS.get() else { return };
        let b = Board::read(&e.entity.nbt);
        let Some(stack) = b.content(k) else { return };
        let d = &mut *e.draw;
        let loose = matches!(b.layer, 1 | 2);
        draw_layer(d, &stack, loose);
        // Covered boards must stay live so the next stroke can start without
        // rewriting the block entity or persisting an animation across saves.
        if b.end > 0 || b.layer == ASH_LAYER {
            d.keep();
        } else if let Some((pull, left, yaw)) = strike::drilling(e.pos) {
            let side = if left { -1. } else { 1. };
            let travel = strike::TRAVEL * pull;
            let radius = 0.064;
            // Local X follows the player's heading. Local Y points to the
            // pulling hand. The cord stays tangent to the shaft for the full stroke.
            if let Some(model) = *MODEL.lock().unwrap() {
                d.push();
                d.translate([0.5, strike::STRING_HEIGHT, 0.5]);
                d.rotate_about([0., 1., 0.], -90. - yaw, [0.; 3]);
                d.rotate_about([1., 0., 0.], 90. * side, [0.; 3]);
                d.translate([travel - 0.5, radius - 6.215 / 16., -0.5]);
                let _ = d.model(model, 0xffffffff);
                d.pop();
            }
            d.push();
            d.rotate_about(
                [0., 1., 0.],
                side * (travel / radius).to_degrees(),
                [0.5, 0., 0.5],
            );
            d.push();
            d.translate([0.5 - radius, strike::STRING_HEIGHT - 0.024, 0.5 - radius]);
            d.scale([2. * radius, 0.048, 2. * radius]);
            d.block(k.winding, &[]);
            d.pop();
            d.translate([0.45, 0.135, 0.45]);
            d.scale([0.1, 0.69, 0.1]);
            d.block(k.shaft, &[]);
            d.pop();
        }
    }
}

pub(crate) fn draw_layer(d: &mut dyn BlockEntityDrawContext, stack: &ItemStack, loose: bool) {
    for i in 0..if loose { 3 } else { 1 } {
        d.push();
        d.translate([0.5, if loose { 0.245 } else { 0.19 }, 0.5]);
        d.rotate_about([0., 1., 0.], 12. + 60. * i as f32, [0.; 3]);
        if loose {
            d.rotate_about([1., 0., 0.], 62., [0.; 3]);
        }
        d.scale([0.55, 0.38, 0.55]);
        d.item(stack, ItemDisplayContext::None, None, 0);
        d.pop();
    }
}

pub(crate) fn smoke_period(progress: f32) -> Option<u64> {
    (progress > 100. / TICKS as f32).then_some(if progress > 220. / TICKS as f32 {
        4
    } else {
        12
    })
}

fn smoke(h: &mut dyn ServerHost, l: LevelRef, [x, y, z]: [i32; 3]) {
    if let Some(k) = KEYS.get() {
        let _ = l.send_particles(
            h,
            &ParticleOptions::simple(k.drill_smoke),
            None,
            [x as f64 + 0.5, y as f64 + 0.32, z as f64 + 0.5],
            [0.05, 0.02, 0.05],
            0.01,
            1,
        );
    }
}

struct Session {
    player: u128,
    dimension: String,
    pos: [i32; 3],
    layer: i32,
    age: i32,
    slot: usize,
}
static ACTIVE: Mutex<Vec<Session>> = Mutex::new(Vec::new());
pub fn reset() {
    ACTIVE.lock().unwrap().clear();
}

pub fn click(h: &mut dyn ServerHost, e: &RightClickBlockEvent) -> Option<()> {
    if e.click.hand != Hand::Main {
        return None;
    }
    let p = h.player(e.click.player)?;
    let l = p.level(h)?;
    let pos = e.click.pos;
    let [x, y, z] = pos;
    let id = e.click.stack.map(|s| s.item().id(h)).unwrap_or_default();
    let on_board = l.block_state(h, pos)?.block().id(h) == BOARD;
    if !on_board && id != BOARD {
        return None;
    }
    if p.is_spectator(h)? || !p.may_interact(h, pos)? {
        return Some(());
    }
    let living = LivingRef::new(p.entity());
    let creative = p.is_creative(h)?;
    let dimension = p.dimension(h)?.to_string();
    if !on_board {
        let at = [x, y + 1, z];
        if e.click.hit.face != [0, 1, 0]
            || !p.may_interact(h, at)?
            || !l.block_face_sturdy(h, pos, BlockFace::Up, SupportType::Full)?
            || l.block_state(h, at)?.block().id(h) != "minecraft:air"
        {
            return Some(());
        }
        let state = h.block_state_id(BOARD)?;
        if l.set_block(h, at, state, BlockUpdateFlags::CLIENTS) == Ok(true) && !creative {
            let _ = living.set_hand_item(h, Hand::Main, e.click.stack?.clone().shrink(1));
        }
        return Some(());
    }
    let be = h.block_entity(l, pos)?;
    let mut b = Board::read(&be.data(h)?);
    let now = l.game_time(h)?;
    b.expire(now);
    if ACTIVE
        .lock()
        .unwrap()
        .iter()
        .any(|a| a.dimension == dimension && a.pos == pos)
    {
        return Some(());
    }
    let msg = match id.as_str() {
        FLUFF | NEST if e.click.stack.and_then(ember::deadline).is_some() => return Some(()),
        FLUFF | NEST if b.layer == 0 => {
            b.layer = if id == NEST { 1 } else { 2 };
            b.dimension = dimension;
            if be.replace_data(h, b.save()).ok()? && !creative {
                let _ = living.set_hand_item(h, Hand::Main, e.click.stack?.clone().shrink(1));
            }
            Text::translate("action.civilization.board.drill", vec![number(TICKS / 20)])
        }
        "" => {
            if let Some(stack) = b.content(KEYS.get()?) {
                if be.replace_data(h, Board::default().save()).ok()? {
                    let _ = living.set_hand_item(h, Hand::Main, Some(stack));
                    if b.end > 0 {
                        let _ = p.action_bar(h, ember::countdown(b.end, now));
                    }
                }
            } else if p.entity().is_shift_key_down(h)? {
                l.remove_block(h, pos, false);
            } else {
                let _ = p.action_bar(h, tr("action.civilization.board.hint"));
            }
            return Some(());
        }
        BOW if b.end > 0 || b.layer == ASH_LAYER => tr("action.civilization.board.collect"),
        BOW if b.layer != 0 => {
            if !creative && p.food(h)?.level < COST {
                Text::translate("action.civilization.board.hunger", vec![number(COST)])
            } else if !creative && e.click.stack?.damage() > (DURABILITY - COST) as u32 {
                tr("action.civilization.board.worn")
            } else if ember::wet(h, p, l) || climate(h, l, pos).1 == 0 {
                tr("action.civilization.board.wet")
            } else {
                let player = p.uuid();
                if ACTIVE.lock().unwrap().iter().any(|a| a.player == player) {
                    return Some(());
                }
                let slot = p.selected_slot(h)?;
                if !crate::stance::Task::Drill.start(h, p, pos) {
                    return Some(());
                }
                if living.start_using_item(h, Hand::Main) {
                    ACTIVE.lock().unwrap().push(Session {
                        player,
                        dimension,
                        pos,
                        layer: b.layer,
                        age: 0,
                        slot,
                    });
                    strike::animate(h, p, TICKS, pos);
                }
                return Some(());
            }
        }
        _ if b.layer == 0 => tr("action.civilization.board.tinder"),
        _ => tr("action.civilization.board.remove"),
    };
    let _ = p.action_bar(h, msg);
    Some(())
}

fn spent(age: i32) -> i32 {
    age * COST / TICKS
}

impl Session {
    fn advance(&mut self, h: &mut dyn ServerHost, p: PlayerRef) -> Option<bool> {
        let l = p.level(h)?;
        let living = LivingRef::new(p.entity());
        let [x, y, z] = self.pos;
        let feet = p.entity().position(h)?;
        if p.dimension(h)?.to_string() != self.dimension
            || p.is_spectator(h)?
            || !p.entity().is_alive(h)?
            || !p.may_interact(h, self.pos)?
            || !crate::stance::Task::Drill.close(feet, self.pos)
            || p.selected_slot(h)? != self.slot
            || living.used_item_hand(h)? != Hand::Main
            || living.item_use_remaining(h)? <= 0
            || living.hand_item(h, Hand::Main)?.item().id(h) != BOW
            || l.block_state(h, self.pos)?.block().id(h) != BOARD
            || ember::wet(h, p, l)
            || crate::paleo::raining(h, l, [x, y + 1, z])?
        {
            return None;
        }
        let be = h.block_entity(l, self.pos)?;
        let mut board = Board::read(&be.data(h)?);
        if board.layer != self.layer || board.end != 0 {
            return None;
        }
        self.age += 1;
        if spent(self.age) > spent(self.age - 1) && !p.is_creative(h)? {
            let food = p.food(h)?;
            if food.level < 1 || !p.set_food_level(h, food.level - 1) {
                return None;
            }
            if food.saturation > (food.level - 1) as f32 {
                p.set_saturation(h, (food.level - 1) as f32);
            }
            let _ = living.hurt_and_break(h, EquipmentSlot::MainHand, 1);
        }
        if self.age % 10 == 0 {
            let _ = l.play_sound(
                h,
                "minecraft:block.wood.hit",
                [x as f64 + 0.5, y as f64 + 0.2, z as f64 + 0.5],
                SoundSource::Blocks,
                0.35,
                0.85 + self.age as f32 / 600.,
            );
        }
        if smoke_period(self.age as f32 / TICKS as f32)
            .is_some_and(|period| (self.age as u64).is_multiple_of(period))
        {
            smoke(h, l, self.pos);
        }
        if self.age == TICKS {
            board.end = l.game_time(h)? + ember::SHORT_TICKS;
            if !be.replace_data(h, board.save()).ok()? {
                return None;
            }
            crate::journal::practice(h, p, "drill");
            let _ = p.action_bar(
                h,
                Text::translate(
                    "action.civilization.board.lit",
                    vec![number(ember::SHORT_TICKS / 20)],
                ),
            );
            return Some(false);
        }
        Some(true)
    }
}
pub fn tick(h: &mut dyn ServerHost) {
    let mut sessions = std::mem::take(&mut *ACTIVE.lock().unwrap());
    sessions.retain_mut(|a| {
        let Some(p) = h.player(a.player) else {
            return false;
        };
        if a.advance(h, p) == Some(true) {
            return true;
        }
        let living = LivingRef::new(p.entity());
        if living.used_item_hand(h) == Some(Hand::Main)
            && living
                .hand_item(h, Hand::Main)
                .is_some_and(|s| s.item().id(h) == BOW)
        {
            living.release_using_item(h);
        }
        strike::animate(h, p, 0, a.pos);
        false
    });
    ACTIVE.lock().unwrap().extend(sessions);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_are_incremental_and_the_last_point_is_due_on_completion() {
        let charges: Vec<_> = (1..=TICKS).filter(|t| spent(*t) > spent(t - 1)).collect();
        assert_eq!(charges, [38, 75, 113, 150, 188, 225, 263, 300]);
        assert_eq!(spent(TICKS), 8);
        assert_eq!(spent(TICKS) * 4, DURABILITY);
        assert_eq!(spent(90) + spent(TICKS), 10);
    }

    #[test]
    fn deadline_survives_reload_and_turns_both_tinders_into_ash() {
        for layer in [1, 2] {
            let b = Board {
                layer,
                dimension: "minecraft:overworld".into(),
                end: 43 + ember::SHORT_TICKS,
            };
            let mut restored = Board::read(&b.save());
            assert_eq!(restored.dimension, b.dimension);
            restored.expire(242);
            assert_eq!((restored.layer, restored.end), (layer, 243));
            restored.expire(243);
            assert_eq!((restored.layer, restored.end), (ASH_LAYER, 0));
            restored.expire(999);
            assert_eq!(restored.layer, ASH_LAYER);
        }
    }
}
