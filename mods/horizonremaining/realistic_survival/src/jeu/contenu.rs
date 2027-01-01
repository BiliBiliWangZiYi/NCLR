//! Les objets du mod qui ont besoin de code (lot A1, 14/12/2026) : la fourrure que laissent les
//! animaux, les graines de lin qu'on trouve dans l'herbe des plaines, la serviette qui sèche.
//! Les déclarations, dessins et recettes sont des fichiers (`data/`, `assets/`), écrits par
//! `outils/contenu.py` ; voir `vault/13 - Inventaire des objets à implanter.md`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use mod_api::serde_json::{Value, json};
use mod_api::{Hand, Holder, ItemStack, LivingRef, PlayerRef, ServerHost};

use crate::jeu::etat::JOUEUR;
use crate::jeu::hud::places::SEUIL_MOUILLE;
use crate::jeu::serveur;

/// Animaux à fourrure (décision de Kolann du 12/12/2026) : 1 à 2 fourrures, et 0 ou 1 de plus
/// par niveau de Butin (« plus avec Butin », cahier §11).
pub const ANIMAUX_A_FOURRURE: [&str; 5] = ["wolf", "fox", "rabbit", "polar_bear", "goat"];

/// Biomes où l'herbe haute donne des graines de lin : les plaines, là où la culture du lin est à
/// son aise (`domaine::cultures`, biome « plains » ; cahier §10 A).
pub const BIOMES_DU_LIN: [&str; 2] = ["minecraft:plains", "minecraft:sunflower_plains"];

/// Une herbe cassée en plaine donne des graines de lin une fois sur vingt.
const CHANCE_GRAINES_LIN: f64 = 0.05;

/// La serviette retire 40 % de mouillure (cahier §6.2).
pub const SECHAGE_SERVIETTE: f32 = 0.4;

/// Un coup de serviette par seconde au plus : un clic tenu ne sèche pas d'un coup.
const ECART_SERVIETTE: i64 = 20;

pub const SERVIETTE: &str = "realistic_survival:towel";

/// Les pools ajoutés à une table de butin du jeu quand elle se charge, ou `None`.
///
/// Format des tables de 26.x, relevé sur celles du jeu (`data/minecraft/loot_table/`) : une
/// condition s'écrit `condition` avec sa clé `type`, une fonction `modifier` avec sa clé `type`.
/// L'ancien format (`conditions`, `functions`) n'est pas lu : le pool tombe sans un mot (essai
/// du 14/12/2026, aucune graine de lin en 260 tirages).
pub fn pools_ajoutes(id: &str) -> Option<Vec<Value>> {
    if let Some(bete) = id.strip_prefix("minecraft:entities/")
        && ANIMAUX_A_FOURRURE.contains(&bete)
    {
        // Le lapin laisse déjà sa peau : 0 ou 1 fourrure seulement (revue E11).
        let (min, max) = if bete == "rabbit" { (0, 1) } else { (1, 2) };
        return Some(vec![json!({
            "rolls": 1,
            "entries": [{
                "type": "minecraft:item",
                "name": "realistic_survival:fur",
                "modifier": [
                    {"type": "minecraft:set_count",
                     "count": {"type": "minecraft:uniform", "min": min, "max": max}},
                    {"type": "minecraft:enchanted_count_increase",
                     "enchantment": "minecraft:looting",
                     "count": {"type": "minecraft:uniform", "min": 0.0, "max": 1.0}}
                ]
            }]
        })]);
    }
    if !TABLES_D_HERBE.contains(&id) {
        return None;
    }
    let tirage = |chance: f64, graines: &[&str]| {
        json!({
            "rolls": 1,
            // Une entité a cassé l'herbe (revue S3 du lot D) : le filtre du biome ne voit que ces
            // casses-là, une herbe noyée ou poussée par un piston ne donne pas de graines.
            "condition": {"type": "minecraft:all_of", "terms": [
                {"type": "minecraft:random_chance", "chance": chance},
                {"type": "minecraft:inverted", "term": "minecraft:tool/can_shear"},
                {"type": "minecraft:entity_properties", "entity": "this", "predicate": {}}
            ]},
            "entries": graines.iter().map(|g| json!({"type": "minecraft:item", "name": g,
                         "modifier": {"type": "minecraft:explosion_decay"}})).collect::<Vec<_>>()
        })
    };
    // Lot D : l'orge ou le seigle, l'un ou l'autre au hasard, dans l'herbe et les fougères des biomes
    // froids (le biome est filtré à la chute).
    let cereales = tirage(CHANCE_GRAINES_RUSTIQUES, &GRAINES_RUSTIQUES);
    if matches!(id, "minecraft:blocks/short_grass" | "minecraft:blocks/tall_grass") {
        return Some(vec![tirage(CHANCE_GRAINES_LIN, &[GRAINES_LIN]), cereales]);
    }
    Some(vec![cereales])
}

/// Les tables de l'herbe et des fougères, qui donnent des graines.
const TABLES_D_HERBE: [&str; 4] = [
    "minecraft:blocks/short_grass",
    "minecraft:blocks/tall_grass",
    "minecraft:blocks/fern",
    "minecraft:blocks/large_fern",
];

const GRAINES_LIN: &str = "realistic_survival:flax_seeds";

