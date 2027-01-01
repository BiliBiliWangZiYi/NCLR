//! Teleport command formatting, dimension id validation, and map context menu items.

use crate::model::waypoint::Waypoint;
use crate::ui::ContextItem;

use super::AtlasState;

impl AtlasState {
    pub fn teleport_command_for_pos(
        &self,
        x: i32,
        y: i32,
        z: i32,
        yaw: Option<i32>,
        dim: Option<&str>,
    ) -> Option<String> {
        let target_dim = match dim {
            Some(explicit) => Some(validate_dimension_id(explicit)?),
            None => None,
        };
        let custom_tp = sanitize_tp_template(&self.config.tp_command);
        let custom_rot = sanitize_tp_template(&self.config.tp_command_rot);
        let custom_dim = sanitize_tp_template(&self.config.dim_tp_command);
        let default_rot = "/tp @s {x} {y} {z} {yaw} 0";
        let default_tp = "/tp @s {x} {y} {z}";
        let template = if target_dim.is_some() {
            if custom_dim.is_empty() {
                "/execute in {d} run tp @s {x} {y} {z}".to_owned()
            } else {
                custom_dim
            }
        } else if yaw.is_some() {
            if !custom_rot.is_empty() && custom_rot != default_rot {
                custom_rot
            } else if !custom_tp.is_empty() && custom_tp != default_tp {
                custom_tp
            } else {
                default_rot.to_owned()
            }
        } else if custom_tp.is_empty() {
            default_tp.to_owned()
        } else {
            custom_tp
        };
        let dim_str = target_dim
            .or_else(|| validate_dimension_id(&self.dimension))
            .unwrap_or("minecraft:overworld");
        let cmd = template
            .replace("{x}", &x.to_string())
            .replace("{y}", &y.to_string())
            .replace("{z}", &z.to_string())
            .replace("{yaw}", &yaw.unwrap_or(0).to_string())
            .replace("{d}", dim_str);
        Some(ensure_leading_slash(cmd))
    }

    pub fn teleport_command_for_waypoint(&self, wp: &Waypoint) -> String {
        let y_str = if wp.y_included {
            wp.y.to_string()
        } else {
            "~".to_owned()
        };
        let custom_tp = sanitize_tp_template(&self.config.tp_command);
        let custom_rot = sanitize_tp_template(&self.config.tp_command_rot);
        let default_rot = "/tp @s {x} {y} {z} {yaw} 0";
        let default_tp = "/tp @s {x} {y} {z}";
        let template = if wp.rotate_on_tp {
            if !custom_rot.is_empty() && custom_rot != default_rot {
                custom_rot
            } else if !custom_tp.is_empty() && custom_tp != default_tp {
                custom_tp
            } else {
                default_rot.to_owned()
            }
        } else if custom_tp.is_empty() {
            default_tp.to_owned()
        } else {
            custom_tp
        };
        let dim_str = validate_dimension_id(&self.dimension).unwrap_or("minecraft:overworld");
        let cmd = template
            .replace("{x}", &wp.x.to_string())
            .replace("{y}", &y_str)
            .replace("{z}", &wp.z.to_string())
            .replace("{yaw}", &wp.yaw.to_string())
            .replace("{d}", dim_str);
        ensure_leading_slash(cmd)
    }

    pub fn viewed_dimension_context_items(&self) -> Vec<ContextItem> {
        vec![
            ContextItem {
                label: "wayfinder.ctx.teleport",
                action: crate::ui::ContextAction::TeleportHere,
            },
            ContextItem {
                label: "wayfinder.ctx.copy_coords",
                action: crate::ui::ContextAction::CopyCoords,
            },
            ContextItem {
                label: "wayfinder.ctx.center",
                action: crate::ui::ContextAction::CenterHere,
            },
        ]
    }

