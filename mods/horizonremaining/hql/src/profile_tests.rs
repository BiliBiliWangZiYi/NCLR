use super::*;
use crate::json::Json;
use crate::profile::{ANSWER, ASK, Pv, TABS};
use crate::{opens, places, whom};

const TWO: &str = r#""name":"Someone","profiles":[
{"name":"Kiwi","mode":"ironman","selected":false,"bank":null,"member":{},"items":{}},
{"name":"Lemon","mode":"","selected":true,"bank":1190000000,"coop":[{"name":"Mate_One","experience":12345},{"name":null,"experience":0},{"name":"Sixteen_Letters_","experience":45012}],"member":{
"currencies":{"coin_purse":101520.7,"motes_purse":1234,"essence":{"WITHER":{"current":46},"DRAGON":{"current":1591}}},
"leveling":{"experience":44951},"fairy_soul":{"total_collected":289},"profile":{"first_join":1562544000000,"bank_account":1460000000,"cookie_buff_active":false},
"player_data":{"experience":{"SKILL_COMBAT":111672425,"SKILL_FARMING":111672425,"SKILL_FISHING":55172425,"SKILL_MINING":111672425,"SKILL_FORAGING":85472425,"SKILL_ENCHANTING":111672425,"SKILL_ALCHEMY":55172425,"SKILL_CARPENTRY":51172425,"SKILL_TAMING":111672425,"SKILL_HUNTING":9322425,"SKILL_RUNECRAFTING":94450,"SKILL_SOCIAL":22000}},
"jacobs_contest":{"played":155,"unique_brackets":{"gold":["WHEAT"],"silver":["WHEAT","MELON"]},"personal_bests":{"WHEAT":501900},"perks":{"farming_level_cap":5,"double_drops":10},"medals_inv":{"gold":3}},
"pets_data":{"pet_care":{"pet_types_sacrificed":["A","B","C","D","E","F","G","H","I","J"]},"pets":[{"type":"BAT","tier":"LEGENDARY","exp":25353230,"active":false},{"type":"ENDER_DRAGON","tier":"EPIC","exp":0,"active":true,"heldItem":"PET_ITEM_TEXTBOOK"}]},
"player_stats":{"kills":{"total":574000},"deaths":{"total":3474},"sea_creature_kills":4321,"items_fished":{"total":9876,"treasure":55}},
"foraging_core":{"whispers":{"forest":{"1":{"spent":100},"total":3000000}}},"foraging":{"tree_gifts":{"FIG":2196,"milestone_tier_claimed":{"FIG":6}}},
"garden_player_data":{"copper":777},"attributes":{"stacks":{"accessory_size":14,"airborne_ruler":64}},"shards":{"owned":[{"type":"HIDEONRING","amount_owned":5,"captured":1}],"fused":4242},"inventory":{"sacks_counts":{"COAL":5}},
"slayer":{"slayer_bosses":{"zombie":{"xp":400000,"boss_kills_tier_3":120},"spider":{"xp":1000000}}},
"dungeons":{"secrets":10000,"selected_dungeon_class":"mage","player_classes":{"mage":{"experience":125}},"dungeon_types":{"catacombs":{"experience":569809640,"tier_completions":{"0":1,"7":99,"total":100},"fastest_time_s_plus":{"7":305400}},"master_catacombs":{"tier_completions":{"1":100}}}},
"mining_core":{"powder_mithril":1000,"powder_spent_mithril":2000000,"crystals":{"jade_crystal":{"state":"FOUND","total_placed":12}}},"skill_tree":{"experience":{"mining":3000,"foraging":3000},"nodes":{"mining":{"mining_speed":50,"efficient_miner":7,"toggle_efficient_miner":false,"old_perk":3},"foraging":{"sweep":12}}},
"collection":{"COBBLESTONE":1234567,"LOG":50},"trophy_fish":{"total_caught":31,"blobfish":31,"blobfish_bronze":30,"blobfish_gold":1},
"rift":{"lifetime_motes_earned":5000000,"gallery":{"secured_trophies":[1,2]}}},
"garden":{"garden_experience":900,"unlocked_plots_ids":["beginner_1"],"commission_data":{"total_completed":7,"unique_npcs_served":5},"resources_collected":{"WHEAT":100},"crop_upgrade_levels":{"WHEAT":4},"composter_data":{"upgrades":{"speed":25}}},
"on":{"inventory":{"0":{"id":"HYPERION","enchantments":{"sharpness":7}}}},
"items":{"armor":[["A",1,"§6Boots"],["B",1,"§6Leggings"],["C",1,"§6Chestplate"],["D",1,"§5Helmet"]],
"inventory":[["HYPERION",1,"§6Hyperion","§7Wither Impact"],null,null,null,null,null,null,null,null,["BONE",64,"§fBone"]],
"backpack_10":[null],"backpack_2":[["BONE",3,"§fBone"]],"rift_inventory":[["X",1,"§5Leech Sword"]],"rift_ender":[["Y",1,"§5Rift Stone"]]}}]}"#;

