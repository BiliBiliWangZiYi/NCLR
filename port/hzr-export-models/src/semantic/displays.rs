use super::*;

fn literal_u16(c: &ClassFile, op: Op) -> Option<u16> {
    u16::try_from(integer(c, op)?).ok()
}

// Match the complete pair of reads, their local variables, arithmetic and
// zero guards. The name of the method or the backing field carries no weight.
fn meter(c: &ClassFile, m: &Member) -> Option<Meter> {
    if m.descriptor != "()I" {
        return None;
    }
    let body = ops(m)?;
    let [a, f, k, get, s, b, g, l, read, t, den, guard, num, guard2, current, scale, mul, max, div, jump, zero, ret] =
        body.as_slice()
    else {
        return None;
    };
    if [a, b].iter().any(|op| op.code != 0x19 || op.arg != 0)
        || f.code != 0xb4
        || f.arg != g.arg
        || g.code != 0xb4
        || ![s, t].iter().all(|op| op.code == 0x36)
        || s.arg == t.arg
        || ![den, num, current, max].iter().all(|op| op.code == 0x15)
        || den.arg != t.arg
        || max.arg != t.arg
        || num.arg != s.arg
        || current.arg != s.arg
        || guard.code != 0x99
        || guard.arg != 20
        || guard2.code != 0x99
        || guard2.arg != 20
        || mul.code != 0x68
        || div.code != 0x6c
        || jump.code != 0xa7
        || jump.arg != 21
        || integer(c, *zero) != Some(0)
        || ret.code != 0xac
        || method(c, *get)? != method(c, *read)?
    {
        return None;
    }
    let (owner, name, sig) = method(c, *get)?;
    if sig != "(I)I"
        || !matches!(
            (owner.as_str(), name.as_str()),
            ("net/minecraft/class_3913", "method_17390")
                | ("net/minecraft/world/inventory/ContainerData", "get")
        )
    {
        return None;
    }
    let read = [
        u8::try_from(integer(c, *k)?).ok()?,
        u8::try_from(integer(c, *l)?).ok()?,
    ];
    let scale = literal_u16(c, *scale)?;
    if read[0] == read[1] || read.iter().any(|&v| v >= 64) || !(1..=256).contains(&scale) {
        return None;
    }
    Some(Meter {
        read,
        scale,
        method: m.name.clone(),
        sprite: None,
    })
}

fn rectangle(c: &ClassFile, body: &[Op]) -> Option<(Field, [u16; 4])> {
    let [new, dup, x, y, w, h, init, dest] = body else {
        return None;
    };
    if new.code != 0xbb
        || dup.code != 0x59
        || dest.code != 0xb3
        || method(c, *init)?
            != (
                "java/awt/Rectangle".into(),
                "<init>".into(),
                "(IIII)V".into(),
            )
    {
        return None;
    }
    Some((
        field(c, *dest)?,
        [
            literal_u16(c, *x)?,
            literal_u16(c, *y)?,
            literal_u16(c, *w)?,
            literal_u16(c, *h)?,
        ],
    ))
}
fn texture(c: &ClassFile, body: &[Op], ns: &str) -> Option<(Field, String)> {
    let [.., path, call, dest] = body else {
        return None;
    };
    let (owner, _, sig) = method(c, *call)?;
    if !matches!(
        owner.as_str(),
        "net/minecraft/class_2960"
            | "net/minecraft/resources/Identifier"
            | "net/minecraft/resources/ResourceLocation"
    ) || dest.code != 0xb3
    {
        return None;
    }
    let path = text(c, *path)?;
    let id = if sig.starts_with("(Ljava/lang/String;Ljava/lang/String;)") {
        resource(&text(c, *body.get(body.len().checked_sub(4)?)?)?, &path)?
    } else {
        resource(ns, &path)?
    };
    let (owner, p) = id.split_once(':')?;
    if owner != ns || !p.starts_with("textures/gui/") || !p.ends_with(".png") {
        return None;
    }
    Some((field(c, *dest)?, id))
}

