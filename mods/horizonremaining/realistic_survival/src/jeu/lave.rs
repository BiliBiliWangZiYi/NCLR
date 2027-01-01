//! La lave ne se transporte pas (§8.5, décision du 14/12/2026) : le seau vide ne la prend plus, ni
//! à une source, ni dans un chaudron, ni par un distributeur. La lave reste une source de chaleur
//! sans fin, mais fixe. Le mode créatif reste libre.
//!
//! Le serveur seul décide : les réglages du client ne sont pas ceux du serveur (G-C1), un refus
//! côté client pourrait contredire le serveur.
//!
//! Limite admise : seul le seau du jeu (`minecraft:bucket`) est visé ; le seau vide d'un autre mod
//! n'est pas reconnu.

use mod_api::{Direction, Host, ItemStack, LevelRef, PlayerRef, ServerHost};

use crate::jeu::etat;
use crate::jeu::lecture::bloc_a;

/// Ce que le joueur lit quand son seau refuse la lave.
/// Le refus, par sa clé (texte dans les fichiers de langue, revue de la passe 5).
pub const MESSAGE: &str = "lave_seau";
/// Le bruit d'un distributeur qui rate (`LevelEvent.DISPENSER_FAIL`).
const RATE: i32 = 1001;

fn regle_active() -> bool {
    etat::reglages().modules.temperature
}

fn seau_vide(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == "minecraft:bucket"
}

fn source_de_lave(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .fluid_state(host, pos)
        .is_some_and(|f| !f.is_empty() && f.is_source() && f.fluid.id(host) == "minecraft:lava")
}

/// Vrai si ce joueur peut tenter de prendre de la lave avec cet objet. Ni le créatif ni le
/// spectateur ne sont concernés (P3-m5).
fn concerne(host: &dyn Host, player: PlayerRef, stack: &ItemStack) -> bool {
    regle_active()
        && seau_vide(host, stack)
        && !player.is_creative(host).unwrap_or(false)
        && !player.is_spectator(host).unwrap_or(false)
}

fn prevenir(host: &mut dyn ServerHost, player: PlayerRef) {
    let _ = player.action_bar(host, crate::jeu::eau::message(MESSAGE, vec![]));
}

/// Hook `fill_bucket` : un seau vide visant la source de lave en `pos` ne la prend pas. Le joueur
/// lit pourquoi.
pub fn seau_refuse(host: &mut dyn ServerHost, stack: &ItemStack, pos: [i32; 3]) -> bool {
    let Some(player) = host.players().acting_player() else {
        return false;
    };
    if !concerne(host, player, stack) {
        return false;
    }
    let Some(level) = player.level(host) else {
        return false;
    };
    if !source_de_lave(host, level, pos) {
        return false;
    }
    prevenir(host, player);
    true
}

/// Hook `right_click_block` : un seau vide sur un chaudron de lave ne le vide pas. Le joueur lit
/// pourquoi.
pub fn chaudron_refuse(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    pos: [i32; 3],
    stack: Option<&ItemStack>,
) -> bool {
    let Some(stack) = stack else { return false };
    if !concerne(host, player, stack) {
        return false;
    }
    let Some(level) = player.level(host) else {
        return false;
    };
    if bloc_a(host, level, pos).is_none_or(|b| &*b.nom != "minecraft:lava_cauldron") {
        return false;
    }
    prevenir(host, player);
    true
}

/// Hook `dispenser_acts` : un distributeur qui tient un seau vide face à une source de lave rate,
/// et garde son seau. Face à un bloc non chargé, il rate aussi : rien n'en sort.
pub fn distributeur(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [i32; 3],
    facing: Direction,
    stack: &ItemStack,
) -> Option<(Option<ItemStack>, i32)> {
    if !regle_active() || !seau_vide(host, stack) {
        return None;
    }
    let level = host.level(dimension)?;
    let n = facing.normal();
    let devant = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
    let rate = !level.is_loaded(host, devant) || source_de_lave(host, level, devant);
    rate.then(|| (Some(stack.clone()), RATE))
}