/// Les graines d'orge et de seigle (lot D), trouvées dans l'herbe et les fougères des biomes froids.
pub const GRAINES_RUSTIQUES: [&str; 2] = ["realistic_survival:barley_seeds", "realistic_survival:rye_seeds"];

/// Une herbe ou une fougère cassée en biome froid donne des graines d'orge ou de seigle une fois
/// sur vingt, comme le lin en plaine.
const CHANCE_GRAINES_RUSTIQUES: f64 = 0.05;

/// Les graines de lin restent-elles dans ce que lâche une herbe de ce biome ?
///
/// Le filtre de biome ne se met pas dans la table : le moteur de butin d'Horizon ignore
/// `location_check` par `biomes` (essai du 14/12/2026 : des graines tombaient en forêt, alors que la
/// même condition passée à `/execute if predicate` répond juste). On le fait donc à la chute.
pub fn garde_graines_de_lin(biome: Option<&str>) -> bool {
    biome.is_some_and(|b| BIOMES_DU_LIN.contains(&b))
}

/// Hook `loot_drops` : une herbe cassée hors des plaines ne lâche pas de graines de lin ; hors d'un
/// biome froid, ni orge ni seigle (lot D).
pub fn filtrer_chute(host: &mut dyn ServerHost, contexte: &mod_api::LootDrops<'_>, chute: &mut Vec<ItemStack>) {
    if !TABLES_D_HERBE.contains(&contexte.table) {
        return;
    }
    let graines_du_mod = |id: &str| id == GRAINES_LIN || GRAINES_RUSTIQUES.contains(&id);
    if !chute.iter().any(|s| graines_du_mod(&s.item().id(host))) {
        return;
    }
    let level = host.level(contexte.dimension);
    let lieu = contexte.block.map(|(pos, _)| pos);
    let biome = lieu.and_then(|pos| level.and_then(|l| l.biome_at(host, pos)));
    if !garde_graines_de_lin(biome.as_deref()) {
        chute.retain(|s| s.item().id(host) != GRAINES_LIN);
    }
    let froid = match (level, lieu) {
        (Some(l), Some(pos)) => crate::jeu::lecture::froid_pour_les_graines(host, l, pos),
        _ => false,
    };
    if !froid {
        chute.retain(|s| !GRAINES_RUSTIQUES.contains(&s.item().id(host).as_str()));
    }
}

/// Hook `loot_table_load` : ajoute les pools du mod à une table qui se charge. `existe` dit si un
/// objet est au registre : un pool qui nomme un objet absent (contenu du mod refusé) n'est pas
/// ajouté, pour que la table du jeu reste valable (revue S1 du lot D).
pub fn completer_butin(id: &str, table: &mut Value, existe: &dyn Fn(&str) -> bool) {
    let Some(mut ajouts) = pools_ajoutes(id) else {
        return;
    };
    ajouts.retain(|pool| noms_du_pool(pool).iter().all(|n| existe(n)));
    if ajouts.is_empty() {
        return;
    }
    let Some(objet) = table.as_object_mut() else {
        return;
    };
    match objet.entry("pools").or_insert_with(|| Value::Array(Vec::new())) {
        Value::Array(pools) => pools.extend(ajouts),
        autre => *autre = Value::Array(ajouts),
    }
}

/// Les objets qu'un pool nomme.
fn noms_du_pool(pool: &Value) -> Vec<&str> {
    pool["entries"].as_array().map_or_else(Vec::new, |e| e.iter().filter_map(|x| x["name"].as_str()).collect())
}

/// Usages d'une serviette (Kolann, 14/12/2026 : « Les serviettes s'usent. ») ; le même nombre
/// est son `minecraft:max_damage`, posé par `outils/contenu.py`.
pub const USAGES_SERVIETTE: u32 = 20;

/// La serviette après un coup : un point d'usure de plus, rien quand elle est usée jusqu'au bout.
pub fn user(serviette: ItemStack) -> Option<ItemStack> {
    user_de(serviette, 1, USAGES_SERVIETTE)
}

/// Un objet qui s'use (serviette, filtre à charbon) après `coups` usages : rien quand il est usé
/// jusqu'au bout. `usages` : son `minecraft:max_damage`, posé par `outils/contenu.py`.
pub fn user_de(mut objet: ItemStack, coups: u32, usages: u32) -> Option<ItemStack> {
    let usure = objet.damage().saturating_add(coups);
    if usure >= usages {
        return None;
    }
    objet.set_damage(usure);
    Some(objet)
}

/// Mouillure après un coup de serviette.
pub fn apres_serviette(mouillure: f32) -> f32 {
    (mouillure - SECHAGE_SERVIETTE).max(0.0)
}

static DERNIERS_COUPS: LazyLock<Mutex<HashMap<u128, i64>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn derniers_coups() -> MutexGuard<'static, HashMap<u128, i64>> {
    crate::jeu::etat::verrou(&DERNIERS_COUPS)
}

/// Anti-rebond : un geste par joueur au plus tous les `ecart` tics ; note le geste accepté.
pub fn accepte(table: &mut HashMap<u128, i64>, uuid: u128, t: i64, ecart: i64) -> bool {
    if table.get(&uuid).is_some_and(|d| (0..ecart).contains(&(t - d))) {
        return false;
    }
    table.insert(uuid, t);
    true
}

