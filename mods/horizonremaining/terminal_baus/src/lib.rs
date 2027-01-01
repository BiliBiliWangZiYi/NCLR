//! Terminal de Baús: um terminal no estilo dos mods de armazenamento em rede, sobre os baús normais do jogo.
//!
//! - O Conector liga ao Terminal, sem fio, cada baú a até cinco blocos: clique no Terminal, depois nos baús. A
//!   Torre de Sinal, ligada do mesmo jeito, leva o sinal mais cinco blocos, e uma torre alcança outra. O Terminal
//!   de Mão abre a mesma tela de qualquer lugar.
//! - Os itens moram nos baús. No terminal fica só o que está na grade de craft, que é de verdade: ela continua
//!   montada com a tela fechada, e cai no chão se o bloco for quebrado.
//! - A tela é um menu de verdade do jogo, com o inventário, a grade e o cursor dele. O painel desenha os
//!   espaços onde o jogador quiser e clica neles pelo jogo. Clicar é igual ao Applied Energistics 2.
//! - Tudo que mexe em item é uma transação só, no servidor. O cliente só desenha e pede.
//!
//! A rede de baús (`rede.rs`) começou do port de Tom's Simple Storage (tom5454, MIT) para o Horizon feito por
//! lavoide (MIT).
mod cofre;
mod jogo;
mod livro;
mod receitas;
mod rede;
mod servidor;
mod tela;
mod visual;

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use mod_api::{
    BlockEntityPart, BlockPart, BlockState, ClientHost, ClientTickPostEvent, Direction, Flow, Hand, Hooks, Host, HostSide,
    InteractionResult, LevelHost, LevelTickPostEvent, LoopContext, MenuPart, MenuStillValidEvent, ModContainer, PayloadCodec,
    PayloadId, Registrar, RegistrationContext, RenderFramePreEvent, RightClickBlockEvent, RightClickItemEvent, Screen,
    ScreenCharTypedPreEvent, ScreenDrawEvent, ScreenEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderForegroundEvent, ServerHost, ServerTickEvent,
    ServerTickPhase, StateForPlacementEvent, ToClient, ToServer,
};

pub const ID: &str = "terminal_baus";
pub const TERMINAL: &str = "terminal_baus:terminal";
pub const TOWER_ID: &str = "terminal_baus:torre_de_sinal";
pub const LINKER: &str = "terminal_baus:conector";
pub const HANDHELD: &str = "terminal_baus:terminal_de_mao";

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Um item na mensagem: o nome curto dele, o item escrito como o jogo o salva e quantos há.
#[derive(PayloadCodec, Clone, Debug)]
pub struct Stored {
    pub id: i64,
    pub item: String,
    pub total: i64,
}

/// O que mudou na tela, do servidor para o cliente. Dos itens vai só a diferença. O inventário, a grade e o cursor o
/// próprio jogo mantém em dia.
#[derive(PayloadCodec, Clone, Debug, Default)]
pub struct State {
    /// A primeira desta abertura: o painel começa do zero.
    pub first: bool,
    pub handheld: bool,
    /// Só os itens que mudaram: `total` 0 some da lista, e `item` vazio é um que o cliente já conhece.
    pub items: Vec<Stored>,
    /// Quantas vezes dá para fazer o que está na grade.
    pub times: i64,
    /// A lista "dá para fazer". Sem ela, vale a que o cliente já tem.
    pub possible: Option<Vec<Possible>>,
    pub chests: i32,
    /// O livro: as receitas que o jogador conhece. Vai uma vez, quando ele é aberto.
    pub book: Option<Vec<Entry>>,
    /// Quais do livro dá para fazer agora.
    pub can: Option<Vec<String>>,
    /// A última receita pedida, espaço por espaço, quando faltou material; vazia quando ela foi montada.
    pub ghost: Option<Vec<Ghost>>,
}

/// Uma receita no livro.
#[derive(PayloadCodec, Clone, Debug)]
pub struct Entry {
    pub recipe: String,
    pub item: String,
    /// As do mesmo grupo dividem um botão.
    pub group: String,
    pub tab: i32,
}

