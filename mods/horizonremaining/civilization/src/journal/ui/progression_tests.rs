use super::demo::Lesson;
use super::*;
use crate::hearth::cooking::{SPIT, STONE};
use mod_api::serde_json;
const FLINT: &str = "minecraft:flint";
const PEBBLE: &str = "civilization:quartzite_pebble";
const FLAKE: &str = "civilization:flint_flake";
const BOW: &str = "civilization:fire_bow";
const PYRITE: &str = "civilization:pyrite";
const CORD: &str = "civilization:fiber_cord";
const PORK: &str = "minecraft:porkchop";

pub(super) fn notes(seen: &[&str], made: &[&str], practice: &[&str]) -> Journal {
    let mut j = Journal::default();
    for &id in seen {
        j.book.records.insert(id.into(), 1);
    }
    for &id in made {
        j.book.records.insert(id.into(), 2);
    }
    j.book.practice = practice.iter().map(|s| s.to_string()).collect();
    j.show();
    j.debug = false;
    j
}
fn has(j: &Journal, topic: &str) -> bool {
    j.guides.iter().any(|g| g.topic == topic)
}

#[test]
fn discoveries_require_a_newly_completed_skill() {
    let mut j = Journal::default();
    assert!(j.sync(Book::default(), false).is_empty());
    // Holding the tool and having the materials can reveal a clue, not mastery.
    let seen = &[FLINT, PEBBLE, FLAKE, CORD];
    assert!(j.sync(notes(seen, &[], &[]).book, true).is_empty());
    assert_eq!(j.sync(notes(seen, &[CORD], &[]).book, false), [Skill::Cord]);
    assert!(j.sync(notes(seen, &[CORD], &[]).book, false).is_empty());
    let made = &[CORD, FLAKE, "civilization:flint_knife"];
    assert_eq!(
        j.sync(
            notes(
                seen,
                made,
                &["drill", "bank", "spit/minecraft:cooked_porkchop"]
            )
            .book,
            false
        ),
        [
            Skill::Stone,
            Skill::Haft,
            Skill::Fire,
            Skill::Keep,
            Skill::Cook
        ]
    );
    // A second technique in the same branch adds a route, not another toast.
    let more = &[
        "drill",
        "spark/civilization:pyrite",
        "bank",
        "carry",
        "spit/minecraft:cooked_porkchop",
        "plate/minecraft:cooked_porkchop",
    ];
    assert!(j.sync(notes(seen, made, more).book, false).is_empty());
}

#[test]
fn login_is_silent_even_if_the_journal_was_opened_before_sync() {
    let mut j = Journal::default();
    j.show();
    assert!(
        j.sync(notes(&[], &[CORD, FLAKE], &["drill"]).book, false)
            .is_empty()
    );
    assert_eq!(
        j.sync(notes(&[], &[CORD, FLAKE], &["drill", "bank"]).book, false),
        [Skill::Keep]
    );
    let mut new_player = Journal::default();
    assert_eq!(
        new_player.sync(notes(&[], &[FLAKE], &[]).book, true),
        [Skill::Stone]
    );
}

