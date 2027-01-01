//! Modern House: móveis modernos que funcionam.
//!
//! - `estado.rs`: os estados dos blocos e as emendas, pelos vizinhos.
//! - `regras.rs`: onde cada móvel cabe, o que o clique faz e o que quebra junto.
//! - `mundo.rs`: o que leva tempo no servidor: portas, assentos, interruptores.
//! - `visual.rs`: a porta que gira, a gaveta que corre e o peixe que nada.
//! - `tela.rs`: as telas dos móveis que guardam itens, com os lugares em `tabela_telas.rs`.
//! - `tabela.rs`: as cores e os blocos, escrito por `ferramentas/gerar.py` com os modelos, as texturas e os dados.
//!
//! Parado, o mod não gasta nada: os móveis são blocos comuns no terreno. O servidor só olha para o que está em movimento,
//! e o cliente só desenha à parte a porta que está se mexendo e o aquário com peixe que está perto. As cores são uma
//! textura cinza só, que o jogo pinta.
mod estado;
mod mundo;
mod regras;
mod tabela;
mod tabela_telas;
mod tela;
mod visual;

use estado::{Kind, NS};
use mod_api::{
    ChunkLoadEvent, ClientHost, ClientTickPostEvent, Flow, Hand, Hooks, HostSide, InteractionResult, KeyConflictContext, KeyRegistration, LevelTickPostEvent, ModelBakingCompletedEvent, ModContainer, PlayerContainerCloseEvent, PayloadCodec, PayloadId, PlayerContainerOpenEvent, Registrar,
    RegisterBlockTintSourcesEvent, RenderLevelStageEvent, RightClickBlockEvent, RegistrationContext, ServerHost, ServerStartedEvent, ServerStoppingEvent, ScreenMouseButtonPressedPreEvent, ScreenRenderBackgroundEvent, ScreenRenderForegroundEvent, StandaloneModelsEvent, ToServer, TriState, VanillaTint,
};
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Os móveis que guardam itens: quantos espaços e com que tela do jogo.
pub fn storage(kind: Kind) -> Option<(usize, &'static str)> {
    Some(match kind {
        Kind::Cabinet => (27, "minecraft:generic_9x3"),
        Kind::WallCabinet | Kind::Stand => (18, "minecraft:generic_9x2"),
        Kind::Fridge | Kind::Bookcase => (54, "minecraft:generic_9x6"),
        _ => return None,
    })
}
/// Quantos peixes cabem num bloco de aquário.
pub const FISH: usize = 3;

