use mod_api::*;
use std::io::Cursor;

pub const SOURCE: &str = "oxidized_pressure_plates:faded";

const MAX_BYTES: usize = 64 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Image {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
struct Entry {
    texture: Identifier,
    sprite: Identifier,
    alpha: u8,
}

pub fn sprite(
    source: &str,
    config: &Tag,
    resources: &dyn ResourceReader,
) -> Option<SpriteSourceOutput> {
    if source != SOURCE {
        return None;
    }
    let made = entry(config).and_then(|entry| {
        let image = faded(&entry, resources)?;
        Ok(SpriteSourceOutput::Pixels {
            sprite: entry.sprite,
            width: image.width,
            height: image.height,
            rgba: image.rgba,
        })
    });
    made.map_err(|why| log::warn!("{SOURCE}: sprite skipped: {why}"))
        .ok()
}

fn entry(config: &Tag) -> Result<Entry, String> {
    let id = |key: &str| match config.get(key) {
        Some(Tag::String(text)) => {
            let text = text.to_string_lossy();
            Identifier::parse(&text).map_err(|_| format!("`{key}` is not an id: {text}"))
        }
        _ => Err(format!("the atlas entry has no text `{key}`")),
    };

    let alpha = match config.get("alpha") {
        Some(Tag::Byte(n)) => i64::from(*n),
        Some(Tag::Short(n)) => i64::from(*n),
        Some(Tag::Int(n)) => i64::from(*n),
        Some(Tag::Long(n)) => *n,
        _ => return Err("the atlas entry has no whole number `alpha`".into()),
    };
    Ok(Entry {
        texture: id("texture")?,
        sprite: id("sprite")?,
        alpha: u8::try_from(alpha).map_err(|_| format!("`alpha` {alpha} is not in 0..=255"))?,
    })
}

fn faded(entry: &Entry, resources: &dyn ResourceReader) -> Result<Image, String> {
    let texture = entry.texture.to_string();
    let (namespace, path) = texture
        .split_once(':')
        .unwrap_or(("minecraft", texture.as_str()));
    let file = |end: &str| {
        Identifier::parse(&format!("{namespace}:textures/{path}{end}"))
            .map_err(|_| format!("{texture} names no file"))
    };
    let mut image = resources
        .read_stack(&file(".png")?)
        .iter()
        .rev()
        .find_map(|bytes| {
            decode(bytes)
                .map_err(|why| log::warn!("{SOURCE}: a pack's {texture} is unusable: {why}"))
                .ok()
        })
        .ok_or_else(|| format!("no resource pack has a readable texture {texture}"))?;
    if let Some(mcmeta) = resources.read(&file(".png.mcmeta")?) {
        image = first_frame(image, &mcmeta);
    }
    fade(&mut image, entry.alpha);
    Ok(image)
}

fn decode(bytes: &[u8]) -> Result<Image, String> {
    let error = |why: png::DecodingError| why.to_string();
    let mut decoder = png::Decoder::new(Cursor::new(bytes));

    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let header = decoder.read_header_info().map_err(error)?;
    let (width, height) = (header.width, header.height);
    let size = byte_count(width, height)
        .filter(|size| (1..=MAX_BYTES).contains(size))
        .ok_or_else(|| format!("{width}x{height} is too large"))?;

    let mut reader = decoder.read_info().map_err(error)?;
    let raw_size = reader
        .output_buffer_size()
        .filter(|raw| *raw <= size)
        .ok_or("its pixels are larger than its size allows")?;
    let mut raw = vec![0; raw_size];
    let frame = reader.next_frame(&mut raw).map_err(error)?;
    if (frame.width, frame.height) != (width, height) {
        return Err("its first image does not fill it".into());
    }
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => raw,
        png::ColorType::Rgb => raw
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => raw
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => raw.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("its palette was not expanded".into()),
    };
    if rgba.len() != size {
        return Err("it has too few pixels".into());
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

fn byte_count(width: u32, height: u32) -> Option<usize> {
    usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(4)
}

fn first_frame(image: Image, mcmeta: &[u8]) -> Image {
    let meta: serde_json::Value = match serde_json::from_slice(mcmeta) {
        Ok(meta) => meta,
        Err(why) => {
            log::warn!("{SOURCE}: a texture's .mcmeta is unusable: {why}");
            return image;
        }
    };
    let Some(animation) = meta.get("animation").filter(|a| a.is_object()) else {
        return image;
    };
    let (width, height) = match (animation.get("width"), animation.get("height")) {
        (None, None) => {
            let side = image.width.min(image.height);
            (Some(side), Some(side))
        }
        (width, height) => (
            width.map_or(Some(image.width), whole_number),
            height.map_or(Some(image.height), whole_number),
        ),
    };
    let (Some(width), Some(height)) = (width, height) else {
        return image;
    };
    let index = animation
        .get("frames")
        .and_then(|frames| frames.get(0))
        .and_then(|frame| whole_number(frame.get("index").unwrap_or(frame)))
        .unwrap_or(0);
    cut(&image, width, height, index)
        .or_else(|| cut(&image, width, height, 0))
        .unwrap_or(image)
}

fn whole_number(value: &serde_json::Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
}

fn cut(image: &Image, width: u32, height: u32, index: u32) -> Option<Image> {
    let columns = image.width.checked_div(width).filter(|n| *n > 0)?;
    let rows = image.height.checked_div(height)?;
    let (column, row) = (index % columns, index / columns);
    if row >= rows {
        return None;
    }

    let (left, top) = (column * width, row * height);
    let line = byte_count(image.width, 1)?;
    let (start, length) = (byte_count(left, 1)?, byte_count(width, 1)?);
    let rgba = image
        .rgba
        .chunks_exact(line)
        .skip(usize::try_from(top).ok()?)
        .take(usize::try_from(height).ok()?)
        .flat_map(|pixels| &pixels[start..start + length])
        .copied()
        .collect();
    Some(Image {
        width,
        height,
        rgba,
    })
}

fn fade(image: &mut Image, alpha: u8) {
    for pixel in image.rgba.as_chunks_mut::<4>().0 {
        let product = u16::from(pixel[3]) * u16::from(alpha);

        pixel[3] = ((product + 127) / 255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use png::{BitDepth, ColorType};

    const PNG: &str = "minecraft:textures/block/obsidian.png";
    const MCMETA: &str = "minecraft:textures/block/obsidian.png.mcmeta";

    #[derive(Default)]
    struct Packs(Vec<(&'static str, Vec<u8>)>);

    impl ResourceReader for Packs {
        fn read(&self, id: &Identifier) -> Option<Vec<u8>> {
            self.read_stack(id).pop()
        }
        fn read_stack(&self, id: &Identifier) -> Vec<Vec<u8>> {
            let id = id.to_string();
            let files = self.0.iter().filter(|(name, _)| *name == id);
            files.map(|(_, bytes)| bytes.clone()).collect()
        }
        fn list(&self, _: &str, _: &str) -> Vec<Identifier> {
            Vec::new()
        }
    }

    fn config(alpha: Tag) -> Tag {
        Tag::compound([
            ("type", Tag::String(SOURCE.into())),
            ("texture", Tag::String("minecraft:block/obsidian".into())),
            (
                "sprite",
                Tag::String("oxidized_pressure_plates:block/shrouded_obsidian".into()),
            ),
            ("alpha", alpha),
        ])
    }

    fn run(files: Vec<(&'static str, Vec<u8>)>, alpha: Tag) -> Option<Image> {
        match sprite(SOURCE, &config(alpha), &Packs(files))? {
            SpriteSourceOutput::Pixels {
                sprite,
                width,
                height,
                rgba,
            } => {
                assert_eq!(
                    sprite.to_string(),
                    "oxidized_pressure_plates:block/shrouded_obsidian"
                );
                Some(Image {
                    width,
                    height,
                    rgba,
                })
            }
            _ => panic!("not pixels"),
        }
    }

    struct Raw<'a> {
        size: (u32, u32),
        color: ColorType,
        depth: BitDepth,
        palette: &'a [u8],
        trns: &'a [u8],
        data: &'a [u8],
    }

    fn encode(raw: &Raw) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, raw.size.0, raw.size.1);
        encoder.set_color(raw.color);
        encoder.set_depth(raw.depth);
        if !raw.palette.is_empty() {
            encoder.set_palette(raw.palette);
        }
        if !raw.trns.is_empty() {
            encoder.set_trns(raw.trns);
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(raw.data).unwrap();
        writer.finish().unwrap();
        out
    }

    fn image(width: u32, height: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> Image {
        let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        Image {
            width,
            height,
            rgba: pixels.flat_map(|(x, y)| at(x, y)).collect(),
        }
    }

    fn png_of(image: &Image) -> Vec<u8> {
        encode(&Raw {
            size: (image.width, image.height),
            color: ColorType::Rgba,
            depth: BitDepth::Eight,
            palette: &[],
            trns: &[],
            data: &image.rgba,
        })
    }

    fn plain(width: u32, height: u32, rgba: [u8; 4]) -> Image {
        image(width, height, |_, _| rgba)
    }

    fn sheet(columns: u32, rows: u32) -> Vec<u8> {
        png_of(&image(columns * 16, rows * 16, |x, y| {
            [(y / 16 * columns + x / 16) as u8, 100, 200, 255]
        }))
    }

    fn with_mcmeta(png: Vec<u8>, mcmeta: &str) -> Image {
        run(vec![(PNG, png), (MCMETA, mcmeta.into())], Tag::Byte(28)).unwrap()
    }

    #[test]
    fn opaque_texture_keeps_its_colours_and_gets_the_alpha() {
        let at = |x: u32, y: u32, a| [x as u8 * 16, y as u8 * 16, 77, a];
        let png = png_of(&image(16, 16, |x, y| at(x, y, 255)));
        let faint = run(vec![(PNG, png.clone())], Tag::Byte(28));
        assert_eq!(faint, Some(image(16, 16, |x, y| at(x, y, 28))));
        let half = run(vec![(PNG, png)], Tag::Short(128));
        assert_eq!(half, Some(image(16, 16, |x, y| at(x, y, 128))));
    }

    #[test]
    fn larger_texture_keeps_its_size() {
        let png = png_of(&plain(32, 32, [1, 2, 3, 255]));
        let made = run(vec![(PNG, png)], Tag::Byte(28));
        assert_eq!(made, Some(plain(32, 32, [1, 2, 3, 28])));
    }

    #[test]
    fn own_transparency_is_multiplied_and_rounded() {
        let png = png_of(&image(3, 1, |x, _| [9, 8, 7, [0, 100, 255][x as usize]]));
        let made = run(vec![(PNG, png)], Tag::Byte(28)).unwrap();

        assert_eq!(made.rgba, [9, 8, 7, 0, 9, 8, 7, 11, 9, 8, 7, 28]);
        for own in 0..=255u8 {
            for alpha in 0..=255u8 {
                let mut one = plain(1, 1, [0, 0, 0, own]);
                fade(&mut one, alpha);
                let exact = (f64::from(own) * f64::from(alpha) / 255.0).round();
                assert_eq!(f64::from(one.rgba[3]), exact, "{own} * {alpha}");
            }
        }
    }

    #[test]
    fn every_colour_type_and_depth_decodes() {
        let check = |color, depth, size, palette: &[u8], trns: &[u8], data: &[u8], want: &[u8]| {
            let png = encode(&Raw {
                size,
                color,
                depth,
                palette,
                trns,
                data,
            });
            let made = decode(&png).unwrap();
            assert_eq!((made.width, made.height), size);
            assert_eq!(made.rgba, want, "{color:?} {depth:?}");
        };
        let palette = [10, 20, 30, 40, 50, 60];
        let (first, second) = ([10, 20, 30, 255], [40, 50, 60, 255]);
        let two = [first, second].concat();
        let two_clear = [[10, 20, 30, 0], second].concat();
        use BitDepth::*;
        use ColorType::*;

        for (depth, data) in [
            (One, &[0b0100_0000][..]),
            (Two, &[0b0001_0000]),
            (Four, &[0x01]),
            (Eight, &[0, 1]),
        ] {
            check(Indexed, depth, (2, 1), &palette, &[], data, &two);
            check(Indexed, depth, (2, 1), &palette, &[0], data, &two_clear);
        }
        let black_white = [0, 0, 0, 255, 255, 255, 255, 255];
        check(Grayscale, One, (2, 1), &[], &[], &[0x40], &black_white);
        check(Grayscale, Two, (2, 1), &[], &[], &[0x30], &black_white);
        check(Grayscale, Four, (2, 1), &[], &[], &[0x0f], &black_white);
        let grays = [70, 70, 70, 255, 90, 90, 90, 255];
        check(Grayscale, Eight, (2, 1), &[], &[], &[70, 90], &grays);
        let sixteen = [70, 1, 90, 1];
        check(Grayscale, Sixteen, (2, 1), &[], &[], &sixteen, &grays);

        let one_clear = [70, 70, 70, 0, 90, 90, 90, 255];
        check(
            Grayscale,
            Eight,
            (2, 1),
            &[],
            &[0, 70],
            &[70, 90],
            &one_clear,
        );
        let gray = [70, 70, 70, 5];
        check(GrayscaleAlpha, Eight, (1, 1), &[], &[], &[70, 5], &gray);
        check(
            GrayscaleAlpha,
            Sixteen,
            (1, 1),
            &[],
            &[],
            &[70, 0, 5, 0],
            &gray,
        );
        check(Rgb, Eight, (1, 1), &[], &[], &[10, 20, 30], &first);
        check(
            Rgb,
            Sixteen,
            (1, 1),
            &[],
            &[],
            &[10, 0, 20, 0, 30, 0],
            &first,
        );
        let rgba16 = [10, 0, 20, 0, 30, 0, 5, 0];
        check(Rgba, Sixteen, (1, 1), &[], &[], &rgba16, &[10, 20, 30, 5]);
    }

    #[test]
    fn animated_texture_gives_the_frame_shown_first() {
        let frame = |n| plain(16, 16, [n, 100, 200, 28]);
        for (mcmeta, first) in [
            (r#"{"animation": {}}"#, 0),
            (r#"{"animation": {"frames": [2, 0]}}"#, 2),
            (r#"{"animation": {"frames": [{"index": 3, "time": 5}]}}"#, 3),
            (r#"{"animation": {"frames": []}}"#, 0),

            (r#"{"animation": {"frames": [4]}}"#, 0),
            (r#"{"animation": {"frames": [4294967295]}}"#, 0),
            (r#"{"animation": {"frames": [-1]}}"#, 0),
            (r#"{"animation": {"width": 16, "height": 16}}"#, 0),

            (r#"{"animation": {"height": 16, "frames": [1]}}"#, 1),
        ] {
            assert_eq!(with_mcmeta(sheet(1, 4), mcmeta), frame(first), "{mcmeta}");
        }

        let mcmeta = r#"{"animation": {"width": 16, "height": 16, "frames": [3]}}"#;
        assert_eq!(with_mcmeta(sheet(2, 3), mcmeta), frame(3));
    }

    #[test]
    fn frame_sizes_that_are_not_square_are_kept() {
        let png = png_of(&image(16, 32, |_, y| [(y / 8) as u8, 0, 0, 255]));
        let mcmeta = r#"{"animation": {"width": 16, "height": 8, "frames": [2]}}"#;
        assert_eq!(with_mcmeta(png, mcmeta), plain(16, 8, [2, 0, 0, 28]));
    }

    #[test]
    fn strip_stays_whole_without_a_usable_animation() {
        let whole = run(vec![(PNG, sheet(1, 4))], Tag::Byte(28)).unwrap();
        assert_eq!((whole.width, whole.height), (16, 64));
        for mcmeta in [
            r#"{"texture": {"blur": true}}"#,
            r#"{"animation": 3}"#,
            r#"{"animation": {"width": 17, "height": 16}}"#,
            r#"{"animation": {"width": 0, "height": 0}}"#,
            r#"{"animation": {"width": -1}}"#,
            r#"{"animation": {"width": 4294967295, "height": 4294967295}}"#,
            "not json",
            "",
        ] {
            assert_eq!(with_mcmeta(sheet(1, 4), mcmeta), whole, "{mcmeta}");
        }
    }

    #[test]
    fn highest_readable_pack_wins() {
        let low = png_of(&plain(16, 16, [1, 1, 1, 255]));
        let high = png_of(&plain(32, 32, [2, 2, 2, 255]));
        let made = run(vec![(PNG, low.clone()), (PNG, high)], Tag::Byte(28));
        assert_eq!(made, Some(plain(32, 32, [2, 2, 2, 28])));
        let made = run(vec![(PNG, low), (PNG, b"broken".into())], Tag::Byte(28));
        assert_eq!(made, Some(plain(16, 16, [1, 1, 1, 28])));
    }

    #[test]
    fn no_readable_texture_makes_no_sprite() {
        assert_eq!(run(vec![], Tag::Byte(28)), None);
        let broken = vec![(PNG, b"broken".to_vec()), (PNG, Vec::new())];
        assert_eq!(run(broken, Tag::Byte(28)), None);
    }

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let body = [&kind[..], data].concat();
        let mut crc = u32::MAX;
        for byte in &body {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            }
        }
        let length = (data.len() as u32).to_be_bytes();
        [&length[..], &body, &(!crc).to_be_bytes()].concat()
    }

    #[test]
    fn hostile_files_are_errors() {
        let good = sheet(1, 1);
        assert!(decode(&good).is_ok());
        assert!(decode(&[]).is_err());
        assert!(decode(&[0xff; 500]).is_err());

        for end in 0..good.len() {
            let made = decode(&good[..end]);
            assert!(made.is_err() || end + 16 >= good.len(), "cut at {end}");
        }
        for at in 0..good.len() {
            for flip in [0x01, 0x80, 0xff] {
                let mut bad = good.clone();
                bad[at] ^= flip;
                let _ = decode(&bad);
            }
        }

        for (width, height) in [
            (0, 16),
            (16, 0),
            (0x7fff_ffff, 0x7fff_ffff),
            (u32::MAX, u32::MAX),
            (0x7fff_ffff, 1),
            (4097, 4096),
        ] {
            let ihdr = [
                &u32::to_be_bytes(width)[..],
                &u32::to_be_bytes(height),
                &[16, 6, 0, 0, 0],
            ];
            let bad = [&good[..8], &chunk(b"IHDR", &ihdr.concat()), &good[33..]].concat();
            assert!(decode(&bad).is_err(), "{width}x{height}");
        }

        for frames in [0, 1, 0x7fff_ffff, u32::MAX] {
            let actl = [frames.to_be_bytes(), [0; 4]].concat();
            let bad = [&good[..33], &chunk(b"acTL", &actl), &good[33..]].concat();
            let _ = decode(&bad);
        }
    }

    #[test]
    fn alpha_is_read_from_every_whole_number() {
        for (tag, alpha) in [
            (Tag::Byte(28), 28),
            (Tag::Short(128), 128),
            (Tag::Int(255), 255),
            (Tag::Long(0), 0),
        ] {
            assert_eq!(entry(&config(tag)).unwrap().alpha, alpha);
        }
        for tag in [
            Tag::Byte(-1),
            Tag::Short(256),
            Tag::Int(i32::MIN),
            Tag::Long(i64::MAX),
            Tag::Float(28f32.to_bits()),
            Tag::String("28".into()),
        ] {
            assert!(entry(&config(tag.clone())).is_err(), "{tag:?}");
            let png = png_of(&plain(16, 16, [1, 2, 3, 255]));
            assert_eq!(run(vec![(PNG, png)], tag), None);
        }
    }

    #[test]
    fn incomplete_entries_are_refused() {
        for missing in ["texture", "sprite", "alpha"] {
            let Tag::Compound(mut fields) = config(Tag::Byte(28)) else {
                unreachable!()
            };
            fields.remove(&missing.into());
            assert!(entry(&Tag::Compound(fields)).is_err(), "{missing}");
        }
        assert!(entry(&Tag::End).is_err());
        let bad = Tag::compound([
            ("texture", Tag::String("Not An Id".into())),
            ("sprite", Tag::String("a:b".into())),
            ("alpha", Tag::Byte(28)),
        ]);
        assert!(entry(&bad).is_err());
    }

    #[test]
    fn another_mods_source_is_ignored() {
        let packs = Packs(vec![(PNG, sheet(1, 1))]);
        for source in ["other_mod:faded", "faded", "minecraft:single", ""] {
            assert!(sprite(source, &config(Tag::Byte(28)), &packs).is_none());
        }
        assert!(sprite(SOURCE, &config(Tag::Byte(28)), &packs).is_some());
    }
}