#[test]
fn empty_start_and_scoped_answer_cannot_reveal_or_unlock_items() {
    let mut j = notes(&[], &[], &[]);
    assert_eq!(j.nodes(), [Skill::Stone]);
    assert!(j.visible().is_empty());
    assert_eq!(j.guides.len(), 1);
    j.apply(Action::Tab(Tab::All), false);
    assert_eq!(j.nav.tab, Tab::Mine);
    j.apply(Action::Tab(Tab::Clues), false);
    j.apply(Action::Demo(Lesson::Stone), false);
    assert!(j.player.is_none());
    j.apply(Action::Answer, false);
    j.apply(Action::Demo(Lesson::Stone), false);
    assert!(j.player.is_some());
    j.demo_key("escape");
    j.apply(Action::Select(index(FLINT).unwrap()), false);
    assert_eq!(j.nav.tab, Tab::Clues);
    assert!(j.selected.is_none());
    assert!(j.book.records.is_empty() && j.book.practice.is_empty());
}
#[test]
fn one_primary_input_is_not_a_technology_tree() {
    let mut j = notes(&["minecraft:stick"], &[], &[]);
    assert_eq!(j.visible(), [index("minecraft:stick").unwrap()]);
    assert!(!has(&j, "skewer") && !has(&j, "bow") && !has(&j, "digging"));
    j.jump(index(BOW).unwrap());
    assert_eq!(j.selected, index("minecraft:stick"));
    assert!(j.choices().is_empty());
    let mut j = notes(&[HEARTH], &[], &[]);
    j.select(index(HEARTH), false);
    assert!(j.lessons().is_empty() && j.choices().is_empty());
    assert!(has(&j, "ignite") && !has(&j, "drill"));
    assert!(!j.nodes().contains(&Skill::Cook));
}
#[test]
fn a_gift_is_not_mastery_and_alternate_hammers_stay_hidden() {
    let mut j = notes(&[FLINT, PEBBLE, "civilization:flint_crude_axe"], &[], &[]);
    assert!(has(&j, "split"));
    assert!(!j.guides.iter().any(|g| g.done));
    assert!(j.lessons() == [Lesson::Stone]);
    assert!(j.choices().is_empty());
    j = notes(&[FLINT, PEBBLE], &[FLAKE], &[]);
    j.select(index(FLAKE), false);
    assert_eq!(j.choices().len(), 1);
    assert_eq!(j.alternatives[1], 1);
    j.apply(Action::Link(index(PEBBLE).unwrap(), 1, 2), true);
    assert_eq!(j.alternatives[1], 1);
    assert!(!j.can_link("civilization:basalt_chunk"));
}
#[test]
fn whittling_uses_two_crafting_slots_and_requires_a_cutting_tool() {
    use crate::tools::{FLAKE_IDS, KNIFE_IDS};
    let wood = "civilization:firewood";
    let stick = "minecraft:stick";
    for &tool in FLAKE_IDS.iter().chain(KNIFE_IDS) {
        let j = notes(&[wood, tool, stick], &[], &[]);
        let guide = j.guides.iter().find(|g| g.topic == "whittle").unwrap();
        assert!(guide.ready && !guide.done);
        let m = guide.recipe().unwrap();
        assert!(m.crafting());
        assert_eq!(m.grid(), [Some((0, 1)), Some((1, 1)), None, None]);
        assert!(m.inputs[0].has(wood) && m.inputs[1].has(tool));
        assert!(m.outputs[0].has(stick));
        assert_eq!(m.outputs[0].count, 1);
    }
    let axe = notes(&[wood, "civilization:flint_crude_axe"], &[], &[]);
    assert!(!has(&axe, "whittle"));
    let crafted = notes(&[wood, FLAKE], &[stick], &[]);
    assert!(
        crafted
            .guides
            .iter()
            .any(|g| g.topic == "whittle" && g.done)
    );
}

