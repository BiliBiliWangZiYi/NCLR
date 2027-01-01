//! O que o jogo pergunta de cada bloco: onde cabe, o que muda com o vizinho e o que o clique faz.
use crate::estado::{self, Kind, NS, Pos, St, at, fit, partner, partner_stands, place, replaceable};
use crate::{FISH, mundo, storage};
use mod_api::{
    BlockClick, BlockEntityRef, BlockPart, BlockState, BlockUpdateFlags, ClipBlock, ClipFluid, Compound, Direction, EntityInsideEvent, Hand, Host, HostSide, HostTransaction, Identifier, InsideEffect, InteractionResult, ItemPart, ItemStack, LevelHost, LevelRandomHost, LevelRef, LevelTicksHost,
    OnBlockPlacedByEvent, PlayerRef, ServerHost, SoundSource, StateForPlacementEvent, Tag, UpdateShapeEvent, UseItemEvent, UseItemOnEvent, UseWithoutItemEvent,
};

pub fn level_look(level: &dyn LevelHost) -> impl Fn(Pos) -> Option<St> + '_ {
    move |p| level.block_state(p).and_then(|s| level.state_string(s)).map(|t| St::parse(&t))
}
pub fn host_look<'a>(host: &'a dyn ServerHost, level: LevelRef) -> impl Fn(Pos) -> Option<St> + 'a {
    move |p| level.block_state(host, p).and_then(|s| host.block_state_string(s)).map(|t| St::parse(&t))
}
fn dir_name(d: Direction) -> &'static str {
    match d {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// O lado do bloco em que o clique caiu.
pub fn face_name(click: &BlockClick<'_>) -> &'static str {
    match click.hit.face {
        [0, 1, 0] => "up",
        [0, -1, 0] => "down",
        [_, _, -1] => "north",
        [_, _, 1] => "south",
        [-1, _, _] => "west",
        _ => "east",
    }
}

/// Se o clique, com um móvel na mão, é para pôr em cima deste. Vale igual no cliente e no servidor.
pub fn sets_on_top(host: &HostSide<'_>, click: &BlockClick<'_>) -> bool {
    let Some(stack) = click.stack else { return false };
    let (held, st) = match host {
        HostSide::Client(host) => {
            let state = host.client_session().client_level().and_then(|l| l.block_state(&**host, click.pos));
            (stack.item().id(&**host), state.and_then(|s| crate::visual::read(&**host, s)).map(|s| (*s).clone()))
        }
        HostSide::Server(host) => (stack.item().id(&**host), host.level(&click.dimension.key().id().to_string()).and_then(|l| host_look(&**host, l)(click.pos))),
    };
    st.is_some_and(|s| estado::sets_on_top(&s, &held, "up"))
}

/// Troca o estado e avisa os vizinhos, para as emendas deles.
pub fn set(host: &mut dyn ServerHost, level: LevelRef, p: Pos, st: &St) -> bool {
    write(host, level, p, st, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
}
/// Troca só o que se vê, sem acordar os vizinhos.
pub fn show(host: &mut dyn ServerHost, level: LevelRef, p: Pos, st: &St) -> bool {
    write(host, level, p, st, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE)
}
fn write(host: &mut dyn ServerHost, level: LevelRef, p: Pos, st: &St, flags: BlockUpdateFlags) -> bool {
    let Some(state) = host.block_state_id(&st.text()) else { return false };
    matches!(level.set_block(host, p, state, flags), Ok(true))
}
/// Muda uma propriedade do bloco e da outra parte dele.
pub fn show_whole(host: &mut dyn ServerHost, level: LevelRef, p: Pos, k: &str, v: &str) {
    let Some(st) = host_look(&*host, level)(p) else { return };
    show(host, level, p, &st.clone().with(k, v));
    if let Some((d, _)) = partner(&st) {
        let q = at(p, d);
        let other = host_look(&*host, level)(q);
        if let Some(o) = other.filter(|o| o.kind().is_some()) {
            show(host, level, q, &o.with(k, v));
        }
    }
}
pub fn sound(host: &mut dyn ServerHost, level: LevelRef, p: Pos, name: &str, volume: f32, pitch: f32) {
    level.play_sound(host, &format!("minecraft:{name}"), p.map(|v| f64::from(v) + 0.5), SoundSource::Blocks, volume, pitch);
}

pub fn stack_of(host: &dyn Host, id: &str) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, 1)
}
/// Gasta um do que está na mão e entrega outro no lugar, se houver. No criativo, nada é gasto.
fn swap_held(host: &mut dyn ServerHost, click: &BlockClick<'_>, back: Option<ItemStack>) {
    let (Some(held), Some(player)) = (click.stack.cloned(), host.player(click.player)) else { return };
    let creative = player.is_creative(&*host) == Some(true);
    let slot = if click.hand == Hand::Main { player.selected_slot(&*host).map(|s| s as u32) } else { Some(40) };
    let rest = if creative { Some(held.clone()) } else { held.shrink(1) };
    let mut back = back.filter(|_| !creative || click.stack.is_some_and(|s| s.item().id(&*host) != "minecraft:bucket"));
    if let Some(slot) = slot.filter(|_| !creative) {
        let new = if rest.is_none() { back.take() } else { rest };
        let _ = player.set_inventory_slot(host, slot, new);
    }
    if let Some(stack) = back {
        give(host, player, click.pos, stack);
    }
}
/// Entrega o item no primeiro espaço vazio do inventário, ou larga em cima do bloco.
fn give(host: &mut dyn ServerHost, player: PlayerRef, p: Pos, stack: ItemStack) {
    let free = player.inventory_slots(&*host).and_then(|full| (0..36u32).find(|n| full.iter().all(|(k, _)| k != n)));
    if let Some(slot) = free {
        if player.set_inventory_slot(host, slot, Some(stack.clone())).is_ok() {
            return;
        }
    }
    let level = host.player(player.uuid()).and_then(|p| p.entity().level(&*host));
    if let Some(level) = level {
        let _ = level.pop_resource(host, at(p, "up"), stack);
    }
}

/// A altura do assento, em blocos.
pub const SOFA: f64 = 9.0 / 16.0;
pub const CHAIR: f64 = 11.0 / 16.0;
pub const TOILET: f64 = 10.0 / 16.0;
/// O que vira café.
pub const BEANS: &str = "minecraft:cocoa_beans";
/// O axolote entra e sai do aquário no balde, com a cor, a idade e o nome que ele tem.
pub const AXOLOTL: &str = "minecraft:axolotl_bucket";
/// O controle da TV, e de quantos blocos ele alcança.
pub const REMOTE: &str = "modern_house:remote_control";
const RANGE: f64 = 24.0;

/// Se um clique neste bloco é nosso. O cliente pergunta antes de adivinhar: sem isso ele mostraria, por um instante, a porta
/// já aberta ou um bloco posto que o servidor não pôs.
pub fn takes_click(st: &St, held: &str, sneaking: bool) -> bool {
    let Some(kind) = st.kind() else { return false };
    if sneaking && estado::dye(held).is_some_and(|c| st.painted(c).is_some()) {
        return true;
    }
    if sneaking && !held.is_empty() {
        return false;
    }
    let item = estado::kind(held).map(|k| k.0);
    match kind {
        Kind::Sink => matches!(held, "minecraft:bucket" | "minecraft:water_bucket" | "minecraft:glass_bottle"),
        Kind::Aquarium => fish_in(held).is_some() || matches!(held, AXOLOTL | "minecraft:bucket") || !st.is("fish", "0") && item != Some(Kind::Aquarium),
        Kind::Rug => matches!(item, Some(Kind::Chair | Kind::CoffeeTable | Kind::DiningTable)),
        Kind::Chair | Kind::CoffeeTable | Kind::DiningTable if sneaking => !st.is("rug", "none"),
        Kind::CoffeeTable | Kind::DiningTable => item == Some(Kind::Rug) && st.is("rug", "none"),
        Kind::Sofa => !sneaking,
        Kind::Scarecrow => held.is_empty(),
        // Com outra fita na mão, a vontade é emendar.
        Kind::LedStrip => item != Some(Kind::LedStrip),
        // Com outro chuveiro na mão, a vontade é emendar.
        Kind::Shower => item != Some(Kind::Shower),
        Kind::CoffeeMaker => held.is_empty() || held == BEANS || !st.is("stage", "empty"),
        Kind::Bed | Kind::Stove | Kind::Clock | Kind::DigitalClock => false,
        _ => true,
    }
}

/// Agachado e com um corante na mão, o clique pinta o móvel. Gasta um corante e não mexe no que está guardado.
///
/// O jogo não pergunta nada ao bloco quando o jogador agacha com um item na mão, por isso isto vem do clique em si.
pub fn paint(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(color) = click.stack.and_then(|s| estado::dye(&s.item().id(&*host))) else { return false };
    let dim = click.dimension.key().id().to_string();
    let (Some(level), Some(player)) = (host.level(&dim), host.player(click.player)) else { return false };
    if player.entity().is_shift_key_down(&*host) != Some(true) {
        return false;
    }
    let new = estado::paints(&host_look(&*host, level), click.pos, color);
    if new.is_empty() {
        return false;
    }
    // Com alguém dentro do armário ou deitado na cama, espera.
    if new.iter().any(|(p, st)| st.on("occupied") || mundo::in_use(&dim, *p)) {
        mundo::tell(host, click.player, "busy", None);
        return true;
    }
    let mut done = Vec::new();
    for (p, st) in new {
        if repaint(host, level, p, &st) {
            done.push(p);
        }
    }
    if done.is_empty() {
        return true;
    }
    refit(host, level, done);
    swap_held(host, click, None);
    sound(host, level, click.pos, "item.dye.use", 1.0, 1.0);
    true
}
/// Troca o bloco pelo de outra cor. Para o jogo é outro bloco, e o que ele guarda iria para o chão: os itens saem antes e voltam depois.
fn repaint(host: &mut dyn ServerHost, level: LevelRef, p: Pos, st: &St) -> bool {
    let slots = st.kind().and_then(storage).map_or(0, |s| s.0 as u32);
    if slots == 0 {
        return show(host, level, p, st);
    }
    let Some(old) = host.block_entity(level, p) else { return false };
    let mut items = Vec::new();
    for slot in 0..slots {
        match old.item_slot(&*host, slot) {
            Ok(Some(stack)) => items.push((slot, stack)),
            Ok(None) => {}
            Err(_) => return false,
        }
    }
    if !fill(host, old, items.iter().map(|(slot, _)| (*slot, None)).collect()) {
        return false;
    }
    let changed = show(host, level, p, st);
    // Também quando a troca não deu certo: aí os itens voltam para o móvel de antes.
    let back = host.block_entity(level, p).is_some_and(|new| fill(host, new, items.iter().map(|(slot, s)| (*slot, Some(s.clone()))).collect()));
    if !back {
        eprintln!("[modern_house] o móvel em {p:?} não aceitou os itens de volta; eles ficaram no chão");
        for (_, stack) in items {
            let _ = level.pop_resource(host, at(p, "up"), stack);
        }
    }
    changed
}
/// Põe tudo ou nada.
fn fill(host: &mut dyn ServerHost, entity: BlockEntityRef, slots: Vec<(u32, Option<ItemStack>)>) -> bool {
    host.transaction(|host, tx| {
        for (slot, stack) in slots {
            if !entity.set_item_slot(host, tx, slot, stack).map_err(|_| ())? {
                return Err(());
            }
        }
        Ok(())
    })
    .is_ok()
}
/// Acerta as emendas de quem mudou e, daí para fora, de quem depende deles.
pub fn refit(host: &mut dyn ServerHost, level: LevelRef, changed: Vec<Pos>) {
    let around = |p: Pos| ["north", "south", "west", "east", "up", "down"].map(|d| at(p, d));
    let mut todo: std::collections::VecDeque<Pos> = changed.iter().flat_map(|p| around(*p).into_iter().chain([*p])).collect();
    let mut left = 4096;
    while let Some(p) = todo.pop_front() {
        left -= 1;
        if left == 0 {
            break;
        }
        let new = {
            let look = host_look(&*host, level);
            look(p).filter(|s| s.kind().is_some()).and_then(|s| Some(fit(&look, p, &s)).filter(|n| *n != s))
        };
        if let Some(st) = new {
            if show(host, level, p, &st) {
                todo.extend(around(p));
            }
        }
    }
}

/// Quem entra pegando fogo num chuveiro ligado se apaga. O jogo só pergunta quando alguém encosta num chuveiro.
pub struct Wet;

#[mod_api::horizon_part]
impl BlockPart for Wet {
    fn entity_inside(&self, level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        if level.is_client_side() {
            return;
        }
        let Some(st) = level.state_string(event.state).map(|t| St::parse(&t)).filter(|s| s.on("running")) else { return };
        event.effects.apply(InsideEffect::Extinguish);
        let p = [event.pos.x, event.pos.y, event.pos.z];
        // Um chuveiro que já estava ligado quando o mundo abriu volta a fazer barulho.
        mundo::shower_runs(event.dimension, if st.is("half", "upper") { at(p, "down") } else { p });
    }
}

pub struct Rules;

#[mod_api::horizon_part]
impl BlockPart for Rules {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let st = St::parse(&level.state_string(event.state)?);
        let high = event.context.hit[1].rem_euclid(1.0) >= 0.5;
        let st = if st.kind() == Some(Kind::LedStrip) { st.with("half", if high { "top" } else { "bottom" }) } else { st };
        // A cama, a porta e o fogão são postos pelo jogo, como os dele.
        if matches!(st.kind()?, Kind::Bed | Kind::GlassDoor | Kind::Stove) {
            return None;
        }
        let c = event.context;
        let yaw = c.yaw;
        let (p, hit, face) = ([c.pos.x, c.pos.y, c.pos.z], [c.hit_pos.x, c.hit_pos.y, c.hit_pos.z], dir_name(c.face));
        match place(&level_look(level), p, st, hit, face, estado::looking(yaw)) {
            None => Some(None),
            Some(st) => level.block_state_id(&st.text()).map(Some),
        }
    }

    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        let level: &dyn LevelHost = &*level;
        let st = St::parse(&level.state_string(event.state)?);
        let kind = st.kind()?;
        let p = [event.pos.x, event.pos.y, event.pos.z];
        let d = dir_name(event.direction);
        let look = level_look(level);
        let gone = partner(&st).is_some_and(|(side, _)| side == d) && !partner_stands(&look, p, &st)
            || estado::hangs_on(&st) == Some(d) && replaceable(&look(at(p, d)));
        if gone {
            return level.block_state_id("minecraft:air");
        }
        let mut new = fit(&look, p, &st);
        // As duas folhas da porta de correr andam juntas, também com redstone.
        if kind == Kind::GlassDoor && d == estado::door_free_side(&st) {
            if let Some((_, other)) = estado::door_pair(&look, p, &st) {
                new = new.with("open", other.get("open"));
            }
        }
        (new != st).then(|| level.block_state_id(&new.text())).flatten()
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let held = click.stack?.item().id(&*host);
        let st = St::parse(&host.block_state_string(event.state)?);
        let level = host.level(&click.dimension.key().id().to_string())?;
        with_item(host, level, st, &held, click).then_some(InteractionResult::Success)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let st = St::parse(&host.block_state_string(event.state)?);
        let dim = click.dimension.key().id().to_string();
        let level = host.level(&dim)?;
        with_hand(host, level, &dim, st, click).then_some(InteractionResult::Success)
    }
}

