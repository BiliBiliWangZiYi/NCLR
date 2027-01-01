//! `WidgetArea`, `GuiSlot`, `WidgetUtil`'s slot layouts and `GuiSelectionHandler`.

pub const SLOT_SIZE: i32 = 22;
pub const TINY_SLOT_SIZE: i32 = 18;

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub x: i32,
    pub y: i32,
    pub id: usize,
    pub size: i32,
}

/// `WidgetArea`. `texture` is a file name under `textures/gui/`.
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub size: [i32; 2],
    pub texture_size: [i32; 2],
    pub texture: Option<&'static str>,
    pub mouse: [i32; 2],
}

impl Area {
    pub fn at(x: i32, y: i32) -> Self {
        Self { x, y, size: [0, 0], texture_size: [128, 128], texture: None, mouse: [0, 0] }
    }
}

/// `setupSlots(widgetArea, slots, lines, texture)`.
pub fn lines(area: &mut Area, slots: &mut Vec<Slot>, rows: &[i32], texture: Option<&'static str>) {
    let widest = rows.iter().copied().max().unwrap_or(0).max(0);
    area.texture = texture;
    area.size = [widest * TINY_SLOT_SIZE + 6, rows.len() as i32 * TINY_SLOT_SIZE + 6];
    // Only the width is set here: the height stays as the caller or an earlier layout left it.
    area.texture_size[0] = if widest >= 7 { 256 } else { 128 };
    let size = if texture.is_none() { SLOT_SIZE } else { TINY_SLOT_SIZE };
    let reach = if texture.is_none() { 11 } else { 9 };
    area.mouse = [widest * reach, rows.len() as i32 * reach];
    let origin_x = (f64::from(-widest) / 2.0 * f64::from(size) - 2.0) as i32;
    let origin_y = (-(rows.len() as f64) / 2.0 * f64::from(size) - 1.0 - 2.0) as i32;
    let mut id = 0;
    for (y, count) in rows.iter().enumerate() {
        let shift = if (widest - count) % 2 == 1 { size / 2 } else { 0 };
        for x in 0..*count {
            slots.push(Slot {
                x: origin_x + shift + ((widest - count) / 2 + x) * size,
                y: origin_y + y as i32 * size,
                id,
                size: TINY_SLOT_SIZE,
            });
            id += 1;
        }
    }
}

/// `setupSlots(widgetArea, slots, width, height, skipCorners, texture)`.
pub fn grid(area: &mut Area, slots: &mut Vec<Slot>, width: i32, height: i32, skip_corners: bool, texture: Option<&'static str>) {
    let rows: Vec<i32> = (0..height)
        .map(|y| {
            (0..width)
                .filter(|&x| !(skip_corners && (x == 0 || x == width - 1) && (y == 0 || y == height - 1)))
                .count() as i32
        })
        .collect();
    lines(area, slots, &rows, texture);
}

/// `setupHalfGridSlots`.
fn half_grid(area: &mut Area, slots: &mut Vec<Slot>, width: i32, height: i32, texture: &'static str, flip: bool) {
    let rows: Vec<i32> = (0..height)
        .map(|y| {
            (0..width)
                .filter(|&x| {
                    let skip = if flip {
                        x == width - 1 && y != height - 1 && y != 0
                    } else {
                        x == width - 1 && (y == height - 1 || y == 0)
                    };
                    !skip
                })
                .count() as i32
        })
        .collect();
    lines(area, slots, &rows, Some(texture));
}

