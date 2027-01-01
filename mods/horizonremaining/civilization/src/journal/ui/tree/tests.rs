use super::super::progression_tests::{full_tree, notes};
use super::super::tests::{Lang, Paper};
use super::*;
use Skill::*;

const CORD: &str = "civilization:fiber_cord";
const FLAKE: &str = "civilization:flint_flake";
const BLADE: &str = "civilization:flint_blade";
const STICK: &str = "minecraft:stick";

fn link(j: &Journal, from: Skill, to: Skill) -> Option<Link> {
    j.tree
        .links
        .iter()
        .copied()
        .find(|l| j.guides[l.from].skill == Some(from) && j.guides[l.to].skill == Some(to))
}

fn line(j: &Journal, from: Skill, to: Skill) -> &layout::Line {
    j.tree
        .lines
        .iter()
        .find(|l| l.branch.ends == [from, to])
        .unwrap()
}

#[test]
fn a_flake_leads_to_fiber_but_cannot_stand_in_for_a_blade() {
    let start = notes(&[], &[FLAKE], &[]);
    let lead = link(&start, Stone, Cord).unwrap();
    assert_eq!(start.guides[lead.to].topic, "grass");
    let gift = notes(&[BLADE, STICK], &[FLAKE, CORD], &[]);
    assert!(link(&gift, Stone, Haft).is_none());
    assert!(link(&gift, Carve, Haft).is_none());
    assert!(!gift.guides[link(&gift, Cord, Haft).unwrap().to].done);
    let joined = notes(&[], &[BLADE, STICK, CORD, "civilization:flint_knife"], &[]);
    for skill in [Stone, Carve, Cord] {
        assert!(joined.guides[link(&joined, skill, Haft).unwrap().to].done);
    }
    assert!(link(&joined, Haft, Hunt).is_none());
}

#[test]
fn tending_and_cooking_are_parallel_and_borrowed_heat_grants_neither_ignition_nor_a_link() {
    let shared = notes(&[HEARTH], &[], &["heat", "bank"]);
    assert!(shared.nodes().contains(&Fire));
    assert!(link(&shared, Fire, Keep).is_none());
    assert!(link(&shared, Keep, Cook).is_none());
    let lit = notes(&[], &[HEARTH, CORD, "civilization:pyrite"], &["bank"]);
    assert!(link(&lit, Hearth, Fire).is_some());
    assert!(link(&lit, Fire, Keep).is_some());
    assert!(link(&lit, Fire, Cook).is_some());
    assert!(link(&lit, Keep, Cook).is_none());
    assert!(link(&lit, Cord, Fire).is_none());
}

#[test]
fn follow_a_branch_to_the_matching_method_and_back() {
    let mut j = notes(
        &[HEARTH, "civilization:fireboard"],
        &[CORD, "civilization:pyrite"],
        &[],
    );
    j.apply(Action::Tab(Tab::Tree), false);
    j.apply(Action::Node(Cord), false);
    let drill = link(&j, Cord, Fire).unwrap().to;
    j.apply(Action::Trace(drill), false);
    assert_eq!(j.nav.node, Some(Fire));
    assert_eq!(j.guides[j.routes()[j.nav.route]].topic, "drill");
    assert!(!j.guides[drill].done);
    j.apply(Action::Guide(drill), false);
    assert!(!j.nav.expanded);
    j.apply(Action::Back, false);
    assert_eq!(j.routes()[j.nav.route], drill);
    j.apply(Action::Back, false);
    assert_eq!(j.nav.node, Some(Cord));
    assert!(j.book.practice.is_empty());
}