#[test]
fn answers_distinguish_the_tool_from_the_workpiece_in_both_languages() {
    let wood = "civilization:firewood";
    let mut j = notes(
        &[wood, "civilization:obsidian_flake", FLINT, PEBBLE],
        &[],
        &[],
    );
    j.names = entries().iter().map(|e| e.id.clone()).collect();
    for lang in ["zh_cn", "en_us"] {
        let path = format!("assets/civilization/lang/{lang}.json");
        let text: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        for (topic, tool) in [("whittle", "civilization:obsidian_flake"), ("knap", PEBBLE)] {
            let g = *j.guides.iter().find(|g| g.topic == topic).unwrap();
            let key = format!("journal.civilization.guide.{topic}.answer");
            let answer = j.format_guide(g, "answer", text[key].as_str().unwrap().into());
            assert!(answer.contains(tool), "{answer}");
            assert!(!answer.contains('{'), "{answer}");
        }
    }
}
#[test]
fn older_bow_and_meat_ranks_do_not_invent_a_method() {
    let old = notes(&[], &[BOW, "minecraft:cooked_porkchop"], &[]);
    assert!(!old.guides.iter().any(|g| g.done));
    let craft = notes(&[], &[BOW], &["craft/civilization:fire_bow"]);
    assert!(
        !craft
            .guides
            .iter()
            .any(|g| g.skill == Some(Skill::Fire) && g.done)
    );
    let new = notes(&[HEARTH], &[PYRITE], &[]);
    assert!(new.guides.iter().any(|g| g.topic == "spark" && g.done));
    assert!(!has(&new, "drill"));
    let both = notes(&[HEARTH, BOW], &[PYRITE], &["drill"]);
    assert_eq!(
        both.guides
            .iter()
            .filter(|g| g.done && g.skill == Some(Skill::Fire))
            .count(),
        2
    );
    assert_eq!(
        both.nodes().iter().filter(|&&s| s == Skill::Fire).count(),
        1
    );
}
#[test]
fn a_shared_hearth_supports_cooking_without_ignition_credit() {
    let mut j = notes(
        &[HEARTH, PORK, SPIT, STONE],
        &["minecraft:cooked_porkchop"],
        &["spit/minecraft:cooked_porkchop"],
    );
    let learned: Vec<_> = j
        .guides
        .iter()
        .filter(|g| g.done)
        .map(|g| g.topic)
        .collect();
    assert_eq!(learned, ["spit"]);
    j.select(index(HEARTH), true);
    assert_eq!(j.choices().len(), 1);
    assert_eq!(j.choices()[0].action, "spit");
    let lesson = j.lessons()[0];
    j.apply(Action::Demo(lesson), false);
    let hidden = methods()
        .iter()
        .position(|m| m.action == "spit" && !m.inputs[0].has(PORK))
        .unwrap();
    j.apply(Action::Demo(Lesson::Recipe(hidden)), false);
    assert!(j.player.is_some());
    assert!(j.book.practice.len() == 1);
}
pub(super) fn full_tree() -> Journal {
    let ids = entries().iter().map(|e| e.id.as_str()).collect::<Vec<_>>();
    // Seeing everything must not confer a single skill.
    let mut j = notes(&ids, &[], &[]);
    assert!(!j.guides.iter().any(|g| g.done));
    for m in methods() {
        let product = &m.outputs[0].ids[0];
        if matches!(m.action, "hits" | "craft" | "cut") || m.cooking() {
            j.book.records.insert(product.clone(), 2);
        }
        if m.cooking()
            || matches!(
                m.action,
                "bond" | "process" | "scrape" | "angle" | "spearfish"
            )
        {
            j.book.practice.insert(format!("{}/{product}", m.action));
        }
    }
    j.book.records.insert(PYRITE.into(), 2);
    for technique in [
        "drill", "bank", "carry", "borrow", "hunt", "butcher", "coat",
    ] {
        j.book.practice.insert(technique.to_owned());
    }
    j.show();
    j.apply(Action::Tab(Tab::Tree), false);
    j
}

#[test]
fn the_full_tree_groups_methods_by_the_skill_they_prove() {
    use Skill::*;
    let mut j = full_tree();
    assert_eq!(j.nodes(), Skill::ALL);
    for (skill, variants) in [
        (Stone, 11),
        (Cord, 1),
        (Carve, 1),
        (Haft, 7),
        (Hearth, 1),
        (Fire, 2),
        (Keep, 3),
        (Cook, 27),
        (Light, 4),
        (Hunt, 5),
        (Butcher, 8),
        (Fish, 8),
        (Bind, 17),
        (Gear, 6),
        (Sew, 9),
    ] {
        j.apply(Action::Node(skill), false);
        let routes = j.routes();
        assert_eq!(routes.len(), variants, "{skill:?}");
        assert!(routes.iter().all(|&i| j.guides[i].done));
    }
}

