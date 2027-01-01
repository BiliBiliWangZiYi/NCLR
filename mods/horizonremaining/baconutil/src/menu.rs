use super::*;
mod input;
mod render;
pub use input::{click, drag, key};
pub use render::draw;
const RED: u32 = 0xff650500;
const BG: u32 = 0xd51a1a20;
const ON: u32 = 0xffbd3405;
const WHITE: u32 = 0xffffffff;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Modules,
    Config,
    Hud,
    Waypoints,
    ChatHistory,
}

const TABS: [(Tab, &str); 5] = [
    (Tab::Modules, "Modules"),
    (Tab::Config, "Config"),
    (Tab::Hud, "HUD"),
    (Tab::Waypoints, "Points"),
    (Tab::ChatHistory, "Chat"),
];

type Rect = [f32; 4];

#[derive(Clone, Copy)]
enum Hit {
    Tab(Tab),
    Fold(usize),
    Module(Feature),
    Back,
    Toggle(Feature),
    Bind(&'static str),
    ModuleBind(Feature),
    Search,
    Adjust(Adjustment),
    EditDelay,
    Drag,
    ResetHud,
    CopyLine(usize),
    Add,
    Delete(usize),
    CopyPoint(usize),
}

#[derive(Default)]
pub struct Ui {
    hits: Vec<(Rect, Hit)>,
    tab: Tab,
    pub detail: Option<Feature>,
    pub search: String,
    pub typing: bool,
    pub delay: Option<String>,
    pub bind: Option<&'static str>,
    pub folded: [bool; 4],
    pub scroll: i32,
    pub drag: Option<[f32; 2]>,
    pub size: [f32; 2],
    pub notice: String,
}

fn inside([x, y, width, height]: Rect, [mouse_x, mouse_y]: [f32; 2]) -> bool {
    mouse_x >= x && mouse_x < x + width && mouse_y >= y && mouse_y < y + height
}
