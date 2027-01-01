//! `SceneView.java`: the box a scene plays in.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{Scene as Empty, SceneView as Eye};

use super::figure::{Painted, View, paint};
use super::gfx::Gfx;
use super::pages::{self, Scene};
use crate::surface::preview::Preview;
use crate::vec::{V3, v3};

thread_local! {
    /// What the game's next empty scene is to show.
    static NEXT: RefCell<Option<Painted>> = const { RefCell::new(None) };
}

static DRAWN: AtomicBool = AtomicBool::new(false);

/// Whether a scene was drawn since the last time this was asked.
pub fn wanted() -> bool {
    DRAWN.swap(false, Ordering::Relaxed)
}

/// For the game's side: the faces of the scene being drawn, if it is one of the mod's.
pub fn take() -> Option<Painted> {
    NEXT.take()
}

pub struct SceneView {
    pub scene: Preview,
    yaw: f32,
    pitch: f32,
    focus: V3,
    across: f32,
    tall: f32,
    t: f32,
    /// Seconds since it was drawn last.
    pub unseen: f32,
}

impl SceneView {
    pub fn new(kind: Scene) -> Self {
        let (yaw, pitch, focus, across, tall) = match kind {
            Scene::Coat | Scene::CoatDrying => (0.45, 0.22, v3(0.5, 1.35, 0.5), 2.7, 2.2),
            Scene::Puddle | Scene::Rain | Scene::Drying | Scene::Mix => (0.55, 0.62, v3(0.5, 1.15, 0.35), 4.0, 2.6),
            Scene::Footprints => (0.30, 0.85, v3(0.5, 1.1, 0.5), 4.6, 5.6),
            Scene::Water => (0.45, 0.32, v3(0.5, 1.55, 0.5), 4.2, 3.1),
            _ => (0.45, 0.38, v3(0.5, 1.45, 0.5), 4.2, 3.4),
        };
        Self { scene: Preview::new(kind), yaw, pitch, focus, across, tall, t: 0.0, unseen: 0.0 }
    }

    /// What the row beside it asks for.
    pub fn follow(&mut self, row: &pages::Preview) {
        let scene = &mut self.scene;
        scene.colour = (row.colour)();
        scene.config.clone_from(&row.config);
        scene.figure = row.figure;
        scene.weapon.clone_from(&row.weapon);
        scene.show(row.aspects);
        scene.bleeds(row.blood.as_ref().map(|kind| kind()));
    }

    pub fn draw(&mut self, g: &mut Gfx, [x, y, w, h]: [i32; 4], dt: f32) {
        self.t += dt;
        self.unseen = 0.0;
        DRAWN.store(true, Ordering::Relaxed);
        g.fill(x, y, x + w, y + h, 0xFF00_0000);
        let (top, bottom) =
            if self.scene.has_water() { (0xFF14_449A, 0xFF07_1B48) } else { (0xFF23_2B38, 0xFF10_141B) };
        g.gradient(x + 1, y + 1, x + w - 1, y + h - 1, top, bottom);
        let yaw = self.yaw + (self.t * 0.25).sin() * 0.20;
        let scale = ((w - 2) as f32 / self.across).min((h - 2) as f32 / self.tall);
        let painted = paint(&mut self.scene, &View::new(yaw, self.pitch, scale, self.focus));
        NEXT.set(Some(painted));
        let rect = [x + 1, y + 1, x + w - 1, y + h - 1].map(|c| c as f32);
        let eye = Eye::new(self.focus.0.map(|c| c as f32), yaw.to_degrees(), self.pitch.to_degrees(), scale);
        let _ = g.draw.draw_scene(rect, &Empty::new(Vec::new()), eye);
        NEXT.set(None);
        g.bevel(x, y, x + w, y + h, 0x50FF_FFFF, 0xA000_0000);
    }
}