fn view(w: f32, h: f32) -> Player {
    let mut p = Player::new(w, h, 166.0);
    p.look();
    p.ui.show_profile(&p.world, "Someone");
    p
}
fn answer(p: &mut Player, rest: &str) -> String {
    p.world.keep(ANSWER, &format!("{{\"asked\":\"{}\",{rest}", p.ui.viewer.question()));
    wait(p, 400)
}
/// Frame after frame: after a gap, the screen would be another one.
fn wait(p: &mut Player, millis: u64) -> String {
    for _ in 0..millis / 200 {
        p.world.now.set(p.world.now.get() + 200);
        p.look();
    }
    p.look()
}
fn tab(p: &mut Player, n: usize) -> String {
    p.point(|a| a == Action::Profile(Pv::Tab(n)));
    p.click(0);
    p.look();
    p.look()
}
fn press(p: &mut Player, what: Pv) -> String {
    p.point(|a| a == Action::Profile(what));
    p.click(0);
    p.look();
    p.look()
}
/// The tooltip of the first thing whose own has `wanted`.
fn tip(p: &mut Player, wanted: &str) -> String {
    p.look();
    let hints: Vec<_> = p.ui.zones().iter().filter(|z| matches!(z.1, Action::Profile(Pv::Hint(_)))).map(|z| z.0).collect();
    for [x, y, w, h] in hints {
        p.mouse = [x + w / 2.0, y + h / 2.0];
        let log = p.look();
        let said: Vec<_> = log.lines().filter(|l| l.starts_with("TIP")).collect();
        if said.iter().any(|l| l.contains(wanted)) {
            return said.join("\n");
        }
    }
    panic!("nothing says {wanted}");
}

