use super::Player;
use crate::souls::{self, Souls, far};

const FILE: &str = "storage/a/souls.json";
const ISLANDS: [(&str, usize); 16] = [
    ("Hub", 81), ("Spider's Den", 19), ("Crimson Isle", 29), ("The End", 12), ("The Park", 12), ("Moonglade Marsh", 13), ("The Farming Islands", 20), ("Golemforge", 15),
    ("Deep Caverns", 22), ("Dwarven Mines", 15), ("Jerry's Workshop", 5), ("Dungeon Hub", 7), ("Backwater Bayou", 5), ("Lotus Atoll", 6), ("Torrhus Canyon", 12), ("Critter Safari", 4),
];
const SPAWN: [f64; 3] = [-2.5, 70.0, -69.5];

/// Clicks the soul `at` from `eye`, looking at it.
fn click(souls: &mut Souls, p: &Player, eye: [f64; 3], at: [i32; 3], new: bool) -> bool {
    let to: [f64; 3] = std::array::from_fn(|n| f64::from(at[n]) + 0.5 - eye[n]);
    let away = far(to, [0.0; 3]);
    souls.found(&p.world, eye, to.map(|n| n / away), new)
}
fn plan(souls: &mut Souls, feet: [f64; 3]) {
    (0..60).for_each(|_| souls.track(feet));
}

#[test]
fn every_island_has_its_way() {
    for (name, count) in ISLANDS {
        let mut souls = Souls::default();
        souls.go(name);
        assert_eq!(souls.count(), (0, count), "{name}");
        let feet = souls.missing()[0].map(|n| f64::from(n) + 3.0);
        let mut slowest = std::time::Duration::ZERO;
        for _ in 0..60 {
            let start = std::time::Instant::now();
            souls.track(feet);
            slowest = slowest.max(start.elapsed());
        }
        let (way, plain) = souls.lengths(feet);
        println!("{name}: {count} souls, {way:.0} blocks, {plain:.0} from nearest to nearest, slowest tick {slowest:?}");
        assert!(way <= plain + 0.1, "{name}: {way} {plain}");
        assert!(slowest.as_millis() < 45, "{name} makes the game wait: {slowest:?}");
        assert!(souls.missing().len() == count && souls.next() == Some(souls.missing()[0]), "{name}");
        let end = souls.path()[souls.path().len() - 1];
        assert_eq!(end, souls.next().unwrap().map(|n| f64::from(n) + 0.5));
    }
}

#[test]
fn walking_the_way_finds_them_all() {
    let p = Player::new(640.0, 360.0, 166.0);
    let mut souls = Souls::default();
    souls.at(&p.world, FILE.to_owned());
    souls.go("Hub");
    let mut feet = SPAWN;
    plan(&mut souls, feet);
    let mut walked = 0.0;
    for n in 0..81 {
        let next = souls.next().unwrap();
        for step in 0.. {
            assert!(step < 2000, "soul {n} {next:?} is never reached from {feet:?}");
            assert!(souls.next() == Some(next), "it changes on the way");
            if far(next.map(|n| f64::from(n) + 0.5), feet) < 4.5 {
                break;
            }
            let mut goal = souls.path()[0];
            goal[1] -= 0.5;
            let away = far(goal, feet);
            let part = (4.0 / away).min(1.0);
            feet = std::array::from_fn(|n| feet[n] + (goal[n] - feet[n]) * part);
            walked += away * part;
            souls.track(feet);
        }
        assert!(click(&mut souls, &p, feet, next, true) && !souls.missing().contains(&next));
        assert_eq!(souls.count().0, n + 1);
        souls.track(feet);
    }
    println!("walked {walked:.0} blocks");
    assert!(souls.next().is_none() && souls.path().is_empty() && souls.missing().is_empty());
}