/// O aviso de que a tecla do vaso foi apertada. Quem decide se vale é o servidor.
#[derive(PayloadCodec, Clone, Debug)]
struct Fart {}
static TO_SERVER: OnceLock<ToServer<Fart>> = OnceLock::new();
const FART_KEY: &str = "fart";

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let (mut stores, mut doors, mut curtains) = (Vec::new(), Vec::new(), Vec::new());
        for name in tabela::BLOCKS {
            let id = format!("{NS}{name}");
            let Some((kind, _)) = estado::kind(&id) else { continue };
            let key = r.block_key(&id);
            r.block_part(key, regras::Rules);
            if let Some((slots, menu)) = storage(kind) {
                let all: Vec<usize> = (0..slots).collect();
                let faces = std::array::from_fn(|_| all.clone());
                r.block_container(&key, ModContainer { facing: None, slots, faces, inputs: all.clone(), outputs: all, menu: Some(menu.into()) });
                stores.push(id.clone());
            }
            if kind == Kind::Shower {
                let key = r.block_key(&id);
                r.block_part(key, regras::Wet);
            }
            match kind {
                // Os peixes são os itens do aquário: caem no chão se ele quebrar. Sem face nenhuma, funil não mexe neles.
                Kind::Aquarium => r.block_container(&key, ModContainer { slots: FISH, inputs: (0..FISH).collect(), ..ModContainer::default() }),
                Kind::GlassDoor => doors.push(id.clone()),
                Kind::Curtain => curtains.push(id.clone()),
                _ => {}
            }
            if !matches!(kind, Kind::FridgeTop | Kind::BookcaseTop | Kind::Stove | Kind::Sink) {
                let item = r.item_key(&id);
                r.item_part(item, regras::Placer);
            }
        }
        let remote = r.item_key(regras::REMOTE);
        r.item_part(remote, regras::Remote);
        let _ = mundo::PUFFS.set(mundo::Puffs { dust: r.particle_key("minecraft:dust"), splash: r.particle_key("minecraft:splash"), cloud: r.particle_key("minecraft:cloud") });
        r.register_key_mapping(KeyRegistration::new(FART_KEY, "key.keyboard.z").label("key.modern_house.fart").context(KeyConflictContext::InGame));
        let mut payloads = r.payload_handlers();
        let to_server = payloads.registrar("1").play_to_server_typed::<Fart>(PayloadId("modern_house:fart".into()), |_, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            mundo::fart(player.uuid());
            Ok(())
        });
        let _ = TO_SERVER.set(to_server);
        let tile = visual::Tile { fish: ["cod", "salmon", "tropical_fish", "pufferfish"].map(|f| r.item_key(&format!("minecraft:{f}"))) };
        let aquarium = [format!("{NS}aquarium")];
        let switch = [format!("{NS}light_switch")];
        let clocks = [format!("{NS}wall_clock"), format!("{NS}digital_clock")];
        for (kind, blocks) in [("storage", &stores[..]), ("glass_door", &doors[..]), ("curtain", &curtains[..]), ("aquarium", &aquarium[..]), ("light_switch", &switch[..]), ("clock", &clocks[..])] {
            let refs: Vec<&str> = blocks.iter().map(String::as_str).collect();
            let key = r.block_entity_type(kind).blocks(&refs).build();
            if let Err(e) = r.block_entity_part(&key, tile) {
                eprintln!("[modern_house] {kind} ficou sem memória: {e:?}");
            }
        }
    }

    /// O vidro das portas que estão andando.
    fn render_level_stage(&self, _: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        visual::panes(event);
    }

    /// No cliente, o clique é só avisado ao servidor, sem adivinhar o que ele vai fazer.
    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        // Com um móvel na mão, o clique no tampo do balcão ou do rack põe em cima, em vez de abrir.
        if event.click.stack.is_some() && regras::face_name(event.click) == "up" && regras::sets_on_top(&host, event.click) {
            *event.use_block = TriState::False;
            return Flow::Continue;
        }
        let host = match host {
            HostSide::Client(host) => host,
            HostSide::Server(host) => {
                if event.click.hand != Hand::Main || !regras::paint(host, event.click) {
                    return Flow::Continue;
                }
                *event.cancellation_result = InteractionResult::Success;
                event.cancelled = true;
                return Flow::Cancel;
            }
        };
        let click = event.click;
        let state = host.client_session().client_level().and_then(|l| l.block_state(&*host, click.pos));
        let st = state.and_then(|s| visual::read(&*host, s));
        tela::clicked(click.pos, st.as_ref().and_then(|s| s.kind()));
        let Some(st) = st else { return Flow::Continue };
        let sneaking = host.player(click.player).is_some_and(|p| p.entity().is_shift_key_down(&*host) == Some(true));
        let held = click.stack.map(|s| s.item().id(&*host)).unwrap_or_default();
        if click.hand != Hand::Main || !regras::takes_click(&st, &held, sneaking) {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        event.cancelled = true;
        Flow::Cancel
    }

    fn screen_render_background(&self, host: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
        tela::draw_stove(host, &mut *event.draw, event.screen);
    }

    fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        tela::finish_stove(host, &mut *event.draw, event.screen);
    }

    /// A tecla do vaso só sai daqui quando o jogador está sentado em alguma coisa.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if !host.consume_click("modern_house", FART_KEY) {
            return;
        }
        let seated = host.local_player().is_some_and(|p| p.entity().vehicle(&*host).is_some());
        if let Some(to_server) = TO_SERVER.get().filter(|_| seated) {
            if let Err(e) = to_server.send(host, &Fart {}) {
                eprintln!("[modern_house] a tecla não chegou ao servidor: {e:?}");
            }
        }
    }

    fn screen_mouse_button_pressed_pre(&self, _: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if tela::on_burners(event.screen) { Flow::Cancel } else { Flow::Continue }
    }

    fn register_block_tint_sources(&self, _: &RegistrationContext, event: &mut RegisterBlockTintSourcesEvent<'_>) {
        for (color, rgb) in tabela::COLORS {
            let blocks = tabela::BLOCKS.iter().map(|b| format!("{NS}{b}")).filter(|b| estado::kind(b).is_some_and(|k| k.1 == Some(color) && k.0 != Kind::LedStrip)).collect();
            event.sources.register(vec![VanillaTint::Constant(0xFF00_0000 | rgb).into()], blocks);
        }
        // A fita de LED tem cores de luz, mais vivas: a da parede e, quase branca, a do fio.
        for ((color, _), rgb) in tabela::COLORS.iter().zip(tabela::LEDS) {
            let core = [16, 8, 0].iter().fold(0, |c, n| c | (((rgb >> n & 255) * 35 + 255 * 65) / 100) << n);
            let tints = [rgb, core].map(|c| VanillaTint::Constant(0xFF00_0000 | c).into()).into();
            event.sources.register(tints, vec![format!("{NS}{color}_led_strip")]);
        }
    }

    fn standalone_models(&self, _: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend(visual::all_models());
    }

    fn model_baking_completed(&self, host: &mut dyn ClientHost, _: &mut ModelBakingCompletedEvent) {
        visual::load(host);
    }

    fn player_container_open(&self, _: &mut dyn ServerHost, event: &mut PlayerContainerOpenEvent<'_>) {
        if let Some(pos) = event.pos {
            mundo::opened(event.player, event.dimension, pos);
        }
    }

    fn player_container_close(&self, _: &mut dyn ServerHost, event: &mut PlayerContainerCloseEvent<'_>) {
        if let Some(pos) = event.pos {
            mundo::closed(event.player, event.dimension, pos);
        }
    }

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        mundo::reset();
        // Assentos que sobraram de um mundo fechado com alguém sentado.
        host.commands().run_command(&format!("kill @e[type=minecraft:armor_stand,tag={}]", mundo::SEAT));
    }

    /// Um pedaço do mundo que veio do arquivo pode ter móveis de uma versão antiga do mod.
    fn chunk_load(&self, _: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        if !event.new {
            mundo::came_back(event.dimension, event.chunk);
        }
    }

    fn server_stopping(&self, _: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        mundo::forget_old();
        mundo::reset();
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        mundo::tick(host, event.level);
    }
}