/// Clic droit avec un objet : la serviette sèche le joueur. Renvoie vrai si l'objet est une serviette.
pub fn clic_objet(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    main: Hand,
    stack: &ItemStack,
    game_time: i64,
) -> bool {
    if stack.item().id(host) != SERVIETTE {
        return false;
    }
    // La mouillure appartient au module température : coupé, la serviette ne fait rien (revue F7).
    // Un spectateur ne se sèche pas (P4-m1).
    if !crate::jeu::etat::reglages().modules.temperature || player.is_spectator(host).unwrap_or(false) {
        return true;
    }
    let uuid = player.uuid();
    if !accepte(&mut derniers_coups(), uuid, game_time, ECART_SERVIETTE) {
        return true;
    }
    let Some(mut e) = serveur::lire(host, &JOUEUR, Holder::Player(uuid)) else {
        return true;
    };
    let texte = if e.mouillure <= SEUIL_MOUILLE {
        "serviette_rien"
    } else {
        e.mouillure = apres_serviette(e.mouillure);
        serveur::ecrire(host, &JOUEUR, Holder::Player(uuid), e.clone());
        // Chaque coup qui sèche use la serviette ; un coup à vide ne l'use pas, ni en créatif
        // (P4-m1). `hurt_and_break` ne fait rien depuis ce hook (essai du 14/12/2026) : on
        // réécrit la main.
        if !player.is_creative(host).unwrap_or(false) {
            let usee = user(stack.clone());
            let _ = LivingRef::new(player.entity()).set_hand_item(host, main, usee);
        }
        if e.mouillure <= SEUIL_MOUILLE { "serviette_sec" } else { "serviette_essuie" }
    };
    let _ = player.action_bar(host, crate::jeu::eau::message(texte, vec![]));
    true
}

/// La clé de l'infobulle d'un objet du lot B (`infobulle.realistic_survival.<clé>` dans les
/// fichiers de langue, revue E15). Les gourdes, la tisane et la boisson fraîche ont leurs lignes à
/// elles (`jeu::gourde`), qui disent leur contenu.
pub fn infobulle_traduite(id: &str) -> Option<&'static str> {
    Some(match id {
        crate::jeu::gourde::FILTRE => "charcoal_filter",
        // Lot A1, objets qui ne s'expliquent pas seuls (revue E2, E3) ; passés en clés traduites et
        // complétés au lot A2, quand doublures et enduit se cousent.
        SERVIETTE => "towel",
        "realistic_survival:fur" => "fur",
        "realistic_survival:flax" => "flax",
        // Lot A2 : les vêtements du mod (leurs valeurs, et celles des doublures et de l'enduit,
        // viennent de `jeu::vetements::infobulle`).
        "realistic_survival:linen_shirt"
        | "realistic_survival:linen_trousers"
        | "realistic_survival:linen_hat"
        | "realistic_survival:linen_boots" => "vetement_lin",
        "realistic_survival:fur_coat" | "realistic_survival:fur_hat" | "realistic_survival:fur_boots" => {
            "vetement_fourre"
        }
        "realistic_survival:straw_hat" => "straw_hat",
        "realistic_survival:fruit_juice" => "fruit_juice",
        "realistic_survival:rehydration_salts" => "rehydration_salts",
        autre => {
            return crate::jeu::bouilloire::infobulle(autre)
                .or_else(|| crate::jeu::air::infobulle(autre))
                .or_else(|| crate::jeu::foyer::infobulle(autre))
                .or_else(|| crate::jeu::cultures::infobulle(autre))
                .or_else(|| crate::jeu::reserves::infobulle(autre));
        }
    })
}

/// Les objets du mod rangés dans les onglets du mode créatif, par onglet du jeu : écrits par le
/// générateur depuis la même déclaration que les objets (`outils/contenu.py`).
#[path = "onglets.rs"]
pub(crate) mod onglets;

/// Ajoute à l'onglet `onglet` du mode créatif les objets du mod qui y vont.
pub fn remplir_onglet(host: &dyn mod_api::Host, onglet: &str, objets: &mut Vec<mod_api::ItemStack>) {
    let Some((_, ids)) = onglets::ONGLETS.iter().find(|(o, _)| *o == onglet) else { return };
    for id in ids.iter() {
        if let Some(cle) = mod_api::Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) {
            objets.push(mod_api::ItemStack::of(cle));
        }
    }
}

/// Le monde se ferme : plus de coups de serviette en mémoire (revue S2).
pub fn oublier_le_monde() {
    derniers_coups().clear();
}

/// Le joueur part : on oublie son dernier coup de serviette.
pub fn oublier(uuid: u128) {
    derniers_coups().remove(&uuid);
}

