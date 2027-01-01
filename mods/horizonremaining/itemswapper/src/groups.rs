//! The palettes and lists: `SwapperResourceLoader`, `ItemGroupManager`, `ItemGroup`, `ItemList`,
//! `ItemEntry` and the shortcut declarations. Items are ids (`minecraft:oak_log`); `AIR` stands
//! for an item the game does not know, as `Items.AIR` does.

use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

pub const AIR: &str = "minecraft:air";

/// `getResourceLocation`: `minecraft` when no namespace is written.
pub fn id(text: &str) -> Option<String> {
    let (namespace, path) = text.split_once(':').unwrap_or(("minecraft", text));
    let ns = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(c);
    (!path.is_empty() && namespace.chars().all(ns) && path.chars().all(|c| ns(c) || c == '/'))
        .then(|| format!("{}:{path}", if namespace.is_empty() { "minecraft" } else { namespace }))
}

/// `ItemEntry`.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub item: String,
    pub link: Option<String>,
    /// The translation key of `nameOverwride`.
    pub name: Option<String>,
    pub act_as_link: bool,
}

impl Entry {
    pub fn new(item: &str) -> Self {
        Self { item: item.to_owned(), link: None, name: None, act_as_link: false }
    }
}

/// A `LinkShortcut` as a file declares it.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub target: String,
    pub name: Option<String>,
    pub icon: Option<String>,
}

/// `ItemGroup`.
#[derive(Clone, Debug)]
pub struct Group {
    pub id: String,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub priority: i64,
    pub disable_auto_link: bool,
    pub fallback: Option<String>,
    pub forced: Option<String>,
    pub items: Vec<Entry>,
    pub open_only: HashSet<String>,
    pub ignore: HashSet<String>,
    pub shortcuts: Vec<Link>,
}

/// `ItemList`.
#[derive(Clone, Debug)]
pub struct List {
    pub id: String,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub items: Vec<String>,
    pub open_only: HashSet<String>,
    pub ignore: HashSet<String>,
    pub disable_auto_link: bool,
    pub link: Option<String>,
    pub shortcuts: Vec<Link>,
    pub palette_list: bool,
}

/// `ItemGroupManager.Page`, groups and lists by index.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Group(usize),
    List(usize),
    None,
    Inventory,
    Container(i32),
    /// The blocks nearest a colour.
    Texture(std::sync::Arc<crate::colors::Palette>),
}

/// `ItemGroupManager`. Groups keep their index for the life of one load.
#[derive(Default)]
pub struct Manager {
    pub groups: Vec<Group>,
    pub lists: Vec<List>,
    group_mapping: HashMap<String, usize>,
    palette_mapping: HashMap<String, Vec<usize>>,
    list_keys: HashMap<String, usize>,
    list_mapping: HashMap<String, usize>,
    last_picked: HashMap<String, usize>,
}

impl Manager {
    fn register_group(&mut self, group: Group) {
        let index = self.groups.len();
        self.group_mapping.insert(group.id.clone(), index);
        let open_only: Vec<String> = group.open_only.iter().cloned().collect();
        let items: Vec<String> =
            group.items.iter().map(|e| e.item.clone()).filter(|i| !group.ignore.contains(i)).collect();
        let disabled = group.disable_auto_link;
        self.groups.push(group);
        for item in open_only {
            self.add_opener(index, item);
        }
        if !disabled {
            for item in items {
                self.add_opener(index, item);
            }
        }
    }

    fn add_opener(&mut self, group: usize, item: String) {
        let list = self.palette_mapping.entry(item).or_default();
        if list.contains(&group) {
            return;
        }
        list.push(group);
        list.sort_by_key(|g| self.groups[*g].priority);
    }

    fn register_list(&mut self, list: List) {
        let index = self.lists.len();
        if !list.disable_auto_link {
            for item in &list.items {
                if item != AIR && !list.ignore.contains(item) {
                    self.list_mapping.insert(item.clone(), index);
                }
            }
            for item in &list.open_only {
                self.list_mapping.insert(item.clone(), index);
            }
        }
        self.list_keys.insert(list.id.clone(), index);
        self.lists.push(list);
    }

    /// `getPage`.
    pub fn page(&self, key: &str) -> Page {
        if let Some(g) = self.group_mapping.get(key) {
            Page::Group(*g)
        } else if let Some(l) = self.list_keys.get(key) {
            Page::List(*l)
        } else {
            Page::None
        }
    }

