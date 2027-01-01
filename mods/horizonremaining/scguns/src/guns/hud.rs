// Ammo HUD in the bottom right corner and the two messages that feed it. Linked to: guns, guns/ammo, guns/quirks, lib.

use super::*;

const ASK_EVERY: u32 = 4;
const WHITE: u32 = 0xFFFF_FFFF;
const RED: u32 = 0xFFFF_5555;
const YELLOW: u32 = 0xFFFF_FF55;
const GRAY: u32 = 0xFFAA_AAAA;

#[derive(Clone)]
pub struct HudInfo {
    pub capacity: i32,
    pub total: i32,
    pub reloading: bool,
    pub infinite: bool,
    // Recoil factor when crouching still, and the draw time of the gun.
    pub steady: f64,
    pub draw: i32,
    // Item id of the ammo.
    pub ammo: String,
}

impl PayloadCodec for HudInfo {
    fn encode(&self, writer: &mut PayloadWriter) {
        writer.var_int(self.capacity);
        writer.var_int(self.total);
        writer.bool(self.reloading);
        writer.bool(self.infinite);
        writer.string(&self.ammo);
        writer.finite_f64(self.steady);
        writer.var_int(self.draw);
    }

    fn decode(reader: &mut PayloadReader<'_>) -> Result<Self, PayloadDecodeError> {
        Ok(HudInfo {
            capacity: reader.var_int()?,
            total: reader.var_int()?,
            reloading: reader.bool()?,
            infinite: reader.bool()?,
            ammo: reader.string()?,
            steady: reader.finite_f64()?,
            draw: reader.var_int()?,
        })
    }

    fn schema(_: &mut Vec<std::any::TypeId>) -> u64 {
        payload_schema_leaf("scguns:hud/1")
    }
}

static ASK: Mutex<Option<ToServer<VarInt>>> = Mutex::new(None);
static ANSWER: Mutex<Option<ToClient<HudInfo>>> = Mutex::new(None);
// Client side: the last answer, the rounds in the held gun, and the tick counter.
static INFO: Mutex<Option<HudInfo>> = Mutex::new(None);
static LOADED: Mutex<Option<i32>> = Mutex::new(None);
static CLOCK: AtomicU32 = AtomicU32::new(0);
// Selected slot and how many ticks it has been selected.
static SLOT: Mutex<(usize, i32)> = Mutex::new((usize::MAX, 0));

pub(super) fn steady() -> f32 {
    INFO.guard().as_ref().map_or(1.0, |info| info.steady as f32)
}

pub(super) fn drawn() -> bool {
    let held = SLOT.guard().1;
    INFO.guard().as_ref().is_none_or(|info| held >= info.draw)
}

pub fn keep(ask: ToServer<VarInt>, answer: ToClient<HudInfo>) {
    *ASK.guard() = Some(ask);
    *ANSWER.guard() = Some(answer);
}

// Server side: answers the client that asked.
pub fn asked(cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|_| "no player".to_string())?;
    let host = cx.server_host().map_err(|_| "no server".to_string())?;
    quirks::held_slot(host, player);
    let Some(info) = gather(host, player) else {
        return Ok(());
    };
    if let Some(token) = ANSWER.guard().as_ref() {
        let _ = token.reply(cx, &info);
    }
    Ok(())
}

fn gather(host: &mut dyn ServerHost, player: PlayerRef) -> Option<HudInfo> {
    let held = host
        .living(player.entity())?
        .hand_item(host, Hand::Main)?;
    let gun = gun_for(host, &held)?;
    let ammo = ammo::next(host, player, &gun, &held, loaded(&held))
        .unwrap_or_else(|| ammo::default_for(&gun));
    let total = ammo::stacks(host, player, &ammo)
        .iter()
        .map(|(_, stack)| stack.count() as i32)
        .sum();
    let uuid = player.uuid();
    let reloading = RELOADS.guard().iter().any(|reload| reload.player == uuid);
    Some(HudInfo {
        capacity: i32::from(gun.magazine),
        total,
        reloading,
        infinite: player.has_infinite_materials(host) == Some(true),
        ammo,
        steady: gun.steady,
        draw: gun.draw,
    })
}

pub fn received(info: HudInfo) -> Result<(), String> {
    *INFO.guard() = Some(info);
    Ok(())
}

pub(super) fn client_tick(host: &mut dyn ClientHost) {
    let slot = host
        .local_player()
        .and_then(|player| player.selected_slot(host))
        .map_or(usize::MAX, |slot| slot as usize);
    let switched = {
        let mut held = SLOT.guard();
        let switched = held.0 != slot;
        *held = (slot, if switched { 0 } else { held.1.saturating_add(1) });
        switched
    };
    let held = host
        .local_player()
        .and_then(|player| host.living(player.entity()))
        .and_then(|living| living.hand_item(host, Hand::Main));
    let rounds = match held {
        Some(held) if held_gun(host).is_some() => Some(loaded(&held)),
        _ => None,
    };
    *LOADED.guard() = rounds;
    if rounds.is_none() {
        *INFO.guard() = None;
    }
    // A slot change is told to the server at once, even to an empty hand: the draw time starts there.
    let due = CLOCK.fetch_add(1, AtomicOrdering::Relaxed) % ASK_EVERY == 0;
    if switched || (rounds.is_some() && due) {
        if let Some(token) = ASK.guard().as_ref() {
            let _ = token.send(host, &VarInt(0));
        }
    }
}

pub fn render(host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
    let (Some(info), Some(rounds)) = (INFO.guard().clone(), *LOADED.guard()) else {
        return;
    };
    let draw = &mut *event.draw;
    let [width, height] = draw.size();
    let (top, color) = if info.reloading {
        ("Reloading...".to_string(), YELLOW)
    } else {
        let color = if rounds < 1 { RED } else { WHITE };
        (format!("{rounds} / {}", info.capacity), color)
    };
    let bottom = if info.infinite {
        "\u{221e}".to_string()
    } else {
        info.total.to_string()
    };
    // Same spot as the original mod, pushed left when the text would leave the screen.
    let longest = draw.text_width(&top).max(draw.text_width(&bottom));
    let x = (width * 0.88).min(width - longest - 4.0);
    let y = height * 0.8;
    draw.text(&top, [x, y], color, true);
    draw.text(&bottom, [x, y + 10.0], GRAY, true);
    if let Some(item) = Identifier::parse(&info.ammo)
        .ok()
        .and_then(|id| host.item_key(&id))
    {
        draw.item(item, [x - 20.0, y + 1.0], 16.0);
    }
}
