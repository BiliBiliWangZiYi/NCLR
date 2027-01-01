//! The provider table with what it needs from `WailaClientRegistration`, the
//! accessor handlers, and the core plugin.
use crate::accessor::*;
use crate::config::Id;
use crate::names::{component, mod_name_of, mod_name_of_stack, special_id, tag_str};
use crate::render;
use crate::state::cfg;
use crate::text::*;
use crate::ui::{self, Kind, Node, NodeExt, Tooltip};
use crate::{a11y, cx, debug, harvest, universal, vanilla};
use mod_api::*;
use std::sync::RwLock;

pub type Run = fn(&Ctx<'_>, &mut Tooltip);
pub type Icon = fn(&Ctx<'_>, Option<&Node>) -> Option<Node>;

/// One `registerBlockComponent`, `registerEntityComponent` or `register*Icon`.
pub struct Provider {
    pub uid: &'static str,
    pub target: fn(&Ctx<'_>) -> bool,
    pub priority: i32,
    /// `isRequired`: has no switch of its own.
    pub required: bool,
    pub run: Option<Run>,
    pub icon: Option<Icon>,
}

pub const fn p(uid: &'static str, target: fn(&Ctx<'_>) -> bool, run: Run) -> Provider {
    Provider { uid, target, priority: 0, required: false, run: Some(run), icon: None }
}

impl Provider {
    pub const fn at(self, priority: i32) -> Self {
        Self { priority, ..self }
    }
    pub const fn required(self) -> Self {
        Self { required: true, ..self }
    }
    pub const fn icon(self, icon: Icon) -> Self {
        Self { icon: Some(icon), ..self }
    }
    pub const fn icon_only(uid: &'static str, target: fn(&Ctx<'_>) -> bool, icon: Icon) -> Self {
        Self { uid, target, priority: 0, required: false, run: None, icon: Some(icon) }
    }
}

pub fn any_block(c: &Ctx<'_>) -> bool {
    c.a.block().is_some()
}
pub fn any_entity(c: &Ctx<'_>) -> bool {
    c.a.entity().is_some()
}
pub fn any_living(c: &Ctx<'_>) -> bool {
    c.a.entity().is_some_and(|e| e.is_living)
}

pub const NAME: i32 = -10100;

pub static CORE: &[Provider] = &[
    p("jade:object_name", any_block, block_name).at(NAME),
    p("jade:mod_name", any_block, mod_name_line).at(9999).required(),
    p("jade:distance", any_block, distance).at(-4600).required(),
    p("jade:block_face", any_block, block_face).at(NAME + 30),
    p("jade:object_name", any_entity, name_of_entity).at(NAME),
    p("jade:mod_name", any_entity, mod_name_line).at(9999).required(),
    p("jade:distance", any_entity, distance).at(-4600).required(),
];

/// Every provider in registration order: the plugins sorted by class name as Java does.
pub fn all() -> impl Iterator<Item = &'static Provider> {
    let tables = [CORE, a11y::TABLE, debug::TABLE, universal::TABLE, vanilla::TABLE];
    let others = crate::api::all().into_iter().map(|e| &e.provider);
    others.chain(tables.into_iter().flatten()).filter(|p| crate::entries::loaded(p.uid))
}

/// The tooltip order (`PriorityStore.getSortedList`).
pub static ORDER: RwLock<Vec<Id>> = RwLock::new(Vec::new());

fn sorted(c: &Ctx<'_>) -> Vec<(Id, &'static Provider)> {
    let order = ORDER.read().unwrap_or_else(|e| e.into_inner());
    // `AccessorClientHandler.isEnabled`.
    let access = c.cfg.accessibility.enable_accessibility_plugin;
    let on = |p: &&Provider| {
        (access || !p.uid.starts_with("jade_access:")) && (p.required || c.on(p.uid)) && (p.target)(c)
    };
    let mut out: Vec<(usize, Id, &Provider)> = all()
        .filter(on)
        .map(|p| {
            let id = id(p.uid);
            (order.iter().position(|o| *o == id).unwrap_or(usize::MAX), id, p)
        })
        .collect();
    out.sort_by_key(|p| p.0);
    out.into_iter().map(|p| (p.1, p.2)).collect()
}

