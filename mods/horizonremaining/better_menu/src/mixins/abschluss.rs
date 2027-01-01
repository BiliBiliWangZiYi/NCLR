fn abschluss(game: &mut Game<'_>, hud: HudBatch, size: [u32; 2]) -> HudBatch {
    type Maler = fn(
        &mut horizon_client::gfx::Renderer,
        &::std::sync::Arc<::std::sync::Mutex<horizon_client::hud::dynamic_textures::DynamicTextureGpuStore>>,
    );
    // Schalter aus dem Menü, die eigentlich Einstellungen des Spiels sind.
    let extras = &game.settings.extras;
    if let Some([wieder, geteilt]) = ::mod_better_menu::konto::abgleich([extras.auto_reconnect, extras.splitscreen]) {
        game.settings.extras.auto_reconnect = wieder;
        game.settings.extras.splitscreen = geteilt;
        game.settings.save(&Game::options_path());
    }
    if ::mod_better_menu::lager().richtet_aus()
        && let Some(figur) = game.player_model.as_mut()
    {
        figur.body_yaw = figur.head_yaw;
        figur.previous_body_yaw = figur.previous_head_yaw;
    }
    let laedt = ::mod_better_menu::lager().laedt(::std::time::Instant::now());
    ::mod_better_menu::wahl::melde_grenze(game.settings.max_fps);
    let Some(maler) = ::mod_better_menu::buehne::maler(|m| m.downcast_ref::<Maler>().copied()) else {
        return hud;
    };
    ::mod_better_menu::buehne::melde_moeglich();
    let name = ::mod_better_menu::buehne::BILD;
    if !::mod_better_menu::buehne::wartet() || size[0] == 0 || size[1] == 0 {
        // In der Welt braucht es das Menü nicht: den Speicher auf der Grafikkarte zurückgeben.
        if game.player.is_some()
            && ::mod_better_menu::buehne::ausgedient()
            && let Some(renderer) = game.renderer.as_mut()
        {
            maler(renderer, &game.dynamic_textures.gpu_store());
            if let Ok(id) = mod_api::Identifier::parse(name) {
                let _ = game.dynamic_textures.update(Some("better_menu"), &id, [1, 1], &[3, 5, 9, 255]);
            }
        }
        return hud;
    }
    if game.dynamic_textures.lookup(::mod_better_menu::KANALBILD).is_none()
        && let Ok(id) = mod_api::Identifier::parse(::mod_better_menu::KANALBILD)
        && let Ok((w, h, rgba)) = horizon_client::hud::decode_bytes(::mod_better_menu::panda::PNG)
        && let Err(fehler) = game.dynamic_textures.create(&game.gui.atlas, Some("better_menu"), &id, [w, h], &rgba)
    {
        log::warn!("Better Menu: {fehler}");
    }
    drop(::mod_better_menu::buehne::FRUEH.lock().unwrap_or_else(::std::sync::PoisonError::into_inner).take());
    let mut frisch = false;
    // Das Bild liegt als eigene Textur im Spiel; nur bei neuer Fenstergröße wird sie neu angelegt.
    if game.dynamic_textures.lookup(name).is_none_or(|(_, da)| da != size)
        && let Ok(id) = mod_api::Identifier::parse(name)
    {
        frisch = true;
        let schwarz = [3u8, 5, 9, 255].repeat(size[0] as usize * size[1] as usize);
        let wem = Some("better_menu");
        let ergebnis = if game.dynamic_textures.lookup(name).is_some() {
            game.dynamic_textures.update(wem, &id, size, &schwarz)
        } else {
            game.dynamic_textures.create(&game.gui.atlas, wem, &id, size, &schwarz)
        };
        if let Err(fehler) = ergebnis {
            log::warn!("Better Menu: {fehler}");
            ::mod_better_menu::buehne::melde_kaputt();
            return hud;
        }
    }
    // Der Skin der Figur muss im Atlas liegen. Lädt ein Server beim Verbinden sein Ressourcenpaket,
    // ist der Atlas neu und leer, und auf diesem Bildschirm trägt ihn das Spiel nicht selbst nach.
    // --- Capes ---
    {
    use ::mod_better_menu::cape::klub;
    if !klub::verbunden() {
        fn bote() -> ureq::Agent {
            ureq::AgentBuilder::new().timeout(::std::time::Duration::from_secs(20)).redirects(0).build()
        }
        fn sitzung(s: &klub::Sitzung) -> ::core::result::Result<&horizon_client::auth::AuthSession, String> {
            s.downcast_ref::<horizon_client::auth::AuthSession>().ok_or_else(String::new)
        }
        klub::verbinde(klub::Bruecke {
            skin_holen: |s| {
                use ::mod_better_menu::sprache::t;
                use ::std::io::Read as _;
                let texturen = horizon_client::auth::own_textures(sitzung(s)?)
                    .ok_or_else(|| t("Mojang antwortet gerade nicht. Versuch es gleich nochmal.", "Mojang doesn't answer right now. Try again in a moment.").to_owned())?;
                let url = texturen
                    .skin
                    .ok_or_else(|| t("Dein Konto hat noch keinen eigenen Skin. Lad zuerst einen hoch.", "Your account has no skin of its own yet. Upload one first.").to_owned())?;
                let url = url.replacen("http://", "https://", 1);
                let nicht = |_| t("Dein Skin lässt sich nicht laden.", "Your skin can't be loaded.").to_owned();
                let antwort = bote().get(&url).call().map_err(|e| nicht(e.to_string()))?;
                let mut png = Vec::new();
                antwort.into_reader().take(1 << 20).read_to_end(&mut png).map_err(|e| nicht(e.to_string()))?;
                Ok((png, texturen.slim))
            },
            // Mojang's own way to change a skin; the sign-in goes there and nowhere else.
            skin_setzen: |s, png, schmal| {
                use ::mod_better_menu::sprache::t;
                let konto = sitzung(s)?;
                let grenze = "cape-club-5c1e0b7d9a42";
                let mut inhalt = format!(
                    "--{grenze}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{}\r\n--{grenze}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n",
                    if schmal { "slim" } else { "classic" }
                )
                .into_bytes();
                inhalt.extend_from_slice(png);
                inhalt.extend_from_slice(format!("\r\n--{grenze}--\r\n").as_bytes());
                let antwort = bote()
                    .post("https://api.minecraftservices.com/minecraft/profile/skins")
                    .set("Authorization", &format!("Bearer {}", konto.access_token()))
                    .set("Content-Type", &format!("multipart/form-data; boundary={grenze}"))
                    .send_bytes(&inhalt);
                match antwort {
                    Ok(a) if a.status() == 200 => Ok(()),
                    Err(ureq::Error::Status(401 | 403, _)) => Err(t("Mojang lehnt die Anmeldung ab. Starte Horizon neu.", "Mojang rejected the sign-in. Restart Horizon.").into()),
                    Err(ureq::Error::Status(429, _)) => Err(t("Zu oft gewechselt. Warte ein paar Minuten.", "Changed too often. Wait a few minutes.").into()),
                    Ok(a) | Err(ureq::Error::Status(_, a)) => Err(format!("Mojang: {} ({})", t("abgelehnt", "refused"), a.status())),
                    Err(_) => Err(t("Keine Verbindung zu Mojang.", "Cannot reach Mojang.").into()),
                }
            },
            png: |bytes| horizon_client::hud::decode_image_bytes(bytes).ok(),
            neue_form: |w, h, p| horizon_client::skins::process_legacy_skin(w, h, p),
        });
    }
        // Im Menü und beim Verbinden; in der Welt übernimmt das der Eingriff `capes`.
        if game.remote.as_ref().is_none_or(|r| r.level_players.is_empty()) {
            let konto = game.auth().map(|k| klub::Konto { name: k.name.clone(), uuid: k.uuid, sitzung: k });
            let ablagen = {
                let seite = ::mod_better_menu::lager().capes_noetig();
                let mut k = klub::klub();
                k.konto = konto;
                k.bereite_vor();
                let mut wer: Vec<_> = k.eigener.iter().map(|c| (c.id.clone(), klub::Wunsch::Ganz)).collect();
                wer.extend(seite);
                k.ablagen(&wer, horizon_client::hud::SKIN_SLOTS / 2)
            };
            let mut alle_da = true;
            for (a, anders) in ablagen {
                let da = game.skin_slots.contains(&a.ort) && game.gui.atlas.sprites.contains_key(&a.ort);
                if (anders || !da) && let Some(rgba) = a.rgba() {
                    game.store_skin(a.ort.clone(), rgba);
                    frisch |= !da;
                }
                alle_da &= game.gui.atlas.sprites.contains_key(&a.ort);
                game.skin_downloads.borrow_mut().drawn(&a.ort);
            }
            ::mod_better_menu::cape::melde_bereit(alle_da);
        }
    }
    // --- Ende Capes ---
    if let Some(haut) = ::mod_better_menu::skin::aktuell() {
        if !game.skin_slots.contains(&haut.ort) || !game.gui.atlas.sprites.contains_key(&haut.ort) {
            game.store_skin(haut.ort.clone(), haut.rgba.to_vec());
            // Hochgeladen ist er erst mit diesem Bild; so lange bleibt das vorige stehen.
            frisch = true;
        }
        game.skin_downloads.borrow_mut().drawn(&haut.ort);
    }
    if let Some((griff, _)) = game.dynamic_textures.lookup(name) {
        if !frisch && ::mod_better_menu::buehne::zu_frueh(laedt) {
            return hud;
        }
        let atlas = &game.gui.atlas;
        ::mod_better_menu::buehne::loese(&|n| atlas.gui_lookup(n).or_else(|| atlas.gui_lookup(::mod_better_menu::skin::ersatz(n)?)).map(|r| [r.u0, r.v0, r.u1, r.v1]), size, griff);
        // Eine eben erst angelegte Textur gibt es auf der Grafikkarte ab dem nächsten Bild.
        if !frisch && let Some(renderer) = game.renderer.as_mut() {
            maler(renderer, &game.dynamic_textures.gpu_store());
        }
    }
    hud
}
