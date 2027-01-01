//! What the game's upscale step calls (`src/mixins/upscale.rs`): DLSS where the player turned it on and it can run,
//! otherwise nothing, and the game's own upscaler does the frame.
use crate::library;
use crate::ngx::{Device, Feature, Frame, Ngx, Shape};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst};

/// The device extensions NGX needs. `VK_KHR_buffer_device_address`, the last, is the game's to turn on.
pub const EXTENSIONS: [&str; 4] =
    ["VK_NVX_binary_import", "VK_NVX_image_view_handle", "VK_KHR_push_descriptor", "VK_KHR_buffer_device_address"];

static ENABLED: AtomicBool = AtomicBool::new(false);
static LIBRARY: AtomicU8 = AtomicU8::new(UNCHECKED);
static NOTICES: Mutex<Vec<Notice>> = Mutex::new(Vec::new());

/// What [`LIBRARY`] says of NVIDIA's library.
const UNCHECKED: u8 = 0;
const FETCHING: u8 = 1;
const READY: u8 = 2;
const FAILED: u8 = 3;

/// Something to tell the player.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    Downloading,
    Downloaded,
    Failed(String),
}

fn tell(notice: Notice) {
    eprintln!("dlss_upscaling: {notice:?}");
    NOTICES.lock().unwrap_or_else(|e| e.into_inner()).push(notice);
}

pub fn take_notices() -> Vec<Notice> {
    std::mem::take(&mut *NOTICES.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The player's choice. Turning DLSS on is their agreement to fetch NVIDIA's library, once, and tries again after a failure.
pub fn set_enabled(on: bool) {
    if ENABLED.swap(on, SeqCst) != on {
        let _ = LIBRARY.compare_exchange(FAILED, UNCHECKED, SeqCst, SeqCst);
    }
}

/// Whether DLSS takes this frame. The first time it is wanted, on a graphics device that can run it (its `extensions`),
/// starts fetching the library.
pub fn active(extensions: impl FnOnce() -> Vec<String>) -> bool {
    if !ENABLED.load(SeqCst) {
        return false;
    }
    match LIBRARY.compare_exchange(UNCHECKED, FETCHING, SeqCst, SeqCst) {
        Err(state) => return state == READY,
        Ok(_) => {}
    }
    let done = |result: Result<(), String>| {
        LIBRARY.store(if result.is_ok() { READY } else { FAILED }, SeqCst);
        if let Err(e) = result {
            tell(Notice::Failed(e));
        }
    };
    let extensions = extensions();
    if EXTENSIONS.iter().all(|e| extensions.iter().any(|x| x == e)) {
        std::thread::spawn(move || done(prepare()));
    } else {
        done(Err("it needs Vulkan, ray tracing support and an NVIDIA RTX graphics card".into()));
    }
    false
}

fn prepare() -> Result<(), String> {
    let folder = library::folder().ok_or("no LOCALAPPDATA")?;
    if !library::installed(&folder) {
        tell(Notice::Downloading);
        library::install(&folder)?;
        tell(Notice::Downloaded);
    }
    Ok(())
}

// shortcut: never shut down, a new device leaks the last one's; release it once the game tells mods before a device goes.
/// DLSS on one graphics device.
#[derive(Default)]
pub struct Upscaler {
    ngx: Option<Ngx>,
    feature: Option<(Feature, Shape)>,
    refused: Option<Shape>,
    /// Frames went by without DLSS: its history is old.
    stale: bool,
}

impl Upscaler {
    /// # Safety
    /// The handles are live, outlive the value, and the device has [`EXTENSIONS`].
    pub unsafe fn start(device: Device) -> Self {
        let started = library::folder().ok_or("no LOCALAPPDATA".into()).and_then(|dir| Ngx::start(device, &dir, &dir));
        let ngx = started.map_err(|e| tell(Notice::Failed(e))).ok();
        Self { ngx, ..Self::default() }
    }

    /// DLSS sits this frame out.
    pub fn rest(&mut self) {
        self.stale = true;
    }

    /// Whether DLSS can do this shape at all.
    pub fn accepts(&self, shape: Shape) -> bool {
        self.ngx.is_some() && self.refused != Some(shape)
    }

    /// Whether [`Self::prepare`] must run first.
    pub fn needs(&self, shape: Shape) -> bool {
        self.feature.as_ref().is_none_or(|(_, made)| *made != shape)
    }

    /// Makes the feature for `shape` in `commands`, to submit before [`Self::evaluate`]'s; whether it could.
    ///
    /// # Safety
    /// `commands` is recording on this device, which is idle: the last feature is released here.
    pub unsafe fn prepare(&mut self, commands: u64, shape: Shape) -> bool {
        let Some(ngx) = &self.ngx else { return false };
        if let Some((old, _)) = self.feature.take() {
            ngx.release(old);
        }
        match ngx.create(commands, &shape) {
            Ok(feature) => {
                eprintln!("dlss_upscaling: {shape:?}");
                self.feature = Some((feature, shape));
                true
            }
            Err(e) => {
                self.refused = Some(shape);
                tell(Notice::Failed(e));
                false
            }
        }
    }

    /// Records the upscale; whether it could.
    ///
    /// # Safety
    /// As [`Ngx::evaluate`].
    pub unsafe fn evaluate(&mut self, commands: u64, mut frame: Frame) -> bool {
        let (Some(ngx), Some((feature, shape))) = (&self.ngx, &self.feature) else { return false };
        frame.reset |= std::mem::take(&mut self.stale);
        match ngx.evaluate(commands, feature, &frame) {
            Ok(()) => true,
            Err(e) => {
                self.refused = Some(*shape);
                tell(Notice::Failed(e));
                false
            }
        }
    }
}