/// Les blocs que le mod déclare en code (lot B) : leurs états à eux ne s'écrivent pas dans un
/// fichier de bloc. Modèles, textures, butins et génération : `outils/contenu.py`.
pub fn blocs() -> Vec<mod_api::Block> {
    use mod_api::{Block, BlockProperties, BlockShapes, BlockStateProperty};
    use std::collections::BTreeMap;

    let mut bouilloire = Block::new(crate::jeu::bouilloire::BOUILLOIRE, "minecraft:iron_block");
    bouilloire.properties = BlockProperties {
        hardness: Some(2.0),
        explosion_resistance: Some(6.0),
        requires_tool: Some(false),
        sounds: Some("minecraft:iron_block".into()),
        occludes: Some(false),
        ..BlockProperties::default()
    };
    // Corps, couvercle et anse (les boîtes de la planche, en blocs).
    let corps = [3.0 / 16.0, 0.0, 3.0 / 16.0, 13.0 / 16.0, 13.0 / 16.0, 13.0 / 16.0];
    bouilloire.shapes = Some(BlockShapes { properties: Vec::new(), values: BTreeMap::new(), default: Some(vec![corps]) });
    let (contenus, niveaux) = crate::domaine::eau::Bouilloire::valeurs_des_proprietes();
    bouilloire.state_properties = BTreeMap::from([
        ("contenu".to_string(), BlockStateProperty::Enum { values: contenus.iter().map(|s| s.to_string()).collect() }),
        ("niveau".to_string(), BlockStateProperty::Enum { values: niveaux.iter().map(|s| s.to_string()).collect() }),
    ]);
    bouilloire.default_state =
        BTreeMap::from([("contenu".to_string(), "vide".to_string()), ("niveau".to_string(), "0".to_string())]);

    let mut sel_gemme = Block::new("realistic_survival:rock_salt_ore", "minecraft:stone");
    sel_gemme.properties = BlockProperties {
        hardness: Some(3.0),
        explosion_resistance: Some(3.0),
        requires_tool: Some(true),
        ..BlockProperties::default()
    };
    // Lot C : la cheminée et le poêle (allumés, charge de combustible), la pompe à air. Leur
    // gabarit, la terre cuite émaillée, donne la direction à la pose sans menu ni bloc-entité.
    let mut foyers = Vec::new();
    for (id, son) in [
        (crate::domaine::chauffage::CHEMINEE, "minecraft:stone"),
        (crate::domaine::chauffage::POELE, "minecraft:iron_block"),
    ] {
        let mut f = Block::new(id, "minecraft:white_glazed_terracotta");
        f.properties = BlockProperties {
            hardness: Some(2.0),
            explosion_resistance: Some(6.0),
            requires_tool: Some(false),
            sounds: Some(son.into()),
            // Un piston ne pousse pas un foyer : il perdrait le suivi de son bois (revue S5).
            push_reaction: Some(mod_api::PushReaction::Immoveable),
            ..BlockProperties::default()
        };
        f.state_properties = BTreeMap::from([
            ("lit".to_string(), BlockStateProperty::Enum { values: vec!["false".into(), "true".into()] }),
            ("charge".to_string(), BlockStateProperty::Enum { values: crate::domaine::chauffage::valeurs_de_charge() }),
        ]);
        f.default_state =
            BTreeMap::from([("lit".to_string(), "false".to_string()), ("charge".to_string(), "0".to_string())]);
        f.state_light = Some(mod_api::StateLight {
            properties: vec!["lit".into()],
            values: BTreeMap::from([("true".to_string(), 13), ("false".to_string(), 0)]),
            default: Some(0),
        });
        foyers.push(f);
    }
    let mut pompe = Block::new(crate::jeu::air::POMPE, "minecraft:iron_block");
    pompe.properties = BlockProperties {
        hardness: Some(2.0),
        explosion_resistance: Some(6.0),
        requires_tool: Some(false),
        sounds: Some("minecraft:copper_block".into()),
        occludes: Some(false),
        push_reaction: Some(mod_api::PushReaction::Immoveable),
        ..BlockProperties::default()
    };
    let socle = [2.0 / 16.0, 0.0, 2.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0, 14.0 / 16.0];
    let corps_pompe = [5.0 / 16.0, 6.0 / 16.0, 5.0 / 16.0, 11.0 / 16.0, 1.0, 11.0 / 16.0];
    pompe.shapes = Some(BlockShapes { properties: Vec::new(), values: BTreeMap::new(), default: Some(vec![socle, corps_pompe]) });
    let mut tous = vec![bouilloire, sel_gemme];
    tous.extend(foyers);
    tous.push(pompe);
    tous.extend(blocs_des_champs());
    tous.extend(blocs_des_reserves());
    tous
}

