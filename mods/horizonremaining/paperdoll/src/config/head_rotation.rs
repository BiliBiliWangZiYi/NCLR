// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// HeadRotation.java

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadRotation {
    Yaw,
    Pitch,
    Both,
}

impl HeadRotation {
    pub const VALUES: [HeadRotation; 3] = [HeadRotation::Yaw, HeadRotation::Pitch, HeadRotation::Both];
    pub const NAMES: [&'static str; 3] = ["YAW", "PITCH", "BOTH"];

    pub fn from_ordinal(ordinal: usize) -> HeadRotation {
        Self::VALUES[ordinal.min(2)]
    }

    pub fn yaw(self) -> bool {
        self == HeadRotation::Yaw || self == HeadRotation::Both
    }

    pub fn pitch(self) -> bool {
        self == HeadRotation::Pitch || self == HeadRotation::Both
    }
}