/// Um espaço de uma receita que não deu: o item, e se é ele que falta. Sem item, o espaço é vazio.
#[derive(PayloadCodec, Clone, Debug)]
pub struct Ghost {
    pub item: String,
    pub missing: bool,
}

#[derive(PayloadCodec, Clone, Debug)]
pub struct Possible {
    pub recipe: String,
    pub item: String,
}

/// Para onde vai o craft: um só ou uma pilha para o cursor, ou uma pilha para o inventário.
#[derive(PayloadCodec, Clone, Copy, PartialEq, Debug)]
pub enum To {
    Hand,
    HandPile,
    Bag,
}

/// Um pedido do jogador, do cliente para o servidor. Os cliques no inventário e na grade são do próprio jogo; aqui vai
/// o que envolve os baús.
#[derive(PayloadCodec, Clone, Debug)]
pub enum Ask {
    /// O clique num item da rede, ou num lugar vazio dela.
    Shelf { id: Option<i64>, right: bool, shift: bool },
    /// Shift e a roda: guarda um do cursor, ou pega mais um.
    Roll { id: Option<i64>, put: bool },
    /// Tira tudo da grade.
    Clear,
    Craft { to: To },
    /// O espaço do inventário para os baús.
    Store { slot: u8 },
    StoreCell { cell: u8 },
    /// Tudo do inventário, menos a barra.
    StoreAll,
    /// Mostra no mundo os baús que têm o item.
    Where { id: i64 },
    /// Monta a receita na grade: uma vez, ou quantas couberem.
    Lay { recipe: String, all: bool },
    /// O livro de receitas abriu ou fechou.
    Book { open: bool },
    /// Liga ou desliga a lista "dá para fazer".
    WantPossible { on: bool },
}

static TO_CLIENT: OnceLock<ToClient<State>> = OnceLock::new();
static TO_SERVER: OnceLock<ToServer<Ask>> = OnceLock::new();

/// O terminal fica de frente para quem o coloca.
struct FacePlayer;

pub fn facing_player(yaw: f32) -> &'static str {
    match ((yaw / 90.0 + 0.5).floor() as i32) & 3 {
        0 => "north",
        1 => "east",
        2 => "south",
        _ => "west",
    }
}

#[mod_api::horizon_part]
impl BlockPart for FacePlayer {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        level.block_state_id(&format!("{TERMINAL}[facing={}]", facing_player(event.context.yaw))).map(Some)
    }
}

/// A torre gruda na face clicada: chão, parede ou teto.
struct OnFace;

pub fn face_name(face: Direction) -> &'static str {
    match face {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

#[mod_api::horizon_part]
impl BlockPart for OnFace {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        level.block_state_id(&format!("{TOWER_ID}[facing={}]", face_name(event.context.face))).map(Some)
    }
}

/// O bloco do terminal: guarda a grade e abre o menu.
struct Tile(Arc<Mutex<tela::Ui>>);

/// A janela que o jogo conhece cobre tudo, para que nenhum clique no painel conte como "fora": lá, o jogo joga no chão
/// o que está no cursor.
const WHOLE: f32 = 8192.0;

#[mod_api::horizon_part]
impl BlockPart for Tile {}

