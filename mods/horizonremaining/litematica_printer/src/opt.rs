//! The printer's options: they are in Litematica's own list, as `ConfigsMixin` puts them there.
pub use litematica::cfg::Get;
pub mod o {
    #[allow(ambiguous_glob_reexports)]
    pub use litematica::options::{generic::*, printer::*};
}