/// `setupDynamicSlots`.
pub fn dynamic(area: &mut Area, slots: &mut Vec<Slot>, length: usize) {
    match length {
        0..=1 => grid(area, slots, 1, 1, false, None),
        2 => grid(area, slots, 2, 1, false, None),
        3 => grid(area, slots, 3, 1, false, Some("inv_wheel_3_row")),
        4 => grid(area, slots, 2, 2, false, Some("inv_wheel_4_nocenter")),
        5 => grid(area, slots, 3, 3, true, Some("inv_wheel_5_plus")),
        6 => grid(area, slots, 3, 2, false, Some("inv_wheel_6_nocenter")),
        7 => half_grid(area, slots, 3, 3, "inv_wheel_7", false),
        8 => grid(area, slots, 4, 2, false, Some("inv_wheel_8_nocenter")),
        9 => grid(area, slots, 3, 3, false, Some("inv_wheel_9")),
        10 => half_grid(area, slots, 4, 3, "inv_wheel_10", false),
        11 => half_grid(area, slots, 4, 3, "inv_wheel_11", true),
        12 => grid(area, slots, 4, 4, true, Some("inv_wheel_12_nocenter")),
        13 => half_grid(area, slots, 5, 3, "inv_wheel_13", false),
        14 => grid(area, slots, 6, 3, true, Some("inv_wheel_14")),
        15 => grid(area, slots, 5, 3, false, Some("inv_wheel_15_nocenter")),
        16 => grid(area, slots, 4, 4, false, Some("inv_wheel_16_nocenter")),
        17..=18 => half_grid(area, slots, 5, 4, "inv_wheel_18_half_aligned", false),
        19..=20 => grid(area, slots, 6, 4, true, Some("inv_wheel_20_nocenter")),
        21..=22 => half_grid(area, slots, 6, 4, "inv_wheel_22_half_aligned", false),
        23..=24 => grid(area, slots, 6, 4, false, Some("inv_wheel_24_nocenter")),
        25 => grid(area, slots, 5, 5, false, Some("inv_wheel_25_nocenter")),
        26..=28 => lines(area, slots, &[3, 7, 8, 7, 3], Some("inv_wheel_28")),
        29..=30 => lines(area, slots, &[6, 6, 6, 6, 6, 6], Some("inv_wheel_30")),
        31..=33 => lines(area, slots, &[6, 7, 7, 7, 6], Some("inv_wheel_33")),
        34..=35 => lines(area, slots, &[6, 7, 9, 7, 6], Some("inv_wheel_35")),
        36..=38 => lines(area, slots, &[6, 8, 10, 8, 6], Some("inv_wheel_38")),
        _ => lines(area, slots, &[8, 8, 8, 8, 8], Some("inv_wheel_40")),
    }
}

/// `GuiSelectionHandler`: the virtual cursor, in GUI pixels from the centre.
pub struct Selection {
    pub cursor: [f64; 2],
    limit: [f64; 2],
    dead_zone: f64,
    /// (widget, slot) under the cursor.
    pub selected: Option<(usize, usize)>,
    pub offset: [f64; 2],
}

impl Default for Selection {
    fn default() -> Self {
        Self { cursor: [0.0; 2], limit: [5.0; 2], dead_zone: 1.0, selected: None, offset: [0.0; 2] }
    }
}

impl Selection {
    /// `reset`: the cursor stays where it is.
    pub fn reset(&mut self) {
        self.selected = None;
        self.limit = [5.0; 2];
    }

    /// `addWidget`.
    pub fn add(&mut self, area: &Area) {
        self.limit[0] = self.limit[0].max(f64::from(area.mouse[0] + area.x));
        self.limit[1] = self.limit[1].max(f64::from(area.mouse[1] + area.y));
    }

    /// `updateSelection(x, y)`.
    pub fn moved<'a>(&mut self, dx: f64, dy: f64, widgets: impl Iterator<Item = (&'a Area, &'a [Slot])>) {
        for (i, d) in [dx, dy].into_iter().enumerate() {
            self.cursor[i] = (self.cursor[i] + d).clamp(-self.limit[i], self.limit[i]);
        }
        self.update(widgets);
    }

    fn update<'a>(&mut self, widgets: impl Iterator<Item = (&'a Area, &'a [Slot])>) {
        self.selected = None;
        let [cx, cy] = self.cursor;
        if (cx * cx + cy * cy).sqrt() < self.dead_zone {
            return;
        }
        let mut best = f64::MAX;
        for (w, (area, slots)) in widgets.enumerate() {
            for (s, slot) in slots.iter().enumerate() {
                let half = slot.size / 2;
                let [x, y] = [f64::from(slot.x + area.x + half), f64::from(slot.y + area.y + half)];
                // The -3 and -4 are the Java's own bias corrections.
                let distance = ((cx - 3.0 - x).powi(2) + (cy - 4.0 - y).powi(2)).sqrt();
                let reach = f64::from(slot.size) * 2f64.sqrt() / 2.0;
                if distance < best && distance < reach {
                    best = distance;
                    self.selected = Some((w, s));
                    self.offset = [cx - 3.0 - x, cy - 3.0 - y];
                }
            }
        }
    }

    /// `select`: puts the cursor on a slot (the selection itself follows the next movement).
    pub fn teleport(&mut self, area: &Area, slot: &Slot, offset: [i32; 2]) {
        let half = slot.size / 2;
        self.cursor = [f64::from(slot.x + 3 + area.x + half + offset[0]), f64::from(slot.y + 3 + area.y + half + offset[1])];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_hold_as_many_slots_as_the_wheel_shows() {
        for length in 1..=40 {
            let mut area = Area::at(0, 0);
            let mut slots = Vec::new();
            dynamic(&mut area, &mut slots, length);
            assert!(slots.len() >= length, "{length} -> {}", slots.len());
        }
    }
}