#[mod_api::horizon_part]
impl BlockEntityPart for Tile {
    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        // Só para o jogo abrir a tela e manter o menu: os espaços dele ficam fora da vista, porque não podem mudar de lugar
        // depois. Quem desenha os de verdade e clica neles é o painel.
        Some(Screen {
            width: WHOLE,
            height: WHOLE,
            slots: vec![Some(mod_api::ScreenSlot { position: [0.0, 0.0], no_item_icon: None }); 10],
            inventory_x: 0.0,
            inventory_y: 0.0,
            own_labels: true,
            own_background: true,
            ..Screen::default()
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let mut ui = lock(&self.0);
        ui.draw(host, &mut *event.draw, host.cursor());
    }
}

/// Os dez espaços do bloco: a grade e o resultado. O jogo só deixa o mod pôr itens nos que estão em `inputs`; sem
/// nenhuma face, os funis não alcançam nada.
fn container() -> ModContainer {
    ModContainer { slots: 10, inputs: (0..9).collect(), menu: Some(TERMINAL.into()), ..ModContainer::default() }
}

/// Com o Terminal de Mão, andar para longe não fecha a tela.
struct Reach(Arc<Mutex<std::collections::HashSet<u128>>>);

#[mod_api::horizon_part]
impl MenuPart for Reach {
    fn menu_still_valid(&self, _: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid |= lock(&self.0).contains(&event.player);
    }
}

#[derive(Default)]
struct Mod {
    server: servidor::Server,
    asks: Arc<Mutex<Vec<(u128, Ask)>>>,
    /// O que chegou do servidor e a tela ainda não leu, em ordem.
    news: Arc<Mutex<Vec<State>>>,
    ui: Arc<Mutex<tela::Ui>>,
}

impl Mod {
    /// Manda os pedidos ao servidor e os cliques ao jogo.
    fn flush(&self, host: &mut dyn ClientHost) {
        let mut ui = lock(&self.ui);
        if ui.asks.is_empty() && ui.clicks.is_empty() && !ui.close {
            return;
        }
        let (asks, clicks) = (std::mem::take(&mut ui.asks), std::mem::take(&mut ui.clicks));
        let close = std::mem::take(&mut ui.close);
        drop(ui);
        if let Some(to_server) = TO_SERVER.get() {
            for ask in &asks {
                if let Err(e) = to_server.send(host, ask) {
                    eprintln!("[terminal_baus] um pedido não saiu: {e:?}");
                }
            }
        }
        if !clicks.is_empty() && !jogo::click(host, &clicks) {
            eprintln!("[terminal_baus] o jogo recusou um clique: {clicks:?}");
        }
        if close {
            host.close_screen();
        }
    }

    /// A tela, se for a nossa que está aberta.
    fn ui(&self, screen: &mod_api::ScreenView<'_>) -> Option<MutexGuard<'_, tela::Ui>> {
        (screen.menu == Some(TERMINAL)).then(|| lock(&self.ui))
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let key = r.block_key(TERMINAL);
        r.block_container(&key, container());
        r.block_part(key, FacePlayer);
        r.menu_part(TERMINAL, Reach(self.server.far.clone()));
        let key = r.block_key(TOWER_ID);
        r.block_part(key, OnFace);
        // A memória do bloco: nela ficam os baús ligados e a grade.
        let kind = r.block_entity_type("terminal").blocks(&[TERMINAL]).build();
        if let Err(e) = r.block_entity_part(&kind, Tile(self.ui.clone())) {
            eprintln!("[terminal_baus] o terminal ficou sem tela: {e:?}");
        }
        let mut payloads = r.payload_handlers();
        let mut view = payloads.registrar("3");
        let asks = self.asks.clone();
        let to_server = view.play_to_server_typed::<Ask>(PayloadId("terminal_baus:pedido".into()), move |ask, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let mut asks = lock(&asks);
            // Um cliente normal manda um pedido por clique; o limite é para quem não é normal.
            if asks.len() < 1024 {
                asks.push((player.uuid(), ask));
            }
            Ok(())
        });
        let news = self.news.clone();
        let to_client = view.play_to_client_typed::<State>(PayloadId("terminal_baus:estado".into()), move |state, _| {
            lock(&news).push(state);
            Ok(())
        });
        let _ = TO_SERVER.set(to_server);
        let _ = TO_CLIENT.set(to_client);
    }

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        let HostSide::Server(host) = host else { return Flow::Continue };
        let dim = click.dimension.key().id().to_string();
        let Some(level) = host.level(&dim) else { return Flow::Continue };
        let block = jogo::block_id(&*host, level, click.pos);
        let held = click.stack.map(|s| (s, s.item().id(&*host)));
        let sneaking = host.player(click.player).is_some_and(|p| jogo::sneaking(&*host, p));
        match (held, block.as_str()) {
            (Some((stack, id)), TERMINAL) if id == LINKER => {
                self.server.choose(host, click.player, click.hand, stack, &dim, click.pos, sneaking);
            }
            (Some((stack, id)), block) if id == LINKER && (block == TOWER_ID || rede::is_storage(block)) => {
                self.server.connect(host, click.player, stack, &dim, click.pos);
            }
            (Some((stack, id)), TERMINAL) if id == HANDHELD && servidor::bound(stack) != Some((dim.clone(), click.pos)) => {
                servidor::bind(host, click.player, click.hand, stack, &dim, click.pos);
            }
            // Agachado com um bloco na mão: coloca o bloco, como em qualquer baú.
            (Some(_), TERMINAL) if sneaking => return Flow::Continue,
            (_, TERMINAL) if matches!(click.hand, Hand::Main) => self.server.open_later(click.player, dim, click.pos, false),
            (_, TERMINAL) => {}
            _ => return Flow::Continue,
        }
        *event.cancellation_result = InteractionResult::Success;
        event.cancelled = true;
        Flow::Cancel
    }

