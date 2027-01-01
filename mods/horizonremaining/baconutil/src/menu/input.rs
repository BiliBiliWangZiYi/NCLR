use super::*;

fn save_delay(session: &mut Session) {
    let Some(text) = session.ui.delay.as_deref() else {
        return;
    };
    if !text.is_empty() {
        let Some(ms) = clicker::delay_ms(text) else {
            session.ui.notice = "Enter 1 to 4,294,967,295 ms or hit Esc".into();
            return;
        };
        session.dirty |= session.prefs.clicks.delay_ms != ms;
        session.prefs.clicks.delay_ms = ms;
    }
    session.ui.delay = None;
    session.ui.notice.clear();
}

pub fn click(host: &dyn ClientHost, mouse: [f32; 2], button: i32) {
    let mut session = data();
    if !matches!(button, 0 | 1) {
        return;
    }
    if session.ui.delay.is_some() {
        save_delay(&mut session);
        // An invalid edit shouldn't block the off switch
        if session.ui.delay.is_some() {
            if session.prefs.on(AutoClick)
                && session.ui.hits.iter().any(|(rect, hit)| {
                    inside(*rect, mouse) && matches!(hit, Hit::Toggle(AutoClick))
                })
            {
                session.pending.push(AutoClick);
            }
            return;
        }
    }
    let Some((rect, hit)) = session
        .ui
        .hits
        .iter()
        .copied()
        .rev()
        .find(|(rect, _)| inside(*rect, mouse))
    else {
        session.ui.typing = false;
        session.ui.bind = None;
        return;
    };
    let right = button == 1;
    session.ui.typing = false;
    session.ui.bind = None;
    session.ui.notice.clear();
    match hit {
        Hit::Tab(tab) => {
            session.ui.tab = tab;
            session.ui.detail = None;
            session.ui.scroll = 0;
        }
        Hit::Fold(i) => session.ui.folded[i] ^= true,
        Hit::Search => session.ui.typing = true,
        Hit::Module(feature) if right => session.ui.detail = Some(feature),
        Hit::Module(feature) | Hit::Toggle(feature) => session.pending.push(feature),
        Hit::Back => session.ui.detail = None,
        Hit::Bind(id) => session.ui.bind = Some(id),
        Hit::ModuleBind(feature) if !right => session.ui.bind = Some(feature.id()),
        Hit::ModuleBind(feature) => {
            session.rebind = Some((feature.id(), feature.key_mapping(), 0));
        }
        Hit::EditDelay => session.ui.delay = Some(String::new()),
        Hit::Adjust(setting) => {
            session.prefs.adjust(setting, right);
            session.dirty = true;
        }
        Hit::Drag if right => session.pending.push(MiniMap),
        Hit::Drag => session.ui.drag = Some([mouse[0] - rect[0], mouse[1] - rect[1]]),
        Hit::ResetHud => {
            session.prefs.map_position = Prefs::default().map_position;
            session.dirty = true;
        }
        Hit::Add => {
            drop(session);
            if !crate::hud::add(host) {
                data().ui.notice = "Can't get your position rn".into();
            }
        }
        Hit::Delete(i) => {
            if !right && i < session.points.len() {
                session.ui.hits.clear();
                session.points.remove(i);
                session.dirty = true;
            }
        }
        Hit::CopyPoint(i) => {
            if let Some(point) = session.points.get(i) {
                let Some(t) = point.coords(right) else {
                    session.ui.notice = "Only Overworld and Nether coords convert".into();
                    return;
                };
                let _ = &t;
                session.ui.notice = format!("Copied {t}");
            }
        }
        Hit::CopyLine(i) => {
            if let Some(t) = session.history.get(i) {
                let _ = t;
                session.ui.notice = "Clipboard unavailable on WASM".into();
            }
        }
    }
}

pub fn drag([x, y]: [f32; 2]) {
    let mut session = data();
    if let Some([dx, dy]) = session.ui.drag {
        let [width, height] = session.ui.size;
        session.prefs.map_position = [
            ((x - dx) / width).clamp(0., 1.),
            ((y - dy) / height).clamp(0., 1.),
        ];
        session.dirty = true;
    }
}

pub fn key(host: &dyn ClientHost, key_code: &str, mods: u32) {
    let mut session = data();
    if session.ui.delay.is_some() {
        session.ui.notice.clear();
        match key_code {
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => save_delay(&mut session),
            "key.keyboard.escape" => session.ui.delay = None,
            "key.keyboard.backspace" => {
                if let Some(v) = &mut session.ui.delay {
                    v.pop();
                }
            }
            _ => {}
        }
        return;
    }
    if let Some(id) = session.ui.bind.take() {
        if key_code != "key.keyboard.escape" {
            let clear = matches!(key_code, "key.keyboard.delete" | "key.keyboard.backspace");
            if !clear || id != MENU {
                session.rebind = Some((
                    id,
                    if clear {
                        "key.keyboard.unknown".into()
                    } else {
                        key_code.into()
                    },
                    if clear || key_code.contains(".left.") || key_code.contains(".right.") {
                        0
                    } else {
                        mods & 7
                    },
                ));
            }
        }
    } else if key_code == "key.keyboard.escape" {
        session.ui.notice.clear();
        if session.ui.typing {
            session.ui.typing = false;
        } else if session.ui.detail.take().is_none() {
            session.close = true;
        }
    } else if !session.ui.typing
        && host
            .mod_key(ID, MENU)
            .is_some_and(|(key, required)| key == key_code && mods & required.bits == required.bits)
    {
        session.close = true;
    } else if session.ui.typing && key_code == "key.keyboard.backspace" {
        session.ui.search.pop();
    }
}