#[test]
fn distinct_actions_do_not_award_unrelated_skills() {
    let mut j = Journal::default();
    j.sync(Book::default(), false);
    let made = &["civilization:bundle_torch", "civilization:straw_mat"];
    assert_eq!(j.sync(notes(&[], made, &[]).book, false), [Light, Gear]);
    let old = notes(&["civilization:raw_hide"], made, &["bank", "butcher"]);
    assert_eq!(j.sync(old.book, false), [Keep, Butcher]);
    assert!(!j.tree.mastered().any(|s| matches!(s, Hunt | Sew)));
    assert!(link(&j, Butcher, Gear).is_none());
}

#[test]
fn resync_preserves_the_method_when_a_new_record_precedes_it() {
    let mut j = notes(&[], &[BLADE], &[]);
    j.apply(Action::Tab(Tab::Tree), false);
    let first = j.guides[j.routes()[0]].method;
    j.sync(notes(&[], &[FLAKE, BLADE], &[]).book, false);
    assert_eq!(j.nav.node, Some(Stone));
    assert_eq!(j.guides[j.routes()[j.nav.route]].method, first);
}

#[test]
fn links_are_unique_directed_and_only_leave_proven_methods() {
    let j = full_tree();
    let mut pairs = Vec::new();
    for l in &j.tree.links {
        let from = j.guides[l.from];
        let to = j.guides[l.to];
        assert!(from.done && to.done);
        let pair = (from.skill.unwrap(), to.skill.unwrap());
        assert!(!pairs.contains(&pair));
        assert!(!pairs.contains(&(pair.1, pair.0)));
        assert_ne!(pair.0, pair.1);
        pairs.push(pair);
    }
    for pair in [
        (Stone, Haft),
        (Cord, Gear),
        (Haft, Hunt),
        (Hunt, Butcher),
        (Butcher, Sew),
        (Fire, Light),
        (Fire, Bind),
    ] {
        assert!(pairs.contains(&pair), "{pair:?}");
    }
    assert!(!pairs.contains(&(Bind, Gear)));
}