#[test]
fn back_restores_the_exact_tree_route_and_note() {
    let mut j = notes(&[FLINT, PEBBLE], &[FLAKE, CORD, PYRITE], &["bank", "carry"]);
    j.apply(Action::Tab(Tab::Tree), false);
    j.apply(Action::Node(Skill::Keep), false);
    j.turn(1);
    let route = j.routes()[1];
    j.apply(Action::Guide(route), false);
    j.jump(index(CORD).unwrap());
    j.apply(Action::Back, false);
    assert!(j.nav.expanded);
    assert_eq!(j.nav.guide, route);
    j.apply(Action::Back, false);
    assert_eq!(j.nav.tab, Tab::Tree);
    assert_eq!(j.nav.node, Some(Skill::Keep));
    assert_eq!(j.nav.route, 1);
}
#[test]
fn both_languages_cover_every_generated_question() {
    let mut topics = std::collections::BTreeSet::new();
    let mut leads = std::collections::BTreeSet::new();
    let ids: Vec<_> = entries().iter().map(|e| e.id.as_str()).collect();
    let mut collect = |j: Journal| {
        for g in j.guides {
            topics.insert(g.topic);
            if g.skill.is_some() && !g.done {
                leads.insert(g.topic);
            }
        }
    };
    for &id in &ids {
        collect(notes(&[id], &[], &[]));
    }
    collect(notes(&ids, &[], &["heat", "carry", "borrow"]));
    collect(notes(&ids, &[FLAKE], &["bank"]));
    collect(notes(&[PEBBLE], &[FLINT], &["heat"]));
    for lang in ["zh_cn", "en_us"] {
        let path = format!("assets/civilization/lang/{lang}.json");
        let text: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        for topic in &leads {
            let key = format!("journal.civilization.tree.lead.{topic}");
            assert!(text[&key].is_string(), "{lang} {key}");
        }
        for topic in &topics {
            for part in ["title", "hint", "answer"] {
                let key = format!("journal.civilization.guide.{topic}.{part}");
                assert!(
                    text[&key].as_str().is_some_and(|s| !s.is_empty()),
                    "{lang} {key}"
                );
            }
        }
        assert!(topics.len() >= 36, "{topics:?}");
    }
}

#[test]
fn sleep_shelter_and_sealing_have_separate_clues_before_crafting() {
    let topics = [
        ("sleep", "civilization:straw_mat"),
        ("shelter", "civilization:shelter"),
        ("seal", "civilization:waterproof_glue"),
    ];
    let mut seen = vec![
        CORD,
        "civilization:plant_fiber",
        "civilization:firewood",
        "civilization:animal_fat",
    ];
    let early = notes(&seen, &[], &[]);
    seen.extend(["civilization:tinder_nest", "civilization:hide_glue"]);
    let ready = notes(&seen, &[], &[]);
    let crafted = notes(&seen, &topics.map(|(_, id)| id), &[]);
    for (topic, id) in topics {
        let find = |j: &Journal| j.guides.iter().copied().find(|g| g.topic == topic).unwrap();
        let g = find(&early);
        assert!(g.recipe().unwrap().outputs[0].has(id));
        assert!(!g.ready && !g.done && !early.can_link(id));
        assert!(find(&ready).ready && !find(&ready).done);
        assert!(find(&crafted).done);
    }
}

#[test]
fn hide_bedding_uses_one_nest_and_the_same_hide_that_can_roof_a_shelter() {
    let hide = "civilization:raw_hide";
    let nest = "civilization:tinder_nest";
    let mat = "civilization:hide_mat";
    let j = notes(&[CORD, hide, "civilization:firewood"], &[], &[]);
    let lead = j.guides.iter().find(|g| g.topic == "hide_mat").unwrap();
    assert!(!lead.ready && !lead.done);
    assert!(j.guides.iter().any(|g| g.topic == "shelter" && g.ready));
    let j = notes(&[CORD, hide, nest], &[mat], &[]);
    assert!(j.guides.iter().any(|g| g.topic == "hide_mat" && g.done));
    assert!(!j.guides.iter().any(|g| g.topic == "sleep" && g.done));
}

