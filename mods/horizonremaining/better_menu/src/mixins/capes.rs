fn capes(fertig: (), game: &mut Game<'_>) -> () {
    use ::mod_better_menu::cape::klub;
    if ::mod_better_menu::cape::ruht() || !klub::verbunden() {
        return fertig;
    }
    let Some(r) = game.remote.as_ref() else { return fertig };
    let ich = r.profile;
    // Who wears what is worked out some twenty times a second. The game takes capes off again every
    // picture, so putting them on happens every time.
    let getragen = match klub::getragen() {
        Some(g) => g,
        None => {
            let nur_skins = |s: &Option<String>| s.clone().filter(|s| s.starts_with("skins/"));
            let mut alle: Vec<klub::Spieler> = Vec::with_capacity(r.level_players.len() + 1);
            for m in game.mobs.iter().filter(|m| &*m.kind.id == "minecraft:player") {
                if let Some(uuid) = r.level_players.get(&(m.id as i32)).copied() {
                    alle.push(klub::Spieler { nr: m.id, uuid, skin: nur_skins(&m.skin), name: r.tab_players.get(&uuid).map(|t| t.name.clone()) });
                }
            }
            if let Some(m) = game.player_model.as_ref() {
                alle.push(klub::Spieler { nr: m.id, uuid: ich, skin: nur_skins(&m.skin), name: None });
            }
            let konto = game.auth().map(|k| klub::Konto { name: k.name.clone(), uuid: k.uuid, sitzung: k });
            // At most half of the places for skins and capes the sheet has.
            let platz = horizon_client::hud::SKIN_SLOTS / 2;
            let (wer, ablagen) = {
                let bilder = game.skin_downloads.borrow();
                ::mod_better_menu::cape::zeige(ich, &alle, konto, &|ort| bilder.image(ort).map(<[u8]>::to_vec), platz)
            };
            let mut neu = klub::Getragen::default();
            for (a, anders) in ablagen {
                if anders || !(game.skin_slots.contains(&a.ort) && game.gui.atlas.sprites.contains_key(&a.ort)) {
                    if let Some(rgba) = a.rgba() {
                        game.store_skin(a.ort.clone(), rgba);
                    }
                }
                neu.orte.push(a.ort);
            }
            for (uuid, id) in wer {
                for s in alle.iter().filter(|s| s.uuid == uuid) {
                    neu.wer.push((s.nr, uuid == ich, klub::ort(&id, ::mod_better_menu::cape::bild::Stueck::Grund)));
                }
            }
            klub::trage(neu)
        }
    };
    if getragen.orte.is_empty() {
        return fertig;
    }
    {
        let mut bilder = game.skin_downloads.borrow_mut();
        getragen.orte.iter().for_each(|o| bilder.drawn(o));
    }
    if getragen.wer.is_empty() {
        return fertig;
    }
    // Skin Customization's cape switch counts here too.
    let eigener_an = game.settings.file.bool("modelPart_cape");
    let cape = |nr: u32| {
        let (_, eigen, ort) = &getragen.wer[getragen.wer.binary_search_by_key(&nr, |w| w.0).ok()?];
        (game.gui.atlas.sprites.contains_key(ort) && (!*eigen || eigener_an)).then_some(ort)
    };
    for m in game.mobs.iter_mut().chain(game.player_model.as_mut()) {
        if let Some(ort) = cape(m.id)
            && &*m.kind.id == "minecraft:player"
        {
            m.cape = Some(ort.clone());
        }
    }
}