#[test]
fn a_name_is_asked_and_the_answer_shown() {
    assert_eq!([opens("pv"), opens("PV Someone"), opens("pvp")], [Some(Show::Profile), Some(Show::Profile), None]);
    assert_eq!([whom("pv"), whom("pv Some_One")], ["", "Some_One"]);
    let mut p = view(960.0, 540.0);
    assert_eq!(p.world.load(ASK).unwrap(), format!("{} Someone", p.ui.viewer.question()));
    // An older question's answer is not this one's.
    p.world.keep(ANSWER, &format!("{{\"asked\":\"1\",{TWO}"));
    assert!(wait(&mut p, 400).contains("Lecture du profil"));
    assert!(wait(&mut p, 4000).contains("Aucun serveur de profils"), "there is no server");
    assert!(answer(&mut p, "\"state\":\"reading\"}").contains("Lecture du profil"));
    // Half written, it is read again.
    assert!(answer(&mut p, "\"name\":\"Some").contains("Lecture du profil"));
    let log = answer(&mut p, TWO);
    // The numbers of a real player, as the mod that inspired this shows them.
    for said in ["Lemon", "Networth", "101,520", "1,2B", "1,5B", "449.51", "2019.07.08", "289", "574K", "165.23", "53.1", "Inactif"] {
        assert!(log.contains(said), "no {said} in {log}");
    }
    for (skill, level) in [("Farming", 55), ("Taming", 60), ("Foraging", 56), ("Carpentry", 49), ("Hunting", 31), ("Combat", 60)] {
        assert!(tip(&mut p, &format!("{skill} ")).contains(&format!("{skill} {level}")), "{skill}");
    }
    assert!(tip(&mut p, "Zombie Slayer").contains("Tier 4: 120"));
    // The list of the profiles opens, closes with escape, and one is picked in it.
    assert!(!p.look().contains("Kiwi") && press(&mut p, Pv::Profile).contains("Kiwi ♲"));
    assert!(p.key("escape", false, None) && p.ui.covers() && !p.look().contains("Kiwi"));
    press(&mut p, Pv::Profile);
    let log = press(&mut p, Pv::Pick(0));
    assert!(log.contains("Kiwi ♲") && !log.contains("Lemon") && log.contains("masquée"));
}

#[test]
fn the_coop_is_under_the_rest() {
    let mut p = view(640.0, 360.0);
    let log = answer(&mut p, TWO);
    let at = |said: &str| log.find(said).unwrap_or_else(|| panic!("no {said} in {log}"));
    assert!(at("Coop") < at("Sixteen_Letters_") && at("Sixteen_Letters_") < at("Mate_One") && log.contains("450.12") && log.contains("123.45"));
    super::hud_tests::picture("hql-pv-coop", &log);
    // Alone it says so, and nothing when the server says nothing of it.
    let start = TWO.find("\"coop\":[").unwrap();
    let end = start + TWO[start..].find("],").unwrap();
    assert!(answer_of(&format!("{}\"coop\":[{}", &TWO[..start], &TWO[end..])).contains("Aucun autre membre"));
    assert!(!answer_of(&format!("{}{}", &TWO[..start], &TWO[end + 2..])).contains("Coop"));
}
/// A click on another member opens their profiles; one without a name can't be asked for.
#[test]
fn a_member_of_the_coop_opens() {
    let mut p = view(640.0, 360.0);
    answer(&mut p, TWO);
    let mates: Vec<_> = p.ui.zones().iter().filter_map(|z| if let Action::Profile(Pv::Mate(n)) = z.1 { Some(n) } else { None }).collect();
    assert_eq!(mates, [2, 0]);
    let before = p.ui.viewer.question();
    let log = press(&mut p, Pv::Mate(2));
    assert!(p.ui.viewer.question() > before && log.contains("Sixteen_Letters_") && log.contains("Lecture du profil"));
    assert_eq!(p.world.load(ASK).unwrap(), format!("{} Sixteen_Letters_", p.ui.viewer.question()));
}
fn answer_of(rest: &str) -> String {
    answer(&mut view(640.0, 360.0), rest)
}