/// Lot E : la meule, le tonneau, le séchoir, le râtelier et la litière. Leurs formes sont les
/// boîtes de la planche (`blocs.py`), en blocs. Un piston ne pousse ni tonneau, ni séchoir, ni
/// râtelier : ils perdraient le suivi de leur contenu (comme les foyers).
fn blocs_des_reserves() -> Vec<mod_api::Block> {
    use crate::jeu::reserves::{LITIERE, MEULE, RATELIER, SECHOIR, TONNEAU};
    use mod_api::{Block, BlockProperties, BlockShapes, BlockStateProperty};
    use std::collections::BTreeMap;

    let formes = |boites: Vec<[f64; 6]>| Some(BlockShapes { properties: Vec::new(), values: BTreeMap::new(), default: Some(boites) });
    let px = |v: f64| v / 16.0;
    let bloc = |id: &str, gabarit: &str, son: &str, durete: f32, boites: Vec<[f64; 6]>, fixe: bool| {
        let mut b = Block::new(id, gabarit);
        b.properties = BlockProperties {
            hardness: Some(durete),
            explosion_resistance: Some(durete * 1.5),
            requires_tool: Some(false),
            sounds: Some(son.into()),
            occludes: Some(false),
            push_reaction: fixe.then_some(mod_api::PushReaction::Immoveable),
            ..BlockProperties::default()
        };
        b.shapes = formes(boites);
        b
    };
    let meule = bloc(
        MEULE,
        "minecraft:iron_block",
        "minecraft:stone",
        2.5,
        vec![[0.0, 0.0, 0.0, 1.0, px(5.0), 1.0], [px(2.0), px(5.0), px(2.0), px(14.0), px(10.0), px(14.0)]],
        false,
    );
    let mut tonneau = bloc(
        TONNEAU,
        "minecraft:iron_block",
        "minecraft:oak_planks",
        2.0,
        vec![[px(2.0), 0.0, px(2.0), px(14.0), px(15.0), px(14.0)]],
        true,
    );
    let mut sechoir = bloc(
        SECHOIR,
        "minecraft:iron_block",
        "minecraft:oak_planks",
        1.0,
        vec![[px(1.0), 0.0, px(7.0), px(15.0), 1.0, px(9.0)]],
        true,
    );
    let mut ratelier = bloc(RATELIER, "minecraft:iron_block", "minecraft:oak_planks", 1.5, vec![[0.0, 0.0, 0.0, 1.0, px(14.0), 1.0]], true);
    // Leur état visible (revue E5) : le modèle de chaque état est écrit par `outils/contenu.py`.
    let etat = |b: &mut Block, prop: &str, valeurs: &[&str]| {
        b.state_properties = BTreeMap::from([(
            prop.to_string(),
            BlockStateProperty::Enum { values: valeurs.iter().map(|v| v.to_string()).collect() },
        )]);
        b.default_state = BTreeMap::from([(prop.to_string(), valeurs[0].to_string())]);
    };
    etat(&mut tonneau, "etat", &["vide", "rempli", "travail", "pret"]);
    etat(&mut sechoir, "etat", &["vide", "frais", "sec"]);
    etat(&mut ratelier, "niveau", &["0", "1", "2", "3", "4"]);
    // La litière copie le tapis : posée au sol, de la paille sur deux pixels.
    let mut litiere = Block::new(LITIERE, "minecraft:white_carpet");
    litiere.properties = BlockProperties {
        sounds: Some("minecraft:hay_block".into()),
        occludes: Some(false),
        ..BlockProperties::default()
    };
    litiere.shapes = formes(vec![[0.0, 0.0, 0.0, 1.0, px(2.0), 1.0]]);
    vec![meule, tonneau, sechoir, ratelier, litiere]
}

