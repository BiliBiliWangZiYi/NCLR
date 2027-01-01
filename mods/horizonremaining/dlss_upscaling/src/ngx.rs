//! NVIDIA NGX on Vulkan, loaded at run time from the player's own driver: no NVIDIA file, header or library is part of
//! this mod. Written from NVIDIA's public DLSS SDK (v310.9.16) headers; only what Super Resolution needs.
//! Vulkan handles are plain `u64`s here, so that this crate needs neither the game's graphics library nor another one.
use std::ffi::{c_char, c_void, CStr};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

const SDK_VERSION: u32 = 0x15;
const SUPER_SAMPLING: u32 = 1;
const ENGINE_CUSTOM: u32 = 0;
/// This mod's own NGX project id.
const PROJECT_ID: &CStr = c"b11164f1-b9e3-4110-9aed-26c87a50a319";
const ENGINE_VERSION: &CStr = c"1.0.0";

const FLAG_HDR: i32 = 1 << 0;
const FLAG_MOTION_LOW_RES: i32 = 1 << 1;
const FLAG_DEPTH_INVERTED: i32 = 1 << 3;
const FLAG_AUTO_EXPOSURE: i32 = 1 << 6;

// `std` links kernel32 already; everything else is looked up at run time.
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}
const SEARCH_SYSTEM32: u32 = 0x800;
const SEARCH_DLL_DIR: u32 = 0x100;

pub fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// The address of `name` in `library`, which stays loaded; null where either is missing.
pub fn symbol(library: &Path, name: &CStr) -> *mut c_void {
    let flags = if library.is_absolute() { SEARCH_SYSTEM32 | SEARCH_DLL_DIR } else { SEARCH_SYSTEM32 };
    // Safety: both strings are NUL-terminated and live through the calls.
    unsafe {
        let module = LoadLibraryExW(wide(library).as_ptr(), null_mut(), flags);
        if module.is_null() { null_mut() } else { GetProcAddress(module, name.as_ptr()) }
    }
}

type RegGetValueW =
    unsafe extern "system" fn(isize, *const u16, *const u16, u32, *mut u32, *mut c_void, *mut u32) -> i32;

/// The driver's NGX core, in the places and the order NVIDIA's `nvsdk_ngx_loader.h` gives.
fn core_path() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let read = symbol(Path::new("advapi32.dll"), c"RegGetValueW");
    if read.is_null() {
        return None;
    }
    // Safety: the documented signature.
    let read: RegGetValueW = unsafe { std::mem::transmute(read) };
    const LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
    const REG_SZ_ONLY: u32 = 2;
    [
        (r"SYSTEM\CurrentControlSet\Services\nvlddmkm\NGXCore", "NGXPath"),
        (r"SYSTEM\CurrentControlSet\Services\nvlddmkm\Parameters\NGXCore", "NGXPath"),
        (r"SOFTWARE\NVIDIA Corporation\Global\NGXCore", "FullPath"),
    ]
    .iter()
    .find_map(|(key, value)| {
        let mut text = [0u16; 520];
        let mut bytes = size_of_val(&text) as u32;
        // Safety: `bytes` is the buffer's size; the call terminates the text.
        let status = unsafe {
            read(LOCAL_MACHINE, wide(key).as_ptr(), wide(value).as_ptr(), REG_SZ_ONLY, null_mut(),
                text.as_mut_ptr().cast(), &mut bytes)
        };
        let end = text.iter().position(|&c| c == 0)?;
        let file = PathBuf::from(std::ffi::OsString::from_wide(&text[..end])).join("_nvngx.dll");
        (status == 0 && end > 0 && file.is_file()).then_some(file)
    })
}

#[repr(C)]
struct CommonInfo {
    paths: *const *const u16,
    path_count: u32,
    internal: *mut c_void,
    log_callback: *const c_void,
    log_level: u32,
    log_only_callback: bool,
}

/// `NVSDK_NGX_Resource_VK` holding an image view.
#[repr(C)]
struct Resource {
    view: u64,
    image: u64,
    /// aspect, first level, levels, first layer, layers
    range: [u32; 5],
    format: u32,
    width: u32,
    height: u32,
    kind: u32,
    read_write: bool,
}

/// `NVSDK_NGX_Parameter`: a C++ object whose virtual functions MSVC lays out as 8 `Set`, 8 `Get`, `Reset`, each group in
/// the reverse of its declaration order (checked with `cl` on NVIDIA's header).
#[repr(C)]
struct Parameters {
    table: *const [*const c_void; 17],
}
const SET_POINTER: usize = 0;
const SET_I32: usize = 3;
const SET_U32: usize = 4;
const SET_F32: usize = 6;
const GET_I32: usize = 11;

macro_rules! accessor {
    ($name:ident, $slot:ident, $ty:ty, $ret:ty) => {
        unsafe fn $name(p: *mut Parameters, name: &CStr, value: $ty) -> $ret {
            let f: unsafe extern "C" fn(*mut Parameters, *const c_char, $ty) -> $ret =
                std::mem::transmute((*(*p).table)[$slot]);
            f(p, name.as_ptr(), value)
        }
    };
}
accessor!(set_pointer, SET_POINTER, *mut c_void, ());
accessor!(set_i32, SET_I32, i32, ());
accessor!(set_u32, SET_U32, u32, ());
accessor!(set_f32, SET_F32, f32, ());
accessor!(get_i32, GET_I32, *mut i32, u32);

