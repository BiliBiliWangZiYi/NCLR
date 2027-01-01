//! The redstone relay family: the upstream block that *answers* `computercraft:peripheral`.
//!
//! Pure: no host, no world. [`Relay`] is the answering peripheral; `lib.rs` implements the pinned
//! [`Peripheral`](crate::peripheral::Peripheral) trait over it and registers `redstone_relay`.
//! Everything here is read from the artefact's own class and shipped data — see `FINDINGS.md` §10.
//!
//! `javap -p -c RedstoneRelayPeripheral.class` shows `getType()` returning the literal
//! `redstone_relay` and no Lua methods of its own: the ten inherited `RedstoneMethods` functions
//! (thirteen Lua names, counting the `Analogue` aliases) take a `ComputerSide`, which the shared
//! capability handler is never told which computer or side asked it. They are therefore recorded
//! `blocked(no-computer-side-redstone-access)`, not invented with placeholder answers. This is the
//! same artefact-wins rule the speaker correction (0.2.7) and the printer's absent
//! `startPrint`/`getPaper` (0.2.8) established.

use crate::runtime::{LuaValue, TERM_LINES, TERM_WIDTH, Terminal};

/// The type name the relay answers (`RedstoneRelayPeripheral.getType()`'s own string constant).
pub const RELAY_TYPE: &str = "computercraft:redstone_relay";

/// The upstream block, by id.
pub const RELAY_BLOCK: &str = "computercraft:redstone_relay";

/// The same block, by registrar path.
pub const PATH: &str = "redstone_relay";

/// The artefact's exact Lua method names, in `javap -p RedstoneMethods.class` order with the
/// three `@LuaFunction` aliases the class declares. `getType` is the wrapper's built-in.
pub const METHODS: [&str; 13] = [
    "setOutput",
    "getOutput",
    "getInput",
    "setAnalogOutput",
    "setAnalogueOutput",
    "getAnalogOutput",
    "getAnalogueOutput",
    "getAnalogInput",
    "getAnalogueInput",
    "setBundledOutput",
    "getBundledOutput",
    "getBundledInput",
    "testBundledInput",
];

/// Whether `block` (a block id) is this port's redstone relay.
#[must_use]
pub fn is_relay(block: &str) -> bool {
    block == RELAY_BLOCK
}

/// The registrar path of `block`, when it is this port's relay.
#[must_use]
pub fn path(block: &str) -> Option<&'static str> {
    (block == RELAY_BLOCK).then_some(PATH)
}

/// The relay block, as a peripheral handler.
#[derive(Debug, Default)]
pub struct Relay;

impl Relay {
    /// A relay handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// The one type the artefact answers for a relay.
    #[must_use]
    pub fn peripheral_type(&self) -> String {
        RELAY_TYPE.to_owned()
    }

    /// No methods are answerable: the artefact's redstone methods need a `ComputerSide` the
    /// capability handler is not told.
    #[must_use]
    pub fn methods(&self) -> Vec<String> {
        Vec::new()
    }

    /// The relay refuses every method. `getType`/`getNames` are the wrapper's built-ins and never
    /// reach here.
    #[must_use]
    pub fn answer(
        &self,
        _method: &str,
        _arguments: &[LuaValue],
    ) -> Option<Result<LuaValue, String>> {
        None
    }
}

/// The exact lines the one-block terminal shows when a program prints the relay type.
#[must_use]
pub fn wrapped_type() -> Vec<String> {
    let mut terminal = Terminal::new(TERM_WIDTH, TERM_LINES);
    terminal.write_line(RELAY_TYPE);
    terminal.lines().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_redstone_relay_is_a_member_and_a_vanilla_block_is_not() {
        assert!(is_relay(RELAY_BLOCK));
        assert_eq!(RELAY_BLOCK, "computercraft:redstone_relay");
        for block in [
            "computercraft:computer_normal",
            "computercraft:monitor_normal",
            "computercraft:disk_drive",
            "computercraft:speaker",
            "computercraft:printer",
            "computercraft:peripheral_harness",
            "minecraft:stone",
            "",
        ] {
            assert!(!is_relay(block), "{block}");
        }
    }

    #[test]
    fn the_jar_type_and_path_line_up() {
        assert_eq!(RELAY_TYPE, "computercraft:redstone_relay");
        assert_eq!(RELAY_BLOCK, format!("computercraft:{PATH}"));
        assert_eq!(path(RELAY_BLOCK), Some(PATH));
        assert_eq!(path("minecraft:stone"), None);
    }

    #[test]
    fn the_relay_answers_the_jar_type() {
        assert_eq!(Relay::new().peripheral_type(), RELAY_TYPE);
    }

    #[test]
    fn the_type_wraps_at_the_one_block_terminals_width() {
        // 28 characters split at column 16: the exact parsed assertion the in-game leg reads
        // through `/computercraft screen`, not a substring.
        assert_eq!(wrapped_type(), ["computercraft:re", "dstone_relay"]);
    }

    #[test]
    fn the_method_list_is_the_artefacts() {
        // `javap -p RedstoneMethods.class` and its @LuaFunction aliases agree on these thirteen.
        assert_eq!(
            METHODS,
            [
                "setOutput",
                "getOutput",
                "getInput",
                "setAnalogOutput",
                "setAnalogueOutput",
                "getAnalogOutput",
                "getAnalogueOutput",
                "getAnalogInput",
                "getAnalogueInput",
                "setBundledOutput",
                "getBundledOutput",
                "getBundledInput",
                "testBundledInput",
            ]
        );
    }

    #[test]
    fn the_artefact_methods_are_not_carried_without_a_computer_side() {
        let relay = Relay::new();
        assert_eq!(relay.peripheral_type(), RELAY_TYPE);
        assert!(
            relay.methods().is_empty(),
            "the artefact's relay answers no methods at this pin"
        );
        for method in METHODS {
            assert_eq!(
                relay.answer(method, &[]),
                None,
                "{method} must be an unknown method, not an invented answer"
            );
        }
    }
}