    pub fn current_context_items(&self, has_waypoint_at: bool) -> Vec<ContextItem> {
        let mut items = vec![
            ContextItem {
                label: "wayfinder.ctx.new_waypoint",
                action: crate::ui::ContextAction::CreateWaypoint,
            },
            ContextItem {
                label: "wayfinder.ctx.temp_waypoint",
                action: crate::ui::ContextAction::CreateTemporaryWaypoint,
            },
        ];
        if has_waypoint_at {
            items.push(ContextItem {
                label: "wayfinder.ctx.edit_waypoint",
                action: crate::ui::ContextAction::EditWaypoint,
            });
            items.push(ContextItem {
                label: "wayfinder.ctx.toggle_waypoint",
                action: crate::ui::ContextAction::ToggleWaypoint,
            });
            items.push(ContextItem {
                label: "wayfinder.ctx.share_waypoint",
                action: crate::ui::ContextAction::ShareWaypoint,
            });
            items.push(ContextItem {
                label: "wayfinder.ctx.delete_waypoint",
                action: crate::ui::ContextAction::DeleteWaypoint,
            });
        }
        items.push(ContextItem {
            label: "wayfinder.ctx.teleport",
            action: crate::ui::ContextAction::TeleportHere,
        });
        items.push(ContextItem {
            label: "wayfinder.ctx.copy_coords",
            action: crate::ui::ContextAction::CopyCoords,
        });
        items.push(ContextItem {
            label: "wayfinder.ctx.center",
            action: crate::ui::ContextAction::CenterHere,
        });
        items
    }
}

fn sanitize_tp_template(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

fn ensure_leading_slash(cmd: String) -> String {
    if cmd.starts_with('/') {
        cmd
    } else {
        format!("/{cmd}")
    }
}

fn validate_dimension_id(dim: &str) -> Option<&str> {
    if dim.is_empty() || dim.len() > 128 {
        return None;
    }
    let mut parts = dim.split(':');
    let ns = parts.next()?;
    let path = parts.next()?;
    if parts.next().is_some() || ns.is_empty() || path.is_empty() {
        return None;
    }
    let ns_ok = ns
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-'));
    let path_ok = path.bytes().all(|b| {
        b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'/' | b'-')
    });
    if ns_ok && path_ok { Some(dim) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teleport_templates_substitute_placeholders() {
        let mut st = AtlasState::new();
        assert_eq!(
            st.teleport_command_for_pos(10, 64, -5, None, None)
                .as_deref(),
            Some("/tp @s 10 64 -5")
        );
        assert_eq!(
            st.teleport_command_for_pos(10, 64, -5, Some(90), None)
                .as_deref(),
            Some("/tp @s 10 64 -5 90 0")
        );
        assert_eq!(
            st.teleport_command_for_pos(10, 64, -5, None, Some("minecraft:the_nether"))
                .as_deref(),
            Some("/execute in minecraft:the_nether run tp @s 10 64 -5")
        );
        st.config.tp_command = "warp {x},{y},{z}\n".to_owned();
        assert_eq!(
            st.teleport_command_for_pos(1, 2, 3, None, None).as_deref(),
            Some("/warp 1,2,3")
        );
        // Custom tp_command is honored even when rotate_on_tp is requested if tp_command_rot is default.
        assert_eq!(
            st.teleport_command_for_pos(1, 2, 3, Some(45), None)
                .as_deref(),
            Some("/warp 1,2,3")
        );
        // dim_tp_command supports {yaw}.
        st.config.dim_tp_command = "/execute in {d} run tp @s {x} {y} {z} {yaw} 0".to_owned();
        assert_eq!(
            st.teleport_command_for_pos(1, 2, 3, Some(90), Some("minecraft:the_end"))
                .as_deref(),
            Some("/execute in minecraft:the_end run tp @s 1 2 3 90 0")
        );
    }

    #[test]
    fn unsafe_dimension_ids_cannot_inject_teleport_commands() {
        assert_eq!(
            validate_dimension_id("minecraft:the_nether"),
            Some("minecraft:the_nether")
        );
        assert_eq!(validate_dimension_id("evil run command"), None);
        assert_eq!(validate_dimension_id("Minecraft:Overworld"), None);
        assert_eq!(validate_dimension_id("minecraft:a:b"), None);
        assert_eq!(validate_dimension_id("overworld"), None);
        assert_eq!(validate_dimension_id(":overworld"), None);
        assert_eq!(validate_dimension_id("minecraft:"), None);
        let mut st = AtlasState::new();
        st.dimension = "minecraft:the_end".to_owned();
        assert_eq!(
            st.teleport_command_for_pos(0, 64, 0, None, Some("bad dim\n")),
            None
        );
    }
}
