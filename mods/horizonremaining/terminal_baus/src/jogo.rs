//! As perguntas que só o jogo sabe responder, num lugar só. Nos testes, `mundo.rs` responde no lugar dele.
use mod_api::{
    BlockEntityRef, ClientHost, ConfigPath, Host, HostTransaction, Identifier, ItemPlace, ItemResource, ItemStack, LevelRef, MenuClick, MenuRef, PlayerRef, RecipeInput,
    RecipeMatch, ServerHost, Text, TooltipElement,
};

use crate::receitas::{Book, Grid};
use crate::tela::{KeyAct, menu_slot};
use crate::{State, TERMINAL, TO_CLIENT};

pub fn block_property(host: &dyn Host, level: LevelRef, pos: [i32; 3], name: &str) -> Option<String> {
    level.block_property(host, pos, name)
}

pub fn block_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level.block(host, pos).map(|k| k.id(host)).unwrap_or_default()
}

pub fn sneaking(host: &dyn Host, player: PlayerRef) -> bool {
    player.entity().is_shift_key_down(host) == Some(true)
}

/// Se dá para confiar nos espaços do inventário. Com um item de um mod que não está instalado, o jogo não deixa vê-los
/// direito, e um deles pareceria vazio.
pub fn bag_is_readable(host: &dyn Host, player: PlayerRef) -> bool {
    player.inventory_slots(host).is_some()
}

pub fn set_slot(host: &mut dyn ServerHost, player: PlayerRef, slot: u32, stack: ItemStack) -> bool {
    player.set_inventory_slot(host, slot, Some(stack)).is_ok()
}

pub fn book(host: &dyn Host) -> Book {
    Book::read(host)
}

/// O que o jogo faz com uma grade.
pub fn recipe_of(host: &dyn Host, level: LevelRef, grid: &Grid) -> Option<RecipeMatch> {
    let input = RecipeInput::Crafting { width: 3, height: 3, slots: grid.to_vec() };
    level.recipe_for(host, &Identifier::parse("minecraft:crafting").ok()?, &input).ok().flatten()
}

/// As receitas que o jogador já destravou no livro do jogo.
pub fn known_recipes(host: &dyn Host, player: PlayerRef) -> Option<std::collections::HashSet<String>> {
    Some(player.discovered_recipes(host)?.into_iter().collect())
}

/// Gravar dados no bloco faz o jogo carregá-lo de novo, e a lista de espaços dele encolhe até o último ocupado. Para quem
/// está com a tela aberta, a grade deixaria de existir até reabrir. Pôr e tirar um item do último espaço, numa transação
/// só, devolve o tamanho certo sem ninguém ver.
pub fn keep_slots(host: &mut dyn ServerHost, entity: BlockEntityRef) {
    let Some(any) = icon(&*host, "stone") else { return };
    let done = host.transaction(|host, tx| {
        if entity.item_slot(&*host, LAST).ok().flatten().is_none() {
            entity.set_item_slot(host, tx, LAST, Some(any)).map_err(|_| ())?;
            entity.set_item_slot(host, tx, LAST, None).map_err(|_| ())?;
        }
        Ok::<(), ()>(())
    });
    if done.is_err() {
        eprintln!("[terminal_baus] a grade do terminal pode ter ficado sem espaços: feche e abra a tela");
    }
}
/// O último dos dez espaços do bloco: o do resultado, onde nunca fica nada guardado.
const LAST: u32 = 9;

/// Um item do jogo, só para desenhar.
pub fn icon(host: &dyn Host, id: &str) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(&format!("minecraft:{id}")).ok().filter(|_| !id.is_empty())?)?, 1)
}

/// O item escrito como o jogo o salva.
pub fn write_item(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    host.item_to_snbt(stack)
}

/// O item escrito por [`write_item`], e o nome dele no idioma do jogador.
pub fn read_item(host: &dyn ClientHost, text: &str) -> Option<(ItemStack, String)> {
    let stack = host.item_from_snbt(text)?;
    let name = name_of(host, &stack);
    Some((stack, name))
}

pub fn name_of(host: &dyn ClientHost, stack: &ItemStack) -> String {
    host.hover_name_text(stack).ok().and_then(|t| host.text_string(&t).ok()).unwrap_or_else(|| stack.item().id(host))
}

/// Os lugares de verdade do menu aberto: o que o jogador segura no cursor e os nove espaços da grade.
pub struct Hands {
    pub cursor: ItemPlace,
    pub cells: [ItemPlace; 9],
}

/// O menu do Terminal que o jogador tem aberto, se tiver.
fn ours(host: &dyn Host, menu: MenuRef) -> bool {
    menu.kind(host).flatten().as_deref() == Some(TERMINAL)
}

pub fn hands(host: &dyn ServerHost, player: PlayerRef) -> Option<Hands> {
    let menu = player.container_menu(host).filter(|m| ours(host, *m))?;
    Some(Hands { cursor: menu.cursor(), cells: std::array::from_fn(|slot| ItemPlace::MenuSlot { menu, slot }) })
}

