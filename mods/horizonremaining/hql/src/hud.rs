//! What shows over the world: frames, ping, ticks, the time, Soulflow, the player's bars and one
//! popup; `/hud` moves each of them.

use crate::board::Board;
use crate::calendar::{AUCTION, EVENTS};
use crate::data::plain;
use crate::haul::{self, Hauls};
use crate::json::Json;
use crate::paint::{self, Painter, Rect, inside};
use crate::ui::{Action, World};
use mod_api::{DrawContext, ItemStack};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const FILE: &str = "hud.json";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Fps,
    Ping,
    Tps,
    Time,
    Soulflow,
    Popup,
    Xp,
    Health,
    Mana,
    Defense,
    Vitality,
    Speed,
    /// What comes into the inventory and what leaves it.
    Items,
    /// The player's own scoreboard, in the place of Hypixel's.
    Scoreboard,
    /// The pet that is out, and the bait in use while fishing.
    Pet,
    Bait,
    /// The three rows of the inventory over the hotbar's.
    Inventory,
    /// What Diana's event brought, its creatures, and how many since the last rare ones.
    Profit,
    Mobs,
    Since,
    /// The map of the Crystal Hollows, and the blocks of text of the mines, by their place in `MINES_AT`.
    Hollows,
    Mines(usize),
    /// The blocks of text of the forests and the hunt, by their place in `WOODS_AT`.
    Woods(usize),
    /// Those of the slayers, by their place in SLAY_AT.
    Slay(usize),
    /// Those of the farming, by their place in FARM_AT.
    Farm(usize),
    /// Those of the fishing and of the events, by their place in SEA_AT and FEST_AT.
    Sea(usize),
    Fest(usize),
    /// Those of the zones, by their place in ZONE_AT.
    Zone(usize),
    /// The alerts that are no event: written large, with nothing behind.
    Alert,
}
use Kind::*;
pub const COUNT: usize = ALERT + 1;
pub const ALERT: usize = ZONE_AT + crate::zones::TEXTS;
/// The first of the zones' blocks.
pub const ZONE_AT: usize = FEST_AT + crate::feasts::TEXTS;
/// The first of the fishing's blocks, and of the events'.
pub const SEA_AT: usize = FARM_AT + crate::garden::TEXTS;
pub const FEST_AT: usize = SEA_AT + crate::waters::TEXTS;
/// The first of the farming's blocks.
pub const FARM_AT: usize = SLAY_AT + crate::slayers::TEXTS;
/// The first of the slayers' blocks.
pub const SLAY_AT: usize = WOODS_AT + crate::woods::TEXTS;
pub const NOTICE: usize = 5;
pub const BOARD: usize = 13;
pub const PET: usize = 14;
pub const BAIT: usize = 15;
pub const INVENTORY: usize = 16;
pub const DIANA: [usize; 3] = [17, 18, 19];
/// The map, and the first of the mines' blocks.
pub const MAP: usize = 20;
pub const MINES_AT: usize = 21;
/// The first of the forests' blocks, and those of them that start hidden: the daily perks and the shard sought.
pub const WOODS_AT: usize = MINES_AT + crate::digs::TEXTS;
const OFF: [usize; 2] = [3, 6];
/// Those that start hidden: the commissions, the cult, the monolith and the kings.
const HIDDEN: [usize; 4] = [3, 12, 13, 14];
/// The same of the farming's: the end of the row and what the visitors brought.
const UNFARMED: [usize; 2] = [3, 13];
/// The same of the events': the one that goes on.
const UNSEEN: usize = 1;
pub fn name(n: usize) -> &'static str {
    KINDS[n].1
}
/// Each block: its name in the file, the side of the screen it hangs from (0 left or top, 1 the
/// middle, 2 right or bottom) and how far from there it starts.
const KINDS: [(Kind, &str, [u8; 2], [f32; 2]); COUNT] = [
    (Fps, "fps", [2, 0], [-2.0, 3.0]),
    (Ping, "ping", [2, 0], [-2.0, 14.0]),
    (Tps, "tps", [2, 0], [-2.0, 24.0]),
    (Time, "time", [2, 2], [-2.0, -2.0]),
    (Soulflow, "soulflow", [2, 2], [-208.0, -2.0]),
    (Popup, "popup", [1, 0], [0.0, 30.0]),
    (Xp, "xp", [1, 2], [0.0, -34.0]),
    (Health, "health", [1, 2], [-46.5, -24.0]),
    (Mana, "mana", [1, 2], [46.5, -24.0]),
    (Defense, "defense", [1, 2], [120.0, -3.0]),
    (Vitality, "vitality", [1, 2], [120.0, -14.0]),
    (Speed, "speed", [1, 2], [-120.0, -3.0]),
    (Items, "items", [2, 2], [0.0, -15.0]),
    (Scoreboard, "scoreboard", [2, 1], [0.0, 0.0]),
    (Pet, "pet", [2, 2], [-2.0, -107.0]),
    (Bait, "bait", [2, 2], [-169.0, -2.0]),
    // Over the name of the item in hand.
    (Inventory, "inventory", [1, 2], [0.0, -61.0]),
    (Profit, "diana_profit", [0, 0], [0.0, 3.0]),
    (Mobs, "diana_mobs", [0, 0], [148.0, 2.0]),
    (Since, "diana_since", [2, 0], [-1.0, 2.0]),
    // Never at once with Diana's.
    (Hollows, "mine_map", [0, 0], [6.0, 7.0]),
    (Mines(0), "mine_crystals", [0, 0], [96.0, 9.0]),
    (Mines(1), "mine_powder", [0, 0], [6.0, 99.0]),
    (Mines(2), "mine_nucleus", [0, 0], [198.0, 10.0]),
    (Mines(3), "mine_commissions", [0, 0], [4.0, 60.0]),
    (Mines(4), "mine_shaft", [0, 0], [215.0, 4.0]),
    (Mines(5), "mine_fossils", [2, 0], [-195.0, 2.0]),
    (Mines(6), "mine_corpses", [0, 0], [3.0, 3.0]),
    (Mines(7), "mine_cold", [1, 2], [9.0, -45.0]),
    (Mines(8), "mine_skymall", [0, 2], [3.0, -3.0]),
    (Mines(9), "mine_gems", [2, 0], [-49.0, 3.0]),
    (Mines(10), "mine_flow", [2, 2], [-108.0, -3.0]),
    (Mines(11), "mine_fuel", [0, 2], [169.0, -3.0]),
    (Mines(12), "mine_cult", [1, 0], [0.0, 74.0]),
    (Mines(13), "mine_monolith", [2, 0], [-168.0, 80.0]),
    (Mines(14), "mine_kings", [2, 0], [-4.0, 70.0]),
    (Woods(0), "wood_tree", [1, 0], [0.0, 62.0]),
    (Woods(1), "wood_sweep", [1, 2], [0.0, -64.0]),
    (Woods(2), "wood_tracker", [0, 0], [4.0, 4.0]),
    (Woods(3), "wood_daily", [0, 2], [3.0, -14.0]),
    (Woods(4), "wood_honey", [0, 1], [4.0, 34.0]),
    (Woods(5), "wood_hunt", [0, 0], [165.0, 4.0]),
    (Woods(6), "wood_goal", [0, 2], [3.0, -3.0]),
    (Woods(7), "wood_fusion", [2, 0], [-4.0, 36.0]),
    (Woods(8), "wood_safari", [0, 1], [4.0, 0.0]),
    (Slay(0), "slay_quest", [0, 1], [4.0, -50.0]),
    (Slay(1), "slay_boss", [1, 0], [0.0, 62.0]),
    (Slay(2), "slay_profit", [0, 0], [4.0, 4.0]),
    (Slay(3), "slay_meter", [0, 1], [4.0, 20.0]),
    (Slay(4), "slay_gear", [2, 0], [-4.0, 36.0]),
    (Slay(5), "slay_daggers", [1, 2], [0.0, -64.0]),
    (Farm(0), "farm_main", [0, 0], [4.0, 4.0]),
    (Farm(1), "farm_best", [0, 0], [4.0, 58.0]),
    (Farm(2), "farm_tool", [0, 0], [4.0, 84.0]),
    (Farm(3), "farm_row", [1, 2], [0.0, -64.0]),
    (Farm(4), "farm_rare", [0, 0], [340.0, 4.0]),
    (Farm(5), "farm_fever", [2, 0], [-170.0, 62.0]),
    (Farm(6), "farm_garden", [0, 1], [4.0, -24.0]),
    (Farm(7), "farm_pests", [0, 1], [4.0, 34.0]),
    (Farm(8), "farm_pestprofit", [0, 0], [190.0, 4.0]),
    (Farm(9), "farm_visitors", [0, 2], [4.0, -3.0]),
    (Farm(10), "farm_list", [0, 2], [4.0, -30.0]),
    (Farm(11), "farm_jacob", [2, 0], [-4.0, 44.0]),
    (Farm(12), "farm_green", [2, 2], [-160.0, -60.0]),
    (Farm(13), "farm_visitstats", [2, 2], [-4.0, -110.0]),
    (Farm(14), "farm_compost", [2, 2], [-4.0, -40.0]),
    (Sea(0), "sea_bobber", [1, 2], [0.0, -78.0]),
    (Sea(1), "sea_near", [0, 1], [4.0, 20.0]),
    (Sea(2), "sea_tally", [0, 0], [4.0, 4.0]),
    (Sea(3), "sea_profit", [0, 0], [160.0, 4.0]),
    (Sea(4), "sea_trophy", [0, 2], [4.0, -4.0]),
    (Sea(5), "sea_golden", [2, 0], [-4.0, 72.0]),
    (Sea(6), "sea_totem", [1, 0], [0.0, 80.0]),
    (Sea(7), "sea_festival", [1, 0], [0.0, 94.0]),
    (Sea(8), "sea_brought", [2, 0], [-4.0, 72.0]),
    (Fest(0), "fest_table", [0, 0], [4.0, 4.0]),
    (Fest(1), "fest_event", [1, 0], [0.0, 62.0]),
    (Fest(2), "fest_fiesta", [0, 1], [4.0, 60.0]),
    (Fest(3), "fest_ice", [0, 0], [4.0, 4.0]),
    (Fest(4), "fest_gifts", [0, 1], [4.0, 0.0]),
    (Fest(5), "fest_jyrre", [0, 1], [4.0, 16.0]),
    (Fest(6), "fest_crops", [2, 0], [-4.0, 86.0]),
    (Fest(7), "fest_bingo", [0, 1], [4.0, 40.0]),
    (Fest(8), "fest_dig", [0, 0], [4.0, 4.0]),
    (Fest(9), "fest_goals", [0, 0], [4.0, 56.0]),
    (Fest(10), "fest_closes", [1, 0], [0.0, 80.0]),
    (Fest(11), "fest_jerries", [1, 0], [0.0, 94.0]),
    (Fest(12), "fest_city", [0, 2], [4.0, -4.0]),
    (Fest(13), "fest_stonks", [0, 2], [4.0, -18.0]),
    (Fest(14), "fest_eggs", [2, 2], [-4.0, -42.0]),
    (Fest(15), "fest_special", [1, 0], [0.0, 120.0]),
    (Zone(0), "zone_rift", [0, 1], [4.0, 40.0]),
    (Zone(1), "zone_task", [1, 0], [0.0, 62.0]),
    (Zone(2), "zone_vermin", [2, 0], [-4.0, 72.0]),
    (Zone(3), "zone_quests", [0, 1], [4.0, 60.0]),
    (Zone(4), "zone_bosses", [2, 2], [-4.0, -42.0]),
    (Zone(5), "zone_dojo", [1, 0], [0.0, 62.0]),
    (Zone(6), "zone_kuudra", [0, 1], [4.0, 0.0]),
    (Zone(7), "zone_dragon", [2, 0], [-4.0, 72.0]),
    (Zone(8), "zone_eyes", [0, 2], [4.0, -4.0]),
    (Zone(9), "zone_nodes", [2, 2], [-4.0, -42.0]),
    (Zone(10), "zone_ghosts", [0, 1], [4.0, 40.0]),
    (Zone(11), "zone_den", [2, 0], [-4.0, 72.0]),
    (Zone(12), "zone_bestiary", [1, 0], [0.0, 48.0]),
    (Zone(13), "zone_orbs", [1, 2], [150.0, -30.0]),
    (Zone(14), "zone_arrows", [1, 2], [150.0, -56.0]),
    (Zone(15), "zone_mobs", [0, 0], [4.0, 4.0]),
    (Zone(16), "zone_choco", [2, 0], [-60.0, 2.0]),
    (Zone(17), "zone_strays", [0, 0], [4.0, 4.0]),
    (Zone(18), "zone_orders", [0, 2], [160.0, -4.0]),
    (Zone(19), "zone_purse", [0, 0], [4.0, 90.0]),
    (Zone(20), "zone_limit", [0, 2], [160.0, -44.0]),
    (Zone(21), "zone_relay", [1, 0], [0.0, 62.0]),
    (Alert, "alert", [1, 1], [0.0, -70.0]),
];
/// The same for those of the forests.
const WOODEN: [&[&str]; crate::woods::TEXTS] = [
    &["§6Fig Tree §e62%", "§a||||||||||||§8||||||||"],
    &["§2§l∮ Sweep §a442,76", "§6Fig Tree §7(3.5) : §a9.02 Logs", "§cAxe throw -50%"],
    &["§6§lArbres", "§eTree Gifts§7: §b24 §7(96/h)", "§eProfit§7: §62,4M Coins §7(§69,6M/h§7)"],
    &["§2Lottery§7: §a+10∮ Sweep", "§2Beekeeper§7: §a2x Honeycomb"],
    &["§6Honeyhives§7: §e42:10", "§6Honeycomb 1 §8(Galatea)§7: §e18:05"],
    &["§6§lChasse", "§7x4 §fBirries Shard", "§eProfit§7: §61,1M Coins"],
    &["§fBirries§7: §e12§7/§a48"],
    &["§6§lFusion", "§7x6 §fBolt Shard", "§eValeur§7: §6820k Coins"],
    &["§a§lCritter Safari §7(9/37)", "§6Cavern§7: §f2§7/9", "§2Forest§7: §f4§7/9", "§5Haunted§7: §f3§7/10", "§9Icy§7: §f0§7/9"],
];
/// What the mines' blocks look like in the editor.
const SAMPLES: [&[&str]; crate::digs::TEXTS] = [
    &["§d§lCristaux §7(2/5)", "§aJade§7: §aPlacé", "§6Amber§7: §cManquant", "§5Amethyst§7: §eTrouvé", "§bSapphire§7: §cManquant", "§eTopaz§7: §cManquant"],
    &["§6§lPowder", "§eCoffres§7: §b124 §7(310/h)", "§dGemstone Powder§7: §f182k §7(455k/h)", "§eProfit§7: §61,8M Coins"],
    &["§6§lCrystal Nucleus", "§eRuns§7: §b4 §7(3/h)", "§eProfit§7: §612,4M Coins"],
    &["§9§lCommissions", "§fMithril Miner§7: §e72%", "§a§l✔ §aGoblin Slayer §lFINI"],
    &["§b§lMineshaft", "§ePity§7: §b124/2,000"],
    &["§6§lFossiles", "§7x3 §fHelix Fossil", "§eProfit§7: §61,2M Coins"],
    &["§6§lCorpses", "§eOuverts§7: §b6", "§eProfit§7: §63,4M Coins"],
    &["§b❄ Froid§7: §b24§7/100"],
    &["§6Sky Mall§7: §a+100 Mining Speed"],
    &["§6§lGemstones", "§eProfit§7: §65,2M Coins §7(§68,1M/h§7)"],
    &["§9§lFlowstate §7(8,2s)", "§7Streak: §b112 §7| §6+336 Mining Speed"],
    &["§2Drill Fuel§7: §a2,998§7/§a3k"],
    &["§d§lFallen Star Cult§7: §f01:12:40"],
    &["§6§lDark Monolith", "§eTrouvés§7: §b7"],
    &["§6§lKing Talisman §7(3/7)", "§eMaintenant§7: §c✖ §fErren"],
];
/// The same for the slayers.
const SLAIN: [&[&str]; crate::slayers::TEXTS] = [
    &["§6§lVoidgloom Seraph IV", "§e62% §7- §b14 §7mobs", "§eNiveau 7§7: §b184,500 XP §7(§b369 §7boss)", "§eMoyenne§7: §f2m 41s"],
    &["§c§lVoidgloom Seraph", "§a||||||||||||||||§8|||||||| §f138M§7/210M❤ §a66%", "§c-1,8M/s", "§ePhase§7: §f3/6"],
    &["§6§lProfit Voidgloom", "§eBoss§7: §b23 §7(21/h)", "§71,840x §fNull Sphere§7: §6644k", "§eProfit§7: §63,2M Coins §7(2,9M/h)"],
    &["§d§lRNG Meter§7: §f412k", "§fJudgement Core", "§e61,8% §7- §b509 §7boss"],
    &["§fFinal Destination Helmet§7: §a18,240§7/§a25,000 §8(73%)"],
    &["§72 §fHeartfire Dagger §7- §8ASHEN §e§l➜ Clic droit", "§73 §fHeartmaw Dagger §7- §bCRYSTAL"],
];
/// The same for the farming.
const FARMED: [&[&str]; crate::garden::TEXTS] = [
    &["§6§lWheat", "§eCultures/min§7: §b42k §8(19,8 blocs/s)", "§eProfit§7: §67,4M Coins§7/h", "§eMilestone 24§7: §b45,3% §7- §b1h 12m"],
    &["§eGarden§7: §fWheat §b1h 12m§7, §fCactus §b2h 03m", "§eSkyBlock§7: §fWheat §b1h 12m§7, §fPotato §b1h 40m"],
    &["§eFortune§7: §61 482☘", "§eHoe 24§7: §b120k§7/400k §8(30%)", "§eVitesse§7: §a93 §7/ 93", "§eYaw§7: §f90,0 §ePitch§7: §f3,0"],
    &["§eFin de rangée§7: §b12m §7(§b3s§7)"],
    &["§6§lRare Crops", "§74x §fCropie§7: §6120k"],
    &["§c§lCrop Fever §e42s", "§748x §fEnchanted Wheat§7: §638k"],
    &["§2Garden 12§7: §b45,2%", "§6Farming Weight§7: §e1 842,3 §8(#12 480)", "§aAtmospheric Filter§7: §f+25 Farming Fortune"],
    &["§c§lPests §7(3)", "§eParcelles§7: §c4§7, §c12", "§eCooldown§7: §b1m 58s", "§eSpray 4§7: §fCompost §b12m"],
    &["§6§lPests", "§eTués§7: §b48", "§eProfit§7: §61,9M Coins"],
    &["§b§lVisiteurs §7(3/5)", "§eProchain§7: §b4m 12s"],
    &["§b§lCourses", "§fEnchanted Carrot §7x64 §8(§a120§8) §648k", "§eTotal §6212k Coins"],
    &["§e§lJacob's Contest§7: §b12m", "§fWheat§7, §6☘ Cactus§7, §fMelon Slice"],
    &["§a§lGreenhouse", "§eProchaine pousse§7: §b1h 40m"],
    &["§b§lVisiteurs servis", "§eAcceptés§7: §a214", "§eBrass§7: §c4,280"],
    &["§2§lComposter", "§eVide dans§7: §b9h 12m", "§eProfit§7: §6310k Coins§7/h"],
];
/// The same for the fishing and the events.
const FISHED: [&[&str]; crate::waters::TEXTS] = [
    &["§eFlotteur§7: §b12,4s"],
    &["§b§lSea Creatures§7: §f7§7/60", "§eÀ toi§7: §b4 §7- §ePlus vieille§7: §b1m 20s", "§6Yeti"],
    &["§b§lSea Creatures", "§ePêchées§7: §b142 §7(96/h)", "§eDouble Hook§7: §b12 §7(9%)", "§71x §6Yeti §8(0,7%)", "§764x §fSquid §8(45,1%)"],
    &["§b§lPêche", "§eProfit§7: §64,2M Coins §7(§62,1M/h§7)"],
    &["§6§lTrophy Fish", "§818 §7- §715 §7- §69 §7- §b2 §7/ 18", "§fGusher§7: §8112 §734 §66 §c✖"],
    &["§6§lGolden Fish", "§eChance§7: §a42%", "§eRelancer avant§7: §f2m 10s"],
    &["§5§lTotem of Corruption§7: §e1m 24s"],
    &["§3§lFishing Festival§7: §b48 requins", "§aNurse 21 §7- §9Blue 15 §7- §5Tiger 9 §7- §6Great White 3"],
    &["§6§lFishing Festival", "§eRequins§7: §b48 §7(62/h)", "§73x §fGreat White Shark Tooth§7: §62,1M", "§eProfit§7: §64,8M Coins §7(§66,2M/h§7)"],
];
const FEASTED: [&[&str]; crate::feasts::TEXTS] = [
    &["§d§lExpériences", "§eSuperpairs§7: §b12", "§eEnchanting XP§7: §b4,2M", "§eProfit§7: §68,4M Coins", "§eSans ULTRA-RARE§7: §b9 Superpairs"],
    &["§6Mining Fiesta §7finit dans: §b1h 12m"],
    &["§6§lMining Fiesta§7: §b1h 12m", "§74x §fRefined Mineral§7: §6240k", "§71x §fGlossy Gemstone§7: §6110k"],
    &["§b§lFrozen Treasures", "§eTrouvés§7: §b38", "§72x §fRed Gift§7: §694k"],
    &["§eJoueurs différents§7: §b214§7/600"],
    &["§6Refined Bottle of Jyrre§7: §b42m"],
    &["§6§lDe saison§7: §b18h", "§aWheat§7, §aCarrot§7, §aMelon Slice§7, §aCactus"],
    &["§6§lBingo §7(12/20)", " §c✖ §fInk Sac Collector"],
    &["§6§lFruit Digging§7: §b6§7/15", "§eCreuser§7: §aMango §7(43%) §cBombe 4%", "§ePelle§7: §bAnchor", "§fDragonfruit §7x1, §fDurian §7x2"],
    &["§6§lObjectifs du Carnival§7: §b13§7/15", "§3Catch a Fish", " §7- §fCatch 30 Fish"],
    &["§cFerme dans§7: §b6h 12m"],
    &["§a§lJerrypocalypse§7: §b4m 12s", "§aGreen 3 §7- §9Blue 2 §7- §5Purple 1 §7- §6Golden 0"],
    &["§eCity Project§7: §b7h 20m"],
    &["§eStonks Auction§7: §b4h 32m", "§eTa mise§7: §62,500,500 Coins"],
    &["§d§lHoppity's Hunt§7: §b18h 40m", "§6Breakfast §aà trouver §7- §6Brunch §812m", "§9Lunch §85m §7- §9Déjeuner §aà trouver"],
    &["§b§lYear of the Seal§7: §b214 Fishy Treats", "§eRecord de rebonds§7: §b32"],
];
/// The same for the zones.
const ZONED: [&[&str]; crate::zones::TEXTS] = [
    &["§5§lTemps restant§7: §a24m 12s", "§eMotes§7: §d48,210", "§eCette session§7: §d+12,400 §7(31k/h)"],
    &["§d§lDance Room", "§a§l➜ Accroupi", "§7   Debout"],
    &["§6§lVermin Bin", "§7Silverfish§7: §f12", "§cSpiders§7: §f8", "§eFlies§7: §f21"],
    &["§c§lQuêtes §7(2/5)", "§a✔ Bladesoul", "§c✖ §fGusher §7x3"],
    &["§c§lMinibosses", "§fBladesoul§7: §b1m 12s", "§fAshfang§7: §aprêt"],
    &["§6§lDojo", "§eForce§7: §a842 §7(S)", "§eProchaine ceinture§7: §b1,240"],
    &["§c§lKuudra T3", "§eProfit§7: §61,8M Coins", "§eSupplies§7: §b4§7/6"],
    &["§5§lDragon", "§eEyes§7: §b6§7/8 §7(toi: §d3§7)", "§eTon poids§7: §b410"],
    &["§5§lZealots", "§eDepuis un Eye§7: §b184", "§eEndstone Protector§7: §b2m 10s"],
    &["§5§lEnder Nodes", "§eMinés§7: §b124", "§eProfit§7: §61,2M Coins"],
    &["§b§lGhosts", "§eTués§7: §b312", "§eProfit§7: §64,8M Coins"],
    &["§c§lSpider's Den", "§fArachne§7: §b4m 02s", "§fBroodmother§7: §eImminent"],
    &["§2Zealot 12§7: §b1,204§7/2,500 §8(-1,296)"],
    &["§5§lPlasmaflux §b42s §a12m"],
    &["§fFlint Arrow§7: §a1,204"],
    &["§6§lZealot", "§eTués§7: §b124 §7(820/h)"],
    &["§6§lChocolate Factory", "§ePlein dans§7: §b9h 12m", "§eTime Tower§7: §b2§7/3"],
    &["§6§lStray Rabbits", "§eTrouvés§7: §b42"],
    &["§6§lBazaar", "§a✔ §fEnchanted Coal", "§c✖ §fEnchanted Iron §7dépassé"],
    &["§6§lCoins§7: §62,1M/h", "§eSession§7: §61,4M §7(41m)"],
    &["§eVentes aux PNJ§7: §612,4M§7/200M"],
    &["§d§lRelais", "§fHumeur§7: §a62%"],
];
/// The blocks that count what is earned: which, what stands still when it is paused, and the
/// switch it follows until its own buttons are used. Diana's and the slayers' always do.
pub const TRACKERS: [(Kind, Option<haul::Kind>, &str); 25] = [
    (Zone(7), Some(haul::Kind::Dragon), "zone_total"),
    (Zone(9), Some(haul::Kind::Nodes), "zone_total"),
    (Zone(10), Some(haul::Kind::Ghosts), "zone_total"),
    (Zone(15), Some(haul::Kind::Mobs), "zone_total"),
    (Sea(2), Some(haul::Kind::Creatures), "sea_total"),
    (Sea(3), Some(haul::Kind::Fished), "sea_total"),
    (Sea(8), Some(haul::Kind::Festival), "sea_total"),
    (Fest(15), Some(haul::Kind::Orbs), "fest_total"),
    (Fest(0), Some(haul::Kind::Table), "fest_total"),
    (Fest(2), Some(haul::Kind::Fiesta), "fest_total"),
    (Fest(3), Some(haul::Kind::Ice), "fest_total"),
    (Farm(4), Some(haul::Kind::Crops), "farm_total"),
    (Farm(5), Some(haul::Kind::Fever), "farm_total"),
    (Farm(8), Some(haul::Kind::Pests), "farm_total"),
    (Mines(1), Some(haul::Kind::Powder), "mine_total"),
    (Mines(2), Some(haul::Kind::Nucleus), "mine_total"),
    (Mines(5), Some(haul::Kind::Fossils), "mine_total"),
    (Mines(6), Some(haul::Kind::Corpses), "mine_total"),
    (Mines(9), Some(haul::Kind::Gems), "mine_total"),
    (Mines(13), Some(haul::Kind::Monolith), "mine_total"),
    (Woods(2), Some(haul::Kind::Trees), "wood_total"),
    (Woods(5), Some(haul::Kind::Hunt), "wood_total"),
    (Woods(7), Some(haul::Kind::Fusion), "wood_total"),
    (Slay(2), Some(haul::Kind::Zombie), "slay_total"),
    (Profit, None, "diana_span"),
];
const SPANS: &str = "trackers.txt";
/// What a button under a tracker does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    All,
    /// This session, or this mayor's term for Diana.
    Now,
    Pause,
}

