//! Polymer 0.18 / Java 26.3 custom creative tabs. A server sends ordinary
//! ItemStacks with component patches, not extra numeric item registrations.
//! Keep the carrier, model and original wire patch together for creative clicks.
use crate::{creative::Tab, item_sync, items::ItemStack};
use horizon_core::nbt::Tag;
use horizon_protocol::{
    Error, Result,
    buf::{Codec, Ident, Reader, Writer},
    item::{Slot, custom},
    packets::configuration::CustomPayload,
    registry::{Builtin, Dynamic},
};

const START: &str = "polymer:sync/started";
const FINISH: &str = "polymer:sync/finished";
const RESET: &str = "polymer:sync/clear_all";
const DEFINE: &str = "polymer:sync/creative_tab/define";
const REMOVE: &str = "polymer:sync/creative_tab/remove";
const CLEAR: &str = "polymer:sync/creative_tab/contents/clear";
const ADD: &str = "polymer:sync/creative_tab/contents/add";
const APPLY: &str = "polymer:sync/creative_tab/apply_update";
const CHANNELS: [(&str, i32); 8] = [
    (START, 6),
    (FINISH, 6),
    (RESET, 6),
    (DEFINE, 15),
    (REMOVE, 15),
    (CLEAR, 15),
    (ADD, 15),
    (APPLY, 15),
];

#[derive(Default)]
pub(crate) struct Handshake(bool);
impl Handshake {
    pub(crate) fn receive(&mut self, p: &CustomPayload) -> Option<CustomPayload> {
        // The outer version is -1 until the channel versions are negotiated.
        if self.0 || p.channel != "polymer:hello" || p.data != [255, 255, 255, 255, 15] {
            return None;
        }
        self.0 = true;
        let mut w = Writer::new();
        w.varint(-1);
        w.string("NCLR");
        w.varint(CHANNELS.len() as i32);
        for (channel, version) in CHANNELS {
            w.string(channel);
            w.varint(1);
            w.varint(version);
        }
        Some(CustomPayload {
            channel: "polymer:handshake".into(),
            data: w.data,
        })
    }
}

const MAX_TABS: usize = 32;
const MAX_STACKS: usize = 4096;
const MAX_BYTES: usize = 2 << 20;

#[derive(Clone)]
struct ServerTab {
    id: String,
    title: String,
    translate: bool,
    icon: ItemStack,
    main: Vec<ItemStack>,
    search: Vec<ItemStack>,
    definition_bytes: usize,
    content_bytes: usize,
}

#[derive(Default)]
pub struct Tabs {
    visible: Vec<ServerTab>,
    // Publish only complete updates. A failed batch cannot erase the last
    // good tab or leave a partially decoded item in the picker.
    pending: Option<Vec<ServerTab>>,
    failed: bool,
}

/// Use the Polymer identifier for namespace searches only. The actual item
/// remains its vanilla carrier, including for all serverbound operations.
pub(crate) fn search_id(stack: &ItemStack) -> String {
    if let Some(Tag::String(id)) = stack
        .data()
        .and_then(|d| d.other("minecraft:custom_data"))
        .and_then(|data| data.get("$polymer:stack"))
        .and_then(|tag| tag.get("id"))
    {
        let id = id.to_string_lossy();
        if id.len() <= 256 && id.contains(':') {
            return id;
        }
    }
    stack.item.to_string()
}

fn invalid() -> Error {
    Error::new("invalid Polymer creative tab")
}

fn title(tag: &Tag) -> Result<(String, bool)> {
    let (value, translate) = match tag {
        Tag::String(s) => (s, false),
        _ => match (tag.get("text"), tag.get("translate")) {
            (Some(Tag::String(s)), _) => (s, false),
            (_, Some(Tag::String(s))) => (s, true),
            _ => return Err(invalid()),
        },
    };
    let name = value.to_string_lossy();
    if name.len() > 256 || name.chars().any(char::is_control) {
        return Err(invalid());
    }
    Ok((name, translate))
}

fn stack(r: &mut Reader, builtin: &Builtin, synced: &Dynamic) -> Result<ItemStack> {
    let s = Slot::read(r)?.ok_or_else(invalid)?;
    if s.count != 1 || !custom::permitted(&s, synced.custom_components)? {
        return Err(invalid());
    }
    let decoded = item_sync::from_network(&s, builtin, synced);
    if decoded.count == 0 {
        return Err(invalid());
    }
    Ok(decoded)
}