/// `gatherComponents`; `lite` puts the body into `dummy`.
pub fn gather(c: &Ctx<'_>, tooltip: &mut Tooltip, mut dummy: Option<&mut Tooltip>, priority: &dyn Fn(&Id) -> i32) {
    for (id, p) in sorted(c) {
        let Some(run) = p.run else { continue };
        let to = match &mut dummy {
            Some(d) if priority(&id).abs() <= 5000 => &mut **d,
            _ => &mut *tooltip,
        };
        ui::set_context_uid(Some(id));
        run(c, to);
        ui::set_context_uid(None);
    }
}

fn icons(c: &Ctx<'_>, mut icon: Option<Node>) -> Option<Node> {
    for (_, p) in sorted(c) {
        let new = p.icon.and_then(|f| f(c, icon.as_ref())).filter(|n| !is_empty(n));
        icon = new.or(icon);
    }
    icon
}

/// `JadeUI.isEmptyElement`.
fn is_empty(n: &Node) -> bool {
    matches!(&n.borrow().kind, Kind::Item { stack: None, .. })
}

/// `getIcon` of both handlers.
pub fn icon(c: &Ctx<'_>) -> Option<Node> {
    match &c.a.what {
        What::Empty => None,
        What::Block(b) => {
            if c.h.block_states().is_air(b.state) == Some(true) {
                return None;
            }
            let mut icon = c.picked().map(|s| ui::item(Some(s), 1.0, None));
            icon = icon.or_else(|| block_stack(c.h, b.state.block()).map(|s| ui::item(Some(s), 1.0, None)));
            icons(c, icon.or_else(|| liquid(b)))
        }
        What::Entity(e) => {
            let icon = if e.is("item") {
                item_of(c.h, e, view(c))
            } else {
                let egg = |s: &ItemStack| e.is_living && s.item().id(c.h).ends_with("_spawn_egg");
                c.picked().filter(|s| !egg(s))
            };
            icons(c, icon.map(|s| ui::item(Some(s), 1.0, None)))
        }
    }
}

/// `ClientProxy.elementFromLiquid`.
fn liquid(b: &BlockAcc) -> Option<Node> {
    if !matches!(b.id.as_str(), "minecraft:water" | "minecraft:lava") {
        return None;
    }
    Some(ui::fluid(ui::Fluid { id: b.id.clone(), amount: 81000, components: None }))
}

pub fn block_stack(h: &dyn ClientHost, b: BlockKey) -> Option<ItemStack> {
    h.block_item(b).map(ItemStack::of).filter(|s| holds(h, s))
}

/// `!ItemStack.isEmpty`; a block without an item, such as water, gives air.
pub fn holds(h: &dyn Host, s: &ItemStack) -> bool {
    s.count() > 0 && s.item().id(h) != "minecraft:air"
}

/// The stack of an item entity; a client has it from the saved data the server sent.
pub fn item_of(h: &dyn Host, e: &EntityAcc, view: Option<&Tag>) -> Option<ItemStack> {
    let sent = || match view?.get("Item")? {
        Tag::Compound(c) => ItemStack::from_saved_nbt(h, c),
        _ => None,
    };
    h.item_entity(e.entity).and_then(|i| i.stack(h)).or_else(sent)
}

/// The entity's saved data in the server's answer.
fn view<'a>(c: &'a Ctx<'_>) -> Option<&'a Tag> {
    c.a.get("$nbt")
}