/// O balde do axolote que mora neste bloco de aquário, se há um.
pub fn axolotl(host: &dyn ServerHost, level: LevelRef, p: Pos) -> Option<String> {
    match host.block_entity(level, p)?.data(host)?.get(&"axolotl".into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()).filter(|s| !s.is_empty()),
        _ => None,
    }
}
/// Guarda ou, com um texto vazio, tira o axolote. O número é o que os clientes recebem para desenhar.
pub fn keep_axolotl(host: &mut dyn ServerHost, level: LevelRef, p: Pos, bucket: &str) -> bool {
    let Some(tank) = host.block_entity(level, p) else { return false };
    let dim = level.dimension().id(&*host).map(|d| d.to_string()).unwrap_or_default();
    let mut data = Compound::new();
    data.insert("axolotl".into(), Tag::String(bucket.into()));
    // Em que mundo soltá-lo se o aquário quebrar.
    data.insert("axolotl_home".into(), Tag::String(dim.as_str().into()));
    data.insert("axolotl_look".into(), Tag::Int(estado::axolotl_look(bucket)));
    tank.merge_data(host, data) == Ok(true)
}

/// O item que volta e o peixe que fica, para cada peixe pescado e cada balde com peixe.
fn fish_in(held: &str) -> Option<(&'static str, Option<&'static str>)> {
    Some(match held.strip_prefix("minecraft:")? {
        "cod" => ("minecraft:cod", None),
        "salmon" => ("minecraft:salmon", None),
        "tropical_fish" => ("minecraft:tropical_fish", None),
        "pufferfish" => ("minecraft:pufferfish", None),
        "cod_bucket" => ("minecraft:cod", Some("minecraft:water_bucket")),
        "salmon_bucket" => ("minecraft:salmon", Some("minecraft:water_bucket")),
        "tropical_fish_bucket" => ("minecraft:tropical_fish", Some("minecraft:water_bucket")),
        "pufferfish_bucket" => ("minecraft:pufferfish", Some("minecraft:water_bucket")),
        _ => return None,
    })
}

