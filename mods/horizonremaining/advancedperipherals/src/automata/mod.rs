//! The automata cores: what a turtle that wears one can do.

mod animals;
mod around;
mod charge;
mod hand;
mod points;
mod rules;
mod soul;
mod work;

use std::sync::Arc;

use mod_api::ServerHost;
use mainframe::computers::addon::{PeripheralType, Site, Value, register_peripheral};

use crate::shared::args::Args;
use crate::shared::scan::ENERGY_PER_FUEL;
use crate::shared::{Answer, answer, cooldown, refused, table};
use rules::{DIG, SUCK, USE_ON_ANIMAL, USE_ON_BLOCK, WARP};
use work::work;

const WEAK: &str = "advancedperipherals:weak_automata_core";

/// The functions every core has, and those of its own.
macro_rules! with_weak {
    ($($own:literal),*) => {
        &["getFuelLevel", "getFuelMaxLevel", "getFuelConsumptionRate", "setFuelConsumptionRate", "getDigCooldown", "getSuckCooldown", "getUseOnBlockCooldown",
          "getConfiguration", "lookAtBlock", "lookAtEntity", "digBlock", "useOnBlock", "scanItems", "collectItems", "collectSpecificItem", "feedSoul", "chargeTurtle",
          $($own),*]
    };
}

const WEAKS: &[&str] = with_weak!();
const ENDS: &[&str] = with_weak!("points", "savePoint", "deletePoint", "distanceToPoint", "getWarpCooldown", "estimateWarpCost", "warpToPoint");
const HUSBANDRIES: &[&str] = with_weak!("useOnAnimal", "inspectAnimal", "searchAnimals", "captureAnimal", "releaseAnimal", "getCapturedAnimal");

struct Core {
    kind: &'static str,
    item: &'static str,
    methods: &'static [&'static str],
    /// How far it reaches.
    radius: i32,
    max_rate: u32,
    overpowered: bool,
}

const CORES: [Core; 6] = [
    Core { kind: "weak_automata", item: WEAK, methods: WEAKS, radius: 2, max_rate: 2, overpowered: false },
    Core { kind: "end_automata", item: "advancedperipherals:end_automata_core", methods: ENDS, radius: 4, max_rate: 3, overpowered: false },
    Core { kind: "husbandry_automata", item: "advancedperipherals:husbandry_automata_core", methods: HUSBANDRIES, radius: 4, max_rate: 3, overpowered: false },
    Core { kind: "overpowered_weak_automata", item: "advancedperipherals:overpowered_weak_automata_core", methods: WEAKS, radius: 4, max_rate: 3, overpowered: true },
    Core { kind: "overpowered_end_automata", item: "advancedperipherals:overpowered_end_automata_core", methods: ENDS, radius: 6, max_rate: 4, overpowered: true },
    Core {
        kind: "overpowered_husbandry_automata",
        item: "advancedperipherals:overpowered_husbandry_automata_core",
        methods: HUSBANDRIES,
        radius: 6,
        max_rate: 4,
        overpowered: true,
    },
];

pub fn items() -> impl Iterator<Item = &'static str> {
    CORES.into_iter().map(|core| core.item)
}

pub fn register() {
    for core in CORES {
        register_peripheral(Arc::new(core));
    }
}

/// What a function answers: its value, or nil and why not.
fn told(result: Result<impl Into<Value>, String>) -> Answer {
    result.map_or_else(refused, answer)
}

/// The same, for what has nothing to say but that it was done.
fn done(result: Result<(), String>) -> Answer {
    told(result.map(|()| true))
}

impl PeripheralType for Core {
    fn kind(&self) -> &'static str {
        self.kind
    }
    fn methods(&self) -> &'static [&'static str] {
        self.methods
    }
    fn upgrade(&self) -> Option<&'static str> {
        Some(self.item)
    }

    fn call(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, args: &[Value]) -> Answer {
        let args = Args(args);
        match method {
            "getFuelLevel" => answer(site.turtle.as_ref().map_or(0, |t| t.fuel)),
            "getFuelMaxLevel" => answer(site.turtle.as_ref().map_or(0, |t| t.fuel_limit)),
            "getFuelConsumptionRate" => answer(work::rate(site)),
            "setFuelConsumptionRate" => done(work::set_rate(site, self, args.whole(0)?)),
            "getDigCooldown" => answer(cooldown::left(site, DIG.name) as f64),
            "getSuckCooldown" => answer(cooldown::left(site, SUCK.name) as f64),
            "getUseOnBlockCooldown" => answer(cooldown::left(site, USE_ON_BLOCK.name) as f64),
            "getConfiguration" => answer(self.configuration()),
            "lookAtBlock" => told(around::look_at_block(host, site)),
            "lookAtEntity" => told(around::look_at_entity(host, site)),
            "digBlock" => done(work(host, site, self, DIG, 1, |host, site| hand::dig(host, site, self))),
            "useOnBlock" => done(work(host, site, self, USE_ON_BLOCK, 1, |host, site| hand::use_on_block(host, site, self))),
            "scanItems" => answer(around::scan_items(host, site, self)),
            "collectItems" => self.collect(host, site, None, args.maybe(0, Args::whole)?),
            "collectSpecificItem" => self.collect(host, site, Some(&args.text(0)?), args.maybe(1, Args::whole)?),
            "feedSoul" => match soul::feed_soul(host, site) {
                Ok(how) => Ok(vec![true.into(), how.into()]),
                Err(why) => refused(why),
            },
            "chargeTurtle" => {
                let most = args.maybe(0, Args::whole)?.map_or(u32::MAX, |n| n.max(0) as u32);
                told(charge::charge(host, site, most))
            }
            _ if self.methods == ENDS => self.end(host, site, method, &args),
            _ => self.husbandry(host, site, method),
        }
    }
}

impl Core {
    fn configuration(&self) -> Value {
        table([("interactionRadius", self.radius.into()), ("maxFuelConsumptionRate", self.max_rate.into()), ("energyToFuelRate", ENERGY_PER_FUEL.into())])
    }

    fn collect(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, kind: Option<&str>, count: Option<i32>) -> Answer {
        let most = count.map_or(u32::MAX, |n| n.max(0) as u32);
        done(work(host, site, self, SUCK, 1, |host, site| around::collect(host, site, self, kind, most)))
    }

    fn end(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, args: &Args<'_>) -> Answer {
        match method {
            "points" => return answer(points::list(site)),
            "getWarpCooldown" => return answer(cooldown::left(site, WARP.name) as f64),
            _ => {}
        }
        let name = args.text(0)?;
        match method {
            "savePoint" => done(points::save(site, &name)),
            "deletePoint" => done(points::delete(site, &name)),
            "distanceToPoint" => told(points::far(site, &name)),
            "estimateWarpCost" => told(points::estimate(site, self, &name)),
            _ => done(points::warp(host, site, self, &name)),
        }
    }

    fn husbandry(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str) -> Answer {
        match method {
            "useOnAnimal" => {
                let used = around::animal_ahead(host, site).and_then(|animal| work(host, site, self, USE_ON_ANIMAL, 1, |host, site| hand::use_on_entity(host, site, self, animal)));
                used.map_or_else(refused, |()| Ok(vec![true.into(), "SUCCESS".into()]))
            }
            "inspectAnimal" => told(animals::inspect(host, site)),
            "searchAnimals" => answer(around::animals(host, site, self)),
            "captureAnimal" => done(animals::capture(host, site, self)),
            "releaseAnimal" => done(animals::release(host, site)),
            _ => told(animals::look(site)),
        }
    }
}
