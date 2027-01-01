//! WASM compatibility for Wayfinder's map renderer and settings builder.

pub use mod_api::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicTextureFilter { Nearest, Linear }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicTextureAddress { ClampToEdge, Repeat }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DynamicTextureSampler { pub filter: DynamicTextureFilter, pub address: DynamicTextureAddress }
impl DynamicTextureSampler {
    pub fn new(filter: DynamicTextureFilter, address: DynamicTextureAddress) -> Self { Self { filter, address } }
}


#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuiTexturedVertex { pub pos: [f32; 2], pub uv: [f32; 2], pub argb: u32 }
impl GuiTexturedVertex {
    pub fn new(pos: [f32; 2], uv: [f32; 2], argb: u32) -> Self { Self { pos, uv, argb } }
}

static REGION_TEXTURES: LazyLock<Mutex<HashMap<String, (u32, u32, Vec<u8>)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Debug, Default)]
pub struct ClientLivingSnapshot { pub alive: Option<bool> }

pub trait ClientCompat {
    fn client_living_snapshot(&self, entity: EntityRef) -> Option<ClientLivingSnapshot>;
    fn window_size(&self) -> Option<[u32; 2]>;
    fn clipboard_text(&self) -> Option<String>;
    fn set_clipboard_text(&self, text: &str) -> bool;
    fn create_dynamic_texture_with(&mut self, id: &Identifier, w: u32, h: u32, pixels: &[u8], sampler: DynamicTextureSampler) -> Result<(), DynamicTextureError>;
    fn update_dynamic_texture_region(&mut self, id: &Identifier, origin: [u32; 2], size: [u32; 2], pixels: &[u8]) -> Result<(), DynamicTextureError>;
}
impl ClientCompat for dyn ClientHost + '_ {
    fn client_living_snapshot(&self, entity: EntityRef) -> Option<ClientLivingSnapshot> {
        Some(ClientLivingSnapshot { alive: self.living(entity)?.alive(self) })
    }
    fn window_size(&self) -> Option<[u32; 2]> { None }
    fn clipboard_text(&self) -> Option<String> { None }
    fn set_clipboard_text(&self, _text: &str) -> bool { false }
    fn create_dynamic_texture_with(&mut self, id: &Identifier, w: u32, h: u32, pixels: &[u8], _sampler: DynamicTextureSampler) -> Result<(), DynamicTextureError> {
        let result = self.create_dynamic_texture(id, w, h, pixels);
        if result.is_ok() {
            REGION_TEXTURES.lock().unwrap_or_else(|e| e.into_inner()).insert(format!("{id:?}"), (w, h, pixels.to_vec()));
        }
        result
    }
    fn update_dynamic_texture_region(&mut self, id: &Identifier, origin: [u32; 2], size: [u32; 2], pixels: &[u8]) -> Result<(), DynamicTextureError> {
        let key = format!("{id:?}");
        let (w, h, full) = {
            let mut all = REGION_TEXTURES.lock().unwrap_or_else(|e| e.into_inner());
            let Some(entry) = all.get_mut(&key) else { return Err(DynamicTextureError::Unknown); };
            let (w, h, full) = entry;
            let need = (size[0] as usize).checked_mul(size[1] as usize).and_then(|n| n.checked_mul(4)).unwrap_or(usize::MAX);
            if pixels.len() < need || origin[0] + size[0] > *w || origin[1] + size[1] > *h { return Err(DynamicTextureError::Unknown); }
            let row = size[0] as usize * 4;
            for y in 0..size[1] as usize {
                let src = y * row;
                let dst = ((origin[1] as usize + y) * *w as usize + origin[0] as usize) * 4;
                full[dst..dst + row].copy_from_slice(&pixels[src..src + row]);
            }
            (*w, *h, full.clone())
        };
        self.update_dynamic_texture(id, w, h, &full)
    }
}

pub trait DrawCompat {
    fn sprite_triangles(&mut self, name: &str, triangles: &[[GuiTexturedVertex; 3]]) -> bool { false }
}
impl DrawCompat for dyn DrawContext + '_ {}

#[derive(Clone, Debug)]
pub struct BuiltSetting { pub spec: SettingSpec, pub category: Option<String> }

pub struct SettingSpecBuilder { group: String, built: Vec<BuiltSetting> }
impl SettingSpecBuilder {
    pub fn new(_mod_id: &str) -> Self { Self { group: String::new(), built: Vec::new() } }
    pub fn group(&mut self, name: &str, f: impl FnOnce(&mut GroupBuilder)) {
        let mut g = GroupBuilder { group: name.to_owned(), built: Vec::new() };
        f(&mut g);
        self.built.extend(g.built.into_iter().map(|mut b| { b.category = Some(name.to_owned()); b }));
    }
    pub fn build(self) -> Vec<BuiltSetting> { self.built }
}
pub struct GroupBuilder { group: String, built: Vec<BuiltSetting> }
impl GroupBuilder {
    fn label(&self, key: &str) -> String { format!("wayfinder.option.{}.{}", self.group, key) }
    fn push(&mut self, spec: SettingSpec) { self.built.push(BuiltSetting { spec, category: None }); }
    pub fn toggle(&mut self, key: &str, default: bool) { self.push(SettingSpec::toggle(format!("{}.{}", self.group, key), self.label(key), default)); }
    pub fn choice<S: Into<String>>(&mut self, key: &str, options: impl IntoIterator<Item = S>, default: usize) { self.push(SettingSpec::choice(format!("{}.{}", self.group, key), self.label(key), options, default)); }
    pub fn range(&mut self, key: &str, min: f64, max: f64, step: f64, default: f64) { self.push(SettingSpec::range(format!("{}.{}", self.group, key), self.label(key), min, max, step, default)); }
    pub fn color(&mut self, key: &str, default: u32) { self.push(SettingSpec::color(format!("{}.{}", self.group, key), self.label(key), default)); }
}
