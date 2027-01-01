//! `ItemStacks`' predicates and `SearchablesUtil.ITEM_STACK`.
use crate::cx::{host, string};
use crate::item;
use mod_api::*;
use searchables::{SearchableComponent, SearchableType};
use std::rc::Rc;

thread_local! {
    static TYPE: Rc<SearchableType<ItemStack>> = Rc::new(build());
}
pub fn item_stack() -> Rc<SearchableType<ItemStack>> {
    TYPE.with(Rc::clone)
}

fn build() -> SearchableType<ItemStack> {
    let id = |s: &ItemStack| host(|h| item::id(h, s));
    let part = move |s: &ItemStack, second: bool| {
        let id = id(s)?;
        let (namespace, path) = id.split_once(':')?;
        Some(if second { path } else { namespace }.to_owned())
    };
    let none = |_: &ItemStack| None;
    SearchableType::default()
        .default_component(SearchableComponent::with_filter("text", none, default_predicate))
        .component(SearchableComponent::with_filter("name", name_suggestion, name))
        .component(SearchableComponent::with_filter("tooltip", none, tooltip))
        .component(SearchableComponent::new("id", move |s: &ItemStack| part(s, true)))
        .component(SearchableComponent::with_filter("tag", none, tag))
        .component(SearchableComponent::new("mod", move |s: &ItemStack| part(s, false)))
        .component(SearchableComponent::with_filter("enchantment", none, enchantment))
        .component(SearchableComponent::with_filter("potion", none, potion_or_effect))
}

fn hover_name(stack: &ItemStack) -> String {
    host(|h| item::hover_name(h, stack)).unwrap_or_default()
}
/// `stackNameSuggestions`.
fn name_suggestion(stack: &ItemStack) -> Option<String> {
    let named = item::component(stack, "minecraft:custom_name").is_some();
    (named || crate::config::ct().gui.autocomplete_shows_regular_names).then(|| hover_name(stack))
}

pub fn default_predicate(stack: &ItemStack, filter: &str) -> bool {
    name(stack, filter)
        || tag(stack, filter)
        || lore(stack, filter)
        || tooltip(stack, filter)
        || enchantment(stack, filter)
        || potion_or_effect(stack, filter)
        || count(stack, filter)
}

fn name(stack: &ItemStack, filter: &str) -> bool {
    hover_name(stack).to_lowercase().contains(&filter.to_lowercase())
}
fn tag(stack: &ItemStack, filter: &str) -> bool {
    let test = |h: &dyn ClientHost| {
        let tags = h.tags().item_tags(stack.item()).unwrap_or_default();
        tags.into_iter().filter_map(|t| h.tags().name(t)).any(|t| t.path().contains(filter))
    };
    host(test) == Some(true)
}
fn lore(stack: &ItemStack, filter: &str) -> bool {
    let Some(Tag::List(lines)) = item::component(stack, "minecraft:lore") else { return false };
    let line = |t: &Tag| host(|h| h.text_from_nbt(t).ok()?).flatten();
    lines.iter().filter_map(line).any(|l| string(&l).to_lowercase().contains(filter))
}
fn tooltip(stack: &ItemStack, filter: &str) -> bool {
    let lines = host(|h| crate::item::tooltip(h, stack));
    lines.into_iter().flatten().any(|l| string(&l).to_lowercase().contains(filter))
}
/// `testLang`.
fn lang(key: &str, filter: &str) -> bool {
    host(|h| h.translate(key)).flatten().is_some_and(|s| s.to_lowercase().contains(filter))
}
fn enchantment(stack: &ItemStack, filter: &str) -> bool {
    let all = host(|h| item::enchantments(h, stack)).unwrap_or_default();
    if all.is_empty() {
        return false;
    }
    let info = host(|h| h.enchantments()).unwrap_or_default();
    all.iter().any(|(id, _)| {
        let id = item::full(id);
        let name = info.iter().find(|e| e.id == id).map(|e| string(&e.description));
        name.is_some_and(|t| t.to_lowercase().contains(filter)) || id.contains(filter)
    })
}
fn potion_or_effect(stack: &ItemStack, filter: &str) -> bool {
    let Some(contents) = item::component(stack, "minecraft:potion_contents") else { return false };
    let contents = item::from_api(contents);
    let c = contents.as_compound();
    if let Some(id) = item::potion(stack) {
        // `Potion.name`: a long or strong one has the plain one's.
        let path = id.split_once(':').map_or("", |p| p.1);
        let plain = path.strip_prefix("long_").or_else(|| path.strip_prefix("strong_")).unwrap_or(path);
        let name = c.map(|c| c.str_or("custom_name", plain)).unwrap_or(plain);
        let item = host(|h| item::id(h, stack)).unwrap_or_default().replace(':', ".");
        if lang(&format!("item.{item}.effect.{name}"), filter) || id.contains(filter) {
            return true;
        }
    }
    let effects = c.map(|c| c.list("custom_effects")).unwrap_or_default();
    effects.iter().filter_map(|e| e.as_compound()).any(|e| {
        let id = item::full(e.str_or("id", ""));
        lang(&format!("effect.{}", id.replace(':', ".")), filter) || id.contains(filter)
    })
}
fn count(stack: &ItemStack, filter: &str) -> bool {
    let n = i64::from(stack.count());
    let than = |s: &str| s.parse::<i32>().ok().map(i64::from);
    let test = |prefix: &str, f: fn(i64, i64) -> bool| filter.strip_prefix(prefix).map(|s| than(s).is_some_and(|v| f(n, v)));
    test(">=", |a, b| a >= b)
        .or_else(|| test(">", |a, b| a > b))
        .or_else(|| test("<=", |a, b| a <= b))
        .or_else(|| test("<", |a, b| a < b))
        .or_else(|| test("=", |a, b| a == b))
        .unwrap_or(false)
}
