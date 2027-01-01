//! Capes: the workings of the mod Cape Club, so the menu alone is enough to choose one, wear it and
//! see it on others. With Cape Club installed that mod does the showing in the world, and both
//! share one cape and one folder. (Copied by `cape_ins_menue.py`; change them there.)
pub mod bild;
pub mod datei;
pub mod foto;
pub mod gif;
pub mod klub;
pub mod male;
pub mod netz;
pub mod versteck;
pub use crate::sprache;

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
static CLUB_DA: AtomicBool = AtomicBool::new(false);
pub fn melde_club(da: bool) {
    CLUB_DA.store(da, Relaxed);
}
/// Cape Club is there and shows the capes in the world.
pub fn ruht() -> bool {
    CLUB_DA.load(Relaxed)
}
static BEREIT: AtomicBool = AtomicBool::new(false);
/// The own cape's pictures are in the game's texture sheet.
pub fn melde_bereit(da: bool) {
    BEREIT.store(da, Relaxed);
}
/// The cape the figure in the menu wears.
pub fn getragen() -> Option<klub::Cape> {
    let k = klub::klub();
    if k.an && BEREIT.load(Relaxed) { k.eigener.clone() } else { None }
}

/// For the hook in the game: who gets which cape, and the pictures to have ready.
#[allow(clippy::type_complexity)]
pub fn zeige(
    ich: u128,
    alle: &[klub::Spieler],
    konto: Option<klub::Konto>,
    pixel: &dyn Fn(&str) -> Option<Vec<u8>>,
    platz: usize,
) -> (Vec<(u128, String)>, Vec<(klub::Ablage, bool)>) {
    let mut k = klub::klub();
    k.andere = true;
    k.konto = konto;
    let wer = k.verteile(ich, alle, pixel);
    let (eigen, andere): (Vec<_>, Vec<_>) = wer.iter().partition(|w| w.0 == ich);
    let noetig: Vec<_> = eigen.into_iter().chain(andere).map(|w| (w.1.clone(), klub::Wunsch::Ganz)).collect();
    let ablagen = k.ablagen(&noetig, platz);
    (wer, ablagen)
}

/// A new skin for the account: the cape that is in the present one moves along.
pub fn zieht_um(alt: Option<&[u8]>, neu: &[u8]) -> Option<Vec<u8>> {
    let im_skin = klub::klub().im_skin.clone().unwrap_or_else(|| alt.and_then(versteck::lies))?;
    let mut skin = neu.to_vec();
    versteck::lege(&mut skin, Some(&im_skin)).then(|| versteck::png(64, 64, &skin))
}
