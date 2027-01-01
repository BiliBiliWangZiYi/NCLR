//! `ButtonPositionMap`, `ButtonPosition`, `PositionUtils`, `RectangleUtils` and `PositionExporter`.
use super::gfx::colored;
use crate::json::J;
use crate::nbt::{Compound, Tag};
use crate::util::{lit, tr, tr_with};
use mod_api::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const SIZE: i32 = 9;
const SCREEN_MARGIN: i32 = 2;
const USER_PATH: &str = "chesttracker/user_button_positions.dat";

/// `ScreenRectangle`: x, y, width, height.
pub type Rect = [i32; 4];

macro_rules! align {
    ($name:ident: $($v:ident $s:literal)*) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub enum $name { $($v,)* }
        impl $name {
            fn name(self) -> &'static str {
                match self { $(Self::$v => $s,)* }
            }
            fn of(s: &str) -> Option<Self> {
                Some(match s { $($s => Self::$v,)* _ => return None })
            }
        }
    };
}
align!(Horizontal: ScreenLeft "screen_left" ScreenRight "screen_right" LeftWithRecipe "left_with_recipe" Left "left" Right "right");
align!(Vertical: ScreenTop "screen_top" ScreenBottom "screen_bottom" Top "top" Bottom "bottom");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub x_align: Horizontal,
    pub x: i32,
    pub y_align: Vertical,
    pub y: i32,
}
const FALLBACK: Position = Position { x_align: Horizontal::Right, x: 14, y_align: Vertical::Top, y: 5 };

/// What the button needs of its `AbstractContainerScreen`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parent {
    /// `getClass().getCanonicalName()`.
    pub class: String,
    pub screen: [i32; 2],
    /// `leftPos`, `topPos`, `imageWidth`, `imageHeight`.
    pub at: Rect,
    pub recipe_book: bool,
    pub slots: Vec<[i32; 2]>,
}
impl Parent {
    fn recipe_width(&self) -> i32 {
        if self.recipe_book { 147 + 33 } else { 0 }
    }
}

impl Position {
    pub fn place(&self, p: &Parent) -> [i32; 2] {
        let ([w, h], [left, top, width, height]) = (p.screen, p.at);
        let x = match self.x_align {
            Horizontal::ScreenLeft => self.x,
            Horizontal::ScreenRight => w - self.x,
            Horizontal::LeftWithRecipe => left - p.recipe_width() + self.x,
            Horizontal::Left => left + self.x,
            Horizontal::Right => left + width - self.x,
        };
        let y = match self.y_align {
            Vertical::ScreenTop => self.y,
            Vertical::ScreenBottom => h - self.y,
            Vertical::Top => top + self.y,
            Vertical::Bottom => top + height - self.y,
        };
        within(p, x, y)
    }
    fn to_nbt(self) -> Tag {
        let mut c = Compound::new();
        c.put_str("x_align", self.x_align.name()).put_int("x_offset", self.x);
        c.put_str("y_align", self.y_align.name()).put_int("y_offset", self.y);
        Tag::Compound(c)
    }
    fn from_nbt(t: &Tag) -> Option<Self> {
        let c = t.as_compound()?;
        let int = |k: &str| c.get(k)?.as_f64().map(|v| v as i32);
        Some(Self {
            x_align: Horizontal::of(c.get("x_align")?.as_str()?)?,
            x: int("x_offset")?,
            y_align: Vertical::of(c.get("y_align")?.as_str()?)?,
            y: int("y_offset")?,
        })
    }
    fn to_json(self) -> J {
        J::Obj(vec![
            ("x_align".into(), J::s(self.x_align.name())),
            ("x_offset".into(), J::int(self.x)),
            ("y_align".into(), J::s(self.y_align.name())),
            ("y_offset".into(), J::int(self.y)),
        ])
    }
    fn from_json(j: &J) -> Option<Self> {
        Some(Self {
            x_align: Horizontal::of(j.get("x_align")?.str()?)?,
            x: j.get("x_offset")?.i32()?,
            y_align: Vertical::of(j.get("y_align")?.str()?)?,
            y: j.get("y_offset")?.i32()?,
        })
    }
}
/// `Mth.clamp`, which lets the lower end win.
fn clamp(v: i32, min: i32, max: i32) -> i32 {
    if v < min { min } else { v.min(max) }
}
fn within(p: &Parent, x: i32, y: i32) -> [i32; 2] {
    let one = |v: i32, size: i32| clamp(v, SCREEN_MARGIN, size - SCREEN_MARGIN - SIZE);
    [one(x, p.screen[0]), one(y, p.screen[1])]
}