#[test]
fn each_profile_remembers_its_own() {
    let p = Player::new(640.0, 360.0, 166.0);
    let mut souls = Souls::default();
    souls.at(&p.world, FILE.to_owned());
    souls.go("Lotus Atoll");
    let first = souls.missing()[0];
    let beside = first.map(|n| f64::from(n) + 2.0);
    assert!(!click(&mut souls, &p, [900.0; 3], first, true), "none is there");
    assert!(click(&mut souls, &p, beside, first, true) && click(&mut souls, &p, beside, first, false), "found twice is found once");
    assert_eq!(souls.count(), (1, 6));
    souls.at(&p.world, "storage/b/souls.json".to_owned());
    assert_eq!(souls.count(), (0, 6));
    // The game was closed in between.
    let mut souls = Souls::default();
    souls.go("Lotus Atoll");
    souls.at(&p.world, FILE.to_owned());
    assert!(souls.count() == (1, 6) && !souls.missing().contains(&first));
    // Hypixel's menu, for an island the player isn't on.
    assert!(souls.all(&p.world, "The End", true) && !souls.all(&p.world, "Nowhere", true));
    souls.go("The End");
    assert_eq!(souls.count(), (12, 12));
    assert!(souls.all(&p.world, "The End", false) && souls.count() == (0, 12));
    souls.go("Private Island");
    assert!(souls.count() == (0, 0) && souls.missing().is_empty() && souls.here().is_none());
    souls.track(SPAWN);
}

#[test]
fn another_is_chosen_after_a_warp() {
    let mut souls = Souls::default();
    souls.go("Hub");
    plan(&mut souls, SPAWN);
    let next = souls.next();
    souls.track([SPAWN[0] + 1.0, SPAWN[1], SPAWN[2]]);
    assert_eq!(souls.next(), next);
    souls.track([-250.5, 130.0, 45.5]);
    assert_ne!(souls.next(), next);
    souls.rest();
    assert!(souls.next().is_none() && souls.path().is_empty());
}

#[test]
fn what_hypixel_says_of_souls() {
    assert_eq!((souls::said("SOUL! You found a Fairy Soul!"), souls::said("You have already found that Fairy Soul!")), (Some(true), Some(false)));
    assert!(souls::said("[MVP+] Someone: SOUL! You found a Fairy Soul!").is_none());
    assert_eq!((souls::counted("Fairy Souls: 11/12"), souls::counted("Fairy Souls: 0/0"), souls::counted("Fairy Souls")), (Some((11, 12)), None, None));
    assert_eq!((souls::order("/hql souls reset"), souls::order("hql Souls ALL"), souls::order("hql souls")), (Some(false), Some(true), None));
    let path = [[5.0, 70.0, 0.0], [9.0, 70.0, 0.0]];
    assert_eq!(souls::line(&path, [0.0; 3], [1.0, 0.0, 0.0]).len(), 2);
    assert_eq!(souls::label([0, 70, 0], Some((3, 81)), [0.5, 70.5, 10.5]).0, "Fairy Soul (3/81) 10m");
}


#[test]
fn the_menu_of_hypixel_is_believed_when_it_knows_the_same_souls() {
    let p = Player::new(640.0, 360.0, 166.0);
    let mut souls = Souls::default();
    souls.at(&p.world, FILE.to_owned());
    souls.go("Golemforge");
    assert!(souls.count() == (0, 15) && souls.missing().contains(&[-9, 54, -253]) && souls.missing().contains(&[-1, 61, -270]));
    souls.told(&p.world, "Golemforge", (3, 15));
    assert_eq!(souls.count().0, 0);
    souls.told(&p.world, "Gold Mine", (15, 15));
    assert_eq!(souls.count().0, 15);
    // Rebuilt since: it counts those of before, or fewer than are held for found.
    souls.go("Deep Caverns");
    souls.told(&p.world, "Deep Caverns", (21, 21));
    assert_eq!(souls.count(), (0, 22));
    souls.all(&p.world, "Deep Caverns", true);
    souls.told(&p.world, "Deep Caverns", (22, 22));
    assert_eq!(souls.count(), (22, 22));
    souls.told(&p.world, "Deep Caverns", (4, 22));
    assert_eq!(souls.count(), (0, 22));
    // What was clicked stays while the menu agrees.
    let at = souls.missing()[0];
    assert!(click(&mut souls, &p, at.map(|n| f64::from(n) + 2.0), at, true));
    souls.told(&p.world, "Deep Caverns", (4, 22));
    assert_eq!(souls.count().0, 1);
    souls.go("Dwarven Mines");
    souls.told(&p.world, "Dwarven Mines", (12, 12));
    assert_eq!(souls.count(), (15, 15));
}
