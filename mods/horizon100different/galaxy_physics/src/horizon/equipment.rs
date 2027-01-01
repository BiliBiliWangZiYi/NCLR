//! 尸体身上的装备：盔甲与手持物。
//!
//! 布娃娃画的是"死者本人"：除了皮肤，还该有他当时穿的盔甲和手里拿着的东西。
//!
//! 服务端在玩家死亡的那一刻把他的装备读下来（死亡后物品会掉在地上、盔甲也会
//! 被游戏收走），随"生成"消息发给客户端；客户端照着画。
//!
//! ## 盔甲贴图
//!
//! Horizon 26.3 把盔甲贴图做成了**装备资产**（equipment asset）：
//!
//! * 头盔/胸甲/靴子 → 实体图集里的 `entity/equipment/humanoid/<资产>`
//! * 护腿 → `entity/equipment/humanoid_leggings/<资产>`
//!
//! 资产名就是盔甲的材质（`diamond`、`leather`、`iron`、`gold`、`chainmail`、
//! `netherite`、`turtle_scute`）。这里按物品 id 推出来——原版盔甲的物品 id 就是
//! `<材质>_<部位>`，只有海龟壳是 `turtle_helmet` 而资产叫 `turtle_scute`。

/// 一件物品：物品 id（`minecraft:diamond_chestplate`）与数量。
///
/// 只带 id 与数量：渲染只需要"是什么东西"，附魔与自定义数据不影响模型。
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// 物品 id。
    pub id: String,
    /// 数量。
    pub count: u32,
}

impl Item {
    pub fn new(id: String, count: u32) -> Item {
        Item { id, count }
    }
}

/// 一具尸体身上的东西。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Equipment {
    /// 头盔。
    pub head: Option<Item>,
    /// 胸甲。
    pub chest: Option<Item>,
    /// 护腿。
    pub legs: Option<Item>,
    /// 靴子。
    pub feet: Option<Item>,
    /// 主手拿着的东西。
    pub hand: Option<Item>,
    /// 副手拿着的东西。
    ///
    /// 主模组两只手都画（`RagdollModelRenderer.renderHeldItem`），所以这边也留副手。
    pub off_hand: Option<Item>,
}

impl Equipment {
    /// 空的（什么都没有）。
    pub fn empty() -> Equipment {
        Equipment::default()
    }

    /// 这具尸体身上有几件东西。
    pub fn count(&self) -> usize {
        [
            &self.head,
            &self.chest,
            &self.legs,
            &self.feet,
            &self.hand,
            &self.off_hand,
        ]
        .iter()
        .filter(|item| item.is_some())
        .count()
    }

    /// 按顺序列出（头、胸、腿、脚、主手、副手），给命令打印用。
    pub fn items(&self) -> Vec<(&'static str, &Item)> {
        let mut out = Vec::new();
        for (name, item) in [
            ("头盔", &self.head),
            ("胸甲", &self.chest),
            ("护腿", &self.legs),
            ("靴子", &self.feet),
            ("主手", &self.hand),
            ("副手", &self.off_hand),
        ] {
            if let Some(item) = item {
                out.push((name, item));
            }
        }
        out
    }
}

/// 盔甲的部位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmorSlot {
    /// 头盔。
    Head,
    /// 胸甲。
    Chest,
    /// 护腿。
    Legs,
    /// 靴子。
    Feet,
}

impl ArmorSlot {
    /// 这个部位用哪层盔甲贴图。
    ///
    /// 护腿是单独的一层（`humanoid_leggings`），其余三个共用 `humanoid`。
    pub fn leggings(self) -> bool {
        matches!(self, ArmorSlot::Legs)
    }
}

/// 从盔甲的物品 id 推出它的装备资产名。
///
/// `minecraft:diamond_chestplate` → `diamond`；不是盔甲（或者认不出的）返回 `None`。
pub fn armor_asset(item_id: &str) -> Option<&str> {
    let path = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    let material = path
        .strip_suffix("_helmet")
        .or_else(|| path.strip_suffix("_chestplate"))
        .or_else(|| path.strip_suffix("_leggings"))
        .or_else(|| path.strip_suffix("_boots"))?;
    // 原版就这几种材质；别的（模组加的）不猜，宁可不画。
    match material {
        "leather" | "chainmail" | "iron" | "gold" | "diamond" | "netherite" | "turtle" => {
            Some(material)
        }
        _ => None,
    }
}

/// 盔甲贴图在实体图集里的 sprite 名。
///
/// `minecraft:diamond_chestplate` → `entity/equipment/humanoid/diamond`；
/// 护腿 → `entity/equipment/humanoid_leggings/diamond`。
pub fn armor_sprite(item_id: &str, slot: ArmorSlot) -> Option<String> {
    let asset = armor_asset(item_id)?;
    let layer = if slot.leggings() {
        "humanoid_leggings"
    } else {
        "humanoid"
    };
    Some(format!("entity/equipment/{layer}/{asset}"))
}

/// 这件物品是不是盔甲。
pub fn is_armor(item_id: &str) -> bool {
    armor_asset(item_id).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_asset_comes_from_the_item_id() {
        assert_eq!(armor_asset("minecraft:diamond_chestplate"), Some("diamond"));
        assert_eq!(armor_asset("minecraft:leather_helmet"), Some("leather"));
        assert_eq!(armor_asset("minecraft:netherite_boots"), Some("netherite"));
        // 不是盔甲。
        assert_eq!(armor_asset("minecraft:diamond_sword"), None);
        assert_eq!(armor_asset("minecraft:stone"), None);
        // 认不出的材质不猜。
        assert_eq!(armor_asset("minecraft:ruby_chestplate"), None);
    }

    #[test]
    fn the_sprite_is_the_equipment_asset_path() {
        assert_eq!(
            armor_sprite("minecraft:diamond_chestplate", ArmorSlot::Chest).as_deref(),
            Some("entity/equipment/humanoid/diamond")
        );
        assert_eq!(
            armor_sprite("minecraft:diamond_leggings", ArmorSlot::Legs).as_deref(),
            Some("entity/equipment/humanoid_leggings/diamond")
        );
        assert_eq!(
            armor_sprite("minecraft:leather_helmet", ArmorSlot::Head).as_deref(),
            Some("entity/equipment/humanoid/leather")
        );
        assert_eq!(armor_sprite("minecraft:apple", ArmorSlot::Head), None);
    }
}