// ---- ButtonPositionMap -------------------------------------------------------

#[derive(Default)]
struct Maps {
    datapack: Option<HashMap<String, Position>>,
    user: Option<BTreeMap<String, Position>>,
}
thread_local!(static MAPS: RefCell<Maps> = RefCell::default());

/// A reload of the resource packs.
pub fn reloaded() {
    MAPS.with_borrow_mut(|m| m.datapack = None);
}
/// `InventoryButtonPositionLoader.load`.
fn load_datapack(h: &dyn ClientHost) -> HashMap<String, Position> {
    let mut out = HashMap::new();
    let read = |bytes: &[u8]| -> Result<(Vec<String>, Position), String> {
        let j = J::parse(&String::from_utf8_lossy(bytes))?;
        let names = j.get("class_names").and_then(J::arr).ok_or("No key class_names")?;
        let names = names.iter().map(|n| n.str().map(str::to_owned).ok_or("Not a string")).collect::<Result<_, _>>()?;
        Ok((names, j.get("position").and_then(Position::from_json).ok_or("No valid position")?))
    };
    for file in h.list_resources(PackType::ClientResources, "chesttracker_button_positions", ".json") {
        let Some(bytes) = h.resource(PackType::ClientResources, &file) else { continue };
        match read(&bytes) {
            Ok((names, position)) => out.extend(names.into_iter().map(|n| (n, position))),
            Err(e) => log::error!("Couldn't read button positions from {file}: {e}"),
        }
    }
    out
}
fn load_user() -> BTreeMap<String, Position> {
    let decode = |c: &Compound| {
        let one = |(k, t): &(String, Tag)| Position::from_nbt(t).map(|p| (k.clone(), p)).ok_or(format!("Not a position: {k}"));
        c.0.iter().map(one).collect::<Result<_, String>>()
    };
    crate::storage::load_nbt(Path::new(USER_PATH), decode).unwrap_or_default()
}
fn user<R>(f: impl FnOnce(&mut BTreeMap<String, Position>) -> R) -> R {
    MAPS.with_borrow_mut(|m| f(m.user.get_or_insert_with(load_user)))
}
fn save_user() {
    let c = user(|u| Compound(u.iter().map(|(k, p)| (k.clone(), p.to_nbt())).collect()));
    crate::storage::save_nbt(Path::new(USER_PATH), &c);
}
/// The class names with a place of your own.
pub fn user_positions() -> Vec<(String, Position)> {
    user(|u| u.iter().map(|(k, p)| (k.clone(), *p)).collect())
}
pub fn remove_user(class: &str) {
    if user(|u| u.remove(class)).is_some() {
        save_user();
    }
}
fn datapack(h: &dyn ClientHost, class: &str) -> Option<Position> {
    if MAPS.with_borrow(|m| m.datapack.is_none()) {
        let loaded = load_datapack(h);
        MAPS.with_borrow_mut(|m| m.datapack = Some(loaded));
    }
    MAPS.with_borrow(|m| m.datapack.as_ref()?.get(class).copied())
}
pub fn save(h: &dyn ClientHost, class: &str, position: Position) {
    let default = datapack(h, class);
    user(|u| {
        if default == Some(position) {
            u.remove(class);
        } else {
            u.insert(class.to_owned(), position);
        }
    });
    save_user();
}
pub fn position_for(h: &dyn ClientHost, class: &str) -> Position {
    user(|u| u.get(class).copied())
        .or_else(|| datapack(h, class))
        .or_else(|| datapack(h, "DEFAULT"))
        .unwrap_or(FALLBACK)
}

