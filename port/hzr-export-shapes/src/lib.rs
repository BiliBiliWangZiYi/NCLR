//! `hzr-export shapes` — the full shape bundle (collision/occlusion/support NBT).
//! Owns the shared block, state and geometry types used by device exporters.

use std::path::Path;

extern crate self as hzr_export_shapes;

#[path = "../../hzr-export/src/block.rs"]
pub mod block;
#[path = "../../hzr-export/src/shape.rs"]
pub mod shape;
#[path = "../../hzr-export/src/shape_final.rs"]
pub mod shape_final;
#[path = "../../hzr-export/src/states.rs"]
pub mod states;

mod archive;
mod session;
pub use archive::{ClassFiles, JarFiles};
pub use session::Session;

#[path = "../../hzr-export/src/shape_scaffold.rs"]
mod shape_scaffold;

/// Run one of this group's commands; `args` are the CLI arguments.
pub fn run(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, jar, out] if cmd == "shapes" => shape_scaffold::write(Path::new(jar), Path::new(out)),
        _ => {
            eprintln!("hzr-export(shapes): usage: hzr-export-shapes shapes <client.jar> <out-dir>");
            return Err(String::from("usage"));
        }
    }
}