/// `shouldDisplay` of both handlers.
pub fn should_display(c: &Ctx<'_>) -> bool {
    let g = &c.cfg.general;
    match &c.a.what {
        What::Empty => false,
        What::Block(_) => g.display_blocks,
        What::Entity(e) => {
            // Shown until the server says that there is no item.
            let item = || view(c).is_none() || item_of(c.h, e, view(c)).is_some();
            let boss = || {
                e.any(&["ender_dragon", "wither"])
                    || c.h.entity_type_in_tag(&e.kind, "c:bosses")
            };
            g.display_entities && (g.display_bosses || !boss()) && (!e.is("item") || item())
        }
    }
}

pub fn clone_item(c: &Ctx<'_>, b: &BlockAcc) -> Option<ItemStack> {
    let real = c.h.client_session().client_level().and_then(|l| l.block_state(c.h, b.at.pos));
    // Camouflaged and hidden blocks are asked for their own item.
    if real == Some(b.state) { c.n.clone_item().filter(|s| holds(c.h, s)) } else { block_stack(c.h, b.state.block()) }
}

/// The block's translation key.
pub fn block_key(id: &str) -> String {
    format!("block.{}", id.replace([':', '/'], "."))
}

pub fn block_text(id: &str) -> Text {
    tr(&block_key(id), [])
}

pub fn type_text(kind: &str) -> Text {
    tr(&format!("entity.{}", kind.replace([':', '/'], ".")), [])
}

pub fn hover(h: &dyn Host, s: &ItemStack) -> Text {
    h.hover_name_text(s).unwrap_or_else(|_| tr(&format!("item.{}", s.item().id(h).replace(':', ".")), []))
}

/// `ObjectNameProvider.getEntityName(entity, false)`; works on both sides.
pub fn entity_name(h: &dyn Host, e: &EntityAcc, view: Option<&Tag>) -> Option<Text> {
    Some(e.entity.custom_name(h).ok().flatten().unwrap_or_else(|| plain_name(h, e, view)))
}

/// The item of an item display in its saved data.
pub fn shown_item(h: &dyn Host, view: Option<&Tag>) -> Option<ItemStack> {
    match view?.get("item")? {
        Tag::Compound(c) => ItemStack::from_saved_nbt(h, c),
        _ => None,
    }
}

/// The block of a block display in its saved data, if it is not air.
pub fn shown_block(view: Option<&Tag>) -> Option<String> {
    block_in(view?.get("block_state")?)
}

fn block_in(state: &Tag) -> Option<String> {
    let id = tag_str(state).or_else(|| state.get("Name").and_then(tag_str))?;
    let id = id.split('[').next().unwrap_or_default().to_string();
    (!id.ends_with(":air")).then_some(id)
}

fn plain_name(h: &dyn Host, e: &EntityAcc, view: Option<&Tag>) -> Text {
    let named = match e.path() {
        "player" => e.entity.name(h).map(lit),
        "villager" => Some(type_text(&e.kind)),
        "item" => item_of(h, e, view).map(|s| hover(h, &s)),
        "item_display" => shown_item(h, view).map(|s| hover(h, &s)),
        "block_display" => shown_block(view).map(|id| block_text(&id)),
        // `FallingBlockEntity.getTypeName`.
        "falling_block" => view.and_then(|v| block_in(v.get("BlockState")?)).map(|id| {
            tr("entity.minecraft.falling_block_type", [block_text(&id)])
        }),
        _ => None,
    };
    named.unwrap_or_else(|| type_text(&e.kind))
}

/// `getEntityName(entity, true)`.
fn detailed_name(h: &dyn ClientHost, e: &EntityAcc, view: Option<&Tag>) -> Text {
    let mut custom = e.entity.custom_name(h).ok().flatten();
    let mut display = plain_name(h, e, view);
    if custom.as_ref().is_some_and(|c| cx::string(c) == cx::string(&display)) {
        display = custom.take().unwrap_or(display);
    }
    if !e.any(&["player", "villager"]) {
        let ty = type_text(&e.kind);
        if cx::string(&display) != cx::string(&ty) {
            display = tr("jade.typeNameEntity", [display, ty]);
        }
    }
    match custom {
        Some(c) => tr("jade.customNameEntity", [c, display]),
        None => display,
    }
}