/// `PositionExporter.export`.
pub fn export(class: &str, position: Position) {
    let toast = |message: Text| {
        crate::later(crate::Later::Toast(crate::toast::dark("chesttracker", tr("chesttracker.title"), message)));
    };
    let json = J::Obj(vec![
        ("class_names".into(), J::Arr(vec![J::s(class)])),
        ("position".into(), position.to_json()),
    ]);
    let name = class.rsplit('.').next().unwrap_or(class);
    let path: PathBuf = export_path().join(format!("{name}.json"));
    let write = std::fs::create_dir_all(export_path()).and_then(|()| std::fs::write(&path, json.compact()));
    match write {
        Ok(()) => {
            let shown = colored(lit(path.display().to_string()), "gold");
            toast(tr_with("chesttracker.inventoryButton.export.toast", [shown]));
        }
        Err(e) => {
            toast(colored(tr("chesttracker.inventoryButton.export.errorToast"), "red"));
            log::error!("Error exporting button position: {e}");
        }
    }
}
pub fn export_path() -> PathBuf {
    Path::new("chesttracker").join("export")
}

// ---- RectangleUtils ----------------------------------------------------------

const LIMIT: i32 = 100;
const BORDER_EXTENSION: i32 = 8;
const PADDING: i32 = 4;
const MARGIN: i32 = 2;
/// The directions of `ScreenDirection`, in its order.
#[derive(Clone, Copy)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

pub fn encompassing(all: &[Rect]) -> Rect {
    let Some(first) = all.first() else { return [0; 4] };
    let (mut a, mut b) = ([first[0], first[1]], [first[0] + first[2], first[1] + first[3]]);
    for r in all {
        a = [a[0].min(r[0]), a[1].min(r[1])];
        b = [b[0].max(r[0] + r[2]), b[1].max(r[1] + r[3])];
    }
    [a[0], a[1], b[0] - a[0], b[1] - a[1]]
}
pub fn inflate([x, y, w, h]: Rect, by: i32) -> Rect {
    [x - by, y - by, w + 2 * by, h + 2 * by]
}
pub fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && a[0] + a[2] > b[0] && a[1] < b[1] + b[3] && a[1] + a[3] > b[1]
}
pub fn step([x, y, w, h]: Rect, dir: Dir, by: i32) -> Rect {
    match dir {
        Dir::Up => [x, y - by, w, h],
        Dir::Down => [x, y + by, w, h],
        Dir::Left => [x - by, y, w, h],
        Dir::Right => [x + by, y, w, h],
    }
}
pub fn colliders(p: &Parent) -> Vec<Rect> {
    let [left, top, width, height] = p.at;
    let (m, b) = (MARGIN, BORDER_EXTENSION);
    let (long, tall, thick) = (width + 2 * m + 2 * b, height + 2 * m + 2 * b, PADDING + m);
    let mut out = vec![
        [left - m - b, top - m, long, thick],
        [left - m - b, top + height - PADDING, long, thick],
        [left - m, top - m - b, thick, tall],
        [left + width - PADDING, top - m - b, thick, tall],
    ];
    if p.recipe_book {
        let w = p.recipe_width();
        out.push([left - w - 2, top - 2, w + 4, height + 4]);
    }
    out.extend(p.slots.iter().map(|s| inflate([left + s[0], top + s[1], 16, 16], 2)));
    out
}
pub fn is_free(r: Rect, colliders: &[Rect], screen: [i32; 2]) -> bool {
    r[0] >= 0
        && r[0] + r[2] <= screen[0]
        && r[1] >= 0
        && r[1] + r[3] <= screen[1]
        && !colliders.iter().any(|c| overlaps(r, *c))
}
fn adjust(start: Rect, colliders: &[Rect], screen: [i32; 2]) -> Option<Rect> {
    // `tryPlaceWithin`
    let mut r = start;
    for i in 0..2 {
        if r[i + 2] <= screen[i] {
            if r[i] + r[i + 2] > screen[i] {
                r[i] = screen[i] - r[i + 2];
            } else if r[i] < 0 {
                r[i] = 0;
            }
        }
    }
    if is_free(r, colliders, screen) {
        return Some(r);
    }
    let [x, y, w, h] = r;
    for radius in 0..LIMIT {
        for i in 0..radius {
            for dir in [Dir::Up, Dir::Down, Dir::Left, Dir::Right] {
                for side in [i, -1 - i] {
                    let at = match dir {
                        Dir::Up => [x + side, y - radius],
                        Dir::Down => [x - side, y + radius],
                        Dir::Left => [x - radius, y - side],
                        Dir::Right => [x + radius, y + side],
                    };
                    let r = [at[0], at[1], w, h];
                    if is_free(r, colliders, screen) {
                        return Some(r);
                    }
                }
            }
        }
    }
    None
}