/// How long a line of the items stays, how many show, and how long a new world takes to give the
/// player all of theirs, in milliseconds.
const FADES: u64 = 10_000;
const LINES: usize = 6;
const SETTLES: u64 = 3000;
/// Gone and back this soon, an item was only moved about; later, it was put down and picked up.
const PASSES: u64 = 700;
/// An item that came or left: its name, how many, and when it last did.
struct Moved {
    name: String,
    by: i64,
    at: u64,
}
impl Moved {
    fn line(&self) -> String {
        let (code, sign) = if self.by > 0 { ("§a", '+') } else { ("§c", '-') };
        format!("{code}{sign}{} {}", crate::data::long(self.by.unsigned_abs() as f64), self.name)
    }
}

/// What the editor's controls do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Pick(usize),
    Panel,
    Reset,
    Shut,
    /// Shows or hides a block, from the settings.
    Flip(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    side: [u8; 2],
    off: [f32; 2],
    on: bool,
}
impl Spot {
    fn at(&self, size: [f32; 2], screen: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|n| {
            let room = (screen[n] - size[n]).max(0.0);
            (room * f32::from(self.side[n]) / 2.0 + self.off[n]).clamp(0.0, room).floor()
        })
    }
    /// Hung from the nearest side, so that it stays there in a window of another size.
    fn put(&mut self, at: [f32; 2], size: [f32; 2], screen: [f32; 2]) {
        for n in 0..2 {
            let room = (screen[n] - size[n]).max(0.0);
            let at = at[n].clamp(0.0, room);
            self.side[n] = ((at + size[n] / 2.0) / screen[n] * 3.0).clamp(0.0, 2.0) as u8;
            self.off[n] = at - room * f32::from(self.side[n]) / 2.0;
        }
    }
}
fn home() -> [Spot; COUNT] {
    KINDS.map(|(kind, _, side, off)| Spot { side, off, on: !matches!(kind, Inventory | Since) && !matches!(kind, Mines(n) if HIDDEN.contains(&n)) && !matches!(kind, Woods(n) if OFF.contains(&n)) && !matches!(kind, Kind::Farm(n) if UNFARMED.contains(&n)) && kind != Fest(UNSEEN) && !matches!(kind, Zone(n) if crate::zones::OFF.contains(&n)) })
}

