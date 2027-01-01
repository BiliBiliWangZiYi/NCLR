//! `snownee.jade.track`: values that change smoothly between two tooltips.
use crate::config::Id;
use crate::ui::BoxProgress;
use std::cell::RefCell;
use std::collections::HashMap;

/// `SmoothChasingValue`.
#[derive(Clone, Debug)]
pub struct SmoothChasingValue {
    speed: f32,
    target: f32,
    pub value: f32,
}

impl Default for SmoothChasingValue {
    fn default() -> Self {
        SmoothChasingValue { speed: 0.4, target: 0.0, value: 0.0 }
    }
}

impl SmoothChasingValue {
    pub fn target(&self) -> f32 {
        self.target
    }
    pub fn is_moving(&self) -> bool {
        (self.target - self.value).abs() > 1.0 / 128.0
    }
    pub fn start(&mut self, value: f32) {
        self.value = value;
        self.target = value;
    }
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }
    pub fn with_speed(&mut self, speed: f32) {
        self.speed = speed;
    }
    pub fn tick(&mut self, ticks: f32) {
        let diff = self.target - self.value;
        if diff.abs() < 1.0 / 4096.0 {
            self.value = self.target;
        } else {
            self.value += diff * self.speed * ticks;
        }
    }
}

/// The numbers of a `ProgressView.Part`; `target` and `speed` when its end is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartValue {
    pub id: i32,
    pub progress: f32,
    pub toward: Option<(f32, f32)>,
}

#[derive(Clone, Debug)]
struct Child {
    part: PartValue,
    can_decrease: bool,
    smooth: SmoothChasingValue,
    since_change: f32,
}

impl Child {
    fn new(part: PartValue, can_decrease: bool) -> Self {
        let mut smooth = SmoothChasingValue::default();
        smooth.start(part.progress);
        Child { part, can_decrease, smooth, since_change: 0.0 }
    }
    fn set_progress(&mut self, progress: f32) {
        if self.smooth.target() == progress {
            return;
        }
        self.since_change = 0.0;
        if self.can_decrease || progress > self.smooth.target() {
            self.smooth.set_target(progress);
        } else {
            self.smooth.start(progress);
        }
    }
    fn update(&mut self, ticks: f32) {
        let progress = self.part.progress;
        let s = &mut self.smooth;
        if progress != s.target && self.since_change > 0.0 {
            if self.since_change > 10.0 {
                s.speed = 0.4;
            } else if self.can_decrease || progress > s.target {
                s.speed = (4.0 * ((progress - s.target).abs() / self.since_change)).max(0.1);
            }
            self.since_change = ticks;
        } else {
            self.since_change += ticks;
        }
        if !self.can_decrease && progress < s.target {
            if s.is_moving() && self.part.toward.is_none() {
                s.speed = s.speed.max(0.5);
                if s.target > 0.9 {
                    s.target = 1.0;
                }
            } else {
                s.start(progress);
            }
        } else {
            s.target = progress;
        }
        match self.part.toward {
            Some((target, speed)) => {
                let value = s.value + ticks * speed;
                let past = (speed > 0.0 && value >= target) || (speed < 0.0 && value <= target);
                s.value = if past { target } else { value };
            }
            None => s.tick(ticks),
        }
    }
}

/// `ProgressTrackInfo`.
#[derive(Clone, Debug)]
pub struct ProgressTrack {
    children: HashMap<i32, Child>,
    can_decrease: bool,
    width: i32,
    since_width: i32,
    expected_width: i32,
}

impl ProgressTrack {
    pub fn new(parts: &[PartValue], can_decrease: bool, width: i32) -> Self {
        let mut t =
            ProgressTrack { children: HashMap::new(), can_decrease, width, since_width: 0, expected_width: 0 };
        t.set_progress(parts);
        t
    }
    pub fn width(&self) -> i32 {
        self.width
    }
    pub fn update(&mut self, ticks: f32) {
        self.children.values_mut().for_each(|c| c.update(ticks));
    }
    pub fn set_expected_width(&mut self, width: i32) {
        self.expected_width = width;
        if width > self.width {
            self.width = width;
            self.since_width = 0;
        }
    }
    pub fn set_progress(&mut self, parts: &[PartValue]) {
        for part in parts {
            match self.children.get_mut(&part.id) {
                Some(c) => {
                    c.part = *part;
                    c.set_progress(part.progress);
                }
                None => {
                    self.children.insert(part.id, Child::new(*part, self.can_decrease));
                }
            }
        }
        for (id, c) in &mut self.children {
            if !parts.iter().any(|p| p.id == *id) {
                c.set_progress(0.0);
            }
        }
    }
    pub fn smooth(&self, part: &PartValue) -> f32 {
        self.children.get(&part.id).map_or(part.progress, |c| c.smooth.value)
    }
    fn tick(&mut self) {
        if self.expected_width < self.width {
            self.since_width += 1;
            if self.since_width > 10 {
                self.width = self.expected_width;
                self.since_width = 0;
            }
        }
    }
}