fn entries(
    r: &mut Reader,
    out: &mut Vec<ItemStack>,
    left: &mut usize,
    builtin: &Builtin,
    synced: &Dynamic,
) -> Result<()> {
    for _ in 0..r.count(256)? {
        let index = match r.varint()? {
            0 => {
                let anchor = stack(r, builtin, synced)?;
                out.iter()
                    .position(|s| s.same_item_same_components(&anchor))
                    .map_or(out.len(), |i| i + 1)
            }
            1 => 0,
            2 => out.len(),
            _ => return Err(invalid()),
        };
        let n = r.count(*left)?;
        *left -= n;
        let mut items = Vec::with_capacity(n);
        for _ in 0..n {
            items.push(stack(r, builtin, synced)?);
        }
        out.splice(index..index, items);
    }
    Ok(())
}

impl Tabs {
    pub fn receive(&mut self, p: &CustomPayload, builtin: &Builtin, synced: &Dynamic) -> bool {
        if !synced.polymer_tabs {
            return false;
        }
        let Some(&(_, version)) = CHANNELS.iter().find(|(name, _)| *name == p.channel) else {
            return false;
        };
        if self.failed && !matches!(p.channel.as_str(), START | RESET | FINISH | APPLY) {
            return false;
        }
        match self.update(p, version, builtin, synced) {
            Ok(changed) => changed,
            Err(e) => {
                self.pending = None;
                self.failed = true;
                log::warn!("Ignored Polymer tab update on {}: {e}", p.channel);
                false
            }
        }
    }

    fn update(
        &mut self,
        p: &CustomPayload,
        version: i32,
        builtin: &Builtin,
        synced: &Dynamic,
    ) -> Result<bool> {
        let mut r = Reader::new(&p.data);
        if r.varint()? != version {
            return Err(invalid());
        }
        let channel = p.channel.as_str();
        if matches!(channel, START | FINISH | RESET | APPLY) {
            if r.remaining() != 0 {
                return Err(invalid());
            }
            let failed = std::mem::take(&mut self.failed);
            if channel == START || channel == RESET {
                self.pending = Some(Vec::new());
                return Ok(false);
            }
            if let Some(next) = self.pending.take()
                && !failed
            {
                self.visible = next;
                return Ok(true);
            }
            return Ok(false);
        }

        let id = Ident::read(&mut r)?;
        if id.len() > 256 {
            return Err(invalid());
        }
        // Polymer also sends clear/insert messages for vanilla categories.
        // Only populate tabs defined by the peer, never replace local ones.
        if id.starts_with("minecraft:") {
            return Ok(false);
        }
        let tabs = self.pending.get_or_insert_with(|| self.visible.clone());
        let pos = tabs.iter().position(|t| t.id == id);
        if matches!(channel, DEFINE | ADD) {
            let kept: usize = tabs
                .iter()
                .filter(|t| channel != DEFINE || t.id != id)
                .map(|t| t.definition_bytes + t.content_bytes)
                .sum();
            if kept + p.data.len() > MAX_BYTES {
                return Err(invalid());
            }
        }
        match channel {
            DEFINE => {
                let (title, translate) = title(&r.nbt()?)?;
                let icon = stack(&mut r, builtin, synced)?;
                let tab = ServerTab {
                    id,
                    title,
                    translate,
                    icon,
                    main: vec![],
                    search: vec![],
                    definition_bytes: p.data.len(),
                    content_bytes: 0,
                };
                if let Some(i) = pos {
                    tabs[i] = tab;
                } else if tabs.len() < MAX_TABS {
                    tabs.push(tab);
                } else {
                    return Err(invalid());
                }
            }
            REMOVE => {
                if let Some(i) = pos {
                    tabs.remove(i);
                }
            }
            CLEAR => {
                if let Some(i) = pos {
                    tabs[i].main.clear();
                    tabs[i].search.clear();
                    tabs[i].content_bytes = 0;
                }
            }
            ADD => {
                let Some(i) = pos else {
                    return Ok(false);
                };
                let used: usize = tabs.iter().map(|t| t.main.len() + t.search.len()).sum();
                let mut left = MAX_STACKS - used;
                let tab = &mut tabs[i];
                entries(&mut r, &mut tab.main, &mut left, builtin, synced)?;
                entries(&mut r, &mut tab.search, &mut left, builtin, synced)?;
                tab.content_bytes += p.data.len();
            }
            _ => return Err(invalid()),
        }
        if r.remaining() != 0 {
            return Err(invalid());
        }
        Ok(false)
    }