fn member_is(c: &ClassFile, op: Op, names: &[&str]) -> bool {
    op.code == 0xb4
        && field(c, op).is_some_and(|(_, n, ty)| ty == "I" && names.contains(&n.as_str()))
}
fn blit(c: &ClassFile, op: Op) -> bool {
    method(c, op).is_some_and(|(o, n, s)| {
        o == "net/minecraft/class_332"
            && n == "method_25302"
            && s == "(Lnet/minecraft/class_2960;IIIIII)V"
    })
}
fn sprite(
    c: &ClassFile,
    body: &[Op],
    meter: &Meter,
    rects: &BTreeMap<Field, [u16; 4]>,
    background: &Field,
    size: [u16; 2],
) -> Option<[u16; 6]> {
    let [get, save, _, tex, _, left, r1, x, plus, _, top, r2, y, add, u, v, local, inc, add2, r3, h, draw] =
        body
    else {
        return None;
    };
    if method(c, *get)?.1 != meter.method
        || save.code != 0x36
        || local.code != 0x15
        || save.arg != local.arg
        || field(c, *tex)?.ne(background)
        || !member_is(c, *left, &["field_2776", "leftPos"])
        || !member_is(c, *top, &["field_2800", "topPos"])
        || field(c, *r1)? != field(c, *r2)?
        || field(c, *r2)? != field(c, *r3)?
        || !member_is(c, *x, &["x"])
        || !member_is(c, *y, &["y"])
        || !member_is(c, *h, &["height"])
        || [plus, add, add2].iter().any(|op| op.code != 0x60)
        || !blit(c, *draw)
    {
        return None;
    }
    let [x, y, _, h] = *rects.get(&field(c, *r1)?)?;
    let u = literal_u16(c, *u)?;
    let v = literal_u16(c, *v)?;
    let inc = literal_u16(c, *inc)?;
    let width = meter.scale.checked_add(inc)?;
    if x.checked_add(width)? > size[0]
        || y.checked_add(h)? > size[1]
        || u.checked_add(width)? > 256
        || v.checked_add(h)? > 256
        || h == 0
    {
        return None;
    }
    Some([x, y, u, v, h, inc])
}
pub(super) fn extract(
    menu: &ClassFile,
    screen: Option<&ClassFile>,
    ns: &str,
) -> (StaticScreen, Vec<String>, Vec<Meter>) {
    let mut panel = StaticScreen {
        size: [176, 166],
        inventory: [8, 84],
        slots: vec![],
        texture: None,
        sheet: [256, 256],
        hide_labels: false,
    };
    let mut meters: Vec<_> = menu
        .methods
        .iter()
        .filter_map(|m| meter(menu, m))
        .take(8)
        .collect();
    let Some(c) = screen else {
        return (panel, vec![], meters);
    };
    let init = c.method("<clinit>").and_then(ops).unwrap_or_default();
    let mut textures = BTreeMap::new();
    let mut rects = BTreeMap::new();
    for (i, op) in init.iter().enumerate() {
        if op.code == 0xb3 {
            if let Some((k, v)) = texture(c, &init[..=i], ns) {
                textures.insert(k, v);
            }
            if i >= 7 {
                if let Some((k, v)) = rectangle(c, &init[i - 7..=i]) {
                    rects.insert(k, v);
                }
            }
        }
    }
    let mut backgrounds = BTreeSet::new();
    for m in &c.methods {
        if !matches!(
            m.name.as_str(),
            "<init>" | "method_25426" | "method_2389" | "renderBg" | "extractBackground"
        ) {
            continue;
        }
        let Some(body) = ops(m) else { continue };
        for pair in body.windows(2) {
            if pair[1].code == 0xb5 {
                if let Some((_, name, _)) = field(c, pair[1]) {
                    if let Some(value) = literal_u16(c, pair[0]) {
                        match name.as_str() {
                            "field_2792" | "imageWidth" => panel.size[0] = value,
                            "field_2779" | "imageHeight" => panel.size[1] = value,
                            _ => (),
                        }
                    }
                }
            }
        }
        for w in body.windows(12) {
            if blit(c, w[11])
                && w[0].code == 0xb2
                && member_is(c, w[2], &["field_2776"])
                && member_is(c, w[4], &["field_2800"])
                && integer(c, w[5]) == Some(0)
                && integer(c, w[6]) == Some(0)
                && member_is(c, w[8], &["field_2792"])
                && member_is(c, w[10], &["field_2779"])
            {
                if let Some(key) = field(c, w[0]) {
                    backgrounds.insert(key);
                }
            }
        }
        if backgrounds.len() == 1 {
            let key = backgrounds.first().unwrap();
            panel.texture = textures.get(key).cloned();
            for meter in &mut meters {
                meter.sprite = body
                    .windows(22)
                    .find_map(|w| sprite(c, w, meter, &rects, key, panel.size))
                    .or(meter.sprite);
            }
        }
    }
    if backgrounds.len() != 1 {
        panel.texture = None;
    }
    (panel, textures.into_values().take(16).collect(), meters)
}