/// Abre o menu do bloco, com a grade e o inventário reais, esteja o jogador perto ou não.
pub fn open_menu(host: &mut dyn ServerHost, level: LevelRef, player: PlayerRef, term: [i32; 3]) -> bool {
    host.block_entity(level, term).is_some_and(|e| player.open_menu(host, e) == Ok(true))
}

pub fn close_menu(host: &mut dyn ServerHost, player: PlayerRef) {
    if let Some(menu) = player.container_menu(&*host).filter(|m| ours(&*host, *m)) {
        menu.close_container(host);
    }
}

/// O jogo escurece o fundo e desenha o item que está no cursor.
pub const DRAWS_HELD: bool = true;

/// O que o cliente vê no menu do Terminal: o cursor, a grade, o resultado e o inventário. `None` com outra tela.
pub struct Seen {
    pub held: Option<ItemStack>,
    pub grid: [Option<ItemStack>; 9],
    pub result: Option<ItemStack>,
    pub bag: Vec<Option<ItemStack>>,
}

pub fn seen(host: &dyn ClientHost) -> Option<Seen> {
    let menu = host.screen_menu().filter(|m| ours(host, *m))?;
    let slot = |k: usize| menu.slot(host, k).flatten();
    Some(Seen { held: menu.carried(host).flatten(), grid: std::array::from_fn(slot), result: slot(9), bag: (0..36).map(|s| slot(menu_slot(s))).collect() })
}

/// Clica nos espaços de verdade, como a tela de um baú: o jogo prevê na hora e o servidor confere.
pub fn click(host: &mut dyn ClientHost, clicks: &[MenuClick]) -> bool {
    let Some(menu) = host.screen_menu().filter(|m| ours(&*host, *m)) else { return false };
    clicks.iter().fold(true, |all, click| menu.click(host, std::slice::from_ref(click)) && all)
}

/// Se o que está no cursor pode ser espalhado neste espaço: vazio, ou com o mesmo item.
pub fn takes(host: &dyn ClientHost, slot: usize, held: &ItemStack) -> bool {
    host.screen_menu().filter(|m| ours(host, *m)).is_some_and(|menu| {
        menu.slot_holds(host, slot, held).is_some_and(|most| most > 0)
            && menu.slot(host, slot).flatten().is_none_or(|there| there.is_stackable_with(held))
    })
}

/// Quantos deste item cabem numa pilha.
pub fn most(host: &dyn ClientHost, stack: &ItemStack) -> u32 {
    let _ = (host, stack); 64
}

/// A dica do item como o jogo a escreve em qualquer inventário: nome, encantamentos, o que outros mods põem.
pub fn item_tip(host: &dyn ClientHost, stack: &ItemStack) -> Vec<Text> {
    let lines = ItemResource::of(stack).tooltip(host, false, false).unwrap_or_default();
    let text = lines.into_iter().filter_map(|line| {
        // Os dois padrões têm `..`: a checagem do Horizon os confunde com o tipo `Text`, que pode ganhar campos.
        let TooltipElement::Text(.., rgba) = line else { return None };
        let TooltipElement::Text(mut text, ..) = line else { return None };
        if rgba != u32::MAX && text.style.color.is_none() {
            let [r, g, b, _] = rgba.to_le_bytes();
            text.style.color = Some(format!("#{r:02x}{g:02x}{b:02x}"));
        }
        Some(text)
    });
    let text: Vec<Text> = text.collect();
    if text.is_empty() { vec![Text::literal(name_of(host, stack))] } else { text }
}

/// O que a tecla faz em cima de um espaço, segundo os controles do jogador.
pub fn key_act(host: &dyn ClientHost, key: &str) -> Option<KeyAct> {
    host.all_keybinds().iter().filter(|b| b.owner.is_empty() && b.key == key).find_map(|b| KeyAct::of(&b.id))
}

/// Em segundos, para saber se foram dois cliques seguidos.
pub fn now() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

pub fn send(host: &mut dyn ServerHost, player: PlayerRef, state: &State) -> bool {
    TO_CLIENT.get().is_some_and(|c| match c.send(host, player, state) {
        Ok(_) => true,
        Err(e) => {
            eprintln!("[terminal_baus] a tela não foi enviada: {e:?}");
            false
        }
    })
}

/// O arranjo do painel, num arquivo do próprio mod no computador do jogador.
const LOOK: &str = "painel.txt";

pub fn load_look(host: &dyn ClientHost) -> Option<String> {
    String::from_utf8(host.data_files().read(&ConfigPath::new(LOOK).ok()?).ok()?).ok()
}

pub fn save_look(host: &dyn ClientHost, text: &str) {
    if let Ok(path) = ConfigPath::new(LOOK) {
        let _ = host.data_files().write(&path, text.as_bytes());
    }
}

/// Quantos pontos da janela tem cada ponto da interface.
pub fn gui_scale(host: &dyn ClientHost) -> u32 {
    host.gui_scale().unwrap_or(2).max(1)
}

/// Faz `f` e diz quantos milissegundos levou.
pub fn timed<T>(f: impl FnOnce() -> T) -> (T, u32) {
    let start = std::time::Instant::now();
    let out = f();
    (out, start.elapsed().as_millis() as u32)
}