type Init = unsafe extern "C" fn(
    *const c_char, u32, *const c_char, *const u16, u64, u64, u64, *const c_void, *const c_void, u32, *const CommonInfo,
) -> u32;
type Capabilities = unsafe extern "C" fn(*mut *mut Parameters) -> u32;
type Create = unsafe extern "C" fn(u64, u64, u32, *mut Parameters, *mut *mut c_void) -> u32;
type Evaluate = unsafe extern "C" fn(u64, *const c_void, *const Parameters, *const c_void) -> u32;
type Release = unsafe extern "C" fn(*mut c_void) -> u32;

fn check(call: &str, result: u32) -> Result<(), String> {
    if result & 0xFFF0_0000 == 0xBAD0_0000 { Err(format!("{call} failed (0x{result:08X})")) } else { Ok(()) }
}

/// The game's live Vulkan handles and its `vkGetInstanceProcAddr`.
#[derive(Clone, Copy)]
pub struct Device {
    pub instance: u64,
    pub physical_device: u64,
    pub device: u64,
    pub get_instance_proc_addr: u64,
}

/// One image: its view and image handles, its `VkFormat` and size.
#[derive(Clone, Copy)]
pub struct Image {
    pub view: u64,
    pub image: u64,
    pub format: u32,
    pub size: [u32; 2],
    pub depth: bool,
}

impl Image {
    fn resource(&self, read_write: bool) -> Resource {
        Resource {
            view: self.view,
            image: self.image,
            range: [if self.depth { 2 } else { 1 }, 0, 1, 0, 1],
            format: self.format,
            width: self.size[0],
            height: self.size[1],
            kind: 0,
            read_write,
        }
    }
}

/// What a feature is made for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shape {
    pub render: [u32; 2],
    pub output: [u32; 2],
    /// The colour is linear light.
    pub hdr: bool,
}

/// `NVSDK_NGX_PerfQuality_Value` for the ratio the game renders at.
fn quality(shape: &Shape) -> i32 {
    match shape.output[0] as f32 / shape.render[0].max(1) as f32 {
        r if r >= 2.5 => 3,  // Ultra Performance
        r if r >= 1.85 => 0, // Performance
        r if r >= 1.6 => 1,  // Balanced
        r if r >= 1.2 => 2,  // Quality
        _ => 5,              // DLAA
    }
}

pub struct Frame {
    pub color: Image,
    pub depth: Image,
    /// This frame to the last, in UV.
    pub motion: Image,
    pub output: Image,
    /// In rendered pixels, y down.
    pub jitter: [f32; 2],
    pub reset: bool,
}

pub struct Feature {
    handle: *mut c_void,
    render: [u32; 2],
}

/// NGX started on the game's device.
pub struct Ngx {
    device: u64,
    parameters: *mut Parameters,
    create: Create,
    evaluate: Evaluate,
    release: Release,
}

impl Ngx {
    /// Starts the driver's NGX, which finds `nvngx_dlss.dll` in `dll_dir` and writes its data in `data_dir`.
    ///
    /// # Safety
    /// The handles are live and stay so as long as the value; the device has the extensions NGX needs.
    pub unsafe fn start(device: Device, dll_dir: &Path, data_dir: &Path) -> Result<Self, String> {
        let core = core_path().ok_or("the NVIDIA driver has no NGX")?;
        let get = |name: &CStr| {
            let f = symbol(&core, name);
            if f.is_null() { Err(format!("this NVIDIA driver has no {}", name.to_string_lossy())) } else { Ok(f) }
        };
        let init: Init = std::mem::transmute(get(c"NVSDK_NGX_VULKAN_Init_ProjectID_Ext")?);
        let capabilities: Capabilities = std::mem::transmute(get(c"NVSDK_NGX_VULKAN_GetCapabilityParameters")?);
        let create: Create = std::mem::transmute(get(c"NVSDK_NGX_VULKAN_CreateFeature1")?);
        let evaluate: Evaluate = std::mem::transmute(get(c"NVSDK_NGX_VULKAN_EvaluateFeature")?);
        let release: Release = std::mem::transmute(get(c"NVSDK_NGX_VULKAN_ReleaseFeature")?);

        let gipa: unsafe extern "system" fn(u64, *const c_char) -> *const c_void =
            std::mem::transmute(device.get_instance_proc_addr);
        let gdpa = gipa(device.instance, c"vkGetDeviceProcAddr".as_ptr());
        let (dll_dir, data_dir) = (wide(dll_dir), wide(data_dir));
        let paths = [dll_dir.as_ptr()];
        let common = CommonInfo {
            paths: paths.as_ptr(),
            path_count: 1,
            internal: null_mut(),
            log_callback: null(),
            log_level: 0,
            log_only_callback: false,
        };
        check("NGX init", init(
            PROJECT_ID.as_ptr(), ENGINE_CUSTOM, ENGINE_VERSION.as_ptr(), data_dir.as_ptr(),
            device.instance, device.physical_device, device.device, gipa as *const c_void, gdpa,
            SDK_VERSION, &common,
        ))?;
        let mut parameters = null_mut();
        check("NGX capabilities", capabilities(&mut parameters))?;
        if parameters.is_null() {
            return Err("NGX gave no capabilities".into());
        }
        let ngx = Self { device: device.device, parameters, create, evaluate, release };
        if ngx.capability(c"SuperSampling.Available") != Some(1) {
            return Err(match ngx.capability(c"SuperSampling.NeedsUpdatedDriver") {
                Some(1) => "DLSS needs a newer NVIDIA driver".into(),
                _ => "DLSS is not available on this graphics card".into(),
            });
        }
        Ok(ngx)
    }