#[test]
fn a_picked_profile_is_asked_for_whole() {
    let mut p = Player::new(960.0, 540.0, 166.0);
    p.look();
    crate::ui::World::keep(&p.world, crate::profile::SERVER_FILE, "https://hql.example");
    p.ui.show_profile(&p.world, "Someone");
    let all = Json::parse(&format!("{{{TWO}")).unwrap();
    p.ui.viewer.hear(p.ui.viewer.question(), Some(all));
    let asked = p.world.set.borrow().len();
    press(&mut p, Pv::Profile);
    press(&mut p, Pv::Pick(0));
    let number = p.ui.viewer.question();
    assert_eq!(p.world.set.borrow().last().unwrap().1, format!("https://hql.example/pv?name=Someone&profile=Kiwi {number}"));
    p.ui.viewer.hear(number, Json::parse(r#"{"name":"Someone","profiles":[{"name":"Lemon","member":{},"items":{}},{"name":"Kiwi","member":{},"bank":42,"items":{}}]}"#));
    assert!(p.look().contains("\t§642") || p.look().contains("\t42\n"));
    // Once is enough, and what is whole isn't asked for again.
    for n in [1, 0] {
        press(&mut p, Pv::Profile);
        assert!(n == 0 || p.look().contains("Lemon"));
        press(&mut p, Pv::Pick(n));
    }
    assert_eq!(p.world.set.borrow().len(), asked + 1);
}

#[test]
fn all_of_it_has_its_worth() {
    let mut p = view(960.0, 540.0);
    answer(&mut p, TWO);
    assert!(p.look().contains("prix en cours"));
    p.ui.prices.learn(crate::price::News::Bins([("HYPERION", 9e8), ("LVL_100_LEGENDARY_BAT", 5e6), ("LVL_1_LEGENDARY_BAT", 1e6), ("PET_ITEM_TEXTBOOK", 2e6)].map(|(id, n)| (id.to_owned(), n)).into()));
    p.ui.prices.learn(crate::price::News::Bazaar([("COAL", 10.0), ("ENCHANTMENT_SHARPNESS_7", 1e8), ("ESSENCE_WITHER", 1000.0)].map(|(id, sell)| (id.to_owned(), crate::price::Bazaar { buy: sell, sell })).into()));
    p.look();
    // 2,650,101,520 of coins, a billion of sword, 7 of pets, and some coal and essence.
    let said = tip(&mut p, "Networth");
    for part in ["3,657,147,570", "Inventaire: 1,00B", "Pets: 7,0M", "Sacks: 50", "Essence: 46,000", "Hyperion"] {
        assert!(said.contains(part), "no {part} in {said}");
    }
    assert!(p.look().contains("3,66B Coins"));
}

#[test]
fn the_player_is_asked_for_by_their_id() {
    let mut p = view(960.0, 540.0);
    let id = "0123456789abcdef0123456789abcdef";
    p.ui.show_profile(&p.world, id);
    assert!(p.world.load(ASK).unwrap().ends_with(id) && !p.look().contains(id));
    assert!(answer(&mut p, TWO).matches("\tSomeone\n").count() == 2, "over the player and in the box");
}

#[test]
fn every_tab_says_what_it_should() {
    let mut p = view(960.0, 540.0);
    answer(&mut p, TWO);
    let log = tab(&mut p, 1);
    for said in ["50.00", "Mage", "5:05.4", "Entrée", "M1", "10,000", "50.0/run"] {
        assert!(log.contains(said), "no {said}");
    }
    assert!(!log.contains("Zombie"), "slayers have their own");
    let log = tab(&mut p, 2);
    assert!(log.contains("Zombie Slayer") && log.contains("Spider Slayer") && log.contains("MAX"));
    let log = tab(&mut p, 3);
    assert!(log.contains("Backpacks") && log.contains("\t64\n") && tip(&mut p, "Hyperion").contains("Wither Impact"));
    let log = press(&mut p, Pv::Place(1));
    assert!(log.contains("Backpack 2") && !log.contains("Backpack 10"), "an empty one isn't shown");
    tab(&mut p, 4);
    assert!(tip(&mut p, "Ender Dragon").contains("Pet actif") && tip(&mut p, "Bat").contains("[Lvl 100]"));
    let log = tab(&mut p, 5);
    assert!(log.contains("Foraging") && log.contains("Wheat") && !log.contains("Cobblestone"));
    press(&mut p, Pv::Place(1));
    let said = tip(&mut p, "Cobblestone");
    assert!(said.contains("1,234,567") && said.contains("MAX"));
    let log = tab(&mut p, 6);
    assert!(log.contains("2.00") && log.contains("Old Perk") && tip(&mut p, "Jade").contains("12"));
    assert!(tip(&mut p, "Mining Speed").contains("50/50") && tip(&mut p, "Efficient Miner").contains("Désactivé") && tip(&mut p, "Mole").contains("0/200"));
    let log = tab(&mut p, 7);
    assert!(log.contains("2.00") && log.contains("Forest") && tip(&mut p, "Fig Tree").contains("2,196") && tip(&mut p, "Sweep").contains("12/50"));
    let log = tab(&mut p, 8);
    assert!(log.contains("55.00") && log.contains("777") && log.contains("/148") && tip(&mut p, "Speed").contains("25/25"));
    press(&mut p, Pv::Place(1));
    let said = tip(&mut p, "Wheat");
    assert!(said.contains("Milestone: 2/46") && said.contains("4/9") && said.contains("501,900"), "{said}");
    let log = press(&mut p, Pv::Place(2));
    assert!(log.contains("+20%") && log.contains("155") && tip(&mut p, "Wheat").contains("Gold") && tip(&mut p, "Melon").contains("Silver"));
    let log = tab(&mut p, 9);
    assert!(log.contains("4,321") && log.contains("9,876") && tip(&mut p, "Blobfish").contains("Bronze: 30"));
    let log = tab(&mut p, 10);
    assert!(log.contains("2/8") && tip(&mut p, "Leech").contains("Leech Sword"));
    press(&mut p, Pv::Place(1));
    assert!(tip(&mut p, "Rift Stone").contains("Rift Stone"));
    let log = tab(&mut p, 11);
    assert!(log.contains("4,242") && log.contains("Débloqués"), "{log}");
    let said = tip(&mut p, "Accessory Size");
    assert!(["Hideonring Shard", "Accessory Size I", "extra", "RARE FOREST SHARD (ID R34)", "Hunting Box: 5", "Syphonés: 14/48", "Niveau: 5/10", "Niveau VI: 1/4", "niveau I)"].iter().all(|s| said.contains(s)) && !said.contains("Syphon this") && !said.contains("Requires"), "{said}");
    let said = tip(&mut p, "Airborne Ruler");
    assert!(said.contains("Syphonés: 64/64") && said.contains("Niveau: 10/10") && said.contains("Hunting Box: 0"), "{said}");
    // The tab's own search takes what is typed, until the player's box is clicked.
    let name = p.ui.viewer.question();
    p.kind("hideonring");
    let log = p.look();
    assert!(log.contains("Accessory Size") && !log.contains("Airborne Ruler"), "{log}");
    for _ in 0..10 {
        p.key("backspace", false, None);
    }
    p.kind("uncommon airborne mobs");
    let log = p.look();
    assert!(log.contains("Airborne Ruler") && !log.contains("Accessory Size"), "by what it does and its rarity");
    super::hud_tests::picture("hql-pv-attributes", &log);
    p.kind("zzz");
    assert!(p.look().contains("Aucun") || p.look().contains("Rien"));
    p.point(|a| a == Action::Profile(Pv::Seek));
    p.click(1);
    assert!(p.look().contains("Accessory Size"), "a right click empties it");
    press(&mut p, Pv::Box);
    p.kind("_x");
    assert!(p.look().contains("Someone_x") && p.look().contains("Chercher un attribut") && p.ui.viewer.question() == name);
    // Nothing at all known of a profile breaks no tab.
    press(&mut p, Pv::Profile);
    press(&mut p, Pv::Pick(0));
    (0..TABS.len()).for_each(|n| drop(tab(&mut p, n)));
}

#[test]
fn what_goes_wrong_is_said() {
    for (code, said) in [("player", "Aucun joueur"), ("empty", "pas de profil"), ("key", "refuse la clé"), ("limit", "Trop de demandes"), ("net", "ne répond pas"), ("other", "pas pu être lu")] {
        let mut p = view(960.0, 540.0);
        assert!(answer(&mut p, &format!("\"error\":\"{code}\"}}")).contains(said), "{code}");
    }
    let mut p = view(640.0, 360.0);
    let before = p.ui.viewer.question();
    p.point(|a| a == Action::Profile(Pv::Box));
    p.click(1);
    p.kind("Other-_1 ");
    assert!(p.key("enter", false, None) && p.ui.viewer.question() > before);
    assert!(p.world.load(ASK).unwrap().ends_with(" Other_1"), "only what a name may have");
    assert!(p.key("escape", false, None) && !p.ui.covers());
}

#[test]
fn the_profiles_fit_every_screen() {
    for size in [[320.0, 240.0], [427.0, 240.0], [640.0, 360.0], [1280.0, 720.0]] {
        let mut p = view(size[0], size[1]);
        answer(&mut p, TWO);
        for n in 0..TABS.len() {
            tab(&mut p, n);
            let parts = p.ui.zones().iter().filter(|z| matches!(z.1, Action::Profile(Pv::Place(_)))).count().max(1);
            for part in 0..parts {
                if parts > 1 && part > 0 {
                    p.ui.wheel(&DATA, [size[0] / 2.0, size[1] / 2.0], 99.0);
                    press(&mut p, Pv::Place(part));
                }
                for _ in 0..12 {
                    p.look();
                    for (rect, _) in p.ui.zones() {
                        assert!(rect[0] >= 0.0 && rect[1] >= 0.0 && rect[0] + rect[2] <= size[0] && rect[1] + rect[3] <= size[1], "{size:?} tab {n} {rect:?}");
                    }
                    p.ui.wheel(&DATA, [size[0] / 2.0, size[1] / 2.0], -1.0);
                }
            }
        }
        assert!(press(&mut p, Pv::Profile).contains("Kiwi"));
    }
}

/// Real profiles, with real prices, drawn to be looked at.
#[test]
fn real_profiles_are_shown() {
    let dir = |name: &str| std::env::var_os(name).map(std::path::PathBuf::from);
    let (Some(out), Some(prices), Some(samples)) = (dir("HQL_PREVIEW"), dir("HQL_PRICES"), dir("HQL_SAMPLES")) else { return };
    let text = |n: &str| std::fs::read_to_string(prices.join(n)).unwrap();
    for (name, all) in [("Refraction", true), ("56ms", false), ("56ms-b", false)] {
        let mut p = view(640.0, 360.0);
        for (n, file) in ["1.json", "2.json", "npc.json"].iter().enumerate() {
            p.ui.prices.learn(crate::price::read(n, &text(file)).unwrap());
        }
        let sample = std::fs::read_to_string(samples.join(format!("{name}.json"))).unwrap();
        let start = std::time::Instant::now();
        p.world.keep(ANSWER, &format!("{{\"asked\":\"{}\",{}", p.ui.viewer.question(), &sample[1..]));
        wait(&mut p, 400);
        println!("PROFILE {name} in {:?}", start.elapsed());
        let start = std::time::Instant::now();
        p.look();
        println!("PROFILE a frame in {:?}", start.elapsed());
        println!("{}", tip(&mut p, "Networth"));
        if !all {
            continue;
        }
        for n in 0..TABS.len() {
            p.mouse = [0.0, 0.0];
            let log = tab(&mut p, n);
            std::fs::write(out.join(format!("hql-pv-{n}-0.txt")), log).unwrap();
            let parts = p.ui.zones().iter().filter(|z| matches!(z.1, Action::Profile(Pv::Place(_)))).count();
            for part in 1..parts {
                let log = press(&mut p, Pv::Place(part));
                std::fs::write(out.join(format!("hql-pv-{n}-{part}.txt")), log).unwrap();
            }
        }
        tab(&mut p, 0);
        std::fs::write(out.join("hql-pv-menu.txt"), press(&mut p, Pv::Profile)).unwrap();
    }
}

#[test]
fn the_equipment_follows_the_loadouts() {
    assert_eq!((places::loadouts("(2/3) Loadouts"), places::loadouts("Equipment Sets")), (Some(2), None));
    assert_eq!((places::swapped("You equipped Loadout 5!"), places::swapped("You equipped a Ghast Cloak!")), (Some(5), None));
    let mut menu: Vec<Vec<String>> = vec![Vec::new(); 54];
    assert_eq!(places::worn_loadout(&menu, 1), None);
    for n in 0..12 {
        menu[14 + n / 3 * 9 + n % 3] = vec![format!("§aLoadout {}", n + 1), "§eLeft-click to equip!".into(), "minecraft:leather_chestplate".into()];
    }
    assert_eq!(places::worn_loadout(&menu, 1), Some(None));
    menu[24] = vec!["§aLoadout 5".into(), "§aCurrently equipped".into(), "minecraft:leather_chestplate".into()];
    menu[43] = vec!["§cLoadout 12 Locked".into(), "§7Later".into(), "minecraft:red_dye".into()];
    assert_eq!((places::worn_loadout(&menu, 1), places::worn_loadout(&menu, 2)), (Some(Some(5)), Some(Some(17))));

    let mut p = Player::new(640.0, 360.0, 166.0);
    let kept = |name: &str| vec![format!("§6{name}|1|0|§6LEGENDARY BELT")];
    p.ui.places.at(&p.world, "storage/x/".into());
    p.ui.places.put(&p.world, "equipment", kept("Old Belt"));
    p.ui.places.put(&p.world, "loadout_4", kept("New Belt"));
    // One never seen tells nothing; one seen is worn at once, and its copies count for nothing.
    p.ui.places.swap(&p.world, 9, false);
    assert_eq!(p.ui.places.of("equipment"), kept("Old Belt"));
    p.ui.places.swap(&p.world, 4, false);
    assert_eq!(p.ui.places.of("equipment"), kept("New Belt"));
    assert_eq!(p.ui.places.items().count(), 1);
    // The menu still shows the one before for a moment.
    p.ui.places.learn_loadout(&p.world, Some(5), vec![None; 4], false);
    assert_eq!(p.ui.places.of("equipment"), kept("New Belt"));
    p.ui.places.learn_loadout(&p.world, Some(4), vec![None; 4], false);
    assert!(p.ui.places.of("equipment").is_empty() && p.ui.places.of("loadout_4").is_empty());
}
#[test]
fn the_equipment_shows_beside_the_player() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.ui.places.at(&p.world, "storage/x/".into());
    let kept = ["§6Molten Belt|1|0|§6LEGENDARY BELT", "§5Helm|1|0|§5EPIC HELMET", "§6Ghast Cloak|1|0|§7A cloak|§6§lLEGENDARY CLOAK"];
    p.ui.places.put(&p.world, "equipment", kept.map(str::to_owned).to_vec());
    for (n, said) in [(0, "Ouvre une fois"), (1, "Ghast Cloak"), (2, "Molten Belt"), (3, "Ouvre une fois")] {
        let mut draw = Screen { clips: Vec::new(), size: p.size, log: String::new() };
        p.ui.begin(p.world.millis());
        let at = [p.window[0] + 85.0, p.window[1] + 16.0 + 18.0 * n as f32];
        p.ui.draw_gear(&mut draw, &p.world, p.window, at, false, true);
        p.ui.draw_tip(&mut draw, &p.world, &DATA, &p.options, at);
        assert!(draw.log.contains(said) && !draw.log.contains("Clic") && !draw.log.contains("Helm"), "{n}: {}", draw.log);
        assert!(p.ui.press(&p.world, &DATA, &p.options, at, 0));
    }
    assert_eq!(p.world.set.borrow().iter().filter(|s| s.0 == "run" && s.1 == "equipment").count(), 4);
}
