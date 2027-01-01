//! Thin helpers bridging pure rules and Horizon host traits.

use mod_api::*;

/// Extract an integer argument from a command invocation.
pub fn arg_i32(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        _ => None,
    }
}

/// Extract a floating-point number argument from a command invocation.
/// Accepts both `Number` and `Integer` literals defensively.
pub fn arg_f64(cmd: &CommandInvocation, name: &str) -> Option<f64> {
    match cmd.argument(name)? {
        CommandArgumentValue::Number(v) => Some(*v),
        CommandArgumentValue::Integer(v) => Some(*v as f64),
        _ => None,
    }
}

/// Extract a boolean argument from a command invocation.
pub fn arg_bool(cmd: &CommandInvocation, name: &str) -> Option<bool> {
    match cmd.argument(name)? {
        CommandArgumentValue::Boolean(v) => Some(*v),
        _ => None,
    }
}

/// Extract a string (`id`, `word`, or `text`) argument from a command invocation.
/// Horizon `<name:id>` arguments may arrive as either `Id` or `String`.
pub fn arg_str(cmd: &CommandInvocation, name: &str) -> Option<String> {
    match cmd.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.clone()),
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        _ => None,
    }
}

/// Convert Horizon's `BlockInteraction` to `ExplosionInteraction`.
pub fn to_explosion_interaction(interaction: BlockInteraction) -> ExplosionInteraction {
    match interaction {
        BlockInteraction::Keep => ExplosionInteraction::None,
        BlockInteraction::Destroy => ExplosionInteraction::Block,
        BlockInteraction::DestroyWithDecay => ExplosionInteraction::Tnt,
        BlockInteraction::TriggerBlock => ExplosionInteraction::Trigger,
        _ => ExplosionInteraction::None,
    }
}