fn with_item(host: &mut dyn ServerHost, level: LevelRef, st: St, held: &str, click: &BlockClick<'_>) -> bool {
    let p = click.pos;
    match st.kind() {
        Some(Kind::Sink) => {
            let (back, noise) = match held {
                "minecraft:bucket" => (stack_of(&*host, "minecraft:water_bucket"), "item.bucket.fill"),
                "minecraft:water_bucket" => (stack_of(&*host, "minecraft:bucket"), "item.bucket.empty"),
                "minecraft:glass_bottle" => (host.item_from_snbt(r#"{id:"minecraft:potion",count:1,components:{"minecraft:potion_contents":{potion:"minecraft:water"}}}"#), "item.bottle.fill"),
                _ => return false,
            };
            if back.is_none() {
                return false;
            }
            swap_held(host, click, back);
            sound(host, level, p, noise, 1.0, 1.0);
            true
        }
        Some(Kind::Aquarium) if held == AXOLOTL => {
            let tank = estado::tank(&host_look(&*host, level), p);
            let Some((q, _)) = tank.into_iter().find(|(q, _)| axolotl(&*host, level, *q).is_none()) else {
                mundo::tell(host, click.player, "axolotls", None);
                return true;
            };
            let Some(bucket) = click.stack.and_then(|s| host.item_to_snbt(s)) else { return false };
            if !keep_axolotl(host, level, q, &bucket) {
                return false;
            }
            let empty = stack_of(&*host, "minecraft:bucket");
            swap_held(host, click, empty);
            sound(host, level, p, "item.bucket.empty_axolotl", 1.0, 1.0);
            true
        }
        // Com um balde vazio, o axolote volta para ele: primeiro o do bloco clicado.
        Some(Kind::Aquarium) if held == "minecraft:bucket" => {
            let tank = estado::tank(&host_look(&*host, level), p);
            let Some((q, saved)) = tank.into_iter().find_map(|(q, _)| Some((q, axolotl(&*host, level, q)?))) else { return false };
            let (Some(full), Some(player)) = (host.item_from_snbt(&saved), host.player(click.player)) else { return false };
            if !keep_axolotl(host, level, q, "") {
                return false;
            }
            if player.is_creative(&*host) == Some(true) {
                give(host, player, p, full);
            } else {
                swap_held(host, click, Some(full));
            }
            sound(host, level, p, "item.bucket.fill_axolotl", 1.0, 1.0);
            true
        }
        Some(Kind::Aquarium) => {
            let Some((fish, back)) = fish_in(held) else { return false };
            // Neste bloco ou, se ele já está cheio, em outro do mesmo aquário.
            let count = |s: &St| s.get("fish").parse::<usize>().unwrap_or(FISH);
            let room = estado::tank(&host_look(&*host, level), p).into_iter().find(|(_, s)| count(s) < FISH);
            let Some((p, st)) = room else {
                mundo::tell(host, click.player, "full", None);
                return true;
            };
            let (Some(tank), Some(stack)) = (host.block_entity(level, p), stack_of(&*host, fish)) else { return false };
            let n = count(&st);
            let put = host.transaction(|host, tx| tank.set_item_slot(host, tx, n as u32, Some(stack)).map_err(|_| ()).and_then(|ok| ok.then_some(()).ok_or(())));
            if put.is_err() {
                return false;
            }
            // Mudar o estado é o que leva a lista de peixes para os clientes.
            show(host, level, p, &st.with("fish", &(n + 1).to_string()));
            let back = back.and_then(|b| stack_of(&*host, b));
            swap_held(host, click, back);
            sound(host, level, p, "item.bucket.empty_fish", 1.0, 1.0);
            true
        }
        Some(Kind::CoffeeMaker) if held == BEANS && st.is("stage", "empty") => {
            swap_held(host, click, None);
            mundo::brew(host, level, &click.dimension.key().id().to_string(), p, &st);
            true
        }
        // De perto o clique cai na própria TV; de longe quem o recebe é o controle, em `Remote`.
        Some(Kind::Tv) if held == REMOTE => {
            let seated = host.player(click.player).is_some_and(|w| w.entity().vehicle(&*host).is_some());
            zap(host, level, p, &st, seated);
            true
        }
        // Com mais um poste ou pendente na mão, o clique em qualquer altura faz o que está lá crescer.
        Some(Kind::Pendant) if held == st.id => {
            let Some(q) = estado::grows_at(&host_look(&*host, level), p) else { return true };
            let new = fit(&host_look(&*host, level), q, &st);
            if set(host, level, q, &new) {
                swap_held(host, click, None);
                sound(host, level, q, "block.lantern.place", 1.0, 1.0);
            }
            true
        }
        // No poste, um lado vago da ponta ganha mais um lampião; no resto dele, a haste cresce.
        Some(Kind::Post) if held == st.id => {
            let todo = estado::add_post(&host_look(&*host, level), p, face_name(click));
            let done = match todo {
                Some(estado::Post2::Arm(q, new)) => show(host, level, q, &new),
                Some(estado::Post2::Taller { old, new }) => {
                    show(host, level, old.0, &old.1);
                    let top = fit(&host_look(&*host, level), new.0, &new.1);
                    set(host, level, new.0, &top)
                }
                _ => return true,
            };
            if done {
                swap_held(host, click, None);
                sound(host, level, p, "block.lantern.place", 1.0, 1.0);
            }
            true
        }
        // Um tapete debaixo da mesa ou da cadeira que já está lá.
        Some(Kind::Chair | Kind::CoffeeTable | Kind::DiningTable) if st.is("rug", "none") => {
            let Some((Kind::Rug, Some(color))) = estado::kind(held) else { return false };
            if !set(host, level, p, &st.with("rug", color)) {
                return false;
            }
            swap_held(host, click, None);
            sound(host, level, p, "block.wool.place", 1.0, 0.8);
            true
        }
        // Uma mesa ou cadeira em cima do tapete que já está lá.
        Some(Kind::Rug) => {
            let (Some((Kind::Chair | Kind::CoffeeTable | Kind::DiningTable, _)), Some(color)) = (estado::kind(held), st.color()) else { return false };
            let yaw = host.player(click.player).and_then(|p| p.entity().rotation(&*host)).map_or(180.0, |r| r[0]);
            let base = Identifier::parse(held).ok().and_then(|id| host.block_key(&id.to_string())).and_then(|k| host.block_state_default(k)).and_then(|s| host.block_state_string(s));
            let Some(new) = base.and_then(|b| place(&host_look(&*host, level), p, St::parse(&b), p, "up", estado::looking(yaw))) else { return false };
            if !set(host, level, p, &new.with("rug", color)) {
                return false;
            }
            swap_held(host, click, None);
            sound(host, level, p, "block.wood.place", 1.0, 0.8);
            true
        }
        _ => false,
    }
}

fn with_hand(host: &mut dyn ServerHost, level: LevelRef, dim: &str, st: St, click: &BlockClick<'_>) -> bool {
    let p = click.pos;
    let Some(kind) = st.kind() else { return false };
    if click.hand != Hand::Main {
        return false;
    }
    let Some(player) = host.player(click.player) else { return false };
    let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
    if storage(kind).is_some() || matches!(kind, Kind::FridgeTop | Kind::BookcaseTop) {
        let base = if matches!(kind, Kind::FridgeTop | Kind::BookcaseTop) { at(p, "down") } else { p };
        mundo::open_later(dim, base, click.player);
        return true;
    }
    match kind {
        Kind::Chair | Kind::CoffeeTable | Kind::DiningTable if sneaking && !st.is("rug", "none") => {
            let rug = stack_of(&*host, &format!("{NS}{}_rug", st.get("rug")));
            if set(host, level, p, &st.with("rug", "none")) {
                if let Some(rug) = rug {
                    give(host, player, p, rug);
                }
                sound(host, level, p, "block.wool.break", 1.0, 0.8);
            }
            true
        }
        Kind::Sofa | Kind::Chair if !sneaking => mundo::sit(host, dim, p, player, st.facing(), if kind == Kind::Sofa { SOFA } else { CHAIR }),
        Kind::Curtain => {
            mundo::curtain_click(host, level, dim, p, !st.on("open"));
            true
        }
        // De mão vazia, o espantalho muda de pose.
        Kind::Scarecrow if click.stack.is_none_or(|s| s.item().id(&*host) == "minecraft:air") => {
            show_whole(host, level, p, "pose", estado::next_pose(st.get("pose")));
            sound(host, level, p, "block.wool.place", 0.8, 0.9);
            true
        }
        Kind::Tv => {
            power(host, level, p, &st);
            true
        }
        Kind::Doorbell => {
            mundo::ring(host, level, dim, p);
            true
        }
        // Com outra fita na mão, a vontade é emendar.
        Kind::LedStrip if click.stack.is_some_and(|s| estado::kind(&s.item().id(&*host)).is_some_and(|k| k.0 == Kind::LedStrip)) => false,
        Kind::LedStrip | Kind::TableLamp | Kind::Pendant | Kind::Sconce | Kind::Post | Kind::FloorLamp | Kind::CeilingLamp => {
            let base = if st.is("half", "upper") { at(p, "down") } else { p };
            mundo::lamp_click(host, level, dim, base, click.player);
            true
        }
        Kind::Switch => {
            mundo::switch_click(host, level, dim, p, click.player, sneaking);
            true
        }
        Kind::Aquarium => {
            let held = click.stack.map(|s| s.item().id(&*host)).unwrap_or_default();
            // Com um aquário na mão, a vontade é aumentar o que está aqui.
            if estado::kind(&held).is_some_and(|k| k.0 == Kind::Aquarium) || !held.is_empty() && st.is("fish", "0") {
                return false;
            }
            let some = estado::tank(&host_look(&*host, level), p).into_iter().find(|(_, s)| !s.is("fish", "0"));
            let Some((p, st)) = some else { return false };
            let Some(tank) = host.block_entity(level, p) else { return false };
            let Some(slot) = (0..FISH as u32).rev().find(|s| tank.item_slot(&*host, *s).ok().flatten().is_some()) else { return false };
            let Some(fish) = tank.item_slot(&*host, slot).ok().flatten() else { return false };
            let took = host.transaction(|host, tx| tank.set_item_slot(host, tx, slot, None).map_err(|_| ()).and_then(|ok| ok.then_some(()).ok_or(())));
            if took.is_err() {
                return false;
            }
            show(host, level, p, &st.with("fish", &slot.to_string()));
            give(host, player, p, fish);
            sound(host, level, p, "item.bucket.fill_fish", 1.0, 1.0);
            true
        }
        // Agachado, o clique abre e fecha a tampa; de pé, senta.
        Kind::Toilet => {
            let closed = st.is("lid", "closed");
            if closed || sneaking {
                show(host, level, p, &st.clone().with("lid", if closed { "open" } else { "closed" }));
                sound(host, level, p, "block.stone_button.click_off", 0.5, 0.8);
            }
            if !sneaking {
                mundo::sit(host, dim, p, player, st.facing(), TOILET);
            }
            true
        }
        Kind::Shower if !click.stack.is_some_and(|s| estado::kind(&s.item().id(&*host)).is_some_and(|k| k.0 == Kind::Shower)) => {
            let base = if st.is("half", "upper") { at(p, "down") } else { p };
            mundo::shower_click(host, level, dim, base, !st.on("running"));
            true
        }
        Kind::CoffeeMaker => match st.get("stage") {
            "ready" => {
                if let Some(cup) = stack_of(&*host, &format!("{NS}coffee")) {
                    show(host, level, p, &st.with("stage", "empty"));
                    give(host, player, p, cup);
                    sound(host, level, p, "item.armor.equip_generic", 0.7, 1.4);
                }
                true
            }
            "brewing" => {
                mundo::brew_again(dim, p);
                true
            }
            _ => {
                mundo::tell(host, click.player, "beans", None);
                click.stack.is_none()
            }
        },
        Kind::GlassDoor => {
            mundo::door_click(host, level, dim, p, &st);
            true
        }
        _ => false,
    }
}

/// Liga ou desliga a TV.
fn power(host: &mut dyn ServerHost, level: LevelRef, p: Pos, st: &St) {
    let to = !st.on("on");
    show_whole(host, level, p, "on", if to { "true" } else { "false" });
    sound(host, level, p, "block.stone_button.click_on", 0.4, if to { 1.6 } else { 1.2 });
}
/// O botão de canal do controle.
pub fn zap(host: &mut dyn ServerHost, level: LevelRef, p: Pos, st: &St, seated: bool) {
    let (on, channel) = estado::next_channel(st, seated);
    show_whole(host, level, p, "channel", &channel);
    if on != st.on("on") {
        return power(host, level, p, st);
    }
    sound(host, level, p, "block.stone_button.click_on", 0.4, 1.9);
}

/// O controle da TV: o clique vale na TV para onde o jogador olha; agachado, liga e desliga.
pub struct Remote;

#[mod_api::horizon_part]
impl ItemPart for Remote {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        // No cliente só o braço se mexe; a TV é com o servidor.
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        point(host, event.player);
        Some(InteractionResult::Success)
    }
}
fn point(host: &mut dyn ServerHost, who: u128) -> Option<()> {
    let me = host.player(who)?.entity();
    let (level, eye, dir) = (me.level(&*host)?, me.eye_position(&*host)?, me.view_vector(&*host)?);
    let end = [0, 1, 2].map(|i| eye[i] + dir[i] * RANGE);
    let hit = level.clip(&*host, eye, end, ClipBlock::Collider, ClipFluid::None)?;
    // Um fio para dentro do que a vista acertou.
    let far = if hit.miss { RANGE } else { (0..3).map(|i| (hit.location[i] - eye[i]).powi(2)).sum::<f64>().sqrt() + 0.02 };
    let (p, st) = estado::aimed(&host_look(&*host, level), eye, dir, far)?;
    if me.is_shift_key_down(&*host) != Some(true) {
        let seated = me.vehicle(&*host).is_some();
        zap(host, level, p, &st, seated);
    } else if mundo::fresh_press(who) {
        power(host, level, p, &st);
    }
    Some(())
}

/// O que vem depois de pôr: a outra parte do móvel, e as emendas da cama e da porta, que o jogo é quem coloca.
pub struct Placer;

#[mod_api::horizon_part]
impl ItemPart for Placer {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(level) = event.placer.and_then(|p| p.entity().level(&*host)) else { return };
        let p = event.pos;
        let Some(st) = host_look(&*host, level)(p) else { return };
        if let Some((d, other)) = partner(&st) {
            let q = at(p, d);
            let other = fit(&host_look(&*host, level), q, &other);
            set(host, level, q, &other);
        }
        let parts: &[&str] = match st.kind() {
            Some(Kind::Bed) => &["", "front"],
            Some(Kind::GlassDoor) => &["", "up"],
            _ => return,
        };
        for side in parts {
            let q = match *side {
                "" => p,
                "front" => at(p, st.facing()),
                d => at(p, d),
            };
            let Some(cur) = host_look(&*host, level)(q).filter(|s| s.id == st.id) else { continue };
            let new = fit(&host_look(&*host, level), q, &cur);
            if new != cur {
                set(host, level, q, &new);
            }
        }
    }
}