    fn right_click_item(&self, host: HostSide<'_>, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else { return Flow::Continue };
        let click = event.click;
        if click.stack.item().id(&*host) != HANDHELD {
            return Flow::Continue;
        }
        match servidor::bound(click.stack) {
            Some((dim, pos)) => self.server.open_later(click.player, dim, pos, true),
            None => servidor::tell(host, click.player, "Clique com ele num Terminal para ligar os dois"),
        }
        *event.cancellation_result = InteractionResult::Success;
        event.cancelled = true;
        Flow::Cancel
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            self.server.clock(host);
        }
    }

    /// Cada nível cuida dos jogadores que estão nele: é aqui que os baús e o menu de lá podem ser mexidos.
    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        let asks = std::mem::take(&mut *lock(&self.asks));
        let later = self.server.work(host, Some(event.level), asks);
        lock(&self.asks).splice(0..0, later);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let news = std::mem::take(&mut *lock(&self.news));
        let mut ui = lock(&self.ui);
        // Sem tela aberta e sem novidade, o mod não faz nada no cliente.
        if news.is_empty() && !ui.shown && ui.asks.is_empty() {
            return;
        }
        for state in news {
            if state.first {
                ui.reset();
                ui.load(&*host);
            }
            ui.receive(&*host, state);
        }
        ui.tick(&*host);
        drop(ui);
        self.flush(host);
    }

    /// O que o jogador fez sai no mesmo quadro, sem esperar o próximo tick.
    fn render_frame_pre(&self, host: &mut dyn ClientHost, _: &mut RenderFramePreEvent) {
        self.flush(host);
    }

    /// O que fica por cima dos itens: as opções e as dicas.
    fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        if let Some(mut ui) = self.ui(event.screen) {
            ui.draw_over(host, &mut *event.draw);
        }
    }

    // Com o painel aberto o mouse é todo dele: os espaços do jogo estão fora da vista.
    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let Some(mut ui) = self.ui(event.screen) else { return Flow::Continue };
        ui.press(host, event.screen.mouse, event.button, event.modifiers & 1 != 0);
        event.cancelled = true;
        Flow::Cancel
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        let Some(mut ui) = self.ui(event.screen) else { return Flow::Continue };
        ui.release(host, event.screen.mouse, event.button);
        event.cancelled = true;
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(&self, _: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let Some(mut ui) = self.ui(event.screen) else { return Flow::Continue };
        ui.scroll(event.screen.mouse, event.scroll[1], event.modifiers & 2 != 0, event.modifiers & 1 != 0);
        event.cancelled = true;
        Flow::Cancel
    }

    fn screen_char_typed_pre(&self, _: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        let Some(mut ui) = self.ui(event.screen) else { return Flow::Continue };
        if !ui.typed(event.c) {
            return Flow::Continue;
        }
        event.cancelled = true;
        Flow::Cancel
    }

    /// Com a busca escolhida, as letras são dela. Fora dela, 1 a 9, F e Q valem para o espaço sob o ponteiro, com as
    /// teclas que o jogador escolheu nos controles, e o resto é do jogo.
    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        let Some(mut ui) = self.ui(event.screen) else { return Flow::Continue };
        let done = ui.key(event.key.strip_prefix("key.keyboard.").unwrap_or(event.key))
            || jogo::key_act(host, event.key).is_some_and(|act| ui.slot_key(act, event.modifiers & 2 != 0));
        if !done {
            return Flow::Continue;
        }
        event.cancelled = true;
        Flow::Cancel
    }
}
