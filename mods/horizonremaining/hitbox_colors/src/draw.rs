//! One world view's hitboxes, drawn in the mod's colours in place of the game's.
use crate::config::Config;
use crate::look::{self, Kind, Look, Reach, Segment};
use mod_api::{
    ClientHost, CrosshairTarget, DebugEntityHitbox, DebugRendererViewEvent, DrawError, EntityRef,
    EntityTypeKey, MobCategory, WorldDepth, WorldLine,
};

/// The most lines one entity takes: its box, seat, eye line and arrow.
const MOST_LINES: usize = 12 + 12 + 12 + 5;
/// How much further than the reach the drawn (interpolated) box may be for the entity's current
/// one to be worth reading.
const REACH_MARGIN: f64 = 8.0;

/// What is kept from one frame to the next.
#[derive(Default)]
pub struct Drawer {
    /// The entity types of living entities seen so far.
    kinds: Vec<(EntityTypeKey, Option<Kind>)>,
    /// This view's boxes, by distance from the camera: squared distance, entity, kind, look.
    boxes: Vec<(f64, usize, Option<Kind>, Look)>,
    lines: Vec<WorldLine>,
}

/// What the local player can hit.
struct Player {
    entity: EntityRef,
    /// The entity ridden and the one the view follows: never in reach.
    vehicle: Option<EntityRef>,
    camera: Option<EntityRef>,
    eye: [f64; 3],
    reach: f64,
    aimed: Option<EntityRef>,
}

impl Player {
    fn read(host: &dyn ClientHost) -> Option<Self> {
        let entity = host.local_player()?.entity();
        Some(Self {
            entity,
            vehicle: entity.vehicle(host),
            camera: host.camera_entity(),
            eye: entity.eye_position(host)?,
            reach: host.living(entity)?.attribute_value(host, "minecraft:entity_interaction_range")?,
            aimed: match host.crosshair_target() {
                Some(CrosshairTarget::Entity { entity, .. }) => Some(entity),
                _ => None,
            },
        })
    }

    fn reach(&self, host: &dyn ClientHost, hitbox: &DebugEntityHitbox) -> Reach {
        let Some(entity) = hitbox.entity else {
            return Reach::Out;
        };
        if [Some(self.entity), self.vehicle, self.camera].contains(&Some(entity))
            || look::box_distance(self.eye, hitbox.bounds) > self.reach + REACH_MARGIN
        {
            return Reach::Out;
        }
        // The box the game checks, not the one interpolated for this frame.
        entity.bounding_box(host).map_or(Reach::Out, |bounds| {
            look::reach(look::box_distance(self.eye, bounds), self.reach, self.aimed == Some(entity))
        })
    }
}

impl Drawer {
    /// Draws the view's hitboxes and drops the game's own. Leaves the game's when there is no room
    /// for a single box or another mod draws them already.
    pub fn draw(&mut self, host: &dyn ClientHost, event: &mut DebugRendererViewEvent<'_>, cfg: &Config, time: f64) {
        let usage = event.draw.usage();
        let room = usage.line_capacity.saturating_sub(usage.lines) as usize;
        if event.control.builtin_cancelled() || room < 12 {
            return;
        }
        event.control.cancel_builtin();
        let player = cfg.reach_colors.then(|| Player::read(host)).flatten();
        self.boxes.clear();
        for (i, hitbox) in event.entities.iter().enumerate() {
            let kind = self.kind(host, hitbox);
            if !look::shown(cfg, kind) {
                continue;
            }
            let reach = match &player {
                Some(player) if look::reach_applies(cfg, kind) => player.reach(host, hitbox),
                _ => Reach::Out,
            };
            let away = look::box_distance(event.view.camera, hitbox.bounds).powi(2);
            self.boxes.push((away, i, kind, look::look(cfg, kind, reach, time)));
        }
        if self.boxes.len() * MOST_LINES <= room {
            // Far to near, so a near box is drawn over those behind it.
            self.boxes.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
            self.submit(host, event, true, true);
        } else {
            // A view holds a fixed number of lines: the nearest boxes first, then their details.
            self.boxes.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            self.submit(host, event, true, false);
            self.submit(host, event, false, true);
        }
    }

    /// Submits each box's outline, its details (seat, eye line and arrow) or both, in order, until
    /// the view is full.
    fn submit(&mut self, host: &dyn ClientHost, event: &mut DebugRendererViewEvent<'_>, outline: bool, details: bool) {
        for &(_, i, kind, look) in &self.boxes {
            let hitbox = &event.entities[i];
            self.lines.clear();
            let mut add = |segments: &[Segment], color| {
                self.lines.extend(
                    segments.iter().map(|&[from, to]| WorldLine::new(from, to, color, look.width, WorldDepth::Tested)),
                );
            };
            if outline {
                add(&look::edges(hitbox.bounds), look.outline);
            }
            if details {
                if let Some(seat) = seat(host, event.entities, hitbox, kind) {
                    add(&seat, look.seat);
                }
                if let Some(color) = look.eye.filter(|_| hitbox.living) {
                    add(&look::eye_line(hitbox.bounds, hitbox.eye_height), color);
                }
                if let (Some(color), Some(eye), Some(facing)) = (look.arrow, hitbox.eye, hitbox.look) {
                    add(&look::arrow(eye, facing), color);
                }
            }
            if event.draw.lines(&self.lines) == Err(DrawError::CapacityExceeded) {
                return;
            }
        }
    }

    /// What `hitbox` belongs to, or `None` for anything but a mob or player.
    fn kind(&mut self, host: &dyn ClientHost, hitbox: &DebugEntityHitbox) -> Option<Kind> {
        if hitbox.part_of.is_some() {
            return Some(Kind::DragonPart);
        }
        let key = hitbox.kind.filter(|_| hitbox.living)?;
        if let Some((_, kind)) = self.kinds.iter().find(|(k, _)| *k == key) {
            return *kind;
        }
        let kind = match key.id(host).as_str() {
            "minecraft:player" => Some(Kind::Player),
            "minecraft:armor_stand" => None,
            _ if key.category(host) == Some(MobCategory::Monster) => Some(Kind::Hostile),
            _ => Some(Kind::Mob),
        };
        self.kinds.push((key, kind));
        kind
    }
}

/// The slab the game draws under a riding mob or other player (never under your own).
fn seat(
    host: &dyn ClientHost,
    all: &[DebugEntityHitbox],
    rider: &DebugEntityHitbox,
    kind: Option<Kind>,
) -> Option<[Segment; 12]> {
    let (vehicle, at) = rider.seat.filter(|_| kind.is_some())?;
    if rider.entity == host.local_player().map(|p| p.entity()) {
        return None;
    }
    let bounds = all
        .iter()
        .find(|h| h.entity == Some(vehicle))
        .map(|h| h.bounds)
        .or_else(|| vehicle.bounding_box(host))?;
    Some(look::seat(at[1], bounds, rider.bounds))
}