/// `addName`.
fn add_name(t: &mut Tooltip, name: Text) {
    let name = title(name);
    let inline = cfg().overlay.icon_mode == crate::config::IconMode::Inline;
    let stack = t.icon.as_ref().filter(|_| inline).and_then(|i| match &i.borrow().kind {
        Kind::Item { stack, .. } => stack.clone(),
        _ => None,
    });
    match stack {
        Some(s) => {
            t.add(ui::small_item(Some(s)).tag(id("jade:root_icon")));
            t.append_text(name);
        }
        None => t.add_text(name),
    }
}

fn block_name(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block() else { return };
    let name = match &c.a.rep {
        Some(rep) => Some(hover(c.h, rep)),
        None => c.a.get("jade:object_name").and_then(|n| c.h.text_from_nbt(n).ok().flatten()),
    };
    let name = name.unwrap_or_else(|| {
        let key = block_key(&b.id);
        if has(&key) {
            return tr(&key, []);
        }
        c.picked().map_or_else(|| lit(key), |s| hover(c.h, &s))
    });
    add_name(t, name);
}

/// Whether the accessibility plugin and one of its switches are on.
pub fn access_on(c: &Ctx<'_>, key: &str) -> bool {
    c.cfg.accessibility.enable_accessibility_plugin && c.on(key)
}

fn name_of_entity(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(e) = c.a.entity() else { return };
    let name = if let Some(rep) = &c.a.rep {
        hover(c.h, rep)
    } else if access_on(c, "jade_access:entity") {
        detailed_name(c.h, e, c.a.get("$nbt"))
    } else {
        entity_name(c.h, e, c.a.get("$nbt")).unwrap_or_else(|| type_text(&e.kind))
    };
    add_name(t, name);
}

/// `ModIdentification.getModName(Entity)`.
fn mod_name_of_entity(c: &Ctx<'_>, e: &EntityAcc) -> String {
    let stack = |s: Option<ItemStack>| s.map(|s| mod_name_of_stack(&s));
    let special = match e.path() {
        "painting" => c.nbt_str("variant").map(|v| mod_name_of(&v)),
        "item" => stack(item_of(c.h, e, view(c))),
        "falling_block" => {
            let state = c.nbt("BlockState");
            state.and_then(|s| s.get("Name")).and_then(tag_str).map(|n| mod_name_of(&n))
        }
        "villager" => {
            c.nbt("VillagerData").and_then(|v| v.get("profession")).and_then(tag_str).map(|p| mod_name_of(&p))
        }
        "item_display" => stack(shown_item(c.h, c.a.get("$nbt"))),
        _ => None,
    };
    special.unwrap_or_else(|| mod_name_of(&e.kind))
}

/// `ThemeHelper.modName`.
pub fn mod_name_text(name: &str) -> Text {
    let mut text = lit(name);
    let own = render::theme().and_then(|t| t.mod_name_style.as_ref().map(style_of)).unwrap_or_default();
    text.style = apply_style(own, style_of(&cfg().item_mod_name_style));
    text
}

fn mod_name_line(c: &Ctx<'_>, t: &mut Tooltip) {
    let mode = c.mode("jade:mod_name");
    if mode == "OFF" {
        return;
    }
    let name = match (&c.a.what, &c.a.rep) {
        (What::Entity(e), _) => mod_name_of_entity(c, e),
        (_, Some(rep)) => mod_name_of_stack(rep),
        (What::Block(b), None) => mod_name_of(&b.id),
        _ => return,
    };
    if !name.is_empty() {
        t.add(render::scaled(render::text(mod_name_text(&name)), if mode == "SMALLER" { 0.75 } else { 1.0 }));
    }
}

