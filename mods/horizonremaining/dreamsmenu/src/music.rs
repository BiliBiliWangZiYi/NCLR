// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The page for the menu's music: a track for each scene, and who made them.
use crate::{
    audio::{mixer, tracks},
    config,
    lang::{game, tr, trf},
    settings::{SCENES, scene_name, volume},
    ui::{BODY, Button, Go, MUTED, Page, Ui, WHITE, half},
};

pub fn page() -> Box<dyn Page> {
    Box::<Music>::default()
}

#[derive(Default)]
struct Music {
    scroll: f32,
    /// The scene whose music is being tried.
    trying: Option<&'static str>,
}

fn picked(scene: &str) -> Option<tracks::Track> {
    let id = config::read(|c| c.tracks.iter().find(|(s, _)| s == scene).map(|(_, id)| id.clone()))?;
    tracks::by_id(&id)
}

/// What a scene may play.
fn candidates(scene: &str) -> Vec<String> {
    match picked(scene) {
        Some(track) => vec![track.id],
        None => {
            let bad = mixer::shared().bad.clone();
            tracks::for_scene(scene, &bad).into_iter().map(|t| t.id).collect()
        }
    }
}

/// Picks the next track for a scene; before the first and after the last it is up to the mod.
fn cycle(scene: &str) -> Option<String> {
    let ids: Vec<_> = tracks::by_title().into_iter().map(|t| t.id).collect();
    match picked(scene) {
        None => ids.first().cloned(),
        Some(now) => ids.iter().position(|id| *id == now.id).and_then(|i| ids.get(i + 1)).cloned(),
    }
}

impl Page for Music {
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go {
        let (w, h) = (ui.w, ui.h);
        ui.title(&tr("audio.title"), [half(w), 14.0]);
        let (top, bottom) = (32.0, h - 32.0);
        let wide = (w - 24.0).min(300.0);
        let left = half(w - wide);
        let sound = mixer::available();
        if mixer::shared().trying.is_none() {
            self.trying = None;
        }
        self.scroll -= (ui.scrolled([0.0, 0.0, w, h]) * 20.0).round();
        self.scroll = self.scroll.max(0.0);
        ui.clip([0.0, top, w, bottom - top]);
        let start = top - self.scroll;
        let mut y = start;
        let text = |ui: &mut Ui<'_>, y: &mut f32, text: &str, color| {
            for line in ui.split(text, wide) {
                if *y + 10.0 > top && *y < bottom {
                    ui.text(&line, [left, *y], color);
                }
                *y += 10.0;
            }
        };
        if !sound {
            text(ui, &mut y, &tr("audio.no_device"), MUTED);
            y += 6.0;
        }
        let c = config::get();
        let on_off = |on| tr(if on { "settings.on" } else { "settings.off" });
        let icon = if c.music { "music" } else { "speaker_muted" };
        if ui.button(&Button::new([left, y, wide, 20.0], trf("settings.sound.music", &[&on_off(c.music)])).icon(icon)) {
            config::change(ui.host, |c| c.music = !c.music);
        }
        y += 24.0;
        volume(ui, [left, y, wide, 20.0], &trf("settings.sound.volume", &[&(c.music_volume * 100.0).round()]));
        y += 24.0;
        if ui.button(&Button::new([left, y, wide, 20.0], trf("settings.sound.ambience", &[&on_off(c.ambience)])).icon("campfire")) {
            config::change(ui.host, |c| c.ambience = !c.ambience);
        }
        y += 30.0;
        text(ui, &mut y, &tr("audio.scenes"), WHITE);
        y += 4.0;
        let [play, stop] = [tr("audio.preview"), tr("audio.preview.stop")];
        let try_wide = ui.width(&play).max(ui.width(&stop)) + 34.0;
        let track_wide = wide - try_wide - 4.0;
        for scene in SCENES {
            let what = picked(scene).map_or_else(|| tr("audio.automatic"), |t| t.title);
            let label = ui.cut(&trf("audio.scene_track", &[&scene_name(scene), &what]), track_wide - 10.0, "...");
            if ui.button(&Button::new([left, y, track_wide, 20.0], label)) {
                let next = cycle(scene);
                config::change(ui.host, |c| {
                    c.tracks.retain(|(s, _)| s != scene);
                    c.tracks.extend(next.map(|id| (scene.to_owned(), id)));
                });
            }
            let trying = self.trying == Some(scene);
            let from = candidates(scene);
            let button = Button::new([left + track_wide + 4.0, y, try_wide, 20.0], if trying { &*stop } else { &*play })
                .icon(if trying { "stop" } else { "play" })
                .active(sound && !from.is_empty());
            if ui.button(&button) {
                self.trying = (!trying).then_some(scene);
                let any = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_micros() as usize);
                mixer::preview(self.trying.map(|_| from[any % from.len()].clone()));
            }
            y += 24.0;
        }
        let all = tracks::by_title();
        if all.is_empty() {
            text(ui, &mut y, &tr("audio.credits.none"), MUTED);
        }
        y += 8.0;
        text(ui, &mut y, &tr("audio.credits"), WHITE);
        y += 4.0;
        for t in all {
            let own = tr("port.own_file");
            let licence = if t.licence.is_empty() { &own } else { &t.licence };
            text(ui, &mut y, &trf("audio.credits.line", &[&t.title, &t.author, licence]), BODY);
            if !t.credit.is_empty() {
                text(ui, &mut y, &t.credit, MUTED);
            }
            y += 6.0;
        }
        ui.end_clip();
        let content = y - start;
        self.scroll = self.scroll.min((content - (bottom - top)).max(0.0));
        ui.scrollbar([left + wide + 6.0, top, bottom - top], self.scroll, bottom - top, content);
        if ui.button(&Button::new([half(w) - 100.0, h - 26.0, 200.0, 20.0], game("gui.done"))) {
            return Go::Back;
        }
        Go::Stay
    }
    fn closed(&mut self, host: &dyn mod_api::ClientHost) {
        mixer::preview(None);
        config::save(host);
    }
}
