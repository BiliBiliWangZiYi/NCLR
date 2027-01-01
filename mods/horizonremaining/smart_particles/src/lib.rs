//! Smart Particles for Horizon: Andrew Chedid's Smart Particles (MIT,
//! github.com/chedidandrew/Smart_Particles, `Fabric/Smart_Particles_26.3_Fabric`) translated file
//! by file. Only the Minecraft/Fabric calls change, each to its Horizon counterpart.
//!
//! | Java | Rust |
//! |---|---|
//! | `SPMod.java` | `sp_mod.rs` |
//! | `SPConfig.java` | `sp_config.rs` |
//! | `SPConfigScreen.java`, `SPModMenuIntegration.java` | `sp_config_screen.rs` (a Horizon mod screen, opened by a key binding) |
//! | `mixin/ParticleManagerMixin.java` | `mixin/particle_manager_mixin.rs` + `[[native.mixin]]` (helper in `mixins/`) |
//! | `mixin/SPAccessor.java`, `ParticleGroupAccessor.java`, `GameRendererAccessor.java` | the helper's direct field reads |

pub mod mixin;
pub mod sp_config;
pub mod sp_config_screen;
pub mod sp_mod;

pub use sp_mod::hooks;