/// Lot D : la terre paillée, la culture morte, le voile d'hivernage et l'ombrière. La paille paille
/// la terre, une culture tuée laisse la culture morte : ces deux-là n'ont pas d'objet. Le voile et
/// l'ombrière ont le leur, du même nom (dessin plat écrit par `outils/contenu.py`).
fn blocs_des_champs() -> Vec<mod_api::Block> {
    use crate::jeu::cultures::{CULTURE_MORTE, OMBRIERE, PAILLAGE, VOILE};
    use mod_api::{Block, BlockProperties, BlockShapes};
    use std::collections::BTreeMap;

    let formes = |boites: Vec<[f64; 6]>| Some(BlockShapes { properties: Vec::new(), values: BTreeMap::new(), default: Some(boites) });
    // La terre paillée copie la terre labourée (humidité, piétinement) et redevient de la terre.
    let mut paillage = Block::new(PAILLAGE, "minecraft:farmland").with_item(false);
    paillage.base_block = Some("minecraft:dirt".into());
    paillage.block_item = Some("minecraft:dirt".into());
    // La culture morte copie le buisson mort : une plante qui ne pousse pas. Elle tombe en poussière
    // en 3 jours environ (`fane`, revue F7) ; `jeune` : morte en levée, elle rend moins de paille (S6).
    let mut morte = Block::new(CULTURE_MORTE, "minecraft:dead_bush").with_item(false);
    morte.block_item = Some(crate::jeu::cultures::PAILLE.into());
    morte.properties =
        BlockProperties { random_ticks: Some(mod_api::RandomTicks::All(true)), ..BlockProperties::default() };
    morte.state_properties = BTreeMap::from([
        ("fane".to_string(), mod_api::BlockStateProperty::Enum { values: (0..4).map(|f| f.to_string()).collect() }),
        ("jeune".to_string(), mod_api::BlockStateProperty::Enum { values: vec!["false".into(), "true".into()] }),
    ]);
    morte.default_state = BTreeMap::from([("fane".to_string(), "0".to_string()), ("jeune".to_string(), "false".to_string())]);
    // Le voile et l'ombrière copient le tapis : posés à plat, sans gêner le passage, ils laissent
    // passer la lumière du ciel (une culture sous eux n'est pas en cave).
    let toile = |id: &str| {
        let mut b = Block::new(id, "minecraft:white_carpet");
        b.properties = BlockProperties { occludes: Some(false), ..BlockProperties::default() };
        b.shapes = formes(vec![[0.0, 0.0, 0.0, 1.0, 1.0 / 16.0, 1.0]]);
        b.collision_shapes = formes(Vec::new());
        b
    };
    vec![paillage, morte, toile(VOILE), toile(OMBRIERE)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque objet déclaré du mod est dans un onglet, une seule fois.
    #[test]
    fn chaque_objet_du_mod_a_son_onglet() {
        let o = onglets::ONGLETS;
        let tous: Vec<&str> = o.iter().flat_map(|(_, ids)| ids.iter().copied()).collect();
        assert!(tous.len() > 20, "{tous:?}");
        for (i, id) in tous.iter().enumerate() {
            assert!(!tous[..i].contains(id), "{id} deux fois");
            assert!(id.starts_with("realistic_survival:"), "{id}");
        }
        for (k, _) in o {
            assert!(k.starts_with("minecraft:"), "{k}");
        }
        for id in [crate::jeu::air::MASQUE, crate::jeu::air::BOUTEILLE, crate::jeu::air::POMPE, crate::domaine::chauffage::CHEMINEE] {
            assert!(tous.contains(&id), "{id}");
        }
    }

    #[test]
    fn les_animaux_a_fourrure_en_laissent_et_pas_les_autres() {
        for bete in ANIMAUX_A_FOURRURE {
            let pools = pools_ajoutes(&format!("minecraft:entities/{bete}")).unwrap();
            assert_eq!(pools[0]["entries"][0]["name"], "realistic_survival:fur");
        }
        assert!(pools_ajoutes("minecraft:entities/cow").is_none());
        assert!(pools_ajoutes("minecraft:blocks/stone").is_none());
    }

    #[test]
    fn l_herbe_des_plaines_donne_des_graines_de_lin_sauf_a_la_cisaille() {
        let pools = pools_ajoutes("minecraft:blocks/short_grass").unwrap();
        let p = &pools[0];
        assert_eq!(p["entries"][0]["name"], "realistic_survival:flax_seeds");
        let c = &p["condition"]["terms"];
        assert_eq!(c[0]["chance"], 0.05);
        assert!(garde_graines_de_lin(Some("minecraft:plains")));
        assert!(garde_graines_de_lin(Some("minecraft:sunflower_plains")));
        assert!(!garde_graines_de_lin(Some("minecraft:forest")));
        assert!(!garde_graines_de_lin(None));
        // la même plaine que celle où la culture pousse bien
        let plage = crate::domaine::cultures::plage("realistic_survival:flax").unwrap();
        assert!(BIOMES_DU_LIN.iter().all(|b| plage.favorables.iter().any(|f| b.contains(f))));
        assert_eq!(c[1]["type"], "minecraft:inverted");
        // format 26.x : jamais les anciennes clés
        let texte = p.to_string();
        assert!(!texte.contains("\"conditions\"") && !texte.contains("\"functions\"") && !texte.contains("\"condition\":\"minecraft:"));
    }

    #[test]
    fn l_herbe_et_les_fougeres_donnent_orge_ou_seigle_filtres_par_le_biome() {
        // l'herbe : le lin d'abord, puis l'orge ou le seigle ; les fougères : l'orge ou le seigle
        let herbe = pools_ajoutes("minecraft:blocks/short_grass").unwrap();
        assert_eq!(herbe.len(), 2);
        for table in ["minecraft:blocks/fern", "minecraft:blocks/large_fern"] {
            let p = pools_ajoutes(table).unwrap();
            assert_eq!(p.len(), 1, "{table}");
            assert_eq!(p[0], herbe[1]);
        }
        let entrees = herbe[1]["entries"].as_array().unwrap();
        let noms: Vec<&str> = entrees.iter().filter_map(|e| e["name"].as_str()).collect();
        assert_eq!(noms, GRAINES_RUSTIQUES);
        assert_eq!(herbe[1]["condition"]["terms"][0]["chance"], CHANCE_GRAINES_RUSTIQUES);
        assert_eq!(herbe[1]["condition"]["terms"][1]["type"], "minecraft:inverted");
        assert_eq!(herbe[1]["condition"]["terms"][2]["type"], "minecraft:entity_properties");
        assert_eq!(ancien_format(&Value::Array(herbe), "herbe"), None);
        // biomes froids : taïga (0,25 → 4 °C) oui, plaine (0,8 → 12,5 °C) non
        use crate::domaine::{climat::temperature_biome, cultures::biome_froid, reglages::Reglages, saisons::famille_du_biome};
        let r = Reglages::default();
        let moyenne = |b: &str, t: f32| temperature_biome(b, famille_du_biome(b, t), t, &r);
        assert!(biome_froid(moyenne("minecraft:taiga", 0.25)));
        assert!(biome_froid(moyenne("minecraft:snowy_plains", 0.0)));
        assert!(!biome_froid(moyenne("minecraft:meadow", 0.5))); // 8 °C pile : froid par son nom seulement
        assert!(!biome_froid(moyenne("minecraft:plains", 0.8)));
        assert!(!biome_froid(moyenne("minecraft:forest", 0.7)));
        assert!(!biome_froid(moyenne("minecraft:desert", 2.0)));
    }

    #[test]
    fn les_pools_s_ajoutent_sans_effacer_ceux_du_jeu() {
        let tout = |_: &str| true;
        let mut table = json!({"type": "minecraft:entity", "pools": [{"rolls": 1}], "random_sequence": "x"});
        completer_butin("minecraft:entities/fox", &mut table, &tout);
        assert_eq!(table["pools"].as_array().unwrap().len(), 2);
        assert_eq!(table["random_sequence"], "x");
        let mut vide = json!({"type": "minecraft:entity"});
        completer_butin("minecraft:entities/wolf", &mut vide, &tout);
        assert_eq!(vide["pools"].as_array().unwrap().len(), 1);
        let mut autre = json!({"pools": []});
        completer_butin("minecraft:entities/zombie", &mut autre, &tout);
        assert!(autre["pools"].as_array().unwrap().is_empty());
        // un objet absent du registre : son pool n'est pas ajouté, la table du jeu reste entière
        let sans_orge = |n: &str| !n.contains("barley");
        let mut herbe = json!({"pools": [{"rolls": 1}]});
        completer_butin("minecraft:blocks/short_grass", &mut herbe, &sans_orge);
        assert_eq!(herbe["pools"].as_array().unwrap().len(), 2); // celui du jeu et le lin
        let mut fougere = json!({"pools": [{"rolls": 1}]});
        completer_butin("minecraft:blocks/fern", &mut fougere, &sans_orge);
        assert_eq!(fougere["pools"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn chaque_objet_nomme_par_un_butin_du_mod_est_declare() {
        // Objets du mod : les fichiers `horizon/item`, les blocs à graine (`horizon/block`) et les
        // blocs déclarés en code qui ont leur objet (revue S1 du lot D).
        let racine = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/realistic_survival");
        let mut declares: Vec<String> = Vec::new();
        for dossier in ["horizon/item", "horizon/block"] {
            for f in std::fs::read_dir(racine.join(dossier)).unwrap() {
                let nom = f.unwrap().file_name().to_string_lossy().trim_end_matches(".json").to_string();
                declares.push(format!("realistic_survival:{nom}"));
            }
        }
        declares.extend(blocs().iter().filter(|b| b.item).map(|b| b.id.clone()));
        let connu = |n: &str| n.starts_with("minecraft:") || declares.iter().any(|d| d == n);
        let mut noms: Vec<String> = Vec::new();
        for table in [
            "minecraft:blocks/short_grass", "minecraft:blocks/tall_grass", "minecraft:blocks/fern",
            "minecraft:blocks/large_fern", "minecraft:entities/fox", "minecraft:entities/rabbit",
        ] {
            for pool in pools_ajoutes(table).unwrap() {
                noms.extend(noms_du_pool(&pool).iter().map(|s| s.to_string()));
            }
        }
        for f in std::fs::read_dir(racine.join("loot_table/blocks")).unwrap() {
            let texte = std::fs::read_to_string(f.unwrap().path()).unwrap();
            let mut reste = texte.as_str();
            while let Some(i) = reste.find("\"name\": \"") {
                reste = &reste[i + 9..];
                let fin = reste.find('"').unwrap();
                noms.push(reste[..fin].to_string());
                reste = &reste[fin..];
            }
        }
        assert!(noms.iter().any(|n| n == "realistic_survival:straw"));
        for n in &noms {
            assert!(connu(n), "{n} n'est pas déclaré");
        }
    }

    #[test]
    fn le_lapin_laisse_moins_de_fourrure_que_le_loup() {
        let lapin = pools_ajoutes("minecraft:entities/rabbit").unwrap();
        assert_eq!(lapin[0]["entries"][0]["modifier"][0]["count"]["max"], 1);
        let loup = pools_ajoutes("minecraft:entities/wolf").unwrap();
        assert_eq!(loup[0]["entries"][0]["modifier"][0]["count"]["max"], 2);
    }

    #[test]
    fn chaque_objet_sans_usage_visible_a_son_infobulle() {
        // Lot B : une clé traduite, présente dans les deux langues (revue E15).
        let fr: Value = mod_api::serde_json::from_str(include_str!("../../assets/realistic_survival/lang/fr_fr.json")).unwrap();
        let en: Value = mod_api::serde_json::from_str(include_str!("../../assets/realistic_survival/lang/en_us.json")).unwrap();
        // Lot C : objets de l'air et blocs de chauffage.
        for id in [
            // Lot A1, puis les vêtements du lot A2.
            "fur", "flax", "towel", "linen_shirt",
            "linen_trousers", "linen_hat", "linen_boots", "straw_hat", "fur_coat", "fur_hat", "fur_boots",
            "charcoal_filter", "fruit_juice", "rehydration_salts", "salt", "kettle", "rock_salt_ore",
            "filter_mask", "diving_helmet", "air_tank", "air_pump", "fireplace", "stove",
            // Lot E : réserves et élevage.
            "millstone", "cask", "drying_rack", "hay_rack", "bedding", "jar", "flour", "cheese", "salted_meat",
            "salted_fish", "smoked_meat", "smoked_fish", "jerky", "dried_fruit", "preserves",
        ] {
            let cle = infobulle_traduite(&format!("realistic_survival:{id}")).unwrap();
            let cle = format!("infobulle.realistic_survival.{cle}");
            assert!(fr[&cle].is_string() && en[&cle].is_string(), "{cle}");
        }
        assert!(infobulle_traduite("minecraft:bread").is_none());
        // Les lignes de fraîcheur (lot E).
        for cle in ["fraicheur_jours", "fraicheur_moins_d_un_jour", "fraicheur_avarie"] {
            let cle = format!("infobulle.realistic_survival.{cle}");
            assert!(fr[&cle].is_string() && en[&cle].is_string(), "{cle}");
        }
    }

    /// Chaque message que le lot E peut dire existe dans les deux langues.
    #[test]
    fn chaque_message_des_reserves_est_traduit() {
        let fr: Value = mod_api::serde_json::from_str(include_str!("../../assets/realistic_survival/lang/fr_fr.json")).unwrap();
        let en: Value = mod_api::serde_json::from_str(include_str!("../../assets/realistic_survival/lang/en_us.json")).unwrap();
        let source = include_str!("reserves.rs").to_string()
            + include_str!("../domaine/reserves.rs")
            + include_str!("fraicheur.rs")
            + include_str!("serveur.rs");
        let mut cles: Vec<&str> = Vec::new();
        for prefixe in ["\"tonneau_", "\"sechoir_", "\"ratelier_", "\"meule_", "\"reserves_", "\"aliment_"] {
            let mut reste = source.as_str();
            while let Some(i) = reste.find(prefixe) {
                reste = &reste[i + 1..];
                let fin = reste.find('"').unwrap();
                cles.push(&reste[..fin]);
                reste = &reste[fin..];
            }
        }
        assert!(cles.len() > 20, "{cles:?}");
        for cle in cles {
            let cle = format!("message.realistic_survival.{cle}");
            assert!(fr[&cle].is_string() && en[&cle].is_string(), "{cle}");
        }
    }

    #[test]
    fn l_herbe_haute_aussi_et_le_butin_ajoute_une_fourrure_au_plus_par_niveau() {
        assert!(pools_ajoutes("minecraft:blocks/tall_grass").is_some());
        let f = &pools_ajoutes("minecraft:entities/fox").unwrap()[0]["entries"][0]["modifier"][1];
        assert_eq!(f["enchantment"], "minecraft:looting");
        assert_eq!(f["count"]["max"], 1.0);
    }

    #[test]
    fn un_coup_de_serviette_par_seconde_au_plus() {
        let mut t = HashMap::new();
        assert!(accepte(&mut t, 1, 100, 20));
        assert!(!accepte(&mut t, 1, 119, 20));
        assert!(accepte(&mut t, 2, 110, 20));
        assert!(accepte(&mut t, 1, 120, 20));
        // monde rechargé, horloge revenue en arrière : on accepte
        assert!(accepte(&mut t, 1, 5, 20));
    }

    #[test]
    fn la_serviette_retire_quarante_pour_cent_sans_descendre_sous_zero() {
        assert!((apres_serviette(1.0) - 0.6).abs() < 1e-6);
        assert_eq!(apres_serviette(0.3), 0.0);
        assert_eq!(apres_serviette(0.0), 0.0);
    }

    /// Une table de butin au format d'avant 26.x : le jeu la refuse et coupe tout le butin du
    /// serveur (« loot tables unavailable »).
    fn ancien_format(v: &Value, chemin: &str) -> Option<String> {
        match v {
            Value::Object(o) => {
                for (k, x) in o {
                    if matches!(k.as_str(), "conditions" | "functions" | "function") {
                        return Some(format!("{chemin}.{k}"));
                    }
                    if k == "condition" && !x.is_object() && !x.is_array() {
                        return Some(format!("{chemin}.condition"));
                    }
                    if let Some(e) = ancien_format(x, &format!("{chemin}.{k}")) {
                        return Some(e);
                    }
                }
                None
            }
            Value::Array(a) => a.iter().enumerate().find_map(|(i, x)| ancien_format(x, &format!("{chemin}[{i}]"))),
            _ => None,
        }
    }

    #[test]
    fn les_butins_du_mod_sont_au_format_de_26() {
        for (nom, texte) in [
            ("flax", include_str!("../../data/realistic_survival/loot_table/blocks/flax.json")),
            ("kettle", include_str!("../../data/realistic_survival/loot_table/blocks/kettle.json")),
            ("rock_salt_ore", include_str!("../../data/realistic_survival/loot_table/blocks/rock_salt_ore.json")),
            ("barley", include_str!("../../data/realistic_survival/loot_table/blocks/barley.json")),
            ("rye", include_str!("../../data/realistic_survival/loot_table/blocks/rye.json")),
            ("mulch", include_str!("../../data/realistic_survival/loot_table/blocks/mulch.json")),
            ("dead_crop", include_str!("../../data/realistic_survival/loot_table/blocks/dead_crop.json")),
            ("winter_fleece", include_str!("../../data/realistic_survival/loot_table/blocks/winter_fleece.json")),
            ("shade_cloth", include_str!("../../data/realistic_survival/loot_table/blocks/shade_cloth.json")),
            ("millstone", include_str!("../../data/realistic_survival/loot_table/blocks/millstone.json")),
            ("cask", include_str!("../../data/realistic_survival/loot_table/blocks/cask.json")),
            ("drying_rack", include_str!("../../data/realistic_survival/loot_table/blocks/drying_rack.json")),
            ("hay_rack", include_str!("../../data/realistic_survival/loot_table/blocks/hay_rack.json")),
            ("bedding", include_str!("../../data/realistic_survival/loot_table/blocks/bedding.json")),
        ] {
            let v: Value = mod_api::serde_json::from_str(texte).unwrap();
            assert_eq!(ancien_format(&v, nom), None);
            assert!(v["pools"].as_array().is_some_and(|p| !p.is_empty()), "{nom}");
        }
        for bete in ["fox", "rabbit", "wolf"] {
            let pools = pools_ajoutes(&format!("minecraft:entities/{bete}")).unwrap();
            assert_eq!(ancien_format(&Value::Array(pools), bete), None);
        }
        // l'ancien format est bien repéré
        assert!(ancien_format(&json!({"pools": [{"conditions": []}]}), "x").is_some());
        assert!(ancien_format(&json!({"condition": "minecraft:survives_explosion"}), "x").is_some());
    }
}
