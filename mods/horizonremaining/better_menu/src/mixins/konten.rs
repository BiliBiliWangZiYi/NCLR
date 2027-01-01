fn konten() {
    // Der Launcher gibt dem Spiel die weiteren angemeldeten Konten für Splitscreen mit; dieselben
    // stehen im Menü zur Wahl. Sie bleiben im Speicher.
    let weitere = accounts()
        .into_iter()
        .map(|a| (a.name.clone(), a as ::mod_better_menu::konto::Sitzung))
        .collect();
    ::mod_better_menu::konto::merke(weitere);
}