    /// `Page.isVisible`.
    pub fn visible(&self, page: &Page) -> bool {
        match page {
            Page::Group(g) => !self.groups[*g].items.is_empty(),
            Page::List(l) => !self.lists[*l].items.is_empty(),
            Page::None => false,
            _ => true,
        }
    }

    /// `getNextPage`.
    pub fn next_page(&self, current: Option<usize>, clicked: &Entry) -> Page {
        if let Some(link) = &clicked.link {
            let page = self.page(link);
            if page != Page::None {
                return page;
            }
        }
        if let Some(forced) = current.and_then(|g| self.groups[g].forced.as_ref())
            && let Some(g) = self.group_mapping.get(forced)
        {
            return Page::Group(*g);
        }
        if let Some(list) = self.palette_mapping.get(&clicked.item).filter(|l| !l.is_empty()) {
            let mut at = 0;
            if let Some(current) = current {
                match list.iter().position(|g| *g == current) {
                    Some(i) => at = i + 1,
                    None => return Page::Group(list[0]),
                }
            }
            if at >= list.len() {
                at = 0;
            }
            if current != Some(list[at]) {
                return Page::Group(list[at]);
            }
        }
        if let Some(l) = self.list_mapping.get(&clicked.item) {
            return Page::List(*l);
        }
        if let Some(fallback) = current.and_then(|g| self.groups[g].fallback.as_ref())
            && let Some(g) = self.group_mapping.get(fallback)
        {
            return Page::Group(*g);
        }
        Page::None
    }

    pub fn set_last_picked(&mut self, item: &str, group: usize) {
        self.last_picked.insert(item.to_owned(), group);
    }

    pub fn last_picked(&self, item: &str) -> Option<usize> {
        self.last_picked.get(item).copied()
    }

    /// `getItemPage`.
    pub fn item_page(&self, item: &str) -> Option<usize> {
        self.palette_mapping.get(item).and_then(|l| l.first()).copied()
    }

    /// `getItemPages`.
    pub fn item_pages(&self, item: &str) -> &[usize] {
        self.palette_mapping.get(item).map_or(&[], Vec::as_slice)
    }

    /// `getList`.
    pub fn list_of(&self, item: &str) -> Option<usize> {
        self.list_mapping.get(item).copied()
    }

    /// `isResourcepackSelected`.
    pub fn has_data(&self) -> bool {
        !self.palette_mapping.is_empty() || !self.list_mapping.is_empty()
    }
}

struct ListChange {
    target: Option<String>,
    add: Vec<String>,
    remove: Vec<String>,
}

struct GroupChange {
    target: Option<String>,
    add: Vec<Entry>,
    remove: Vec<Entry>,
}

#[derive(Default)]
struct Loading {
    groups: Vec<Group>,
    lists: Vec<List>,
    group_changes: Vec<GroupChange>,
    list_changes: Vec<ListChange>,
}

fn string<'a>(o: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    o.get(key).and_then(Value::as_str)
}

fn boolean(o: &Map<String, Value>, key: &str) -> Option<bool> {
    o.get(key).and_then(Value::as_bool)
}

/// The array itself, or the `items` array of an object.
fn array(v: Option<&Value>) -> Option<&Vec<Value>> {
    match v? {
        Value::Array(a) => Some(a),
        Value::Object(o) => o.get("items").and_then(Value::as_array),
        _ => None,
    }
}

struct Reader<'a> {
    known: &'a dyn Fn(&str) -> bool,
}

