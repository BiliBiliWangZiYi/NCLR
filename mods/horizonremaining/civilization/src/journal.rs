//! Observations belong to the player. Looking up instructions never grants progress.
pub(crate) mod catalog;
mod knowledge;
mod ui;
use mod_api::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
pub(crate) use ui::*;

const KEY: &str = "civilization:journal";
const PRACTICE: &str = "civilization:techniques";
// Ranks are monotonic. An inventory update must not demote a successful craft.
type Records = BTreeMap<String, u8>;
#[derive(Default)]
struct Book {
    records: Records,
    practice: BTreeSet<String>,
}
#[derive(PayloadCodec)]
struct Update {
    records: String,
    practice: String,
    first: bool,
}
static DOWN: OnceLock<ToClient<Update>> = OnceLock::new();
pub fn register(r: &mut dyn Registrar) {
    let mut handlers = r.payload_handlers();
    let mut channels = handlers.registrar("2");
    let _ = DOWN.set(channels.play_to_client_typed(PayloadId(KEY.into()), receive));
}
fn receive(msg: Update, ctx: &mut dyn IPayloadContext) -> Result<(), String> {
    let records = serde_json::from_str(&msg.records).map_err(|e| e.to_string())?;
    let practice = serde_json::from_str(&msg.practice).map_err(|e| e.to_string())?;
    let discoveries = ui::sync(Book { records, practice }, msg.first);
    if discoveries.is_empty() && !msg.first {
        return Ok(());
    }
    // Toast and sound callbacks may re-enter the UI. Release its lock first.
    let Ok(h) = ctx.client_host() else {
        return Ok(());
    };
    if discoveries.is_empty() {
        let _ = h.add_toast(
            ModToast::new(Text::translate("journal.civilization.discovery", vec![]))
                .description(Text::translate("journal.civilization.prompt", vec![]))
                .display_time(3000)
                .token("journal"),
        );
    } else {
        for skill in discoveries {
            let key = format!("journal.civilization.{}", skill.title());
            let _ = h.add_toast(
                ModToast::new(Text::translate(
                    "journal.civilization.node_discovered",
                    vec![],
                ))
                .description(Text::translate(&key, vec![]))
                .display_time(3500)
                .token(key),
            );
        }
        // One short rising fifth per update, even if several nodes light up.
        for (delay, pitch) in [(0, 1.), (3, 1.5)] {
            let sound = SoundPlay::ui("minecraft:block.note_block.pling")
                .with_volume(0.35)
                .with_pitch(pitch);
            let _ = h.play_local_sound(&sound, delay);
        }
    }
    Ok(())
}
pub fn login(h: &mut dyn ServerHost, p: PlayerRef) {
    update(h, p, [], 1, None, true)
}
pub fn observe(h: &mut dyn ServerHost, p: PlayerRef, stacks: &[Option<ItemStack>]) {
    let ids = stacks
        .iter()
        .flatten()
        .map(|s| s.item().id(h))
        .filter(|id| catalog::known(id))
        .collect::<Vec<_>>();
    if !ids.is_empty() {
        update(h, p, ids, 1, None, false)
    }
}
pub fn observe_carcass(h: &mut dyn ServerHost, p: PlayerRef) {
    update(h, p, ["civilization:carcass".to_owned()], 1, None, false)
}
pub fn master(h: &mut dyn ServerHost, p: PlayerRef, id: &str) {
    result(h, p, id, None)
}
// Events with no new item (e.g. banking a fire) still belong to the actor.
pub fn practice(h: &mut dyn ServerHost, p: PlayerRef, action: &str) {
    update(h, p, [], 1, Some(action.to_owned()), false)
}
pub fn result(h: &mut dyn ServerHost, p: PlayerRef, id: &str, action: Option<&str>) {
    if catalog::known(id) {
        update(
            h,
            p,
            [id.to_owned()],
            2,
            action.map(|a| format!("{a}/{id}")),
            false,
        )
    }
}
fn update(
    h: &mut dyn ServerHost,
    p: PlayerRef,
    ids: impl IntoIterator<Item = String>,
    rank: u8,
    action: Option<String>,
    join: bool,
) {
    let Some(mut data) = p.persistent_data(h) else {
        return;
    };
    // Horizon carries this sub-compound across player death. Keep unrelated keys intact.
    let Tag::Compound(saved) = data
        .entry("PlayerPersisted".into())
        .or_insert_with(|| Tag::Compound(Compound::default()))
    else {
        return;
    };
    let mut records: Records = match saved.get(&KEY.into()) {
        Some(Tag::String(s)) => {
            let Ok(r) = serde_json::from_str(&s.to_string_lossy()) else {
                return;
            };
            r
        }
        None => Records::new(),
        _ => return,
    };
    let mut practice: BTreeSet<String> = match saved.get(&PRACTICE.into()) {
        Some(Tag::String(s)) => {
            let Ok(r) = serde_json::from_str(&s.to_string_lossy()) else {
                return;
            };
            r
        }
        None => BTreeSet::new(),
        _ => return,
    };
    let first = records.is_empty() && practice.is_empty() && !join;
    let mut changed = action.is_some_and(|a| practice.insert(a));
    for id in ids {
        let prev = records.entry(id).or_default();
        if *prev < rank {
            *prev = rank;
            changed = true
        }
    }
    if !join && !changed {
        return;
    }
    let Ok(records) = serde_json::to_string(&records) else {
        return;
    };
    let Ok(practice) = serde_json::to_string(&practice) else {
        return;
    };
    if changed {
        saved.insert(KEY.into(), Tag::String(records.as_str().into()));
        saved.insert(PRACTICE.into(), Tag::String(practice.as_str().into()));
        if p.set_persistent_data(h, data).is_err() {
            return;
        }
    }
    if let Some(tx) = DOWN.get() {
        let _ = tx.send(
            h,
            p,
            &Update {
                records,
                practice,
                first,
            },
        );
    }
}

#[cfg(all(test, horizon_testing))]
mod tests {
    use mod_api::{DataPackFilesEvent, Hooks, testing::FakeHost};
    #[test]
    fn the_journal_does_not_add_world_recipes() {
        let mut host = FakeHost::new();
        let mut files = vec![];
        crate::Mod.data_pack_files(&mut host, &mut DataPackFilesEvent { files: &mut files });
        assert!(
            files
                .iter()
                .any(|(path, _)| path == "recipe/minecraft:furnace")
        );
        for name in ["torch", "soul_torch", "fishing_rod"] {
            let (_, recipe) = files
                .iter()
                .find(|(path, _)| path == &format!("recipe/minecraft:{name}"))
                .unwrap();
            let rule: mod_api::serde_json::Value = mod_api::serde_json::from_slice(recipe).unwrap();
            assert_eq!(rule["type"], "civilization:disabled_cooking_station");
        }
        let (_, treasure) = files
            .iter()
            .find(|(path, _)| path == "loot_table/minecraft:gameplay/fishing/treasure")
            .unwrap();
        let table: mod_api::serde_json::Value = mod_api::serde_json::from_slice(treasure).unwrap();
        assert!(table["pools"].as_array().unwrap().is_empty());
        assert!(
            !files
                .iter()
                .any(|(path, _)| path.starts_with("recipe/civilization:"))
        );
    }
}