/// An item and what is said of it.
pub struct Card {
    pub stack: Option<ItemStack>,
    pub lines: Vec<String>,
}
/// How wide a line with `§` codes is.
fn long(line: &str, wide: &dyn Fn(&str) -> f32) -> f32 {
    paint::spans(line).iter().map(|s| wide(&s.text)).sum()
}
/// A cell of the inventory, its line included.
const CELL: f32 = 18.0;
/// A value and its most.
type Stat = Option<[f32; 2]>;
struct Notice {
    title: String,
    line: String,
    /// The name of its picture among `ICONS`.
    icon: String,
    /// When it comes in and when it is gone, its slides included.
    from: u64,
    until: u64,
    /// The colour of an alert; an event has none, it has its icon in a frame.
    alert: Option<u32>,
}
impl Notice {
    /// How much of it is out of the screen at `now`, from 1 to 0 and back: quick at first, then slower.
    fn away(&self, now: u64) -> f32 {
        let since = now.saturating_sub(self.from).min(self.until.saturating_sub(now));
        let left = 1.0 - (since as f32 / SLIDES as f32).min(1.0);
        left * left * left
    }
}
/// How long a popup takes to slide in, and to slide out, in milliseconds.
const SLIDES: u64 = 300;
/// How long those the player asked for stay, in seconds, and the name of their picture.
const REMINDS: u64 = 8;
const REMINDER: &str = "Reminder";
/// The way out of the screen from `at`, by its nearest edge: how far to move.
fn out([x, y]: [f32; 2], [w, h]: [f32; 2], screen: [f32; 2]) -> [f32; 2] {
    let ways = [(y, [0.0, -(y + h)]), (screen[1] - y - h, [0.0, screen[1] - y]), (x, [-(x + w), 0.0]), (screen[0] - x - w, [screen[0] - x, 0.0])];
    ways.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map_or([0.0; 2], |way| way.1)
}
/// What stands for each event: its name, and the item to draw.
pub const ICONS: [(&str, &str); 17] = [
    ("Dark Auction", "MIDAS_SWORD"), ("Jacob's Farming Contest", "WHEAT"), ("Cult of the Fallen Star", "NETHER_STAR"), ("Traveling Zoo", "ELEPHANT;4"), ("Spooky Festival", "JACK_O_LANTERN"), ("Season of Jerry", "WHITE_GIFT"),
    ("New Year Celebration", "NEW_YEAR_CAKE"), ("Hoppity's Hunt", "RABBIT;4"), ("Election Booth Opens", "PAPER"), ("Election Over", "GOLD_HELMET"),
    ("Goblin Raid", "GOBLIN_EGG"), ("Raffle", "MINING_RAFFLE_TICKET"), ("Mithril Gourmand", "MITHRIL_GOURMAND"), ("Better Together", "DIAMOND_PICKAXE"), ("2x Powder", "GLOWSTONE_DUST"), ("Gone with the Wind", "FEATHER"), (REMINDER, "WATCH"),
];
/// The colour of an alert, by its setting.
fn colour(key: &str) -> Option<u32> {
    Some(match key {
        "cold_alert" | "beacon_alert" | "pop_ubik" | "pop_orb" => 0xFF55_FFFF,
        "pop_riftlife" | "pop_volt" | "pop_shy" | "pop_danger" | "pop_poison" | "pop_arrows" | "pop_badsell" | "pop_lowbin" | "pop_outbid" | "isle_volcano" => 0xFFFF_5555,
        "pop_rifttime" | "pop_dragon" | "pop_zealot" | "pop_vanquisher" => 0xFFFF_55FF,
        "pop_protector" | "pop_brood" | "pop_miniboss" | "pop_kuudra" | "pop_stray" | "pop_choc" | "pop_order" => 0xFFFF_AA00,
        "pop_trapper" | "pop_tower" => 0xFF55_FF55,
        "pop_shaft" => 0xFF55_AAFF,
        "tree_title" | "pop_goal" => 0xFF55_FF55,
        "lasso_alert" => 0xFFFF_5555,
        "pop_sparkling" => 0xFFFF_FF55,
        "pop_goblin" | "hive_remind" | "pop_comb" => 0xFFFF_AA00,
        "slay_drop" | "slay_glyph" => 0xFFFF_55FF,
        "slay_soon" | "slay_minipop" | "slay_goal" | "slay_bear" => 0xFFFF_FF55,
        "slay_cocoon" | "pop_visitor" | "pop_green" | "pop_crop" | "pop_pestready" => 0xFF55_FF55,
        "pop_rareguest" => 0xFFFF_55FF,
        "pop_pest" | "pop_wrong" | "pop_speed" | "pop_spores" => 0xFFFF_5555,
        "pop_spray" | "pop_trap" | "pop_phillip" | "pop_compost" | "pop_row" => 0xFFFF_AA00,
        "pop_sea_rare" | "pop_sea_other" | "pop_reindrake" => 0xFFFF_55FF,
        "pop_sea_cap" | "pop_sea_time" | "pop_nobait" | "pop_totem" | "pop_goldrod" => 0xFFFF_5555,
        "pop_trophy" | "pop_gold" | "pop_chest" | "pop_bait" | "pop_hotspot" => 0xFFFF_AA00,
        "pop_ticket" | "pop_cake" => 0xFF55_FF55,
        _ if key.starts_with("slay_") => 0xFFFF_5555,
        _ => return None,
    })
}
/// Every popup there may be, by the setting that turns it on, and the group it is listed in.
pub const NOTICES: [(&str, &str); 99] = [
    ("pop_auction", "hql.notif.events"), ("pop_jacob", "hql.notif.events"), ("pop_cult", "hql.notif.events"), ("pop_zoo", "hql.notif.events"), ("pop_spooky", "hql.notif.events"), ("pop_jerry", "hql.notif.events"),
    ("pop_year", "hql.notif.events"), ("pop_hoppity", "hql.notif.events"), ("pop_election", "hql.notif.events"), ("pop_mayor", "hql.notif.events"),
    ("pop_ticket", "hql.notif.events"), ("pop_reindrake", "hql.notif.events"), ("pop_cake", "hql.notif.events"), ("pop_chest", "hql.notif.events"),
    ("pop_workshop", "hql.notif.events"), ("pop_hidden", "hql.notif.events"), ("pop_hiddenready", "hql.notif.events"), ("pop_city", "hql.notif.events"), ("pop_stonk", "hql.notif.events"), ("pop_egg", "hql.notif.events"), ("pop_hopcall", "hql.notif.events"), ("pop_hopshop", "hql.notif.events"), ("pop_pig", "hql.notif.events"),
    ("pop_mines", "hql.notif.mining"), ("cold_alert", "hql.notif.mining"), ("pop_shaft", "hql.notif.mining"), ("pop_goblin", "hql.notif.mining"),
    ("tree_title", "hql.notif.foraging"), ("beacon_alert", "hql.notif.foraging"), ("hive_remind", "hql.notif.foraging"), ("pop_comb", "hql.notif.foraging"),
    ("lasso_alert", "hql.notif.hunt"), ("pop_sparkling", "hql.notif.hunt"), ("pop_goal", "hql.notif.hunt"),
    ("slay_spawn", "hql.notif.slayer"), ("slay_soon", "hql.notif.slayer"), ("slay_minipop", "hql.notif.slayer"), ("slay_cocoon", "hql.notif.slayer"), ("slay_wrong", "hql.notif.slayer"), ("slay_drop", "hql.notif.slayer"), ("slay_goal", "hql.notif.slayer"), ("slay_boom", "hql.notif.slayer"), ("slay_bear", "hql.notif.slayer"), ("slay_frenzy", "hql.notif.slayer"), ("slay_glyph", "hql.notif.slayer"), ("slay_firepit", "hql.notif.slayer"), ("slay_steak", "hql.notif.slayer"), ("slay_claws", "hql.notif.slayer"), ("slay_melon", "hql.notif.slayer"),
    ("pop_pest", "hql.notif.farming"), ("pop_pestready", "hql.notif.farming"), ("pop_spray", "hql.notif.farming"), ("pop_trap", "hql.notif.farming"), ("pop_phillip", "hql.notif.farming"), ("pop_visitor", "hql.notif.farming"), ("pop_rareguest", "hql.notif.farming"), ("pop_crop", "hql.notif.farming"), ("pop_compost", "hql.notif.farming"), ("pop_green", "hql.notif.farming"), ("pop_spores", "hql.notif.farming"), ("pop_speed", "hql.notif.farming"), ("pop_wrong", "hql.notif.farming"), ("pop_row", "hql.notif.farming"),
    ("pop_sea_rare", "hql.notif.fishing"), ("pop_sea_other", "hql.notif.fishing"), ("pop_sea_cap", "hql.notif.fishing"), ("pop_sea_time", "hql.notif.fishing"), ("pop_trophy", "hql.notif.fishing"), ("pop_gold", "hql.notif.fishing"), ("pop_goldrod", "hql.notif.fishing"), ("pop_totem", "hql.notif.fishing"), ("pop_nobait", "hql.notif.fishing"), ("pop_bait", "hql.notif.fishing"), ("pop_hotspot", "hql.notif.fishing"),
    ("pop_rifttime", "hql.notif.rift"), ("pop_riftlife", "hql.notif.rift"), ("pop_ubik", "hql.notif.rift"), ("pop_volt", "hql.notif.rift"), ("pop_shy", "hql.notif.rift"),
    ("pop_dragon", "hql.notif.combat"), ("pop_protector", "hql.notif.combat"), ("pop_zealot", "hql.notif.combat"), ("pop_brood", "hql.notif.combat"), ("pop_orb", "hql.notif.combat"), ("pop_arrows", "hql.notif.combat"), ("pop_miniboss", "hql.notif.combat"), ("isle_volcano", "hql.notif.combat"), ("pop_vanquisher", "hql.notif.combat"), ("pop_kuudra", "hql.notif.combat"), ("pop_danger", "hql.notif.combat"), ("pop_poison", "hql.notif.combat"), ("pop_trapper", "hql.notif.combat"),
    ("pop_stray", "hql.notif.factory"), ("pop_tower", "hql.notif.factory"), ("pop_choc", "hql.notif.factory"),
    ("pop_order", "hql.notif.market"), ("pop_badsell", "hql.notif.market"), ("pop_lowbin", "hql.notif.market"), ("pop_outbid", "hql.notif.market"),
];
/// How long each stays, in seconds, until the player says otherwise, and the most it may.
const STAY: u8 = 3;
const LONGEST: u8 = 30;
const STAYS: &str = "notifs.txt";
/// The items chosen for the events.
const CHOSEN: &str = "notif_icons.txt";
/// The events of the mines, as the chat names them.
const MINES: [(&str, &str); 6] = [
    ("GOBLIN RAID", "Goblin Raid"),
    ("RAFFLE", "Raffle"),
    ("MITHRIL GOURMAND", "Mithril Gourmand"),
    ("BETTER TOGETHER", "Better Together"),
    ("2X POWDER", "2x Powder"),
    ("GONE WITH THE WIND", "Gone with the Wind"),
];
/// The event a chat message says has started.
pub fn started(message: &str) -> Option<&'static str> {
    message.lines().find_map(|line| {
        let name = line.trim().strip_suffix("STARTED!")?.trim();
        MINES.iter().find(|e| e.0 == name).map(|e| e.1)
    })
}
/// The seconds until the next Dark Auction, five minutes before each hour.
pub fn auction(unix: u64) -> u64 {
    match (3300 + 3600 - unix % 3600) % 3600 {
        0 => 3600,
        left => left,
    }
}
pub fn clock(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

/// The number `text` starts with, and what follows.
/// How long what an ability took shows, in milliseconds.
const SPENT: u64 = 1500;
fn number(text: &str) -> Option<(f32, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != ',').unwrap_or(text.len());
    let value = text[..end].replace(',', "").parse().ok()?;
    Some((value, &text[end..]))
}
/// What a part of the action bar tells of the player.
fn stat(part: &str, first: bool) -> Option<(Kind, [f32; 2])> {
    let text = plain(part);
    let (value, rest) = number(text.trim())?;
    // Its colour, of help where Hypixel uses signs of its own.
    let colour = part.split_once('§').and_then(|(_, after)| after.chars().next()).unwrap_or(' ');
    if let Some(most) = rest.strip_prefix('/') {
        let (most, rest) = number(most)?;
        let sign = rest.chars().next().filter(|c| !c.is_ascii())?;
        let kind = match sign {
            '❤' => Health,
            '✎' => Mana,
            '♨' => Vitality,
            _ if rest.contains("Mana") || matches!(colour, 'b' | '3') => Mana,
            _ if first || matches!(colour, 'c' | '6') => Health,
            _ if colour == '4' => Vitality,
            _ => return None,
        };
        return Some((kind, [value, most]));
    }
    let sign = rest.chars().next()?;
    let whole = sign == '❈' || rest.ends_with("Defense") || (colour == 'a' && !sign.is_ascii() && rest.chars().count() == 1);
    // It has no most: this is the part of the damage it stops.
    whole.then_some((Defense, [value, value + 100.0]))
}