impl Reader<'_> {
    fn item(&self, text: &str) -> String {
        id(text).filter(|i| (self.known)(i)).unwrap_or_else(|| AIR.to_owned())
    }

    /// `getItemArray(.., false)`: known items, each once. `None` when there is none.
    fn item_array(&self, v: Option<&Value>) -> Option<Vec<String>> {
        let mut out: Vec<String> = Vec::new();
        for text in array(v)?.iter().filter_map(Value::as_str) {
            let item = self.item(text);
            if item == AIR {
                log::warn!("Unknown item: {text}");
                continue;
            }
            if !out.contains(&item) {
                out.push(item);
            }
        }
        (!out.is_empty()).then_some(out)
    }

    /// `processItems`: strings or objects; unknown items stay as air until registration.
    fn entries(&self, v: Option<&Value>) -> Vec<Entry> {
        let mut out: Vec<Entry> = Vec::new();
        for el in array(v).into_iter().flatten() {
            let entry = match el {
                Value::String(s) => Entry::new(&self.item(s)),
                Value::Object(o) => {
                    let Some(item) = string(o, "id") else { continue };
                    Entry {
                        item: self.item(item),
                        link: string(o, "link").and_then(id),
                        name: string(o, "name").map(str::to_owned),
                        act_as_link: boolean(o, "actAsLink").unwrap_or(false),
                    }
                }
                _ => continue,
            };
            if !out.contains(&entry) {
                out.push(entry);
            }
        }
        out
    }

    fn shortcuts(&self, v: Option<&Value>) -> Vec<Link> {
        array(v)
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .filter(|o| string(o, "type") == Some("link"))
            .filter_map(|o| {
                Some(Link {
                    target: id(string(o, "target")?)?,
                    name: string(o, "displayName").map(str::to_owned),
                    icon: string(o, "icon").map(|i| self.item(i)),
                })
            })
            .collect()
    }

    fn set(&self, v: Option<&Value>) -> HashSet<String> {
        self.item_array(v).unwrap_or_default().into_iter().collect()
    }

    /// `processV2`.
    fn file(&self, key: String, o: &Map<String, Value>, into: &mut Loading) {
        match string(o, "type") {
            Some("palette") => into.groups.push(Group {
                id: key,
                name: string(o, "displayName").map(str::to_owned),
                icon: string(o, "icon").map(|i| self.item(i)),
                priority: o.get("priority").and_then(Value::as_i64).unwrap_or(100),
                disable_auto_link: boolean(o, "disableAutoLink").unwrap_or(false),
                fallback: string(o, "fallbackLink").and_then(id),
                forced: string(o, "forceLink").and_then(id),
                items: self.entries(o.get("items")),
                open_only: self.set(o.get("openOnlyItems")),
                ignore: self.set(o.get("ignoreItems")),
                shortcuts: self.shortcuts(o.get("shortcuts")),
            }),
            Some("paletteModification") => into.group_changes.push(GroupChange {
                target: string(o, "target").and_then(id),
                add: self.entries(o.get("addItems")),
                remove: self.entries(o.get("removeItems")),
            }),
            Some("listModification") => into.list_changes.push(ListChange {
                target: string(o, "target").and_then(id),
                add: self.item_array(o.get("addItems")).unwrap_or_default(),
                remove: self.item_array(o.get("removeItems")).unwrap_or_default(),
            }),
            Some("list") => {
                let Some(items) = self.item_array(o.get("items")) else {
                    log::warn!("Item list {key} has no items, skipping.");
                    return;
                };
                into.lists.push(List {
                    id: key,
                    name: string(o, "displayName").map(str::to_owned),
                    icon: string(o, "icon").map(|i| self.item(i)),
                    items,
                    open_only: self.set(o.get("openOnlyItems")),
                    ignore: self.set(o.get("ignoreItems")),
                    disable_auto_link: boolean(o, "disableAutoLink").unwrap_or(false),
                    link: string(o, "link").and_then(id),
                    shortcuts: self.shortcuts(o.get("shortcuts")),
                    palette_list: boolean(o, "paletteList").unwrap_or(false),
                });
            }
            _ => {}
        }
    }
}

