//! What another native mod can do that has a plugin for Jade (`IWailaPlugin.registerClient`): one
//! client-side line provider for blocks, and what it may ask and draw.
//!
//! In the other mod's `horizon-mod.toml`: `[dependencies]` + `jade = { version = "^26", optional = true }`,
//! and in a hook of its own `mod_api::if_installed!(host, jade, { jade::register_block(host, &PLUGIN); })`.
use crate::accessor::{Ctx, id};
use crate::ui::{self, Tooltip};
use crate::{client, text};
use mod_api::*;
use std::sync::RwLock;

/// `registerBlockComponent(provider, Block.class)` with `markAsClientFeature(uid)`.
pub struct BlockPlugin {
    /// `getUid`, which is also the option, on by default.
    pub uid: &'static str,
    /// The Java class of the plugin, by which `disabled_plugins.json` names it.
    pub class: &'static str,
    /// The Java class of the provider, for the handler dump.
    pub provider: &'static str,
    /// `appendTooltip`.
    pub run: fn(&Block<'_>, &mut Tip<'_>),
}

pub(crate) struct External {
    pub plugin: &'static BlockPlugin,
    pub provider: client::Provider,
    pub row: crate::entries::Row,
}

static ALL: RwLock<Vec<&'static External>> = RwLock::new(Vec::new());

pub(crate) fn all() -> Vec<&'static External> {
    ALL.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Registers a plugin once; Jade's files are read again if they already were.
pub fn register_block(h: &dyn ClientHost, plugin: &'static BlockPlugin) {
    {
        let mut all = ALL.write().unwrap_or_else(|e| e.into_inner());
        if all.iter().any(|e| e.plugin.uid == plugin.uid) {
            return;
        }
        let provider = client::p(plugin.uid, client::any_block, |c, t| {
            let uid = ui::context_uid();
            let Some(e) = self::all().into_iter().find(|e| uid.as_ref() == Some(&id(e.plugin.uid))) else { return };
            (e.plugin.run)(&Block(c), &mut Tip(t));
        });
        let row = crate::entries::Row::external(plugin.uid);
        all.push(Box::leak(Box::new(External { plugin, provider, row })));
        all.sort_by_key(|e| e.plugin.class);
    }
    if crate::state::with(|_| ()).is_some() {
        crate::cx::scope(h, || crate::reload_plugins(h));
    }
}

/// `BlockAccessor` and `IPluginConfig`.
pub struct Block<'a>(&'a Ctx<'a>);

impl Block<'_> {
    pub fn host(&self) -> &dyn ClientHost {
        self.0.h
    }
    /// `getPosition`.
    pub fn pos(&self) -> Option<[i32; 3]> {
        self.0.a.block().map(|b| b.at.pos)
    }
    /// `getBlock() instanceof AbstractFurnaceBlock`.
    pub fn is_furnace(&self) -> bool {
        self.0.a.block().is_some_and(|b| b.is_furnace())
    }
    /// `getServerData().contains`.
    pub fn has_data(&self, key: &str) -> bool {
        self.0.a.get(key).is_some()
    }
    /// `showDetails`.
    pub fn details(&self) -> bool {
        self.0.a.details
    }
    /// `IPluginConfig.get`.
    pub fn on(&self, key: &str) -> bool {
        self.0.on(key)
    }
    /// `IPluginConfig.getInt`.
    pub fn int(&self, key: &str) -> i32 {
        self.0.int(key)
    }
}

/// `ITooltip`.
pub struct Tip<'a>(&'a mut Tooltip);

impl Tip<'_> {
    /// `add` of a line of `JadeUI.item`.
    pub fn add_items(&mut self, line: Vec<ItemStack>) {
        let item = |mut s: ItemStack| {
            // A stack drawn with more than it may hold keeps its number as text.
            let count = s.count();
            let _ = s.set_count(1);
            let text = (count != 1).then(|| crate::render::human_number(count as f64, "", false, false));
            ui::item(Some(s), 1.0, text)
        };
        self.0.add_line(line.into_iter().map(item).collect());
    }
    /// `setLineMargin(index, DOWN, margin)`.
    pub fn set_line_margin_down(&mut self, index: i32, margin: i32) {
        self.0.set_line_margin(index, false, margin);
    }
    /// `replace(uid, IThemeHelper.get().title(name))`.
    pub fn replace_title(&mut self, uid: &str, name: Text) {
        self.0.replace_text(&id(uid), text::title(name));
    }
}