/// The mana an ability took, as the bar tells it: "-250 Mana (Wither Impact)".
fn taken(part: &str) -> Option<f32> {
    let text = plain(part);
    let (cost, rest) = number(text.trim().strip_prefix('-')?)?;
    rest.starts_with(" Mana (").then_some(cost)
}

/// Whether a block of the mines is of use in `area`.
fn digs(kind: Kind, area: &str) -> bool {
    let hollows = area == crate::hollows::AREA;
    let dwarven = area == "Dwarven Mines" || area.contains("Glacite") && !area.contains("Mineshaft");
    let shaft = area.contains("Mineshaft");
    let (isle, wild) = (area == crate::isles::GALATEA || area == crate::isles::TORRHUS, crate::hunt::safari(area));
    match kind {
        Sea(4 | 5) => area == crate::waters::CRIMSON,
        Sea(7 | 8) => area == "Backwater Bayou",
        Sea(_) => ["Backwater Bayou", "Lotus Atoll", crate::waters::CRIMSON].contains(&area),
        Fest(0) => area == "Private Island",
        Fest(2) => crate::feasts::mines(area),
        Fest(3..=5) => area == crate::feasts::WORKSHOP,
        Fest(6) => area == "Garden",
        Fest(10) => area == crate::feasts::WORKSHOP,
        Fest(7..=15) => area == "Hub",
        Fest(_) => true,
        Zone(n) => crate::zones::belongs(n, area),
        Farm(0..=5) => area == "Garden" || area == crate::garden::FARMS,
        Farm(_) => area == "Garden",
        Slay(5) => area == "Crimson Isle",
        Slay(_) => ["Hub", "Spider's Den", "The Park", "The End", "Crimson Isle", "The Rift"].contains(&area),
        Woods(0 | 2..=4) => isle,
        Woods(1) => isle || area == "The Park",
        Woods(5..=7) => isle || wild,
        Woods(_) => wild,
        Hollows | Mines(0..=2) => hollows,
        Mines(3) => hollows || dwarven,
        Mines(4 | 6 | 7) => dwarven || shaft,
        Mines(5 | 12..=14) => dwarven,
        // Sky Mall, the gemstones, Flowstate and the fuel go wherever one mines.
        _ => hollows || dwarven || shaft,
    }
}
#[derive(Default)]
struct Editor {
    /// Those hidden or brought back since it opened: they stay until it closes.
    turned: BTreeSet<usize>,
    /// The block that follows the pointer, and where it was taken.
    held: Option<(usize, [f32; 2])>,
}

pub struct Hud {
    spots: [Spot; COUNT],
    read: bool,
    editor: Option<Editor>,
    /// Frames drawn since when, and the last count of them a second.
    frames: (u64, u32),
    last: u64,
    fps: Option<u32>,
    /// The world's age as the server told it, once a second.
    ages: VecDeque<(u64, i64)>,
    pub ping: Option<u32>,
    /// The last few round trips.
    trips: VecDeque<u32>,
    pub time: String,
    pub soulflow: Option<String>,
    health: Stat,
    mana: Stat,
    /// What the last ability took, and since when it has shown.
    spent: Option<(f32, Option<u64>)>,
    /// The ability the last line of the bar told of.
    cast: String,
    defense: Stat,
    vitality: Stat,
    pub speed: Option<f32>,
    /// The level, and how far the next is.
    pub xp: Option<(i32, f32)>,
    notices: VecDeque<Notice>,
    /// The hour whose auction was announced, and until when the starts of events were looked for.
    told: u64,
    seen: u64,
    /// What the player had when last looked at, what changed since, and until when a change is
    /// only another world's inventory coming.
    bag: BTreeMap<String, i64>,
    moved: Vec<Moved>,
    settles: u64,
    /// The pictures of the events, once made.
    icons: BTreeMap<&'static str, Option<ItemStack>>,
    /// The items the player chose for the events, by the event's name.
    chosen: BTreeMap<&'static str, String>,
    /// How long each popup stays, in seconds.
    stays: [u8; NOTICES.len()],
    /// Whether a popup came that has not been heard yet.
    pub rings: bool,
    pub board: Board,
    pub pet: Option<Card>,
    /// Which lines a sample of the pet has.
    pub pet_shows: [bool; 4],
    /// The groups of popups that are off as a whole.
    pub quiet: Vec<&'static str>,
    /// Whether the world shows through the popups, which then have no edge.
    pub clear: bool,
    pub bait: Option<Card>,
    /// The inventory without the hotbar.
    pub rows: Vec<Option<ItemStack>>,
    /// The lines of Diana's three blocks, empty when she isn't hunted for.
    pub diana: [Vec<String>; 3],
    /// Those of the mines, and what the map shows while in the Crystal Hollows.
    pub mining: [Vec<String>; crate::digs::TEXTS],
    pub hollows: Option<crate::hollows::View>,
    /// Those of the forests and the hunt.
    pub woods: [Vec<String>; crate::woods::TEXTS],
    /// Those of the slayers.
    pub slay: [Vec<String>; crate::slayers::TEXTS],
    /// Those of the farming.
    pub farm: [Vec<String>; crate::garden::TEXTS],
    pub sea: [Vec<String>; crate::waters::TEXTS],
    pub fest: [Vec<String>; crate::feasts::TEXTS],
    pub zone: [Vec<String>; crate::zones::TEXTS],
    /// Whether a tracker shows all there ever was, as its buttons chose, and what its switch said then.
    spans: [Option<(bool, bool)>; TRACKERS.len()],
}
impl Default for Hud {
    fn default() -> Self {
        Self {
            spots: home(), read: false, editor: None, frames: (0, 0), last: 0, fps: None, ages: VecDeque::new(), ping: None, trips: VecDeque::new(),
            time: String::new(), soulflow: None, health: None, mana: None, spent: None, cast: String::new(), defense: None, vitality: None, speed: None, xp: None,
            notices: VecDeque::new(), told: 0, seen: 0, bag: BTreeMap::new(), moved: Vec::new(), settles: 0, rings: false, board: Board::default(),
            pet: None, pet_shows: [true, true, false, false], clear: false, quiet: Vec::new(), bait: None, rows: Vec::new(), diana: Default::default(), mining: Default::default(), hollows: None, woods: Default::default(), slay: Default::default(), farm: Default::default(), sea: Default::default(), fest: Default::default(), zone: Default::default(), spans: Default::default(), stays: [STAY; NOTICES.len()], icons: BTreeMap::new(), chosen: BTreeMap::new(),
        }
    }
}