#[test]
fn glue_and_butchery_need_firsthand_evidence() {
    let spear = "civilization:flint_spear";
    let parts = [
        "civilization:flint_spearhead",
        "civilization:hardened_handle",
        "civilization:sinew",
        "civilization:waterproof_glue",
        "civilization:carcass",
        FLAKE,
    ];
    let mut j = notes(&parts, &[spear], &[]);
    j.select(index(spear), false);
    assert_eq!(j.choices().len(), 1);
    assert!(
        j.guides
            .iter()
            .any(|g| g.topic == "bond" && g.ready && !g.done)
    );
    assert!(!j.guides.iter().any(|g| g.done && g.topic == "butcher"));
    j = notes(
        &parts,
        &[spear],
        &["bond/civilization:flint_spear", "butcher"],
    );
    j.select(index(spear), false);
    assert_eq!(j.choices().len(), 2);
    j.turn(1);
    assert_eq!(j.alternatives, [0, 1, 2, 2]);
    assert!(j.guides.iter().any(|g| g.topic == "butcher" && g.done));
}

#[test]
fn catches_require_the_right_method_and_species() {
    let rod = "civilization:primitive_fishing_rod";
    let spear = "civilization:bone_harpoon";
    let seen = [
        rod,
        spear,
        "civilization:river_clam",
        "minecraft:salmon",
        "minecraft:cod",
    ];
    let gift = notes(&seen, &[], &["hunt"]);
    for action in ["angle", "spearfish"] {
        let leads: Vec<_> = gift.guides.iter().filter(|g| g.topic == action).collect();
        assert_eq!(leads.len(), 1);
        assert!(leads[0].ready && !leads[0].done);
    }
    let caught = notes(
        &seen,
        &[],
        &["angle/minecraft:salmon", "spearfish/minecraft:cod"],
    );
    for m in methods()
        .iter()
        .filter(|m| matches!(m.action, "angle" | "spearfish"))
    {
        assert_eq!(
            caught.book.published(m),
            (m.action == "angle") == m.outputs[0].has("minecraft:salmon")
        );
    }
    assert!(
        !caught
            .guides
            .iter()
            .any(|g| g.done && g.skill == Some(Skill::Hunt))
    );
    assert_eq!(
        caught
            .guides
            .iter()
            .filter(|g| g.skill == Some(Skill::Fish))
            .count(),
        2
    );
}

#[test]
fn the_shell_route_needs_neither_a_land_kill_nor_a_bone() {
    let shell = "civilization:clam_shell";
    let hook = "civilization:shell_hook";
    let rod = "civilization:primitive_fishing_rod";
    let mut j = notes(&[shell, FLAKE, CORD, "minecraft:stick"], &[hook], &[]);
    let g = j.guides.iter().find(|g| g.topic == "rod").unwrap();
    assert!(g.ready && !g.done);
    let m = g.recipe().unwrap();
    assert!(m.outputs[0].has(rod));
    assert_eq!(m.inputs[0].ids[j.preferred(&m.inputs[0])], hook);
    assert!(!m.inputs[0].has("civilization:wooden_hook"));
    j.select(index(hook), false);
    assert_eq!(j.choices().len(), 1);
    assert!(j.choices()[0].inputs[0].has(shell));
}

#[test]
fn an_ordinary_torch_does_not_teach_treatment() {
    let torch = crate::paleo::lighting::TORCH;
    let seen = ["minecraft:stick", CORD, "civilization:resin"];
    let book = notes(&seen, &[torch], &[]);
    assert!(book.guides.iter().any(|g| g.topic == "torch" && g.done));
    assert!(book.guides.iter().any(|g| g.topic == "coat" && !g.done));
    let treated = notes(&seen, &[torch], &["coat"]);
    assert!(treated.guides.iter().any(|g| g.topic == "coat" && g.done));
}