/// `HealthTrackInfo`.
#[derive(Clone, Debug)]
pub struct HealthTrack {
    health: f32,
    pub last_health: f32,
    absorption: f32,
    pub last_absorption: f32,
    since_hurt: i32,
}

impl HealthTrack {
    pub fn new(health: f32, absorption: f32) -> Self {
        HealthTrack { health, last_health: health, absorption, last_absorption: absorption, since_hurt: 1000 }
    }
    pub fn is_blinking(&self) -> bool {
        self.since_hurt < 5
    }
    pub fn set_health(&mut self, health: f32, absorption: f32) {
        if health < self.health {
            self.since_hurt = 0;
        } else if health > self.health {
            self.last_health = health;
        }
        self.health = health;
        if absorption < self.absorption {
            self.since_hurt = 0;
        } else if absorption > self.absorption {
            self.last_absorption = absorption;
        }
        self.absorption = absorption;
    }
    fn tick(&mut self) {
        self.since_hurt += 1;
        if self.since_hurt >= 5 {
            self.last_health = self.health;
            self.last_absorption = self.absorption;
        }
    }
}

/// `BoxProgressFadeTrackInfo`, the one persistent kind.
#[derive(Clone, Debug, Default)]
pub struct FadeTrack {
    pub progress: Option<BoxProgress>,
    pub alpha: f32,
}

#[derive(Clone, Debug)]
pub enum Track {
    Progress(ProgressTrack),
    Health(HealthTrack),
    Fade(FadeTrack),
}

impl Track {
    fn same_kind(&self, other: &Track) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

struct Info {
    key: u64,
    tag: Id,
    updated: bool,
    track: Track,
}

/// `ProgressTracker`. Elements keep the key of their track instead of a reference.
#[derive(Default)]
pub struct Tracker {
    infos: Vec<Info>,
    next: u64,
}

thread_local! {
    static TRACKER: RefCell<Tracker> = RefCell::default();
}

pub fn tracker<R>(f: impl FnOnce(&mut Tracker) -> R) -> R {
    TRACKER.with_borrow_mut(f)
}

impl Tracker {
    /// `getOrCreate`: the first track of this kind not used yet this tick.
    pub fn get_or_create(&mut self, tag: &Id, new: Track) -> u64 {
        if let Some(i) = self.infos.iter_mut().find(|i| !i.updated && i.tag == *tag && i.track.same_kind(&new)) {
            i.updated = true;
            return i.key;
        }
        self.next += 1;
        self.infos.push(Info { key: self.next, tag: tag.clone(), updated: true, track: new });
        self.next
    }
    /// `get(tag, BoxProgressFadeTrackInfo.class)`.
    pub fn find_fade(&self, tag: &Id) -> Option<u64> {
        self.infos.iter().find(|i| i.tag == *tag && matches!(i.track, Track::Fade(_))).map(|i| i.key)
    }
    pub fn get(&mut self, key: u64) -> Option<&mut Track> {
        self.infos.iter_mut().find(|i| i.key == key).map(|i| &mut i.track)
    }
    pub fn touch(&mut self, key: u64) {
        if let Some(i) = self.infos.iter_mut().find(|i| i.key == key) {
            i.updated = true;
        }
    }
    pub fn tick(&mut self) {
        self.infos.retain_mut(|i| {
            let keep = std::mem::take(&mut i.updated);
            match &mut i.track {
                Track::Progress(t) if keep => t.tick(),
                Track::Health(t) if keep => t.tick(),
                _ => {}
            }
            keep
        });
    }
    pub fn clear(&mut self) {
        self.infos.retain(|i| matches!(i.track, Track::Fade(_)));
    }
}