impl Hud {
    pub fn editing(&self) -> bool {
        self.editor.is_some()
    }
    pub fn edit(&mut self) {
        self.editor = Some(Editor::default());
    }
    /// Whether the editor shows block `n`: one that is on and has something to tell in `area`.
    fn offers(&self, n: usize, area: &str) -> bool {
        let kind = KINDS[n].0;
        let (here, now) = match kind {
            Hollows => (digs(kind, area), self.hollows.is_some()),
            Mines(n) => (digs(kind, area), !self.mining[n].is_empty()),
            Woods(n) => (digs(kind, area), !self.woods[n].is_empty()),
            Slay(n) => (digs(kind, area), !self.slay[n].is_empty()),
            Farm(n) => (digs(kind, area), !self.farm[n].is_empty()),
            Sea(n) => (digs(kind, area), !self.sea[n].is_empty()),
            Fest(n) => (digs(kind, area), !self.fest[n].is_empty()),
            Zone(n) => (digs(kind, area), !self.zone[n].is_empty()),
            Profit | Mobs | Since => (false, self.diana.iter().any(|lines| !lines.is_empty())),
            _ => (true, true),
        };
        (here || now) && (self.spots[n].on || self.editor.as_ref().is_some_and(|e| e.turned.contains(&n)))
    }
    pub fn leave(&mut self) {
        self.board.release();
        self.editor = None;
    }
    pub fn load(&mut self, world: &dyn World) {
        if std::mem::replace(&mut self.read, true) {
            return;
        }
        self.board.load(world);
        for (key, seconds) in world.load(STAYS).iter().flat_map(|text| text.lines()).filter_map(|l| l.split_once(' ')) {
            if let (Some(n), Ok(seconds)) = (NOTICES.iter().position(|k| k.0 == key), seconds.trim().parse::<u8>()) {
                self.stays[n] = seconds.clamp(1, LONGEST);
            }
        }
        for line in world.load(SPANS).iter().flat_map(|text| text.lines()) {
            if let [name, all, switch] = line.split(' ').collect::<Vec<_>>()[..]
                && let Some(n) = TRACKERS.iter().position(|t| self.name_of(t.0) == name)
            {
                self.spans[n] = Some((all == "1", switch == "1"));
            }
        }
        for (id, name) in world.load(CHOSEN).iter().flat_map(|text| text.lines()).filter_map(|l| l.split_once(' ')) {
            if let Some((name, _)) = ICONS.iter().find(|i| i.0 == name) {
                self.chosen.insert(name, id.to_owned());
            }
        }
        let Some(json) = world.load(FILE).and_then(|text| Json::parse(&text)) else { return };
        for (spot, (_, name, ..)) in self.spots.iter_mut().zip(KINDS) {
            let Some(kept) = json.get(name) else { continue };
            let field = |key: &str| kept.get(key).and_then(Json::number).filter(|n| n.is_finite());
            if let (Some(sx), Some(sy), Some(x), Some(y)) = (field("sx"), field("sy"), field("x"), field("y")) {
                spot.side = [sx, sy].map(|s| s.clamp(0.0, 2.0) as u8);
                spot.off = [x as f32, y as f32];
            }
            spot.on = kept.get("on").is_none_or(Json::is_true);
        }
        // Each popup has its own switch: the block of them all has none.
        self.spots[NOTICE].on = true;
    }
    fn save(&self, world: &dyn World) {
        let blocks: Vec<_> = self.spots.iter().zip(KINDS).map(|(s, (_, name, ..))| {
            format!("\"{name}\":{{\"sx\":{},\"sy\":{},\"x\":{},\"y\":{},\"on\":{}}}", s.side[0], s.side[1], s.off[0], s.off[1], s.on)
        }).collect();
        world.keep(FILE, &format!("{{{}}}", blocks.join(",")));
    }