/// `onResourceManagerReload`: `files` are every `itemgroups/**.json` in listing order as
/// (`namespace`, path under `itemgroups/`, text).
pub fn load(files: &[(String, String, String)], known: &dyn Fn(&str) -> bool) -> Manager {
    let reader = Reader { known };
    let mut loading = Loading::default();
    for (namespace, path, text) in files {
        if namespace != "itemswapper" {
            continue;
        }
        let name = path.strip_suffix(".json").unwrap_or(path);
        match serde_json::from_str::<Value>(text) {
            // The other layouts (`wheel_*`, `list/`) are the pre-v2 format.
            Ok(Value::Object(o)) if name.starts_with("v2/") => {
                reader.file(format!("{namespace}:{name}"), &o, &mut loading)
            }
            Ok(_) => legacy(&reader, namespace, name, text, &mut loading),
            Err(e) => log::warn!("Error occurred while loading resource {namespace}:{path}. {e}"),
        }
    }
    for change in &loading.group_changes {
        if let Some(group) = loading.groups.iter_mut().find(|g| Some(&g.id) == change.target.as_ref()) {
            group.items.retain(|e| !change.remove.iter().any(|r| r.item == e.item));
            group.items.extend(change.add.iter().cloned());
        }
    }
    for change in &loading.list_changes {
        if let Some(list) = loading.lists.iter_mut().find(|l| Some(&l.id) == change.target.as_ref()) {
            list.items.retain(|i| !change.remove.contains(i));
            list.items.extend(change.add.iter().cloned());
        }
    }
    let mut manager = Manager::default();
    for mut group in loading.groups {
        group.items.retain(|e| e.item != AIR);
        // An empty palette has nothing to show or to open it from.
        if !group.items.is_empty() {
            manager.register_group(group);
        }
    }
    for list in loading.lists {
        manager.register_list(list);
    }
    manager
}

/// The `wheel_combined/`, `wheel_primary/`, `wheel_secondary/` and `list/` layouts of older
/// resource packs.
fn legacy(reader: &Reader<'_>, namespace: &str, name: &str, text: &str, into: &mut Loading) {
    let Ok(value) = serde_json::from_str::<Value>(text) else { return };
    let plain = |id: String, priority: i64, forced: Option<String>, items: Vec<String>, links: Vec<Link>| Group {
        id,
        name: None,
        icon: None,
        priority,
        disable_auto_link: false,
        fallback: None,
        forced,
        items: items.iter().map(|i| Entry::new(i)).collect(),
        open_only: HashSet::new(),
        ignore: HashSet::new(),
        shortcuts: links,
    };
    // A palette keeps unknown items as air; a list drops them.
    let palette = |v: Option<&Value>| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for text in array(v).into_iter().flatten().filter_map(Value::as_str) {
            let item = reader.item(text);
            if item == AIR || !out.contains(&item) {
                out.push(item);
            }
        }
        out
    };
    if name.starts_with("wheel_combined/") {
        let lists: Vec<Vec<String>> =
            array(Some(&value)).into_iter().flatten().map(|v| palette(Some(v))).filter(|l| !l.is_empty()).collect();
        for (i, items) in lists.iter().enumerate() {
            let next = if i + 1 == lists.len() { 0 } else { i + 1 };
            let next_id = format!("{namespace}:{name}{next}");
            let link = Link { target: next_id.clone(), name: None, icon: None };
            into.groups.push(plain(format!("{namespace}:{name}{i}"), 0, Some(next_id), items.clone(), vec![link]));
        }
        return;
    }
    let key = format!("{namespace}:{name}");
    if name.starts_with("wheel") {
        let items = palette(Some(&value));
        let priority = if name.starts_with("wheel_primary/") {
            100
        } else if name.starts_with("wheel_secondary/") {
            200
        } else {
            return;
        };
        if !items.is_empty() {
            into.groups.push(plain(key, priority, None, items, Vec::new()));
        }
    } else if name.starts_with("list/")
        && let Some(items) = reader.item_array(Some(&value))
    {
        into.lists.push(List {
            id: key,
            name: None,
            icon: None,
            items,
            open_only: HashSet::new(),
            ignore: HashSet::new(),
            disable_auto_link: false,
            link: None,
            shortcuts: Vec::new(),
            palette_list: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_link_in_priority_order_and_wrap_round() {
        let file = |name: &str, text: &str| ("itemswapper".to_owned(), format!("v2/{name}.json"), text.to_owned());
        let m = load(
            &[
                file("b", r#"{"type":"palette","priority":200,"items":["stone","dirt"]}"#),
                file("a", r#"{"type":"palette","items":["stone","unknown_thing"]}"#),
            ],
            &|i| i != "minecraft:unknown_thing",
        );
        assert_eq!(m.groups.len(), 2);
        assert_eq!(m.item_page("minecraft:stone"), Some(1));
        assert_eq!(m.groups[1].items.len(), 1);
        let stone = Entry::new("minecraft:stone");
        assert_eq!(m.next_page(Some(1), &stone), Page::Group(0));
        assert_eq!(m.next_page(Some(0), &stone), Page::Group(1));
        assert_eq!(m.next_page(None, &Entry::new("minecraft:dirt")), Page::Group(0));
    }
}
