//! What goes out when, and Servux' bytes both ways.
use super::*;

fn settings(on: bool, backup: bool) -> Settings {
    Settings { on, backup, refresh: 0.25, timeout: 2.75, rate: 2 }
}
fn compound(e: Vec<(&str, Tag)>) -> Tag {
    Tag::compound(e)
}
fn meta(version: i32) -> Vec<u8> {
    let t = compound(vec![("version", Tag::Int(version)), ("servux", Tag::String("servux-fabric-26.3-0.9.0".into())), ("stackingShulkers", Tag::Byte(1)), ("stackingShulkersMax", Tag::Int(200))]);
    [vec![1], network(t)].concat()
}

#[test]
fn servux_is_asked_only_where_it_is() {
    let mut s = Sync::default();
    s.join(1);
    for t in 1..10 {
        s.tick(t * 50, settings(true, false));
    }
    assert!(s.take().is_empty());
    s.receive("minecraft:register", b"other:x\0servux:tweaks", 500);
    s.tick(550, settings(true, false));
    let out = s.take();
    assert_eq!(out[0], Out::Payload("minecraft:register", b"servux:tweaks".to_vec()));
    assert!(matches!(&out[1], Out::Payload("servux:tweaks", b) if b[0] == 2));
    s.receive("servux:tweaks", &meta(2), 600);
    assert_eq!((s.notes.last(), s.shulkers), (Some(&Note::Connected), (Some(true), Some(99))));
    assert!(s.get(Key::Block([-3, 70, 9]), 600).is_none());
    s.get(Key::Entity(300), 600);
    s.tick(650, settings(true, false));
    let block = [vec![3], pack([-3, 70, 9]).to_be_bytes().to_vec()].concat();
    assert_eq!(s.take(), vec![Out::Payload("servux:tweaks", block), Out::Payload("servux:tweaks", vec![4, 0xac, 2])]);
    let answer = [vec![5], pack([-3, 70, 9]).to_be_bytes().to_vec(), data(compound(vec![("a", Tag::Int(7))]))].concat();
    s.receive("servux:tweaks", &answer, 700);
    assert_eq!(s.get(Key::Block([-3, 70, 9]), 710).map(Tag::Compound).as_ref().and_then(|t| int(t, "a")), Some(7));
    // Switched off: nothing is said (`encodeClientData` is not enabled any more), but the receiver goes.
    s.tick(750, settings(false, false));
    assert_eq!(s.take(), vec![Out::Payload("minecraft:unregister", b"servux:tweaks".to_vec())]);
}

#[test]
fn another_version_is_refused() {
    let mut s = Sync::default();
    s.receive("minecraft:register", b"servux:tweaks", 1);
    s.tick(50, settings(true, false));
    s.take();
    s.receive("servux:tweaks", &meta(3), 60);
    assert_eq!(s.notes, vec![Note::Mismatch(1)]);
    assert!(matches!(&s.take()[0], Out::Payload("servux:tweaks", b) if b[0] == 7));
}

#[test]
fn operators_ask_with_the_games_own_query() {
    let mut s = Sync::default();
    s.join(1);
    s.tick(50, settings(false, true));
    s.get(Key::Entity(5), 60);
    s.get(Key::Entity(5), 70);
    s.tick(100, settings(false, true));
    assert_eq!(s.take(), vec![Out::Query(FIRST_QUERY, Key::Entity(5))]);
    s.query(FIRST_QUERY, &compound(vec![("Health", Tag::Float(1))]), 120);
    assert!(s.op && s.get(Key::Entity(5), 130).is_some());
    // Off: no question at all.
    let mut s = Sync::default();
    s.join(1);
    s.tick(50, settings(false, false));
    s.get(Key::Entity(5), 60);
    s.tick(100, settings(false, false));
    assert!(s.take().is_empty());
}