    fn name_of(&self, kind: Kind) -> &'static str {
        KINDS.iter().find(|k| k.0 == kind).map_or("", |k| k.1)
    }
    /// Whether tracker `n` shows all there ever was: what its buttons chose, until its switch is turned.
    fn all(&self, n: usize, switch: bool) -> bool {
        self.spans[n].filter(|s| s.1 == switch).map_or(switch, |s| s.0)
    }
    /// The block of a haul. `open`: over a menu, where an empty session keeps its title, and so its buttons.
    pub fn haul(&self, hauls: &Hauls, kind: haul::Kind, switch: bool, open: bool, prices: &crate::price::Prices, data: &crate::data::Data, say: &dyn Fn(&str) -> String) -> Vec<String> {
        let total = TRACKERS.iter().position(|t| t.1 == Some(kind)).map_or(switch, |n| self.all(n, switch));
        let mut lines = hauls.lines(kind, total, prices, data, say);
        if lines.is_empty() && open && !total && !hauls.lines(kind, true, prices, data, say).is_empty() {
            lines.push(Hauls::title(kind, say));
        }
        haul::told(Some(kind), &mut lines);
        lines
    }
    /// A button under tracker `n`.
    pub fn track(&mut self, world: &dyn World, n: usize, what: Track) {
        let (kind, held, switch) = TRACKERS[n];
        match (what, kind) {
            (Track::Pause, _) => return haul::pause(held),
            (_, Profit) => return world.set(switch, if what == Track::All { "2" } else { "1" }),
            (_, Slay(_)) => return world.set(switch, if what == Track::All { "true" } else { "false" }),
            _ => self.spans[n] = Some((what == Track::All, world.is(switch))),
        }
        let line = |(tracker, span): (&(Kind, Option<haul::Kind>, &str), &Option<(bool, bool)>)| {
            span.map(|(all, switch)| format!("{} {} {}\n", self.name_of(tracker.0), u8::from(all), u8::from(switch)))
        };
        world.keep(SPANS, &TRACKERS.iter().zip(&self.spans).filter_map(line).collect::<String>());
    }
    /// The buttons under each tracker that shows, clear of the menu at `menu` and of `taken`.
    pub fn draw_trackers(&self, p: &mut Painter<'_, Action>, world: &dyn World, span: crate::mytho::Span, menu: Rect, taken: &[Rect]) {
        let (screen, mut taken) = (p.draw.size(), [&[menu], taken].concat());
        for (n, (kind, held, switch)) in TRACKERS.into_iter().enumerate() {
            let spot = self.spot(kind);
            let Some(size) = self.size(kind, &|text| p.draw.text_width(text), false).filter(|_| spot.on) else { continue };
            let all = match kind {
                Profit => span == crate::mytho::Span::Total,
                _ => self.all(n, world.is(switch)),
            };
            let now = if kind == Profit { span == crate::mytho::Span::Event } else { !all };
            let labels = [
                ("hql.track.all", all, Track::All),
                (if kind == Profit { "hql.track.mayor" } else { "hql.track.session" }, now, Track::Now),
                ("hql.track.pause", haul::paused(held), Track::Pause),
            ].map(|(key, lit, what)| (world.say(key), lit, what));
            let wides = labels.each_ref().map(|l| p.width(&l.0).ceil() + 8.0);
            let wide = wides.iter().sum::<f32>() + 4.0;
            let at = spot.at(size, screen);
            let left = at[0].min(screen[0] - wide - 2.0).max(2.0);
            // Under it, else over it, else beside the menu.
            let (under, over) = (at[1] + size[1] + 1.0, at[1] - 14.0);
            let tries = [(left, under), (left, over), (menu[0] - wide - 3.0, under), (menu[0] + menu[2] + 3.0, under), (menu[0] - wide - 3.0, over), (menu[0] + menu[2] + 3.0, over)];
            let clear = |&(x, y): &(f32, f32)| x >= 0.0 && y >= 0.0 && x + wide <= screen[0] && y + 13.0 <= screen[1] && !taken.iter().any(|t| paint::overlaps(*t, [x, y, wide, 13.0]));
            let Some((mut x, y)) = tries.into_iter().find(clear) else { continue };
            taken.push([x, y, wide, 13.0]);
            for ((label, lit, what), wide) in labels.into_iter().zip(wides) {
                p.button([x, y, wide, 13.0], &label, lit, Action::Track(n, what));
                x += wide + 2.0;
            }
        }
    }

    pub fn has(&self, n: usize) -> bool {
        self.spots[n].on
    }
    pub fn flip(&mut self, world: &dyn World, n: usize) {
        self.spots[n].on = !self.spots[n].on;
        self.save(world);
    }
    /// What the player has now, how many of each name.
    pub fn carry(&mut self, bag: BTreeMap<String, i64>, now: u64) {
        // Another world empties the inventory, then fills it.
        if bag.is_empty() || self.bag.is_empty() {
            self.settles = self.settles.max(now + if bag.is_empty() { SETTLES } else { 0 });
            self.bag = bag;
            return;
        }
        if bag == self.bag {
            return;
        }
        let old = std::mem::replace(&mut self.bag, bag);
        if now < self.settles {
            return;
        }
        let names: BTreeSet<_> = old.keys().chain(self.bag.keys()).collect();
        for name in names {
            let mut by = self.bag.get(name).unwrap_or(&0) - old.get(name).unwrap_or(&0);
            let against = |m: &&mut Moved| m.name == *name && m.by.signum() == -by.signum() && now.saturating_sub(m.at) < PASSES;
            if let Some(other) = self.moved.iter_mut().find(against) {
                let back = by.signum() * by.abs().min(other.by.abs());
                other.by += back;
                by -= back;
            }
            if by == 0 {
                continue;
            }
            // What comes and what leaves are two lines: one doesn't hide the other.
            match self.moved.iter_mut().find(|m| m.name == *name && m.by.signum() == by.signum()) {
                Some(moved) => (moved.by, moved.at) = (moved.by + by, now),
                None => self.moved.push(Moved { name: name.clone(), by, at: now }),
            }
        }
        self.moved.retain(|m| m.by != 0);
    }
    pub fn expire(&mut self, now: u64) {
        self.moved.retain(|m| now.saturating_sub(m.at) < FADES);
    }
    #[cfg(test)]
    pub fn moves(&self) -> Vec<String> {
        self.moved.iter().map(Moved::line).collect()
    }
    fn draw_items(&self, p: &mut Painter<'_, Action>, [x, y]: [f32; 2], [w, _]: [f32; 2], side: u8, sample: bool) {
        let sampled = ["§a+12 §9Enchanted Cobblestone", "§c-1 §6Terminator"].map(str::to_owned);
        let lines: Vec<_> = if sample { sampled.into() } else { self.moved.iter().rev().take(LINES).map(Moved::line).collect() };
        for (n, line) in lines.iter().enumerate() {
            let wide = paint::spans(line).iter().map(|s| p.width(&s.text)).sum::<f32>().min(w);
            p.rich(line, x + ((w - wide) * f32::from(side) / 2.0).floor(), y + n as f32 * 10.0, w);
        }
    }

    fn card(&self, kind: Kind, sample: bool) -> Option<(Option<&ItemStack>, Cow<'_, [String]>)> {
        let own = match kind {
            Pet => &self.pet,
            Bait => &self.bait,
            _ => return None,
        };
        if let Some(card) = own {
            return Some((card.stack.as_ref(), card.lines.as_slice().into()));
        }
        let lines: Vec<String> = match kind {
            Bait => vec!["§aFish Bait".into(), "§f1,234".into()],
            _ => {
                let [name, level, xp, item] = self.pet_shows;
                let first = format!("{}{}", if level { "§7[Lvl 187] " } else { "" }, if name { "§6Golden Dragon" } else { "" });
                let rest = [(xp, "§7XP : §b12,3%"), (item, "§5Minos Relic")].into_iter().filter(|l| l.0).map(|l| l.1.to_owned());
                std::iter::once(first.trim_end().to_owned()).filter(|l| !l.is_empty()).chain(rest).collect()
            }
        };
        sample.then(|| (None, lines.into()))
    }
    fn draw_card(&self, kind: Kind, draw: &mut dyn DrawContext, [x, y]: [f32; 2], w: f32, sample: bool) {
        let Some((stack, lines)) = self.card(kind, sample) else { return };
        let mut p = Painter { draw, mouse: [-1.0; 2], zones: &mut Vec::<(Rect, Action)>::new(), plain: false };
        let (at, size) = ([x, y + 2.0], 16.0);
        match stack {
            Some(stack) => {
                p.draw.item_stack(stack, at, size);
            }
            None => {
                let first: String = lines.first().map(|l| plain(l)).unwrap_or_default().chars().take(1).collect();
                p.centred(&first, [at[0], at[1], size, size], paint::SOFT);
            }
        }
        // With one line alone, beside the middle of the picture.
        let top = if lines.len() == 1 { y + 6.0 } else { y + 1.0 };
        for (n, line) in lines.iter().enumerate() {
            p.rich(line, x + 20.0, top + n as f32 * 10.0, w - 20.0);
        }
    }
    fn diana_lines(&self, kind: Kind, sample: bool) -> Option<Cow<'_, [String]>> {
        if let Mines(n) = kind {
            if !self.mining[n].is_empty() {
                return Some(self.mining[n].as_slice().into());
            }
            return sample.then(|| SAMPLES[n].iter().map(|l| (*l).to_owned()).collect());
        }
        if let Woods(n) = kind {
            if !self.woods[n].is_empty() {
                return Some(self.woods[n].as_slice().into());
            }
            return sample.then(|| WOODEN[n].iter().map(|l| (*l).to_owned()).collect());
        }
        if let Slay(n) = kind {
            if !self.slay[n].is_empty() {
                return Some(self.slay[n].as_slice().into());
            }
            return sample.then(|| SLAIN[n].iter().map(|l| (*l).to_owned()).collect());
        }
        let more: Option<(&[String], &[&str])> = match kind {
            Sea(n) => Some((&self.sea[n], FISHED[n])),
            Fest(n) => Some((&self.fest[n], FEASTED[n])),
            Zone(n) => Some((&self.zone[n], ZONED[n])),
            _ => None,
        };
        if let Some((lines, samples)) = more {
            if !lines.is_empty() {
                return Some(lines.into());
            }
            return sample.then(|| samples.iter().map(|l| (*l).to_owned()).collect());
        }
        if let Farm(n) = kind {
            if !self.farm[n].is_empty() {
                return Some(self.farm[n].as_slice().into());
            }
            return sample.then(|| FARMED[n].iter().map(|l| (*l).to_owned()).collect());
        }
        let n = [Profit, Mobs, Since].iter().position(|k| *k == kind)?;
        if !self.diana[n].is_empty() {
            return Some(self.diana[n].as_slice().into());
        }
        let lines: &[&str] = match kind {
            Profit => &["§6§lDiana Profit", "§72x §dChimera§7: §642,3M", "§7121x §9Griffin Feather§7: §615,8M", "§eBurrows§7: §b1,234 §7(§b210/h§7)", "§eProfit§7: §658,1M Coins §7(§69,8M/h§7)"],
            Mobs => &["§6§lDiana Mobs", "§dMinos Inquisitor§7: §f12 §7(1,4%)", "§aMinos Hunter§7: §f310 §7(36,1%)"],
            _ => &["§6§lDiana Since", "§eMobs §7since §eInq§7: §b34", "§eInqs §7since §eChimera§7: §b3"],
        };
        sample.then(|| lines.iter().map(|l| (*l).to_owned()).collect())
    }
    /// The map, or one as an example.
    fn map(&self, sample: bool) -> Option<Cow<'_, crate::hollows::View>> {
        let example = || crate::hollows::View { feet: [640.0, 100.0, 330.0], places: [(0, [300, 90, 300]), (1, [700, 90, 420]), (2, [330, 100, 720]), (8, [420, 100, 640])].map(|(n, at)| (n, at, crate::rooms::size(n))).into() };
        self.hollows.as_ref().map(Cow::Borrowed).or_else(|| sample.then(|| Cow::Owned(example())))
    }
    fn draw_rows(&self, draw: &mut dyn DrawContext, [x, y]: [f32; 2], [w, h]: [f32; 2]) {
        draw.fill([x, y, w, h], 0x6010_1014);
        for n in 0..=9 {
            draw.fill([x + n as f32 * CELL, y, 1.0, h], 0x50D0_D0D8);
        }
        // Beside the others: where two lines cross, neither is drawn twice.
        for (row, column) in (0..=3).flat_map(|row| (0..9).map(move |column| (row, column))) {
            draw.fill([x + column as f32 * CELL + 1.0, y + row as f32 * CELL, CELL - 1.0, 1.0], 0x50D0_D0D8);
        }
        for (n, stack) in self.rows.iter().take(27).enumerate() {
            if let Some(stack) = stack {
                draw.gui_draw_item_with(stack, [x + (n % 9) as f32 * CELL + 1.0, y + (n / 9) as f32 * CELL + 1.0], None);
            }
        }
    }

    fn spot(&self, kind: Kind) -> &Spot {
        &self.spots[KINDS.iter().position(|k| k.0 == kind).unwrap_or(0)]
    }
    /// Whether `kind` shows in the place of the game's own.
    pub fn replaces(&self, kind: Kind) -> bool {
        self.spot(kind).on && (kind != Health || self.health.is_some()) && (kind != Xp || self.xp.is_some())
    }

    /// A frame is drawn.
    pub fn frame(&mut self, now: u64) {
        if now.saturating_sub(self.last) > 1000 {
            self.frames = (now, 0);
        }
        self.last = now;
        self.frames.1 += 1;
        let past = now.saturating_sub(self.frames.0);
        if past >= 500 {
            self.fps = Some(((self.frames.1 - 1) as f32 * 1000.0 / past as f32).round() as u32);
            self.frames = (now, 1);
        }
    }
    /// The world's age: the game counts on by itself and the server puts it right every second,
    /// so over a while it goes as fast as the server.
    pub fn age(&mut self, now: u64, age: Option<i64>) {
        let Some(age) = age else { return self.ages.clear() };
        if let Some(&(at, before)) = self.ages.back() {
            if now.saturating_sub(at) < 1000 {
                return;
            }
            // Another world, or a long stop.
            if age < before - 40 || age > before + 100 || now - at > 5000 {
                self.ages.clear();
            }
        }
        self.ages.push_back((now, age));
        while self.ages.len() > 16 {
            self.ages.pop_front();
        }
    }
    /// The server answered after `trip` milliseconds: a mean of the last few keeps it steady.
    pub fn answered(&mut self, trip: u32) {
        self.trips.push_back(trip);
        if self.trips.len() > 3 {
            self.trips.pop_front();
        }
        self.ping = Some((self.trips.iter().sum::<u32>() / self.trips.len() as u32).max(1));
    }
    /// The server is silent, or another one.
    pub fn unanswered(&mut self) {
        self.trips.clear();
        self.ping = None;
    }
    pub fn tps(&self) -> Option<f32> {
        let (&(from, old), &(to, new)) = (self.ages.front()?, self.ages.back()?);
        (to - from >= 5000).then(|| ((new - old) as f32 * 1000.0 / (to - from) as f32).clamp(0.0, 20.0))
    }
    /// Reads the action bar; what is left of it once the bars that show are taken out.
    pub fn read_bar(&mut self, line: &str) -> String {
        let mut left = Vec::new();
        let (before, mut cast) = (self.mana, String::new());
        for (n, part) in line.split("  ").map(str::trim).filter(|p| !plain(p).trim().is_empty()).enumerate() {
            if taken(part).is_some() {
                cast = plain(part).trim().to_owned();
            }
            let Some((kind, value)) = stat(part, n == 0) else {
                left.push(part);
                continue;
            };
            match kind {
                Health => self.health = Some(value),
                Mana => self.mana = Some(value),
                Vitality => self.vitality = Some(value),
                _ => self.defense = Some(value),
            }
            if !self.spot(kind).on {
                left.push(part);
            }
        }
        // The line stays a while: it is another cast once it names another, or took mana again.
        let again = before.zip(self.mana).is_some_and(|(old, new)| new[0] < old[0]);
        if let Some(cost) = taken(&cast) && (cast != self.cast || again) {
            self.spent = Some((cost, None));
        }
        self.cast = cast;
        left.join("     ")
    }
    /// SkyBlock was left.
    pub fn forget(&mut self) {
        (self.health, self.mana, self.defense, self.vitality, self.soulflow) = (None, None, None, None, None);
        (self.spent, self.cast) = (None, String::new());
        (self.pet, self.bait) = (None, None);
        self.rows.clear();
        self.diana = Default::default();
        self.mining = Default::default();
        self.woods = Default::default();
        self.slay = Default::default();
        self.farm = Default::default();
        self.sea = Default::default();
        self.fest = Default::default();
        self.zone = Default::default();
        self.hollows = None;
    }

    /// How much of the player's health is left, of 1.
    pub fn life(&self) -> Option<f32> {
        self.health.filter(|h| h[1] > 0.0).map(|h| h[0] / h[1])
    }
    /// How many seconds popup `n` stays.
    pub fn stay(&self, n: usize) -> u8 {
        self.stays[n]
    }
    /// A second more or less for popup `which`.
    pub fn stretch(&mut self, world: &dyn World, which: usize, more: bool) {
        let seconds = &mut self.stays[which];
        *seconds = if more { *seconds + 1 } else { *seconds - 1 }.clamp(1, LONGEST);
        world.keep(STAYS, &NOTICES.iter().zip(self.stays).map(|(k, seconds)| format!("{} {seconds}", k.0)).collect::<Vec<_>>().join("\n"));
    }
    /// Shows the popup of the setting `key`.
    pub fn announce(&mut self, key: &str, title: String, line: String, now: u64) {
        if NOTICES.iter().any(|k| k.0 == key && self.quiet.contains(&k.1)) {
            return;
        }
        let stay = NOTICES.iter().position(|k| k.0 == key).map_or(STAY, |n| self.stays[n]);
        self.queue(title.clone(), title, line, colour(key), u64::from(stay), now);
    }
    /// Shows a popup the player asked for.
    pub fn remind(&mut self, title: String, line: String, now: u64) {
        self.queue(REMINDER.into(), title, line, None, REMINDS, now);
    }
    fn queue(&mut self, icon: String, title: String, line: String, alert: Option<u32>, stay: u64, now: u64) {
        // One after the other, in the same place: the events have theirs, the alerts another.
        let from = self.notices.iter().rfind(|n| n.alert.is_some() == alert.is_some()).map_or(now, |n| n.until.max(now));
        self.notices.push_back(Notice { title, line, icon, from, until: from + 1000 * stay, alert });
        self.rings = self.spot(if alert.is_some() { Alert } else { Popup }).on;
    }
    /// Makes the pictures of the events that show, and of the editor's example.
    pub fn picture(&mut self, world: &dyn World) {
        let shown = self.notices.iter().filter(|n| n.alert.is_none()).map(|n| n.icon.as_str());
        let needed: Vec<_> = ICONS.iter().map(|i| i.0).filter(|name| shown.clone().chain(self.editor.is_some().then_some(ICONS[0].0)).any(|t| t == *name)).collect();
        self.pictures(world, &needed);
    }
    /// Makes the pictures of all the events, for the settings.
    pub fn picture_all(&mut self, world: &dyn World) {
        self.pictures(world, &ICONS.map(|i| i.0));
    }
    fn pictures(&mut self, world: &dyn World, names: &[&'static str]) {
        for name in names {
            if !self.icons.contains_key(name) {
                let made = crate::buttons::icon_snbt(&crate::DATA, self.emblem(name)).and_then(|snbt| world.stack(&crate::ui::drawable(&snbt, |model| world.has_model(model))));
                self.icons.insert(name, made);
            }
        }
    }
    /// The item that stands for event `name`: the player's choice, or ours.
    pub fn emblem(&self, name: &str) -> &str {
        let own = self.chosen.get(name).map(String::as_str);
        own.or_else(|| ICONS.iter().find(|i| i.0 == name).map(|i| i.1)).unwrap_or_default()
    }
    pub fn icon(&self, name: &str) -> Option<&ItemStack> {
        self.icons.get(name)?.as_ref()
    }
    /// The item `id` stands for event `name` from now on; ours again for `None`.
    pub fn choose(&mut self, world: &dyn World, name: &str, id: Option<String>) {
        let Some((name, _)) = ICONS.iter().find(|i| i.0 == name) else { return };
        self.icons.remove(name);
        match id {
            Some(id) => self.chosen.insert(name, id),
            None => self.chosen.remove(name),
        };
        world.keep(CHOSEN, &self.chosen.iter().map(|(name, id)| format!("{id} {name}")).collect::<Vec<_>>().join("\n"));
    }
    /// Announces the Dark Auction once, from five minutes before, and the other events as they
    /// start: those that are `wanted`, by the name of their setting.
    pub fn watch(&mut self, unix: u64, now: u64, wanted: &dyn Fn(&str) -> bool, say: &dyn Fn(&str) -> String) {
        let (left, hour) = (auction(unix), unix / 3600);
        if left <= 300 && self.told != hour && wanted(EVENTS[AUCTION].key) {
            self.told = hour;
            self.announce(EVENTS[AUCTION].key, EVENTS[AUCTION].name.into(), say("hql.hud.auction").replace("{}", &clock(left)), now);
        }
        // What started while the player was away is no news.
        let before = std::mem::replace(&mut self.seen, unix);
        if unix.saturating_sub(before) > 60 {
            return;
        }
        for (n, event) in EVENTS.iter().enumerate() {
            if n != AUCTION && event.starts(before, unix) && wanted(event.key) {
                self.announce(event.key, event.name.into(), say("hql.hud.event"), now);
            }
        }
    }

    /// What block `kind` says: its label, its value.
    fn words(&self, kind: Kind, sample: bool) -> Option<(&'static str, String)> {
        let or = |value: Option<String>, other: &str| value.or_else(|| sample.then(|| other.to_owned()));
        Some(match kind {
            Fps => ("FPS", or(self.fps.map(|n| n.to_string()), "144")?),
            // Not measured yet.
            Ping => ("MS", or(self.ping.filter(|&n| n > 0).map(|n| n.to_string()), "50")?),
            Tps => ("TPS", or(self.tps().map(|n| format!("{n:.1}").replace('.', ",")), "20,0")?),
            Time => ("", or(Some(self.time.clone()).filter(|t| !t.is_empty()), "12:34")?),
            Soulflow => ("Soulflow", or(self.soulflow.clone(), "1,234")?),
            _ => return None,
        })
    }
    /// How a bar looks: its value, how full it is and how much of that is over the most.
    fn bar(&self, kind: Kind, sample: bool) -> Option<(String, f32, f32)> {
        let of = |stat: Stat, other: [f32; 2]| {
            let [value, most] = stat.or(sample.then_some(other))?;
            let over = if value > most { (value - most) / value } else { 0.0 };
            Some((format!("{value:.0}"), if most > 0.0 { (value / most).min(1.0) } else { 0.0 }, over))
        };
        match kind {
            Xp => {
                let (level, part) = self.xp.or(sample.then_some((137, 0.2)))?;
                Some((level.to_string(), part.clamp(0.0, 1.0), 0.0))
            }
            Health => of(self.health, [4766.0, 4766.0]),
            Mana => of(self.mana, [1351.0, 1351.0]),
            Defense => of(self.defense, [436.0, 536.0]),
            Vitality => of(self.vitality, [117.0, 117.0]),
            // The most walking speed most sets reach.
            Speed => of(self.speed.map(|s| [s.min(400.0), 400.0]), [372.0, 400.0]).map(|(text, full, _)| (self.speed.map_or(text, |s| format!("{s:.0}")), full, 0.0)),
            _ => None,
        }
    }
    fn size(&self, kind: Kind, wide: &dyn Fn(&str) -> f32, sample: bool) -> Option<[f32; 2]> {
        if let Some((label, value)) = self.words(kind, sample) {
            let gap = if label.is_empty() { 0.0 } else { wide(" ") };
            return Some([wide(label) + gap + wide(&value), 9.0]);
        }
        match kind {
            Popup => Some([196.0, 28.0]),
            Alert => Some([200.0, 40.0]),
            Items => Some([160.0, if sample { 20.0 } else { 10.0 * self.moved.len().min(LINES) as f32 }]),
            Xp => Some([182.0, 9.0]),
            Health | Mana => Some([89.0, 9.0]),
            Defense | Vitality | Speed => Some([50.0, 9.0]),
            Pet => {
                let (_, lines) = self.card(kind, sample)?;
                let widest = lines.iter().map(|l| long(l, wide)).fold(-1.0, f32::max);
                Some([widest.ceil() + 21.0, (lines.len() as f32 * 10.0 + 1.0).max(20.0)])
            }
            // As wide whatever its name: it stays beside the hotbar.
            Bait => self.card(kind, sample).map(|_| [110.0, 20.0]),
            Inventory => Some([9.0 * CELL + 1.0, 3.0 * CELL + 1.0]),
            Hollows => self.map(sample).map(|_| [crate::hollows::MAP; 2]),
            Profit | Mobs | Since | Mines(_) | Woods(_) | Slay(_) | Farm(_) | Sea(_) | Fest(_) | Zone(_) => {
                let lines = self.diana_lines(kind, sample)?;
                let widest = lines.iter().map(|l| long(l, wide)).fold(0.0, f32::max);
                // Bold letters are a pixel wider each.
                Some([widest.ceil() + 14.0, lines.len() as f32 * 10.0])
            }
            Scoreboard => Some(self.board.size(&self.board_lines(sample), wide)).filter(|s| s[0] > 0.0),
            _ => None,
        }
    }
    fn draw_one(&self, kind: Kind, draw: &mut dyn DrawContext, [x, y]: [f32; 2], size: [f32; 2], sample: bool) {
        match kind {
            Pet | Bait => return self.draw_card(kind, draw, [x, y], size[0], sample),
            Inventory => return self.draw_rows(draw, [x, y], size),
            Hollows => {
                if let Some(view) = self.map(sample) {
                    crate::hollows::draw_map(draw, &view, [x, y]);
                }
                return;
            }
            Profit | Mobs | Since | Mines(_) | Woods(_) | Slay(_) | Farm(_) | Sea(_) | Fest(_) | Zone(_) => {
                let mut p = Painter { draw, mouse: [-1.0; 2], zones: &mut Vec::<(Rect, Action)>::new(), plain: false };
                for (n, line) in self.diana_lines(kind, sample).iter().flat_map(|l| l.iter()).enumerate() {
                    p.rich(line, x, y + n as f32 * 10.0, size[0] + 20.0);
                }
                return;
            }
            _ => {}
        }
        if let Some((label, value)) = self.words(kind, sample) {
            let after = draw.text_width(&value) + draw.text_width(" ");
            draw.text(label, [x + after, y], paint::ink(paint::ORANGE), true);
            draw.text(&value, [x, y], paint::WHITE, true);
        } else if let Some((text, full, over)) = self.bar(kind, sample) {
            draw_bar(draw, kind, [x, y], size[0], &text, full, over);
        }
    }
    pub fn draw_popup(&self, draw: &mut dyn DrawContext, [x, y]: [f32; 2], [w, h]: [f32; 2], icon: &str, title: &str, line: &str) {
        let mut none = Vec::<(Rect, Action)>::new();
        let mut p = Painter { draw, mouse: [-1.0; 2], zones: &mut none, plain: false };
        if self.clear {
            p.draw.fill([x, y, w, h], 0x5000_0000);
        } else {
            p.framed([x, y, w, h], paint::ORANGE, paint::WINDOW);
        }
        let (picture, icon) = (self.icons.get(icon), [x + 6.0, y + 6.0]);
        match picture.and_then(Option::as_ref) {
            Some(stack) => {
                p.draw.item_stack(stack, icon, 16.0);
            }
            None => {
                let first: String = title.chars().take(1).collect();
                p.centred(&first, [icon[0], icon[1], 16.0, 16.0], paint::SOFT);
            }
        }
        let (left, room) = (x + 25.0, w - 30.0);
        let (title, line) = (p.fit(title, room), p.fit(line, room));
        p.centred(&title, [left, y + 3.0, room, 11.0], paint::ORANGE);
        p.centred(&line, [left, y + 14.0, room, 11.0], paint::WHITE);
    }
    /// An alert, around the middle of its block: as large as the screen has room for.
    fn draw_alert(draw: &mut dyn DrawContext, [x, y]: [f32; 2], w: f32, [aside, down]: [f32; 2], title: &str, line: &str, colour: u32) {
        let (middle, screen) = (x + w / 2.0, draw.size()[0]);
        let room = 2.0 * middle.min(screen - middle) - 4.0;
        let mut top = y + down;
        for (text, most, colour) in [(title, 3.0, colour), (line, 1.5, paint::WHITE)] {
            let wide = draw.text_width(text);
            if wide > 0.0 {
                let scale = (room / wide).min(most);
                draw.text_scaled(text, [middle + aside - wide * scale / 2.0, top], colour, true, scale);
            }
            top += 28.0;
        }
    }

    fn board_lines(&self, sample: bool) -> std::borrow::Cow<'_, [crate::board::Line]> {
        if self.board.lines.is_empty() && sample { Board::sample().into() } else { self.board.lines.as_slice().into() }
    }
    /// The scoreboard, where the game would draw its own: the player list goes over it.
    pub fn draw_board(&self, draw: &mut dyn DrawContext) {
        let spot = self.spot(Scoreboard);
        if let Some(size) = self.size(Scoreboard, &|text| draw.text_width(text), false).filter(|_| spot.on) {
            let at = spot.at(size, draw.size());
            self.board.draw(&self.board.lines, draw, at, size);
        }
    }

    /// Over the world. `texts`: nothing else is written there; `skyblock`: the bars have a sense.
    pub fn draw(&mut self, draw: &mut dyn DrawContext, now: u64, texts: bool, skyblock: bool) {
        self.notices.retain(|n| n.until > now);
        self.expire(now);
        if let Some((_, since)) = &mut self.spent && now.saturating_sub(*since.get_or_insert(now)) >= SPENT {
            self.spent = None;
        }
        let screen = draw.size();
        for (spot, (kind, ..)) in self.spots.iter().zip(KINDS) {
            let shows = match kind {
                Fps | Ping | Tps | Time => texts,
                Soulflow => texts && skyblock,
                Scoreboard => false,
                Popup => skyblock || self.notices.iter().any(|n| n.icon == REMINDER),
                _ => skyblock,
            };
            let Some(size) = self.size(kind, &|text| draw.text_width(text), false).filter(|_| shows && spot.on) else { continue };
            let at = spot.at(size, screen);
            let first = self.notices.iter().find(|n| n.alert.is_some() == (kind == Alert));
            // It comes from the nearest edge of the screen, and goes back there.
            let slide = first.map_or([0.0; 2], |n| out(at, size, screen).map(|way| (way * n.away(now)).round()));
            match (kind, first) {
                (Popup, Some(notice)) => self.draw_popup(draw, [at[0] + slide[0], at[1] + slide[1]], size, &notice.icon, &notice.title, &notice.line),
                (Alert, Some(notice)) => Self::draw_alert(draw, at, size[0], slide, &notice.title, &notice.line, notice.alert.unwrap_or(paint::WHITE)),
                (Popup | Alert, None) => {}
                (Items, _) => {
                    let mut p = Painter { draw: &mut *draw, mouse: [-1.0; 2], zones: &mut Vec::new(), plain: false };
                    self.draw_items(&mut p, at, size, spot.side[0], false);
                }
                _ => self.draw_one(kind, draw, at, size, false),
            }
            if kind == Mana {
                self.draw_spent(draw, at, size, now);
            }
        }
    }

    /// "-250" over the mana bar, rising and fading.
    fn draw_spent(&self, draw: &mut dyn DrawContext, [x, y]: [f32; 2], [w, h]: [f32; 2], now: u64) {
        let Some((cost, Some(since))) = self.spent else { return };
        let age = now.saturating_sub(since);
        let text = format!("-{cost:.0}");
        let part = age as f32 / SPENT as f32;
        let alpha = (255.0 * (2.0 - 2.0 * part).min(1.0)).max(32.0) as u32;
        let rise = (part * 6.0).round();
        let top = if y >= 16.0 { y - 9.0 - rise } else { y + h + 1.0 + rise };
        draw.text(&text, [(x + w - draw.text_width(&text)).floor(), top], alpha << 24 | 0x00FF_5555, true);
    }

    pub fn draw_editor(&mut self, p: &mut Painter<'_, Action>, world: &dyn World) {
        self.load(world);
        self.picture(world);
        let screen = p.draw.size();
        let [w, h] = screen;
        let lines: Vec<_> = ["hql.hud.help1", "hql.hud.help2", "hql.hud.help3"].iter().flat_map(|key| p.wrap(&world.say(key), 184.0)).collect();
        let tall = 46.0 + lines.len() as f32 * 10.0;
        let window = [((w - 200.0) / 2.0).floor(), ((h - tall) / 2.0).floor(), 200.0, tall];
        let [x, y, wide, _] = window;
        p.framed(window, paint::EDGE, paint::WINDOW);
        p.zone(window, Action::Hud(Move::Panel));
        p.text("HUD", x + 8.0, y + 8.0, paint::PEACH);
        p.button([x + wide - 20.0, y + 5.0, 14.0, 14.0], "x", false, Action::Hud(Move::Shut));
        for (n, line) in lines.iter().enumerate() {
            p.text(line, x + 8.0, y + 22.0 + n as f32 * 10.0, paint::SOFT);
        }
        p.button([x + 8.0, y + tall - 21.0, wide - 16.0, 15.0], &world.say("hql.hud.reset"), false, Action::Hud(Move::Reset));

        let area = world.area();
        let mut over = None;
        for (n, (kind, name, ..)) in KINDS.into_iter().enumerate() {
            if !self.offers(n, &area) {
                continue;
            }
            let Some(size) = self.size(kind, &|text| p.width(text), true) else { continue };
            if let Some((_, grip)) = self.editor.as_ref().and_then(|e| e.held).filter(|held| held.0 == n) {
                self.spots[n].put([p.mouse[0] - grip[0], p.mouse[1] - grip[1]], size, screen);
            }
            let (spot, at) = (self.spots[n], self.spots[n].at(size, screen));
            let rect = [at[0] - 1.0, at[1] - 1.0, size[0] + 2.0, size[1] + 2.0];
            let edge = if inside(rect, p.mouse) { paint::ORANGE } else { 0x80FF_FFFF };
            // Its edge alone: what is in it must be seen as it will be.
            p.fill(rect, if spot.on { 0x40FF_FFFF } else { 0x60FF_4030 });
            for side in [[rect[0], rect[1], rect[2], 1.0], [rect[0], rect[1] + rect[3] - 1.0, rect[2], 1.0], [rect[0], rect[1], 1.0, rect[3]], [rect[0] + rect[2] - 1.0, rect[1], 1.0, rect[3]]] {
                p.fill(side, edge);
            }
            match kind {
                Popup => self.draw_popup(p.draw, at, size, "Dark Auction", "Dark Auction", &world.say("hql.hud.auction").replace("{}", "05:00")),
                Alert => Self::draw_alert(p.draw, at, size[0], [0.0; 2], "REEL !", &world.say("hql.lasso.now"), 0xFFFF_5555),
                Items => self.draw_items(p, at, size, spot.side[0], true),
                Scoreboard => self.board.draw(&self.board_lines(true), p.draw, at, size),
                _ => self.draw_one(kind, p.draw, at, size, true),
            }
            if !spot.on {
                p.fill(rect, 0xA020_1008);
            }
            p.zone(rect, Action::Hud(Move::Pick(n)));
            if inside(rect, p.mouse) {
                over = Some((name, rect));
            }
        }
        if let Some((name, rect)) = over {
            let label = world.say(&format!("hql.hud.{name}"));
            let room = p.width(&label) + 8.0;
            let top = if rect[1] >= 15.0 { rect[1] - 14.0 } else { rect[1] + rect[3] + 2.0 };
            let left = rect[0].min(w - room).max(0.0);
            p.framed([left, top, room, 13.0], paint::EDGE, paint::WINDOW);
            p.centred(&label, [left, top, room, 13.0], paint::WHITE);
        }
    }
    pub fn press(&mut self, world: &dyn World, what: Option<Move>, screen: [f32; 2], mouse: [f32; 2], right: bool) {
        match what {
            Some(Move::Pick(NOTICE)) if right => {}
            Some(Move::Pick(n)) if right => {
                self.spots[n].on = !self.spots[n].on;
                self.save(world);
                if let Some(e) = self.editor.as_mut() {
                    e.turned.insert(n);
                }
            }
            Some(Move::Pick(n)) => {
                let size = self.size(KINDS[n].0, &|text| world.width(&paint::styled(text)), true).unwrap_or_default();
                let at = self.spots[n].at(size, screen);
                if let Some(e) = self.editor.as_mut() {
                    e.held = Some((n, [mouse[0] - at[0], mouse[1] - at[1]]));
                }
            }
            Some(Move::Reset) => {
                self.spots = home();
                self.save(world);
            }
            Some(Move::Shut) => self.leave(),
            Some(Move::Panel | Move::Flip(_)) | None => {}
        }
    }
    /// The button went up.
    pub fn release(&mut self, world: &dyn World) {
        self.board.release();
        if self.editor.as_mut().is_some_and(|e| e.held.take().is_some()) {
            self.save(world);
        }
    }
}

