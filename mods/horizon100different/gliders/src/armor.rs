// SPDX-License-Identifier: GPL-3.0-or-later
// A port to Horizon of Gliders by Jeryn99 and contributors (https://github.com/Jeryn99/Gliders).

//! Which vanilla textures a helmet, a pair of leggings or boots is drawn with. A gliding pilot's
//! head and legs are drawn by the mod, so what they wear on them has to be drawn with them.

/// The slot's item name ending and its folder under `entity/equipment/`.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    ending: &'static str,
    folder: &'static str,
}

pub const LEGGINGS: Piece = Piece { ending: "_leggings", folder: "humanoid_leggings" };
pub const BOOTS: Piece = Piece { ending: "_boots", folder: "humanoid" };
pub const HELMET: Piece = Piece { ending: "_helmet", folder: "humanoid" };

/// The colour of leather nobody has dyed.
pub const UNDYED: u32 = 0x00A0_6540;
pub const WHITE: u32 = 0x00FF_FFFF;

/// The textures `item` is drawn with when worn as `piece`, bottom first, each with its colour:
/// leather is dyed `dye` and has its straps over that. None for armour that isn't vanilla's.
pub fn layers(item: &str, piece: Piece, dye: Option<u32>) -> Option<Vec<(String, u32)>> {
    let material = match item.strip_prefix("minecraft:")?.strip_suffix(piece.ending)? {
        "leather" => {
            let sprite = |name: &str| format!("entity/equipment/{}/{name}", piece.folder);
            return Some(vec![
                (sprite("leather"), dye.unwrap_or(UNDYED) & WHITE),
                (sprite("leather_overlay"), WHITE),
            ]);
        }
        "golden" => "gold",
        "chainmail" => "chainmail",
        "copper" => "copper",
        "iron" => "iron",
        "diamond" => "diamond",
        "netherite" => "netherite",
        "turtle" => "turtle_scute",
        _ => return None,
    };
    Some(vec![(format!("entity/equipment/{}/{material}", piece.folder), WHITE)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(item: &str, piece: Piece) -> Option<String> {
        layers(item, piece, None).map(|all| all[0].0.clone())
    }

    #[test]
    fn leggings_and_boots_come_from_their_own_folders() {
        assert_eq!(
            one("minecraft:iron_leggings", LEGGINGS).as_deref(),
            Some("entity/equipment/humanoid_leggings/iron")
        );
        assert_eq!(
            one("minecraft:iron_boots", BOOTS).as_deref(),
            Some("entity/equipment/humanoid/iron")
        );
    }

    #[test]
    fn every_vanilla_material_is_known() {
        for name in ["leather", "chainmail", "copper", "iron", "golden", "diamond", "netherite"] {
            assert!(layers(&format!("minecraft:{name}_boots"), BOOTS, None).is_some(), "{name}");
            assert!(
                layers(&format!("minecraft:{name}_leggings"), LEGGINGS, None).is_some(),
                "{name}"
            );
        }
    }

    #[test]
    fn gold_is_called_gold_in_the_textures() {
        assert_eq!(
            one("minecraft:golden_boots", BOOTS).as_deref(),
            Some("entity/equipment/humanoid/gold")
        );
    }

    #[test]
    fn leather_takes_its_dye_and_keeps_its_straps() {
        let dyed = layers("minecraft:leather_boots", BOOTS, Some(0xFF33_66CC)).unwrap();
        assert_eq!(dyed.len(), 2);
        assert_eq!(dyed[0].1, 0x0033_66CC);
        assert_eq!(dyed[1], ("entity/equipment/humanoid/leather_overlay".to_owned(), WHITE));
        let plain = layers("minecraft:leather_boots", BOOTS, None).unwrap();
        assert_eq!(plain[0].1, UNDYED);
    }

    #[test]
    fn helmets_too_and_the_turtle_shell() {
        assert_eq!(
            one("minecraft:diamond_helmet", HELMET).as_deref(),
            Some("entity/equipment/humanoid/diamond")
        );
        assert_eq!(
            one("minecraft:turtle_helmet", HELMET).as_deref(),
            Some("entity/equipment/humanoid/turtle_scute")
        );
        assert!(layers("minecraft:carved_pumpkin", HELMET, None).is_none());
    }

    #[test]
    fn anything_else_is_left_to_the_game() {
        assert!(layers("minecraft:elytra", LEGGINGS, None).is_none());
        assert!(layers("minecraft:iron_boots", LEGGINGS, None).is_none());
        assert!(layers("somemod:ruby_boots", BOOTS, None).is_none());
        assert!(layers("somemod:iron_boots", BOOTS, None).is_none());
    }
}