/// `PositionUtils.calculate`.
pub fn calculate(p: &Parent, mouse: [i32; 2], shift: bool) -> Position {
    let ([w, h], [left, top, width, height], recipe) = (p.screen, p.at, p.recipe_width());
    let [mut x, mut y] = within(p, mouse[0] - SIZE / 2, mouse[1] - SIZE / 2);
    if !shift {
        if let Some(r) = adjust([x, y, SIZE, SIZE], &colliders(p), p.screen) {
            [x, y] = [r[0], r[1]];
        }
    }
    let (y_align, dy) = if y <= top / 2 {
        (Vertical::ScreenTop, y)
    } else if y <= top + height / 2 {
        (Vertical::Top, y - top)
    } else if y <= (h + top + height) / 2 {
        (Vertical::Bottom, top + height - y)
    } else {
        (Vertical::ScreenBottom, h - y)
    };
    let (x_align, dx) = if x <= (left - recipe) / 2 {
        (Horizontal::ScreenLeft, x)
    } else if x <= left + width / 2 {
        if x <= left - 2 && y > top && y <= top + height {
            (Horizontal::LeftWithRecipe, x - left + recipe)
        } else {
            (Horizontal::Left, x - left)
        }
    } else if x <= (w + left + width) / 2 {
        (Horizontal::Right, left + width - x)
    } else {
        (Horizontal::ScreenRight, w - x)
    };
    Position { x_align, x: dx, y_align, y: dy }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chest() -> Parent {
        let slots = (0..63).map(|i| [8 + i % 9 * 18, 18 + i / 9 * 18]).collect();
        Parent { class: "x".into(), screen: [640, 360], at: [232, 97, 176, 166], recipe_book: false, slots }
    }
    #[test]
    fn placing_and_reading_back() {
        let p = chest();
        assert_eq!(FALLBACK.place(&p), [394, 102]);
        let at = calculate(&p, [394 + 4, 102 + 4], false);
        assert_eq!(at, FALLBACK);
        // Into a slot: pushed out of it, and never onto one.
        let at = calculate(&p, [260, 140], false).place(&p);
        assert!(is_free([at[0], at[1], SIZE, SIZE], &colliders(&p), p.screen));
        let at = calculate(&p, [260, 140], true);
        assert_eq!(at.place(&p), [256, 136]);
    }
    #[test]
    fn beside_a_recipe_book() {
        let mut p = chest();
        p.recipe_book = true;
        let at = calculate(&p, [40, 150], false);
        assert_eq!(at.x_align, Horizontal::LeftWithRecipe);
    }
}
