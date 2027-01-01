// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
use super::*;

#[test]
fn the_computers_are_not_waited_for_from_inside() {
    let outer = Inside::enter();
    assert!(outer.is_some());
    assert!(Inside::enter().is_none(), "a second time, on the same thread");
    assert!(std::thread::spawn(|| Inside::enter().is_some()).join().unwrap(), "another thread waits its turn");
    drop(outer);
    assert!(Inside::enter().is_some());
}

#[test]
fn an_anchor_holds_the_chunk_its_turtle_is_in() {
    const HERE: &str = "minecraft:overworld";
    let mut held = HashMap::new();
    let at = |x| HashMap::from([(7, (HERE, [x, 0]))]);
    assert_eq!(hold(&mut held, &at(1), 0), [(HERE.to_string(), [1, 0], 7, true)]);
    assert_eq!(hold(&mut held, &at(1), 1), [], "once");
    let crossed = hold(&mut held, &at(2), 2);
    assert_eq!(crossed, [(HERE.to_string(), [2, 0], 7, true), (HERE.to_string(), [1, 0], 7, false)], "the new one first");
    assert_eq!(hold(&mut held, &HashMap::new(), 3), [(HERE.to_string(), [2, 0], 7, false)], "off, or gone");
    // From before the world closed: it's kept while its turtle loads, and no longer.
    held.insert(7, Held { dimension: HERE.into(), chunk: [2, 0], until: Some(100) });
    assert_eq!(hold(&mut held, &HashMap::new(), 50), []);
    assert_eq!(hold(&mut held.clone(), &at(2), 60), [], "it took it on");
    assert_eq!(hold(&mut held, &HashMap::new(), 100).len(), 1);
    assert!(held.is_empty());
}

#[test]
fn saved_stack_records_preserve_components_and_read_old_saves() {
    let mut written = Stack::new("minecraft:diamond_pickaxe".into(), 1, 1);
    let legacy = stack_record(&written).unwrap();
    assert_eq!(read_stack(&legacy.split_whitespace().collect::<Vec<_>>()), Some(written.clone()));

    written.components.insert("minecraft:damage".into(), mod_api::Tag::Int(15));
    let record = stack_record(&written).unwrap();
    assert_eq!(read_stack(&record.split_whitespace().collect::<Vec<_>>()), Some(written));
}

#[test]
fn sides_follow_the_computers_facing() {
    assert_eq!(side_dir("front", Direction::North), Some(Direction::North));
    assert_eq!(side_dir("back", Direction::North), Some(Direction::South));
    assert_eq!(side_dir("left", Direction::North), Some(Direction::West));
    assert_eq!(side_dir("right", Direction::North), Some(Direction::East));
    assert_eq!(side_dir("left", Direction::East), Some(Direction::North));
    assert_eq!(side_dir("top", Direction::West), Some(Direction::Up));
    assert_eq!(side_dir("middle", Direction::West), None);
}

#[test]
fn a_neighbour_reads_the_side_facing_it() {
    let pos = [5, 6, 7];
    let mut out = [0u8; 6];
    out[dir_index(Direction::East)] = 9;
    set_outputs("minecraft:overworld", pos, out);
    // Another level at the same coordinates has its own outputs.
    assert_eq!(output_signal("minecraft:the_nether", pos, Direction::East), 0);
    // A wire east of the computer reads our east face.
    assert_eq!(output_signal("minecraft:overworld", pos, Direction::East), 9);
    assert_eq!(output_signal("minecraft:overworld", pos, Direction::West), 0);
    set_outputs("minecraft:overworld", pos, [0; 6]);
}
