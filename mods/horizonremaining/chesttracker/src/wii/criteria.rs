//! `SearchRequest`, the `Criterion` types and their codec.
use crate::config::wii;
use crate::item;
use mod_api::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Criterion {
    AllOf(Vec<Criterion>),
    AnyOf(Vec<Criterion>),
    Enchantment(String, Option<i32>),
    Fluid(String),
    Item(ItemKey),
    ItemTag(String),
    Name(Option<String>),
    Components(Compound),
    Potion(String),
}

fn s(text: &str) -> Tag {
    Tag::String(text.into())
}
fn string(t: Option<&Tag>) -> Option<String> {
    match t? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

impl Criterion {
    pub fn valid(&self, h: &dyn Host) -> bool {
        match self {
            Self::AllOf(all) | Self::AnyOf(all) => !all.is_empty() && all.iter().all(|c| c.valid(h)),
            Self::Item(key) => (*key).id(h) != "minecraft:air",
            Self::Fluid(id) => id != "minecraft:empty",
            Self::ItemTag(tag) => members(h, tag).is_some(),
            _ => true,
        }
    }

    /// `compact`.
    pub fn compact(self) -> Self {
        match self {
            Self::AllOf(mut all) | Self::AnyOf(mut all) if all.len() == 1 => all.remove(0),
            c => c,
        }
    }

    pub fn test(&self, h: &dyn Host, stack: &ItemStack) -> bool {
        match self {
            Self::AllOf(all) => all.iter().all(|c| c.test(h, stack)),
            Self::AnyOf(any) => any.iter().any(|c| c.test(h, stack)),
            Self::Enchantment(id, target) => {
                let found = item::enchantments(h, stack).into_iter().find(|e| e.0 == *id).map(|e| e.1 as i32);
                match target {
                    Some(target) => has_enchantments(h, stack) && *target == found.unwrap_or(0),
                    None => found.is_some_and(|level| level > 0),
                }
            }
            Self::Fluid(id) => item::fluid(h, stack).as_ref() == Some(id),
            Self::Item(key) => stack.item() == *key,
            Self::ItemTag(tag) => members(h, tag).is_some_and(|m| m.contains(&item::id(h, stack))),
            Self::Name(name) => {
                let custom = item::component(stack, "minecraft:custom_name").and_then(|_| stack.display_name_plain(h));
                match (custom, name) {
                    (None, name) => name.is_none(),
                    (Some(_), None) => false,
                    (Some(custom), Some(name)) => custom.to_lowercase().contains(&name.to_lowercase()),
                }
            }
            Self::Components(patch) => item::patch(h, stack) == *patch,
            Self::Potion(id) => item::potion(stack).as_ref() == Some(id),
        }
    }

    /// `Criterion.CODEC`: the type beside the fields.
    pub fn save(&self, h: &dyn Host) -> Tag {
        let list = |all: &[Self]| Tag::List(all.iter().map(|c| c.save(h)).collect());
        let (kind, fields): (&str, Vec<(&str, Tag)>) = match self {
            Self::AllOf(all) => ("all_of", vec![("all_of", list(all))]),
            Self::AnyOf(any) => ("any_of", vec![("any_of", list(any))]),
            Self::Enchantment(id, level) => {
                let mut f = vec![("enchantment", s(id))];
                f.extend(level.map(|l| ("targetLevel", Tag::Int(l))));
                ("enchantment", f)
            }
            Self::Fluid(id) => ("fluid", vec![("fluid", s(id))]),
            Self::Item(key) => ("item", vec![("item", s(&(*key).id(h)))]),
            Self::ItemTag(tag) => ("item_tag", vec![("tag", s(tag))]),
            Self::Name(name) => ("name", name.iter().map(|n| ("name", s(n))).collect()),
            Self::Components(patch) => ("component", vec![("components", Tag::Compound(patch.clone()))]),
            Self::Potion(id) => ("potion_effect", vec![("potion", s(id))]),
        };
        let kind = ("type", s(&format!("whereisit:{kind}")));
        Tag::compound(fields.into_iter().chain([kind]))
    }

    pub fn load(h: &dyn Host, t: &Tag) -> Option<Self> {
        let list = |key: &str| match t.get(key)? {
            Tag::List(l) => l.iter().map(|c| Self::load(h, c)).collect::<Option<Vec<_>>>(),
            _ => None,
        };
        let kind = string(t.get("type"))?;
        Some(match kind.strip_prefix("whereisit:")? {
            "all_of" => Self::AllOf(list("all_of")?),
            "any_of" => Self::AnyOf(list("any_of")?),
            "enchantment" => {
                let level = match t.get("targetLevel") {
                    Some(Tag::Int(v)) => Some(*v),
                    Some(Tag::Short(v)) => Some((*v).into()),
                    Some(Tag::Byte(v)) => Some((*v).into()),
                    _ => None,
                };
                Self::Enchantment(string(t.get("enchantment"))?, level)
            }
            "fluid" => Self::Fluid(string(t.get("fluid"))?),
            "item" => Self::Item(item::key(h, &string(t.get("item"))?)?),
            "item_tag" => Self::ItemTag(string(t.get("tag"))?),
            "name" => Self::Name(string(t.get("name"))),
            "component" => match t.get("components")? {
                Tag::Compound(c) => Self::Components(c.clone()),
                _ => return None,
            },
            "potion_effect" => Self::Potion(string(t.get("potion"))?),
            _ => return None,
        })
    }
}

fn has_enchantments(h: &dyn Host, stack: &ItemStack) -> bool {
    // An unenchanted item has the component too, with nothing in it; only a book has another one.
    item::id(h, stack) != "minecraft:enchanted_book"
        || item::component(stack, "minecraft:stored_enchantments").is_some()
}

/// The items of an item tag.
pub fn members(h: &dyn Host, tag: &str) -> Option<Vec<String>> {
    let tag = h.tags().key(&Identifier::parse(tag).ok()?)?;
    Some(h.tags().items(tag)?.into_iter().map(|i| i.id(h)).collect())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchRequest {
    pub criteria: Vec<Criterion>,
}

impl SearchRequest {
    pub fn has_criteria(&self) -> bool {
        !self.criteria.is_empty()
    }

    pub fn accept(&mut self, h: &dyn Host, criterion: Criterion) {
        if !criterion.valid(h) {
            log::warn!("Invalid criterion: {criterion:?}");
            return;
        }
        match criterion {
            Criterion::AllOf(all) => self.criteria.extend(all),
            c => self.criteria.push(c),
        }
    }

    fn test(&self, h: &dyn Host, stack: &ItemStack) -> bool {
        self.criteria.iter().all(|c| c.test(h, stack))
    }

    /// `SearchRequest.check`.
    pub fn check(&self, h: &dyn Host, stack: &ItemStack) -> bool {
        self.test(h, stack)
            || wii().common.do_nested_search && item::nested(h, stack).iter().any(|inner| self.test(h, inner))
    }

    /// `toTag`.
    pub fn save(&self, h: &dyn Host) -> Tag {
        Tag::List(self.criteria.iter().map(|c| c.save(h)).collect())
    }
    pub fn load(h: &dyn Host, t: &Tag) -> Option<Self> {
        match t {
            Tag::List(l) => l.iter().map(|c| Criterion::load(h, c)).collect::<Option<_>>().map(|criteria| Self { criteria }),
            _ => None,
        }
    }
}

/// `SearchRequestPopulator.Context`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Inventory,
    InventoryPrecise,
    Recipe,
    Favourite,
}

/// `SearchRequestPopulator.addItemStack`.
pub fn from_stack(h: &dyn Host, stack: &ItemStack, context: Context) -> Criterion {
    let mut all = vec![Criterion::Item(stack.item())];
    match context {
        Context::InventoryPrecise => all.push(Criterion::Components(item::patch(h, stack))),
        Context::Favourite => {
            if item::component(stack, "minecraft:custom_name").is_some() {
                all.push(Criterion::Name(Some(crate::item::hover_name(h, stack))));
            }
            let enchantments = item::enchantments(h, stack);
            all.extend(enchantments.into_iter().map(|(id, level)| Criterion::Enchantment(id, Some(level as i32))));
            all.extend(item::potion(stack).map(Criterion::Potion));
        }
        Context::Inventory | Context::Recipe => {}
    }
    Criterion::AllOf(all).compact()
}
