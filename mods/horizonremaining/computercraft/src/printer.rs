//! The printer family: the upstream block that *answers* `computercraft:peripheral`.
//!
//! Pure: no host, no world. [`Printer`] is the answering peripheral; `lib.rs` implements the pinned
//! [`Peripheral`](crate::peripheral::Peripheral) trait over it and registers `printer`. Everything
//! here is read from the artefact's own shipped data (`rom/help/printers.txt`, the blockstate and
//! the recipe) and its `PrinterPeripheral` class — see `FINDINGS.md` §8.
//!
//! The artefact exposes nine Lua methods beyond `getType`. Every one of them needs the Lua
//! item/table/terminal surface this subset does not have: ink and paper are inventory items, a page
//! is a terminal object, and `getCursorPos`/`getPageSize` answer Lua tables (arrays). They are
//! therefore recorded `blocked(lua-item-surface)`, not invented with placeholder answers. The
//! dispatch's `startPrint`/`getPaper` are **not artefact methods at all** (the help file and javap
//! agree) and are not carried under any name — the 0.2.6→0.2.7 speaker correction is the precedent.

use crate::runtime::{LuaValue, TERM_LINES, TERM_WIDTH, Terminal};

/// The type name the printer answers (`rom/help/printers.txt`: getType returns `printer`).
pub const PRINTER_TYPE: &str = "computercraft:printer";

/// The upstream block, by id.
pub const PRINTER_BLOCK: &str = "computercraft:printer";

/// The same block, by registrar path.
pub const PATH: &str = "printer";

/// The artefact's exact Lua method list, in `rom/help/printers.txt` order, confirmed by
/// `javap -p PrinterPeripheral.class`.
pub const METHODS: [&str; 9] = [
    "getInkLevel",
    "getPaperLevel",
    "newPage",
    "setPageTitle",
    "getPageSize",
    "setCursorPos",
    "getCursorPos",
    "write",
    "endPage",
];

/// Names the dispatch mentions but the artefact does **not** expose. Recorded, never carried.
pub const ABSENT_METHODS: [&str; 2] = ["startPrint", "getPaper"];

/// Whether `block` (a block id) is this port's printer.
#[must_use]
pub fn is_printer(block: &str) -> bool {
    block == PRINTER_BLOCK
}

/// The registrar path of `block`, when it is this port's printer.
#[must_use]
pub fn path(block: &str) -> Option<&'static str> {
    (block == PRINTER_BLOCK).then_some(PATH)
}

/// The printer block, as a peripheral handler.
///
/// The pin hands a capability's handler out read-only and builds one per lookup. This handler keeps
/// no state: the only answer it gives is its type, and no method is answerable until the artefact's
/// ink/paper/page methods have an inventory/item/table surface.
#[derive(Debug, Default)]
pub struct Printer;

impl Printer {
    /// A printer handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// The one type the artefact documents for a printer.
    #[must_use]
    pub fn peripheral_type(&self) -> String {
        PRINTER_TYPE.to_owned()
    }

    /// No methods are answerable: the artefact's ink/paper/page methods need the Lua item surface.
    #[must_use]
    pub fn methods(&self) -> Vec<String> {
        Vec::new()
    }

    /// The printer refuses every method. `getType`/`getNames` are the wrapper's built-ins and never
    /// reach here; the nine artefact methods are `blocked(lua-item-surface)`, and
    /// `startPrint`/`getPaper` are not artefact methods at all.
    #[must_use]
    pub fn answer(
        &self,
        _method: &str,
        _arguments: &[LuaValue],
    ) -> Option<Result<LuaValue, String>> {
        None
    }
}

/// The exact lines the one-block terminal shows when a program prints the printer type.
#[must_use]
pub fn wrapped_type() -> Vec<String> {
    let mut terminal = Terminal::new(TERM_WIDTH, TERM_LINES);
    terminal.write_line(PRINTER_TYPE);
    terminal.lines().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_printer_is_a_member_and_a_vanilla_block_is_not() {
        assert!(is_printer(PRINTER_BLOCK));
        assert_eq!(PRINTER_BLOCK, "computercraft:printer");
        for block in [
            "computercraft:computer_normal",
            "computercraft:monitor_normal",
            "computercraft:disk_drive",
            "computercraft:speaker",
            "computercraft:peripheral_harness",
            "minecraft:stone",
            "",
        ] {
            assert!(!is_printer(block), "{block}");
        }
    }

    #[test]
    fn the_jar_type_and_path_line_up() {
        assert_eq!(PRINTER_TYPE, "computercraft:printer");
        assert_eq!(PRINTER_BLOCK, format!("computercraft:{PATH}"));
        assert_eq!(path(PRINTER_BLOCK), Some(PATH));
        assert_eq!(path("minecraft:stone"), None);
    }

    #[test]
    fn the_printer_answers_the_jar_type() {
        assert_eq!(Printer::new().peripheral_type(), PRINTER_TYPE);
    }

    #[test]
    fn the_type_wraps_at_the_one_block_terminals_width() {
        // 21 characters split at column 16: the exact parsed assertion the in-game leg reads
        // through `/computercraft screen`, not a substring.
        assert_eq!(wrapped_type(), ["computercraft:pr", "inter"]);
    }

    #[test]
    fn the_method_list_is_the_artefacts() {
        // The help file and javap agree on these nine, in this order.
        assert_eq!(
            METHODS,
            [
                "getInkLevel",
                "getPaperLevel",
                "newPage",
                "setPageTitle",
                "getPageSize",
                "setCursorPos",
                "getCursorPos",
                "write",
                "endPage",
            ]
        );
    }

    #[test]
    fn the_artefact_methods_and_the_invented_names_are_not_carried() {
        // Every artefact method needs the Lua item/table/terminal surface: blocked(lua-item-surface).
        // `startPrint`/`getPaper` are absent from the artefact, so they are refused as unknown too,
        // never invented under another name.
        let printer = Printer::new();
        assert_eq!(printer.peripheral_type(), PRINTER_TYPE);
        assert!(
            printer.methods().is_empty(),
            "the artefact's printer answers no methods at this pin"
        );
        for method in METHODS.iter().copied().chain(ABSENT_METHODS) {
            assert_eq!(
                printer.answer(method, &[]),
                None,
                "{method} must be an unknown method, not an invented answer"
            );
        }
    }
}