    pub fn icon(&self, id: &str) -> Option<&ItemStack> {
        self.visible
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| &tab.icon)
    }
    pub(crate) fn has_tabs(&self) -> bool {
        !self.visible.is_empty()
    }
    pub(crate) fn search_items(&self) -> impl Iterator<Item = &ItemStack> {
        self.visible.iter().flat_map(|t| &t.search)
    }
    pub(crate) fn append_tabs(&self, tabs: &mut Vec<Tab>) {
        let first_page = tabs.iter().map(|t| t.page).max().unwrap_or(0) + 1;
        let mut slot = 0;
        for t in &self.visible {
            if t.main.is_empty() || tabs.iter().any(|tab| tab.id == t.id) {
                continue;
            }
            tabs.push(Tab {
                id: t.id.clone(),
                title: t.title.clone(),
                icon: t.icon.item.to_string(),
                name: Some((t.title.clone(), None, t.translate)),
                items: t.main.clone(),
                search: false,
                inventory: false,
                hotbar: false,
                top: slot % 10 < 5,
                column: slot % 5,
                page: first_page + slot / 10,
            });
            slot += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::{item::Stack, registry::Ids};

    fn packet(channel: &str, body: impl FnOnce(&mut Writer)) -> CustomPayload {
        let mut w = Writer::new();
        w.varint(CHANNELS.iter().find(|(id, _)| *id == channel).unwrap().1);
        body(&mut w);
        CustomPayload {
            channel: channel.to_owned(),
            data: w.data,
        }
    }

    #[test]
    fn only_answer_a_valid_configuration_hello_once() {
        let mut h = Handshake::default();
        let mut hello = CustomPayload {
            channel: "polymer:hello".into(),
            data: vec![15],
        };
        assert!(h.receive(&hello).is_none());
        hello.data = vec![255, 255, 255, 255, 15];
        let reply = h.receive(&hello).unwrap();
        assert_eq!(reply.channel, "polymer:handshake");
        let mut r = Reader::new(&reply.data);
        assert_eq!(r.varint().unwrap(), -1);
        assert_eq!(r.string(16).unwrap(), "NCLR");
        assert_eq!(r.count(16).unwrap(), CHANNELS.len());
        for (channel, version) in CHANNELS {
            assert_eq!(Ident::read(&mut r).unwrap(), channel);
            assert_eq!(r.varint().unwrap(), 1);
            assert_eq!(r.varint().unwrap(), version);
        }
        assert_eq!(r.remaining(), 0);
        assert!(h.receive(&hello).is_none());
    }

    #[test]
    fn custom_tabs_are_atomic_bounded_and_session_scoped() {
        let mut ids = Builtin::default();
        ids.registries.insert(
            "minecraft:item".into(),
            Ids::from_names(
                ["minecraft:air", "minecraft:stone", "minecraft:stick"]
                    .map(String::from)
                    .to_vec(),
            ),
        );
        let mut synced = Dynamic::default();
        let mut tabs = Tabs::default();
        let define = packet(DEFINE, |w| {
            w.string("example:tools");
            w.nbt(&Tag::String("Tools".into()));
            Slot::write(&Some(Stack::new(1, 1)), w);
        });
        let add = packet(ADD, |w| {
            w.string("example:tools");
            for item in [2, 1] {
                w.varint(1);
                w.varint(2);
                w.varint(1);
                Slot::write(&Some(Stack::new(item, 1)), w);
            }
        });
        let apply = packet(APPLY, |_| {});
        assert!(!tabs.receive(&define, &ids, &synced));
        assert!(!tabs.receive(&apply, &ids, &synced));
        synced.polymer_tabs = true;
        assert!(!tabs.receive(&define, &ids, &synced));
        assert!(!tabs.receive(&add, &ids, &synced));
        assert!(!tabs.has_tabs());
        assert!(tabs.receive(&apply, &ids, &synced));
        let mut visible = Vec::new();
        tabs.append_tabs(&mut visible);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].page, 1);
        assert_eq!(visible[0].items[0].item.as_ref(), "minecraft:stick");
        assert_eq!(
            tabs.search_items().next().unwrap().item.as_ref(),
            "minecraft:stone"
        );
        for bad in [
            packet(ADD, |w| {
                w.string("example:tools");
                w.varint(1);
                w.varint(2);
                w.varint(MAX_STACKS as i32 + 1);
            }),
            CustomPayload {
                channel: ADD.into(),
                data: vec![14],
            },
            CustomPayload {
                channel: ADD.into(),
                data: add.data[..add.data.len() - 1].to_vec(),
            },
        ] {
            assert!(!tabs.receive(&packet(CLEAR, |w| w.string("example:tools")), &ids, &synced));
            assert!(!tabs.receive(&bad, &ids, &synced));
            assert!(!tabs.receive(&apply, &ids, &synced));
            assert_eq!(tabs.visible[0].main.len(), 1);
        }
        assert!(!tabs.receive(
            &packet(REMOVE, |w| w.string("example:tools")),
            &ids,
            &synced
        ));
        assert!(tabs.receive(&apply, &ids, &synced));
        assert!(!tabs.has_tabs());
    }
}
