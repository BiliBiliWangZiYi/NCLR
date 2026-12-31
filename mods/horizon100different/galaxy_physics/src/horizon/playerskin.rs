//! 玩家皮肤：从游戏档案的 `textures` 属性解出皮肤贴图的 atlas 名。
//!
//! ## 皮肤在 Horizon 里是怎么存的
//!
//! 玩家的皮肤不是独立纹理，而是**共享图集（atlas）里的一项**。游戏收到皮肤后：
//!
//! 1. 下载贴图 RGBA（`skins::Downloader`）；
//! 2. `store_skin(location, rgba)` 把它塞进图集：
//!    `self.gui.atlas.sprites.insert(location, rect)`，并给 `location` 分配一个槽位；
//! 3. 之后 `Mob::skin` 就是这个 `location`，绘制时 `atlas(m.skin)` 取它的 UV 矩形。
//!
//! 所以模组要画带皮肤的玩家模型，需要知道两件事：
//!
//! * **atlas 的 sprite 名** = `skins/` + SHA-1(哈希串的 UTF-16LE 字节)；
//! * **贴图还没下好时**用原版默认皮肤兜底（`entity/player/wide/sunny`），
//!   否则会画出一帧空白——这正是主模组注释里反复强调的那条教训。
//!
//! 对应 Java 侧：`PlayerInfo.getSkin()` 的 URL、`ClientRagdollSkins` 的四级回退。

use crate::physics::json::{self, JsonValue};

use super::sha1;
use super::skin::decode_base64;

/// 原版默认皮肤（Steve）在共享图集里的 sprite 名。
///
/// 图集里**原版贴图的 sprite 名不带命名空间**（`entity/zombie/zombie`），
/// 内容模组的才带（`mymod:entity/golem`）。
pub const FALLBACK_SKIN: &str = "entity/player/wide/sunny";

/// 一个玩家的皮肤信息。
#[derive(Clone, Debug, PartialEq)]
pub struct Skin {
    /// 图集里的 sprite 名（`skins/<40位hex>`）；没有就为空。
    pub location: Option<String>,
    /// 细手臂（Alex）皮肤？
    pub slim: bool,
}

/// `MinecraftProfileTexture.getHash`：URL 路径的基名（去掉扩展名）。
///
/// 对应 Horizon 侧 `horizon-client-render/src/skins.rs` 的 `texture_hash`。
pub fn texture_hash(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let path = &rest[rest.find('/').unwrap_or(rest.len())..];
    let path = &path[..path.find(['?', '#']).unwrap_or(path.len())];
    let name = &path[path.rfind(['/', '\\']).map_or(0, |i| i + 1)..];
    Some(name[..name.rfind('.').unwrap_or(name.len())].to_owned())
}

/// 皮肤 URL → 共享图集里的 sprite 名。
///
/// 对应 Horizon 侧 `skins::skin_location(skins::texture_hash(url))`：
/// 取 URL 路径的基名，再取它 UTF-16LE 字节的 SHA-1，拼成 `skins/<40位hex>`。
pub fn skin_location(url: &str) -> Option<String> {
    let hash = texture_hash(url)?;
    let digest = sha1::sha1(&sha1::utf16le(&hash));
    Some(format!("skins/{}", sha1::hex(&digest)))
}

/// 从游戏档案里解出皮肤。
///
/// 档案的 `textures` 属性是 base64 编码的 JSON：
///
/// ```json
/// {"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/…"}}}
/// ```
///
/// 解不出来就回退到默认皮肤（`location` 为空）。
pub fn skin_of(profile: &mod_api::GameProfile) -> Skin {
    let textures = profile
        .properties
        .iter()
        .find(|property| property.name == "textures")
        .map(|property| decode_base64(&property.value))
        .flatten()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| json::parse(&text).ok());

    let Some(textures) = textures else {
        return Skin {
            location: None,
            slim: false,
        };
    };

    let skin = textures
        .get("textures")
        .and_then(|t| t.get("SKIN"))
        .and_then(|skin| skin.get("url"))
        .and_then(JsonValue::as_str)
        .and_then(skin_location);

    // 细手臂的标记在 `metadata.model = "slim"`。
    let slim = textures
        .get("metadata")
        .and_then(|metadata| metadata.get("model"))
        .and_then(JsonValue::as_str)
        .map(|model| model.eq_ignore_ascii_case("slim"))
        .unwrap_or(false);

    Skin { location: skin, slim }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// base64(`{"textures":{"SKIN":{"url":"http://x/skin"}}}`) 的一个等价小样本。
    #[test]
    fn finds_the_skin_url() {
        let json = r#"{"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc"}}}"#;
        let encoded = encode_base64(json.as_bytes());
        let profile = profile_with_textures(&encoded);
        let skin = skin_of(&profile);
        // 图集里的 sprite 名是 `skins/` + SHA-1(哈希串的 UTF-16LE)，不是 URL 本身。
        assert_eq!(
            skin.location.as_deref(),
            Some("skins/9f04f41a848514162050e3d68c1a7abb441dc2b5")
        );
        assert!(!skin.slim);
    }

    /// URL → 哈希串 → sprite 名，三步都要对。
    #[test]
    fn maps_a_url_to_the_atlas_sprite_name() {
        assert_eq!(
            texture_hash("http://textures.minecraft.net/texture/abc").as_deref(),
            Some("abc")
        );
        // 带查询串与扩展名的。
        assert_eq!(
            texture_hash("https://example.com/a/b/skin.png?v=2").as_deref(),
            Some("skin")
        );
        // 没有扩展名的。
        assert_eq!(
            texture_hash("http://example.com/xyz").as_deref(),
            Some("xyz")
        );
        assert_eq!(
            skin_location("http://textures.minecraft.net/texture/abc").as_deref(),
            Some("skins/9f04f41a848514162050e3d68c1a7abb441dc2b5")
        );
    }

    #[test]
    fn reads_the_slim_marker() {
        let json = r#"{"textures":{"SKIN":{"url":"u"}},"metadata":{"model":"slim"}}"#;
        let encoded = encode_base64(json.as_bytes());
        let profile = profile_with_textures(&encoded);
        assert!(skin_of(&profile).slim);
    }

    #[test]
    fn falls_back_without_a_textures_property() {
        let profile = mod_api::GameProfile::new(1, "p".to_owned(), Vec::new());
        let skin = skin_of(&profile);
        assert!(skin.location.is_none());
        assert!(!skin.slim);
    }

    fn profile_with_textures(value: &str) -> mod_api::GameProfile {
        mod_api::GameProfile::new(
            1,
            "p".to_owned(),
            vec![mod_api::ProfileProperty::new(
                "textures".to_owned(),
                value.to_owned(),
                None,
            )],
        )
    }

    /// 测试用：标准 base64 编码。
    fn encode_base64(input: &[u8]) -> String {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in input.chunks(3) {
            let b = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
            out.push(ALPHABET[(n >> 18) as usize & 63] as char);
            out.push(ALPHABET[(n >> 12) as usize & 63] as char);
            out.push(if chunk.len() > 1 {
                ALPHABET[(n >> 6) as usize & 63] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                ALPHABET[n as usize & 63] as char
            } else {
                '='
            });
        }
        out
    }
}
