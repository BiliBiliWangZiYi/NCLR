//! Screen descriptors are passive assets. Only bind names in the negotiated
//! menu registry, never add them to the engine's global native menu types.
use super::registry::valid_part;
use horizon_mod_package::content::Content;
pub use hzr_export_models::screens::StaticScreen;
use std::collections::{BTreeMap, BTreeSet};

pub type Screens = BTreeMap<String, StaticScreen>;

pub(super) fn checked(
    screens: &mut Screens,
    owned: impl Fn(&str) -> bool,
    has_asset: impl Fn(&str) -> bool,
) {
    screens.retain(|key, screen| {
        if !screen.valid_geometry()
            || !key.split_once(':').is_some_and(|(ns, path)| {
                owned(ns)
                    && !super::is_shared_namespace(ns)
                    && valid_part(ns, false)
                    && valid_part(path, true)
            })
        {
            return false;
        }
        if !screen.texture.as_deref().is_some_and(|id| {
            id.split_once(':').is_some_and(|(ns, path)| {
                key.split_once(':').is_some_and(|(owner, _)| owner == ns)
                    && path.starts_with("textures/gui/")
                    && path.ends_with(".png")
                    && valid_part(path, true)
                    && has_asset(&format!("assets/{ns}/{path}"))
            })
        }) {
            // The native plain frame still uses the extracted slot geometry.
            screen.texture = None;
            screen.hide_labels = false;
        }
        true
    });
}

pub(super) fn read(content: &Content, namespace: &str) -> Option<Screens> {
    let file = format!("assets/{namespace}/nclr/fabric_screens.json");
    let has = |path: &str| {
        content
            .files
            .binary_search_by(|s| s.as_str().cmp(path))
            .is_ok()
    };
    if !has(&file) {
        return None;
    }
    let bytes = content.file(&file).ok()?;
    if bytes.len() > 512 * 1024 {
        return None;
    }
    let mut screens: Screens = serde_json::from_slice(&bytes).ok()?;
    if screens.len() > 128 {
        return None;
    }
    checked(
        &mut screens,
        |ns| content.namespaces.iter().any(|owned| owned == ns),
        has,
    );
    Some(screens)
}

pub fn session_screens(root: &std::path::Path, tables: &[(String, Vec<String>)]) -> Screens {
    #[derive(serde::Deserialize)]
    struct Index {
        #[serde(default)]
        screens: Screens,
    }
    let Some((_, names)) = tables.iter().find(|(name, _)| name == "minecraft:menu") else {
        return Screens::new();
    };
    let Some(mut index) = std::fs::read(root.join(super::Catalog::FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Index>(&bytes).ok())
    else {
        return Screens::new();
    };
    let allowed: BTreeSet<_> = names.iter().map(String::as_str).collect();
    index.screens.retain(|id, s| {
        allowed.contains(id.as_str()) && !id.starts_with("minecraft:") && s.valid_geometry()
    });
    log::info!(
        "Fabric 26.3: matched {} static container screens",
        index.screens.len()
    );
    index.screens
}

/// The same order as AbstractContainerMenu.addStandardInventorySlots.
pub fn screen_slot(count: usize, wire: usize) -> Option<usize> {
    if wire < count {
        return Some(300 + wire);
    }
    match wire - count {
        n @ 0..27 => Some(n + 9),
        n @ 27..36 => Some(n - 27),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn static_slots_are_bijective_and_bounded() {
        for count in [1, 3, 9, 54, 256] {
            let all: BTreeSet<_> = (0..count + 36)
                .map(|wire| screen_slot(count, wire).unwrap())
                .collect();
            assert_eq!(all, (0..36).chain(300..300 + count).collect());
            assert_eq!(screen_slot(count, count + 36), None);
        }
    }
    #[test]
    fn screens_cannot_cross_namespaces_or_escape_gui() {
        let mut s = StaticScreen {
            size: [176, 166],
            inventory: [8, 84],
            slots: vec![[8, 21]],
            texture: Some("demo:textures/gui/../x.png".into()),
            sheet: [256; 2],
            hide_labels: true,
        };
        let mut map = Screens::from([
            ("other:box".into(), s.clone()),
            ("demo:box".into(), s.clone()),
        ]);
        checked(&mut map, |ns| ns == "demo", |_| true);
        s.texture = None;
        s.hide_labels = false;
        assert_eq!(map, Screens::from([("demo:box".into(), s)]));
    }
}