/// `DistanceProvider.xyz`.
pub fn xyz(pos: [i32; 3]) -> Node {
    const COLORS: [u32; 6] = [0xef9a9a, 0xa5d6a7, 0x90caf9, 0xb02a37, 0x198754, 0x0a58ca];
    let light = if render::theme().is_some_and(|t| t.light) { 3 } else { 0 };
    let part = |i: usize| colored(lit(pos[i].to_string()), COLORS[i + light]);
    let said = [0, 1, 2].map(|i| Arg::S(narrate_number(pos[i])));
    let said = lit(format_string("narration.jade.blockpos", &said));
    render::text(tr("jade.blockpos", [part(0), part(1), part(2)])).narrate(said)
}

fn eye(c: &Ctx<'_>) -> Option<[f64; 3]> {
    c.h.camera().map(|c| c.position)
}

fn distance(c: &Ctx<'_>, t: &mut Tooltip) {
    let pos = match &c.a.what {
        What::Block(b) => b.at.pos,
        What::Entity(e) => match e.entity.block_position(c.h) {
            Some(p) => p,
            None => return,
        },
        What::Empty => return,
    };
    let eyes = c.h.local_player().and_then(|p| p.entity().eye_position(c.h)).or_else(|| eye(c));
    let far = c.on("jade:distance").then(|| {
        let d = eyes.zip(c.a.point()).map_or(0.0, |(a, b)| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt());
        render::rounded(d, 1)
    });
    let said = |d: &str| lit(format_string("narration.jade.distance", &[d.into()]));
    if c.on("jade:coordinates") {
        let ctrl = c.h.modifiers().bits & 2 != 0;
        let from = eyes.filter(|_| c.on("jade:coordinates.rel") && ctrl);
        let origin = from.map_or([0; 3], |e| e.map(|v| v.floor() as i32));
        t.add(xyz(std::array::from_fn(|i| pos[i] - origin[i])));
        if let Some(d) = far {
            t.append(render::text(tr("jade.distance1", [lit(d.clone())])).narrate(said(&d)));
        }
    } else if let Some(d) = far {
        t.add(render::text(tr("jade.distance2", [lit(d.clone())])).narrate(said(&d)));
    }
}

/// `BlockFaceProvider.directionName`.
pub fn direction_name(d: &str) -> Text {
    tr(&format!("jade.{d}"), [])
}

fn block_face(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block() else { return };
    let face = render::text(tr("jade.blockFace", [direction_name(b.side())]));
    t.replace(&id("jade:object_name"), |mut lists| {
        if let Some(l) = lists.last_mut() {
            l.push(face);
        }
        lists
    });
}

/// `RegistryNameProvider`'s id of a server-side block or entity.
pub fn rep_id(c: &Ctx<'_>) -> Option<String> {
    c.a.rep.as_ref().and_then(special_id)
}

/// The enchantment lines `STORED_ENCHANTMENTS` adds to a tooltip.
pub fn stored_enchantments(h: &dyn ClientHost, s: &ItemStack) -> Vec<Text> {
    if component(s, "minecraft:stored_enchantments").is_none() {
        return Vec::new();
    }
    lines(h, s).into_iter().skip(1).take(s.stored_enchantments().len()).collect()
}

/// `getTooltipLines(context, null, NORMAL)`, the name first.
pub fn lines(h: &dyn ClientHost, s: &ItemStack) -> Vec<Text> {
    let all = ItemResource::of(s).tooltip(h, false, false).unwrap_or_default();
    let texts = all.into_iter().filter_map(|l| match l {
        TooltipElement::Text(t, _) => Some(t),
        _ => None,
    });
    texts.collect()
}

pub fn harvest_line(c: &Ctx<'_>, t: &mut Tooltip) {
    harvest::append(c, t);
}
