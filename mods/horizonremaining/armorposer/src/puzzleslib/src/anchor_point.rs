// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Translated from Puzzles Lib `fuzs.puzzleslib.common.api.client.gui.v2.AnchorPoint` (Fuzss, MPL-2.0).

//! A helper for positioning gui elements inside an area, usually the whole window.
//! Intended to be controlled by a config option.

/// `net.minecraft.client.gui.navigation.ScreenRectangle`, the record `Positioner::get_rectangle`
/// returns (only the parts Puzzles Lib's callers use).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ScreenRectangle {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl ScreenRectangle {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }

    /// `ScreenRectangle.left()`.
    pub fn left(&self) -> i32 {
        self.x
    }

    /// `ScreenRectangle.top()`.
    pub fn top(&self) -> i32 {
        self.y
    }

    /// `ScreenRectangle.right()`.
    pub fn right(&self) -> i32 {
        self.x + self.width
    }

    /// `ScreenRectangle.bottom()`.
    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }

    /// `ScreenRectangle.empty()`.
    pub fn empty() -> Self {
        Self::default()
    }

    /// `ScreenRectangle.intersection`: `None` when the two don't overlap.
    pub fn intersection(&self, other: &ScreenRectangle) -> Option<ScreenRectangle> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        if left < right && top < bottom {
            Some(ScreenRectangle::new(left, top, right - left, bottom - top))
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorPoint {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl AnchorPoint {
    /// `values()`, in declaration order.
    pub const VALUES: [AnchorPoint; 9] = [
        AnchorPoint::TopLeft,
        AnchorPoint::TopCenter,
        AnchorPoint::TopRight,
        AnchorPoint::CenterLeft,
        AnchorPoint::Center,
        AnchorPoint::CenterRight,
        AnchorPoint::BottomLeft,
        AnchorPoint::BottomCenter,
        AnchorPoint::BottomRight,
    ];
    /// `name()` of each of [`Self::VALUES`], as config files spell them.
    pub const NAMES: [&'static str; 9] = [
        "TOP_LEFT",
        "TOP_CENTER",
        "TOP_RIGHT",
        "CENTER_LEFT",
        "CENTER",
        "CENTER_RIGHT",
        "BOTTOM_LEFT",
        "BOTTOM_CENTER",
        "BOTTOM_RIGHT",
    ];

    pub fn from_ordinal(ordinal: usize) -> AnchorPoint {
        Self::VALUES[ordinal.min(8)]
    }

    /// `normal`: (offsetX, offsetY) given to the constructor.
    fn normal(self) -> (i32, i32) {
        match self {
            AnchorPoint::TopLeft => (-1, -1),
            AnchorPoint::TopCenter => (0, -1),
            AnchorPoint::TopRight => (1, -1),
            AnchorPoint::CenterLeft => (-1, 0),
            AnchorPoint::Center => (0, 0),
            AnchorPoint::CenterRight => (1, 0),
            AnchorPoint::BottomLeft => (-1, 1),
            AnchorPoint::BottomCenter => (0, 1),
            AnchorPoint::BottomRight => (1, 1),
        }
    }

    /// -1 for left, 0 for centre, 1 for right.
    pub fn get_normal_x(self) -> i32 {
        self.normal().0
    }

    /// -1 for up, 0 for centre, 1 for down.
    pub fn get_normal_y(self) -> i32 {
        self.normal().1
    }

    pub fn is_left(self) -> bool {
        self.get_normal_x() == -1
    }

    pub fn is_right(self) -> bool {
        self.get_normal_x() == 1
    }

    pub fn is_top(self) -> bool {
        self.get_normal_y() == -1
    }

    pub fn is_bottom(self) -> bool {
        self.get_normal_y() == 1
    }

    pub fn is_corner(self) -> bool {
        self.get_normal_x() != 0 && self.get_normal_y() != 0
    }

    pub fn is_center(self) -> bool {
        self.get_normal_x() == 0 || self.get_normal_y() == 0
    }

    pub fn is_horizontal_center(self) -> bool {
        self.get_normal_x() == 0
    }

    pub fn is_vertical_center(self) -> bool {
        self.get_normal_y() == 0
    }

    pub fn create_positioner(
        self,
        gui_width: i32,
        gui_height: i32,
        element_width: i32,
        element_height: i32,
    ) -> Positioner {
        Positioner {
            offset_x: self.get_normal_x(),
            offset_y: self.get_normal_y(),
            gui_width,
            gui_height,
            element_width,
            element_height,
        }
    }
}

/// `AnchorPoint.PositionerImpl`.
#[derive(Clone, Copy, Debug)]
pub struct Positioner {
    offset_x: i32,
    offset_y: i32,
    gui_width: i32,
    gui_height: i32,
    element_width: i32,
    element_height: i32,
}

/// `Math.round(float)`: half up, towards positive infinity.
fn java_round(value: f32) -> i32 {
    (value + 0.5).floor() as i32
}

impl Positioner {
    pub fn get_pos_x(&self, pos_x: i32) -> i32 {
        java_round(
            self.gui_width as f32 / 2.0
                + self.offset_x as f32 * (self.gui_width as f32 / 2.0 - pos_x as f32)
                - (self.offset_x + 1) as f32 * self.element_width as f32 / 2.0,
        )
    }

    pub fn get_pos_y(&self, pos_y: i32) -> i32 {
        java_round(
            self.gui_height as f32 / 2.0
                + self.offset_y as f32 * (self.gui_height as f32 / 2.0 - pos_y as f32)
                - (self.offset_y + 1) as f32 * self.element_height as f32 / 2.0,
        )
    }

    pub fn get_position(&self, pos_x: i32, pos_y: i32) -> (i32, i32) {
        (self.get_pos_x(pos_x), self.get_pos_y(pos_y))
    }

    pub fn get_rectangle(&self, pos_x: i32, pos_y: i32) -> ScreenRectangle {
        ScreenRectangle::new(
            self.get_pos_x(pos_x),
            self.get_pos_y(pos_y),
            self.element_width,
            self.element_height,
        )
    }
}