/// The signs left of the bars: `#` the colour, `+` lighter, `-` darker.
fn sign(kind: Kind) -> ([&'static str; 9], u32) {
    match kind {
        Xp => (["..-----..", ".-+++++-.", "-++---++-", "-+-###-+-", "-+-#+#-+-", "-+-###-+-", "-++---++-", ".-+++++-.", "..-----.."], 0xFF9A_D94A),
        Health => ([".........", ".--...--.", "-++-.-##-", "-+#####-.", "-######-.", ".-####-..", "..-##-...", "...--....", "........."], 0xFFFF_2A2A),
        Vitality => ([".........", ".--...--.", "-##-.-##-", "-##-#-#-.", "-#-##-#-.", ".-#-##-..", "..-##-...", "...--....", "........."], 0xFF9A_1C1C),
        Mana => (["....-....", "...-+-...", "..-++#-..", ".-++###-.", ".-+####-.", ".-+####-.", "..-###-..", "...-#-...", "....-...."], 0xFF3F_D8F0),
        Defense => ([".........", "---...---", "-+#---##-", "-+#####--", ".-+###-..", ".-+###-..", ".-+###-..", ".-----...", "........."], 0xFFB8_BCC6),
        _ => (["....-....", "...-+-...", "..-+++-..", ".-+++++-.", "-+++++++-", ".-+++++-.", "..-+++-..", "...-+-...", "....-...."], 0xFFE8_E8F0),
    }
}
/// `colour` made lighter or darker by `by` out of 255.
fn shade(colour: u32, by: i32) -> u32 {
    let part = |at: u32| (((colour >> at & 0xFF) as i32 + by).clamp(0, 255) as u32) << at;
    colour & 0xFF00_0000 | part(16) | part(8) | part(0)
}
fn draw_bar(draw: &mut dyn DrawContext, kind: Kind, [x, y]: [f32; 2], w: f32, text: &str, full: f32, over: f32) {
    let (rows, colour) = sign(kind);
    for (n, row) in rows.iter().enumerate() {
        let (mut from, bytes) = (0, row.as_bytes());
        while from < bytes.len() {
            let long = bytes[from..].iter().take_while(|&&b| b == bytes[from]).count();
            let ink = match bytes[from] {
                b'#' => Some(colour),
                b'+' => Some(shade(colour, 50)),
                b'-' => Some(0xFF14_1014),
                _ => None,
            };
            if let Some(ink) = ink {
                draw.fill([x + from as f32, y + n as f32, long as f32, 1.0], ink);
            }
            from += long;
        }
    }
    let (fill, ink) = match kind {
        Xp => (0xFF4C_C850, 0xFF8C_FF3C),
        Health => (0xFFF0_1414, 0xFFFF_5555),
        Mana => (0xFF9A_12D8, 0xFF62_F2FF),
        Vitality => (0xFFA0_1E1E, 0xFFD8_4848),
        _ => (0xFFD0_D4DC, 0xFFD8_DCE4),
    };
    let ([left, top], long) = ([x + 11.0, y + 2.0], w - 11.0);
    draw.fill([left + 1.0, top, long - 2.0, 5.0], 0xFF10_1010);
    draw.fill([left, top + 1.0, long, 3.0], 0xFF10_1010);
    draw.fill([left + 1.0, top + 1.0, long - 2.0, 3.0], 0xFF30_3030);
    let done = ((long - 2.0) * full).round();
    if done > 0.0 {
        draw.fill([left + 1.0, top + 1.0, done, 3.0], fill);
        draw.fill([left + 1.0, top + 1.0, done, 1.0], shade(fill, 45));
        let extra = (done * over).round();
        if extra > 0.0 {
            draw.fill([left + 1.0, top + 1.0, extra, 3.0], 0xFFE8_B818);
        }
    }
    let at = [(left + (long - draw.text_width(text)) / 2.0).floor(), y];
    for [dx, dy] in [[-1.0, 0.0], [1.0, 0.0], [0.0, -1.0], [0.0, 1.0]] {
        draw.text(text, [at[0] + dx, (at[1] + dy).max(0.0)], 0xFF00_0000, false);
    }
    draw.text(text, at, ink, false);
}

/// The time the computer shows, "14:05".
pub fn local_time() -> String {
    let [hour, minute] = wall();
    format!("{hour:02}:{minute:02}")
}
#[cfg(windows)]
fn wall() -> [u16; 2] {
    // Windows' SYSTEMTIME: year, month, day of the week, day, hour, minute, second, millisecond.
    unsafe extern "system" {
        safe fn GetLocalTime(out: &mut [u16; 8]);
    }
    let mut now = [0; 8];
    GetLocalTime(&mut now);
    [now[4], now[5]]
}
#[cfg(not(windows))]
fn wall() -> [u16; 2] {
    let now = unix() % 86_400;
    [(now / 3600) as u16, (now / 60 % 60) as u16]
}
pub fn unix() -> u64 {
    crate::clock::unix_secs()
}
