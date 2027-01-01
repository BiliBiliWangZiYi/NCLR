//! 扫码登录二维码 PNG 生成与校验：
//! - 本地生成使用已确认的 `qrcode` 0.14.1（`default-features = false`，无图像库 feature，直接遍历 `QrCode` 模块矩阵）
//!   与 `png` 0.18.1 编码 256×256 RGBA PNG（边距 1 模块，对应 ZXing `margin = 1`）；
//! - QQ 扫码通道返回的 base64 PNG 先用本模块校验字节上限与真实 PNG 宽高在 `[32, 1024]` 区间（对应上游 `ImageIO.read` 校验）。

use qrcode::QrCode;

use crate::error::{Error, Result};

pub const QR_SIZE: u32 = 256;
pub const QR_MARGIN: usize = 1;

pub fn render_qr_png(content: &str) -> Result<Vec<u8>> {
    let code = QrCode::new(content.as_bytes()).map_err(|e| Error::decode(format!("QR encode failed: {e}")))?;
    let modules = code.width() as usize;
    let total_modules = modules + QR_MARGIN * 2;
    let scale = QR_SIZE as usize / total_modules;
    let offset = ((QR_SIZE as usize - total_modules * scale) / 2).max(0);

    let mut rgba = vec![255u8; (QR_SIZE * QR_SIZE * 4) as usize];
    // 先把背景置为不透明纯白（vec![255] 四通道恰好都是 255），再画黑模块
    for y in 0..modules {
        for x in 0..modules {
            if code[(x, y)] != qrcode::Color::Dark {
                continue;
            }
            let px0 = offset + (x + QR_MARGIN) * scale;
            let py0 = offset + (y + QR_MARGIN) * scale;
            for py in py0..(py0 + scale).min(QR_SIZE as usize) {
                for px in px0..(px0 + scale).min(QR_SIZE as usize) {
                    let idx = (py * QR_SIZE as usize + px) * 4;
                    rgba[idx] = 0;
                    rgba[idx + 1] = 0;
                    rgba[idx + 2] = 0;
                    rgba[idx + 3] = 255;
                }
            }
        }
    }

    let mut out = Vec::with_capacity(8192);
    {
        let mut encoder = png::Encoder::new(&mut out, QR_SIZE, QR_SIZE);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| Error::decode(format!("PNG header failed: {e}")))?;
        writer.write_image_data(&rgba).map_err(|e| Error::decode(format!("PNG data failed: {e}")))?;
    }
    Ok(out)
}

/// 校验服务器返回的 PNG 签名、IHDR 宽高范围（32..=1024）与尺寸上限。
pub fn validate_qr_png(bytes: &[u8]) -> bool {
    if bytes.len() < 24 || bytes.len() > 1024 * 1024 {
        return false;
    }
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return false;
    }
    if &bytes[12..16] != b"IHDR" {
        return false;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    (32..=1024).contains(&w) && (32..=1024).contains(&h)
}

/// 把服务器返回的 PNG 字节完整解码验证可解码性（避免畸形文件进 UI 纹理）。
pub fn can_decode_png(bytes: &[u8]) -> bool {
    if !validate_qr_png(bytes) {
        return false;
    }
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    match decoder.read_info() {
        Ok(mut reader) => {
            let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0).min(8 * 1024 * 1024)];
            reader.next_frame(&mut buf).is_ok()
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_qr_png_decodes_and_has_256_square() {
        let png = render_qr_png("https://music.163.com/login?codekey=test123").unwrap();
        assert!(validate_qr_png(&png));
        assert!(can_decode_png(&png));
        let decoder = png::Decoder::new(std::io::Cursor::new(&png));
        let reader = decoder.read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (256, 256));

        // 截断/畸形 PNG 拒绝
        assert!(!validate_qr_png(&png[..20]));
        let mut bad = png.clone();
        bad[16..20].copy_from_slice(&10u32.to_be_bytes());
        assert!(!validate_qr_png(&bad));
    }
}
