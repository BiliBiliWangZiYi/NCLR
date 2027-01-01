//! Client dynamic textures used for the map view and the minimap image.

use mod_api::{ClientHost, DynamicTextureError, Identifier};
use crate::compat::{ClientCompat as _, DynamicTextureAddress, DynamicTextureFilter, DynamicTextureSampler};

pub const FAR_MAP_TEXTURE_ID: &str = "wayfinder:far_map";
pub const FAR_MINIMAP_TEXTURE_ID: &str = "wayfinder:far_minimap";
pub const UI_ICONS_TEXTURE_ID: &str = "wayfinder:ui_icons";
pub const MARKERS_TEXTURE_ID: &str = "wayfinder:markers";
pub const MOB_ICONS_TEXTURE_ID: &str = "wayfinder:mob_icons";

pub fn ui_icons_pixels() -> &'static [u8] {
    static CELL: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    CELL.get_or_init(crate::embedded_sheets::build_ui_icons_sheet)
}

pub fn markers_pixels() -> &'static [u8] {
    static CELL: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    CELL.get_or_init(crate::embedded_sheets::build_markers_sheet)
}

/// One mod-owned dynamic texture and its CPU pixels.
pub struct DynamicTexture {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub dirty: bool,
    uploaded: bool,
    filter: DynamicTextureFilter,
    pub error: Option<String>,
}

impl DynamicTexture {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            width: 0,
            height: 0,
            pixels: Vec::new(),
            dirty: false,
            uploaded: false,
            filter: DynamicTextureFilter::Nearest,
            error: None,
        }
    }

    fn expected_bytes(width: u32, height: u32) -> Option<usize> {
        (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
    }

    /// Resize the CPU image (drops old pixels when the size changed). Returns true when changed.
    pub fn ensure_size(&mut self, width: u32, height: u32) -> bool {
        if width == 0 || height == 0 {
            return false;
        }
        let Some(expected) = Self::expected_bytes(width, height) else {
            return false;
        };
        if self.width == width && self.height == height && self.pixels.len() == expected {
            return false;
        }
        self.width = width;
        self.height = height;
        self.pixels.clear();
        self.pixels.resize(expected, 0);
        self.dirty = true;
        true
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Fill a fixed-size texture once from embedded pixels and upload it.
    pub fn ensure_embedded(&mut self, host: &mut dyn ClientHost, side: u32, pixels: &[u8]) {
        self.ensure_embedded_with(host, side, pixels, DynamicTextureFilter::Nearest);
    }

    /// Fill a fixed-size texture once from embedded pixels and upload it with linear filtering
    /// so downscaled moving icons avoid nearest-neighbor shimmer.
    pub fn ensure_embedded_linear(&mut self, host: &mut dyn ClientHost, side: u32, pixels: &[u8]) {
        self.ensure_embedded_with(host, side, pixels, DynamicTextureFilter::Linear);
    }

    fn ensure_embedded_with(
        &mut self,
        host: &mut dyn ClientHost,
        side: u32,
        pixels: &[u8],
        filter: DynamicTextureFilter,
    ) {
        if !host.playing() {
            return;
        }
        let Some(expected) = Self::expected_bytes(side, side) else {
            return;
        };
        if pixels.len() != expected {
            return;
        }
        if self.uploaded && self.width == side && self.height == side && self.filter == filter {
            return;
        }
        self.ensure_size(side, side);
        self.pixels.clear();
        self.pixels.extend_from_slice(pixels);
        self.dirty = true;
        self.upload_with(host, filter);
    }

    /// Push changed pixels to the GPU with linear filtering and edge clamping.
    pub fn upload_linear(&mut self, host: &mut dyn ClientHost) -> bool {
        self.upload_with(host, DynamicTextureFilter::Linear)
    }

    fn upload_with(&mut self, host: &mut dyn ClientHost, filter: DynamicTextureFilter) -> bool {
        if !self.dirty || self.width == 0 || self.height == 0 {
            return false;
        }
        let Some(expected) = Self::expected_bytes(self.width, self.height) else {
            self.dirty = false;
            return false;
        };
        if self.pixels.len() != expected {
            self.dirty = false;
            return false;
        }
        let Ok(identifier) = Identifier::parse(&self.id) else {
            self.error = Some(format!("invalid texture id {}", self.id));
            self.dirty = false;
            return false;
        };
        if self.uploaded && self.filter != filter {
            let _ = host.free_dynamic_texture(&identifier);
            self.uploaded = false;
        }
        self.filter = filter;
        let create = |host: &mut dyn ClientHost,
                      id: &Identifier,
                      w: u32,
                      h: u32,
                      px: &[u8]|
         -> Result<(), DynamicTextureError> {
            match filter {
                DynamicTextureFilter::Linear => {
                    let sampler = crate::compat::DynamicTextureSampler::new(
                        DynamicTextureFilter::Linear,
                        crate::compat::DynamicTextureAddress::ClampToEdge,
                    );
                    host.create_dynamic_texture_with(id, w, h, px, sampler)
                }
                DynamicTextureFilter::Nearest => host.create_dynamic_texture(id, w, h, px),
            }
        };
        let result = if self.uploaded {
            host.update_dynamic_texture(&identifier, self.width, self.height, &self.pixels)
        } else {
            create(host, &identifier, self.width, self.height, &self.pixels)
        };
        match result {
            Ok(()) => {
                self.uploaded = true;
                self.dirty = false;
                self.error = None;
                true
            }
            Err(DynamicTextureError::Unknown) if self.uploaded => {
                // Recreate once immediately after a renderer reload.
                self.uploaded = false;
                match create(host, &identifier, self.width, self.height, &self.pixels) {
                    Ok(()) => {
                        self.uploaded = true;
                        self.dirty = false;
                        self.error = None;
                        true
                    }
                    Err(e) => {
                        self.error = Some(format!("dynamic texture {}: {e:?}", self.id));
                        self.dirty = true;
                        false
                    }
                }
            }
            Err(DynamicTextureError::NameTaken) => {
                match host.update_dynamic_texture(
                    &identifier,
                    self.width,
                    self.height,
                    &self.pixels,
                ) {
                    Ok(()) => {
                        self.uploaded = true;
                        self.dirty = false;
                        self.error = None;
                        true
                    }
                    Err(e) => {
                        self.error = Some(format!("dynamic texture {}: {e:?}", self.id));
                        self.dirty = true;
                        false
                    }
                }
            }
            Err(DynamicTextureError::OverBudget) => {
                // Keep dirty so the next frame retries once GPU copy budget clears.
                self.dirty = true;
                false
            }
            Err(error) => {
                self.error = Some(format!("dynamic texture {}: {error:?}", self.id));
                self.dirty = false;
                false
            }
        }
    }

    pub fn release(&mut self, host: &mut dyn ClientHost) {
        if !self.uploaded {
            return;
        }
        if let Ok(identifier) = Identifier::parse(&self.id) {
            let _ = host.free_dynamic_texture(&identifier);
        }
        self.uploaded = false;
    }
}
