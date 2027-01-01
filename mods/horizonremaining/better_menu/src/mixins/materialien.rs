fn materialien(
    registry: &horizon_world::registry::BlockRegistry,
    ids: &BlockIds,
) -> ::core::ops::ControlFlow<Vec<i32>> {
    use horizon_world::{
        chunk::BlockState,
        fluid::{FluidKind, FluidState},
        registry::BlockStateId,
    };
    // Dieselbe Rechnung wie im Spiel, das dafür bei jedem Beitreten fast eine Sekunde braucht, in der
    // kein Bild kommt: es durchsucht für jeden Zustand jedes Blocks alle Zeilen des Shaderpacks.
    // Hier merkt sich jeder Block, wonach die Zeilen gefragt haben und was herauskam: Zustände, die
    // darauf dasselbe antworten, bekommen dieselbe Nummer. Verteilt auf mehrere Kerne.
    #[derive(Default)]
    struct Gemerkt<'r> {
        name: &'r str,
        antworten: Vec<(Vec<(String, Option<&'r str>)>, i32)>,
    }
    fn material<'r>(ids: &BlockIds, gemerkt: &mut Gemerkt<'r>, state: &'r BlockState) -> i32 {
        let wert = |k: &str| state.properties.get(k).map(String::as_str);
        if gemerkt.name != &*state.name {
            *gemerkt = Gemerkt { name: &state.name, antworten: Vec::new() };
        }
        if let Some((_, nr)) = gemerkt.antworten.iter().find(|(fragen, _)| fragen.iter().all(|(k, v)| wert(k) == *v)) {
            return *nr;
        }
        let fragen = ::core::cell::RefCell::new(Vec::new());
        let nr = ids.id(&state.name, |k| {
            let v = wert(k);
            fragen.borrow_mut().push((k.to_owned(), v));
            v
        });
        let nr = nr.unwrap_or(-1);
        gemerkt.antworten.push((fragen.into_inner(), nr));
        nr
    }
    let stueck = |ab: usize, ziel: &mut [i32]| {
        let mut gemerkt = Gemerkt::default();
        let quelle = |name: &str| registry.default_state(name).and_then(|id| registry.state(id)).map_or(-1, |s| material(ids, &mut Gemerkt::default(), s));
        let fluessig = [("minecraft:water", quelle("minecraft:water")), ("minecraft:lava", quelle("minecraft:lava"))];
        for (i, z) in ziel.chunks_mut(2).enumerate() {
            let Some(state) = registry.state(BlockStateId((ab + i) as u32)) else { continue };
            let modell = material(ids, &mut gemerkt, state);
            let fluid = match FluidState::from_block(state).unwrap_or(FluidState::EMPTY).kind() {
                FluidKind::Empty => -1,
                FluidKind::Mod(_) | FluidKind::ModFlowing(_) => modell,
                art => {
                    let (name, nr) = fluessig[usize::from(matches!(art, FluidKind::Lava | FluidKind::FlowingLava))];
                    if state.name == name { modell } else { nr }
                }
            };
            z.copy_from_slice(&[modell, fluid]);
        }
    };
    let zahl = registry.len();
    let kerne = ::std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8);
    let je = zahl.div_ceil(kerne).max(1);
    let mut alle = vec![-1i32; zahl * 2];
    ::std::thread::scope(|s| {
        for (nr, ziel) in alle.chunks_mut(je * 2).enumerate() {
            let stueck = &stueck;
            s.spawn(move || stueck(nr * je, ziel));
        }
    });
    ::core::ops::ControlFlow::Break(alle)
}