#[test]
fn every_visible_connection_can_be_clicked_even_in_a_narrow_journal() {
    let ids = entries().iter().map(|e| e.id.as_str()).collect::<Vec<_>>();
    for code in ["zh_cn", "en_us"] {
        let path = format!("assets/civilization/lang/{code}.json");
        let lang = Lang(mod_api::serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap());
        for mut j in [
            notes(&[], &[], &[]),
            notes(&ids, &[FLAKE, STICK, CORD], &["heat"]),
            full_tree(),
        ] {
            j.names = entries().iter().map(|e| e.name.to_owned()).collect();
            j.icons = vec![None; entries().len()];
            j.apply(Action::Tab(Tab::Tree), false);
            for s in j.nodes() {
                j.apply(Action::Node(s), false);
                let links = j
                    .tree
                    .links
                    .iter()
                    .filter(|l| [l.from, l.to].iter().any(|&i| j.guides[i].skill == Some(s)))
                    .count();
                for (width, height) in [(308., 224.), (372., 244.), (628., 348.)] {
                    let mut p = Page {
                        d: &mut Paper::default(),
                        mouse: [-1., -1.],
                        hits: vec![],
                    };
                    j.draw_tree(&lang, &mut p, [0., 0., width, height]);
                    assert_eq!(
                        p.hits
                            .iter()
                            .filter(|(_, a)| matches!(a, Action::Trace(_)))
                            .count(),
                        links
                    );
                    for (n, &([x, y, w, h], _)) in p.hits.iter().enumerate() {
                        assert!(x >= 0. && y >= 23. && x + w <= width && y + h <= height);
                        for &([u, v, a, b], _) in &p.hits[..n] {
                            assert!(
                                x + w <= u || u + a <= x || y + h <= v || v + b <= y,
                                "overlap on {s:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

fn overview(j: &mut Journal, width: f32, height: f32, code: &str) {
    let path = format!("assets/civilization/lang/{code}.json");
    let lang = Lang(mod_api::serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap());
    j.names = entries().iter().map(|e| e.name.to_owned()).collect();
    j.icons = vec![None; entries().len()];
    let mut p = Page {
        d: &mut Paper::default(),
        mouse: [width / 2., height / 2.],
        hits: vec![],
    };
    j.draw_overview(&lang, &mut p, [0., 0., width, height]);
    assert_eq!(p.hits.len(), 5);
    for &(r, _) in &p.hits {
        assert!(r[0] >= 0. && r[0] + r[2] <= width && r[1] + r[3] <= 22.);
    }
}

#[test]
fn overview_fits_the_whole_plan_but_opens_only_known_cards() {
    for mut j in [
        notes(&[], &[], &[]),
        notes(&[HEARTH, BLADE, STICK], &[CORD], &[]),
        full_tree(),
    ] {
        j.apply(Action::Tab(Tab::Tree), false);
        assert!(j.on_map());
        for (w, h, lang) in [
            (308., 201., "zh_cn"),
            (372., 201., "en_us"),
            (740., 385., "zh_cn"),
        ] {
            overview(&mut j, w, h, lang);
            for skill in Skill::ALL {
                let [x, y, a, b] = j.map.card(skill);
                assert!(x > 0. && y > 22. && x + a < w && y + b < h - 17.);
                for pt in [[x + 1., y + 1.], [x + a - 1., y + b - 1.]] {
                    assert!(j.map.press(pt));
                    assert_eq!(
                        j.map.release(&j.tree, pt),
                        j.tree.known(skill).then_some(skill)
                    );
                }
            }
        }
    }
}

#[test]
fn zoom_drag_and_return_use_the_drawn_position() {
    let mut j = full_tree();
    overview(&mut j, 372., 201., "zh_cn");
    let at = layout::center(Haft);
    let origin = j.map.project(at);
    assert!(!j.map.press([140., 11.]));
    j.map.zoom_at([140., 11.], 2.);
    assert_eq!(j.map.project(at).map(f32::round), origin.map(f32::round));
    j.map.zoom_at(origin, 2.);
    assert_eq!(j.map.project(at).map(f32::round), origin.map(f32::round));
    let [x, y] = origin;
    let end = [x + 66., y + 34.];
    assert!(j.map.press(origin));
    j.map.drag(end);
    assert_eq!(j.map.release(&j.tree, end), None);
    assert_eq!(j.map.project(at).map(f32::round), end.map(f32::round));
    assert!(j.map.press(end));
    j.map.drag(origin);
    assert_eq!(j.map.release(&j.tree, end), None); // Even a round trip was a drag.
    assert!(j.map.press(end));
    let skill = j.map.release(&j.tree, [end[0] + 1., end[1]]).unwrap();
    assert_eq!(skill, Haft);
    let card = j.map.card(Haft);
    j.apply(Action::Node(skill), false);
    assert!(!j.on_map());
    j.apply(Action::Back, false);
    assert!(j.on_map());
    assert_eq!(j.map.card(Haft), card);
    j.apply(Action::Zoom(0), false);
    assert_eq!(j.map.project(at).map(f32::round), origin.map(f32::round));
    j.map_key("down", origin, false);
    let keyboard = j.nav.node;
    j.map_key("enter", origin, false);
    assert!(!j.on_map());
    assert_eq!(j.nav.node, keyboard);
    j.apply(Action::Overview, false);
    assert!(j.on_map());
}

#[test]
fn map_paths_run_forward_with_distinct_tips_and_bypass_other_cards() {
    let j = full_tree();
    assert!(line(&j, Stone, Haft).secondary);
    assert!(!line(&j, Haft, Hunt).secondary);
    assert_eq!(layout::BRANCHES.len(), j.tree.links.len());
    let mut segments: Vec<(bool, f32, f32, f32, [Skill; 2])> = vec![];
    for (i, l) in layout::BRANCHES.iter().enumerate() {
        let [a, b] = l.ends;
        assert!(
            link(&j, a, b).is_some(),
            "{a:?} -> {b:?} has no corresponding method"
        );
        let [w, h] = layout::CARD;
        assert_eq!(l.path[0][0], layout::center(a)[0] + w / 2.);
        assert_eq!(l.path[5][0], layout::center(b)[0] - w / 2.);
        assert!(
            layout::BRANCHES[..i]
                .iter()
                .all(|other| other.ends != l.ends && other.path[5] != l.path[5])
        );
        for pair in l.path.windows(2) {
            let [x, y] = pair[0];
            let [u, v] = pair[1];
            if pair[0] == pair[1] {
                continue;
            }
            assert!(x <= u && (x == u || y == v));
            for skill in Skill::ALL {
                let [cx, cy] = layout::center(skill);
                assert!(
                    u <= cx - w / 2.
                        || x >= cx + w / 2.
                        || y.max(v) <= cy - h / 2.
                        || y.min(v) >= cy + h / 2.,
                    "arrow from {a:?} to {b:?} crosses {skill:?}"
                );
            }
            let (vertical, fixed, start, end) = if x == u {
                (true, x, y.min(v), y.max(v))
            } else {
                (false, y, x, u)
            };
            for &(dir, pos, low, high, ends) in &segments {
                if dir == vertical && start < high && end > low {
                    assert!(
                        (fixed - pos).abs() >= 6.,
                        "{ends:?} too close to {:?}",
                        l.ends
                    );
                }
            }
            segments.push((vertical, fixed, start, end, l.ends));
        }
    }
}

#[test]
fn the_main_view_keeps_new_leads_and_prefers_an_established_route() {
    let board = "civilization:fireboard";
    let spark = "civilization:pyrite";
    let only = notes(&[board, HEARTH], &[CORD, spark], &[]);
    assert!(!line(&only, Cord, Fire).secondary);
    let mut both = notes(&[board], &[CORD, spark, HEARTH], &[]);
    let drill = link(&both, Cord, Fire).unwrap();
    assert!(line(&both, Cord, Fire).secondary && !both.guides[drill.to].done);
    assert!(!line(&both, Hearth, Fire).secondary);
    let bank = link(&both, Fire, Keep).unwrap();
    assert!(!line(&both, Fire, Keep).secondary && !both.guides[bank.to].done);
    both.apply(Action::Tab(Tab::Tree), false);
    both.apply(Action::ShowAllLinks(true), false);
    overview(&mut both, 308., 201., "en_us");
    both.apply(Action::Node(Cord), false);
    both.apply(Action::Trace(drill.to), false);
    both.apply(Action::Overview, false);
    assert!(both.on_map() && both.history.is_empty() && both.map.all_links);
}

#[test]
fn zoom_limits_and_changes_of_view_cancel_unfinished_clicks() {
    let mut j = full_tree();
    overview(&mut j, 372., 201., "en_us");
    let at = j.map.project(layout::center(Haft));
    let normal = j.map.card(Haft)[2];
    assert!(j.map.press(at));
    j.map.zoom_at(at, 100.);
    assert_eq!(j.map.release(&j.tree, at), None);
    assert!((j.map.card(Haft)[2] - normal * 3.).abs() <= 1.);
    j.map.zoom_at(at, -100.);
    assert!((j.map.card(Haft)[2] - normal * 0.6).abs() <= 1.);
    j.apply(Action::Zoom(0), false);
    assert!(j.map.press(at));
    j.sync(full_tree().book, false);
    assert_eq!(j.map.release(&j.tree, at), None);
    assert!(j.map.press(at));
    j.apply(Action::Tab(Tab::Clues), false);
    j.apply(Action::Tab(Tab::Tree), false);
    assert_eq!(j.map.release(&j.tree, at), None);
}

#[test]
fn the_opening_map_allows_skill_names_but_no_undiscovered_methods() {
    let mut j = notes(&[], &[], &[]);
    j.apply(Action::Tab(Tab::Tree), false);
    assert_eq!(j.nodes(), [Stone]);
    assert!(j.tree.links.is_empty());
    assert!(j.tree.lines.iter().all(|l| l.done.is_none()));
    for lang in ["zh_cn", "en_us"] {
        let path = format!("assets/civilization/lang/{lang}.json");
        let mut lang =
            Lang(mod_api::serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap());
        // Fail if hovering an unknown skill attempts to translate any
        // instructions, even if they would end up clipped off screen.
        lang.0.as_object_mut().unwrap().retain(|key, _| {
            !key.contains(".guide.") && !key.contains(".tree.via.") && !key.ends_with(".note")
        });
        overview(&mut j, 372., 221., "zh_cn");
        for s in Skill::ALL.into_iter().filter(|&s| s != Stone) {
            let at = j.map.project(layout::center(s));
            let mut paper = Paper::default();
            let mut page = Page {
                d: &mut paper,
                mouse: at,
                hits: vec![],
            };
            j.draw_overview(&lang, &mut page, [0., 0., 372., 221.]);
            assert!(paper.0.contains(&tr(&lang, s.title())));
            assert!(
                paper
                    .0
                    .iter()
                    .any(|text| text.contains(&tr(&lang, "tree.locked")))
            );
            assert!(j.map.press(at));
            assert_eq!(j.map.release(&j.tree, at), None);
            j.map_key("enter", at, false);
            j.apply(Action::Node(s), false);
            assert!(j.on_map() && j.nav.node == Some(Stone));
        }
    }
    assert!(j.book.records.is_empty() && j.book.practice.is_empty());
    assert_eq!(j.guides.len(), 1);
}

#[test]
fn expanded_map_pans_on_each_axis_and_keeps_its_place_after_a_discovery() {
    let mut j = notes(&[], &[], &[]);
    j.apply(Action::Tab(Tab::Tree), false);
    overview(&mut j, 372., 221., "zh_cn");
    let fit = j.map.card(Stone);
    j.apply(Action::ExpandMap, false);
    let initial = j.map.card(Cord);
    assert!(initial[2] > fit[2] * 1.9);
    assert!(j.map.press([225., 165.]));
    assert_eq!(j.map.release(&j.tree, [225., 65.]), None);
    let after_y = j.map.card(Cord);
    assert_eq!(after_y[0], initial[0]);
    assert_eq!(after_y[1], initial[1] - 100.);
    assert!(j.map.press([220., 120.]));
    assert_eq!(j.map.release(&j.tree, [140., 120.]), None);
    let after_x = j.map.card(Cord);
    assert_eq!(after_x[0], after_y[0] - 80.);
    assert_eq!(after_x[1], after_y[1]);
    j.sync(notes(&[], &[FLAKE], &[]).book, false);
    assert!(j.tree.known(Cord));
    assert_eq!(j.map.card(Cord), after_x);
    assert_eq!(line(&j, Stone, Cord).done, Some(false));
    j.apply(Action::Zoom(0), false);
    assert_eq!(j.map.card(Stone), fit);
}

#[test]
fn both_scrollbars_drag_independently_without_opening_a_node() {
    let mut j = full_tree();
    overview(&mut j, 372., 221., "zh_cn");
    j.map.zoom_at(j.map.center(), 3.);
    let start = j.map.card(Fire);
    for (from, to, axis) in [
        ([370., 112.], [370., 135.], 1),
        ([182., 202.], [208., 202.], 0),
    ] {
        let before = j.map.card(Fire);
        assert!(j.map.press(from));
        j.map.drag(to);
        assert_eq!(j.map.release(&j.tree, to), None);
        let after = j.map.card(Fire);
        assert!(after[axis] < before[axis]);
        assert_eq!(after[1 - axis], before[1 - axis]);
    }
    assert!(j.map.card(Fire)[0] < start[0] && j.map.card(Fire)[1] < start[1]);
}
