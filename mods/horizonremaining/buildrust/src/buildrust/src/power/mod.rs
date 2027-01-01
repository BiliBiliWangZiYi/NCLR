//! Minecraft Joules in a machine (`PowerProvider`).

pub use rekkit_core::pipe::mj::{due, Config, Power};

/// What the machine `block` takes, if it runs on MJ: the arguments of its `configure` call.
pub fn config(block: &str) -> Option<Config> {
    use crate::energy::engine::Kind;
    let machine = match block.strip_prefix("buildrust:")? {
        "builder" => Config::new(25.0, 25.0, 25.0, 25.0),
        "filler" => Config {
            loss_every: 40,
            ..Config::new(25.0, 50.0, 25.0, 100.0).losing(25.0)
        },
        "laser" => Config::new(25.0, 25.0, 25.0, 1_000.0),
        "mining_well" => Config::new(1.0, 25.0, 25.0, 1_000.0),
        "pump" => Config::new(1.0, 10.0, 10.0, 100.0),
        // While it digs; `QUARRY_FRAME` while it builds its frame.
        "quarry" => Config::new(30.0, 500.0, 50.0, 15_000.0),
        "refinery" => Config::new(25.0, 100.0, 25.0, 1_000.0),
        "pipe_items_wood" | "pipe_items_emerald" => Config::new(1.0, 64.0, 1.0, 64.0).losing(64.0),
        "pipe_items_obsidian" => Config::new(1.0, 64.0, 1.0, 256.0).losing(1.0),
        "pipe_liquids_wood" | "pipe_liquids_emerald" => {
            Config::new(1.0, 100.0, 1.0, 250.0).losing(1.0)
        }
        "pipe_power_wood" => Config::new(2.0, 1_000.0, 1.0, 1_000.0),
        _ => return Kind::from_id(block).map(Kind::config),
    };
    Some(machine)
}

pub const QUARRY_FRAME: Config = Config::new(25.0, 100.0, 25.0, 15_000.0);

/// The latency `configure` gives a machine whose work is its `doWork` (`PowerProvider.update`): one run per this many
/// ticks. 0 for the rest: their work is in their own tick, or the latency is 0 (engines).
pub fn latency(block: &str) -> i64 {
    match block {
        "buildrust:builder" => 10,
        "buildrust:filler" => 20,
        "buildrust:pipe_items_obsidian" => 25,
        "buildrust:pipe_items_wood"
        | "buildrust:pipe_items_emerald"
        | "buildrust:pipe_liquids_wood"
        | "buildrust:pipe_liquids_emerald" => 50,
        _ => 0,
    }
}
