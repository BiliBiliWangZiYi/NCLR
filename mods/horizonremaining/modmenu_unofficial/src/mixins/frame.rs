fn modmenu_frame(game: &mut Game<'_>) {
    let open = game.screen == Screen::Options && game.ui.options.page() == Page::Mods;
    // Both screens have a row of icons, 24 apart: the place after the last is free.
    let main_page = game.title.as_ref().is_some_and(|title| {
        ::core::matches!(title.mode, horizon_client::title::Mode::Main)
    });
    let (w, h) = game.gui_size();
    let row_end = if main_page && game.screen != Screen::Options {
        // Asked of the screen, whose rows move with what else is on it.
        let children = game.title.as_ref().map(|title| title.init_children(w, h, &game.gui.atlas));
        let last = children.into_iter().flatten().find(|child| child.id == "accessibility-settings");
        last.map(|child| [child.bounds[0] + 24.0, child.bounds[1]])
    } else if game.title.is_none() && game.screen == Screen::Paused {
        let (x, y, _) = game.pause_layout(w, h).icons[3];
        Some([x + 24.0, y])
    } else {
        None
    };
    for request in ::modmenu::frame(open, game.title.is_none(), row_end) {
        let event = match request {
            ::modmenu::Request::Open => {
                if game.screen != Screen::Options {
                    let from_title = game.title.is_some();
                    game.open_options_at(from_title, Page::Mods);
                }
                continue;
            }
            ::modmenu::Request::Back => {
                if let Err(error) = game.options_key(KeyCode::Escape, None) {
                    log::warn!("Mod Menu: {error}");
                }
                continue;
            }
            ::modmenu::Request::Own(id) => {
                let dir = Game::game_dir().join("config").join(&id);
                let now = ::std::time::SystemTime::now().duration_since(::std::time::UNIX_EPOCH);
                let now = now.map_or(0, |now| now.as_millis());
                let _ = ::std::fs::create_dir_all(&dir);
                if let Err(error) = ::std::fs::write(dir.join("open"), now.to_string()) {
                    log::warn!("Mod Menu: {error}");
                    continue;
                }
                // Back to the game or its main menu, one screen at a time.
                for _ in 0..6 {
                    let closed = match game.screen {
                        Screen::Options => game.options_key(KeyCode::Escape, None),
                        Screen::Paused => game.key_pressed(KeyCode::Escape, KeyCode::Escape),
                        _ => break,
                    };
                    if let Err(error) = closed {
                        log::warn!("Mod Menu: {error}");
                        break;
                    }
                }
                continue;
            }
            ::modmenu::Request::KeyBinds => {
                game.ui.options.show(Page::KeyBinds);
                continue;
            }
            ::modmenu::Request::ConfigFolder => {
                let dir = Game::game_dir().join("config");
                let _ = ::std::fs::create_dir_all(&dir);
                crate::game::packs::open_folder(&dir);
                continue;
            }
            ::modmenu::Request::Press(i, j) | ::modmenu::Request::Slide(i, j, _) => {
                let page = game.settings.mods.installed.get_mut(i).and_then(|m| m.native.as_mut());
                let Some(setting) = page.and_then(|page| page.settings.get_mut(j)) else {
                    continue;
                };
                if let ::modmenu::Request::Slide(_, _, at) = request {
                    setting.value.slide(at);
                } else {
                    setting.value.click();
                }
                Event::NativeSetting(i, j)
            }
            ::modmenu::Request::Refresh(i) => Event::NativeSettings(i),
            ::modmenu::Request::Browse => Event::BrowseMods,
            ::modmenu::Request::Link(url) => Event::OpenLink(url),
            ::modmenu::Request::Copy(text) => Event::CopyText(text),
            ::modmenu::Request::ModsFolder => Event::OpenModFolder,
            ::modmenu::Request::Credits => Event::Credits,
            ::modmenu::Request::Sound => Event::ButtonClick,
        };
        if let Err(error) = game.handle_option_events(::std::vec![event]) {
            log::warn!("Mod Menu: {error}");
        }
    }
    if !::modmenu::wants_list() {
        return;
    }
    let vanilla = ::modmenu::wants_icon("minecraft")
        .then(|| ::std::fs::read(game.vanilla_root().join("pack.png")).ok())
        .flatten();
    let mods = &game.settings.mods;
    let mut icon_of = |id: &str, png: &[u8]| {
        let rgba = horizon_client::pack_screen::load_icon(png)?;
        let name = ::modmenu::icon_sprite(id);
        let side = ::modmenu::model::SPRITE;
        let small = ::modmenu::model::shrink(&rgba, side)?;
        let sprite = mod_api::Identifier::parse(&name).ok()?;
        let owner = Some(::modmenu::ID);
        let size = [side as u32; 2];
        let atlas = &mut game.gui.atlas;
        match game.dynamic_textures.create(atlas, owner, &sprite, size, &small) {
            Ok(()) => Some(::modmenu::model::Icon::Sprite(name)),
            Err(_) => ::modmenu::model::pixels(&rgba),
        }
    };
    let mut entries = ::std::vec![
        ::modmenu::model::Entry {
            id: "minecraft".into(),
            name: "Minecraft".into(),
            version: horizon_core::VANILLA_VERSION.into(),
            authors: ::std::vec!["Mojang Studios".into()],
            license: "Minecraft EULA".into(),
            license_url: Some("https://aka.ms/MinecraftEULA".into()),
            homepage: Some("https://www.minecraft.net/".into()),
            issues: Some("https://bugs.mojang.com/".into()),
            on: true,
            badges: ::std::vec![::modmenu::model::Badge::Minecraft],
            icon: vanilla.as_deref().and_then(|png| icon_of("minecraft", png)),
            ..::core::default::Default::default()
        },
        ::modmenu::model::Entry {
            id: "horizon".into(),
            name: "Horizon".into(),
            version: horizon_core::release::VERSION.into(),
            description: lang::get("horizon.mods.screen.horizon.description"),
            authors: ::std::vec!["Ludovic Marie and the Horizon contributors".into()],
            license: "MIT".into(),
            homepage: Some("https://github.com/horizon-rust/horizon".into()),
            issues: Some("https://github.com/horizon-rust/horizon/issues".into()),
            on: true,
            icon: Some(::modmenu::model::Icon::Sprite(
                "modmenu:gui/sprites/horizon".into(),
            )),
            ..::core::default::Default::default()
        },
    ];
    for (index, installed) in mods.installed.iter().enumerate() {
        let info = mods.info.get(&installed.id).cloned().unwrap_or_default();
        let page = installed.native.clone().unwrap_or_default();
        let settings = page.settings.into_iter().map(|setting| ::modmenu::model::Setting {
            key: setting.key,
            label: setting.label,
            tooltip: setting.tooltip,
            category: setting.category,
            value: match setting.value {
                horizon_client::mod_list::NativeSettingValue::Toggle(on) => {
                    ::modmenu::model::Value::Toggle(on)
                }
                horizon_client::mod_list::NativeSettingValue::Choice { options, index } => {
                    ::modmenu::model::Value::Choice { options, index }
                }
                horizon_client::mod_list::NativeSettingValue::Range { min, max, step, value } => {
                    ::modmenu::model::Value::Range { min, max, step, value }
                }
                horizon_client::mod_list::NativeSettingValue::Color(rgb) => {
                    ::modmenu::model::Value::Color(rgb)
                }
                horizon_client::mod_list::NativeSettingValue::Text { value, .. } => {
                    ::modmenu::model::Value::Text(value)
                }
                horizon_client::mod_list::NativeSettingValue::TextList { values, .. } => {
                    ::modmenu::model::Value::Text(values.join(", "))
                }
            },
        });
        let listings = &game.ui.options.mod_browser.listings;
        let listing = listings.iter().find(|l| l.id == installed.id && l.has_update());
        // The game lists native mods without their icon: it is read from the package.
        let png = if !::modmenu::wants_icon(&installed.id) {
            None
        } else if let Some(png) = info.icon.as_deref() {
            Some(png.to_vec())
        } else if ::modmenu::search_package(&installed.id) {
            let dir = Game::game_dir().join(horizon_client::mod_list::NATIVE_DIR);
            horizon_mod_package::find(&dir)
                .iter()
                .filter_map(|path| horizon_mod_package::Package::read(path).ok())
                .find(|package| package.manifest.id == installed.id)
                .and_then(|package| package.icon.map(|icon| icon.bytes().to_vec()))
        } else {
            None
        };
        let icon = png.and_then(|png| icon_of(&installed.id, &png));
        entries.push(::modmenu::model::Entry {
            index: Some(index),
            id: installed.id.clone(),
            name: if info.name.is_empty() { installed.title.clone() } else { info.name },
            version: info.version,
            description: installed.description.clone(),
            authors: info.authors,
            credits: info.credits,
            license: info.license,
            license_url: info.license_url,
            homepage: info.homepage,
            issues: info.issues,
            problem: installed.problem.clone(),
            on: mods.is_on(index),
            warnings: info.warnings,
            settings: settings.collect(),
            has_keys: !page.mappings.is_empty(),
            icon,
            update: listing.map(|l| (l.version.clone(), l.page.clone())),
            ..::core::default::Default::default()
        });
    }
    ::modmenu::list(entries, Game::game_dir());
}