    fn capability(&self, name: &CStr) -> Option<i32> {
        let mut value = 0;
        // Safety: NGX's own block, live as long as NGX.
        check("", unsafe { get_i32(self.parameters, name, &mut value) }).ok().map(|()| value)
    }

    /// Records a feature's setup into `commands`, to run before its first [`Self::evaluate`].
    ///
    /// # Safety
    /// `commands` is a recording command buffer of the device.
    pub unsafe fn create(&self, commands: u64, shape: &Shape) -> Result<Feature, String> {
        let p = self.parameters;
        set_u32(p, c"CreationNodeMask", 1);
        set_u32(p, c"VisibilityNodeMask", 1);
        set_u32(p, c"Width", shape.render[0]);
        set_u32(p, c"Height", shape.render[1]);
        set_u32(p, c"OutWidth", shape.output[0]);
        set_u32(p, c"OutHeight", shape.output[1]);
        set_i32(p, c"PerfQualityValue", quality(shape));
        let hdr = if shape.hdr { FLAG_HDR | FLAG_AUTO_EXPOSURE } else { 0 };
        set_i32(p, c"DLSS.Feature.Create.Flags", FLAG_DEPTH_INVERTED | FLAG_MOTION_LOW_RES | hdr);
        set_i32(p, c"DLSS.Enable.Output.Subrects", 0);
        let mut handle = null_mut();
        check("DLSS creation", (self.create)(self.device, commands, SUPER_SAMPLING, p, &mut handle))?;
        Ok(Feature { handle, render: shape.render })
    }

    /// Records one upscale into `commands`.
    ///
    /// # Safety
    /// `commands` is recording; the images are live, the inputs readable by shaders and the output writable (`GENERAL`).
    pub unsafe fn evaluate(&self, commands: u64, feature: &Feature, frame: &Frame) -> Result<(), String> {
        let p = self.parameters;
        let mut images = [
            (c"Color", frame.color.resource(false)),
            (c"Depth", frame.depth.resource(false)),
            (c"MotionVectors", frame.motion.resource(false)),
            (c"Output", frame.output.resource(true)),
        ];
        for (name, image) in &mut images {
            set_pointer(p, name, (image as *mut Resource).cast());
        }
        set_f32(p, c"Jitter.Offset.X", frame.jitter[0]);
        set_f32(p, c"Jitter.Offset.Y", frame.jitter[1]);
        set_f32(p, c"MV.Scale.X", feature.render[0] as f32);
        set_f32(p, c"MV.Scale.Y", feature.render[1] as f32);
        set_i32(p, c"Reset", frame.reset as i32);
        set_u32(p, c"DLSS.Render.Subrect.Dimensions.Width", feature.render[0]);
        set_u32(p, c"DLSS.Render.Subrect.Dimensions.Height", feature.render[1]);
        set_f32(p, c"DLSS.Pre.Exposure", 1.0);
        set_f32(p, c"DLSS.Exposure.Scale", 1.0);
        let result = (self.evaluate)(commands, feature.handle, p, null());
        // `images` ends here and NGX keeps the block: leave no pointer to it.
        for (name, _) in &images {
            set_pointer(p, name, null_mut());
        }
        check("DLSS", result)
    }

    /// # Safety
    /// The graphics card no longer uses `feature`.
    pub unsafe fn release(&self, feature: Feature) {
        (self.release)(feature.handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    /// Numbers printed by `cl` for the SDK's own structures (x64).
    #[test]
    fn layouts_match_the_sdk_headers() {
        assert_eq!((size_of::<CommonInfo>(), offset_of!(CommonInfo, internal), offset_of!(CommonInfo, log_callback)), (40, 16, 24));
        assert_eq!((size_of::<Resource>(), offset_of!(Resource, kind), offset_of!(Resource, read_write)), (56, 48, 52));
    }

    #[test]
    fn modes_follow_the_ratio() {
        let mode = |render| quality(&Shape { render: [render, 1], output: [2560, 1], hdr: false });
        assert_eq!([2560, 1707, 1506, 1280, 853].map(mode), [5, 2, 1, 0, 3]);
    }
}
